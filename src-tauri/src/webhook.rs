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
    let hunter = clip(hunter, 24);
    let by = if hunter.is_empty() {
        String::new()
    } else {
        format!(" by **{hunter}**")
    };
    format!("**{title}** found{by}! {}.", found_count(encounters, seconds))
}

/// JSON body for a found Eleon: the text line plus an embed with the sprite
/// from the wiki, the description, rarity, place, encounters and hunt time.
pub fn found_body(card: &FoundCard, hunter: &str, encounters: u32, seconds: u64) -> String {
    let title = clip(&card.title, 120);
    let title = if title.is_empty() { "Eleon".to_string() } else { title };
    let hunter = clip(hunter, 24);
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
        "footer": { "text": if hunter.is_empty() {
            "Eleon Hunter".to_string()
        } else {
            format!("Eleon Hunter · found by {hunter}")
        } },
    });
    let sprite = card.sprite.trim();
    // Only the wiki's own image links are put in the message.
    if sprite.starts_with("https://eleonadventure.com/") {
        embed["thumbnail"] = json!({ "url": sprite });
    }
    json!({
        "username": "Eleon Hunter",
        "content": found_line(&title, &hunter, encounters, seconds),
        "embeds": [embed],
    })
    .to_string()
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

/// Message sent when a hunt starts.
pub fn started_text(targets: &[String], route: Option<&str>) -> String {
    let names = title_list(targets);
    match route {
        Some(name) if !name.trim().is_empty() => format!(
            "**Eleon Hunter** started hunting **{names}** on the saved route **{}**.",
            name.trim()
        ),
        _ => format!("**Eleon Hunter** started hunting **{names}** in the grass."),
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
        conn.request = unsafe {
            WinHttpOpenRequest(
                conn.connect,
                windows::core::w!("POST"),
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
}

#[cfg(not(target_os = "windows"))]
mod net {
    pub fn post(_url: &str, _body: &str) -> Result<(), String> {
        Err("Discord alerts only work on Windows 10 or 11.".to_string())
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
        let start = started_text(&targets, None);
        assert!(start.contains("Merringe, Puppetear") && start.contains("in the grass"));
        let on_route = started_text(&targets, Some("Flower patch"));
        assert!(on_route.contains("saved route **Flower patch**"));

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
    fn found_card_has_sprite_and_hunter() {
        let card = FoundCard {
            title: "Shiny Puppetear".to_string(),
            shiny: true,
            sprite: "https://eleonadventure.com/images/eleons/puppetear.webp".to_string(),
            rarity: "Mythical".to_string(),
            location: "Whispering Woods".to_string(),
        };
        let value: serde_json::Value =
            serde_json::from_str(&found_body(&card, "Ash_01", 12, 185)).unwrap();
        assert_eq!(value["content"], "**Shiny Puppetear** found by **Ash_01**! 12 encounters in 3m 05s.");
        let embed = &value["embeds"][0];
        assert_eq!(embed["title"], "Shiny Puppetear");
        assert_eq!(embed["thumbnail"]["url"], "https://eleonadventure.com/images/eleons/puppetear.webp");
        assert_eq!(embed["color"], 0xfacc15);
        assert_eq!(embed["fields"][0]["value"], "Mythical");
        assert_eq!(embed["fields"][1]["value"], "12");
        assert_eq!(embed["fields"][2]["value"], "3m 05s");
        assert!(embed["footer"]["text"].as_str().unwrap().contains("found by Ash_01"));

        // Without a name and sprite the card still works and drops the picture.
        let plain = FoundCard {
            title: "Merringe".to_string(),
            shiny: false,
            sprite: "http://evil.test/x.png".to_string(),
            rarity: "Common".to_string(),
            location: String::new(),
        };
        let value: serde_json::Value = serde_json::from_str(&found_body(&plain, "", 1, 12)).unwrap();
        assert_eq!(value["content"], "**Merringe** found! 1 encounter in 12s.");
        assert!(value["embeds"][0].get("thumbnail").is_none());
        assert_eq!(value["embeds"][0]["color"], 0x94a3b8);
    }
}
