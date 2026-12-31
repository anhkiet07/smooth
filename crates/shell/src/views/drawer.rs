//! The switches as a panel pulled down from the upper right corner.
use super::bar::{battery_colors, battery_glyph, music_color, net_glyph, volume_glyph};
use super::home::transport_keys;
use super::island::{column, cover};
use super::quick::{background, brightness, mode_name, small, tray_height, wide};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::{percent, span, tr};
use smooth_core::{rect, Rect};
use smooth_platform::media::Cmd;
use std::rc::Rc;

const PAD: f32 = 16.0;
const GAP: f32 = 8.0;
const HEAD: f32 = 34.0;
const TILE: f32 = 62.0;
const TALL: f32 = 148.0;
/// What it is held by, at its lower edge.
pub const GRIP: f32 = 24.0;
/// As wide as the pages behind it.
pub fn size(st: &State) -> (f32, f32) {
    let icons = tray_height(st);
    (384.0, PAD + HEAD + GAP + 2.0 * TILE + GAP + GAP + TILE + GAP + TALL + if icons > 0.0 { GAP + icons } else { 0.0 } + GRIP)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let whole = ui.p.area();
    let mut a = rect(PAD, PAD, whole.w - 2.0 * PAD, whole.h - PAD);

    let mut head = a.cut_top(HEAD);
    a.cut_top(GAP);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    head.cut_left(4.0);
    match &st.battery {
        Some(b) => {
            let (glyph, number) = battery_colors(&c, b);
            let left = b.minutes.map(|m| format!(" · {}", span(m as i64 * 60))).unwrap_or_default();
            let label = percent(b.percent) + &left;
            let w = (ui.p.measure(&label, 13.0, 600) + 40.0).min(head.w);
            ui.spot(rect(head.x - 4.0, head.y + 2.0, w, head.h - 4.0), tr("Power"), 12.0, Act::Open(What::Quick(Quick::Power)));
            ui.p.icon(battery_glyph(b), head.cut_left(24.0), 18.0, glyph);
            head.cut_left(6.0);
            ui.text(&label, head, 13.0, 600, number);
        }
        None => ui.text(tr("Quick settings"), head, 15.0, 600, c.text),
    }

    let [mut left, right] = a.cut_top(2.0 * TILE + GAP).columns(2, GAP)[..] else { return };
    a.cut_top(GAP);
    network(ui, left.cut_top(TILE));
    left.cut_top(GAP);
    bluetooth(ui, left);
    if st.track.is_some() {
        player(ui, right);
    } else {
        power(ui, right);
    }

    let row = a.cut_top(TILE).columns(2, GAP);
    a.cut_top(GAP);
    let quiet = st.cfg.alerts.do_not_disturb;
    wide(ui, row[0], g::MOON, tr("Quiet"), if quiet { tr("On") } else { tr("Off") }, quiet, Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true)), None);
    sound(ui, row[1]);

    let [bars, keys] = a.cut_top(TALL).columns(2, GAP)[..] else { return };
    let bars = bars.columns(2, GAP);
    match brightness(st, ui.ctx) {
        Some(s) => column(ui, bars[0], s.level, g::SUN, tr("Brightness"), Slide::Brightness(s.monitor)),
        None => {
            let on = st.timer.as_ref().is_some_and(|t| t.focus);
            small(ui, bars[0], g::FOCUS, tr("Focus"), Some(on), if on { Act::TimerStop } else { Act::Focus });
        }
    }
    column(ui, bars[1], if st.sound.muted { 0.0 } else { st.sound.volume }, volume_glyph(st), tr("Volume"), Slide::Volume);
    shortcuts(ui, keys);
    a.cut_top(GAP);
    background(ui, a.cut_top(tray_height(st)));

    let grip = rect(whole.x, whole.bottom() - GRIP, whole.w, GRIP);
    ui.p.fill(grip.center(44.0, 4.0), 2.0, c.faint);
    ui.spot(grip, tr("Close"), 0.0, Act::Grip).glow = None;
}

