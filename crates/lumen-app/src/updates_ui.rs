//! New versions of Kickline, on the screen: the notice on Live, Setup ›
//! Updates, and what is new, once after an update.

use crate::engine::Engine;
use crate::theme;
use crate::updates::{self, Ask, Can, Doing, How, Item, News, Shown, Trouble};
use crate::places::{Nav, Page};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Without music for this long, nothing of an update is in the way of a set.
const QUIET: Duration = Duration::from_secs(60);
/// And for this long before one is put in when Kickline is closed: closed and
/// opened again in the middle of a night, it has to open.
const SET_OVER: Duration = Duration::from_secs(600);
/// What is new opens in the first moments, or the next time.
const AT_THE_START: Duration = Duration::from_secs(45);

pub struct State {
    pub handle: updates::Handle,
    /// Kickline was opened, and music was heard last (or a set recorded).
    opened: Option<Instant>,
    music_at: Option<Instant>,
    /// "Update now" was pressed: Kickline closes as soon as the installer runs.
    going: bool,
    /// What is new is open: which of `news`, whether all of it is shown, and
    /// whether it opened by itself.
    open: Option<(usize, bool, bool)>,
    /// The page shows all that the new version brings.
    all: bool,
    news: Vec<News>,
    pictures: BTreeMap<String, egui::TextureHandle>,
}

impl State {
    pub fn new(handle: updates::Handle) -> State {
        State { handle, opened: None, music_at: None, going: false, open: None, all: false, news: Vec::new(), pictures: BTreeMap::new() }
    }

    /// How long there has been no music.
    fn quiet_for(&self, now: Instant) -> Duration {
        self.music_at.map_or(Duration::MAX, |t| now.saturating_duration_since(t))
    }

    /// Open what the newest version brought (for the guide's pictures).
    pub fn show_news(&mut self) {
        self.open = Some((0, false, true));
    }
}

/// Where "Show me" goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    Live,
    Setup(Page),
    /// The setup guide, over the page that is open.
    Guide,
}

/// Where a word in `docs/whats-new.md` leads.
fn page_of(word: &str) -> Option<To> {
    let setup = |p| Some(To::Setup(p));
    match word {
        "live" => Some(To::Live),
        "guide" => Some(To::Guide),
        "design" => setup(Page::Stage),
        "looks" => setup(Page::Looks),
        "effects" => setup(Page::Effects),
        "output" => setup(Page::Output),
        "heads" => setup(Page::Heads),
        "music" => setup(Page::Music),
        "auto" => setup(Page::Auto),
        "controllers" => setup(Page::Controllers),
        "updates" => setup(Page::Updates),
        "diagnostics" => setup(Page::Diagnostics),
        _ => None,
    }
}

fn picture(name: &str) -> Option<&'static [u8]> {
    match name {
        "cues" => Some(include_bytes!("../assets/new/cues.png")),
        "moves" => Some(include_bytes!("../assets/new/moves.png")),
        "order" => Some(include_bytes!("../assets/new/order.png")),
        "usb" => Some(include_bytes!("../assets/new/usb.png")),
        _ => None,
    }
}

