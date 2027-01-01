//! Performance controls on the Play screen: the state line, side faders,
//! crossfader and the hold-to-drop button.

use crate::engine::Engine;
use crate::{engine, looks, stage, theme, util};
use eframe::egui::{self, Color32, RichText, Vec2};
use lumen_core::launch::Next;
use lumen_core::scenes::{self, Role};
use lumen_core::stage_look::{self, StageLook};
use lumen_core::{playbook, Clip, Composition, Generator, Layer, Section};

/// How serious the state line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Ok,
    Warn,
    Bad,
}

/// What is wrong (or right) with the show, in words.
pub fn state(engine: &Engine) -> (Level, String) {
    let e = engine;
    if e.hand.blackout() {
        return (Level::Warn, "Lights are blacked out. Press B or the Blackout button to bring them back.".into());
    }
    if e.output.fixtures.is_empty() {
        return (Level::Bad, "No lights set up yet. Add fixtures in Setup › Output.".into());
    }
    match e.health.state(e.hand.sending()) {
        engine::OutputState::Off => return (Level::Warn, "DMX output is off. Press DMX ON in the top bar to send to the lights.".into()),
        engine::OutputState::Dead => return (Level::Bad, "DMX is on but nothing is reaching the lights. Check the interface and cable (Setup › Output).".into()),
        engine::OutputState::Partial => return (Level::Warn, "Some universes are not getting through. Check the cables and addresses (Setup › Output).".into()),
        _ => {}
    }
    if matches!(e.audio, engine::AudioSource::Off) && e.sync.link_enabled && e.link_status.as_ref().is_none_or(|s| s.peers == 0) {
        return (Level::Warn, "No music source and Link is waiting for rekordbox. Start a track, or pick an input in Setup › Music.".into());
    }
    if matches!(e.audio, engine::AudioSource::Off) {
        return (Level::Warn, "No music source. Pick one in Setup › Music, or switch Link on.".into());
    }
    if e.comp.idle {
        return (Level::Ok, "Waiting for music. The idle look is on.".into());
    }
    if e.comp.master < 0.05 {
        return (Level::Warn, "Master is down, so the lights are dark.".into());
    }
    (Level::Ok, if e.comp.director.on { "Show is running on Auto." } else { "Show is running by hand." }.into())
}

/// One line at the top of the Play side.
pub fn state_line(engine: &Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let (lvl, text) = state(engine);
    let col = match lvl {
        Level::Ok => t.ok,
        Level::Warn => t.warn,
        Level::Bad => t.err,
    };
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            crate::util::dot(ui, col);
            ui.label(RichText::new(text).color(if lvl == Level::Ok { t.weak } else { t.text }).size(t.text_size - 1.0));
        });
    });
    ui.add_space(8.0);
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// What Auto played, as a coloured timeline: one block per look, coloured by
/// the part of the song, with a mark at each drop. Hover for the details.
pub fn set_strip(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let now = engine.uptime_s();
    let log = &engine.set_log;
    if log.is_empty() {
        ui.label(RichText::new("Nothing yet. Switch Auto on and this fills in as the music goes.").color(t.weak).size(t.text_size - 1.0));
        return;
    }
    let from = log[0].t.max(now - 1800.0);
    let span = (now - from).max(1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, t.raised);
    let x_of = |s: f64| rect.left() + ((s - from) / span) as f32 * rect.width();
    for (i, e) in log.iter().enumerate() {
        let end = log.get(i + 1).map_or(now, |n| n.t);
        if end < from {
            continue;
        }
        let r = egui::Rect::from_min_max(egui::pos2(x_of(e.t.max(from)), rect.top()), egui::pos2(x_of(end).max(x_of(e.t.max(from)) + 1.0), rect.bottom()));
        p.rect_filled(r.shrink2(Vec2::new(0.0, 0.0)), 0.0, crate::theme::section_color(e.section));
        p.line_segment([r.left_top(), r.left_bottom()], egui::Stroke::new(1.0, t.panel));
        if e.drop {
            p.line_segment([egui::pos2(r.left(), rect.top()), egui::pos2(r.left(), rect.top() + 8.0)], egui::Stroke::new(2.5, Color32::WHITE));
        }
    }
    if let Some(pos) = resp.hover_pos() {
        let at = from + ((pos.x - rect.left()) / rect.width()) as f64 * span;
        if let Some(e) = log.iter().rev().find(|e| e.t <= at) {
            resp.on_hover_text(format!("{}  {:?}\n{}\n{}\nWhy: {}", clock(e.t), e.section, crate::names::named(&engine.comp, &e.look).unwrap_or_default(), e.palette, e.why));
        }
    }
    let drops = log.iter().filter(|e| e.drop).count();
    let of = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    ui.label(RichText::new(format!("{} · {} · last {}", of(log.len(), "look"), of(drops, "drop"), clock(span))).color(t.weak).size(t.text_size - 2.0));
    if ui.small_button("Clear").clicked() {
        engine.set_log.clear();
    }
}