fn more(q: Quick) -> Option<Act> {
    Some(Act::Open(What::Quick(q)))
}
pub(super) fn network(ui: &mut Ui, r: Rect) {
    let n = &ui.st.net;
    let glyph = net_glyph(ui.st);
    let on = n.wifi.unwrap_or(n.online);
    let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    match n.wifi {
        Some(_) => wide(ui, r, glyph, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), more(Quick::Wifi)),
        None => wide(ui, r, glyph, tr("Network"), name, on, Act::Url("ms-settings:network".into()), None),
    }
}
pub(super) fn bluetooth(ui: &mut Ui, r: Rect) {
    let n = &ui.st.net;
    let on = n.bluetooth.unwrap_or(false);
    let sub = match n.devices.iter().find(|d| d.connected) {
        _ if n.bluetooth.is_none() => tr("Not available"),
        _ if !on => tr("Off"),
        Some(d) => &d.name,
        None => tr("On"),
    };
    wide(ui, r, g::BLUETOOTH, "Bluetooth", sub, on, Act::Bluetooth(!on), n.bluetooth.and(more(Quick::Bluetooth)));
}
pub(super) fn sound(ui: &mut Ui, r: Rect) {
    let s = &ui.st.sound;
    let out = s.devices.iter().find(|d| d.id == s.device);
    let glyph = if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
    wide(ui, r, glyph, tr("Sound"), out.map_or(tr("No output"), |d| &d.name), !s.muted && out.is_some(), Act::Mute, more(Quick::Sound));
}

fn player(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st, &c);
    ui.p.fill_gradient(r, 20.0, &[(0.0, tint.alpha(0.34)), (1.0, tint.alpha(0.12))], false);
    let mut a = r.inset(12.0, 12.0);
    let mut top = a.cut_top(48.0);
    cover(ui, top.cut_left(48.0), 11.0);
    top.cut_left(10.0);
    ui.text(&t.title, rect(top.x, top.y + 5.0, top.w, 20.0), 13.5, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(top.x, top.y + 25.0, top.w, 18.0), 12.0, 400, c.dim);
    let keys = a.cut_bottom(38.0);
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
}
/// In the place of the player while nothing plays.
fn power(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 20.0, c.card);
    let plan = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
    let q = rect(r.x, r.y + 12.0, r.w, 66.0);
    match &st.battery {
        Some(b) => {
            let (col, _) = battery_colors(&c, b);
            ui.p.ring(q.cx(), q.cy(), 27.0, 6.0, b.percent as f32 / 100.0, col, c.track);
            ui.center(&b.percent.to_string(), q, 15.0, 600, c.text);
        }
        None => ui.p.icon(g::SPEED, q, 30.0, c.accent),
    }
    ui.center(tr("Power"), rect(r.x + 8.0, r.bottom() - 48.0, r.w - 16.0, 18.0), 13.0, 600, c.text);
    ui.center(plan, rect(r.x + 8.0, r.bottom() - 30.0, r.w - 16.0, 16.0), 11.5, 400, c.dim);
    ui.spot(r, &format!("{}: {plan}", tr("Power")), 20.0, Act::Open(What::Quick(Quick::Power)));
}

fn shortcuts(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let dark = c.dark;
    let theme = if dark { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
    let keys: [(char, &str, Act); 6] = [
        (g::CAMERA, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
        (g::PICKER, tr("Colour picker"), Act::ColorPicker),
        (g::BRUSH, if dark { tr("Dark") } else { tr("Light") }, Act::Set(Rc::new(move |c| c.look.theme = theme))),
        (g::NIGHT, tr("Night light"), Act::Url("ms-settings:nightlight".into())),
        (g::CAST, tr("Cast"), Act::Url("ms-settings-connectabledevices:devicediscovery".into())),
        (g::ACCESS, tr("Accessibility"), Act::Url("ms-settings:easeofaccess".into())),
    ];
    let mut a = r;
    let tall = (r.h - GAP) / 2.0;
    let mut keys = keys.into_iter();
    for _ in 0..2 {
        for q in a.cut_top(tall).columns(3, GAP) {
            let Some((glyph, label, act)) = keys.next() else { return };
            ui.p.fill(q, 18.0, c.card);
            ui.p.icon(glyph, q, 18.0, c.text);
            ui.spot(q, label, 18.0, act).tip = Some(label.into());
        }
        a.cut_top(GAP);
    }
}
