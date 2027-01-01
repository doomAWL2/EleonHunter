//! User settings: keybinds, tray behavior, hunt options and the update check.
//!
//! Stored as a plain text INI file, `settings.ini`, in the app data folder
//! (`%APPDATA%\com.eleonhunter.app`), so the settings stay when the app is
//! updated, reinstalled or repaired by the built-in updater. The file is easy
//! to read and edit by hand:
//!
//! ```ini
//! [keys]
//! start_key=117
//! start_label=F6
//! ...
//! ```
//!
//! An older `settings.json` from versions before v0.4.5 is read once and
//! moved into `settings.ini`.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Name of the settings file in the app data folder.
pub const FILE_NAME: &str = "settings.ini";
/// Settings file used by older versions (read once for the move to INI).
pub const LEGACY_FILE_NAME: &str = "settings.json";
/// Copy of the last good settings file, written before each save.
pub const BACKUP_FILE_NAME: &str = "settings.bak.ini";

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
    /// Stop and chime when a Shiny Eleon shows up, even if it is not a target.
    pub shiny_alert: bool,
    /// Send hunt reports and alerts to a Discord webhook.
    pub discord_alerts: bool,
    /// The Discord webhook URL (empty when alerts are off).
    pub discord_webhook: String,
    /// Your Discord username (optional; not case sensitive). Shown and
    /// pinged in Discord messages when the app can find your Discord user.
    pub discord_name: String,
    /// Your Roblox username (optional; not case sensitive). Shown as
    /// Display[Username] in Discord messages.
    pub roblox_name: String,
    /// Roblox display name looked up on the Roblox website for `roblox_name`.
    pub roblox_display: String,
    /// Your Discord user ID (numbers only, optional). Needed for the ping
    /// when the server's public member list does not show you.
    pub discord_id: String,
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
            shiny_alert: true,
            discord_alerts: false,
            discord_webhook: String::new(),
            discord_name: String::new(),
            roblox_name: String::new(),
            roblox_display: String::new(),
            discord_id: String::new(),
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
    // A Discord webhook URL: empty (alerts off / no URL yet) or a real
    // Discord webhook link. Anything else is refused so a typo cannot send
    // messages to some other place.
    let link: String = settings.discord_webhook.trim().chars().take(300).collect();
    if !link.is_empty() && !crate::webhook::valid_url(&link) {
        return Err("That is not a Discord webhook URL. In Discord: Edit Channel, Integrations, Webhooks, Copy Webhook URL.".to_string());
    }
    settings.discord_webhook = link;
    // Names shown in Discord messages. Discord usernames: letters, numbers,
    // . and _ (a leading @ is dropped). Roblox usernames: letters, numbers
    // and _. The Roblox display name may also have spaces, - and . .
    let discord: String = settings
        .discord_name
        .trim()
        .trim_start_matches('@')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
        .take(32)
        .collect();
    settings.discord_name = discord;
    let roblox: String = settings
        .roblox_name
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(20)
        .collect();
    settings.roblox_name = roblox;
    let display: String = settings
        .roblox_display
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
        .take(32)
        .collect();
    settings.roblox_display = display.split_whitespace().collect::<Vec<_>>().join(" ");
    let id: String = settings
        .discord_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(20)
        .collect();
    settings.discord_id = id;
    let mut rarities: Vec<String> = Vec::new();
    for raw in &settings.rarity_targets {
        let id = raw.trim().to_ascii_lowercase();
        if matches!(
            id.as_str(),
            "common" | "rare" | "legendary" | "mythical" | "epic" | "limited"
        ) && !rarities.contains(&id)
        {
            rarities.push(id);
        }
    }
    settings.rarity_targets = rarities;
    Ok(settings)
}

// ---------------------------------------------------------------------------
// INI text
// ---------------------------------------------------------------------------

