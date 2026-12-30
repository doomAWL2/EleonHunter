//! Route recorder: listens to the user's own keyboard and mouse with Raw
//! Input while recording, so a walked path can be saved and followed later.
//! Raw Input is used (not cursor polling) because Roblox locks the cursor
//! while the right mouse button is held, so the cursor position does not show
//! how far the camera turned.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Instant;

use crate::route::{RecStatus, RouteStep, MAX_ROUTE_SECONDS, MAX_ROUTE_STEPS, MAX_ROUTE_STEP_SECONDS};

/// True while a route is being recorded. The window thread checks this first
/// so mouse moves do nothing (and take no lock) when not recording.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static THREAD_STARTED: AtomicBool = AtomicBool::new(false);

/// Virtual-key codes that are never written into a route: the Start and Stop
/// keys of the app (whatever they are set to in Settings).
static IGNORED: Mutex<Vec<u16>> = Mutex::new(Vec::new());

/// Remember the keys that start and stop actions in the app. They are not
/// part of a recorded route, even when the user picks W, A, S or D for them.
pub fn set_ignored_keys(codes: &[u32]) {
    let mut list = IGNORED.lock().unwrap();
    list.clear();
    for code in codes {
        if (1..=0xFF).contains(code) {
            list.push(*code as u16);
        }
    }
}

struct State {
    active: bool,
    started: Option<Instant>,
    slice_start: Option<Instant>,
    steps: Vec<RouteStep>,
    keys: Vec<char>,
    turn: i32,
    right: bool,
    last_status: RecStatus,
}

impl State {
    const fn new() -> Self {
        State {
            active: false,
            started: None,
            slice_start: None,
            steps: Vec::new(),
            keys: Vec::new(),
            turn: 0,
            right: false,
            last_status: RecStatus {
                recording: false,
                seconds: 0.0,
                steps: 0,
            },
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());

/// Finish the current slice of movement and start a new one. The slice is
/// kept when a key was held or the camera turned during it.
fn close_slice(st: &mut State, now: Instant) {
    if let Some(start) = st.slice_start {
        let secs = now.saturating_duration_since(start).as_secs_f32();
        if !st.keys.is_empty() || st.turn != 0 {
            let total: f32 = st.steps.iter().map(|s| s.seconds).sum();
            if st.steps.len() < MAX_ROUTE_STEPS && total < MAX_ROUTE_SECONDS {
                let seconds = ((secs.clamp(0.0, MAX_ROUTE_STEP_SECONDS)) * 1000.0).round() / 1000.0;
                if seconds > 0.0 || st.turn != 0 {
                    st.steps.push(RouteStep {
                        seconds,
                        keys: st.keys.clone(),
                        turn: st.turn,
                    });
                }
            }
        }
    }
    st.slice_start = Some(now);
    st.turn = 0;
}

fn record_key(vk: u16, up: bool) {
    // The app's own Start/Stop keys (as set in Settings) never become steps.
    if IGNORED.lock().unwrap().contains(&vk) {
        return;
    }
    let key = match vk {
        0x57 => 'w',
        0x41 => 'a',
        0x53 => 's',
        0x44 => 'd',
        _ => return,
    };
    let now = Instant::now();
    let mut st = STATE.lock().unwrap();
    if !st.active {
        return;
    }
    close_slice(&mut st, now);
    if up {
        st.keys.retain(|k| *k != key);
    } else if !st.keys.contains(&key) {
        st.keys.push(key);
    }
}

fn record_right_button(down: bool) {
    let now = Instant::now();
    let mut st = STATE.lock().unwrap();
    if !st.active || st.right == down {
        return;
    }
    close_slice(&mut st, now);
    st.right = down;
}

fn record_mouse_move(dx: i32) {
    if dx == 0 {
        return;
    }
    let now = Instant::now();
    let mut st = STATE.lock().unwrap();
    if !st.active || !st.right {
        // The camera only turns while the right mouse button is held.
        return;
    }
    st.turn = st.turn.saturating_add(dx).clamp(-MAX_ROUTE_TURN, MAX_ROUTE_TURN);
    // Cut long camera turns into short steps so walking and turning stay
    // close to what was recorded.
    let slice = st.slice_start.map(|s| now.saturating_duration_since(s).as_secs_f32()).unwrap_or(0.0);
    if slice >= 0.2 {
        close_slice(&mut st, now);
    }
}

const MAX_ROUTE_TURN: i32 = crate::route::MAX_ROUTE_TURN;

/// Start recording the user's keys and camera turns. Fails only when the
/// Raw Input window cannot be set up.
pub fn start_recording() -> Result<(), String> {
    ensure_thread()?;
    let now = Instant::now();
    let mut st = STATE.lock().unwrap();
    if st.active {
        return Err("Already recording a route.".to_string());
    }
    *st = State {
        active: true,
        started: Some(now),
        slice_start: Some(now),
        steps: Vec::new(),
        keys: Vec::new(),
        turn: 0,
        right: false,
        last_status: RecStatus::default(),
    };
    ACTIVE.store(true, Ordering::SeqCst);
    Ok(())
}

/// Stop recording and return the steps walked so far. Keys still held when
/// recording stops are closed at this moment.
pub fn take_recording() -> Vec<RouteStep> {
    ACTIVE.store(false, Ordering::SeqCst);
    let now = Instant::now();
    let mut st = STATE.lock().unwrap();
    if !st.active {
        return Vec::new();
    }
    close_slice(&mut st, now);
    st.active = false;
    st.keys.clear();
    st.turn = 0;
    st.right = false;
    let seconds = st.started.map(|s| now.saturating_duration_since(s).as_secs_f32()).unwrap_or(0.0);
    let steps = std::mem::take(&mut st.steps);
    st.started = None;
    st.last_status = RecStatus {
        recording: false,
        seconds,
        steps: steps.len() as u32,
    };
    steps
}

/// Stop recording and throw the steps away.
pub fn cancel_recording() {
    ACTIVE.store(false, Ordering::SeqCst);
    let mut st = STATE.lock().unwrap();
    st.active = false;
    st.steps.clear();
    st.keys.clear();
    st.turn = 0;
    st.right = false;
    st.started = None;
    st.last_status = RecStatus::default();
}

/// Seconds recorded and steps so far, for the Hunter page.
pub fn recording_status() -> RecStatus {
    let st = STATE.lock().unwrap();
    if !st.active {
        return st.last_status;
    }
    let now = Instant::now();
    let seconds = st.started.map(|s| now.saturating_duration_since(s).as_secs_f32()).unwrap_or(0.0);
    let mut steps = st.steps.len() as u32;
    if !st.keys.is_empty() || st.turn != 0 {
        steps += 1;
    }
    RecStatus {
        recording: true,
        seconds,
        steps,
    }
}

fn ensure_thread() -> Result<(), String> {
    if THREAD_STARTED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let spawned = std::thread::Builder::new()
        .name("eleon-recorder".to_string())
        .spawn(move || unsafe {
            run_window(tx);
        });
    if let Err(err) = spawned {
        THREAD_STARTED.store(false, Ordering::SeqCst);
        return Err(format!("Could not start the route recorder: {err}"));
    }
    match rx.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(message)) => {
            THREAD_STARTED.store(false, Ordering::SeqCst);
            Err(message)
        }
        Err(_) => {
            THREAD_STARTED.store(false, Ordering::SeqCst);
            Err("The route recorder did not start.".to_string())
        }
    }
}

