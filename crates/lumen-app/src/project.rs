//! The show file and its history: undo/redo, autosave, New / Open / Save as.
//!
//! Undo works on snapshots. A few times a second, when the mouse isn't held
//! down and no text box is being typed in, the show is compared with the last
//! snapshot; if it changed, the old snapshot goes on the undo stack. So a drag
//! or a typed name is one step, however many frames it took.
//!
//! What's live is left out of the comparison and kept when undoing: which
//! clips are playing, the current palette, master and tempo. Launching clips
//! during a set never fills the undo list, and undo never stops the music.

use crate::engine::Engine;
use crate::saved_by::{self, SavedBy};
use crate::show::Project;
use crate::{log, paths};
use eframe::egui;
use lumen_core::Composition;
use lumen_fixtures::AdvancedOutput;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_UNDO: usize = 200;
const CHECK_EVERY: Duration = Duration::from_millis(250);
const AUTOSAVE_AFTER: Duration = Duration::from_secs(2);
/// Keep a backup copy at most this often, and this many per show.
const BACKUP_EVERY: Duration = Duration::from_secs(300);
const BACKUPS_KEPT: usize = 10;

/// How long there is to read a `Caution`.
const CAUTION_FOR: Duration = Duration::from_secs(30);

/// About a show that a newer Kickline saved: what happened, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Caution {
    pub what: String,
    pub why: String,
}

/// The show as undo sees it: everything saved, minus what's live.
pub fn key(p: &Project) -> String {
    let mut v = serde_json::to_value(p).unwrap_or(Value::Null);
    if let Some(c) = v.get_mut("composition").and_then(Value::as_object_mut) {
        c.remove("master");
        c.remove("bpm");
        if let Some(p) = c.get_mut("palettes").and_then(Value::as_object_mut) {
            p.remove("active");
        }
        if let Some(ls) = c.get_mut("layers").and_then(Value::as_array_mut) {
            for l in ls.iter_mut().filter_map(Value::as_object_mut) {
                l.remove("active");
            }
        }
    }
    v.to_string()
}

pub struct Session {
    /// Where autosave writes. Starts as the default project file.
    pub path: PathBuf,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// The last committed state, and its key.
    committed: Option<(Project, String)>,
    last_check: Option<Instant>,
    /// Unsaved changes since this moment.
    dirty_since: Option<Instant>,
    pub last_saved: Option<Instant>,
    pub save_error: Option<String>,
    last_backup: Option<Instant>,
    /// Say which show was opened until this moment (set at launch).
    pub opened_note_until: Option<Instant>,
    /// Something to know about it: said instead, and for longer.
    pub caution: Option<Caution>,
    /// Counts undo, redo, open and save, so autosave work taken earlier in a
    /// frame is dropped if one of them happened before it was finished.
    epoch: u64,
}

impl Session {
    pub fn new(path: PathBuf, first_run: bool) -> Self {
        Session {
            path,
            undo: Vec::new(),
            redo: Vec::new(),
            committed: None,
            last_check: None,
            dirty_since: None,
            last_saved: None,
            save_error: None,
            last_backup: None,
            opened_note_until: (!first_run).then(|| Instant::now() + Duration::from_secs(6)),
            caution: None,
            epoch: 0,
        }
    }

