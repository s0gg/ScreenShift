//! Library for moving or swapping all windows between monitors.
//!
//! Every module except `win32` is platform independent and can be tested anywhere.

pub mod command;
pub mod geometry;
pub mod model;
pub mod planner;
