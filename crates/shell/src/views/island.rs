//! The pill's panel as pages side by side: one thing at a time, wide and low.
use super::bar::{charge_ring, degrees, greeting, music_color, sky_glyph, volume_glyph};
use super::bot;
use super::home::{ago, player_target, transport_keys};
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Painter};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::date::{countdown, minutes};
use smooth_core::i18n::{capital, long_date, month_year, percent, tr, weekday, weekday_short};
use smooth_core::{month, rect, Rect};
use smooth_platform::media::Cmd;
use std::rc::Rc;

/// The same on every page, so that the arrows stay under the pointer.
pub const SIZE: (f32, f32) = (740.0, 270.0);
const SIDE: f32 = 50.0;
const HEAD: f32 = 32.0;
const FOOT: f32 = 32.0;
/// The columns of the first page.
const COLUMNS: usize = 3;
/// How far the wave of a song swings, and how long one swing is.
const SWING: (f32, f32) = (8.0, 13.0);

/// The pages there is something to put on.
pub fn leaves(st: &State) -> Vec<Leaf> {
    let h = &st.cfg.home;
    [
        (true, Leaf::Home),
        (h.media && st.track.is_some(), Leaf::Music),
        (st.weather.is_some(), Leaf::Weather),
        (h.calendar, Leaf::Calendar),
        (h.todo, Leaf::Todo),
        (h.timer, Leaf::Focus),
        (h.stash, Leaf::Stash),
        (h.notifications, Leaf::Notes),
        (st.cfg.ai.ask, Leaf::Claude),
        (!st.cfg.bar.drawer(), Leaf::Controls),
    ]
    .into_iter()
    .filter(|l| l.0)
    .map(|l| l.1)
    .collect()
}
/// The page on show; the chosen one may be gone.
pub fn leaf(st: &State) -> Leaf {
    Some(st.leaf).filter(|l| leaves(st).contains(l)).unwrap_or_default()
}
/// The page so many further on, going round.
pub fn beside(st: &State, by: i32) -> Leaf {
    let all = leaves(st);
    let at = all.iter().position(|l| *l == leaf(st)).unwrap_or(0) as i32;
    all[(at + by).rem_euclid(all.len() as i32) as usize]
}
/// The page to open with: what the pill was just showing.
pub fn first(st: &State) -> Leaf {
    match st.pill() {
        _ if st.cfg.ai.ask && (st.ask.busy || st.ask.unread) => Leaf::Claude,
        Pill::Media => Leaf::Music,
        Pill::Timer => Leaf::Focus,
        Pill::Next(..) => Leaf::Calendar,
        _ => Leaf::Home,
    }
}
fn name(l: Leaf) -> &'static str {
    match l {
        Leaf::Home => tr("Home"),
        Leaf::Music => tr("Music"),
        Leaf::Weather => tr("Weather"),
        Leaf::Calendar => tr("Calendar"),
        Leaf::Todo => tr("To do"),
        Leaf::Focus => tr("Focus"),
        Leaf::Stash => tr("Stash"),
        Leaf::Notes => tr("Notifications"),
        Leaf::Claude => "Claude",
        Leaf::Controls => tr("Quick settings"),
    }
}
/// The list a page scrolls.
pub fn list(st: &State) -> Option<Tab> {
    match leaf(st) {
        Leaf::Todo => Some(Tab::Todo),
        Leaf::Notes => Some(Tab::Notes),
        _ => None,
    }
}

pub fn draw(ui: &mut Ui) {
    let on = leaf(ui.st);
    let whole = ui.p.area();
    if on == Leaf::Music {
        let tint = music_color(ui.st, &ui.c);
        ui.p.fill_gradient(whole, 28.0, &[(0.0, tint.alpha(0.0)), (0.35, tint.alpha(0.03)), (1.0, tint.alpha(0.30))], false);
    }
    let mut a = whole.inset(SIDE, 0.0);
    a.cut_top(12.0);
    let top = a.cut_top(HEAD);
    head(ui, rect(24.0, top.y, whole.w - 40.0, top.h), on);
    a.cut_top(10.0);
    let foot = a.cut_bottom(FOOT);
    match on {
        Leaf::Home => overview(ui, a),
        Leaf::Music => music(ui, a),
        Leaf::Weather => weather(ui, a),
        Leaf::Calendar => calendar(ui, a),
        Leaf::Todo => todo(ui, a),
        Leaf::Focus => focus(ui, a),
        Leaf::Stash => stash(ui, a),
        Leaf::Notes => notes(ui, a),
        Leaf::Claude => claude(ui, a),
        Leaf::Controls => controls(ui, a),
    }
    turns(ui, a, foot, on);
}

/// The way to the pages beside this one.
fn turns(ui: &mut Ui, a: Rect, foot: Rect, on: Leaf) {
    let c = ui.c;
    let all = leaves(ui.st);
    let w = ui.p.area().w;
    for (x, by, glyph, label) in [(10.0, -1, g::LEFT, tr("Previous")), (w - 38.0, 1, g::RIGHT, tr("Next"))] {
        let b = rect(x, a.cy() - 14.0, 28.0, 28.0);
        ui.p.fill(b, 14.0, c.card);
        ui.p.icon(glyph, b, 11.0, c.dim);
        let to = beside(ui.st, by);
        ui.spot(b, &format!("{label}: {}", name(to)), 14.0, Act::Leaf(to));
    }
    const DOT: f32 = 7.0;
    const LONG: f32 = 28.0;
    const STEP: f32 = 15.0;
    let mut x = foot.cx() - ((all.len() - 1) as f32 * STEP + LONG) / 2.0;
    for l in all {
        let w = if l == on { LONG } else { DOT };
        ui.p.fill(rect(x, foot.cy() - DOT / 2.0, w, DOT), DOT / 2.0, if l == on { c.text } else { c.track });
        let s = ui.spot(rect(x - 4.0, foot.y + 4.0, w + 8.0, foot.h - 8.0), name(l), 8.0, Act::Leaf(l));
        (s.role, s.glow, s.tip) = (Role::Radio(l == on), None, Some(name(l).into()));
        x += w + STEP - DOT;
    }
}