#[cfg(windows)]
mod raw {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::Sender;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::{
        GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
        RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, RegisterClassExW,
        TranslateMessage, HICON, HCURSOR, MSG, WINDOW_EX_STYLE, WM_INPUT, WNDCLASSEXW,
        WNDCLASS_STYLES, WS_OVERLAPPED,
    };

    use super::{record_key, record_mouse_move, record_right_button, ACTIVE};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[repr(C, align(8))]
    struct RawBuf([u8; 128]);

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_INPUT {
            if ACTIVE.load(Ordering::Relaxed) {
                handle_raw_input(lparam);
            }
            // Windows needs DefWindowProc for WM_INPUT to do its cleanup.
            let _ = DefWindowProcW(hwnd, msg, wparam, lparam);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe fn handle_raw_input(lparam: LPARAM) {
        let mut size: u32 = 0;
        let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let handle = HRAWINPUT(lparam.0 as *mut c_void);
        if GetRawInputData(handle, RID_INPUT, None, &mut size, header_size) == u32::MAX || size == 0 {
            return;
        }
        let mut buf = RawBuf([0u8; 128]);
        if size as usize > buf.0.len() {
            return;
        }
        let mut got = size;
        if GetRawInputData(
            handle,
            RID_INPUT,
            Some(buf.0.as_mut_ptr() as *mut c_void),
            &mut got,
            header_size,
        ) != size
        {
            return;
        }
        let raw = &*(buf.0.as_ptr() as *const RAWINPUT);
        if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
            let k = raw.data.keyboard;
            // Bit 0 set means the key was let go.
            record_key(k.VKey, (k.Flags & 0x01) != 0);
        } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
            let m = raw.data.mouse;
            let flags = m.Anonymous.Anonymous.usButtonFlags;
            const RI_MOUSE_RIGHT_BUTTON_DOWN: u16 = 0x0008;
            const RI_MOUSE_RIGHT_BUTTON_UP: u16 = 0x0010;
            if flags & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
                record_right_button(true);
            }
            if flags & RI_MOUSE_RIGHT_BUTTON_UP != 0 {
                record_right_button(false);
            }
            // Absolute mouse moves (tablets, remote desktop) are not camera turns.
            if (m.usFlags.0 & 0x01) == 0 {
                record_mouse_move(m.lLastX);
            }
        }
    }

    /// Create the hidden Raw Input window on this thread, report the result,
    /// then pump messages until the process ends.
    pub unsafe fn run_window(tx: Sender<Result<(), String>>) {
        let class_name = wide("EleonHunterRouteRecorder");
        let instance = GetModuleHandleW(None)
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: HICON::default(),
            hCursor: HCURSOR::default(),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hIconSm: HICON::default(),
        };
        if RegisterClassExW(&wc) == 0 {
            let code = GetLastError().0;
            let _ = tx.send(Err(format!(
                "Could not set up the route recorder (Windows error {code})."
            )));
            return;
        }
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                let _ = tx.send(Err(format!("Could not set up the route recorder ({err}).")));
                return;
            }
        };
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x06, // keyboard
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
            RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x02, // mouse
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
        ];
        if let Err(err) = RegisterRawInputDevices(&devices, std::mem::size_of::<RAWINPUTDEVICE>() as u32) {
            let _ = tx.send(Err(format!(
                "Windows did not allow raw keyboard and mouse recording ({err})."
            )));
            let _ = DestroyWindow(hwnd);
            return;
        }
        let _ = tx.send(Ok(()));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(windows)]
unsafe fn run_window(tx: mpsc::Sender<Result<(), String>>) {
    raw::run_window(tx);
}

#[cfg(not(windows))]
unsafe fn run_window(tx: mpsc::Sender<Result<(), String>>) {
    let _ = tx.send(Err("Recording a route only works on Windows 10 or 11.".to_string()));
}
