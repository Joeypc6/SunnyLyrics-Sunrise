//! Spotify auto-play rules (spec 05): PKCE, the authorize URL, the callback, choosing a track, tokens and drift.
//! The calls themselves are in `crate::spotify`.

use super::lrclib::encode;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const PORT: u16 = 43127;
pub const SCOPES: &str = "user-read-playback-state user-modify-playback-state";
pub const API: &str = "https://api.spotify.com/v1";
pub const ACCOUNTS: &str = "https://accounts.spotify.com";
pub const DRIFT_MS: i64 = 1500;
pub const SEEK_GAP_MS: i64 = 10_000;
/// Added to the party position for the time the play call takes.
pub const CALL_LEAD_MS: i64 = 300;

pub fn redirect_uri() -> String {
    format!("http://127.0.0.1:{PORT}/callback")
}

/// Base64url without padding (RFC 4648 §5).
pub fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        let chars = c.len() + 1;
        for i in 0..chars {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// The S256 code challenge of `verifier`.
pub fn challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

/// A verifier (64 chars) and a state (22 chars) from OS randomness.
pub fn new_secrets() -> Option<(String, String)> {
    let mut v = [0u8; 48];
    let mut s = [0u8; 16];
    getrandom::getrandom(&mut v).ok()?;
    getrandom::getrandom(&mut s).ok()?;
    Some((b64url(&v), b64url(&s)))
}

pub fn authorize_url(client_id: &str, challenge: &str, state: &str) -> String {
    format!(
        "{ACCOUNTS}/authorize?response_type=code&client_id={}&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={}&scope={}",
        encode(client_id),
        encode(&redirect_uri()),
        encode(challenge),
        encode(state),
        encode(SCOPES)
    )
}

/// The token request bodies (form-encoded).
pub fn code_body(client_id: &str, code: &str, verifier: &str) -> String {
    format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        encode(code),
        encode(&redirect_uri()),
        encode(client_id),
        encode(verifier)
    )
}

pub fn refresh_body(client_id: &str, refresh: &str) -> String {
    format!("grant_type=refresh_token&refresh_token={}&client_id={}", encode(refresh), encode(client_id))
}

/// Percent-decoding for query values.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The callback's request line (`GET /callback?code=..&state=.. HTTP/1.1`): the code, or why not.
pub fn parse_callback(request_line: &str, state: &str) -> Result<String, String> {
    let target = request_line.split_whitespace().nth(1).ok_or("bad request")?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Err("not the callback".into());
    }
    let mut code = None;
    let mut got_state = None;
    let mut error = None;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "code" => code = Some(decode(v)),
            "state" => got_state = Some(decode(v)),
            "error" => error = Some(decode(v)),
            _ => {}
        }
    }
    if let Some(e) = error {
        return Err(e);
    }
    if got_state.as_deref() != Some(state) {
        return Err("state mismatch".into());
    }
    code.ok_or_else(|| "no code".into())
}

/// Tokens from a token answer. A refresh answer may leave the refresh token out: keep `old_refresh`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    /// Wall ms when the access token expires.
    pub expires_at: i64,
}

pub fn parse_tokens(body: &str, old_refresh: Option<&str>, now_ms: i64) -> Option<Tokens> {
    let v: Value = serde_json::from_str(body).ok()?;
    let access = v.get("access_token")?.as_str()?.to_string();
    let refresh = v.get("refresh_token").and_then(Value::as_str).map(str::to_string).or_else(|| old_refresh.map(str::to_string))?;
    let secs = v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600);
    Some(Tokens { access, refresh, expires_at: now_ms + secs * 1000 })
}

pub fn search_url(title: &str, artist: &str) -> String {
    let mut q = format!("track:\"{}\"", title.replace('"', ""));
    if !artist.is_empty() {
        q.push_str(&format!(" artist:\"{}\"", artist.replace('"', "")));
    }
    format!("{API}/search?type=track&limit=5&q={}", encode(&q))
}

/// A free-text track search (the party host typed it).
pub fn free_search_url(query: &str) -> String {
    format!("{API}/search?type=track&limit=5&q={}", encode(query.trim()))
}

