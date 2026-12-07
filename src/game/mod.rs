//! The Sunrise side: settings, keys, the HUD, the world labels and the panel.

pub mod ambient;
pub mod font;
pub mod art;
pub mod card;
pub mod cats;
pub mod defer;
pub mod hud;
pub mod meshes;
pub mod panel;
pub mod party;
pub mod scene;
pub mod sdf;
mod sdf_fonts;
pub mod settings;
pub mod theme;
pub mod world;

use crate::sunrise::*;
use settings::MOD_ID;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static VISIBLE: AtomicBool = AtomicBool::new(true);

pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

pub fn set_visible(v: bool) {
    VISIBLE.store(v, Ordering::Relaxed);
}

static HUD_FADE: Mutex<crate::logic::motion::Fade> = Mutex::new(crate::logic::motion::Fade::new());

/// The HUD's alpha this frame (0..1): eases to 1 when the lyrics show and to 0 when they hide.
pub fn hud_fade(on: bool, reduce: bool) -> f32 {
    use crate::logic::motion;
    let now = crate::platform::frame_ms();
    HUD_FADE.lock().unwrap_or_else(|e| e.into_inner()).step(now, on, motion::HUD_IN_MS, motion::HUD_OUT_MS, reduce)
}

static BAR: Mutex<crate::logic::motion::Bar> = Mutex::new(crate::logic::motion::Bar::new());
static REDUCE: AtomicBool = AtomicBool::new(false);

/// "Reduce motion", as of the last frame (set once a frame by the GUI hook).
pub fn set_reduce(v: bool) {
    REDUCE.store(v, Ordering::Relaxed);
}

/// A progress bar's displayed fraction for the raw `target`: it glides over a seek.
pub fn bar_progress(epoch: u64, target: f32) -> f32 {
    let now = crate::platform::frame_ms();
    BAR.lock().unwrap_or_else(|e| e.into_inner()).step(now, epoch, target, REDUCE.load(Ordering::Relaxed))
}

/// Wall ms when a song was last seen playing.
static PLAYING_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// How long after the music pauses or stops the lyrics hide (the "Hide when paused" setting).
const IDLE_MS: i64 = 5000;

/// What the GUI hook has to draw this frame; decided from the settings and snapshot alone, before any host call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuiPlan {
    /// The now-playing card (drawn even with the lyrics hidden).
    pub corner: bool,
    /// The lyrics HUD.
    pub hud: bool,
}

impl GuiPlan {
    pub fn any(self) -> bool {
        self.corner || self.hud
    }
}

pub fn gui_plan(cfg: &settings::Cfg, snap: &crate::engine::Snap, fade: f32) -> GuiPlan {
    GuiPlan {
        corner: cfg.corner != settings::Corner::Off && snap.song.is_some(),
        hud: fade > 0.0 && cfg.show != settings::Where::World,
    }
}

/// Whether nothing has played for [`IDLE_MS`]: the lyrics and the music notes hide (2026-11-27: they showed with
/// nothing playing).
pub fn idle(snap: &crate::engine::Snap) -> bool {
    let now = crate::platform::frame_ms();
    if snap.playing && snap.song.is_some() {
        PLAYING_AT.store(now, Ordering::Relaxed);
        return false;
    }
    now - PLAYING_AT.load(Ordering::Relaxed) > IDLE_MS
}

/// Minecraft's own music, faded 0..1 (1 = vanilla's volume).
static MUSIC_LEVEL: Mutex<f32> = Mutex::new(1.0);

/// The `music` hook, once a client tick: while a song plays (and "Quiet Minecraft's music" is on), fade the game's
/// music out over a second and start no new track; fade it back in after.
pub fn music(host: &dyn ClientHost, music: &mut Option<Music>, volume: &mut f32) {
    let cfg = settings::cached(host);
    let snap = crate::engine::snap(cfg.engine.offset_ms);
    let duck = cfg.duck_music && snap.playing && snap.song.is_some();
    let mut level = MUSIC_LEVEL.lock().unwrap_or_else(|e| e.into_inner());
    *level = if duck { (*level - 0.05).max(0.0) } else { (*level + 0.025).min(1.0) };
    *volume *= *level;
    if *level < 0.01 {
        *music = None;
    }
}

// ---- Translations ------------------------------------------------------------------------------------------------
// Drawing code has no host everywhere, so text is looked up in a table the client tick fills: a key seen for the
// first time shows in English for one tick.