/// Every frame: whether a set is going on, and what waits for it to be over.
pub fn watch(engine: &mut Engine, updates: &mut State, ctx: &egui::Context, guide_open: bool) {
    let now = Instant::now();
    let playing = engine.comp.sections.listening() && !engine.comp.idle || engine.set_rec.is_some();
    let show_mode = engine.comp.director.show_mode;
    let shown = updates.handle.shown();
    let s = &mut *updates;
    let opened = *s.opened.get_or_insert(now);
    if playing {
        s.music_at = Some(now);
    }
    let quiet = s.quiet_for(now) >= QUIET;
    updates.handle.may.quiet.store(quiet, Ordering::Relaxed);
    updates.handle.may.show_mode.store(show_mode, Ordering::Relaxed);
    let s = &mut *updates;
    if s.going {
        match next(&shown.doing, shown.trouble.is_some(), !quiet || show_mode) {
            Next::Wait => ctx.request_repaint_after(Duration::from_millis(100)),
            Next::GiveUp => s.going = false,
            Next::Start => match &shown.doing {
                Doing::Here(f) if updates::can() == Can::ByHand => {
                    s.going = false;
                    crate::paths::open(f.as_os_str());
                }
                _ => updates.handle.ask(Ask::Start { open_after: true, done: None }),
            },
            Next::Close => {
                s.going = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    // (With music on, the next time Kickline is opened. The setup guide comes first.)
    if shown.news_for.is_some() && updates.open.is_none() && updates.quiet_for(now) == Duration::MAX && now.duration_since(opened) < AT_THE_START && !guide_open {
        updates.open = Some((0, false, true));
        updates.handle.ask(Ask::NewsShown);
    }
}

/// What "Update now" does next, until Kickline closes.
#[derive(Debug, PartialEq)]
enum Next {
    Wait,
    /// The installer (which waits for Kickline to be gone),
    Start,
    /// and once that runs, Kickline closes.
    Close,
    GiveUp,
}

/// (`set`: one has begun since he pressed it. It comes first: the notice is there again when it is over.)
fn next(doing: &Doing, trouble: bool, set: bool) -> Next {
    match doing {
        _ if set => Next::GiveUp,
        Doing::Here(_) => Next::Start,
        Doing::Started(_) => Next::Close,
        Doing::Nothing if trouble => Next::GiveUp,
        _ => Next::Wait,
    }
}

/// Whether a version that is here goes in now that Kickline is being closed.
fn goes_in(how: How, here: bool, can: Can, quiet_for: Duration, switching_off: bool) -> bool {
    how == How::Itself && here && can == Can::ByItself && quiet_for >= SET_OVER && !switching_off
}

/// Kickline is closed, and everything is saved.
pub fn leave(updates: &State) {
    let shown = updates.handle.shown();
    let quiet_for = updates.quiet_for(Instant::now());
    if goes_in(shown.how, matches!(shown.doing, Doing::Here(_)), updates::can(), quiet_for, updates::switching_off()) {
        updates.handle.start_and_wait();
    }
}

/// "Looked 3 hours ago".
fn looked(at: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let ago = |n: u64, what: &str| format!("Looked {n} {what}{} ago", if n == 1 { "" } else { "s" });
    match now.saturating_sub(at) {
        _ if at == 0 => "Not looked yet".into(),
        0..=119 => "Looked just now".into(),
        s @ 120..=7199 => ago(s / 60, "minute"),
        s @ 7200..=172_799 => ago(s / 3600, "hour"),
        s => ago(s / 86_400, "day"),
    }
}

/// Why "Update now" can't be pressed.
fn not_now(engine: &Engine, updates: &State) -> Option<&'static str> {
    if updates.quiet_for(Instant::now()) < QUIET {
        Some("Not during a set: Kickline has to close for it. Wait until no music has played for a minute.")
    } else if engine.comp.director.show_mode {
        Some(updates::SHOW_MODE)
    } else {
        None
    }
}

fn update_words(can: Can) -> (&'static str, &'static str) {
    match can {
        Can::ByItself => ("Update now", "Kickline closes, puts the new one in and opens it again."),
        Can::Asking => ("Update now", "Kickline closes, and Windows asks whether it may: it was put in for everyone on this computer. Then it opens again."),
        Can::ByHand => ("Get it", "Fetches it and opens it. Then close Kickline and drag the new one into Applications, as the first time."),
        Can::Page => ("Open its page", "Opens the page to get it from."),
    }
}

/// "Update now", or what goes in its place. True: he pressed it.
fn update_button(engine: &mut Engine, updates: &mut State, ui: &mut egui::Ui, shown: &Shown, word: &str, size: Vec2) {
    let t = theme::current();
    let can = updates::can();
    let (_, tip) = update_words(can);
    let not = not_now(engine, updates).filter(|_| can != Can::Page);
    let b = egui::Button::new(RichText::new(word).font(theme::bold(t.text_size - 0.5)).color(t.on_accent)).fill(t.accent).min_size(size);
    if ui.add_enabled(not.is_none(), b).on_hover_text(tip).on_disabled_hover_text(not.unwrap_or_default()).clicked() {
        if can == Can::Page || shown.newer.as_ref().is_none_or(|r| r.file.is_none()) {
            crate::paths::open(updates::PAGE.as_ref());
        } else {
            updates.going = true;
            updates.handle.ask(Ask::Get);
        }
    }
}

/// How far it is: "12 of 23 MB", and a line that fills up.
fn progress(ui: &egui::Ui, p: &egui::Painter, line: Rect, got: u64, of: u64) {
    let t = theme::current();
    let k = (got as f32 / of.max(1) as f32).clamp(0.0, 1.0);
    p.rect_filled(line, 2.0, t.raised);
    p.rect_filled(Rect::from_min_size(line.min, Vec2::new(line.width() * k, line.height())), 2.0, t.accent);
    ui.ctx().request_repaint_after(Duration::from_millis(100));
}

fn megabytes(b: u64) -> u64 {
    b / 1_000_000
}

/// On Live, at the far right of the strip where the music goes: only while
/// there has been none for a while, so that it is never in the way of a set.
pub fn notice(engine: &mut Engine, updates: &mut State, nav: &mut Nav, ui: &mut egui::Ui, p: &egui::Painter, strip: Rect, from_x: f32) {
    let shown = updates.handle.shown();
    // (That GitHub couldn't be asked for the newest is nothing to do with this one.)
    let trouble = shown.trouble.as_ref().filter(|t| **t != Trouble::NoAnswer);
    let refused = trouble.is_some_and(Trouble::refused);
    let says_so = shown.how == How::Tell || shown.how == How::Itself && refused;
    let Some(r) = shown.newer.clone().filter(|_| says_so && !shown.passed || updates.going) else { return };
    if updates.quiet_for(Instant::now()) < QUIET || engine.missing.is_some() || engine.comp.director.show_mode {
        return;
    }
    let t = theme::current();
    let mid = strip.center().y;
    let fetching = if let Doing::Fetching(n) = shown.doing { Some(n) } else { None };
    let going_in = matches!(shown.doing, Doing::Starting | Doing::Started(_));
    let title = match trouble {
        _ if fetching.is_some() => format!("Fetching Kickline {}", r.version),
        _ if going_in => format!("Putting in Kickline {}", r.version),
        Some(_) if refused => format!("Couldn't put in Kickline {}", r.version),
        Some(_) => format!("Couldn't fetch Kickline {}", r.version),
        None => format!("Kickline {} is ready", r.version),
    };
    let title = p.layout_no_wrap(title, theme::bold(t.text_size), t.text);
    let (word, _) = update_words(updates::can());
    let word = if word == "Update now" { "Update" } else { word };
    let wide = p.layout_no_wrap(word.into(), theme::bold(t.text_size - 0.5), t.text).size().x + 36.0;
    let room = 18.0 + 18.0 + title.size().x.max(120.0) + 24.0 + wide + 8.0 + 34.0 + 24.0;
    let left = strip.right() - room;
    // (Beside the strip's own words where both fit; in their place where they don't.)
    let clear = Rect::from_min_max(Pos2::new(if left > from_x + 360.0 { left } else { from_x + 2.0 }, strip.top() + 1.0), strip.max - Vec2::splat(1.0));
    p.rect_filled(clear, t.radius + 2, t.panel);
    if left > from_x + 360.0 {
        p.vline(left, strip.top() + 12.0..=strip.bottom() - 12.0, theme::edge());
    }
    let x = left + 18.0;
    p.circle_filled(Pos2::new(x + 4.0, mid - 11.0), 4.5, if trouble.is_some() { t.warn } else { t.accent });
    p.galley(Pos2::new(x + 18.0, mid - 11.0 - title.size().y / 2.0), title.clone(), t.text);
    let under = Pos2::new(x + 18.0, mid + 12.0);
    let small = egui::FontId::proportional(t.text_size - 1.0);
    if let (Some(n), Some(f)) = (fetching, &r.file) {
        progress(ui, p, Rect::from_min_size(under + Vec2::new(0.0, -2.0), Vec2::new(strip.right() - 24.0 - under.x, 4.0)), n, f.1);
        p.text(Pos2::new(strip.right() - 24.0, mid - 11.0), egui::Align2::RIGHT_CENTER, format!("{} of {} MB", megabytes(n), megabytes(f.1)), small, t.weak);
        return;
    }
    if going_in {
        p.text(under, egui::Align2::LEFT_CENTER, "Kickline closes, and opens again", small, t.weak);
        return;
    }
    if trouble.is_some() && !refused {
        p.text(under, egui::Align2::LEFT_CENTER, "No connection?", small, t.weak);
    } else {
        let link = p.layout_no_wrap(if refused { "Why \u{203A}" } else { "What's new \u{203A}" }.into(), theme::bold(t.text_size - 1.0), t.accent);
        let place = Rect::from_min_size(under - Vec2::new(0.0, link.size().y / 2.0), link.size());
        p.galley(place.min, link, t.accent);
        if ui.interact(place.expand(4.0), ui.scope_id().with("update_news"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            nav.setup(Page::Updates);
        }
    }
    let buttons = Rect::from_min_size(Pos2::new(strip.right() - 24.0 - 34.0 - 8.0 - wide, mid - 17.0), Vec2::new(wide + 42.0, 34.0));
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)));
    place.spacing_mut().item_spacing.x = 8.0;
    update_button(engine, updates, &mut place, &shown, if trouble.is_some() { "Again" } else { word }, Vec2::new(wide, 34.0));
    let away = place.add(egui::Button::new("").fill(t.raised).min_size(Vec2::splat(34.0)));
    let (c, s) = (away.rect.center(), Stroke::new(1.8, t.text));
    place.painter().line_segment([c - Vec2::splat(4.5), c + Vec2::splat(4.5)], s);
    place.painter().line_segment([c + Vec2::new(-4.5, 4.5), c + Vec2::new(4.5, -4.5)], s);
    if away.on_hover_text("Not now. It stays under Setup \u{203A} Updates.").clicked() {
        updates.handle.ask(Ask::Pass);
    }
}

