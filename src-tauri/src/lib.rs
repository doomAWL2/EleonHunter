//! Eleon Hunter desktop shell.
//!
//! One native window hosts two webviews:
//!  * "app"  - the local UI: sidebar, top bar and the Hunter page (Vite build)
//!  * "wiki" - the live eleonadventure.com page, shown over the content area
//!             when the Wiki tab is open.
//! The Rust side owns the window layout, the hunt process, the global F6/F7
//! hotkeys and the small bridge that lets a "Hunt" button on the Wiki page
//! select an Eleon in the local UI.

mod routes;
mod settings;
mod updater;
mod webhook;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
/// Sprites that ship inside the app, for Eleons with no wiki image yet.
const BUNDLED_SPRITES: &[(&str, &[u8])] =
    &[("bundled/popver.png", include_bytes!("../data/sprites/popver.png"))];
pub(crate) const APP_WEBVIEW: &str = "app";
const WIKI_WEBVIEW: &str = "wiki";
const MAIN_WINDOW: &str = "main";
/// Small always-on-top stats bar shown over the game while hunting.
const OVERLAY_WINDOW: &str = "overlay";
const OVERLAY_WIDTH: f64 = 520.0;
const OVERLAY_HEIGHT: f64 = 58.0;
/// How many past hunts are kept in hunts.json.
const HUNTS_LIMIT: usize = 100;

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
    /// True while a dialog in the app page (the update window) is open. The
    /// live wiki page is put aside then, because it would cover the dialog.
    modal: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            view: View::Hunter,
            sidebar_open: true,
            modal: false,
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
#[serde(rename_all = "camelCase")]
struct HuntState {
    view: View,
    running: bool,
    armed: bool,
    target: Option<String>,
    targets: Vec<String>,
    status: String,
    encounters: u32,
    found: bool,
    paused: bool,
    /// Unix time in milliseconds when the running hunt started.
    started_at: Option<u64>,
}

/// One past hunt, saved to hunts.json.
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
struct HuntRecord {
    targets: Vec<String>,
    started_at: u64,
    seconds: u64,
    encounters: u32,
    found: bool,
    paused: bool,
    found_name: String,
    reason: String,
}

impl Default for HuntRecord {
    fn default() -> Self {
        HuntRecord {
            targets: Vec::new(),
            started_at: 0,
            seconds: 0,
            encounters: 0,
            found: false,
            paused: false,
            found_name: String::new(),
            reason: String::new(),
        }
    }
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
    targets: Vec<String>,
    status: String,
    encounters: u32,
    found: bool,
    paused: bool,
    started_at: Option<u64>,
}

impl Default for HuntProgress {
    fn default() -> Self {
        HuntProgress {
            running: false,
            target: None,
            targets: Vec::new(),
            status: "Ready.".to_string(),
            encounters: 0,
            found: false,
            paused: false,
            started_at: None,
        }
    }
}

struct RunningHunt {
    control: eleon_core::HuntControl,
}

struct AppState {
    layout: Mutex<Layout>,
    settings: Mutex<settings::Settings>,
    /// What went wrong when `settings.json` was read at startup, if anything.
    settings_problem: Mutex<Option<String>>,
    ready_targets: Mutex<Vec<String>>,
    progress: Mutex<HuntProgress>,
    hunt: Mutex<Option<RunningHunt>>,
    /// Saved routes and the walking choice (routes.json).
    routes: Mutex<routes::RoutesFile>,
    /// A finished recording waiting for a name and Save.
    pending_route: Mutex<Vec<eleon_core::route::RouteStep>>,
    /// True after "New route": the Start/Stop keys record and stop a new
    /// route even when a saved route is selected.
    new_route: Mutex<bool>,
    layout_tx: Mutex<Option<Sender<()>>>,
}

impl AppState {
    fn snapshot(&self) -> HuntState {
        let layout = *self.layout.lock().unwrap();
        let progress = self.progress.lock().unwrap().clone_shallow();
        let ready = self.ready_targets.lock().unwrap().clone();
        HuntState {
            view: layout.view,
            running: progress.running,
            armed: !ready.is_empty() && layout.view == View::Hunter,
            target: progress.target,
            targets: progress.targets,
            status: progress.status,
            encounters: progress.encounters,
            found: progress.found,
            paused: progress.paused,
            started_at: progress.started_at,
        }
    }
}

