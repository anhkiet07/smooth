//! A small robot that looks in at the pill now and then. Drawn here, moved by the compositor.
use crate::state::Mood;
use crate::ui::g;
use smooth_compose::painter::{Painter, TextStyle};
use smooth_compose::parts::{Moves, Track};
use smooth_compose::Align;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::rect;

/// It is drawn in this space, however large it is in the end.
pub const SIZE: (f32, f32) = (44.0, 38.0);
/// How long it stays, in seconds.
pub const STAY: f32 = 7.0;
/// Where its eyes are.
pub const EYES: [(f32, f32); 2] = [(16.5, 21.0), (27.5, 21.0)];
const PINK: Color = rgb(0xff7aa8);

/// Its moods, one after another.
pub fn moods(night: bool, low: bool) -> &'static [Mood] {
    match (low, night) {
        (true, _) => &[Mood::Hungry, Mood::Curious],
        (_, true) => &[Mood::Sleepy, Mood::Curious, Mood::Sleepy, Mood::Love],
        _ => &[Mood::Curious, Mood::Happy, Mood::Wink, Mood::Love, Mood::Surprised],
    }
}

pub fn body(p: &mut Painter, c: &Palette, mood: Mood) {
    let shell = |p: &Painter, r| p.fill_gradient(r, 11.0, &[(0.0, rgb(0xffffff)), (1.0, rgb(0xbfc8dc))], false);
    p.fill(rect(21.2, 4.0, 1.6, 6.0), 0.8, rgb(0xbfc8dc));
    p.circle(22.0, 4.0, 2.6, if mood == Mood::Hungry { c.bad } else { c.accent });
    for x in [1.5, 37.5] {
        p.fill(rect(x, 16.5, 5.0, 10.0), 2.5, rgb(0x97a3bd));
    }
    shell(p, rect(4.0, 8.5, 36.0, 27.0));
    p.fill(rect(7.5, 12.5, 29.0, 19.0), 8.0, rgb(0x10141f));
    let smile = |p: &Painter| p.arc(22.0, 24.6, 2.6, 1.4, 0.32, 0.68, rgb(0xe8edf8));
    match mood {
        Mood::Surprised => p.circle(22.0, 28.0, 1.5, rgb(0xe8edf8)),
        Mood::Hungry => p.arc(22.0, 30.2, 2.6, 1.4, -0.18, 0.18, rgb(0xe8edf8)),
        Mood::Sleepy => {}
        Mood::Thinking => p.fill(rect(20.0, 27.4, 4.0, 1.4), 0.7, rgb(0xe8edf8)),
        _ => smile(p),
    }
    if matches!(mood, Mood::Happy | Mood::Wink | Mood::Love | Mood::Sleepy) {
        for x in [12.0, 32.0] {
            p.circle(x, 26.8, 1.8, PINK.alpha(0.75));
        }
    }
}

/// One of its eyes, the left one first.
pub fn eye(p: &mut Painter, c: &Palette, mood: Mood, i: usize) {
    let (x, y) = EYES[i];
    match mood {
        Mood::Happy => return p.arc(x, y + 1.8, 3.2, 2.2, -0.24, 0.24, c.accent),
        Mood::Wink if i == 1 => return p.arc(x, y + 1.8, 3.2, 2.2, -0.24, 0.24, c.accent),
        Mood::Sleepy => return p.arc(x, y - 1.5, 3.2, 2.0, 0.27, 0.73, c.accent),
        Mood::Love => return p.icon(g::HEART, rect(x - 6.0, y - 6.0, 12.0, 12.0), 9.5, PINK),
        Mood::Surprised => p.circle(x, y, 4.0, c.accent),
        Mood::Hungry => p.fill(rect(x - 2.6, y - 2.5, 5.2, 6.0), 2.6, c.warn),
        _ => p.fill(rect(x - 2.7, y - 4.2, 5.4, 8.4), 2.7, c.accent),
    }
    p.circle(x + 0.9, y - 1.7, 1.1, Color::WHITE);
}

/// What rises from its head, if anything does.
pub fn thought(p: &mut Painter, mood: Mood) {
    let r = rect(34.0, 3.0, 10.0, 10.0);
    match mood {
        Mood::Love => p.icon(g::HEART, r, 7.0, PINK),
        Mood::Thinking => {
            for (i, q) in [1.3, 1.7, 2.1].into_iter().enumerate() {
                p.circle(35.0 + i as f32 * 3.6, 6.5 - i as f32 * 1.4, q, Color::WHITE);
            }
        }
        Mood::Sleepy => p.text("z", r, TextStyle { size: 10.0, weight: 700, color: Color::WHITE, align: Align::Center, wrap: false }),
        _ => {}
    }
}

