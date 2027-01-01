//! New versions of Kickline itself.
//!
//! Each time it is opened, and every hour, when no music plays, Kickline asks GitHub which release is the
//! newest. What happens then is the DJ's choice: it says so (`How::Tell`), it
//! fetches it and puts it in when he closes Kickline (`How::Itself`), or it
//! never looks. Nothing is fetched in Show mode, nor while music plays or a
//! set is recorded.
//!
//! The file comes over a secure line from Kickline's own releases, and GitHub
//! says what its fingerprint is: one that doesn't match is thrown away.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What every version brought, the newest first.
const NEWS: &str = include_str!("../../../docs/whats-new.md");
/// This Kickline. (A test build has the number of the last release.)
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const LATEST: &str = "https://api.github.com/repos/powcomnsw/kickline/releases/latest";
/// Where every file of a release is. Nothing is fetched from anywhere else.
const FILES: &str = "https://github.com/powcomnsw/kickline/releases/download/";
/// The releases, for whoever fetches one by hand.
pub const PAGE: &str = "https://github.com/powcomnsw/kickline/releases/latest";

/// Looked at again after this long (seconds), also after trouble.
const HOUR: u64 = 3600;
/// More than any release (bytes).
const MOST: u64 = 300 * 1024 * 1024;

/// What to do about a new version. (On the page: Automatically, Notify, Manually.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Fetch it, and put it in when Kickline is closed.
    Itself,
    #[default]
    Tell,
    Never,
}

/// One thing a version brought.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub what: String,
    pub how: String,
    /// The page it is on, by the word in its note.
    pub page: Option<String>,
    pub picture: Option<String>,
}

/// What a version brought.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub version: String,
    pub title: String,
    /// "29 December 2026"; nothing before it is out.
    pub day: String,
    pub items: Vec<Item>,
}

/// Every section of `docs/whats-new.md`, or of a release's own text.
pub fn read_news(text: &str) -> Vec<News> {
    let mut all: Vec<News> = Vec::new();
    for line in text.lines() {
        if let Some((version, rest)) = line.strip_prefix("## ").and_then(|h| h.split_once(':')) {
            let (title, day) = match rest.trim().strip_suffix(')').and_then(|r| r.rsplit_once(" (")) {
                Some((title, day)) => (title, day),
                None => (rest.trim(), ""),
            };
            all.push(News { version: version.trim().into(), title: title.into(), day: day.into(), items: Vec::new() });
        } else if let (Some(news), Some(item)) = (all.last_mut(), line.strip_prefix("- **")) {
            let Some((what, rest)) = item.split_once("**") else { continue };
            let (how, note) = rest.split_once("<!--").map_or((rest, ""), |(how, note)| (how, note.trim_end().trim_end_matches("-->")));
            let mut note = note.split_whitespace().map(str::to_string);
            let how = how.trim_start_matches([':', ',']).trim();
            news.items.push(Item { what: what.trim().into(), how: how.into(), page: note.next(), picture: note.next() });
        }
    }
    all
}

/// What this Kickline and those before it brought.
pub fn news() -> Vec<News> {
    read_news(NEWS)
}

/// "0.15.10" comes after "0.15.9".
fn number(version: &str) -> Option<(u32, u32, u32)> {
    let mut n = version.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let all = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(all)
}

pub(crate) fn is_newer(version: &str, than: &str) -> bool {
    number(version).zip(number(than)).is_some_and(|(a, b)| a > b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum System {
    Windows,
    Mac,
    /// Only the page can be opened there.
    Other,
}

impl System {
    pub fn here() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::Mac
        } else {
            System::Other
        }
    }

    fn file(self, version: &str) -> Option<String> {
        match self {
            System::Windows => Some(format!("Kickline-{version}-Setup.exe")),
            System::Mac => Some(format!("Kickline-{version}.dmg")),
            System::Other => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// Its text, as `docs/whats-new.md` has it.
    #[serde(default)]
    pub news: String,
    /// The file for this computer, how large it is, and its fingerprint. None: there is none, or it can't be checked.
    #[serde(default)]
    pub file: Option<(String, u64, String)>,
}

impl Release {
    pub fn news(&self) -> Option<News> {
        read_news(&self.news).into_iter().next().filter(|n| !n.items.is_empty())
    }

    pub fn megabytes(&self) -> u64 {
        self.file.as_ref().map_or(0, |f| f.1 / 1_000_000)
    }
}

/// GitHub's answer to "which is the newest?"
fn read_release(json: &[u8], system: System) -> Result<Release, String> {
    let j: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("not an answer: {e}"))?;
    let version = j["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    if number(&version).is_none() || j["draft"] == true || j["prerelease"] == true {
        return Err(format!("not a release: {}", j["tag_name"]));
    }
    let name = system.file(&version);
    let file = j["assets"].as_array().into_iter().flatten().find(|a| name.is_some() && a["name"].as_str() == name.as_deref()).and_then(|a| {
        let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(FILES) && !u.contains(".."))?;
        let print = a["digest"].as_str()?.strip_prefix("sha256:").filter(|p| p.len() == 64 && p.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let size = a["size"].as_u64().filter(|s| (1..MOST).contains(s))?;
        Some((url.to_string(), size, print.to_lowercase()))
    });
    Ok(Release { version, news: j["body"].as_str().unwrap_or_default().to_string(), file })
}

pub trait Fetch: Send {
    fn answer(&self, url: &str) -> Result<Vec<u8>, String>;
    /// A large file, telling how much of it there is so far: false stops it.
    fn file(&self, url: &str, most: u64, on: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, String>;
}

const STOPPED: &str = "stopped";

fn read_all(from: &mut dyn std::io::Read, most: u64, on: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
    let (mut all, mut buf) = (Vec::new(), vec![0u8; 64 * 1024]);
    loop {
        let n = from.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&buf[..n]);
        if all.len() as u64 > most {
            return Err("larger than it said".into());
        }
        if !on(all.len() as u64) {
            return Err(STOPPED.into());
        }
    }
}

/// The real one.
struct Web {
    quick: ureq::Agent,
    slow: ureq::Agent,
}

impl Web {
    fn new() -> Web {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let agent = |all: Duration| -> ureq::Agent {
            let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
            // (A release's file is handed on from github.com to where GitHub keeps them: secure all the way.)
            ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_global(Some(all)).https_only(true).max_redirects(4).user_agent(concat!("Kickline/", env!("CARGO_PKG_VERSION"))).tls_config(tls).build().into()
        };
        Web { quick: agent(Duration::from_secs(15)), slow: agent(Duration::from_secs(30 * 60)) }
    }
}

impl Fetch for Web {
    fn answer(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut r = self.quick.get(url).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
        r.body_mut().with_config().limit(1024 * 1024).read_to_vec().map_err(|e| e.to_string())
    }

    fn file(&self, url: &str, most: u64, on: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
        let mut r = self.slow.get(url).call().map_err(|e| e.to_string())?;
        read_all(&mut r.body_mut().with_config().limit(most + 1).reader(), most, on)
    }
}

/// A folder standing in for GitHub, to try all of this: KICKLINE_UPDATES=<folder with latest.json and the files>.
struct Folder(PathBuf);

impl Fetch for Folder {
    fn answer(&self, _: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.0.join("latest.json")).map_err(|e| e.to_string())
    }

    fn file(&self, url: &str, most: u64, on: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
        let name = url.rsplit('/').next().unwrap_or_default();
        let mut f = std::fs::File::open(self.0.join(name)).map_err(|e| e.to_string())?;
        read_all(&mut f, most, &mut |n| {
            std::thread::sleep(Duration::from_millis(5));
            on(n)
        })
    }
}

