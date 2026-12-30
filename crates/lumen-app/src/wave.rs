//! The strip across the top of Live and Performance mode: the music as a
//! blue / orange / white waveform (bass, mids, highs), with the beat and bar
//! lines and the song's parts underneath. Up to the white line it is what has
//! been heard; beyond it, dimmed, the playing track's own waveform still to
//! come, with a tag where each part starts. By ear nothing is known ahead,
//! and nothing is drawn there. During a mix that side is shared: the track
//! playing above, the next one, as soon as it is heard, below it.

use crate::ahead::{self, Coming, Sight};
use crate::{stage, theme, View};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use lumen_core::{AudioBand, Section};
use std::collections::VecDeque;

/// One look at the music.
#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    low: f32,
    mid: f32,
    high: f32,
    section: Section,
    beat: f64,
}

#[derive(Default)]
pub struct History {
    samples: VecDeque<Sample>,
}

/// Seconds of music kept.
const KEEP: f64 = 60.0;

impl History {
    fn push(&mut self, s: Sample) {
        // A frame or two a tick is plenty; skip repeats from busy repaints.
        if self.samples.back().is_some_and(|l| s.t - l.t < 0.02) {
            return;
        }
        self.samples.push_back(s);
        while self.samples.front().is_some_and(|f| s.t - f.t > KEEP) {
            self.samples.pop_front();
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.samples.len()
    }
}

const BLUE: Color32 = Color32::from_rgb(66, 112, 226);
const ORANGE: Color32 = Color32::from_rgb(255, 160, 62);
const WHITE: Color32 = Color32::from_rgb(245, 240, 230);

/// The end of the track, where the parts have their colours.
const END: Color32 = Color32::from_rgb(191, 191, 191);
/// How much of its colour the waveform still to come keeps.
const DIMMED: f32 = 0.42;
/// Room under the waveform for the line of parts.
const LINE_ROOM: f32 = 11.0;

/// Where things are on the strip: what has been heard runs up to the white
/// line, a third of the way across, and what is still to come goes on from it.
struct Place {
    rect: Rect,
    /// The waveform's part of it, and where the line of parts under that ends.
    area: Rect,
    floor: f32,
    now_x: f32,
    /// Points across for a second of music as it plays.
    second: f32,
}

impl Place {
    fn new(rect: Rect, bpm: f64) -> Place {
        let span = (BEHIND + AHEAD) * 4.0 * 60.0 / bpm.max(20.0);
        Place { rect, area: Rect::from_min_max(rect.min + Vec2::new(0.0, 4.0), rect.max - Vec2::new(0.0, LINE_ROOM)), floor: rect.bottom() - 3.0, now_x: (rect.left() + rect.width() * (BEHIND / (BEHIND + AHEAD)) as f32).round(), second: (rect.width() as f64 / span) as f32 }
    }

    /// The strip shared by two tracks: the upper half and the lower one, a gap between them.
    fn halves(&self) -> [Place; 2] {
        let middle = ((self.rect.top() + self.floor) / 2.0).round();
        [(self.rect.top(), middle - 2.0), (middle + 2.0, self.floor)].map(|(top, floor)| Place {
            rect: Rect::from_min_max(Pos2::new(self.rect.left(), top), Pos2::new(self.rect.right(), floor)),
            area: Rect::from_min_max(Pos2::new(self.rect.left(), top + 2.0), Pos2::new(self.rect.right(), floor - 6.0)),
            floor,
            ..*self
        })
    }

    /// Where it is `in_s` seconds from now (less than none: ago).
    fn x(&self, in_s: f64) -> f32 {
        self.now_x + in_s as f32 * self.second
    }

    fn line(&self, p: &egui::Painter, x: f32, bar: bool, dimmed: f32) {
        let t = theme::current();
        let c = if bar { t.accent.gamma_multiply(0.9) } else { t.line };
        p.line_segment([Pos2::new(x, self.area.top()), Pos2::new(x, self.area.bottom())], Stroke::new(if bar { 1.5 } else { 1.0 }, theme::mix(t.panel, c, dimmed)));
    }

