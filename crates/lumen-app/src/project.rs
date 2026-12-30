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

use crate::{guide, log, paths, View};
use eframe::egui;
use lumen_core::Composition;
use lumen_fixtures::AdvancedOutput;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub composition: Composition,
    pub output: AdvancedOutput,
}

const MAX_UNDO: usize = 200;
const CHECK_EVERY: Duration = Duration::from_millis(250);
const AUTOSAVE_AFTER: Duration = Duration::from_secs(2);
/// Keep a backup copy at most this often, and this many per show.
const BACKUP_EVERY: Duration = Duration::from_secs(300);
const BACKUPS_KEPT: usize = 10;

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
            epoch: 0,
        }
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
        match self.path.file_stem().map(|s| s.to_string_lossy().to_string()) {
            Some(s) if s == "kickline_project" => "My show".into(),
            Some(s) => s.replace('_', " "),
            None => "Untitled".into(),
        }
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

fn snapshot(v: &View) -> Project {
    Project { composition: v.e.comp.clone(), output: v.e.output.clone() }
}

fn apply(v: &mut View, p: Project) {
    v.e.comp.replace_show(p.composition);
    v.e.output = p.output;
    // (What could be taken back belonged to the show as it was.)
    v.e.switched_off = None;
    // Selections may point past the end now.
    let n = v.e.output.fixtures.len();
    if v.s.ao.selected.is_some_and(|i| i >= n) {
        v.s.ao.selected = None;
    }
    let lv = v.e.output.lumiverses.len();
    if v.s.ao.lumiverse >= lv {
        v.s.ao.lumiverse = lv.saturating_sub(1);
    }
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

/// Every frame: keyboard shortcuts, change tracking, autosave. Only the copy
/// of the show is taken here; call `finish` with the result after letting go
/// of the engine.
pub fn tick(v: &mut View, ctx: &egui::Context) -> Deferred {
    let typing = ctx.egui_wants_keyboard_input();
    if !typing {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let redo = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        let redo_y = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
        let save = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        // Check the longer shortcut first: Cmd+Shift+Z also matches Cmd+Z.
        let redo = ctx.input_mut(|i| i.consume_shortcut(&redo) || i.consume_shortcut(&redo_y));
        let undo = !redo && ctx.input_mut(|i| i.consume_shortcut(&undo));
        match &mut v.s.maker {
            // In the effect maker it takes back a choice made there, never one in the show.
            Some(m) if v.s.mode == crate::Mode::Play => {
                if undo {
                    m.undo();
                }
            }
            _ if redo => redo_step(v),
            _ if undo => undo_step(v),
            _ => {}
        }
        if ctx.input_mut(|i| i.consume_shortcut(&save)) {
            save_now(v);
        }
    }
    let busy = ctx.input(|i| i.pointer.any_down()) || typing;
    let commit = !busy && v.s.session.last_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
    let save = !busy && v.s.session.dirty_since.is_some_and(|t| t.elapsed() >= AUTOSAVE_AFTER);
    if commit {
        v.s.session.last_check = Some(Instant::now());
    }
    if commit || save {
        Deferred { show: Some(snapshot(v)), epoch: v.s.session.epoch, commit, save }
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

pub fn undo_step(v: &mut View) {
    // Catch a change that hasn't been committed yet, so it can be undone too.
    let now = snapshot(v);
    v.s.session.commit(now);
    let Some(prev) = v.s.session.undo.pop() else { return };
    v.s.session.epoch += 1;
    if let Some((cur, _)) = v.s.session.committed.take() {
        v.s.session.redo.push(cur);
    }
    v.s.session.committed = Some((prev.clone(), key(&prev)));
    apply(v, prev);
    v.s.session.dirty_since.get_or_insert_with(Instant::now);
    v.e.pressed("undo", "");
    v.e.status = "Undone".into();
}

pub fn redo_step(v: &mut View) {
    let Some(next) = v.s.session.redo.pop() else { return };
    v.s.session.epoch += 1;
    if let Some((cur, _)) = v.s.session.committed.take() {
        v.s.session.undo.push(cur);
    }
    v.s.session.committed = Some((next.clone(), key(&next)));
    apply(v, next);
    v.s.session.dirty_since.get_or_insert_with(Instant::now);
    v.e.pressed("redo", "");
    v.e.status = "Redone".into();
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    paths::write_whole(path, text.as_bytes())
}

fn write(path: &Path, p: &Project) -> Result<(), String> {
    let text = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    write_atomic(path, &text).map_err(|e| e.to_string())
}

pub fn read(path: &Path) -> Result<Project, String> {
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    from_text(&s)
}

fn from_text(s: &str) -> Result<Project, String> {
    let mut p = serde_json::from_str::<Project>(s).map_err(|e| e.to_string())?;
    // A show of an example stage saved before stages had looks of their own
    // gets the example's. (Once saved again it says which it has, none included.)
    if !s.contains("\"stage_looks\"") {
        p.composition.director.stage_looks = crate::example_stages::looks_for_an_example(&p.output);
    }
    Ok(p)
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
pub fn save_now(v: &mut View) {
    let p = snapshot(v);
    save_project(&mut v.s.session, &p);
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

fn switch_to(v: &mut View, path: PathBuf, p: Project) {
    v.e.comp = p.composition;
    v.e.output = p.output;
    v.s.ao = Default::default();
    v.s.fe = Default::default();
    v.s.play = Default::default();
    crate::maker_ui::another_show(v);
    v.s.session.path = path;
    let now = snapshot(v);
    v.s.session.reset(&now);
    paths::set_last_project(&v.s.session.path);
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
    let output = AdvancedOutput { fixtures: Vec::new(), lumiverses: vec![lumen_fixtures::Lumiverse::new("Lumiverse 1", 0)], ..AdvancedOutput::demo() };
    Project { composition: Composition::demo(), output }
}

/// New show, saved under a new name.
pub fn new_show(v: &mut View) {
    save_now(v);
    let path = fresh_path("Untitled show");
    switch_to(v, path, blank());
    save_now(v);
    v.e.status = format!("New show: {}", v.s.session.name());
    log::info("project", v.e.status.clone());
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
pub fn new_show_and_the_way_back(v: &mut View) -> Left {
    let (path, show) = (v.s.session.path.clone(), snapshot(v));
    let (undo, redo) = (std::mem::take(&mut v.s.session.undo), std::mem::take(&mut v.s.session.redo));
    new_show(v);
    Left { path, show, undo, redo, made: key(&snapshot(v)) }
}

/// Back to the show that was left, as it was. The new one's file goes, if
/// nothing was done in it.
pub fn go_back(v: &mut View, left: Left) {
    let (made, unused) = (v.s.session.path.clone(), key(&snapshot(v)) == left.made);
    save_now(v);
    switch_to(v, left.path, left.show);
    (v.s.session.undo, v.s.session.redo) = (left.undo, left.redo);
    if unused && made != v.s.session.path {
        if let Err(e) = std::fs::remove_file(&made) {
            log::warn("project", format!("couldn't remove the unused {}: {e}", made.display()));
        }
    }
    v.e.status = format!("Back to {}", v.s.session.name());
    log::info("project", v.e.status.clone());
}

/// A new show file, starting from `p`.
pub fn new_show_from(v: &mut View, name: &str, p: Project) {
    save_now(v);
    guide::close(v);
    let path = fresh_path(name);
    switch_to(v, path, p);
    save_now(v);
    v.e.status = format!("New show: {}", v.s.session.name());
    log::info("project", v.e.status.clone());
}

pub fn open_dialog(v: &mut View) {
    let Some(path) = dialog().set_title("Open a show").pick_file() else { return };
    open_path(v, path);
}

pub fn open_path(v: &mut View, path: PathBuf) {
    save_now(v);
    match read(&path) {
        Ok(p) => {
            // (The guide was about the show that was open.)
            guide::close(v);
            switch_to(v, path, p);
            v.e.status = format!("Opened {}", v.s.session.name());
            log::info("project", format!("opened {}", v.s.session.path.display()));
        }
        Err(e) => {
            v.e.status = format!("Couldn't open {}: {e}", path.display());
            log::error("project", v.e.status.clone());
        }
    }
}

/// Save a copy under a new name and carry on working in the copy.
pub fn save_as_dialog(v: &mut View) {
    let name = format!("{}.json", v.s.session.name());
    let Some(mut path) = dialog().set_title("Save show as").set_file_name(name).save_file() else { return };
    if path.extension().is_none() {
        path.set_extension("json");
    }
    v.s.session.path = path;
    save_now(v);
    v.e.status = format!("Saved as {}", v.s.session.name());
}

/// What to open at launch: the last show, else the default file, else the demo.
pub fn startup() -> (PathBuf, Project, bool) {
    let mut candidates = Vec::new();
    if let Some(p) = paths::last_project() {
        candidates.push(p);
    }
    candidates.push(paths::project_file());
    let mut had_shows = false;
    for path in candidates {
        if path.exists() {
            had_shows = true;
            match read(&path) {
                Ok(p) => {
                    log::info("project", format!("opened {}", path.display()));
                    return (path, p, false);
                }
                Err(e) => {
                    // Never autosave over a show we couldn't read: move it aside.
                    let aside = set_aside(&path);
                    log::error("project", format!("couldn't open {}: {e}. Kept it as {}", path.display(), aside.display()));
                }
            }
        }
    }
    // Start on the default file only if it isn't taken by something we couldn't read.
    let path = if paths::project_file().exists() { fresh_path("My show") } else { paths::project_file() };
    (path, Project { composition: Composition::demo(), output: AdvancedOutput::demo() }, !had_shows)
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
        let q = read(&path).unwrap();
        assert_eq!(key(&p), key(&q));
        assert!(!paths::part_of(&path).exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
