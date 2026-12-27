//! Eleon Hunter desktop shell.
//!
//! One native window hosts two webviews:
//!  * "app"  - the local UI: sidebar, top bar and the Hunter page (Vite build)
//!  * "wiki" - the live eleonadventure.com page, shown over the content area
//!             when the Wiki tab is open.
//! The Rust side owns the window layout, the hunt process, the global F6/F7
//! hotkeys and the small bridge that lets a "Hunt" button on the Wiki page
//! select an Eleon in the local UI.

mod settings;
mod updater;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, RunEvent, State, WebviewUrl,
    WindowEvent,
};

/// Must match `--topbar-h` and `--sidebar-w` in src/styles.css.
const TOPBAR_HEIGHT: f64 = 44.0;
const SIDEBAR_WIDTH: f64 = 248.0;
const WIKI_URL: &str = "https://eleonadventure.com/";
const WIKI_SCRIPT: &str = include_str!("wiki.js");
const DEFAULT_CATALOG: &str = include_str!("../data/eleons.json");
pub(crate) const APP_WEBVIEW: &str = "app";
const WIKI_WEBVIEW: &str = "wiki";
const MAIN_WINDOW: &str = "main";

/// Set by "Exit" in the tray menu so the close handler lets the window close.
static EXITING: AtomicBool = AtomicBool::new(false);

const TYPE_IDS: [&str; 17] = [
    "basic", "flora", "water", "electric", "fire", "earth", "dark", "frost", "air", "martial", "bug",
    "psychic", "metal", "soul", "fairy", "mystic", "toxic",
];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
enum View {
    Wiki,
    Hunter,
    Settings,
}

#[derive(Clone, Copy)]
struct Layout {
    view: View,
    sidebar_open: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            view: View::Hunter,
            sidebar_open: true,
        }
    }
}

#[derive(Clone, Serialize)]
struct Entry {
    name: String,
    number: Option<u32>,
    types: Vec<String>,
    rarity: Option<String>,
    catchable: bool,
    location: Option<String>,
    sprite: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    from_wiki: Option<bool>,
}

