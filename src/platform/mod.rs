//! The operating system: the media session (what's playing) and HTTP. Sunrise has no host API for either yet
//! (MISSING-APIS.md, Sunny Lyrics), so the mod talks to the OS itself, on its own threads, never the game thread.

#[cfg(windows)]
mod win;
#[cfg(not(windows))]
mod unix;
// Built everywhere so its parser is tested on every platform; used on macOS only.
mod mac;

use crate::logic::worker::Worker;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The "Music app" setting (0 detect, 1 Spotify, 2 Kopuz, 3 a browser), copied here on each client tick.
static MUSIC_APP: AtomicU8 = AtomicU8::new(0);

pub fn set_music_app(v: u8) {
    MUSIC_APP.store(v, Ordering::Relaxed);
}

pub fn music_app() -> u8 {
    MUSIC_APP.load(Ordering::Relaxed)
}

/// What the media session reports (spec 01 "Now playing").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub position_ms: i64,
    /// Unix ms at which `position_ms` was true.
    pub sampled_at: i64,
    pub playing: bool,
    pub rate: f64,
    pub app: String,
    /// Three colours from the album art (spec 06), when the session has a picture.
    pub palette: Option<[u32; 3]>,
    /// The album art, [`ART_SIZE`] square, RGBA row by row (the now-playing card's cover).
    pub art: Option<std::sync::Arc<Vec<u8>>>,
}

/// The album art's side in pixels.
pub const ART_SIZE: u32 = 64;

/// Why there is no song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaError {
    /// No session, or nothing playing in it.
    Nothing,
    /// The OS has no media session support we can use (macOS, or Linux without playerctl).
    Unsupported(&'static str),
}

static FRAME_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static WORLD_READ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A render hook starts: the world hook (first in a frame) reads the clock; the GUI hook of the same frame shares that
/// reading, and reads it itself when no world hook ran (one clock read a frame, not four).
///
/// For the GUI hook it returns whether a world hook ran in this frame (its snapshot and mesh upkeep are then current).
pub fn begin_frame(world: bool) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    if world {
        FRAME_MS.store(now_ms(), Relaxed);
        WORLD_READ.store(true, Relaxed);
        true
    } else if WORLD_READ.swap(false, Relaxed) {
        true
    } else {
        FRAME_MS.store(now_ms(), Relaxed);
        false
    }
}

/// The clock as the frame's hooks read it (`now_ms` before the first hook).
pub fn frame_ms() -> i64 {
    match FRAME_MS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => now_ms(),
        v => v,
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Read the current media session. Blocking; call from a worker thread.
pub fn poll_media() -> Result<NowPlaying, MediaError> {
    #[cfg(windows)]
    let r = win::poll_media();
    #[cfg(not(windows))]
    let r = unix::poll_media();
    // Only the preferred app's song (the session code already looks for it; this catches the rest).
    let pref = music_app();
    let r = match r {
        Ok(np) if !crate::logic::apps::app_matches(pref, &np.app) => Err(MediaError::Nothing),
        r => r,
    };
    // Kopuz's own API when the media session shows nothing (macOS, Linux without playerctl), spec 08.
    match r {
        Ok(np) => Ok(np),
        Err(e) if pref == 0 || pref == 2 => crate::kopuz::now_playing().ok_or(e),
        Err(e) => Err(e),
    }
}

/// A friendly name for a media-session app id (`logic::apps`).
pub fn app_name(app: &str) -> String {
    crate::logic::apps::app_label(app).0
}

/// An HTTP request (no cookies, no disk cache).
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// (content type, body).
    pub body: Option<(String, String)>,
}

/// A finished request: status, body and the `Retry-After` header in seconds, if any.
pub struct Response {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<u64>,
}

/// Send `req`, giving up after `timeout`. Blocking; call from a worker thread.
pub fn request(req: Request, timeout: Duration) -> Result<Response, String> {
    // Test switch (only with SUNNYLYRICS_PERF): while the file SUNNYLYRICS_TEST_OFFLINE names exists, every request
    // fails as if the network were down, so a scripted run can check the offline and back-online states.
    if crate::perf_on()
        && let Some(p) = std::env::var_os("SUNNYLYRICS_TEST_OFFLINE")
        && std::path::Path::new(&p).exists()
    {
        return Err("offline (test switch)".into());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    // The request runs on its own thread so a stuck connection can't hold the caller past the timeout.
    let _ = std::thread::Builder::new().name("sunnylyrics-http".into()).spawn(move || {
        #[cfg(windows)]
        let r = win::request(&req);
        #[cfg(not(windows))]
        let r = unix::request(&req);
        let _ = tx.send(r);
    });
    rx.recv_timeout(timeout).map_err(|_| "timed out".to_string())?
}

/// GET `url` with our User-Agent.
pub fn http_get(url: &str, user_agent: &str, timeout: Duration) -> Result<Response, String> {
    request(Request { method: "GET", url: url.to_string(), headers: vec![("User-Agent".into(), user_agent.to_string())], body: None }, timeout)
}

/// Open `url` in the player's web browser.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Open `dir` in the OS file manager.
pub fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

/// A player control (spec 09 "Player controls").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Previous,
    PlayPause,
    Next,
    /// Move by this many ms (negative = back).
    SeekBy(i64),
}