impl HuntProgress {
    fn clone_shallow(&self) -> HuntProgress {
        HuntProgress {
            running: self.running,
            target: self.target.clone(),
            targets: self.targets.clone(),
            status: self.status.clone(),
            encounters: self.encounters,
            found: self.found,
            paused: self.paused,
            started_at: self.started_at,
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
        if layout.view == View::Wiki {
            let _ = wiki.set_position(LogicalPosition::new(left, TOPBAR_HEIGHT));
            let _ = wiki.set_size(LogicalSize::new(content_width, content_height));
            // The update window and other dialogs live in the app page, so
            // the wiki page steps aside while a dialog is open.
            if layout.modal {
                let _ = wiki.hide();
            } else {
                let _ = wiki.show();
            }
        } else {
            let _ = wiki.hide();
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
    app.path().app_data_dir().unwrap_or_else(|_| {
        // Never fall back to the temp folder unless there is no choice.
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|dir| dir.join("com.eleonhunter.app"))
            .unwrap_or_else(|| std::env::temp_dir().join("eleon-hunter"))
    })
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
    if let Some((_, bytes)) = BUNDLED_SPRITES.iter().find(|(name, _)| *name == sprite) {
        return format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn hunts_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join("hunts.json")
}

fn load_hunts(app: &AppHandle) -> Vec<HuntRecord> {
    std::fs::read_to_string(hunts_path(app))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<HuntRecord>>(&text).ok())
        .unwrap_or_default()
}

fn save_hunts(app: &AppHandle, hunts: &[HuntRecord]) {
    let path = hunts_path(app);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(hunts) {
        let _ = std::fs::write(path, text);
    }
}

/// A short line about the hunt for the window title and the tray tooltip.
fn state_title(snapshot: &HuntState) -> String {
    let line = if snapshot.running {
        match snapshot.target.as_deref().filter(|t| !t.is_empty()) {
            Some(target) => format!(
                "Eleon Hunter — Hunting {} ({} encounters)",
                title_case(target),
                snapshot.encounters
            ),
            None => "Eleon Hunter — Hunting".to_string(),
        }
    } else if snapshot.found {
        match snapshot.target.as_deref().filter(|t| !t.is_empty()) {
            Some(target) => format!("Eleon Hunter — Found {}!", title_case(target)),
            None => "Eleon Hunter — Found your target!".to_string(),
        }
    } else if snapshot.paused {
        "Eleon Hunter — Paused, check the game screen".to_string()
    } else {
        "Eleon Hunter".to_string()
    };
    line.chars().take(100).collect()
}

fn emit_state(app: &AppHandle) {
    let state = app.state::<AppState>();
    let snapshot = state.snapshot();
    let title = state_title(&snapshot);
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.set_title(&title);
    }
    if let Some(tray) = app.tray_by_id("tray") {
        let _ = tray.set_tooltip(Some(&title));
    }
    let _ = app.emit_to(APP_WEBVIEW, "hunt-state", snapshot.clone());
    let _ = app.emit_to(OVERLAY_WINDOW, "hunt-state", snapshot);
}

/// Show or hide the small stats bar that sits over the game. When shown it is
/// placed at the top centre of the main screen, in the free space under the
/// game's top button, and mouse clicks pass through it to the game.
fn show_overlay(app: &AppHandle, show: bool) {
    let Some(overlay) = app.get_webview_window(OVERLAY_WINDOW) else {
        return;
    };
    if !show {
        let _ = overlay.hide();
        return;
    }
    if !app.state::<AppState>().settings.lock().unwrap().overlay {
        let _ = overlay.hide();
        return;
    }
    if let Ok(Some(monitor)) = overlay.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let pos = monitor.position();
        let width = (OVERLAY_WIDTH * scale) as i32;
        let x = pos.x + (size.width as i32 - width) / 2;
        let y = pos.y + (size.height as f64 * 0.055) as i32;
        let _ = overlay.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = overlay.set_ignore_cursor_events(true);
    let _ = overlay.show();
}

fn emit_log(app: &AppHandle, line: impl Into<String>) {
    let line = line.into();
    let _ = app.emit_to(
        APP_WEBVIEW,
        "hunt-log",
        LogLine { line },
    );
}

fn start_hunt_internal(app: &AppHandle, names: &[String]) -> Result<(), String> {
    let mut picked: Vec<String> = Vec::new();
    for raw in names {
        let name = raw.trim().chars().take(40).collect::<String>();
        if !name.is_empty() && !picked.iter().any(|p| p.eq_ignore_ascii_case(&name)) {
            picked.push(name);
        }
    }
    if picked.is_empty() {
        return Err("Pick a catchable Eleon first.".to_string());
    }
    {
        let state = app.state::<AppState>();
        if state.progress.lock().unwrap().running {
            return Err("The hunter is already running.".to_string());
        }
    }
    let settings = app.state::<AppState>().settings.lock().unwrap().clone();

    if eleon_core::recording_status().recording {
        return Err("Stop recording the route first.".to_string());
    }

    // Saved route mode: the steps of the picked route. Grass mode paces in the
    // grass as before.
    let route_pick: Option<(String, Vec<eleon_core::route::RouteStep>)> = {
        let state = app.state::<AppState>();
        let file = state.routes.lock().unwrap();
        if file.mode == "route" {
            let steps = file.selected_steps();
            if steps.is_empty() {
                return Err("Pick a saved route first, or switch back to In the grass.".to_string());
            }
            Some((file.selected.clone(), steps))
        } else {
            None
        }
    };

    // Every catchable Eleon from the local catalog: the hunter uses the whole
    // list to tell another Eleon (for example Merringe) from a misread of a
    // target. "Stop at any Eleon of this rarity" adds the chosen rarities to
    // the names the hunter watches for.
    let mut combined = picked.clone();
    let mut known: Vec<String> = Vec::new();
    // (lowercase name, sprite, rarity, location) for the Discord found card.
    let mut cards: Vec<(String, String, String, String)> = Vec::new();
    if let Ok(file) = ensure_data_file(app) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(raw) = serde_json::from_str::<RawCatalog>(&text) {
                for e in raw.eleons {
                    if !e.catchable {
                        continue;
                    }
                    let name = e.name.trim().to_string();
                    if name.is_empty() {
                        continue;
                    }
                    if !known.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
                        known.push(name.clone());
                        cards.push((
                            name.to_ascii_lowercase(),
                            e.sprite.clone().unwrap_or_default(),
                            e.rarity.clone().unwrap_or_default(),
                            e.location.clone().unwrap_or_default(),
                        ));
                    }
                    let rarity = e.rarity.as_deref().unwrap_or("").trim().to_ascii_lowercase();
                    if settings.rarity_targets.contains(&rarity)
                        && !combined.iter().any(|c| c.eq_ignore_ascii_case(&name))
                    {
                        combined.push(name);
                    }
                }
            }
        }
    }

    let started = now_ms();
    {
        let state = app.state::<AppState>();
        let mut progress = state.progress.lock().unwrap();
        progress.running = true;
        progress.target = picked.first().cloned();
        progress.targets = picked.clone();
        progress.status = "Hunting...".to_string();
        progress.encounters = 0;
        progress.found = false;
        progress.paused = false;
        progress.started_at = Some(started);
    }
    emit_state(app);

    let sink_app = app.clone();
    let record_targets = picked.clone();
    let alert_url = webhook_target(&settings);
    let alert_sink = alert_url.clone();
    let alert_targets = picked.clone();
    let alert_hunter = alert_label(&settings);
    let start_hunter = alert_hunter.clone();
    let alert_discord = settings.discord_name.trim().to_string();
    let alert_discord_id = settings.discord_id.trim().to_string();
    let alert_cards = cards.clone();
    let alert_route = route_pick.as_ref().map(|(name, _)| name.clone());
    let sink = move |event: eleon_core::HuntEvent| match event {
        eleon_core::HuntEvent::Log(line) => emit_log(&sink_app, line),
        eleon_core::HuntEvent::Encounters(count) => {
            let state = sink_app.state::<AppState>();
            state.progress.lock().unwrap().encounters = count;
            emit_state(&sink_app);
        }
        eleon_core::HuntEvent::Finished {
            found,
            paused,
            target,
            reason,
        } => {
            let state = sink_app.state::<AppState>();
            let (started_at, encounters) = {
                let mut progress = state.progress.lock().unwrap();
                progress.running = false;
                progress.found = found;
                progress.paused = paused;
                progress.status = if found {
                    format!("Found {}! Macro stopped.", title_case(&target))
                } else {
                    reason.clone()
                };
                if found {
                    progress.target = Some(target.clone());
                }
                (
                    progress.started_at.unwrap_or(started),
                    progress.encounters,
                )
            };
            *state.hunt.lock().unwrap() = None;

            // Discord report for the end of the hunt (found, shiny, paused or stopped).
            let seconds = now_ms().saturating_sub(started_at) / 1000;
            if let Some(url) = alert_sink.clone() {
                // Found: a card with the Eleon's sprite from the wiki, rarity,
                // place, encounters, time and (when set) "found by" the
                // hunter's Display[Username]. Paused: text plus a ping.
                let card = if found {
                    let raw = target.trim();
                    let (shiny, base) = match raw.strip_prefix("shiny ") {
                        Some(rest) => (true, rest.trim()),
                        None => (false, raw),
                    };
                    let name = title_case(base);
                    if name.is_empty() {
                        None
                    } else {
                        let key = base.to_ascii_lowercase();
                        let hit = alert_cards.iter().find(|(n, _, _, _)| *n == key);
                        let mut sprite = hit.map(|(_, s, _, _)| sprite_link(s)).unwrap_or_default();
                        if sprite.is_empty() {
                            sprite = wiki_sprite(&name);
                        }
                        Some(webhook::FoundCard {
                            title: if shiny { format!("Shiny {name}") } else { name },
                            shiny,
                            sprite,
                            rarity: hit.map(|(_, _, r, _)| r.clone()).unwrap_or_default(),
                            location: hit.map(|(_, _, _, l)| l.clone()).unwrap_or_default(),
                        })
                    }
                } else {
                    None
                };
                let text = if card.is_none() {
                    webhook::finished_text(found, paused, &target, &reason, encounters, seconds)
                } else {
                    String::new()
                };
                let was_paused = paused && !found;
                let paused_reason = reason.clone();
                let label = alert_hunter.clone();
                let dname = alert_discord.clone();
                let did = alert_discord_id.clone();
                std::thread::spawn(move || {
                    let body = if let Some(card) = &card {
                        let who = alert_who(&url, &label, &dname, &did, true);
                        webhook::found_body(card, &who, encounters, seconds)
                    } else if was_paused {
                        let who = alert_who(&url, &label, &dname, &did, true);
                        webhook::paused_body(&paused_reason, encounters, seconds, &who)
                    } else {
                        webhook::body(&text)
                    };
                    let _ = webhook::send_body(&url, &body);
                });
            }

            // Save the finished hunt to hunts.json (newest first).
            let record = HuntRecord {
                targets: record_targets.clone(),
                started_at,
                seconds,
                encounters,
                found,
                paused,
                found_name: if found { title_case(&target) } else { String::new() },
                reason: if found { String::new() } else { reason.clone() },
            };
            let mut hunts = load_hunts(&sink_app);
            hunts.insert(0, record);
            hunts.truncate(HUNTS_LIMIT);
            save_hunts(&sink_app, &hunts);
            let _ = sink_app.emit_to(APP_WEBVIEW, "hunts-changed", &hunts);

            show_overlay(&sink_app, false);
            emit_state(&sink_app);
            if !found && reason != "Stopped." {
                emit_log(&sink_app, reason);
            }
        }
    };

    let options = eleon_core::HuntOptions {
        chime: settings.chime,
        chime_volume: settings.chime_volume as f32 / 100.0,
        walk_back: settings.walk_back,
        walk_back_seconds: settings.walk_back_minutes as f32 * 60.0,
        keep_awake: settings.keep_awake,
        pause_unclear: settings.pause_unclear,
        anti_afk: settings.anti_afk,
        anti_afk_seconds: settings.anti_afk_minutes as f32 * 60.0,
        shiny_alert: settings.shiny_alert,
        route: route_pick
            .as_ref()
            .map(|(_, steps)| steps.clone())
            .unwrap_or_default(),
        known_names: known,
    };

    let start_alert_url = alert_url.clone();
    match eleon_core::start_with(&combined, sink, options) {
        Ok(control) => {
            {
                let state = app.state::<AppState>();
                *state.hunt.lock().unwrap() = Some(RunningHunt { control });
            }
            show_overlay(app, true);
            if let Some(url) = start_alert_url {
                let text = webhook::started_text(&alert_targets, alert_route.as_deref(), &start_hunter);
                std::thread::spawn(move || {
                    let _ = webhook::send(&url, &text);
                });
            }
            Ok(())
        }
        Err(message) => {
            let state = app.state::<AppState>();
            let mut progress = state.progress.lock().unwrap();
            progress.running = false;
            progress.status = message.clone();
            drop(progress);
            show_overlay(app, false);
            emit_state(app);
            Err(message)
        }
    }
}