fn head(ui: &mut Ui, mut r: Rect, on: Leaf) {
    let (st, c) = (ui.st, ui.c);
    ui.icon_button(r.cut_right(30.0).center(30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    if st.cfg.bar.folds() {
        let (glyph, label) = if st.cfg.bar.folded() { (g::DOWN, tr("Show the pill")) } else { (g::UP, tr("Hide the pill for now")) };
        ui.icon_button(r.cut_right(30.0).center(30.0, 30.0), glyph, label, Act::Set(Rc::new(|c| c.bar.pill_folded ^= true)));
    }
    if let Some(v) = st.update.newer() {
        let b = r.cut_right(34.0).center(28.0, 28.0);
        ui.p.fill(b, 14.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 13.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &v.version.to_string()), 14.0, Act::Open(What::Update));
    }
    if on == Leaf::Claude {
        if !st.ask.said.is_empty() {
            ui.icon_button(r.cut_right(30.0).center(30.0, 30.0), g::ADD, tr("New conversation"), Act::AskNew).tip = Some(tr("New conversation").into());
        }
    } else if st.cfg.ai.ask {
        let q = r.cut_right(38.0).center(30.0, 30.0 * bot::SIZE.1 / bot::SIZE.0);
        ui.p.zoomed(q, q.w / bot::SIZE.0, |p| {
            bot::body(p, &c, Mood::Curious);
            (0..2).for_each(|i| bot::eye(p, &c, Mood::Curious, i));
        });
        ui.spot(q.inset(-2.0, -2.0), tr("Ask Claude…"), 12.0, Act::Leaf(Leaf::Claude)).tip = Some("Claude".into());
    }
    r.cut_right(8.0);
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 18.0, 700) + 4.0;
    ui.right(&time, r.cut_right(w), 18.0, 700, c.text);
    r.cut_right(14.0);
    let date = capital(&long_date(st.today()));
    let w = ui.p.measure(&date, 13.5, 400) + 4.0;
    ui.right(&date, r.cut_right(w), 13.5, 400, c.dim);
    if let Some(b) = &st.battery {
        r.cut_right(8.0);
        let q = r.cut_right(24.0);
        charge_ring(ui, b, q, 9.5);
    }
    r.cut_right(12.0);
    let title = if on == Leaf::Home && st.greets() { greeting(st) } else { name(on).into() };
    ui.text(&title, r, 16.0, 600, c.text);
}

// The first page: a little of everything.

#[derive(Clone, Copy, Debug, PartialEq)]
enum Block {
    Music,
    Day,
    Weather,
    Todo,
    Focus,
    Notes,
}
/// The first that have something to say.
fn blocks(st: &State) -> Vec<Block> {
    let h = &st.cfg.home;
    [(h.media && st.track.is_some(), Block::Music), (h.calendar, Block::Day), (st.weather.is_some(), Block::Weather), (h.todo, Block::Todo), (h.timer, Block::Focus), (h.notifications, Block::Notes)]
        .into_iter()
        .filter(|b| b.0)
        .map(|b| b.1)
        .take(COLUMNS)
        .collect()
}

fn overview(ui: &mut Ui, mut a: Rect) {
    const GAP: f32 = 18.0;
    let all = blocks(ui.st);
    let weight = |b: Block| if b == Block::Music { 1.45 } else { 1.0 };
    let one = (a.w - GAP * 2.0 * all.len().saturating_sub(1) as f32) / all.iter().map(|b| weight(*b)).sum::<f32>().max(1.0);
    for (i, b) in all.into_iter().enumerate() {
        if i > 0 {
            let line = a.cut_left(GAP * 2.0);
            ui.p.fill(rect(line.cx() - 0.5, line.y + 6.0, 1.0, line.h - 12.0), 0.5, ui.c.track);
        }
        let r = a.cut_left(one * weight(b));
        match b {
            Block::Music => small_music(ui, r),
            Block::Day => small_day(ui, r),
            Block::Weather => small_weather(ui, r),
            Block::Todo => small_todo(ui, r),
            Block::Focus => small_focus(ui, r),
            Block::Notes => small_notes(ui, r),
        }
    }
}
/// The name of a block; it leads to its page.
fn caption(ui: &mut Ui, r: &mut Rect, text: &str, to: Leaf) {
    let line = r.cut_top(22.0);
    ui.text(text, line, 12.5, 600, ui.c.dim);
    let w = (ui.p.measure(text, 12.5, 600) + 12.0).min(line.w + 6.0);
    ui.spot(rect(line.x - 6.0, line.y, w, line.h), name(to), 8.0, Act::Leaf(to));
}

pub(super) fn cover(ui: &mut Ui, r: Rect, radius: f32) {
    match &ui.st.cover {
        Some(k) => ui.p.image(&k.1, r, radius, 1.0),
        None => {
            ui.p.fill(r, radius, ui.c.track);
            ui.p.icon(g::HEADPHONES, r, r.h * 0.34, ui.c.dim);
        }
    }
}

