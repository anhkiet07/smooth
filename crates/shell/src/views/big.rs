//! What the widgets on the desktop open: large pages in the middle of the screen, all of one size, to be read from
//! further away than a panel of the bar.
use super::bar::{degrees, load_color, music_color, sky_glyph, volume_glyph};
use super::home::player_target;
use super::{island, quick, widgets};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::config::Island;
use smooth_core::date::countdown;
use smooth_core::i18n::{capital, percent, span, tr, weekday};
use smooth_core::{rect, Rect};
use smooth_platform::media::Cmd;
use smooth_platform::power::Mode;

const PAD: f32 = 28.0;
const GAP: f32 = 28.0;

/// Whether this is one of them, as it is shown now.
pub fn is(st: &State, w: &What) -> bool {
    let known = matches!(w, What::Weather | What::Calendar | What::Widget(Island::Cpu | Island::Memory | Island::Disk) | What::Quick(Quick::Power) | What::Drawer(Quick::Power));
    *w == What::Player || st.central && known
}
/// A good half of the screen, whatever its size.
pub fn size(ctx: Ctx) -> (f32, f32) {
    let part = |all: f32, least: f32, most: f32, room: f32| (all * 0.58).clamp(least, most).min(all - room).round();
    (part(ctx.w, 760.0, 1040.0, 24.0), part(ctx.h, 480.0, 640.0, 120.0))
}

pub fn draw(ui: &mut Ui, w: &What) {
    let a = ui.p.area().inset(PAD, PAD);
    match w {
        What::Weather => weather(ui, a),
        What::Calendar => island::day(ui, a, (a.w * 0.52).round(), 1.3),
        What::Widget(i) => computer(ui, a, *i),
        What::Player => player(ui, a),
        _ => power(ui, a),
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return ui.center(tr("Weather"), a, 15.0, 400, c.dim) };
    let mut l = a.cut_left((a.w * 0.34).round());
    a.cut_left(GAP);
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    ui.text(town, l.cut_top(30.0), 21.0, 600, c.text);
    let facts = l.cut_bottom(3.0 * 44.0);
    let mut now = l.center(l.w, 190.0);
    ui.p.text(sky_glyph(w.sky, w.day), now.cut_top(74.0), Ui::style(56.0, 400, c.text, Align::Left));
    ui.text(&degrees(st, w.temp), now.cut_top(84.0), 70.0, 600, c.text);
    ui.text(widgets::sky_name(w.sky), now.cut_top(28.0), 17.0, 400, c.dim);
    let facts = [(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))), (tr("Humidity"), percent(w.humidity.round()))]
        .into_iter()
        .zip((0..3).map(|i| rect(facts.x, facts.y + i as f32 * 44.0, facts.w, 44.0)));
    for ((name, v), r) in facts {
        ui.p.fill(rect(r.x, r.y, r.w, 1.0), 0.5, c.track);
        ui.text(name, r, 14.0, 400, c.dim);
        ui.right(&v, r, 15.0, 600, c.text);
    }

    let hours = a.cut_top(122.0);
    a.cut_top(14.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(10.0, 12.0).columns(8, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 18.0), 12.0, 400, c.dim);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 22.0, r.w, 32.0), Ui::style(23.0, 400, c.text, Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 58.0, r.w, 22.0), 16.0, 600, c.text);
        if *rain >= 10.0 {
            ui.center(&percent(rain.round()), rect(r.x, r.y + 81.0, r.w, 16.0), 11.5, 400, c.accent);
        }
    }
    let n = w.days.len().min(7);
    let (lo, hi) = w.days.iter().take(n).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    let (k, tall) = ((hi - lo).max(1.0), (a.h / n.max(1) as f32).min(58.0));
    for (i, (d, l, h, s)) in w.days.iter().take(n).enumerate() {
        let mut r = a.cut_top(tall);
        let name = if i == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(118.0), 15.0, if i == 0 { 600 } else { 400 }, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(40.0), Ui::style(20.0, 400, c.text, Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(46.0), 15.0, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(44.0), 15.0, 600, c.text);
        let b = rect(r.x + 14.0, r.cy() - 3.5, r.w - 20.0, 7.0);
        ui.p.fill(b, 3.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(7.0), 7.0), 3.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}