/// "groove-meteors" as "Groove meteors".
pub fn look_title(id: &str) -> String {
    let mut s = id.replace(['-', '_'], " ");
    if let Some(c) = s.get(..1) {
        let up = c.to_uppercase();
        s.replace_range(..1, &up);
    }
    s
}

/// One line on what a look does: its effects, in the order they are layered.
pub fn look_line(l: &playbook::Look) -> String {
    let names: Vec<_> = l.moves().map(|m| scenes::shown(m.effect)).collect();
    if names.is_empty() { "Dark".into() } else { names.join(" + ") }
}

/// Seconds one frame may spend on the tiles' pictures. The engine waits while
/// they are worked out, so a few are done each frame, the oldest first.
const TILES_BUDGET: f32 = 0.004;
pub const TILE_H: f32 = 84.0;
pub const TILE_GAP: f32 = 6.0;
/// The row of parts over the tiles, with the gap under it.
const PARTS_H: f32 = 30.0 + 8.0;
/// The narrowest a tile gets before one fewer goes on a line.
const TILE_W: f32 = 160.0;

/// How many tiles go across, and how wide each is.
pub fn tiles_across(room: f32) -> (usize, f32) {
    let n = ((room + TILE_GAP) / (TILE_W + TILE_GAP)).floor().max(1.0);
    (n as usize, ((room - TILE_GAP * (n - 1.0)) / n).floor())
}

/// The height the scenes want for this many lines of tiles.
pub fn scenes_height(lines: usize) -> f32 {
    PARTS_H + lines as f32 * (TILE_H + TILE_GAP) - TILE_GAP
}

fn picks(l: &playbook::Look) -> [(Role, Option<Generator>, f32); 3] {
    [(Role::Wash, l.wash), (Role::Motion, l.motion), (Role::Accent, l.accent)].map(|(role, m)| (role, m.and_then(|m| playbook::generator_for(&m, 0, l.section)), m.map_or(0.0, |m| m.level)))
}

fn layer_for(comp: &Composition, role: Role) -> Option<usize> {
    comp.layers.iter().position(|l| l.name.eq_ignore_ascii_case(role.name()))
}

/// With Auto off, a look plays from your own layers: its wash, its motion and
/// its accents each go in the layer of that name, made if it isn't there, and
/// start. What was playing on those three stops; your other layers go on.
///
/// Nothing of yours is written over. An effect already in the layer is used
/// where it is, else it goes in an empty slot; a full layer gives up a slot
/// only to one that a look put there (another click brings that back), and
/// failing that the grid gets a column.
pub fn look_into_layers(comp: &mut Composition, look: &playbook::Look) {
    stop_stage_layers(comp);
    // From the bottom: the wash under the motion under the accents.
    let mut above = comp.layers.len();
    for (role, generator, level) in picks(look) {
        let found = layer_for(comp, role);
        let Some(generator) = generator else {
            if let Some(li) = found {
                comp.play_next(li, Next::default());
                above = li;
            }
            continue;
        };
        let li = found.unwrap_or_else(|| {
            comp.layers.insert(above, Layer::new(role.name(), comp.columns));
            above
        });
        above = li;
        let clips = &comp.layers[li].clips;
        let here = clips.iter().position(|c| c.as_ref().is_some_and(|c| c.generator == generator));
        let from_a_look = |c: &Clip| playbook::LOOKS.iter().flat_map(picks).any(|(r, g, _)| r == role && g.as_ref() == Some(&c.generator) && c.name == clip_name(&c.generator));
        let free = || clips.iter().position(|c| c.is_none()).or_else(|| clips.iter().rposition(|c| c.as_ref().is_some_and(from_a_look)));
        let ci = here.or_else(free).unwrap_or_else(|| {
            comp.columns += 1;
            for l in &mut comp.layers {
                l.clips.resize(comp.columns, None);
            }
            comp.columns - 1
        });
        if here.is_none() {
            comp.layers[li].clips[ci] = Some(Clip::new(clip_name(&generator), generator));
        }
        comp.play_next(li, Next { clip: Some(ci), level: Some(level) });
    }
}

/// The layer a group's piece of one of the stage's own looks plays from.
fn stage_layer(group: &str) -> String {
    format!("Stage: {group}")
}

fn stop_stage_layers(comp: &mut Composition) {
    for li in 0..comp.layers.len() {
        if comp.layers[li].name.starts_with("Stage: ") {
            comp.play_next(li, Next::default());
        }
    }
}

