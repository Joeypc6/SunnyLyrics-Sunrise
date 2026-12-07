//! LRCLIB lookups (spec 01 "Lyric sources"): request URLs and choosing among results. The HTTP itself is in
//! `platform`.

use serde_json::Value;

pub const BASE: &str = "https://lrclib.net/api";

/// The User-Agent: the mod and its version, nothing personal.
pub fn user_agent() -> String {
    format!("SunnyLyrics/{} (Sunrise mod; https://github.com/Joeypc6)", env!("CARGO_PKG_VERSION"))
}

/// Percent-encode a query value (RFC 3986 unreserved characters kept).
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `/api/get` for an exact match (needs the duration).
pub fn get_url(title: &str, artist: &str, album: &str, duration_ms: i64) -> String {
    let secs = duration_ms.saturating_add(500) / 1000;
    let mut u = format!("{BASE}/get?track_name={}&artist_name={}", encode(title), encode(artist));
    if !album.is_empty() {
        u.push_str(&format!("&album_name={}", encode(album)));
    }
    u.push_str(&format!("&duration={secs}"));
    u
}

/// `/api/search` by title and artist.
pub fn search_url(title: &str, artist: &str) -> String {
    let mut u = format!("{BASE}/search?track_name={}", encode(title));
    if !artist.is_empty() {
        u.push_str(&format!("&artist_name={}", encode(artist)));
    }
    u
}

/// `/api/search?q=` free text ("artist title"): finds records whose names are spelled or split differently (a
/// Latin title for an Arabic-script one, "Artist - Title" in the title field).
pub fn query_url(q: &str) -> String {
    format!("{BASE}/search?q={}", encode(q))
}

/// What a lookup found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Synced(String),
    Plain(String),
    Instrumental,
    None,
}

fn str_field(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string)
}

/// One LRCLIB record.
pub fn from_record(v: &Value) -> Found {
    if v.get("instrumental").and_then(Value::as_bool) == Some(true) {
        return Found::Instrumental;
    }
    if let Some(s) = str_field(v, "syncedLyrics") {
        return Found::Synced(s);
    }
    if let Some(p) = str_field(v, "plainLyrics") {
        return Found::Plain(p);
    }
    Found::None
}

/// Parse an `/api/get` body.
pub fn parse_get(body: &str) -> Found {
    serde_json::from_str::<Value>(body).map(|v| from_record(&v)).unwrap_or(Found::None)
}

/// Pick from an `/api/search` body: synced closest in duration (within 4 s when ours is known), else plain, else none.
pub fn pick_search(body: &str, duration_ms: i64) -> Found {
    pick_search_within(body, duration_ms, 4.0)
}

/// How much longer than the song a music video may run (intro, outro, a skit) and still match it.
pub const VIDEO_EXTRA_S: f64 = 120.0;

/// [`pick_search`] for a music video: the song may be up to [`VIDEO_EXTRA_S`] shorter than the video (or 4 s longer).
pub fn pick_search_video(body: &str, duration_ms: i64) -> Found {
    pick_search_within(body, duration_ms, VIDEO_EXTRA_S)
}

/// Pick from a free-text `q=` search: as [`pick_search`], but only records that name our song (title or artist keys
/// overlap after folding accents), since free text also returns other songs of the same length.
pub fn pick_query(body: &str, duration_ms: i64, title: &str, artist: &str) -> Found {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(body) else { return Found::None };
    let (t, a) = (crate::logic::names::key(title), crate::logic::names::key(artist));
    let overlaps = |ours: &str, theirs: &str| !ours.is_empty() && !theirs.is_empty() && (theirs.contains(ours) || ours.contains(theirs));
    let kept: Vec<Value> = items
        .into_iter()
        .filter(|v| {
            let name = |k: &str| crate::logic::names::key(v.get(k).and_then(Value::as_str).unwrap_or(""));
            let (vt, va) = (name("trackName"), name("artistName"));
            // The title names it, or the artist does and the length is known (checked below).
            overlaps(&t, &vt) || (overlaps(&a, &va) && duration_ms > 0)
        })
        .collect();
    pick_within(kept, duration_ms, 4.0)
}

fn pick_search_within(body: &str, duration_ms: i64, shorter_by: f64) -> Found {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(body) else { return Found::None };
    pick_within(items, duration_ms, shorter_by)
}