/// Player commands waiting for the control thread; the oldest goes when they come faster than the player takes them.
const CONTROL_QUEUE: usize = 4;

type ControlJob = Box<dyn FnOnce() + Send>;

/// Run a player command on the one control thread (never the game thread).
pub fn on_control_thread(job: impl FnOnce() + Send + 'static) {
    static WORKER: LazyLock<Worker<ControlJob>> = LazyLock::new(|| Worker::new("sunnylyrics-control", CONTROL_QUEUE, |job: ControlJob| job()));
    WORKER.push(Box::new(job));
}

/// Send `c` to the current media session.
pub fn control(c: Control) {
    on_control_thread(move || {
        #[cfg(windows)]
        win::control(c);
        #[cfg(not(windows))]
        unix::control(c);
    });
}

/// How long a media helper process (playerctl, osascript) may take.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const CONTROL_LIMIT: Duration = Duration::from_secs(3);

/// Wait for `child` and its output, killing it after `limit`: a hung helper must not hold a worker thread.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn output_within(mut child: std::process::Child, limit: Duration) -> std::io::Result<std::process::Output> {
    use std::io::{Error, ErrorKind, Read};
    let deadline = std::time::Instant::now() + limit;
    // Read while waiting, or a long answer would fill the pipe and stall the child.
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(mut out) = child.stdout.take() {
        std::thread::Builder::new().name("sunnylyrics-pipe".into()).spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            let _ = tx.send(buf);
        })?;
    } else {
        drop(tx);
    }
    // The answer ends when the child exits, so a quick one is not kept waiting (no pipe: returns at once).
    let read = rx.recv_timeout(limit);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::new(ErrorKind::TimedOut, "timed out"));
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let stdout = read.unwrap_or_default();
    Ok(std::process::Output { status, stdout, stderr: Vec::new() })
}

/// Run a command and read what it prints, killing it after `limit` (an `ErrorKind::TimedOut` error). A command that
/// can't be started gives another kind of error.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn read_within(cmd: &mut std::process::Command, limit: Duration) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    output_within(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?, limit)
}

/// Run a command for its effect, with nothing read or written, killing it after `limit`.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn run_within(cmd: &mut std::process::Command, limit: Duration) {
    use std::process::Stdio;
    if let Ok(child) = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        let _ = output_within(child, limit);
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;
    use std::sync::mpsc;

    /// The real control thread: 10 000 commands at once run on one thread, and only a few wait.
    #[test]
    fn t_sec_one_control_thread() {
        let (done, got) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let (held, holding) = mpsc::channel::<()>();
        on_control_thread(move || {
            let _ = held.send(());
            let _ = gate.recv();
        });
        holding.recv_timeout(Duration::from_secs(10)).unwrap();
        for i in 0..10_000 {
            let done = done.clone();
            on_control_thread(move || {
                let _ = done.send((i, std::thread::current().id()));
            });
        }
        drop(done);
        go.send(()).unwrap();
        let ran: Vec<_> = (0..CONTROL_QUEUE).map(|_| got.recv_timeout(Duration::from_secs(10)).unwrap()).collect();
        assert_eq!(ran.iter().map(|r| r.0).collect::<Vec<_>>(), (10_000 - CONTROL_QUEUE..10_000).collect::<Vec<_>>());
        assert!(ran.iter().all(|r| r.1 == ran[0].1));
        assert!(got.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn t_sec_helper_output_is_read() {
        // More than a pipe holds, so it has to be read while the child runs.
        let mut cmd = if cfg!(windows) { std::process::Command::new("cmd") } else { std::process::Command::new("sh") };
        cmd.args(if cfg!(windows) { ["/c", "for /L %i in (1,1,20000) do @echo 0123456789"] } else { ["-c", "i=0; while [ $i -lt 20000 ]; do echo 0123456789; i=$((i+1)); done"] });
        let out = read_within(&mut cmd, Duration::from_secs(60)).unwrap();
        assert!(out.status.success());
        assert!(out.stdout.len() >= 200_000, "{}", out.stdout.len());
    }

    #[test]
    fn t_sec_hung_helper_is_killed() {
        let mut cmd = if cfg!(windows) { std::process::Command::new("ping") } else { std::process::Command::new("sleep") };
        cmd.args(if cfg!(windows) { &["-n", "30", "127.0.0.1"][..] } else { &["30"][..] });
        let from = std::time::Instant::now();
        let child = cmd.stdout(std::process::Stdio::piped()).spawn().unwrap();
        let r = output_within(child, Duration::from_millis(300));
        assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        assert!(from.elapsed() < Duration::from_secs(10));
    }
}

#[cfg(test)]
mod frame_clock_tests {
    use super::*;

    /// The GUI hook after a world hook shares its reading; a GUI hook with no world hook reads afresh.
    #[test]
    fn gui_shares_the_world_reading() {
        begin_frame(true);
        let a = frame_ms();
        std::thread::sleep(std::time::Duration::from_millis(3));
        begin_frame(false);
        assert_eq!(frame_ms(), a);
        std::thread::sleep(std::time::Duration::from_millis(3));
        begin_frame(false);
        assert!(frame_ms() > a);
    }
}