/// The same with one of the stage's own looks: each group's piece goes in a
/// layer of its own, aimed at that group. The other looks' three layers stop.
/// A slot in them is kept for each look, under its name; no other clip is touched.
pub fn stage_look_into_layers(comp: &mut Composition, look: &StageLook) {
    for role in [Role::Wash, Role::Motion, Role::Accent] {
        if let Some(li) = layer_for(comp, role) {
            comp.play_next(li, Next::default());
        }
    }
    stop_stage_layers(comp);
    for (piece, generator) in look.pieces.iter().filter_map(|p| Some((p, p.generator(look.section)?))) {
        let name = stage_layer(&piece.group);
        let li = comp.layers.iter().position(|l| l.name == name).unwrap_or_else(|| {
            comp.layers.push(Layer::new(&name, comp.columns));
            comp.layers.len() - 1
        });
        let clips = &comp.layers[li].clips;
        let ci = clips.iter().position(|c| c.as_ref().is_some_and(|c| c.name == look.name)).or_else(|| clips.iter().position(|c| c.is_none())).unwrap_or_else(|| {
            comp.columns += 1;
            for l in &mut comp.layers {
                l.clips.resize(comp.columns, None);
            }
            comp.columns - 1
        });
        let l = &mut comp.layers[li];
        // (The same clip as before, where this look has one: clicking a scene again changes nothing in the show.)
        let mut clip = Clip::new(look.name.clone(), generator);
        if let Some(was) = &l.clips[ci] {
            clip.id = was.id;
        }
        l.clips[ci] = Some(clip);
        l.target = Some(piece.group.clone());
        comp.play_next(li, Next { clip: Some(ci), level: Some(piece.level) });
    }
}

/// What a layer plays, or with `soon`, once what it waits for has come.
fn clip_of(l: &Layer, soon: bool) -> Option<&Clip> {
    match l.waiting.filter(|_| soon) {
        Some(w) => l.clips.get(w.next.clip?)?.as_ref(),
        None => l.clip(),
    }
}

/// Is this one of the stage's own what those layers are playing (or will be, with `soon`)?
pub fn stage_look_in_layers(comp: &Composition, look: &StageLook, soon: bool) -> bool {
    !look.pieces.is_empty()
        && look.pieces.iter().all(|p| {
            let playing = comp.layers.iter().find(|l| l.name == stage_layer(&p.group) && !l.bypass).and_then(|l| clip_of(l, soon));
            playing.is_some_and(|c| c.name == look.name && Some(&c.generator) == p.generator(look.section).as_ref())
        })
}

/// A tile: one of the stage's own looks, or one of Kickline's.
#[derive(Clone)]
enum Scene {
    Own(StageLook),
    Look(&'static playbook::Look),
}

impl Scene {
    /// What the engine calls it.
    fn id(&self) -> String {
        match self {
            Scene::Own(l) => l.engine_id(),
            Scene::Look(l) => l.id.to_string(),
        }
    }

    fn title(&self) -> String {
        match self {
            Scene::Own(l) => l.name.clone(),
            Scene::Look(l) => look_title(l.id),
        }
    }

    fn section(&self) -> Section {
        match self {
            Scene::Own(l) => l.section,
            Scene::Look(l) => l.section,
        }
    }

    fn line(&self) -> String {
        match self {
            Scene::Own(_) => "Made for this stage".into(),
            Scene::Look(l) => look_line(l),
        }
    }

    fn more(&self, d: &lumen_core::DirectorSettings) -> bool {
        match self {
            _ if d.own_order[self.section().index()].on => false,
            Scene::Own(l) => l.fav,
            Scene::Look(l) => d.fav_looks.iter().any(|f| f == l.id),
        }
    }

    fn in_layers(&self, comp: &Composition, soon: bool) -> bool {
        match self {
            Scene::Own(l) => stage_look_in_layers(comp, l, soon),
            Scene::Look(l) => look_in_layers(comp, l, soon),
        }
    }
}

/// The scenes of a part: the stage's own first (on or off, as with the
/// others: a click is asking for it), then Kickline's. In an order of the DJ's
/// own, when he gave the part one.
fn scenes_for(d: &lumen_core::DirectorSettings, groups: &[String], sec: Section) -> Vec<Scene> {
    let own = d.stage_looks.iter().filter(|l| l.section == sec && l.fits(groups)).cloned().map(Scene::Own);
    let mut all: Vec<Scene> = own.chain(playbook::looks_for(sec).map(Scene::Look)).collect();
    if d.own_order[sec.index()].on {
        let order = d.in_order(sec);
        all.sort_by_key(|s| order.iter().position(|x| *x == s.id()));
    }
    all
}

fn clip_name(g: &Generator) -> String {
    scenes::shown(&scenes::name(g)).into_owned()
}

/// Is this look what those three layers are playing (or will be, with `soon`)?
pub fn look_in_layers(comp: &Composition, look: &playbook::Look, soon: bool) -> bool {
    picks(look).into_iter().any(|(_, g, _)| g.is_some())
        && picks(look).into_iter().all(|(role, g, _)| {
            let playing = layer_for(comp, role).map(|li| &comp.layers[li]).filter(|l| !l.bypass).and_then(|l| clip_of(l, soon));
            playing.map(|c| &c.generator) == g.as_ref()
        })
}

/// Scenes, or cues: which of the two the tiles are.
pub fn tabs(play: &mut crate::clips::State, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.spacing_mut().item_spacing.x = 14.0;
    for (word, cues, tip) in [("Scenes", false, "Looks made for each part of a song"), ("Cues", true, "What you have saved to come back to")] {
        let on = play.cues == cues;
        let label = egui::Label::new(RichText::new(word).font(theme::bold(t.text_size)).color(if on { t.text } else { t.weak })).sense(egui::Sense::click());
        let r = ui.add(label).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
        if on {
            ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 3.0, egui::Stroke::new(2.0, t.accent));
        }
        if r.clicked() {
            play.cues = cues;
            play.renaming = None;
        }
    }
    ui.add_space(-2.0);
}

