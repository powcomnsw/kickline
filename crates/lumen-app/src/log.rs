//! In-memory event log for the diagnostics report, plus crash capture.

mod moment;
pub mod on_disk;

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    /// Seconds since the app started.
    pub t: f64,
    pub level: Level,
    pub source: &'static str,
    pub message: String,
    /// How many times this exact message repeated in a row.
    pub count: u32,
}

const MAX: usize = 1000;

struct Log {
    start: Instant,
    entries: VecDeque<Entry>,
}

fn log() -> &'static Mutex<Log> {
    static L: OnceLock<Mutex<Log>> = OnceLock::new();
    L.get_or_init(|| {
        Mutex::new(Log {
            start: Instant::now(),
            entries: VecDeque::new(),
        })
    })
}

pub fn uptime() -> f64 {
    log()
        .lock()
        .map(|l| l.start.elapsed().as_secs_f64())
        .unwrap_or(0.0)
}

impl Log {
    /// Adds a line, and returns what goes to disk for it. (There, one that
    /// comes again and again is written once, and later how often it came.)
    fn add(&mut self, t: f64, level: Level, source: &'static str, message: String) -> Vec<(&'static str, String)> {
        if let Some(last) = self.entries.back_mut() {
            if last.source == source && last.message == message && last.level == level {
                last.count += 1;
                last.t = t;
                return Vec::new();
            }
        }
        let again = self.entries.back().filter(|e| e.count > 1).map(|e| (e.source, format!("(the same {} more times, the last {:.0} s ago)", e.count - 1, t - e.t)));
        if self.entries.len() >= MAX {
            self.entries.pop_front();
        }
        let on_disk = match level {
            Level::Info => message.clone(),
            Level::Warn => format!("warning: {message}"),
            Level::Error => format!("error: {message}"),
        };
        self.entries.push_back(Entry { t, level, source, message, count: 1 });
        again.into_iter().chain([(source, on_disk)]).collect()
    }
}

pub fn push(level: Level, source: &'static str, message: impl Into<String>) {
    let message = message.into();
    let to_disk = {
        let Ok(mut l) = log().lock() else { return };
        let t = l.start.elapsed().as_secs_f64();
        l.add(t, level, source, message)
    };
    for (source, text) in to_disk {
        on_disk::line(source, &text);
    }
}

/// Only for the log on disk: what comes so often that it would push all else
/// out of the one here.
pub fn note(source: &'static str, m: impl Into<String>) {
    on_disk::line(source, &m.into());
}

pub fn info(source: &'static str, m: impl Into<String>) {
    push(Level::Info, source, m)
}
pub fn warn(source: &'static str, m: impl Into<String>) {
    push(Level::Warn, source, m)
}
pub fn error(source: &'static str, m: impl Into<String>) {
    push(Level::Error, source, m)
}

pub fn entries() -> Vec<Entry> {
    log()
        .lock()
        .map(|l| l.entries.iter().cloned().collect())
        .unwrap_or_default()
}

/// (Asked with every picture of the window: no copy is made for it.)
pub fn counts() -> (usize, usize) {
    let of = |level| log().lock().map_or(0, |l| l.entries.iter().filter(|x| x.level == level).count());
    (of(Level::Warn), of(Level::Error))
}

