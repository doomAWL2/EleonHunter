//! Built-in updater.
//!
//! It asks GitHub for the latest release of Eleon Hunter, downloads the
//! Windows setup file (`EleonHunter-Setup-x64.exe`) with a progress bar, then
//! runs that setup in silent mode (`/S /UPDATE /R`, the flags of the Tauri
//! installer: no clicks, update in place, start the new version when done)
//! and closes the old app. The new version starts by itself.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::AppHandle;

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/doomAWL2/EleonHunter/releases/latest";
const SETUP_ASSET: &str = "EleonHunter-Setup-x64.exe";
/// Only setup files from this repository's releases are accepted.
const SETUP_URL_PREFIX: &str = "https://github.com/doomAWL2/EleonHunter/releases/download/";
const MIN_SETUP_SIZE: u64 = 500_000;

static UPDATE_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, serde::Serialize)]
pub struct UpdateInfo {
    /// True when the latest release is newer than this build and has a setup file.
    pub available: bool,
    pub current: String,
    pub latest: String,
    pub url: Option<String>,
    pub size: u64,
    pub notes: Option<String>,
}

#[derive(Clone, serde::Serialize)]
pub struct UpdateProgress {
    /// "downloading", "installing" or "error".
    pub stage: String,
    pub downloaded: u64,
    /// Size from the server, or 0 when the server did not say.
    pub total: u64,
    pub message: Option<String>,
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn version_parts(v: &str) -> (u64, u64, u64) {
    let core = v.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut parts = core.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// True when `latest` is a newer version than `current` (for example v0.2.0 > v0.1.0).
pub fn is_newer(latest: &str, current: &str) -> bool {
    version_parts(latest) > version_parts(current)
}

/// Ask GitHub for the latest release and compare it with this build.
pub fn check() -> Result<UpdateInfo, String> {
    let current = current_version();
    let headers = format!(
        "User-Agent: EleonHunter/{current}\r\nAccept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
    );
    let body = http::get(LATEST_RELEASE_URL, &headers, 2_000_000).map_err(|e| {
        if e.contains("code 403") || e.contains("code 429") {
            format!("{e} GitHub is busy or its limit for this network was reached. Try again in a few minutes.")
        } else {
            e
        }
    })?;
    let text = String::from_utf8_lossy(&body);
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("GitHub sent an answer that could not be read: {e}"))?;
    if let Some(message) = json.get("message").and_then(|v| v.as_str()) {
        return Err(format!("GitHub answered: {message}"));
    }
    let latest = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if latest.is_empty() {
        return Err("The latest release has no version tag.".to_string());
    }
    let notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(1600)
        .collect::<String>();

    let asset = json
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|list| {
            list.iter().find(|a| {
                a.get("name").and_then(|n| n.as_str()) == Some(SETUP_ASSET)
            })
        });
    let (url, size) = match asset {
        Some(a) => (
            a.get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            a.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
        ),
        None => (String::new(), 0),
    };

    let available = is_newer(&latest, &current) && url.starts_with(SETUP_URL_PREFIX);
    Ok(UpdateInfo {
        available,
        current,
        latest,
        url: if available { Some(url) } else { None },
        size: if available { size } else { 0 },
        notes: if available && !notes.is_empty() {
            Some(notes)
        } else {
            None
        },
    })
}

fn emit(app: &AppHandle, progress: UpdateProgress) {
    use tauri::Emitter;
    let _ = app.emit_to(crate::APP_WEBVIEW, "update-progress", progress);
}

/// Start the update in the background. Progress is sent as `update-progress`
/// events; on success the setup runs and this app closes.
pub fn install(app: AppHandle, url: String) -> Result<(), String> {
    let url = url.trim().to_string();
    if !url.starts_with(SETUP_URL_PREFIX) {
        return Err("That update link is not from the Eleon Hunter release page.".to_string());
    }
    if UPDATE_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("An update is already being downloaded.".to_string());
    }
    let spawned = std::thread::Builder::new()
        .name("eleon-update".to_string())
        .spawn(move || {
            if let Err(err) = run(&app, &url) {
                UPDATE_RUNNING.store(false, Ordering::SeqCst);
                emit(
                    &app,
                    UpdateProgress {
                        stage: "error".to_string(),
                        downloaded: 0,
                        total: 0,
                        message: Some(err),
                    },
                );
            }
        });
    if spawned.is_err() {
        UPDATE_RUNNING.store(false, Ordering::SeqCst);
        return Err("Could not start the update.".to_string());
    }
    Ok(())
}