/// The scenes: every look Auto can play for a part of the song, the stage's own first, each with its
/// picture. Click one to play it now: as something Auto is trying, or with
/// Auto off from your own layers. `note` says so in a few words, where there is room.
pub fn scene_tiles(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, note: &str) {
    let t = theme::current();
    let id = egui::Id::unique("scene_section");
    // (Opens on the part that is playing.)
    let mut sec: Section = ui.data(|d| d.get_temp(id)).unwrap_or(engine.comp.sections.current());
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        tabs(play, ui);
        ui.spacing_mut().item_spacing.x = 6.0;
        for s in Section::ALL {
            let on = sec == s;
            let ink = if on { t.on_accent } else { t.text };
            let b = egui::Button::new(RichText::new(format!("    {}", s.name())).font(theme::bold(t.text_size - 2.0)).color(ink)).fill(if on { t.accent } else { t.raised }).min_size(Vec2::new(0.0, 30.0));
            let r = ui.add(b);
            ui.painter().circle_filled(egui::pos2(r.rect.left() + 16.0, r.rect.center().y), 4.0, if on { t.on_accent } else { crate::theme::section_color(s) });
            if r.clicked() {
                sec = s;
            }
        }
        let g = ui.painter().layout_no_wrap(note.to_string(), egui::FontId::proportional(t.text_size - 3.0), t.weak);
        if ui.available_width() > g.size().x + 10.0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(g));
        }
    });
    ui.add_space(PARTS_H - 30.0 - ui.spacing().item_spacing.y);
    ui.data_mut(|d| d.insert_temp(id, sec));
    let on = engine.comp.director.on;
    let live = looks::live(&engine.comp).map(|l| l.0);
    let shape = stage::lights_shape(engine);
    let places = stage::mini_places(&engine.output);
    let mut pick = None;
    let mut seen = Vec::new();
    egui::ScrollArea::vertical().id_salt("scene_tiles").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(TILE_GAP);
        let (across, w) = tiles_across(ui.available_width());
        let all = scenes_for(&engine.comp.director, &engine.output.group_names(), sec);
        for line in all.chunks(across) {
            ui.horizontal(|ui| {
                for l in line {
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, TILE_H), egui::Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let id = l.id();
                    let playing = if on { live.as_deref().map(|x| x.strip_prefix("look:").unwrap_or(x)) == Some(&id) } else { l.in_layers(&engine.comp, false) };
                    let waits = (!on && !playing && engine.comp.layers.iter().any(|l| l.waiting.is_some()) && l.in_layers(&engine.comp, true)).then(|| engine.comp.into_the_wait());
                    let more = l.more(&engine.comp.director);
                    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    let words = Words { title: l.title(), line: l.line(), mark: playing.then_some("Playing"), lit: playing, more };
                    tile(&p, rect, &words, (shape, &places, play.tiles.picture(&id)), r.hovered());
                    if let Some(k) = waits {
                        crate::clip_grid::paint_wait(&p, rect, rect.shrink(6.0), k);
                    }
                    if r.on_hover_text(match l {
                        Scene::Own(own) => format!("{}: {}", own.name, crate::stage_look_ui::made_of(own)),
                        Scene::Look(_) => format!("{}: {}", l.title(), l.line()),
                    }).clicked() {
                        pick = Some(l.clone());
                    }
                    seen.push(id);
                }
            });
        }
    });
    refresh_tiles(engine, play, ui.input(|i| i.time), sec, &seen);
    if let Some(l) = pick {
        play_now(engine, play, &l);
    }
}

/// Play it now: as something Auto is trying, or with Auto off from your own layers.
fn play_now(engine: &mut Engine, play: &mut crate::clips::State, l: &Scene) {
    if engine.comp.director.on {
        return engine.play_scene(&l.id());
    }
    engine.pressed("scene", &l.id());
    let before = engine.comp.layers.len();
    match l {
        Scene::Own(own) => stage_look_into_layers(&mut engine.comp, own),
        Scene::Look(l) => look_into_layers(&mut engine.comp, l),
    }
    if engine.comp.layers.len() != before {
        // (New layers can move the one being looked at.)
        play.inspect = None;
    }
}

