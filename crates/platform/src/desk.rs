//! Things on the desktop: pictures above the wallpaper and its icons, below every program.
//!
//! The window belongs to Explorer's desktop, so that "show desktop" does not hide it. That ties the input of its thread
//! to Explorer's, which is why it has a thread of its own: should Explorer hang, nothing but that window hangs with it.
use crate::image::Pixels;
use crate::util::{hwnd, id, reg_u32};
use crate::wallpaper;
use crate::wins::class;
use crate::Post;
use smooth_core::lens::{carve, Cut};
use std::cell::{Cell, RefCell};
use std::sync::{mpsc, Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where in the window, in pixels, and whether it was the right button.
pub type Click = (i32, i32, bool);
/// Shapes of glass, and how each of them is cut.
pub type Parts = Arc<Vec<(Vec<f32>, Cut)>>;

/// What to show, and where on the desktop.
pub struct Face {
    pub at: (i32, i32),
    pub size: (usize, usize),
    /// The screen it is on: x, y, width, height.
    pub screen: (i32, i32, i32, i32),
    /// The share of each pixel that is glass, for every kind of glass. The same as before costs nothing.
    pub parts: Parts,
    /// What is written on the glass, premultiplied BGRA of the same size.
    pub ink: Option<Vec<u8>>,
}

/// Show or hide Explorer's icons. Nothing happens to the files, and a new Explorer shows them again.
pub fn icons(show: bool) {
    const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    // Whoever has switched them off in Windows does not want them back.
    if show && reg_u32(HKEY_CURRENT_USER, ADVANCED, "HideIcons") == Some(1) {
        return;
    }
    let list = |top: HWND| unsafe {
        let view = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).ok()?;
        FindWindowExW(Some(view), None, w!("SysListView32"), None).ok()
    };
    // The view is in one of several windows, depending on the wallpaper.
    for name in [w!("Progman"), w!("WorkerW")] {
        let mut after = None;
        while let Ok(top) = unsafe { FindWindowExW(None, after, name, None) } {
            if let Some(l) = list(top) {
                unsafe {
                    let _ = ShowWindowAsync(l, if show { SW_SHOWNA } else { SW_HIDE });
                }
            }
            after = Some(top);
        }
    }
}

/// The piece of the wallpaper that is behind it.
pub fn behind(f: &Face, p: &wallpaper::Picture) -> Pixels {
    let (sx, sy, sw, sh) = f.screen;
    let all = wallpaper::pixels(p, sw.max(1) as u32, sh.max(1) as u32);
    let (w, h) = f.size;
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h as i32 {
        let row = (f.at.1 - sy + y).clamp(0, all.h as i32 - 1) as usize * all.w as usize;
        for x in 0..w as i32 {
            let i = (row + (f.at.0 - sx + x).clamp(0, all.w as i32 - 1) as usize) * 4;
            bgra.extend_from_slice(&all.bgra[i..i + 4]);
        }
    }
    let mut out = Pixels { w: w as u32, h: h as u32, bgra };
    out.blur(1);
    out
}

/// The glass, without what is written on it.
pub fn glass(f: &Face, behind: &Pixels) -> Pixels {
    let (w, h) = f.size;
    let see = |behind: &Pixels, x: f32, y: f32| {
        let (x, y) = ((x - 0.5).clamp(0.0, w as f32 - 1.0), (y - 0.5).clamp(0.0, h as f32 - 1.0));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1, fx, fy) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1), x.fract(), y.fract());
        [2, 1, 0].map(|c| {
            let at = |x: usize, y: usize| behind.bgra[(y * w + x) * 4 + c] as f32 / 255.0;
            (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
        })
    };
    let mut out = vec![0u8; w * h * 4];
    for (mask, cut) in f.parts.iter() {
        let hazy = (cut.haze > 0).then(|| {
            let mut p = behind.clone();
            p.blur(cut.haze);
            p
        });
        let px = carve(mask, w, h, *cut, |x, y, bent| match &hazy {
            Some(p) => {
                let (a, b) = (see(p, x, y), see(behind, x, y));
                [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * bent)
            }
            None => see(behind, x, y),
        });
        lay(&mut out, &px);
    }
    Pixels { w: w as u32, h: h as u32, bgra: out }
}
/// Put one premultiplied picture on another.
pub fn lay(on: &mut [u8], px: &[u8]) {
    for (o, p) in on.as_chunks_mut::<4>().0.iter_mut().zip(px.as_chunks::<4>().0).filter(|(_, p)| p[3] > 0) {
        let rest = 255 - p[3] as u32;
        for (o, p) in o.iter_mut().zip(p) {
            *o = (*p as u32 + (*o as u32 * rest + 127) / 255).min(255) as u8;
        }
    }
}

#[derive(Default)]
struct Wish {
    face: Option<Face>,
    /// The wallpaper may be another one.
    fresh: bool,
    end: bool,
}
pub struct Desk {
    wish: Arc<Mutex<Wish>>,
    thread: u32,
}

