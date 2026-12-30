//! Probe + report. "Run probe" checks the system, network, audio, project and
//! performance; "Export report" writes everything to one JSON file on the
//! Desktop that can be sent for troubleshooting.

use crate::engine::AudioSource;
use crate::log::{self, Level};
use crate::{paths, View};
use eframe::egui::{self, Color32, RichText};
use lumen_fixtures::{AdvancedOutput, Protocol};
use lumen_output::{explain_send_error, ArtNode};
use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Status {
    Pass,
    Info,
    Warn,
    Fail,
}

impl Status {
    /// The word beside a check, and its colour. (Words: the symbols this had came out as little blue pictures on Windows.)
    fn icon(self) -> (&'static str, Color32) {
        match self {
            Status::Pass => ("Pass", crate::theme::current().ok),
            Status::Info => ("Note", crate::theme::current().weak),
            Status::Warn => ("Warning", crate::theme::current().warn),
            Status::Fail => ("Problem", crate::theme::current().err),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub category: &'static str,
    pub name: String,
    pub status: Status,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

fn check(
    category: &'static str,
    name: impl Into<String>,
    status: Status,
    detail: impl Into<String>,
) -> Check {
    Check {
        category,
        name: name.into(),
        status,
        detail: detail.into(),
        hint: None,
    }
}

impl Check {
    fn hint(mut self, h: impl Into<String>) -> Self {
        self.hint = Some(h.into());
        self
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct NodeInfo {
    pub ip: String,
    pub short_name: String,
    pub long_name: String,
    pub universes: Vec<u16>,
}

impl From<&ArtNode> for NodeInfo {
    fn from(n: &ArtNode) -> Self {
        NodeInfo {
            ip: n.ip.to_string(),
            short_name: n.short_name.clone(),
            long_name: n.long_name.clone(),
            universes: n.universes.clone(),
        }
    }
}

/// Rolling performance and audio-health numbers, updated every frame.
#[derive(Default)]
pub struct Metrics {
    pub frame_ms: std::collections::VecDeque<f32>,
    pub render_ms: f32,
    pub dmx_ms: f32,
    pub audio_cb_per_sec: f64,
    pub audio_peak: f32,
    pub audio_secs_since_sound: Option<f64>,
    pub audio_errors_seen: u64,
    last_audio_sample: Option<(std::time::Instant, u64)>,
    pub hits_at_start: [u64; 3],
    pub audio_started: Option<std::time::Instant>,
    /// Engine send intervals (ms).
    pub output_ms: std::collections::VecDeque<f32>,
    /// Detected hit -> DMX packet sent (ms), smoothed.
    hit_ms: f32,
    hit_count: u64,
    pub input_latency_ms: f32,
}

impl Metrics {
    pub fn frame(&mut self, dt_ms: f32) {
        if self.frame_ms.len() >= 600 {
            self.frame_ms.pop_front();
        }
        self.frame_ms.push_back(dt_ms);
    }

    pub fn output_tick(&mut self, dt_ms: f32) {
        if self.output_ms.len() >= 400 {
            self.output_ms.pop_front();
        }
        self.output_ms.push_back(dt_ms);
    }

    /// Packets per second actually achieved.
    pub fn output_hz(&self) -> f32 {
        if self.output_ms.is_empty() {
            return 0.0;
        }
        let avg = self.output_ms.iter().sum::<f32>() / self.output_ms.len() as f32;
        if avg > 0.0 {
            1000.0 / avg
        } else {
            0.0
        }
    }

    pub fn note_hit_latency(&mut self, ms: f32, _early_send: bool) {
        self.hit_count += 1;
        if self.hit_count == 1 {
            self.hit_ms = ms;
        } else {
            self.hit_ms += (ms - self.hit_ms) * 0.2;
        }
    }

    /// (smoothed ms from hit detection to DMX sent, number of hits measured)
    pub fn hit_latency(&self) -> (f32, u64) {
        (self.hit_ms, self.hit_count)
    }

    pub fn reset_audio(&mut self) {
        self.hit_ms = 0.0;
        self.hit_count = 0;
        self.input_latency_ms = 0.0;
        self.last_audio_sample = None;
        self.audio_errors_seen = 0;
    }

    pub fn smooth(v: &mut f32, x: f32) {
        *v += (x - *v) * 0.05;
    }

    fn frame_stats(&self) -> (f32, f32, f32) {
        Self::stats(&self.frame_ms)
    }

    fn stats(src: &std::collections::VecDeque<f32>) -> (f32, f32, f32) {
        if src.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut v: Vec<f32> = src.iter().copied().collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let p95 = v[(v.len() as f32 * 0.95) as usize - usize::from(v.len() > 1)];
        (avg, p95, *v.last().unwrap())
    }

    /// Once per second: callback rate and peak of the live input.
    pub fn sample_audio(&mut self, audio: &AudioSource) {
        let AudioSource::Live(input) = audio else {
            self.last_audio_sample = None;
            self.audio_cb_per_sec = 0.0;
            self.audio_secs_since_sound = None;
            return;
        };
        let now = std::time::Instant::now();
        let cbs = input
            .health
            .callbacks
            .load(std::sync::atomic::Ordering::Relaxed);
        match self.last_audio_sample {
            Some((t, prev)) if now.duration_since(t) >= Duration::from_secs(1) => {
                self.audio_cb_per_sec = (cbs - prev) as f64 / now.duration_since(t).as_secs_f64();
                self.audio_peak = input.health.take_peak();
                let last = input
                    .health
                    .last_sound_ms
                    .load(std::sync::atomic::Ordering::Relaxed);
                let age = input.started.elapsed().as_secs_f64() - last as f64 / 1000.0;
                self.audio_secs_since_sound = Some(if last == 0 {
                    input.started.elapsed().as_secs_f64()
                } else {
                    age
                });
                self.last_audio_sample = Some((now, cbs));
                self.input_latency_ms = input
                    .health
                    .input_latency_us
                    .load(std::sync::atomic::Ordering::Relaxed)
                    as f32
                    / 1000.0;
                let errs = input
                    .health
                    .errors
                    .load(std::sync::atomic::Ordering::Relaxed);
                if errs > self.audio_errors_seen {
                    let msg = input
                        .health
                        .last_error
                        .lock()
                        .ok()
                        .and_then(|e| e.clone())
                        .unwrap_or_default();
                    log::warn("audio", format!("stream error ({} total): {msg}", errs));
                    self.audio_errors_seen = errs;
                }
            }
            None => self.last_audio_sample = Some((now, cbs)),
            _ => {}
        }
    }
}

struct NetResult {
    checks: Vec<Check>,
    nodes: Vec<ArtNode>,
}

#[derive(Default)]
pub struct State {
    pub checks: Vec<Check>,
    pub nodes: Vec<NodeInfo>,
    rx: Option<Receiver<NetResult>>,
    pub last_export: Option<PathBuf>,
    pub note: String,
    pub include_project: bool,
    pub gpu: String,
    pub ran_once: bool,
    pub copied: bool,
}

impl State {
    pub fn new(gpu: String) -> Self {
        State {
            include_project: true,
            gpu,
            ..Default::default()
        }
    }

    pub fn running(&self) -> bool {
        self.rx.is_some()
    }

    pub fn summary_counts(&self) -> (usize, usize, usize) {
        let c = |s| self.checks.iter().filter(|c| c.status == s).count();
        (c(Status::Pass), c(Status::Warn), c(Status::Fail))
    }
}

/// The answer to "am I ready to play?": ready or not, and the one thing to fix.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub ready: bool,
    pub fix: Option<String>,
}

/// Judge a set of checks plus the live state of the show. The first failure
/// is the thing to fix; warnings leave you ready but are named.
pub fn verdict(checks: &[Check], output_on: bool, music_on: bool, auto_on: bool) -> Verdict {
    let text = |c: &Check| match &c.hint {
        Some(h) => format!("{}: {} {}", c.name, c.detail, h),
        None => format!("{}: {}", c.name, c.detail),
    };
    if let Some(c) = checks.iter().find(|c| c.status == Status::Fail) {
        return Verdict { ready: false, fix: Some(text(c)) };
    }
    if !output_on {
        return Verdict { ready: false, fix: Some("DMX output is off. Switch it on (top bar).".into()) };
    }
    if !music_on {
        return Verdict { ready: false, fix: Some("No music source. Pick one in Setup › Music (or play something in rekordbox).".into()) };
    }
    if !auto_on {
        return Verdict { ready: true, fix: Some("Auto is off: you're playing the lights by hand.".into()) };
    }
    Verdict { ready: true, fix: checks.iter().find(|c| c.status == Status::Warn).map(text) }
}

// ---------------------------------------------------------------- checks

fn system_checks(app: &View) -> Vec<Check> {
    let mut v = vec![
        check(
            "System",
            "Kickline",
            Status::Info,
            format!("version {}", crate::version_and_build()),
        ),
        check(
            "System",
            "Platform",
            Status::Info,
            format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH),
        ),
        check(
            "System",
            "Graphics",
            Status::Info,
            if app.diag.gpu.is_empty() {
                "unknown".to_string()
            } else {
                app.diag.gpu.clone()
            },
        ),
        check(
            "System",
            "Uptime",
            Status::Info,
            format!("{:.0} s", log::uptime()),
        ),
    ];
    let pf = paths::project_file();
    let writable = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::projects_dir().join(".write-test"))
        .is_ok();
    let _ = std::fs::remove_file(paths::projects_dir().join(".write-test"));
    v.push(if writable {
        check(
            "System",
            "Project folder",
            Status::Pass,
            pf.display().to_string(),
        )
    } else {
        check(
            "System",
            "Project folder",
            Status::Fail,
            format!("can't write to {}", paths::projects_dir().display()),
        )
        .hint("Check permissions on ~/Documents/Kickline.")
    });
    let off = lumen_core::fx::registry::switched_off();
    let fx = app.s.fx.shown();
    let effects = lumen_core::fx::registry::all().len();
    if off.is_empty() && fx.errors.is_empty() {
        v.push(check("System", "Effect files", Status::Pass, format!("{effects} loaded")));
    } else {
        let bad: Vec<String> = off.iter().map(|(e, why)| format!("{}: {why}", e.name)).chain(fx.errors.iter().map(|(f, why)| format!("{f}: {why}"))).collect();
        v.push(check("System", "Effect files", Status::Warn, format!("{effects} loaded. {}", bad.join("; "))).hint("See Set up, Effects library."));
    }
    let crashes = log::previous_crashes();
    if crashes.is_empty() {
        v.push(check(
            "System",
            "Crashes",
            Status::Pass,
            "no crash reports from earlier sessions",
        ));
    } else {
        let first = crashes
            .last()
            .map(|(_, t)| t.lines().nth(3).unwrap_or("").to_string())
            .unwrap_or_default();
        v.push(
            check(
                "System",
                "Crashes",
                Status::Fail,
                format!(
                    "{} crash report(s) from earlier sessions. Latest: {first}",
                    crashes.len()
                ),
            )
            .hint("They're included in the exported report."),
        );
    }
    v
}

fn audio_checks(app: &View) -> Vec<Check> {
    let mut v = Vec::new();
    let devs = &app.audio_devices;
    v.push(check(
        "Audio",
        "Audio system",
        Status::Info,
        format!(
            "{}; default input: {}",
            lumen_audio::host_name(),
            lumen_audio::default_input_name().unwrap_or_else(|| "none".into())
        ),
    ));
    v.push(if devs.is_empty() {
        check("Audio", "Devices", Status::Warn, "no audio devices found (press Refresh in the Audio window)")
            .hint("On macOS install BlackHole to capture rekordbox's output, or connect an audio interface.")
    } else {
        check("Audio", "Devices", Status::Pass, devs.iter().map(|d| d.label()).collect::<Vec<_>>().join(", "))
    });
    let m = &app.e.metrics;
    match &app.e.audio {
        AudioSource::Off => v.push(check(
            "Audio",
            "Source",
            Status::Info,
            "off — lights won't react to music",
        )),
        AudioSource::Demo { .. } => {
            v.push(check("Audio", "Source", Status::Info, "built-in demo beat"))
        }
        AudioSource::Live(input) => {
            let direct = input.kind == lumen_audio::FeedKind::App;
            v.push(check(
                "Audio",
                "Source",
                Status::Info,
                format!(
                    "{} — {} Hz, {} ch, {}",
                    input.label(),
                    input.sample_rate,
                    input.channels,
                    input.sample_format
                ),
            ));
            let silence_hint = if direct {
                "macOS: System Settings > Privacy & Security > Screen & System Audio Recording, allow Kickline (System Audio Recording), then pick rekordbox again. Also check a track is playing."
            } else {
                "Is music playing? macOS: a denied microphone permission gives silence. With BlackHole, set rekordbox's output (Preferences > Audio) to BlackHole."
            };
            let age = input.started.elapsed().as_secs_f64();
            if age < 1.5 {
                v.push(check(
                    "Audio",
                    "Stream",
                    Status::Info,
                    "just started — run the probe again in a few seconds",
                ));
            } else if m.audio_cb_per_sec < 1.0 {
                v.push(
                    check("Audio", "Stream", Status::Fail, "capture opened but no audio is arriving").hint(if direct {
                        "rekordbox may have restarted or switched output device: pick it again in Setup › Music."
                    } else {
                        "macOS: System Settings > Privacy & Security > Microphone, allow Kickline, then restart it. Also try another device."
                    }),
                );
            } else {
                v.push(check(
                    "Audio",
                    "Stream",
                    Status::Pass,
                    format!("{:.0} buffers/s", m.audio_cb_per_sec),
                ));
                match m.audio_secs_since_sound {
                    Some(s) if s > 3.0 => v.push(
                        check(
                            "Audio",
                            "Signal",
                            Status::Warn,
                            format!("only silence for {s:.0} s"),
                        )
                        .hint(silence_hint),
                    ),
                    _ if m.audio_peak >= 0.99 => v.push(
                        check(
                            "Audio",
                            "Signal",
                            Status::Warn,
                            "clipping (peak at full scale)",
                        )
                        .hint("Turn the source down or lower Input gain."),
                    ),
                    _ if m.audio_peak < 0.01 => v.push(
                        check(
                            "Audio",
                            "Signal",
                            Status::Warn,
                            format!("very quiet (peak {:.3})", m.audio_peak),
                        )
                        .hint("Raise Input gain in the Audio window or the source volume."),
                    ),
                    _ => v.push(check(
                        "Audio",
                        "Signal",
                        Status::Pass,
                        format!("peak {:.2}", m.audio_peak),
                    )),
                }
            }
            let errs = input
                .health
                .errors
                .load(std::sync::atomic::Ordering::Relaxed);
            if errs > 0 {
                let last = input
                    .health
                    .last_error
                    .lock()
                    .ok()
                    .and_then(|e| e.clone())
                    .unwrap_or_default();
                v.push(check(
                    "Audio",
                    "Stream errors",
                    Status::Warn,
                    format!("{errs} error(s), last: {last}"),
                ));
            }
        }
    }
    if !matches!(app.e.audio, AudioSource::Off) {
        let b = &app.e.bands;
        let secs = app
            .e
            .metrics
            .audio_started
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let hits: Vec<u64> = (0..3)
            .map(|i| b.hits[i] - app.e.metrics.hits_at_start[i])
            .collect();
        let per_min = |h: u64| {
            if secs > 1.0 {
                h as f64 * 60.0 / secs
            } else {
                0.0
            }
        };
        v.push(check(
            "Audio",
            "Detection",
            Status::Info,
            format!(
                "kick {:.0}/min, snare {:.0}/min, hi-hat {:.0}/min over {:.0} s",
                per_min(hits[0]),
                per_min(hits[1]),
                per_min(hits[2]),
                secs
            ),
        ));
        if secs > 10.0
            && hits[0] == 0
            && app.e.metrics.audio_secs_since_sound.is_none_or(|s| s < 3.0)
        {
            v.push(check("Audio", "Kick detection", Status::Warn, "no kicks detected while audio is playing").hint(
                "Raise Kick sensitivity in Setup › Music › Advanced, or check the level isn't too low.",
            ));
        }
    }
    v
}

fn project_checks(o: &AdvancedOutput, app: &View) -> Vec<Check> {
    let mut v = Vec::new();
    let pixels: usize = o
        .fixtures
        .iter()
        .filter_map(|f| o.types.get(f.type_id))
        .map(|t| t.pixel_count())
        .sum();
    v.push(check(
        "Project",
        "Size",
        Status::Info,
        format!(
            "{} layers, {} fixtures ({} pixels), {} types, {} lumiverses, {} universes in use",
            app.e.comp.layers.len(),
            o.fixtures.len(),
            pixels,
            o.types.len(),
            o.lumiverses.len(),
            app.e.dmx.len()
        ),
    ));
    let conflicts = o.conflicts();
    v.push(if conflicts.is_empty() {
        check("Project", "Address overlaps", Status::Pass, "none")
    } else {
        let pairs: Vec<String> = conflicts
            .iter()
            .map(|&(a, b)| format!("{} and {}", o.fixtures[a].name, o.fixtures[b].name))
            .collect();
        check(
            "Project",
            "Address overlaps",
            Status::Fail,
            pairs.join(", "),
        )
        .hint("Change the start address in Setup › Output.")
    });
    let broken: Vec<&str> = o
        .fixtures
        .iter()
        .filter(|f| f.type_id >= o.types.len() || f.lumiverse >= o.lumiverses.len())
        .map(|f| f.name.as_str())
        .collect();
    if !broken.is_empty() {
        v.push(
            check(
                "Project",
                "Broken fixtures",
                Status::Fail,
                broken.join(", "),
            )
            .hint("Pick a type and lumiverse for them in Setup › Output."),
        );
    }
    let off: Vec<&str> = o
        .fixtures
        .iter()
        .filter(|f| !(0.0..=1.0).contains(&f.x) || !(0.0..=1.0).contains(&f.y))
        .map(|f| f.name.as_str())
        .collect();
    if !off.is_empty() {
        v.push(
            check("Project", "Off canvas", Status::Warn, off.join(", "))
                .hint("These fixtures sample outside the composition and stay black."),
        );
    }
    for (i, l) in o.lumiverses.iter().enumerate() {
        if l.protocol.has_target() && l.target.trim().parse::<Ipv4Addr>().is_err() {
            v.push(check(
                "Project",
                format!("Lumiverse \"{}\"", l.name),
                Status::Fail,
                format!("target \"{}\" isn't an IP address", l.target),
            ));
        }
        if !l.enabled {
            v.push(check(
                "Project",
                format!("Lumiverse \"{}\"", l.name),
                Status::Info,
                "disabled",
            ));
        }
        if !o.fixtures.iter().any(|f| f.lumiverse == i) {
            v.push(check(
                "Project",
                format!("Lumiverse \"{}\"", l.name),
                Status::Info,
                "no fixtures on it",
            ));
        }
        for (j, m) in o.lumiverses.iter().enumerate().skip(i + 1) {
            if m.universe == l.universe
                && m.protocol == l.protocol
                && l.protocol.has_universes()
                && m.target.trim() == l.target.trim()
            {
                v.push(
                    check(
                        "Project",
                        "Duplicate universe",
                        Status::Warn,
                        format!(
                            "\"{}\" and \"{}\" both send universe {} to {}",
                            l.name, m.name, l.universe, l.target
                        ),
                    )
                    .hint(format!(
                        "They overwrite each other. Change one universe (lumiverse {} or {}).",
                        i + 1,
                        j + 1
                    )),
                );
            } else if m.protocol == l.protocol && !l.protocol.has_universes() && o.same_wire(i, j) {
                let to = if l.protocol == Protocol::Usb { "the same USB adapter" } else { "the same controller" };
                v.push(
                    check("Project", "Duplicate output", Status::Warn, format!("\"{}\" and \"{}\" both send to {to}", l.name, m.name))
                        .hint("They overwrite each other. Put their lights on one output, or choose another for one of them."),
                );
            }
        }
    }
    if nothing_plays(&app.e.comp) {
        v.push(check("Project", "Clips", Status::Warn, "no clip is playing and Auto is off — output is black"));
    }
    v
}

/// Neither you nor Auto has anything on.
fn nothing_plays(c: &lumen_core::Composition) -> bool {
    !c.director.on && c.layers.iter().all(|l| l.active.is_none())
}

fn perf_checks(app: &View) -> Vec<Check> {
    let mut v = Vec::new();
    let (avg, p95, worst) = app.e.metrics.frame_stats();
    let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
    let st = if p95 > 34.0 {
        Status::Warn
    } else {
        Status::Pass
    };
    let mut c = check(
        "Performance",
        "Frame rate",
        st,
        format!("{fps:.0} fps (avg {avg:.1} ms, 95% {p95:.1} ms, worst {worst:.0} ms)"),
    );
    if st == Status::Warn {
        c = c.hint("DMX is sent once per frame, so slow frames make the lights stutter. Close other windows or reduce fixtures.");
    }
    v.push(c);
    v.push(check(
        "Performance",
        "Engine time",
        Status::Info,
        format!(
            "composition {:.2} ms, pixel mapping {:.2} ms per frame",
            app.e.metrics.render_ms, app.e.metrics.dmx_ms
        ),
    ));
    let m = &app.e.metrics;
    let hz = m.output_hz();
    let want = app.e.sync.send_rate_hz;
    v.push(if hz > 0.0 && hz < want * 0.8 {
        check(
            "Performance",
            "DMX rate",
            Status::Warn,
            format!("{hz:.0} Hz (set to {want:.0} Hz)"),
        )
        .hint("The engine is falling behind. Reduce fixtures/pixels or close other heavy apps.")
    } else {
        check(
            "Performance",
            "DMX rate",
            Status::Pass,
            format!("{hz:.0} Hz, independent of the window"),
        )
    });
    let (hit, n) = m.hit_latency();
    if n > 0 {
        let st = if hit > 15.0 {
            Status::Warn
        } else {
            Status::Pass
        };
        v.push(check(
            "Performance",
            "Hit to DMX",
            st,
            format!(
                "{hit:.1} ms from detecting a hit to sending DMX ({}); detection itself ~{}",
                if app.e.sync.send_on_hit {
                    "instant send on"
                } else {
                    "instant send off"
                },
                match app.e.audio_settings.kick_response {
                    lumen_audio::KickResponse::Stable => "18 ms",
                    lumen_audio::KickResponse::Balanced => "13 ms",
                    lumen_audio::KickResponse::Fast => "11 ms",
                }
            ),
        ));
    }
    if m.input_latency_ms > 0.0 {
        v.push(check(
            "Performance",
            "Audio input delay",
            if m.input_latency_ms > 30.0 {
                Status::Warn
            } else {
                Status::Pass
            },
            format!("{:.1} ms reported by the driver", m.input_latency_ms),
        ));
    }
    match &app.e.link_status {
        None => v.push(check("Sync", "Ableton Link", Status::Info, if crate::link::LinkSync::AVAILABLE { "off" } else { "not in this build" })),
        Some(st) if st.peers == 0 => v.push(
            check("Sync", "Ableton Link", Status::Warn, "on, but no other Link app found")
                .hint("rekordbox: Performance mode, press LINK (global section). Both apps must be on the same network; allow Kickline under Local Network on macOS."),
        ),
        Some(st) => v.push(check(
            "Sync",
            "Ableton Link",
            Status::Pass,
            format!("{} peer(s), {:.2} BPM, lights fire {:.0} ms early", st.peers, st.tempo, app.e.sync.lookahead_ms),
        )),
    }
    v.extend(clock_checks(app));
    v.push(rekordbox_check(app));
    v.push(track_lock_check(app));
    match lumen_audio::mac_tap::supported() {
        Ok(()) => {
            let rb = lumen_audio::mac_tap::find_rekordbox(&app.audio_apps);
            v.push(match rb {
                Some(r) => check(
                    "Sync",
                    "rekordbox direct capture",
                    Status::Pass,
                    format!("available ({} pid {})", r.name, r.pid),
                ),
                None => check(
                    "Sync",
                    "rekordbox direct capture",
                    Status::Info,
                    "supported, but rekordbox isn't running",
                ),
            });
        }
        Err(why) => v.push(check("Sync", "rekordbox direct capture", Status::Info, why)),
    }
    match &app.e.sender_stats {
        None => v.push(check(
            "Output",
            "DMX out",
            Status::Info,
            "off — tick DMX out to send",
        )),
        Some(s) => {
            if s.errors == 0 {
                v.push(check(
                    "Output",
                    "DMX out",
                    Status::Pass,
                    {
                        let mut t = format!("{} packets sent, no errors", s.packets);
                        if s.syncs > 0 {
                            t += &format!(", {} ArtSync", s.syncs);
                        }
                        if s.reconnects > 0 {
                            t += &format!(", recovered from {} network change(s)", s.reconnects);
                        }
                        t
                    },
                ));
            } else {
                v.push(
                    check(
                        "Output",
                        "DMX out",
                        Status::Fail,
                        format!(
                            "{} packets sent, {} errors, last: {}",
                            s.packets,
                            s.errors,
                            s.last_error.clone().unwrap_or_default()
                        ),
                    )
                    .hint(s.last_error_hint.unwrap_or("")),
                );
            }
        }
    }
    if app.e.hand.sending() {
        let now = app.e.uptime_s();
        let recent = app.e.trace.errors_in_last(now, 60.0);
        v.push(if recent == 0 {
            check("Output", "DMX errors, last minute", Status::Pass, "none")
        } else {
            check("Output", "DMX errors, last minute", Status::Fail, format!("{recent} in the last 60 s"))
                .hint("Happening now, not an old blip. Check the cable, the adapter and the node's power.")
        });
        for (i, l) in app.e.output.lumiverses.iter().enumerate().filter(|(_, l)| l.enabled) {
            let name = format!("\"{}\" port now", l.name);
            match app.e.routes.get(i) {
                Some(lumen_output::RouteState::Waiting(p)) => v.push(
                    check("Output", name, Status::Fail, format!("{p} isn't connected; nothing is reaching the lights"))
                        .hint("Plug the Ethernet adapter and cable back in. Kickline resumes by itself when the port is back."),
                ),
                Some(lumen_output::RouteState::Up(n)) => v.push(check("Output", name, Status::Pass, format!("sending through {} ({})", n.name, n.ip))),
                Some(lumen_output::RouteState::Usb(state)) => {
                    use lumen_output::usb::State::*;
                    let adapter = l.adapter.as_ref().map_or("the USB adapter", |a| a.name.as_str());
                    v.push(match state {
                        Sending(_) => check("Output", name, Status::Pass, format!("sending to {adapter}")),
                        Opening => check("Output", name, Status::Info, format!("opening {adapter}")),
                        NotThere => check("Output", name, Status::Fail, format!("{adapter} isn't plugged in; nothing is reaching the lights")).hint("Plug it back in. Kickline carries on by itself."),
                        Refused(why) => check("Output", name, Status::Fail, format!("{adapter}: {why}")).hint("Close the other lighting program: an adapter can only be used by one at a time."),
                    })
                }
                _ if l.protocol == Protocol::Usb => v.push(check("Output", name, Status::Fail, "no USB adapter chosen").hint("Choose it in Setup › Output.")),
                _ => v.push(check("Output", name, Status::Info, "the computer picks the port")),
            }
        }
    }
    v.push(auto_check(app));
    v.push(alerts_check(app));
    v.push(match &app.s.session.save_error {
        None => check("Saving", "Show", Status::Pass, format!("{} is kept as you change it", app.s.session.name())),
        Some(e) => check("Saving", "Show", Status::Warn, format!("not saved: {e}")).hint("Is the disk full, or the folder locked? Kickline keeps trying. Save as… puts it somewhere else."),
    });
    v.push(match crate::settings::trouble() {
        None => check("Saving", "Settings", Status::Pass, "kept for the next start"),
        Some((file, e)) => check("Saving", "Settings", Status::Warn, format!("can't be saved: {e} ({})", file.display())).hint("Is the disk full, or the folder locked? Until it can, they'll be back to what they were the next time."),
    });
    let (w, e) = log::counts();
    v.push(check(
        "Log",
        "Events",
        if e > 0 { Status::Warn } else { Status::Pass },
        format!("{e} error(s), {w} warning(s) this session"),
    ));
    v
}

/// What to say when Link is on but nothing shares it, and whether it's a warning.
fn link_silent_note(source: lumen_core::ClockSource) -> (&'static str, bool) {
    match source {
        lumen_core::ClockSource::Track => ("; Link is on but nothing shares it, so the beat comes from rekordbox's track (its matched waveform)", false),
        _ => ("; Link is on but rekordbox isn't sharing, so the beat is guessed from the sound", true),
    }
}

/// Where the beat comes from, whether Link's grid is followed, and how hits are timed.
fn clock_checks(app: &View) -> Vec<Check> {
    let mut v = Vec::new();
    let c = &app.e.clock_out;
    let now = app.e.uptime_s();
    let link = app.e.link_status.as_ref().filter(|l| l.peers > 0);
    let mut detail = format!(
        "beat from {}, {:.2} BPM, {}",
        c.source.name().to_lowercase(),
        c.tempo,
        if c.steady { "steady" } else { "not steady yet" }
    );
    if c.link_phase {
        detail += ", following rekordbox's Link grid";
    }
    let mut st = Status::Pass;
    let mut hint = None;
    if link.is_some() {
        let (followed, with_link) = app.e.trace.link_share(now, 60.0);
        if with_link > 0 {
            detail += &format!("; rekordbox's grid led {followed} of the last {with_link} s");
        }
        if !app.e.clock.following_link() {
            st = Status::Warn;
            hint = Some("rekordbox's Link tempo isn't your decks' tempo, so Kickline follows the music instead. To use Link, turn on LINK on each deck in rekordbox; to mix freely, turn Link off in Kickline.");
        }
    } else if app.e.sync.link_enabled {
        let (text, warn) = link_silent_note(c.source);
        detail += text;
        if warn {
            st = Status::Warn;
            hint = Some("In rekordbox (Performance mode) press LINK. The beat is much steadier from rekordbox than from the sound.");
        }
    }
    if let Some(n) = &c.note {
        detail += &format!(" ({n})");
    }
    let mut row = check("Sync", "Clock", st, detail);
    if let Some(h) = hint {
        row = row.hint(h);
    }
    v.push(row);
    if let Some(s) = app.e.trace.samples().last() {
        v.push(check(
            "Sync",
            "Hit timing",
            Status::Info,
            format!(
                "hits timed {:.0} ms back (audio input {:.0} ms); lights fire {:.0} ms early; kick response {}",
                s.hit_age_ms,
                s.input_ms,
                app.e.sync.lookahead_ms,
                match app.e.audio_settings.kick_response {
                    lumen_audio::KickResponse::Stable => "stable",
                    lumen_audio::KickResponse::Balanced => "balanced",
                    lumen_audio::KickResponse::Fast => "fast",
                }
            ),
        ));
    }
    v
}

/// Kickline reading rekordbox's library and Mixxx's: what's playing and its phrases.
fn rekordbox_check(app: &View) -> Check {
    use crate::rekordbox::State;
    let Ok(rb) = app.rekordbox.lock() else { return check("Sync", "DJ library", Status::Info, "busy") };
    match &rb.state {
        State::Starting => check("Sync", "DJ library", Status::Info, "looking for it"),
        State::NotFound => check("Sync", "DJ library", Status::Info, "no rekordbox or Mixxx library on this computer"),
        State::Error(e) => check("Sync", "DJ library", Status::Warn, e.clone())
            .hint("Kickline only reads rekordbox's library, never changes it. If rekordbox was just updated, send this report."),
        State::Reading => {
            let Some(p) = rb.now() else {
                return check("Sync", "DJ library", Status::Pass, "reading it; nothing in the history yet");
            };
            let mut d = format!("now playing {} ({:.1} BPM) in {}", p.label(), p.bpm, p.played_in());
            let mut st = Status::Pass;
            let mut hint = None;
            match (&rb.analysis, &rb.analysis_error) {
                (Some((_, a)), _) => {
                    d += &format!("; beat grid {} beats", a.grid.len());
                    match &a.phrases {
                        Some(ph) => d += &format!(", {} phrases ({:?} mood)", ph.list.len(), ph.mood),
                        // (Mixxx has none for any track.)
                        None if p.app() == "Mixxx" => d += ", its bars and parts worked out from the music file",
                        None => {
                            st = Status::Warn;
                            // Say whether rekordbox wrote phrases at all, or Kickline couldn't read them.
                            let pssi = rb.files.iter().find_map(|f| f.summary.as_ref().and_then(|s| s.phrases.clone().map(|p| (f.file.clone(), p))));
                            match pssi {
                                Some((file, why)) => {
                                    d += &format!(", phrases in {file} but not read: {why}");
                                    hint = Some("rekordbox wrote phrases Kickline couldn't read. Send this report: it holds what's needed to fix it.");
                                }
                                None => {
                                    d += ", no phrases in its analysis files";
                                    hint = Some("rekordbox hasn't phrase-analysed this track. With Phrase ticked (Preferences › Analysis), right-click the tracks and choose Analyze Track.");
                                }
                            }
                        }
                    }
                }
                (None, Some(e)) => {
                    st = Status::Warn;
                    d += &format!("; analysis: {e}");
                }
                _ => {}
            }
            if let Some(c) = rb.changes.last().and_then(|c| c.after_s) {
                d += &format!("; last track change seen {c:.0} s after rekordbox logged it");
            }
            let c = check("Sync", "DJ library", st, d);
            match hint {
                Some(h) => c.hint(h),
                None => c,
            }
        }
    }
}

/// Whether Kickline found the DJ's place in the playing track (rekordbox's waveform matched).
fn track_lock_check(app: &View) -> Check {
    let Ok(rb) = app.rekordbox.lock() else { return check("Sync", "Track lock", Status::Info, "busy") };
    if rb.recent.is_empty() {
        return check("Sync", "Track lock", Status::Info, "needs rekordbox's history or Mixxx's");
    }
    if rb.loaded.is_empty() {
        return check("Sync", "Track lock", Status::Warn, "no waveform for the newest tracks").hint("Analyse your tracks in rekordbox or Mixxx so Kickline can match them.");
    }
    let tried = rb.last_fit.as_ref().map(|(t, f, p)| format!("; last match: {t}, score {:.2} (next best beat {:.2}, bar {:.2}, place {:.2}), speed {:+.1}%", f.score, f.rival_beat, f.rival_bar, f.rival_place, (p - 1.0) * 100.0));
    match &rb.lock {
        Some(l) => check(
            "Sync",
            "Track lock",
            Status::Pass,
            format!("{}: sure of the {}, at {:.0}:{:02.0}{}", l.track.label, l.words(), (l.end_s / 60.0).floor(), l.end_s % 60.0, tried.unwrap_or_default()),
        ),
        None => check("Sync", "Track lock", Status::Info, format!("not locked yet{}", tried.unwrap_or_default())).hint(
            "A track whose music file Kickline has read is recognised by its sound: about 7 s in when it is in your rekordbox or Mixxx library (Setup › Music says how many tracks are ready). Until then the parts come from listening. In a blend the lights stay with the track that is loudest, and listening decides when neither can be made out.",
        ),
    }
}

/// What Auto is doing, and whether it is why the stage is dark.
/// Kickline's own alerts: what's wrong now, and how many came up this session.
fn alerts_check(app: &View) -> Check {
    let m = &app.e.monitor;
    let mut c = match m.active.first() {
        Some(a) => {
            let mut c = check("Monitor", "Alerts", if a.level == "error" { Status::Fail } else { Status::Warn }, m.active.iter().map(|a| a.message.clone()).collect::<Vec<_>>().join("; "));
            c.hint = Some(a.hint.to_string());
            c
        }
        None if m.history.is_empty() => check("Monitor", "Alerts", Status::Pass, "none this session"),
        None => check("Monitor", "Alerts", Status::Info, format!("none now; {} earlier this session (see alerts in the report)", m.history.len())),
    };
    if let Some(p) = &app.e.status_path {
        c.detail.push_str(&format!(". Live status: {}", p.display()));
    }
    c
}

fn auto_check(app: &View) -> Check {
    let d = &app.e.comp.director;
    if !d.on {
        let playing = app.e.comp.layers.iter().filter(|l| !l.bypass && l.active.is_some()).count();
        let st = if playing == 0 && app.e.hand.sending() { Status::Warn } else { Status::Info };
        let c = check("Auto", "Auto", st, format!("off; {playing} of your layers playing"));
        return if st == Status::Warn { c.hint("Nothing is playing: start a clip or turn Auto on.") } else { c };
    }
    let rt = &app.e.comp.director_rt;
    let usable = app.e.comp.palettes.list.iter().filter(|p| !d.off_palettes.contains(&p.name)).count();
    let muted = d.mix == lumen_core::AutoMix::Alone && app.e.comp.layers.iter().any(|l| !l.bypass && l.active.is_some());
    let style = if d.auto_style {
        format!("style auto-detected: {} ({})", d.genre.name(), app.e.style.why.as_deref().unwrap_or("still listening"))
    } else {
        format!("style {}", d.genre.name())
    };
    let mut detail = format!(
        "on, {}; {style}; look {}; palette {}; {usable} palette(s) it may use; energy {:.0}%",
        d.mix.name(),
        if rt.look_name.is_empty() { "none yet" } else { &rt.look_name },
        if rt.palette_name.is_empty() { "none" } else { &rt.palette_name },
        d.energy * 100.0
    );
    if muted {
        detail += "; your own layers are paused";
    }
    if rt.hold {
        detail += "; held";
    }
    if rt.look_name.is_empty() || usable == 0 {
        check("Auto", "Auto", Status::Warn, detail)
            .hint("Auto has nothing to show yet (no look, or no palette allowed). Allow a palette under Setup › Auto, or switch to With my layers.")
    } else {
        check("Auto", "Auto", Status::Info, detail)
    }
}

/// Network checks run on a background thread (discovery waits 2 s).
fn network_checks(
    lumiverses: Vec<lumen_fixtures::Lumiverse>,
    used: Vec<(usize, u16)>,
    watcher: lumen_output::NodeWatcher,
) -> NetResult {
    let mut v = Vec::new();
    let ifaces: Vec<(String, Ipv4Addr, Ipv4Addr, Option<Ipv4Addr>)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) if !a.ip.is_loopback() => {
                Some((i.name, a.ip, a.netmask, a.broadcast))
            }
            _ => None,
        })
        .collect();
    let uses = |p: &dyn Fn(Protocol) -> bool| lumiverses.iter().any(|l| l.enabled && p(l.protocol));
    if ifaces.is_empty() && !uses(&|p| p != Protocol::Usb) {
        v.push(check("Network", "Interfaces", Status::Info, "no network, and none needed: the lights are on USB"));
    } else if ifaces.is_empty() {
        v.push(
            check("Network", "Interfaces", Status::Fail, "no network interface has an IPv4 address")
                .hint("Plug in the Ethernet cable to your node/switch, or join the network. Art-Net nodes often use 2.x.x.x or 10.x.x.x."),
        );
    } else {
        let list: Vec<String> = ifaces
            .iter()
            .map(|(n, ip, mask, _)| format!("{n} {ip}/{}", u32::from(*mask).count_ones()))
            .collect();
        v.push(check(
            "Network",
            "Interfaces",
            Status::Pass,
            list.join(", "),
        ));
    }
    let named: Vec<(String, Ipv4Addr, Ipv4Addr)> = ifaces.iter().map(|(n, ip, m, _)| (n.clone(), *ip, *m)).collect();
    for (a, b, net) in crate::trace::shared_subnets(&named) {
        v.push(
            check("Network", "Shared subnet", Status::Warn, format!("{a} and {b} are both on {net}"))
                .hint("The computer picks one of them for the lights and it may be Wi-Fi. Give the lights network its own range (for example 192.168.50.x on the node and the adapter)."),
        );
    }
    let on_subnet = |t: Ipv4Addr| {
        ifaces.iter().any(|(_, ip, mask, _)| {
            u32::from(*ip) & u32::from(*mask) == u32::from(t) & u32::from(*mask)
        })
    };
    let bcasts: Vec<Ipv4Addr> = ifaces.iter().filter_map(|(_, _, _, b)| *b).collect();

    let probe_sock = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.set_broadcast(true).map(|_| s));
    if let Err(e) = &probe_sock {
        v.push(check("Network", "UDP socket", Status::Fail, e.to_string()));
    }

    for (i, l) in lumiverses.iter().enumerate() {
        if !l.enabled || !used.iter().any(|(lv, _)| *lv == i) {
            continue;
        }
        let name = if l.protocol.has_universes() { format!("\"{}\" (U{} {})", l.name, l.universe, l.protocol.name()) } else { format!("\"{}\" ({})", l.name, l.protocol.name()) };
        if let Some(port) = l.interface.as_ref().filter(|_| l.protocol != Protocol::Usb) {
            match lumen_output::interfaces().into_iter().find(|p| &p.name == port) {
                Some(p) => v.push(check("Network", format!("{name} port"), Status::Pass, format!("{} is connected", p.label()))),
                None => v.push(
                    check("Network", format!("{name} port"), Status::Fail, format!("network port {port} isn't connected"))
                        .hint("Plug the cable or adapter back in, or choose another port in Setup › Output. Kickline resumes by itself when it's back."),
                ),
            }
        }
        match l.protocol {
            Protocol::Usb => {
                let name = format!("{name} adapter");
                v.push(match &l.adapter {
                    None => check("Network", name, Status::Fail, "no USB adapter chosen").hint("Choose it in Setup › Output."),
                    Some(a) => match lumen_output::usb::adapters().into_iter().find(|x| lumen_output::usb::same(&x.id, &a.id)) {
                        Some(x) => check("Network", name, Status::Pass, format!("{} is plugged in ({})", x.name, x.port)),
                        None => check("Network", name, Status::Fail, format!("{} isn't plugged in", a.name))
                            .hint("Plug it back in: Kickline carries on by itself. If it is plugged in, this computer needs its driver (FTDI's, for most of them)."),
                    },
                });
            }
            Protocol::ArtNet | Protocol::Ddp => {
                let Ok(t) = l.target.trim().parse::<Ipv4Addr>() else {
                    continue;
                };
                if t == Ipv4Addr::BROADCAST {
                    let mut c = check(
                        "Network",
                        format!("{name} target"),
                        Status::Info,
                        "255.255.255.255 (broadcast to everything)",
                    );
                    if l.protocol == Protocol::Ddp {
                        c.status = Status::Warn;
                        c = c.hint("Every pixel controller on the network shows these LEDs. Type the controller's own IP address: its web page shows it.");
                    } else if cfg!(target_os = "macos") || ifaces.len() > 1 {
                        c.status = Status::Warn;
                        let suggest: Vec<String> = bcasts.iter().map(|b| b.to_string()).collect();
                        c = c.hint(format!(
                            "macOS sends 255.255.255.255 out of one interface only. Use your node's IP, or the subnet broadcast: {}",
                            if suggest.is_empty() { "n/a".into() } else { suggest.join(" or ") }
                        ));
                    }
                    v.push(c);
                } else if !on_subnet(t) && !ifaces.is_empty() {
                    v.push(
                        check("Network", format!("{name} target"), Status::Warn, format!("{t} isn't on any of this computer's networks"))
                            .hint("Set a manual IP on your Ethernet port in the same range as the node, e.g. 2.0.0.100 / 255.0.0.0 for 2.x.x.x nodes."),
                    );
                } else {
                    v.push(check(
                        "Network",
                        format!("{name} target"),
                        Status::Pass,
                        format!("{t} is on a local network"),
                    ));
                }
                // Send a harmless ArtPoll to the target (never DMX: that could change live lights).
                if let Some(s) = probe_sock.as_ref().ok().filter(|_| l.protocol == Protocol::ArtNet) {
                    let pkt = lumen_output::discovery::artpoll_packet();
                    match s.send_to(&pkt, SocketAddr::from((t, lumen_output::ARTNET_PORT))) {
                        Ok(_) => v.push(check(
                            "Network",
                            format!("{name} send test"),
                            Status::Pass,
                            "packet accepted by the OS",
                        )),
                        Err(e) => v.push(
                            check(
                                "Network",
                                format!("{name} send test"),
                                Status::Fail,
                                e.to_string(),
                            )
                            .hint(explain_send_error(&e)),
                        ),
                    }
                }
            }
            Protocol::Sacn => {
                let u = l.universe + 1;
                let dest = Ipv4Addr::new(239, 255, (u >> 8) as u8, (u & 0xff) as u8);
                if let Ok(s) = &probe_sock {
                    // Empty datagram: receivers drop it, but the route is tested.
                    match s.send_to(&[], SocketAddr::from((dest, lumen_output::SACN_PORT))) {
                        Ok(_) => v.push(check(
                            "Network",
                            format!("{name} multicast"),
                            Status::Pass,
                            format!("route to {dest} OK"),
                        )),
                        Err(e) => v.push(
                            check(
                                "Network",
                                format!("{name} multicast"),
                                Status::Fail,
                                e.to_string(),
                            )
                            .hint(explain_send_error(&e)),
                        ),
                    }
                }
            }
        }
    }

    let mut targets = vec![Ipv4Addr::BROADCAST];
    targets.extend(bcasts.iter().copied());
    // Ask the background watcher for a fresh round instead of opening a second
    // Art-Net socket (two sockets on port 6454 split the replies between them).
    let _ = &targets;
    let before = std::time::Instant::now();
    watcher.poll_now();
    std::thread::sleep(Duration::from_secs(2));
    let polled: Result<Vec<ArtNode>, std::io::Error> = match watcher.error() {
        Some(e) if watcher.nodes().is_empty() => Err(std::io::Error::other(e)),
        _ => Ok(watcher.nodes().into_iter().filter(|n| n.last_seen >= before).map(|n| n.node).collect()),
    };
    let nodes = match polled {
        Ok(nodes) => {
            if nodes.is_empty() && !uses(&|p| p == Protocol::ArtNet) {
                v.push(check("Network", "Art-Net nodes", Status::Info, "none, and no output uses Art-Net"));
            } else if nodes.is_empty() {
                v.push(check("Network", "Art-Net nodes", Status::Warn, "no node answered an ArtPoll").hint(
                    "Normal if the node doesn't support ArtPoll. Otherwise check power, cabling and that the node is on this computer's subnet. Close Resolume or other Art-Net apps while probing: they can take the replies.",
                ));
            } else {
                let list: Vec<String> = nodes
                    .iter()
                    .map(|n| {
                        format!(
                            "{} {} (universes {:?})",
                            n.ip,
                            if n.long_name.is_empty() {
                                &n.short_name
                            } else {
                                &n.long_name
                            },
                            n.universes
                        )
                    })
                    .collect();
                v.push(check(
                    "Network",
                    "Art-Net nodes",
                    Status::Pass,
                    list.join("; "),
                ));
                for (lv, uni) in &used {
                    let Some(l) = lumiverses.get(*lv) else {
                        continue;
                    };
                    if l.protocol == Protocol::ArtNet
                        && !nodes.iter().any(|n| n.universes.contains(uni))
                    {
                        v.push(
                            check("Network", format!("Universe {uni}"), Status::Warn, format!("used by \"{}\" but no node found listens to it", l.name))
                                .hint("Check the universe numbering: some nodes count from 1, Kickline's Art-Net universes count from 0."),
                        );
                    }
                }
            }
            nodes
        }
        Err(e) => {
            v.push(
                check(
                    "Network",
                    "Art-Net nodes",
                    Status::Warn,
                    format!("discovery failed: {e}"),
                )
                .hint(explain_send_error(&e)),
            );
            Vec::new()
        }
    };
    NetResult { checks: v, nodes }
}