fn title_case(name: &str) -> String {
    // Every word starts with a capital, so "shiny puppetear" shows as
    // "Shiny Puppetear" in the window title and in the past hunts list.
    name.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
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

/// True when the Start and Stop keys record and stop a route instead of
/// starting and stopping a hunt: while no saved route is selected, or after
/// "New route" was pressed.
fn hotkeys_record(state: &AppState) -> bool {
    if *state.new_route.lock().unwrap() {
        return true;
    }
    state.routes.lock().unwrap().selected.is_empty()
}

fn handle_hotkey_start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let running = state.progress.lock().unwrap().running;
    if running {
        return;
    }
    let start_label = state.settings.lock().unwrap().start_key.label.clone();
    if hotkeys_record(&state) {
        // No saved route selected (or "New route"): the Start key records.
        let layout = *state.layout.lock().unwrap();
        if layout.view != View::Hunter {
            emit_log(
                app,
                format!("{start_label} records a route on the Hunter page. Open Hunter first."),
            );
            return;
        }
        if let Err(message) = start_recording_internal(app) {
            emit_log(app, &message);
        }
        return;
    }
    let layout = *state.layout.lock().unwrap();
    if layout.view != View::Hunter {
        emit_log(
            app,
            format!("{start_label} works on the Hunter page. Pick an Eleon there first."),
        );
        return;
    }
    let targets = state.ready_targets.lock().unwrap().clone();
    if targets.is_empty() {
        emit_log(
            app,
            format!("Select a catchable Eleon first, then press {start_label}."),
        );
        return;
    }
    if let Err(message) = start_hunt_internal(app, &targets) {
        emit_log(app, message);
    }
}

