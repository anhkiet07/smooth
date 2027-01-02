//! The groups on the desktop as stacks of icons at the right edge: a click spreads one over the wallpaper, another gathers it.
use crate::layout::{strip, MARGIN};
use crate::state::{Act, Menu, State, What};
use crate::ui::{g, letter};
use smooth_compose::{Align, Bitmap, Gfx, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::config::Edge;
use smooth_core::lens::soften;
use smooth_core::{rect, Rect};
use smooth_platform::desk::{Face, Sprite};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use windows::core::Result;

/// The place of one icon with its name.
const CELL: (f32, f32) = (92.0, 100.0);
const ICON: f32 = 54.0;
/// How far from the edges of the screen they begin.
const RIGHT: f32 = 14.0;
const TOP: f32 = 26.0;
/// How many stand next to each other when a stack is spread, so that the clock stays free.
const ACROSS: usize = 4;
const TIME: Duration = Duration::from_millis(380);

/// What is in a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Thing {
    Stack(u32),
    /// An app or a file of this group.
    Item(u32, String),
    /// There are more in this group than fit on the screen.
    More(u32),
}

/// Everything in its place on the screen, in units. `open` is the stack that is spread.
pub fn places(st: &State, screen: (f32, f32), open: Option<u32>) -> Vec<(Thing, Rect)> {
    let foot = if st.cfg.bar.edge == Edge::Bottom { strip(st) } else { MARGIN };
    let down = (((screen.1 - TOP - foot) / CELL.1) as usize).max(1);
    let groups = st.groups();
    // Columns count from the right.
    let cell = |col: usize, row: usize| rect(screen.0 - RIGHT - (col + 1) as f32 * CELL.0, TOP + row as f32 * CELL.1, CELL.0, CELL.1);
    let mut v: Vec<_> = groups.iter().enumerate().map(|(i, g)| (Thing::Stack(g.id), cell(i / down, i % down))).collect();
    if let Some((i, g)) = groups.iter().enumerate().find(|g| Some(g.1.id) == open) {
        let from = groups.len().div_ceil(down);
        let fit = down * ACROSS;
        let n = g.apps.len().min(fit);
        let rows = n.div_ceil(ACROSS);
        // Beside its stack, or higher when there is no room below.
        let row = (i % down).min(down - rows.min(down));
        for (k, a) in g.apps.iter().take(n).enumerate() {
            let what = if k + 1 == fit && g.apps.len() > fit { Thing::More(g.id) } else { Thing::Item(g.id, a.clone()) };
            v.push((what, cell(from + k % ACROSS, row + k / ACROSS)));
        }
    }
    v
}
/// Where the stack is.
pub fn stack_at(st: &State, screen: (f32, f32), id: u32) -> Option<Rect> {
    places(st, screen, None).into_iter().find(|p| p.0 == Thing::Stack(id)).map(|p| p.1)
}
/// What a click at this point of the screen does, and on which place.
pub fn hit(st: &State, screen: (f32, f32), x: f32, y: f32, right: bool) -> Option<(Act, Rect)> {
    let (what, r) = places(st, screen, st.stack).into_iter().find(|p| p.1.contains(x, y))?;
    let act = match what {
        Thing::Stack(id) if right => Act::Open(What::Menu(Menu::Group(id, None))),
        Thing::Stack(id) => Act::Stack(id),
        Thing::Item(id, app) if right => Act::Open(What::Menu(Menu::Group(id, Some(app)))),
        Thing::Item(_, app) => Act::App(app),
        Thing::More(id) => Act::Toggle(What::Group(id)),
    };
    Some((act, r))
}