fn small_music(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st, &c);
    let mut a = r.center(r.w, 146.0);
    let mut top = a.cut_top(92.0);
    let pic = top.cut_left(92.0);
    cover(ui, pic, 18.0);
    ui.spot(pic, tr("Music"), 18.0, Act::Leaf(Leaf::Music));
    top.cut_left(14.0);
    // One line or two, with the artist right below.
    let tall = ui.p.height(&t.title, 14.5, 600, top.w).min(40.0);
    let mut words = top.center(top.w, tall + 22.0);
    ui.p.text(&t.title, words.cut_top(tall), smooth_compose::TextStyle { size: 14.5, weight: 600, align: Align::Left, color: c.text, wrap: true });
    words.cut_top(2.0);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, words, 12.5, 400, c.dim);
    a.cut_top(12.0);
    if t.duration > 0.0 {
        let b = a.cut_top(4.0);
        ui.p.fill(b, 2.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * (t.now() / t.duration) as f32).clamp(4.0, b.w), 4.0), 2.0, tint);
    }
    let keys = a.cut_bottom(32.0);
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
}

fn small_day(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    let today = st.today();
    caption(ui, &mut a, &month_year(today), Leaf::Calendar);
    for (i, q) in a.cut_top(50.0).columns(5, 2.0).into_iter().enumerate() {
        let d = today.add(i as i64 - 2);
        let on = d == today;
        if on {
            ui.p.fill(q.center(34.0, 48.0), 13.0, c.accent);
        }
        let ink = if on { c.on_accent } else { c.faint };
        ui.center(weekday_short(d.weekday()).trim_end_matches('.'), rect(q.x, q.y + 5.0, q.w, 14.0), 10.0, 600, ink);
        ui.center(&d.d.to_string(), rect(q.x, q.y + 19.0, q.w, 24.0), 16.0, 600, if on { c.on_accent } else { c.dim });
        let s = ui.spot(q.center(34.0, 48.0), &long_date(d), 13.0, Act::Day(d));
        s.role = Role::Radio(on);
    }
    a.cut_top(10.0);
    let list = st.agenda(today);
    let next: Vec<_> = list.iter().filter(|e| e.1.max(e.0) >= st.now).take(3).collect();
    if next.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(26.0), 13.0, 400, c.dim);
    }
    for e in next {
        event(ui, a.cut_top(27.0), e, 13.0);
    }
}
/// A line of the day: a mark, when, what.
fn event(ui: &mut Ui, mut r: Rect, e: &(i64, i64, String, String, Option<usize>), size: f32) {
    let (st, c) = (ui.st, ui.c);
    let (start, end, title, ..) = e;
    let all_day = end - start >= 86400 || minutes(*start) == 0 && (e.4.is_some() || end > start && minutes(*end) == 0);
    let past = !all_day && *end.max(start) < st.now;
    ui.p.fill(r.cut_left(3.0).inset(0.0, 5.0), 1.5, if past { c.faint } else { c.accent });
    r.cut_left(9.0);
    let when = if all_day { tr("All day").to_string() } else { st.clock(minutes(*start)) };
    let w = ui.p.measure(&when, size, 600) + 10.0;
    ui.text(&when, r.cut_left(w), size, 600, if past { c.faint } else { c.accent });
    ui.text(title, r, size, 400, if past { c.dim } else { c.text });
}

fn small_weather(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let mut a = r;
    let town = st.cfg.weather.town.as_ref().map_or(tr("Weather"), |t| t.name.as_str());
    caption(ui, &mut a, town, Leaf::Weather);
    a.cut_top(8.0);
    let mut big = a.cut_top(62.0);
    ui.p.text(sky_glyph(w.sky, w.day), big.cut_left(62.0), Ui::style(42.0, 400, c.text, Align::Left));
    ui.text(&degrees(st, w.temp), big, 38.0, 600, c.text);
    a.cut_top(6.0);
    ui.text(super::widgets::sky_name(w.sky), a.cut_top(22.0), 14.0, 600, c.text);
    if let Some((low, high)) = today(w) {
        ui.text(&format!("{} – {}", degrees(st, low), degrees(st, high)), a.cut_top(20.0), 12.5, 400, c.dim);
    }
}

fn small_todo(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    caption(ui, &mut a, tr("To do"), Leaf::Todo);
    let open: Vec<_> = st.todos.iter().enumerate().filter(|t| !t.1.done).take(4).collect();
    if open.is_empty() {
        ui.text(tr("All done"), a.cut_top(30.0), 13.0, 400, c.dim);
    }
    for (i, t) in open {
        let mut r = a.cut_top(32.0);
        ui.spot(rect(r.x - 6.0, r.y + 1.0, r.w + 6.0, r.h - 2.0), &t.text, 10.0, Act::TodoDone(i)).role = Role::Toggle(false);
        ui.p.stroke(r.cut_left(18.0).center(16.0, 16.0), 8.0, 1.6, c.faint);
        r.cut_left(8.0);
        ui.text(&t.text, r, 13.0, 400, c.text);
    }
}

fn small_focus(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    caption(ui, &mut a, tr("Focus"), Leaf::Focus);
    let (left, share) = left(st);
    let q = a.cut_top(98.0);
    ui.p.ring(q.cx(), q.cy(), 40.0, 7.0, share, c.accent, c.track);
    ui.center(&countdown(left), q, 17.0, 600, c.text);
    a.cut_top(8.0);
    let b = a.cut_top(32.0);
    match &st.timer {
        Some(_) => ui.button(b, Some(g::CLOSE), tr("End"), Kind::Normal, Act::TimerStop),
        None => ui.button(b, Some(g::FOCUS), tr("Focus"), Kind::Primary, Act::Focus),
    };
}

