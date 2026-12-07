//! Spotify auto-play for listening-party members (spec 05): sign-in with PKCE through a one-shot loopback listener,
//! the saved refresh token, and the calls that start, pause, resume and seek the member's own Spotify. Every call runs
//! on a worker thread, one at a time; the client tick only decides what to do.

use crate::logic::names;
use crate::logic::spotify::{self as rules, Tokens};
use crate::platform::{self, Request};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Each player registers their own Spotify app and puts its client id in this file (spec 05). The mod has no
/// app id of its own.
const CLIENT_FILE: &str = "spotify.json";
const CLIENT_TEMPLATE: &str = "{
  \"client_id\": \"\"
}
";
const LOGIN_TIMEOUT_MS: i64 = 180_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Login {
    Idle,
    Waiting,
    Failed(String),
}

struct State {
    loaded: bool,
    dir: PathBuf,
    client_id: String,
    tokens: Option<Tokens>,
    login: Login,
    busy: bool,
    /// (translation key, English, wall ms).
    message: Option<(String, String, i64)>,
    /// The party song we started (its key), when, and whether the member moved off it.
    started: Option<(String, i64)>,
    skipped: bool,
    /// Holds a new party song back until it stays (spec 05).
    gate: rules::StartGate,
    last_seek: i64,
    last_toggle: i64,
    retry_at: i64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = state();
    let s = g.get_or_insert_with(|| State {
        loaded: false,
        dir: PathBuf::new(),
        client_id: String::new(),
        tokens: None,
        login: Login::Idle,
        busy: false,
        message: None,
        started: None,
        skipped: false,
        gate: rules::StartGate::new(),
        last_seek: 0,
        last_toggle: 0,
        retry_at: 0,
    });
    f(s)
}

fn token_path(dir: &std::path::Path) -> PathBuf {
    dir.join("spotify-token.json")
}

/// Load the app id and a saved refresh token (once).
pub fn init(config_dir: PathBuf) {
    let first = with(|s| {
        if s.loaded {
            return false;
        }
        s.loaded = true;
        s.dir = config_dir.join("sunnylyrics");
        true
    });
    if !first {
        return;
    }
    // File reads outside the lock.
    let dir = config_dir.join("sunnylyrics");
    let id = read_client_id(&dir);
    let refresh = std::fs::read_to_string(token_path(&dir))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("refresh_token").and_then(|r| r.as_str()).map(str::to_string));
    with(|s| {
        s.client_id = id;
        if let Some(refresh) = refresh
            && s.tokens.is_none()
        {
            // Expired on purpose: the first call refreshes it.
            s.tokens = Some(Tokens { access: String::new(), refresh, expires_at: 0 });
        }
    });
}

fn read_client_id(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(CLIENT_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("client_id").and_then(|c| c.as_str()).map(|c| c.trim().to_string()))
        .unwrap_or_default()
}

/// Read the player's app id again (the panel calls this when it opens, so an edited file counts at once).
pub fn reload_client_id() {
    let Some(dir) = with(|s| s.loaded.then(|| s.dir.clone())) else { return };
    let id = read_client_id(&dir);
    with(|s| s.client_id = id);
}

/// *Set up Spotify*: write an empty `spotify.json` (if missing) and open its folder.
pub fn open_setup() {
    let dir = with(|s| s.dir.clone());
    if dir.as_os_str().is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(CLIENT_FILE);
    if !file.exists() {
        let _ = std::fs::write(&file, CLIENT_TEMPLATE);
    }
    platform::open_folder(&dir);
}

fn say(key: &str, en: &str) {
    let now = platform::now_ms();
    if crate::perf_on() {
        crate::perf_line(format!("spotify says: {en}"));
    }
    with(|s| s.message = Some((key.to_string(), en.to_string(), now)));
}

fn save_refresh(dir: &std::path::Path, refresh: &str) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(token_path(dir), serde_json::json!({ "refresh_token": refresh }).to_string());
}