/// An app by its name, which stands there until the icon has come.
type Seen = (String, Option<Rc<Bitmap>>);
/// What a place shows. It keeps the icons, so that no other can be at the same address.
struct Look {
    what: Thing,
    spread: bool,
    name: String,
    /// The apps that are seen in it, and how many there are.
    apps: (Vec<Seen>, usize),
}
impl PartialEq for Look {
    fn eq(&self, o: &Look) -> bool {
        let icon = |a: &Option<Rc<Bitmap>>, b: &Option<Rc<Bitmap>>| match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let apps = |a: &Look, b: &Look| a.apps.0.len() == b.apps.0.len() && a.apps.0.iter().zip(&b.apps.0).all(|(a, b)| a.0 == b.0 && icon(&a.1, &b.1));
        (&self.what, self.spread, &self.name, self.apps.1) == (&o.what, o.spread, &o.name, o.apps.1) && apps(self, o)
    }
}
impl Look {
    fn of(st: &State, what: &Thing) -> Look {
        let app = |id: &String| (st.app_name(id), icon(st, id));
        let spread = matches!(what, Thing::Stack(id) if st.stack == Some(*id));
        let (name, apps) = match what {
            Thing::Item(_, id) => (st.app_name(id), (vec![app(id)], 1)),
            Thing::Stack(id) | Thing::More(id) => st.group(*id).map_or_else(Default::default, |g| {
                let n = if matches!(what, Thing::Stack(_)) && !spread { 3 } else { 0 };
                (st.group_name(&g).to_string(), (g.apps.iter().take(n).map(app).collect(), g.apps.len()))
            }),
        };
        Look { what: what.clone(), spread, name, apps }
    }
}
/// The pictures of the last time, as most of them stay what they are. Empty it when colors or letters change.
#[derive(Default)]
pub struct Drawn {
    all: Vec<(Look, Arc<Vec<u8>>)>,
    /// What stands where on the desktop now, with which picture, and for which screen that is.
    stands: Vec<(Rect, Arc<Vec<u8>>)>,
    screen: ((i32, i32, i32, i32), f32),
}
impl Drawn {
    /// The pictures of these places, in the same order. Only new ones are drawn, and all of them in one go.
    fn pictures(&mut self, gfx: &Gfx, st: &State, things: &[&Thing], size: (u32, u32), scale: f32) -> Result<Vec<Arc<Vec<u8>>>> {
        /// A picture as wide as all of them might be too wide for the device.
        const ROW: usize = 16;
        let looks: Vec<Look> = things.iter().map(|t| Look::of(st, t)).collect();
        let new: Vec<&Look> = looks.iter().filter(|l| !self.all.iter().any(|d| d.0 == **l)).collect();
        let mut made = vec![];
        for some in new.chunks(ROW) {
            let wide = size.0 as usize * some.len();
            let px = gfx.offscreen(wide as u32, size.1, scale, |p| {
                for (i, l) in some.iter().enumerate() {
                    draw(p, st, &l.what, st.stack, rect((i as u32 * size.0) as f32 / scale, 0.0, size.0 as f32 / scale, size.1 as f32 / scale));
                }
            })?;
            for i in 0..some.len() {
                let (from, n) = (i * size.0 as usize * 4, size.0 as usize * 4);
                let one = px.chunks_exact(wide * 4).flat_map(|row| &row[from..from + n]).copied().collect();
                made.push(Arc::new(lit(one, size, scale)));
            }
        }
        let mut made = made.into_iter();
        let mut all = vec![];
        for l in looks {
            let px = match self.all.iter().find(|d| d.0 == l) {
                Some(d) => d.1.clone(),
                None => made.next().unwrap_or_default(),
            };
            all.push((l, px));
        }
        self.all = all;
        Ok(self.all.iter().map(|d| d.1.clone()).collect())
    }
}

/// Their window, or nothing when it would stay as it is. `was`: the stack that was spread until now; then everything moves to its new place.
pub fn face(gfx: &Gfx, st: &State, drawn: &mut Drawn, screen: (i32, i32, i32, i32), scale: f32, was: Option<Option<u32>>) -> Result<Option<Face>> {
    let units = (screen.2 as f32 / scale, screen.3 as f32 / scale);
    let now = places(st, units, st.stack);
    let gone = was.filter(|w| *w != st.stack).flatten();
    let before = gone.map_or(vec![], |_| places(st, units, gone));
    let all = || now.iter().chain(&before);
    let (x, y) = all().fold((units.0, units.1), |a, p| (a.0.min(p.1.x), a.1.min(p.1.y)));
    let (right, low) = all().fold((0.0f32, 0.0f32), |a, p| (a.0.max(p.1.right()), a.1.max(p.1.bottom())));
    let px = |v: f32| (v * scale).round();
    let at = (px(x), px(y));
    let here = |r: Rect| (px(r.x) - at.0, px(r.y) - at.1);
    let home = |id: u32| now.iter().find(|p| p.0 == Thing::Stack(id)).map(|p| here(p.1));
    let size = (px(CELL.0) as u32, px(CELL.1) as u32);
    if drawn.screen != (screen, scale) {
        *drawn = Drawn { screen: (screen, scale), ..Default::default() };
    }
    let things: Vec<&Thing> = now.iter().chain(&before).map(|p| &p.0).collect();
    let pictures = drawn.pictures(gfx, st, &things, size, scale)?;
    let stands: Vec<_> = now.iter().map(|p| p.1).zip(pictures.iter().cloned()).collect();
    let same = stands.len() == drawn.stands.len() && stands.iter().zip(&drawn.stands).all(|(a, b)| a.0 == b.0 && Arc::ptr_eq(&a.1, &b.1));
    // While something leaves, the window is larger than what stays needs.
    drawn.stands = if before.is_empty() { stands } else { vec![] };
    if same && was.is_none() {
        return Ok(None);
    }
    let mut sprites = vec![];
    let mut add = |i: usize, from, to, seen, wait| sprites.push(Sprite { px: pictures[i].clone(), size: (size.0 as usize, size.1 as usize), from, to, seen, wait });
    let moves = was.is_some();
    // The last one is nearest to the eye: what moves comes out from under the stacks.
    let inner = |p: &(usize, &(Thing, Rect))| !matches!(p.1 .0, Thing::Stack(_));
    for (i, (n, (what, r))) in before.iter().enumerate().filter(inner).enumerate() {
        let (Thing::Item(id, _) | Thing::More(id) | Thing::Stack(id)) = what;
        add(now.len() + n, here(*r), home(*id).unwrap_or(here(*r)), (1.0, 0.0), i as f32 * 0.015);
    }
    for (i, (n, (what, r))) in now.iter().enumerate().filter(inner).enumerate() {
        let (Thing::Item(id, _) | Thing::More(id) | Thing::Stack(id)) = what;
        let from = if moves { home(*id) } else { None };
        add(n, from.unwrap_or(here(*r)), here(*r), (if moves { 0.0 } else { 1.0 }, 1.0), i as f32 * 0.025);
    }
    for (n, (_, r)) in now.iter().enumerate().filter(|p| !inner(p)) {
        add(n, here(*r), here(*r), (1.0, 1.0), 0.0);
    }
    let extent = ((px(right) - at.0).max(1.0) as usize, (px(low) - at.1).max(1.0) as usize);
    let time = if moves { TIME } else { Duration::ZERO };
    Ok(Some(Face { at: (screen.0 + at.0 as i32, screen.1 + at.1 as i32), size: extent, screen, parts: Arc::default(), ink: None, sprites, time }))
}

