//! Windows shell integration for WowOS.
//!
//! Everything that talks to Windows lives here: displays, other apps' windows, icons, the
//! wallpaper, the taskbar. Nothing in this crate knows how the interface is drawn, so the same
//! code can sit behind a web interface today and a native one later.
//!
//! Units: rectangles named `PxRect` are physical pixels on the virtual screen. Rectangles in
//! [`model`] say which unit they use.

pub mod actions;
pub mod appbar;
pub mod appearance;
pub mod apps;
pub mod autostart;
pub mod awake;
pub mod catalog;
pub mod com;
pub mod contents;
pub mod control;
pub mod corners;
pub mod displays;
pub mod dock_follow;
pub mod dock_hide;
pub mod dock_metrics;
pub mod dock_model;
pub mod drops;
pub mod explorer;
pub mod files;
pub mod folders;
pub mod games;
pub mod geometry;
pub mod glass_around;
pub mod glass_steps;
pub mod guard;
pub mod icons;
pub mod imaging;
pub mod instance;
pub mod journal;
pub mod keys;
pub mod layout;
pub mod load;
pub mod model;
pub mod newest;
pub mod open_with;
pub mod pdf;
pub mod place;
pub mod places;
pub mod radios;
pub mod registry;
pub mod runloop;
pub mod second_click;
pub mod settings;
pub mod sound;
pub mod space;
pub mod status;
pub mod surface;
pub mod switcher;
pub mod taskbar;
pub mod thumbnail;
pub mod tiles;
pub mod tracker;
pub mod util;
pub mod wallpaper;
pub mod wallpaper_change;

pub use geometry::PxRect;
