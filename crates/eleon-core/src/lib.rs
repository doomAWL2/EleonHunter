//! Core logic for Eleon Hunter.
//!
//! Everything here is independent from the desktop shell. The screen reading
//! and input code only exists on Windows; the pure helpers (names, trail,
//! vision, sound) build and are tested on every platform.

pub mod name;
pub mod rng;
pub mod sound;
pub mod trail;
pub mod vision;

#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use engine::{start, HuntControl, HuntEvent};

/// Global F6 / F7 checks used by the app shell.
pub mod hotkeys {
    #[cfg(windows)]
    pub fn f6_down() -> bool {
        crate::win::input::f6_down()
    }
    #[cfg(windows)]
    pub fn f7_down() -> bool {
        crate::win::input::f7_down()
    }
    #[cfg(not(windows))]
    pub fn f6_down() -> bool {
        false
    }
    #[cfg(not(windows))]
    pub fn f7_down() -> bool {
        false
    }
}

#[cfg(not(windows))]
mod engine_stub;
#[cfg(not(windows))]
pub use engine_stub::{start, HuntControl, HuntEvent};