// ---------------------------------------------------------------- run / export

pub fn run_probe(app: &mut View) {
    if app.diag.running() {
        return;
    }
    log::info("diagnostics", "probe started");
    app.audio_devices = lumen_audio::list_devices();
    app.audio_apps = lumen_audio::mac_tap::list_audio_apps();
    let mut checks = system_checks(app);
    checks.extend(audio_checks(app));
    checks.extend(project_checks(&app.e.output, app));
    checks.extend(perf_checks(app));
    app.diag.checks = checks;
    app.diag.ran_once = true;
    let (tx, rx) = channel();
    let lv = app.e.output.lumiverses.clone();
    let used: Vec<(usize, u16)> = app.e.dmx.keys().copied().collect();
    let watcher = app.nodes.clone();
    std::thread::spawn(move || {
        let _ = tx.send(network_checks(lv, used, watcher));
    });
    app.diag.rx = Some(rx);
}

/// Merge background results when ready.
pub fn poll(app: &mut View) {
    let Some(rx) = &app.diag.rx else { return };
    if let Ok(r) = rx.try_recv() {
        app.diag.checks.extend(r.checks);
        app.diag.nodes = r.nodes.iter().map(NodeInfo::from).collect();
        app.diag.rx = None;
        let (p, w, f) = app.diag.summary_counts();
        log::info(
            "diagnostics",
            format!("probe finished: {p} pass, {w} warn, {f} fail"),
        );
    }
}

