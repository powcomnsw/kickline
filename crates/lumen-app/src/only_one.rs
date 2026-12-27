//! One Kickline at a time.
//!
//! On Windows every double-click on the icon opened another one (27 December).
//! Two of them send to the same lights, each its own picture, and save over
//! the same show. Now the second brings the first to the front and goes.
//!
//! The first holds a lock on a file, which the system lets go of however
//! Kickline ends: nothing is left behind by a crash that would keep it shut.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a Kickline without a window may take: one just closed is saving
/// the show and finishing the set being recorded, one just opened has yet to
/// draw. (The installer gives it the same.)
const WAIT: Duration = Duration::from_secs(15);

/// Held for as long as Kickline is open.
pub struct Open(#[allow(dead_code)] Option<File>);

enum Lock {
    Mine(File),
    Taken,
    /// The folder can't be written to, or knows no locks: then Kickline opens
    /// as it always did.
    Unknown(std::io::Error),
}

fn lock(dir: &Path) -> Lock {
    let file = match OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("open.lock")) {
        Ok(f) => f,
        Err(e) => return Lock::Unknown(e),
    };
    match file.try_lock() {
        Ok(()) => Lock::Mine(file),
        Err(TryLockError::WouldBlock) => Lock::Taken,
        Err(TryLockError::Error(e)) => Lock::Unknown(e),
    }
}

/// None: another Kickline is open, and this one has nothing to do.
pub fn or_show_the_other() -> Option<Open> {
    let dir = crate::paths::data_dir();
    let mine = wait_for(&dir, WAIT, || bring_to_front(&dir))?;
    if mine.0.is_some() {
        // (Who it is, for the next one to find its window. Not in the locked file: Windows lets nobody else read that.)
        let _ = std::fs::write(dir.join("open.pid"), std::process::id().to_string());
    }
    Some(mine)
}

/// `shown`: the other one's window was brought to the front.
fn wait_for(dir: &Path, wait: Duration, shown: impl Fn() -> bool) -> Option<Open> {
    let from = Instant::now();
    loop {
        match lock(dir) {
            Lock::Mine(f) => return Some(Open(Some(f))),
            Lock::Unknown(e) => {
                crate::log::warn("app", format!("couldn't tell whether Kickline is open already ({e})"));
                return Some(Open(None));
            }
            Lock::Taken if shown() || from.elapsed() >= wait => return None,
            Lock::Taken => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[cfg(windows)]
fn bring_to_front(dir: &Path) -> bool {
    let pid = std::fs::read_to_string(dir.join("open.pid")).ok().and_then(|s| s.trim().parse().ok());
    pid.is_some_and(win::bring_to_front)
}

/// macOS does this itself for an app that is open.
#[cfg(not(windows))]
fn bring_to_front(_: &Path) -> bool {
    false
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    type Window = *mut c_void;
    const SW_RESTORE: i32 = 9;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(each: extern "system" fn(Window, isize) -> i32, with: isize) -> i32;
        fn GetWindowThreadProcessId(window: Window, pid: *mut u32) -> u32;
        fn IsWindowVisible(window: Window) -> i32;
        fn GetWindowTextW(window: Window, text: *mut u16, most: i32) -> i32;
        fn IsIconic(window: Window) -> i32;
        fn ShowWindowAsync(window: Window, how: i32) -> i32;
        fn SetForegroundWindow(window: Window) -> i32;
    }

    struct Search {
        pid: u32,
        found: Window,
    }

    extern "system" fn each(window: Window, search: isize) -> i32 {
        // SAFETY: `search` is the Search that `bring_to_front` holds during EnumWindows.
        let search = unsafe { &mut *(search as *mut Search) };
        let mut pid = 0;
        let mut text = [0u16; 64];
        // SAFETY: `window` comes from EnumWindows, and both pointers are to live locals of the size given.
        let (seen, n) = unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            if pid != search.pid {
                return 1;
            }
            (IsWindowVisible(window) != 0, GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32))
        };
        // (Its name too: the number may have gone to another program since, and there are windows for the system's use.)
        if seen && String::from_utf16_lossy(&text[..n.max(0) as usize]).starts_with("Kickline") {
            search.found = window;
            return 0;
        }
        1
    }

    /// The program just double-clicked is the one Windows lets do this.
    pub fn bring_to_front(pid: u32) -> bool {
        let mut search = Search { pid, found: std::ptr::null_mut() };
        // SAFETY: `search` outlives the call; the window's handle is only passed back to Windows, which checks it.
        unsafe {
            EnumWindows(each, &raw mut search as isize);
            if search.found.is_null() {
                return false;
            }
            if IsIconic(search.found) != 0 {
                ShowWindowAsync(search.found, SW_RESTORE);
            }
            SetForegroundWindow(search.found);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("kickline-only-one-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Phil could open as many as he liked (27 December).
    #[test]
    fn a_second_kickline_shows_the_first_and_goes() {
        let d = folder("second");
        let first = wait_for(&d, WAIT, || panic!("there is no other")).expect("the first opens");
        let from = Instant::now();
        assert!(wait_for(&d, WAIT, || true).is_none(), "two are open");
        assert!(from.elapsed() < Duration::from_secs(1), "it goes at once");
        drop(first);
        assert!(wait_for(&d, WAIT, || true).is_some(), "closed, it opens again");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Closed and opened again straight away: the old one may still be saving.
    #[test]
    fn one_opened_while_the_last_is_closing_waits_and_opens() {
        let d = folder("closing");
        let first = wait_for(&d, WAIT, || false).unwrap();
        std::thread::scope(|s| {
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                drop(first);
            });
            assert!(wait_for(&d, WAIT, || false).is_some());
        });
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn kickline_opens_where_nothing_can_be_locked() {
        assert!(wait_for(Path::new("/no/such/folder"), WAIT, || false).is_some());
    }
}
