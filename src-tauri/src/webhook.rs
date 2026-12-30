//! Discord alerts: a webhook URL from the settings and short messages for
//! hunt start, hunt end and the "Test webhook" button. The HTTP POST uses
//! WinHTTP on Windows; the message text and URL checks are plain Rust.

use serde_json::json;

/// A Discord webhook URL: https, a Discord host, /api/webhooks/<id>/<token>.
pub fn valid_url(url: &str) -> bool {
    let url = url.trim();
    if url.len() < 30 || url.len() > 300 || url.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    if !matches!(
        host.to_ascii_lowercase().as_str(),
        "discord.com" | "discordapp.com" | "canary.discord.com" | "ptb.discord.com"
    ) {
        return false;
    }
    let path = path.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let Some(rest) = path.strip_prefix("api/webhooks/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() != 2 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

/// The JSON body Discord expects: a plain message from "Eleon Hunter".
pub fn body(content: &str) -> String {
    json!({ "username": "Eleon Hunter", "content": content }).to_string()
}

/// The webhook id and token from a checked webhook URL.
pub fn webhook_parts(url: &str) -> Option<(String, String)> {
    if !valid_url(url) {
        return None;
    }
    let rest = url.trim().split_once("://")?.1;
    let (_, path) = rest.split_once('/')?;
    let path = path.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let rest = path.strip_prefix("api/webhooks/")?;
    let (id, token) = rest.split_once('/')?;
    Some((id.to_string(), token.to_string()))
}

/// The Discord API address on the same host as the webhook (so proxies and
/// canary/ptb links talk to their own host).
pub fn api_base(webhook_url: &str) -> String {
    let host = webhook_url
        .trim()
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(host, _)| host)
        .unwrap_or("discord.com");
    format!("https://{host}/api/v10")
}

/// A Discord username: 2 to 32 letters, numbers, . or _ (not case sensitive).
pub fn valid_discord_name(name: &str) -> bool {
    let name = name.trim();
    (2..=32).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
}

/// A Roblox username: 3 to 20 letters, numbers or _ (not case sensitive).
pub fn valid_roblox_name(name: &str) -> bool {
    let name = name.trim();
    (3..=20).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A Discord user ID: 17 to 20 digits.
pub fn valid_discord_id(id: &str) -> bool {
    let id = id.trim();
    (17..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit())
}

/// The Roblox error when no user has the typed username.
pub const NO_ROBLOX_USER: &str = "No Roblox user has that username. Check the name.";

/// The name shown in Discord: `Display[Username]`, for example
/// `Doom[DoomSeemsDoomed]`. When the display name is empty or the same as the
/// username (any letter case), only the username is shown.
pub fn user_label(display: &str, username: &str) -> String {
    let username = username.trim();
    let display = display.trim();
    if username.is_empty() {
        return clip(display, 48);
    }
    if display.is_empty() || display.eq_ignore_ascii_case(username) {
        clip(username, 48)
    } else {
        clip(&format!("{display}[{username}]"), 48)
    }
}

/// Who gets a message: the label shown in the text and the Discord user id
/// to ping (empty when there is no ping).
#[derive(Clone, Default, Debug)]
pub struct Who {
    pub label: String,
    pub ping: String,
}

impl Who {
    /// The `<@id> ` prefix that pings the user when the id is known.
    fn mention(&self) -> String {
        let ping = self.ping.trim();
        if ping.is_empty() {
            String::new()
        } else {
            format!("<@{ping}> ")
        }
    }
}

/// A plain message body that pings one user (and nobody else) when `ping` is set.
fn with_ping(content: &str, ping: &str) -> String {
    let ping = ping.trim();
    if ping.is_empty() {
        body(content)
    } else {
        json!({
            "username": "Eleon Hunter",
            "content": content,
            "allowed_mentions": { "parse": [], "users": [ping] },
        })
        .to_string()
    }
}

/// The found Eleon as shown in the Discord card. The sprite is the wiki link
/// the Hunter list uses too, so Discord shows the same picture.
pub struct FoundCard {
    pub title: String,
    pub shiny: bool,
    pub sprite: String,
    pub rarity: String,
    pub location: String,
}

fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn rarity_color(rarity: &str, shiny: bool) -> u32 {
    if shiny {
        return 0xfacc15;
    }
    match rarity.trim().to_ascii_lowercase().as_str() {
        "common" => 0x94a3b8,
        "rare" => 0x60a5fa,
        "legendary" => 0xfbbf24,
        "mythical" => 0xe879f9,
        _ => 0x38bdf8,
    }
}

fn found_count(encounters: u32, seconds: u64) -> String {
    format!(
        "{encounters} encounter{} in {}",
        if encounters == 1 { "" } else { "s" },
        clock(seconds)
    )
}

/// The text line for a found Eleon: title, who found it (when a name is set),
/// encounters and hunt time.
pub fn found_line(title: &str, hunter: &str, encounters: u32, seconds: u64) -> String {
    let hunter = clip(hunter, 48);
    let by = if hunter.is_empty() {
        String::new()
    } else {
        format!(" by **{hunter}**")
    };
    format!("**{title}** found{by}! {}.", found_count(encounters, seconds))
}

/// JSON body for a found Eleon: the text line (with a ping for the hunter
/// when the Discord user id is known) plus an embed with the sprite from the
/// wiki, the description, rarity, place, encounters and hunt time.
pub fn found_body(card: &FoundCard, who: &Who, encounters: u32, seconds: u64) -> String {
    let title = clip(&card.title, 120);
    let title = if title.is_empty() { "Eleon".to_string() } else { title };
    let label = clip(&who.label, 48);
    let mut fields: Vec<serde_json::Value> = Vec::new();
    let rarity = clip(&card.rarity, 40);
    if !rarity.is_empty() {
        fields.push(json!({ "name": "Rarity", "value": rarity, "inline": true }));
    }
    fields.push(json!({ "name": "Encounters", "value": encounters.to_string(), "inline": true }));
    fields.push(json!({ "name": "Hunt time", "value": clock(seconds), "inline": true }));
    let place = clip(&card.location, 200);
    if !place.is_empty() {
        fields.push(json!({ "name": "Where", "value": place, "inline": false }));
    }
    let mut embed = json!({
        "title": title,
        "description": if card.shiny {
            "Shiny Eleon found! The hunt stopped with the battle open."
        } else {
            "Target found! The hunt stopped with the battle open."
        },
        "color": rarity_color(&card.rarity, card.shiny),
        "fields": fields,
        "footer": { "text": if label.is_empty() {
            "Eleon Hunter".to_string()
        } else {
            format!("Eleon Hunter · found by {label}")
        } },
    });
    let sprite = card.sprite.trim();
    // Only the wiki's own image links are put in the message.
    if sprite.starts_with("https://eleonadventure.com/") {
        embed["thumbnail"] = json!({ "url": sprite });
    }
    let content = format!("{}{}", who.mention(), found_line(&title, &label, encounters, seconds));
    let mut payload = json!({
        "username": "Eleon Hunter",
        "content": content,
        "embeds": [embed],
    });
    let ping = who.ping.trim();
    if !ping.is_empty() {
        payload["allowed_mentions"] = json!({ "parse": [], "users": [ping] });
    }
    payload.to_string()
}

/// Message sent when the hunt pauses and needs a look: the text line plus a
/// ping for the hunter when the Discord user id is known.
pub fn paused_body(reason: &str, encounters: u32, seconds: u64, who: &Who) -> String {
    let content = format!(
        "{}{}",
        who.mention(),
        finished_text(false, true, "", reason, encounters, seconds)
    );
    with_ping(&content, &who.ping)
}

fn title_words(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_list(targets: &[String]) -> String {
    targets
        .iter()
        .map(|t| title_words(t))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn clock(seconds: u64) -> String {
    let minutes = seconds / 60;
    let rest = seconds % 60;
    if minutes > 0 {
        format!("{minutes}m {rest:02}s")
    } else {
        format!("{rest}s")
    }
}

/// Message sent when a hunt starts. `hunter` is the Display[Username] label,
/// or empty for "Eleon Hunter".
pub fn started_text(targets: &[String], route: Option<&str>, hunter: &str) -> String {
    let names = title_list(targets);
    let hunter = clip(hunter, 48);
    let who = if hunter.is_empty() {
        "**Eleon Hunter**".to_string()
    } else {
        format!("**{hunter}**")
    };
    match route {
        Some(name) if !name.trim().is_empty() => format!(
            "{who} started hunting **{names}** on the saved route **{}**.",
            name.trim()
        ),
        _ => format!("{who} started hunting **{names}** in the grass."),
    }
}

/// Message sent when a hunt ends: target or shiny found, paused, or stopped.
pub fn finished_text(
    found: bool,
    paused: bool,
    target: &str,
    reason: &str,
    encounters: u32,
    seconds: u64,
) -> String {
    let count = format!(
        "{encounters} encounter{} in {}",
        if encounters == 1 { "" } else { "s" },
        clock(seconds)
    );
    if found {
        let target = target.trim();
        if let Some(shiny) = target.strip_prefix("shiny ") {
            let name = title_words(shiny);
            let name = if name.is_empty() { "Eleon".to_string() } else { name };
            format!("**Shiny {name}** found! {count}.")
        } else if target.is_empty() {
            format!("**Target found!** {count}.")
        } else {
            format!("**{}** found! {count}.", title_words(target))
        }
    } else if paused {
        format!("Hunt paused: {reason} ({count}).")
    } else {
        format!("Hunt stopped. {count}.")
    }
}

pub fn test_text() -> String {
    "**Eleon Hunter** test message. Alerts work.".to_string()
}

/// JSON body for the Roblox username lookup.
pub fn roblox_lookup_body(username: &str) -> String {
    json!({ "usernames": [username.trim()], "excludeBannedUsers": false }).to_string()
}

/// Read the Roblox answer: the canonical username and the display name,
/// only when the name matches what was asked (any letter case).
pub fn parse_roblox_user(json: &str, wanted: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let first = value.get("data")?.as_array()?.first()?;
    let name = first.get("name")?.as_str()?.trim().to_string();
    let display = first
        .get("displayName")
        .and_then(|d| d.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() || !name.eq_ignore_ascii_case(wanted.trim()) {
        return None;
    }
    Some((name, display))
}

/// The server (guild) id of a webhook, from the "Get Webhook" answer.
pub fn webhook_guild_id(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let id = value.get("guild_id")?.as_str()?.trim().to_string();
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id)
    } else {
        None
    }
}

/// The Discord user id of a member with this username (any letter case) from
/// the public server widget list.
pub fn widget_user_id(json: &str, username: &str) -> Option<String> {
    let wanted = username.trim();
    if wanted.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    for member in value.get("members")?.as_array()? {
        let name = member.get("username").and_then(|n| n.as_str()).unwrap_or("");
        if name.eq_ignore_ascii_case(wanted) {
            let id = member.get("id").and_then(|i| i.as_str()).unwrap_or("").trim();
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// Ask the Roblox website for the display name of a username (any letter
/// case). Returns (canonical username, display name).
pub fn lookup_roblox(username: &str) -> Result<(String, String), String> {
    let username = username.trim();
    if !valid_roblox_name(username) {
        return Err("A Roblox username has 3 to 20 letters, numbers or _ .".to_string());
    }
    let answer = net::post_text(
        "https://users.roblox.com/v1/usernames/users",
        &roblox_lookup_body(username),
    )
    .map_err(|e| format!("Roblox could not be asked for the display name: {e}"))?;
    parse_roblox_user(&answer, username).ok_or_else(|| NO_ROBLOX_USER.to_string())
}

/// Ask the Discord server's public widget list for the user id of
/// `username`. Works when the server (where the webhook is) has its public
/// member list on; returns None otherwise, so the saved Discord user ID is
/// then the way to ping.
pub fn resolve_discord_id(webhook_url: &str, username: &str) -> Option<String> {
    let username = username.trim();
    if username.is_empty() || !valid_url(webhook_url) {
        return None;
    }
    let (id, token) = webhook_parts(webhook_url)?;
    let base = api_base(webhook_url);
    let info = net::get_text(&format!("{base}/webhooks/{id}/{token}")).ok()?;
    let guild = webhook_guild_id(&info)?;
    let widget = net::get_text(&format!("{base}/guilds/{guild}/widget.json")).ok()?;
    widget_user_id(&widget, username)
}

/// Send one message to the webhook. Blocking, so call it from a worker thread.
pub fn send(url: &str, content: &str) -> Result<(), String> {
    send_body(url, &body(content))
}

/// Send a ready JSON body (for example the found Eleon card) to the webhook.
pub fn send_body(url: &str, json_body: &str) -> Result<(), String> {
    if !valid_url(url) {
        return Err("That is not a Discord webhook URL.".to_string());
    }
    net::post(url.trim(), json_body)
}

#[cfg(target_os = "windows")]
mod net {
    use std::ffi::c_void;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::GetLastError;
    use windows::Win32::Networking::WinHttp::*;

    struct Conn {
        session: *mut c_void,
        connect: *mut c_void,
        request: *mut c_void,
    }

    impl Drop for Conn {
        fn drop(&mut self) {
            unsafe {
                if !self.request.is_null() {
                    let _ = WinHttpCloseHandle(self.request);
                }
                if !self.connect.is_null() {
                    let _ = WinHttpCloseHandle(self.connect);
                }
                if !self.session.is_null() {
                    let _ = WinHttpCloseHandle(self.session);
                }
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn net_error(what: &str, code: u32) -> String {
        let hint = match code {
            12002 => "Discord did not answer in time",
            12007 => "The Discord address could not be found",
            12029 => "No connection to Discord could be made",
            12030 | 12152 => "The connection was closed by the server or by a proxy, firewall or VPN",
            12175 | 12157 => "The secure connection to Discord failed",
            _ => "The request failed",
        };
        format!("{hint} ({what}, Windows error {code}). Check your internet connection and the webhook URL.")
    }

    fn query_u32(request: *mut c_void, info: u32) -> Option<u32> {
        let mut value: u32 = 0;
        let mut len: u32 = std::mem::size_of::<u32>() as u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                request,
                info,
                PCWSTR::null(),
                Some(&mut value as *mut u32 as *mut c_void),
                &mut len,
                std::ptr::null_mut(),
            )
        };
        ok.ok().map(|_| value)
    }

    /// POST one JSON message to the webhook. Redirects are not followed: the
    /// URL was checked to be a Discord webhook, and the message must not be
    /// sent anywhere else.
    pub fn post(url: &str, body: &str) -> Result<(), String> {
        let parsed = url::Url::parse(url).map_err(|_| "That is not a Discord webhook URL.".to_string())?;
        if parsed.scheme() != "https" {
            return Err("That is not a Discord webhook URL.".to_string());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "That is not a Discord webhook URL.".to_string())?
            .to_string();
        let mut target = parsed.path().to_string();
        if let Some(query) = parsed.query() {
            target.push('?');
            target.push_str(query);
        }

        let mut conn = Conn {
            session: std::ptr::null_mut(),
            connect: std::ptr::null_mut(),
            request: std::ptr::null_mut(),
        };
        let agent = wide("EleonHunter");
        let timeout = 15_000u32.to_le_bytes();
        conn.session = unsafe {
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        if conn.session.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpOpen", code));
        }
        unsafe {
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_CONNECT_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_SEND_TIMEOUT, Some(&timeout));
        }

        let host_w = wide(&host);
        conn.connect = unsafe { WinHttpConnect(conn.session, PCWSTR(host_w.as_ptr()), 443, 0) };
        if conn.connect.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpConnect", code));
        }
        let target_w = wide(&target);
        let method_w = wide("POST");
        conn.request = unsafe {
            WinHttpOpenRequest(
                conn.connect,
                PCWSTR(method_w.as_ptr()),
                PCWSTR(target_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        };
        if conn.request.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpOpenRequest", code));
        }

        let headers: Vec<u16> = "Content-Type: application/json\r\n".encode_utf16().collect();
        let bytes = body.as_bytes();
        let sent = unsafe {
            WinHttpSendRequest(
                conn.request,
                Some(&headers),
                Some(bytes.as_ptr() as *const c_void),
                bytes.len() as u32,
                bytes.len() as u32,
                0,
            )
        };
        if let Err(err) = sent {
            let code = unsafe { GetLastError().0 };
            return Err(format!("{} ({err})", net_error("WinHttpSendRequest", code)));
        }
        let received = unsafe { WinHttpReceiveResponse(conn.request, std::ptr::null_mut()) };
        if let Err(err) = received {
            let code = unsafe { GetLastError().0 };
            return Err(format!("{} ({err})", net_error("WinHttpReceiveResponse", code)));
        }
        let status = query_u32(conn.request, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER).unwrap_or(0);
        if (200..300).contains(&status) {
            Ok(())
        } else if status == 401 || status == 403 || status == 404 {
            Err("Discord did not accept the webhook. Check that it is still in the channel's Integrations.".to_string())
        } else if status == 429 {
            Err("Discord is limiting messages to this webhook (code 429). Try again in a moment.".to_string())
        } else {
            Err(format!("Discord answered with code {status}."))
        }
    }

    /// GET a fixed https address (the Discord API) and return the answer text.
    pub fn get_text(url: &str) -> Result<String, String> {
        request("GET", url, None)
    }

    /// POST JSON to a fixed https address (the Roblox website) and return the
    /// answer text.
    pub fn post_text(url: &str, body: &str) -> Result<String, String> {
        request("POST", url, Some(body))
    }

    /// One https request with WinHTTP. Redirects are not followed, so the
    /// request can never go to a host other than the fixed one in `url`.
    fn request(method: &str, url: &str, body: Option<&str>) -> Result<String, String> {
        let parsed = url::Url::parse(url).map_err(|_| "The address is not valid.".to_string())?;
        if parsed.scheme() != "https" {
            return Err("The address is not valid.".to_string());
        }
        let host = parsed.host_str().ok_or_else(|| "The address is not valid.".to_string())?.to_string();
        let mut target = parsed.path().to_string();
        if let Some(query) = parsed.query() {
            target.push('?');
            target.push_str(query);
        }

        let mut conn = Conn {
            session: std::ptr::null_mut(),
            connect: std::ptr::null_mut(),
            request: std::ptr::null_mut(),
        };
        let agent = wide("EleonHunter");
        let timeout = 15_000u32.to_le_bytes();
        conn.session = unsafe {
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        if conn.session.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpOpen", code));
        }
        unsafe {
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_CONNECT_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_SEND_TIMEOUT, Some(&timeout));
        }

        let host_w = wide(&host);
        conn.connect = unsafe { WinHttpConnect(conn.session, PCWSTR(host_w.as_ptr()), 443, 0) };
        if conn.connect.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpConnect", code));
        }
        let target_w = wide(&target);
        let method_w = wide(method);
        conn.request = unsafe {
            WinHttpOpenRequest(
                conn.connect,
                PCWSTR(method_w.as_ptr()),
                PCWSTR(target_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        };
        if conn.request.is_null() {
            let code = unsafe { GetLastError().0 };
            return Err(net_error("WinHttpOpenRequest", code));
        }

        let sent = match body {
            Some(text) => {
                let headers: Vec<u16> = "Content-Type: application/json\r\n".encode_utf16().collect();
                let bytes = text.as_bytes();
                unsafe {
                    WinHttpSendRequest(
                        conn.request,
                        Some(&headers),
                        Some(bytes.as_ptr() as *const c_void),
                        bytes.len() as u32,
                        bytes.len() as u32,
                        0,
                    )
                }
            }
            None => unsafe { WinHttpSendRequest(conn.request, None, None, 0, 0, 0) },
        };
        if let Err(err) = sent {
            let code = unsafe { GetLastError().0 };
            return Err(format!("{} ({err})", net_error("WinHttpSendRequest", code)));
        }
        let received = unsafe { WinHttpReceiveResponse(conn.request, std::ptr::null_mut()) };
        if let Err(err) = received {
            let code = unsafe { GetLastError().0 };
            return Err(format!("{} ({err})", net_error("WinHttpReceiveResponse", code)));
        }
        let status = query_u32(conn.request, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER).unwrap_or(0);
        let mut text = String::new();
        if (200..300).contains(&status) {
            loop {
                let mut avail: u32 = 0;
                if unsafe { WinHttpQueryDataAvailable(conn.request, &mut avail) }.is_err() || avail == 0 {
                    break;
                }
                let take = avail.min(64 * 1024);
                let mut buf = vec![0u8; take as usize];
                let mut read: u32 = 0;
                if unsafe {
                    WinHttpReadData(conn.request, buf.as_mut_ptr() as *mut c_void, take, &mut read)
                }
                .is_err()
                    || read == 0
                {
                    break;
                }
                text.push_str(&String::from_utf8_lossy(&buf[..read as usize]));
                if text.len() > 128 * 1024 {
                    break;
                }
            }
            Ok(text)
        } else {
            Err(format!("the server answered with code {status}"))
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod net {
    pub fn post(_url: &str, _body: &str) -> Result<(), String> {
        Err("Discord alerts only work on Windows 10 or 11.".to_string())
    }

    pub fn get_text(_url: &str) -> Result<String, String> {
        Err("The Discord member list can only be read on Windows 10 or 11.".to_string())
    }

    pub fn post_text(_url: &str, _body: &str) -> Result<String, String> {
        Err("Roblox name lookup only works on Windows 10 or 11.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_webhook_urls() {
        assert!(valid_url("https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_"));
        assert!(valid_url("https://discordapp.com/api/webhooks/42/abc_DEF-123"));
        assert!(valid_url("https://canary.discord.com/api/webhooks/42/token123/"));
        // Wrong host, scheme, path or junk are not accepted.
        assert!(!valid_url("http://discord.com/api/webhooks/42/token"));
        assert!(!valid_url("https://discord.com.evil.test/api/webhooks/42/token"));
        assert!(!valid_url("https://evil.test/api/webhooks/42/token"));
        assert!(!valid_url("https://discord.com/api/webhooks/42"));
        assert!(!valid_url("https://discord.com/api/webhooks/42/token/extra"));
        assert!(!valid_url("https://discord.com/api/webhooks/42/tok en"));
        assert!(!valid_url("https://discord.com/channels/42/token"));
        assert!(!valid_url(""));
        assert!(!valid_url(&format!("https://discord.com/api/webhooks/42/{}", "a".repeat(280))));
    }

    #[test]
    fn writes_messages() {
        let targets = vec!["merringe".to_string(), "puppetear".to_string()];
        let start = started_text(&targets, None, "");
        assert!(start.contains("Merringe, Puppetear") && start.contains("in the grass"));
        assert!(start.starts_with("**Eleon Hunter** started"));
        let on_route = started_text(&targets, Some("Flower patch"), "Doom[DoomSeemsDoomed]");
        assert!(on_route.contains("saved route **Flower patch**"));
        assert!(on_route.starts_with("**Doom[DoomSeemsDoomed]** started"));

        let found = finished_text(true, false, "merringe", "", 23, 125);
        assert_eq!(found, "**Merringe** found! 23 encounters in 2m 05s.");
        let shiny = finished_text(true, false, "shiny puppetear", "", 1, 12);
        assert_eq!(shiny, "**Shiny Puppetear** found! 1 encounter in 12s.");
        let paused = finished_text(false, true, "", "Not sure what it found", 4, 61);
        assert!(paused.starts_with("Hunt paused: Not sure what it found (4 encounters in 1m 01s)."));
        let stopped = finished_text(false, false, "", "Stopped.", 0, 3);
        assert_eq!(stopped, "Hunt stopped. 0 encounters in 3s.");

        // The JSON body is valid and keeps quotes and newlines safe.
        let body = body("He said \"hi\"\nline 2");
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["content"], "He said \"hi\"\nline 2");
        assert_eq!(value["username"], "Eleon Hunter");
    }

    #[test]
    fn user_label_is_display_bracket_username() {
        // DoomSeemsDoomed on Roblox: display name Doom.
        assert_eq!(user_label("Doom", "DoomSeemsDoomed"), "Doom[DoomSeemsDoomed]");
        // Any letter case counts as the same name: no double name.
        assert_eq!(user_label("doomseemsdoomed", "DOOMSEEMSDOOMED"), "DOOMSEEMSDOOMED");
        assert_eq!(user_label("", "DoomSeemsDoomed"), "DoomSeemsDoomed");
        assert_eq!(user_label("Doom", ""), "Doom");
        assert_eq!(user_label("  Doom ", " doomseemsdoomed "), "Doom[doomseemsdoomed]");
    }

    #[test]
    fn found_card_has_sprite_and_hunter() {
        let card = FoundCard {
            title: "Shiny Puppetear".to_string(),
            shiny: true,
            sprite: "https://eleonadventure.com/images/eleons/puppetear.webp".to_string(),
            rarity: "Mythical".to_string(),
            location: "Whispering Woods".to_string(),
        };
        let who = Who {
            label: "Doom[DoomSeemsDoomed]".to_string(),
            ping: String::new(),
        };
        let value: serde_json::Value =
            serde_json::from_str(&found_body(&card, &who, 12, 185)).unwrap();
        assert_eq!(
            value["content"],
            "**Shiny Puppetear** found by **Doom[DoomSeemsDoomed]**! 12 encounters in 3m 05s."
        );
        assert!(value.get("allowed_mentions").is_none());
        let embed = &value["embeds"][0];
        assert_eq!(embed["title"], "Shiny Puppetear");
        assert_eq!(embed["thumbnail"]["url"], "https://eleonadventure.com/images/eleons/puppetear.webp");
        assert_eq!(embed["color"], 0xfacc15);
        assert_eq!(embed["fields"][0]["value"], "Mythical");
        assert_eq!(embed["fields"][1]["value"], "12");
        assert_eq!(embed["fields"][2]["value"], "3m 05s");
        assert!(embed["footer"]["text"].as_str().unwrap().contains("found by Doom[DoomSeemsDoomed]"));

        // With a Discord user id the message pings that user and nobody else.
        let who = Who {
            label: "Doom[DoomSeemsDoomed]".to_string(),
            ping: "123456789012345678".to_string(),
        };
        let value: serde_json::Value =
            serde_json::from_str(&found_body(&card, &who, 12, 185)).unwrap();
        assert_eq!(
            value["content"],
            "<@123456789012345678> **Shiny Puppetear** found by **Doom[DoomSeemsDoomed]**! 12 encounters in 3m 05s."
        );
        assert_eq!(value["allowed_mentions"]["parse"].as_array().unwrap().len(), 0);
        assert_eq!(value["allowed_mentions"]["users"][0], "123456789012345678");

        // Without a name and sprite the card still works and drops the picture.
        let plain = FoundCard {
            title: "Merringe".to_string(),
            shiny: false,
            sprite: "http://evil.test/x.png".to_string(),
            rarity: "Common".to_string(),
            location: String::new(),
        };
        let none = Who::default();
        let value: serde_json::Value = serde_json::from_str(&found_body(&plain, &none, 1, 12)).unwrap();
        assert_eq!(value["content"], "**Merringe** found! 1 encounter in 12s.");
        assert!(value["embeds"][0].get("thumbnail").is_none());
        assert_eq!(value["embeds"][0]["color"], 0x94a3b8);
    }

    #[test]
    fn paused_message_pings_the_hunter() {
        let who = Who {
            label: "Doom[DoomSeemsDoomed]".to_string(),
            ping: "123456789012345678".to_string(),
        };
        let value: serde_json::Value =
            serde_json::from_str(&paused_body("Not sure what it found", 4, 61, &who)).unwrap();
        assert_eq!(
            value["content"],
            "<@123456789012345678> Hunt paused: Not sure what it found (4 encounters in 1m 01s)."
        );
        assert_eq!(value["allowed_mentions"]["users"][0], "123456789012345678");
        // No id: a plain message without mentions.
        let value: serde_json::Value =
            serde_json::from_str(&paused_body("Stopped by you", 0, 3, &Who::default())).unwrap();
        assert_eq!(value["content"], "Hunt paused: Stopped by you (0 encounters in 3s).");
        assert!(value.get("allowed_mentions").is_none());
    }

    #[test]
    fn reads_roblox_and_discord_answers() {
        // The real answer from users.roblox.com for "doomseemsdoomed".
        let roblox = r#"{"data":[{"requestedUsername":"doomseemsdoomed","hasVerifiedBadge":false,"id":918541727,"name":"DoomSeemsDoomed","displayName":"Doom"}]}"#;
        assert_eq!(
            parse_roblox_user(roblox, "doomseemsdoomed"),
            Some(("DoomSeemsDoomed".to_string(), "Doom".to_string()))
        );
        assert_eq!(
            parse_roblox_user(roblox, "DOOMSEEMSDOOMED"),
            Some(("DoomSeemsDoomed".to_string(), "Doom".to_string()))
        );
        // No user, another user or junk is not accepted.
        assert_eq!(parse_roblox_user(r#"{"data":[]}"#, "nobody"), None);
        assert_eq!(parse_roblox_user(roblox, "someoneelse"), None);
        assert_eq!(parse_roblox_user("<html>", "doomseemsdoomed"), None);
        // A display name with no displayName field falls back to empty.
        let bare = r#"{"data":[{"name":"DoomSeemsDoomed"}]}"#;
        assert_eq!(
            parse_roblox_user(bare, "DoomSeemsDoomed"),
            Some(("DoomSeemsDoomed".to_string(), String::new()))
        );

        let hook = "https://discord.com/api/webhooks/42/abc_DEF-123";
        assert_eq!(webhook_parts(hook), Some(("42".to_string(), "abc_DEF-123".to_string())));
        assert_eq!(webhook_parts("https://example.com/api/webhooks/42/x"), None);
        assert_eq!(api_base(hook), "https://discord.com/api/v10");
        assert_eq!(
            api_base("https://canary.discord.com/api/webhooks/42/token"),
            "https://canary.discord.com/api/v10"
        );
        let info = r#"{"id":"42","type":1,"guild_id":"999888777","channel_id":"5","name":"Hunt"}"#;
        assert_eq!(webhook_guild_id(info), Some("999888777".to_string()));
        assert_eq!(webhook_guild_id(r#"{"channel_id":"5"}"#), None);
        let widget = r#"{"id":"1","name":"Server","members":[{"id":"111","username":"Other","status":"online"},{"id":"123456789012345678","username":"DoomSeemsDoomed","status":"dnd"}]}"#;
        // Discord usernames are not case sensitive.
        assert_eq!(
            widget_user_id(widget, "doomseemsdoomed"),
            Some("123456789012345678".to_string())
        );
        assert_eq!(widget_user_id(widget, "DOOMSEEMSDOOMED"), Some("123456789012345678".to_string()));
        assert_eq!(widget_user_id(widget, "nothere"), None);
        assert_eq!(widget_user_id("{\"members\":null}", "doomseemsdoomed"), None);
        assert_eq!(widget_user_id("<html>", "doomseemsdoomed"), None);
    }

    #[test]
    fn checks_usernames_and_ids() {
        assert!(valid_discord_name("DoomSeemsDoomed"));
        assert!(valid_discord_name("doom.seems_doomed"));
        assert!(!valid_discord_name("d"));
        assert!(!valid_discord_name("doom seems"));
        assert!(!valid_discord_name(&"a".repeat(33)));
        assert!(valid_roblox_name("DoomSeemsDoomed"));
        assert!(valid_roblox_name("doomseemsdoomed"));
        assert!(!valid_roblox_name("ab"));
        assert!(!valid_roblox_name("doom.seems"));
        assert!(!valid_roblox_name(&"a".repeat(21)));
        assert!(valid_discord_id("123456789012345678"));
        assert!(!valid_discord_id("12345"));
        assert!(!valid_discord_id("12345678901234567x"));
        assert!(!valid_discord_id(&"1".repeat(21)));
    }

    #[test]
    fn roblox_lookup_body_lists_the_username() {
        let value: serde_json::Value = serde_json::from_str(&roblox_lookup_body(" doomseemsdoomed ")).unwrap();
        assert_eq!(value["usernames"][0], "doomseemsdoomed");
        assert_eq!(value["excludeBannedUsers"], false);
    }
}