fn yes_no(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// The settings as INI text: sections, `key=value` lines, easy to read by hand.
pub fn to_ini(settings: &Settings) -> String {
    let mut out = String::new();
    out.push_str("; Eleon Hunter settings. The app saves this file by itself.\n");
    out.push_str("; You can edit it while the app is closed.\n");

    out.push_str("\n[keys]\n");
    out.push_str(&format!("start_key={}\n", settings.start_key.code));
    out.push_str(&format!("start_label={}\n", settings.start_key.label));
    out.push_str(&format!("stop_key={}\n", settings.stop_key.code));
    out.push_str(&format!("stop_label={}\n", settings.stop_key.label));

    out.push_str("\n[window]\n");
    out.push_str(&format!("minimize_to_tray={}\n", yes_no(settings.minimize_to_tray)));
    out.push_str(&format!("close_to_tray={}\n", yes_no(settings.close_to_tray)));
    out.push_str(&format!(
        "start_page={}\n",
        match settings.start_page {
            StartPage::Hunter => "hunter",
            StartPage::Wiki => "wiki",
        }
    ));

    out.push_str("\n[hunt]\n");
    out.push_str(&format!("chime={}\n", yes_no(settings.chime)));
    out.push_str(&format!("chime_volume={}\n", settings.chime_volume));
    out.push_str(&format!("walk_back={}\n", yes_no(settings.walk_back)));
    out.push_str(&format!("walk_back_minutes={}\n", settings.walk_back_minutes));
    out.push_str(&format!("keep_awake={}\n", yes_no(settings.keep_awake)));
    out.push_str(&format!("pause_unclear={}\n", yes_no(settings.pause_unclear)));
    out.push_str(&format!("anti_afk={}\n", yes_no(settings.anti_afk)));
    out.push_str(&format!("anti_afk_minutes={}\n", settings.anti_afk_minutes));
    out.push_str(&format!("shiny_alert={}\n", yes_no(settings.shiny_alert)));
    out.push_str(&format!("rarity_targets={}\n", settings.rarity_targets.join(",")));
    out.push_str(&format!("overlay={}\n", yes_no(settings.overlay)));

    out.push_str("\n[alerts]\n");
    out.push_str(&format!("discord_alerts={}\n", yes_no(settings.discord_alerts)));
    out.push_str(&format!("discord_webhook={}\n", settings.discord_webhook));
    out.push_str(&format!("discord_name={}\n", settings.discord_name));
    out.push_str(&format!("roblox_name={}\n", settings.roblox_name));
    out.push_str(&format!("roblox_display={}\n", settings.roblox_display));
    out.push_str(&format!("discord_id={}\n", settings.discord_id));

    out.push_str("\n[updates]\n");
    out.push_str(&format!("check_updates={}\n", yes_no(settings.check_updates)));
    out
}

fn parse_bool(text: &str, fallback: bool) -> bool {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => fallback,
    }
}

fn parse_number(text: &str, fallback: u32) -> u32 {
    text.trim().parse::<u32>().unwrap_or(fallback)
}