#[derive(Serialize)]
struct Report<'a> {
    lumen_report: u32,
    created: String,
    app_version: &'static str,
    os: &'static str,
    arch: &'static str,
    note: &'a str,
    summary: Summary,
    checks: &'a [Check],
    art_net_nodes: &'a [NodeInfo],
    audio_bands_now: Vec<(String, f32)>,
    frame_ms_recent: Vec<f32>,
    /// Timing, analysis and output settings at the time of the report.
    settings: serde_json::Value,
    /// Once a second for the last 15 minutes: clock, music, Auto and output.
    sync_trace: Vec<crate::trace::Sample>,
    /// What rekordbox's history and analysis said.
    rekordbox: serde_json::Value,
    /// What Auto played, most recent last.
    set_log: Vec<serde_json::Value>,
    /// Kickline's own alerts this session, oldest first.
    alerts: Vec<crate::monitor::Alert>,
    log: Vec<log::Entry>,
    /// The log on disk of this run and the one before: what Kickline was closed over is still there.
    log_on_disk: Vec<LogFile>,
    crashes: Vec<Crash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct Summary {
    pass: usize,
    warn: usize,
    fail: usize,
}

#[derive(Serialize)]
struct LogFile {
    file: String,
    lines: Vec<String>,
}

#[derive(Serialize)]
struct Crash {
    file: String,
    text: String,
}