/// A dot on Setup, and on its page, while there is a newer version.
pub fn waits(updates: &State) -> bool {
    let shown = updates.handle.shown();
    shown.newer.is_some() && shown.how != How::Never
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

fn bold(words: impl Into<String>, size: f32) -> RichText {
    RichText::new(words).font(theme::bold(size))
}

fn link(ui: &mut egui::Ui, word: &str) -> bool {
    let t = theme::current();
    ui.add(egui::Label::new(bold(word, t.text_size - 0.5).color(t.accent)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// "• Cues: save what plays now, …"
fn line(ui: &mut egui::Ui, i: &Item) {
    let t = theme::current();
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
        ui.painter().circle_filled(r.center() - Vec2::new(2.0, 0.0), 2.5, t.accent);
        let mut job = egui::text::LayoutJob::default();
        let words = |font, color| egui::TextFormat { font_id: font, color, ..Default::default() };
        job.append(&i.what, 0.0, words(theme::bold(t.text_size), t.text));
        if !i.how.is_empty() {
            job.append(&format!(": {}", i.how), 0.0, words(egui::FontId::proportional(t.text_size), t.weak));
        }
        ui.vertical(|ui| ui.label(job));
    });
}

/// Setup › Updates.
pub fn page(engine: &mut Engine, updates: &mut State, ui: &mut egui::Ui) {
    let t = theme::current();
    let shown = updates.handle.shown();
    if updates.news.is_empty() {
        updates.news = updates::news();
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(bold("Updates", t.text_size + 6.0));
        ui.label(RichText::new(format!("You have {}", updates::VERSION)).color(t.weak)).on_hover_text(crate::version::version_and_build());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let looking = shown.doing == Doing::Looking;
            if ui.add_enabled(!looking && !engine.comp.director.show_mode, egui::Button::new(bold("Look now", t.text_size - 1.0)).min_size(Vec2::new(100.0, 32.0))).on_disabled_hover_text(if looking { "Looking" } else { updates::SHOW_MODE }).clicked() {
                updates.handle.ask(Ask::Look);
            }
            ui.add_space(8.0);
            let words = if looking { "Looking…".into() } else { looked(shown.looked) };
            ui.label(RichText::new(words).color(t.weak).size(t.text_size - 1.0));
        });
    });
    ui.add_space(8.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        card(ui, |ui| new_one(engine, updates, ui, &shown));
        ui.add_space(8.0);
        card(ui, |ui| choices(updates, ui, &shown));
        ui.add_space(8.0);
        card(ui, |ui| before(updates, ui, &shown));
    });
}