    pub fn caution(&mut self, c: Caution) {
        self.opened_note_until = Some(Instant::now() + CAUTION_FOR);
        self.caution = Some(c);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    pub fn name(&self) -> String {
        name_of(&self.path)
    }

    /// Forget history (after New / Open).
    fn reset(&mut self, now: &Project) {
        self.undo.clear();
        self.redo.clear();
        self.committed = Some((now.clone(), key(now)));
        self.dirty_since = None;
        self.epoch += 1;
    }

    /// Record a change if the show differs from the last snapshot.
    /// Returns true if something was committed.
    fn commit(&mut self, now: Project) -> bool {
        let k = key(&now);
        match &self.committed {
            None => {
                self.committed = Some((now, k));
                false
            }
            Some((_, old)) if *old == k => false,
            Some(_) => {
                let (prev, _) = self.committed.replace((now, k)).expect("checked above");
                self.undo.push(prev);
                if self.undo.len() > MAX_UNDO {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.dirty_since.get_or_insert_with(Instant::now);
                true
            }
        }
    }
}

fn snapshot(engine: &Engine) -> Project {
    Project { composition: engine.comp.clone(), output: engine.output.clone() }
}

fn apply(engine: &mut Engine, p: Project) {
    engine.comp.replace_show(p.composition);
    engine.output = p.output;
    // (What could be taken back belonged to the show as it was.)
    engine.switched_off = None;
}

/// What the change check and autosave still have to do once the screen has
/// let go of the engine: comparing the show with the last one (which turns
/// the whole show into JSON) and writing the file. Doing that while holding
/// the engine held up the light engine's next frame.
#[must_use]
#[derive(Default)]
pub struct Deferred {
    show: Option<Project>,
    epoch: u64,
    commit: bool,
    save: bool,
}

/// Every frame: change tracking, autosave. Only the copy of the show is taken
/// here; call `finish` with the result after letting go of the engine.
pub fn tick(engine: &Engine, session: &mut Session, ctx: &egui::Context) -> Deferred {
    let typing = ctx.egui_wants_keyboard_input();
    let busy = ctx.input(|i| i.pointer.any_down()) || typing;
    let commit = !busy && session.last_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
    let save = !busy && session.dirty_since.is_some_and(|t| t.elapsed() >= AUTOSAVE_AFTER);
    if commit {
        session.last_check = Some(Instant::now());
    }
    if commit || save {
        Deferred { show: Some(snapshot(engine)), epoch: session.epoch, commit, save }
    } else {
        Deferred::default()
    }
}

/// The rest of `tick`, with no engine lock held.
pub fn finish(session: &mut Session, d: Deferred) {
    let Some(show) = d.show else { return };
    // An undo, redo, open or save since the copy was taken: it's out of date,
    // and the next check takes a fresh one.
    if d.epoch != session.epoch {
        return;
    }
    match (d.commit, d.save) {
        (true, true) => {
            let copy = show.clone();
            session.commit(show);
            save_project(session, &copy);
        }
        (true, false) => {
            session.commit(show);
        }
        (false, true) => save_project(session, &show),
        (false, false) => {}
    }
}

pub fn undo_step(engine: &mut Engine, session: &mut Session) {
    // Catch a change that hasn't been committed yet, so it can be undone too.
    let now = snapshot(engine);
    session.commit(now);
    let Some(prev) = session.undo.pop() else { return };
    session.epoch += 1;
    if let Some((cur, _)) = session.committed.take() {
        session.redo.push(cur);
    }
    session.committed = Some((prev.clone(), key(&prev)));
    apply(engine, prev);
    session.dirty_since.get_or_insert_with(Instant::now);
    engine.pressed("undo", "");
    engine.say("Undone".into());
}

pub fn redo_step(engine: &mut Engine, session: &mut Session) {
    let Some(next) = session.redo.pop() else { return };
    session.epoch += 1;
    if let Some((cur, _)) = session.committed.take() {
        session.undo.push(cur);
    }
    session.committed = Some((next.clone(), key(&next)));
    apply(engine, next);
    session.dirty_since.get_or_insert_with(Instant::now);
    engine.pressed("redo", "");
    engine.say("Redone".into());
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    paths::write_whole(path, text.as_bytes())
}

/// A show's file: the show, and which Kickline saved it.
#[derive(serde::Serialize)]
struct Written<'a> {
    saved_by: SavedBy,
    #[serde(flatten)]
    show: &'a Project,
}

pub(crate) fn to_text(p: &Project, saved_by: SavedBy) -> Result<String, String> {
    serde_json::to_string_pretty(&Written { saved_by, show: p }).map_err(|e| e.to_string())
}

fn write(path: &Path, p: &Project) -> Result<(), String> {
    write_atomic(path, &to_text(p, SavedBy::this_one())?).map_err(|e| e.to_string())
}

/// A show that was read.
struct Read {
    show: Project,
    /// A newer Kickline saved it, and this one doesn't know everything in it.
    newer: Option<SavedBy>,
}

/// One that couldn't be.
#[derive(Debug)]
struct Unread {
    why: String,
    /// (Nothing wrong with the file, then.)
    newer: Option<SavedBy>,
}

fn read(path: &Path) -> Result<Read, Unread> {
    let s = std::fs::read_to_string(path).map_err(|e| Unread { why: e.to_string(), newer: None })?;
    read_text(&s, &SavedBy::this_one())
}

fn read_text(s: &str, me: &SavedBy) -> Result<Read, Unread> {
    let newer = SavedBy::of(s).filter(|by| by.is_newer_than(me));
    let show = match from_text(s) {
        Ok(show) => show,
        Err(why) => return Err(Unread { why, newer }),
    };
    let newer = newer.filter(|by| {
        let lost = lost_of(s, &show);
        if !lost.is_empty() {
            let some: Vec<&str> = lost.iter().take(12).map(String::as_str).collect();
            log::warn("project", format!("saved by Kickline {}: {} settings aren't known here ({})", by.beside(me), lost.len(), some.join(", ")));
        }
        !lost.is_empty()
    });
    Ok(Read { show, newer })
}

/// What is in this file and wouldn't be if `show`, read from it, were saved.
pub(crate) fn lost_of(s: &str, show: &Project) -> Vec<String> {
    let file = serde_json::from_str::<Value>(s).unwrap_or(Value::Null);
    let kept = to_text(show, SavedBy::this_one()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
    saved_by::lost(&file, &kept).into_iter().filter(|l| !l.starts_with("saved_by")).collect()
}

pub(crate) fn from_text(s: &str) -> Result<Project, String> {
    let mut p = serde_json::from_str::<Project>(s).map_err(|e| e.to_string())?;
    // A show of an example stage saved before stages had looks of their own
    // gets the example's. (Once saved again it says which it has, none included.)
    if !s.contains("\"stage_looks\"") {
        p.composition.director.stage_looks = crate::example_stages::looks_for_an_example(&p.output);
    }
    Ok(p)
}

/// A show from a newer Kickline is worked on in a copy, and its own file stays
/// as it is. The copy is on disk from the start: it is what opens next time.
fn in_a_copy(path: &Path, show: &Project, by: &SavedBy) -> Result<(PathBuf, Caution), String> {
    let (name, me) = (name_of(path), SavedBy::this_one());
    let copy = fresh_path(&format!("{name} (copy)"));
    write(&copy, show)?;
    log::warn("project", format!("{} was saved by Kickline {}: working in {}", path.display(), by.beside(&me), copy.display()));
    let c = Caution {
        what: format!("Opened a copy: {}", name_of(&copy)),
        why: format!("{name} was saved by a newer Kickline ({}) and has settings this one doesn't know. {name} itself stays as it was.", by.beside(&me)),
    };
    Ok((copy, c))
}

fn not_opened(path: &Path, by: &SavedBy) -> Caution {
    Caution { what: format!("{} wasn't opened", name_of(path)), why: format!("It was saved by a newer Kickline ({}). Update this one to open it.", by.beside(&SavedBy::this_one())) }
}

/// What a show is called, by its file.
fn name_of(path: &Path) -> String {
    match path.file_stem().map(|s| s.to_string_lossy().to_string()) {
        Some(s) if s == "kickline_project" => "My show".into(),
        Some(s) => s.replace('_', " "),
        None => "Untitled".into(),
    }
}

/// Copy the file as it is now into the show's backup folder, dropping the
/// oldest copies beyond `BACKUPS_KEPT`. Like a DAW's autosave history.
pub fn backup(path: &Path) -> std::io::Result<PathBuf> {
    let dir = paths::backups_dir(path);
    std::fs::create_dir_all(&dir)?;
    let (_, stamp) = paths::timestamp();
    let dest = dir.join(format!("{stamp}.json"));
    std::fs::copy(path, &dest)?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    old.sort();
    while old.len() > BACKUPS_KEPT {
        let _ = std::fs::remove_file(old.remove(0));
    }
    Ok(dest)
}

/// Save to the current file now.
pub fn save_now(engine: &mut Engine, session: &mut Session) {
    let p = snapshot(engine);
    save_project(session, &p);
}

/// Write `p` to the session's file (keeping a backup now and then).
fn save_project(session: &mut Session, p: &Project) {
    session.epoch += 1;
    let path = session.path.clone();
    // Before overwriting, keep the previous version now and then.
    if path.exists() && session.last_backup.is_none_or(|t| t.elapsed() >= BACKUP_EVERY)
        && backup(&path).is_ok() {
            session.last_backup = Some(Instant::now());
        }
    match write(&path, p) {
        Ok(()) => {
            session.dirty_since = None;
            session.last_saved = Some(Instant::now());
            session.save_error = None;
            paths::set_last_project(&path);
        }
        Err(e) => {
            if session.save_error.as_deref() != Some(e.as_str()) {
                log::error("project", format!("save to {} failed: {e}", path.display()));
            }
            session.save_error = Some(e);
            // Try again later rather than every frame.
            session.dirty_since = Some(Instant::now());
        }
    }
}

fn switch_to(engine: &mut Engine, session: &mut Session, path: PathBuf, p: Project) {
    engine.comp = p.composition;
    engine.output = p.output;
    session.path = path;
    (session.caution, session.opened_note_until) = (None, None);
    let now = snapshot(engine);
    session.reset(&now);
    paths::set_last_project(&session.path);
}

fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Kickline show", &["json"]).set_directory(paths::projects_dir())
}

/// Rename an unreadable show to "<name> (couldn't open).json" so nothing
/// overwrites it; returns where it went.
fn set_aside(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "show".into());
    let mut dest = path.with_file_name(format!("{stem} (couldn't open).json"));
    let mut n = 2;
    while dest.exists() {
        dest = path.with_file_name(format!("{stem} (couldn't open {n}).json"));
        n += 1;
    }
    match std::fs::rename(path, &dest) {
        Ok(()) => dest,
        Err(_) => path.to_path_buf(),
    }
}

