//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::ask::{Extra, Said, Step};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::convert;
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::groups::Group;
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::lyrics::Song;
use smooth_core::release::{Release, Version};
use smooth_core::spans::{self, Part};
use smooth_core::stash::{Sort, Stash, StashKind};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// Only the music, out of its widget on the desktop.
    Player,
    /// A greeting, written by hand.
    Hello(&'static str),
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    /// The same, pulled out of the upper right corner.
    Drawer(Quick),
    Widget(Island),
    Weather,
    /// The month and what is planned, above the clock.
    Calendar,
    /// The windows of one app.
    Windows(String),
    /// The apps of a group on the desktop.
    Group(u32),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
}

/// How the robot in the pill feels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Curious,
    Happy,
    Wink,
    Love,
    Surprised,
    Sleepy,
    Hungry,
    /// Until there is an answer.
    Thinking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// A group on the desktop, and the app in it that was clicked.
    Group(u32, Option<String>),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    /// The languages to choose from.
    Language,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 11] = [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

/// The conversation with Claude.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub said: Vec<Said>,
    /// What Claude Code calls it.
    pub session: Option<String>,
    /// Which answer is awaited; what still comes of another one is not wanted any more.
    pub run: u64,
    pub busy: bool,
    /// Nobody has seen the last answer yet.
    pub unread: bool,
    /// What goes along with the next question.
    pub with: Vec<Extra>,
    /// Something is being held over the place that takes it.
    pub over: bool,
    /// The limits as they were told with an answer.
    pub plan: Option<Plan>,
}
impl Ask {
    /// How the robot takes it.
    pub fn mood(&self) -> Mood {
        match self.said.last() {
            _ if self.busy => Mood::Thinking,
            Some(s) if s.failed => Mood::Surprised,
            Some(_) => Mood::Happy,
            None => Mood::Curious,
        }
    }
    /// Take what has come. `true` when that was the end of it.
    pub fn take(&mut self, run: u64, step: Step) -> bool {
        if !self.busy || run != self.run {
            return false;
        }
        let Some(last) = self.said.last_mut() else { return false };
        match step {
            Step::Text(t) => last.answer += &t,
            Step::Limits(p) => self.plan = Some(p),
            Step::Done(session) => {
                (self.session, self.busy) = (Some(session), false);
                if last.answer.trim().is_empty() {
                    (last.answer, last.failed) = (tr("Claude gave no answer").into(), true);
                }
            }
            Step::Failed(why) => {
                self.busy = false;
                // What was already said stays.
                if last.answer.trim().is_empty() {
                    last.answer = if why.trim().is_empty() { tr("Claude gave no answer").into() } else { why };
                }
                last.failed = true;
            }
        }
        !self.busy
    }
}

/// Where things of the stash are thrown away.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bin {
    /// Something of the stash hangs on the pointer.
    pub held: bool,
    /// How close that is, from 0 to 1.
    pub near: f32,
    pub over: bool,
}

/// Files of the stash that become other files.
#[derive(Clone, Debug, Default)]
pub struct Making {
    /// What of the stash it is about.
    pub picked: Vec<u64>,
    /// Something is being held over the box.
    pub over: bool,
    /// The files on the pointer, wherever they come from.
    pub held: Vec<String>,
    /// How far the donut with the choices has opened, from 0 to 1, and which piece is pointed at.
    pub open: f32,
    pub aim: Option<usize>,
    /// Filee is installed.
    pub there: bool,
    /// What Filee offers for an ending. `None` while it is being asked.
    pub known: HashMap<String, Option<convert::Kind>>,
    /// Which run is awaited; what still comes of another one is not wanted any more.
    pub run: u64,
    /// What is being made, and how far that is.
    pub busy: Option<(String, f32)>,
    /// The thing in the stash that came of the last one.
    pub made: Option<u64>,
    /// Why there is none.
    pub failed: Option<String>,
    /// Nobody has seen how it ended yet.
    pub unread: bool,
}