pub fn summary_text(app: &View) -> String {
    let (p, w, f) = app.diag.summary_counts();
    let mut s = format!(
        "Kickline {} on {}/{} — {p} pass, {w} warn, {f} fail\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if !app.diag.note.trim().is_empty() {
        s.push_str(&format!("Note: {}\n", app.diag.note.trim()));
    }
    for c in app
        .diag
        .checks
        .iter()
        .filter(|c| matches!(c.status, Status::Warn | Status::Fail))
    {
        s.push_str(&format!(
            "{:?} [{}] {}: {}\n",
            c.status, c.category, c.name, c.detail
        ));
    }
    s
}

fn rekordbox_report(app: &View) -> serde_json::Value {
    let Ok(rb) = app.rekordbox.lock() else { return serde_json::Value::Null };
    let analysis = rb.analysis.as_ref().map(|(id, a)| {
        serde_json::json!({
            "content_id": id,
            "grid_beats": a.grid.len(),
            "grid_first": a.grid.first().map(|b| serde_json::json!({ "in_bar": b.in_bar, "bpm": b.bpm, "ms": b.ms })),
            "phrases": a.phrases.as_ref().map(|p| serde_json::json!({
                "mood": format!("{:?}", p.mood),
                "end_beat": p.end_beat,
                "list": p.list.iter().map(|x| serde_json::json!({ "beat": x.beat, "kind": x.kind.name(), "fill_from": x.fill_from })).collect::<Vec<_>>(),
            })),
        })
    });
    serde_json::json!({
        "state": format!("{:?}", rb.state),
        "db": rb.db.as_ref().map(|p| p.display().to_string()),
        "polls": rb.polls,
        "recent": rb.recent,
        "changes": rb.changes,
        "analysis": analysis,
        "analysis_error": rb.analysis_error,
        "files": rb.files,
        "loaded": rb.loaded.iter().map(|l| serde_json::json!({ "track": l.label, "bpm": l.bpm(), "wave_s": l.analysis.wave.len() as f32 / lumen_core::anlz::WAVE_RATE, "grid_beats": l.analysis.grid.len(), "phrases": l.analysis.phrases.as_ref().map_or(0, |p| p.list.len()), "file": l.file, "own_measure": l.map_status(), "sound_print": l.print.get().is_some(), "parts": l.parts_summary() })).collect::<Vec<_>>(),
        "lock": rb.lock.as_ref().map(|l| serde_json::json!({ "track": l.track.label, "level": l.level(), "end_s": l.end_s, "pitch": l.pitch, "score": l.fit.score, "rival_beat": l.fit.rival_beat, "rival_bar": l.fit.rival_bar, "rival_place": l.fit.rival_place, "confirmed_s_ago": l.confirmed.elapsed().as_secs_f32(), "by_sound": l.by_sound })),
        "sound": rb.sound.as_ref().map(|r| serde_json::json!({ "track": rb.loaded.iter().find(|l| l.content_id == r.id).map(|l| l.label.clone()), "end_s": r.found.end_s, "speed": r.found.speed, "score": r.found.score, "rival": r.found.rival, "logged": rb.recent.iter().any(|p| p.content_id == r.id) })),
        "library": rb.library.lock().ok().map(|l| serde_json::json!({ "on": l.on, "status": l.status(), "tracks": l.tracks.len(), "ready": l.ready(), "unread": l.unread, "in_all": l.in_all, "in_both": l.same.len(), "last_look_ms": rb.sound_look_ms })),
        "last_fit": rb.last_fit.as_ref().map(|(t, f, p)| serde_json::json!({ "track": t, "score": f.score, "end_s": f.end_s, "rival_beat": f.rival_beat, "rival_bar": f.rival_bar, "rival_place": f.rival_place, "pitch": p })),
        "compared": rb.compared.as_ref().map(|c| crate::rekordbox::compared_json(c, &rb.loaded)),
        "now_unix": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()),
    })
}