    /// Bass behind, mids over it, highs on top, mirrored around the middle.
    fn look(&self, p: &egui::Painter, x: f32, wide: f32, heights: [f32; 3], dimmed: f32) {
        column(p, self.area, x, wide, heights, dimmed, theme::current().panel);
    }

    /// A stretch of the line of parts along the bottom.
    fn part(&self, p: &egui::Painter, from: f32, to: f32, high: f32, c: Color32) {
        p.rect_filled(Rect::from_min_max(Pos2::new(from, self.floor - high), Pos2::new(to, self.floor)), 0.0, c);
    }
}

/// One look at the music in `area`, on `ground`.
pub fn column(p: &egui::Painter, area: Rect, x: f32, wide: f32, heights: [f32; 3], dimmed: f32, ground: Color32) {
    let (mid, half) = (area.center().y, area.height() / 2.0);
    for (val, col, k) in [(heights[0], BLUE, 1.0f32), (heights[1], ORANGE, 0.7), (heights[2], WHITE, 0.4)] {
        let h = val.clamp(0.0, 1.0) * half * k;
        if h > 0.3 {
            p.rect_filled(Rect::from_min_max(Pos2::new(x - wide * 0.5, mid - h), Pos2::new(x + wide * 0.5, mid + h)), 0.0, theme::mix(ground, col, dimmed));
        }
    }
}

/// Bars shown behind now, and ahead of it.
const BEHIND: f64 = 8.0;
const AHEAD: f64 = 16.0;

/// How the strip is drawn: beside the page's other controls, or to be read from two metres.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Live,
    Perform,
}

/// The strip at the top of the Live page.
pub fn strip(v: &mut View, ui: &mut egui::Ui) {
    draw(v, ui, Kind::Live);
    ui.add_space(8.0);
}

/// The strip of Performance mode, with the track's name on the part already played.
pub fn perform_strip(v: &mut View, ui: &mut egui::Ui) {
    draw(v, ui, Kind::Perform);
}

/// Which of the tags over the coming parts have room for their words: each
/// one's left edge and width, and where the strip ends. Two parts can start a
/// bar apart (a pause before a drop): a tag that would run into the next one
/// is left out, but for the last of them, and its line stays.
fn tags_that_fit(tags: &[(f32, f32)]) -> Vec<bool> {
    (0..tags.len()).map(|i| tags.get(i + 1).is_none_or(|next| tags[i].0 + tags[i].1 + 2.0 <= next.0)).collect()
}

fn draw(v: &mut View, ui: &mut egui::Ui, kind: Kind) {
    let t = theme::current();
    let now = ui.input(|i| i.time);
    let bands = v.e.bands;
    let sample = Sample {
        t: now,
        low: bands.get(AudioBand::Sub).max(bands.get(AudioBand::Bass)),
        mid: bands.get(AudioBand::LowMid).max(bands.get(AudioBand::HighMid)),
        high: bands.get(AudioBand::High),
        section: v.e.comp.sections.current(),
        beat: v.e.comp.beat,
    };
    v.s.wave.push(sample);

    let height = if kind == Kind::Live { 88.0 } else { 78.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), if kind == Kind::Live { Sense::click() } else { Sense::hover() });
    let p = ui.painter_at(rect);
    theme::card(&p, rect, t.radius + 2);
    let at = Place::new(rect, v.e.comp.bpm);

    behind(v, &p, &at, now);
    ahead(v, ui, &p, &at, kind);
    missing(v, ui, &p, &at);
    if kind == Kind::Perform {
        name(v, ui, &p, &at);
    }
    p.rect_stroke(rect, t.radius + 2, theme::edge(), egui::StrokeKind::Inside);
    // Now.
    p.rect_filled(Rect::from_min_max(Pos2::new(at.now_x - 1.0, rect.top()), Pos2::new(at.now_x + 2.0, rect.bottom() - 3.0)), 0.0, Color32::WHITE);
    if kind == Kind::Live {
        crate::updates_ui::notice(v, ui, &p, at.rect, at.now_x);
        readouts(v, ui, &p, &at);
        resp.context_menu(|ui| crate::parts_ui::menu(v, ui));
    }
    let right = if kind == Kind::Live { " Right-click to correct the track's parts." } else { "" };
    resp.on_hover_text(format!("Left of the white line: the last {BEHIND:.0} bars, as Kickline heard them. Right of it: the next {AHEAD:.0}, from the track's own file, while the lights follow the track; in a mix the next track is under it. Blue is bass, orange the mids, white the highs; the line underneath is the song's parts.{right}"));
}

