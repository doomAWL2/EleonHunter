//! User settings: keybinds, tray behavior, hunt options and the update check.
//!
//! Stored as `settings.json` in the app data folder
//! (`%APPDATA%\com.eleonhunter.app`), so they stay when the app is updated,
//! reinstalled or repaired by the built-in updater.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum StartPage {
    Hunter,
    Wiki,
}

/// One key on the keyboard. `code` is the Windows virtual-key code (polled
/// with `GetAsyncKeyState`), `label` is the name shown in the app (for
/// example "F6" or "Numpad 3").
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct KeyBind {
    pub code: u32,
    pub label: String,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub start_key: KeyBind,
    pub stop_key: KeyBind,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub start_page: StartPage,
    pub check_updates: bool,
    pub chime: bool,
    pub chime_volume: u32,
    pub walk_back: bool,
    pub walk_back_minutes: u32,
    pub keep_awake: bool,
    /// Stop with a warning noise when the Eleon name read is unclear.
    pub pause_unclear: bool,
    /// Press Space (Jump) when the user gives no input for a while.
    pub anti_afk: bool,
    /// Minutes without user input before the anti-AFK Jump press.
    pub anti_afk_minutes: u32,
    /// Rarities (lowercase ids) that also stop the hunt.
    pub rarity_targets: Vec<String>,
    /// Show the small stats bar over the game while hunting.
    pub overlay: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            start_key: KeyBind {
                code: 0x75,
                label: "F6".to_string(),
            },
            stop_key: KeyBind {
                code: 0x76,
                label: "F7".to_string(),
            },
            minimize_to_tray: true,
            close_to_tray: true,
            start_page: StartPage::Hunter,
            check_updates: true,
            chime: true,
            chime_volume: 70,
            walk_back: true,
            walk_back_minutes: 5,
            keep_awake: true,
            pause_unclear: true,
            anti_afk: true,
            anti_afk_minutes: 5,
            rarity_targets: Vec::new(),
            overlay: true,
        }
    }
}

/// Keys that cannot be used for the hunt hotkeys: mouse buttons, modifier-only
/// keys, Esc (cancels the key capture), F11 (fullscreen), Caps/Num/Scroll Lock,
/// the Windows keys, the menu key and the "no key" code.
fn reserved(code: u32) -> bool {
    matches!(
        code,
        0 | 1..=6 | 0x10..=0x12 | 0x14 | 0x1B | 0x5B..=0x5D | 0x7A | 0x90 | 0x91 | 0xA0..=0xA5 | 0xFF
    )
}

/// A readable name for a key, used when the app sends no label.
fn label_for(code: u32) -> String {
    match code {
        0x08 => "Backspace".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x13 => "Pause".to_string(),
        0x20 => "Space".to_string(),
        0x21 => "Page Up".to_string(),
        0x22 => "Page Down".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x6A => "Numpad *".to_string(),
        0x6B => "Numpad +".to_string(),
        0x6D => "Numpad -".to_string(),
        0x6E => "Numpad .".to_string(),
        0x6F => "Numpad /".to_string(),
        0x30..=0x39 | 0x41..=0x5A => ((code as u8) as char).to_string(),
        0x60..=0x69 => format!("Numpad {}", code - 0x60),
        0x70..=0x87 => format!("F{}", code - 0x6F),
        _ => format!("Key {code}"),
    }
}

fn clean_key(bind: &KeyBind, which: &str) -> Result<KeyBind, String> {
    let code = bind.code;
    if code > 0xFE || reserved(code) {
        return Err(format!(
            "{which} cannot use that key. Pick another key (F11, Esc and mouse buttons cannot be used)."
        ));
    }
    let label: String = bind
        .label
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " +-_/.,;'`[]\\".contains(*c))
        .take(16)
        .collect();
    let label = label.trim().to_string();
    let label = if label.is_empty() { label_for(code) } else { label };
    Ok(KeyBind { code, label })
}

/// Check and clean settings before they are stored, so a bad value can never
/// break the hotkeys or the hunt.
pub fn sanitize(mut settings: Settings) -> Result<Settings, String> {
    settings.start_key = clean_key(&settings.start_key, "Start hunt")?;
    settings.stop_key = clean_key(&settings.stop_key, "Stop hunt")?;
    if settings.start_key.code == settings.stop_key.code {
        return Err("Start hunt and Stop hunt must use different keys.".to_string());
    }
    settings.chime_volume = settings.chime_volume.min(100);
    settings.walk_back_minutes = settings.walk_back_minutes.clamp(1, 30);
    settings.anti_afk_minutes = settings.anti_afk_minutes.clamp(1, 15);
    let mut rarities: Vec<String> = Vec::new();
    for raw in &settings.rarity_targets {
        let id = raw.trim().to_ascii_lowercase();
        if matches!(id.as_str(), "common" | "rare" | "legendary" | "mythical") && !rarities.contains(&id) {
            rarities.push(id);
        }
    }
    settings.rarity_targets = rarities;
    Ok(settings)
}

/// Read `settings.json`. A missing or broken file gives the default settings.
pub fn load(path: &std::path::Path) -> Settings {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    let Ok(parsed) = serde_json::from_str::<Settings>(&text) else {
        return Settings::default();
    };
    sanitize(parsed).unwrap_or_default()
}

/// Write `settings.json` (pretty JSON, easy to read by hand).
pub fn save(path: &std::path::Path, settings: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create the data folder: {e}"))?;
    }
    let text = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Could not write settings: {e}"))?;
    std::fs::write(path, text).map_err(|e| format!("Could not save settings: {e}"))
}
