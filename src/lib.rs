//! Library for moving or swapping all windows between monitors.
//!
//! Every module except `win32` is platform independent and can be tested anywhere.

pub mod chord;
pub mod cli;
pub mod command;
pub mod config;
pub mod filter;
pub mod geometry;
pub mod hotkey;
pub mod icon;
pub mod menu;
pub mod model;
pub mod numbering;
pub mod planner;
#[cfg(windows)]
pub mod win32;

/// Version of this build. Release builds get theirs from the release workflow.
pub const VERSION: &str = match option_env!("SCREENSHIFT_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