/// Pick a name for a new show file that doesn't exist yet.
fn fresh_path(stem: &str) -> PathBuf {
    let dir = paths::projects_dir();
    let mut p = dir.join(format!("{stem}.json"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} {n}.json"));
        n += 1;
    }
    p
}

/// A new show: demo clips and an empty patch.
fn blank() -> Project {
    // (The demo's kinds of light stay, for "Add" to offer.)
    let output = AdvancedOutput { fixtures: Vec::new(), lumiverses: vec![lumen_fixtures::Lumiverse::new("Controller 1", 0)], ..AdvancedOutput::demo() };
    Project { composition: Composition::demo(), output }
}

/// New show, saved under a new name.
pub fn new_show(engine: &mut Engine, session: &mut Session) {
    save_now(engine, session);
    let path = fresh_path("Untitled show");
    switch_to(engine, session, path, blank());
    save_now(engine, session);
    engine.say(format!("New show: {}", session.name()));
    log::info("project", engine.status().to_string());
}

/// The show that was open before a new one, with what could be undone in it.
pub struct Left {
    path: PathBuf,
    show: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// The new one as it was made. (No two blank shows are the same: each
    /// layer and clip has a number of its own.)
    made: String,
}

/// `new_show`, for someone who may want to go back on it.
pub fn new_show_and_the_way_back(engine: &mut Engine, session: &mut Session) -> Left {
    let (path, show) = (session.path.clone(), snapshot(engine));
    let (undo, redo) = (std::mem::take(&mut session.undo), std::mem::take(&mut session.redo));
    new_show(engine, session);
    Left { path, show, undo, redo, made: key(&snapshot(engine)) }
}

