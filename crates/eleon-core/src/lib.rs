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
pub use engine::{start, start_with, HuntControl, HuntEvent, HuntOptions};

/// Global keybind checks used by the app shell. `vk` is a Windows
/// virtual-key code (for example 0x75 = F6); the user can change it in Settings.
pub mod hotkeys {
    #[cfg(windows)]
    pub fn key_down(vk: u32) -> bool {
        crate::win::input::key_down_vk(vk)
    }
    #[cfg(not(windows))]
    pub fn key_down(_vk: u32) -> bool {
        false
    }
}

#[cfg(not(windows))]
mod engine_stub;
#[cfg(not(windows))]
pub use engine_stub::{start, start_with, HuntControl, HuntEvent, HuntOptions};