/// The music source that isn't there, where the music would be. At a gig
/// nobody looks in Setup › Music to find out why the lights don't move.
fn missing(v: &mut View, ui: &mut egui::Ui, p: &egui::Painter, at: &Place) {
    let Some(name) = v.e.missing.clone() else { return };
    let t = theme::current();
    let (x, mid) = (at.now_x + 24.0, at.area.center().y);
    // (The words first, then what to do about it; a long name is cut short to leave it room.)
    let wide = 136.0;
    let mut job = egui::text::LayoutJob::simple_singleline(format!("No music: {name} isn't connected"), theme::bold(16.0), t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((at.rect.right() - x - 16.0 - wide - 32.0).max(80.0));
    let words = ui.painter().layout_job(job);
    let button = Rect::from_min_size(Pos2::new(x + 16.0 + words.size().x.max(250.0) + 20.0, mid - 17.0), Vec2::new(wide, 34.0));
    p.circle_filled(Pos2::new(x + 4.0, mid - 11.0), 4.0, t.warn);
    p.galley(Pos2::new(x + 16.0, mid - 11.0 - words.size().y / 2.0), words, t.text);
    p.text(Pos2::new(x + 16.0, mid + 11.0), egui::Align2::LEFT_CENTER, "Kickline uses it as soon as it is back", egui::FontId::proportional(t.text_size - 1.0), t.weak);
    // (In a place of its own: `ui.put` would pull what comes below up under it.)
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(button));
    let word = egui::RichText::new("Choose another").font(theme::bold(t.text_size - 1.0));
    if place.add_sized(button.size(), egui::Button::new(word)).clicked() {
        v.s.mode = crate::Mode::Setup;
        v.s.page = crate::Page::Music;
    }
}

/// How far back a look at `x` is drawn: to the one before it, at `before`.
fn reach(before: Option<f32>, x: f32, step: f32) -> f32 {
    before.map(|b| x - b + 0.4).filter(|d| *d < 12.0).unwrap_or(step).max(step)
}

/// What has been heard, and the parts the lights played.
fn behind(v: &View, p: &egui::Painter, at: &Place, now: f64) {
    let step = (at.second * 0.033).max(1.5);
    let mut before: Option<&Sample> = None;
    let mut stretch: Option<(Section, f32, f32)> = None;
    for s in &v.s.wave.samples {
        let x = at.x(s.t - now);
        if x < at.rect.left() - 2.0 {
            continue;
        }
        // One stretch of colour for each part, 2 points between them.
        match &mut stretch {
            Some((part, _, to)) if *part == s.section => *to = x,
            _ => {
                if let Some((part, from, to)) = stretch.replace((s.section, x, x)) {
                    at.part(p, from, to.max(x - 2.0), 5.0, stage::section_color(part));
                }
            }
        }
        if let Some(b) = before {
            if s.beat.floor() != b.beat.floor() && s.beat > b.beat {
                at.line(p, x, (s.beat.floor() as i64).rem_euclid(4) == 0, 1.0);
            }
        }
        let wide = reach(before.map(|b| at.x(b.t - now)), x, step);
        at.look(p, x - (wide - step) / 2.0, wide, [s.low, s.mid, s.high], 1.0);
        before = Some(s);
    }
    if let Some((part, from, _)) = stretch {
        at.part(p, from, at.now_x, 5.0, stage::section_color(part));
    }
}

