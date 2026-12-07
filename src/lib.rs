//! Sunny Lyrics for Sunrise: the synced lyrics of the song you're listening to, on the HUD and out in the world.
//!
//! Clean-room design (`../spec`). `logic` holds the rules with their tests, `platform` talks to the OS (media
//! session, HTTP), `engine` follows the song and its lyrics on worker threads, and `game` is the Sunrise side.

// `sunnylyrics_nametag_scale` (RUSTFLAGS=--cfg sunnylyrics_nametag_scale) turns on scaled world labels once the pinned
// SDK has `NameTagOptions::with_scale` (sunrise#6143); native mods may not declare Cargo features.
// `sunnylyrics_posed_text` (--cfg sunnylyrics_posed_text) draws Scene rows with posed world text
// (`WorldDrawContext::text`, sunrise#6173) once the pinned SDK has it.
#![allow(unexpected_cfgs)]

pub mod engine;
pub mod kopuz;
mod game;
pub mod logic;
pub mod platform;
pub mod spotify;
/// The engine API, re-exported for the rest of the mod (one place to change on an SDK migration).
pub mod sunrise;

use crate::sunrise::*;

#[derive(Default)]
struct Mod;

/// This frame's settings and snapshot: taken once by the first render hook of the frame and shared with the second
/// (both read the same frame clock, `platform::frame_ms`).
fn snap(host: &dyn ClientHost) -> (std::sync::Arc<game::settings::Cfg>, std::sync::Arc<engine::Snap>) {
    static FRAME: std::sync::Mutex<Option<(i64, std::sync::Arc<game::settings::Cfg>, std::sync::Arc<engine::Snap>)>> = std::sync::Mutex::new(None);
    let at = platform::frame_ms();
    let mut g = FRAME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, c, s)) = g.as_ref()
        && *t == at
    {
        return (c.clone(), s.clone());
    }
    let cfg = game::settings::cached(host);
    let snap = std::sync::Arc::new(engine::snap(cfg.engine.offset_ms));
    *g = Some((at, cfg.clone(), snap.clone()));
    (cfg, snap)
}

