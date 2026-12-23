//! Reading a music file into plain mono sound, for Kickline's own
//! measurements of a track (not for playing).

use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// The longest file read whole (a DJ mix as one file would take hundreds of megabytes).
pub const MAX_MINUTES: u32 = 15;

/// The whole file as mono samples at `rate` a second. MP3, AAC and Apple
/// Lossless in .m4a, FLAC, WAV and AIFF.
pub fn decode_mono(path: &Path, rate: u32) -> Result<Vec<f32>, String> {
    let name = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unreadable = |e: &dyn std::fmt::Display| format!("{name}: not a music file Kickline can read ({e})");
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| unreadable(&e))?;
    let track = format.default_track(TrackType::Audio).ok_or_else(|| unreadable(&"no sound in it"))?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| unreadable(&"no sound in it"))?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| unreadable(&e))?;
    let mut out = Vec::new();
    let mut frames: Vec<f32> = Vec::new();
    // Down to `rate` by averaging the samples that fall in each output step:
    // rough, and enough for measuring levels.
    let (mut phase, mut sum, mut n) = (0.0f64, 0.0f32, 0u32);
    let limit = rate as usize * 60 * MAX_MINUTES as usize;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) if out.is_empty() => return Err(unreadable(&e)),
            Err(_) => break,
        };
        if packet.track_id != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            // A damaged stretch: skip it and carry on.
            Err(Error::DecodeError(_)) => continue,
            Err(e) if out.is_empty() => return Err(unreadable(&e)),
            Err(_) => break,
        };
        let channels = audio.spec().channels().count().max(1);
        let step = rate as f64 / audio.spec().rate().max(1) as f64;
        frames.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut frames);
        for frame in frames.chunks_exact(channels) {
            sum += frame.iter().sum::<f32>() / channels as f32;
            n += 1;
            phase += step;
            if phase >= 1.0 {
                let v = sum / n as f32;
                while phase >= 1.0 {
                    out.push(v);
                    phase -= 1.0;
                }
                (sum, n) = (0.0, 0);
            }
        }
        if out.len() > limit {
            return Err(format!("{name}: longer than {MAX_MINUTES} minutes, not measured"));
        }
    }
    if out.is_empty() {
        return Err(unreadable(&"no sound in it"));
    }
    Ok(out)
}