fn small_notes(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    caption(ui, &mut a, tr("Notifications"), Leaf::Notes);
    if st.notes.is_empty() {
        ui.text(tr("No notifications"), a.cut_top(30.0), 13.0, 400, c.dim);
    }
    for n in st.notes.iter().take(3) {
        let mut r = a.cut_top(44.0);
        ui.spot(rect(r.x - 6.0, r.y + 1.0, r.w + 6.0, r.h - 2.0), &format!("{}: {}", n.app, n.title), 10.0, Act::NoteOpen(n.id));
        ui.sender(n, r.cut_left(28.0).center(28.0, 28.0));
        r.cut_left(8.0);
        ui.text(&n.title, rect(r.x, r.y + 4.0, r.w, 18.0), 13.0, 600, c.text);
        ui.text(&n.body.replace('\n', " "), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
    }
}

// Music.

/// A record with the cover in the middle. The compositor turns it.
pub fn record(p: &Painter, st: &State, c: &Palette, r: Rect) {
    let (x, y, q) = (r.cx(), r.cy(), r.w.min(r.h) / 2.0);
    p.circle(x, y, q, rgb(0x17181c));
    p.arc(x, y, q - 0.75, 1.5, 0.0, 1.0, Color::WHITE.alpha(0.16));
    let label = q * 0.46;
    let mut k = q - 6.0;
    while k > label + 4.0 {
        p.arc(x, y, k, 0.8, 0.0, 1.0, Color::WHITE.alpha(0.07));
        k -= 5.0;
    }
    // Light on the grooves, on both sides.
    for (i, from) in [(0, 0.04), (1, 0.05), (2, 0.06), (0, 0.54), (1, 0.55), (2, 0.56)] {
        p.arc(x, y, q - 12.0 - i as f32 * 9.0, 1.6, from, from + 0.11 - i as f32 * 0.012, Color::WHITE.alpha(0.34));
    }
    let l = rect(x - label, y - label, label * 2.0, label * 2.0);
    match &st.cover {
        Some(k) => p.image(&k.1, l, label, 1.0),
        None => p.circle(x, y, label, music_color(st, c)),
    }
    p.circle(x, y, q * 0.045, rgb(0x17181c));
}

/// How far along a song is, as a wave up to there and a line after it.
fn wave(p: &mut Painter, r: Rect, v: f32, col: Color, track: Color) {
    let at = r.x + r.w * v.clamp(0.0, 1.0);
    p.fill(rect(at, r.cy() - 2.0, r.right() - at, 4.0), 2.0, track);
    let n = (r.w / SWING.1).ceil() as usize;
    let ups: Vec<f32> = (0..=n).map(|i| (i % 2) as f32).collect();
    p.clip(rect(r.x - 3.0, r.y, at - r.x + 3.0, r.h));
    p.chart(rect(r.x, r.cy() - SWING.0 / 2.0, n as f32 * SWING.1, SWING.0), &ups, 3.6, col, false);
    p.unclip();
    p.circle(at, r.cy(), 7.0, col);
}

fn music(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st, &c);
    let disc = a.cut_left(a.h).center(a.h, a.h);
    let open = player_target(st, &t.app);
    ui.out.disc = Some((disc, t.playing));
    if let Some(act) = open {
        let s = ui.spot(disc, tr("Open"), 0.0, act);
        (s.glow, s.detail) = (None, t.title.clone());
    }
    a.cut_left(28.0);
    let artist = if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist };
    ui.text(&t.title, a.cut_top(30.0), 22.0, 700, c.text);
    ui.text(artist, a.cut_top(20.0), 14.0, 400, c.dim);
    let mut keys = a.cut_bottom(40.0);
    a.cut_bottom(4.0);
    let mut line = a.cut_bottom(26.0);
    // Between them there is room for the words.
    if let Some(song) = st.words() {
        let now = t.now();
        let n = song.lines.partition_point(|l| l.0 <= now);
        let words = |i: usize| song.lines.get(i).map_or("", |l| l.1.as_str());
        let mut w = a.center(a.w, 42.0);
        ui.text(if n > 0 { words(n - 1) } else { "" }, w.cut_top(24.0), 15.5, 600, tint.mix(c.text, 0.55));
        ui.text(words(n), w, 12.5, 400, c.faint);
    }
    if t.duration > 0.0 {
        let now = t.now().min(t.duration);
        ui.text(&countdown(now as i64), line.cut_left(46.0), 13.0, 600, c.text);
        ui.right(&format!("-{}", countdown((t.duration - now) as i64)), line.cut_right(50.0), 13.0, 600, c.dim);
        let line = line.inset(6.0, 0.0);
        let v = (now / t.duration) as f32;
        wave(ui.p, line, v, tint.mix(c.text, 0.35), c.track);
        if t.can_seek {
            let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            (s.role, s.glow, s.value) = (Role::Slider, None, v);
        }
    }
    let side = |ui: &mut Ui, r: Rect, glyph, label: &str, act| ui.icon_button(r.center(34.0, 34.0), glyph, label, act).tip = Some(label.into());
    side(ui, keys.cut_right(36.0), volume_glyph(st), if st.sound.muted { tr("Unmute") } else { tr("Mute") }, Act::Mute);
    let l = keys.cut_left(36.0);
    if t.sources > 1 {
        side(ui, l, g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
}

// Weather.

const COLD: Color = rgb(0x5bb8f0);
const WARM: Color = rgb(0xffc53d);

/// Low and high of today. It may be warmer or colder by now than was foretold.
fn today(w: &smooth_core::feeds::Weather) -> Option<(f32, f32)> {
    w.days.first().map(|d| (d.1.min(w.temp), d.2.max(w.temp)))
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let mut g = a.cut_left(186.0);
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    ui.center(&format!("{town} · {} {}", tr("Feels like"), degrees(st, w.feels)), g.cut_bottom(20.0), 12.0, 400, c.dim);
    if let Some((low, high)) = today(w) {
        // Three quarters of a circle, from the coldest to the warmest of today.
        let (x, y, q) = (g.cx(), g.y + 84.0, 74.0);
        const PARTS: usize = 40;
        let angle = |v: f32| -0.36 + 0.72 * v;
        for i in 0..PARTS {
            let v = i as f32 / PARTS as f32;
            ui.p.arc(x, y, q, 8.0, angle(v), angle(v + 1.0 / PARTS as f32), COLD.mix(WARM, v));
        }
        let v = ((w.temp - low) / (high - low).max(0.1)).clamp(0.0, 1.0);
        let (s, k) = (angle(v) * std::f32::consts::TAU).sin_cos();
        ui.p.circle(x + q * s, y - q * k, 9.0, c.tint.1);
        ui.p.circle(x + q * s, y - q * k, 6.5, Color::WHITE);
        ui.p.text(sky_glyph(w.sky, w.day), rect(x - 30.0, y - 56.0, 60.0, 34.0), Ui::style(24.0, 400, c.text, Align::Center));
        ui.center(&degrees(st, w.temp), rect(x - 60.0, y - 24.0, 124.0, 46.0), 36.0, 700, c.text);
        ui.center(super::widgets::sky_name(w.sky), rect(x - 56.0, y + 20.0, 112.0, 20.0), 12.5, 600, c.text);
        for (t, at) in [(low, x - 57.0), (high, x + 57.0)] {
            ui.center(&degrees(st, t), rect(at - 20.0, y + 56.0, 40.0, 18.0), 12.0, 400, c.dim);
        }
    }
    let line = a.cut_left(37.0);
    ui.p.fill(rect(line.cx() - 0.5, line.y + 4.0, 1.0, line.h - 8.0), 0.5, c.track);
    for (r, (h, t, s, rain)) in a.cut_top(66.0).columns(7, 0.0).into_iter().zip(&w.hours) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 14.0), 10.5, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 15.0, r.w, 24.0), Ui::style(16.0, 400, c.text, Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 39.0, r.w, 16.0), 12.5, 600, c.text);
        if *rain >= 10.0 {
            ui.center(&percent(rain.round()), rect(r.x, r.y + 53.0, r.w, 13.0), 9.5, 400, COLD);
        }
    }
    a.cut_top(8.0);
    let days = w.days.iter().take(4).enumerate().map(|(n, d)| {
        let (l, h) = today(w).filter(|_| n == 0).unwrap_or((d.1, d.2));
        (n, d.0, l, h, d.3)
    });
    let (lo, hi) = days.clone().fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.2), m.1.max(d.3)));
    let k = (hi - lo).max(1.0);
    let tall = a.h / 4.0;
    for (n, d, l, h, s) in days {
        let mut r = a.cut_top(tall);
        let day = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&day, r.cut_left(98.0), 13.0, 600, c.text);
        ui.p.text(sky_glyph(s, true), r.cut_left(30.0), Ui::style(14.0, 400, c.text, Align::Center));
        ui.right(&degrees(st, l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 12.0, r.cy() - 3.0, r.w - 18.0, 6.0);
        let (from, to) = ((l - lo) / k, (h - lo) / k);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * from, b.y, (b.w * (to - from)).max(6.0), 6.0), 3.0, &[(0.0, COLD.mix(WARM, from)), (1.0, COLD.mix(WARM, to))], true);
        if n == 0 {
            let x = b.x + b.w * ((w.temp - lo) / k).clamp(0.0, 1.0);
            ui.p.circle(x, b.cy(), 6.5, c.tint.1);
            ui.p.circle(x, b.cy(), 4.5, Color::WHITE);
        }
    }
}

