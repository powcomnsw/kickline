//! The log on disk: a text file for each time Kickline runs, the last ten
//! kept, so that what went wrong on a night can still be read the day after.
//! It stays on this computer.
//!
//! A thread of its own writes it. Neither the lights nor the window ever wait
//! for the disk: when that is too slow, lines are left out.

use super::moment::Moment;
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Files kept, the one being written included.
const KEPT: usize = 10;
/// One that gets longer than this goes on in the next.
const LONGEST: u64 = 4 << 20;
/// Lines a minute, at most: a fault that comes with every frame would fill the disk.
const MOST_A_MINUTE: u32 = 300;
/// Lines that may wait for the disk.
const WAITING: usize = 2000;
/// The last line of one that was closed as it should be.
const CLOSED: &str = "Kickline closed";

struct Line {
    at: Moment,
    source: &'static str,
    text: String,
}

enum Said {
    Line(Line),
    Closing(SyncSender<()>),
}

static DESK: OnceLock<SyncSender<Said>> = OnceLock::new();
/// Lines there was no room for.
static LOST: AtomicU32 = AtomicU32::new(0);

/// From now on what is said goes into a new file in `dir`. `who`: its first line, which Kickline this is.
pub fn start(dir: PathBuf, who: String) {
    let (tx, rx) = sync_channel(WAITING);
    if DESK.set(tx).is_err() {
        return;
    }
    let at = Moment::now();
    let _ = std::thread::Builder::new().name("log".into()).spawn(move || {
        let mut book = Book::begin(&dir, at, &who);
        let mut told = None;
        loop {
            // (In Kickline's own log, once: it comes back here, and goes nowhere.)
            if book.trouble.is_some() && book.trouble != told {
                told = book.trouble.clone();
                super::warn("log", format!("it can't be kept on disk: {}", book.trouble.as_deref().unwrap_or("")));
            }
            match rx.recv() {
                Ok(Said::Line(l)) => {
                    let lost = LOST.swap(0, Ordering::Relaxed);
                    if lost > 0 && !book.closed {
                        book.put(&format!("(and {lost} more, left out: the disk was too slow)\n"));
                    }
                    book.write(&l);
                }
                Ok(Said::Closing(done)) => {
                    book.close(Moment::now());
                    let _ = done.send(());
                }
                Err(_) => return,
            }
        }
    });
}

