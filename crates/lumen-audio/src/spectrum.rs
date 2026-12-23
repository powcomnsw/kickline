//! A picture of the whole spectrum for set recordings: 64 bands from 30 Hz to
//! 16 kHz, in dB, un-levelled. The lights don't use it; it is recorded so the
//! song-part rules can be worked out from more than six loudness bands.
//! Only computed when asked for (while a set is being recorded).

/// Bands in the picture.
pub const SPECTRUM_BANDS: usize = 64;
/// The lowest and highest frequency shown.
pub const SPECTRUM_HZ: (f32, f32) = (30.0, 16_000.0);
/// The quietest level shown (dB below full scale); 0 in the picture.
pub const SPECTRUM_FLOOR_DB: f32 = -96.0;
/// dB per step of a band's value (0 to 255).
pub const SPECTRUM_DB_STEP: f32 = 96.0 / 255.0;
/// Samples looked at (85 ms at 48 kHz: fine enough to tell a kick's thump from a bassline).
pub const SPECTRUM_WINDOW: usize = 4096;

/// The bands' edges in Hz (one more than there are bands), evenly spaced by pitch.
pub fn spectrum_edges() -> Vec<f32> {
    let (lo, hi) = SPECTRUM_HZ;
    (0..=SPECTRUM_BANDS).map(|i| lo * (hi / lo).powf(i as f32 / SPECTRUM_BANDS as f32)).collect()
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos() as f32, ang.sin() as f32);
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

/// The picture of the newest `SPECTRUM_WINDOW` samples (oldest first), at sample rate `fs`.
pub fn spectrum_of(samples: &[f32], fs: f32) -> [u8; SPECTRUM_BANDS] {
    let n = SPECTRUM_WINDOW;
    let mut out = [0u8; SPECTRUM_BANDS];
    if samples.len() < n || fs <= 0.0 {
        return out;
    }
    let samples = &samples[samples.len() - n..];
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    let mut w2 = 0.0f32;
    for (i, (r, s)) in re.iter_mut().zip(samples).enumerate() {
        let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
        *r = s * w;
        w2 += w * w;
    }
    fft(&mut re, &mut im);
    // Scaled so a full-scale sine reads 0 dB.
    let scale = 4.0 / (n as f32 * w2);
    let power = |k: usize| (re[k] * re[k] + im[k] * im[k]) * scale;
    let bin_hz = fs / n as f32;
    let edges = spectrum_edges();
    for (b, o) in out.iter_mut().enumerate() {
        let (lo, hi) = (edges[b], edges[b + 1]);
        let (k0, k1) = ((lo / bin_hz).ceil() as usize, ((hi / bin_hz).ceil() as usize).min(n / 2));
        let p = if k1 > k0 {
            (k0..k1).map(power).sum::<f32>()
        } else {
            // A band narrower than the FFT's steps (the lowest ones): read between the two nearest.
            let x = ((lo * hi).sqrt() / bin_hz).min((n / 2 - 1) as f32);
            let k = x.floor() as usize;
            power(k) + (power(k + 1) - power(k)) * (x - k as f32)
        };
        let db = 10.0 * p.max(1e-12).log10();
        *o = ((db - SPECTRUM_FLOOR_DB) / SPECTRUM_DB_STEP).round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod study {
    use super::*;

    /// Music files as the set recorder's spectrum picture would show them, 50
    /// pictures a second, for trying out ways of recognising a track from its
    /// sound away from the code. KICKLINE_FILES: the files, comma-separated;
    /// KICKLINE_OUT: a folder for `<file name>.spec` (64 bytes a picture).
    #[test]
    #[ignore]
    fn dump_spectrum_pictures() {
        let (Ok(files), Ok(out)) = (std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let fs = 48_000;
        for f in files.split(',') {
            let path = std::path::Path::new(f.trim());
            let s = crate::trackfile::decode_mono(path, fs).unwrap();
            let mut bytes = Vec::new();
            let mut end = SPECTRUM_WINDOW;
            while end <= s.len() {
                bytes.extend_from_slice(&spectrum_of(&s[end - SPECTRUM_WINDOW..end], fs as f32));
                end += fs as usize / 50;
            }
            let name = path.file_name().unwrap().to_string_lossy();
            std::fs::write(std::path::Path::new(&out).join(format!("{name}.spec")), &bytes).unwrap();
            println!("{name}: {:.1} s, {} pictures", s.len() as f64 / fs as f64, bytes.len() / SPECTRUM_BANDS);
        }
    }
}
