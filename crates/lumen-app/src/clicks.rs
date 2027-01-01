//! Someone who presses everything: words on the pages clicked at random, and
//! keys in between. No page may fail, whatever came before.
//!
//! To compare two versions of the code by what every page shows after every
//! press, when nothing should have changed:
//! `CLICKS=200 YARDSTICK=/tmp/before.txt cargo test -p lumen-app --bin lumen-app -- clicks::`
//! on both, and then `diff`.

use crate::table::{Kickline, Table};
use crate::example_stages;
use eframe::egui::{vec2, Key};
use std::fmt::Write;

/// Opens a window of the computer's own, asks the network, or shows the time.
fn leave_alone(word: &str) -> bool {
    let w = word.to_lowercase();
    w.contains('…') || ["file", "folder", "diagnostics", "report", "check again", "look now", "find controllers", "update now", "its page", "get it", "demo beat", "link", "copy summary", "refresh"].iter().any(|x| w.contains(x))
}

/// The next number of a row that is the same for the same start.
fn next(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 11) as usize
}

fn evening(nth: u64, presses: usize, out: &mut String) {
    let mut seed = 0x9E37_79B9_7F4A_7C15 ^ (nth + 1).wrapping_mul(0xD134_2543_DE82_EF95);
    let mut k = Kickline::with(if nth.is_multiple_of(2) { example_stages::face_show() } else { example_stages::dragon_show() });
    if nth % 3 == 1 {
        k.glass.size = vec2(1440.0, 900.0);
    }
    if nth % 4 == 3 {
        crate::heads::put_examples(&mut k.engine().output);
    }
    const KEYS: [Key; 10] = [Key::P, Key::W, Key::A, Key::H, Key::S, Key::C, Key::F, Key::B, Key::Escape, Key::Escape];
    for i in 0..presses {
        let words = k.words();
        let _ = writeln!(out, "-- {nth}.{i}");
        for (w, r) in &words {
            let _ = writeln!(out, "{:.0} {:.0} {:.0} {:.0} {}", r.left(), r.top(), r.width(), r.height(), w.replace('\n', " "));
        }
        let choice: Vec<_> = words.iter().filter(|(w, _)| !leave_alone(w)).collect();
        let n = next(&mut seed);
        if choice.is_empty() || n.is_multiple_of(8) {
            let key = KEYS[n / 8 % KEYS.len()];
            let _ = writeln!(out, "press {key:?}");
            k.press(key);
        } else {
            let (word, at) = choice[n / 8 % choice.len()];
            let _ = writeln!(out, "click {}", word.replace('\n', " "));
            k.click_at(at.center());
        }
    }
}

#[test]
fn whatever_is_pressed_no_page_fails() {
    let evenings = std::env::var("CLICKS").ok().and_then(|n| n.parse().ok()).unwrap_or(6);
    let mut out = String::new();
    for nth in 0..evenings {
        let mut trail = String::new();
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| evening(nth, 50, &mut trail)));
        let pressed = || trail.lines().filter(|l| l.starts_with("click ") || l.starts_with("press ")).collect::<Vec<_>>();
        assert!(went.is_ok(), "evening {nth}, after {:?}", pressed());
        out += &trail;
    }
    if let Ok(to) = std::env::var("YARDSTICK") {
        std::fs::write(to, out).unwrap();
    }
}