/// Puts a soft shadow under what is drawn, as it stands on any wallpaper, and makes all of its place take clicks:
/// Windows lets them through where there is nothing at all.
fn lit(mut px: Vec<u8>, (w, h): (u32, u32), scale: f32) -> Vec<u8> {
    let mut m: Vec<f32> = px.as_chunks::<4>().0.iter().map(|p| p[3] as f32 / 255.0).collect();
    soften(&mut m, w as usize, h as usize, (1.6 * scale).round() as usize);
    let down = scale.round() as usize * w as usize;
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let under = i.checked_sub(down).map_or(0.0, |j| (m[j] * 0.85).min(0.6));
        let a = p[3] as f32;
        p[3] = (a + (255.0 - a) * under).round().clamp(1.0, 255.0) as u8;
    }
    px
}

fn draw(p: &mut Painter, st: &State, what: &Thing, open: Option<u32>, a: Rect) {
    let icon = rect(a.cx() - ICON / 2.0, 8.0, ICON, ICON);
    let name = rect(a.x + 2.0, icon.bottom() + 4.0, a.w - 4.0, 32.0);
    match what {
        Thing::Stack(id) => {
            let Some(group) = st.group(*id) else { return };
            if open == Some(*id) {
                // Where they have come from, and go back to.
                let r = icon.inset(4.0, 4.0);
                p.fill(r, r.h / 2.0, Color::BLACK.alpha(0.35));
                p.stroke(r, r.h / 2.0, 1.5, Color::WHITE.alpha(0.5));
                p.icon(g::DOWN, r, 18.0, Color::WHITE);
            } else {
                // The first one in front, two more look out behind it.
                let n = group.apps.len().min(3);
                let s = ICON - 6.0 * (n as f32 - 1.0) - 2.0;
                for (i, app) in group.apps.iter().take(n).enumerate().rev() {
                    let by = i as f32 * 7.0;
                    picture(p, st, app, rect(icon.x + by, icon.bottom() - s - by, s, s), 1.0 - i as f32 * 0.18);
                }
            }
            label(p, st.group_name(&group), name, 600, false);
        }
        Thing::Item(_, app) => {
            picture(p, st, app, icon.inset(2.0, 2.0), 1.0);
            label(p, &st.app_name(app), name, 400, true);
        }
        Thing::More(id) => {
            let n = st.group(*id).map_or(0, |g| g.apps.len());
            let r = icon.inset(4.0, 4.0);
            p.fill(r, r.h / 2.0, Color::BLACK.alpha(0.35));
            p.stroke(r, r.h / 2.0, 1.5, Color::WHITE.alpha(0.5));
            let style = TextStyle { size: 15.0, weight: 600, align: Align::Center, color: Color::WHITE, wrap: false };
            p.text(&format!("{n}"), r, style);
        }
    }
}
fn label(p: &Painter, s: &str, r: Rect, weight: u16, two: bool) {
    let r = if two { r } else { rect(r.x, r.y, r.w, 17.0) };
    p.text(s, r, TextStyle { size: 11.5, weight, align: Align::Center, color: Color::WHITE, wrap: two });
}
fn icon(st: &State, id: &str) -> Option<Rc<Bitmap>> {
    st.icon(st.cfg.bar.icons.get(id).map_or(id, |i| i))
}
fn picture(p: &Painter, st: &State, id: &str, r: Rect, opacity: f32) {
    match icon(st, id) {
        Some(b) => p.image_fit(&b, r, opacity),
        None => letter(p, &st.pal, &st.app_name(id), r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: (f32, f32) = (1536.0, 960.0);

    /// So many groups with so many apps each.
    fn state(groups: u32, apps: usize) -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.cfg.look.desk_groups = true;
        st.cfg.look.groups = (1..=groups).map(|id| smooth_core::groups::Group { id, name: String::new(), apps: (0..apps).map(|a| format!("{id}-{a}")).collect() }).collect();
        st
    }
    #[test]
    fn stacks_go_down_the_right_edge() {
        let st = state(12, 2);
        let v = places(&st, SCREEN, None);
        assert_eq!(v.len(), 12);
        assert_eq!((v[0].1.right(), v[1].1.x), (SCREEN.0 - RIGHT, v[0].1.x));
        assert!(v.iter().all(|p| p.1.bottom() <= SCREEN.1 - strip(&st)));
        assert!(v[11].1.x < v[0].1.x, "the next column is to the left");
    }
    #[test]
    fn a_spread_stack_covers_nothing() {
        for open in 1..=12 {
            let st = state(12, 7);
            let v = places(&st, SCREEN, Some(open));
            assert_eq!(v.len(), 12 + 7);
            for (i, a) in v.iter().enumerate() {
                assert!(a.1.y >= 0.0 && a.1.bottom() <= SCREEN.1 - strip(&st));
                assert!(v[i + 1..].iter().all(|b| a.1.x >= b.1.right() || b.1.x >= a.1.right() || a.1.y >= b.1.bottom() || b.1.y >= a.1.bottom()));
            }
        }
    }
    #[test]
    fn what_does_not_fit_is_counted() {
        let st = state(1, 200);
        let v = places(&st, SCREEN, Some(1));
        assert_eq!(v.iter().filter(|p| matches!(p.0, Thing::More(_))).count(), 1);
        assert!(matches!(v.last().unwrap().0, Thing::More(1)));
        // On a tiny screen there is still something.
        assert!(!places(&st, (300.0, 100.0), Some(1)).is_empty());
    }
    #[test]
    fn a_click_spreads_or_starts() {
        let mut st = state(2, 3);
        let r = stack_at(&st, SCREEN, 2).unwrap();
        let click = |st: &State, r: Rect, right| hit(st, SCREEN, r.cx(), r.cy(), right).map(|h| h.0);
        assert!(matches!(click(&st, r, false), Some(Act::Stack(2))));
        assert!(matches!(click(&st, r, true), Some(Act::Open(What::Menu(Menu::Group(2, None))))));
        let beside = r.offset(-CELL.0, 0.0);
        assert!(click(&st, beside, false).is_none());
        st.stack = Some(2);
        assert!(matches!(click(&st, beside, false), Some(Act::App(a)) if a == "2-0"));
        assert!(matches!(click(&st, beside, true), Some(Act::Open(What::Menu(Menu::Group(2, Some(a))))) if a == "2-0"));
    }
    #[test]
    fn a_picture_is_new_only_when_it_looks_different() {
        let mut st = state(2, 5);
        let look = |st: &State, id| Look::of(st, &Thing::Stack(id));
        let (one, two) = (look(&st, 1), look(&st, 2));
        // An app that is not among the three that look out does not matter.
        st.icons.borrow_mut().insert("1-4".into(), Some(Bitmap::new(1, 1, vec![0; 4])));
        assert!(one == look(&st, 1));
        st.icons.borrow_mut().insert("1-0".into(), Some(Bitmap::new(1, 1, vec![0; 4])));
        assert!(one != look(&st, 1) && two == look(&st, 2));
        // Another picture of the same app.
        let one = look(&st, 1);
        st.icons.borrow_mut().insert("1-0".into(), Some(Bitmap::new(1, 1, vec![0; 4])));
        assert!(one != look(&st, 1));
        st.stack = Some(2);
        assert!(two != look(&st, 2));
    }
    #[test]
    fn every_place_takes_clicks() {
        let px = lit(vec![0; 16 * 16 * 4], (16, 16), 1.0);
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[3] == 1));
    }
}