// ---- Sign-in -------------------------------------------------------------------------------------------------------

/// *Connect Spotify*: open the browser and wait for the callback on a worker thread.
pub fn connect() {
    let Some((client_id, dir)) = with(|s| {
        if s.client_id.is_empty() || s.login == Login::Waiting {
            return None;
        }
        s.login = Login::Waiting;
        Some((s.client_id.clone(), s.dir.clone()))
    }) else {
        return;
    };
    let _ = std::thread::Builder::new().name("sunnylyrics-spotify-login".into()).spawn(move || {
        let result = login(&client_id, &dir);
        with(|s| match result {
            Ok(t) => {
                s.tokens = Some(t);
                s.login = Login::Idle;
                s.message = None;
            }
            Err(e) => s.login = Login::Failed(e),
        });
    });
}

fn login(client_id: &str, dir: &std::path::Path) -> Result<Tokens, String> {
    let (verifier, st) = rules::new_secrets().ok_or("no randomness")?;
    let listener = TcpListener::bind(("127.0.0.1", rules::PORT)).map_err(|_| format!("port {} is busy", rules::PORT))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    platform::open_url(&rules::authorize_url(client_id, &rules::challenge(&verifier), &st));
    let deadline = platform::now_ms() + LOGIN_TIMEOUT_MS;
    let code = loop {
        if platform::now_ms() > deadline {
            return Err("timed out".into());
        }
        match listener.accept() {
            Ok((mut conn, _)) => {
                let _ = conn.set_nonblocking(false);
                let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 4096];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                let line = text.lines().next().unwrap_or("");
                match rules::parse_callback(line, &st) {
                    Ok(code) => {
                        reply(&mut conn, "Sunny Lyrics is connected to Spotify. You can go back to the game.");
                        break code;
                    }
                    Err(e) if e == "not the callback" => reply(&mut conn, ""),
                    Err(e) => {
                        reply(&mut conn, "Spotify sign-in didn't finish. You can close this tab.");
                        return Err(e);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let resp = platform::request(
        Request {
            method: "POST",
            url: format!("{}/api/token", rules::ACCOUNTS),
            headers: Vec::new(),
            body: Some(("application/x-www-form-urlencoded".into(), rules::code_body(client_id, &code, &verifier))),
        },
        Duration::from_secs(10),
    )?;
    let t = rules::parse_tokens(&resp.body, None, platform::now_ms()).ok_or_else(|| format!("token answer {}", resp.status))?;
    save_refresh(dir, &t.refresh);
    Ok(t)
}

fn reply(conn: &mut std::net::TcpStream, text: &str) {
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Sunny Lyrics</title><body style=\"font:16px sans-serif;background:#1c1c24;color:#fff;text-align:center;padding-top:20vh\"><h2 style=\"color:#ffd54a\">&#9834; Sunny Lyrics</h2><p>{text}</p>"
    );
    let _ = write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
}

/// *Disconnect Spotify*: forget the tokens and delete the saved one.
pub fn disconnect() {
    with(|s| {
        s.tokens = None;
        s.login = Login::Idle;
        s.started = None;
        s.message = None;
        let _ = std::fs::remove_file(token_path(&s.dir));
    });
}

// ---- Calls ---------------------------------------------------------------------------------------------------------

/// A valid access token, refreshing it when it has under 60 s left. Worker thread only.
fn access_token() -> Result<String, u16> {
    let now = platform::now_ms();
    let (tokens, client_id, dir) = with(|s| (s.tokens.clone(), s.client_id.clone(), s.dir.clone()));
    let t = tokens.ok_or(401u16)?;
    if t.expires_at - now > 60_000 && !t.access.is_empty() {
        return Ok(t.access);
    }
    let resp = platform::request(
        Request {
            method: "POST",
            url: format!("{}/api/token", rules::ACCOUNTS),
            headers: Vec::new(),
            body: Some(("application/x-www-form-urlencoded".into(), rules::refresh_body(&client_id, &t.refresh))),
        },
        Duration::from_secs(10),
    )
    .map_err(|_| 0u16)?;
    match rules::parse_tokens(&resp.body, Some(&t.refresh), now) {
        Some(n) => {
            if n.refresh != t.refresh {
                save_refresh(&dir, &n.refresh);
            }
            let access = n.access.clone();
            with(|s| s.tokens = Some(n));
            Ok(access)
        }
        None => {
            // The refresh token was revoked: sign in again.
            if resp.status == 400 || resp.status == 401 {
                disconnect();
            }
            Err(401)
        }
    }
}

/// One Web API call with the bearer token; a 401 refreshes once and retries.
fn call(method: &'static str, url: &str, body: Option<String>) -> Result<String, (u16, Option<u64>)> {
    for attempt in 0..2 {
        let token = access_token().map_err(|c| (c, None))?;
        let resp = platform::request(
            Request {
                method,
                url: url.to_string(),
                headers: vec![("Authorization".into(), format!("Bearer {token}"))],
                body: body.clone().map(|b| ("application/json".into(), b)),
            },
            Duration::from_secs(8),
        )
        .map_err(|e| {
            if crate::perf_on() {
                crate::perf_line(format!("spotify {method} {} failed: {e}", url.split('?').next().unwrap_or("")));
            }
            (0u16, None)
        })?;
        if crate::perf_on() {
            crate::perf_line(format!("spotify {method} {} -> {}", url.split('?').next().unwrap_or(""), resp.status));
        }
        match resp.status {
            200..=299 => return Ok(resp.body),
            401 if attempt == 0 => with(|s| {
                if let Some(t) = &mut s.tokens {
                    t.expires_at = 0;
                }
            }),
            code => return Err((code, resp.retry_after)),
        }
    }
    Err((401, None))
}

fn failed(code: u16, retry_after: Option<u64>) {
    let (key, en) = rules::error_text(code);
    say(key, en);
    let wait = if code == 429 { retry_after.unwrap_or(10) as i64 * 1000 } else { 5000 };
    with(|s| s.retry_at = platform::now_ms() + wait);
}

/// Starting the party song failed: say why and try the start again once the wait is over (instead of leaving the
/// member on their own song for the rest of it).
fn start_failed(code: u16, retry_after: Option<u64>) {
    failed(code, retry_after);
    with(|s| s.started = None);
}

/// Run `job` on a worker unless one is running.
fn spawn(job: impl FnOnce() + Send + 'static) {
    if with(|s| std::mem::replace(&mut s.busy, true)) {
        return;
    }
    let _ = std::thread::Builder::new().name("sunnylyrics-spotify".into()).spawn(move || {
        job();
        with(|s| s.busy = false);
    });
}

// ---- Auto-play -----------------------------------------------------------------------------------------------------

/// The party's song as a member sees it this tick.
pub struct PartyNow {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
    pub position_ms: i64,
    pub playing: bool,
}

/// The member's own player, when it plays the party's song.
pub struct OwnNow {
    pub position_ms: i64,
    pub playing: bool,
}

/// Client tick, for a connected party member with auto-play on.
pub fn autoplay(party: Option<PartyNow>, own: Option<OwnNow>) {
    let now = platform::now_ms();
    let ready = with(|s| s.tokens.is_some() && !s.busy && now >= s.retry_at && s.login != Login::Waiting);
    let Some(p) = party else {
        with(|s| {
            s.started = None;
            s.skipped = false;
            s.gate.forget();
        });
        return;
    };
    let (started, skipped) = with(|s| (s.started.clone(), s.skipped));
    let ours = started.as_ref().is_some_and(|(k, _)| *k == p.key);
    let start = with(|s| s.gate.tick(&p.key, now, ready && !ours && p.playing));
    if !ready {
        return;
    }
    if !ours {
        // A new party song: find it and start it at the party's position, once the host plays it and has stayed on it.
        if !start {
            return;
        }
        with(|s| {
            s.started = Some((p.key.clone(), now));
            s.skipped = false;
        });
        let (title, artist, duration, start_at) = (names::clean_title(&p.title), names::clean_artist(&p.artist), p.duration_ms, now.saturating_sub(p.position_ms));
        spawn(move || {
            let found = match call("GET", &rules::search_url(&title, &artist), None) {
                Ok(body) => rules::pick_track(&body, duration),
                Err((code, ra)) => return start_failed(code, ra),
            };
            let Some(uri) = found else {
                return say("sunnylyrics.spotify.not_found", "Couldn't find this song on Spotify");
            };
            // Where the party is by the time the call lands.
            let pos = platform::now_ms().saturating_sub(start_at).saturating_add(rules::CALL_LEAD_MS);
            match call("PUT", &format!("{}/me/player/play", rules::API), Some(rules::play_body(&uri, pos))) {
                Ok(_) => with(|s| s.message = None),
                Err((code, ra)) => start_failed(code, ra),
            }
        });
        return;
    }
    if skipped {
        return;
    }
    let since = started.map_or(0, |(_, at)| at);
    match own {
        // The member moved off the party song after we started it: stop steering until they resume.
        None => {
            if now - since > 8000 {
                with(|s| s.skipped = true);
            }
        }
        Some(o) => {
            let last_toggle = with(|s| s.last_toggle);
            if o.playing != p.playing && now - last_toggle > 2000 {
                with(|s| s.last_toggle = now);
                let path = if p.playing { "play" } else { "pause" };
                spawn(move || {
                    if let Err((code, ra)) = call("PUT", &format!("{}/me/player/{path}", rules::API), None) {
                        failed(code, ra);
                    }
                });
            } else if p.playing && o.playing && rules::needs_seek(o.position_ms, p.position_ms, now, with(|s| s.last_seek)) {
                with(|s| s.last_seek = now);
                let start_at = now.saturating_sub(p.position_ms);
                spawn(move || {
                    let pos = platform::now_ms().saturating_sub(start_at).saturating_add(rules::CALL_LEAD_MS);
                    if let Err((code, ra)) = call("PUT", &format!("{}/me/player/seek?position_ms={}", rules::API, pos.max(0)), None) {
                        failed(code, ra);
                    }
                });
            }
        }
    }
}

/// *Resume party song*: start the party song again.
pub fn resume() {
    with(|s| {
        s.started = None;
        s.skipped = false;
        s.retry_at = 0;
    });
}

/// What the panel shows.
#[derive(Clone, Debug)]
pub struct View {
    pub configured: bool,
    pub connected: bool,
    pub login: Login,
    pub message: Option<(String, String)>,
    pub skipped: bool,
}

pub fn view() -> View {
    let now = platform::now_ms();
    with(|s| View {
        configured: !s.client_id.is_empty(),
        connected: s.tokens.is_some(),
        login: s.login.clone(),
        message: s.message.as_ref().filter(|m| now - m.2 < 15_000).map(|m| (m.0.clone(), m.1.clone())),
        skipped: s.skipped,
    })
}

/// The party host typed a song (spec 04 "Host controls"): search Spotify and play the first hit on their own account.
pub fn play_search(query: String) {
    if with(|s| s.tokens.is_none()) {
        return say("sunnylyrics.spotify.not_connected", "Connect Spotify first (Party page)");
    }
    spawn(move || {
        let found = match call("GET", &rules::free_search_url(&query), None) {
            Ok(body) => rules::pick_track(&body, 0),
            Err((code, ra)) => return failed(code, ra),
        };
        let Some(uri) = found else {
            return say("sunnylyrics.spotify.no_match", "Spotify found nothing for that");
        };
        match call("PUT", &format!("{}/me/player/play", rules::API), Some(rules::play_body(&uri, 0))) {
            Ok(_) => say("sunnylyrics.spotify.playing", "Playing on Spotify"),
            Err((code, ra)) => failed(code, ra),
        }
    });
}