/// The new version and what it brings; or that this is the newest.
fn new_one(engine: &mut Engine, updates: &mut State, ui: &mut egui::Ui, shown: &Shown) {
    let t = theme::current();
    let can = updates::can();
    let Some(r) = shown.newer.clone() else {
        let known = shown.looked > 0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            if known {
                crate::util::tick(ui.painter(), r.center(), 13.0, t.ok);
            }
            ui.label(bold(if known { "You have the newest version" } else { "Kickline hasn't looked for a new version yet" }, t.text_size + 2.0));
        });
        if let Some(e) = &shown.trouble {
            ui.label(RichText::new(e.words("")).color(t.warn));
        }
        return;
    };
    let here = matches!(shown.doing, Doing::Here(_));
    let by_itself = shown.how == How::Itself && can == Can::ByItself;
    let says = match (&shown.doing, by_itself) {
        (Doing::Fetching(n), _) => format!("Fetching it: {} of {} MB", megabytes(*n), r.megabytes()),
        (Doing::Starting | Doing::Started(_), _) => "Putting it in. Kickline closes, and opens again.".into(),
        (Doing::Here(_), true) => "It goes in when you close Kickline. The next time you open it, it's the new one.".into(),
        (_, true) => "Kickline fetches it when no music plays, and puts it in when you close it.".into(),
        _ => update_words(can).1.into(),
    };
    ui.horizontal(|ui| {
        let (d, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
        ui.painter().circle_filled(d.center(), 4.5, t.accent);
        ui.label(bold(format!("Kickline {} is {}", r.version, if here { "here" } else { "ready" }), t.text_size + 2.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !matches!(shown.doing, Doing::Fetching(_) | Doing::Starting | Doing::Started(_)) {
                update_button(engine, updates, ui, shown, update_words(can).0, Vec2::new(114.0, 36.0));
            }
        });
    });
    if !shown.trouble.as_ref().is_some_and(Trouble::refused) {
        ui.label(RichText::new(says).color(t.weak));
    }
    if let (Doing::Fetching(n), Some(f)) = (&shown.doing, &r.file) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
        progress(ui, ui.painter(), rect, *n, f.1);
    }
    if let Some(e) = &shown.trouble {
        ui.label(RichText::new(e.words(&r.version)).color(t.warn));
        if e.refused() && link(ui, "Get it from its page \u{203A}") {
            crate::paths::open(updates::PAGE.as_ref());
        }
    }
    ui.separator();
    // (What a release says of itself; or this Kickline's own words, if it is a test build of that very version.)
    let news = r.news().or_else(|| updates.news.iter().find(|n| n.version == r.version).cloned());
    let Some(n) = news else {
        if link(ui, "What's new \u{203A}") {
            crate::paths::open(updates::PAGE.as_ref());
        }
        return;
    };
    let all = updates.all;
    for i in n.items.iter().take(if all { usize::MAX } else { 5 }) {
        line(ui, i);
    }
    ui.horizontal(|ui| {
        if n.items.len() > 5 && !all && link(ui, "All of it \u{203A}") {
            updates.all = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new("Your shows and settings stay as they are.").color(t.weak).size(t.text_size - 1.0)));
    });
}