/// The pages of the pill's panel when it is wide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaf {
    #[default]
    Home,
    Music,
    Weather,
    Calendar,
    Todo,
    Focus,
    Stash,
    Notes,
    Claude,
    Controls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    /// The name of a group.
    Group,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// A question to Claude.
    Ask,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
    PillWidth,
    PillEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    /// Into a group on the desktop, or a new one.
    Group(String, Option<u32>),
    Ungroup(String),
    DropGroup(u32),
    /// Spread a stack on the desktop, or gather it.
    Stack(u32),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    ShowDesktop,
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// A page of the wide panel.
    Leaf(Leaf),
    Ask,
    AskStop,
    /// Forget the conversation and begin another.
    AskNew,
    AskCopy(usize),
    /// Put this to Claude right away.
    AskThis(&'static str),
    /// Take something of the stash along to Claude, and leave something there again.
    AskAbout(u64),
    AskWithout(usize),
    /// The lower edge of that page, to pull it longer. A click makes it tall, or as it was.
    Stretch,
    /// What the drawer is held by.
    Grip,
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// Choose nothing any more.
    Unmark,
    /// Choose this one too, or not any more.
    Mark(u64),
    MarkAll,
    /// Make files of this kind of something in the stash.
    Convert(String),
    /// Ask on its page what it should become.
    ConvertPick(u64),
    /// Back to where a file can be chosen.
    ConvertNew,
    ConvertStop,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    /// All notifications of one span of time.
    NotesDismiss(Part),
    /// Show or put away what is below its heading.
    NotesFold(Part),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    /// Connect this Bluetooth device, or let go of it.
    Link(u128, bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    /// Greet by hand in the pill, or end that.
    Hello,
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    Claude,
    Stash,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// A word about the computer itself, for a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// The charger is in, or out.
    Plugged(bool),
    /// The battery runs low.
    Low,
    /// A Bluetooth device, and whether it is there.
    Device(String, bool),
    Caps(bool),
}

/// What tells one song from another.
pub fn song_key(t: &os::media::Track) -> String {
    format!("{}\n{}", t.title, t.artist)
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Notice(Notice),
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// For a black pill, and what opens from it.
    pub ink: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    /// Those of which only the heading is shown.
    pub folded: Vec<Part>,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    /// Until when it says hello, if that is not all it has to say.
    pub hello: Option<Instant>,
    /// The robot that has taken the place of the time, and how often it came.
    pub bot: Option<Mood>,
    pub visits: usize,
    pub notice: Option<(Notice, Instant)>,
    /// Caps Lock, when it was last looked at.
    pub caps: bool,
    /// What was asked for, and the recordings that came back.
    pub lyrics: Option<(String, Vec<Song>)>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub leaf: Leaf,
    /// Which side it came from: 1 for the right.
    pub side: i32,
    pub ask: Ask,
    pub making: Making,
    pub bin: Bin,
    /// What is chosen in the stash. While there is something, clicks choose instead of opening.
    pub marks: Vec<u64>,
    /// The page with Claude is being pulled to this height.
    pub stretch: Option<f32>,
    /// What is open came from a widget on the desktop, and stands in the middle of the screen.
    pub central: bool,
    /// A box is being drawn around things of the stash.
    pub sweeping: bool,
    pub day: Date,
    pub month: bool,
    /// How many weeks the month hangs below its place, and since when it glides back from where.
    pub pull: f32,
    pub glide: Option<(f32, Instant)>,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub desktop: smooth_core::groups::Contents,
    /// The stack on the desktop that is spread.
    pub stack: Option<u32>,
    /// The group whose name is in the field.
    pub naming: u32,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub on_desk: Seen,
    pub claude_ready: bool,
    pub autostart: bool,
}

/// What stands on the desktop with no window over it. The bar of that screen need not say it again.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Seen {
    pub clock: bool,
    pub weather: bool,
    pub calendar: bool,
    pub battery: bool,
    pub load: bool,
    pub music: bool,
}