/// What it does while it is there: moments in seconds, lengths in its own space.
pub fn moves(mood: Mood) -> Moves {
    let mut m = Moves { secs: STAY, ..Default::default() };
    let blinks = |at: &[f32]| at.iter().flat_map(|t| [(t - 0.09, 1.0), (*t, 0.08), (t + 0.13, 1.0)]).collect::<Vec<_>>();
    match mood {
        Mood::Curious => {
            m.look = vec![(1.2, 0.0), (1.5, -3.0), (2.7, -3.0), (3.0, 3.0), (4.4, 3.0), (4.7, 0.0)];
            m.tilt = vec![(1.2, 0.0), (1.6, -7.0), (2.7, -7.0), (3.2, 7.0), (4.4, 7.0), (4.9, 0.0)];
            m.lids = [blinks(&[0.8, 2.85, 5.2, 5.5]), blinks(&[0.8, 2.85, 5.2, 5.5])];
        }
        Mood::Happy => {
            m.hop = [0.8, 1.3, 3.6, 4.1].iter().flat_map(|t| [(t - 0.05, 0.0), (t + 0.18, -3.0), (t + 0.4, 0.0)]).collect();
            m.tilt = vec![(1.9, 0.0), (2.2, -6.0), (2.6, 6.0), (3.0, -6.0), (3.4, 0.0)];
        }
        Mood::Wink => {
            m.tilt = vec![(1.0, 0.0), (1.4, 9.0), (3.4, 9.0), (3.8, 0.0)];
            m.lids = [blinks(&[4.4, 5.8]), vec![]];
        }
        Mood::Love => {
            let beat: Vec<_> = [0.9, 1.9, 2.9, 3.9, 4.9].iter().flat_map(|t| [(*t, 1.0), (t + 0.15, 1.3), (t + 0.4, 1.0)]).collect();
            m.lids = [beat.clone(), beat];
            m.tilt = vec![(0.8, 0.0), (1.8, -5.0), (3.4, 5.0), (5.0, -5.0), (6.2, 0.0)];
            (m.rise, m.shine) = rising();
        }
        Mood::Surprised => {
            m.hop = vec![(0.6, 0.0), (0.75, -3.0), (1.0, 0.0)];
            m.look = vec![(2.0, 0.0), (2.2, -2.5), (3.0, -2.5), (3.2, 2.5), (4.0, 2.5), (4.2, 0.0)];
            m.lids = [blinks(&[1.6, 1.9, 4.8]), blinks(&[1.6, 1.9, 4.8])];
        }
        Mood::Sleepy => {
            m.tilt = vec![(0.6, 0.0), (2.6, 8.0), (3.0, 2.0), (5.0, 9.0), (5.4, 0.0)];
            (m.rise, m.shine) = rising();
        }
        Mood::Thinking => {
            m.again = true;
            m.look = vec![(0.8, 0.0), (1.2, 2.6), (3.0, 2.6), (3.5, -2.6), (5.4, -2.6), (5.9, 0.0)];
            m.tilt = vec![(0.8, 0.0), (1.4, 5.0), (3.0, 5.0), (3.8, -5.0), (5.4, -5.0), (6.2, 0.0)];
            m.lids = [blinks(&[2.1, 4.4, 6.5]), blinks(&[2.1, 4.4, 6.5])];
            (m.rise, m.shine) = rising();
        }
        Mood::Hungry => {
            m.look = vec![(1.0, 0.0), (1.6, -2.0), (3.0, -2.0), (3.6, 2.0), (5.0, 2.0), (5.6, 0.0)];
            m.lids = [blinks(&[0.8, 3.3, 5.8]), blinks(&[0.8, 3.3, 5.8])];
        }
    }
    m
}
/// Twice something comes up and fades.
fn rising() -> (Track, Track) {
    let twice = |a: [(f32, f32); 4]| [0.8, 3.6].iter().flat_map(|t| a.map(|(x, v)| (t + x, v))).collect();
    (twice([(0.0, 5.0), (0.6, 2.0), (1.8, -1.0), (2.4, -3.0)]), twice([(0.0, 0.0), (0.6, 1.0), (1.8, 1.0), (2.4, 0.0)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_only_does_what_fits_into_its_visit() {
        for mood in [Mood::Curious, Mood::Happy, Mood::Wink, Mood::Love, Mood::Surprised, Mood::Sleepy, Mood::Hungry, Mood::Thinking] {
            let m = moves(mood);
            for track in m.lids.iter().chain([&m.look, &m.hop, &m.tilt, &m.rise, &m.shine]) {
                assert!(track.windows(2).all(|w| w[0].0 < w[1].0), "{mood:?} goes back in time: {track:?}");
                assert!(track.iter().all(|t| t.0 > 0.0 && t.0 < STAY), "{mood:?}");
            }
            // It ends as it began, or it would jump.
            assert!(m.lids.iter().all(|l| l.last().is_none_or(|t| t.1 == 1.0)));
            assert!([&m.look, &m.hop, &m.tilt, &m.shine].iter().all(|t| t.last().is_none_or(|t| t.1 == 0.0)), "{mood:?}");
        }
    }
    #[test]
    fn its_mood_follows_the_day() {
        assert!(moods(true, false).contains(&Mood::Sleepy) && !moods(false, false).contains(&Mood::Sleepy));
        assert_eq!(moods(true, true)[0], Mood::Hungry);
    }
}