#[derive(Clone, Serialize)]
struct Catalog {
    eleons: Vec<Entry>,
    note: Option<String>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct RawCatalog {
    /// Bumped whenever the bundled starter catalog changes. A local file with
    /// an older version (or no version) is backed up and replaced once.
    #[serde(default)]
    version: u32,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    eleons: Vec<RawEntry>,
}

fn bundled_catalog_version() -> u32 {
    serde_json::from_str::<RawCatalog>(DEFAULT_CATALOG)
        .map(|c| c.version)
        .unwrap_or(0)
}

#[derive(Deserialize)]
struct RawEntry {
    name: String,
    #[serde(default)]
    number: Option<u32>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    rarity: Option<String>,
    #[serde(default)]
    catchable: bool,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    sprite: Option<String>,
}

#[derive(Clone, Serialize)]
struct HuntState {
    view: View,
    running: bool,
    armed: bool,
    target: Option<String>,
    status: String,
    encounters: u32,
    found: bool,
}

#[derive(Clone, Serialize)]
struct LogLine {
    line: String,
}

#[derive(Clone, Serialize)]
struct ViewChanged {
    view: View,
}

/// What the injected Wiki button sends. Only `catchable: true` is accepted.
#[derive(Clone, Deserialize, Serialize)]
struct WikiHunt {
    name: String,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    rarity: Option<String>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    sprite: Option<String>,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    catchable: bool,
}

struct HuntProgress {
    running: bool,
    target: Option<String>,
    status: String,
    encounters: u32,
    found: bool,
}

impl Default for HuntProgress {
    fn default() -> Self {
        HuntProgress {
            running: false,
            target: None,
            status: "Ready.".to_string(),
            encounters: 0,
            found: false,
        }
    }
}

struct RunningHunt {
    control: eleon_core::HuntControl,
}

struct AppState {
    layout: Mutex<Layout>,
    settings: Mutex<settings::Settings>,
    ready_target: Mutex<Option<String>>,
    progress: Mutex<HuntProgress>,
    hunt: Mutex<Option<RunningHunt>>,
    layout_tx: Mutex<Option<Sender<()>>>,
}

impl AppState {
    fn snapshot(&self) -> HuntState {
        let layout = *self.layout.lock().unwrap();
        let progress = self.progress.lock().unwrap().clone_shallow();
        let ready = self.ready_target.lock().unwrap().clone();
        HuntState {
            view: layout.view,
            running: progress.running,
            armed: ready.is_some() && layout.view == View::Hunter,
            target: progress.target,
            status: progress.status,
            encounters: progress.encounters,
            found: progress.found,
        }
    }
}

impl HuntProgress {
    fn clone_shallow(&self) -> HuntProgress {
        HuntProgress {
            running: self.running,
            target: self.target.clone(),
            status: self.status.clone(),
            encounters: self.encounters,
            found: self.found,
        }
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

fn request_layout(app: &AppHandle) {
    if let Some(tx) = app.state::<AppState>().layout_tx.lock().unwrap().clone() {
        let _ = tx.send(());
    }
}

/// Move and show/hide the child webviews to match the current layout.
/// Runs on the dedicated layout thread, never on the UI thread.
fn apply_layout(app: &AppHandle) {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    let layout = *app.state::<AppState>().layout.lock().unwrap();
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let width = size.width as f64 / scale;
    let height = size.height as f64 / scale;
    let left = if layout.sidebar_open { SIDEBAR_WIDTH } else { 0.0 };
    let content_width = (width - left).max(1.0);
    let content_height = (height - TOPBAR_HEIGHT).max(1.0);

    if let Some(app_view) = app.get_webview(APP_WEBVIEW) {
        let _ = app_view.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = app_view.set_size(LogicalSize::new(width.max(1.0), height.max(1.0)));
    }
    if let Some(wiki) = app.get_webview(WIKI_WEBVIEW) {
        match layout.view {
            View::Wiki => {
                let _ = wiki.set_position(LogicalPosition::new(left, TOPBAR_HEIGHT));
                let _ = wiki.set_size(LogicalSize::new(content_width, content_height));
                let _ = wiki.show();
            }
            View::Hunter | View::Settings => {
                let _ = wiki.hide();
            }
        }
    }
}

fn start_layout_thread(app: AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    app.state::<AppState>()
        .layout_tx
        .lock()
        .unwrap()
        .replace(tx);
    std::thread::Builder::new()
        .name("eleon-layout".to_string())
        .spawn(move || {
            while rx.recv().is_ok() {
                // Coalesce resize bursts into one layout pass.
                std::thread::sleep(Duration::from_millis(16));
                while rx.try_recv().is_ok() {}
                apply_layout(&app);
            }
        })
        .ok();
}

fn allowed_wiki_url(url: &url::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some(host) => {
            let host = host.to_ascii_lowercase();
            host == "eleonadventure.com" || host.ends_with(".eleonadventure.com")
        }
        None => false,
    }
}

fn open_path(app: &AppHandle, path: &Path) {
    let _ = app; // kept for symmetry with future platform helpers
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = path;
    }
}

fn open_url_in_browser(url: &str) {
    let Ok(parsed) = url::Url::parse(url) else {
        return;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return;
    }
    let safe = parsed.to_string();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .raw_arg(format!("/C start \"\" \"{}\"", safe.replace('"', "")))
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&safe).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&safe).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = safe;
    }
}

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

fn data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("eleon-hunter"))
}

/// Make sure the editable catalog exists in the app data folder.
///
/// A missing file gets the bundled catalog. A file from an older app version
/// (lower `version`, or no `version` at all, or not valid JSON) is copied to
/// `eleons.backup.json` and replaced with the bundled catalog once.
fn ensure_data_file(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = data_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the data folder: {e}"))?;
    let file = dir.join("eleons.json");
    if file.exists() {
        let current = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str::<RawCatalog>(&text).ok())
            .map(|c| c.version)
            .unwrap_or(0);
        if current >= bundled_catalog_version() {
            return Ok(file);
        }
        let _ = std::fs::copy(&file, dir.join("eleons.backup.json"));
    }
    std::fs::write(&file, DEFAULT_CATALOG)
        .map_err(|e| format!("Could not write eleons.json: {e}"))?;
    Ok(file)
}

