//! What to do about a fault, where that differs from one system to another.
//!
//! Kickline began on the Mac, and its checks told a DJ on Windows to allow the
//! microphone in the Mac's System Settings. Whatever names a Mac's settings or
//! programs is asked for here, and says which system it is for.

const MAC: bool = cfg!(target_os = "macos");

pub fn no_devices() -> &'static str {
    no_devices_on(MAC)
}
fn no_devices_on(mac: bool) -> &'static str {
    if mac {
        "Install BlackHole to capture rekordbox's output, or connect an audio interface."
    } else {
        "Connect speakers, headphones or an audio interface, then press Refresh in Setup › Music."
    }
}

/// An app's own sound is captured, and there is only silence.
pub fn silent_app() -> &'static str {
    silent_app_on(MAC)
}
fn silent_app_on(mac: bool) -> &'static str {
    if mac {
        "Is a track playing? If so: System Settings › Privacy & Security › Screen & System Audio Recording, allow Kickline (System Audio Recording), then pick the app again."
    } else {
        "Is a track playing? If so, pick the app again in Setup › Music."
    }
}

/// A device is listened to, and there is only silence.
pub fn silent_device() -> &'static str {
    silent_device_on(MAC)
}
fn silent_device_on(mac: bool) -> &'static str {
    if mac {
        "Is music playing? Without the microphone permission there is only silence. With BlackHole, set rekordbox's output (Preferences › Audio) to BlackHole."
    } else {
        "Is music playing? If so, pick the device it plays through in Setup › Music, the one marked (loopback)."
    }
}

/// A device that should send something all the time doesn't.
pub fn nothing_arrives() -> &'static str {
    nothing_arrives_on(MAC)
}
fn nothing_arrives_on(mac: bool) -> &'static str {
    if mac {
        "System Settings › Privacy & Security › Microphone, allow Kickline, then restart it. Also try another device."
    } else {
        "Is it plugged in? Windows can keep programs from an input: Settings › Privacy & security › Microphone, let desktop apps use it. Also try another device."
    }
}

pub fn no_link() -> &'static str {
    no_link_on(MAC)
}
fn no_link_on(mac: bool) -> &'static str {
    if mac {
        "rekordbox: Performance mode, press LINK (global section). Both apps must be on the same network; allow Kickline under Privacy & Security › Local Network."
    } else {
        "rekordbox: Performance mode, press LINK (global section). Both apps must be on the same network, and the firewall must let Kickline through."
    }
}

pub fn lights_fail() -> &'static str {
    lights_fail_on(MAC)
}
fn lights_fail_on(mac: bool) -> &'static str {
    if mac { "Check the cable and the node's IP, and allow Kickline under Privacy & Security › Local Network." } else { "Check the cable and the node's IP, and that the firewall lets Kickline through." }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const OF_A_MAC: [&str; 7] = ["macOS", "System Settings", "BlackHole", "Local Network", "Screen & System Audio", "this Mac", "IAC Driver"];

    #[test]
    fn each_system_gets_its_own_tips() {
        for tip in [no_devices_on, silent_app_on, silent_device_on, nothing_arrives_on, no_link_on, lights_fail_on] {
            assert!(!OF_A_MAC.iter().any(|w| tip(false).contains(w)), "on Windows: {}", tip(false));
            assert_ne!(tip(true), tip(false));
        }
    }

    /// The lines that say it to everyone. One that asks which system it is, in
    /// it or just above, is fine.
    fn to_everyone(code: &str) -> Vec<String> {
        let lines: Vec<&str> = code.lines().collect();
        let tests = lines.windows(2).position(|w| w[0].starts_with("#[cfg(test)]") && w[1].contains("mod ")).unwrap_or(lines.len());
        let asks = |l: &str| l.contains("target_os = \"macos\"") || l.contains("if mac");
        (0..tests)
            .filter(|&i| {
                let l = lines[i].split("//").next().unwrap();
                l.contains('"') && OF_A_MAC.iter().any(|w| l.contains(w)) && !lines[i.saturating_sub(4)..=i].iter().any(|l| asks(l))
            })
            .map(|i| lines[i].trim().to_string())
            .collect()
    }

    fn look(dir: &Path, out: &mut Vec<String>) {
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let (path, name) = (f.path(), f.file_name().into_string().unwrap());
            if path.is_dir() {
                look(&path, out);
            } else if name.ends_with(".rs") && name != "mac_tap.rs" && !name.contains("tests") {
                // (mac_tap.rs is the Mac's own way of capturing an app.)
                out.extend(to_everyone(&std::fs::read_to_string(&path).unwrap()).into_iter().map(|l| format!("{name}: {l}")));
            }
        }
    }

    #[test]
    fn nobody_on_windows_is_sent_to_a_macs_settings() {
        assert_eq!(to_everyone("a(\n\"On macOS: allow it\")").len(), 1, "it is seen");
        assert!(to_everyone("if cfg!(target_os = \"macos\") {\n\"On macOS: allow it\"}").is_empty());
        let (crates, mut out) = (Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap(), Vec::new());
        for c in ["lumen-app", "lumen-audio", "lumen-output", "lumen-core", "lumen-fixtures"] {
            look(&crates.join(c).join("src"), &mut out);
        }
        // (About a choice that is only there on a Mac.)
        out.retain(|l| !l.contains("Automatically comes to the Mac"));
        assert!(out.is_empty(), "ask for these in tips.rs:\n{}", out.join("\n"));
    }
}
