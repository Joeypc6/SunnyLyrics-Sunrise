//! Linux (and other Unix): MPRIS through the `playerctl` command, HTTP through `curl`. Both are common desktop
//! tools; without them the mod says so on its panel. On macOS the song comes from Spotify or Music (`mac.rs`).

use super::{MediaError, NowPlaying, Response};
use std::io::{self, BufWriter, Write};
use std::process::{Command, Stdio};

pub fn poll_media() -> Result<NowPlaying, MediaError> {
    if cfg!(target_os = "macos") {
        return super::mac::poll_media();
    }
    let fmt = "{{status}}\t{{xesam:title}}\t{{xesam:artist}}\t{{xesam:album}}\t{{mpris:length}}\t{{position}}\t{{playerName}}";
    // A preferred app ("Music app"): only its players.
    let players = match super::music_app() {
        1 => Some("spotify"),
        2 => Some("kopuz"),
        3 => Some("chromium,chrome,google-chrome,firefox,brave,vivaldi,opera,microsoft-edge,plasma-browser-integration"),
        _ => None,
    };
    let mut cmd = Command::new("playerctl");
    if let Some(p) = players {
        cmd.args(["-p", p]);
    }
    // A player that doesn't answer is "nothing playing"; only a missing playerctl is unsupported.
    let out = super::read_within(cmd.args(["metadata", "--format", fmt]), super::CONTROL_LIMIT).map_err(|e| match e.kind() {
        io::ErrorKind::TimedOut => MediaError::Nothing,
        _ => MediaError::Unsupported("Install playerctl so Sunny Lyrics can see your music player."),
    })?;
    if !out.status.success() {
        return Err(MediaError::Nothing);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let f: Vec<&str> = text.trim_end_matches('\n').split('\t').collect();
    if f.len() < 7 || f[1].trim().is_empty() {
        return Err(MediaError::Nothing);
    }
    let us = |s: &str| s.trim().parse::<i64>().unwrap_or(0);
    Ok(NowPlaying {
        playing: f[0] == "Playing",
        title: f[1].to_string(),
        artist: f[2].to_string(),
        album: f[3].to_string(),
        duration_ms: us(f[4]) / 1000,
        position_ms: us(f[5]) / 1000,
        sampled_at: super::now_ms(),
        rate: 1.0,
        app: f[6].to_string(),
        palette: None,
        art: None,
    })
}

pub fn request(req: &super::Request) -> Result<Response, String> {
    let mut cmd = Command::new("curl");
    let mut child = cmd
        .args(["-q", "-s", "-L", "--max-time", "8", "-D", "-", "-o", "-", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not start curl: {error}"))?;
    // The temporary pipe closes before curl sends the request. Config and error
    // output stay out of the process arguments, environment, and diagnostics.
    let config_result = write_request_config(BufWriter::new(child.stdin.take().expect("piped curl stdin")), req);
    // curl gives up by itself after `--max-time`; one that doesn't is killed.
    let out = super::output_within(child, std::time::Duration::from_secs(10)).map_err(|error| format!("Could not read curl response: {error}"))?;
    config_result.map_err(|error| format!("Could not write curl request: {error}"))?;
    if !out.status.success() {
        return Err(format!("curl request failed ({})", out.status));
    }
    // `-D -` puts the headers first; with redirects, the last block counts.
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut rest = text.as_str();
    let mut status = 0;
    let mut retry_after = None;
    while rest.starts_with("HTTP/") {
        let Some(end) = rest.find("\r\n\r\n").map(|i| (i, 4)).or_else(|| rest.find("\n\n").map(|i| (i, 2))) else { break };
        let head = &rest[..end.0];
        status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        retry_after = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("retry-after:").and_then(|v| v.trim().parse().ok()));
        rest = &rest[end.0 + end.1..];
    }
    Ok(Response { status, body: rest.to_string(), retry_after })
}

fn write_request_config(mut input: impl Write, req: &super::Request) -> io::Result<()> {
    fn option(input: &mut impl Write, name: &str, value: &str) -> io::Result<()> {
        write!(input, "{name} = \"")?;
        for character in value.chars() {
            let escape = match character {
                '\\' => "\\\\",
                '"' => "\\\"",
                '\t' => "\\t",
                '\n' => "\\n",
                '\r' => "\\r",
                '\u{b}' => "\\v",
                _ => {
                    write!(input, "{character}")?;
                    continue;
                }
            };
            input.write_all(escape.as_bytes())?;
        }
        writeln!(input, "\"")
    }

    option(&mut input, "url", &req.url)?;
    option(&mut input, "request", req.method)?;
    for (key, value) in &req.headers {
        option(&mut input, "header", &format!("{key}: {value}"))?;
    }
    if let Some((kind, body)) = &req.body {
        option(&mut input, "header", &format!("Content-Type: {kind}"))?;
        option(&mut input, "data-raw", body)?;
    } else if req.method != "GET" {
        option(&mut input, "header", "Content-Length: 0")?;
    }
    input.flush()
}

/// `playerctl previous`, `play-pause` or `next`.
pub fn control(c: super::Control) {
    if cfg!(target_os = "macos") {
        return super::mac::control(c);
    }
    let arg = match c {
        super::Control::Previous => "previous",
        super::Control::PlayPause => "play-pause",
        super::Control::Next => "next",
        super::Control::SeekBy(ms) => {
            let secs = format!("{:.1}{}", ms.unsigned_abs() as f64 / 1000.0, if ms < 0 { "-" } else { "+" });
            super::run_within(Command::new("playerctl").args(["position", &secs]), super::CONTROL_LIMIT);
            return;
        }
    };
    super::run_within(Command::new("playerctl").arg(arg), super::CONTROL_LIMIT);
}