fn clean_type_ids(types: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in types {
        let id = raw.trim().to_ascii_lowercase();
        if TYPE_IDS.contains(&id.as_str()) && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn clean_text(value: Option<&String>, limit: usize) -> Option<String> {
    value
        .map(|v| v.replace(['\r', '\n', '\t'], " ").trim().to_string())
        .filter(|v| !v.is_empty())
        .map(|v| v.chars().take(limit).collect())
}

fn sprite_data_url(dir: &Path, sprite: &str) -> String {
    let sprite = sprite.trim();
    if sprite.is_empty() {
        return String::new();
    }
    if sprite.starts_with("data:image/") {
        return sprite.to_string();
    }
    // Web links are handed to the webview as they are (the site's sprite
    // images live on eleonadventure.com). Anything else is a local file.
    if let Ok(url) = url::Url::parse(sprite) {
        if url.scheme() == "https" && url.host_str().is_some() {
            return url.to_string();
        }
        return String::new();
    }
    let path = Path::new(sprite);
    if path.is_absolute() || sprite.contains("..") {
        return String::new();
    }
    let full = dir.join(path);
    let Ok(bytes) = std::fs::read(&full) else {
        return String::new();
    };
    let mime = match full
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        _ => return String::new(),
    };
    format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[tauri::command]
fn get_catalog(app: AppHandle) -> Result<Catalog, String> {
    let file = ensure_data_file(&app)?;
    let dir = data_dir(&app);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("Could not read eleons.json: {e}"))?;
    let raw: RawCatalog =
        serde_json::from_str(&text).map_err(|e| format!("eleons.json has a JSON error: {e}"))?;
    let eleons = raw
        .eleons
        .into_iter()
        .filter(|e| !e.name.trim().is_empty())
        .map(|e| Entry {
            name: e.name.trim().chars().take(40).collect(),
            number: e.number,
            types: clean_type_ids(&e.types),
            rarity: clean_text(e.rarity.as_ref(), 24),
            catchable: e.catchable,
            location: clean_text(e.location.as_ref(), 140),
            sprite: e
                .sprite
                .as_deref()
                .map(|s| sprite_data_url(&dir, s))
                .unwrap_or_default(),
            from_wiki: None,
        })
        .collect();
    Ok(Catalog {
        eleons,
        note: raw.note,
        source: raw.source,
    })
}

// ---------------------------------------------------------------------------
// Hunt control
// ---------------------------------------------------------------------------

fn emit_state(app: &AppHandle) {
    let state = app.state::<AppState>();
    let snapshot = state.snapshot();
    let _ = app.emit_to(APP_WEBVIEW, "hunt-state", snapshot);
}

fn emit_log(app: &AppHandle, line: impl Into<String>) {
    let line = line.into();
    let _ = app.emit_to(
        APP_WEBVIEW,
        "hunt-log",
        LogLine { line },
    );
}

fn start_hunt_internal(app: &AppHandle, name: &str) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Type an Eleon name first.".to_string());
    }
    {
        let state = app.state::<AppState>();
        if state.progress.lock().unwrap().running {
            return Err("The hunter is already running.".to_string());
        }
    }
    {
        let state = app.state::<AppState>();
        let mut progress = state.progress.lock().unwrap();
        progress.running = true;
        progress.target = Some(name.clone());
        progress.status = "Hunting...".to_string();
        progress.encounters = 0;
        progress.found = false;
    }
    emit_state(app);

    let sink_app = app.clone();
    let sink = move |event: eleon_core::HuntEvent| match event {
        eleon_core::HuntEvent::Log(line) => emit_log(&sink_app, line),
        eleon_core::HuntEvent::Encounters(count) => {
            let state = sink_app.state::<AppState>();
            state.progress.lock().unwrap().encounters = count;
            emit_state(&sink_app);
        }
        eleon_core::HuntEvent::Finished {
            found,
            target,
            reason,
        } => {
            let state = sink_app.state::<AppState>();
            {
                let mut progress = state.progress.lock().unwrap();
                progress.running = false;
                progress.found = found;
                progress.status = if found {
                    format!("Found {}! Macro stopped.", title_case(&target))
                } else {
                    reason.clone()
                };
            }
            *state.hunt.lock().unwrap() = None;
            emit_state(&sink_app);
            if !found && reason != "Stopped." {
                emit_log(&sink_app, reason);
            }
        }
    };

    let options = {
        let s = app.state::<AppState>().settings.lock().unwrap().clone();
        eleon_core::HuntOptions {
            chime: s.chime,
            chime_volume: s.chime_volume as f32 / 100.0,
            walk_back: s.walk_back,
            walk_back_seconds: s.walk_back_minutes as f32 * 60.0,
            keep_awake: s.keep_awake,
        }
    };

    match eleon_core::start_with(&name, sink, options) {
        Ok(control) => {
            let state = app.state::<AppState>();
            *state.hunt.lock().unwrap() = Some(RunningHunt { control });
            Ok(())
        }
        Err(message) => {
            let state = app.state::<AppState>();
            let mut progress = state.progress.lock().unwrap();
            progress.running = false;
            progress.status = message.clone();
            drop(progress);
            emit_state(app);
            Err(message)
        }
    }
}

fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn stop_hunt_internal(app: &AppHandle) {
    let state = app.state::<AppState>();
    let control = state.hunt.lock().unwrap().take();
    if let Some(running) = control {
        running.control.stop();
        let mut progress = state.progress.lock().unwrap();
        if progress.running {
            progress.status = "Stopping...".to_string();
        }
        drop(progress);
        emit_state(app);
    }
}

fn handle_hotkey_start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let layout = *state.layout.lock().unwrap();
    let running = state.progress.lock().unwrap().running;
    if running {
        return;
    }
    let start_label = state.settings.lock().unwrap().start_key.label.clone();
    if layout.view != View::Hunter {
        emit_log(
            app,
            format!("{start_label} works on the Hunter page. Pick an Eleon there first."),
        );
        return;
    }
    let target = state.ready_target.lock().unwrap().clone();
    match target {
        Some(name) => {
            if let Err(message) = start_hunt_internal(app, &name) {
                emit_log(app, message);
            }
        }
        None => emit_log(
            app,
            format!("Select a catchable Eleon first, then press {start_label}."),
        ),
    }
}

fn start_hotkey_thread(app: AppHandle) {
    std::thread::Builder::new()
        .name("eleon-hotkeys".to_string())
        .spawn(move || {
            let mut start_was = false;
            let mut stop_was = false;
            loop {
                std::thread::sleep(Duration::from_millis(30));
                let (start_code, stop_code) = {
                    let s = app.state::<AppState>().settings.lock().unwrap().clone();
                    (s.start_key.code, s.stop_key.code)
                };
                let start_down = eleon_core::hotkeys::key_down(start_code);
                let stop_down = eleon_core::hotkeys::key_down(stop_code);
                if start_down && !start_was {
                    handle_hotkey_start(&app);
                }
                if stop_down && !stop_was {
                    stop_hunt_internal(&app);
                }
                start_was = start_down;
                stop_was = stop_down;
            }
        })
        .ok();
}

// ---------------------------------------------------------------------------
// Commands used by the local UI
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_state(state: State<AppState>) -> HuntState {
    state.snapshot()
}

#[tauri::command]
fn start_hunt(app: AppHandle, name: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let layout = *state.layout.lock().unwrap();
    if layout.view != View::Hunter {
        return Err("Open the Hunter page first.".to_string());
    }
    start_hunt_internal(&app, &name)
}

#[tauri::command]
fn stop_hunt(app: AppHandle) {
    stop_hunt_internal(&app);
}

#[tauri::command]
fn set_hunting_ready(app: AppHandle, state: State<AppState>, name: Option<String>) {
    let cleaned = name
        .map(|n| n.trim().chars().take(40).collect::<String>())
        .filter(|n| !n.is_empty());
    *state.ready_target.lock().unwrap() = cleaned;
    emit_state(&app);
}

/// Switch the visible page (used by the sidebar and by the tray menu).
fn apply_view(app: &AppHandle, view: View) {
    {
        let state = app.state::<AppState>();
        let mut layout = state.layout.lock().unwrap();
        layout.view = view;
    }
    request_layout(app);
    if let Some(target) = app.get_webview(match view {
        View::Wiki => WIKI_WEBVIEW,
        View::Hunter | View::Settings => APP_WEBVIEW,
    }) {
        let _ = target.set_focus();
    }
    let _ = app.emit_to(APP_WEBVIEW, "view-changed", ViewChanged { view });
    emit_state(app);
}

#[tauri::command]
fn set_view(app: AppHandle, view: View) {
    apply_view(&app, view);
}

#[tauri::command]
fn set_sidebar(app: AppHandle, state: State<AppState>, open: bool) {
    {
        let mut layout = state.layout.lock().unwrap();
        layout.sidebar_open = open;
    }
    request_layout(&app);
}