/// What to do about new versions.
fn choices(updates: &mut State, ui: &mut egui::Ui, shown: &Shown) {
    let t = theme::current();
    let can = updates::can();
    ui.label(bold("New versions", t.text_size + 1.0));
    let all = [
        (How::Itself, "Automatically", "Fetched in the background, and put in when you close Kickline"),
        (How::Tell, "Notify", "It says so on Live, and you choose when"),
        (How::Never, "Manually", "Only when you press Look now"),
    ];
    let all = if can == Can::ByItself { &all[..] } else { &all[1..] };
    let now = if can != Can::ByItself && shown.how == How::Itself { How::Tell } else { shown.how };
    let picked = ui.allocate_ui(Vec2::new(146.0 * all.len() as f32, 34.0), |ui| crate::widgets::choice(ui, now, all, t.text_size - 1.0)).inner;
    if let Some(h) = picked {
        updates.handle.ask(Ask::How(h));
    }
    ui.label(RichText::new(match now {
        How::Itself => "Kickline looks when you open it and every hour. A new version is fetched in the background, checked, and put in when you close Kickline. Never while music plays, a set is recorded or Show mode is on.",
        How::Tell => "Kickline looks when you open it and every hour, while no music plays, and says so on Live. You choose when it goes in.",
        How::Never => "Kickline only looks when you press Look now.",
    }).color(t.weak));
    match can {
        Can::ByHand => { ui.label(RichText::new("Automatically comes to the Mac once Kickline is signed with Apple. Until then macOS would ask for the sound and the network again after each one.").color(t.weak)); }
        Can::Asking => { ui.label(RichText::new("There is no Automatically here: Kickline was put in for everyone on this computer, so Windows asks each time.").color(t.weak)); }
        _ => {}
    }
}