/// Read settings from INI text. Missing or broken lines keep the default
/// value, so a hand edit with a typo cannot break the app.
pub fn from_ini(text: &str) -> Settings {
    let d = Settings::default();
    let mut s = Settings::default();
    let mut start_label: Option<String> = None;
    let mut stop_label: Option<String> = None;
    let mut old_player_name = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        // Not used for keys: text after an inline comment ("value ; note").
        let value = value.split(" ;").next().unwrap_or(value).trim();
        match key.as_str() {
            "start_key" => s.start_key.code = parse_number(value, d.start_key.code),
            "start_label" => start_label = Some(value.to_string()),
            "stop_key" => s.stop_key.code = parse_number(value, d.stop_key.code),
            "stop_label" => stop_label = Some(value.to_string()),
            "minimize_to_tray" => s.minimize_to_tray = parse_bool(value, d.minimize_to_tray),
            "close_to_tray" => s.close_to_tray = parse_bool(value, d.close_to_tray),
            "start_page" => {
                s.start_page = if value.eq_ignore_ascii_case("wiki") {
                    StartPage::Wiki
                } else {
                    StartPage::Hunter
                }
            }
            "chime" => s.chime = parse_bool(value, d.chime),
            "chime_volume" => s.chime_volume = parse_number(value, d.chime_volume),
            "walk_back" => s.walk_back = parse_bool(value, d.walk_back),
            "walk_back_minutes" => s.walk_back_minutes = parse_number(value, d.walk_back_minutes),
            "keep_awake" => s.keep_awake = parse_bool(value, d.keep_awake),
            "pause_unclear" => s.pause_unclear = parse_bool(value, d.pause_unclear),
            "anti_afk" => s.anti_afk = parse_bool(value, d.anti_afk),
            "anti_afk_minutes" => s.anti_afk_minutes = parse_number(value, d.anti_afk_minutes),
            "shiny_alert" => s.shiny_alert = parse_bool(value, d.shiny_alert),
            "discord_alerts" => s.discord_alerts = parse_bool(value, d.discord_alerts),
            "discord_webhook" => s.discord_webhook = value.to_string(),
            // v0.5.1 had one "player_name"; it becomes both usernames.
            "player_name" => old_player_name = value.to_string(),
            "discord_name" => s.discord_name = value.to_string(),
            "roblox_name" => s.roblox_name = value.to_string(),
            "roblox_display" => s.roblox_display = value.to_string(),
            "discord_id" => s.discord_id = value.to_string(),
            "rarity_targets" => {
                s.rarity_targets = value
                    .split([',', ' '])
                    .map(|v| v.trim().to_ascii_lowercase())
                    .filter(|v| !v.is_empty())
                    .collect()
            }
            "overlay" => s.overlay = parse_bool(value, d.overlay),
            "check_updates" => s.check_updates = parse_bool(value, d.check_updates),
            _ => {}
        }
    }
    let old_name = old_player_name.trim();
    if !old_name.is_empty() {
        if s.discord_name.trim().is_empty() {
            s.discord_name = old_name.to_string();
        }
        if s.roblox_name.trim().is_empty() {
            s.roblox_name = old_name.to_string();
        }
    }
    if let Some(label) = start_label.filter(|l| !l.is_empty()) {
        s.start_key.label = label;
    } else if s.start_key.code != d.start_key.code {
        s.start_key.label = label_for(s.start_key.code);
    }
    if let Some(label) = stop_label.filter(|l| !l.is_empty()) {
        s.stop_key.label = label;
    } else if s.stop_key.code != d.stop_key.code {
        s.stop_key.label = label_for(s.stop_key.code);
    }
    s
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

fn backup_path(path: &Path) -> PathBuf {
    path.with_file_name(BACKUP_FILE_NAME)
}

fn read_ini(path: &Path) -> Option<Settings> {
    let text = std::fs::read_to_string(path).ok()?;
    sanitize(from_ini(&text)).ok()
}

fn read_legacy(path: &Path) -> Option<Settings> {
    let text = std::fs::read_to_string(path).ok()?;
    let parsed = serde_json::from_str::<Settings>(&text).ok()?;
    sanitize(parsed).ok()
}

/// Read `settings.ini`. A missing file gives the default settings. A file
/// that cannot be read falls back to the backup copy. On the first start
/// after an update from an older version, `legacy` (`settings.json`) is read
/// once and written to the INI file.
pub fn load(path: &Path, legacy: Option<&Path>) -> Settings {
    load_checked(path, legacy).0
}

/// Like [`load`], but also says what went wrong with the file, so the app can
/// show it. `None` means the file was read fine or simply does not exist yet.
pub fn load_checked(path: &Path, legacy: Option<&Path>) -> (Settings, Option<String>) {
    if path.exists() {
        if let Some(settings) = read_ini(path) {
            return (settings, None);
        }
        if let Some(settings) = read_ini(&backup_path(path)) {
            return (
                settings,
                Some(format!(
                    "{} could not be read, so the backup copy was used.",
                    path.display()
                )),
            );
        }
        return (
            Settings::default(),
            Some(format!(
                "{} could not be read, so the default settings are used.",
                path.display()
            )),
        );
    }
    if let Some(legacy) = legacy {
        if let Some(settings) = read_legacy(legacy) {
            // Move the old JSON settings into the INI file once.
            let _ = save(path, &settings);
            return (settings, None);
        }
    }
    (Settings::default(), None)
}