/// The settings that change how timing and output behave (they aren't in the show file).
fn report_settings(app: &View) -> serde_json::Value {
    let (sy, a) = (&app.e.sync, &app.e.audio_settings);
    let c = &app.e.clock_out;
    serde_json::json!({
        "sync": {
            "link_enabled": sy.link_enabled,
            "fire_early_ms": sy.lookahead_ms,
            "dmx_refresh_hz": sy.send_rate_hz,
            "send_on_hit": sy.send_on_hit,
            "beat_from_music": sy.audio_clock,
        },
        "audio": {
            "source": app.e.audio.label(),
            "gain": a.gain,
            "band_gain": a.band_gain,
            "sensitivity": a.sensitivity,
            "pulse_decay": a.pulse_decay,
            "kick_response": format!("{:?}", a.kick_response),
        },
        "clock_now": {
            "source": c.source.name(),
            "tempo": c.tempo,
            "steady": c.steady,
            "link_beat": c.link_phase,
            "bar_pos": c.bar_pos,
            "note": c.note,
        },
        "output": {
            "on": app.e.hand.sending(),
            "blackout": app.e.hand.blackout(),
            "ports": app.e.output.lumiverses.iter().enumerate().map(|(i, l)| serde_json::json!({
                "name": l.name,
                "protocol": l.protocol.name(),
                "interface": l.interface,
                "target": l.target,
                "adapter": l.adapter.as_ref().map(|a| &a.name),
                "priority": l.priority,
                "merged_in": l.merge.then(|| crate::engine::heard_on(&app.e.ears, &app.e.output, i)),
                "now": match app.e.routes.get(i) {
                    Some(lumen_output::RouteState::Up(n)) => format!("up: {} {}", n.name, n.ip),
                    Some(lumen_output::RouteState::Waiting(n)) => format!("waiting: {n} not connected"),
                    Some(lumen_output::RouteState::Usb(state)) => format!("{state:?}"),
                    _ => "auto".to_string(),
                },
            })).collect::<Vec<_>>(),
        },
    })
}