/// The most of the stage's own looks that get a button in Performance mode:
/// any more are too small to hit in the dark.
const OWN_BUTTONS: usize = 6;

/// Those that do: all that can play here, in the order of the Looks page, so
/// that each stays where the hand knows it, whatever part is on. With too many, those played more first.
fn own_buttons(own: &[StageLook], groups: &[String]) -> Vec<StageLook> {
    let mut fit: Vec<StageLook> = own.iter().filter(|l| l.fits(groups) && !l.pieces.is_empty()).cloned().collect();
    if fit.len() > OWN_BUTTONS {
        fit.sort_by_key(|l| !l.fav);
        fit.truncate(OWN_BUTTONS);
    }
    fit
}

/// A button for each of the stage's own looks, for Performance mode: one press
/// plays it, in any part. Nothing at all on a stage without any. `low`: smaller
/// ones, for a window with little height.
pub fn own_look_buttons(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, low: bool) {
    let t = theme::current();
    let own = own_buttons(&engine.comp.director.stage_looks, &engine.output.group_names());
    if own.is_empty() {
        return;
    }
    let on = engine.comp.director.on;
    let live = looks::live(&engine.comp).map(|l| l.0);
    let gap = ui.spacing().item_spacing.x;
    let (least, high, text) = if low { (125.0, 46.0, 17.0) } else { (150.0, 56.0, 20.0) };
    let across = own.len().min((((ui.available_width() + gap) / (least + gap)) as usize).max(1));
    let size = Vec2::new(((ui.available_width() - gap * (across as f32 - 1.0)) / across as f32).floor(), high);
    let mut pick = None;
    for line in own.chunks(across) {
        ui.horizontal(|ui| {
            for l in line {
                let playing = if on { live.as_deref() == Some(&l.engine_id()) } else { stage_look_in_layers(&engine.comp, l, false) };
                let flash = engine.comp.director.flash_safe && l.strobe();
                let (fill, ink) = if playing { theme::on() } else { (t.raised, t.text) };
                let r = ui.add_enabled_ui(!flash, |ui| util::two_line_button(ui, size, &l.name, l.section.name(), text, fill, ink)).inner;
                let r = r.on_hover_text("Play it now").on_disabled_hover_text("It strobes, and Flash-safe is on.");
                if r.clicked() {
                    pick = Some(Scene::Own(l.clone()));
                }
            }
        });
    }
    if let Some(l) = pick {
        play_now(engine, play, &l);
    }
}

/// The scenes' pictures: those in sight are worked out again.
fn refresh_tiles(engine: &mut Engine, play: &mut crate::clips::State, time: f64, sec: Section, seen: &[String]) {
    // (One of the stage's own that was deleted needn't be kept.)
    play.tiles.lights.retain(|id, _| !id.starts_with(stage_look::PREFIX) || seen.contains(id));
    refresh_pictures(play, time, seen, |id| Some(engine.lights_of(id, sec, 0.0)));
}

/// Work the pictures in sight out again, the oldest first, for as long as a frame can spare.
pub fn refresh_pictures(play: &mut crate::clips::State, time: f64, seen: &[String], draw: impl Fn(&str) -> Option<Vec<Vec<[u8; 3]>>>) {
    let started = std::time::Instant::now();
    let age = |lights: &std::collections::BTreeMap<String, (f64, Vec<Vec<[u8; 3]>>)>, id: &str| lights.get(id).map_or(-1.0, |x| x.0);
    let mut order = seen.to_vec();
    order.sort_by(|a, b| age(&play.tiles.lights, a).total_cmp(&age(&play.tiles.lights, b)));
    for id in order {
        // (Fifteen times a second is plenty for a picture this size.)
        if time - age(&play.tiles.lights, &id) < 0.066 || started.elapsed().as_secs_f32() > TILES_BUDGET {
            break;
        }
        let lights = draw(&id).unwrap_or_default();
        play.tiles.lights.insert(id, (time, lights));
    }
}

/// What a tile says, beside its picture.
pub struct Words<'a> {
    pub title: String,
    pub line: String,
    /// "Playing", "Now", "Next", "Last".
    pub mark: Option<&'a str>,
    /// It is what the lights show.
    pub lit: bool,
    /// Auto plays it more than the others.
    pub more: bool,
}

