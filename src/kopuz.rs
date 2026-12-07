//! Talking to Kopuz (spec 08) over its local API: the named pipe `\\.\pipe\kopuz-<user SID>` on Windows (found by
//! listing the pipes), the Unix socket elsewhere. One unary gRPC call per connection; every call runs on a worker
//! thread with a short timeout, never on the game thread.

use crate::logic::kopuz::{self as k, State, Step};
use crate::logic::worker::Worker;
use std::io::{Read, Write};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1500);

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

#[cfg(windows)]
fn connect() -> Option<Box<dyn Stream>> {
    let dir = std::fs::read_dir(r"\\.\pipe\").ok()?;
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("kopuz-") {
            let path = format!(r"\\.\pipe\{name}");
            if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(&path) {
                return Some(Box::new(f));
            }
        }
    }
    None
}

#[cfg(unix)]
fn connect() -> Option<Box<dyn Stream>> {
    let path = if cfg!(target_os = "macos") {
        std::path::PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches/kopuz/kopuzd.sock")
    } else {
        std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("kopuz/kopuzd.sock")
    };
    let s = std::os::unix::net::UnixStream::connect(path).ok()?;
    let _ = s.set_read_timeout(Some(TIMEOUT));
    Some(Box::new(s))
}

#[cfg(not(any(windows, unix)))]
fn connect() -> Option<Box<dyn Stream>> {
    None
}

/// One unary call; the reply's protobuf bytes.
fn call_blocking(method: &str, message: &[u8]) -> Option<Vec<u8>> {
    let mut s = connect()?;
    s.write_all(&k::request(&format!("/kopuz.v1.Kopuz/{method}"), message)).ok()?;
    let mut data = Vec::new();
    for _ in 0..4096 {
        let mut head = [0u8; 9];
        s.read_exact(&mut head).ok()?;
        let n = (head[0] as usize) << 16 | (head[1] as usize) << 8 | head[2] as usize;
        if n > 1 << 24 {
            return None;
        }
        let stream = u32::from_be_bytes([head[5], head[6], head[7], head[8]]) & 0x7FFF_FFFF;
        let mut payload = vec![0u8; n];
        s.read_exact(&mut payload).ok()?;
        match k::on_frame(head[3], head[4], stream, &payload, &mut data) {
            Step::More(reply) => {
                if !reply.is_empty() {
                    s.write_all(&reply).ok()?;
                }
            }
            Step::Done => return k::grpc_message(&data).map(<[u8]>::to_vec),
            Step::Failed => return None,
        }
    }
    None
}

/// The call on its own thread, given up after the timeout (a pipe read can't time out by itself).
fn call(method: &'static str, message: Vec<u8>) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("sunnylyrics-kopuz".into())
        .spawn(move || {
            let _ = tx.send(call_blocking(method, &message));
        })
        .ok()?;
    rx.recv_timeout(TIMEOUT).ok().flatten()
}

/// Kopuz's player state, if Kopuz is running.
pub fn state() -> Option<State> {
    call("GetPlayerState", Vec::new()).map(|b| k::parse_state(&b))
}

/// The lyrics of Kopuz's current track if it is the song titled `title`, as LRC text (synced or plain).
pub fn lyrics_for(title: &str) -> Option<(String, bool)> {
    let st = state()?;
    if st.key.is_empty() || crate::logic::names::key(&st.title) != crate::logic::names::key(title) {
        return None;
    }
    let body = call("GetLyrics", k::track_ref(&st.key))?;
    k::lyrics_to_lrc(&body)
}

/// Kopuz as a now-playing source (for systems where the media session can't see it, e.g. macOS).
pub fn now_playing() -> Option<crate::platform::NowPlaying> {
    let st = state()?;
    if st.title.trim().is_empty() || !(st.phase == 2 || st.phase == 3) {
        return None;
    }
    Some(crate::platform::NowPlaying {
        title: st.title.clone(),
        artist: st.artist.clone(),
        album: st.album.clone(),
        duration_ms: st.duration_ms as i64,
        position_ms: st.position_now() as i64,
        sampled_at: crate::platform::now_ms(),
        playing: st.playing,
        rate: if st.speed > 0.0 { st.speed as f64 } else { 1.0 },
        app: "Kopuz".into(),
        palette: None,
        art: None,
    })
}

// ---- Playback control and the listening-party player (spec 08 "Kopuz as the party player") --------------------

/// Search Kopuz and play the best hit. `want` = (title, length) of a party song; `None` = the host's own search.
/// Returns the hit played. Blocking: worker thread only.
fn search_and_play(query: &str, want: Option<(&str, i64)>) -> Option<k::Hit> {
    let body = call("Search", k::search_request(query))?;
    let hits = k::parse_search(&body);
    let hit = match want {
        Some((title, dur)) => k::pick_hit(&hits, title, dur, false),
        None => hits.first().cloned(),
    }?;
    call("SetQueue", k::play_key_request(&hit.key))?;
    Some(hit)
}

fn spawn(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("sunnylyrics-kopuz-ctl".into()).spawn(f);
}

/// A short line for the panel and the overlay: (lang key, English, when).
static MESSAGE: std::sync::Mutex<Option<(&'static str, &'static str, i64)>> = std::sync::Mutex::new(None);

fn say(key: &'static str, en: &'static str) {
    *MESSAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, en, crate::platform::now_ms()));
}

/// The latest Kopuz message, for 8 s.
pub fn message() -> Option<(&'static str, &'static str)> {
    let m = *MESSAGE.lock().unwrap_or_else(|e| e.into_inner());
    m.filter(|m| crate::platform::now_ms() - m.2 < 8000).map(|m| (m.0, m.1))
}