pub fn export(app: &mut View) -> Result<PathBuf, String> {
    let (iso, stamp) = paths::timestamp();
    let (pass, warn, fail) = app.diag.summary_counts();
    let project = if app.diag.include_project {
        let p = crate::project::Project {
            composition: app.e.comp.clone(),
            output: app.e.output.clone(),
        };
        serde_json::to_value(&p).ok()
    } else {
        None
    };
    let report = Report {
        lumen_report: 4,
        created: iso,
        app_version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        note: &app.diag.note,
        summary: Summary { pass, warn, fail },
        checks: &app.diag.checks,
        art_net_nodes: &app.diag.nodes,
        audio_bands_now: lumen_core::AudioBand::ALL
            .iter()
            .map(|b| (b.name().to_string(), app.e.bands.get(*b)))
            .collect(),
        frame_ms_recent: app
            .e
            .metrics
            .frame_ms
            .iter()
            .rev()
            .take(120)
            .copied()
            .collect(),
        settings: report_settings(app),
        sync_trace: app.e.trace.samples(),
        rekordbox: rekordbox_report(app),
        set_log: app
            .e
            .set_log
            .iter()
            .rev()
            .take(300)
            .rev()
            .map(|e| serde_json::json!({ "t": e.t, "section": e.section.name(), "look": e.look, "palette": e.palette, "drop": e.drop, "why": e.why }))
            .collect(),
        alerts: app.e.monitor.history.clone(),
        log: log::entries(),
        log_on_disk: log::on_disk::read_back(&paths::logs_dir(), 3000).into_iter().map(|(file, lines)| LogFile { file, lines }).collect(),
        crashes: log::previous_crashes()
            .into_iter()
            .map(|(file, text)| Crash { file, text })
            .collect(),
        project,
    };
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    let path = paths::reports_dir().join(format!("kickline-report-{stamp}.json"));
    std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))?;
    log::info(
        "diagnostics",
        format!("report exported to {}", path.display()),
    );
    Ok(path)
}

