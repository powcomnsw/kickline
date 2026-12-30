//! The effects library: a list of approved effect files on the internet.
//! Kickline fetches the list, and the small files themselves for previews;
//! an effect is only added, changed or removed when the user says so. All of
//! it happens on a thread of its own, away from the lights and the window.

use crate::fx_folder::{self, Got, Loaded, Record, Watch};
use lumen_core::fx::{file, registry, EffectFile};
use lumen_core::Section;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The `effects` folder of Kickline's own repo: what is merged there is in the library.
pub const BASE: &str = "https://raw.githubusercontent.com/powcomnsw/kickline/main/effects/";
const LIST_BYTES: usize = 256 * 1024;
const CANT_REACH: &str = "Can't reach the library.";
pub const SHOW_MODE: &str = "Show mode is on, so nothing is fetched.";

pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String>;
}

/// The real one.
struct Web(ureq::Agent);

impl Web {
    fn new() -> Web {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).https_only(true).max_redirects(0).tls_config(tls).build();
        Web(config.into())
    }
}

impl Fetch for Web {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let mut r = self.0.get(url).call().map_err(|e| e.to_string())?;
        if r.status().as_u16() != 200 {
            return Err(format!("the library answered {}", r.status()));
        }
        r.body_mut().with_config().limit(max_bytes as u64).read_to_vec().map_err(|e| e.to_string())
    }
}

/// A folder standing in for the library, to try effects before they are
/// published: KICKLINE_LIBRARY=<folder with list.json and the files>.
struct Folder(PathBuf);

impl Fetch for Folder {
    fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let name = url.strip_prefix(BASE).unwrap_or_default();
        std::fs::read(self.0.join(name)).map_err(|e| e.to_string()).and_then(|b| if b.len() <= max_bytes { Ok(b) } else { Err("too big".into()) })
    }
}

/// One line of the library's list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub file: String,
    pub sha256: String,
    #[serde(default)]
    pub added: String,
    pub format: u32,
}

impl Entry {
    /// Nothing in the list may name another place, or fill the screen.
    fn good(&self) -> bool {
        file::is_id(&self.id)
            && self.file == format!("{}.kickfx", self.id)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && (1..=32).contains(&self.name.chars().count())
    }
}

/// The library's list; an entry this Kickline can't read is left out.
fn read_list(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| CANT_REACH.to_string())?;
    if v["format"].as_u64().is_some_and(|f| f > 1) {
        return Err("The library needs a newer Kickline.".into());
    }
    let list = v["effects"].as_array().ok_or(CANT_REACH)?;
    let mut seen = BTreeSet::new();
    Ok(list.iter().filter_map(|e| serde_json::from_value::<Entry>(e.clone()).ok()).filter(|e| e.good() && seen.insert(e.id.clone())).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    New,
    Got,
    Update,
    NeedsNewerKickline,
    /// The user's own file.
    Yours,
}

/// One effect on the library page.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub added: String,
    /// The file itself, once it has been fetched.
    pub effect: Option<Arc<EffectFile>>,
    pub status: Status,
    /// Not on the page last time it was open.
    pub unseen: bool,
    /// Its file in the Effects folder, when it's the user's own.
    pub file: Option<String>,
}

/// Kept between launches, in Kickline's own data folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    check_at_launch: bool,
    seen: BTreeSet<String>,
    list: Vec<Entry>,
    /// When the list was last fetched (seconds since 1970).
    checked: u64,
}

impl Default for Memory {
    fn default() -> Self {
        Memory { check_at_launch: true, seen: BTreeSet::new(), list: Vec::new(), checked: 0 }
    }
}

/// What the window shows.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub items: Vec<Item>,
    /// The library couldn't be reached last time.
    pub trouble: Option<String>,
    /// What came of the last Get, Remove or dropped file.
    pub note: Option<Result<String, String>>,
    /// Files in the Effects folder that weren't loaded, and why.
    pub errors: Vec<(String, String)>,
    pub checked: u64,
    pub check_at_launch: bool,
    /// What it's doing now.
    pub busy: Option<String>,
}

impl Shown {
    pub fn new_ones(&self) -> usize {
        self.items.iter().filter(|i| i.unseen && i.status == Status::New).count()
    }
}

