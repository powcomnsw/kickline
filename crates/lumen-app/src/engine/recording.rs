//! What is written down while the lights run: a recorded set, the second by
//! second record for the report, the live status file.

use super::*;

/// A session being recorded for Diagnostics (see lumen_core::recording).
pub struct Recorder {
    pub rec: lumen_core::recording::Recording,
    pub(super) started: Instant,
    /// The section the DJ last marked (0 none, 1 to 5).
    pub mark: u8,
}

impl Engine {
    /// Start recording what the analyser hears and what the clock says.
    pub fn start_recording(&mut self, created: &str) {
        let rec = lumen_core::recording::Recording::new(
            env!("CARGO_PKG_VERSION"),
            created,
            &self.audio.label(),
            self.link_status.as_ref().is_some_and(|l| l.peers > 0),
            self.comp.director.genre.name(),
        );
        log::info("recording", "started");
        self.recorder = Some(Recorder { rec, started: Instant::now(), mark: 0 });
    }

    /// Stop and hand back the recording.
    pub fn stop_recording(&mut self) -> Option<lumen_core::recording::Recording> {
        let r = self.recorder.take()?;
        log::info("recording", format!("stopped after {:.0} s", r.rec.seconds()));
        Some(r.rec)
    }

    pub fn mark_section(&mut self, mark: u8) {
        if let Some(r) = &mut self.recorder {
            r.mark = mark;
        }
        if let Some(r) = &mut self.set_rec {
            r.mark = mark;
        }
    }

    /// Mark which part of the song is playing (0 none, 1-5 as `Section::ALL`).
    pub fn set_mark(&mut self, mark: u8) {
        self.mark_section(mark);
    }

    /// Start recording the whole set to `path`.
    pub fn start_set_recording(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let header = serde_json::json!({
            "app_version": env!("CARGO_PKG_VERSION"),
            // Which build made this recording: two installers of one version differ.
            "build": crate::version::BUILD,
            "created": crate::paths::timestamp().0,
            "source": self.audio.label(),
            "genre": self.comp.director.genre.name(),
            "rate": 1.0 / self.period().as_secs_f64().max(1e-3),
            "spectrum": {
                "bands": lumen_audio::SPECTRUM_BANDS,
                "edges_hz": lumen_audio::spectrum_edges(),
                "floor_db": lumen_audio::SPECTRUM_FLOOR_DB,
                "db_step": lumen_audio::SPECTRUM_DB_STEP,
                "window_samples": lumen_audio::SPECTRUM_WINDOW,
                "note": "each band: floor_db + value * db_step, dB below full scale, after the input gain, not levelled",
            },
            "project": { "composition": self.comp, "output": self.output },
            "settings": {
                "director": self.comp.director,
                "link_enabled": self.sync.link_enabled,
                "fire_early_ms": self.sync.lookahead_ms,
                "audio": { "gain": self.audio_settings.gain, "sensitivity": self.audio_settings.sensitivity, "kick_response": format!("{:?}", self.audio_settings.kick_response) },
            },
        });
        let r = crate::set_recording::SetRecorder::start(path, header)?;
        log::info("recording", format!("set recording started: {}", r.path.display()));
        self.set_rec = Some(r);
        Ok(())
    }

    /// Stop recording the set; where it was saved (None: wasn't recording).
    pub fn stop_set_recording(&mut self) -> Option<Result<std::path::PathBuf, String>> {
        let r = self.set_rec.take()?;
        let (secs, frames) = (r.seconds(), r.frames);
        let out = r.finish();
        match &out {
            Ok(p) => log::info("recording", format!("set recording saved after {:.0} s ({frames} frames): {}", secs, p.display())),
            Err(e) => log::error("recording", format!("set recording failed: {e}")),
        }
        Some(out)
    }

