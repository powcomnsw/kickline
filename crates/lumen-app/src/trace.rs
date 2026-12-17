//! A once-a-second record of the clock, the music, Auto and the output for
//! the last 15 minutes. It goes into the diagnostics report, so that "the
//! sync felt worse" or "the lights went out" can be looked at afterwards
//! instead of guessed at.

use serde::Serialize;
use std::collections::VecDeque;
use std::net::Ipv4Addr;

/// One second of the show.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Sample {
    /// Seconds since the app started.
    pub t: f64,
    /// Where the beat came from: AUDIO, LINK or MANUAL.
    pub clock: &'static str,
    /// The beat followed Link's grid (rekordbox's own) rather than the tracker's.
    pub link_beat: bool,
    /// The beat could be trusted.
    pub steady: bool,
    /// The tempo the lights used.
    pub tempo: f64,
    /// What the beat tracker heard, how sure it was, and whether it was locked.
    pub audio_tempo: f64,
    pub audio_conf: f32,
    pub locked: bool,
    pub link_peers: u64,
    pub link_tempo: f64,
    /// Link's beat minus the audio's, in beats (folded to the same tempo);
    /// none when either is missing or the tempos disagree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_offset_beats: Option<f64>,
    /// How far back the newest kick or snare was timed when the beat tracker
    /// took it (its sound's age plus the driver's input delay), and that delay.
    pub hit_age_ms: f32,
    pub input_ms: f32,
    /// Loudness, and hits heard in this second.
    pub level: f32,
    pub kicks: u64,
    pub snares: u64,
    pub section: &'static str,
    pub auto: bool,
    pub look: String,
    /// Auto was on alone, so the user's own layers were silent.
    pub mine_muted: bool,
    pub output_on: bool,
    /// DMX packets and errors in this second.
    pub packets: u64,
    pub errors: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Each lumiverse's port: "en9", "en9 not connected" or "auto".
    pub ports: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Where in the track Kickline had found the DJ: how sure (beat, bar or
    /// place), the track, the place and the match score.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lock: String,
    /// The tempos the beat tracker searched (the track's pitch range when guided).
    pub search_bpm: (f64, f64),
    /// The newest track in rekordbox's history.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub track: String,
}

/// The rolling record.
#[derive(Debug, Default)]
pub struct Trace {
    samples: VecDeque<Sample>,
    next_at: f64,
    last_hits: Option<[u64; 2]>,
    last_out: Option<(u64, u64)>,
}

impl Trace {
    /// 15 minutes at one a second.
    pub const KEEP: usize = 900;

    /// Time for the next sample.
    pub fn due(&self, t: f64) -> bool {
        t >= self.next_at
    }

    /// Hits and DMX counts since the last sample (the totals only ever grow,
    /// but a restarted sender or audio source starts again from zero).
    pub fn deltas(&mut self, hits: [u64; 2], packets: u64, errors: u64) -> ([u64; 2], u64, u64) {
        let h = match self.last_hits {
            Some(p) => [hits[0].saturating_sub(p[0]), hits[1].saturating_sub(p[1])],
            None => [0, 0],
        };
        let (p, e) = match self.last_out {
            Some((p0, e0)) if packets >= p0 && errors >= e0 => (packets - p0, errors - e0),
            Some(_) => (packets, errors),
            None => (0, 0),
        };
        self.last_hits = Some(hits);
        self.last_out = Some((packets, errors));
        (h, p, e)
    }