fn run(app: &AppHandle, url: &str) -> Result<(), String> {
    let dest = std::env::temp_dir().join(SETUP_ASSET);
    let _ = std::fs::remove_file(&dest);

    emit(
        app,
        UpdateProgress {
            stage: "downloading".to_string(),
            downloaded: 0,
            total: 0,
            message: None,
        },
    );
    let headers = format!(
        "User-Agent: EleonHunter/{}\r\nAccept: application/octet-stream\r\n",
        current_version()
    );
    let mut last_emit = Instant::now();
    let (downloaded, total) = http::download(url, &headers, &dest, |got, total| {
        if last_emit.elapsed() >= Duration::from_millis(100) || (total > 0 && got >= total) {
            last_emit = Instant::now();
            emit(
                app,
                UpdateProgress {
                    stage: "downloading".to_string(),
                    downloaded: got,
                    total,
                    message: None,
                },
            );
        }
    })?;
    let _ = total;
    if downloaded < MIN_SETUP_SIZE {
        let _ = std::fs::remove_file(&dest);
        return Err("The downloaded setup file is too small, so it was not used. Try again.".to_string());
    }

    emit(
        app,
        UpdateProgress {
            stage: "installing".to_string(),
            downloaded,
            total: downloaded,
            message: None,
        },
    );
    run_setup(&dest, app)
}

