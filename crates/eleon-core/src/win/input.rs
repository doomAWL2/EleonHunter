//! Keyboard and mouse input with SendInput. Scan codes are used for WASD so
//! the game reads them the same way it reads a real keyboard.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use super::screen::screen_size;

/// Tick count right after the last input Eleon Hunter sent itself. Used to
/// tell our own moves apart from the user's keyboard and mouse.
static OWN_INPUT_TICK: AtomicU32 = AtomicU32::new(0);

fn send(input: INPUT) {
    unsafe {
        let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        OWN_INPUT_TICK.store(GetTickCount(), Ordering::Relaxed);
    }
}

/// Windows tick count of the last keyboard or mouse input of any kind
/// (the user's or ours). 0 when Windows does not give one.
pub fn last_input_tick() -> u32 {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut info).as_bool() {
            info.dwTime
        } else {
            0
        }
    }
}

/// Tick count of the last input Eleon Hunter sent itself.
pub fn own_input_tick() -> u32 {
    OWN_INPUT_TICK.load(Ordering::Relaxed)
}

fn key_event(scan: u16, up: bool) {
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

fn scan_code(key: char) -> Option<u16> {
    match key.to_ascii_lowercase() {
        'w' => Some(0x11),
        'a' => Some(0x1E),
        's' => Some(0x1F),
        'd' => Some(0x20),
        ' ' => Some(0x39), // Space (Jump)
        _ => None,
    }
}

/// Let go of every key and mouse button the hunter can press. Used when a
/// hunt ends in an unexpected way, so nothing stays held down.
pub fn release_all() {
    for key in ['w', 'a', 's', 'd', ' '] {
        key_up(key);
    }
    left_up();
    right_up();
}

/// Press and release a key once (used by anti-AFK to Jump).
pub fn tap_key(key: char) {
    key_down(key);
    std::thread::sleep(Duration::from_millis(70));
    key_up(key);
}

pub fn key_down(key: char) {
    if let Some(scan) = scan_code(key) {
        key_event(scan, false);
    }
}

pub fn key_up(key: char) {
    if let Some(scan) = scan_code(key) {
        key_event(scan, true);
    }
}

fn mouse(dx: i32, dy: i32, data: u32, flags: MOUSE_EVENT_FLAGS) {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

/// Move the cursor to an absolute screen pixel.
pub fn move_to(x: i32, y: i32) {
    let (width, height) = screen_size();
    let nx = (x as f32 * 65535.0 / (width - 1).max(1) as f32).round() as i32;
    let ny = (y as f32 * 65535.0 / (height - 1).max(1) as f32).round() as i32;
    mouse(
        nx.clamp(0, 65535),
        ny.clamp(0, 65535),
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
    );
}

/// Move the cursor relative to its current position (camera turning).
pub fn move_rel(dx: i32, dy: i32) {
    mouse(dx, dy, 0, MOUSEEVENTF_MOVE);
}

pub fn left_down() {
    mouse(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
}

pub fn left_up() {
    mouse(0, 0, 0, MOUSEEVENTF_LEFTUP);
}

pub fn right_down() {
    mouse(0, 0, 0, MOUSEEVENTF_RIGHTDOWN);
}

pub fn right_up() {
    mouse(0, 0, 0, MOUSEEVENTF_RIGHTUP);
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

/// True while the key with this Windows virtual-key code is held down.
pub fn key_down_vk(vk: u32) -> bool {
    if !(1..=254).contains(&vk) {
        return false;
    }
    is_down(VIRTUAL_KEY(vk as u16))
}