/// The library itself. Everything here takes its time; `start` runs it on a thread.
struct Library {
    /// Documents/Kickline/Effects
    dir: PathBuf,
    /// Kickline's data folder: previews and memory.
    data: PathBuf,
    fetch: Box<dyn Fetch>,
    show_mode: Arc<AtomicBool>,
    memory: Memory,
    previews: BTreeMap<String, (String, Arc<EffectFile>)>,
    /// Previews that couldn't be had this time, by fingerprint.
    passed_over: BTreeSet<String>,
    loaded: Loaded,
    trouble: Option<String>,
    note: Option<Result<String, String>>,
}

impl Library {
    fn new(dir: PathBuf, data: PathBuf, fetch: Box<dyn Fetch>, show_mode: Arc<AtomicBool>) -> Library {
        let memory: Memory = std::fs::read_to_string(data.join("effects.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut l = Library { dir, data, fetch, show_mode, memory, previews: BTreeMap::new(), passed_over: BTreeSet::new(), loaded: Loaded::default(), trouble: None, note: None };
        l.memory.list.retain(Entry::good);
        // Quickly: the lights are waiting to start.
        l.reload(Watch::Later);
        l.previews_from_cache();
        l
    }

    fn remember(&self) {
        if let Ok(t) = serde_json::to_string_pretty(&self.memory) {
            if let Err(e) = fx_folder::put(&self.data.join("effects.json"), t.as_bytes()) {
                crate::log::warn("effects", e);
            }
        }
    }

    fn reload(&mut self, watch: Watch) {
        let l = fx_folder::load(&self.dir, &self.loaded, watch);
        for (f, why) in l.errors.iter().filter(|e| !self.loaded.errors.contains(e)) {
            crate::log::warn("effects", format!("{f}: {why}"));
        }
        self.loaded = l;
    }

    fn cached(&self, id: &str) -> PathBuf {
        self.data.join("effect-previews").join(format!("{id}.kickfx"))
    }

    fn previews_from_cache(&mut self) {
        for e in self.memory.list.clone() {
            if let Some(b) = std::fs::read(self.cached(&e.id)).ok().filter(|b| fx_folder::sha256(b) == e.sha256) {
                self.keep_preview(&e, &b);
            }
        }
    }

    fn keep_preview(&mut self, e: &Entry, bytes: &[u8]) -> Option<Arc<EffectFile>> {
        let f = Arc::new(EffectFile::read(std::str::from_utf8(bytes).ok()?).ok().filter(|f| f.id == e.id)?);
        self.previews.insert(e.id.clone(), (e.sha256.clone(), f.clone()));
        Some(f)
    }

    fn fetch(&self, name: &str, max: usize) -> Result<Vec<u8>, String> {
        if self.show_mode.load(Ordering::Relaxed) {
            return Err(SHOW_MODE.into());
        }
        self.fetch.get(&format!("{BASE}{name}"), max).map_err(|e| {
            crate::log::warn("effects", format!("{name}: {e}"));
            CANT_REACH.to_string()
        })
    }

    /// Fetch the list. On trouble the last good one stays.
    fn check(&mut self, now: u64) {
        match self.fetch("list.json", LIST_BYTES).and_then(|b| read_list(&b)) {
            Ok(list) => {
                self.memory.list = list;
                self.memory.checked = now;
                self.trouble = None;
                self.previews_from_cache();
                self.remember();
            }
            Err(e) => self.trouble = Some(e),
        }
    }

    /// The next listed effect whose file isn't here yet.
    fn preview_wanted(&self) -> Option<Entry> {
        self.memory.list.iter().find(|e| e.format <= file::FORMAT && !self.passed_over.contains(&e.sha256) && self.previews.get(&e.id).is_none_or(|p| p.0 != e.sha256)).cloned()
    }

    /// An entry's file, from the cache or the internet, exactly as listed.
    fn bytes_of(&mut self, e: &Entry) -> Result<Vec<u8>, String> {
        if let Some(b) = std::fs::read(self.cached(&e.id)).ok().filter(|b| fx_folder::sha256(b) == e.sha256) {
            return Ok(b);
        }
        let b = self.fetch(&e.file, file::MAX_BYTES)?;
        if fx_folder::sha256(&b) != e.sha256 {
            return Err(format!("{} isn't the file the library listed, so it wasn't used. Try again in a few minutes.", e.name));
        }
        let _ = std::fs::create_dir_all(self.data.join("effect-previews"));
        let _ = fx_folder::put(&self.cached(&e.id), &b);
        Ok(b)
    }

    /// Get an effect, or its update.
    fn get(&mut self, id: &str) {
        self.note = Some(self.try_get(id));
    }

    fn try_get(&mut self, id: &str) -> Result<String, String> {
        let e = self.memory.list.iter().find(|e| e.id == id).cloned().ok_or("That effect isn't in the library any more.")?;
        if e.format > file::FORMAT {
            return Err(format!("{} needs a newer Kickline.", e.name));
        }
        let bytes = self.bytes_of(&e)?;
        self.keep_preview(&e, &bytes).ok_or_else(|| format!("{} can't be read by this Kickline.", e.name))?;
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Couldn't make the Effects folder: {e}"))?;
        let mut rec = Record::read(&self.dir);
        let to = self.dir.join(&e.file);
        // Anything under that name that isn't known to be the library's is kept aside.
        let known = std::fs::read(&to).is_ok_and(|b| rec.got.get(id).is_some_and(|g| g.sha256 == fx_folder::sha256(&b)));
        if to.exists() && !known {
            fx_folder::set_aside(&to)?;
        }
        let had = rec.got.contains_key(id);
        fx_folder::put(&to, &bytes)?;
        rec.got.insert(id.to_string(), Got { version: e.version, sha256: e.sha256.clone() });
        rec.write(&self.dir)?;
        self.reload(Watch::Now);
        Ok(if had { format!("{} is up to date.", e.name) } else { format!("Got {}. It's in the effect browser now.", e.name) })
    }

    /// Take away an effect that came from the library.
    fn remove(&mut self, id: &str) {
        if self.show_mode.load(Ordering::Relaxed) {
            self.note = Some(Err("Show mode is on, so nothing is removed.".into()));
            return;
        }
        let mut rec = Record::read(&self.dir);
        let name = registry::all().iter().find(|e| e.id == id).map_or(id.to_string(), |e| e.name.clone());
        if !self.loaded.from_library.iter().any(|x| x == id) {
            // The user's own: out of the way, not gone.
            if let Some((f, _)) = self.loaded.files.iter().find(|(_, i)| *i == id) {
                self.note = Some(fx_folder::set_aside(&self.dir.join(f)).map(|kept| format!("Removed {name}. Its file is still in your Effects folder, as {kept}.")));
                self.reload(Watch::Now);
            }
            return;
        }
        if rec.got.remove(id).is_none() {
            return;
        }
        let r = std::fs::remove_file(self.dir.join(format!("{id}.kickfx"))).map_err(|e| format!("Couldn't remove {name}: {e}")).and_then(|_| rec.write(&self.dir));
        self.note = Some(r.map(|_| format!("Removed {name}. Clips that use it stay dark until you get it again.")));
        self.reload(Watch::Now);
    }

    fn import(&mut self, file: &Path) {
        let _ = std::fs::create_dir_all(&self.dir);
        let f = file.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.note = Some(fx_folder::import(&self.dir, file).map_err(|e| format!("{f}: {e}")));
        self.reload(Watch::Now);
    }

    /// Save an effect made in the maker.
    fn save(&mut self, text: &str, strobes: bool) -> Result<(), String> {
        let _ = std::fs::create_dir_all(&self.dir);
        let name = fx_folder::save_made(&self.dir, &self.loaded, text, strobes)?;
        self.note = Some(Ok(format!("Saved {name}. It's in the effect browser, marked Yours.")));
        self.reload(Watch::Now);
        Ok(())
    }

    /// Everything on the page now has been seen.
    fn saw(&mut self) {
        let ids: BTreeSet<String> = self.memory.list.iter().map(|e| e.id.clone()).collect();
        if ids != self.memory.seen {
            self.memory.seen = ids;
            self.remember();
        }
    }

    fn shown(&self) -> Shown {
        let rec = Record::read(&self.dir);
        let have: BTreeMap<String, Arc<EffectFile>> = registry::all().into_iter().map(|e| (e.id.clone(), e)).collect();
        let ours = |id: &str| self.loaded.from_library.iter().any(|x| x == id);
        let mut items: Vec<Item> = self
            .memory
            .list
            .iter()
            .map(|e| {
                let status = if ours(&e.id) {
                    if rec.got.get(&e.id).is_some_and(|g| g.version < e.version) && e.format <= file::FORMAT { Status::Update } else { Status::Got }
                } else if e.format > file::FORMAT {
                    Status::NeedsNewerKickline
                } else {
                    Status::New
                };
                Item {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    version: e.version,
                    added: e.added.clone(),
                    effect: self.previews.get(&e.id).map(|p| p.1.clone()).or_else(|| have.get(&e.id).filter(|_| ours(&e.id)).cloned()),
                    status,
                    unseen: !self.memory.seen.contains(&e.id),
                    file: None,
                }
            })
            .collect();
        // Newest first, then by name.
        items.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.name.cmp(&b.name)));
        // Then what's here but not in the list: the user's own, and any the library has dropped.
        for e in registry::all() {
            let listed = ours(&e.id) && self.memory.list.iter().any(|l| l.id == e.id);
            if !listed {
                let status = if ours(&e.id) { Status::Got } else { Status::Yours };
                items.push(Item { id: e.id.clone(), name: e.name.clone(), version: e.version, added: String::new(), effect: Some(e.clone()), status, unseen: false, file: self.loaded.files.iter().find(|(_, id)| **id == e.id).map(|(f, _)| f.clone()) });
            }
        }
        Shown {
            items,
            trouble: self.trouble.clone(),
            note: self.note.clone(),
            errors: self.loaded.errors.clone(),
            checked: self.memory.checked,
            check_at_launch: self.memory.check_at_launch,
            busy: None,
        }
    }
}