/// What is still to come, as far as it is known.
fn ahead(v: &View, ui: &egui::Ui, p: &egui::Painter, at: &Place, kind: Kind) {
    let t = theme::current();
    // (The past is drawn a little over the line: this side of it is clean.)
    let side = Rect::from_min_max(Pos2::new(at.now_x, at.rect.top()), at.rect.max);
    p.rect_filled(side, t.radius + 2, t.panel);
    let off = matches!(v.e.audio, crate::engine::AudioSource::Off);
    let listening = v.e.comp.sections.listening() && !v.e.comp.idle;
    let note = |words: &str| {
        let size = if kind == Kind::Live { 16.0 } else { 18.0 };
        p.text(Pos2::new(at.now_x + 24.0, at.area.center().y), egui::Align2::LEFT_CENTER, words, egui::FontId::proportional(size), t.weak);
    };
    let a = match v.e.sight(std::time::Instant::now()) {
        // (Which one, and a way to choose another: `missing`.)
        _ if v.e.missing.is_some() => return,
        _ if off => return note("Pick an audio source to see the music here"),
        Sight::Track(a) => a,
        Sight::Checking => {
            let mut x = at.now_x;
            while x < at.rect.right() {
                at.part(p, x, x + 14.0, 8.0, Color32::from_rgb(138, 138, 138));
                x += 26.0;
            }
            return note("Checking the place…");
        }
        Sight::ByEar if listening => return note("Listening: nothing known ahead"),
        Sight::ByEar => return note("Waiting for music"),
    };
    let p = &p.with_clip_rect(side.intersect(p.clip_rect()));
    let big = kind == Kind::Perform;
    // The next track's name, by the white line; or at the far end, when one of
    // its parts starts under it (at `part_x`), whose tag is worth more there.
    let name = |next: &str, bottom: f32, part_x: Option<f32>| {
        let font = theme::bold(if big { 15.0 } else { 13.0 });
        let words = egui::WidgetText::from(RichText::new(format!("Next: {next}")).font(font.clone()).color(t.text)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (at.rect.right() - at.now_x) * 0.45, font);
        let size = words.size() + Vec2::new(12.0, 0.0);
        let left = if part_x.is_some_and(|x| x < at.now_x + 8.0 + size.x) { at.rect.right() - 8.0 - size.x } else { at.now_x + 8.0 };
        let place = Rect::from_min_size(Pos2::new(left, bottom - size.y), size);
        p.rect_filled(place, t.radius, t.panel.gamma_multiply(0.86));
        p.galley(place.min + Vec2::new(6.0, 0.0), words, t.text);
    };
    let Some((next, b)) = v.e.next_sight(std::time::Instant::now()) else {
        to_come(ui, p, at, &a, if big { (18.0, 28.0) } else { (14.0, 22.0) }, 8.0);
        // (Ready on the other deck, and not to be heard yet: its name is all.)
        if let Some(next) = &v.e.mix.next_waits {
            name(next, at.area.bottom(), None);
        }
        return;
    };
    let [above, below] = at.halves();
    let tags = if big { (15.0, 20.0) } else { (13.0, 18.0) };
    to_come(ui, p, &above, &a, tags, 5.0);
    to_come(ui, p, &below, &b, tags, 5.0);
    p.rect_filled(Rect::from_min_max(Pos2::new(at.now_x, above.floor + 1.5), Pos2::new(at.rect.right(), below.rect.top() - 1.5)), 0.0, t.line);
    // Its name, under its tags.
    let part_x = ahead::coming(&b.parts, b.pos_s, b.end_s()).first().map(|c| below.x((c.at_s - b.pos_s) / b.pitch.max(0.1)));
    name(&next, below.area.bottom(), part_x);
}

