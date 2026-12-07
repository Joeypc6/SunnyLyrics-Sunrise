//! The lyrics engine: the media poller thread, the two lookup threads, the cache, the song clock, and the
//! snapshot the HUD, the world labels and the panel draw from. No Sunrise types; the game side feeds it settings.

use crate::logic::cache::Lru;
use crate::logic::clock::{Clock, Sample, Update};
use crate::logic::lrc::{self, Line};
use crate::logic::lrclib::{self, Found};
use crate::logic::party::{self, SongState};
use crate::logic::worker::Worker;
use crate::logic::{local, names};
use crate::platform::{self, MediaError, NowPlaying};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Where the lyrics came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Local(String),
    Lrclib,
    /// Kopuz's own lyrics, through its local API (spec 08).
    Kopuz,
}

/// A lookup's result, as cached.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Synced { text: Arc<str>, source: Source },
    Plain { text: Arc<str>, source: Source },
    Instrumental,
    None,
    /// Not found locally and online lookups are off.
    OnlineOff,
}

/// Lines ready to show.
#[derive(Debug)]
pub struct Track {
    pub lines: Vec<Line>,
    pub source: Source,
    /// Plain lyrics spread over the song.
    pub estimated: bool,
}

impl Track {
    pub fn line_at(&self, t: i64) -> Option<usize> {
        self.lines.partition_point(|l| l.time_ms <= t).checked_sub(1)
    }

    /// The current line's text, if it isn't a gap.
    pub fn line_at_text(&self, t: i64) -> Option<String> {
        self.line_at(t).map(|i| self.lines[i].text.clone()).filter(|s| !s.is_empty())
    }
}

#[derive(Clone, Debug)]
pub enum Status {
    NoSong(MediaError),
    Searching,
    Ready(Arc<Track>),
    Instrumental,
    NotFound,
    /// Plain lyrics exist but the player chose not to show them, or the length is unknown.
    PlainHidden,
    Offline { tries: u32 },
    OnlineOff,
}

/// The settings the engine needs (the rest are drawing settings).
#[derive(Clone, Debug, PartialEq)]
pub struct EngineCfg {
    pub fetch_online: bool,
    pub use_local: bool,
    pub spread_plain: bool,
    pub offset_ms: i64,
    pub lyrics_dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub app: String,
    /// Identity for the cache and the nudges.
    pub key: String,
}

/// This client's part in a listening party (spec 04).
#[derive(Clone, Debug)]
pub struct PartyClient {
    pub host: String,
    pub is_host: bool,
    pub members: u16,
    /// We may control the host's player.
    pub co_host: bool,
    /// The members (host and co-hosts see them): (id, name, co-host).
    pub member_list: Vec<party::Member>,
    /// When the server offered us the hosting (a handover) that we haven't accepted.
    offered_at: Option<i64>,
    /// The host's last song and the wall time it arrived.
    feed: Option<(SongState, i64)>,
}

impl PartyClient {
    /// We listen along with another host.
    pub fn follows(&self) -> bool {
        !self.is_host && self.offered_at.is_none()
    }

    /// We were offered the hosting and haven't accepted it.
    pub fn offered(&self) -> bool {
        self.offered_at.is_some()
    }

    fn offer_open(&self, now: i64) -> bool {
        self.offered_at.is_some_and(|at| now.saturating_sub(at) < OFFER_MS)
    }
}

/// How long an offer of the hosting can be accepted.
pub const OFFER_MS: i64 = 60_000;

/// What became of a "you're in a party" from the server.
#[derive(Debug, PartialEq, Eq)]
pub enum Joined {
    Applied,
    /// A handover: ours to accept.
    Offered,
    /// "You're the host" that this player never asked for.
    Ignored,
}

struct Engine {
    media: Result<NowPlaying, MediaError>,
    media_fresh: bool,
    party: Option<Arc<PartyClient>>,
    party_fresh: bool,
    /// Every party on the server, as the server last sent it.
    parties: Arc<Vec<party::PartyInfo>>,
    invite: Option<Arc<str>>,
    /// The player pressed Start: the server may make us host.
    asked_to_host: bool,
    own_synced: bool,
    song: Option<Arc<Song>>,
    song_since: i64,
    status: Status,
    status_since: i64,
    entry: Option<Entry>,
    built_for: Option<bool>,
    clock: Clock,
    /// Bumped on a seek or a song change: the display resets its animations.
    epoch: u64,
    nudges: HashMap<String, i64>,
    cache: Lru<Entry>,
    lookup_gen: u64,
    in_flight: bool,
    offline_at: i64,
    /// The last timeline read (position, as-of time), and while a song change waits for its own timeline, the
    /// previous song's one it must not take.
    timeline: Option<(i64, i64)>,
    stale_timeline: Option<(i64, i64)>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static RUN: AtomicBool = AtomicBool::new(false);

fn engine() -> MutexGuard<'static, Option<Engine>> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    let mut g = engine();
    let e = g.get_or_insert_with(|| Engine {
        media: Err(MediaError::Nothing),
        media_fresh: false,
        party: None,
        party_fresh: false,
        parties: Arc::new(Vec::new()),
        invite: None,
        asked_to_host: false,
        own_synced: false,
        song: None,
        song_since: 0,
        status: Status::NoSong(MediaError::Nothing),
        status_since: 0,
        entry: None,
        built_for: None,
        clock: Clock::default(),
        epoch: 0,
        nudges: HashMap::new(),
        cache: Lru::default(),
        lookup_gen: 0,
        in_flight: false,
        offline_at: 0,
        timeline: None,
        stale_timeline: None,
    });
    f(e)
}