// ---------------------------------------------------------------- UI

/// The columns of the checks, and of the event log.
const VERDICT_W: f32 = 66.0;
const NAME_W: f32 = 246.0;
const LOG_TIME_W: f32 = 76.0;
const LOG_SOURCE_W: f32 = 110.0;

/// A row of two columns this wide and one that has the rest, each wrapping
/// within itself. (A long line used to go on at the left edge of the page,
/// under the word it stood behind.)
fn in_columns(ui: &mut egui::Ui, wide: [f32; 2], mut add: impl FnMut(&mut egui::Ui, usize)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for column in 0..3 {
            let w = wide.get(column).copied().unwrap_or(ui.available_width());
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 3.0;
                // (Some room before the next.)
                ui.set_max_width(if column < 2 { w - 10.0 } else { w });
                add(ui, column);
            });
        }
    });
}

fn ready_ui(app: &mut View, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    let v = verdict(&app.diag.checks, app.e.hand.sending(), !matches!(app.e.audio, crate::engine::AudioSource::Off), app.e.comp.director.on);
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        let (colour, word) = if v.ready { (t.ok, "Ready to play") } else { (t.err, "Not ready") };
        ui.label(RichText::new(word).color(colour).font(crate::theme::bold(t.text_size + 2.0)));
        if let Some(f) = &v.fix {
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new(f).color(t.weak));
            });
        }
    });
    ui.add_space(4.0);
}