// The day.

fn calendar(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    let mut m = a.cut_left(272.0);
    let mut top = m.cut_top(24.0);
    ui.icon_button(top.cut_right(26.0).center(24.0, 24.0), g::RIGHT, tr("Later"), Act::Day(st.day.add_months(1)));
    ui.icon_button(top.cut_right(26.0).center(24.0, 24.0), g::LEFT, tr("Earlier"), Act::Day(st.day.add_months(-1)));
    top.cut_left(10.0);
    ui.text(&month_year(st.day), top, 14.0, 600, c.accent);
    let first = month::first(st.day, monday);
    for (i, r) in m.cut_top(18.0).columns(7, 0.0).into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 10.5, 400, c.faint);
    }
    let tall = m.h / month::WEEKS as f32;
    for week in 0..month::WEEKS {
        for (i, r) in m.cut_top(tall).columns(7, 0.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let q = r.center(30.0, tall - 1.0);
            let on = d == st.day;
            if on {
                ui.p.fill(q, q.h / 2.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, q.h / 2.0, 1.4, c.accent);
            }
            let ink = if on {
                c.on_accent
            } else if d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            ui.center(&d.d.to_string(), q, 12.0, 600, ink);
            if !on && !st.agenda(d).is_empty() {
                ui.p.circle(q.right() - 4.0, q.y + 5.0, 1.8, c.accent);
            }
            ui.spot(q, &long_date(d), q.h / 2.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    let line = a.cut_left(41.0);
    ui.p.fill(rect(line.cx() - 0.5, line.y + 4.0, 1.0, line.h - 8.0), 0.5, c.track);
    let mut top = a.cut_top(26.0);
    if st.day != today {
        let w = ui.p.measure(tr("Today"), 13.0, 600) + 26.0;
        ui.button(top.cut_right(w), None, tr("Today"), Kind::Normal, Act::Day(today));
        top.cut_right(8.0);
    }
    let day = if st.day == today { tr("Today").to_string() } else { capital(&long_date(st.day)) };
    ui.text(&day, top, 15.0, 600, c.text);
    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_bottom(36.0), Field::Agenda, hint, Some(g::ADD), 13.0);
    a.cut_top(6.0);
    let list = st.agenda(st.day);
    if list.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(28.0), 13.0, 400, c.dim);
    }
    const ROWS: usize = 3;
    for (i, e) in list.iter().take(ROWS).enumerate() {
        let mut r = a.cut_top(31.0);
        if let Some(k) = e.4 {
            ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(k));
        }
        if i + 1 == ROWS && list.len() > ROWS {
            ui.right(&format!("+{}", list.len() - ROWS), r.cut_right(30.0), 12.0, 600, c.dim);
        }
        event(ui, r, e, 14.0);
    }
}

