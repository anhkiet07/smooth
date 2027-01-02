//! Words written as if by hand. The compositor moves the pen; nothing is painted meanwhile.
use crate::gfx::Gfx;
use crate::glass::{fade, put, span, ui_color};
use crate::painter::Painter;
use smooth_shapes::color::Color;
use smooth_shapes::script::{Script, Stroke};
use smooth_shapes::Rect;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// The pen waits until the place for it is there.
const WAIT: f32 = 0.45;
/// How thick the line is, in the units of the script.
pub const LINE: f32 = 15.0;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Outline(ID2D1Geometry);
impl IGeometrySource2D_Impl for Outline_Impl {}
impl IGeometrySource2DInterop_Impl for Outline_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

fn outline(gfx: &Gfx, s: &Stroke, r: Rect, k: f32) -> Result<ID2D1PathGeometry1> {
    let v = |p: (f32, f32)| Vector2 { X: r.x + p.0 * k, Y: r.y + p.1 * k };
    unsafe {
        let g = gfx.factory.CreatePathGeometry()?;
        let to = g.Open()?;
        to.BeginFigure(v(s.start), D2D1_FIGURE_BEGIN_HOLLOW);
        for c in &s.curves {
            to.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(c[0]), point2: v(c[1]), point3: v(c[2]) });
        }
        to.EndFigure(D2D1_FIGURE_END_OPEN);
        to.Close()?;
        Ok(g)
    }
}
fn stops(cols: &[Color]) -> Vec<(f32, Color)> {
    let n = (cols.len() - 1).max(1) as f32;
    cols.iter().enumerate().map(|(i, c)| (i as f32 / n, *c)).collect()
}

/// The finished words in `r`, for pictures.
pub fn paint(p: &Painter, s: &Script, r: Rect, cols: &[Color]) {
    let k = r.w / s.size.0;
    for one in &s.strokes {
        if let Ok(g) = outline(p.gfx(), one, r, k) {
            p.pen(&g, LINE * k, &stops(cols), r);
        }
    }
}

/// How long it takes to write one unit: long words are written faster.
fn pace(s: &Script) -> f32 {
    let all: f32 = s.strokes.iter().map(|s| s.length()).sum();
    (1.1 + all / 2900.0) / all.max(1.0)
}
/// When the last stroke is done.
pub fn takes(s: &Script) -> Duration {
    Duration::from_secs_f32(WAIT + s.strokes.iter().map(|s| s.length()).sum::<f32>() * pace(s))
}

/// Writes it into `r` of something `all` large, in pixels. `still`: it is simply there.
pub fn hand(gfx: &Gfx, all: (f32, f32), s: &Script, r: Rect, cols: &[Color], still: bool) -> Result<ContainerVisual> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let size = Vector2 { X: all.0, Y: all.1 };
    root.SetSize(size)?;
    let k = r.w / s.size.0;
    let ink = c.CreateLinearGradientBrush()?;
    ink.SetMappingMode(CompositionMappingMode::Absolute)?;
    ink.SetStartPoint(Vector2 { X: r.x, Y: 0.0 })?;
    ink.SetEndPoint(Vector2 { X: r.right(), Y: 0.0 })?;
    for (at, col) in stops(cols) {
        ink.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col))?)?;
    }
    let pace = pace(s);
    let mut at = WAIT;
    for one in &s.strokes {
        let source: IGeometrySource2D = Outline(outline(gfx, one, r, k)?.cast()?).into();
        let line = c.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)?;
        let pen = c.CreateSpriteShapeWithGeometry(&line)?;
        pen.SetStrokeThickness(LINE * k)?;
        pen.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        pen.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        pen.SetStrokeLineJoin(CompositionStrokeLineJoin::Round)?;
        pen.SetStrokeBrush(&ink)?;
        let v = c.CreateShapeVisual()?;
        v.SetSize(size)?;
        v.Shapes()?.Append(&pen)?;
        root.Children()?.InsertAtTop(&v)?;
        if still {
            continue;
        }
        let (wait, time) = (Duration::from_secs_f32(at), Duration::from_secs_f32((one.length() * pace).max(0.05)));
        at += time.as_secs_f32();
        // Before it sets out, a pen with a round tip would leave a dot.
        fade(&v, Some(0.0), 1.0, Duration::from_millis(50), wait)?;
        put(&line, h!("TrimEnd"), 0.0)?;
        let write = c.CreateScalarKeyFrameAnimation()?;
        write.InsertKeyFrame(0.0, 0.0)?;
        write.InsertKeyFrameWithEasingFunction(1.0, 1.0, &c.CreateCubicBezierEasingFunction(Vector2 { X: 0.35, Y: 0.2 }, Vector2 { X: 0.6, Y: 0.95 })?)?;
        write.SetDuration(span(time))?;
        write.SetDelayTime(span(wait))?;
        write.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        line.StartAnimation(h!("TrimEnd"), &write)?;
    }
    Ok(root)
}