/// Opt-in timing of the mod's per-frame and per-tick hooks (`SUNNYLYRICS_PERF=1` in the game's environment): every
/// 1000 frames the game log gets the mean µs per call of each, for the 0.1 ms budget check. Off, it costs one
/// relaxed load per hook.
mod perf {
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    /// Per hook: total ns, calls, the slowest call (ns) and calls over 100 µs, since the last log line.
    pub static GUI: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    pub static WORLD: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    pub static TICK: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    /// The slowest frame (GUI plus world hook in the same frame, ns) and frames over 100 µs.
    static FRAME: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
    /// Text draws issued since the last log line.
    pub static DRAWS: AtomicU64 = AtomicU64::new(0);
    /// Host calls (text draws and GUI scopes, ring copies counted) since the last log line.
    pub static CALLS: AtomicU64 = AtomicU64::new(0);
    /// Per hook (GUI, world): hook time histograms of the window, 1 us bins (`logic::perf`).
    static GUI_HIST: [AtomicU32; crate::logic::perf::BINS] = [const { AtomicU32::new(0) }; crate::logic::perf::BINS];
    static WORLD_HIST: [AtomicU32; crate::logic::perf::BINS] = [const { AtomicU32::new(0) }; crate::logic::perf::BINS];
    static LOGGED: AtomicBool = AtomicBool::new(false);
    /// Diagnostic lines from inside the timed hooks, written with the perf line after its timer stops: a write to
    /// stderr can take milliseconds and showed up as hook spikes.
    pub static LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    /// Named parts of the hooks (`crate::span`): total ns and calls since the last log line.
    pub static SPANS: std::sync::Mutex<Vec<(&'static str, u64, u64)>> = std::sync::Mutex::new(Vec::new());
    /// Seconds since START at the last log line.
    static LAST: AtomicU64 = AtomicU64::new(0);

    pub fn on() -> bool {
        *ON.get_or_init(|| std::env::var_os("SUNNYLYRICS_PERF").is_some())
    }

    /// The named parts (`crate::span`) are timed only with `SUNNYLYRICS_SPANS` too: each costs about 0.1 us, which the
    /// 0.1 ms hook timer would count.
    pub fn spans_on() -> bool {
        static SPANS_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        on() && *SPANS_ON.get_or_init(|| std::env::var_os("SUNNYLYRICS_SPANS").is_some())
    }

    /// Run `f`, adding its time to `slot` when timing is on.
    pub fn time<R>(slot: &[AtomicU64; 4], f: impl FnOnce() -> R) -> R {
        if !on() {
            return f();
        }
        let t = std::time::Instant::now();
        let r = f();
        let ns = t.elapsed().as_nanos() as u64;
        slot[0].fetch_add(ns, Relaxed);
        let hist = if std::ptr::eq(slot, &GUI) { Some(&GUI_HIST) } else if std::ptr::eq(slot, &WORLD) { Some(&WORLD_HIST) } else { None };
        if let Some(h) = hist {
            h[crate::logic::perf::bin(ns)].fetch_add(1, Relaxed);
        }
        slot[2].fetch_max(ns, Relaxed);
        if ns > 100_000 {
            slot[3].fetch_add(1, Relaxed);
        }
        // A frame is the world hook then the GUI hook: FRAME[0] collects the world part, the GUI call closes it.
        if std::ptr::eq(slot, &WORLD) {
            FRAME[0].store(ns, Relaxed);
        } else if std::ptr::eq(slot, &GUI) {
            let frame = ns + FRAME[0].swap(0, Relaxed);
            FRAME[1].fetch_max(frame, Relaxed);
            if frame > 100_000 {
                FRAME[2].fetch_add(1, Relaxed);
            }
        }
        let n = slot[1].fetch_add(1, Relaxed) + 1;
        // Every 1000 frames, or every 10 s on a slow machine (a software renderer may draw only a few frames a second).
        let secs = START.get_or_init(std::time::Instant::now).elapsed().as_secs();
        let due = n.is_multiple_of(1000) || secs >= LAST.load(Relaxed) + 10;
        if std::ptr::eq(slot, &GUI) && due && !LOGGED.swap(true, Relaxed) {
            LAST.store(secs, Relaxed);
            let us = |s: &[AtomicU64; 4]| {
                let (ns, k) = (s[0].swap(0, Relaxed), s[1].swap(0, Relaxed));
                if k == 0 { 0.0 } else { ns as f64 / k as f64 / 1000.0 }
            };
            let max = |s: &[AtomicU64; 4]| (s[2].swap(0, Relaxed) as f64 / 1000.0, s[3].swap(0, Relaxed));
            let draws = DRAWS.swap(0, Relaxed) as f64 / n as f64;
            let (g, w, t) = (max(&GUI), max(&WORLD), max(&TICK));
            let (fmax, fover) = (FRAME[1].swap(0, Relaxed) as f64 / 1000.0, FRAME[2].swap(0, Relaxed));
            eprintln!(
                "sunnylyrics perf: gui {:.1} us/frame, world {:.1} us/frame, tick {:.1} us/tick, {draws:.0} text draws/frame; max gui {:.0} world {:.0} tick {:.0} frame {fmax:.0} us; frames over 100 us {fover} of {n}",
                us(&GUI),
                us(&WORLD),
                us(&TICK),
                g.0,
                w.0,
                t.0
            );
            let _ = (g.1, w.1, t.1);
            {
                use crate::logic::perf::percentile;
                let take = |h: &[AtomicU32]| -> Vec<u32> { h.iter().map(|b| b.swap(0, Relaxed)).collect() };
                let (gh, wh) = (take(&GUI_HIST), take(&WORLD_HIST));
                let calls = CALLS.swap(0, Relaxed) as f64 / n as f64;
                eprintln!(
                    "sunnylyrics perf pct: gui p50 {} p90 {} world p50 {} p90 {} us, {calls:.1} host calls/frame",
                    percentile(&gh, 0.5),
                    percentile(&gh, 0.9),
                    percentile(&wh, 0.5),
                    percentile(&wh, 0.9)
                );
            }
            let sy = &crate::engine::SYNC;
            let (k, mx, sum, seeks) = (sy[0].swap(0, Relaxed), sy[1].swap(0, Relaxed), sy[2].swap(0, Relaxed), sy[3].swap(0, Relaxed));
            eprintln!("sunnylyrics sync: {k} samples, error max {mx} ms, mean {} ms, {seeks} seeks", sum.checked_div(k).unwrap_or(0));
            let m = &crate::game::meshes::MADE;
            eprintln!(
                "sunnylyrics meshes: made {}, destroyed {}, slowest prepare_text {:.0} us, slowest prepare {:.0} us",
                m.swap(0, Relaxed),
                crate::game::meshes::DESTROYED.swap(0, Relaxed),
                crate::game::meshes::MAKE_MAX.swap(0, Relaxed) as f64 / 1000.0,
                crate::game::meshes::PREPARE_MAX.swap(0, Relaxed) as f64 / 1000.0
            );
            {
                let mut sp = SPANS.lock().unwrap_or_else(|e| e.into_inner());
                if !sp.is_empty() {
                    let parts: Vec<String> = sp.iter().map(|(name, ns, k)| format!("{name} {:.1}us x{:.1}", *ns as f64 / n as f64 / 1000.0, *k as f64 / n as f64)).collect();
                    eprintln!("sunnylyrics spans (per frame): {}", parts.join(", "));
                    sp.clear();
                }
            }
            for line in std::mem::take(&mut *LINES.lock().unwrap_or_else(|e| e.into_inner())) {
                eprintln!("{line}");
            }
            LOGGED.store(false, Relaxed);
        }
        r
    }
}

impl Mod {
    fn gui(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        let world_ran = platform::begin_frame(false);
        // The world hook of this frame already made the queued meshes and took the snapshot.
        if !world_ran {
            span("g.prepare", || game::meshes::prepare(host));
        }
        let (cfg, snap) = span("g.snap", || snap(host));
        // The fade steps every frame, even with nothing to draw, so a fade-out keeps drawing until it reaches 0.
        let on = game::visible() && !(cfg.hide_paused && game::idle(&snap));
        game::set_reduce(cfg.reduce_motion);
        let fade = game::hud_fade(on, cfg.reduce_motion);
        let plan = game::gui_plan(&cfg, &snap, fade);
        if plan.any() {
            game::defer::begin();
            Self::gui_parts(host, event, &cfg, &snap, plan, fade);
            span("g.flush", || game::defer::end(event.draw));
        } else if perf::on() {
            game::hud::probe(event.draw);
        }
    }