/// Back to the show that was left, as it was. The new one's file goes, if
/// nothing was done in it.
pub fn go_back(engine: &mut Engine, session: &mut Session, left: Left) {
    let (made, unused) = (session.path.clone(), key(&snapshot(engine)) == left.made);
    save_now(engine, session);
    switch_to(engine, session, left.path, left.show);
    (session.undo, session.redo) = (left.undo, left.redo);
    if unused && made != session.path {
        if let Err(e) = std::fs::remove_file(&made) {
            log::warn("project", format!("couldn't remove the unused {}: {e}", made.display()));
        }
    }
    engine.say(format!("Back to {}", session.name()));
    log::info("project", engine.status().to_string());
}

/// A new show file, starting from `p`.
pub fn new_show_from(engine: &mut Engine, session: &mut Session, name: &str, p: Project) {
    save_now(engine, session);
    let path = fresh_path(name);
    switch_to(engine, session, path, p);
    save_now(engine, session);
    engine.say(format!("New show: {}", session.name()));
    log::info("project", engine.status().to_string());
}

pub fn ask_which() -> Option<PathBuf> {
    dialog().set_title("Open a show").pick_file()
}

/// True: it is open now. (False: it couldn't be read, and the other still is.)
pub fn open_path(engine: &mut Engine, session: &mut Session, path: PathBuf) -> bool {
    save_now(engine, session);
    let opened = read(&path).and_then(|r| match r.newer {
        None => Ok((path.clone(), None, r.show)),
        Some(by) => in_a_copy(&path, &r.show, &by).map(|(copy, c)| (copy, Some(c), r.show)).map_err(|why| Unread { why, newer: None }),
    });
    match opened {
        Ok((path, caution, show)) => {
            switch_to(engine, session, path, show);
            engine.say(format!("Opened {}", session.name()));
            log::info("project", format!("opened {}", session.path.display()));
            if let Some(c) = caution {
                session.caution(c);
            }
            true
        }
        Err(Unread { why, newer }) => {
            engine.say(format!("Couldn't open {}: {why}", path.display()));
            log::error("project", engine.status().to_string());
            if let Some(by) = newer {
                let c = not_opened(&path, &by);
                engine.say(format!("{}. {}", c.what, c.why));
                session.caution(c);
            }
            false
        }
    }
}