fn pick_within(items: Vec<Value>, duration_ms: i64, shorter_by: f64) -> Found {
    let dist = |v: &Value| -> f64 {
        let d = v.get("duration").and_then(Value::as_f64).unwrap_or(f64::MAX);
        if duration_ms > 0 { (d - duration_ms as f64 / 1000.0).abs() } else { 0.0 }
    };
    let fits = |v: &Value| {
        let d = v.get("duration").and_then(Value::as_f64).unwrap_or(f64::MAX);
        let ours = duration_ms as f64 / 1000.0;
        duration_ms <= 0 || (d <= ours + 4.0 && d >= ours - shorter_by)
    };
    let best = |want: fn(&Found) -> bool| {
        items
            .iter()
            .filter(|v| fits(v))
            .map(|v| (dist(v), from_record(v)))
            .filter(|(_, f)| want(f))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, f)| f)
    };
    best(|f| matches!(f, Found::Synced(_)))
        .or_else(|| best(|f| matches!(f, Found::Instrumental)))
        .or_else(|| best(|f| matches!(f, Found::Plain(_))))
        .unwrap_or(Found::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_extreme_duration() {
        for n in [i64::MIN, -1, 0, i64::MAX] {
            let _ = get_url("t", "a", "", n);
            let _ = pick_search("[]", n);
        }
    }

    #[test]
    fn t_lib_1_url() {
        let u = get_url("Rock & Roll", "The Band", "", 201_600);
        assert_eq!(u, "https://lrclib.net/api/get?track_name=Rock%20%26%20Roll&artist_name=The%20Band&duration=202");
        assert!(search_url("a b", "").ends_with("search?track_name=a%20b"));
        assert_eq!(encode("é"), "%C3%A9");
    }

    #[test]
    fn t_lib_2_pick() {
        let body = r#"[
            {"duration": 210, "syncedLyrics": "[00:01.00]far", "plainLyrics": "far"},
            {"duration": 201, "syncedLyrics": "[00:01.00]near", "plainLyrics": "near"},
            {"duration": 200, "syncedLyrics": null, "plainLyrics": "plain"}
        ]"#;
        assert_eq!(pick_search(body, 200_000), Found::Synced("[00:01.00]near".into()));
        let plain_only = r#"[{"duration": 200, "syncedLyrics": null, "plainLyrics": "p"}]"#;
        assert_eq!(pick_search(plain_only, 200_000), Found::Plain("p".into()));
        let far = r#"[{"duration": 206, "syncedLyrics": "[00:01.00]x"}]"#;
        assert_eq!(pick_search(far, 200_000), Found::None);
        assert_eq!(pick_search(far, 0), Found::Synced("[00:01.00]x".into()));
        // A 4:49 music video of a 3:47 song.
        let song = r#"[{"duration": 227, "syncedLyrics": "[00:01.00]s"}]"#;
        assert_eq!(pick_search(song, 289_000), Found::None);
        assert_eq!(pick_search_video(song, 289_000), Found::Synced("[00:01.00]s".into()));
        assert_eq!(pick_search_video(song, 120_000), Found::None);
    }

    #[test]
    fn t_lib_4_query() {
        // Free text returns other songs too: only records naming ours count.
        let body = r#"[
            {"trackName": "Other", "artistName": "Someone", "duration": 161, "syncedLyrics": "[00:01.00]wrong"},
            {"trackName": "Tamally maak", "artistName": "عمرو دياب", "duration": 160, "syncedLyrics": "[00:01.00]right"}
        ]"#;
        assert_eq!(pick_query(body, 161_000, "تملي معاك", "عمرو دياب"), Found::Synced("[00:01.00]right".into()));
        assert_eq!(pick_query(body, 161_000, "Nothing", "Nobody"), Found::None);
        // "Artist - Title" in the title field, accents folded.
        let dashed = r#"[{"trackName": "TARKAN - Simarik", "artistName": "Tarkan", "duration": 234, "syncedLyrics": "[00:01.00]s"}]"#;
        assert_eq!(pick_query(dashed, 234_000, "Şımarık", "Tarkan"), Found::Synced("[00:01.00]s".into()));
        assert!(query_url("Nil Karataş Yok").ends_with("search?q=Nil%20Karata%C5%9F%20Yok"));
    }

    #[test]
    fn t_lib_3_instrumental() {
        assert_eq!(parse_get(r#"{"instrumental": true, "syncedLyrics": null}"#), Found::Instrumental);
        assert_eq!(parse_get("not json"), Found::None);
    }
}