thread_local! {
    // This thread is doing something whose faults are caught (`carry_on`).
    static CAUGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Does `work`, and carries on if it goes wrong: None, with a report written.
pub fn carry_on<T>(work: impl FnOnce() -> T) -> Option<T> {
    let before = CAUGHT.replace(true);
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    CAUGHT.set(before);
    done.ok()
}

static SHOWING: Mutex<String> = Mutex::new(String::new());

/// Which page the window has open, for a crash report to name.
pub fn showing(page: &str) {
    if let Ok(mut s) = SHOWING.lock() {
        if *s != page {
            *s = page.to_string();
        }
    }
}

/// The most reports of faults Kickline carried on from, in one run: one that
/// comes back with every picture would otherwise fill the folder.
const MOST_REPORTS: u32 = 20;

/// The top of a crash report. (Diagnostics shows its fourth line: what went wrong.)
fn report_head(iso: &str, carried_on: bool, showing: &str, what: &str) -> String {
    let happened = if carried_on { "hit an error and carried on" } else { "crashed" };
    let showing = if showing.is_empty() { "nothing yet" } else { showing };
    format!("Kickline {} {happened} at {iso}\nOS: {} {}, showing {showing}\n\n{what}", crate::version::version_and_build(), std::env::consts::OS, std::env::consts::ARCH)
}

/// (The first of several in one second says the most: none is written over.)
fn write_report(dir: &std::path::Path, stamp: &str, text: &str) {
    for n in 1..=MOST_REPORTS {
        let name = if n == 1 { format!("crash-{stamp}.txt") } else { format!("crash-{stamp}-{n:02}.txt") };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(name)) {
            Ok(mut f) => {
                let _ = std::io::Write::write_all(&mut f, text.as_bytes());
                return;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return,
        }
    }
}

/// Write panics to a crash file so the next launch can include them in a report.
pub fn install_panic_hook() {
    static CARRIED_ON: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let caught = CAUGHT.get();
        if caught && CARRIED_ON.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= MOST_REPORTS {
            return;
        }
        let (iso, file) = crate::paths::timestamp();
        // (First, and to another thread: whatever comes of the rest, it's in the log on disk.)
        on_disk::line("app", &format!("{}: {info}", if caught { "hit an error and carried on" } else { "crashed" }));
        let bt = std::backtrace::Backtrace::force_capture();
        // (Never waits: whatever went wrong may be holding it.)
        let showing = SHOWING.try_lock().map(|s| s.clone()).unwrap_or_default();
        let head = report_head(&iso, caught, &showing, &info.to_string());
        let write = move || {
            let recent: Vec<String> = entries()
                .iter()
                .rev()
                .take(40)
                .rev()
                .map(|e| format!("[{:>8.2}s {:?} {}] {}", e.t, e.level, e.source, e.message))
                .collect();
            let text = format!("{head}\n\nBacktrace:\n{bt}\n\nRecent log:\n{}\n", recent.join("\n"));
            write_report(&crate::paths::crash_dir(), &file, &text);
        };
        if caught {
            // Putting names to the backtrace reads a large file: the lights
            // would stand still for it if it were done here, where the engine is held.
            let _ = std::thread::Builder::new().name("crash-report".into()).spawn(write);
        } else {
            write();
        }
        default(info);
    }));
}

/// Crash files from earlier sessions: (file name, contents).
pub fn previous_crashes() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(crate::paths::crash_dir()) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("crash-") {
                if let Ok(s) = std::fs::read_to_string(e.path()) {
                    out.push((name, s));
                }
            }
        }
    }
    out.sort();
    out
}

pub fn clear_crashes() {
    if let Ok(rd) = std::fs::read_dir(crate::paths::crash_dir()) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The crash of 26 December (build 197) said neither which build it was nor what was open.
    #[test]
    fn a_crash_report_says_the_build_and_the_page() {
        let head = report_head("2026-12-26T04:17:52Z", false, "Setup / Looks", "min > max");
        assert!(head.contains(crate::version::BUILD) && head.contains("crashed at 2026") && head.contains("showing Setup / Looks"), "{head}");
        assert_eq!(head.lines().nth(3), Some("min > max"), "what Diagnostics shows");
        assert!(report_head("", true, "", "x").contains("carried on"));
    }

    #[test]
    fn two_reports_in_one_second_are_both_kept() {
        let dir = std::env::temp_dir().join(format!("kickline-reports-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_report(&dir, "20261228-080000", "first");
        write_report(&dir, "20261228-080000", "second");
        assert_eq!(std::fs::read_to_string(dir.join("crash-20261228-080000.txt")).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(dir.join("crash-20261228-080000-02.txt")).unwrap(), "second");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fault_that_is_caught_ends_nothing() {
        assert_eq!(carry_on(|| 4), Some(4));
        assert_eq!(carry_on(|| panic!("a test's own")), None::<u8>);
        assert!(!CAUGHT.get());
    }

    /// An output that fails with every frame: one line here with its number,
    /// and on disk one line, with how often it came once something else does.
    #[test]
    fn what_comes_again_and_again_is_one_line() {
        let mut l = Log { start: Instant::now(), entries: VecDeque::new() };
        let mut say = |t: f64, level, m: &str| l.add(t, level, "dmx", m.to_string()).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(say(1.0, Level::Error, "no route"), ["error: no route"]);
        assert_eq!(say(2.0, Level::Error, "no route"), [""; 0]);
        assert_eq!(say(3.0, Level::Error, "no route"), [""; 0]);
        assert_eq!(say(10.0, Level::Info, "no route"), ["(the same 2 more times, the last 7 s ago)", "no route"], "(as information it's another)");
        assert_eq!(say(11.0, Level::Warn, "slow"), ["warning: slow"]);
        assert_eq!(l.entries.iter().map(|e| (e.count, e.t)).collect::<Vec<_>>(), [(3, 3.0), (1, 10.0), (1, 11.0)]);
        for k in 0..MAX + 5 {
            l.add(12.0, Level::Info, "dmx", k.to_string());
        }
        assert_eq!((l.entries.len(), l.entries[0].message.as_str()), (MAX, "5"), "the oldest go");
    }
}