/// Save a copy under a new name and carry on working in the copy.
pub fn save_as_dialog(engine: &mut Engine, session: &mut Session) {
    let name = format!("{}.json", session.name());
    let Some(mut path) = dialog().set_title("Save show as").set_file_name(name).save_file() else { return };
    if path.extension().is_none() {
        path.set_extension("json");
    }
    session.path = path;
    save_now(engine, session);
    engine.say(format!("Saved as {}", session.name()));
}

/// What opens at launch.
pub struct Startup {
    pub path: PathBuf,
    pub show: Project,
    /// There was no show at all.
    pub first_run: bool,
    pub caution: Option<Caution>,
}

/// The last show, else the default file, else the demo.
pub fn startup() -> Startup {
    let mut candidates = Vec::new();
    if let Some(p) = paths::last_project() {
        candidates.push(p);
    }
    if !candidates.contains(&paths::project_file()) {
        candidates.push(paths::project_file());
    }
    let (mut had_shows, mut caution) = (false, None);
    for path in candidates {
        if path.exists() {
            had_shows = true;
            match read(&path) {
                Ok(Read { show, newer: None }) => {
                    log::info("project", format!("opened {}", path.display()));
                    return Startup { path, show, first_run: false, caution };
                }
                Ok(Read { show, newer: Some(by) }) => match in_a_copy(&path, &show, &by) {
                    Ok((copy, c)) => {
                        paths::set_last_project(&copy);
                        return Startup { path: copy, show, first_run: false, caution: Some(c) };
                    }
                    // (Its own file is never written to, so a copy that can't be is the end of it.)
                    Err(e) => log::error("project", format!("couldn't make a copy of {}: {e}", path.display())),
                },
                // Nothing wrong with it: it stays where it is, for the Kickline that can read it.
                Err(Unread { why, newer: Some(by) }) => {
                    log::error("project", format!("couldn't open {}, saved by Kickline {}: {why}", path.display(), by.beside(&SavedBy::this_one())));
                    caution = caution.or(Some(not_opened(&path, &by)));
                }
                Err(Unread { why, .. }) => {
                    // Never autosave over a show we couldn't read: move it aside.
                    let aside = set_aside(&path);
                    log::error("project", format!("couldn't open {}: {why}. Kept it as {}", path.display(), aside.display()));
                }
            }
        }
    }
    // Start on the default file only if it isn't taken by something we couldn't read.
    let path = if paths::project_file().exists() { fresh_path("My show") } else { paths::project_file() };
    Startup { path, show: Project { composition: Composition::demo(), output: AdvancedOutput::demo() }, first_run: !had_shows, caution }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The DJ's own "Dragon stage" show was made from the example before it had any looks.
    #[test]
    fn an_older_show_of_the_dragon_gets_the_dragons_looks_once() {
        let p = crate::example_stages::dragon_show();
        let mut v = serde_json::to_value(&p).unwrap();
        v["composition"]["director"].as_object_mut().unwrap().remove("stage_looks").unwrap();
        assert_eq!(from_text(&v.to_string()).unwrap().composition.director.stage_looks.len(), 5);
        // Deleted since: they stay deleted.
        v["composition"]["director"]["stage_looks"] = serde_json::json!([]);
        assert!(from_text(&v.to_string()).unwrap().composition.director.stage_looks.is_empty());
    }


    fn demo() -> Project {
        Project { composition: Composition::demo(), output: AdvancedOutput::demo() }
    }

    #[test]
    fn live_changes_are_not_undo_steps() {
        let mut s = Session::new(PathBuf::from("x.json"), false);
        let mut p = demo();
        s.commit(p.clone());
        p.composition.layers[0].active = Some(2);
        p.composition.master = 0.3;
        p.composition.bpm = 140.0;
        p.composition.palettes.select(3, 0.0);
        assert!(!s.commit(p.clone()));
        p.composition.layers[0].name = "Edited".into();
        assert!(s.commit(p.clone()));
        assert!(s.can_undo() && s.dirty());
    }

    #[test]
    fn undo_redo_order() {
        let mut s = Session::new(PathBuf::from("x.json"), false);
        let mut p = demo();
        s.commit(p.clone());
        for n in ["A", "B", "C"] {
            p.composition.layers[0].name = n.into();
            s.commit(p.clone());
        }
        assert_eq!(s.undo.len(), 3);
        // Undo twice by hand (what undo_step does without a View).
        for _ in 0..2 {
            let prev = s.undo.pop().unwrap();
            let (cur, _) = s.committed.take().unwrap();
            s.redo.push(cur);
            s.committed = Some((prev.clone(), key(&prev)));
        }
        assert_eq!(s.committed.as_ref().unwrap().0.composition.layers[0].name, "A");
        // A new edit clears redo.
        let mut q = s.committed.as_ref().unwrap().0.clone();
        q.composition.layers[0].name = "Z".into();
        s.commit(q);
        assert!(!s.can_redo());
    }

    #[test]
    fn autosave_finishes_after_the_engine_is_free_but_not_with_a_stale_copy() {
        // (No real save here: a save also records the last show in the
        // user's own data folder.)
        let path = std::env::temp_dir().join(format!("kickline-defer-{}", std::process::id())).join("show.json");
        let mut s = Session::new(path.clone(), false);
        let mut p = demo();
        s.commit(p.clone());
        p.composition.layers[0].name = "Edited".into();
        // A change check, finished later with no engine at hand.
        let d = Deferred { show: Some(p.clone()), epoch: s.epoch, commit: true, save: false };
        finish(&mut s, d);
        assert!(s.can_undo() && s.dirty(), "the change was recorded");
        // A copy taken before an undo, redo, open or save is dropped, save and all.
        let mut q = p.clone();
        q.composition.layers[0].name = "Stale".into();
        s.epoch += 1;
        let d = Deferred { show: Some(q), epoch: s.epoch - 1, commit: true, save: true };
        finish(&mut s, d);
        assert_eq!(s.committed.as_ref().unwrap().0.composition.layers[0].name, "Edited");
        assert!(!path.exists(), "nothing was written");
    }

    #[test]
    fn backups_keep_the_newest_ten() {
        let dir = std::env::temp_dir().join(format!("kickline-bak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Club night.json");
        write(&path, &demo()).unwrap();
        // Fake 12 older backups with sortable names.
        let bdir = paths::backups_dir(&path);
        std::fs::create_dir_all(&bdir).unwrap();
        for i in 0..12 {
            std::fs::write(bdir.join(format!("2000-01-01-00-00-{i:02}.json")), "{}").unwrap();
        }
        let made = backup(&path).unwrap();
        let left: Vec<_> = std::fs::read_dir(&bdir).unwrap().collect();
        assert_eq!(left.len(), BACKUPS_KEPT);
        assert!(made.exists(), "the newest backup is kept");
        let _ = std::fs::remove_dir_all(&bdir);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unreadable_show_is_moved_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("kickline-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("Gig.json");
        std::fs::write(&bad, "{ not a show").unwrap();
        let moved = set_aside(&bad);
        assert!(!bad.exists());
        assert_eq!(moved.file_name().unwrap(), "Gig (couldn't open).json");
        assert_eq!(std::fs::read_to_string(&moved).unwrap(), "{ not a show");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore]
    fn write_demo_show() {
        // Makes sample shows for screenshots: KICKLINE_DEMO_OUT=/path.json
        if let Ok(p) = std::env::var("KICKLINE_DEMO_OUT") {
            write(Path::new(&p), &demo()).unwrap();
        }
    }

    #[test]
    fn save_and_read_back() {
        let dir = std::env::temp_dir().join(format!("kickline-test-{}", std::process::id()));
        let path = dir.join("show.json");
        let p = demo();
        write(&path, &p).unwrap();
        let q = read(&path).unwrap().show;
        assert_eq!(key(&p), key(&q));
        assert!(!paths::part_of(&path).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The demo as a Kickline of next year would save it, with something in it
    /// that isn't known here.
    fn from_next_year(more: bool) -> String {
        let text = to_text(&demo(), SavedBy { version: "99.0.0".into(), build: 9999 }).unwrap();
        let mut v: Value = serde_json::from_str(&text).unwrap();
        if more {
            v["composition"]["layers"][0]["wobble"] = serde_json::json!(0.7);
        }
        v.to_string()
    }

    fn put(name: &str, text: &str) -> PathBuf {
        let at = paths::projects_dir().join(name);
        std::fs::write(&at, text).unwrap();
        at
    }

    fn engine() -> Engine {
        Engine::new(Composition::demo(), AdvancedOutput::demo())
    }

    #[test]
    fn a_show_says_which_kickline_saved_it() {
        let at = paths::projects_dir().join("Signed.json");
        write(&at, &demo()).unwrap();
        let text = std::fs::read_to_string(&at).unwrap();
        assert_eq!(SavedBy::of(&text), Some(SavedBy::this_one()));
        assert!(read(&at).unwrap().newer.is_none());
    }

    /// A show from the newer Kickline on the other computer: what this one
    /// doesn't know was gone with the first autosave, and nothing said so.
    #[test]
    fn a_newer_show_is_worked_on_in_a_copy_and_stays_as_it_was() {
        let text = from_next_year(true);
        let at = put("Newer.json", &text);
        let (mut e, mut s) = (engine(), Session::new(paths::projects_dir().join("Before.json"), false));
        assert!(open_path(&mut e, &mut s, at.clone()));
        assert_eq!(s.name(), "Newer (copy)");
        let c = s.caution.clone().expect("it says so");
        assert!(c.what.contains("Newer (copy)") && c.why.contains("99.0.0"), "{c:?}");
        e.comp.layers[0].name = "Edited".into();
        save_now(&mut e, &mut s);
        assert_eq!(std::fs::read_to_string(&at).unwrap(), text, "the show itself wasn't touched");
        assert_eq!(read(&s.path).unwrap().show.composition.layers[0].name, "Edited");
        // The copy is this Kickline's own: nothing to say of it the next time.
        let copy = s.path.clone();
        assert!(open_path(&mut e, &mut s, copy.clone()));
        assert!(s.path == copy && s.caution.is_none());
    }

    /// A newer version that added nothing to this show: no copies for that.
    #[test]
    fn a_newer_show_with_nothing_unknown_in_it_just_opens() {
        let at = put("Newer but the same.json", &from_next_year(false));
        let (mut e, mut s) = (engine(), Session::new(paths::projects_dir().join("Before.json"), false));
        assert!(open_path(&mut e, &mut s, at.clone()));
        assert!(s.path == at && s.caution.is_none());
    }

    #[test]
    fn a_newer_show_that_cannot_be_read_stays_where_it_is() {
        let text = r#"{"saved_by": {"version": "99.0.0", "build": 9999}, "stages": []}"#;
        let at = put("Too new.json", text);
        let before = paths::projects_dir().join("Before.json");
        let (mut e, mut s) = (engine(), Session::new(before.clone(), false));
        assert!(!open_path(&mut e, &mut s, at.clone()));
        assert!(s.path == before && s.caution.as_ref().is_some_and(|c| c.why.contains("Update this one")));
        // At the start neither: another show opens, and it isn't renamed.
        paths::set_last_project(&at);
        let st = startup();
        assert!(st.path != at && !st.first_run);
        assert_eq!(st.caution.unwrap().what, "Too new wasn't opened");
        assert_eq!(std::fs::read_to_string(&at).unwrap(), text);
    }

    #[test]
    fn at_the_start_a_newer_show_opens_as_a_copy_once() {
        let text = from_next_year(true);
        let at = put("kickline_project.json", &text);
        let st = startup();
        assert_eq!(name_of(&st.path), "My show (copy)");
        assert!(st.caution.is_some() && !st.first_run);
        assert_eq!(std::fs::read_to_string(&at).unwrap(), text);
        let again = startup();
        assert!(again.path == st.path && again.caution.is_none(), "the next start opens the copy, not another copy");
    }
}
