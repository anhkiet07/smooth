//! A clock on the desktop: a picture above the wallpaper and its icons, below every program.
//!
//! The window belongs to Explorer's desktop, so that "show desktop" does not hide it. That ties the input of its thread
//! to Explorer's, which is why it has a thread of its own: should Explorer hang, nothing but the clock hangs with it.
use crate::image::Pixels;
use crate::util::{hwnd, id};
use crate::wallpaper;
use crate::wins::class;
use smooth_core::lens::{carve, Cut};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::*;

/// What to show, and where on the desktop.
pub struct Face {
    pub at: (i32, i32),
    pub size: (usize, usize),
    /// The screen it is on: x, y, width, height.
    pub screen: (i32, i32, i32, i32),
    /// Letters as the share of each pixel they cover, each with the glass they are made of.
    pub parts: Vec<(Vec<f32>, Cut)>,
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

pub fn draw(f: &Face, behind: &Pixels) -> Pixels {
    let (w, h) = f.size;
    let see = |x: f32, y: f32| {
        let (x, y) = ((x - 0.5).clamp(0.0, w as f32 - 1.0), (y - 0.5).clamp(0.0, h as f32 - 1.0));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1, fx, fy) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1), x.fract(), y.fract());
        [2, 1, 0].map(|c| {
            let at = |x: usize, y: usize| behind.bgra[(y * w + x) * 4 + c] as f32 / 255.0;
            (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
        })
    };
    let mut out = vec![0u8; w * h * 4];
    for (mask, cut) in &f.parts {
        let px = carve(mask, w, h, *cut, see);
        for (o, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(px.as_chunks::<4>().0) {
            let rest = 255 - p[3] as u32;
            for (o, p) in o.iter_mut().zip(p) {
                *o = (*p as u32 + (*o as u32 * rest + 127) / 255).min(255) as u8;
            }
        }
    }
    Pixels { w: w as u32, h: h as u32, bgra: out }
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
    pub fn start() -> Option<Desk> {
        let wish = Arc::new(Mutex::new(Wish::default()));
        let (tell, told) = mpsc::channel();
        let theirs = wish.clone();
        std::thread::Builder::new().name("desk".into()).spawn(move || run(&theirs, &tell)).ok()?;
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

/// The window, for the hook, which is told nothing about it.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
const SINK: usize = 1;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_TIMER && w.0 == SINK {
            let _ = KillTimer(Some(h), SINK);
            sink(h);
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
    let h = WINDOW.load(Relaxed);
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
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, ..Default::default() });
        let desktop = FindWindowW(w!("Progman"), None).ok();
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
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

fn run(wish: &Mutex<Wish>, tell: &mpsc::Sender<u32>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut m = MSG::default();
        // Makes the queue, so that nothing sent from now on is lost.
        let _ = PeekMessageW(&mut m, None, WM_APP, WM_APP, PM_NOREMOVE);
        let _ = tell.send(GetCurrentThreadId());
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut win = HWND::default();
        let mut wall: Option<Pixels> = None;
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
                wall = Some(behind(&f, &wallpaper::current(x + w / 2, y + h / 2)));
            }
            // It goes when Explorer goes.
            if !IsWindow(Some(win)).as_bool() {
                let Ok(h) = window() else { continue };
                win = h;
                WINDOW.store(id(h), Relaxed);
            }
            if let Some(w) = &wall {
                let _ = put(win, f.at, &draw(&f, w));
            }
        }
        let _ = UnhookWinEvent(hook);
        // Another one may have been started already.
        let _ = WINDOW.compare_exchange(id(win), 0, Relaxed, Relaxed);
        if IsWindow(Some(win)).as_bool() {
            let _ = DestroyWindow(win);
        }
    }
}