/// Write `settings.ini`. The old file is kept as `settings.bak.ini` first.
/// The file is written in place (no temp file and rename, which some
/// antivirus tools block for a moment) and then read back, so a failed or
/// lost write gives an error instead of quietly showing old values after the
/// next start.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create the settings folder {}: {e}", dir.display()))?;
    }
    let text = to_ini(settings);
    if path.exists() {
        let _ = std::fs::copy(path, backup_path(path));
    }
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    if let Err(first) = write() {
        // One more try: a scanner or indexer may hold the file for a moment.
        std::thread::sleep(std::time::Duration::from_millis(120));
        write().map_err(|_| format!("Could not save settings to {}: {first}", path.display()))?;
    }
    // Read the file back and compare it with what was meant to be saved.
    let back = std::fs::read_to_string(path)
        .map_err(|e| format!("The settings file {} could not be read back: {e}", path.display()))?;
    let same = sanitize(from_ini(&back))
        .map(|stored| to_ini(&stored) == text)
        .unwrap_or(false);
    if !same {
        return Err(format!(
            "The settings file {} did not keep the new values. Check that the folder is writable.",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eleon-settings-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ini_round_trip_keeps_every_field() {
        let mut s = Settings::default();
        s.start_key = KeyBind { code: 0x77, label: "F8".to_string() };
        s.stop_key = KeyBind { code: 0x78, label: "F9".to_string() };
        s.minimize_to_tray = false;
        s.close_to_tray = false;
        s.start_page = StartPage::Wiki;
        s.check_updates = false;
        s.chime = false;
        s.chime_volume = 35;
        s.walk_back = false;
        s.walk_back_minutes = 12;
        s.keep_awake = false;
        s.pause_unclear = false;
        s.anti_afk = false;
        s.anti_afk_minutes = 9;
        s.shiny_alert = false;
        s.discord_alerts = true;
        s.discord_webhook = "https://discord.com/api/webhooks/42/abc_DEF-123".to_string();
        s.discord_name = "Ash_01".to_string();
        s.roblox_name = "Username".to_string();
        s.roblox_display = "Display".to_string();
        s.discord_id = "123456789012345678".to_string();
        s.rarity_targets = vec!["rare".to_string(), "mythical".to_string()];
        s.overlay = false;
        let text = to_ini(&sanitize(s.clone()).unwrap());
        let back = sanitize(from_ini(&text)).unwrap();
        assert_eq!(to_ini(&back), text);
        assert_eq!(back.start_key.code, 0x77);
        assert_eq!(back.stop_key.label, "F9");
        assert!(!back.minimize_to_tray && !back.close_to_tray);
        assert_eq!(back.start_page, StartPage::Wiki);
        assert!(!back.check_updates && !back.chime && back.chime_volume == 35);
        assert!(!back.walk_back && back.walk_back_minutes == 12);
        assert!(!back.keep_awake && !back.pause_unclear);
        assert!(!back.anti_afk && back.anti_afk_minutes == 9);
        assert!(!back.shiny_alert && back.discord_alerts);
        assert_eq!(back.discord_webhook, "https://discord.com/api/webhooks/42/abc_DEF-123");
        assert_eq!(back.discord_name, "Ash_01");
        assert_eq!(back.roblox_name, "Username");
        assert_eq!(back.roblox_display, "Display");
        assert_eq!(back.discord_id, "123456789012345678");
        assert_eq!(back.rarity_targets, vec!["rare".to_string(), "mythical".to_string()]);
        assert!(!back.overlay);
    }

    #[test]
    fn webhook_url_is_checked_on_save() {
        let mut s = Settings::default();
        s.discord_webhook = "https://example.com/hook".to_string();
        assert!(sanitize(s.clone()).is_err());
        s.discord_webhook = "  https://discord.com/api/webhooks/42/abc_DEF-123  ".to_string();
        let clean = sanitize(s).unwrap();
        assert_eq!(clean.discord_webhook, "https://discord.com/api/webhooks/42/abc_DEF-123");
        // An empty link is fine (alerts on but no URL yet).
        let mut s = Settings::default();
        s.discord_webhook = String::new();
        assert!(sanitize(s).is_ok());
    }

    #[test]
    fn names_are_cleaned() {
        let mut s = Settings::default();
        s.discord_name = "  @Username!  <b>\n ".to_string();
        s.roblox_name = " User Name_1! ".to_string();
        s.roblox_display = "  Display   <b>  X  ".to_string();
        s.discord_id = " 123 456-789 abc ".to_string();
        let clean = sanitize(s).unwrap();
        assert_eq!(clean.discord_name, "Usernameb");
        assert_eq!(clean.roblox_name, "UserName_1");
        assert_eq!(clean.roblox_display, "Display b X");
        assert_eq!(clean.discord_id, "123456789");
        let d = Settings::default();
        assert!(d.discord_name.is_empty() && d.roblox_name.is_empty() && d.roblox_display.is_empty() && d.discord_id.is_empty());
    }

    #[test]
    fn old_player_name_becomes_both_usernames() {
        let s = from_ini("[alerts]\ndiscord_alerts=true\nplayer_name=Username\n");
        assert_eq!(s.discord_name, "Username");
        assert_eq!(s.roblox_name, "Username");
        // New keys win over the old one.
        let s = from_ini("player_name=Old\nroblox_name=NewName\n");
        assert_eq!(s.discord_name, "Old");
        assert_eq!(s.roblox_name, "NewName");
    }

    #[test]
    fn ini_ignores_junk_and_keeps_defaults() {
        let s = from_ini("garbage line\n[hunt]\nchime = no\nchime_volume=abc\nunknown=1\n; comment\noverlay=0\n");
        let d = Settings::default();
        assert!(!s.chime);
        assert_eq!(s.chime_volume, d.chime_volume);
        assert!(!s.overlay);
        assert_eq!(s.walk_back_minutes, d.walk_back_minutes);
        // A changed key code without a label gets a readable label.
        let s = from_ini("start_key=120\n");
        assert_eq!(s.start_key.code, 120);
        assert_eq!(s.start_key.label, "F9");
    }

    #[test]
    fn save_and_load_file() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(FILE_NAME);
        let mut s = Settings::default();
        s.chime = false;
        s.anti_afk_minutes = 7;
        save(&path, &sanitize(s).unwrap()).unwrap();
        let loaded = load(&path, None);
        assert!(!loaded.chime);
        assert_eq!(loaded.anti_afk_minutes, 7);
        // The text on disk is INI, not JSON.
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[hunt]") && text.contains("chime=false"));
        assert!(!text.trim_start().starts_with('{'));
        // A second save keeps the first as the backup copy.
        save(&path, &Settings::default()).unwrap();
        let backup = std::fs::read_to_string(dir.join(BACKUP_FILE_NAME)).unwrap();
        assert!(backup.contains("chime=false"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_uses_backup_and_says_so() {
        let dir = temp_dir("broken");
        let path = dir.join(FILE_NAME);
        let mut s = Settings::default();
        s.overlay = false;
        save(&path, &sanitize(s).unwrap()).unwrap();
        save(&path, &Settings::default()).unwrap();
        // Corrupt the main file beyond use (both keys the same).
        std::fs::write(&path, "start_key=117\nstop_key=117\n").unwrap();
        let (loaded, problem) = load_checked(&path, None);
        assert!(!loaded.overlay);
        assert!(problem.unwrap().contains("backup copy"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn moves_old_json_settings_once() {
        let dir = temp_dir("legacy");
        let ini = dir.join(FILE_NAME);
        let json = dir.join(LEGACY_FILE_NAME);
        let mut s = Settings::default();
        s.chime = false;
        s.overlay = false;
        s.start_key = KeyBind { code: 0x77, label: "F8".to_string() };
        std::fs::write(&json, serde_json::to_string(&s).unwrap()).unwrap();
        let (loaded, problem) = load_checked(&ini, Some(&json));
        assert!(problem.is_none());
        assert!(!loaded.chime && !loaded.overlay);
        assert_eq!(loaded.start_key.code, 0x77);
        assert!(ini.exists());
        let text = std::fs::read_to_string(&ini).unwrap();
        assert!(text.contains("start_key=119"));
        assert!(text.contains("chime=false"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