/// One tile: the look on your lights, its name, what it is made of, and
/// whether it is playing. Where its name was written.
pub fn tile(p: &egui::Painter, rect: egui::Rect, w: &Words, rig: (f32, &[Vec<(f32, f32)>], &[Vec<[u8; 3]>]), hovered: bool) -> egui::Rect {
    let t = theme::current();
    p.rect_filled(rect, t.radius + 1, if w.lit { theme::mix(t.panel, t.accent, 0.16) } else if hovered { t.hover } else { t.raised });
    let h = rect.height() - 12.0;
    // As wide as the rig's shape asks for, with most of the tile left for the words.
    let pic = egui::Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new((h * rig.0).clamp(42.0, rect.width() * 0.36), h));
    stage::paint_mini(p, pic, rig.0, rig.1, rig.2);
    let left = pic.right() + 8.0;
    let wide = rect.right() - left - 6.0;
    let title = p.layout(w.title.clone(), theme::bold(t.text_size - 2.5), t.text, wide);
    let mut job = egui::text::LayoutJob::simple(w.line.clone(), egui::FontId::proportional(t.text_size - 4.0), t.weak, wide);
    // Marked or not, the words stay inside the tile.
    let marked = w.mark.is_some() || w.more;
    job.wrap.max_rows = if marked || title.rows.len() > 1 { 2 } else { 3 };
    if marked && title.rows.len() > 1 {
        job.wrap.max_rows = 1;
    }
    let line = p.layout_job(job);
    let mark_h = if marked { 16.0 } else { 0.0 };
    let mut y = rect.center().y - (title.size().y + line.size().y + 2.0 + mark_h) / 2.0;
    let name = egui::Rect::from_min_size(egui::pos2(left, y), title.size());
    for g in [title, line] {
        let gh = g.size().y;
        p.galley(egui::pos2(left, y), g, t.text);
        y += gh + 2.0;
    }
    let mut x = left;
    if let Some(mark) = w.mark {
        if w.lit {
            util::triangle(p, egui::pos2(x + 4.0, y + 7.0), 9.0, util::Point::Right, t.accent);
            x += 13.0;
        }
        x = p.text(egui::pos2(x, y), egui::Align2::LEFT_TOP, mark, theme::bold(t.text_size - 4.0), if w.lit { t.accent } else { t.weak }).right() + 6.0;
    }
    if w.more {
        crate::widgets::paint_often(p, egui::pos2(x + 8.0, y + 6.0), lumen_core::playbook::Often::More);
    }
    if w.lit {
        p.rect_stroke(rect, t.radius + 1, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
    }
    name
}

/// Left, Centre and Right faders, the crossfader, and hold-to-drop.
pub fn mix_faders(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.spacing_mut().slider_width = 200.0;
    for (label, which) in [("Left", 0), ("Centre", 1), ("Right", 2)] {
        ui.horizontal(|ui| {
            ui.add_sized([52.0, 18.0], egui::Label::new(RichText::new(label).color(t.weak)));
            let g = &mut engine.comp.gains;
            let x = match which {
                0 => &mut g.left,
                1 => &mut g.centre,
                _ => &mut g.right,
            };
            ui.add(egui::Slider::new(x, 0.0..=1.0).show_value(false)).on_hover_text("Dims the lights set to this side of the stage (Design, a group's role)");
        });
    }
    ui.horizontal(|ui| {
        ui.add_sized([52.0, 18.0], egui::Label::new(RichText::new("A / B").color(t.weak)));
        ui.add(egui::Slider::new(&mut engine.comp.crossfade, 0.0..=1.0).show_value(false))
            .on_hover_text("Crossfade between layers set to deck A and deck B. In the middle both play. Layers on neither deck are unaffected.");
    });
}

/// Hold to build, let go to drop: two lines, at any size.
pub fn drop_button_sized(engine: &mut Engine, ui: &mut egui::Ui, size: Vec2, big: f32) {
    let t = theme::current();
    let id = egui::Id::unique("hold_to_drop");
    let was: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let (word, note) = if was { ("Building…", "Let go to drop") } else { ("Hold to build", "Release to drop · Space bar") };
    let r = util::two_line_button(ui, size, word, note, big, if was { t.warn } else { t.accent }, if was { Color32::BLACK } else { t.on_accent })
        .on_hover_text("Hold: the lights build up. Let go: the drop lands, for a few bars (Space).");
    let down = r.is_pointer_button_down_on() || (!ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_down(egui::Key::Space)));
    set_drop(engine, was, down);
    ui.data_mut(|d| d.insert_temp(id, down));
}