#[tauri::command]
fn toggle_fullscreen(app: AppHandle) -> Result<bool, String> {
    let window = app
        .get_window(MAIN_WINDOW)
        .ok_or_else(|| "The main window is not open.".to_string())?;
    let now = window.is_fullscreen().unwrap_or(false);
    window
        .set_fullscreen(!now)
        .map_err(|e| format!("Could not change fullscreen: {e}"))?;
    request_layout(&app);
    Ok(!now)
}

#[tauri::command]
fn open_external(url: String) {
    open_url_in_browser(&url);
}

#[tauri::command]
fn open_data_folder(app: AppHandle) -> Result<(), String> {
    ensure_data_file(&app)?;
    open_path(&app, &data_dir(&app));
    Ok(())
}

// ---------------------------------------------------------------------------
// Command used by the injected Wiki script (remote webview, narrow capability)
// ---------------------------------------------------------------------------

#[tauri::command]
fn request_hunt(app: AppHandle, state: State<AppState>, payload: WikiHunt) -> Result<(), String> {
    if !payload.catchable {
        return Err("This Eleon cannot be hunted.".to_string());
    }
    let name = clean_text(Some(&payload.name), 40)
        .map(|n| {
            n.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '\'')
                .collect::<String>()
        })
        .unwrap_or_default();
    if name.trim().is_empty() {
        return Err("The page did not show an Eleon name.".to_string());
    }
    // Only accept sprite links that point at the wiki's own image folder.
    let sprite = payload
        .sprite
        .as_deref()
        .map(str::trim)
        .filter(|s| s.starts_with("https://eleonadventure.com/images/"))
        .map(|s| s.chars().take(300).collect::<String>())
        .unwrap_or_default();
    let entry = WikiHunt {
        name: name.trim().to_string(),
        types: clean_type_ids(&payload.types),
        rarity: clean_text(payload.rarity.as_ref(), 24),
        location: clean_text(payload.location.as_ref(), 140),
        sprite: Some(sprite),
        slug: clean_text(payload.slug.as_ref(), 40),
        catchable: true,
    };

    {
        let mut layout = state.layout.lock().unwrap();
        layout.view = View::Hunter;
    }
    request_layout(&app);
    if let Some(target) = app.get_webview(APP_WEBVIEW) {
        let _ = target.set_focus();
    }
    let _ = app.emit_to(APP_WEBVIEW, "view-changed", ViewChanged { view: View::Hunter });
    let _ = app.emit_to(APP_WEBVIEW, "hunt-request", entry);
    emit_state(&app);
    Ok(())
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn settings_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join("settings.json")
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> settings::Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<AppState>,
    settings: settings::Settings,
) -> Result<settings::Settings, String> {
    let clean = settings::sanitize(settings)?;
    settings::save(&settings_path(&app), &clean)?;
    *state.settings.lock().unwrap() = clean.clone();
    let _ = app.emit_to(APP_WEBVIEW, "settings-changed", clean.clone());
    Ok(clean)
}

// ---------------------------------------------------------------------------
// Tray icon
// ---------------------------------------------------------------------------

/// Bring the main window back from the tray (or from minimized).
fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        request_layout(app);
    }
}