// Lists.

fn todo(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let q = a.cut_left(150.0);
    let (done, all) = (st.todos.iter().filter(|t| t.done).count(), st.todos.len());
    ui.p.ring(q.cx(), q.cy(), 62.0, 12.0, done as f32 / all.max(1) as f32, c.accent, c.track);
    ui.center(&format!("{done}/{all}"), rect(q.x, q.cy() - 20.0, q.w, 40.0), 28.0, 700, c.text);
    a.cut_left(26.0);
    ui.field(a.cut_bottom(36.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
    a.cut_bottom(8.0);
    if all == 0 {
        ui.empty(a, g::TODO, tr("All done"), tr("Write down what you must not forget"));
    } else {
        ui.out.body = Some((a, super::home::list_height(st, Tab::Todo)));
    }
}

fn notes(ui: &mut Ui, a: Rect) {
    let st = ui.st;
    if !st.notes.is_empty() {
        ui.out.body = Some((a, super::home::list_height(st, Tab::Notes)));
    } else if st.notes_denied {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
        ui.button(rect(a.cx() - 80.0, a.bottom() - 36.0, 160.0, 32.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
    } else {
        ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet"));
    }
}

fn stash(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.stash.items.is_empty() {
        return ui.empty(a, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you"));
    }
    let foot = a.cut_bottom(32.0);
    a.cut_bottom(8.0);
    let tall = (a.h - 8.0) / 2.0;
    let mut items = st.stash.items.iter();
    for _ in 0..2 {
        for r in a.cut_top(tall).columns(4, 8.0) {
            let Some(i) = items.next() else { break };
            let title = super::clips::title(i);
            ui.p.fill(r, 16.0, c.card);
            let s = ui.spot(r, &format!("{}: {title}", tr("Copy")), 16.0, Act::StashCopy(i.id));
            (s.alt, s.take) = (Act::Open(What::Menu(Menu::Stash(i.id))), Some(i.id));
            if i.face().is_some() {
                super::clips::tile(ui, i, r, 16.0);
                continue;
            }
            let mut q = r.inset(10.0, 8.0);
            super::clips::tile(ui, i, q.cut_left(32.0).center(32.0, 32.0), 9.0);
            q.cut_left(9.0);
            ui.text(&title, rect(q.x, q.cy() - 18.0, q.w, 19.0), 12.5, 600, c.text);
            ui.text(&ago(st, i.at), rect(q.x, q.cy() + 1.0, q.w, 16.0), 11.0, 400, c.faint);
        }
        a.cut_top(8.0);
    }
    let [more, clear] = foot.center(foot.w.min(380.0), 30.0).columns(2, 8.0)[..] else { return };
    ui.button(more, None, tr("Show everything"), Kind::Normal, Act::Open(What::Clips));
    ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
}

// Claude.

/// The conversation; it is painted by `talk`.
fn claude(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let now = smooth_platform::util::now();
    let mut side = a.cut_left(118.0);
    a.cut_left(24.0);
    let plan = st.accounts.iter().filter(|p| p.id == "claude").chain(&st.ask.plan).max_by_key(|p| p.seen);
    let limits: Vec<_> = plan.iter().flat_map(|p| &p.windows).filter(|w| w.label.is_empty()).take(2).collect();
    const ROW: f32 = 26.0;
    let mut side = side.cut_top(side.h).center(118.0, 96.0 + if limits.is_empty() { 0.0 } else { 14.0 } + ROW * limits.len() as f32);
    ui.out.bot = Some((side.cut_top(96.0).center(104.0, 104.0 * bot::SIZE.1 / bot::SIZE.0), st.ask.mood()));
    side.cut_top(14.0);
    for w in limits {
        let v = st.cfg.ai.shown(w.current(now).used / 100.0);
        let mut r = side.cut_top(ROW);
        let words = r.cut_top(16.0);
        ui.text(&super::widgets::window_name(w), words, 11.5, 400, c.dim);
        ui.right(&percent((v * 100.0).round()), words, 11.5, 600, c.text);
        let b = rect(r.x, r.y + 1.0, r.w, 4.0);
        ui.p.fill(b, 2.0, c.track);
        ui.p.fill(rect(b.x, b.y, b.w * v.clamp(0.0, 1.0), 4.0), 2.0, c.accent);
    }
    let mut foot = a.cut_bottom(36.0);
    let b = foot.cut_right(36.0);
    foot.cut_right(8.0);
    ui.field(foot, Field::Ask, tr("Ask Claude…"), None, 13.5);
    if st.ask.busy {
        ui.button(b, Some(g::STOP), "", Kind::Normal, Act::AskStop).label = tr("Stop").into();
    } else {
        let ready = !st.draft(Field::Ask).trim().is_empty();
        ui.button(b, Some(g::SEND), "", if ready { Kind::Primary } else { Kind::Normal }, Act::Ask).label = tr("Send").into();
    }
    // A light between what was said and what is being written.
    let line = a.cut_bottom(14.0);
    let glow = c.accent.alpha(if st.ask.busy { 1.0 } else { 0.35 });
    ui.p.fill_gradient(rect(line.x, line.cy() - 1.0, line.w, 2.0), 1.0, &[(0.0, glow.alpha(0.0)), (0.5, glow), (1.0, glow.alpha(0.0))], true);
    if st.ask.said.is_empty() {
        let q = a.center(a.w, 52.0);
        ui.center(tr("What is on your mind?"), rect(q.x, q.y, q.w, 28.0), 19.0, 600, c.text);
        ui.center(tr("Claude sees only what you write here"), rect(q.x, q.y + 30.0, q.w, 20.0), 12.5, 400, c.dim);
        return;
    }
    let mut tall = 0.0;
    ui.p.inner(rect(a.x, a.y, a.w, a.h), |p| tall = talk(&mut Ui::on(p, st, ui.ctx, c), false));
    ui.out.body = Some((a, tall));
    ui.out.tail = true;
}
/// Questions on the right, answers on the left. Returns how tall that is; `draw` is false to only find out.
pub fn talk(ui: &mut Ui, draw: bool) -> f32 {
    let (st, c) = (ui.st, ui.c);
    const PAD: (f32, f32) = (14.0, 8.0);
    const SIZE: f32 = 13.5;
    let w = ui.p.area().w - 10.0;
    let mut y = 2.0;
    for (i, s) in st.ask.said.iter().enumerate() {
        let most = w * 0.72 - PAD.0 * 2.0;
        let wide = ui.p.measure(&s.question, SIZE, 600).min(most).ceil() + 1.0;
        let tall = ui.p.height(&s.question, SIZE, 600, wide).ceil();
        let b = rect(w - wide - PAD.0 * 2.0, y, wide + PAD.0 * 2.0, tall + PAD.1 * 2.0);
        if draw {
            ui.p.fill_gradient(b, 17.0, &[(0.0, c.accent), (1.0, c.accent.mix(Color::WHITE, 0.28))], true);
            let style = smooth_compose::TextStyle { size: SIZE, weight: 600, align: Align::Left, color: c.on_accent, wrap: true };
            ui.p.text(&s.question, b.inset(PAD.0, PAD.1), style);
        }
        y = b.bottom() + 10.0;
        let last = i + 1 == st.ask.said.len();
        if last && st.ask.busy && s.answer.trim().is_empty() {
            if draw {
                ui.text(tr("Claude is thinking…"), rect(4.0, y, w, 22.0), 14.5, 600, c.accent);
            }
            y += 22.0;
        } else {
            let words = smooth_core::ask::plain(&s.answer);
            let r = rect(4.0, y, w * 0.92, ui.p.height(&words, SIZE, 400, w * 0.92).ceil());
            if draw {
                ui.para(&words, r, SIZE, if s.failed { c.warn } else { c.text });
                let spot = ui.spot(rect(0.0, y - 3.0, r.w + 8.0, r.h + 6.0), &words, 10.0, Act::AskCopy(i));
                (spot.detail, spot.tip) = (tr("Copy").into(), Some(tr("Copy").into()));
            }
            y += r.h;
        }
        y += if last { 4.0 } else { 14.0 };
    }
    y
}

// Time.

/// What the timer has left, or what it would begin with; and how much of it that is.
fn left(st: &State) -> (i64, f32) {
    match &st.timer {
        Some(t) => {
            let s = t.left().as_secs_f32();
            (s.ceil() as i64, s / t.total.max(1) as f32)
        }
        None => (st.cfg.home.focus_minutes * 60, 1.0),
    }
}

/// One block for every five minutes of an hour.
const BLOCKS: i64 = 12;
/// How full a block is with that many seconds.
fn full(block: i64, seconds: i64) -> f32 {
    ((seconds - block * 300) as f32 / 300.0).clamp(0.0, 1.0)
}

fn focus(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (seconds, _) = left(st);
    let mut right = a.cut_right(168.0);
    a.cut_right(24.0);
    let col = if st.timer.as_ref().is_some_and(|t| t.paused.is_some()) { c.dim } else { c.accent };
    a.cut_top(4.0);
    let marks = a.cut_top(20.0).columns(BLOCKS as usize, 6.0);
    let row = a.cut_top(88.0).columns(BLOCKS as usize, 6.0);
    for (i, (m, r)) in marks.into_iter().zip(row).enumerate() {
        let i = i as i64;
        let v = full(i, seconds);
        if i % 3 == 2 {
            ui.center(&((i + 1) * 5).to_string(), m.inset(-6.0, 0.0), 12.5, 600, if v > 0.0 { c.accent } else { c.faint });
        }
        ui.p.fill(r, 11.0, c.accent.alpha(0.16));
        if v > 0.0 {
            ui.p.clip(rect(r.x, r.y, r.w * v, r.h));
            ui.p.fill(r, 11.0, col);
            ui.p.unclip();
        }
        if st.timer.is_none() {
            let n = (i + 1) * 5;
            ui.spot(r, &format!("{n} {}", tr("min")), 11.0, Act::Set(Rc::new(move |c| c.home.focus_minutes = n)));
        }
    }
    right.cut_top(10.0);
    ui.center(&countdown(seconds), right.cut_top(58.0), 42.0, 700, col);
    let what = match &st.timer {
        Some(t) if !t.focus => tr("Timer"),
        _ => tr("Focus"),
    };
    ui.center(what, right.cut_top(20.0), 13.0, 400, c.dim);
    right.cut_top(12.0);
    let keys = right.cut_top(36.0);
    a.cut_top(22.0);
    let mut foot = a.cut_top(36.0);
    match &st.timer {
        Some(t) => {
            let [go, end] = keys.columns(2, 8.0)[..] else { return };
            let (glyph, label) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
            ui.button(go, Some(glyph), "", Kind::Primary, Act::TimerPause).label = label.into();
            ui.button(end, Some(g::CLOSE), "", Kind::Normal, Act::TimerStop).label = tr("End").into();
            if t.focus {
                ui.text(tr("Focus: alerts are quiet"), foot, 13.0, 400, c.dim);
            }
        }
        None => {
            ui.button(keys, Some(g::FOCUS), tr("Focus"), Kind::Primary, Act::Focus);
            for n in [30, 15, 5] {
                let label = format!("{n} {}", tr("min"));
                let w = ui.p.measure(&label, 13.0, 600) + 26.0;
                ui.button(foot.cut_right(w), None, &label, Kind::Normal, Act::Timer(n * 60)).label = format!("{} {label}", tr("Timer"));
                foot.cut_right(6.0);
            }
            ui.field(foot, Field::Timer, tr("Timer: 1h 30…"), Some(g::TIMER), 13.0);
        }
    }
}

// Switches.

/// A slider standing up.
pub(super) fn column(ui: &mut Ui, r: Rect, v: f32, glyph: char, label: &str, slide: Slide) {
    let (c, v) = (ui.c, v.clamp(0.0, 1.0));
    ui.p.fill(r, 20.0, c.track);
    ui.p.clip(rect(r.x, r.bottom() - r.h * v, r.w, r.h * v));
    ui.p.fill(r, 20.0, c.accent);
    ui.p.unclip();
    let low = rect(r.x, r.bottom() - 42.0, r.w, 34.0);
    ui.p.icon(glyph, low, 18.0, if r.h * v > 26.0 { c.on_accent } else { c.text });
    let s = ui.spot(r, label, 20.0, Act::Slide(slide));
    (s.role, s.glow, s.value) = (Role::Slider, None, v);
}

fn controls(ui: &mut Ui, mut a: Rect) {
    use super::drawer::{bluetooth, network, sound};
    use super::quick::{brightness, wide};
    let (st, c) = (ui.st, ui.c);
    if let Some(s) = brightness(st, ui.ctx) {
        column(ui, a.cut_left(58.0), s.level, g::SUN, tr("Brightness"), Slide::Brightness(s.monitor));
        a.cut_left(10.0);
    }
    column(ui, a.cut_left(58.0), if st.sound.muted { 0.0 } else { st.sound.volume }, volume_glyph(st), tr("Volume"), Slide::Volume);
    a.cut_left(14.0);
    const GAP: f32 = 8.0;
    let last = a.cut_bottom(40.0);
    a.cut_bottom(GAP);
    let tall = (a.h - GAP) / 2.0;
    let row = a.cut_top(tall).columns(2, GAP);
    network(ui, row[0]);
    bluetooth(ui, row[1]);
    a.cut_top(GAP);
    let row = a.cut_top(tall).columns(2, GAP);
    let quiet = st.cfg.alerts.do_not_disturb;
    wide(ui, row[0], g::MOON, tr("Quiet"), if quiet { tr("On") } else { tr("Off") }, quiet, Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true)), None);
    sound(ui, row[1]);
    let keys: [(char, &str, Act); 6] = [
        (g::CAMERA, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
        (g::PICKER, tr("Colour picker"), Act::ColorPicker),
        (g::NIGHT, tr("Night light"), Act::Url("ms-settings:nightlight".into())),
        (g::CAST, tr("Cast"), Act::Url("ms-settings-connectabledevices:devicediscovery".into())),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
    ];
    for ((glyph, label, act), r) in keys.into_iter().zip(last.columns(6, GAP)) {
        ui.p.fill(r, 20.0, c.card);
        ui.p.icon(glyph, r, 16.0, c.text);
        ui.spot(r, label, 20.0, act).tip = Some(label.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn empty() -> State {
        State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None })
    }
    #[test]
    fn pages_go_round_and_only_those_with_something_on_them() {
        let mut st = empty();
        assert!(!leaves(&st).contains(&Leaf::Music) && !leaves(&st).contains(&Leaf::Weather));
        assert_eq!(beside(&st, -1), Leaf::Controls);
        st.leaf = Leaf::Controls;
        assert_eq!(beside(&st, 1), Leaf::Home);
        st.leaf = Leaf::Music;
        assert_eq!(leaf(&st), Leaf::Home, "the music has gone");
        st.cfg.bar.drawer = true;
        assert!(!leaves(&st).contains(&Leaf::Controls), "it is in the corner");
        st.cfg.home.todo = false;
        assert!(!leaves(&st).contains(&Leaf::Todo));
    }
    #[test]
    fn an_answer_that_waits_comes_first() {
        let mut st = empty();
        st.ask.unread = true;
        assert!(!leaves(&st).contains(&Leaf::Claude) && first(&st) != Leaf::Claude);
        st.cfg.ai.ask = true;
        assert!(leaves(&st).contains(&Leaf::Claude) && first(&st) == Leaf::Claude);
    }
    #[test]
    fn the_first_page_is_never_wider_than_it_is() {
        let mut st = empty();
        assert_eq!(blocks(&st), [Block::Day, Block::Todo, Block::Focus]);
        let h = &mut st.cfg.home;
        (h.calendar, h.todo, h.timer, h.notifications) = (false, false, false, false);
        assert!(blocks(&st).is_empty());
    }
    #[test]
    fn blocks_empty_from_the_last_one() {
        assert_eq!([0, 4, 5].map(|b| full(b, 25 * 60)), [1.0, 1.0, 0.0]);
        assert_eq!(full(4, 22 * 60 + 30), 0.5);
    }
}