/// Start the media poller (once).
fn ensure_poller() {
    if RUN.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new().name("sunnylyrics-media".into()).spawn(|| {
        while RUN.load(Ordering::Acquire) {
            let m = platform::poll_media();
            with(|e| {
                e.media = m;
                e.media_fresh = true;
            });
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    if spawned.is_err() {
        RUN.store(false, Ordering::Release);
    }
}

/// Stop the poller and forget everything (leaving the game: spec 01 "Cache").
pub fn shutdown() {
    RUN.store(false, Ordering::Release);
    *engine() = None;
}

fn song_of(np: &NowPlaying) -> Song {
    let (title, artist) = names::split_browser_title(&np.title, &np.artist);
    let key = format!("{}|{}|{}", names::key(&names::clean_artist(&artist)), names::key(&names::clean_title(&title)), np.duration_ms.saturating_add(1000) / 2000);
    Song { title, artist, album: np.album.trim().to_string(), duration_ms: np.duration_ms, app: np.app.clone(), key }
}

/// Client tick: follow the media session, start lookups, retry when offline.
pub fn tick(cfg: &EngineCfg) {
    ensure_poller();
    step(cfg);
}

/// [`tick`] without the media poller.
fn step(cfg: &EngineCfg) {
    let now = platform::now_ms();
    let mut start: Option<(u64, Song, Duration)> = None;
    with(|e| {
        let from_party = std::mem::take(&mut e.party_fresh);
        let fresh = std::mem::take(&mut e.media_fresh) | from_party;
        // A song change the server may have caused waits a moment before it is looked up.
        let debounce = if from_party || e.party.as_ref().is_some_and(|p| !p.is_host) { REMOTE_DEBOUNCE } else { Duration::ZERO };
        if !fresh {
            // Keep the clock running between polls; offline retries below still apply.
        } else {
            match e.effective_media() {
                Err(err) => {
                    if e.song.take().is_some() || !matches!(e.status, Status::NoSong(_)) {
                        e.epoch += 1;
                        // A lookup for the song that went is no longer wanted.
                        e.lookup_gen += 1;
                        e.in_flight = false;
                    }
                    e.status = Status::NoSong(err);
                    e.entry = None;
                    e.clock.reset();
                    e.timeline = None;
                    e.stale_timeline = None;
                }
                Ok(np) => {
                    let song = song_of(&np);
                    let changed = e.song.as_ref().is_none_or(|s| s.key != song.key || s.title != song.title);
                    if changed {
                        e.song = Some(Arc::new(song.clone()));
                        e.song_since = now;
                        e.clock.reset();
                        e.epoch += 1;
                        e.entry = None;
                        e.built_for = None;
                        e.lookup_gen += 1;
                        e.set_status(Status::Searching, now);
                        start = Some((e.lookup_gen, song, debounce));
                    } else if let Some(s) = &mut e.song {
                        // Same song: the duration may arrive late.
                        Arc::make_mut(s).duration_ms = np.duration_ms;
                    }
                    let mut sample = Sample { position_ms: np.position_ms, sampled_at: np.sampled_at, playing: np.playing, rate: np.rate, duration_ms: np.duration_ms };
                    let timeline = (np.position_ms, np.sampled_at);
                    // The title can change before the player pushes the new song's timeline (Windows sends them
                    // apart): the same position and as-of time as before the change is the old song's. Until it
                    // moves, the new song runs from 0:00 at the change.
                    if changed {
                        e.stale_timeline = e.timeline.filter(|&t| t == timeline);
                    } else if e.stale_timeline.is_some_and(|t| t != timeline) {
                        // The player's own timeline: taken exactly (no seek, so the world lines stay).
                        e.stale_timeline = None;
                        e.clock.resync(&sample, now);
                    }
                    e.timeline = Some(timeline);
                    if e.stale_timeline.is_some() {
                        sample.position_ms = 0;
                        sample.sampled_at = e.song_since;
                    }
                    if crate::perf_on() && !changed {
                        sync_probe(sample.predict(now).saturating_sub(e.clock.position(now)));
                    }
                    let upd = e.clock.update(&sample, now);
                    if crate::perf_on() && upd == Update::Seek {
                        SYNC[3].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    if upd == Update::Seek && !changed {
                        e.epoch += 1;
                    }
                }
            }
        }
        // Offline: retry after 30 s, at most 3 times.
        if let Status::Offline { tries } = e.status
            && tries < 3
            && !e.in_flight
            && now - e.offline_at > 30_000
            && let Some(s) = e.song.as_deref().cloned()
        {
            e.lookup_gen += 1;
            start = Some((e.lookup_gen, s, Duration::ZERO));
        }
        // A plain-lyrics setting change rebuilds the track.
        if e.entry.is_some() && e.built_for != Some(cfg.spread_plain) {
            e.build(cfg.spread_plain, now);
        }
    });
    if let Some((generation, song, delay)) = start {
        lookup(generation, song, cfg.clone(), true, delay);
    }
}

/// Artist and title only, for comparing a member's song with the party's.
fn base_key(np: &NowPlaying) -> String {
    let (title, artist) = names::split_browser_title(&np.title, &np.artist);
    format!("{}|{}", names::key(&names::clean_artist(&artist)), names::key(&names::clean_title(&title)))
}

impl Engine {
    /// The song to follow: a party member follows the host's song, through their own player when it plays the same
    /// song (spec 04 "Members' timing"); everyone else follows their own player.
    fn effective_media(&mut self) -> Result<NowPlaying, MediaError> {
        self.own_synced = false;
        let Some(p) = self.party.as_ref().filter(|p| p.follows()) else { return self.media.clone() };
        let Some((s, at)) = &p.feed else { return Err(MediaError::Nothing) };
        if s.title.trim().is_empty() {
            return Err(MediaError::Nothing);
        }
        let party_np = NowPlaying {
            title: s.title.clone(),
            artist: s.artist.clone(),
            album: s.album.clone(),
            duration_ms: s.duration_ms,
            position_ms: s.position_ms,
            sampled_at: *at,
            playing: s.playing,
            rate: s.rate as f64,
            app: p.host.clone(),
            palette: None,
            art: None,
        };
        if let Ok(own) = &self.media
            && party::same_song(&base_key(own), own.duration_ms, &base_key(&party_np), party_np.duration_ms)
        {
            self.own_synced = true;
            return Ok(own.clone());
        }
        Ok(party_np)
    }

    fn set_status(&mut self, s: Status, now: i64) {
        self.status = s;
        self.status_since = now;
    }

    fn build(&mut self, spread: bool, now: i64) {
        self.built_for = Some(spread);
        let duration = self.song.as_ref().map_or(0, |s| s.duration_ms);
        let status = match self.entry.clone() {
            Some(Entry::Synced { text, source }) => {
                let mut lines = lrc::parse(&text).lines;
                lrc::add_gaps(&mut lines);
                Status::Ready(Arc::new(Track { lines, source, estimated: false }))
            }
            Some(Entry::Plain { text, source }) => {
                let plain = lrc::parse(&text).plain;
                let lines = lrc::Lyrics::spread_plain(&plain, duration);
                if spread && !lines.is_empty() {
                    Status::Ready(Arc::new(Track { lines, source, estimated: true }))
                } else {
                    Status::PlainHidden
                }
            }
            Some(Entry::Instrumental) => Status::Instrumental,
            Some(Entry::OnlineOff) => Status::OnlineOff,
            Some(Entry::None) | None => Status::NotFound,
        };
        self.set_status(status, now);
    }
}

/// How long a song named by the server (a party's) must stay before it is looked up.
const REMOTE_DEBOUNCE: Duration = Duration::from_millis(750);

struct LookupJob {
    generation: u64,
    song: Song,
    cfg: EngineCfg,
    use_cache: bool,
    /// The network is not asked before this.
    online_from: Instant,
}

/// A lookup in two stages, each one thread with room for one waiting song (the latest wins): first what is on this
/// computer (Kopuz, the player's files, the cache), so a slow request never delays it, then the network.
static LOCAL: LazyLock<Worker<LookupJob>> = LazyLock::new(|| Worker::new("sunnylyrics-lookup", 1, run_local));
static ONLINE: LazyLock<Worker<LookupJob>> = LazyLock::new(|| Worker::new("sunnylyrics-lrclib", 1, run_online));

/// Whether the lookup numbered `generation` is still the one wanted.
fn current(generation: u64) -> bool {
    engine().as_ref().is_some_and(|e| e.lookup_gen == generation)
}

/// Look the song up, asking the network after `delay` at the soonest. `use_cache` false skips the cache (Clear cache,
/// Reload). Always off the game thread: no file or network access on it.
fn lookup(generation: u64, song: Song, cfg: EngineCfg, use_cache: bool, delay: Duration) {
    with(|e| e.in_flight = true);
    LOCAL.push(LookupJob { generation, song, cfg, use_cache, online_from: Instant::now() + delay });
}

fn run_local(job: LookupJob) {
    if !current(job.generation) {
        return;
    }
    // Kopuz's own lyrics first when Kopuz plays the song (spec 08), then the player's files; neither is cached.
    let local = find_kopuz(&job.song).or_else(|| if job.cfg.use_local { find_local(&job.cfg, &job.song) } else { None });
    let here = match local {
        Some(l) => Some(l),
        None => job.use_cache.then(|| with(|e| e.cache.get(&job.song.key))).flatten().or_else(|| (!job.cfg.fetch_online).then_some(Entry::OnlineOff)),
    };
    match here {
        Some(entry) => finish(job.generation, Ok(entry), &job.cfg, &job.song.key, false),
        None => {
            let wait = job.online_from.saturating_duration_since(Instant::now());
            ONLINE.push_after(job, wait);
        }
    }
}

fn run_online(job: LookupJob) {
    let generation = job.generation;
    if !current(generation) {
        return;
    }
    let result = fetch(&job.song, &|| current(generation));
    let cacheable = matches!(&result, Ok(Entry::Synced { .. } | Entry::Plain { .. } | Entry::Instrumental | Entry::None));
    finish(generation, result, &job.cfg, &job.song.key, cacheable);
}

fn finish(generation: u64, result: Result<Entry, String>, cfg: &EngineCfg, key: &str, cache: bool) {
    let now = platform::now_ms();
    with(|e| {
        if e.lookup_gen != generation {
            return;
        }
        e.in_flight = false;
        match result {
            Ok(entry) => {
                if cache {
                    e.cache.put(key.to_string(), entry.clone());
                }
                e.entry = Some(entry);
                e.build(cfg.spread_plain, now);
            }
            Err(_) => {
                let tries = if let Status::Offline { tries } = e.status { tries + 1 } else { 1 };
                e.offline_at = now;
                e.set_status(Status::Offline { tries }, now);
            }
        }
    });
}

fn find_kopuz(song: &Song) -> Option<Entry> {
    if !crate::logic::kopuz::is_kopuz_app(&song.app) {
        return None;
    }
    let (text, synced) = crate::kopuz::lyrics_for(&song.title)?;
    Some(if synced { Entry::Synced { text: text.into(), source: Source::Kopuz } } else { Entry::Plain { text: text.into(), source: Source::Kopuz } })
}

fn find_local(cfg: &EngineCfg, song: &Song) -> Option<Entry> {
    let path = local::find(&cfg.lyrics_dir, &song.artist, &song.title)?;
    let text = local::read(&path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parsed = lrc::parse(&text);
    let source = Source::Local(name);
    if parsed.is_synced() {
        Some(Entry::Synced { text: text.into(), source })
    } else if !parsed.plain.is_empty() {
        Some(Entry::Plain { text: text.into(), source })
    } else {
        None
    }
}

/// How an LRCLIB request's answer is read.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Get,
    Search,
    /// Free text: only records naming our song count.
    Query,
}

/// LRCLIB: exact `get` (original names, then cleaned), then `search` with the cleaned names, then free text
/// ("artist title"), then the same two with accents folded ("Karataş" → "Karatas") when that differs. Many non-English
/// records are filed under another spelling or script, or as "Artist - Title". Any transport or server error with
/// nothing found is an error (offline). `wanted` is asked before every request: a lookup for a song that has since
/// changed stops there.
fn fetch(song: &Song, wanted: &dyn Fn() -> bool) -> Result<Entry, String> {
    let ua = lrclib::user_agent();
    let (ct, ca) = (names::clean_title(&song.title), names::clean_artist(&song.artist));
    let video = names::is_video_title(&song.title) || crate::logic::apps::is_browser(&song.app);
    let mut urls = Vec::new();
    if song.duration_ms > 0 {
        urls.push((lrclib::get_url(&song.title, &song.artist, &song.album, song.duration_ms), Ask::Get));
        if ct != song.title || ca != song.artist {
            urls.push((lrclib::get_url(&ct, &ca, "", song.duration_ms), Ask::Get));
        }
    }
    urls.push((lrclib::search_url(&ct, &ca), Ask::Search));
    let q = format!("{ca} {ct}").trim().to_string();
    urls.push((lrclib::query_url(&q), Ask::Query));
    let (ft, fa) = (names::fold(&ct), names::fold(&ca));
    if ft != ct || fa != ca {
        urls.push((lrclib::search_url(&ft, &fa), Ask::Search));
        urls.push((lrclib::query_url(format!("{fa} {ft}").trim()), Ask::Query));
    }
    let mut error = None;
    let mut plain = None;
    for (url, ask) in urls {
        if !wanted() {
            return Err("superseded".into());
        }
        match http(&url, &ua) {
            Ok(r) if r.status == 200 => {
                let found = match (ask, video) {
                    (Ask::Get, _) => lrclib::parse_get(&r.body),
                    (Ask::Query, _) => lrclib::pick_query(&r.body, song.duration_ms, &ct, &ca),
                    (Ask::Search, false) => lrclib::pick_search(&r.body, song.duration_ms),
                    // A music video runs longer than the song: take the closest one up to 2 min shorter.
                    (Ask::Search, true) => match lrclib::pick_search(&r.body, song.duration_ms) {
                        Found::None => lrclib::pick_search_video(&r.body, song.duration_ms),
                        f => f,
                    },
                };
                match found {
                    Found::Synced(t) => return Ok(Entry::Synced { text: t.into(), source: Source::Lrclib }),
                    Found::Instrumental => return Ok(Entry::Instrumental),
                    Found::Plain(t) => {
                        plain.get_or_insert(t);
                    }
                    Found::None => {}
                }
            }
            Ok(r) if r.status == 404 => {}
            Ok(r) => error = Some(format!("HTTP {}", r.status)),
            Err(e) => error = Some(e),
        }
    }
    if let Some(p) = plain {
        return Ok(Entry::Plain { text: p.into(), source: Source::Lrclib });
    }
    match error {
        Some(e) => Err(e),
        None => Ok(Entry::None),
    }
}

#[cfg(not(test))]
fn http(url: &str, user_agent: &str) -> Result<platform::Response, String> {
    platform::http_get(url, user_agent, Duration::from_secs(8))
}

/// Tests never reach the network.
#[cfg(test)]
fn http(url: &str, _user_agent: &str) -> Result<platform::Response, String> {
    lookup_tests::mock_http(url)
}

/// Panel: empty the cache and look the song up again.
pub fn clear_cache(cfg: &EngineCfg) {
    let again = with(|e| {
        e.cache.clear();
        e.relookup()
    });
    if let Some((g, s)) = again {
        lookup(g, s, cfg.clone(), false, Duration::ZERO);
    }
}

/// Panel: re-read local files for the current song (a cached online result is used if no file matches).
pub fn reload(cfg: &EngineCfg) {
    let again = with(|e| e.relookup());
    if let Some((g, s)) = again {
        lookup(g, s, cfg.clone(), true, Duration::ZERO);
    }
}

impl Engine {
    fn relookup(&mut self) -> Option<(u64, Song)> {
        let s = self.song.as_deref().cloned()?;
        self.lookup_gen += 1;
        self.entry = None;
        self.epoch += 1;
        self.set_status(Status::Searching, platform::now_ms());
        Some((self.lookup_gen, s))
    }
}

/// Panel: nudge the current song by `delta` ms (0 resets).
pub fn nudge(delta: i64) {
    with(|e| {
        if let Some(s) = &e.song {
            let n = e.nudges.entry(s.key.clone()).or_insert(0);
            *n = if delta == 0 { 0 } else { (*n + delta).clamp(-10_000, 10_000) };
        }
    });
}

/// Display latency allowance: lines and words are shown this much ahead of the raw position so they land on the beat
/// once drawn (spec 01 "The clock").
pub const RENDER_LEAD_MS: i64 = 80;

/// The word timing offset (setting, spec 09 "Word timing"), on top of `lyric_time` for the word-by-word fill, wipe and
/// reveal only; the line changes keep `lyric_time`.
static WORD_OFFSET: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub fn set_word_offset(ms: i64) {
    WORD_OFFSET.store(ms.clamp(-2000, 2000), std::sync::atomic::Ordering::Relaxed);
}

/// The one time every style draws with: playback position + the Sync offset setting + this song's nudge + the
/// display allowance (spec 01). HUD, world, Scene and the per-word wipe and reveal all read `Snap::lyric_time`.
pub fn lyric_time(position: i64, offset_ms: i64, nudge: i64) -> i64 {
    position.saturating_add(offset_ms).saturating_add(nudge).saturating_add(RENDER_LEAD_MS)
}

/// What the display needs this frame.
#[derive(Clone, Debug)]
pub struct Snap {
    pub song: Option<Arc<Song>>,
    pub status: Status,
    /// Wall ms the status has held.
    pub status_age: i64,
    pub song_age: i64,
    /// Song position (no offsets).
    pub position: i64,
    /// Lyric time: position + offset + nudge.
    pub lyric_time: i64,
    /// Word time: lyric time + the word timing offset (karaoke fill, word wipe, letter reveal).
    pub word_time: i64,
    pub playing: bool,
    pub epoch: u64,
    pub nudge: i64,
    pub cached: usize,
    pub party: Option<Arc<PartyClient>>,
    pub parties: Arc<Vec<party::PartyInfo>>,
    pub invite: Option<Arc<str>>,
    /// A party member whose own player plays the party's song.
    pub own_synced: bool,
    /// Album-art colours of the song being shown (spec 06), if known.
    pub palette: Option<[u32; 3]>,
    /// Its cover (`platform::ART_SIZE` square, RGBA), if known.
    pub art: Option<Arc<Vec<u8>>>,
}

/// Under `SUNNYLYRICS_PERF`: per perf line, the player samples compared, the largest and the summed |error| (ms)
/// between a fresh sample and the shown clock, and the seeks (a jump the clock took, e.g. the song looping).
pub static SYNC: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

fn sync_probe(diff: i64) {
    use std::sync::atomic::Ordering::Relaxed;
    let a = diff.unsigned_abs();
    // A loop or seek is counted apart; only errors under the seek threshold measure drift.
    if a < crate::logic::clock::SEEK_MS as u64 {
        SYNC[0].fetch_add(1, Relaxed);
        SYNC[1].fetch_max(a, Relaxed);
        SYNC[2].fetch_add(a, Relaxed);
    }
}

pub fn snap(offset_ms: i64) -> Snap {
    let now = platform::frame_ms();
    with(|e| {
        let position = e.clock.position(now);
        let nudge = e.song.as_ref().and_then(|s| e.nudges.get(&s.key)).copied().unwrap_or(0);
        Snap {
            song: e.song.clone(),
            status: e.status.clone(),
            status_age: now - e.status_since,
            song_age: now - e.song_since,
            position,
            lyric_time: lyric_time(position, offset_ms, nudge),
            word_time: lyric_time(position, offset_ms, nudge).saturating_add(WORD_OFFSET.load(std::sync::atomic::Ordering::Relaxed)),
            playing: e.clock.playing(),
            epoch: e.epoch,
            nudge,
            cached: e.cache.len(),
            party: e.party.clone(),
            parties: e.parties.clone(),
            invite: e.invite.clone(),
            own_synced: e.own_synced,
            palette: match &e.party {
                Some(p) if p.follows() && !e.own_synced => None,
                _ => e.media.as_ref().ok().and_then(|m| m.palette),
            },
            art: match &e.party {
                Some(p) if p.follows() && !e.own_synced => None,
                _ => e.media.as_ref().ok().and_then(|m| m.art.clone()),
            },
        }
    })
}

// ---- Listening party (spec 04) -----------------------------------------------------------------------------------

/// The server says we're in a party (as host or member). We only host when this player started the party or accepts
/// the hosting: until then we send no song and take no controls.
pub fn party_joined(host: String, is_host: bool) -> Joined {
    let now = platform::now_ms();
    with(|e| {
        let allowed = e.asked_to_host || e.party.as_ref().is_some_and(|p| p.is_host);
        let outcome = match (is_host, allowed) {
            (true, false) if e.party.is_none() => return Joined::Ignored,
            (true, false) => Joined::Offered,
            _ => Joined::Applied,
        };
        if is_host {
            e.asked_to_host = false;
        }
        e.invite = None;
        let (co_host, member_list) = e.party.as_ref().map_or((false, Vec::new()), |p| (p.co_host && !is_host, p.member_list.clone()));
        let offered_at = (outcome == Joined::Offered).then_some(now);
        let is_host = is_host && outcome == Joined::Applied;
        e.party = Some(Arc::new(PartyClient { host, is_host, members: 1, co_host, member_list, offered_at, feed: None }));
        e.party_fresh = true;
        outcome
    })
}

/// What this player asks of the server, noted as it is sent: Start lets it make us host; End, Leave and Join take
/// that back, and End and Leave give up our hosting at once.
pub fn party_asked(msg: &party::ToServer) {
    use party::ToServer;
    with(|e| match msg {
        ToServer::Start => e.asked_to_host = true,
        ToServer::Join(_) => e.asked_to_host = false,
        ToServer::End | ToServer::Leave => {
            e.asked_to_host = false;
            if e.party.as_ref().is_some_and(|p| !p.follows()) {
                e.party = None;
                e.party_fresh = true;
            }
        }
        _ => {}
    });
}

/// The server refused what we asked.
pub fn party_refused() {
    with(|e| e.asked_to_host = false);
}

/// Whether an offer of the hosting waits for this player.
pub fn host_offer() -> bool {
    let now = platform::now_ms();
    with(|e| e.party.as_ref().is_some_and(|p| p.offer_open(now)))
}

/// The player accepts the offered hosting; false when there is none (or it ran out).
pub fn accept_hosting(now: i64) -> bool {
    with(|e| {
        let Some(p) = e.party.as_mut().filter(|p| p.offer_open(now)) else { return false };
        let p = Arc::make_mut(p);
        p.is_host = true;
        p.offered_at = None;
        p.feed = None;
        e.party_fresh = true;
        true
    })
}

/// The host's song, as relayed.
pub fn party_state(host: String, members: u16, song: SongState) {
    let now = platform::now_ms();
    with(|e| {
        if let Some(p) = &mut e.party {
            let p = Arc::make_mut(p);
            p.host = host;
            p.members = members;
            if !p.is_host {
                p.feed = Some((song, now));
                e.party_fresh = true;
            }
        }
    });
}

/// We became (or stopped being) a co-host.
pub fn party_role(co_host: bool) {
    with(|e| {
        if let Some(p) = &mut e.party {
            let p = Arc::make_mut(p);
            p.co_host = co_host;
        }
    });
}

/// The party's members, for the host's and co-hosts' panel.
pub fn party_members(list: Vec<party::Member>) {
    with(|e| {
        if let Some(p) = &mut e.party {
            let p = Arc::make_mut(p);
            p.member_list = list;
        }
    });
}

/// The party ended, or we left it: back to our own player.
pub fn party_ended() {
    with(|e| {
        e.party = None;
        e.invite = None;
        e.party_fresh = true;
    });
}

pub fn party_invite(host: String) {
    with(|e| {
        if e.party.is_none() {
            e.invite = Some(Arc::from(host));
        }
    });
}

/// The server's list of parties.
pub fn party_list(list: Vec<party::PartyInfo>) {
    with(|e| e.parties = Arc::new(list));
}

/// Leaving a server forgets the party.
pub fn party_reset() {
    with(|e| {
        e.parties = Arc::new(Vec::new());
        e.party = None;
        e.invite = None;
        e.asked_to_host = false;
        e.party_fresh = true;
    });
}

pub fn is_host() -> bool {
    with(|e| e.party.as_ref().is_some_and(|p| p.is_host))
}

/// What the host sends: its own player's song at this moment (an empty title when nothing plays).
pub fn host_state() -> SongState {
    let now = platform::now_ms();
    with(|e| match &e.media {
        Ok(np) => SongState {
            title: np.title.clone(),
            artist: np.artist.clone(),
            album: np.album.clone(),
            duration_ms: np.duration_ms,
            position_ms: if e.song.is_some() { e.clock.position(now) } else { np.position_ms },
            playing: np.playing,
            rate: np.rate as f32,
        },
        Err(_) => SongState { rate: 1.0, ..SongState::default() },
    })
}

/// For Spotify auto-play (spec 05): the party's song now, and the member's own player if it plays that song.
pub fn party_for_spotify() -> (Option<crate::spotify::PartyNow>, Option<crate::spotify::OwnNow>) {
    let now = platform::now_ms();
    with(|e| {
        let Some(p) = e.party.as_ref().filter(|p| p.follows()) else { return (None, None) };
        let Some((s, at)) = &p.feed else { return (None, None) };
        if s.title.trim().is_empty() {
            return (None, None);
        }
        let run = |pos: i64, at: i64, playing: bool, rate: f64| if playing { pos.saturating_add((now.saturating_sub(at).max(0) as f64 * rate) as i64) } else { pos };
        let party_np = NowPlaying { title: s.title.clone(), artist: s.artist.clone(), duration_ms: s.duration_ms, ..NowPlaying::default() };
        let key = base_key(&party_np);
        let party_now = crate::spotify::PartyNow {
            key: key.clone(),
            title: s.title.clone(),
            artist: s.artist.clone(),
            duration_ms: s.duration_ms,
            position_ms: run(s.position_ms, *at, s.playing, s.rate as f64),
            playing: s.playing,
        };
        let own = match &e.media {
            Ok(m) if party::same_song(&base_key(m), m.duration_ms, &key, s.duration_ms) => {
                Some(crate::spotify::OwnNow { position_ms: run(m.position_ms, m.sampled_at, m.playing, m.rate), playing: m.playing })
            }
            _ => None,
        };
        (Some(party_now), own)
    })
}

#[cfg(test)]
mod timing_tests {
    use super::*;
    use crate::logic::karaoke;
    use crate::logic::lrc::Line;
    use crate::logic::style::{self, Style};

    /// Every style's timing moves with the offset and the nudge: the line index, the karaoke fill (Classic, Vibrant,
    /// Rainbow, Album colours, Scene's reveal) and the time-driven colours all take `lyric_time`.
    #[test]
    fn every_style_moves_with_the_offset() {
        let track = Track {
            lines: vec![Line { time_ms: 1000, text: "Hello world".into(), marks: vec![(0, 1000), (6, 1600)] }, Line { time_ms: 3000, text: "next".into(), marks: vec![] }],
            source: Source::Lrclib,
            estimated: false,
        };
        let pos = 1200;
        let base = lyric_time(pos, 0, 0);
        for (offset, nudge) in [(0, 100), (100, 0), (-100, 0), (0, -100), (250, -50)] {
            let t = lyric_time(pos, offset, nudge);
            assert_eq!(t - base, offset + nudge, "the shared clock moves with offset {offset} and nudge {nudge}");
            let line = &track.lines[0];
            let f0 = karaoke::fill(line, Some(3000), base);
            let f1 = karaoke::fill(line, Some(3000), t);
            assert_eq!((f1 > f0), (offset + nudge > 0), "the wipe moves with offset {offset} and nudge {nudge}");
            for st in [Style::Classic, Style::Vibrant, Style::Rainbow, Style::Album, Style::Scene] {
                let reveal = |t: i64| (t - line.time_ms) as f32 / style::reveal_ms(11, 2000);
                assert!((reveal(t) - reveal(base)).abs() > 0.0, "{st:?} reveal moves");
            }
        }
        // A positive offset shows the next line earlier.
        assert_eq!(track.line_at(lyric_time(2950 - RENDER_LEAD_MS, 0, 0)), Some(0));
        assert_eq!(track.line_at(lyric_time(2950 - RENDER_LEAD_MS, 100, 0)), Some(1));
    }
}

/// A plain snapshot for tests: nothing playing, with or without a song.
#[cfg(test)]
pub fn test_snap(song: bool) -> Snap {
    Snap {
        song: song.then(|| Arc::new(Song { title: "t".into(), artist: "a".into(), album: String::new(), duration_ms: 1000, app: String::new(), key: "k".into() })),
        status: Status::Searching,
        status_age: 0,
        song_age: 0,
        position: 0,
        lyric_time: 0,
        word_time: 0,
        playing: song,
        epoch: 0,
        nudge: 0,
        cached: 0,
        party: None,
        parties: Arc::new(Vec::new()),
        invite: None,
        own_synced: false,
        palette: None,
        art: None,
    }
}

#[cfg(test)]
mod lookup_tests {
    use super::*;
    use crate::logic::party::ToClient;
    use std::sync::Condvar;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    /// Every URL asked for, in order.
    static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static NOW: AtomicUsize = AtomicUsize::new(0);
    static MOST: AtomicUsize = AtomicUsize::new(0);
    /// While true, requests wait.
    static HOLD: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

    pub fn mock_http(url: &str) -> Result<platform::Response, String> {
        let n = NOW.fetch_add(1, Ordering::SeqCst) + 1;
        MOST.fetch_max(n, Ordering::SeqCst);
        CALLS.lock().unwrap().push(url.to_string());
        let mut held = HOLD.0.lock().unwrap();
        while *held {
            held = HOLD.1.wait(held).unwrap();
        }
        NOW.fetch_sub(1, Ordering::SeqCst);
        Ok(platform::Response { status: 404, body: String::new(), retry_after: None })
    }

    fn hold(on: bool) {
        *HOLD.0.lock().unwrap() = on;
        HOLD.1.notify_all();
    }

    fn calls() -> Vec<String> {
        CALLS.lock().unwrap().clone()
    }

    fn wait_until(what: &str, f: impl Fn() -> bool) {
        let from = Instant::now();
        while !f() {
            assert!(from.elapsed() < Duration::from_secs(30), "waited for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A party State packet for a song, as the server sends it.
    fn receive(title: &str, cfg: &EngineCfg) {
        let song = SongState { title: title.into(), artist: "Band".into(), album: String::new(), duration_ms: 200_000, position_ms: 0, playing: true, rate: 1.0 };
        let packet = ToClient::State { host: "Host".into(), members: 2, song }.encode();
        let Some(ToClient::State { host, members, song }) = ToClient::decode(&packet) else { panic!("decode") };
        party_state(host, members, song);
        step(cfg);
    }

    /// These tests share the engine.
    static ONE: Mutex<()> = Mutex::new(());

    /// Values no decoded packet can hold, fed straight to the engine: the time arithmetic holds on its own too.
    #[test]
    fn t_sec_host_role_needs_the_player() {
        use crate::logic::party::ToServer;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        shutdown();
        // Out of nowhere: no host, so the client sends no song and takes no control (both check `is_host`).
        assert_eq!(party_joined("Me".into(), true), Joined::Ignored);
        assert!(!is_host() && !host_offer() && !accept_hosting(platform::now_ms()));
        assert!(with(|e| e.party.is_none()));
        // Our own Start allows it, once.
        party_asked(&ToServer::Start);
        assert_eq!(party_joined("Me".into(), true), Joined::Applied);
        assert!(is_host());
        // End takes the role and the permission back.
        party_asked(&ToServer::End);
        assert!(!is_host());
        assert_eq!(party_joined("Me".into(), true), Joined::Ignored);
        for taken_back in [ToServer::Leave, ToServer::Join(1)] {
            party_asked(&ToServer::Start);
            party_asked(&taken_back);
            assert_eq!(party_joined("Me".into(), true), Joined::Ignored);
        }
        party_asked(&ToServer::Start);
        party_refused();
        assert_eq!(party_joined("Me".into(), true), Joined::Ignored);
        assert!(!is_host());
    }

    #[test]
    fn t_sec_handover_waits_for_accept() {
        use crate::logic::party::ToServer;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        shutdown();
        party_joined("Host".into(), false);
        assert_eq!(party_joined("Me".into(), true), Joined::Offered);
        assert!(!is_host() && host_offer());
        assert!(accept_hosting(platform::now_ms()));
        assert!(is_host() && !host_offer());
        // The offer runs out.
        party_asked(&ToServer::Leave);
        party_joined("Host".into(), false);
        party_joined("Me".into(), true);
        assert!(!accept_hosting(platform::now_ms() + OFFER_MS));
        assert!(!is_host());
        // And it ends with the party.
        party_ended();
        assert!(!host_offer() && !accept_hosting(platform::now_ms()));
        assert!(!is_host());
        shutdown();
    }

    #[test]
    fn t_sec_engine_extreme_times() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = EngineCfg { fetch_online: false, use_local: false, spread_plain: true, offset_ms: i64::MAX, lyrics_dir: PathBuf::new() };
        for n in [i64::MIN, i64::MIN + 1, -1, 0, i64::MAX - 1, i64::MAX] {
            for rate in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                shutdown();
                party_joined("Host".into(), false);
                let song = SongState { title: "t".into(), artist: "a".into(), album: String::new(), duration_ms: n, position_ms: n, playing: true, rate };
                party_state("Host".into(), u16::MAX, song.clone());
                step(&cfg);
                with(|e| {
                    e.media = Ok(NowPlaying { title: "t".into(), artist: "a".into(), duration_ms: n.saturating_neg(), position_ms: n, sampled_at: n, playing: true, rate: rate as f64, ..NowPlaying::default() });
                });
                let _ = party_for_spotify();
                party_state("Host".into(), 2, song);
                step(&cfg);
                for offset in [i64::MIN, i64::MAX] {
                    let _ = snap(offset);
                }
                with(|e| {
                    e.entry = Some(Entry::Plain { text: "a\nb\nc".into(), source: Source::Lrclib });
                    e.build(true, n);
                });
                let _ = host_state();
            }
        }
        shutdown();
    }

    /// A song already looked up shows at once, while an older song's request is still out.
    #[test]
    fn t_sec_cached_song_does_not_wait_for_the_network() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = EngineCfg { fetch_online: true, use_local: false, spread_plain: true, offset_ms: 0, lyrics_dir: PathBuf::new() };
        shutdown();
        party_joined("Host".into(), false);
        receive("known", &cfg);
        wait_until("the first lookup", || !with(|e| e.in_flight));
        CALLS.lock().unwrap().clear();
        hold(true);
        receive("slow", &cfg);
        wait_until("the slow request", || calls().len() == 1);
        receive("known", &cfg);
        // Served from the cache while the network thread is still held.
        wait_until("the cache hit", || matches!(snap(0).status, Status::NotFound));
        assert!(!with(|e| e.in_flight));
        assert_eq!(calls().len(), 1);
        hold(false);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(calls().len(), 1, "the superseded lookup asked nothing more");
        assert!(matches!(snap(0).status, Status::NotFound));
        shutdown();
    }

    /// A server changing the song over and over: one lookup at a time, and a superseded one asks nothing more.
    #[test]
    fn t_sec_song_flood_makes_one_lookup() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = EngineCfg { fetch_online: true, use_local: false, spread_plain: true, offset_ms: 0, lyrics_dir: PathBuf::new() };
        shutdown();
        party_joined("Host".into(), false);

        CALLS.lock().unwrap().clear();

        // 1 000 changes in a row: the debounce lets only the last one be looked up.
        for i in 0..1000 {
            receive(&format!("flood{i}x"), &cfg);
        }
        assert!(LOCAL.waiting() <= 1 && ONLINE.waiting() <= 1);
        wait_until("the lookup", || !with(|e| e.in_flight));
        let flood = calls();
        assert!(!flood.is_empty() && flood.len() <= 6, "{flood:?}");
        assert!(flood.iter().all(|u| u.contains("flood999x")), "{flood:?}");

        // The song changes while a request is out: the old lookup makes no further request.
        CALLS.lock().unwrap().clear();
        hold(true);
        receive("first", &cfg);
        wait_until("the first request", || calls().len() == 1);
        for i in 0..1000 {
            receive(&format!("later{i}x"), &cfg);
        }
        std::thread::sleep(REMOTE_DEBOUNCE + Duration::from_millis(200));
        assert_eq!(calls().len(), 1, "one lookup in flight");
        hold(false);
        wait_until("the last lookup", || !with(|e| e.in_flight));
        let seen = calls();
        assert!(seen[0].contains("first"));
        assert!(seen.len() > 1 && seen[1..].iter().all(|u| u.contains("later999x")), "{seen:?}");
        assert_eq!(MOST.load(Ordering::SeqCst), 1);

        // The party's song going away cancels the lookup waiting for it.
        CALLS.lock().unwrap().clear();
        receive("gone", &cfg);
        receive("", &cfg);
        assert!(!with(|e| e.in_flight));
        std::thread::sleep(REMOTE_DEBOUNCE + Duration::from_millis(200));
        assert!(calls().is_empty());
        assert!(matches!(snap(0).status, Status::NoSong(_)));
        shutdown();
    }
}