/// What the window can ask for.
#[derive(Clone, Debug)]
pub enum Ask {
    /// The page was opened, or "Check again": the list, then the previews.
    Open,
    Get(String),
    Remove(String),
    Import(PathBuf),
    /// An effect from the maker: its file, and whether it strobes.
    /// Answered once it's saved and playable, or with why it couldn't be.
    Save(String, bool, Sender<Result<(), String>>),
    /// The page was left.
    Saw,
    CheckAtLaunch(bool),
    ForgetNote,
}

/// The window's end of it.
pub struct Handle {
    pub shown: Arc<Mutex<Shown>>,
    show_mode: Arc<AtomicBool>,
    ask: Sender<Ask>,
}

impl Handle {
    /// For tests: with nobody behind it.
    #[cfg(test)]
    pub fn to_nobody() -> Handle {
        Handle { shown: Default::default(), show_mode: Default::default(), ask: std::sync::mpsc::channel().0 }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
    pub fn set_show_mode(&self, on: bool) {
        self.show_mode.store(on, Ordering::Relaxed);
    }
    pub fn in_show_mode(&self) -> bool {
        self.show_mode.load(Ordering::Relaxed)
    }
    pub fn shown(&self) -> Shown {
        self.shown.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Load the Effects folder (so the show has its effects from the first tick),
/// then look after the library in the background.
pub fn start(show_mode: bool) -> Handle {
    let fetch: Box<dyn Fetch> = match std::env::var_os("KICKLINE_LIBRARY") {
        Some(f) => Box::new(Folder(f.into())),
        None => Box::new(Web::new()),
    };
    start_with(crate::paths::effects_dir(), crate::paths::data_dir(), fetch, show_mode)
}

fn start_with(dir: PathBuf, data: PathBuf, fetch: Box<dyn Fetch>, show_mode: bool) -> Handle {
    let show_mode = Arc::new(AtomicBool::new(show_mode));
    let lib = Library::new(dir, data, fetch, show_mode.clone());
    let shown = Arc::new(Mutex::new(lib.shown()));
    let (ask, asks) = std::sync::mpsc::channel();
    let out = shown.clone();
    let _ = std::thread::Builder::new().name("effects-library".into()).spawn(move || run(lib, asks, out));
    Handle { shown, show_mode, ask }
}

fn run(mut lib: Library, asks: Receiver<Ask>, out: Arc<Mutex<Shown>>) {
    let show = |lib: &Library, busy: Option<String>| {
        // Worked out first (it reads the disk): the window waits for this lock.
        let new = Shown { busy, ..lib.shown() };
        if let Ok(mut s) = out.lock() {
            *s = new;
        }
    };
    if lib.loaded.unwatched {
        lib.reload(Watch::Now);
        show(&lib, None);
    }
    if lib.memory.check_at_launch && !lib.show_mode.load(Ordering::Relaxed) {
        lib.check(now());
        show(&lib, None);
    }
    let mut folder = fx_folder::signature(&lib.dir);
    let mut changing = None;
    // Previews still to fetch: one at a time, so a Get never waits for all of them.
    let mut previews = false;
    loop {
        let wait = if previews { Duration::ZERO } else { Duration::from_secs(2) };
        match asks.recv_timeout(wait) {
            Ok(a) => {
                match a {
                    Ask::Open => {
                        show(&lib, Some("Looking for new effects…".into()));
                        lib.check(now());
                        lib.passed_over.clear();
                        previews = lib.trouble.is_none();
                    }
                    Ask::Get(id) => {
                        show(&lib, Some("Getting it…".into()));
                        lib.get(&id);
                    }
                    Ask::Remove(id) => lib.remove(&id),
                    Ask::Import(p) => lib.import(&p),
                    Ask::Save(text, strobes, answer) => {
                        let r = lib.save(&text, strobes);
                        if let Err(e) = &r {
                            crate::log::warn("effects", format!("saving: {e}"));
                        }
                        show(&lib, None);
                        let _ = answer.send(r);
                    }
                    Ask::Saw => lib.saw(),
                    Ask::CheckAtLaunch(on) => {
                        lib.memory.check_at_launch = on;
                        lib.remember();
                    }
                    Ask::ForgetNote => lib.note = None,
                }
                folder = fx_folder::signature(&lib.dir);
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) if previews => match lib.preview_wanted() {
                Some(e) => match lib.bytes_of(&e) {
                    Ok(b) if lib.keep_preview(&e, &b).is_some() => {}
                    // One that can't be shown is passed over; with no answer at all, stop.
                    r => {
                        previews = r != Err(CANT_REACH.to_string()) && r != Err(SHOW_MODE.to_string());
                        lib.passed_over.insert(e.sha256.clone());
                    }
                },
                None => previews = false,
            },
            Err(RecvTimeoutError::Timeout) => {
                // A file put in the folder by hand turns up by itself, once it has
                // stopped changing. Not during a show: nothing may go dark by itself.
                let s = fx_folder::signature(&lib.dir);
                if s == folder || lib.show_mode.load(Ordering::Relaxed) {
                    changing = None;
                    continue;
                }
                if changing.as_ref() != Some(&s) {
                    changing = Some(s);
                    continue;
                }
                folder = s;
                changing = None;
                lib.reload(Watch::Now);
            }
        }
        show(&lib, None);
    }
}

/// What the page is narrowed down to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    All,
    New,
    Got,
    Updates,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub which: Which,
    pub part: Option<Section>,
    pub no_strobe: bool,
}

impl Which {
    pub const ALL: [(Which, &'static str); 4] = [(Which::All, "All"), (Which::New, "New"), (Which::Got, "Got"), (Which::Updates, "Updates")];

    pub fn holds(self, s: Status) -> bool {
        match self {
            Which::All => true,
            Which::New => s == Status::New,
            Which::Got => matches!(s, Status::Got | Status::Update | Status::Yours),
            Which::Updates => s == Status::Update,
        }
    }
}

/// The effects to show, in the order they come.
pub fn visible<'a>(items: &'a [Item], query: &str, f: &Filter) -> Vec<&'a Item> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
    items
        .iter()
        .filter(|i| f.which.holds(i.status))
        .filter(|i| {
            let mut text = format!("{} ", i.name);
            if let Some(e) = &i.effect {
                text += &e.about;
                Section::ALL.iter().filter(|s| e.tags.suits(**s)).for_each(|s| text = format!("{text} {}", s.name()));
                text += if e.tags.strobe { " strobe" } else { "" };
            }
            let text = text.to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        // What an effect suits is only known once its file is here.
        .filter(|i| f.part.is_none_or(|p| i.effect.as_ref().is_some_and(|e| e.tags.suits(p))))
        .filter(|i| !f.no_strobe || i.effect.as_ref().is_some_and(|e| !e.tags.strobe))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx_folder::testing::*;
    use lumen_core::fx::State;
    use std::collections::HashMap;

    /// A pretend internet.
    #[derive(Clone, Default)]
    struct Pretend(Arc<Mutex<(HashMap<String, Vec<u8>>, Vec<String>)>>);
    impl Pretend {
        fn put(&self, name: &str, b: &[u8]) {
            self.0.lock().unwrap().0.insert(format!("{BASE}{name}"), b.to_vec());
        }
        fn unplug(&self) {
            self.0.lock().unwrap().0.clear();
        }
        fn asked(&self) -> usize {
            self.0.lock().unwrap().1.len()
        }
        fn list(&self, texts: &[&str]) {
            let v: Vec<serde_json::Value> = texts
                .iter()
                .map(|t| {
                    let e = EffectFile::read(t).unwrap();
                    self.put(&format!("{}.kickfx", e.id), t.as_bytes());
                    serde_json::json!({"id": e.id, "name": e.name, "version": e.version, "file": format!("{}.kickfx", e.id), "sha256": fx_folder::sha256(t.as_bytes()), "bytes": 1, "added": "2026-12-23", "format": 1})
                })
                .collect();
            self.put("list.json", serde_json::json!({"format": 1, "effects": v}).to_string().as_bytes());
        }
    }
    impl Fetch for Pretend {
        fn get(&self, url: &str, max: usize) -> Result<Vec<u8>, String> {
            let mut g = self.0.lock().unwrap();
            g.1.push(url.to_string());
            g.0.get(url).filter(|b| b.len() <= max).cloned().ok_or("no answer".into())
        }
    }
    fn library(d: &Scratch, web: &Pretend) -> Library {
        let (dir, data) = (d.0.join("Effects"), d.0.join("data"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        Library::new(dir, data, Box::new(web.clone()), Default::default())
    }
    fn status(l: &Library, id: &str) -> Status {
        l.shown().items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("no {id}")).status
    }
    fn files(l: &Library) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&l.dir).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    }

    #[test]
    fn get_update_and_remove() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES, FIRE]);
        let mut l = library(&d, &web);
        l.check(5);
        assert_eq!((status(&l, "ripples"), l.shown().new_ones(), l.shown().checked), (Status::New, 2, 5));
        assert!(files(&l).is_empty(), "looking adds nothing");
        l.get("ripples");
        assert!(l.note.as_ref().unwrap().is_ok(), "{:?}", l.note);
        assert_eq!(status(&l, "ripples"), Status::Got);
        assert!(registry::ready("ripples").is_some() && registry::ready("fire").is_none());
        // A new version is offered, and only taken when asked for.
        web.list(&[&RIPPLES.replace("\"version\": 1", "\"version\": 2"), FIRE]);
        l.check(6);
        assert_eq!(status(&l, "ripples"), Status::Update);
        assert_eq!(registry::ready("ripples").unwrap().version, 1);
        l.get("ripples");
        assert_eq!((status(&l, "ripples"), registry::ready("ripples").unwrap().version), (Status::Got, 2));
        // It is all still so next time, with no internet.
        web.unplug();
        l.saw();
        let mut l = library(&d, &web);
        assert_eq!((status(&l, "ripples"), status(&l, "fire"), l.shown().new_ones()), (Status::Got, Status::New, 0));
        l.remove("ripples");
        assert!(matches!(registry::get("ripples"), State::Missing));
        assert_eq!(files(&l), ["library.json"]);
    }

