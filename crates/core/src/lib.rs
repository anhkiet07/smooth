//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod ask;
pub mod bubble;
pub mod calc;
pub mod codes;
pub mod config;
pub mod convert;
pub mod date;
pub mod downloads;
pub mod edit;
pub mod feeds;
pub mod groups;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod looks;
pub mod lyrics;
pub mod month;
pub mod orders;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod spans;
pub mod stash;
pub mod store;
pub mod swipe;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;

pub use smooth_shapes::{color, geom, lens, rect, script, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
