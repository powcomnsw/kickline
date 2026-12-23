//! A video of effect files moving, for looking at new ones before they go in
//! the library. Needs ffmpeg.
//!
//!     cargo run --release -p lumen-core --example effect_preview -- out.mp4 \
//!         effects/shockwave.kickfx effects/shockwave.kickfx:drum=1
//!
//! One picture for each file, three across; `:slider=value,...` moves sliders.
//! Eight seconds at 120 BPM (`--seconds=16` first for longer), with drums that fade as Kickline hears them.

use lumen_core::fx::{EffectFile, Player};
use lumen_core::{AudioBand, AudioBands, Frame, Paint, StripPixel};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

const PALETTE: [[f32; 3]; 4] = [[1.0, 0.1, 0.0], [0.0, 0.45, 1.0], [1.0, 0.75, 0.0], [1.0, 0.0, 0.45]];
/// Lights in a picture, and how many dots across each light is.
const LIGHTS: (usize, usize) = (64, 36);
const DOT: usize = 6;
const GAP: usize = 24;
const LABEL: usize = 32;
const FPS: usize = 30;
const BPM: f64 = 120.0;

/// Kick on every beat, snare on every second, hi-hats twice a beat. The fades
/// are the analyser's own (`pulse_decay`).
fn drums(beat: f64) -> AudioBands {
    let hit = |beats_ago: f64, decay: f64| (-(beats_ago * 60.0 / BPM) / decay).exp() as f32;
    let n = beat as u64;
    let mut a = AudioBands::default();
    let (kick, hat) = (hit(beat.fract(), 0.18), hit((beat * 2.0).fract() / 2.0, 0.07));
    a.set(AudioBand::Kick, kick);
    a.set(AudioBand::Snare, if n % 2 == 1 { hit(beat.fract(), 0.15) } else { 0.0 });
    a.set(AudioBand::HiHat, hat);
    a.set(AudioBand::Sub, 0.3 + 0.6 * kick);
    // A bassline under the kick, some notes louder than others.
    let loud = [0.95, 0.6, 0.8, 0.5, 1.0, 0.7, 0.55, 0.85][n as usize % 8];
    a.set(AudioBand::Bass, 0.15 + loud * hit(beat.fract(), 0.28) * 0.8);
    a.set(AudioBand::LowMid, 0.25 + 0.35 * hit((beat * 1.5).fract() / 1.5, 0.2));
    a.set(AudioBand::HighMid, 0.4);
    a.set(AudioBand::High, 0.2 + 0.3 * hat);
    a.hits = [n + 1, n.div_ceil(2), (beat * 2.0) as u64 + 1, n + 1, n / 4 + 1];
    a
}

fn draw(p: &Player) -> Frame {
    let (w, h) = LIGHTS;
    let mut f = Frame::transparent(w, h);
    if !p.effect.is_strip() {
        p.draw(&mut f);
        return f;
    }
    // Strips, four rows apart.
    for y in (0..h).filter(|y| y % 4 == 1) {
        for x in 0..w {
            f.pixels[y * w + x] = p.shade(StripPixel { fixture: y / 4, fixtures: h / 4, index: x, count: w, x: x as f32 / (w - 1) as f32, y: 0.0 });
        }
    }
    f
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let seconds = args.first().and_then(|a| a.strip_prefix("--seconds=")?.parse().ok());
    if seconds.is_some() {
        args.remove(0);
    }
    let Some((out, files)) = args.split_first().filter(|a| !a.1.is_empty()) else {
        eprintln!("effect_preview [--seconds=8] <out.mp4> <file.kickfx[:slider=value,...]>...");
        std::process::exit(2);
    };
    let shown: Vec<_> = files
        .iter()
        .map(|f| {
            let (path, sliders) = f.split_once(".kickfx:").map_or((f.clone(), ""), |(p, s)| (format!("{p}.kickfx"), s));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let e = Arc::new(EffectFile::read(&text).unwrap_or_else(|e| panic!("{path}: {e}")));
            let set: std::collections::BTreeMap<String, f32> = sliders
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.split_once('=').and_then(|(k, v)| Some((k.to_string(), v.parse().ok()?))).unwrap_or_else(|| panic!("{s}: should be slider=value")))
                .collect();
            let names: Vec<String> = set
                .iter()
                .map(|(k, v)| format!("{} {v}", e.settings.iter().find(|s| s.id == *k).unwrap_or_else(|| panic!("{path} has no slider {k}")).name))
                .collect();
            let label = if names.is_empty() { e.name.clone() } else { format!("{}  ({})", e.name, names.join(", ")) };
            (e, set, label)
        })
        .collect();

    let (pw, ph) = (LIGHTS.0 * DOT, LIGHTS.1 * DOT);
    let cols = if shown.len() == 4 { 2 } else { shown.len().min(3) };
    let (w, h) = (GAP + cols * (pw + GAP), GAP / 2 + shown.len().div_ceil(cols) * (ph + LABEL + GAP / 2));
    let at = |i: usize| (GAP + i % cols * (pw + GAP), GAP / 2 + LABEL + i / cols * (ph + LABEL + GAP / 2));
    let labels: Vec<String> = shown
        .iter()
        .enumerate()
        .map(|(i, (_, _, l))| {
            let plain: String = l.chars().filter(|c| c.is_alphanumeric() || " .,()-".contains(*c)).collect();
            format!("drawtext=text='{plain}':x={}:y={}:fontsize={}:fontcolor=0xf0e8e0", at(i).0, at(i).1 - 25, (pw * 9 / 5 / plain.len().max(1)).clamp(10, 18))
        })
        .collect();
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "-"])
        .args(["-vf", &labels.join(","), "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart", out])
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg should be installed");
    let mut pipe = ffmpeg.stdin.take().expect("piped");
    let round = |x: usize, y: usize| {
        let c = (DOT as f32 - 1.0) / 2.0;
        (DOT as f32 / 2.0 + 0.1 - (x as f32 - c).hypot(y as f32 - c)).clamp(0.0, 1.0)
    };
    for f in 0..FPS * seconds.unwrap_or(8) {
        let beat = f as f64 / FPS as f64 * BPM / 60.0;
        let mut pic = [18u8, 15, 13].repeat(w * h);
        for (i, (e, set, _)) in shown.iter().enumerate() {
            let lit = draw(&Player::new(e.clone(), set, Paint::Slot(1), beat, &drums(beat), &PALETTE));
            let (x0, y0) = at(i);
            for y in 0..ph {
                for x in 0..pw {
                    let p = lit.get(x / DOT, y / DOT);
                    let k = round(x % DOT, y % DOT);
                    let o = ((y0 + y) * w + x0 + x) * 3;
                    for (d, c) in pic[o..o + 3].iter_mut().zip([p.r, p.g, p.b]) {
                        *d = ((c * p.a).clamp(0.055, 1.0) * k * 255.0) as u8;
                    }
                }
            }
        }
        pipe.write_all(&pic).expect("ffmpeg stopped");
    }
    drop(pipe);
    assert!(ffmpeg.wait().is_ok_and(|s| s.success()), "ffmpeg couldn't make the video");
    println!("{out}");
}
