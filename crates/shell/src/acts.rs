//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{floats, grows_from, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::ask::Said;
use smooth_core::config::{Island, PillOpens};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::orders::Order;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(What::Group(id)) => self.open_group(id),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                let w = self.st.placed(w);
                let by_pointer = self.st.cfg.bar.opens() == PillOpens::Hover && matches!(self.hover, Some((_, Slot::Bar(Island::Pill), _)));
                if w == What::Home && at.slot == Slot::Bar(Island::Pill) && self.shown.panel.is_none() && by_pointer {
                    // A click is only quicker than waiting.
                    self.open_pill()
                } else if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (floats(&self.st, &w) || matches!(w, What::Group(_) | What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close | Act::Grip => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Group(app, into) => {
                let mut id = None;
                self.set(|c| id = c.look.put(&app, into));
                if let Some(id) = id.filter(|_| into.is_none()) {
                    // A new one has no name yet.
                    self.open_group(id);
                    self.set_field(Some(Field::Group));
                }
            }
            Act::Ungroup(app) => self.set(|c| c.look.take_out(&app)),
            Act::Stack(id) => self.spread(id),
            Act::DropGroup(id) => self.set(|c| c.look.groups.retain(|g| g.id != id)),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Leaf(l) => {
                self.unmark();
                let all = crate::views::island::leaves(&self.st);
                let at = |l| all.iter().position(|x| *x == l);
                self.st.side = if at(l) > at(self.st.leaf) { 1 } else { -1 };
                self.st.leaf = l;
                // Pointed at only, the panel has no keyboard.
                self.set_field((l == Leaf::Claude && !self.soft).then_some(Field::Ask));
                if l == Leaf::Claude {
                    self.st.ask.unread = false;
                    self.after(Tick::Limits, 0);
                }
                self.dirty |= topic::VIEW;
            }
            Act::Ask => self.submit(Field::Ask),
            Act::AskThis(s) => self.ask(tr(s).into()),
            Act::AskAbout(id) => {
                let all = self.st.extras(&self.st.together(id));
                self.hand_over(all);
            }
            Act::AskWithout(i) => {
                if i < self.st.ask.with.len() {
                    self.st.ask.with.remove(i);
                }
                self.dirty |= topic::VIEW;
            }
            Act::AskStop => self.stop_asking(),
            Act::AskNew => {
                self.stop_asking();
                self.st.ask = Ask { run: self.st.ask.run, plan: self.st.ask.plan.take(), ..Default::default() };
                self.dirty |= topic::VIEW;
            }
            Act::Stretch => self.set(|c| c.ai.height = if c.ai.height > 0.0 { 0.0 } else { crate::views::island::LONG }),
            Act::AskCopy(i) => {
                if self.st.ask.said.get(i).is_some_and(|s| self.copy(&smooth_core::ask::plain(&s.answer))) {
                    self.say(tr("Copied"), "");
                }
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => self.throw(id),
            Act::Convert(kind) => self.convert(kind),
            Act::ConvertPick(id) => {
                self.put_forward(self.st.together(id));
                self.unmark();
                if self.panel() != Some(&What::Home) {
                    self.open(What::Home, None, None);
                }
                self.st.leaf = Leaf::Stash;
            }
            Act::ConvertNew => self.put_forward(vec![]),
            Act::ConvertStop => {
                if let Some(a) = self.converting.take() {
                    a.stop();
                    // What is already on its way is of no interest any more.
                    self.st.making.run += 1;
                    self.st.making.busy = None;
                    self.dirty |= topic::VIEW;
                }
            }
            Act::Unmark => self.unmark(),
            Act::Mark(id) => {
                let all: Vec<u64> = self.st.stash.items.iter().map(|i| i.id).collect();
                self.st.marks.retain(|m| all.contains(m));
                smooth_core::stash::mark(&mut self.st.marks, &all, id, !self.run.hands_off && util::down(windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT));
                self.dirty |= topic::VIEW;
            }
            Act::MarkAll => {
                self.st.marks = crate::views::island::shown(&self.st).map(|i| i.id).collect();
                self.dirty |= topic::VIEW;
            }
            Act::StashClear => {
                self.unmark();
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesDismiss(p) => {
                let ids: Vec<u32> = self.st.spans().into_iter().filter(|s| s.0 == p).flat_map(|s| s.1).map(|n| n.id).collect();
                self.st.notes.retain(|n| !ids.contains(&n.id));
                self.st.toast.take_if(|t| ids.contains(&t.note.id));
                self.st.folded.retain(|f| *f != p);
                self.to.notes(notify::Cmd::Remove(ids));
                self.dirty |= topic::NOTES;
            }
            Act::NotesFold(p) => {
                match self.st.folded.iter().position(|f| *f == p) {
                    Some(i) => drop(self.st.folded.remove(i)),
                    None => self.st.folded.push(p),
                }
                self.dirty |= topic::NOTES;
            }
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                if self.panel() == Some(&What::Home) && self.st.leaf == Leaf::Home {
                    self.st.leaf = Leaf::Calendar;
                }
                self.turn_to(d);
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::Link(id, on) => {
                (self.st.net.linking, self.st.net.unlinked) = (Some(id), None);
                let _ = self.to.net.send(net::Cmd::Link(id, on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Hello => self.hello(),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(vec![id]));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Ask => {
                if text.is_empty() || self.st.ask.busy {
                    return;
                }
                clear(self);
                self.ask(text);
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github | Field::Group => self.set_field(None),
        }
    }
    /// Put a question to Claude, with all that is there for it.
    fn ask(&mut self, question: String) {
        let a = &mut self.st.ask;
        if a.busy {
            return;
        }
        (a.run, a.busy) = (a.run + 1, true);
        let with = std::mem::take(&mut a.with);
        a.said.push(Said { question: question.clone(), with: with.clone(), ..Default::default() });
        self.asking = Some(jobs::ask(&self.link, a.run, question, with, a.session.clone(), self.st.cfg.ai.operate));
        self.dirty |= topic::VIEW;
    }
    /// Carry out what Claude ordered with its last answer, and note below it what came of that.
    pub fn obey(&mut self) {
        let Some(last) = self.st.ask.said.last().filter(|s| !s.failed && self.st.cfg.ai.operate) else { return };
        let files = self.st.ask.said.iter().any(|s| !s.with.is_empty());
        let mut done = vec![];
        for o in smooth_core::orders::orders(&last.answer) {
            let o = o.filter(|o| !files || o.harmless());
            done.push(o.and_then(|o| self.order(o)).map_or_else(|| (tr("Could not be done").into(), false), |words| (words, true)));
        }
        if let Some(s) = self.st.ask.said.last_mut() {
            s.done = done;
        }
        self.dirty |= topic::VIEW;
    }
    /// Does it and says what that was. `None`: it is not possible here.
    fn order(&mut self, o: Order) -> Option<String> {
        let switch = |on: bool| if on { tr("On") } else { tr("Off") };
        let share = |v: f32| smooth_core::i18n::percent((v * 100.0).round());
        let at = self.keyboard();
        Some(match o {
            Order::Timer(s) => {
                self.act(Act::Timer(s), at);
                format!("{}: {}", tr("Timer"), smooth_core::i18n::exact(s))
            }
            Order::Focus => {
                self.act(Act::Focus, at);
                tr("Focus").into()
            }
            Order::TimerStop => {
                self.st.timer.as_ref()?;
                self.act(Act::TimerStop, at);
                format!("{}: {}", tr("Timer"), tr("Stop"))
            }
            Order::Dark(dark) => {
                use smooth_core::config::Theme;
                self.set(|c| c.look.theme = if dark { Theme::Dark } else { Theme::Light });
                format!("{}: {}", tr("Theme"), if dark { tr("Dark") } else { tr("Light") })
            }
            Order::Volume(v) => {
                self.slide_to(&Slide::Volume, v);
                format!("{}: {}", tr("Volume"), share(v))
            }
            Order::Mute(on) => {
                if self.st.sound.muted != on {
                    self.act(Act::Mute, at);
                }
                if on { tr("Mute") } else { tr("Unmute") }.into()
            }
            Order::Brightness(v) => {
                let here = self.here();
                let screen = self.st.screens.iter().find(|s| s.monitor == here).or(self.st.screens.first())?.monitor;
                // All the way down there would be nothing to see any more.
                let v = v.max(0.05);
                self.slide_to(&Slide::Brightness(screen), v);
                format!("{}: {}", tr("Brightness"), share(v))
            }
            Order::Quiet(on) => {
                self.set(|c| c.alerts.do_not_disturb = on);
                format!("{}: {}", tr("Quiet"), switch(on))
            }
            Order::Bluetooth(on) => {
                self.st.net.bluetooth?;
                self.act(Act::Bluetooth(on), at);
                format!("Bluetooth: {}", switch(on))
            }
            Order::Play(on) => {
                if self.st.track.as_ref()?.playing != on {
                    self.act(Act::Media(media::Cmd::Toggle), at);
                }
                if on { tr("Play") } else { tr("Pause") }.into()
            }
            Order::Next => {
                self.st.track.as_ref().filter(|t| t.can_next)?;
                self.act(Act::Media(media::Cmd::Next), at);
                tr("Next").into()
            }
            Order::Previous => {
                self.st.track.as_ref().filter(|t| t.can_prev)?;
                self.act(Act::Media(media::Cmd::Prev), at);
                tr("Previous").into()
            }
            Order::Todo(day, text) => {
                let words = format!("{}: {text}", tr("Add a to-do"));
                self.st.todos.push(Todo { text, done: false, day });
                self.todos_changed();
                words
            }
            Order::Ticked(text) => {
                let open: Vec<usize> = (0..self.st.todos.len()).filter(|i| !self.st.todos[*i].done).collect();
                let i = open[smooth_core::orders::called(open.iter().map(|i| self.st.todos[*i].text.as_str()), &text)?];
                self.act(Act::TodoDone(i), at);
                format!("{}: {}", tr("Done"), self.st.todos[i].text)
            }
            Order::Event(start, title) => {
                let (day, time) = (smooth_core::date::Date::of(start), self.st.clock(smooth_core::date::minutes(start)));
                let words = format!("{}: {title}, {} {time}", tr("Calendar"), smooth_core::i18n::long_date(day));
                self.st.own.push(OwnEvent { title, start });
                self.events_changed();
                words
            }
            Order::App(name) => {
                let i = smooth_core::orders::called(self.st.apps.iter().map(|a| a.name.as_str()), &name)?;
                let (id, name) = (self.st.apps[i].id.clone(), self.st.apps[i].name.clone());
                self.launch(id, false);
                format!("{}: {name}", tr("Open"))
            }
        })
    }
    /// What was said so far stays. A question nothing was said to goes back to where it was written.
    fn stop_asking(&mut self) {
        let Some(a) = self.asking.take() else { return };
        a.stop();
        self.st.ask.busy = false;
        if let Some(s) = self.st.ask.said.pop_if(|s| s.answer.is_empty()) {
            if self.st.draft(Field::Ask).is_empty() {
                self.st.drafts.insert(Field::Ask, TextBox::new(&s.question));
            }
            if self.st.ask.with.is_empty() {
                self.st.ask.with = s.with;
            }
        }
        self.dirty |= topic::VIEW | topic::EDIT;
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Group => {
                let id = self.st.naming;
                self.set(|c| c.look.groups.iter_mut().filter(|g| g.id == id).for_each(|g| g.name.clone_from(&t)))
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