/// Tray icon with a right-click menu: Wiki, Hunter, Settings, Edit Eleon
/// data and Exit. A left click on the icon opens the window.
fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let wiki = MenuItem::with_id(app, "tray-wiki", "Wiki", true, None::<&str>)?;
    let hunter = MenuItem::with_id(app, "tray-hunter", "Hunter", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "tray-settings", "Settings", true, None::<&str>)?;
    let edit = MenuItem::with_id(app, "tray-edit", "Edit Eleon data", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, "tray-exit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&wiki, &hunter, &settings_item, &edit, &sep, &exit])?;
    let mut builder = TrayIconBuilder::with_id("tray")
        .tooltip("Eleon Hunter")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray-wiki" => {
                show_main_window(app);
                apply_view(app, View::Wiki);
            }
            "tray-hunter" => {
                show_main_window(app);
                apply_view(app, View::Hunter);
            }
            "tray-settings" => {
                show_main_window(app);
                apply_view(app, View::Settings);
            }
            "tray-edit" => {
                let _ = ensure_data_file(app);
                open_path(app, &data_dir(app));
            }
            "tray-exit" => {
                EXITING.store(true, Ordering::SeqCst);
                stop_hunt_internal(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_version() -> String {
    updater::current_version()
}

#[tauri::command]
async fn check_update() -> Result<updater::UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(updater::check)
        .await
        .map_err(|e| format!("The update check failed: {e}"))?
}

#[tauri::command]
fn install_update(app: AppHandle, url: String) -> Result<(), String> {
    updater::install(app, url)
}

// ---------------------------------------------------------------------------
// App setup
// ---------------------------------------------------------------------------

pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppState {
            layout: Mutex::new(Layout::default()),
            settings: Mutex::new(settings::Settings::default()),
            ready_target: Mutex::new(None),
            progress: Mutex::new(HuntProgress::default()),
            hunt: Mutex::new(None),
            layout_tx: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_catalog,
            get_state,
            start_hunt,
            stop_hunt,
            set_hunting_ready,
            set_view,
            set_sidebar,
            toggle_fullscreen,
            open_external,
            open_data_folder,
            request_hunt,
            get_settings,
            save_settings,
            get_version,
            check_update,
            install_update
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // One native window, no menu bar, resizable and fullscreen-capable.
            let window = tauri::window::WindowBuilder::new(app, MAIN_WINDOW)
                .title("Eleon Hunter")
                .inner_size(1360.0, 860.0)
                .min_inner_size(960.0, 620.0)
                .resizable(true)
                .center()
                .build()?;

            // Local UI: sidebar + top bar + Hunter page.
            window.add_child(
                tauri::webview::WebviewBuilder::new(APP_WEBVIEW, WebviewUrl::App("index.html".into())),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1360.0, 860.0),
            )?;

            // Live wiki page. It loads at startup (hidden) and only talks back
            // through the single `request_hunt` command.
            let wiki_url = url::Url::parse(WIKI_URL).expect("valid wiki url");
            let wiki = window.add_child(
                tauri::webview::WebviewBuilder::new(WIKI_WEBVIEW, WebviewUrl::External(wiki_url))
                    .initialization_script(WIKI_SCRIPT)
                    .on_navigation(|url| {
                        if allowed_wiki_url(url) {
                            true
                        } else {
                            if url.scheme() == "http" || url.scheme() == "https" {
                                open_url_in_browser(url.as_str());
                            }
                            false
                        }
                    }),
                LogicalPosition::new(SIDEBAR_WIDTH, TOPBAR_HEIGHT),
                LogicalSize::new(1.0, 1.0),
            )?;
            let _ = wiki.hide();

            // Load the saved settings and start on the page the user picked.
            let saved = settings::load(&settings_path(&handle));
            let start_view = match saved.start_page {
                settings::StartPage::Wiki => View::Wiki,
                settings::StartPage::Hunter => View::Hunter,
            };
            {
                let state = app.state::<AppState>();
                *state.settings.lock().unwrap() = saved;
                *state.layout.lock().unwrap() = Layout {
                    view: start_view,
                    sidebar_open: true,
                };
            }

            // Tray icon: a missing icon must not stop the app from starting.
            if let Err(err) = build_tray(&handle) {
                eprintln!("Eleon Hunter: the tray icon could not be created: {err}");
            }

            start_layout_thread(handle.clone());
            start_hotkey_thread(handle.clone());
            request_layout(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::Resized(_) => {
                    // Minimize button -> hide to the tray icon, if enabled.
                    let minimize_to_tray = app
                        .state::<AppState>()
                        .settings
                        .lock()
                        .unwrap()
                        .minimize_to_tray;
                    if minimize_to_tray
                        && window.is_minimized().unwrap_or(false)
                        && window.is_visible().unwrap_or(false)
                    {
                        let _ = window.hide();
                    }
                    request_layout(app);
                }
                WindowEvent::CloseRequested { api, .. } => {
                    // X button -> hide to the tray icon, if enabled. The tray's
                    // Exit item sets EXITING and quits for real.
                    let close_to_tray = app
                        .state::<AppState>()
                        .settings
                        .lock()
                        .unwrap()
                        .close_to_tray;
                    if close_to_tray && !EXITING.load(Ordering::SeqCst) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } | WindowEvent::ThemeChanged(_) => {
                    request_layout(app);
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Eleon Hunter");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            stop_hunt_internal(handle);
        }
    });
}
