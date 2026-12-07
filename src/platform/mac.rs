//! macOS: Spotify and Apple Music through `osascript` (macOS has no public now-playing API for other apps since
//! 15.4). The script only asks an app that is already running, so it never launches one. The first time, macOS asks
//! the player whether Minecraft may control Spotify or Music (System Settings > Privacy > Automation).
//! The parser is plain text work and is unit-tested on every platform; only `poll_media` and `control` run here.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::{MediaError, NowPlaying};
use std::process::Command;
use std::sync::Mutex;

/// One line per running player: app, state, title, artist, album, duration ms, position ms. Times are rounded to
/// whole ms inside the script, so no locale decimal comma reaches the parser.
const SCRIPT: &str = r#"set out to ""
if application "Spotify" is running then
	tell application "Spotify"
		if player state is not stopped then
			set t to current track
			set out to out & "Spotify" & tab & (player state as text) & tab & (name of t) & tab & (artist of t) & tab & (album of t) & tab & ((duration of t) as integer) & tab & ((round ((player position) * 1000)) as integer) & linefeed
		end if
	end tell
end if
if application "Music" is running then
	tell application "Music"
		if player state is not stopped then
			set t to current track
			set out to out & "Music" & tab & (player state as text) & tab & (name of t) & tab & (artist of t) & tab & (album of t) & tab & ((round ((duration of t) * 1000)) as integer) & tab & ((round ((player position) * 1000)) as integer) & linefeed
		end if
	end tell
end if
return out"#;

/// The app the last song came from, for the panel's controls.
static LAST_APP: Mutex<Option<String>> = Mutex::new(None);

pub fn poll_media() -> Result<NowPlaying, MediaError> {
    // A player that doesn't answer is "nothing playing"; only a failure to run osascript is unsupported. The long limit
    // is for the first run: macOS holds the script while it asks for the Automation permission.
    let out = super::read_within(Command::new("osascript").args(["-e", SCRIPT]), std::time::Duration::from_secs(60)).map_err(|e| match e.kind() {
        std::io::ErrorKind::TimedOut => MediaError::Nothing,
        _ => MediaError::Unsupported("Sunny Lyrics could not run osascript to see your music player."),
    })?;
    if !out.status.success() {
        // Usually the Automation permission was refused.
        return Err(MediaError::Unsupported("Allow Minecraft to control Spotify or Music in System Settings > Privacy & Security > Automation."));
    }
    let np = parse(&String::from_utf8_lossy(&out.stdout), super::now_ms())?;
    *LAST_APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(np.app.clone());
    Ok(np)
}

/// The script's lines: a playing player wins over a paused one, then the first listed (Spotify).
pub fn parse(text: &str, now: i64) -> Result<NowPlaying, MediaError> {
    let mut best: Option<NowPlaying> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 || f[2].trim().is_empty() || !crate::logic::apps::app_matches(super::music_app(), f[0]) {
            continue;
        }
        let ms = |s: &str| s.trim().parse::<i64>().unwrap_or(0).max(0);
        let np = NowPlaying {
            playing: f[1].trim() == "playing",
            title: f[2].to_string(),
            artist: f[3].to_string(),
            album: f[4].to_string(),
            duration_ms: ms(f[5]),
            position_ms: ms(f[6]),
            sampled_at: now,
            rate: 1.0,
            app: f[0].trim().to_string(),
            palette: None,
            art: None,
        };
        if best.as_ref().is_none_or(|b| np.playing && !b.playing) {
            best = Some(np);
        }
    }
    best.ok_or(MediaError::Nothing)
}

/// The panel's buttons, sent to the app the song came from.
pub fn control(c: super::Control) {
    let Some(app) = LAST_APP.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    if let Some(script) = control_script(&app, c) {
        super::run_within(Command::new("osascript").args(["-e", &script]), super::CONTROL_LIMIT);
    }
}

pub fn control_script(app: &str, c: super::Control) -> Option<String> {
    if app != "Spotify" && app != "Music" {
        return None;
    }
    let what = match c {
        super::Control::Previous => "previous track".to_string(),
        super::Control::PlayPause => "playpause".to_string(),
        super::Control::Next => "next track".to_string(),
        super::Control::SeekBy(ms) => format!("set player position to (player position + ({}))", ms as f64 / 1000.0),
    };
    Some(format!("tell application \"{app}\" to {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_line() {
        let np = parse("Spotify\tplaying\tNumb\tLinkin Park\tMeteora\t185586\t42150\n", 1000).unwrap();
        assert_eq!((np.title.as_str(), np.artist.as_str(), np.album.as_str()), ("Numb", "Linkin Park", "Meteora"));
        assert_eq!((np.duration_ms, np.position_ms, np.playing, np.app.as_str()), (185586, 42150, true, "Spotify"));
    }

    #[test]
    fn playing_beats_paused() {
        let np = parse("Spotify\tpaused\tA\tX\tY\t1000\t10\nMusic\tplaying\tB\tX\tY\t2000\t20\n", 0).unwrap();
        assert_eq!(np.title, "B");
        let np = parse("Spotify\tplaying\tA\tX\tY\t1000\t10\nMusic\tplaying\tB\tX\tY\t2000\t20\n", 0).unwrap();
        assert_eq!(np.title, "A");
    }

    #[test]
    fn nothing_running() {
        assert_eq!(parse("", 0).unwrap_err(), MediaError::Nothing);
        assert_eq!(parse("Spotify\tplaying\t\tX\tY\t1\t1\n", 0).unwrap_err(), MediaError::Nothing);
    }

    #[test]
    fn controls() {
        assert_eq!(control_script("Music", super::super::Control::Next).unwrap(), "tell application \"Music\" to next track");
        assert_eq!(control_script("Spotify", super::super::Control::SeekBy(-10_000)).unwrap(), "tell application \"Spotify\" to set player position to (player position + (-10))");
        assert!(control_script("VLC", super::super::Control::PlayPause).is_none());
    }
}