/// Run the downloaded setup silently: no clicks, update in place, and start
/// the new version when it is done. This app closes right after starting it.
#[cfg(target_os = "windows")]
fn run_setup(setup: &std::path::Path, app: &AppHandle) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(setup)
        // Tauri's installer flags: /S silent, /UPDATE update in place,
        // /R start the app again when the install is done.
        .args(["/S", "/UPDATE", "/R"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|e| format!("Could not start the setup file: {e}"))?;
    // Leave right away so the installer can replace the exe file.
    app.exit(0);
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn run_setup(_setup: &std::path::Path, _app: &AppHandle) -> Result<(), String> {
    Err("Updates are only supported on Windows.".to_string())
}

// ---------------------------------------------------------------------------
// Plain HTTPS GET / download
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod http {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::*;

    /// One HTTPS GET request. WinHTTP needs the session, connection and request
    /// handles to stay open while the body is read (closing the connection
    /// handle cancels the read with error 12017). They are closed on drop in
    /// the right order: request, then connection, then session.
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

    /// Plain words for a failed WinHTTP call. `what` is the function name and
    /// `code` is the Windows error (for example 12029 = cannot connect).
    fn net_error(what: &str, code: u32) -> String {
        let hint = match code {
            12002 => "GitHub did not answer in time",
            12007 => "The GitHub address could not be found",
            12017 => "The connection closed too early",
            12029 => "No connection to GitHub could be made",
            12030 | 12152 => "The connection was closed by the server or by a proxy, firewall or VPN",
            12175 | 12157 => "The secure connection to GitHub failed",
            _ => "The request failed",
        };
        format!("{hint} ({what}, Windows error {code}). Check your internet connection and try again.")
    }

    /// Run a WinHTTP call and read the Windows error when it fails.
    fn check(what: &str, ok: bool) -> Result<(), String> {
        if ok {
            Ok(())
        } else {
            let code = unsafe { windows::Win32::Foundation::GetLastError().0 };
            Err(net_error(what, code))
        }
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

    /// Open a GET request and return the open connection plus the size the
    /// server announced (0 when it did not say). Follows redirects (GitHub
    /// release files redirect to a file server).
    fn open(url: &str, headers: &str) -> Result<(Conn, u64), String> {
        let parsed = url::Url::parse(url).map_err(|_| "The update link is not valid.".to_string())?;
        if parsed.scheme() != "https" {
            return Err("The update link must use https.".to_string());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "The update link has no host.".to_string())?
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

        let agent = wide(&format!("EleonHunter/{}", env!("CARGO_PKG_VERSION")));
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
            let code = unsafe { windows::Win32::Foundation::GetLastError().0 };
            return Err(net_error("WinHttpOpen", code));
        }
        let timeout = 20_000u32.to_le_bytes();
        let redirect = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS.to_le_bytes();
        unsafe {
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_CONNECT_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_SEND_TIMEOUT, Some(&timeout));
            let _ = WinHttpSetOption(Some(conn.session), WINHTTP_OPTION_REDIRECT_POLICY, Some(&redirect));
        }

        let host_w = wide(&host);
        let port = parsed.port_or_known_default().unwrap_or(443);
        conn.connect = unsafe { WinHttpConnect(conn.session, PCWSTR(host_w.as_ptr()), port, 0) };
        if conn.connect.is_null() {
            let code = unsafe { windows::Win32::Foundation::GetLastError().0 };
            return Err(net_error("WinHttpConnect", code));
        }

        let target_w = wide(&target);
        conn.request = unsafe {
            WinHttpOpenRequest(
                conn.connect,
                windows::core::w!("GET"),
                PCWSTR(target_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        };
        if conn.request.is_null() {
            let code = unsafe { windows::Win32::Foundation::GetLastError().0 };
            return Err(net_error("WinHttpOpenRequest", code));
        }
        // Also ask for redirects on the request handle itself.
        unsafe {
            let _ = WinHttpSetOption(Some(conn.request), WINHTTP_OPTION_REDIRECT_POLICY, Some(&redirect));
        }

        let header_w: Vec<u16> = headers.encode_utf16().collect();
        let sent = unsafe { WinHttpSendRequest(conn.request, Some(&header_w), None, 0, 0, 0) };
        check("WinHttpSendRequest", sent.is_ok())?;
        let received = unsafe { WinHttpReceiveResponse(conn.request, std::ptr::null_mut()) };
        check("WinHttpReceiveResponse", received.is_ok())?;

        let status = query_u32(
            conn.request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        )
        .unwrap_or(0);
        if !(200..300).contains(&status) {
            return Err(format!("The server answered with code {status}."));
        }
        let total = query_u32(
            conn.request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
        )
        .unwrap_or(0) as u64;
        Ok((conn, total))
    }

    fn read_loop(
        request: *mut c_void,
        mut on_chunk: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read: u32 = 0;
            let got = unsafe {
                WinHttpReadData(
                    request,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut read,
                )
            };
            check("WinHttpReadData", got.is_ok())?;
            if read == 0 {
                break;
            }
            on_chunk(&buf[..read as usize])?;
        }
        Ok(())
    }

    /// GET a small document (the GitHub release information).
    pub fn get(url: &str, headers: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let (conn, _total) = open(url, headers)?;
        let mut out = Vec::new();
        read_loop(conn.request, |chunk| {
            if out.len() + chunk.len() > max_bytes {
                return Err("The server answer is too large.".to_string());
            }
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(out)
    }

    /// Download `url` into `dest`. `on_progress(downloaded, total)` is called
    /// after every chunk; `total` is 0 when the server did not send a size.
    pub fn download(
        url: &str,
        headers: &str,
        dest: &Path,
        mut on_progress: impl FnMut(u64, u64),
    ) -> Result<(u64, u64), String> {
        let (conn, total) = open(url, headers)?;
        let mut file =
            File::create(dest).map_err(|e| format!("Could not create the setup file: {e}"))?;
        let mut got: u64 = 0;
        read_loop(conn.request, |chunk| {
            file.write_all(chunk)
                .map_err(|e| format!("Could not write the setup file: {e}"))?;
            got += chunk.len() as u64;
            on_progress(got, total);
            Ok(())
        })?;
        file.flush()
            .map_err(|e| format!("Could not save the setup file: {e}"))?;
        Ok((got, total))
    }
}

#[cfg(not(target_os = "windows"))]
mod http {
    use std::path::Path;

    pub fn get(_url: &str, _headers: &str, _max_bytes: usize) -> Result<Vec<u8>, String> {
        Err("Updates are only supported on Windows.".to_string())
    }

    pub fn download(
        _url: &str,
        _headers: &str,
        _dest: &Path,
        _on_progress: impl FnMut(u64, u64),
    ) -> Result<(u64, u64), String> {
        Err("Updates are only supported on Windows.".to_string())
    }
}
