//! Core logic for Eleon Hunter.
//!
//! Everything here is independent from the desktop shell. The screen reading
//! and input code only exists on Windows; the pure helpers (names, trail,
//! vision, sound) build and are tested on every platform.

pub mod name;
pub mod rng;
pub mod route;
pub mod sound;
pub mod trail;
pub mod vision;

#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use engine::{start, start_with, HuntControl, HuntEvent, HuntOptions};

/// Route recorder (the user walks, the app writes the steps down).
#[cfg(windows)]
pub use win::recorder::{cancel_recording, recording_status, set_ignored_keys, start_recording, take_recording};

#[cfg(not(windows))]
mod recorder_stub {
    use crate::route::{RecStatus, RouteStep};

    pub fn start_recording() -> Result<(), String> {
        Err("Recording a route only works on Windows 10 or 11.".to_string())
    }

    pub fn take_recording() -> Vec<RouteStep> {
        Vec::new()
    }

    pub fn cancel_recording() {}

    pub fn set_ignored_keys(_codes: &[u32]) {}

    pub fn recording_status() -> RecStatus {
        RecStatus::default()
    }
}

#[cfg(not(windows))]
pub use recorder_stub::{cancel_recording, recording_status, set_ignored_keys, start_recording, take_recording};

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