/// One line, with the time it is now. Never waits.
pub fn line(source: &'static str, text: &str) {
    #[cfg(test)]
    SAID.with_borrow_mut(|s| s.push((source, text.to_string())));
    if let Some(tx) = DESK.get() {
        if tx.try_send(Said::Line(Line { at: Moment::now(), source, text: text.to_string() })).is_err() {
            LOST.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
thread_local! {
    static SAID: std::cell::RefCell<Vec<(&'static str, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What this very test has said since it last asked.
#[cfg(test)]
pub fn said_here() -> Vec<(&'static str, String)> {
    SAID.take()
}

/// Kickline closes: the last line. Waits until it is written, but for no longer than a second.
pub fn close() {
    let Some(tx) = DESK.get() else { return };
    let (done, written) = sync_channel(1);
    let until = Instant::now() + Duration::from_secs(1);
    // (Full: the disk is slow. There will be room for one more in a moment.)
    while tx.try_send(Said::Closing(done.clone())).is_err() {
        if Instant::now() >= until {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = written.recv_timeout(until.saturating_duration_since(Instant::now()));
}

/// The last two files (this run's, and the one before), each with its last `most` lines: for a report.
pub fn read_back(dir: &Path, most: usize) -> Vec<(String, Vec<String>)> {
    let all = files(dir);
    let last = |f: &PathBuf| {
        let text = String::from_utf8_lossy(&std::fs::read(f).ok()?).into_owned();
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        Some((name(f), lines[lines.len().saturating_sub(most)..].iter().map(|l| l.to_string()).collect()))
    };
    all[all.len().saturating_sub(2)..].iter().filter_map(last).collect()
}

/// The file of this run; the folder if there is none.
pub fn newest(dir: &Path) -> PathBuf {
    files(dir).pop().unwrap_or_else(|| dir.to_path_buf())
}

fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// "Kickline 2026-12-30 21.05.00.txt": the files of this log, oldest first. What else is there isn't ours.
fn files(dir: &Path) -> Vec<PathBuf> {
    let ours = |name: &str| {
        let time = name.strip_prefix("Kickline ").filter(|t| t.ends_with(".txt")).unwrap_or("").as_bytes();
        time.len() > 19 && b"0000-00-00 00.00.00".iter().zip(time).all(|(a, b)| if *a == b'0' { b.is_ascii_digit() } else { a == b })
    };
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| ours(&name(f))).collect();
    all.sort();
    all
}

/// Whether the last thing in it is that Kickline closed.
fn was_closed(file: &Path) -> bool {
    let end = || {
        let mut f = File::open(file)?;
        let long = f.metadata()?.len();
        f.seek(SeekFrom::Start(long.saturating_sub(200)))?;
        let mut end = Vec::new();
        f.read_to_end(&mut end)?;
        Ok::<_, Error>(String::from_utf8_lossy(&end).trim_end().ends_with(CLOSED))
    };
    // (One that can't be read says nothing about how it ended.)
    end().unwrap_or(true)
}

/// The file of this run, being written. (Each line goes to the system at once: a crash takes none with it.)
struct Book {
    dir: PathBuf,
    who: String,
    /// None: it can't be written to right now.
    file: Option<File>,
    path: Option<PathBuf>,
    bytes: u64,
    longest: u64,
    /// When the line before was said.
    last: Moment,
    in_minute: u32,
    left_out: u32,
    closed: bool,
    /// Why nothing is written, if nothing is.
    trouble: Option<String>,
}

impl Book {
    fn begin(dir: &Path, at: Moment, who: &str) -> Book {
        let mut b = Book { dir: dir.into(), who: who.into(), file: None, path: None, bytes: 0, longest: LONGEST, last: at, in_minute: 0, left_out: 0, closed: false, trouble: None };
        let before = files(dir).pop().filter(|f| !was_closed(f));
        b.open(at);
        if let Some(f) = before {
            b.write(&Line { at, source: "app", text: format!("the last time, Kickline ended without closing (a crash, or the computer went off): see the end of \"{}\"", name(&f)) });
        }
        b
    }

    /// A new file, with who this is and the day at the top. The oldest go.
    fn open(&mut self, at: Moment) {
        let stem = format!("Kickline {:04}-{:02}-{:02} {:02}.{:02}.{:02}", at.year, at.month, at.day, at.hour, at.minute, at.second);
        // (More than one in a second: the letter goes after the name, and so does the file.)
        let names = ["", "b", "c", "d"].map(|more| self.dir.join(format!("{stem}{more}.txt")));
        let new = |path: &PathBuf| Some((OpenOptions::new().write(true).create_new(true).open(path), path.clone()));
        let made = std::fs::create_dir_all(&self.dir).and_then(|()| match names.iter().filter_map(new).find(|(f, _)| !matches!(f, Err(e) if e.kind() == ErrorKind::AlreadyExists)) {
            Some((f, path)) => f.map(|f| (f, path)),
            None => Err(ErrorKind::AlreadyExists.into()),
        });
        let head = format!("{}\n{}\n\n", self.who, at.date());
        let made = made.and_then(|(mut f, path)| match f.write_all(head.as_bytes()) {
            Ok(()) => Ok((f, path)),
            // (An empty one is no use, and would push out one that is.)
            Err(e) => {
                let _ = std::fs::remove_file(path);
                Err(e)
            }
        });
        match made {
            Ok((f, path)) => {
                (self.file, self.path, self.bytes, self.trouble) = (Some(f), Some(path), head.len() as u64, None);
                let all = files(&self.dir);
                for old in &all[..all.len().saturating_sub(KEPT)] {
                    let _ = std::fs::remove_file(old);
                }
            }
            Err(e) => (self.file, self.trouble) = (None, Some(e.to_string())),
        }
    }

    /// It couldn't be written to: once more, in the same file if there is one.
    fn again(&mut self, at: Moment) {
        let Some(path) = &self.path else { return self.open(at) };
        match OpenOptions::new().append(true).open(path) {
            Ok(f) => {
                (self.file, self.trouble) = (Some(f), None);
                self.put("\n(some is missing here: it couldn't be written)\n");
            }
            Err(e) if e.kind() == ErrorKind::NotFound => self.open(at),
            Err(e) => self.trouble = Some(e.to_string()),
        }
    }

    fn put(&mut self, text: &str) {
        let Some(f) = &mut self.file else { return };
        match f.write_all(text.as_bytes()) {
            Ok(()) => self.bytes += text.len() as u64,
            Err(e) => (self.file, self.trouble) = (None, Some(e.to_string())),
        }
    }

    fn write(&mut self, l: &Line) {
        if self.closed {
            return;
        }
        let day = |m: &Moment| (m.year, m.month, m.day);
        if (day(&l.at), l.at.hour, l.at.minute) != (day(&self.last), self.last.hour, self.last.minute) {
            self.next_minute();
            // (The disk may have room again.)
            if self.file.is_none() {
                self.again(l.at);
            }
        }
        self.in_minute += 1;
        if self.in_minute > MOST_A_MINUTE {
            self.left_out += 1;
            self.last = l.at;
            return;
        }
        if self.bytes > self.longest {
            self.open(l.at);
        } else if day(&l.at) != day(&self.last) {
            self.put(&format!("\n{}\n\n", l.at.date()));
        }
        self.last = l.at;
        self.put(&format!("{}  {:<11} {}\n", l.at.time(), l.source, l.text.trim().replace(['\r', '\n'], " / ")));
    }

    fn next_minute(&mut self) {
        let left_out = std::mem::take(&mut self.left_out);
        if left_out > 0 {
            self.put(&format!("(and {left_out} more in that minute, left out)\n"));
        }
        self.in_minute = 0;
    }

    fn close(&mut self, at: Moment) {
        self.next_minute();
        self.write(&Line { at, source: "app", text: CLOSED.into() });
        self.closed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let d = std::env::temp_dir().join(format!("kickline-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Folder(d)
    }

    fn at(hour: u8, minute: u8, second: u8) -> Moment {
        Moment { year: 2026, month: 12, day: 30, hour, minute, second, tenth: 4 }
    }

    fn line(at: Moment, source: &'static str, text: &str) -> Line {
        Line { at, source, text: text.into() }
    }

    fn read(dir: &Path) -> Vec<(String, String)> {
        files(dir).iter().map(|f| (f.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(f).unwrap())).collect()
    }

    /// "What happened at twenty to twelve last night?" went away with the window.
    #[test]
    fn what_was_said_can_be_read_after_kickline_has_closed() {
        let d = folder("read");
        let mut b = Book::begin(&d.0, at(21, 5, 0), "Kickline 0.15.6 (build 268), windows x86_64");
        b.write(&line(at(21, 5, 1), "app", "opened Big room"));
        // (Each line is there at once: a crash takes none with it.)
        assert!(read(&d.0)[0].1.ends_with("21:05:01.4  app         opened Big room\n"), "{:?}", read(&d.0));
        b.write(&line(at(23, 40, 12), "look", "Drop: Comet rain (part change)"));
        b.write(&line(at(23, 40, 13), "dmx", "warning: No route to host\nport 6454"));
        b.close(at(23, 59, 59));
        let want = "Kickline 0.15.6 (build 268), windows x86_64\n30 December 2026\n\n\
                    21:05:01.4  app         opened Big room\n\
                    23:40:12.4  look        Drop: Comet rain (part change)\n\
                    23:40:13.4  dmx         warning: No route to host / port 6454\n\
                    23:59:59.4  app         Kickline closed\n";
        assert_eq!(read(&d.0), [("Kickline 2026-12-30 21.05.00.txt".to_string(), want.to_string())]);
        // What other threads say while it closes doesn't come after that.
        b.write(&line(at(23, 59, 59), "app", "late"));
        assert_eq!(read(&d.0)[0].1, want);
    }

    #[test]
    fn past_midnight_it_says_the_new_day() {
        let d = folder("midnight");
        let mut b = Book::begin(&d.0, at(23, 0, 0), "Kickline");
        b.write(&line(at(23, 59, 59), "look", "one"));
        b.write(&line(Moment { year: 2026, month: 12, day: 31, ..at(0, 0, 1) }, "look", "two"));
        b.write(&line(Moment { year: 2026, month: 12, day: 31, ..at(0, 0, 9) }, "look", "three"));
        assert!(read(&d.0)[0].1.ends_with("23:59:59.4  look        one\n\n31 December 2026\n\n00:00:01.4  look        two\n00:00:09.4  look        three\n"), "{:?}", read(&d.0));
    }

    /// A crash, the power gone, the laptop's battery flat: the next start says so, and where to look.
    #[test]
    fn a_night_that_did_not_end_well_is_said_at_the_next_start() {
        let d = folder("ended");
        let mut b = Book::begin(&d.0, at(20, 0, 0), "Kickline");
        b.write(&line(at(23, 0, 0), "look", "the last there was"));
        drop(b);
        let mut b = Book::begin(&d.0, at(23, 5, 0), "Kickline");
        let now = read(&d.0).pop().unwrap().1;
        assert!(now.contains("ended without closing") && now.contains("Kickline 2026-12-30 20.00.00.txt"), "{now}");
        b.close(at(23, 6, 0));
        let _b = Book::begin(&d.0, at(23, 7, 0), "Kickline");
        let now = read(&d.0).pop().unwrap().1;
        assert!(!now.contains("without closing"), "{now}");
    }

    #[test]
    fn the_last_ten_are_kept_and_nothing_else_is_touched() {
        let d = folder("ten");
        std::fs::create_dir_all(&d.0).unwrap();
        std::fs::write(d.0.join("Kickline notes.txt"), "mine").unwrap();
        for k in 0..14 {
            // (Two of them in the same second.)
            Book::begin(&d.0, at(20, k.min(12), 0), "Kickline").close(at(21, 0, 0));
        }
        let names: Vec<_> = read(&d.0).into_iter().map(|f| f.0).collect();
        assert_eq!(names.len(), KEPT, "{names:?}");
        assert_eq!((names[0].as_str(), names[8].as_str(), names[9].as_str()), ("Kickline 2026-12-30 20.04.00.txt", "Kickline 2026-12-30 20.12.00.txt", "Kickline 2026-12-30 20.12.00b.txt"));
        assert_eq!(std::fs::read_to_string(d.0.join("Kickline notes.txt")).unwrap(), "mine");
    }

    /// Left running for weeks, it's the newest that counts.
    #[test]
    fn one_that_gets_too_long_goes_on_in_the_next() {
        let d = folder("long");
        let mut b = Book::begin(&d.0, at(20, 0, 0), "Kickline");
        b.longest = 2000;
        for k in 0..50 {
            b.write(&line(at(20, k, 0), "look", "Drop: a look with a name that is neither short nor long (part change)"));
        }
        let all = read(&d.0);
        assert!(all.len() > 2 && all.iter().all(|f| f.1.len() < 2300), "{:?}", all.iter().map(|f| f.1.len()).collect::<Vec<_>>());
        assert!(all.iter().all(|f| f.1.starts_with("Kickline\n30 December 2026\n") && !f.1.contains("without closing")), "{all:?}");
        assert_eq!(all.iter().map(|f| f.1.matches("part change").count()).sum::<usize>(), 50, "none is lost");
    }

    /// An output that fails 44 times a second, with two messages by turns.
    #[test]
    fn a_fault_that_comes_with_every_frame_does_not_fill_the_disk() {
        let d = folder("often");
        let mut b = Book::begin(&d.0, at(20, 0, 0), "Kickline");
        for k in 0..5000 {
            b.write(&line(at(20, 1, (k / 90) as u8), "dmx", if k % 2 == 0 { "this" } else { "that" }));
        }
        b.write(&line(at(20, 2, 0), "look", "the next minute"));
        let text = &read(&d.0)[0].1;
        assert_eq!(text.matches("dmx  ").count(), MOST_A_MINUTE as usize);
        assert!(text.ends_with(&format!("(and {} more in that minute, left out)\n20:02:00.4  look        the next minute\n", 5000 - MOST_A_MINUTE)), "{}", &text[text.len() - 200..]);
    }

    /// The disk was full for half an hour. Every minute it was tried again with
    /// a new file, and as only ten are kept, the nights before would have gone.
    #[test]
    fn a_full_disk_costs_none_of_the_nights_before() {
        let d = folder("full");
        for day in 20..29 {
            Book::begin(&d.0, Moment { day, ..at(20, 0, 0) }, "Kickline").close(Moment { day, ..at(23, 0, 0) });
        }
        let mut b = Book::begin(&d.0, at(20, 0, 0), "Kickline");
        b.write(&line(at(20, 0, 1), "app", "before"));
        let full = || File::open(d.0.join("Kickline 2026-12-30 20.00.00.txt")).ok(); // (Can only be read: as good as full.)
        for minute in 1..31 {
            b.file = full();
            b.write(&line(at(20, minute, 0), "look", "not written"));
            assert!(b.trouble.is_some());
        }
        b.write(&line(at(20, 31, 0), "look", "after"));
        assert!(b.trouble.is_none());
        let all = read(&d.0);
        assert_eq!(all.len(), KEPT);
        assert!(all[0].0.contains("2026-12-20"), "{:?}", all.iter().map(|f| &f.0).collect::<Vec<_>>());
        let text = &all[9].1;
        assert!(text.contains("before\n") && text.contains("missing") && text.ends_with("20:31:00.4  look        after\n"), "in the same file, and it says that some is missing: {text}");
    }

    /// The folder can't be written to: Kickline runs all the same.
    #[test]
    fn a_folder_that_cannot_be_written_to_stops_nothing() {
        let d = folder("nowhere");
        std::fs::write(&d.0, "a file where the folder should be").unwrap();
        let mut b = Book::begin(&d.0, at(20, 0, 0), "Kickline");
        b.write(&line(at(20, 0, 1), "app", "hello"));
        b.close(at(20, 0, 2));
        assert!(b.trouble.is_some());
        let _ = std::fs::remove_file(&d.0);
    }
}
