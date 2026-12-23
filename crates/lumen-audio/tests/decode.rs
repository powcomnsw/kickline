//! Reading the music files themselves, for Kickline's own measurements of a
//! track. Each fixture is 0.6 s of a 440 Hz tone, made with ffmpeg.

use lumen_audio::trackfile::decode_mono;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// How many times a second the sound crosses zero going up: its pitch, for a plain tone.
fn pitch(samples: &[f32], rate: f32) -> f32 {
    // (The middle of the file: encoders pad the ends with silence.)
    let mid = &samples[samples.len() / 4..samples.len() * 3 / 4];
    let ups = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    ups as f32 / (mid.len() as f32 / rate)
}

#[test]
fn every_format_a_dj_plays_decodes_to_the_same_mono_sound() {
    // MP3, AAC and Apple Lossless in .m4a, FLAC, WAV, AIFF; stereo and mono; 22.05 to 48 kHz.
    for name in ["tone.mp3", "tone-48k-mono.mp3", "tone.m4a", "tone-alac.m4a", "tone.flac", "tone.wav", "tone.aiff"] {
        let s = decode_mono(&fixture(name), 22_050).unwrap_or_else(|e| panic!("{name}: {e}"));
        let secs = s.len() as f32 / 22_050.0;
        assert!((0.55..0.75).contains(&secs), "{name}: {secs} s");
        let hz = pitch(&s, 22_050.0);
        assert!((430.0..450.0).contains(&hz), "{name}: {hz} Hz");
        let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((0.05..=1.0).contains(&peak), "{name}: peak {peak}");
    }
}

#[test]
fn a_file_that_is_missing_or_not_audio_says_so() {
    let e = decode_mono(&fixture("no-such-file.mp3"), 22_050).unwrap_err();
    assert!(e.contains("no-such-file.mp3"), "{e}");
    let e = decode_mono(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"), 22_050).unwrap_err();
    assert!(e.contains("Cargo.toml"), "{e}");
}

/// How long a real track takes: KICKLINE_AUDIO=/path/to/track.mp3
/// cargo test --release -p lumen-audio --test decode timing -- --ignored --nocapture
#[test]
#[ignore]
fn timing() {
    let Ok(path) = std::env::var("KICKLINE_AUDIO") else { return };
    let t0 = std::time::Instant::now();
    let s = decode_mono(&PathBuf::from(&path), 22_050).unwrap();
    let decoded = t0.elapsed();
    let beats: Vec<f64> = (0..).map(|b| b as f64 * 60.0 / 175.0).take_while(|t| *t < s.len() as f64 / 22_050.0).collect();
    let m = lumen_audio::trackmap::measure(&s, 22_050.0, &beats).unwrap();
    println!("{path}: {:.0} s of sound, decoded in {:.2} s, measured in {:.2} s, {} beats", s.len() as f32 / 22_050.0, decoded.as_secs_f32(), (t0.elapsed() - decoded).as_secs_f32(), m.kick.len());
}