/// The best track URI from a search answer: closest in length (within 3 s when ours is known), else the first.
pub fn pick_track(body: &str, duration_ms: i64) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let items = v.get("tracks")?.get("items")?.as_array()?;
    let mut best: Option<(i64, String)> = None;
    for it in items {
        let Some(uri) = it.get("uri").and_then(Value::as_str) else { continue };
        let d = it.get("duration_ms").and_then(Value::as_i64).unwrap_or(0);
        let off = if duration_ms > 0 { d.saturating_sub(duration_ms).saturating_abs() } else { 0 };
        if duration_ms > 0 && off > 3000 {
            continue;
        }
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, uri.to_string()));
        }
    }
    best.map(|b| b.1)
}

pub fn play_body(uri: &str, position_ms: i64) -> String {
    serde_json::json!({ "uris": [uri], "position_ms": position_ms.max(0) }).to_string()
}

/// A party song must have held this long before a member's player is made to start it,
pub const START_HOLD_MS: i64 = 750;
/// and two starts are at least this far apart.
pub const START_GAP_MS: i64 = 2000;

/// When a member's player may start the party's song (Spotify or Kopuz): a host flipping through songs must not make
/// every member search for and play each one.
#[derive(Debug, Default)]
pub struct StartGate {
    /// The party's song, and since when it has been that one.
    candidate: Option<(String, i64)>,
    last_start: Option<i64>,
}

impl StartGate {
    pub const fn new() -> Self {
        StartGate { candidate: None, last_start: None }
    }

    /// Call on every tick with the party's song. True when it should be started now; `may_start` says a start is
    /// wanted and possible (the player isn't on this song and isn't busy).
    pub fn tick(&mut self, key: &str, now_ms: i64, may_start: bool) -> bool {
        if self.candidate.as_ref().is_none_or(|(k, since)| k != key || *since > now_ms) {
            self.candidate = Some((key.to_string(), now_ms));
        }
        let held = self.candidate.as_ref().is_some_and(|(_, since)| now_ms.saturating_sub(*since) >= START_HOLD_MS);
        let spaced = self.last_start.is_none_or(|t| !(0..START_GAP_MS).contains(&now_ms.saturating_sub(t)));
        let start = may_start && held && spaced;
        if start {
            self.last_start = Some(now_ms);
        }
        start
    }

    /// No party song: the next one has to hold again. The spacing of starts is kept.
    pub fn forget(&mut self) {
        self.candidate = None;
    }
}

/// Should we seek? Own position vs the party's, and when we last sought.
pub fn needs_seek(own_ms: i64, party_ms: i64, now_ms: i64, last_seek_ms: i64) -> bool {
    own_ms.abs_diff(party_ms) > DRIFT_MS as u64 && now_ms.saturating_sub(last_seek_ms) >= SEEK_GAP_MS
}

