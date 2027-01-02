//! What stands on the wallpaper, in glass: the day and the time, and a few tiles.
use crate::layout::{strip, MARGIN};
use crate::state::{Act, Menu, Seen, State, What};
use crate::ui::{g, letter};
use crate::views::bar::{battery_colors, battery_glyph, degrees, load_color, sky_glyph};
use crate::views::widgets::sky_name;
use smooth_compose::{Align, Gfx, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::config::Island;
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::tr;
use smooth_core::lens::{soften, Cut};
use smooth_core::{i18n, month, rect, Rect};
use smooth_platform::desk::Face;
use std::sync::Arc;
use windows::core::Result;

const CLEAR: ([f32; 3], f32) = ([0.0; 3], 0.0);
const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 320.0;
/// How far down the screen it begins, as a share of its height.
const DOWN: f32 = 0.085;

/// `screen`: x, y, width and height in pixels.
pub fn face(gfx: &Gfx, st: &State, screen: (i32, i32, i32, i32), scale: f32) -> Result<Face> {
    let (w, h) = ((WIDTH * scale) as u32, (HEIGHT * scale) as u32);
    let part = |text: &str, r: Rect, size: f32, weight: u16, round: f32| -> Result<Vec<f32>> {
        let px = gfx.offscreen(w, h, scale, |p| p.figures(text, r, TextStyle { size, weight, align: Align::Center, color: Color::WHITE, wrap: false }))?;
        let mut m: Vec<f32> = px.as_chunks::<4>().0.iter().map(|p| p[3] as f32 / 255.0).collect();
        // Blurred and cut sharp again, corners come out round.
        let by = (round * scale).round() as usize;
        if by > 0 {
            soften(&mut m, w as usize, h as usize, by);
            let steep = by as f32 * 1.6;
            m.iter_mut().for_each(|a| *a = ((*a - 0.5) * steep + 0.5).clamp(0.0, 1.0));
        }
        Ok(m)
    };
    // As on a phone: without AM and PM.
    let time = st.clock(minutes(st.now));
    let time = time.split_whitespace().next().unwrap_or_default();
    let day = i18n::long_date(Date::of(st.now));
    let px = |v: f32| v * scale;
    let parts = vec![
        (part(&day, rect(0.0, 14.0, WIDTH, 40.0), 28.0, 600, 0.0)?, Cut { bezel: px(1.6), depth: px(1.5), line: px(0.6), milk: 0.74, tone: CLEAR, haze: 0, shadow: px(4.0) }),
        (part(time, rect(0.0, 38.0, WIDTH, 270.0), 208.0, 700, 2.4)?, Cut { bezel: px(9.0), depth: px(9.0), line: px(1.3), milk: 0.24, tone: CLEAR, haze: 0, shadow: px(9.0) }),
    ];
    let at = (screen.0 + (screen.2 - w as i32) / 2, screen.1 + (screen.3 as f32 * DOWN) as i32);
    Ok(Face { at, size: (w as usize, h as usize), screen, parts: Arc::new(parts), ink: None, sprites: vec![], time: Default::default() })
}

/// A small tile is a square of this size, a wide one takes two of them.
const TILE: f32 = 164.0;
const GAP: f32 = 16.0;
/// Room for the shadow.
const EDGE: f32 = 22.0;
const ROUND: f32 = 26.0;
const RIGHT: f32 = 34.0;
const WIDE: f32 = TILE * 2.0 + GAP;

/// The tiles, what each of them opens, and where it is in the window. Nobody left out leaves a gap.
pub fn tiles(st: &State) -> Vec<(What, Rect)> {
    let on = st.cfg.look.tiles;
    if !st.cfg.look.desk_widgets {
        return vec![];
    }
    let battery = What::Quick(crate::state::Quick::Power);
    let middle = [(on.calendar, What::Calendar), (on.battery && st.battery.is_some(), battery)];
    let load = What::Widget(Island::Cpu);
    let rows = [(vec![(on.weather, What::Weather)], TILE), (middle.into(), TILE), (vec![(on.load, load)], TILE * 0.78), (vec![(on.music, What::Player)], TILE * 0.72)];
    let (mut v, mut y) = (vec![], EDGE);
    for (row, h) in rows {
        let row: Vec<_> = row.into_iter().filter(|t| t.0).collect();
        if row.is_empty() {
            continue;
        }
        let n = row.len();
        v.extend(row.into_iter().zip(rect(EDGE, y, WIDE, h).columns(n, GAP)).map(|(t, r)| (t.1, r)));
        y += h + GAP;
    }
    v
}
const PAD: (f32, f32) = (18.0, 15.0);
/// The button that stops the music and lets it go on, in the tile `r`.
fn button(r: Rect) -> Rect {
    let a = r.inset(PAD.0, PAD.1);
    rect(a.right() - 34.0, a.cy() - 17.0, 34.0, 34.0)
}
/// What the tile about the computer tells, from left to right, and how full each of it is.
pub fn loads(st: &State) -> [(Island, f32); 3] {
    let s = &st.stats;
    let full = |used: u64, total: u64| if total > 0 { used as f32 / total as f32 } else { 0.0 };
    let disk = s.disks.first().map_or(0.0, |d| full(d.total.saturating_sub(d.free), d.total));
    // Whole percents: less than that nobody would see.
    [(Island::Cpu, s.cpu), (Island::Memory, full(s.mem_used, s.mem_total)), (Island::Disk, disk)].map(|(i, v)| (i, (v.clamp(0.0, 1.0) * 100.0).round() / 100.0))
}
/// What a click at this point of the window does.
pub fn hit(st: &State, x: f32, y: f32) -> Option<Act> {
    let (what, r) = tiles(st).into_iter().find(|t| t.1.contains(x, y))?;
    if let What::Widget(_) = what {
        let n = r.columns(3, 0.0).iter().position(|c| x < c.right()).unwrap_or(2);
        return Some(Act::Open(What::Widget(loads(st)[n].0)));
    }
    // A little more than what is drawn, as a finger would want it.
    let toggle = what == What::Player && st.track.is_some() && button(r).inset(-8.0, -8.0).contains(x, y);
    Some(if toggle { Act::Media(smooth_platform::media::Cmd::Toggle) } else { Act::Open(what) })
}
/// Where the window of the tiles begins, in pixels.
fn corner(st: &State, screen: (i32, i32, i32, i32), scale: f32) -> (i32, i32) {
    // Stacks have the right edge, as on a Mac.
    let x = if st.cfg.look.stacks() { ((RIGHT - EDGE) * scale) as i32 } else { screen.2 - ((WIDE + EDGE + RIGHT) * scale) as i32 };
    (screen.0 + x, screen.1 + (screen.3 as f32 * DOWN) as i32 - ((EDGE - 14.0) * scale) as i32)
}
/// Where the tile that opens this is on the screen, in units.
pub fn place(st: &State, screen: (i32, i32, i32, i32), scale: f32, what: &What) -> Option<Rect> {
    let (x, y) = corner(st, screen, scale);
    // One tile stands for all that the computer has to tell.
    let r = tiles(st).into_iter().find(|t| t.0 == *what || matches!((&t.0, what), (What::Widget(_), What::Widget(_))))?.1;
    Some(r.offset((x - screen.0) as f32 / scale, (y - screen.1) as f32 / scale))
}
/// What is on the desktop and not under something. `covered` is asked about parts of the screen: left, top, right, bottom.
pub fn seen(st: &State, screen: (i32, i32, i32, i32), scale: f32, covered: impl Fn((i32, i32, i32, i32)) -> bool) -> Seen {
    let free = |(x, y): (i32, i32), r: Rect| {
        let s = |v: f32| (v * scale) as i32;
        !covered((x + s(r.x), y + s(r.y), x + s(r.right()), y + s(r.bottom())))
    };
    let mut seen = Seen::default();
    if st.cfg.look.desk_clock {
        // The letters, without the room around them.
        let top = (screen.0 + screen.2 / 2, screen.1 + (screen.3 as f32 * DOWN) as i32);
        seen.clock = free(top, rect(-260.0, 14.0, 520.0, 244.0));
    }
    for (what, r) in tiles(st) {
        let free = free(corner(st, screen, scale), r);
        match what {
            What::Weather => seen.weather = free,
            What::Calendar => seen.calendar = free,
            What::Player => seen.music = free,
            What::Widget(_) => seen.load = free,
            _ => seen.battery = free,
        }
    }
    seen
}
/// Which glass the tiles are made of. It stays the same while only what they say changes.
pub type Glass = smooth_platform::desk::Parts;
/// What it was made for: scale, where the tiles are, tint and how much of it.
pub type MadeFor = (f32, Vec<Rect>, Color, f32);

fn extent(tiles: &[Rect]) -> (f32, f32) {
    tiles.iter().fold((0.0, 0.0), |a: (f32, f32), r| (a.0.max(r.right() + EDGE), a.1.max(r.bottom() + EDGE)))
}
pub fn sheet(gfx: &Gfx, st: &State, tiles: &[Rect], scale: f32) -> Result<Glass> {
    let (w, h) = extent(tiles);
    let px = gfx.offscreen((w * scale) as u32, (h * scale) as u32, scale, |p| tiles.iter().for_each(|r| p.fill(*r, ROUND, Color::WHITE)))?;
    let mask = px.as_chunks::<4>().0.iter().map(|p| p[3] as f32 / 255.0).collect();
    let t = st.pal.tint.0;
    let s = |v: f32| v * scale;
    // Clearer than the bar, but never so clear that a restless picture swallows the text.
    let tone = ([t.r, t.g, t.b], (st.cfg.look.tint * 0.72).clamp(0.3, 0.7));
    Ok(Arc::new(vec![(mask, Cut { bezel: s(15.0), depth: s(15.0), line: s(1.0), milk: 0.03, tone, haze: s(9.0) as usize, shadow: s(9.0) })]))
}
/// All that the tiles say. As long as it is the same they need not be drawn again; colors, letters and settings are not in it.
pub fn told(st: &State) -> String {
    let parts = tiles(st).into_iter().map(|(what, _)| match what {
        What::Weather => format!("{:?}", st.weather),
        What::Calendar => format!("{:?} {:?}", st.today(), planned(st)),
        What::Player => {
            let cover = st.cover.as_ref().map(|c| std::rc::Rc::as_ptr(&c.1));
            format!("{:?} {cover:?}", st.track.as_ref().map(|t| (&t.title, &t.artist, t.playing)))
        }
        What::Widget(_) => format!("{:?}", loads(st)),
        _ => format!("{:?}", st.battery),
    });
    parts.collect::<Vec<_>>().join("\n")
}
pub fn widgets(gfx: &Gfx, st: &State, glass: &Glass, screen: (i32, i32, i32, i32), scale: f32) -> Result<Face> {
    let tiles = tiles(st);
    let (w, h) = extent(&tiles.iter().map(|t| t.1).collect::<Vec<_>>());
    let size = ((w * scale) as u32, (h * scale) as u32);
    let ink = gfx.offscreen(size.0, size.1, scale, |p| {
        for (what, r) in tiles {
            let a = r.inset(PAD.0, PAD.1);
            match what {
                What::Weather => weather(p, st, a),
                What::Calendar => calendar(p, st, a),
                What::Player => music(p, st, a, button(r)),
                What::Widget(_) => load(p, st, a),
                _ => battery(p, st, a),
            }
        }
    })?;
    Ok(Face { at: corner(st, screen, scale), size: (size.0 as usize, size.1 as usize), screen, parts: glass.clone(), ink: Some(ink), sprites: vec![], time: Default::default() })
}

/// How many groups stand next to each other, as long as there is room below.
const ACROSS: usize = 2;
const ICON: f32 = 50.0;
const APART: f32 = 14.0;

/// The groups and their tiles in a window of their own, where the icons of the desktop would be.
pub fn groups(st: &State, screen: (f32, f32)) -> Vec<(u32, Rect)> {
    let all = st.groups();
    let foot = if st.cfg.bar.edge == smooth_core::config::Edge::Bottom { strip(st) } else { MARGIN };
    let room = screen.1 - stand(screen).1 - EDGE - foot;
    let down = (((room + GAP) / (TILE + GAP)) as usize).max(1);
    let across = all.len().div_ceil(down).max(ACROSS);
    let at = |n: usize| EDGE + n as f32 * (TILE + GAP);
    all.iter().enumerate().map(|(i, g)| (g.id, rect(at(i % across), at(i / across), TILE, TILE))).collect()
}
/// The places for four pictures under the name.
fn cells(r: Rect) -> [Rect; 4] {
    let side = 2.0 * ICON + APART;
    let (x, y) = (r.cx() - side / 2.0, r.bottom() - side - 12.0);
    [0, 1, 2, 3].map(|i| rect(x + (i % 2) as f32 * (ICON + APART), y + (i / 2) as f32 * (ICON + APART), ICON, ICON))
}
/// How many of them are an app: with more than four the last place stands for the rest.
fn single(n: usize) -> usize {
    if n > 4 {
        3
    } else {
        n
    }
}
/// The app at this point of the group, if there is one.
fn app_at(st: &State, id: u32, r: Rect, x: f32, y: f32) -> Option<String> {
    let apps = st.group(id)?.apps;
    let i = cells(r).iter().take(single(apps.len())).position(|c| c.inset(-5.0, -5.0).contains(x, y))?;
    apps.get(i).cloned()
}
/// What a click at this point of their window does, and on which tile.
pub fn hit_group(st: &State, screen: (f32, f32), x: f32, y: f32, right: bool) -> Option<(Act, Rect)> {
    let (id, r) = groups(st, screen).into_iter().find(|t| t.1.contains(x, y))?;
    let act = match app_at(st, id, r, x, y) {
        app if right => Act::Open(What::Menu(Menu::Group(id, app))),
        Some(app) => Act::App(app),
        None => Act::Toggle(What::Group(id)),
    };
    Some((act, r))
}
/// Where their window begins on the screen, in units: at the left, as high as the widgets are at the right.
pub fn stand(screen: (f32, f32)) -> (f32, f32) {
    (RIGHT - EDGE, screen.1 * DOWN + 14.0 - EDGE)
}
pub fn group_face(gfx: &Gfx, st: &State, glass: &Glass, screen: (i32, i32, i32, i32), scale: f32) -> Result<Face> {
    let units = (screen.2 as f32 / scale, screen.3 as f32 / scale);
    let tiles = groups(st, units);
    let (w, h) = extent(&tiles.iter().map(|t| t.1).collect::<Vec<_>>());
    let size = ((w * scale) as u32, (h * scale) as u32);
    let ink = gfx.offscreen(size.0, size.1, scale, |p| tiles.iter().for_each(|(id, r)| group(p, st, *id, *r)))?;
    let (x, y) = stand(units);
    let at = (screen.0 + (x * scale) as i32, screen.1 + (y * scale) as i32);
    Ok(Face { at, size: (size.0 as usize, size.1 as usize), screen, parts: glass.clone(), ink: Some(ink), sprites: vec![], time: Default::default() })
}
fn group(p: &Painter, st: &State, id: u32, r: Rect) {
    let Some(g) = st.group(id) else { return };
    say(p, st.group_name(&g), rect(r.x + 14.0, r.y + 10.0, r.w - 28.0, 20.0), 13.0, 600, st.pal.text, Align::Center);
    let (cells, one) = (cells(r), single(g.apps.len()));
    for (a, c) in g.apps.iter().zip(cells).take(one) {
        app(p, st, a, c);
    }
    if g.apps.len() > one {
        let c = cells[3];
        p.fill(c, c.h * 0.26, st.pal.card);
        let s = c.w * 0.36;
        for (i, a) in g.apps[one..].iter().take(4).enumerate() {
            let (x, y) = ((i % 2) as f32, (i / 2) as f32);
            app(p, st, a, rect(c.x + c.w * 0.11 + x * (s + c.w * 0.06), c.y + c.h * 0.11 + y * (s + c.h * 0.06), s, s));
        }
    }
}
fn app(p: &Painter, st: &State, id: &str, r: Rect) {
    match st.icon(st.cfg.bar.icons.get(id).map_or(id, |i| i)) {
        Some(b) => p.image_fit(&b, r, 1.0),
        None => letter(p, &st.pal, &st.app_name(id), r),
    }
}

fn say(p: &Painter, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
    p.text(s, r, TextStyle { size, weight, align, color, wrap: false });
}
fn weather(p: &Painter, st: &State, mut a: Rect) {
    let c = &st.pal;
    let Some(w) = &st.weather else {
        say(p, sky_glyph(smooth_core::feeds::Sky::Partly, true), a.cut_top(52.0), 34.0, 400, c.text, Align::Left);
        return say(p, tr("Weather"), a.cut_top(24.0), 15.0, 600, c.dim, Align::Left);
    };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut top = a.cut_top(62.0);
    let mut right = top.cut_right(120.0);
    say(p, town, top.cut_top(20.0), 14.0, 600, c.text, Align::Left);
    say(p, &degrees(st, w.temp), top, 38.0, 600, c.text, Align::Left);
    say(p, sky_glyph(w.sky, w.day), right.cut_top(28.0), 22.0, 400, c.text, Align::Right);
    say(p, sky_name(w.sky), right.cut_top(17.0), 12.5, 600, c.text, Align::Right);
    if let Some((_, low, high, _)) = w.days.first() {
        say(p, &format!("{} / {}", degrees(st, *high), degrees(st, *low)), right.cut_top(17.0), 12.0, 400, c.dim, Align::Right);
    }
    a.cut_top(8.0);
    for (r, (h, t, sky, _)) in a.columns(6, 0.0).into_iter().zip(w.hours.iter().skip(1)) {
        say(p, &st.clock(*h as i64 * 60).replace(":00", ""), rect(r.x, r.y, r.w, 15.0), 11.0, 600, c.dim, Align::Center);
        say(p, sky_glyph(*sky, (6..21).contains(h)), rect(r.x, r.y + 16.0, r.w, 24.0), 16.0, 400, c.text, Align::Center);
        say(p, &degrees(st, *t), rect(r.x, r.y + 41.0, r.w, 18.0), 13.0, 600, c.text, Align::Center);
    }
}
/// What is next today. What is over is of no use any more.
fn planned(st: &State) -> Vec<(i64, i64, String, String, Option<usize>)> {
    st.agenda(st.today()).into_iter().filter(|e| e.1.max(e.0 + 60) > st.now).take(if st.cfg.look.desk_clock { 3 } else { 2 }).collect()
}
fn calendar(p: &Painter, st: &State, mut a: Rect) {
    let c = &st.pal;
    let day = st.today();
    // The big clock already says which day it is.
    let told = st.cfg.look.desk_clock;
    let next = planned(st);
    if told && next.is_empty() {
        return this_month(p, st, a);
    }
    if told {
        say(p, tr("Today"), a.cut_top(24.0), 13.0, 600, c.text, Align::Left);
    } else {
        say(p, &i18n::capital(i18n::weekday(day.weekday())), a.cut_top(18.0), 13.0, 600, c.text, Align::Left);
        say(p, &day.d.to_string(), a.cut_top(48.0), 40.0, 600, c.text, Align::Left);
        a.cut_top(6.0);
    }
    if next.is_empty() {
        return say(p, tr("Nothing planned"), a.cut_top(18.0), 12.5, 400, c.dim, Align::Left);
    }
    for (start, end, title, _, _) in next {
        let mut r = a.cut_top(29.0);
        p.fill(rect(r.x, r.y + 2.0, 3.0, 24.0), 1.5, c.accent);
        r.cut_left(9.0);
        let time = if end - start >= smooth_core::date::DAY || minutes(start) == 0 { tr("All day").to_string() } else { st.clock(minutes(start)) };
        say(p, &title, r.cut_top(15.0), 12.0, 600, c.text, Align::Left);
        say(p, &time, r.cut_top(13.0), 10.5, 400, c.dim, Align::Left);
    }
}
fn this_month(p: &Painter, st: &State, mut a: Rect) {
    let c = &st.pal;
    let day = st.today();
    let first = month::first(day, st.cfg.general.week_starts_monday);
    say(p, &i18n::month_year(day), a.cut_top(17.0), 12.5, 600, c.text, Align::Left);
    for (i, r) in a.cut_top(15.0).columns(7, 0.0).into_iter().enumerate() {
        let name = i18n::weekday_short(first.add(i as i64).weekday()).trim_end_matches('.');
        // Two letters fit, of more than that the first one is enough.
        let name: String = name.chars().take(if name.chars().count() > 2 { 1 } else { 2 }).collect();
        say(p, &name, r, 9.5, 600, c.dim, Align::Center);
    }
    let weeks: Vec<_> = (0..6).map(|w| first.add(w * 7)).filter(|d| d.m == day.m || d.add(6).m == day.m).collect();
    for monday in &weeks {
        for (i, r) in a.cut_top(17.0).columns(7, 0.0).into_iter().enumerate() {
            let d = monday.add(i as i64);
            if d.m != day.m {
                continue;
            }
            if d == day {
                p.circle(r.cx(), r.cy(), 8.5, c.accent);
            }
            say(p, &d.d.to_string(), r, 10.5, 600, if d == day { c.on_accent } else { c.text }, Align::Center);
        }
    }
}
fn battery(p: &Painter, st: &State, mut a: Rect) {
    let c = &st.pal;
    let Some(b) = &st.battery else { return };
    let (color, _) = battery_colors(c, b);
    let bottom = a.cut_bottom(50.0);
    p.ring(a.x + 34.0, a.y + 36.0, 31.0, 7.0, b.percent as f32 / 100.0, color, c.track);
    p.icon(battery_glyph(b), rect(a.x + 14.0, a.y + 16.0, 40.0, 40.0), 21.0, color);
    let mut r = bottom;
    say(p, &i18n::percent(b.percent), r.cut_top(31.0), 25.0, 600, c.text, Align::Left);
    let sub = if b.plugged { tr("Plugged in").to_string() } else { b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &i18n::span(m as i64 * 60))) };
    say(p, &sub, r.cut_top(17.0), 12.0, 400, c.dim, Align::Left);
}
fn load(p: &Painter, st: &State, a: Rect) {
    let c = &st.pal;
    for (mut r, (i, v)) in a.columns(3, 0.0).into_iter().zip(loads(st)) {
        let (glyph, name) = match i {
            Island::Cpu => (g::CPU, tr("Processor")),
            Island::Memory => (g::MEMORY, tr("Memory")),
            _ => (g::DISK, tr("Disk")),
        };
        let top = r.cut_top(56.0);
        p.ring(top.cx(), top.y + 25.0, 22.0, 5.5, v, load_color(c, v), c.track);
        p.icon(glyph, rect(top.cx() - 14.0, top.y + 11.0, 28.0, 28.0), 16.0, c.text);
        say(p, &i18n::percent((v * 100.0).round()), r.cut_top(22.0), 16.0, 600, c.text, Align::Center);
        say(p, name, r.cut_top(17.0), 11.5, 400, c.dim, Align::Center);
    }
}
fn music(p: &Painter, st: &State, mut a: Rect, r: Rect) {
    let c = &st.pal;
    let art = a.cut_left(a.h);
    a.cut_left(14.0);
    let (title, artist) = st.track.as_ref().map_or((tr("Nothing is playing"), ""), |t| (t.title.as_str(), t.artist.as_str()));
    match st.cover.as_ref().filter(|_| st.track.is_some()) {
        Some((_, b, _)) => p.image(b, art, 14.0, 1.0),
        None => {
            p.fill(art, 14.0, c.card);
            p.icon(g::HEADPHONES, art, 26.0, c.dim);
        }
    }
    if let Some(t) = &st.track {
        p.circle(r.cx(), r.cy(), 17.0, c.card);
        p.icon(if t.playing { g::PAUSE } else { g::PLAY }, r, 13.0, c.text);
        a.cut_right(r.w + 8.0);
    }
    let mut r = rect(a.x, a.cy() - if artist.is_empty() { 10.0 } else { 20.0 }, a.w, 40.0);
    say(p, title, r.cut_top(21.0), 14.5, 600, if st.track.is_some() { c.text } else { c.dim }, Align::Left);
    say(p, artist, r.cut_top(18.0), 12.5, 400, c.dim, Align::Left);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32, i32, i32) = (0, 0, 1536, 960);

    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        (st.cfg.look.desk_clock, st.cfg.look.desk_widgets) = (true, true);
        st
    }
    fn under(w: (i32, i32, i32, i32)) -> impl Fn((i32, i32, i32, i32)) -> bool {
        move |(l, t, r, b)| w.0 < r && w.2 > l && w.1 < b && w.3 > t
    }

    #[test]
    fn only_what_is_free_counts_as_seen() {
        let mut st = state();
        let all = Seen { clock: true, weather: true, calendar: true, battery: false, load: false, music: true };
        assert_eq!(seen(&st, SCREEN, 1.0, |_| false), all);
        assert_eq!(seen(&st, SCREEN, 1.0, |_| true), Seen::default());
        // A small window over the tile at the bottom, and one below the clock.
        assert_eq!(seen(&st, SCREEN, 1.0, under((1300, 500, 1400, 560))), Seen { music: false, ..all });
        assert_eq!(seen(&st, SCREEN, 1.0, under((600, 350, 900, 600))), all);
        st.cfg.look.tiles.music = false;
        assert_eq!(seen(&st, SCREEN, 1.0, |_| false), Seen { music: false, ..all });
        st.cfg.look.desk_widgets = false;
        assert_eq!(seen(&st, SCREEN, 1.0, |_| false), Seen { clock: true, ..Seen::default() });
    }
    #[test]
    fn tiles_close_up() {
        let mut st = state();
        st.battery = Some(smooth_platform::power::Battery { percent: 50, charging: false, plugged: false, saver: false, minutes: None });
        let all = tiles(&st);
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].1.w, TILE);
        st.cfg.look.tiles.weather = false;
        assert_eq!(tiles(&st)[0].1.y, EDGE);
        // Alone in its row it takes all of it.
        st.cfg.look.tiles.calendar = false;
        assert_eq!(tiles(&st)[0].1.w, WIDE);
        (st.cfg.look.tiles.battery, st.cfg.look.tiles.music) = (false, false);
        assert!(tiles(&st).is_empty());
    }
    #[test]
    fn each_third_opens_what_it_tells_about() {
        let mut st = state();
        assert!(!tiles(&st).iter().any(|t| matches!(t.0, What::Widget(_))));
        st.cfg.look.tiles.load = true;
        assert!(seen(&st, SCREEN, 1.0, |_| false).load);
        let r = tiles(&st).into_iter().find(|t| matches!(t.0, What::Widget(_))).unwrap().1;
        let at = |x| match hit(&st, x, r.cy()) {
            Some(Act::Open(What::Widget(i))) => i,
            _ => panic!("nothing there"),
        };
        assert_eq!([at(r.x + 2.0), at(r.cx()), at(r.right() - 2.0)], [Island::Cpu, Island::Memory, Island::Disk]);
    }
    #[test]
    fn loads_come_in_whole_percents() {
        let mut st = state();
        // Nothing is known yet.
        assert_eq!(loads(&st).map(|l| l.1), [0.0; 3]);
        (st.stats.cpu, st.stats.mem_used, st.stats.mem_total) = (0.4149, 3, 4);
        st.stats.disks = vec![smooth_platform::stats::Disk { letter: 'C', label: String::new(), free: 25, total: 100, busy: 0.0 }];
        assert_eq!(loads(&st).map(|l| l.1), [0.41, 0.75, 0.75]);
    }
    #[test]
    fn the_button_only_works_with_music() {
        let mut st = state();
        let r = tiles(&st).last().unwrap().1;
        let b = button(r);
        assert!(matches!(hit(&st, b.cx(), b.cy()), Some(Act::Open(What::Player))));
        let (app, title, artist) = Default::default();
        st.track = Some(smooth_platform::media::Track {
            app,
            title,
            artist,
            cover: None,
            playing: true,
            position: 0.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: false,
            sources: 1,
        });
        assert!(matches!(hit(&st, b.cx(), b.cy()), Some(Act::Media(_))));
        assert!(matches!(hit(&st, r.x + 20.0, r.cy()), Some(Act::Open(What::Player))));
        assert!(hit(&st, 1.0, 1.0).is_none());
    }
    #[test]
    fn groups_stand_in_rows() {
        let (mut st, screen) = (state(), (1536.0, 960.0));
        st.cfg.look.desk_groups = true;
        assert!(groups(&st, screen).is_empty());
        for n in 0..8 {
            st.cfg.look.put(&format!("a{n}"), None);
        }
        let v = groups(&st, screen);
        assert_eq!((v[1].1.y, v[2].1.x), (EDGE, EDGE));
        let low = |v: &[(u32, Rect)], h: f32| stand((1536.0, h)).1 + v.last().unwrap().1.bottom();
        assert!(low(&v, 960.0) <= 960.0 - strip(&st));
        // Where there is no room below they go to the side.
        let v = groups(&st, (1366.0, 700.0));
        assert_eq!(v[2].1.y, EDGE);
        assert!(low(&v, 700.0) <= 700.0 - strip(&st));
        st.cfg.look.desk_groups = false;
        assert!(groups(&st, screen).is_empty());
    }
    #[test]
    fn a_click_starts_the_app_or_opens_the_group() {
        let mut st = state();
        st.cfg.look.desk_groups = true;
        for a in ["a", "b", "c", "d"] {
            st.cfg.look.put(a, st.cfg.look.group(1).map(|g| g.id));
        }
        let r = groups(&st, (1536.0, 960.0))[0].1;
        let last = cells(r)[3];
        let click = |st: &State, x, y, right| hit_group(st, (1536.0, 960.0), x, y, right).map(|h| h.0);
        assert!(matches!(click(&st, last.cx(), last.cy(), false), Some(Act::App(a)) if a == "d"));
        assert!(matches!(click(&st, r.cx(), r.y + 12.0, false), Some(Act::Toggle(What::Group(1)))));
        assert!(matches!(click(&st, last.cx(), last.cy(), true), Some(Act::Open(What::Menu(Menu::Group(1, Some(a))))) if a == "d"));
        // With one more the last place is no app any longer.
        st.cfg.look.put("e", Some(1));
        assert!(matches!(click(&st, last.cx(), last.cy(), false), Some(Act::Toggle(What::Group(1)))));
        assert!(matches!(click(&st, last.cx(), last.cy(), true), Some(Act::Open(What::Menu(Menu::Group(1, None))))));
        assert!(click(&st, 1.0, 1.0, false).is_none());
    }
    #[test]
    fn other_screens_keep_everything() {
        let mut st = state();
        st.main = 1;
        st.on_desk = seen(&st, SCREEN, 1.0, |_| false);
        assert!(st.seen(1).clock);
        assert_eq!(st.seen(2), Seen::default());
    }
}