fn computer(ui: &mut Ui, mut a: Rect, on: Island) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let free = s.disks.first().map_or(String::new(), |d| tr("{} free").replace("{}", &bytes(d.free)));
    let memory = format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total));
    let name = |i| match i {
        Island::Cpu => tr("Processor"),
        Island::Memory => tr("Memory"),
        _ => tr("Disk"),
    };
    // The three of the widget, each of which shows its own part below.
    for (r, (i, v)) in a.cut_top(112.0).columns(3, 14.0).into_iter().zip(crate::desk::loads(st)) {
        let here = i == on;
        ui.p.fill(r, 20.0, if here { c.accent.alpha(0.22) } else { c.card });
        ui.spot(r, name(i), 20.0, Act::Open(What::Widget(i))).role = Role::Radio(here);
        let mut q = r.inset(20.0, 0.0);
        let ring = q.cut_left(68.0);
        ui.p.ring(ring.cx(), ring.cy(), 30.0, 8.0, v, load_color(&c, v), c.track);
        q.cut_left(18.0);
        let sub = match i {
            Island::Cpu => "",
            Island::Memory => &memory,
            _ => &free,
        };
        let up = if sub.is_empty() { 28.0 } else { 38.0 };
        ui.text(name(i), rect(q.x, q.cy() - up, q.w, 20.0), 14.0, 400, c.dim);
        ui.text(&percent((v * 100.0).round()), rect(q.x, q.cy() - up + 19.0, q.w, 36.0), 28.0, 600, c.text);
        ui.text(sub, rect(q.x, q.cy() + 19.0, q.w, 18.0), 12.5, 400, c.dim);
    }
    a.cut_top(22.0);
    if on == Island::Disk {
        let foot = a.cut_bottom(42.0);
        ui.button(rect(foot.x, foot.y, 220.0, foot.h), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        for d in &s.disks {
            let r = a.cut_top(88.0).inset(0.0, 5.0);
            if r.bottom() > foot.y {
                break;
            }
            ui.card(r);
            let mut q = r.inset(20.0, 15.0);
            let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
            let mut t = q.cut_top(24.0);
            let busy = tr("{} active").replace("{}", &percent((d.busy * 100.0).round()));
            ui.right(&format!("{busy} · {}", tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(280.0), 14.0, 400, c.dim);
            ui.text(&name, t, 16.0, 600, c.text);
            let b = rect(q.x, q.bottom() - 10.0, q.w, 9.0);
            let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
            ui.p.fill(b, 4.5, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * v).max(9.0), b.h), 4.5, load_color(&c, v));
            ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
        }
        return;
    }
    let of_memory = on == Island::Memory;
    if !of_memory {
        let card = a.cut_left((a.w * 0.48).round());
        a.cut_left(GAP);
        ui.card(card);
        let mut h: Vec<f32> = st.cpu.iter().copied().collect();
        while h.len() < 60 {
            h.insert(0, 0.0);
        }
        ui.p.chart(card.inset(18.0, 20.0), &h, 2.6, load_color(&c, s.cpu), true);
    }
    ui.text(if of_memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 14.0, 600, c.dim);
    a.cut_top(4.0);
    let tall = (a.h / 6.0).min(50.0);
    let most = st.top.iter().map(|p| p.memory).max().unwrap_or(1).max(1) as f32;
    for p in st.top.iter().take(6) {
        let mut r = a.cut_top(tall);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(32.0).center(30.0, 30.0));
        r.cut_left(14.0);
        ui.right(&if of_memory { bytes(p.memory) } else { widgets::share(p.cpu) }, r.cut_right(90.0), 15.0, 600, c.text);
        if of_memory {
            // There is no history of it, but there is room to compare.
            let b = r.cut_right(r.w * 0.58);
            let b = rect(b.x, b.cy() - 3.5, b.w, 7.0);
            ui.p.fill(b, 3.5, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * p.memory as f32 / most).max(7.0), 7.0), 3.5, c.accent);
            r.cut_right(14.0);
        }
        ui.text(&st.app_name(&p.exe), r, 15.0, 400, c.text);
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if let Some(b) = &st.battery {
        let l = a.cut_left((a.w * 0.42).round());
        a.cut_left(GAP);
        let q = (l.w.min(l.h - 70.0) / 2.0 - 12.0).min(130.0);
        let (x, y) = (l.cx(), l.cy() - 24.0);
        let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
        ui.p.ring(x, y, q, 18.0, b.percent as f32 / 100.0, col, c.track);
        ui.center(&percent(b.percent), rect(x - q, y - 36.0, q * 2.0, 72.0), 54.0, 600, c.text);
        let says = match b.minutes {
            _ if b.charging => tr("Charging").to_string(),
            _ if b.plugged => tr("Plugged in").to_string(),
            Some(m) => tr("{} left").replace("{}", &span(m as i64 * 60)),
            None => tr("On battery").to_string(),
        };
        ui.center(&says, rect(l.x, y + q + 24.0, l.w, 26.0), 17.0, 400, c.dim);
    }
    let foot = a.cut_bottom(44.0);
    ui.button(foot, None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
    a.cut_bottom(12.0);
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(30.0), 15.0, 600, c.dim);
        a.cut_top(4.0);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (quick::mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(46.0), &items);
        a.cut_top(20.0);
    }
    ui.text(tr("Plan"), a.cut_top(30.0), 15.0, 600, c.dim);
    a.cut_top(2.0);
    for p in &st.plans {
        if a.h < 48.0 {
            break;
        }
        quick::choice(ui, a.cut_top(52.0).inset(0.0, 3.0), &p.name, p.active, Act::Plan(p.id));
    }
}