/// One track from here on: its waveform, its beats and its parts, with a tag
/// (`size` of the words, `high`) where each one starts and a line `thick` under them.
fn to_come(ui: &egui::Ui, p: &egui::Painter, at: &Place, a: &ahead::Ahead, (size, high): (f32, f32), thick: f32) {
    let pitch = a.pitch.max(0.1);
    // Where a place in the track is on the strip, and the last place drawn.
    let x_of = |s: f64| at.x((s - a.pos_s) / pitch);
    // (Not past the track's end, which has a tag of its own.)
    let last_s = (a.pos_s + ((at.rect.right() - at.now_x) / at.second) as f64 * pitch).min(a.end_s());
    for (s, bar) in ahead::beats(&a.grid.grid, a.pos_s, last_s) {
        at.line(p, x_of(s), bar, DIMMED);
    }
    if let Some(o) = &a.outline {
        let step = (at.second as f64 / pitch / lumen_audio::soundprint::RATE as f64) as f32 + 0.4;
        for (s, heights) in o.between(a.pos_s, last_s) {
            at.look(p, x_of(s), step, heights, DIMMED);
        }
    }
    // The line of parts, and a tag where each one starts.
    let coming: Vec<Coming> = ahead::coming(&a.parts, a.pos_s, a.end_s());
    let colour = |c: Option<Section>| c.map_or(END, stage::section_color);
    let mut from = (at.now_x, a.parts.at(a.pos_s));
    for c in &coming {
        let x = x_of(c.at_s);
        if let Some(part) = from.1 {
            at.part(p, from.0, x.min(at.rect.right() + 2.0) - 2.0, thick, stage::section_color(part));
        }
        from = (x, c.part);
        if x > at.rect.right() {
            break;
        }
    }
    let shown: Vec<(f32, Color32, std::sync::Arc<egui::Galley>)> = coming
        .iter()
        .map(|c| (x_of(c.at_s), c))
        .filter(|(x, _)| *x < at.rect.right())
        .map(|(x, c)| {
            let (what, when) = c.words();
            (x, colour(c.part), ui.painter().layout_no_wrap(format!("{what} {when}"), theme::bold(size), Color32::BLACK))
        })
        .collect();
    let fits = tags_that_fit(&shown.iter().map(|(x, _, g)| (*x, g.size().x + 20.0)).collect::<Vec<_>>());
    for ((x, c, g), fits) in shown.into_iter().zip(fits) {
        p.rect_filled(Rect::from_min_max(Pos2::new(x, at.rect.top()), Pos2::new(x + 2.0, at.area.bottom())), 0.0, c);
        if fits {
            let tag = Rect::from_min_size(Pos2::new(x, at.rect.top()), Vec2::new(g.size().x + 20.0, high));
            p.rect_filled(tag, egui::CornerRadius { nw: 0, ne: 0, sw: 0, se: 4 }, c);
            p.galley(Pos2::new(x + 10.0, tag.center().y - g.size().y / 2.0), g, Color32::BLACK);
        }
    }
}

/// The track's name, the time and how far it is followed, over the part already played.
fn name(v: &View, ui: &egui::Ui, p: &egui::Painter, at: &Place) {
    let t = theme::current();
    p.rect_filled(Rect::from_min_max(at.rect.min, Pos2::new(at.now_x - 1.0, at.rect.bottom() - LINE_ROOM)), t.radius + 2, t.panel.gamma_multiply(0.8));
    let (track, time) = v.e.now_playing(std::time::Instant::now()).map(|l| crate::play::track_and_time(&l)).unwrap_or(("No track recognised".into(), String::new()));
    let heard = v.e.track.lock.is_some();
    let time = p.layout_no_wrap(time, egui::FontId::proportional(20.0), theme::mix(t.weak, t.text, 0.5));
    // (The time keeps its room: a long title is cut short.)
    let room = at.now_x - at.rect.left() - 28.0 - if time.size().x > 0.0 { time.size().x + 10.0 } else { 0.0 };
    let title = egui::WidgetText::from(RichText::new(track).font(theme::bold(24.0)).color(if heard { t.text } else { t.weak })).into_galley(ui, Some(egui::TextWrapMode::Truncate), room.max(40.0), theme::bold(24.0));
    let left = at.rect.left() + 14.0;
    let (wide, base) = (title.size().x, at.rect.top() + 8.0 + title.size().y);
    p.galley(Pos2::new(left, at.rect.top() + 8.0), title, t.text);
    p.galley(Pos2::new(left + wide + 10.0, base - time.size().y - 1.0), time, t.text);
    let (word, colour, _) = crate::auto::trust(v);
    p.text(Pos2::new(left, at.rect.top() + 38.0), egui::Align2::LEFT_TOP, word, theme::bold(16.0), colour);
}