    /// This tick in the set recording: a frame, and anything that changed.
    pub(super) fn record_set_tick(&mut self, now: Instant) {
        let Some(r) = &self.set_rec else { return };
        if r.full() {
            let _ = self.stop_set_recording();
            log::warn("recording", "set recording stopped at its 4 hour limit");
            return;
        }
        let c = &self.clock_out;
        let clock = match c.source {
            lumen_core::ClockSource::Manual => 0.0,
            lumen_core::ClockSource::Audio => 1.0,
            lumen_core::ClockSource::Link => 2.0,
            lumen_core::ClockSource::Track => 3.0,
        };
        let section = lumen_core::Section::ALL.iter().position(|s| *s == self.comp.sections.current()).map_or(-1.0, |i| i as f64 + 1.0);
        let lock = self.track.lock.as_ref();
        let lock_pos = lock.map_or(-1.0, |l| l.pos_s(now, self.metrics.input_latency_ms / 1000.0) as f64);
        let lock_level = lock.map_or(0.0, |l| match l.level() {
            "place" => 3.0,
            "bar" => 2.0,
            _ => 1.0,
        });
        let a = &self.comp.heard;
        let r = self.set_rec.as_mut().unwrap();
        let mut f = vec![
            r.seconds(),
            self.comp.beat,
            self.comp.bpm,
            clock,
            c.steady as u8 as f64,
            c.bar_pos.unwrap_or(-1.0),
            self.link_status.as_ref().map_or(0.0, |l| l.peers as f64),
            section,
            r.mark as f64,
            lock_pos,
            lock.map_or(0.0, |l| l.pitch as f64),
            lock_level,
        ];
        f.extend(a.values.iter().map(|v| *v as f64));
        f.extend(a.raw.iter().map(|v| *v as f64));
        f.extend(a.hits.iter().map(|v| *v as f64));
        f.push(self.track.place_ok as u8 as f64);
        f.push(self.track.part.and_then(|p| lumen_core::Section::ALL.iter().position(|s| *s == p)).map_or(0.0, |i| i as f64 + 1.0));
        r.frame(&f);
        // A picture of the whole spectrum with every other frame.
        if r.frames % 2 == 1 {
            if let (Some(p), Some(r)) = (self.spectrum_now(), self.set_rec.as_mut()) {
                r.spectrum(&p);
            }
        }
        let r = self.set_rec.as_mut().unwrap();
        let rt = &self.comp.director_rt;
        // (New colours for the look that is on already are written down too, as what they are.)
        let why = if r.looks_seen == rt.picked { "colours" } else { rt.why() };
        if r.event("look", &format!("{}|{}|{}", rt.look_name, rt.palette_name, rt.turn()), serde_json::json!({ "section": self.comp.sections.current().name(), "look": rt.look_name, "palette": rt.palette_name, "why": why, "theme": rt.theme().map(|t| t.name()) })) {
            r.looks_seen = rt.picked;
        }
        r.event("track", &self.track.name, serde_json::json!({ "title": self.track.name, "bpm": self.track.bpm, "genre": self.track.genre }));
        let named = lock.filter(|l| l.by_sound).and_then(|l| self.track.named_by.as_ref().filter(|n| n.0 == l.track.content_id));
        let lock_key = lock.map(|l| format!("{} {} {:?}", l.words(), l.track.content_id, named)).unwrap_or_default();
        r.event("lock", &lock_key, serde_json::json!({ "level": lock.map(|l| l.level()), "track": lock.map(|l| l.track.label.clone()), "content_id": lock.map(|l| l.track.content_id.clone()), "score": lock.map(|l| l.fit.score), "pitch": lock.map(|l| l.pitch), "by_sound": lock.map(|l| l.by_sound), "how": named.map(|n| n.1), "sure": named.map(|n| n.2) }));
        // The look of the other track in a mix, and how much of the lights it has.
        let other = self.comp.beside.as_ref().map(|b| (b.director.look_name.clone(), b.share));
        let key = other.as_ref().map_or(String::new(), |(look, share)| format!("{look} {}", (share * 5.0) as u32));
        r.event("beside", &key, serde_json::json!({ "look": other.as_ref().map(|o| &o.0), "share": other.as_ref().map(|o| o.1), "drop": self.comp.drop_size }));
        if self.heads.any() {
            let m = self.heads.playing();
            r.event("heads", m.id(), serde_json::json!({ "move": m.name(), "by_hand": self.heads.picker.by_hand }));
        }
        r.event("before", &rt.waits_for_a_drop().to_string(), serde_json::json!({ "dark": rt.waits_for_a_drop() }));
        let d = &self.comp.director;
        r.event("style", &format!("{}|{}", d.genre.name(), d.auto_style), serde_json::json!({ "style": d.genre.name(), "auto_detect": d.auto_style, "why": self.style.why }));
    }