/// The versions up to this one; click one for what it brought.
fn before(updates: &mut State, ui: &mut egui::Ui, shown: &Shown) {
    let t = theme::current();
    ui.label(bold("What was new before", t.text_size + 1.0));
    let rows: Vec<(usize, News)> = updates.news.iter().cloned().enumerate().filter(|(_, n)| shown.newer.as_ref().is_none_or(|r| r.version != n.version)).collect();
    for (k, n) in rows {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.0), Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.hovered() {
            ui.painter().rect_filled(rect.expand2(Vec2::new(8.0, 0.0)), t.radius, t.raised);
        }
        let (p, y) = (ui.painter(), rect.center().y);
        p.text(Pos2::new(rect.left(), y), egui::Align2::LEFT_CENTER, &n.version, theme::bold(t.text_size), t.text);
        p.text(Pos2::new(rect.left() + 66.0, y), egui::Align2::LEFT_CENTER, &n.title, egui::FontId::proportional(t.text_size), t.text);
        let day = if n.day.is_empty() { "in this build" } else { n.day.as_str() };
        p.text(Pos2::new(rect.right(), y), egui::Align2::RIGHT_CENTER, day, egui::FontId::proportional(t.text_size - 1.0), t.weak);
        if r.clicked() {
            updates.open = Some((k, true, false));
        }
    }
}

