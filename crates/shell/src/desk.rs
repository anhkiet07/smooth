//! What stands on the wallpaper, in glass: the day and the time, and a few tiles.
use crate::state::{Act, Seen, State, What};
use crate::ui::g;
use crate::views::bar::{battery_colors, battery_glyph, degrees, sky_glyph};
use crate::views::widgets::sky_name;
use smooth_compose::{Align, Gfx, Painter, TextStyle};
use smooth_core::color::Color;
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
    Ok(Face { at, size: (w as usize, h as usize), screen, parts: Arc::new(parts), ink: None })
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
    let battery = What::Quick(crate::state::Quick::Main);
    let middle = [(on.calendar, What::Calendar), (on.battery && st.battery.is_some(), battery)];
    let rows = [(vec![(on.weather, What::Weather)], TILE), (middle.into(), TILE), (vec![(on.music, What::Home)], TILE * 0.72)];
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
/// What a click at this point of the window does.
pub fn hit(st: &State, x: f32, y: f32) -> Option<Act> {
    let (what, r) = tiles(st).into_iter().find(|t| t.1.contains(x, y))?;
    // A little more than what is drawn, as a finger would want it.
    let toggle = what == What::Home && st.track.is_some() && button(r).inset(-8.0, -8.0).contains(x, y);
    Some(if toggle { Act::Media(smooth_platform::media::Cmd::Toggle) } else { Act::Open(what) })
}
/// Where the window of the tiles begins, in pixels.
fn corner(screen: (i32, i32, i32, i32), scale: f32) -> (i32, i32) {
    let left = WIDE + EDGE + RIGHT;
    (screen.0 + screen.2 - (left * scale) as i32, screen.1 + (screen.3 as f32 * DOWN) as i32 - ((EDGE - 14.0) * scale) as i32)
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
        let free = free(corner(screen, scale), r);
        match what {
            What::Weather => seen.weather = free,
            What::Calendar => seen.calendar = free,
            What::Home => seen.music = free,
            _ => seen.battery = free,
        }
    }
    seen
}
/// Which glass the tiles are made of. It stays the same while only what they say changes.
pub type Glass = smooth_platform::desk::Parts;
/// What it was made for: scale, where the tiles are, tint and how much of it.
pub type MadeFor = (f32, Vec<Rect>, Color, f32);

fn extent(st: &State) -> (f32, f32) {
    (WIDE + 2.0 * EDGE, tiles(st).last().map_or(0.0, |t| t.1.bottom()) + EDGE)
}
pub fn sheet(gfx: &Gfx, st: &State, scale: f32) -> Result<Glass> {
    let (w, h) = extent(st);
    let px = gfx.offscreen((w * scale) as u32, (h * scale) as u32, scale, |p| tiles(st).iter().for_each(|t| p.fill(t.1, ROUND, Color::WHITE)))?;
    let mask = px.as_chunks::<4>().0.iter().map(|p| p[3] as f32 / 255.0).collect();
    let t = st.pal.tint.0;
    let s = |v: f32| v * scale;
    // Clearer than the bar, but never so clear that a restless picture swallows the text.
    let tone = ([t.r, t.g, t.b], (st.cfg.look.tint * 0.72).clamp(0.3, 0.7));
    Ok(Arc::new(vec![(mask, Cut { bezel: s(15.0), depth: s(15.0), line: s(1.0), milk: 0.03, tone, haze: s(9.0) as usize, shadow: s(9.0) })]))
}
pub fn widgets(gfx: &Gfx, st: &State, glass: &Glass, screen: (i32, i32, i32, i32), scale: f32) -> Result<Face> {
    let (w, h) = extent(st);
    let size = ((w * scale) as u32, (h * scale) as u32);
    let ink = gfx.offscreen(size.0, size.1, scale, |p| {
        for (what, r) in tiles(st) {
            let a = r.inset(PAD.0, PAD.1);
            match what {
                What::Weather => weather(p, st, a),
                What::Calendar => calendar(p, st, a),
                What::Home => music(p, st, a, button(r)),
                _ => battery(p, st, a),
            }
        }
    })?;
    Ok(Face { at: corner(screen, scale), size: (size.0 as usize, size.1 as usize), screen, parts: glass.clone(), ink: Some(ink) })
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
fn calendar(p: &Painter, st: &State, mut a: Rect) {
    let c = &st.pal;
    let day = st.today();
    // The big clock already says which day it is.
    let told = st.cfg.look.desk_clock;
    // What is over is of no use any more.
    let next: Vec<_> = st.agenda(day).into_iter().filter(|e| e.1.max(e.0 + 60) > st.now).take(if told { 3 } else { 2 }).collect();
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
        let all = Seen { clock: true, weather: true, calendar: true, battery: false, music: true };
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
    fn the_button_only_works_with_music() {
        let mut st = state();
        let r = tiles(&st).last().unwrap().1;
        let b = button(r);
        assert!(matches!(hit(&st, b.cx(), b.cy()), Some(Act::Open(What::Home))));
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
        assert!(matches!(hit(&st, r.x + 20.0, r.cy()), Some(Act::Open(What::Home))));
        assert!(hit(&st, 1.0, 1.0).is_none());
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