/// What a failed Web API call means for the player.
pub fn error_text(status: u16) -> (&'static str, &'static str) {
    match status {
        401 => ("sunnylyrics.spotify.err_auth", "Spotify sign-in expired: connect again"),
        403 => ("sunnylyrics.spotify.err_premium", "Spotify Premium is needed to start songs"),
        404 => ("sunnylyrics.spotify.err_device", "Open Spotify on a device first"),
        429 => ("sunnylyrics.spotify.err_busy", "Spotify is busy: trying again soon"),
        _ => ("sunnylyrics.spotify.err_other", "Spotify didn't answer"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_extreme_positions() {
        let body = r#"{"tracks":{"items":[{"uri":"u","duration_ms":-9223372036854775808}]}}"#;
        for n in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
            let _ = pick_track(body, n);
            for m in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                let _ = needs_seek(n, m, n, m);
            }
        }
    }

    #[test]
    fn t_spo_1_pkce() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"foobar"), "Zm9vYmFy");
        let (v, s) = new_secrets().unwrap();
        assert_eq!((v.len(), s.len()), (64, 22));
    }

    #[test]
    fn t_spo_2_authorize() {
        let u = authorize_url("abc", "CH", "ST");
        assert!(u.starts_with("https://accounts.spotify.com/authorize?response_type=code&client_id=abc"));
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A43127%2Fcallback"));
        assert!(u.contains("code_challenge_method=S256&code_challenge=CH&state=ST"));
        assert!(u.ends_with("scope=user-read-playback-state%20user-modify-playback-state"));
    }

    #[test]
    fn t_spo_3_callback() {
        assert_eq!(parse_callback("GET /callback?code=abc&state=xyz HTTP/1.1", "xyz"), Ok("abc".into()));
        assert!(parse_callback("GET /callback?code=abc&state=bad HTTP/1.1", "xyz").is_err());
        assert_eq!(parse_callback("GET /callback?error=access_denied&state=xyz HTTP/1.1", "xyz"), Err("access_denied".into()));
        assert!(parse_callback("GET /favicon.ico HTTP/1.1", "xyz").is_err());
        assert_eq!(parse_callback("GET /callback?code=a%2Fb&state=x HTTP/1.1", "x"), Ok("a/b".into()));
    }

    #[test]
    fn t_spo_4_pick() {
        let body = r#"{"tracks":{"items":[
            {"uri":"spotify:track:far","duration_ms":210000},
            {"uri":"spotify:track:near","duration_ms":201000},
            {"uri":"spotify:track:off","duration_ms":204000}]}}"#;
        assert_eq!(pick_track(body, 200_000).as_deref(), Some("spotify:track:near"));
        let only_off = r#"{"tracks":{"items":[{"uri":"spotify:track:off","duration_ms":204000}]}}"#;
        assert_eq!(pick_track(only_off, 200_000), None);
        assert_eq!(pick_track(only_off, 0).as_deref(), Some("spotify:track:off"));
    }

    #[test]
    fn t_spo_5_tokens() {
        let t = parse_tokens(r#"{"access_token":"A","refresh_token":"R","expires_in":3600}"#, None, 1000).unwrap();
        assert_eq!(t, Tokens { access: "A".into(), refresh: "R".into(), expires_at: 3_601_000 });
        let r = parse_tokens(r#"{"access_token":"B","expires_in":10}"#, Some("R"), 0).unwrap();
        assert_eq!(r.refresh, "R");
        assert!(parse_tokens(r#"{"error":"invalid_grant"}"#, Some("R"), 0).is_none());
    }

    /// A host flipping songs: no start while they flip faster than the hold, at most one per gap when slower, and the
    /// song they stop on plays.
    #[test]
    fn t_sec_song_flood_starts() {
        const TICK: i64 = 50;
        let mut gate = StartGate::new();
        let mut started = String::new();
        let mut starts: Vec<(i64, String)> = Vec::new();
        let mut now = 1_000_000;
        // As the client does it on each tick.
        let mut run = |key: &str, ms: i64, starts: &mut Vec<(i64, String)>| {
            let until = now + ms;
            while now < until {
                if gate.tick(key, now, started != key) {
                    started = key.to_string();
                    starts.push((now, started.clone()));
                }
                now += TICK;
            }
        };
        for i in 0..400 {
            run(&format!("fast{i}"), TICK, &mut starts);
        }
        assert!(starts.is_empty(), "{starts:?}");
        run("final", 10_000, &mut starts);
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].1, "final");

        starts.clear();
        for i in 0..40 {
            run(&format!("slow{i}"), START_HOLD_MS + TICK, &mut starts);
        }
        run("last", 10_000, &mut starts);
        assert!(starts.windows(2).all(|w| w[1].0 - w[0].0 >= START_GAP_MS), "{starts:?}");
        assert!(starts.len() <= 1 + (40 * (START_HOLD_MS + TICK) / START_GAP_MS) as usize, "{}", starts.len());
        assert_eq!(starts.last().map(|s| s.1.as_str()), Some("last"));
        assert_eq!(starts.iter().filter(|s| s.1 == "last").count(), 1);
    }

    #[test]
    fn t_spo_7_start_hold() {
        let mut gate = StartGate::new();
        assert!(!gate.tick("a", 0, true));
        assert!(!gate.tick("a", START_HOLD_MS - 1, true));
        assert!(gate.tick("a", START_HOLD_MS, true));
        // A flip away and back starts the hold again, also after the party's song was gone.
        assert!(!gate.tick("b", 10_000, true));
        assert!(!gate.tick("a", 10_100, true));
        gate.forget();
        assert!(!gate.tick("a", 20_000, true));
        assert!(!gate.tick("a", 30_000, false));
        assert!(gate.tick("a", 30_000, true));
    }

    #[test]
    fn t_spo_6_drift() {
        assert!(needs_seek(10_000, 11_600, 50_000, 0));
        assert!(!needs_seek(10_000, 11_000, 50_000, 0));
        assert!(!needs_seek(10_000, 11_600, 50_000, 45_000));
    }
}