/// What a version brought, over the page. Gives back the page to go to, and
/// whether the cues are to be shown there, once "Show me" is pressed.
pub fn whats_new(updates: &mut State, ctx: &egui::Context) -> Option<(To, bool)> {
    let (k, all, by_itself) = updates.open?;
    if updates.news.is_empty() {
        updates.news = updates::news();
    }
    let Some(n) = updates.news.get(k).cloned() else {
        updates.open = None;
        return None;
    };
    let t = theme::current();
    let window = ctx.content_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let shade = egui::Area::new(egui::Id::unique("whats_new_shade")).order(egui::Order::Middle).fixed_pos(window.min).show(ctx, |ui| {
        ui.painter().rect_filled(window, 0.0, Color32::from_black_alpha(190));
        ui.allocate_rect(window, Sense::click()).clicked()
    });
    close |= shade.inner;
    let mut go: Option<(To, bool)> = None;
    let mut more = false;
    egui::Area::new(egui::Id::unique("whats_new")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        egui::Frame::new().fill(t.panel).stroke(theme::edge()).corner_radius(12).inner_margin(egui::Margin::symmetric(26, 22)).show(ui, |ui| {
            ui.set_width(648.0);
            let title = if n.day.is_empty() && n.version != updates::VERSION { "New in this test build".into() } else { format!("What's new in {}", n.version) };
            ui.label(bold(title, t.text_size + 7.0));
            ui.label(RichText::new(if by_itself { "Your shows and settings are as they were." } else { n.title.as_str() }).color(t.weak));
            ui.add_space(8.0);
            let some = !all && n.items.iter().any(|i| i.picture.is_some());
            egui::ScrollArea::vertical().max_height((window.height() - 250.0).max(200.0)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 14.0;
                for i in n.items.iter().filter(|i| !some || i.picture.is_some()) {
                    if let Some(to) = row(&mut updates.pictures, ui, i) {
                        go = Some((to, i.picture.as_deref() == Some("cues")));
                    }
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                more = some && link(ui, "All of it \u{203A}");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = egui::Button::new(bold("Got it", t.text_size - 0.5).color(t.on_accent)).fill(t.accent).min_size(Vec2::new(120.0, 36.0));
                    close |= ui.add(b).clicked();
                });
            });
        });
    });
    if more {
        updates.open = Some((k, true, by_itself));
    }
    if close || go.is_some() {
        updates.open = None;
    }
    go
}