    pub fn push(&mut self, s: Sample) {
        self.next_at = s.t.floor() + 1.0;
        if self.samples.len() >= Self::KEEP {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    /// The newest `n` samples, oldest first.
    pub fn recent(&self, n: usize) -> Vec<Sample> {
        self.samples.iter().skip(self.samples.len().saturating_sub(n)).cloned().collect()
    }

    pub fn samples(&self) -> Vec<Sample> {
        self.samples.iter().cloned().collect()
    }

    /// DMX errors in the last `secs` seconds before `now`.
    pub fn errors_in_last(&self, now: f64, secs: f64) -> u64 {
        self.samples.iter().rev().take_while(|s| s.t > now - secs).map(|s| s.errors).sum()
    }

    /// Seconds in the last `secs` that followed Link's grid, and that had Link
    /// with a tempo of its own.
    pub fn link_share(&self, now: f64, secs: f64) -> (usize, usize) {
        let recent = self.samples.iter().rev().take_while(|s| s.t > now - secs);
        let (mut followed, mut with_link) = (0, 0);
        for s in recent.filter(|s| s.link_peers > 0) {
            with_link += 1;
            if s.link_beat {
                followed += 1;
            }
        }
        (followed, with_link)
    }
}

/// Link's beat minus the audio's, in beats, once Link's tempo is folded to
/// the audio's (half or double). None when the tempos aren't the same song.
pub fn link_offset(audio_tempo: f64, audio_beat: f64, link_tempo: f64, link_beat: f64) -> Option<f64> {
    if !lumen_core::clock::same_tempo(audio_tempo, link_tempo, 0.015) {
        return None;
    }
    let r = lumen_core::clock::fold_to(link_tempo, audio_tempo) / link_tempo;
    let lb = link_beat * r;
    Some(lb + (audio_beat - lb).round() - audio_beat)
}

/// Interfaces that share a subnet: macOS picks one of them for the lights,
/// and it may be Wi-Fi.
pub fn shared_subnets(ifaces: &[(String, Ipv4Addr, Ipv4Addr)]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (i, (a, ip_a, mask_a)) in ifaces.iter().enumerate() {
        for (b, ip_b, mask_b) in &ifaces[i + 1..] {
            let (na, nb) = (u32::from(*ip_a) & u32::from(*mask_a), u32::from(*ip_b) & u32::from(*mask_b));
            if mask_a == mask_b && na == nb && a != b {
                out.push((a.clone(), b.clone(), format!("{}/{}", Ipv4Addr::from(na), u32::from(*mask_a).count_ones())));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: f64) -> Sample {
        Sample { t, ..Default::default() }
    }

    #[test]
    fn keeps_the_last_fifteen_minutes_one_a_second() {
        let mut tr = Trace::default();
        assert!(tr.due(0.0));
        tr.push(at(0.2));
        assert!(!tr.due(0.9) && tr.due(1.0));
        for i in 1..2000 {
            tr.push(at(i as f64));
        }
        let s = tr.samples();
        assert_eq!(s.len(), Trace::KEEP);
        assert_eq!(s.last().unwrap().t, 1999.0);
    }

    #[test]
    fn counts_what_happened_since_the_last_second_even_after_a_restart() {
        let mut tr = Trace::default();
        assert_eq!(tr.deltas([10, 4], 100, 0), ([0, 0], 0, 0));
        assert_eq!(tr.deltas([13, 6], 142, 2), ([3, 2], 42, 2));
        // The sender restarted: its counts start again.
        assert_eq!(tr.deltas([13, 6], 40, 0), ([0, 0], 40, 0));
    }

    #[test]
    fn recent_errors_ignore_an_old_blip() {
        let mut tr = Trace::default();
        for i in 0..200 {
            let mut s = at(i as f64);
            s.errors = if i < 10 { 500 } else { 0 };
            tr.push(s);
        }
        assert_eq!(tr.errors_in_last(199.0, 60.0), 0);
        assert_eq!(tr.errors_in_last(199.0, 200.0), 5000);
    }

    #[test]
    fn link_offset_folds_half_and_double_and_skips_another_tempo() {
        let o = link_offset(128.0, 10.0, 128.0, 500.06).unwrap();
        assert!((o - 0.06).abs() < 1e-9, "{o}");
        let o = link_offset(128.0, 12.05, 128.0, 499.9).unwrap();
        assert!((o + 0.15).abs() < 1e-9, "{o}");
        let o = link_offset(128.0, 30.0, 64.0, 250.02).unwrap();
        assert!((o - 0.04).abs() < 1e-9, "{o}");
        assert_eq!(link_offset(159.93, 10.0, 169.88, 500.0), None);
    }

    #[test]
    fn link_share_counts_only_seconds_with_link() {
        let mut tr = Trace::default();
        for i in 0..30 {
            let mut s = at(i as f64);
            s.link_peers = if i < 10 { 0 } else { 1 };
            s.link_beat = i >= 20;
            tr.push(s);
        }
        assert_eq!(tr.link_share(29.0, 60.0), (10, 20));
    }

    #[test]
    fn wifi_and_ethernet_on_one_subnet_are_named() {
        let m = Ipv4Addr::new(255, 255, 255, 0);
        let ifaces = vec![
            ("en0".to_string(), Ipv4Addr::new(192, 168, 1, 131), m),
            ("en9".to_string(), Ipv4Addr::new(192, 168, 1, 100), m),
            ("en5".to_string(), Ipv4Addr::new(10, 0, 0, 2), m),
        ];
        assert_eq!(shared_subnets(&ifaces), vec![("en0".into(), "en9".into(), "192.168.1.0/24".into())]);
        assert!(shared_subnets(&ifaces[1..]).is_empty());
    }
}