    /// One second of the record kept for the diagnostics report.
    pub(super) fn record_trace(&mut self, r: &lumen_audio::BeatReading, link: Option<&lumen_core::LinkClock>) {
        use crate::trace::{link_offset, Sample};
        let (packets, errors, last_error) = match &self.sender_stats {
            Some(s) => (s.packets, s.errors, s.last_error.clone()),
            None => (0, 0, None),
        };
        let ([kicks, snares], packets, errors) = self.trace.deltas([self.bands.hits[0], self.bands.hits[1]], packets, errors);
        let link = link.filter(|l| l.peers > 0);
        let d = &self.comp.director;
        let mine_playing = self.comp.layers.iter().any(|l| !l.bypass && l.active.is_some() && l.opacity > 0.0);
        let ports = self
            .output
            .lumiverses
            .iter()
            .enumerate()
            .map(|(i, l)| match (self.routes.get(i), &l.interface) {
                _ if l.protocol == lumen_fixtures::Protocol::Usb => sending::adapter_now(l, self.routes.get(i)),
                (Some(lumen_output::RouteState::Up(n)), _) => n.name.clone(),
                (Some(lumen_output::RouteState::Waiting(n)), _) => format!("{n} not connected"),
                (_, Some(n)) if !self.hand.sending() => format!("{n} (output off)"),
                _ => "auto".to_string(),
            })
            .collect();
        #[cfg(test)]
        let ports = if self.force_port_down_for_test { vec!["en9 not connected".to_string()] } else { ports };
        let c = &self.clock_out;
        self.trace.push(Sample {
            t: self.time_s,
            clock: c.source.name(),
            link_beat: c.link_phase,
            steady: c.steady,
            tempo: c.tempo,
            audio_tempo: r.tempo,
            audio_conf: r.tempo_conf,
            locked: r.locked,
            link_peers: link.map_or(0, |l| l.peers),
            link_tempo: link.map_or(0.0, |l| l.tempo),
            link_offset_beats: link.and_then(|l| link_offset(r.tempo, r.beat, l.tempo, l.beat)),
            hit_age_ms: self.hit_timed_back_ms,
            input_ms: self.metrics.input_latency_ms,
            level: self.bands.raw[lumen_core::AudioBand::Level.index()],
            kicks,
            snares,
            section: self.comp.sections.current().name(),
            auto: d.on,
            look: self.comp.director_rt.look_name.clone(),
            mine_muted: d.on && d.mix == lumen_core::AutoMix::Alone && mine_playing,
            output_on: self.hand.sending(),
            packets,
            errors,
            last_error: last_error.filter(|_| errors > 0),
            ports,
            note: c.note.clone(),
            track: self.track.name.clone(),
            search_bpm: self.tracker.range(),
            lock: self.track.lock.as_ref().map(|l| format!("{} {} @{:.1}s score {:.2}", l.level(), l.track.label, l.end_s, l.fit.score)).unwrap_or_default(),
        });
        self.watch_self();
    }