/// The change from not holding to holding, and back.
fn set_drop(engine: &mut Engine, was: bool, down: bool) {
    if down != was {
        engine.hold_to_build(down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With clips set to start on the bar, a scene goes over in one piece on
    /// it: its levels and the layers it stops don't run ahead of its clips.
    #[test]
    fn a_scene_waits_for_the_bar_in_one_piece() {
        let mut c = Composition::new(16, 9, 3);
        let (first, second) = (playbook::find("groove-radar").unwrap(), playbook::find("groove-sweep").unwrap());
        look_into_layers(&mut c, first);
        c.launch = lumen_core::Launch::Bar;
        c.tick(0.5);
        let levels: Vec<f32> = c.layers.iter().map(|l| l.opacity).collect();
        look_into_layers(&mut c, second);
        assert!(look_in_layers(&c, first, false) && look_in_layers(&c, second, true));
        assert_eq!(c.layers.iter().map(|l| l.opacity).collect::<Vec<_>>(), levels);
        for _ in 0..40 {
            c.tick(0.05);
        }
        assert!(look_in_layers(&c, second, false) && !look_in_layers(&c, first, false));
    }

    #[test]
    fn holding_builds_and_letting_go_drops() {
        let mut e = Engine::new(lumen_core::Composition::demo(), lumen_fixtures::AdvancedOutput::demo());
        let _ = crate::log::on_disk::said_here();
        set_drop(&mut e, false, true);
        assert_eq!(e.comp.sections.current(), Section::BuildUp);
        set_drop(&mut e, true, true);
        assert_eq!(e.comp.sections.current(), Section::BuildUp);
        set_drop(&mut e, true, false);
        assert_eq!(e.comp.sections.current(), Section::Drop);
        set_drop(&mut e, false, false);
        assert_eq!(e.comp.sections.current(), Section::Drop, "nothing changes while not holding");
        // (A set of his had three seconds of drop in a build-up, and nothing to say whether he had done it.)
        let said = crate::log::on_disk::said_here();
        assert_eq!(said.iter().filter(|s| s.0 == "pressed").map(|s| s.1.as_str()).collect::<Vec<_>>(), ["hold to build", "let go to drop"]);
    }

    #[test]
    fn scene_tiles_have_names_and_lines_for_every_look() {
        assert_eq!(look_title("groove-meteors"), "Groove meteors");
        for s in Section::ALL {
            assert!(playbook::looks_for(s).count() >= 1);
            for l in playbook::looks_for(s) {
                assert!(!look_title(l.id).is_empty());
                assert!(look_line(l) != "Dark" || l.id.contains("dark"), "{} has effects", l.id);
            }
        }
        let l = playbook::find("groove-meteors").unwrap();
        assert_eq!(look_line(l), "Solid + Meteor + Kick burst");
        assert_eq!(look_line(playbook::find("groove-sweep").unwrap()), "Palette wash + Left / right + Beat pulse");
    }

    fn playing(c: &Composition) -> Vec<(String, String)> {
        c.layers.iter().filter_map(|l| Some((l.name.clone(), l.clip()?.name.clone()))).collect()
    }

    /// With Auto off, a click on a scene used to switch Auto back on. Now it
    /// fills your own layers, so what is lit in the grid is what plays.
    #[test]
    fn with_auto_off_a_scene_plays_from_your_layers() {
        let mut c = Composition::new(16, 9, 6);
        c.layers.push(Layer::new("Mine", 6));
        let look = playbook::find("groove-sweep").unwrap();
        assert!(!look_in_layers(&c, look, false));
        look_into_layers(&mut c, look);
        let names: Vec<_> = c.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Accent", "Motion", "Wash"], "the wash underneath, and yours where it was");
        assert_eq!(playing(&c).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["Beat pulse", "Left / right", "Palette wash"]);
        assert_eq!(c.layers[3].opacity, 0.5, "at the level the look has it");
        assert!(look_in_layers(&c, look, false));
        // The same one again uses the same slots; another one stops being it.
        look_into_layers(&mut c, look);
        assert_eq!(c.layers.iter().map(|l| l.clips.iter().flatten().count()).sum::<usize>(), 3);
        look_into_layers(&mut c, playbook::find("groove-meteors").unwrap());
        assert!(!look_in_layers(&c, look, false));
        assert_eq!(c.layers.len(), 4);
    }

    /// A look with no accent leaves none playing from the look before it.
    #[test]
    fn a_scene_stops_the_layers_it_has_nothing_for() {
        let mut c = Composition::new(16, 9, 6);
        look_into_layers(&mut c, playbook::find("groove-sweep").unwrap());
        let less = playbook::LOOKS.iter().find(|l| l.accent.is_none() && l.moves().count() > 0).expect("a look without an accent");
        look_into_layers(&mut c, less);
        assert_eq!(playing(&c).len(), less.moves().count());
        assert!(look_in_layers(&c, less, false));
    }

    /// The dragon's own looks are scenes too, first in their part, and with
    /// Auto off one plays from a layer for each group.
    #[test]
    fn a_stages_own_look_is_a_scene_and_plays_from_a_layer_for_each_group() {
        let own = crate::example_stages::dragon_looks();
        let mut d = lumen_core::DirectorSettings { stage_looks: own.clone(), ..Default::default() };
        let groups = crate::example_stages::dragon_show().output.group_names();
        let drops = scenes_for(&d, &groups, Section::Drop);
        assert_eq!((drops[0].id().as_str(), drops[0].title().as_str()), ("stage:fire-breath", "Fire breath"));
        assert_eq!(drops.len(), 1 + playbook::looks_for(Section::Drop).count());
        assert_eq!(scenes_for(&d, &["Bar".into()], Section::Drop).len(), drops.len() - 1, "not on a stage without its groups");
        // In the DJ's own order for the part, when it has one.
        d.move_before(Section::Drop, "stage:fire-breath", Some(&drops[3].id()));
        assert_eq!(scenes_for(&d, &groups, Section::Drop)[0].id(), "stage:fire-breath");
        d.own_order[Section::Drop.index()].on = true;
        assert_eq!(scenes_for(&d, &groups, Section::Drop)[2].id(), "stage:fire-breath");

        let mut c = Composition::new(16, 9, 3);
        let mut mine = Layer::new("Mine", 3);
        mine.clips[0] = Some(Clip::new("My clip", Generator::Rainbow { scale: 1.0, beats_per_cycle: 3.0 }));
        c.layers.push(mine);
        c.trigger(0, 0);
        look_into_layers(&mut c, playbook::find("groove-sweep").unwrap());
        let fire = &own[0];
        stage_look_into_layers(&mut c, fire);
        assert!(stage_look_in_layers(&c, fire, false) && !look_in_layers(&c, playbook::find("groove-sweep").unwrap(), false));
        assert_eq!(playing(&c).len(), 1 + fire.pieces.len(), "yours goes on: {:?}", playing(&c));
        assert!(c.layers.iter().filter(|l| l.name.starts_with("Stage: ")).all(|l| l.target.as_deref() == l.name.strip_prefix("Stage: ")));
        // Another, the same again, and one of Kickline's: nothing is left over from the one before.
        let layers = c.layers.len();
        for l in own.iter().chain(&own) {
            stage_look_into_layers(&mut c, l);
            assert!(stage_look_in_layers(&c, l, false), "{}", l.name);
            assert_eq!(playing(&c).len(), 1 + l.pieces.len(), "{}", l.name);
        }
        assert_eq!(c.layers.len(), layers);
        look_into_layers(&mut c, playbook::find("groove-sweep").unwrap());
        assert_eq!(playing(&c).len(), 4);
        assert_eq!(c.layers[0].clips[0].as_ref().unwrap().name, "My clip");
    }

    /// Performance mode has a button for each of the stage's own looks, always
    /// in the same place: the part that is on doesn't move them. The six
    /// those played more first where there are more, and none a stage hasn't the groups for.
    #[test]
    fn performance_mode_has_a_button_for_each_of_the_stages_own_looks() {
        let look = |n: usize, group: &str| StageLook::new(&format!("l{n}"), &format!("Look {n}"), Section::ALL[n % 5], &[(group, "Kick flash", 0, 1.0)]);
        let ids = |own: &[StageLook]| own_buttons(own, &["Head".into()]).iter().map(|l| l.id.clone()).collect::<Vec<_>>();
        let mut own: Vec<_> = (0..4).map(|n| look(n, "Head")).collect();
        own.push(look(4, "Spine"));
        assert_eq!(ids(&own), ["l0", "l1", "l2", "l3"]);
        own.extend((5..9).map(|n| look(n, "Head")));
        own.last_mut().unwrap().fav = true;
        assert_eq!(ids(&own), ["l8", "l0", "l1", "l2", "l3", "l5"]);
        assert!(ids(&[]).is_empty());
    }

    /// Clicking through every scene must not write over a clip you made, nor
    /// grow the grid without end.
    #[test]
    fn scenes_never_write_over_your_own_clips() {
        let mut c = Composition::new(16, 9, 3);
        let mut wash = Layer::new("Wash", 3);
        for k in 0..3 {
            wash.clips[k] = Some(Clip::new(format!("Mine {k}"), Generator::Rainbow { scale: 0.1 + k as f32, beats_per_cycle: 3.0 }));
        }
        c.layers.push(wash);
        for l in playbook::LOOKS {
            look_into_layers(&mut c, l);
            assert!(l.moves().count() == 0 || look_in_layers(&c, l, false), "{} plays", l.id);
        }
        let li = layer_for(&c, Role::Wash).unwrap();
        for k in 0..3 {
            assert_eq!(c.layers[li].clips[k].as_ref().unwrap().name, format!("Mine {k}"));
        }
        assert_eq!(c.columns, 4, "one column more, for the scenes to use");
        assert!(c.layers.iter().all(|l| l.clips.len() == 4));
    }

    /// Five across on the board's width, fewer in a narrow window, never none.
    #[test]
    fn scene_tiles_share_the_width() {
        assert_eq!(tiles_across(840.0).0, 5);
        assert_eq!(tiles_across(1216.0).0, 7);
        assert_eq!(tiles_across(100.0).0, 1);
        for room in [330.0, 840.0, 911.0, 1500.0] {
            let (n, w) = tiles_across(room);
            assert!(n as f32 * w + (n - 1) as f32 * TILE_GAP <= room, "{room}");
        }
    }
}
