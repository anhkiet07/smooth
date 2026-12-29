//! The day and the time in glass letters on the wallpaper.
use crate::state::State;
use smooth_compose::{Align, Gfx, TextStyle};
use smooth_core::color::Color;
use smooth_core::date::{minutes, Date};
use smooth_core::lens::{soften, Cut};
use smooth_core::{i18n, rect, Rect};
use smooth_platform::desk::Face;
use windows::core::Result;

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
        (part(&day, rect(0.0, 14.0, WIDTH, 40.0), 28.0, 600, 0.0)?, Cut { bezel: px(1.6), depth: px(1.5), line: px(0.6), milk: 0.74, shadow: px(4.0) }),
        (part(time, rect(0.0, 38.0, WIDTH, 270.0), 208.0, 700, 2.4)?, Cut { bezel: px(9.0), depth: px(9.0), line: px(1.3), milk: 0.24, shadow: px(9.0) }),
    ];
    let at = (screen.0 + (screen.2 - w as i32) / 2, screen.1 + (screen.3 as f32 * DOWN) as i32);
    Ok(Face { at, size: (w as usize, h as usize), screen, parts })
}