struct Lang {
    known: HashMap<String, String>,
    wanted: HashSet<String>,
}

static LANG: Mutex<Option<Lang>> = Mutex::new(None);

pub fn tr(key: &str, english: &str) -> String {
    let mut g = LANG.lock().unwrap_or_else(|e| e.into_inner());
    let l = g.get_or_insert_with(|| Lang { known: HashMap::new(), wanted: HashSet::new() });
    match l.known.get(key) {
        Some(v) => v.clone(),
        None => {
            l.wanted.insert(key.to_string());
            english.to_string()
        }
    }
}

/// Never call the game while holding LANG: draw hooks on another thread take it too (lock order).
fn resolve_lang(host: &dyn ClientHost) {
    let wanted = match LANG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        Some(l) => std::mem::take(&mut l.wanted),
        None => return,
    };
    if wanted.is_empty() {
        return;
    }
    let found: Vec<(String, String)> = wanted.into_iter().filter_map(|k| host.translate(&k).map(|v| (k, v))).collect();
    if let Some(l) = LANG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        l.known.extend(found);
    }
}

/// A language or resource pack change: look everything up again.
pub fn forget_lang() {
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- Registration and ticks --------------------------------------------------------------------------------------

pub fn register(r: &mut dyn Registrar) {
    settings::register(r);
    party::register(r);
    world::register(r);
    scene::register(r);
    r.register_key_mapping(
        KeyRegistration::new("toggle", "key.keyboard.apostrophe").label("key.sunnylyrics.toggle").category("key.categories.sunnylyrics").context(KeyConflictContext::InGame),
    );
    r.register_key_mapping(
        KeyRegistration::new("panel", "key.keyboard.semicolon")
            .label("key.sunnylyrics.panel")
            .category("key.categories.sunnylyrics")
            .context(KeyConflictContext::InGame),
    );
    // Player controls (spec 09): unbound by default, so nothing clashes.
    for id in ["previous", "play_pause", "next"] {
        r.register_key_mapping(
            KeyRegistration::new(id, "key.keyboard.unknown")
                .label(&format!("key.sunnylyrics.{id}"))
                .category("key.categories.sunnylyrics")
                .context(KeyConflictContext::InGame),
        );
    }
}

/// Send a player control and name it on the overlay.
pub fn player_control(host: &mut dyn ClientHost, c: crate::platform::Control) {
    use crate::platform::Control;
    crate::platform::control(c);
    let msg = match c {
        Control::Previous => tr("sunnylyrics.control.previous", "◀◀ Previous track"),
        Control::PlayPause => tr("sunnylyrics.control.play_pause", "▶❚❚ Play / pause"),
        Control::Next => tr("sunnylyrics.control.next", "▶▶ Next track"),
        Control::SeekBy(ms) if ms < 0 => tr("sunnylyrics.control.back", "◀ %s s").replace("%s", &(ms / 1000).abs().to_string()),
        Control::SeekBy(ms) => tr("sunnylyrics.control.ahead", "▶ +%s s").replace("%s", &(ms / 1000).to_string()),
    };
    let _ = host.set_overlay_message(Text::literal(msg), false);
}

fn clicked(host: &mut dyn ClientHost, id: &str) -> bool {
    host.mod_key_mapping(MOD_ID, id).is_ok_and(|k| k.consume_click(host).unwrap_or(false))
}

static FOLDER_READY: AtomicBool = AtomicBool::new(false);
static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static SPOTIFY_SIG: Mutex<Option<(bool, bool, bool, String)>> = Mutex::new(None);

pub fn client_tick(host: &mut dyn ClientHost) {
    resolve_lang(&*host);
    if let Some([_, h]) = host.window_size() {
        font::WINDOW_H.store(h.max(1), Ordering::Relaxed);
    }
    let cfg = settings::refresh(&*host);
    if !FOLDER_READY.swap(true, Ordering::Relaxed) {
        // The player's lyrics folder, with a README on first start (spec 01 "Local file").
        let dir = &cfg.engine.lyrics_dir;
        let _ = std::fs::create_dir_all(dir);
        let readme = dir.join("README.txt");
        if !readme.exists() {
            let _ = std::fs::write(readme, crate::logic::local::README);
        }
    }
    crate::engine::tick(&cfg.engine);
    world::riding_tick(&*host);
    let snap = crate::engine::snap(cfg.engine.offset_ms);
    art::tick(host, &snap);
    if cfg.corner != settings::Corner::Off && snap.song.is_some() {
        card::tick(host, card::key(art::ready(&snap), &hud::card_palette(&cfg, &snap)));
    }
    sdf::tick(host);
    crate::engine::set_word_offset(cfg.word_offset);
    party::client_tick(host, cfg.engine.offset_ms);
    crate::spotify::init(host.config_dir().to_path_buf());
    // The party player (setting): Spotify or Kopuz plays the party's song for a member.
    match cfg.party_player {
        settings::PartyPlayer::Spotify => {
            let (party_now, own) = crate::engine::party_for_spotify();
            crate::spotify::autoplay(party_now, own);
        }
        settings::PartyPlayer::Kopuz => crate::kopuz::follow_party(crate::engine::party_for_spotify().0),
        settings::PartyPlayer::Off => {}
    }
    // Remount an open panel when Spotify's state changes (its buttons depend on it).
    let v = crate::spotify::view();
    let sig = (v.configured, v.connected, v.skipped, format!("{:?}", v.login));
    let mut last = SPOTIFY_SIG.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref() != Some(&sig) {
        *last = Some(sig);
        party::PANEL_DIRTY.store(true, Ordering::Relaxed);
    }
    drop(last);
    let tick = TICKS.fetch_add(1, Ordering::Relaxed);
    ambient::tick(&*host, tick, cfg.world_ambient && visible(), cfg.highlight);
    // Glyph widths for the world labels: the current and next lines, measured once each (game font, no drawing).
    {
        let snap = crate::engine::snap(cfg.engine.offset_ms);
        if let crate::engine::Status::Ready(track) = &snap.status {
            let i = track.line_at(snap.lyric_time).unwrap_or(0);
            for line in track.lines.iter().skip(i).take(2) {
                hud::measure_host(&*host, &line.text);
            }
        }
    }
    if cfg.style == crate::logic::style::Style::Scene {
        let snap = crate::engine::snap(cfg.engine.offset_ms);
        scene::tick(host, &cfg, &snap, cfg.sparkles && visible() && cfg.show != settings::Where::Hud);
    } else if cfg.style.animated() && visible() && cfg.show != settings::Where::Hud {
        world::notes_tick(host, tick, crate::engine::snap(cfg.engine.offset_ms).lyric_time as f64 / 1000.0);
    }
    if clicked(host, "toggle") {
        set_visible(!visible());
        let msg = if visible() { tr("sunnylyrics.toggle.shown", "Lyrics shown") } else { tr("sunnylyrics.toggle.hidden", "Lyrics hidden") };
        let _ = host.set_overlay_message(Text::literal(msg), false);
    }
    for (id, c) in [("previous", crate::platform::Control::Previous), ("play_pause", crate::platform::Control::PlayPause), ("next", crate::platform::Control::Next)] {
        if clicked(host, id) {
            player_control(host, c);
        }
    }
    if clicked(host, "panel") {
        panel::reset_page();
        host.mod_screen_open(MOD_ID);
    }
}

#[cfg(test)]
mod gui_plan_tests {
    use super::*;

    fn cfg(show: settings::Where, corner: settings::Corner) -> settings::Cfg {
        let mut c = settings::test_cfg();
        c.show = show;
        c.corner = corner;
        c
    }

    fn snap(song: bool) -> crate::engine::Snap {
        crate::engine::test_snap(song)
    }

    /// World-only lyrics with the card off, or no song for the card: the GUI hook has nothing to draw, so it makes no
    /// host call (no group, no fill, no text) and never even asks the host for the HUD mode.
    #[test]
    fn t_gui_hook_with_hud_off_draws_nothing() {
        use settings::{Corner, Where};
        assert!(!gui_plan(&cfg(Where::World, Corner::Off), &snap(true), 1.0).any());
        assert!(!gui_plan(&cfg(Where::World, Corner::TopLeft), &snap(false), 1.0).any());
        assert!(gui_plan(&cfg(Where::Hud, Corner::Off), &snap(false), 1.0).hud);
        let p = gui_plan(&cfg(Where::World, Corner::TopLeft), &snap(true), 1.0);
        assert!(p.corner && !p.hud);
        // Fully faded out: nothing; mid fade-out (alpha above 0): the HUD still draws.
        assert!(!gui_plan(&cfg(Where::Both, Corner::Off), &snap(true), 0.0).any());
        assert!(gui_plan(&cfg(Where::Both, Corner::Off), &snap(true), 0.3).hud);
        set_visible(true);
    }
}