    #[test]
    fn a_changed_file_is_refused() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES]);
        web.put("ripples.kickfx", FIRE.as_bytes());
        let mut l = library(&d, &web);
        l.check(1);
        l.get("ripples");
        assert!(l.note.as_ref().unwrap().as_ref().unwrap_err().contains("isn't the file"));
        assert!(files(&l).is_empty() && !l.cached("ripples").exists());
    }

    #[test]
    fn a_login_page_or_no_answer_changes_nothing() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES, FIRE]);
        let mut l = library(&d, &web);
        l.check(1);
        l.get("fire");
        for page in ["<html>Welcome to the venue's Wi-Fi</html>", "{}", "[]", "{\"effects\": 3}"] {
            web.put("list.json", page.as_bytes());
            l.check(2);
            assert_eq!(l.shown().trouble.as_deref(), Some(CANT_REACH), "{page}");
            assert_eq!((l.shown().items.len(), l.shown().checked), (2, 1));
        }
        web.unplug();
        l.check(3);
        l.get("ripples");
        assert_eq!(l.note, Some(Err(CANT_REACH.into())));
        assert!(registry::ready("fire").is_some());
        assert_eq!(files(&l), ["fire.kickfx", "library.json"]);
    }

    #[test]
    fn the_list_cannot_name_other_places() {
        let sha = "a".repeat(64);
        let e = |id: &str, file: &str, sha: &str| serde_json::json!({"id": id, "name": "x", "version": 1, "file": file, "sha256": sha, "format": 1});
        let l = serde_json::json!({"format": 1, "effects": [
            e("ok", "ok.kickfx", &sha), e("ok", "ok.kickfx", &sha), e("../up", "../up.kickfx", &sha), e("a", "b.kickfx", &sha),
            e("c", "https://else.where/c.kickfx", &sha), e("d", "d.kickfx", "zz"), {"id": 7}
        ]});
        assert_eq!(read_list(l.to_string().as_bytes()).unwrap().iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ok"]);
        assert!(read_list(br#"{"format": 2, "effects": []}"#).unwrap_err().contains("newer Kickline"));
    }

    #[test]
    fn show_mode_fetches_nothing() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES]);
        let mut l = library(&d, &web);
        l.check(1);
        l.show_mode.store(true, Ordering::Relaxed);
        let before = web.asked();
        l.check(2);
        l.get("ripples");
        assert_eq!(web.asked(), before);
        assert_eq!(l.note, Some(Err(SHOW_MODE.into())));
        // One that is already on this Mac can be got, and nothing can be taken away.
        l.show_mode.store(false, Ordering::Relaxed);
        l.get("ripples");
        l.remove("ripples");
        l.show_mode.store(true, Ordering::Relaxed);
        let before = web.asked();
        l.get("ripples");
        assert!(l.note.as_ref().unwrap().is_ok());
        l.remove("ripples");
        assert!(registry::ready("ripples").is_some());
        assert_eq!(web.asked(), before);
    }

    #[test]
    fn one_bad_preview_doesnt_stop_the_others() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[FIRE, RIPPLES]);
        web.put("fire.kickfx", b"not what was listed");
        std::fs::create_dir_all(d.0.join("data")).unwrap();
        let h = start_with(d.0.join("Effects"), d.0.join("data"), Box::new(web.clone()), false);
        h.ask(Ask::Open);
        for _ in 0..200 {
            if h.shown().items.iter().any(|i| i.id == "ripples" && i.effect.is_some()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{:?}", h.shown());
    }

    #[test]
    fn the_users_own_file_is_never_written_over() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES]);
        let mut l = library(&d, &web);
        let mine = RIPPLES.replace("\"Ripples\"", "\"Mine\"");
        save(&l.dir, "ripples.kickfx", &mine);
        l.reload(Watch::Now);
        l.check(1);
        let own = l.shown().items.iter().any(|i| i.status == Status::Yours && i.name == "Mine");
        assert!(own);
        l.get("ripples");
        assert_eq!(std::fs::read_to_string(l.dir.join("ripples.kickfx.old")).unwrap(), mine);
        assert_eq!(registry::ready("ripples").unwrap().name, "Ripples");
        // One got from the library and then changed by hand is the user's own from then on.
        save(&l.dir, "ripples.kickfx", &RIPPLES.replace("\"Ripples\"", "\"Edited\""));
        l.get("ripples");
        assert!(l.dir.join("ripples.kickfx.old.2").exists());
    }

    #[test]
    fn removing_the_users_own_keeps_its_file() {
        let (d, web) = (scratch(), Pretend::default());
        let mut l = library(&d, &web);
        l.save(RIPPLES, false).unwrap();
        assert_eq!(l.shown().items[0].file.as_deref(), Some("ripples.kickfx"));
        l.show_mode.store(true, Ordering::Relaxed);
        l.remove("ripples");
        assert!(registry::ready("ripples").is_some());
        l.show_mode.store(false, Ordering::Relaxed);
        l.remove("ripples");
        assert!(registry::ready("ripples").is_none());
        assert_eq!(std::fs::read_to_string(l.dir.join("ripples.kickfx.old")).unwrap(), RIPPLES);
    }

    #[test]
    fn an_effect_for_a_newer_kickline_is_listed_but_cannot_be_got() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES]);
        let mut l = library(&d, &web);
        l.check(1);
        l.memory.list[0].format = 9;
        assert_eq!(status(&l, "ripples"), Status::NeedsNewerKickline);
        assert!(l.preview_wanted().is_none());
        l.get("ripples");
        assert!(l.note.as_ref().unwrap().as_ref().unwrap_err().contains("newer Kickline"));
    }

    #[test]
    fn the_thread_looks_fetches_previews_and_sees_files_put_in_the_folder() {
        let (d, web) = (scratch(), Pretend::default());
        web.list(&[RIPPLES, FIRE]);
        let dir = d.0.join("Effects");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(d.0.join("data")).unwrap();
        let h = start_with(dir.clone(), d.0.join("data"), Box::new(web.clone()), false);
        let until = |what: &str, ok: &dyn Fn(&Shown) -> bool| {
            for _ in 0..400 {
                if ok(&h.shown()) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("{what}: {:?}", h.shown());
        };
        until("the list at launch", &|s| s.items.len() == 2);
        assert_eq!(web.asked(), 1, "at launch only the list is fetched");
        h.ask(Ask::Open);
        until("previews", &|s| s.items.iter().all(|i| i.effect.is_some()));
        h.ask(Ask::Get("fire".into()));
        until("fire", &|s| s.items.iter().any(|i| i.status == Status::Got));
        save(&dir, "own.kickfx", &RIPPLES.replace("\"id\": \"ripples\"", "\"id\": \"own\""));
        until("a file put in by hand", &|s| s.items.iter().any(|i| i.status == Status::Yours));
    }

    #[test]
    fn filters_and_search() {
        let item = |t: &str, status| {
            let e = EffectFile::read(t).unwrap();
            Item { id: e.id.clone(), name: e.name.clone(), version: 1, added: String::new(), effect: Some(Arc::new(e)), status, unseen: true, file: None }
        };
        let mut v = vec![item(RIPPLES, Status::New), item(FIRE, Status::Update), item(include_str!("../../../effects/lightning.kickfx"), Status::Got)];
        v.push(Item { effect: None, name: "Later".into(), ..v[0].clone() });
        let names = |q: &str, f: Filter| visible(&v, q, &f).iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("", Filter::default()).len(), 4);
        assert_eq!(names("FLAMES kick", Filter::default()), ["Fire"]);
        assert_eq!(names("", Filter { part: Some(Section::Drop), ..Default::default() }), ["Fire", "Lightning"]);
        assert_eq!(names("", Filter { part: Some(Section::Drop), no_strobe: true, ..Default::default() }), ["Fire"]);
        assert_eq!(names("", Filter { which: Which::Got, ..Default::default() }), ["Fire", "Lightning"]);
        assert_eq!(names("", Filter { which: Which::Updates, ..Default::default() }), ["Fire"]);
    }

    /// The real library, over the real internet.
    #[test]
    #[ignore]
    fn the_real_library_answers() {
        // Kickline's own readme, from the same place, first: it is there even before the library is.
        let w = Web::new();
        let readme = BASE.replace("effects/", "README.md");
        assert!(w.get(&readme, 1 << 20).unwrap().len() > 1000);
        assert!(w.get(&readme, 100).is_err(), "too big is refused");
        assert!(w.get(&readme.replace("https", "http"), 1 << 20).is_err(), "only https");
        let b = w.get(&format!("{BASE}list.json"), LIST_BYTES).unwrap();
        println!("{:#?}", read_list(&b).unwrap());
    }
}