impl State {
    /// Where this opens: the quick settings come out of the corner once it can be pulled.
    pub fn placed(&self, w: What) -> What {
        match w {
            What::Quick(q) if self.cfg.bar.drawer() => What::Drawer(q),
            w => w,
        }
    }
    /// Whether there is a box to convert files in, next to the stash.
    pub fn converts(&self) -> bool {
        self.cfg.home.convert && self.cfg.home.pages && self.cfg.home.stash
    }
    /// The files in something of the stash.
    pub fn files_of(&self, id: u64) -> Vec<String> {
        match self.stash.get(id).map(|i| &i.kind) {
            Some(StashKind::Files(f)) => f.clone(),
            Some(StashKind::Image(p)) => vec![p.clone()],
            _ => vec![],
        }
    }
    /// What these can become, whether that is still being asked, and whether Filee lacks something for more.
    pub fn choices(&self, files: &[String]) -> (Vec<&'static str>, bool, bool) {
        let known: Option<Vec<_>> = convert::endings(files).map(|e| e.iter().map(|e| self.making.known.get(e).and_then(|k| k.as_ref())).collect());
        let ready: Vec<_> = known.iter().flatten().flatten().copied().collect();
        let asked = known.as_ref().is_some_and(|k| k.len() > ready.len());
        // What one of them can become says nothing about the others.
        (if asked { vec![] } else { convert::choices(&ready) }, asked, ready.iter().any(|k| k.lacks))
    }
    /// The files in the box to be converted.
    pub fn convertible(&self) -> Option<Vec<String>> {
        self.only_files(&self.making.picked).filter(|_| self.converts())
    }
    /// All the files in these, if there is nothing else in them.
    pub fn only_files(&self, ids: &[u64]) -> Option<Vec<String>> {
        let each: Vec<Vec<String>> = ids.iter().map(|id| self.files_of(*id)).collect();
        let mut v = vec![];
        for f in each.iter().flatten() {
            if !v.contains(f) {
                v.push(f.clone());
            }
        }
        (!v.is_empty() && each.iter().all(|e| !e.is_empty())).then_some(v)
    }
    /// What is chosen in the stash, in the order it has there.
    pub fn marked(&self) -> Vec<u64> {
        self.stash.items.iter().map(|i| i.id).filter(|id| self.marks.contains(id)).collect()
    }
    /// What of these Claude can be asked about. A login code is nobody else's business.
    pub fn extras(&self, ids: &[u64]) -> Vec<Extra> {
        let of = |id: &u64| match self.stash.get(*id).map(|i| &i.kind) {
            Some(StashKind::Files(f)) => f.iter().cloned().map(Extra::File).collect(),
            Some(StashKind::Image(p)) => vec![Extra::File(p.clone())],
            Some(StashKind::Text(t)) => vec![Extra::Text(t.clone())],
            _ => vec![],
        };
        ids.iter().flat_map(of).collect()
    }
    /// Whether there is a Claude to ask.
    pub fn asks(&self) -> bool {
        self.cfg.home.pages && self.cfg.ai.ask
    }
    /// What is meant by something done to this one: as in a folder, all that is chosen if it is among them.
    pub fn together(&self, id: u64) -> Vec<u64> {
        if self.marks.contains(&id) {
            self.marked()
        } else {
            vec![id]
        }
    }
    /// What of that is on this screen.
    pub fn seen(&self, monitor: isize) -> Seen {
        if monitor == self.main {
            self.on_desk
        } else {
            Seen::default()
        }
    }
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            ink: Palette::ink(accent),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            folded: vec![],
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            hello: None,
            bot: None,
            visits: 0,
            notice: None,
            caps: false,
            lyrics: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            leaf: Leaf::Home,
            side: 0,
            ask: Ask::default(),
            making: Making::default(),
            bin: Bin::default(),
            marks: vec![],
            sweeping: false,
            stretch: None,
            central: false,
            day: Date::of(now),
            month: false,
            pull: 0.0,
            glide: None,
            drafts: Default::default(),
            field: None,
            desktop: Default::default(),
            stack: None,
            naming: 0,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            on_desk: Seen::default(),
            claude_ready: false,
            autostart: false,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    /// The groups on the desktop, with what is there now.
    pub fn groups(&self) -> Vec<Group> {
        if self.cfg.look.desk_groups {
            smooth_core::groups::shown(&self.cfg.look.groups, &self.desktop)
        } else {
            vec![]
        }
    }
    pub fn group(&self, id: u32) -> Option<Group> {
        self.groups().into_iter().find(|g| g.id == id)
    }
    pub fn group_name<'a>(&self, g: &'a Group) -> &'a str {
        if g.id == smooth_core::groups::REST {
            smooth_core::i18n::tr("Desktop")
        } else if g.name.is_empty() {
            smooth_core::i18n::tr("Group")
        } else {
            &g.name
        }
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let tells = self.cfg.bar.tells();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| tells && *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| tells && *t > now);
        if tells && self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if let Some((n, _)) = self.notice.as_ref().filter(|n| tells && n.1 > now) {
            Pill::Notice(n.clone())
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| tells && c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// Whether there is a greeting: always, or only for the first moments when the pill has better things to show.
    pub fn greets(&self) -> bool {
        !self.cfg.bar.pill_tells_status() || self.hello.is_some_and(|t| t > Instant::now())
    }
    /// The words of the song that plays, if they are wanted and known.
    pub fn words(&self) -> Option<&Song> {
        let t = self.track.as_ref().filter(|_| self.cfg.feeds.lyrics)?;
        let (_, songs) = self.lyrics.as_ref().filter(|l| l.0 == song_key(t))?;
        smooth_core::lyrics::best(songs, t.duration)
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own).filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// The notifications by when they came.
    pub fn spans(&self) -> Vec<(Part, Vec<&os::notify::Note>)> {
        spans::gather(&self.notes, |n| os::util::to_local(n.at), self.now)
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_file_that_is_still_there_can_be_converted() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.stash.push(StashKind::Text("a".into()), 1, None);
        let text = st.stash.items[0].id;
        st.stash.push(StashKind::Files(vec![r"C:\a.docx".into()]), 2, None);
        let file = st.stash.items[0].id;
        st.making.picked = vec![file];
        assert_eq!(st.convertible(), None, "only if it is wanted");
        (st.cfg.home.convert, st.cfg.home.pages) = (true, true);
        assert_eq!(st.convertible(), Some(vec![r"C:\a.docx".into()]));
        st.making.picked = vec![file, text];
        assert_eq!(st.convertible(), None);
        st.making.picked = vec![file];
        assert_eq!(st.together(file), [file]);
        st.marks = vec![text, file];
        assert_eq!(st.together(file), [file, text]);
        st.stash.remove(file);
        assert_eq!(st.convertible(), None);
    }
    #[test]
    fn hello_is_said_once_when_there_is_something_better() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        assert!(st.greets(), "as it always was");
        st.cfg.bar.pill_status = true;
        assert!(!st.greets());
        st.hello = Some(Instant::now() + std::time::Duration::from_secs(60));
        assert!(st.greets());
        st.hello = Some(Instant::now());
        assert!(!st.greets());
        (st.cfg.bar.edge, st.cfg.bar.pill, st.cfg.bar.pill_folded) = (smooth_core::config::Edge::Bottom, smooth_core::config::PillAt::Top, true);
        assert!(!st.cfg.bar.pill_tells_status(), "a line has no room for it");
    }
    #[test]
    fn only_the_awaited_answer_is_taken() {
        let mut a = Ask { said: vec![Said { question: "Why?".into(), ..Default::default() }], run: 2, busy: true, ..Default::default() };
        assert!(!a.take(1, Step::Text("old".into())) && a.said[0].answer.is_empty());
        assert!(!a.take(2, Step::Text("Be".into())) && !a.take(2, Step::Text("cause".into())));
        assert_eq!((a.said[0].answer.as_str(), a.mood()), ("Because", Mood::Thinking));
        assert!(a.take(2, Step::Done("s".into())));
        assert_eq!((a.session.as_deref(), a.mood()), (Some("s"), Mood::Happy));
        // The end of the program after the end of the answer is no news.
        assert!(!a.take(2, Step::Failed(String::new())) && !a.said[0].failed);
    }
    #[test]
    fn quick_settings_have_one_place() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.cfg.bar.edge = smooth_core::config::Edge::Bottom;
        assert_eq!(st.placed(What::Quick(Quick::Wifi)), What::Quick(Quick::Wifi));
        st.cfg.bar.drawer = true;
        assert_eq!(st.placed(What::Quick(Quick::Wifi)), What::Drawer(Quick::Wifi));
        assert_eq!(st.placed(What::Calendar), What::Calendar);
        st.cfg.bar.edge = smooth_core::config::Edge::Top;
        assert_eq!(st.placed(What::Quick(Quick::Main)), What::Quick(Quick::Main), "the corner belongs to the bar");
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false }];
        assert_eq!(st.pill(), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
}
