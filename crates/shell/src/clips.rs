//! What was copied: keeping it, choosing from it, putting it where the user was writing, and offering
//! a screenshot in the pill.
use crate::app::{file, App, Tick};
use crate::icons::BIG;
use crate::jobs::Copied;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::Place;
use crate::take::{self, Load};
use crate::ui::Ui;
use crate::views::{clips, topic};
use crate::win;
use smooth_compose::Bitmap;
use smooth_core::ask::{Extra, EXTRAS};
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::layout::nearness;
use smooth_core::rect;
use smooth_core::stash::{is_shot, Picture, Sort, StashKind};
use smooth_platform::image::Pixels;
use smooth_platform::{apps, clipboard, keys, util, wins};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// On its way to where the user was writing.
pub struct Pasting {
    what: Option<StashKind>,
    to: isize,
    since: Instant,
    /// Since when that window has the keyboard.
    there: Option<Instant>,
}
/// On the pointer, on its way into another program.
pub struct Taking {
    id: u64,
    /// What hangs on the pointer, and how large.
    look: Rc<Bitmap>,
    pub size: (f32, f32),
    /// The picture itself, if it is one.
    face: Option<Rc<Bitmap>>,
    pub at: (i32, i32),
    when: Instant,
    /// How fast it goes to the right, in pixels a second, and how far it leans for that.
    speed: f32,
    lean: f32,
}
/// A picture that is about to fly into the pill, and from where.
pub struct Flight {
    pub picture: Rc<Bitmap>,
    pub at: (i32, i32),
    pub width: f32,
    /// It has not been seen yet.
    pub fresh: bool,
}
/// How long a screenshot stays after somebody looked at it, and after a drag that came to nothing.
const LINGER: Duration = Duration::from_millis(2500);
const AGAIN: Duration = Duration::from_secs(5);
/// The Snipping Tool tells about its screenshot too.
const SNIPPING: &str = "Microsoft.ScreenSketch_";
/// How many large pictures stay in memory while the list is open.
const LARGE: usize = 12;

/// How far beside the panel something still belongs to it while it is dragged.
const BESIDE: f32 = 24.0;
/// The places on the page of the stash that take what is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Over {
    Convert,
    Bin,
    Claude,
}

