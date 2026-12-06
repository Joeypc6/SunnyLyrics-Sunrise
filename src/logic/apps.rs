//! Friendly names and badge colours for media-session apps (the panel showed a raw Windows id,
//! `SpotifyAB.SpotifyMusic_zpdnekdrzrea0!SPOTIFY`).

/// (needle in the lower-cased id, name, badge colour).
const KNOWN: &[(&str, &str, u32)] = &[
    ("kopuz", "Kopuz", 0xFFD54A),
    ("spotify", "Spotify", 0x1DB954),
    ("applemusic", "Apple Music", 0xFA243C),
    ("itunes", "iTunes", 0xFA243C),
    ("youtube", "YouTube Music", 0xFF3333),
    ("firefox", "Firefox", 0xFF7139),
    ("msedge", "Edge", 0x2B9BE8),
    ("chrome", "Chrome", 0x4C8BF5),
    ("brave", "Brave", 0xFB542B),
    ("opera", "Opera", 0xFF3344),
    ("vivaldi", "Vivaldi", 0xEF3939),
    ("vlc", "VLC", 0xFF8800),
    ("foobar", "foobar2000", 0xC8C8C8),
    ("musicbee", "MusicBee", 0x4F8FE6),
    ("zunemusic", "Media Player", 0x9A73E0),
    ("aimp", "AIMP", 0xF5A623),
    ("winamp", "Winamp", 0xF2C14E),
    ("tidal", "TIDAL", 0xE0E0E0),
    ("deezer", "Deezer", 0xA238FF),
    ("amazonmusic", "Amazon Music", 0x25D1DA),
    ("soundcloud", "SoundCloud", 0xFF5500),
    ("rhythmbox", "Rhythmbox", 0xE5A50A),
    ("strawberry", "Strawberry", 0xE0447A),
    ("cider", "Cider", 0xFA586A),
];

/// A friendly name and a badge colour for a media-session app id. Unknown ids are cleaned: the package's publisher
/// prefix, hash suffix and `!entry` are cut (`Publisher.App_hash!App` → `App`), and `.exe` is dropped.
pub fn app_label(app: &str) -> (String, u32) {
    let l = app.to_ascii_lowercase();
    if let Some(&(_, name, colour)) = KNOWN.iter().find(|(needle, _, _)| l.contains(needle)) {
        return (name.to_string(), colour);
    }
    // Chromium browsers and their web apps report a hashed id ("FKFRZWHIDXRKUKM2GOQJFEKASY", seen 2026-11-27).
    if is_hashed(app) {
        return ("Browser".to_string(), 0x4C8BF5);
    }
    let mut s = app.split('!').next().unwrap_or(app);
    if let Some((a, _hash)) = s.split_once('_') {
        s = a;
    }
    if let Some((_, last)) = s.rsplit_once('.')
        && !last.eq_ignore_ascii_case("exe")
        && !last.is_empty()
    {
        s = last;
    }
    let s = s.trim_end_matches(".exe").trim_end_matches(".EXE");
    let name = if s.is_empty() { "Media player".to_string() } else { s.to_string() };
    (name, 0xA8A8B0)
}

/// A long all-capitals-and-digits id with no dots: a Chromium profile's or web app's hashed AppUserModelID.
fn is_hashed(app: &str) -> bool {
    app.len() >= 16 && app.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Whether app id `app` is the preferred music app `pref` (1 Spotify, 2 Kopuz, 3 a browser; 0 takes any).
pub fn app_matches(pref: u8, app: &str) -> bool {
    match pref {
        1 => app.to_ascii_lowercase().contains("spotify"),
        2 => crate::logic::kopuz::is_kopuz_app(app),
        3 => is_browser(app),
        _ => true,
    }
}

/// Whether the media session is a web browser (or a web app in one).
pub fn is_browser(app: &str) -> bool {
    let l = app.to_ascii_lowercase();
    is_hashed(app) || ["firefox", "msedge", "chrome", "brave", "opera", "vivaldi"].iter().any(|b| l.contains(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(app_label("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!SPOTIFY"), ("Spotify".into(), 0x1DB954));
        assert_eq!(app_label("Spotify.exe").0, "Spotify");
        assert_eq!(app_label("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic").0, "Media Player");
        assert_eq!(app_label("kopuz").0, "Kopuz");
        assert_eq!(app_label("Publisher.CoolPlayer_abc123!App").0, "CoolPlayer");
        assert_eq!(app_label("someplayer.exe").0, "someplayer");
        assert_eq!(app_label("").0, "Media player");
        assert_eq!(app_label("FKFRZWHIDXRKUKM2GOQJFEKASY").0, "Browser");
        assert!(is_browser("FKFRZWHIDXRKUKM2GOQJFEKASY") && is_browser("Chrome") && !is_browser("Spotify.exe"));
    }
}
