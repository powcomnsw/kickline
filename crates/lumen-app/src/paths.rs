//! Where files go. Apps launched from Finder start in "/", which is
//! read-only, so nothing may be written relative to the working directory.

use std::path::{Path, PathBuf};

/// A folder this computer names. (In tests none: they have a home of their
/// own, so that nothing they save lands in anyone's Kickline.)
fn named(var: &str) -> Option<PathBuf> {
    if cfg!(test) { None } else { std::env::var_os(var).map(PathBuf::from) }
}

fn home() -> PathBuf {
    #[cfg(test)]
    return tests::home();
    #[cfg(not(test))]
    named("HOME").or_else(|| named("USERPROFILE")).unwrap_or_else(std::env::temp_dir)
}

/// The app used to be called Lumen. Move a folder from its old name the first
/// time the new one is needed, so projects, fixtures and settings carry over.
fn migrate(new: &std::path::Path) {
    if new.exists() {
        return;
    }
    let Some(name) = new.file_name().and_then(|n| n.to_str()) else { return };
    let old_name = if name == "kickline" { "lumen" } else { "Lumen" };
    let old = new.with_file_name(old_name);
    if old.is_dir() {
        let _ = std::fs::rename(&old, new);
    }
}

/// Settings, logs and crash reports.
pub fn data_dir() -> PathBuf {
    let d = if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Kickline")
    } else if cfg!(target_os = "windows") {
        named("APPDATA").unwrap_or_else(home).join("Kickline")
    } else {
        named("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share")).join("kickline")
    };
    migrate(&d);
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn crash_dir() -> PathBuf {
    let d = data_dir().join("crashes");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The log of the last times Kickline ran (`log::on_disk`).
pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// User-visible project folder: ~/Documents/Kickline.
pub fn projects_dir() -> PathBuf {
    let d = home().join("Documents").join("Kickline");
    migrate(&d);
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn project_file() -> PathBuf {
    {
        let new = projects_dir().join("kickline_project.json");
        let old = projects_dir().join("lumen_project.json");
        if !new.exists() && old.exists() {
            let _ = std::fs::rename(&old, &new);
        }
        new
    }
}

fn last_project_file() -> PathBuf {
    data_dir().join("last_project.txt")
}

/// The show that was open when Kickline last ran.
pub fn last_project() -> Option<PathBuf> {
    let s = std::fs::read_to_string(last_project_file()).ok()?;
    let p = PathBuf::from(s.trim());
    (!s.trim().is_empty()).then_some(p)
}

pub fn set_last_project(path: &std::path::Path) {
    crate::settings::keep(&last_project_file(), &path.to_string_lossy());
    add_recent(path);
}

fn recent_file() -> PathBuf {
    data_dir().join("recent_shows.txt")
}

/// Shows opened lately, newest first, only those that still exist.
pub fn recent_projects() -> Vec<PathBuf> {
    std::fs::read_to_string(recent_file())
        .unwrap_or_default()
        .lines()
        .map(|l| PathBuf::from(l.trim()))
        .filter(|p| !p.as_os_str().is_empty() && p.exists())
        .collect()
}

fn add_recent(path: &std::path::Path) {
    let mut list = recent_projects();
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(10);
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().to_string()).collect();
    crate::settings::keep(&recent_file(), &text.join("\n"));
}

/// Where automatic backups of a show go: ~/Documents/Kickline/Backups/<show>/
pub fn backups_dir(show: &std::path::Path) -> PathBuf {
    let stem = show.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "show".into());
    projects_dir().join("Backups").join(stem)
}

/// Your own fixture files (.qxf), scanned by the fixture library.
pub fn fixtures_dir() -> PathBuf {
    let d = projects_dir().join("Fixtures");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Effect files (.kickfx): the ones got from the library, and your own.
pub fn effects_dir() -> PathBuf {
    let d = projects_dir().join("Effects");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Folders the fixture library scans: yours, plus an installed QLC+'s user fixtures.
pub fn fixture_folders() -> Vec<PathBuf> {
    let mut v = vec![fixtures_dir()];
    let qlc = if cfg!(target_os = "macos") {
        vec![home().join("Library/Application Support/QLC+/fixtures")]
    } else if cfg!(target_os = "windows") {
        vec![home().join("QLC+/Fixtures"), named("APPDATA").unwrap_or_else(home).join("qlcplus/fixtures")]
    } else {
        vec![home().join(".qlcplus/fixtures")]
    };
    v.extend(qlc.into_iter().filter(|p| p.is_dir()));
    v
}

/// Reports go on the Desktop so they're easy to find and send.
pub fn reports_dir() -> PathBuf {
    let desk = home().join("Desktop");
    if desk.is_dir() {
        desk
    } else {
        projects_dir()
    }
}

/// Where a file is written before it takes the place of the one that is there.
pub fn part_of(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    file.with_file_name(name)
}

/// Write a file whole, or not at all: what was there stays if it can't be.
pub fn write_whole(file: &Path, what: &[u8]) -> std::io::Result<()> {
    let part = part_of(file);
    let done = std::fs::write(&part, what).and_then(|()| std::fs::rename(&part, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// Show a file in Finder / Explorer / the file manager.
pub fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn();
}

/// Open a page in the browser, or a file with the program for it.
pub fn open(what: &std::ffi::OsStr) {
    let with = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(with).arg(what).spawn();
}

/// UTC timestamp "2026-11-17T04:51:00Z" and a filename-safe "20261117-045100".
pub fn timestamp() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem / 60) % 60, rem % 60);
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if mo <= 2 { 1 } else { 0 };
    (
        format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z"),
        format!("{y:04}{mo:02}{d:02}-{h:02}{m:02}{s:02}"),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::LazyLock;

    /// For this run of the tests; those of runs long over are cleared away.
    static HOME: LazyLock<PathBuf> = LazyLock::new(|| {
        let ours = |n: &str| n.starts_with("kickline-tests-");
        for old in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten().filter(|e| ours(&e.file_name().to_string_lossy())) {
            let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a.as_secs() > 6 * 3600) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
        std::env::temp_dir().join(format!("kickline-tests-{}", std::process::id()))
    });

    /// Each test has one of its own: they run side by side, and what one left
    /// (a wide list of lights) was there for the next on the Mac, where they
    /// came in another order. A test's thread has the test's name; what it
    /// starts in the background hasn't, and has the one they all share.
    pub fn home() -> PathBuf {
        let me = std::thread::current();
        let name = me.name().filter(|n| n.contains("::")).map_or("background".into(), |n| n.replace("::", "."));
        HOME.join(name)
    }

    #[test]
    fn tests_have_a_home_of_their_own() {
        for d in [super::data_dir(), super::projects_dir(), super::fixtures_dir(), super::logs_dir()] {
            assert!(d.starts_with(home()), "{} is somebody's", d.display());
        }
        let other = std::thread::Builder::new().name("paths::tests::another".into()).spawn(super::data_dir).unwrap().join().unwrap();
        assert!(!other.starts_with(home()), "another test has another");
    }

    #[test]
    fn timestamp_shape() {
        let (iso, file) = super::timestamp();
        assert_eq!(iso.len(), 20);
        assert!(iso.ends_with('Z'));
        assert_eq!(file.len(), 15);
        assert!(iso.starts_with("20"));
    }
}