pub fn ui(app: &mut View, ui: &mut egui::Ui) {
    // Wait a few seconds after launch so frame-rate and audio numbers mean something.
    if !app.diag.ran_once {
        if log::uptime() > 4.0 {
            run_probe(app);
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Collecting a few seconds of data before probing…");
            });
            ui.ctx().request_repaint();
            return;
        }
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!app.diag.running(), egui::Button::new("Run probe"))
            .clicked()
        {
            run_probe(app);
        }
        if app.diag.running() {
            ui.spinner();
            ui.weak("looking for Art-Net nodes…");
        }
        ui.separator();
        if ui
            .add_enabled(!app.diag.running(), egui::Button::new("Export report"))
            .clicked()
        {
            match export(app) {
                Ok(p) => app.diag.last_export = Some(p),
                Err(e) => log::error("diagnostics", format!("export failed: {e}")),
            }
        }
        if ui.button("Copy summary").clicked() {
            ui.ctx().copy_text(summary_text(app));
            app.diag.copied = true;
        }
        if app.diag.copied {
            ui.weak("copied");
        }
    });
    ready_ui(app, ui);
    record_ui(app, ui);
    if let Some(p) = app.diag.last_export.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("Saved {}", p.display()))
                    .color(crate::theme::current().ok),
            );
            if ui.small_button("Show the file").clicked() {
                paths::reveal(&p);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("What happened?");
        ui.add(
            egui::TextEdit::singleline(&mut app.diag.note)
                .hint_text("e.g. pars don't light up, kick doesn't trigger…")
                .desired_width(f32::INFINITY),
        );
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.diag.include_project, "Include project");
        ui.weak("The report contains IP addresses, device names, the tracks that played and your project. Nothing is sent anywhere.");
    });
    let (p, w, f) = app.diag.summary_counts();
    ui.horizontal(|ui| {
        ui.colored_label(Status::Pass.icon().1, format!("{p} pass"));
        ui.colored_label(Status::Warn.icon().1, format!("{w} warning"));
        ui.colored_label(Status::Fail.icon().1, format!("{f} problem"));
        if !log::previous_crashes().is_empty()
            && ui.small_button("Clear old crash reports").clicked()
        {
            log::clear_crashes();
        }
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("checks")
        .show(ui, |ui| {
            let mut cat = "";
            for c in &app.diag.checks {
                if c.category != cat {
                    cat = c.category;
                    ui.add_space(4.0);
                    ui.strong(cat);
                }
                let (word, colour) = c.status.icon();
                in_columns(ui, [VERDICT_W, NAME_W], |ui, column| match column {
                    0 => { ui.colored_label(colour, word); }
                    1 => { ui.label(RichText::new(&c.name).strong()); }
                    _ => {
                        ui.label(&c.detail);
                        if let Some(h) = c.hint.as_ref().filter(|h| !h.is_empty()) {
                            ui.label(RichText::new(h).italics().color(Color32::from_gray(170)));
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.collapsing("Event log", |ui| {
                ui.horizontal(|ui| {
                    ui.weak("Kept in a file as well, for the last ten times Kickline ran, with each look and why it came.");
                    if ui.small_button("Show the files").clicked() {
                        paths::reveal(&log::on_disk::newest(&paths::logs_dir()));
                    }
                });
                ui.add_space(4.0);
                for e in log::entries().iter().rev().take(200) {
                    let col = match e.level {
                        Level::Info => Color32::from_gray(170),
                        Level::Warn => Status::Warn.icon().1,
                        Level::Error => Status::Fail.icon().1,
                    };
                    let rep = if e.count > 1 {
                        format!(" ×{}", e.count)
                    } else {
                        String::new()
                    };
                    in_columns(ui, [LOG_TIME_W, LOG_SOURCE_W], |ui, column| {
                        ui.colored_label(col, match column {
                            0 => format!("{:.1} s", e.t),
                            1 => e.source.to_string(),
                            _ => format!("{}{rep}", e.message),
                        });
                    });
                }
            });
        });
}

/// "Record a session": saves what Kickline heard and the clock it used, with
/// your marks of the real section (keys 1 to 5), so a misread can be
/// reproduced and fixed without your rig.
fn record_ui(app: &mut View, ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.separator();
    ui.strong("Record a set");
    ui.weak("Records what Kickline hears and decides (not the music) and rekordbox's tracks, so the set can be replayed and the lights tuned. While it plays you can press 1 Groove, 2 Melodic, 3 Build-up, 4 Pause, 5 Drop when the part changes (0 for none); it helps, but isn't needed. The red dot in the top bar does the same.");
    app.set_recording_ui(ui);
}

#[cfg(test)]
mod ready_tests {
    use super::*;

    fn c(status: Status, name: &str) -> Check {
        check("Network", name, status, "detail")
    }

    /// From a live report: "beat from track … the beat is guessed from the
    /// sound" in one line. With Link silent, say where the beat really comes from.
    #[test]
    fn with_link_silent_it_says_where_the_beat_comes_from() {
        use lumen_core::ClockSource;
        let (text, warn) = link_silent_note(ClockSource::Track);
        assert!(text.contains("rekordbox's track") && !text.contains("guessed"), "{text}");
        assert!(!warn);
        let (text, warn) = link_silent_note(ClockSource::Audio);
        assert!(text.contains("from the sound") && warn, "{text}");
    }

    /// With Auto playing and no clips of your own, the report said "no clip is
    /// playing — output is black" while the lights ran.
    #[test]
    fn the_output_is_only_black_when_auto_is_off_too() {
        let mut c = lumen_core::Composition::demo();
        c.layers.iter_mut().for_each(|l| l.active = None);
        c.director.on = false;
        assert!(nothing_plays(&c));
        c.director.on = true;
        assert!(!nothing_plays(&c));
        c.director.on = false;
        c.layers[0].active = Some(0);
        assert!(!nothing_plays(&c));
    }

    #[test]
    fn a_failed_check_is_the_one_thing_to_fix() {
        let v = verdict(&[c(Status::Pass, "a"), c(Status::Fail, "Controller found"), c(Status::Fail, "later")], true, true, true);
        assert!(!v.ready);
        assert!(v.fix.unwrap().starts_with("Controller found"));
    }

    #[test]
    fn output_off_or_no_music_means_not_ready() {
        assert!(!verdict(&[], false, true, true).ready);
        let v = verdict(&[], true, false, true);
        assert!(!v.ready && v.fix.unwrap().contains("music"));
    }

    #[test]
    fn all_well_is_ready_with_nothing_to_fix() {
        assert_eq!(verdict(&[c(Status::Pass, "a")], true, true, true), Verdict { ready: true, fix: None });
    }

    #[test]
    fn warnings_and_manual_play_are_named_but_still_ready() {
        let v = verdict(&[c(Status::Warn, "Wi-Fi")], true, true, true);
        assert!(v.ready && v.fix.unwrap().starts_with("Wi-Fi"));
        let v = verdict(&[], true, true, false);
        assert!(v.ready && v.fix.unwrap().contains("by hand"));
    }
}