/// One thing that is new. The page to go to: "Show me" was pressed.
fn row(pictures: &mut BTreeMap<String, egui::TextureHandle>, ui: &mut egui::Ui, i: &Item) -> Option<To> {
    const PICTURE: Vec2 = Vec2::new(150.0, 84.0);
    let t = theme::current();
    let mut to = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (button, wide) = (104.0, ui.available_width());
        let mut left = 0.0;
        if let Some((name, bytes)) = i.picture.as_deref().and_then(|n| Some((n, picture(n)?))) {
            let (rect, _) = ui.allocate_exact_size(PICTURE, Sense::hover());
            let tex = pictures.entry(name.into()).or_insert_with(|| {
                let im = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_default();
                let size = [im.width() as usize, im.height() as usize];
                ui.ctx().load_texture(format!("new_{name}"), egui::ColorImage::from_rgba_unmultiplied(size, im.as_raw()), egui::TextureOptions::LINEAR)
            });
            egui::Image::new((tex.id(), PICTURE)).corner_radius(7).paint_at(ui, rect);
            ui.painter().rect_stroke(rect, 7.0, theme::edge(), egui::StrokeKind::Inside);
            left = PICTURE.x + 18.0;
            ui.add_space(18.0);
        }
        let words = wide - left - button - 24.0;
        let r = ui.allocate_ui_with_layout(Vec2::new(words, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(words);
            ui.spacing_mut().item_spacing.y = 3.0;
            if left > 0.0 {
                ui.add_space(8.0);
            }
            ui.label(bold(i.what.as_str(), t.text_size + 1.0));
            if !i.how.is_empty() {
                let mut how = i.how.clone();
                if let Some(c) = how.get(..1).map(str::to_uppercase) {
                    how.replace_range(..1, &c);
                }
                ui.label(RichText::new(how).color(t.weak));
            }
        }).response.rect;
        if let Some(page) = i.page.as_deref().and_then(page_of) {
            let mid = if left > 0.0 { r.top() + PICTURE.y / 2.0 } else { r.center().y };
            let place = Rect::from_min_size(Pos2::new(r.left() + words + 24.0, mid - 17.0), Vec2::new(button, 34.0));
            if ui.put(place, egui::Button::new(bold("Show me", t.text_size - 1.0))).clicked() {
                to = Some(page);
            }
        }
    });
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    /// He closes Kickline and opens it again in the middle of a night: it has
    /// to open, not be busy putting a new version in.
    #[test]
    fn a_new_version_goes_in_by_itself_only_when_the_set_is_over() {
        let hour = Duration::from_secs(3600);
        assert!(goes_in(How::Itself, true, Can::ByItself, hour, false));
        assert!(goes_in(How::Itself, true, Can::ByItself, Duration::MAX, false), "no music at all today");
        assert!(!goes_in(How::Itself, true, Can::ByItself, Duration::from_secs(300), false), "five minutes after the last track");
        assert!(!goes_in(How::Itself, true, Can::ByItself, hour, true), "the computer is being switched off");
        assert!(!goes_in(How::Itself, false, Can::ByItself, hour, false));
        assert!(!goes_in(How::Tell, true, Can::ByItself, hour, false));
        for can in [Can::Asking, Can::ByHand, Can::Page] {
            assert!(!goes_in(How::Itself, true, can, hour, false), "{can:?}");
        }
    }

    /// "Update now" fetches it first, which can take minutes. If he starts
    /// playing meanwhile, Kickline mustn't close under him when it is there.
    #[test]
    fn it_never_closes_once_a_set_has_begun() {
        let here = Doing::Here("Kickline-0.15.5-Setup.exe".into());
        assert_eq!(next(&Doing::Fetching(5), false, false), Next::Wait);
        assert_eq!(next(&here, false, false), Next::Start, "its installer first");
        assert_eq!(next(&Doing::Starting, false, false), Next::Wait);
        assert_eq!(next(&Doing::Started(5), false, false), Next::Close, "and only once that runs, Kickline goes");
        for doing in [Doing::Fetching(5), here, Doing::Starting, Doing::Started(5)] {
            assert_eq!(next(&doing, false, true), Next::GiveUp, "{doing:?}: he has to press it again when the set is over");
        }
        assert_eq!(next(&Doing::Nothing, true, false), Next::GiveUp, "it couldn't be fetched, or Windows won't start it");
        assert_eq!(next(&Doing::Nothing, false, false), Next::Wait, "asked for a moment ago");
    }

    /// "Show me" has to go somewhere, and a picture has to be there.
    #[test]
    fn every_page_and_picture_of_the_news_is_there() {
        for i in updates::news().iter().flat_map(|n| &n.items) {
            assert!(i.page.as_deref().is_none_or(|p| page_of(p).is_some()), "{i:?}");
            assert!(i.picture.as_deref().is_none_or(|p| picture(p).is_some_and(|b| image::load_from_memory(b).is_ok())), "{i:?}");
        }
        assert_eq!(updates::news().iter().find(|n| n.version == "0.15.5").unwrap().items.iter().filter(|i| i.picture.is_some()).count(), 4);
    }

    /// Beside the setup guide it opens that, and not the page it is about.
    #[test]
    fn show_me_goes_where_the_news_is() {
        use crate::table::{Kickline, Table};
        let nth = updates::news().iter().position(|n| n.version == "0.15.6").unwrap();
        for (what, sees) in [("The setup guide", "Let's get your lights going"), ("A Ready button on Live", "Hold to build"), ("Setup in the same cards", "Light controllers")] {
            let mut k = Kickline::with_the_face();
            k.app.updates.open = Some((nth, true, false));
            let y = k.place(what).center().y;
            let at = k.words().into_iter().filter(|w| w.0 == "Show me").map(|w| w.1.center()).min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()));
            k.click_at(at.unwrap());
            assert!(k.sees(sees) && !k.sees("Got it"), "{what}");
        }
    }

    #[test]
    fn it_says_when_it_looked() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        for (ago, words) in [(5, "Looked just now"), (130, "Looked 2 minutes ago"), (3 * 3600 + 5, "Looked 3 hours ago"), (3 * 86_400, "Looked 3 days ago")] {
            assert_eq!(looked(now - ago), words);
        }
        assert_eq!((looked(0), looked(now + 500)), ("Not looked yet".into(), "Looked just now".into()));
    }
}