    fn gui_parts(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>, cfg: &game::settings::Cfg, snap: &engine::Snap, plan: game::GuiPlan, fade: f32) {
        let gate = game::hud::Gate::new(host);
        // The now-playing card shows even with the lyrics hidden.
        if plan.corner {
            span("g.corner", || game::hud::draw_corner(host, event.draw, cfg, snap, &gate));
        }
        if plan.hud {
            // The HUD fades in and out (200 / 240 ms) instead of popping; the master alpha scales its colours.
            logic::motion::set_master(fade);
            span("g.hud", || game::hud::draw(host, event.draw, cfg, snap, &gate));
            logic::motion::set_master(1.0);
        }
    }

    fn world(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        platform::begin_frame(true);
        span("w.prepare", || game::meshes::prepare(host));
        span("w.sdf_begin", || game::sdf::begin(host));
        game::world::track_camera(event.view);
        let (cfg, snap) = span("w.snap", || snap(host));
        let shown = game::visible() && !(cfg.hide_paused && game::idle(&snap));
        if cfg.style == logic::style::Style::Scene {
            span("w.scene", || game::scene::draw(event.view, event.draw, &cfg, &snap, shown && cfg.show != game::settings::Where::Hud));
        } else {
            span("w.world", || game::world::draw(event.view, event.draw, &cfg, &snap, shown));
        }
        span("w.sdf_flush", || game::sdf::flush(host, event.draw, event.view.camera.position));
    }
}

/// Count text draws for the perf log (only when `SUNNYLYRICS_PERF` is set).
/// With `SUNNYLYRICS_PERF`, once: the game's own widths of a few Indic and Thai glyphs beside the mod's Unifont table
/// (does this build trim a glyph's blank leading columns, as the Indic layout assumes?).
pub(crate) fn perf_probe_widths(width: impl Fn(&str) -> f32) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !perf::on() || DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    for g in ["\u{092C}", "\u{093E}", "\u{093F}", "\u{0930}", "\u{094D}", "\u{0E01}", "\u{0E34}", "\u{092C}\u{093E}"] {
        eprintln!("sunnylyrics probe: {:?} game {} table {:?}", g, width(g), crate::logic::arabic::metrics(g));
    }
}