impl App {
    /// Something was copied somewhere.
    pub fn copied(&mut self, c: Copied) {
        // A code that was just offered is already there.
        if let (StashKind::Text(t), Some(code)) = (&c.kind, &self.st.code) {
            if *t == code.digits {
                return;
            }
        }
        if !self.st.cfg.feeds.clipboard {
            return;
        }
        let shot = c.picture.is_some_and(|p| p.shot);
        // Its editor copies after every stroke. Only the last version is worth keeping.
        let front = wins::foreground();
        let editing = shot && self.st.wins.iter().any(|w| w.hwnd == front && is_shot(&w.exe, None));
        if let Some(old) = self.sketch.take().filter(|_| editing) {
            if self.st.stash.items.first().is_some_and(|i| i.id == old && !i.pinned && i.kind != c.kind) {
                let gone = self.st.stash.remove(old);
                self.forget_pictures(gone);
            }
        }
        self.keep_as(c.kind, c.picture);
        let Some(id) = self.st.stash.items.first().map(|i| i.id) else { return };
        if editing {
            self.sketch = Some(id);
        } else if let Some(p) = c.small.filter(|_| shot) {
            self.offer(id, p);
        }
    }
    pub fn keep(&mut self, k: StashKind) {
        self.keep_as(k, None);
    }
    fn keep_as(&mut self, k: StashKind, p: Option<Picture>) {
        let gone = self.st.stash.push(k, util::now(), p);
        self.forget_pictures(gone);
    }
    /// Put something of the stash into the box to convert files in, or nothing.
    pub fn put_forward(&mut self, ids: Vec<u64>) {
        let m = &mut self.st.making;
        if m.busy.is_none() {
            (m.picked, m.made, m.failed) = (ids, None, None);
        }
        self.dirty |= topic::VIEW;
    }
    /// Take these along with the next question to Claude, and go there.
    pub fn hand_over(&mut self, all: Vec<Extra>) {
        let with = &mut self.st.ask.with;
        for x in all {
            if !with.contains(&x) && with.len() < EXTRAS {
                with.push(x);
            }
        }
        if self.panel() != Some(&What::Home) {
            self.open(What::Home, None, None);
        }
        self.act(Act::Leaf(Leaf::Claude), self.keyboard());
    }
    /// Nothing is chosen in the stash any more.
    pub fn unmark(&mut self) {
        if !self.st.marks.is_empty() {
            self.st.marks.clear();
            self.dirty |= topic::VIEW;
        }
    }
    /// Delete this from the stash, and all that is chosen together with it.
    pub fn throw(&mut self, id: u64) {
        let gone = self.st.together(id).into_iter().flat_map(|id| self.st.stash.remove(id)).collect();
        if self.st.marks.contains(&id) {
            self.unmark();
        }
        self.forget_pictures(gone);
    }
    /// Files have arrived in the Downloads folder.
    pub fn downloaded(&mut self, files: Vec<String>) {
        let known = |f: &String| self.st.stash.items.iter().any(|i| matches!(&i.kind, StashKind::Files(v) if v.contains(f)));
        // Filee may have put them there.
        let new: Vec<String> = files.into_iter().filter(|f| !known(f)).collect();
        if !self.st.cfg.home.stash || !self.st.cfg.home.downloads || new.is_empty() {
            return;
        }
        self.keep(StashKind::Files(new));
        let Some(title) = self.st.stash.items.first().map(clips::title) else { return };
        self.say(&title, tr("Downloaded, and in the stash"));
        if let Some(t) = &mut self.st.toast {
            t.to = To::Stash;
        }
    }
    /// Something hangs on the pointer, or not any more. What it was over until now.
    pub fn hold_over(&mut self, at: Option<(i32, i32)>) -> Option<Over> {
        let was = match (self.st.making.over, self.st.bin.over, self.st.ask.over) {
            (true, ..) => Some(Over::Convert),
            (_, true, _) => Some(Over::Bin),
            (.., true) => Some(Over::Claude),
            _ => None,
        };
        let page = at.and_then(|(x, y)| {
            let s = self.screen(self.shown.panel.as_ref().filter(|p| p.what == What::Home)?.monitor)?;
            let (x, y) = s.desktop_point(x, y);
            let p = s.surface(Slot::Bar(Island::Pill))?;
            Some((x - p.rect.x, y - p.rect.y, p.rect, p.page.out.drop, p.page.out.bin, p.page.out.donut, p.page.out.friend))
        });
        let (mut over, mut aim, mut claude, mut bin) = (false, None, false, Bin { near: 0.0, over: false, ..self.st.bin });
        let mut left = at.is_some();
        if let Some((x, y, r, takes, throws, donut, friend)) = page {
            claude = friend.is_some_and(|r| r.contains(x, y));
            over = self.st.making.busy.is_none() && takes.is_some_and(|r| r.contains(x, y));
            if let Some((cx, cy)) = donut.filter(|_| over) {
                aim = smooth_core::convert::piece(self.st.choices(&self.st.making.held).0.len(), x - cx, y - cy, crate::views::island::HOLE);
            }
            if let Some(b) = throws {
                (bin.near, bin.over) = (nearness(x - b.cx(), y - b.cy()), b.contains(x, y));
            }
            left = !rect(0.0, 0.0, r.w, r.h).inset(-BESIDE, -BESIDE).contains(x, y);
        }
        crate::drop::WANTED.store(over || bin.over || claude, std::sync::atomic::Ordering::Relaxed);
        if self.st.ask.over != claude {
            self.st.ask.over = claude;
            self.dirty |= topic::VIEW;
        }
        if (self.st.making.over, self.st.making.aim, self.st.bin) != (over, aim, bin) {
            if self.st.making.over != over {
                let small = over && !self.st.making.held.is_empty();
                self.screens.iter().for_each(|s| s.shrink(self.motion, small));
            }
            (self.st.making.over, self.st.making.aim, self.st.bin) = (over, aim, bin);
            self.dirty |= topic::VIEW;
            self.after(Tick::Donut, 0);
        }
        if left && self.st.bin.held {
            // On its way to another program, usually the one the user came from.
            self.st.bin.held = false;
            self.close(true);
        }
        was
    }
    /// One step of the donut, which is there while files are held over the box.
    pub fn donut(&mut self) {
        let m = &mut self.st.making;
        let to = if m.over && !m.held.is_empty() { 1.0 } else { 0.0 };
        if m.open == to {
            return;
        }
        m.open += (to - m.open) * 0.34;
        if (to - m.open).abs() < 0.03 || m.held.is_empty() || self.motion.reduced {
            m.open = to;
        } else {
            self.after(Tick::Donut, 14);
        }
        self.dirty |= topic::VIEW;
    }
    /// The kind of file that is pointed at in the donut. The files are no longer on the pointer after this.
    pub fn aimed(&mut self) -> Option<String> {
        let kind = self.st.making.aim.and_then(|i| self.st.choices(&self.st.making.held).0.get(i).map(|k| k.to_string()));
        self.st.making.held.clear();
        self.after(Tick::Donut, 0);
        kind
    }
    /// Find out what can be made of the files on the page and on the pointer, once for every ending.
    pub fn ask_offers(&mut self) {
        if !self.st.converts() {
            return;
        }
        let box_has = self.st.convertible().unwrap_or_default();
        let mut new: Vec<String> = [&box_has, &self.st.making.held].into_iter().flat_map(|f| smooth_core::convert::endings(f).unwrap_or_default()).collect();
        new.sort();
        new.dedup();
        new.retain(|e| !self.st.making.known.contains_key(e));
        if !new.is_empty() && crate::jobs::has_filee() {
            self.st.making.known.extend(new.iter().map(|e| (e.clone(), None)));
            crate::jobs::offers(&self.link, new);
        }
    }
    pub fn convert(&mut self, kind: String) {
        let Some(files) = self.st.convertible() else { return };
        if self.st.making.busy.is_some() {
            return;
        }
        // Next to a picture of the stash nobody would find it.
        let ours = files.iter().any(|f| std::path::Path::new(f).starts_with(file("stash")));
        let to = if ours { smooth_platform::apps::downloads() } else { None };
        let m = &mut self.st.making;
        m.run += 1;
        (m.made, m.failed, m.busy) = (None, None, Some((kind.clone(), 0.0)));
        self.converting = Some(crate::jobs::convert(&self.link, m.run, files, kind, to));
        self.dirty |= topic::VIEW;
    }
    pub fn converted(&mut self, run: u64, c: smooth_core::convert::Course) {
        if run != self.st.making.run {
            return;
        }
        self.converting = None;
        let ok = c.failed == 0 && !c.made.is_empty();
        if !c.made.is_empty() {
            self.keep(StashKind::Files(c.made));
        }
        let made = self.st.stash.items.first().map(|i| i.id).filter(|_| ok);
        let m = &mut self.st.making;
        (m.busy, m.made, m.failed) = (None, made, (!ok).then_some(c.why));
        if ok {
            m.picked = made.into_iter().collect();
        }
        self.dirty |= topic::VIEW;
        if self.panel() != Some(&What::Home) || crate::views::island::leaf(&self.st) != Leaf::Stash {
            self.st.making.unread = true;
            let (title, body) = match made.and_then(|id| self.st.stash.get(id)) {
                Some(i) => (tr("{} is ready").replace("{}", &crate::views::clips::title(i)), String::new()),
                None => (tr("Could not be converted").to_string(), self.st.making.failed.clone().unwrap_or_default()),
            };
            self.say(&title, &body);
            if let Some(t) = &mut self.st.toast {
                t.to = To::Stash;
            }
        }
    }
    /// The list has changed, and these pictures are no longer in it.
    pub fn forget_pictures(&mut self, gone: Vec<String>) {
        let ours = file("stash");
        for p in gone {
            let path = std::path::Path::new(&p);
            if path.starts_with(&ours) {
                let mut icons = self.st.icons.borrow_mut();
                icons.remove(&format!("preview:{p}"));
                icons.remove(&format!("{BIG}{p}"));
                let _ = std::fs::remove_file(path);
                // Its folder goes with it; one that is not empty stays by itself.
                if let Some(dir) = path.parent().filter(|d| *d != ours) {
                    let _ = std::fs::remove_dir(dir);
                }
            }
        }
        if self.st.shot.is_some_and(|s| self.st.stash.get(s.id).is_none()) {
            self.drop_shot();
        }
        if self.panel() == Some(&What::Clips) {
            self.list_clips();
        }
        self.unsaved.stash = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    /// Large pictures come in one by one while somebody goes through the list.
    pub fn thin_out(&mut self) {
        let shot = self.st.shot.and_then(|s| Some(format!("{BIG}{}", self.st.stash.get(s.id)?.face()?)));
        let open = matches!(self.panel(), Some(What::Clips | What::Shot));
        let mut icons = self.st.icons.borrow_mut();
        let n = icons.keys().filter(|k| k.starts_with(BIG)).count();
        if !open && n > 0 || n > LARGE {
            icons.retain(|k, _| !k.starts_with(BIG) || shot.as_ref() == Some(k));
        }
    }

    // The list.

    /// Look up what the list shows, and stay with what was selected.
    pub fn list_clips(&mut self) {
        let st = &mut self.st;
        let on = st.clips.get(st.selected).copied();
        st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
        let at = on.and_then(|o| st.clips.iter().position(|c| *c == o));
        st.selected = at.unwrap_or(st.selected.min(st.clips.len().saturating_sub(1)));
        self.dirty |= topic::LISTS;
    }
    pub fn open_clips(&mut self) {
        self.st.drafts.insert(Field::Clips, TextBox::default());
        self.st.now = util::local_now();
        self.sort_clips(Sort::All);
        self.set_field(Some(Field::Clips));
    }
    pub fn sort_clips(&mut self, s: Sort) {
        self.st.sort = s;
        self.first_clip();
    }
    /// Another list: begin at its top.
    pub fn first_clip(&mut self) {
        self.st.clips.clear();
        self.list_clips();
        self.st.selected = self.st.newest();
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    /// The pointer has moved: what it is on is selected.
    pub fn point_clip(&mut self) {
        if self.panel() != Some(&What::Clips) || self.shown.menu.is_some() {
            return;
        }
        let Some((h, slot, Some(place @ Place::Body(_)))) = self.hover else { return };
        let Some(Act::Paste(id)) = self.screens.iter().find(|s| s.input == h).and_then(|s| s.spot(slot, place)).map(|(s, _)| s.act.clone()) else { return };
        if let Some(i) = self.st.clips.iter().position(|c| *c == id).filter(|i| *i != self.st.selected) {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    /// The keyboard in the list; `false` when the key means nothing there.
    pub fn clips_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.panel() != Some(&What::Clips) || self.focus.is_some() || self.shown.menu.is_some() {
            return false;
        }
        let (n, at) = (self.st.clips.len(), self.st.selected);
        let grid = self.st.sort == Sort::Pictures;
        let row = if grid { clips::COLS } else { 1 };
        let last = n.saturating_sub(1);
        let on = self.st.clips.get(at).copied();
        let to = match k {
            VK_UP if at >= row => at - row,
            // The last row may be a short one.
            VK_DOWN if at / row < last / row => (at + row).min(last),
            VK_UP | VK_DOWN => at,
            VK_LEFT if grid => at.saturating_sub(1),
            VK_RIGHT if grid => (at + 1).min(last),
            VK_PRIOR => at.saturating_sub(row * clips::PAGE),
            VK_NEXT => (at + row * clips::PAGE).min(last),
            VK_HOME if ctrl => 0,
            VK_END if ctrl => last,
            VK_TAB if ctrl => {
                let i = Sort::ALL.iter().position(|s| *s == self.st.sort).unwrap_or(0);
                self.sort_clips(Sort::ALL[(i + 1) % Sort::ALL.len()]);
                return true;
            }
            _ => {
                let Some(id) = on else { return false };
                let text = self.st.drafts.get(&Field::Clips);
                let act = match k {
                    VK_RETURN if ctrl => Act::StashCopy(id),
                    VK_RETURN => Act::Paste(id),
                    VK_P if ctrl => Act::StashPin(id),
                    // These belong to the text of the search as long as they can do something there.
                    VK_C if ctrl && text.is_none_or(|t| t.selected().is_empty()) => Act::StashCopy(id),
                    VK_DELETE if text.is_none_or(|t| t.selected().is_empty() && t.caret == t.len()) => Act::StashDelete(id),
                    _ => return false,
                };
                self.act(act, self.keyboard());
                return true;
            }
        };
        self.st.selected = to;
        self.reveal = true;
        self.dirty |= topic::VIEW;
        true
    }

    // Using it.

    /// Put it on the clipboard, if it is still there.
    fn put(&mut self, k: &StashKind) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        let clip = match k {
            StashKind::Text(t) | StashKind::Code { code: t, .. } => Some(clipboard::Clip::Text(t.clone())),
            StashKind::Files(f) => Some(f.iter().filter(|f| std::path::Path::new(f).exists()).cloned().collect::<Vec<_>>()).filter(|f| !f.is_empty()).map(clipboard::Clip::Files),
            StashKind::Image(p) => std::fs::read(p).ok().map(clipboard::Clip::Png),
        };
        match clip {
            Some(c) => clipboard::write(self.link_host(), &c),
            None => {
                self.say(tr("It is no longer there"), tr("The file was moved or deleted"));
                false
            }
        }
    }
    pub fn copy_item(&mut self, id: u64) {
        let ids = self.st.together(id);
        let Some(k) = self.st.stash.joined(&ids) else { return };
        if self.put(&k) {
            if ids.len() == 1 {
                self.keep(k);
            }
            self.unmark();
            // One that was opened by pointing leaves with the pointer, and never had the keyboard.
            if !self.soft {
                self.close(true);
            }
            self.say(tr("Copied"), "");
        }
    }
    /// Copy it, go back to the window the user was in, and press Ctrl+V there.
    pub fn paste(&mut self, id: u64) {
        let Some(k) = self.st.stash.get(id).map(|i| i.kind.clone()) else { return };
        let to = self.before();
        // Windows does not pass keys on to a program that may do more than we may.
        let blocked = to == 0 || !wins::exists(to) || wins::is_shell(wins::pid(util::hwnd(to))) || wins::elevated(wins::pid(util::hwnd(to))) && !wins::elevated(std::process::id());
        if blocked || self.run.hands_off {
            return self.copy_item(id);
        }
        // Moving up is for when nobody is looking any more.
        self.close(false);
        self.keep(k.clone());
        self.pasting = Some(Pasting { what: Some(k), to, since: Instant::now(), there: None });
        self.later(Tick::Paste, 0);
    }
    /// The next step on the way. It waits for the keys that chose it to be released: an Enter that is
    /// still down would repeat in the other window, and in a chat that sends the message.
    pub fn go_on_pasting(&mut self) {
        let Some(mut p) = self.pasting.take() else { return };
        if let Some(k) = p.what.take() {
            if !self.put(&k) {
                return;
            }
            wins::activate(p.to);
        }
        if p.since.elapsed() > Duration::from_secs(3) || !wins::exists(p.to) {
            return self.say(tr("Copied"), tr("Ctrl+V puts it where you want it"));
        }
        if wins::foreground() != p.to {
            p.there = None;
        } else if !keys::busy() {
            // The window needs a moment to give the keyboard to the field that had it.
            if p.there.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(30) {
                return keys::paste();
            }
        }
        self.pasting = Some(p);
        self.after(Tick::Paste, 12);
    }

    // A screenshot on offer.

    fn offer(&mut self, id: u64, p: Pixels) {
        if !self.st.cfg.alerts.shots || self.game {
            return;
        }
        let Some(path) = self.st.stash.get(id).and_then(|i| i.face()).map(str::to_string) else { return };
        let now = Instant::now();
        if !self.shots.accept(id, now) {
            return;
        }
        self.stop_flight();
        let b = Bitmap::new(p.w, p.h, p.bgra);
        self.st.icons.borrow_mut().insert(format!("{BIG}{path}"), Some(b.clone()));
        if self.st.toast.as_ref().is_some_and(|t| t.note.aumid.starts_with(SNIPPING)) {
            self.st.toast = None;
        }
        // The old one makes room.
        if self.panel() == Some(&What::Shot) {
            self.close(false);
        }
        let away = !self.motion.flight().is_zero();
        let until = now + Duration::from_secs(self.st.cfg.alerts.seconds as u64) + self.motion.flight();
        self.st.shot = Some(Shot { id, until, away });
        self.flight = away.then(|| Flight { picture: b, at: self.pointer(), width: 230.0, fresh: true });
        self.dirty |= topic::PILL | topic::NOTES;
    }
    /// The pill knows where the picture goes, so off it flies.
    pub fn take_off(&mut self) {
        let Some(f) = self.flight.take() else { return };
        let m = util::monitor_at(f.at.0, f.at.1);
        let (st, motion) = (&self.st, self.motion);
        let time = self.screens.iter_mut().find(|s| s.m.id == m).and_then(|s| s.fly(st, motion, &f));
        // Switch from the moving picture to the thumbnail in the same compositor update.
        self.at(Tick::Land, Instant::now() + time.unwrap_or_default());
    }
    pub fn land(&mut self) {
        let Some(s) = self.st.shot.as_mut().filter(|s| s.away) else { return };
        s.away = false;
        self.dirty |= topic::PILL;
        for screen in &mut self.screens {
            if screen.end_flight() {
                screen.land(Island::Pill, self.motion);
            }
        }
    }

    fn stop_flight(&mut self) {
        self.cancel(Tick::Land);
        self.flight = None;
        for screen in &mut self.screens {
            screen.end_flight();
        }
    }

    /// Its time is up, unless somebody is busy with it.
    pub fn shot_expires(&mut self) {
        let now = Instant::now();
        let Some(s) = self.st.shot.filter(|s| s.until <= now) else { return };
        let looking = self.panel() == Some(&What::Shot) || self.taking.is_some() || matches!(self.hover, Some((_, Slot::Bar(Island::Pill), _)));
        if looking {
            self.st.shot = Some(Shot { until: now + LINGER, ..s });
        } else {
            self.drop_shot();
        }
    }
    pub fn drop_shot(&mut self) {
        if self.st.shot.take().is_some() {
            self.stop_flight();
            if self.panel() == Some(&What::Shot) {
                self.close(false);
            }
            self.dirty |= topic::PILL | topic::NOTES;
            self.thin_out();
        }
    }
    /// Is this the Snipping Tool telling what the pill already shows?
    pub fn told_by_shot(&self, aumid: &str) -> bool {
        aumid.starts_with(SNIPPING) && self.shots.recent(Instant::now())
    }
    pub fn draw_on(&mut self, path: String) {
        self.expect();
        self.close(false);
        self.drop_shot();
        util::thread("edit", move || {
            apps::draw_on(&path);
        });
    }

    // Dragging it into another program.

    pub fn take_out(&mut self, id: u64, scale: f32) {
        let Some(item) = self.st.stash.get(id).cloned() else { return };
        let ids = self.st.together(id);
        let load = match self.st.stash.joined(&ids) {
            Some(StashKind::Text(t) | StashKind::Code { code: t, .. }) => Load::Text(t),
            Some(StashKind::Files(f)) => Load::Files(f),
            Some(StashKind::Image(p)) => Load::Files(vec![p]),
            None => return,
        };
        // What hangs on the pointer: the picture, or a scrap with the text or the name on it.
        let face = item.face().and_then(|p| [BIG, "preview:"].iter().find_map(|k| self.st.icons.borrow().get(&format!("{k}{p}")).cloned().flatten()));
        let (w, h) = match &face {
            Some(b) => {
                let k = (200.0 / b.w as f32).min(150.0 / b.h as f32).min(1.0);
                ((b.w as f32 * k).max(24.0), (b.h as f32 * k).max(24.0))
            }
            None => ((self.gfx.shared.measure(&clips::title(&item), 13.0, 400, None).0 + 62.0).clamp(90.0, 280.0), 44.0),
        };
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let (st, monitor) = (&self.st, self.st.monitor);
        let drawn = self.gfx.offscreen(pw, ph, scale, |p| {
            let a = p.area();
            match &face {
                Some(b) => {
                    p.image(b, a, 12.0, 1.0);
                    p.stroke(a, 12.0, 1.0, st.pal.line);
                }
                None => {
                    let mut ui = Ui::new(p, st, crate::ui::Ctx { apps: 0, monitor, w, h });
                    let c = ui.c;
                    ui.p.fill(a, 13.0, if c.dark { smooth_core::color::rgb(0x26262b) } else { smooth_core::color::rgb(0xf6f6f8) });
                    let mut r = a.inset(7.0, 7.0);
                    clips::tile(&ui, &item, r.cut_left(30.0), 9.0);
                    r.cut_left(9.0);
                    ui.text(&clips::title(&item), rect(r.x, r.y, r.w, r.h), 13.0, 400, c.text);
                    ui.out = Default::default();
                }
            }
            if ids.len() > 1 {
                let b = rect(a.right() - 25.0, a.y + 1.0, 24.0, 24.0);
                let mut ui = Ui::new(p, st, crate::ui::Ctx { apps: 0, monitor, w, h });
                ui.p.fill(b, 12.0, ui.c.accent);
                ui.center(&ids.len().to_string(), b, 12.5, 600, ui.c.on_accent);
                ui.out = Default::default();
            }
        });
        let Ok(bgra) = drawn else { return };
        win::capture(None);
        if self.panel() == Some(&What::Home) && self.st.cfg.home.pages {
            // It can go into a box on the same page, or into the bin.
            self.st.bin = Bin { held: true, ..Default::default() };
            self.st.making.held = self.st.only_files(&ids).unwrap_or_default();
            self.dirty |= topic::VIEW;
        } else {
            // Back to the program the user came from, which is often where it goes.
            self.close(true);
        }
        // It is on the pointer now, and no longer in the pill.
        if let Some(s) = self.st.shot.as_mut().filter(|s| s.id == id) {
            s.away = true;
            self.stop_flight();
            self.dirty |= topic::PILL;
        }
        self.taking = Some(Taking { id, look: Bitmap::new(pw, ph, bgra), size: (w, h), face, at: self.pointer(), when: Instant::now(), speed: 0.0, lean: 0.0 });
        self.aside();
        self.hang();
        if self.run.hands_off || !take::start(&self.link, load) {
            self.taken(false);
        }
    }
    /// The pointer goes somewhere with it.
    pub fn drag_on(&mut self) {
        let (at, calm) = (self.pointer(), self.motion.flight().is_zero());
        let Some(t) = self.taking.as_mut().filter(|t| t.at != at) else { return };
        let secs = t.when.elapsed().as_secs_f32().max(0.001);
        // Smoothed over some 50 ms, because single steps of a mouse say little.
        t.speed += ((at.0 - t.at.0) as f32 / secs - t.speed) * (secs / 0.05).min(1.0);
        let lean = if calm { 0.0 } else { (t.speed * -0.006).clamp(-10.0, 10.0) };
        // Small differences are not worth a new start of the spring.
        if (lean - t.lean).abs() > 1.0 {
            t.lean = lean;
        }
        let other = util::monitor_at(at.0, at.1) != util::monitor_at(t.at.0, t.at.1);
        (t.at, t.when) = (at, Instant::now());
        self.hold_over(Some(at));
        self.later(Tick::Level, 70);
        if other {
            self.aside();
        }
        self.hang();
    }
    /// The pointer has stopped.
    pub fn level(&mut self) {
        if let Some(t) = &mut self.taking {
            (t.speed, t.lean) = (0.0, 0.0);
            self.hang();
        }
    }
    fn hang(&mut self) {
        let Some(t) = &self.taking else { return };
        for s in &mut self.screens {
            let _ = s.hold(self.motion, &t.look, t.size, t.at, t.lean);
        }
    }
    /// It was let go of, over a program that took it or not.
    pub fn taken(&mut self, yes: bool) {
        let Some(t) = self.taking.take() else { return };
        let kind = self.aimed();
        let over = self.hold_over(None);
        if std::mem::take(&mut self.st.bin.held) {
            self.dirty |= topic::VIEW;
            // Until then the panel has not noticed that the pointer is elsewhere.
            self.in_use = true;
            self.leaves(if over.is_some() { 6000 } else { 1200 });
        }
        match over.filter(|_| yes) {
            Some(Over::Convert) => {
                self.put_forward(self.st.together(t.id));
                self.unmark();
                if let Some(k) = kind {
                    self.convert(k);
                }
            }
            Some(Over::Bin) => self.throw(t.id),
            Some(Over::Claude) => {
                let all = self.st.extras(&self.st.together(t.id));
                self.unmark();
                self.hand_over(all);
            }
            None => {}
        }
        self.cancel(Tick::Level);
        let shot = self.st.shot.filter(|s| s.id == t.id);
        // A screenshot nobody wanted returns to the pill.
        let back = t.face.filter(|_| shot.is_some() && !yes && !self.motion.flight().is_zero());
        for s in &mut self.screens {
            s.let_go(self.motion, back.is_none());
        }
        if let Some(s) = shot {
            if yes {
                self.drop_shot();
            } else {
                self.st.shot = Some(Shot { until: Instant::now() + AGAIN, away: back.is_some(), ..s });
                self.flight = back.map(|picture| Flight { picture, at: self.pointer(), width: t.size.0, fresh: false });
                self.dirty |= topic::PILL | topic::NOTES;
            }
        }
        self.aside();
    }
}