    /// Once a second: raise or clear alerts (saving the evidence when one
    /// starts) and write the live status file.
    pub(super) fn watch_self(&mut self) {
        let recent = self.trace.recent(150);
        let flicker = self.set_log.iter().rev().take_while(|e| e.t > self.time_s - 10.0).count();
        for a in self.monitor.update(&recent, flicker) {
            if let Some(r) = &mut self.set_rec {
                r.event("alert", "", serde_json::json!({ "id": a.id, "message": a.message }));
            }
            let line = format!("{} — {}", a.message, a.hint);
            if a.level == "error" {
                log::error("monitor", line);
            } else {
                log::warn("monitor", line);
            }
            if let Some(dir) = &self.alerts_dir {
                let tail: Vec<_> = recent.iter().rev().take(60).rev().collect();
                let looks: Vec<_> = self.set_log.iter().rev().take(30).rev().map(|e| serde_json::json!({ "t": e.t, "section": e.section.name(), "look": e.look, "why": e.why })).collect();
                let evidence = serde_json::json!({ "status": self.status_json(), "trace": tail, "looks": looks });
                let (dir, a) = (dir.clone(), a.clone());
                crate::monitor::write_later(move || {
                    if let Err(e) = crate::monitor::save_evidence(&dir, &a, &evidence, 30) {
                        log::warn("monitor", format!("couldn't save the alert's evidence: {e}"));
                    }
                });
            }
        }
        if let Some(p) = &self.status_path {
            // (Not here: this is the thread that sends to the lights, and the disk may take a second.)
            let (p, status) = (p.clone(), self.status_json());
            crate::monitor::write_later(move || {
                let _ = crate::monitor::write_atomic(&p, &status);
            });
        }
    }

    /// What Kickline is doing right now, for the live status file.
    pub fn status_json(&self) -> serde_json::Value {
        let c = &self.clock_out;
        let d = &self.comp.director;
        let last = self.trace.recent(1).pop();
        serde_json::json!({
            "kickline": env!("CARGO_PKG_VERSION"),
            "build": crate::version::BUILD,
            "updated_unix": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()),
            "uptime_s": self.time_s,
            "tempo": (c.tempo * 100.0).round() / 100.0,
            "clock": c.source.name(),
            "steady": c.steady,
            "clock_note": c.note,
            "section": self.comp.sections.current().name(),
            "look": self.comp.director_rt.look_name,
            "palette": self.comp.director_rt.palette_name,
            "style": { "now": d.genre.name(), "auto_detect": d.auto_style, "why": self.style.why },
            "auto": { "on": d.on, "mix": d.mix.name(), "hold": self.comp.director_rt.held(), "energy": d.energy },
            "link": { "enabled": self.sync.link_enabled, "peers": self.link_status.as_ref().map_or(0, |l| l.peers), "following": self.clock.following_link() },
            "track": self.track.name,
            "lock": self.track.lock.as_ref().map(|l| serde_json::json!({ "level": l.level(), "track": l.track.label, "score": l.fit.score, "pitch": l.pitch, "by_sound": l.by_sound, "place_ok": self.track.place_ok, "part_by_track": self.track.part.map(|p| p.name()), "parts": self.parts_note() })),
            "output": {
                "on": self.hand.sending(),
                "blackout": self.hand.blackout(),
                "lights_with": self.with.name(),
                "errors_last_s": last.as_ref().map_or(0, |s| s.errors),
                "ports": last.as_ref().map(|s| s.ports.clone()).unwrap_or_default(),
            },
            "level": self.bands.raw[lumen_core::AudioBand::Level.index()],
            "alerts": self.monitor.active,
            "recording": self.set_rec.as_ref().map(|r| serde_json::json!({ "seconds": r.seconds().round(), "file": r.path.display().to_string(), "mark": r.mark })),
            "control": describe_control(self.comp.controls.osc_in),
        })
    }
}

/// How to drive Kickline from outside (for the live status file): the OSC
/// port it listens on (None: off, turn it on under Set up → Controllers)
/// and the addresses that work with no setup.
pub fn describe_control(osc_in: Option<u16>) -> serde_json::Value {
    let addresses: Vec<_> = lumen_core::controls::Target::all(8, 8)
        .into_iter()
        .map(|t| {
            let how = if t == lumen_core::controls::Target::Link { "1 on, 0 off" } else if t.is_continuous() { "a value 0 to 1" } else { "any value (a press)" };
            serde_json::json!({ "address": t.osc_address(), "does": t.name(), "send": how })
        })
        .collect();
    serde_json::json!({
        "osc_in_port": osc_in,
        "how": "Send OSC (UDP) to this computer on osc_in_port. Presses toggle (Blackout, Auto, Hold).",
        "addresses": addresses,
    })
}