/// What went wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// GitHub couldn't be asked which is the newest.
    NoAnswer,
    ShowMode,
    /// It didn't come, or not as it should be.
    NotFetched,
    /// It came, and was gone again: a virus scanner does that.
    TakenAway,
    /// Windows wouldn't start it; why, in its own words.
    NotStarted(String),
}

impl Trouble {
    pub fn words(&self, version: &str) -> String {
        match self {
            Trouble::NoAnswer => "Couldn't reach GitHub. Kickline tries again later.".into(),
            Trouble::ShowMode => SHOW_MODE.into(),
            Trouble::NotFetched => format!("Couldn't fetch {version}. Kickline tries again later."),
            Trouble::TakenAway => format!("{version} was fetched, and then the file was gone. A virus scanner may have taken it."),
            // ("The file contains a virus. (os error 225)": the number is in the log.)
            Trouble::NotStarted(why) => format!("Windows didn't start {version}. It says: \"{}\"", why.split(" (os error").next().unwrap_or(why)),
        }
    }

    /// This computer won't have it: it is no use fetching it again.
    pub fn refused(&self) -> bool {
        matches!(self, Trouble::TakenAway | Trouble::NotStarted(_))
    }
}

/// Kept between starts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    how: How,
    /// When GitHub last answered (seconds since 1970).
    looked: u64,
    newest: Option<Release>,
    /// The version whose notice was put away.
    passed: String,
    /// The newest of `news()` that has been shown.
    shown: String,
    /// The version this computer wouldn't have, and what happened. It isn't fetched again by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    refused: Option<(String, Trouble)>,
}

/// What it is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Nothing,
    Looking,
    /// So many bytes of it are here.
    Fetching(u64),
    /// It is here, and its fingerprint is right.
    Here(PathBuf),
    /// Its installer is being started,
    Starting,
    /// and runs since then: it waits for Kickline to be gone.
    Started(u64),
}

/// What the window sees of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub how: How,
    pub looked: u64,
    /// A newer version than this one.
    pub newer: Option<Release>,
    /// Its notice was put away.
    pub passed: bool,
    pub doing: Doing,
    pub trouble: Option<Trouble>,
    /// What is new hasn't been shown yet: which version. (Not on the very first start: then all of it is.)
    pub news_for: Option<String>,
}

pub enum Ask {
    /// "Look now".
    Look,
    /// Fetch it now, whatever is chosen: he asked for it. (If it is here, it is only looked at once more.)
    Get,
    /// Start the installer of what is here, before Kickline closes: a virus scanner may keep it shut. `done`: told when it runs, or won't.
    Start { open_after: bool, done: Option<Sender<()>> },
    How(How),
    /// The notice was put away.
    Pass,
    NewsShown,
}

/// What may be done just now, told by the window.
#[derive(Default)]
pub struct May {
    /// No music, no recording: it may look by itself, and fetch.
    pub quiet: AtomicBool,
    pub show_mode: AtomicBool,
}

pub struct Handle {
    pub shown: Arc<Mutex<Shown>>,
    pub may: Arc<May>,
    ask: Sender<Ask>,
}

impl Handle {
    /// For tests: with nobody behind it.
    #[cfg(test)]
    pub fn to_nobody() -> Handle {
        Handle { shown: Default::default(), may: Default::default(), ask: std::sync::mpsc::channel().0 }
    }

    pub fn ask(&self, a: Ask) {
        // (What he presses has begun as soon as he presses it.)
        if let (Ask::Get | Ask::Start { .. }, Ok(mut s)) = (&a, self.shown.lock()) {
            s.doing = if matches!(a, Ask::Get) { Doing::Fetching(0) } else { Doing::Starting };
            s.trouble = None;
        }
        let _ = self.ask.send(a);
    }