impl Desk {
    /// `clicked` hears where the glass was clicked. Without it clicks go through.
    pub fn start(clicked: Option<Post<Click>>) -> Option<Desk> {
        let wish = Arc::new(Mutex::new(Wish::default()));
        let (tell, told) = mpsc::channel();
        let theirs = wish.clone();
        std::thread::Builder::new().name("desk".into()).spawn(move || run(&theirs, &tell, clicked)).ok()?;
        Some(Desk { wish, thread: told.recv().ok()? })
    }
    /// Show this from now on. `fresh`: look at the wallpaper again.
    pub fn show(&self, face: Face, fresh: bool) {
        let mut w = self.wish.lock().unwrap();
        w.face = Some(face);
        w.fresh |= fresh;
        drop(w);
        self.wake();
    }
    fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.wish.lock().unwrap().end = true;
        self.wake();
    }
}

thread_local! {
    /// The window of this thread, for the hook, which is told nothing about it.
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static CLICKED: RefCell<Option<Post<Click>>> = const { RefCell::new(None) };
}
const SINK: usize = 1;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_TIMER && w.0 == SINK {
            let _ = KillTimer(Some(h), SINK);
            sink(h);
            return LRESULT(0);
        }
        if m == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        if m == WM_LBUTTONUP || m == WM_RBUTTONUP {
            CLICKED.with_borrow(|c| {
                if let Some(c) = c {
                    c(((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32, m == WM_RBUTTONUP));
                }
            });
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
/// "Show desktop" lifts the desktop above all programs and takes this window along, but does not take it back. Left there
/// it would cover programs, so it goes down once one of them is in front again.
fn sink(h: HWND) {
    unsafe {
        if !matches!(class(GetForegroundWindow()).as_str(), "Progman" | "WorkerW") {
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}
unsafe extern "system" fn front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let h = WINDOW.get();
    if h != 0 {
        // A little later, when the windows have been put in order.
        unsafe { SetTimer(Some(hwnd(h)), SINK, 300, None) };
    }
}
fn window() -> Result<HWND> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let name = w!("SmoothDesk");
        // It may be there already; then this fails and does no harm.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let desktop = FindWindowW(w!("Progman"), None).ok();
        let through = if CLICKED.with_borrow(|c| c.is_some()) { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
        let style = WS_EX_LAYERED | through | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = CreateWindowExW(style, name, w!(""), WS_POPUP, 0, 0, 0, 0, desktop, None, Some(hi.into()), None)?;
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        Ok(h)
    }
}
fn put(h: HWND, at: (i32, i32), p: &Pixels) -> Result<()> {
    unsafe {
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.w as i32, biHeight: -(p.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(p.bgra.as_ptr(), bits as *mut u8, p.bgra.len());
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (pt, size) = (POINT { x: at.0, y: at.1 }, SIZE { cx: p.w as i32, cy: p.h as i32 });
        let done = UpdateLayeredWindow(h, None, Some(&pt), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bmp.into());
        done?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(())
    }
}

fn run(wish: &Mutex<Wish>, tell: &mpsc::Sender<u32>, clicked: Option<Post<Click>>) {
    CLICKED.set(clicked);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut m = MSG::default();
        // Makes the queue, so that nothing sent from now on is lost.
        let _ = PeekMessageW(&mut m, None, WM_APP, WM_APP, PM_NOREMOVE);
        let _ = tell.send(GetCurrentThreadId());
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut win = HWND::default();
        let mut wall: Option<Pixels> = None;
        let mut made: Option<(Parts, Pixels)> = None;
        // Where that piece of the wallpaper is from, and how large.
        let mut place = Default::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message != WM_APP || !m.hwnd.is_invalid() {
                DispatchMessageW(&m);
                continue;
            }
            let Wish { face, fresh, end } = std::mem::take(&mut *wish.lock().unwrap());
            if end {
                break;
            }
            let Some(f) = face else { continue };
            if fresh || wall.is_none() || place != (f.at, f.size) {
                let (x, y, w, h) = f.screen;
                place = (f.at, f.size);
                made = None;
                wall = Some(behind(&f, &wallpaper::current(x + w / 2, y + h / 2)));
            }
            // It goes when Explorer goes.
            if !IsWindow(Some(win)).as_bool() {
                let Ok(h) = window() else { continue };
                win = h;
                WINDOW.set(id(h));
            }
            let Some(w) = &wall else { continue };
            if made.as_ref().is_none_or(|m| !Arc::ptr_eq(&m.0, &f.parts)) {
                made = Some((f.parts.clone(), glass(&f, w)));
            }
            let Some((_, g)) = &made else { continue };
            let done = match &f.ink {
                Some(ink) => {
                    let mut p = g.clone();
                    lay(&mut p.bgra, ink);
                    put(win, f.at, &p)
                }
                None => put(win, f.at, g),
            };
            let _ = done;
        }
        let _ = UnhookWinEvent(hook);
        if IsWindow(Some(win)).as_bool() {
            let _ = DestroyWindow(win);
        }
    }
}