/// With `SUNNYLYRICS_PERF`: run `f` and add its time to the named part of the perf log.
pub(crate) fn span<R>(name: &'static str, f: impl FnOnce() -> R) -> R {
    if !perf::spans_on() {
        return f();
    }
    let t = std::time::Instant::now();
    let r = f();
    let ns = t.elapsed().as_nanos() as u64;
    let mut sp = perf::SPANS.lock().unwrap_or_else(|e| e.into_inner());
    match sp.iter_mut().find(|e| e.0 == name) {
        Some(e) => {
            e.1 += ns;
            e.2 += 1;
        }
        None => sp.push((name, ns, 1)),
    }
    r
}

/// Queue a `SUNNYLYRICS_PERF` diagnostic line for the next perf log (kept to 200 lines).
pub(crate) fn perf_line(line: String) {
    let mut l = perf::LINES.lock().unwrap_or_else(|e| e.into_inner());
    if l.len() < 200 {
        l.push(line);
    }
}

/// Whether `SUNNYLYRICS_PERF` timing is on.
pub(crate) fn perf_on() -> bool {
    perf::on()
}

/// Host calls (draws and scopes) made, for the perf log's per-frame count.
pub(crate) fn perf_calls(n: u64) {
    if perf::on() {
        perf::CALLS.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(crate) fn perf_count(n: u64) {
    if perf::on() {
        perf::DRAWS.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        game::register(r);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        perf::time(&perf::TICK, || game::client_tick(host));
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        perf::time(&perf::GUI, || Self::gui(host, event));
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        perf::time(&perf::WORLD, || Self::world(host, event));
    }

    fn music(&self, host: &dyn ClientHost, event: &mut MusicEvent<'_>) {
        game::music(host, event.music, &mut event.volume);
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        if game::panel::is_ours(event.screen) {
            game::panel::init(host, event.screen, event.widgets);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if event.button == 0 && game::panel::is_ours(event.screen) && game::panel::picker_mouse(event.screen) {
            return Flow::Cancel;
        }
        // A click on a panel cat says hello.
        if event.button == 0 && game::panel::is_ours(event.screen) && game::cats::click(event.screen.mouse) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The mouse wheel scrolls the Settings page when its tab is longer than the window.
    fn screen_mouse_scrolled_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if game::panel::is_ours(event.screen) && game::panel::scroll(host, event.screen, event.scroll[1]) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if event.button == 0 && game::panel::is_ours(event.screen) && game::panel::picker_mouse(event.screen) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        if game::panel::is_ours(event.screen) {
            let (cfg, snap) = snap(host);
            game::panel::draw(host, event.draw, event.screen, &snap, &cfg);
        }
    }

    fn client_resources_reloaded(&self, _context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        game::forget_lang();
        game::sdf::forget();
    }

    fn register_render_pipelines(&self, _context: &RegistrationContext, event: &mut RegisterRenderPipelinesEvent<'_>) {
        game::sdf::register_pipelines(event);
    }

    // ---- Listening party (spec 04) ----

    fn server_starting(&self, _host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        game::party::server_starting();
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        game::party::logged_in(host, event.player, event.name);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        game::party::logged_out(host, event.player);
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        game::party::logging_out();
    }

    /// Leaving the game: stop the poller and forget the cache (spec 01 "Cache").
    fn client_stopping(&self, host: &mut dyn ClientHost, _event: &mut ClientStoppingEvent) {
        game::card::release(host);
        engine::shutdown();
    }
}