fn player(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else {
        ui.p.icon(g::HEADPHONES, rect(a.x, a.cy() - 70.0, a.w, 70.0), 54.0, c.faint);
        return ui.center(tr("Nothing is playing"), rect(a.x, a.cy() + 16.0, a.w, 28.0), 18.0, 400, c.dim);
    };
    let tint = music_color(st, &c);
    let whole = ui.p.area();
    ui.p.fill_gradient(whole, 24.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.05))], false);
    let side = a.h.min((a.w * 0.44).round());
    let cover = a.cut_left(side).center(side, side);
    a.cut_left(GAP + 4.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 20.0, 1.0),
        None => {
            ui.p.fill(cover, 20.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(96.0, 96.0));
        }
    }
    if let Some(act) = player_target(st, &t.app) {
        ui.spot(cover, tr("Open"), 20.0, act).detail = t.title.clone();
    }
    let mut a = a.center(a.w, side);
    let artist = if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist };
    ui.text(&t.title, a.cut_top(38.0), 27.0, 700, c.text);
    ui.text(artist, a.cut_top(26.0), 17.0, 400, c.dim);

    let keys = a.cut_bottom(60.0);
    a.cut_bottom(8.0);
    let times = a.cut_bottom(20.0);
    let line = a.cut_bottom(28.0);
    if t.duration > 0.0 {
        let now = t.now().min(t.duration);
        let v = (now / t.duration) as f32;
        island::wave(ui.p, line, v, tint.mix(c.text, 0.35), c.track);
        ui.text(&countdown(now as i64), times, 13.5, 600, c.dim);
        ui.right(&format!("-{}", countdown((t.duration - now) as i64)), times, 13.5, 600, c.dim);
        if t.can_seek {
            let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            (s.role, s.glow, s.value) = (Role::Slider, None, v);
        }
    }
    let m = keys.center(210.0, 60.0);
    for (at, can, glyph, label, cmd) in [(m.x + 25.0, t.can_prev, g::PREV, tr("Previous"), Cmd::Prev), (m.right() - 25.0, t.can_next, g::NEXT, tr("Next"), Cmd::Next)] {
        if can {
            let r = rect(at - 25.0, m.cy() - 25.0, 50.0, 50.0);
            ui.p.icon(glyph, r, 24.0, c.text);
            ui.spot(r, label, 25.0, Act::Media(cmd));
        }
    }
    let r = m.center(60.0, 60.0);
    ui.p.circle(r.cx(), r.cy(), 30.0, c.text);
    let ink = if c.dark { smooth_core::color::rgb(0x111114) } else { smooth_core::color::Color::WHITE };
    ui.p.icon(if t.playing { g::PAUSE } else { g::PLAY }, r, 25.0, ink);
    ui.spot(r, if t.playing { tr("Pause") } else { tr("Play") }, 30.0, Act::Media(Cmd::Toggle));
    let (l, q) = (rect(keys.x, keys.cy() - 20.0, 40.0, 40.0), rect(keys.right() - 40.0, keys.cy() - 20.0, 40.0, 40.0));
    ui.icon_button(q, volume_glyph(st), if st.sound.muted { tr("Unmute") } else { tr("Mute") }, Act::Mute);
    if t.sources > 1 {
        ui.icon_button(l, g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }

    // The words, as many lines as there is room for; the one that is sung is the second.
    if let Some(song) = st.words() {
        let n = song.lines.partition_point(|l| l.0 <= t.now());
        a.cut_top(10.0);
        let rows = ((a.h - 40.0) / 30.0).floor().clamp(1.0, 6.0) as usize;
        let mut w = a.center(a.w, 40.0 + rows as f32 * 30.0);
        for i in 0..=rows {
            let words = (n + i).checked_sub(2).and_then(|k| song.lines.get(k)).map_or("", |l| l.1.as_str());
            let (h, size, weight, col) = if i == 1 { (40.0, 21.0, 600, tint.mix(c.text, 0.55)) } else { (30.0, 15.5, 400, c.faint) };
            ui.text(words, w.cut_top(h), size, weight, col);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_takes_half_the_screen_and_never_more_than_there_is() {
        let of = |w, h| size(Ctx { apps: 0, monitor: 0, w, h });
        for (w, h) in [(1280.0, 720.0), (1536.0, 960.0), (1920.0, 1080.0), (2560.0, 1440.0), (1080.0, 1920.0), (700.0, 500.0)] {
            let (a, b) = of(w, h);
            assert!(a <= w - 24.0 && b <= h - 120.0, "{a}x{b} on {w}x{h}");
        }
        let (a, b) = of(1536.0, 960.0);
        assert!(a / 1536.0 > 0.5 && b / 960.0 > 0.5);
    }
}