/// How long the part has been on, and by ear how sure that is: with the
/// track's own parts followed there is nothing to be unsure of ("44% sure"
/// stood there right on a drop the track itself had announced).
fn beats_line(beats: u32, sure: Option<f32>) -> String {
    let beats = format!("{beats} beat{}", if beats == 1 { "" } else { "s" });
    sure.map_or(beats.clone(), |s| format!("{beats} · {:.0}% sure", s * 100.0))
}

/// The tempo and the part, big, over what has been: never over what is to come.
fn readouts(v: &View, ui: &egui::Ui, p: &egui::Painter, at: &Place) {
    let t = theme::current();
    let src = v.e.clock_out.source;
    let synced = src != lumen_core::ClockSource::Manual;
    let big = theme::bold(34.0);
    let small = egui::FontId::proportional(t.text_size - 3.0);
    let back = t.panel.gamma_multiply(0.93);
    let bpm_box = Rect::from_min_size(at.rect.min + Vec2::new(8.0, 8.0), Vec2::new(128.0, 62.0));
    p.rect_filled(bpm_box, t.radius, back);
    p.text(bpm_box.min + Vec2::new(10.0, 4.0), egui::Align2::LEFT_TOP, format!("{:.1}", v.e.comp.bpm), big.clone(), t.text);
    p.text(bpm_box.min + Vec2::new(10.0, 43.0), egui::Align2::LEFT_TOP, match src {
        lumen_core::ClockSource::Audio => "BPM · MUSIC",
        lumen_core::ClockSource::Link => "BPM · LINK",
        lumen_core::ClockSource::Track => "BPM · TRACK",
        lumen_core::ClockSource::Manual => "BPM",
    }, small.clone(), if synced { t.ok } else { t.weak });

    let sec = v.e.comp.sections.current();
    let listening = v.e.comp.sections.listening() && !matches!(v.e.audio, crate::engine::AudioSource::Off);
    let (name, col) = if listening { (sec.name().to_uppercase(), stage::section_color(sec)) } else { (if v.e.missing.is_some() { "NO MUSIC" } else { "LISTENING" }.to_string(), t.weak) };
    let sub = if listening { beats_line(v.e.comp.sections.beats_in, (!v.e.comp.sections.following_map() && !v.e.comp.quiet).then_some(v.e.comp.sections.reading.confidence)) } else { if v.e.missing.is_some() { "" } else { "waiting for music" }.to_string() };
    let left = bpm_box.right() + 10.0;
    let sec_box = Rect::from_min_size(Pos2::new(left, bpm_box.top()), Vec2::new((at.now_x - 6.0 - left).min(200.0), 62.0));
    p.rect_filled(sec_box, t.radius, back);
    // (In a narrow window the word shrinks to its box.)
    let mut word = ui.painter().layout_no_wrap(name.clone(), big, col);
    if word.size().x > sec_box.width() - 16.0 {
        word = ui.painter().layout_no_wrap(name, theme::bold(34.0 * (sec_box.width() - 16.0) / word.size().x), col);
    }
    p.galley(Pos2::new(sec_box.left() + 10.0, sec_box.top() + 4.0 + (41.0 - word.size().y).max(0.0) / 2.0), word, col);
    p.text(sec_box.min + Vec2::new(10.0, 43.0), egui::Align2::LEFT_TOP, sub, small, t.weak);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(t: f64) -> Sample {
        Sample { t, low: 0.5, mid: 0.3, high: 0.1, section: Section::Groove, beat: t * 2.0 }
    }

    #[test]
    fn keeps_a_minute_and_skips_repeats() {
        let mut h = History::default();
        for i in 0..4000 {
            h.push(sample(i as f64 * 0.033));
        }
        // 132 s of samples: only the last 60 s are kept.
        assert!(h.len() > 1500 && h.len() < 2000, "{}", h.len());
        let before = h.len();
        let last = h.samples.back().unwrap().t;
        h.push(sample(last + 0.001));
        assert_eq!(h.len(), before, "a repaint right after another must not add a sample");
    }

    /// The white line stays a third of the way across, eight bars after the
    /// left edge and sixteen before the right, whatever the tempo and the window.
    #[test]
    fn sixteen_bars_are_ahead_of_the_white_line_and_eight_behind() {
        for (wide, bpm) in [(1248.0, 158.0), (1028.0, 200.0), (2528.0, 145.0)] {
            let at = Place::new(Rect::from_min_size(Pos2::new(16.0, 100.0), Vec2::new(wide, 88.0)), bpm);
            let bar = 240.0 / bpm;
            assert!((at.now_x - (16.0 + wide / 3.0)).abs() <= 0.5);
            assert!((at.x(16.0 * bar) - (16.0 + wide)).abs() < 1.0, "{wide} at {bpm}: {}", at.x(16.0 * bar));
            assert!((at.x(-8.0 * bar) - 16.0).abs() < 1.0);
        }
    }

    /// In a mix two tracks share the strip, which gets no taller: both halves
    /// lie in it, one over the other, each with its own line of parts, at the same scale.
    #[test]
    fn two_tracks_share_the_strip_in_a_mix() {
        for high in [88.0, 78.0] {
            let at = Place::new(Rect::from_min_size(Pos2::new(16.0, 100.0), Vec2::new(1248.0, high)), 150.0);
            let [a, b] = at.halves();
            assert!(at.rect.contains_rect(a.rect) && at.rect.contains_rect(b.rect) && a.floor < b.rect.top());
            assert!((a.rect.height() - b.rect.height()).abs() <= 3.0, "{} and {}", a.rect.height(), b.rect.height());
            for half in [&a, &b] {
                assert!(half.area.height() >= 25.0 && half.area.bottom() <= half.floor - 5.0, "room for a line under it: {:?}", half.area);
                assert_eq!((half.now_x, half.x(4.0)), (at.now_x, at.x(4.0)));
            }
        }
    }

    #[test]
    fn how_sure_it_is_is_only_said_by_ear() {
        assert_eq!(beats_line(1, None), "1 beat");
        assert_eq!(beats_line(16, Some(0.62)), "16 beats · 62% sure");
    }

    /// Seen on the PC: thin black gaps in what had been heard, wherever a
    /// repaint came late. A look reaches back to the one before it.
    #[test]
    fn a_late_repaint_leaves_no_gap_in_the_waveform() {
        assert_eq!(reach(None, 100.0, 1.5), 1.5, "the first one");
        assert_eq!(reach(Some(99.0), 100.0, 1.5), 1.5);
        assert!(reach(Some(94.0), 100.0, 1.5) >= 6.0, "a late one");
        assert_eq!(reach(Some(20.0), 100.0, 1.5), 1.5, "but nothing is made up for a real stop");
    }

    /// A pause of one bar before a drop: its tag would be cut off by the
    /// drop's, so only the drop's is there. The last one always is.
    #[test]
    fn a_tag_with_no_room_leaves_it_to_the_next_part() {
        assert_eq!(tags_that_fit(&[(600.0, 130.0), (652.0, 114.0), (1100.0, 150.0)]), [false, true, true]);
        assert_eq!(tags_that_fit(&[(600.0, 130.0), (740.0, 114.0)]), [true, true]);
        assert!(tags_that_fit(&[]).is_empty());
    }
}