/// Typed song searches, a co-host's among them, on their own thread with room for one waiting (the latest wins):
/// they never share a queue with the player's own keys.
static SEARCHES: std::sync::LazyLock<Worker<String>> = std::sync::LazyLock::new(|| {
    Worker::new("sunnylyrics-kopuz-search", 1, |query: String| match search_and_play(&query, None) {
        Some(_) => say("sunnylyrics.kopuz.playing", "Playing in Kopuz"),
        None if state().is_none() => say("sunnylyrics.kopuz.not_running", "Kopuz isn't running"),
        None => say("sunnylyrics.kopuz.no_match", "Kopuz found nothing for that"),
    })
});

/// The host typed a song: search Kopuz and play the first hit (the party follows the host's player).
pub fn play_search(query: String) {
    SEARCHES.push(query);
}

/// Seek Kopuz by `delta_ms` from where it is.
pub fn seek_by(delta_ms: i64) {
    spawn(move || {
        if let Some(st) = state() {
            let to = (st.position_now() as i64 + delta_ms).max(0) as u64;
            let _ = call("Seek", k::seek_request(to));
        }
    });
}

/// Play / pause / toggle / next / previous in Kopuz (`method` is the RPC name).
pub fn command(method: &'static str) {
    spawn(move || {
        let _ = call(method, Vec::new());
    });
}

struct Follow {
    /// The party song we started (its key) and when.
    started: Option<(String, i64)>,
    /// Holds a new party song back until it stays.
    gate: crate::logic::spotify::StartGate,
    busy: bool,
    last_seek: i64,
    last_toggle: i64,
    /// Kopuz's own state, read on a worker thread at most every 700 ms.
    own: Option<(k::State, i64)>,
    polling: bool,
}

static FOLLOW: std::sync::Mutex<Follow> = std::sync::Mutex::new(Follow { started: None, gate: crate::logic::spotify::StartGate::new(), busy: false, last_seek: 0, last_toggle: 0, own: None, polling: false });

fn with<R>(f: impl FnOnce(&mut Follow) -> R) -> R {
    f(&mut FOLLOW.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Kopuz as the party player (setting *Party player*: Kopuz). Called every client tick; every call into Kopuz runs on
/// a worker thread. Starts the party song in Kopuz at the host's position, follows pause and play, and seeks back
/// when it drifts more than the Spotify rule allows (`logic::spotify::needs_seek`).
pub fn follow_party(party: Option<crate::spotify::PartyNow>) {
    use crate::logic::spotify as rules;
    let now = crate::platform::now_ms();
    let Some(p) = party else {
        with(|f| {
            f.started = None;
            f.gate.forget();
        });
        return;
    };
    // Refresh Kopuz's own state in the background.
    let poll = with(|f| {
        let due = !f.polling && f.own.as_ref().is_none_or(|o| now - o.1 > 700);
        if due {
            f.polling = true;
        }
        due
    });
    if poll {
        spawn(|| {
            let st = state();
            with(|f| {
                f.polling = false;
                f.own = st.map(|s| (s, crate::platform::now_ms()));
            });
        });
    }
    let (busy, ours, start) = with(|f| {
        let ours = f.started.as_ref().is_some_and(|(key, _)| *key == p.key);
        let start = f.gate.tick(&p.key, now, !f.busy && !ours && p.playing);
        (f.busy, ours, start)
    });
    if busy {
        return;
    }
    if !ours {
        // Once the host plays it and has stayed on it.
        if !start {
            return;
        }
        with(|f| {
            f.started = Some((p.key.clone(), now));
            f.busy = true;
        });
        let (title, artist, dur, start_at) = (p.title.clone(), p.artist.clone(), p.duration_ms, now.saturating_sub(p.position_ms));
        spawn(move || {
            let query = format!("{} {}", crate::logic::names::clean_title(&title), crate::logic::names::clean_artist(&artist));
            match search_and_play(query.trim(), Some((&title, dur))) {
                Some(_) => {
                    let pos = crate::platform::now_ms().saturating_sub(start_at).saturating_add(rules::CALL_LEAD_MS);
                    let _ = call("Seek", k::seek_request(pos.max(0) as u64));
                    say("sunnylyrics.kopuz.party_playing", "Kopuz plays the party song");
                }
                None if state().is_none() => say("sunnylyrics.kopuz.not_running", "Kopuz isn't running"),
                None => say("sunnylyrics.kopuz.not_found", "Couldn't find this song in Kopuz"),
            }
            with(|f| {
                f.busy = false;
                f.last_seek = crate::platform::now_ms();
            });
        });
        return;
    }
    // Follow pause / play and drift, from Kopuz's own state (it must still be on the party song).
    let Some((st, read_at)) = with(|f| f.own.clone()) else { return };
    if crate::logic::names::key(&crate::logic::names::clean_title(&st.title)) != crate::logic::names::key(&crate::logic::names::clean_title(&p.title)) {
        return;
    }
    let own_pos = st.position_now() as i64 + if st.playing { now - read_at } else { 0 };
    let (last_toggle, last_seek) = with(|f| (f.last_toggle, f.last_seek));
    if st.playing != p.playing && now - last_toggle > 2000 {
        with(|f| f.last_toggle = now);
        command(if p.playing { "Play" } else { "Pause" });
    } else if p.playing && st.playing && rules::needs_seek(own_pos, p.position_ms, now, last_seek) {
        with(|f| f.last_seek = now);
        let start_at = now.saturating_sub(p.position_ms);
        spawn(move || {
            let pos = crate::platform::now_ms().saturating_sub(start_at).saturating_add(rules::CALL_LEAD_MS);
            let _ = call("Seek", k::seek_request(pos.max(0) as u64));
        });
    }
}