    /// Kickline is closed: its installer starts, or won't.
    pub fn start_and_wait(&self) {
        let (done, is_done) = std::sync::mpsc::channel();
        self.ask(Ask::Start { open_after: false, done: Some(done) });
        let _ = is_done.recv_timeout(Duration::from_secs(30));
    }

    pub fn shown(&self) -> Shown {
        self.shown.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// Start a file; true: Kickline opens again after.
type Start = Box<dyn Fn(&Path, bool) -> std::io::Result<()> + Send>;

struct Updates {
    data: PathBuf,
    fetch: Box<dyn Fetch>,
    start: Start,
    system: System,
    /// What this Kickline is.
    version: String,
    memory: Memory,
    doing: Doing,
    trouble: Option<Trouble>,
    /// GitHub has answered since Kickline was opened.
    has_looked: bool,
    /// After trouble: not before this time.
    not_before: u64,
    out: Arc<Mutex<Shown>>,
    may: Arc<May>,
}

pub const SHOW_MODE: &str = "Show mode is on, so nothing is fetched.";
/// An installer waits this long for Kickline to be gone, and some more (seconds).
const WAITS: u64 = 60;

/// `first_start`: Kickline has never run on this computer.
pub fn start(first_start: bool, show_mode: bool) -> Handle {
    let fetch: Box<dyn Fetch> = match std::env::var_os("KICKLINE_UPDATES") {
        Some(f) => Box::new(Folder(f.into())),
        None => Box::new(Web::new()),
    };
    // (For the guide's pictures, which are taken on Linux.)
    let system = if std::env::var_os("KICKLINE_UPDATES").is_some() && System::here() == System::Other { System::Windows } else { System::here() };
    let u = Updates::new(crate::paths::data_dir(), fetch, system, VERSION, first_start);
    u.may.show_mode.store(show_mode, Ordering::Relaxed);
    let (shown, may) = (u.out.clone(), u.may.clone());
    let (ask, asks) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("updates".into()).spawn(move || run(u, asks));
    Handle { shown, may, ask }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn run(mut u: Updates, asks: Receiver<Ask>) {
    // (The window and the music first.)
    let mut wait = Duration::from_secs(8);
    loop {
        match asks.recv_timeout(wait) {
            Ok(a) => u.asked(a, now()),
            Err(RecvTimeoutError::Timeout) => u.by_itself(now()),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        wait = Duration::from_secs(20);
    }
}

impl Updates {
    fn new(data: PathBuf, fetch: Box<dyn Fetch>, system: System, version: &str, first_start: bool) -> Updates {
        let memory: Memory = std::fs::read(data.join("updates.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut u = Updates { data, fetch, start: Box::new(start_installer), system, version: version.into(), memory, doing: Doing::Nothing, trouble: None, has_looked: false, not_before: 0, out: Default::default(), may: Default::default() };
        if first_start && u.memory.shown.is_empty() {
            u.memory.shown = newest_news();
            u.remember();
        }
        u.look_at_what_is_here();
        u.trouble = u.refused();
        u.show();
        u
    }

    fn folder(&self) -> PathBuf {
        self.data.join("updates")
    }

    fn newer(&self) -> Option<&Release> {
        self.memory.newest.as_ref().filter(|r| is_newer(&r.version, &self.version))
    }

    /// What happened to the newest, if this computer wouldn't have it.
    fn refused(&self) -> Option<Trouble> {
        self.newer().zip(self.memory.refused.as_ref()).filter(|(r, (version, _))| r.version == *version).map(|(_, (_, trouble))| trouble.clone())
    }

    /// This computer won't have it: said until there is another, and it isn't fetched again by itself.
    fn refuse(&mut self, trouble: Trouble) {
        let version = self.newer().map_or(String::new(), |r| r.version.clone());
        crate::log::warn("updates", trouble.words(&version));
        self.memory.refused = Some((version, trouble.clone()));
        self.remember();
        // (The file is no use here.)
        let _ = std::fs::remove_dir_all(self.folder());
        (self.doing, self.trouble) = (Doing::Nothing, Some(trouble));
    }

    fn remember(&self) {
        let file = self.data.join("updates.json");
        let written = serde_json::to_vec_pretty(&self.memory).map_err(std::io::Error::other).and_then(|b| crate::paths::write_whole(&file, &b));
        crate::settings::went(&file, written);
    }

    fn show(&self) {
        // (Worked out first: the window waits for this lock.)
        let newest = newest_news();
        let new = Shown {
            how: self.memory.how,
            looked: self.memory.looked,
            newer: self.newer().cloned(),
            passed: self.newer().is_some_and(|r| r.version == self.memory.passed),
            doing: self.doing.clone(),
            trouble: self.trouble.clone(),
            news_for: (self.memory.shown != newest && !newest.is_empty()).then_some(newest),
        };
        if let Ok(mut s) = self.out.lock() {
            *s = new;
        }
    }

    /// A file fetched earlier, for a version that is still newer; what is left of others goes.
    fn look_at_what_is_here(&mut self) {
        let wanted = self.newer().and_then(|r| Some((self.folder().join(self.system.file(&r.version)?), r.file.clone()?.2)));
        for f in std::fs::read_dir(self.folder()).into_iter().flatten().flatten().map(|f| f.path()) {
            if wanted.as_ref().is_none_or(|w| w.0 != f) {
                let _ = std::fs::remove_file(f);
            }
        }
        self.doing = match wanted.filter(|(f, print)| is_right(f, print)) {
            Some((f, _)) => Doing::Here(f),
            None => Doing::Nothing,
        };
    }

    fn asked(&mut self, a: Ask, now: u64) {
        match a {
            Ask::Look => self.look(now),
            Ask::Get => self.get(now),
            Ask::Start { open_after, done } => {
                self.start(open_after, now);
                self.show();
                if let Some(d) = done {
                    let _ = d.send(());
                }
            }
            Ask::How(h) => {
                self.memory.how = h;
                self.not_before = 0;
                self.remember();
            }
            Ask::Pass => {
                self.memory.passed = self.newer().map_or(String::new(), |r| r.version.clone());
                self.remember();
            }
            Ask::NewsShown => {
                self.memory.shown = newest_news();
                self.remember();
            }
        }
        self.show();
    }

    /// What it does without being asked, while there is no set to disturb.
    fn by_itself(&mut self, now: u64) {
        // (Kickline stayed open after all, because a set began: its installer has given up by now.)
        if let Doing::Started(at) = self.doing {
            if now < at + WAITS {
                return;
            }
            self.look_at_what_is_here();
            self.show();
        }
        if self.memory.how == How::Never || !self.may.quiet.load(Ordering::Relaxed) || self.may.show_mode.load(Ordering::Relaxed) || now < self.not_before {
            return;
        }
        // (A clock that was put back mustn't keep it from looking.)
        let due = !self.has_looked || self.memory.looked > now || now - self.memory.looked >= HOUR;
        if due {
            self.look(now);
        }
        if self.memory.how == How::Itself && self.trouble.is_none() && !matches!(self.doing, Doing::Here(_)) && self.newer().is_some_and(|r| r.file.is_some()) {
            self.get(now);
        }
        self.show();
    }

    fn look(&mut self, now: u64) {
        if self.may.show_mode.load(Ordering::Relaxed) {
            self.trouble = Some(Trouble::ShowMode);
            return;
        }
        let was = std::mem::replace(&mut self.doing, Doing::Looking);
        self.trouble = None;
        self.show();
        match self.fetch.answer(LATEST).and_then(|b| read_release(&b, self.system)) {
            Ok(r) => {
                if is_newer(&r.version, &self.version) && self.memory.newest.as_ref().is_none_or(|n| n.version != r.version) {
                    crate::log::info("updates", format!("Kickline {} is out", r.version));
                }
                self.has_looked = true;
                self.memory.looked = now;
                self.memory.newest = Some(r);
                self.remember();
                self.look_at_what_is_here();
                self.trouble = self.refused();
            }
            Err(e) => {
                crate::log::warn("updates", format!("looking for a new version: {e}"));
                (self.doing, self.trouble, self.not_before) = (was, Some(Trouble::NoAnswer), now + HOUR);
            }
        }
    }

    /// (Asked for or not, it stops when a set begins.)
    fn get(&mut self, now: u64) {
        if self.may.show_mode.load(Ordering::Relaxed) {
            self.trouble = Some(Trouble::ShowMode);
            return;
        }
        let Some((r, (url, size, print))) = self.newer().and_then(|r| Some((r.clone(), r.file.clone()?))) else { return };
        let Some(name) = self.system.file(&r.version) else { return };
        self.trouble = None;
        let to = self.folder().join(&name);
        if is_right(&to, &print) {
            self.doing = Doing::Here(to);
            return;
        }
        self.doing = Doing::Fetching(0);
        self.show();
        let (out, may) = (self.out.clone(), self.may.clone());
        let got = self.fetch.file(&url, size, &mut |n| {
            if let Ok(mut s) = out.lock() {
                s.doing = Doing::Fetching(n);
            }
            !may.show_mode.load(Ordering::Relaxed) && may.quiet.load(Ordering::Relaxed)
        });
        self.doing = Doing::Nothing;
        let kept = got.and_then(|b| {
            if b.len() as u64 != size || fingerprint(&b) != print {
                return Err("its fingerprint isn't right: thrown away".to_string());
            }
            std::fs::create_dir_all(self.folder()).and_then(|()| crate::paths::write_whole(&to, &b)).map_err(|e| e.to_string())
        });
        match kept {
            // (Read once more, from the disk.)
            Ok(()) if !is_right(&to, &print) => self.refuse(Trouble::TakenAway),
            Ok(()) => {
                crate::log::info("updates", format!("Kickline {} is here", r.version));
                self.doing = Doing::Here(to);
                if self.memory.refused.take().is_some() {
                    self.remember();
                }
            }
            // (A set began: another time.)
            Err(e) if e == STOPPED => {}
            Err(e) => {
                crate::log::warn("updates", format!("fetching {}: {e}", r.version));
                (self.trouble, self.not_before) = (Some(Trouble::NotFetched), now + HOUR);
            }
        }
    }

    /// Kickline is about to close, or has just been closed.
    fn start(&mut self, open_after: bool, now: u64) {
        let Doing::Here(f) = self.doing.clone() else { return };
        // (Once more: it may have been lying there for days.)
        if !self.newer().and_then(|r| r.file.as_ref()).is_some_and(|(_, _, print)| is_right(&f, print)) {
            self.refuse(Trouble::TakenAway);
            return;
        }
        crate::log::info("updates", format!("putting in {}", f.display()));
        match (self.start)(&f, open_after) {
            Ok(()) => self.doing = Doing::Started(now),
            Err(e) => {
                crate::log::warn("updates", format!("its installer didn't start: {e}"));
                self.refuse(Trouble::NotStarted(e.to_string()));
            }
        }
    }
}

fn newest_news() -> String {
    news().first().map(|n| n.version.clone()).unwrap_or_default()
}

fn fingerprint(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}

fn is_right(file: &Path, print: &str) -> bool {
    std::fs::read(file).is_ok_and(|b| fingerprint(&b) == print)
}

/// Whether Kickline can put a new version in the place of this one, and quietly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Can {
    /// Without a question.
    ByItself,
    /// Windows asks first: it was put in for everyone on this computer.
    Asking,
    /// It opens the disk image, and the DJ drags Kickline over.
    ByHand,
    /// It wasn't put in by its installer, or there is none: only the page.
    Page,
}

pub fn can() -> Can {
    match System::here() {
        System::Mac => Can::ByHand,
        System::Windows => {
            let exe = std::env::current_exe().unwrap_or_default();
            let programs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
            by_installer(&exe, exe.with_file_name("unins000.exe").exists(), &programs)
        }
        System::Other if std::env::var_os("KICKLINE_UPDATES").is_some() => Can::ByItself,
        System::Other => Can::Page,
    }
}

fn by_installer(exe: &Path, uninstaller: bool, programs: &[PathBuf]) -> Can {
    match uninstaller {
        false => Can::Page,
        true if programs.iter().any(|p| exe.starts_with(p)) => Can::Asking,
        true => Can::ByItself,
    }
}

/// It waits for Kickline to be gone. `open_after`: he pressed "Update now", so
/// he sees how it goes, and Kickline opens when it is done.
fn start_installer(file: &Path, open_after: bool) -> std::io::Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    std::process::Command::new(file).args(installer_words(open_after)).spawn().map(|_| ())
}

/// (See `packaging/windows/kickline.iss` for the last two.)
fn installer_words(open_after: bool) -> Vec<&'static str> {
    let mut words = vec![if open_after { "/SILENT" } else { "/VERYSILENT" }, "/SUPPRESSMSGBOXES", "/NORESTART", "/ITSELF=1"];
    if open_after {
        words.push("/OPENAFTER=1");
    }
    words
}

/// The computer is being switched off: no time to put anything in.
pub fn switching_off() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetSystemMetrics(which: i32) -> i32;
        }
        const SM_SHUTTINGDOWN: i32 = 0x2000;
        // SAFETY: it only reads a number of the system's.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }
    #[cfg(not(windows))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Pretends to be GitHub.
    #[derive(Clone)]
    struct Pretend {
        json: Arc<Mutex<Result<String, String>>>,
        file: Arc<Mutex<Vec<u8>>>,
        looked: Arc<AtomicUsize>,
        fetched: Arc<AtomicUsize>,
        /// A set begins half way.
        set_begins: Option<Arc<May>>,
    }

    impl Fetch for Pretend {
        fn answer(&self, url: &str) -> Result<Vec<u8>, String> {
            assert_eq!(url, LATEST);
            self.looked.fetch_add(1, Ordering::Relaxed);
            self.json.lock().unwrap().clone().map(String::into_bytes)
        }
        fn file(&self, url: &str, most: u64, on: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
            assert!(url.starts_with(FILES));
            self.fetched.fetch_add(1, Ordering::Relaxed);
            if let Some(m) = &self.set_begins {
                m.quiet.store(false, Ordering::Relaxed);
            }
            read_all(&mut &self.file.lock().unwrap()[..], most, on)
        }
    }

    fn release(version: &str, file: &[u8]) -> String {
        serde_json::json!({
            "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
            "body": format!("## {version}: Cues\n\n- **Cues**: save what plays now. <!-- live cues -->\n"),
            "assets": [
                {"name": format!("Kickline-{version}.dmg"), "size": 3, "digest": format!("sha256:{}", fingerprint(b"mac")), "browser_download_url": format!("{FILES}v{version}/Kickline-{version}.dmg")},
                {"name": format!("Kickline-{version}-Setup.exe"), "size": file.len(), "digest": format!("sha256:{}", fingerprint(file)), "browser_download_url": format!("{FILES}v{version}/Kickline-{version}-Setup.exe")},
            ],
        }).to_string()
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kickline-updates-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const SETUP: &[u8] = b"the new Kickline";

    fn github(version: &str) -> Pretend {
        Pretend { json: Arc::new(Mutex::new(Ok(release(version, SETUP)))), file: Arc::new(Mutex::new(SETUP.to_vec())), looked: Default::default(), fetched: Default::default(), set_begins: None }
    }

    /// Kickline 0.15.4 on Windows, with no music playing.
    fn kickline(d: &Path, web: &Pretend) -> Updates {
        let u = Updates::new(d.into(), Box::new(web.clone()), System::Windows, "0.15.4", false);
        u.may.quiet.store(true, Ordering::Relaxed);
        u
    }

    fn seen(u: &Updates) -> Shown {
        u.out.lock().unwrap().clone()
    }

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn a_new_version_is_said_and_not_fetched_until_he_asks() {
        let (d, web) = (folder("tell"), github("0.15.10"));
        let mut u = kickline(&d, &web);
        assert_eq!(seen(&u).how, How::Tell, "as it comes");
        u.by_itself(NOW);
        let s = seen(&u);
        assert_eq!((s.newer.as_ref().unwrap().version.as_str(), s.doing, s.looked, s.passed), ("0.15.10", Doing::Nothing, NOW, false));
        assert_eq!(s.newer.unwrap().news().unwrap().items[0].what, "Cues");
        assert_eq!(web.fetched.load(Ordering::Relaxed), 0);
        assert!(seen(&kickline(&d, &web)).newer.is_some(), "and it is still known then");
        // Put away, it stays away: until there is another.
        u.asked(Ask::Pass, NOW);
        assert!(seen(&u).passed && seen(&kickline(&d, &web)).passed);
        *web.json.lock().unwrap() = Ok(release("0.16.0", SETUP));
        u.by_itself(NOW + HOUR);
        assert!(!seen(&u).passed);
        // Asked for: it is fetched, and still there the next time.
        u.asked(Ask::Get, NOW);
        let Doing::Here(f) = seen(&u).doing else { panic!("{:?}", seen(&u)) };
        assert_eq!((f.file_name().unwrap().to_str().unwrap(), std::fs::read(&f).unwrap().as_slice()), ("Kickline-0.16.0-Setup.exe", SETUP));
        // Asked for again, it is looked at again, not fetched: unless it has gone since.
        u.asked(Ask::Get, NOW);
        assert_eq!((seen(&u).doing, web.fetched.load(Ordering::Relaxed)), (Doing::Here(f.clone()), 1));
        std::fs::remove_file(&f).unwrap();
        u.asked(Ask::Get, NOW);
        assert_eq!((seen(&u).doing, web.fetched.load(Ordering::Relaxed)), (Doing::Here(f.clone()), 2));
        assert_eq!(seen(&kickline(&d, &web)).doing, Doing::Here(f.clone()));
        // Put in, it is gone.
        let after = Updates::new(d.clone(), Box::new(web), System::Windows, "0.16.0", false);
        assert_eq!((seen(&after).newer, seen(&after).doing, f.exists()), (None, Doing::Nothing, false));
        let _ = std::fs::remove_dir_all(d);
    }

    /// He had it on Automatically, opened Kickline the morning after 0.15.6 came
    /// out, and nothing happened: it had looked the afternoon before, and only
    /// did so every 20 hours.
    #[test]
    fn it_looks_each_time_it_is_opened_and_every_hour() {
        let (d, web) = (folder("opened"), github("0.15.5"));
        let looked = || web.looked.load(Ordering::Relaxed);
        let mut u = kickline(&d, &web);
        u.asked(Ask::How(How::Itself), NOW);
        u.by_itself(NOW);
        assert_eq!(looked(), 1);
        // Another comes out, and Kickline is opened again a few minutes later.
        *web.json.lock().unwrap() = Ok(release("0.15.6", SETUP));
        let mut u = kickline(&d, &web);
        u.by_itself(NOW + 300);
        assert_eq!((looked(), seen(&u).newer.unwrap().version.as_str()), (2, "0.15.6"));
        assert!(matches!(seen(&u).doing, Doing::Here(f) if f.ends_with("Kickline-0.15.6-Setup.exe")), "and it is fetched");
        // Left open, it looks every hour, not every time it could.
        for s in (320..3900).step_by(20) {
            u.by_itself(NOW + s);
        }
        assert_eq!(looked(), 2);
        u.by_itself(NOW + 3900);
        assert_eq!(looked(), 3);
        let _ = std::fs::remove_dir_all(d);
    }

    /// The set comes first: by itself nothing is looked for or fetched while
    /// music plays, in Show mode, or when he said never. One that is under way stops.
    #[test]
    fn nothing_is_done_by_itself_during_a_set() {
        let (d, web) = (folder("set"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::How(How::Itself), NOW);
        let counts = || (web.looked.load(Ordering::Relaxed), web.fetched.load(Ordering::Relaxed));
        u.may.quiet.store(false, Ordering::Relaxed);
        u.by_itself(NOW);
        u.may.quiet.store(true, Ordering::Relaxed);
        u.may.show_mode.store(true, Ordering::Relaxed);
        u.by_itself(NOW);
        assert_eq!(counts(), (0, 0));
        u.asked(Ask::Look, NOW);
        u.asked(Ask::Get, NOW);
        assert_eq!((counts(), seen(&u).trouble), ((0, 0), Some(Trouble::ShowMode)), "in Show mode not even when asked");
        u.may.show_mode.store(false, Ordering::Relaxed);
        u.by_itself(NOW);
        assert_eq!(counts(), (1, 1));
        assert!(matches!(seen(&u).doing, Doing::Here(_)), "fetched by itself");
        u.asked(Ask::How(How::Never), NOW);
        u.by_itself(NOW + 10 * HOUR);
        assert_eq!(counts(), (1, 1));
        // Nor does one that he asked for go on once a set has begun.
        let (d, mut web) = (folder("asked"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::Look, NOW);
        web.set_begins = Some(u.may.clone());
        u.fetch = Box::new(web.clone());
        u.asked(Ask::Get, NOW);
        assert_eq!((web.fetched.load(Ordering::Relaxed), seen(&u).doing, seen(&u).trouble), (1, Doing::Nothing, None));
        // A set begins half way: it stops, that is no trouble, and it goes on when the set is over.
        let (d, mut web) = (folder("half"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::How(How::Itself), NOW);
        web.set_begins = Some(u.may.clone());
        u.fetch = Box::new(web.clone());
        u.by_itself(NOW);
        assert_eq!((seen(&u).doing, seen(&u).trouble), (Doing::Nothing, None));
        web.set_begins = None;
        u.fetch = Box::new(web);
        u.may.quiet.store(true, Ordering::Relaxed);
        u.by_itself(NOW + 60);
        assert!(matches!(seen(&u).doing, Doing::Here(_)));
    }

    /// What isn't exactly the file GitHub has is thrown away, and so is one that is changed on the disk.
    #[test]
    fn a_file_with_another_fingerprint_is_never_put_in() {
        let (d, web) = (folder("print"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::Look, NOW);
        *web.file.lock().unwrap() = b"something elseXX".to_vec();
        assert_eq!(web.file.lock().unwrap().len(), SETUP.len());
        u.asked(Ask::Get, NOW);
        assert_eq!(seen(&u).doing, Doing::Nothing);
        assert_eq!(seen(&u).trouble, Some(Trouble::NotFetched));
        assert!(std::fs::read_dir(d.join("updates")).is_ok_and(|mut f| f.next().is_none()) || !d.join("updates").exists());
        *web.file.lock().unwrap() = [SETUP, b" and more"].concat();
        u.asked(Ask::Get, NOW);
        assert_eq!(seen(&u).doing, Doing::Nothing, "longer than it said");
        *web.file.lock().unwrap() = SETUP.to_vec();
        u.asked(Ask::Get, NOW);
        let Doing::Here(f) = seen(&u).doing else { panic!() };
        std::fs::write(&f, b"changed since").unwrap();
        assert_eq!(seen(&kickline(&d, &web)).doing, Doing::Nothing);
        assert!(!is_right(&f, &fingerprint(SETUP)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// A virus scanner takes the file as soon as it is written. Kickline says
    /// so, and doesn't fetch it every hour, with a warning from Windows each time.
    #[cfg(unix)]
    #[test]
    fn what_a_virus_scanner_takes_away_is_fetched_once() {
        let (d, web) = (folder("taken"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::How(How::Itself), NOW);
        u.asked(Ask::Look, NOW);
        // (What is written there is gone at once.)
        std::fs::create_dir_all(d.join("updates")).unwrap();
        std::os::unix::fs::symlink("/dev/null", crate::paths::part_of(&d.join("updates/Kickline-0.15.5-Setup.exe"))).unwrap();
        u.by_itself(NOW);
        assert_eq!((seen(&u).doing, seen(&u).trouble), (Doing::Nothing, Some(Trouble::TakenAway)));
        for k in 1..60 {
            u.by_itself(NOW + k * HOUR);
        }
        let mut u = kickline(&d, &web);
        assert_eq!(seen(&u).trouble, Some(Trouble::TakenAway), "said again the next time");
        u.by_itself(NOW + 9 * HOUR);
        assert_eq!((web.fetched.load(Ordering::Relaxed), seen(&u).trouble), (1, Some(Trouble::TakenAway)));
        // He asks for it himself (and has told the scanner to let it be), or there is another.
        u.asked(Ask::Get, NOW + 9 * HOUR);
        assert!(matches!(seen(&u).doing, Doing::Here(_)) && seen(&u).trouble.is_none());
        assert_eq!(seen(&kickline(&d, &web)).trouble, None);
        let _ = std::fs::remove_dir_all(d);
    }

    /// "Update now" closed Kickline first and started the installer last. One
    /// that Windows won't start would have left him without a Kickline: now it
    /// has to be running before Kickline closes.
    #[test]
    fn he_is_told_when_windows_wont_start_the_new_one() {
        let (d, web) = (folder("shut"), github("0.15.5"));
        let mut u = kickline(&d, &web);
        u.asked(Ask::How(How::Itself), NOW);
        u.by_itself(NOW);
        let Doing::Here(f) = seen(&u).doing else { panic!() };
        u.start = Box::new(|_, _| Err(std::io::Error::other("the file contains a virus")));
        u.asked(Ask::Start { open_after: true, done: None }, NOW);
        let trouble = Some(Trouble::NotStarted("the file contains a virus".into()));
        assert_eq!((seen(&u).doing, seen(&u).trouble), (Doing::Nothing, trouble.clone()), "so Kickline doesn't close");
        let e = Trouble::NotStarted("The file contains a virus. (os error 225)".into());
        assert_eq!(e.words("0.15.5"), "Windows didn't start 0.15.5. It says: \"The file contains a virus.\"");
        // By itself it isn't fetched and started again every time Kickline is closed.
        let mut u = kickline(&d, &web);
        u.by_itself(NOW + 3 * HOUR);
        assert_eq!((seen(&u).doing, seen(&u).trouble, web.fetched.load(Ordering::Relaxed)), (Doing::Nothing, trouble, 1));
        // There is another: that one is fetched, and it starts.
        *web.json.lock().unwrap() = Ok(release("0.15.6", SETUP));
        let started = Arc::new(Mutex::new(Vec::new()));
        let s = started.clone();
        u.start = Box::new(move |f, open_after| {
            s.lock().unwrap().push((f.to_path_buf(), open_after));
            Ok(())
        });
        u.by_itself(NOW + 5 * HOUR);
        let (done, is_done) = std::sync::mpsc::channel();
        u.asked(Ask::Start { open_after: false, done: Some(done) }, NOW + 5 * HOUR);
        let new = f.with_file_name("Kickline-0.15.6-Setup.exe");
        assert_eq!((seen(&u).doing, seen(&u).trouble, is_done.try_recv()), (Doing::Started(NOW + 5 * HOUR), None, Ok(())));
        assert_eq!(*started.lock().unwrap(), [(new.clone(), false)]);
        // Kickline stayed open after all (a set began): its installer gives up, and it is ready for another time.
        u.may.quiet.store(false, Ordering::Relaxed);
        u.by_itself(NOW + 5 * HOUR + 20);
        assert_eq!(seen(&u).doing, Doing::Started(NOW + 5 * HOUR), "it is still waiting");
        u.by_itself(NOW + 5 * HOUR + 70);
        assert_eq!(seen(&u).doing, Doing::Here(new.clone()));
        // Changed on the disk since: it is never started.
        std::fs::write(&new, b"something else").unwrap();
        u.asked(Ask::Start { open_after: true, done: None }, NOW);
        assert_eq!((started.lock().unwrap().len(), seen(&u).trouble), (1, Some(Trouble::TakenAway)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// "Again" after trouble. The window looks before the new attempt has
    /// begun: with the old trouble still there it would give it up.
    #[test]
    fn what_he_presses_begins_at_once() {
        let (ask, _asks) = std::sync::mpsc::channel();
        let h = Handle { shown: Default::default(), may: Default::default(), ask };
        h.shown.lock().unwrap().trouble = Some(Trouble::NotFetched);
        h.ask(Ask::Get);
        assert_eq!((h.shown().doing, h.shown().trouble), (Doing::Fetching(0), None));
        // (And two presses don't start two installers.)
        h.ask(Ask::Start { open_after: true, done: None });
        assert_eq!(h.shown().doing, Doing::Starting);
    }

    #[test]
    fn only_a_release_of_kicklines_own_is_offered() {
        let read = |j: &str| read_release(j.as_bytes(), System::Windows);
        let good = release("0.15.5", SETUP);
        let r = read(&good).unwrap();
        assert_eq!((r.version.as_str(), r.file.as_ref().unwrap().1), ("0.15.5", 16));
        assert_eq!(read_release(good.as_bytes(), System::Mac).unwrap().file.unwrap().1, 3);
        assert_eq!(read_release(good.as_bytes(), System::Other).unwrap().file, None);
        // From another place, without a fingerprint, or absurdly large: said, but not fetched.
        for (from, to) in [(FILES, "https://example.com/"), ("powcomnsw/kickline/releases/download/", "powcomnsw/kickline/releases/download/../"), ("sha256:", "md5:"), ("\"size\":16", "\"size\":999999999999")] {
            assert!(good.contains(from), "{from}");
            assert_eq!(read(&good.replace(from, to)).unwrap().file, None, "{to}");
        }
        for (from, to) in [("\"prerelease\":false", "\"prerelease\":true"), ("v0.15.5\"", "test-next2\""), ("{", "nonsense")] {
            assert!(read(&good.replacen(from, to, 1)).is_err(), "{to}");
        }
        assert!(is_newer("0.15.10", "0.15.9") && is_newer("1.0.0", "0.99.9") && !is_newer("0.15.4", "0.15.4") && !is_newer("0.15.3", "0.15.4") && !is_newer("x", "0.15.4"));
    }

    /// GitHub can't be reached: it says so, and tries again in an hour, not every twenty seconds.
    #[test]
    fn without_the_internet_it_waits_and_tries_again() {
        let (d, web) = (folder("away"), github("0.15.5"));
        *web.json.lock().unwrap() = Err("no such host".into());
        let mut u = kickline(&d, &web);
        for s in 0..10 {
            u.by_itself(NOW + s * 20);
        }
        assert_eq!((web.looked.load(Ordering::Relaxed), seen(&u).trouble), (1, Some(Trouble::NoAnswer)));
        *web.json.lock().unwrap() = Ok(release("0.15.5", SETUP));
        u.by_itself(NOW + HOUR);
        assert!(seen(&u).newer.is_some() && seen(&u).trouble.is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Once after an update, and not to somebody who has never seen Kickline.
    #[test]
    fn what_is_new_is_shown_once() {
        let (d, web) = (folder("news"), github("0.15.4"));
        let mut u = kickline(&d, &web);
        assert_eq!(seen(&u).news_for, Some(newest_news()));
        assert_eq!(seen(&kickline(&d, &web)).news_for, Some(newest_news()), "not seen yet: Kickline was closed first");
        u.asked(Ask::NewsShown, NOW);
        assert_eq!((seen(&u).news_for, seen(&kickline(&d, &web)).news_for), (None, None));
        let d2 = folder("first");
        assert_eq!(seen(&Updates::new(d2.clone(), Box::new(web), System::Windows, "0.15.4", true)).news_for, None);
        for d in [d, d2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The file it is written in: every version has something, in the right order, and goes to a page that is there.
    #[test]
    fn what_is_new_can_be_read() {
        let all = news();
        assert!(all.windows(2).all(|w| is_newer(&w[0].version, &w[1].version)), "the newest first");
        assert!(all.iter().all(|n| !n.items.is_empty() && !n.title.is_empty() && number(&n.version).is_some()));
        assert!(all[1..].iter().all(|n| n.day.split(' ').count() == 3), "only the first may be still to come");
        assert!(!is_newer(VERSION, &all[0].version), "the version has a section of its own");
        let i = &all.iter().find(|n| n.version == "0.15.5").unwrap().items[0];
        assert_eq!((i.what.as_str(), i.page.as_deref(), i.picture.as_deref()), ("Cues", Some("live"), Some("cues")));
        assert!(i.how.starts_with("save what plays now") && !i.how.contains("<!--"));
        for i in all.iter().flat_map(|n| &n.items) {
            assert!(!i.what.is_empty() && !i.how.contains("**"), "{i:?}");
        }
    }

    /// The real GitHub, by hand: `cargo test really_from_github -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn really_from_github() {
        let web = Web::new();
        for system in [System::Windows, System::Mac] {
            let r = read_release(&web.answer(LATEST).unwrap(), system).unwrap();
            let (url, size, print) = r.file.clone().expect("a file with a fingerprint");
            let (from, mut told) = (std::time::Instant::now(), 0);
            let b = web.file(&url, size, &mut |n| { told = n; true }).unwrap();
            assert_eq!((b.len() as u64, told, fingerprint(&b)), (size, size, print));
            println!("{} from {url}: {size} bytes in {:.1} s, and its fingerprint is right", r.version, from.elapsed().as_secs_f32());
        }
        assert!(web.answer("http://api.github.com/").is_err(), "never over a line that isn't secure");
    }

    #[test]
    fn it_knows_how_it_can_be_put_in() {
        let programs = [PathBuf::from("/Program Files")];
        assert_eq!(by_installer(Path::new("/Users/dj/Programs/Kickline/Kickline.exe"), true, &programs), Can::ByItself);
        assert_eq!(by_installer(Path::new("/Program Files/Kickline/Kickline.exe"), true, &programs), Can::Asking);
        assert_eq!(by_installer(Path::new("/Users/dj/Desktop/Kickline.exe"), false, &programs), Can::Page);
        assert_eq!(installer_words(false), ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/ITSELF=1"]);
        assert_eq!(installer_words(true)[..1], ["/SILENT"]);
    }
}