/// The Stop key stops a recording when one is running; otherwise it stops
/// the hunt.
fn handle_hotkey_stop(app: &AppHandle) {
    if eleon_core::recording_status().recording {
        if let Err(message) = stop_recording_internal(app) {
            emit_log(app, &message);
        }
        return;
    }
    stop_hunt_internal(app);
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
                    handle_hotkey_stop(&app);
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
fn start_hunt(app: AppHandle, targets: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let layout = *state.layout.lock().unwrap();
    if layout.view != View::Hunter {
        return Err("Open the Hunter page first.".to_string());
    }
    start_hunt_internal(&app, &targets)
}

#[tauri::command]
fn stop_hunt(app: AppHandle) {
    stop_hunt_internal(&app);
}

#[tauri::command]
fn set_hunting_ready(app: AppHandle, state: State<AppState>, targets: Vec<String>) {
    let mut cleaned: Vec<String> = Vec::new();
    for raw in targets {
        let name = raw.trim().chars().take(40).collect::<String>();
        if !name.is_empty() && !cleaned.iter().any(|c| c.eq_ignore_ascii_case(&name)) {
            cleaned.push(name);
        }
    }
    cleaned.truncate(8);
    *state.ready_targets.lock().unwrap() = cleaned;
    emit_state(&app);
}

#[tauri::command]
fn get_hunts(app: AppHandle) -> Vec<HuntRecord> {
    load_hunts(&app)
}

#[tauri::command]
fn clear_hunts(app: AppHandle) -> Vec<HuntRecord> {
    save_hunts(&app, &[]);
    let _ = app.emit_to(APP_WEBVIEW, "hunts-changed", Vec::<HuntRecord>::new());
    Vec::new()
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

/// Put the live wiki page aside while a dialog (the update window) is open in
/// the app page, and bring it back when the dialog closes.
#[tauri::command]
fn set_modal(app: AppHandle, state: State<AppState>, open: bool) {
    state.layout.lock().unwrap().modal = open;
    request_layout(&app);
}

/// Small controls for the Wiki page: go back, reload the page, or open it in
/// the normal browser.
#[tauri::command]
fn wiki_action(app: AppHandle, action: String) -> Result<(), String> {
    match action.as_str() {
        "back" => {
            if let Some(wiki) = app.get_webview(WIKI_WEBVIEW) {
                let _ = wiki.eval("history.back()");
            }
        }
        "reload" => {
            if let Some(wiki) = app.get_webview(WIKI_WEBVIEW) {
                let _ = wiki.eval("location.reload()");
            }
        }
        "open" => open_url_in_browser(WIKI_URL),
        _ => return Err("Unknown wiki action.".to_string()),
    }
    Ok(())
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

/// Only the wiki's own image links go into Discord messages.
fn sprite_link(raw: &str) -> String {
    let link = raw.trim();
    if link.starts_with("https://eleonadventure.com/images/") && !link.chars().any(char::is_whitespace) {
        link.to_string()
    } else {
        String::new()
    }
}

/// The wiki's sprite link for an Eleon name, for Eleons that are not in the
/// local data file (for example one picked on the live wiki page).
fn wiki_sprite(name: &str) -> String {
    let slug: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    if slug.is_empty() || slug.len() > 32 {
        String::new()
    } else {
        format!("https://eleonadventure.com/images/eleons/{slug}.webp")
    }
}

/// The name shown in Discord messages: Display[RobloxUsername], or the
/// Discord username when no Roblox name is saved.
fn alert_label(settings: &settings::Settings) -> String {
    let roblox = settings.roblox_name.trim();
    let discord = settings.discord_name.trim();
    if !roblox.is_empty() {
        webhook::user_label(&settings.roblox_display, roblox)
    } else if !discord.is_empty() {
        webhook::user_label("", discord)
    } else {
        String::new()
    }
}

/// Who gets an alert: the label plus the Discord user id to ping. A saved id
/// is used first; without one the id is looked up from the server's public
/// member list when `allow_lookup` is set.
fn alert_who(url: &str, label: &str, discord_name: &str, discord_id: &str, allow_lookup: bool) -> webhook::Who {
    let ping = if !discord_id.trim().is_empty() {
        discord_id.trim().to_string()
    } else if allow_lookup && !discord_name.trim().is_empty() {
        webhook::resolve_discord_id(url, discord_name).unwrap_or_default()
    } else {
        String::new()
    };
    webhook::Who {
        label: label.to_string(),
        ping,
    }
}

/// The webhook to send hunt reports to, when Discord alerts are on and the
/// saved link is a real Discord webhook.
fn webhook_target(settings: &settings::Settings) -> Option<String> {
    if !settings.discord_alerts {
        return None;
    }
    let url = settings.discord_webhook.trim();
    if webhook::valid_url(url) {
        Some(url.to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Routes and the activity log
// ---------------------------------------------------------------------------

fn routes_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join(routes::FILE_NAME)
}

/// Tell the page about the new routes list and return it.
fn emit_routes(app: &AppHandle) -> routes::RoutesView {
    let view = app.state::<AppState>().routes.lock().unwrap().view();
    let _ = app.emit_to(APP_WEBVIEW, "routes-changed", view.clone());
    view
}

/// Save routes.json, keep the new list in memory, and tell the page.
fn store_routes(app: &AppHandle, next: routes::RoutesFile) -> Result<routes::RoutesView, String> {
    routes::save(&routes_path(app), &next)?;
    *app.state::<AppState>().routes.lock().unwrap() = next;
    Ok(emit_routes(app))
}

#[tauri::command]
fn get_routes(state: State<AppState>) -> routes::RoutesView {
    state.routes.lock().unwrap().view()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecView {
    recording: bool,
    seconds: f32,
    steps: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingRoute {
    seconds: f32,
    steps: usize,
}

/// Start the route recorder. Remembers the current Start and Stop keys so
/// the recorder never writes them into a route, and tells the page.
fn start_recording_internal(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.progress.lock().unwrap().running {
        return Err("Stop the hunt before you record a route.".to_string());
    }
    if eleon_core::recording_status().recording {
        return Err("Already recording a route.".to_string());
    }
    let (start, stop) = {
        let s = state.settings.lock().unwrap();
        (s.start_key.code, s.stop_key.code)
    };
    eleon_core::set_ignored_keys(&[start, stop]);
    eleon_core::start_recording()?;
    state.pending_route.lock().unwrap().clear();
    let _ = app.emit_to(
        APP_WEBVIEW,
        "recording-changed",
        RecView {
            recording: true,
            seconds: 0.0,
            steps: 0,
        },
    );
    Ok(())
}

/// Stop the recorder and keep the steps until they get a name or are thrown
/// away. Says so when nothing was walked.
fn stop_recording_internal(app: &AppHandle) -> Result<PendingRoute, String> {
    let state = app.state::<AppState>();
    let raw = eleon_core::take_recording();
    let steps = eleon_core::route::clean_steps(&raw);
    let seconds = eleon_core::route::total_seconds(&steps);
    let _ = app.emit_to(
        APP_WEBVIEW,
        "recording-changed",
        RecView {
            recording: false,
            seconds: 0.0,
            steps: 0,
        },
    );
    if steps.is_empty() || seconds < 0.2 {
        state.pending_route.lock().unwrap().clear();
        let (start, stop) = {
            let s = state.settings.lock().unwrap();
            (s.start_key.label.clone(), s.stop_key.label.clone())
        };
        return Err(format!(
            "Nothing was recorded. Press {start} to record, walk in Roblox (hold the right mouse button to turn the camera), then press {stop} to stop."
        ));
    }
    let count = steps.len();
    *state.pending_route.lock().unwrap() = steps;
    let info = PendingRoute {
        seconds: (seconds * 10.0).round() / 10.0,
        steps: count,
    };
    let _ = app.emit_to(APP_WEBVIEW, "route-pending", info.clone());
    Ok(info)
}

#[tauri::command]
fn start_recording(app: AppHandle) -> Result<(), String> {
    start_recording_internal(&app)
}

#[tauri::command]
fn get_recording() -> RecView {
    let status = eleon_core::recording_status();
    RecView {
        recording: status.recording,
        seconds: (status.seconds * 10.0).round() / 10.0,
        steps: status.steps,
    }
}

#[tauri::command]
fn stop_recording(app: AppHandle) -> Result<PendingRoute, String> {
    stop_recording_internal(&app)
}

#[tauri::command]
fn save_recording(app: AppHandle, state: State<AppState>, name: String) -> Result<routes::RoutesView, String> {
    let steps = state.pending_route.lock().unwrap().clone();
    if steps.is_empty() {
        return Err("Record a route first, then save it.".to_string());
    }
    let next = {
        let file = state.routes.lock().unwrap();
        routes::add_route(&file, &name, &steps, now_ms())?
    };
    let view = store_routes(&app, next)?;
    state.pending_route.lock().unwrap().clear();
    *state.new_route.lock().unwrap() = false;
    Ok(view)
}

#[tauri::command]
fn cancel_recording(app: AppHandle, state: State<AppState>) {
    eleon_core::cancel_recording();
    state.pending_route.lock().unwrap().clear();
    *state.new_route.lock().unwrap() = false;
    let _ = app.emit_to(
        APP_WEBVIEW,
        "recording-changed",
        RecView {
            recording: false,
            seconds: 0.0,
            steps: 0,
        },
    );
}

/// "New route": the Start and Stop keys record and stop a new route, even
/// when a saved route is selected. `armed = false` cancels it again.
#[tauri::command]
fn set_new_route(app: AppHandle, state: State<AppState>, armed: bool) -> Result<(), String> {
    if armed {
        if state.progress.lock().unwrap().running {
            return Err("Stop the hunt before you record a route.".to_string());
        }
        if eleon_core::recording_status().recording {
            return Err("Already recording a route.".to_string());
        }
        if !state.pending_route.lock().unwrap().is_empty() {
            return Err("Save or discard the recorded route first.".to_string());
        }
    } else if eleon_core::recording_status().recording {
        // Cancel a recording that has not stopped yet.
        eleon_core::cancel_recording();
        let _ = app.emit_to(
            APP_WEBVIEW,
            "recording-changed",
            RecView {
                recording: false,
                seconds: 0.0,
                steps: 0,
            },
        );
    }
    *state.new_route.lock().unwrap() = armed;
    Ok(())
}

#[tauri::command]
fn delete_route(app: AppHandle, state: State<AppState>, name: String) -> Result<routes::RoutesView, String> {
    let next = routes::remove_route(&state.routes.lock().unwrap(), &name);
    store_routes(&app, next)
}

#[tauri::command]
fn select_route(
    app: AppHandle,
    state: State<AppState>,
    mode: String,
    name: String,
) -> Result<routes::RoutesView, String> {
    let next = routes::select(&state.routes.lock().unwrap(), &mode, &name)?;
    let view = store_routes(&app, next)?;
    *state.new_route.lock().unwrap() = false;
    Ok(view)
}

fn log_stamp() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        format!("{}", now_ms() / 1000)
    }
}

/// Write the Activity log to a text file in the app data folder. Returns the
/// path of the file so the page can show it.
#[tauri::command]
fn save_log(app: AppHandle, text: String) -> Result<String, String> {
    let dir = data_dir(&app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the app data folder: {e}"))?;
    let path = dir.join(format!("eleon-hunter-log-{}.txt", log_stamp()));
    let lines: String = text.chars().filter(|c| *c != '\r').take(200_000).collect();
    let mut out = format!("Eleon Hunter v{} activity log\n\n", updater::current_version());
    out.push_str(&lines);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    std::fs::write(&path, out).map_err(|e| format!("Could not save the log: {e}"))?;
    Ok(path.display().to_string())
}

/// Send a test message to a Discord webhook URL from the Settings page.
#[tauri::command]
async fn test_webhook(url: String) -> Result<String, String> {
    let url = url.trim().to_string();
    if !webhook::valid_url(&url) {
        return Err("Paste a Discord webhook URL first (Edit Channel, Integrations, Webhooks).".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || webhook::send(&url, &webhook::test_text()))
        .await
        .map_err(|e| format!("The webhook test did not finish: {e}"))??;
    Ok("Test message sent. Check the Discord channel.".to_string())
}

/// What the Settings page shows after "Save names".
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NamesView {
    discord_name: String,
    roblox_name: String,
    roblox_display: String,
    discord_id: String,
    /// Display[Username] as shown in Discord messages.
    label: String,
    /// True when a Discord user will be pinged in the found message.
    ping: bool,
    /// Empty, or what the user should know about the ping.
    ping_note: String,
    /// Empty, or what went wrong with the Roblox lookup (the names are saved anyway).
    problem: String,
}

/// Save the Discord and Roblox usernames and the optional Discord user ID.
/// The Roblox display name is looked up on the Roblox website (any letter
/// case works), so messages show Display[Username] and ping the Discord user.
#[tauri::command]
async fn save_names(
    app: AppHandle,
    state: State<'_, AppState>,
    discord_name: String,
    roblox_name: String,
    discord_id: String,
) -> Result<NamesView, String> {
    let discord = discord_name.trim().trim_start_matches('@').to_string();
    let roblox = roblox_name.trim().to_string();
    let id = discord_id.trim().to_string();
    if !discord.is_empty() && !webhook::valid_discord_name(&discord) {
        return Err("A Discord username has 2 to 32 letters, numbers, . or _ .".to_string());
    }
    if !roblox.is_empty() && !webhook::valid_roblox_name(&roblox) {
        return Err("A Roblox username has 3 to 20 letters, numbers or _ .".to_string());
    }
    if !id.is_empty() && !webhook::valid_discord_id(&id) {
        return Err("A Discord user ID is a number with 17 to 20 digits. In Discord: right-click your name, Copy User ID.".to_string());
    }
    // Look up the Roblox display name. The names still save when Roblox
    // cannot be asked (for example offline); a name Roblox does not know is
    // refused so a typo is fixed before it is stored.
    let (roblox, roblox_display, problem) = if roblox.is_empty() {
        (String::new(), String::new(), String::new())
    } else {
        let wanted = roblox.clone();
        let found = tauri::async_runtime::spawn_blocking(move || webhook::lookup_roblox(&wanted))
            .await
            .unwrap_or_else(|e| Err(format!("The Roblox name lookup did not finish: {e}")));
        match found {
            Ok((name, display)) => (name, display, String::new()),
            Err(e) if e == webhook::NO_ROBLOX_USER => return Err(e),
            Err(e) => (roblox, String::new(), format!("{e} The name was saved without a display name.")),
        }
    };
    let stored;
    {
        let mut settings = state.settings.lock().unwrap().clone();
        settings.discord_name = discord;
        settings.roblox_name = roblox;
        settings.roblox_display = roblox_display;
        settings.discord_id = id;
        let clean = settings::sanitize(settings)?;
        let path = settings_path(&app);
        settings::save(&path, &clean)?;
        stored = settings::load(&path, None);
        *state.settings.lock().unwrap() = stored.clone();
        *state.settings_problem.lock().unwrap() = None;
    }
    let _ = app.emit_to(APP_WEBVIEW, "settings-changed", stored.clone());
    emit_state(&app);

    let label = alert_label(&stored);
    let mut ping = !stored.discord_id.is_empty();
    let has_hook = webhook::valid_url(stored.discord_webhook.trim());
    if !ping && !stored.discord_name.is_empty() && has_hook {
        // Try the server's public member list now, so the page can say if a
        // ping will work. At send time the app looks it up again if needed.
        let hook = stored.discord_webhook.clone();
        let who = stored.discord_name.clone();
        let resolved = tauri::async_runtime::spawn_blocking(move || webhook::resolve_discord_id(&hook, &who))
            .await
            .ok()
            .flatten();
        ping = resolved.is_some();
    }
    let ping_note = if stored.discord_name.is_empty() {
        String::new()
    } else if ping {
        format!(
            "Ping ready: @{} is pinged when an Eleon is found or the hunt pauses.",
            stored.discord_name
        )
    } else if !has_hook {
        "No ping check yet: save the webhook URL first, then press Save names again. If the ping still does not work, add your Discord user ID.".to_string()
    } else {
        "No ping yet: the app could not find your Discord user from the username (the server's public member list is off or does not show you). Add your Discord user ID: in Discord, Settings, Advanced, Developer Mode, then right-click your name and Copy User ID.".to_string()
    };
    Ok(NamesView {
        discord_name: stored.discord_name.clone(),
        roblox_name: stored.roblox_name.clone(),
        roblox_display: stored.roblox_display.clone(),
        discord_id: stored.discord_id.clone(),
        label,
        ping,
        ping_note,
        problem,
    })
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn settings_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join(settings::FILE_NAME)
}

/// The JSON settings file of versions before v0.4.5. It is read once and
/// moved into `settings.ini`.
fn legacy_settings_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join(settings::LEGACY_FILE_NAME)
}

#[derive(Clone, Serialize)]
struct SettingsInfo {
    /// Where `settings.ini` lives on this PC.
    path: String,
    /// True when the file exists on disk now.
    exists: bool,
    /// When the file was last written (Unix time in milliseconds).
    modified_ms: Option<u64>,
    /// Set when the file could not be read at startup.
    problem: Option<String>,
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> settings::Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn get_settings_info(app: AppHandle, state: State<AppState>) -> SettingsInfo {
    let path = settings_path(&app);
    let modified_ms = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    SettingsInfo {
        exists: modified_ms.is_some(),
        path: path.display().to_string(),
        modified_ms,
        problem: state.settings_problem.lock().unwrap().clone(),
    }
}

/// Save the settings to `settings.ini` and return what the file says after
/// the write. It runs off the UI thread so the window never waits on the disk.
#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: settings::Settings,
) -> Result<settings::Settings, String> {
    let clean = settings::sanitize(settings)?;
    let path = settings_path(&app);
    settings::save(&path, &clean)?;
    // Use what the file says now, so the page always shows the saved state.
    let stored = settings::load(&path, None);
    *state.settings.lock().unwrap() = stored.clone();
    *state.settings_problem.lock().unwrap() = None;
    let _ = app.emit_to(APP_WEBVIEW, "settings-changed", stored.clone());
    emit_state(&app);
    Ok(stored)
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
// One copy at a time
// ---------------------------------------------------------------------------

/// Makes sure only one copy of Eleon Hunter runs at a time. A second start
/// wakes the window of the first copy and leaves, so two hunters can never
/// fight over the mouse or the settings file.
#[cfg(target_os = "windows")]
mod single_instance {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    };

    const MUTEX_NAME: &str = "Local\\EleonHunter.SingleInstance";
    const EVENT_NAME: &str = "Local\\EleonHunter.ShowWindow";
    static SHOW_EVENT: AtomicIsize = AtomicIsize::new(0);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// True when this is the only copy of the app. False when another copy
    /// is already running; that copy is then asked to show its window.
    pub fn claim() -> bool {
        let mutex_name = wide(MUTEX_NAME);
        let event_name = wide(EVENT_NAME);
        unsafe {
            let mutex = match CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) {
                Ok(handle) => handle,
                // If the check itself fails, let the app start.
                Err(_) => return true,
            };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(mutex);
                if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_name.as_ptr())) {
                    let _ = SetEvent(event);
                    let _ = CloseHandle(event);
                }
                return false;
            }
            if let Ok(event) = CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) {
                SHOW_EVENT.store(event.0 as isize, Ordering::SeqCst);
            }
            // The mutex handle is left open until the process ends, so the
            // "already running" check stays true for the whole run.
            let _ = mutex;
            true
        }
    }

    /// Call `show` on a background thread every time a second launch asks
    /// this copy to show its window.
    pub fn listen(show: impl Fn() + Send + 'static) {
        let raw = SHOW_EVENT.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("eleon-single".to_string())
            .spawn(move || loop {
                // The raw handle value is sent (the handle stays open for the
                // whole life of the app), so the closure is Send.
                let event = HANDLE(raw as *mut std::ffi::c_void);
                if unsafe { WaitForSingleObject(event, 800) } == WAIT_OBJECT_0 {
                    show();
                }
            });
    }
}

#[cfg(not(target_os = "windows"))]
mod single_instance {
    pub fn claim() -> bool {
        true
    }
    pub fn listen(_show: impl Fn() + Send + 'static) {}
}

// ---------------------------------------------------------------------------
// App setup
// ---------------------------------------------------------------------------

pub fn run() {
    // Only one copy of the app at a time: a second start shows the first
    // copy's window instead of running a second hunter on the same PC.
    if !single_instance::claim() {
        return;
    }
    let app = tauri::Builder::default()
        .manage(AppState {
            layout: Mutex::new(Layout::default()),
            settings: Mutex::new(settings::Settings::default()),
            settings_problem: Mutex::new(None),
            ready_targets: Mutex::new(Vec::new()),
            progress: Mutex::new(HuntProgress::default()),
            hunt: Mutex::new(None),
            routes: Mutex::new(routes::RoutesFile::default()),
            pending_route: Mutex::new(Vec::new()),
            new_route: Mutex::new(false),
            layout_tx: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_catalog,
            get_state,
            get_hunts,
            clear_hunts,
            start_hunt,
            stop_hunt,
            set_hunting_ready,
            set_view,
            set_sidebar,
            toggle_fullscreen,
            open_external,
            set_modal,
            wiki_action,
            open_data_folder,
            request_hunt,
            get_settings,
            get_settings_info,
            save_settings,
            get_version,
            check_update,
            install_update,
            get_routes,
            start_recording,
            get_recording,
            stop_recording,
            save_recording,
            cancel_recording,
            delete_route,
            select_route,
            save_log,
            test_webhook,
            save_names,
            set_new_route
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

            // Stats bar over the game. It starts hidden, never takes focus,
            // has no frame or taskbar button, and lets clicks pass through.
            match tauri::WebviewWindowBuilder::new(
                app,
                OVERLAY_WINDOW,
                WebviewUrl::App("overlay.html".into()),
            )
            .title("Eleon Hunter Stats")
            .inner_size(OVERLAY_WIDTH, OVERLAY_HEIGHT)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .closable(false)
            .focused(false)
            .visible(false)
            .build()
            {
                Ok(overlay) => {
                    let _ = overlay.set_ignore_cursor_events(true);
                }
                Err(err) => {
                    eprintln!("Eleon Hunter: the stats overlay could not be created: {err}");
                }
            }

            // Load the saved settings (settings.ini; an older settings.json is
            // moved over once) and start on the page the user picked.
            let (saved, settings_problem) =
                settings::load_checked(&settings_path(&handle), Some(&legacy_settings_path(&handle)));
            let start_view = match saved.start_page {
                settings::StartPage::Wiki => View::Wiki,
                settings::StartPage::Hunter => View::Hunter,
            };
            let saved_routes = routes::load(&routes_path(&handle));
            {
                let state = app.state::<AppState>();
                *state.settings.lock().unwrap() = saved;
                *state.settings_problem.lock().unwrap() = settings_problem;
                *state.routes.lock().unwrap() = saved_routes;
                *state.layout.lock().unwrap() = Layout {
                    view: start_view,
                    sidebar_open: true,
                    modal: false,
                };
            }

            // Tray icon: a missing icon must not stop the app from starting.
            if let Err(err) = build_tray(&handle) {
                eprintln!("Eleon Hunter: the tray icon could not be created: {err}");
            }

            let show_handle = handle.clone();
            single_instance::listen(move || show_main_window(&show_handle));
            start_layout_thread(handle.clone());
            start_hotkey_thread(handle.clone());
            request_layout(&handle);
            emit_state(&handle);
            // Tell the page once more which view the app really shows, in
            // case the first state read arrived before the page was listening.
            let sync_handle = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(700));
                let view = sync_handle.state::<AppState>().layout.lock().unwrap().view;
                let _ = sync_handle.emit_to(APP_WEBVIEW, "view-changed", ViewChanged { view });
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            // The stats bar is a window too; only the main window counts here.
            if window.label() != MAIN_WINDOW {
                return;
            }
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
                        && !EXITING.load(Ordering::SeqCst)
                        && window.is_minimized().unwrap_or(false)
                        && window.is_visible().unwrap_or(false)
                    {
                        let _ = window.hide();
                    }
                    request_layout(app);
                }
                WindowEvent::CloseRequested { api, .. } => {
                    if EXITING.load(Ordering::SeqCst) {
                        return;
                    }
                    let close_to_tray = app
                        .state::<AppState>()
                        .settings
                        .lock()
                        .unwrap()
                        .close_to_tray;
                    if close_to_tray {
                        // X button -> hide to the tray icon. The tray's Exit
                        // item sets EXITING and quits for real.
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        // Close to tray is off: quit the whole app (tray icon,
                        // stats bar, hotkeys), so no hidden copy stays behind.
                        EXITING.store(true, Ordering::SeqCst);
                        api.prevent_close();
                        stop_hunt_internal(app);
                        let current = app.state::<AppState>().settings.lock().unwrap().clone();
                        let _ = settings::save(&settings_path(app), &current);
                        app.exit(0);
                    }
                }
                WindowEvent::Destroyed => {
                    // The main window is gone: never keep a hidden app alive.
                    if !EXITING.load(Ordering::SeqCst) {
                        EXITING.store(true, Ordering::SeqCst);
                        app.exit(0);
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
            // Last write of the settings, in case a change missed its save.
            let current = handle.state::<AppState>().settings.lock().unwrap().clone();
            let _ = settings::save(&settings_path(handle), &current);
        }
    });
}
