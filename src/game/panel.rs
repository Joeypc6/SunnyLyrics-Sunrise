//! The Sunny Lyrics screen (spec 03, revised 2026-11-26 after the user's feedback): one clean window with three
//! pages.
//! - **Now playing**: the song, player controls, line and word timing, lyric tools.
//! - **Listening parties**: the server's parties (join, leave, end, start); the host changes the song, pauses, skips
//!   and moves ±10 s; a member picks their party player (off, Spotify, Kopuz).
//! - **Settings**: every setting, in tabs. The Mods screen's Config button opens this page.
//!
//! Vanilla buttons and fields are mounted in `screen_init_post`; everything else is drawn in the background pass.

use super::settings::{self, Def, Kind, MOD_ID, PAGES, PartyPlayer};
use super::{theme, tr};
use crate::logic::motion;
use crate::engine::{self, Snap, Source, Status};
use crate::logic::party::ToServer;
use crate::platform::{Control, MediaError};
use crate::sunrise::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

// The launcher's Dawn colours (`theme`): light accent, primary, secondary and muted ink.
const C_SUNNY: u32 = 0xFF00_0000 | theme::ACCENT_HI;
const C_WHITE: u32 = 0xFF00_0000 | theme::TEXT;
const C_GREY: u32 = 0xFF00_0000 | theme::MUTED;
const C_DIM: u32 = 0xFFB4_A49B;
// The panel fades in (`motion::master`): its colours go through these.
fn sunny() -> u32 {
    motion::fade(C_SUNNY)
}
fn white() -> u32 {
    motion::fade(C_WHITE)
}
fn grey() -> u32 {
    motion::fade(C_GREY)
}
fn dim() -> u32 {
    motion::fade(C_DIM)
}
const TITLE_H: f32 = 20.0;
const BTN_H: f32 = 20.0;
const GAP: f32 = 4.0;
const PAD: f32 = 8.0;
const ROW_H: f32 = 24.0;

pub fn is_ours(screen: &ScreenView<'_>) -> bool {
    screen.id == "mod" && screen.mod_screen == Some(MOD_ID)
}

// ---- Pages -------------------------------------------------------------------------------------------------------

const MAIN: u8 = 0;
const PARTIES: u8 = 1;
const SETTINGS: u8 = 2;
const PICKER: u8 = 3;

static PAGE: AtomicU8 = AtomicU8::new(MAIN);
static TAB: AtomicU8 = AtomicU8::new(0);
/// The first item (heading or row) of a long settings tab shown: the scroll position.
static FIRST: AtomicU8 = AtomicU8::new(0);
/// The host's song search text, kept across remounts.
static SEARCH: Mutex<String> = Mutex::new(String::new());

/// The panel key opens the Now playing page.
pub fn reset_page() {
    PAGE.store(MAIN, Ordering::Relaxed);
}

/// The Mods screen's Config button opens the Settings page.
pub fn open_settings_page() {
    PAGE.store(SETTINGS, Ordering::Relaxed);
}

fn page() -> u8 {
    PAGE.load(Ordering::Relaxed)
}

fn show_page(host: &mut dyn ClientHost, p: u8) {
    PAGE.store(p, Ordering::Relaxed);
    remount(host);
}

/// Rebuild the screen's buttons. Opening our screen while it is already open keeps the old widgets (seen in the
/// 2026-11-27 test: the Settings and Parties pages kept the main page's buttons), so close it first.
/// Rebuild the open panel's buttons (party news).
pub fn refresh(host: &mut dyn ClientHost) {
    remount(host);
}

fn remount(host: &mut dyn ClientHost) {
    if host.mod_screen() == Some(MOD_ID) {
        host.mod_screen_close(MOD_ID);
    }
    host.mod_screen_open(MOD_ID);
}

// ---- The window --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Win {
    /// The screen's top edge (the cats need room above the window).
    screen_top: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Win {
    /// The content's left edge, width and top.
    fn cx(&self) -> f32 {
        self.x + PAD
    }
    fn cw(&self) -> f32 {
        self.w - 2.0 * PAD
    }
    fn top(&self) -> f32 {
        self.y + TITLE_H + 6.0
    }
    fn foot(&self) -> f32 {
        self.y + self.h - BTN_H - PAD
    }
}

/// A centred window of `body` content height (plus title and footer), always inside the screen.
fn window(screen: &ScreenView<'_>, body: f32) -> Win {
    let [sx, sy, sw, sh] = screen.rect;
    let w = 300.0_f32.min(sw - 8.0).floor();
    let h = (TITLE_H + 6.0 + body + 6.0 + BTN_H + PAD).min(sh - 4.0);
    Win { screen_top: sy, x: (sx + (sw - w) / 2.0).floor(), y: (sy + ((sh - h) / 2.0).max(2.0)).floor(), w, h }
}

/// `n` equal buttons across `w` from `x`.
fn split(x: f32, y: f32, w: f32, n: usize) -> Vec<[f32; 4]> {
    let bw = ((w - GAP * (n as f32 - 1.0)) / n as f32).floor();
    (0..n).map(|i| [x + i as f32 * (bw + GAP), y, bw, BTN_H]).collect()
}

fn button(r: [f32; 4], label: String, f: fn(&mut dyn ClientHost)) -> Button {
    Button::new(r, Text::literal(label), move |_s: &mut ButtonState, host: &mut dyn ClientHost| f(host))
}

fn mmss(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `text` cut with "…" to fit `max` px.
fn fit(d: &dyn DrawContext, text: &str, max: f32) -> String {
    if d.text_width(text) <= max {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && d.text_width(&format!("{t}…")) > max {
        t.pop();
    }
    format!("{}…", t.trim_end())
}

/// Up to two lines of `text` within `max` px (the rest cut with "…").
fn wrap2(d: &dyn DrawContext, text: &str, max: f32) -> Vec<String> {
    wrap_n(d, text, max, 2)
}

/// Up to `n` lines of `text` within `max` px (the rest cut with "…").
fn wrap_n(d: &dyn DrawContext, text: &str, max: f32, n: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    for word in text.split_whitespace() {
        let cur = rows.last_mut().expect("one row");
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if d.text_width(&next) <= max || cur.is_empty() {
            *cur = next;
        } else if rows.len() < n {
            rows.push(word.to_string());
        } else {
            let last = rows.last_mut().expect("n rows");
            *last = fit(d, &format!("{last} {word}…"), max);
            break;
        }
    }
    rows
}

/// The frame: a dark body with a thin edge and the sunny title bar with the page's name.
fn frame(d: &mut dyn DrawContext, win: Win, title: &str) {
    let Win { x, y, w, h, .. } = win;
    // The launcher's look: a sunrise sky under warm glass, an accent title bar.
    d.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], theme::argb(0x1F1A1C, 1.0));
    theme::sky(d, [x, y, w, h], 1.0);
    d.fill([x, y + TITLE_H, w, h - TITLE_H], theme::argb(theme::CARD, 0.9));
    theme::title_bar(d, [x, y, w, TITLE_H]);
    if super::cats::CATS {
        let title_end = x + PAD + d.text_width("♪ Sunny Lyrics");
        super::cats::on_title_bar(d, win.screen_top, [x, y, w, TITLE_H], title_end);
    }
    d.text("♪ Sunny Lyrics", [x + PAD, y + 6.0], white(), true);
    let tw = d.text_width(title);
    d.text(title, [x + w - PAD - tw, y + 6.0], theme::argb(theme::TEXT2, 1.0), false);
    // The footer's hairline.
    d.fill([x + PAD, win.foot() - 5.0, w - 2.0 * PAD, 1.0], theme::argb(theme::STROKE, 0.18));
}

/// A section heading: small sunny caps with a hairline under it.
fn heading(d: &mut dyn DrawContext, at: [f32; 2], w: f32, text: &str) {
    d.text_scaled(&text.to_uppercase(), [at[0], at[1]], 0.75, sunny(), false);
    d.fill([at[0], at[1] + 8.0, w, 1.0], theme::argb(theme::STROKE, 0.2));
}

/// Previous, −10 s, play/pause, +10 s, next across `w`.
fn controls(widgets: &mut dyn ScreenWidgets, x: f32, y: f32, w: f32, active: bool) {
    let r = split(x, y, w, 5);
    let items: [(&str, &str, fn(&mut dyn ClientHost)); 5] = [
        ("sunnylyrics.panel.previous", "◀◀", |h| super::player_control(h, Control::Previous)),
        ("sunnylyrics.panel.back10", "−10 s", |h| super::player_control(h, Control::SeekBy(-10_000))),
        ("sunnylyrics.panel.play_pause", "▶ ❚❚", |h| super::player_control(h, Control::PlayPause)),
        ("sunnylyrics.panel.ahead10", "+10 s", |h| super::player_control(h, Control::SeekBy(10_000))),
        ("sunnylyrics.panel.next", "▶▶", |h| super::player_control(h, Control::Next)),
    ];
    for (rect, (k, en, f)) in r.into_iter().zip(items) {
        widgets.add_button(button(rect, tr(k, en), f).active(active));
    }
}

/// The party's controls (host or co-host): like `controls`, through `party::control`.
fn party_controls(widgets: &mut dyn ScreenWidgets, x: f32, y: f32, w: f32) {
    use crate::logic::party::PartyControl as P;
    let r = split(x, y, w, 5);
    let items: [(&str, &str, fn(&mut dyn ClientHost)); 5] = [
        ("sunnylyrics.panel.previous", "◀◀", |h| super::party::control(h, P::Previous)),
        ("sunnylyrics.panel.back10", "−10 s", |h| super::party::control(h, P::SeekBy(-10_000))),
        ("sunnylyrics.panel.play_pause", "▶ ❚❚", |h| super::party::control(h, P::PlayPause)),
        ("sunnylyrics.panel.ahead10", "+10 s", |h| super::party::control(h, P::SeekBy(10_000))),
        ("sunnylyrics.panel.next", "▶▶", |h| super::party::control(h, P::Next)),
    ];
    for (rect, (k, en, f)) in r.into_iter().zip(items) {
        widgets.add_button(button(rect, tr(k, en), f));
    }
}

fn toggle_label() -> String {
    if super::visible() { tr("sunnylyrics.panel.hide", "Hide lyrics") } else { tr("sunnylyrics.panel.show", "Show lyrics") }
}

// ---- Mount -------------------------------------------------------------------------------------------------------

pub fn init(host: &dyn ClientHost, screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    match page() {
        PARTIES => init_parties(host, screen, widgets),
        SETTINGS => init_settings(host, screen, widgets),
        PICKER => init_picker(screen, widgets),
        _ => init_main(host, screen, widgets),
    }
}

/// The screen's fade-in and when it was last drawn (a gap means it was closed and opened again, not remounted).
static OPEN: Mutex<(motion::Fade, i64)> = Mutex::new((motion::Fade::new(), 0));
/// A longer gap than this between two draws is a new opening (a remount takes a frame or two).
const REOPEN_MS: i64 = 200;

/// The panel's alpha for this frame: 0 -> 1 over [`motion::PANEL_IN_MS`] after it opens.
fn open_alpha(cfg: &settings::Cfg) -> f32 {
    let now = crate::platform::now_ms();
    let mut st = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if now - st.1 > REOPEN_MS {
        st.0.restart(0.0, now);
    }
    st.1 = now;
    st.0.step(now, true, motion::PANEL_IN_MS, motion::PANEL_IN_MS, cfg.reduce_motion)
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>, snap: &Snap, cfg: &settings::Cfg) {
    motion::set_master(open_alpha(cfg));
    draw_page(host, d, screen, snap, cfg);
    motion::set_master(1.0);
}

fn draw_page(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>, snap: &Snap, cfg: &settings::Cfg) {
    match page() {
        PARTIES => draw_parties(host, d, screen, snap, cfg),
        SETTINGS => draw_settings(host, d, screen, snap, cfg),
        PICKER => draw_picker(d, screen),
        _ => draw_main(host, d, screen, snap, cfg),
    }
}

// ---- Now playing -------------------------------------------------------------------------------------------------

const MAIN_BODY: f32 = 202.0;

/// The timing rows: (label key, English, nudge buttons). Line timing is this song's nudge; word timing is the
/// setting (every song).
fn timing_buttons(widgets: &mut dyn ScreenWidgets, win: Win, y: f32, word: bool) {
    let bw = 30.0;
    let x0 = win.cx() + win.cw() - 5.0 * bw - 4.0 * GAP;
    let steps: [(&str, i64); 4] = [("−50", -50), ("−10", -10), ("+10", 10), ("+50", 50)];
    for (i, (label, ms)) in steps.into_iter().enumerate() {
        let r = [x0 + i as f32 * (bw + GAP), y, bw, BTN_H];
        widgets.add_button(Button::new(r, Text::literal(label), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
            if word {
                if let Some(d) = settings::def("word_offset") {
                    settings::step(h, d, ms as f64 / 10.0);
                }
            } else {
                engine::nudge(ms);
            }
        }));
    }
    let r = [x0 + 4.0 * (bw + GAP), y, bw, BTN_H];
    widgets.add_button(Button::new(r, Text::literal("0"), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
        if word {
            if let Some(d) = settings::def("word_offset") {
                settings::reset(h, d);
            }
        } else {
            engine::nudge(0);
        }
    }));
}

fn init_main(host: &dyn ClientHost, screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    let win = window(screen, MAIN_BODY);
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    controls(widgets, x, t + 54.0, w, true);
    timing_buttons(widgets, win, t + 104.0, false);
    timing_buttons(widgets, win, t + 128.0, true);
    let r = split(x, t + 154.0, w, 3);
    widgets.add_button(button(r[0], tr("sunnylyrics.panel.reload_short", "Reload files"), |h| engine::reload(&settings::read(&*h).engine)));
    widgets.add_button(button(r[1], tr("sunnylyrics.panel.clear", "Clear cache"), |h| engine::clear_cache(&settings::read(&*h).engine)));
    widgets.add_button(button(r[2], tr("sunnylyrics.panel.folder_short", "Lyrics folder"), |h| crate::platform::open_folder(&settings::lyrics_dir(&*h))));
    // Placement: one click to the next way of showing the lyrics (Ahead, Sky, HUD).
    widgets.add_button(Button::new([x, t + 178.0, w, BTN_H], Text::literal(placement_label(settings::preset_now(host))), |s: &mut ButtonState, h: &mut dyn ClientHost| {
        settings::next_preset(h);
        s.message = Text::literal(placement_label(settings::preset_now(&*h)));
    }));
    let f = split(x, win.foot(), w, 4);
    widgets.add_button(button(f[0], tr("sunnylyrics.panel.parties_button", "Parties…"), |h| show_page(h, PARTIES)));
    widgets.add_button(button(f[1], tr("sunnylyrics.panel.settings_button", "Settings…"), |h| show_page(h, SETTINGS)));
    widgets.add_button(Button::new(f[2], Text::literal(toggle_label()), |s: &mut ButtonState, _h: &mut dyn ClientHost| {
        super::set_visible(!super::visible());
        s.message = Text::literal(toggle_label());
    }));
    widgets.add_button(button(f[3], tr("gui.done", "Done"), |h| h.mod_screen_close(MOD_ID)));
}

/// "Placement: Ahead" (`None`: the settings match no preset, as with Both).
fn placement_label(now: Option<usize>) -> String {
    let name = match now {
        Some(i) => {
            let (k, en) = settings::PRESETS[i.min(settings::PRESETS.len() - 1)].name;
            tr(k, en)
        }
        None => tr("sunnylyrics.preset.mixed", "HUD and world"),
    };
    tr("sunnylyrics.panel.placement", "Placement: %s").replace("%s", &name)
}

fn draw_main(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>, snap: &Snap, cfg: &settings::Cfg) {
    let win = window(screen, MAIN_BODY);
    frame(d, win, &tr("sunnylyrics.panel.page_now", "Now playing"));
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    heading(d, [x, t], w, &tr("sunnylyrics.panel.now_playing", "Now playing"));
    match &snap.song {
        Some(song) => {
            let since = snap.song_age;
            let title_w = d.text_width(&song.title);
            super::hud::marquee(d, [x, t + 11.0, w, 10.0], title_w, since, &mut |d, tx| d.text(&song.title, [tx, t + 12.0], sunny(), true));
            let by_line = match (song.artist.is_empty(), song.album.is_empty()) {
                (false, false) => format!("{} — {}", song.artist, song.album),
                (false, true) => song.artist.clone(),
                (true, false) => song.album.clone(),
                (true, true) => String::new(),
            };
            let by_w = d.text_width(&by_line);
            super::hud::marquee(d, [x, t + 22.0, w, 10.0], by_w, since, &mut |d, tx| d.text(&by_line, [tx, t + 23.0], white(), true));
            let time = if song.duration_ms > 0 { format!("{} / {}", mmss(snap.position), mmss(song.duration_ms)) } else { mmss(snap.position) };
            let time = if snap.playing { time } else { format!("❚❚ {time}") };
            let tw = d.text_width(&time);
            d.text(&time, [x + w - tw, t + 34.0], grey(), false);
            let (name, colour) = match &snap.party {
                Some(p) if p.follows() => (tr("sunnylyrics.panel.party_from", "Party: %s").replace("%s", &p.host), sunny() & 0xFF_FFFF),
                _ => crate::logic::apps::app_label(&song.app),
            };
            d.fill([x, t + 35.0, 5.0, 5.0], 0xFF00_0000 | colour);
            d.text(&fit(&*d, &name, w - tw - 16.0), [x + 8.0, t + 34.0], grey(), false);
            d.fill([x, t + 46.0, w, 3.0], theme::argb(0x4E4445, 1.0));
            if song.duration_ms > 0 {
                let f = (snap.position as f32 / song.duration_ms as f32).clamp(0.0, 1.0);
                d.fill([x, t + 46.0, w * f, 3.0], sunny());
            }
        }
        None => {
            let (head, hint) = match &snap.status {
                Status::NoSong(MediaError::Unsupported(why)) => (tr("sunnylyrics.panel.unsupported", "Can't see your music player"), why.to_string()),
                _ => (tr("sunnylyrics.panel.nothing", "Nothing is playing"), tr("sunnylyrics.panel.nothing_hint", "Play a song in Spotify, Kopuz, a browser or any player.")),
            };
            d.text(&fit(&*d, &head, w), [x, t + 12.0], white(), true);
            for (i, line) in wrap2(&*d, &hint, w).iter().enumerate() {
                d.text(line, [x, t + 24.0 + i as f32 * 10.0], grey(), false);
            }
        }
    }
    heading(d, [x, t + 80.0], w, &tr("sunnylyrics.panel.lyrics_sync", "Lyrics & sync"));
    d.text(&fit(&*d, &source_text(snap), w), [x, t + 92.0], white(), true);
    // The timing rows' labels and values.
    let label_w = w - 5.0 * 30.0 - 4.0 * GAP - 6.0;
    let line = tr("sunnylyrics.panel.line_timing", "Line timing");
    let mut line_v = format!("{:+} ms", snap.nudge);
    if cfg.engine.offset_ms != 0 {
        line_v.push_str(&format!(" ({:+})", cfg.engine.offset_ms));
    }
    timing_label(d, [x, t + 104.0], label_w, &line, &line_v);
    let word_v = format!("{:+} ms", cfg.word_offset);
    timing_label(d, [x, t + 128.0], label_w, &tr("sunnylyrics.panel.word_timing", "Word timing"), &word_v);
    let _ = host;
}

fn timing_label(d: &mut dyn DrawContext, [x, y]: [f32; 2], w: f32, label: &str, value: &str) {
    d.text(&fit(&*d, label, w), [x, y + 2.0], white(), true);
    d.text_scaled(value, [x, y + 12.0], 0.75, grey(), false);
}

fn source_text(snap: &Snap) -> String {
    match &snap.status {
        Status::Ready(t) => {
            let what = match (&t.source, t.estimated) {
                (Source::Local(name), _) => tr("sunnylyrics.panel.src_local", "Local file: %s").replace("%s", name),
                (Source::Lrclib, false) => tr("sunnylyrics.panel.src_synced", "LRCLIB (synced)"),
                (Source::Lrclib, true) => tr("sunnylyrics.panel.src_plain", "LRCLIB (plain, estimated timing)"),
                (Source::Kopuz, false) => tr("sunnylyrics.panel.src_kopuz", "Kopuz (synced)"),
                (Source::Kopuz, true) => tr("sunnylyrics.panel.src_kopuz_plain", "Kopuz (plain, estimated timing)"),
            };
            format!("{what} · {}", tr("sunnylyrics.panel.lines", "%s lines").replace("%s", &t.lines.len().to_string()))
        }
        Status::Searching => tr("sunnylyrics.panel.searching", "Looking up…"),
        Status::Instrumental => tr("sunnylyrics.panel.instrumental", "Instrumental"),
        Status::NotFound => tr("sunnylyrics.panel.not_found", "No lyrics found"),
        Status::PlainHidden => tr("sunnylyrics.panel.plain_hidden", "Only plain lyrics (hidden by settings)"),
        Status::Offline { tries } => tr("sunnylyrics.panel.offline", "Offline (try %s of 3)").replace("%s", &tries.to_string()),
        Status::OnlineOff => tr("sunnylyrics.panel.online_off", "Online lookups are off"),
        Status::NoSong(_) => "—".into(),
    }
}

// ---- Listening parties -------------------------------------------------------------------------------------------

/// Our part in party `host_name`: 2 hosting, 1 listening, 0 none.
fn my_part(snap: &Snap, host_name: &str) -> u8 {
    match &snap.party {
        Some(p) if p.host == host_name => {
            if p.is_host {
                2
            } else {
                1
            }
        }
        _ => 0,
    }
}

/// The parties page's shape: (window, list rows shown, section height under the list).
fn parties_win(screen: &ScreenView<'_>, snap: &Snap) -> (Win, usize, f32) {
    // Under the list: the host's controls (heading, search, buttons, status) or a member's player (heading,
    // two buttons, status), or nothing.
    let section = match &snap.party {
        Some(p) if p.is_host => 14.0 + 24.0 + 24.0 + 12.0 + member_rows(p) as f32 * ROW_H,
        Some(p) if p.offered() => 0.0,
        Some(p) if p.co_host => 14.0 + 24.0 + 24.0 + 24.0 + 12.0,
        Some(_) => 14.0 + 24.0 + 12.0,
        None => 0.0,
    };
    let fixed = 14.0 + section + 4.0;
    let room = screen.rect[3] - 4.0 - (TITLE_H + 6.0 + 6.0 + BTN_H + PAD) - fixed;
    let rows = ((room / ROW_H).floor() as usize).clamp(1, 6);
    let shown = snap.parties.len().clamp(1, rows);
    (window(screen, 14.0 + shown as f32 * ROW_H + 4.0 + section), rows, section)
}

/// Members listed under the host's controls (with Co-host and Make host buttons).
fn member_rows(p: &engine::PartyClient) -> usize {
    p.member_list.len().min(3)
}

/// The host's own player plays `q`: Spotify when the host plays Spotify and has it connected, else Kopuz.
pub fn play_for_party(q: String) {
    let snap = engine::snap(0);
    let on_spotify = snap.song.as_ref().is_some_and(|s| s.app.to_ascii_lowercase().contains("spotify"));
    if on_spotify && crate::spotify::view().connected {
        crate::spotify::play_search(q);
    } else {
        crate::kopuz::play_search(q);
    }
}

fn search_submit(text: &str, h: &mut dyn ClientHost) {
    let q = text.trim().to_string();
    if q.is_empty() {
        return;
    }
    *SEARCH.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
    super::party::control(h, crate::logic::party::PartyControl::Play(q));
    let _ = h.set_overlay_message(Text::literal(tr("sunnylyrics.party.searching", "Looking for that song…")), false);
    remount(h);
}

fn init_parties(host: &dyn ClientHost, screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    let snap = engine::snap(0);
    let (win, rows, _) = parties_win(screen, &snap);
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    let ok = super::party::server_has_party(host);
    let bw = 56.0;
    for (i, p) in snap.parties.iter().take(rows).enumerate() {
        let r = [x + w - bw, t + 14.0 + i as f32 * ROW_H, bw, BTN_H];
        let (label, msg) = match my_part(&snap, &p.host_name) {
            2 => (tr("sunnylyrics.panel.party_end_short", "End"), ToServer::End),
            1 => (tr("sunnylyrics.panel.party_leave", "Leave"), ToServer::Leave),
            _ => (tr("sunnylyrics.panel.party_join_short", "Join"), ToServer::Join(p.host)),
        };
        widgets.add_button(Button::new(r, Text::literal(label), move |_s: &mut ButtonState, h: &mut dyn ClientHost| super::party::send(h, msg.clone())).active(ok));
    }
    let shown = snap.parties.len().clamp(1, rows);
    let sy = t + 14.0 + shown as f32 * ROW_H + 4.0;
    match &snap.party {
        Some(p) if p.is_host => {
            let value = SEARCH.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let field = TextField::new([x + 1.0, sy + 14.0, w - 2.0, BTN_H], 120)
                .value(value)
                .hint(Text::literal(tr("sunnylyrics.party.search_hint", "Change song: type a name and press Enter")))
                .on_change(|text: &str, _h: &mut dyn ClientHost| *SEARCH.lock().unwrap_or_else(|e| e.into_inner()) = text.to_string())
                .on_submit(search_submit);
            widgets.add_text_field(field);
            party_controls(widgets, x, sy + 38.0, w);
            // Members: let one control the music too, or hand the party over.
            let bw2 = 62.0;
            for (i, (id, _name, co)) in p.member_list.iter().take(member_rows(p)).enumerate() {
                let ry = sy + 62.0 + 12.0 + i as f32 * ROW_H;
                let (id, co) = (*id, *co);
                let label = if co { tr("sunnylyrics.party.co_host_remove", "Co-host ✓") } else { tr("sunnylyrics.party.co_host_add", "Co-host") };
                widgets.add_button(Button::new([x + w - 2.0 * bw2 - GAP, ry, bw2, BTN_H], Text::literal(label), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                    super::party::send(h, ToServer::SetCoHost(id, !co))
                }));
                widgets.add_button(Button::new([x + w - bw2, ry, bw2, BTN_H], Text::literal(tr("sunnylyrics.party.make_host", "Make host")), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                    super::party::send(h, ToServer::Handover(id))
                }));
            }
        }
        Some(p) if p.offered() => {}
        Some(p) if p.co_host => {
            let value = SEARCH.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let field = TextField::new([x + 1.0, sy + 14.0, w - 2.0, BTN_H], 120)
                .value(value)
                .hint(Text::literal(tr("sunnylyrics.party.search_hint_co", "Change the party's song: type a name, Enter")))
                .on_change(|text: &str, _h: &mut dyn ClientHost| *SEARCH.lock().unwrap_or_else(|e| e.into_inner()) = text.to_string())
                .on_submit(search_submit);
            widgets.add_text_field(field);
            party_controls(widgets, x, sy + 38.0, w);
            let cfg = settings::read(host);
            let r = split(x, sy + 62.0, w, 2);
            widgets.add_button(Button::new(r[0], Text::literal(player_label(cfg.party_player)), |s: &mut ButtonState, h: &mut dyn ClientHost| {
                if let Some(d) = settings::def("party_player") {
                    settings::cycle(h, d);
                }
                s.message = Text::literal(player_label(settings::read(&*h).party_player));
                remount(h);
            }));
            widgets.add_button(player_action(r[1], cfg.party_player));
        }
        Some(_) => {
            let cfg = settings::read(host);
            let r = split(x, sy + 14.0, w, 2);
            widgets.add_button(Button::new(r[0], Text::literal(player_label(cfg.party_player)), |s: &mut ButtonState, h: &mut dyn ClientHost| {
                if let Some(d) = settings::def("party_player") {
                    settings::cycle(h, d);
                }
                s.message = Text::literal(player_label(settings::read(&*h).party_player));
                remount(h);
            }));
            widgets.add_button(player_action(r[1], cfg.party_player));
        }
        None => {}
    }
    let f = split(x, win.foot(), w, 3);
    let in_party = snap.party.is_some();
    let wide = [f[0][0], f[0][1], f[0][2] + GAP + f[1][2], BTN_H];
    let start = if engine::host_offer() {
        button(wide, tr("sunnylyrics.party.accept_host", "Accept hosting"), |h| super::party::accept_hosting(h))
    } else {
        button(wide, tr("sunnylyrics.panel.party_start", "Start your own party"), |h| super::party::send(h, ToServer::Start)).active(!in_party)
    };
    if ok {
        widgets.add_button(start);
    } else {
        widgets.add_button(Button::inactive(wide, Text::literal(tr("sunnylyrics.panel.party_unavailable", "Needs the mod on the server"))));
    }
    widgets.add_button(button(f[2], tr("gui.back", "Back"), |h| show_page(h, MAIN)));
}

fn player_label(p: PartyPlayer) -> String {
    let name = match p {
        PartyPlayer::Off => tr("sunnylyrics.option.player_off", "Off"),
        PartyPlayer::Spotify => tr("sunnylyrics.option.player_spotify", "Spotify"),
        PartyPlayer::Kopuz => tr("sunnylyrics.option.player_kopuz", "Kopuz"),
    };
    tr("sunnylyrics.panel.player_button", "Play on: %s").replace("%s", &name)
}

/// The second member button: Spotify set-up / connect / resume, or Kopuz's hint.
fn player_action(r: [f32; 4], p: PartyPlayer) -> Button {
    match p {
        PartyPlayer::Spotify => {
            crate::spotify::reload_client_id();
            let sp = crate::spotify::view();
            if !sp.configured {
                button(r, tr("sunnylyrics.spotify.set_up", "Set up Spotify…"), |_| crate::spotify::open_setup())
            } else if sp.login == crate::spotify::Login::Waiting {
                Button::inactive(r, Text::literal(tr("sunnylyrics.spotify.waiting", "Waiting for the browser…")))
            } else if sp.connected && sp.skipped {
                button(r, tr("sunnylyrics.spotify.resume", "Resume party song"), |_| crate::spotify::resume())
            } else if sp.connected {
                button(r, tr("sunnylyrics.spotify.disconnect", "Disconnect Spotify"), |_| crate::spotify::disconnect())
            } else {
                button(r, tr("sunnylyrics.spotify.connect", "Connect Spotify"), |_| crate::spotify::connect())
            }
        }
        PartyPlayer::Kopuz => button(r, tr("sunnylyrics.kopuz.get", "Get Kopuz…"), |_| crate::platform::open_url("https://kopuz.moe/")),
        PartyPlayer::Off => Button::inactive(r, Text::literal(tr("sunnylyrics.panel.player_off_hint", "Lyrics only"))),
    }
}

fn draw_parties(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>, snap: &Snap, cfg: &settings::Cfg) {
    let (win, rows, _) = parties_win(screen, snap);
    frame(d, win, &tr("sunnylyrics.panel.page_parties", "Listening parties"));
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    let n = snap.parties.len();
    let count = match n {
        0 => tr("sunnylyrics.panel.party_none", "No parties yet"),
        1 => tr("sunnylyrics.panel.parties_one", "1 party on this server"),
        _ => tr("sunnylyrics.panel.parties_n", "%s parties on this server").replace("%s", &n.to_string()),
    };
    heading(d, [x, t], w, &count);
    if n == 0 {
        d.text(&fit(&*d, &tr("sunnylyrics.panel.parties_empty", "Start one below: everyone who joins hears your song."), w), [x, t + 20.0], grey(), false);
    }
    let text_w = w - 56.0 - 8.0;
    for (i, p) in snap.parties.iter().take(rows).enumerate() {
        let ry = t + 14.0 + i as f32 * ROW_H;
        let mine = my_part(snap, &p.host_name) > 0;
        if mine {
            d.fill([x - 4.0, ry - 2.0, w + 8.0, ROW_H], theme::argb(theme::ACCENT, 0.3));
        }
        // Listeners besides the host (the server counts the host too), as "Your party · n listening" does.
        let others = p.listeners.saturating_sub(1);
        let listening = if others == 1 { tr("sunnylyrics.panel.listening_one", "1 listening") } else { tr("sunnylyrics.panel.listening_n", "%s listening").replace("%s", &others.to_string()) };
        d.text(&fit(&*d, &format!("{} · {listening}", p.host_name), text_w), [x, ry + 1.0], if mine { sunny() } else { white() }, true);
        let song = if p.title.is_empty() {
            tr("sunnylyrics.panel.party_quiet", "Nothing playing")
        } else {
            let pause = if p.playing { "♪ " } else { "❚❚ " };
            if p.artist.is_empty() { format!("{pause}{}", p.title) } else { format!("{pause}{} — {}", p.title, p.artist) }
        };
        d.text(&fit(&*d, &song, text_w), [x, ry + 11.0], grey(), false);
    }
    if n > rows {
        let more = tr("sunnylyrics.panel.parties_more", "+%s more").replace("%s", &(n - rows).to_string());
        let mw = d.text_width(&more);
        d.text(&more, [x + w - mw, t], grey(), false);
    }
    let shown = n.clamp(1, rows);
    let sy = t + 14.0 + shown as f32 * ROW_H + 4.0;
    let status = |d: &mut dyn DrawContext, y: f32| {
        let msg = crate::kopuz::message().map(|(k, en)| tr(k, en)).or_else(|| crate::spotify::view().message.map(|(k, en)| tr(&k, &en)));
        if let Some(m) = msg {
            d.text(&fit(&*d, &m, w), [x, y], grey(), false);
        }
    };
    match &snap.party {
        Some(p) if p.is_host => {
            heading(d, [x, sy], w, &tr("sunnylyrics.panel.host_controls", "Your party · %s listening").replace("%s", &p.member_list.len().to_string()));
            status(d, sy + 62.0);
            for (i, (_, name, co)) in p.member_list.iter().take(member_rows(p)).enumerate() {
                let ry = sy + 62.0 + 12.0 + i as f32 * ROW_H;
                let label = if *co { format!("{name} · {}", tr("sunnylyrics.party.co_host", "co-host")) } else { name.clone() };
                d.text(&fit(&*d, &label, w - 2.0 * 62.0 - 10.0), [x, ry + 6.0], white(), true);
            }
            if p.member_list.len() > member_rows(p) {
                let more = tr("sunnylyrics.panel.parties_more", "+%s more").replace("%s", &(p.member_list.len() - member_rows(p)).to_string());
                d.text(&more, [x, sy + 62.0 + 12.0 + member_rows(p) as f32 * ROW_H], grey(), false);
            }
        }
        Some(p) if p.offered() => {}
        Some(p) if p.co_host => {
            heading(d, [x, sy], w, &tr("sunnylyrics.panel.co_host_heading", "Co-hosting with %s").replace("%s", &p.host));
            status(d, sy + 86.0);
        }
        Some(p) => {
            heading(d, [x, sy], w, &tr("sunnylyrics.panel.member_heading", "Listening with %s").replace("%s", &p.host));
            let hint = match cfg.party_player {
                PartyPlayer::Off => tr("sunnylyrics.panel.member_off", "Lyrics follow the host. Pick a player to hear the song too."),
                PartyPlayer::Spotify => tr("sunnylyrics.panel.member_spotify", "Your Spotify plays the host's song."),
                PartyPlayer::Kopuz => tr("sunnylyrics.panel.member_kopuz", "Kopuz plays the host's song when it can find it."),
            };
            let msg = crate::kopuz::message().map(|(k, en)| tr(k, en));
            d.text(&fit(&*d, &msg.unwrap_or(hint), w), [x, sy + 38.0], grey(), false);
        }
        None => {}
    }
    let _ = host;
}

// ---- Settings ----------------------------------------------------------------------------------------------------

/// The live preview's height (2026-12-06: "UI to show the effect"), when the screen has room for it.
const PREVIEW_H: f32 = 60.0;

/// Room under the tabs for rows and the preview.
fn settings_room(screen: &ScreenView<'_>) -> f32 {
    screen.rect[3] - 4.0 - (TITLE_H + 6.0 + 6.0 + BTN_H + PAD) - 24.0 - 22.0
}

/// The preview's height on this screen: shown when at least four rows still fit beside it.
fn preview_h(screen: &ScreenView<'_>) -> f32 {
    if (settings_room(screen) - PREVIEW_H - 6.0) / motion::ROW_H >= 4.0 { PREVIEW_H } else { 0.0 }
}

/// Height of the rows area under the tabs: the room, less the preview.
fn rows_room(screen: &ScreenView<'_>) -> f32 {
    (settings_room(screen) - if preview_h(screen) > 0.0 { preview_h(screen) + 6.0 } else { 0.0 }).max(3.0 * motion::ROW_H)
}

/// One line of a settings tab: a section heading or a setting's row.
#[derive(Clone, Copy)]
enum Item {
    Head((&'static str, &'static str)),
    Row(&'static Def),
}

fn is_head(i: &Item) -> bool {
    matches!(i, Item::Head(_))
}

/// The lines of `page`: its settings (only those that do something with the others as they are, when `cfg` is given)
/// under a heading each time the section changes.
fn items_for(page: settings::Page, cfg: Option<&settings::Cfg>) -> Vec<Item> {
    let mut v = Vec::new();
    let mut last = None;
    for d in settings::DEFS.iter().filter(|d| d.page == page && cfg.is_none_or(|c| settings::applies(c, d.key))) {
        let sec = settings::section(d.key);
        if last != Some(sec.0) {
            v.push(Item::Head(sec));
            last = Some(sec.0);
        }
        v.push(Item::Row(d));
    }
    v
}

fn tab_page() -> settings::Page {
    PAGES[(TAB.load(Ordering::Relaxed) as usize).min(PAGES.len() - 1)].0
}

fn tab_defs() -> Vec<&'static Def> {
    let tab = tab_page();
    settings::DEFS.iter().filter(|d| d.page == tab).collect()
}

/// What the Settings page shows now: this tab's lines from the scroll position, as many as fit.
struct Lay {
    items: Vec<Item>,
    first: usize,
    n: usize,
    max_first: usize,
    room: f32,
}

impl Lay {
    /// The shown lines with their top, relative to the rows area.
    fn visible(&self) -> impl Iterator<Item = (Item, f32)> + '_ {
        let mut y = 0.0;
        self.items[self.first..self.first + self.n].iter().map(move |it| {
            let at = (*it, y);
            y += motion::item_h(is_head(it));
            at
        })
    }
    fn scrolls(&self) -> bool {
        self.max_first > 0
    }
}

fn layout(screen: &ScreenView<'_>, cfg: &settings::Cfg) -> Lay {
    let items = if on_presets() { Vec::new() } else { items_for(tab_page(), Some(cfg)) };
    let heads: Vec<bool> = items.iter().map(is_head).collect();
    let room = rows_room(screen);
    let max_first = motion::max_first(&heads, room);
    let first = (FIRST.load(Ordering::Relaxed) as usize).min(max_first);
    let n = motion::fit_count(&heads, first, room);
    Lay { items, first, n, max_first, room }
}

/// The mouse wheel over the Settings page: scroll its lines. True when the page took it.
pub fn scroll(host: &mut dyn ClientHost, screen: &ScreenView<'_>, dy: f64) -> bool {
    if page() != SETTINGS || on_presets() || dy == 0.0 {
        return false;
    }
    let lay = layout(screen, &settings::cached(&*host));
    if !lay.scrolls() {
        return true;
    }
    let heads: Vec<bool> = lay.items.iter().map(is_head).collect();
    let to = motion::scrolled(&heads, lay.room, lay.first, if dy > 0.0 { -1 } else { 1 });
    if to != lay.first {
        FIRST.store(to as u8, Ordering::Relaxed);
        set_drop(None);
        remount(host);
    }
    true
}

fn settings_win(screen: &ScreenView<'_>) -> Win {
    let most = PAGES.iter().map(|p| motion::total_h(&items_for(p.0, None).iter().map(is_head).collect::<Vec<_>>())).fold(0.0_f32, f32::max);
    let rows = most.min(rows_room(screen));
    let preview = preview_h(screen);
    window(screen, 24.0 + rows + 22.0 + if preview > 0.0 { preview + 6.0 } else { 0.0 })
}

const CTRL_W: f32 = 132.0;
/// A dropdown option's height.
const OPT_H: f32 = 15.0;

// The setting controls (2026-12-06: "lose the button swap thing ... choose one of"): a sliding switch for on/off, a
// segmented picker for two or three short options, a dropdown list for longer ones. They are drawn in the panel's own
// look; the mounted buttons under them are clear and only take the clicks.

/// The open dropdown: the choice setting whose options are listed under its field.
static DROP: Mutex<Option<&'static str>> = Mutex::new(None);
/// The last change of a switch or segmented picker (setting, the option before, when), for the slide.
static MOVED: Mutex<Option<(&'static str, usize, i64)>> = Mutex::new(None);
const SLIDE_MS: f32 = 160.0;

fn drop_open() -> Option<&'static str> {
    *DROP.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_drop(v: Option<&'static str>) {
    *DROP.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

fn moved(key: &'static str, from: usize) {
    *MOVED.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, from, crate::platform::now_ms()));
}

/// Where a switch knob or picker highlight is between option `from` and `to` (0..1 of the way), for `key`.
fn slide(key: &str) -> Option<(usize, f32)> {
    let (k, from, at) = (*MOVED.lock().unwrap_or_else(|e| e.into_inner()))?;
    let t = (crate::platform::now_ms() - at) as f32 / SLIDE_MS;
    (k == key && t < 1.0).then(|| (from, crate::logic::ease_out(t.max(0.0))))
}

/// A clear button: the control is drawn by the panel, this only takes the click.
fn hit(r: [f32; 4], f: impl FnMut(&mut ButtonState, &mut dyn ClientHost) + Send + 'static) -> Button {
    Button::new(r, Text::literal(String::new()), f).sprites(ButtonSprites::new("sunnylyrics:clear"))
}

fn choice_count(d: &Def) -> usize {
    match d.kind {
        Kind::Choice(opts, _) => opts.len(),
        _ => 0,
    }
}

/// Two or three short options show side by side; more (or longer) ones open a list.
fn segmented(d: &Def) -> bool {
    match d.kind {
        Kind::Choice(opts, _) => opts.len() <= 3 && opts.iter().all(|o| tr(o.0, o.1).chars().count() <= 7),
        _ => false,
    }
}

/// The segments of a picker in the control column of a row at `y`.
fn segments(cx: f32, y: f32, n: usize) -> Vec<[f32; 4]> {
    let sw = (CTRL_W / n as f32).floor();
    (0..n).map(|i| [cx + i as f32 * sw, y, if i + 1 == n { CTRL_W - sw * i as f32 } else { sw }, BTN_H]).collect()
}

/// A dropdown's option rows for its field: below it, or above when the window has no room below.
/// More than eight options go in two columns (the second to the left of the field).
fn drop_rects(win: Win, field: [f32; 4], n: usize) -> Vec<[f32; 4]> {
    // The list stays between the tabs and the footer buttons (2026-12-06 shot: at GUI scale 5 it opened up over the
    // tabs, which draw on top of it): more columns when it is short of room, lower rows only as a last resort.
    let (top, bottom) = (win.top() + 23.0, win.foot() - 6.0);
    let room = (bottom - top).max(OPT_H + 4.0);
    let width = win.cw();
    let max_cols = ((width + 2.0) / 62.0).floor().max(1.0) as usize;
    let below = field[1] + BTN_H + 1.0;
    let list_h = |cols: usize| n.div_ceil(cols) as f32 * OPT_H + 4.0;
    // Fewest columns that open it below or above its field; else the fewest that fit at all, over the field.
    let base = if n > 8 { 2 } else { 1 }.min(max_cols);
    let clear = (base..=max_cols).find(|&c| below + list_h(c) <= bottom || field[1] - 1.0 - list_h(c) >= top);
    let cols = clear.unwrap_or_else(|| (base..=max_cols).find(|&c| list_h(c) <= room).unwrap_or(max_cols));
    let per = n.div_ceil(cols);
    let oh = OPT_H.min(((room - 4.0) / per as f32).floor()).max(9.0);
    let h = per as f32 * oh + 4.0;
    let cw = (field[2] - 4.0).min(((width + 2.0) / cols as f32).floor() - 2.0);
    let above = field[1] - 1.0 - h;
    let y0 = if below + h <= bottom {
        below
    } else if above >= top {
        above
    } else {
        (bottom - h).max(top)
    };
    let right = field[0] + field[2] - 2.0;
    (0..n).map(|i| [right - (cols - i / per) as f32 * (cw + 2.0) + 2.0, y0 + 2.0 + (i % per) as f32 * oh, cw, oh]).collect()
}

/// The control column's rect for a row whose top is `y` below the rows area's top.
fn row_field(win: Win, y: f32) -> [f32; 4] {
    [win.cx() + win.cw() - CTRL_W, win.top() + 26.0 + y, CTRL_W, BTN_H]
}

// ---- Look presets (the Presets tab) ----

fn on_presets() -> bool {
    PAGES.get(TAB.load(Ordering::Relaxed) as usize).is_some_and(|p| p.0 == settings::Page::Presets)
}

/// The preset tiles: two columns between the tabs and the preview.
fn look_tiles(screen: &ScreenView<'_>, win: Win) -> Vec<[f32; 4]> {
    let ph = preview_h(screen);
    let top = win.top() + 26.0;
    let bottom = if ph > 0.0 { win.foot() - 24.0 - 4.0 - ph - 4.0 } else { win.foot() - 28.0 };
    let n = settings::LOOKS.len();
    let rows = n.div_ceil(2);
    let gap = 3.0;
    let th = ((bottom - top - gap * (rows as f32 - 1.0)) / rows as f32).floor().max(12.0);
    let tw = ((win.cw() - gap) / 2.0).floor();
    (0..n).map(|i| [win.cx() + (i % 2) as f32 * (tw + gap), top + (i / 2) as f32 * (th + gap), tw, th]).collect()
}

fn look_text(s: &str, font: usize, bold: bool) -> Text {
    let mut st = TextStyle::default();
    st.font = super::font::FONTS.get(font).copied().flatten().map(str::to_string);
    if bold {
        st.bold = Some(true);
    }
    Text::literal(s).with_style(st)
}

fn look_width(d: &dyn DrawContext, t: &Text, font: usize) -> f32 {
    let id = super::font::FONTS.get(font).copied().flatten().unwrap_or("minecraft:default");
    let Some(id) = Identifier::parse_namespaced(id) else { return 0.0 };
    d.with_tooltip_font(&id, |f| f.width(t).unwrap_or(0) as f32)
}

fn styled_at(d: &mut dyn DrawContext, t: &Text, at: [f32; 2], scale: f32, argb: u32) {
    let ops = [PoseOp::Translate(at[0], at[1]), PoseOp::Scale(scale, scale)];
    let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.text(t, [0.0, 0.0], argb, true)));
}

/// One preset's tile: its name in its own font and colours (glow, rainbow, sunny gradient or a karaoke half-fill).
fn draw_look(d: &mut dyn DrawContext, l: &settings::Look, r: [f32; 4], hot: bool, current: bool) {
    d.fill(r, theme::argb(0x14161F, 0.92));
    control_base(d, r, hot || current);
    if current {
        d.fill([r[0] + 1.0, r[1] + 1.0, 2.0, r[3] - 2.0], sunny());
    }
    let name = tr(l.name.0, l.name.1);
    let font = l.font as usize;
    let whole = look_text(&name, font, l.bold);
    let w1 = look_width(&*d, &whole, font).max(1.0);
    let scale = ((r[2] - 12.0) / w1).min((r[3] - 6.0) / 9.0).min(1.5);
    let (w, h) = (w1 * scale, 8.0 * scale);
    let at = [(r[0] + (r[2] - w) / 2.0).floor(), (r[1] + (r[3] - h) / 2.0).floor()];
    let secs = crate::platform::now_ms() as f32 / 1000.0;
    if l.glow > 0 {
        let a = if l.glow >= 2 { 0.4 } else { 0.22 };
        for [ox, oy] in [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]] {
            styled_at(d, &whole, [at[0] + ox, at[1] + oy], scale, theme::argb(l.highlight, a));
        }
    }
    match l.style {
        // Rainbow and Vibrant: letter by letter.
        1 | 2 => {
            let chars: Vec<char> = name.chars().collect();
            let n = chars.len().max(1);
            let mut x = at[0];
            for (k, ch) in chars.iter().enumerate() {
                let t = look_text(&ch.to_string(), font, l.bold);
                let colour = if l.style == 2 {
                    crate::logic::style::hsv(k as f32 / n as f32 + secs * 0.15, 0.65, 1.0)
                } else {
                    let p = k as f32 / (n - 1).max(1) as f32;
                    let v = crate::logic::style::VIBRANT;
                    if p < 0.5 { crate::logic::style::lerp(v[0], v[1], p * 2.0) } else { crate::logic::style::lerp(v[1], v[2], p * 2.0 - 1.0) }
                };
                let wave = if l.style == 2 { (secs * 3.0 + k as f32 * 0.6).sin() * scale } else { 0.0 };
                styled_at(d, &t, [x, at[1] + wave], scale, 0xFF00_0000 | colour);
                x += look_width(&*d, &t, font) * scale;
            }
        }
        // The others: the text colour, the first part sung in the highlight colour.
        _ => {
            styled_at(d, &whole, at, scale, 0xFF00_0000 | l.text);
            let sung = (w * 0.55).floor();
            let _ = d.with_scissor([at[0], r[1], sung, r[3]], &mut |d: &mut dyn DrawContext| styled_at(d, &whole, at, scale, 0xFF00_0000 | l.highlight));
        }
    }
}

fn init_settings(host: &dyn ClientHost, screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    let win = settings_win(screen);
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    let current = TAB.load(Ordering::Relaxed) as usize;
    for (i, r) in split(x, t, w, PAGES.len()).into_iter().enumerate() {
        let (_, k, en) = PAGES[i];
        let b = Button::new(r, Text::literal(tr(k, en)), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
            TAB.store(i as u8, Ordering::Relaxed);
            FIRST.store(0, Ordering::Relaxed);
            set_drop(None);
            remount(h);
        });
        widgets.add_button(b.active(i != current));
    }
    if on_presets() {
        for (i, r) in look_tiles(screen, win).into_iter().enumerate() {
            widgets.add_button(hit(r, move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                settings::apply_look(h, i);
                settings::refresh(&*h);
            }));
        }
    }
    let lay = layout(screen, &settings::cached(host));
    let rows: Vec<(&'static Def, f32)> = lay.visible().filter_map(|(it, y)| if let Item::Row(d) = it { Some((d, y)) } else { None }).collect();
    let open = drop_open().and_then(|key| rows.iter().find(|(d, _)| d.key == key).map(|(d, y)| (*y, *d)));
    if open.is_none() {
        set_drop(None);
    }
    match open {
        // An open list takes the clicks: its options, then (after the footer) anywhere else closes it.
        Some((y, d)) => {
            for (k, r) in drop_rects(win, row_field(win, y), choice_count(d)).into_iter().enumerate() {
                widgets.add_button(hit(r, move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                    settings::set_choice(h, d.key, k as u32);
                    settings::refresh(&*h);
                    set_drop(None);
                    remount(h);
                }));
            }
        }
        None => {
            for (d, ry) in rows {
                let field = row_field(win, ry);
                let [cx, y, ..] = field;
                match d.kind {
                    Kind::Range(..) => {
                        let small = 20.0;
                        let items: [(f64, f32); 4] = [(-10.0, cx), (-1.0, cx + small + 2.0), (1.0, cx + CTRL_W - 2.0 * small - 2.0), (10.0, cx + CTRL_W - small)];
                        for (steps, bx) in items {
                            widgets.add_button(hit([bx, y, small, BTN_H], move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                                settings::step(h, d, steps);
                                settings::refresh(&*h);
                            }));
                        }
                    }
                    Kind::Colour(_) => {
                        widgets.add_button(hit(field, move |_s: &mut ButtonState, h: &mut dyn ClientHost| open_picker(h, d)));
                    }
                    Kind::Toggle(_) => {
                        widgets.add_button(hit(field, move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                            moved(d.key, usize::from(settings::b(&*h, d.key)));
                            settings::cycle(h, d);
                            settings::refresh(&*h);
                            remount(h);
                        }));
                    }
                    Kind::Choice(..) if segmented(d) => {
                        for (k, r) in segments(cx, y, choice_count(d)).into_iter().enumerate() {
                            widgets.add_button(hit(r, move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                                let was = settings::c(&*h, d.key) as usize;
                                if was != k {
                                    moved(d.key, was);
                                    settings::set_choice(h, d.key, k as u32);
                                    settings::refresh(&*h);
                                    remount(h);
                                }
                            }));
                        }
                    }
                    Kind::Choice(..) => {
                        widgets.add_button(hit(field, move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
                            set_drop(Some(d.key));
                            remount(h);
                        }));
                    }
                }
            }
        }
    }
    let _ = host;
    let f = split(x, win.foot(), w, 4);
    widgets.add_button(button(f[0], tr("sunnylyrics.panel.lyrics_button", "Lyrics panel"), |h| {
        set_drop(None);
        show_page(h, MAIN)
    }));
    widgets.add_button(button(f[1], tr("sunnylyrics.settings.reset_tab", "Reset tab"), |h| {
        for d in tab_defs() {
            settings::reset(h, d);
        }
        settings::refresh(&*h);
        set_drop(None);
        remount(h);
    }));
    if lay.scrolls() {
        // A page down; at the end it goes back to the top (the mouse wheel scrolls by one line).
        let at_end = lay.first >= lay.max_first;
        let next = if at_end { 0 } else { (lay.first + lay.n).min(lay.max_first) };
        let label = if at_end { tr("sunnylyrics.settings.top", "Top ↑") } else { tr("sunnylyrics.settings.more", "More ↓") };
        widgets.add_button(Button::new(f[2], Text::literal(label), move |_s: &mut ButtonState, h: &mut dyn ClientHost| {
            FIRST.store(next as u8, Ordering::Relaxed);
            set_drop(None);
            remount(h);
        }));
    }
    widgets.add_button(button(f[3], tr("gui.done", "Done"), |h| {
        set_drop(None);
        h.mod_screen_close(MOD_ID)
    }));
    if open.is_some() {
        widgets.add_button(hit(screen.rect, |_s: &mut ButtonState, h: &mut dyn ClientHost| {
            set_drop(None);
            remount(h);
        }));
    }
}

/// A control's base: dark glass with a hairline, lit when pointed at.
fn control_base(d: &mut dyn DrawContext, r: [f32; 4], hot: bool) {
    let [x, y, w, h] = r;
    d.fill([x + 1.0, y, w - 2.0, h], theme::argb(0x1F1A1C, 0.75));
    d.fill([x, y + 1.0, 1.0, h - 2.0], theme::argb(0x1F1A1C, 0.75));
    d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], theme::argb(0x1F1A1C, 0.75));
    let edge = if hot { theme::argb(theme::ACCENT_HI, 0.7) } else { theme::argb(theme::STROKE, 0.22) };
    d.fill([x + 1.0, y, w - 2.0, 1.0], edge);
    d.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], edge);
    d.fill([x, y + 1.0, 1.0, h - 2.0], edge);
    d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], edge);
}

/// A pill (1 px cut corners) of `rgb` at `alpha`.
fn pill(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], argb: u32) {
    d.fill([x + 1.0, y, w - 2.0, h], argb);
    d.fill([x, y + 1.0, 1.0, h - 2.0], argb);
    d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], argb);
}

/// The accent fill of a selected option: the title bar's gradient.
fn accent_fill(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    d.fill_gradient([x + 1.0, y, w - 2.0, h], theme::argb(0xC8693F, 1.0), theme::argb(theme::ACCENT, 1.0));
    d.fill([x, y + 1.0, 1.0, h - 2.0], theme::argb(0xBE5F37, 1.0));
    d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], theme::argb(0xBE5F37, 1.0));
    d.fill([x + 1.0, y, w - 2.0, 1.0], theme::argb(theme::ACCENT_HI, 0.55));
}

/// `text` at `at` within `max` px: shrunk a little when it is just too long (2026-12-06: "From the surroundin…"),
/// cut with "…" only past that.
fn fit_text(d: &mut dyn DrawContext, text: &str, [x, y]: [f32; 2], max: f32, colour: u32) {
    let tw = d.text_width(text);
    if tw <= max {
        d.text(text, [x, y], colour, true);
        return;
    }
    let s = (max / tw).max(0.75);
    let t = fit(&*d, text, max / s);
    d.text_scaled(&t, [x, y + (8.0 - 8.0 * s) / 2.0], s, colour, true);
}

fn centred(d: &mut dyn DrawContext, text: &str, r: [f32; 4], colour: u32) {
    let t = fit(&*d, text, r[2] - 4.0);
    let tw = d.text_width(&t);
    d.text(&t, [(r[0] + (r[2] - tw) / 2.0).floor(), r[1] + ((r[3] - 8.0) / 2.0).floor()], colour, true);
}

fn draw_settings(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>, snap: &Snap, cfg: &settings::Cfg) {
    let win = settings_win(screen);
    frame(d, win, &tr("sunnylyrics.panel.page_settings", "Settings"));
    let (x, w) = (win.cx(), win.cw());
    let lay = layout(screen, cfg);
    let open = drop_open();
    if on_presets() {
        let now = settings::look_now(cfg);
        for (i, (r, l)) in look_tiles(screen, win).into_iter().zip(settings::LOOKS).enumerate() {
            draw_look(d, l, r, inside(r, screen.mouse), now == Some(i));
        }
    }
    let m = screen.mouse;
    let mut hover: Option<&Def> = None;
    let mut row_no = 0;
    let rows_top = win.top() + 26.0;
    for (item, ry) in lay.visible() {
        let def = match item {
            Item::Head((k, en)) => {
                // A section: small sunny caps over a hairline, 4 px under the row above it.
                heading(d, [x, rows_top + ry + 4.0], w, &tr(k, en));
                row_no = 0;
                continue;
            }
            Item::Row(def) => def,
        };
        let field = row_field(win, ry);
        let [cx, y, ..] = field;
        if row_no % 2 == 1 {
            d.fill([x - 4.0, y - 1.0, w + 8.0, motion::ROW_H], theme::argb(theme::TEXT, 0.05));
        }
        row_no += 1;
        let [mx, my] = m;
        if open.is_none() && mx >= x && mx < x + w && my >= y - 1.0 && my < y + motion::ROW_H - 1.0 {
            hover = Some(def);
            // Hover: the row lights up with an accent bar at its left edge.
            d.fill([x - 4.0, y - 1.0, w + 8.0, motion::ROW_H], theme::argb(theme::ACCENT_HI, 0.09));
            d.fill([x - 4.0, y - 1.0, 2.0, motion::ROW_H], sunny());
        }
        let label = tr(def.label.0, def.label.1);
        d.text(&fit(&*d, &label, w - CTRL_W - 6.0), [x, y + 6.0], white(), true);
        let hot = open.is_none() && inside(field, m);
        match def.kind {
            Kind::Range(..) => {
                let small = 20.0;
                for (label, bx) in [("«", cx), ("‹", cx + small + 2.0), ("›", cx + CTRL_W - 2.0 * small - 2.0), ("»", cx + CTRL_W - small)] {
                    let r = [bx, y, small, BTN_H];
                    let on = open.is_none() && inside(r, m);
                    control_base(d, r, on);
                    centred(d, label, r, if on { sunny() } else { white() });
                }
                let v = settings::value_text(host, def);
                centred(d, &v, [cx + 44.0, y, CTRL_W - 88.0, BTN_H], sunny());
            }
            Kind::Colour(_) => {
                control_base(d, field, hot);
                let c = settings::col(host, def.key);
                pill(d, [cx + 3.0, y + 3.0, 22.0, BTN_H - 6.0], 0xFF00_0000 | c);
                centred(d, &tr("sunnylyrics.settings.choose_colour", "Choose…"), [cx + 26.0, y, CTRL_W - 26.0, BTN_H], if hot { sunny() } else { white() });
            }
            Kind::Toggle(_) => {
                let on = settings::b(host, def.key);
                // The knob slides to the new side; the track warms up to the accent.
                let k = match slide(def.key) {
                    Some((from, p)) => {
                        let a = from as f32;
                        a + (f32::from(u8::from(on)) - a) * p
                    }
                    None => f32::from(u8::from(on)),
                };
                let track = [cx + CTRL_W - 34.0, y + 4.0, 30.0, 12.0];
                let base = crate::logic::style::lerp(0x2A2224, theme::ACCENT, k);
                pill(d, [track[0] - 1.0, track[1] - 1.0, track[2] + 2.0, track[3] + 2.0], theme::argb(if hot { theme::ACCENT_HI } else { theme::STROKE }, if hot { 0.8 } else { 0.3 }));
                pill(d, track, 0xFF00_0000 | base);
                let kx = track[0] + 1.0 + k * (track[2] - 12.0);
                pill(d, [kx, track[1] + 1.0, 10.0, 10.0], 0xFF00_0000 | crate::logic::style::lerp(theme::MUTED, theme::TEXT, k));
                d.fill([kx + 2.0, track[1] + 2.0, 6.0, 1.0], theme::argb(0xFFFFFF, 0.6));
                let v = settings::value_text(host, def);
                let vw = d.text_width(&v);
                d.text(&v, [track[0] - 6.0 - vw, y + 6.0], if on { sunny() } else { grey() }, true);
            }
            Kind::Choice(opts, _) if segmented(def) => {
                control_base(d, field, false);
                let now = (settings::c(host, def.key) as usize).min(opts.len() - 1);
                let segs = segments(cx, y, opts.len());
                // The highlight glides from the old option to the new one.
                let mut r = segs[now];
                if let Some((from, p)) = slide(def.key) {
                    let a = segs[from.min(opts.len() - 1)];
                    r = [a[0] + (r[0] - a[0]) * p, r[1], a[2] + (r[2] - a[2]) * p, r[3]];
                }
                accent_fill(d, [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0]);
                for (k, s) in segs.iter().enumerate() {
                    let on = open.is_none() && inside(*s, m);
                    if on && k != now {
                        pill(d, [s[0] + 1.0, s[1] + 1.0, s[2] - 2.0, s[3] - 2.0], theme::argb(theme::TEXT, 0.1));
                    }
                    if k > 0 && k != now && k != now + 1 {
                        d.fill([s[0], s[1] + 4.0, 1.0, s[3] - 8.0], theme::argb(theme::STROKE, 0.25));
                    }
                    let colour = if k == now { white() } else if on { sunny() } else { grey() };
                    centred(d, &tr(opts[k].0, opts[k].1), *s, colour);
                }
            }
            Kind::Choice(..) => {
                let is_open = open == Some(def.key);
                control_base(d, field, hot || is_open);
                let v = settings::value_text(host, def);
                fit_text(d, &v, [cx + 6.0, y + 6.0], CTRL_W - 24.0, white());
                // The arrow, drawn (the font's small triangles read as a dash): down, or up while the list is open.
                for r in 0..3 {
                    let row = if is_open { 2 - r } else { r };
                    d.fill([cx + CTRL_W - 12.0 + r as f32, y + 8.0 + row as f32, 5.0 - 2.0 * r as f32, 1.0], sunny());
                }
            }
        }
    }
    // The scrollbar: a thin track in the window's right padding, with a thumb while the tab scrolls.
    if lay.scrolls() {
        let heads: Vec<bool> = lay.items.iter().map(is_head).collect();
        let track = [rows_top - 1.0, lay.room];
        let tx = x + w + 2.0;
        d.fill([tx, track[0], 3.0, track[1]], theme::argb(0x1F1A1C, 0.6));
        let (ty, th) = motion::thumb(&heads, lay.room, lay.first, track);
        let on = inside([tx - 2.0, track[0], 7.0, track[1]], m);
        d.fill([tx, ty, 3.0, th], if on { sunny() } else { theme::argb(theme::ACCENT_HI, 0.65) });
    }
    // The preview: the lyrics as these settings show them (the World tab shows world lyrics).
    let ph = preview_h(screen);
    if ph > 0.0 {
        let r = [x, win.foot() - 24.0 - 4.0 - ph, w, ph];
        d.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], theme::argb(theme::STROKE, 0.3));
        let world = PAGES.get(TAB.load(Ordering::Relaxed) as usize).is_some_and(|p| p.0 == settings::Page::World);
        super::hud::draw_preview(d, cfg, snap, r, world);
        let tag = tr("sunnylyrics.settings.preview", "Preview");
        let tw = d.text_width(&tag) * 0.75;
        d.fill([r[0], r[1], tw + 6.0, 9.0], theme::argb(0x1F1A1C, 0.6));
        d.text_scaled(&tag, [r[0] + 3.0, r[1] + 1.5], 0.75, sunny(), false);
    }
    // An open list, over the rows below it.
    let open_row = open.and_then(|key| lay.visible().find_map(|(it, y)| match it {
        Item::Row(d) if d.key == key => Some((y, d)),
        _ => None,
    }));
    if let Some((oy, def)) = open_row
        && let Kind::Choice(opts, _) = def.kind
    {
        let rects = drop_rects(win, row_field(win, oy), opts.len());
        let (l, t) = (rects.iter().map(|r| r[0]).fold(f32::MAX, f32::min), rects.iter().map(|r| r[1]).fold(f32::MAX, f32::min));
        let (r, b) = (rects.iter().map(|r| r[0] + r[2]).fold(0.0, f32::max), rects.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max));
        let panel = [l - 2.0, t - 2.0, r - l + 4.0, b - t + 4.0];
        d.fill([panel[0] + 2.0, panel[1] + 2.0, panel[2], panel[3]], theme::argb(0x000000, 0.35));
        d.fill(panel, theme::argb(0x1F1A1C, 0.97));
        control_base(d, panel, true);
        let now = settings::c(host, def.key) as usize;
        for (k, r) in rects.iter().enumerate() {
            let on = inside(*r, m);
            if k == now {
                d.fill([r[0], r[1], 2.0, r[3]], sunny());
                d.fill([r[0] + 2.0, r[1], r[2] - 2.0, r[3]], theme::argb(theme::ACCENT, 0.35));
            } else if on {
                d.fill(*r, theme::argb(theme::TEXT, 0.1));
            }
            let colour = if k == now || on { sunny() } else { white() };
            let ty = r[1] + ((r[3] - 8.0) / 2.0).floor().max(0.0);
            fit_text(d, &tr(opts[k].0, opts[k].1), [r[0] + 6.0, ty], r[2] - 18.0, colour);
            if k == now {
                d.text("✓", [r[0] + r[2] - 10.0, ty], sunny(), false);
            }
        }
    }
    // The hint line: the hovered setting's tooltip, or how to use the page.
    let hint = match hover.and_then(|d| d.tip) {
        Some((k, en)) => tr(k, en),
        None if on_presets() => tr("sunnylyrics.settings.presets_hint", "Click a look to use it: style, font and colours at once. The preview shows your lyrics in it."),
        None => tr("sunnylyrics.settings.hint", "Point at a setting for help. ‹ › step, « » step ×10."),
    };
    // Measured at the size it is drawn (0.75), up to three lines, so a long tip is read whole.
    let lines = wrap_n(&*d, &hint, w / 0.75, 3);
    let (hy, step) = if lines.len() > 2 { (win.foot() - 26.0, 7.0) } else { (win.foot() - 24.0, 8.0) };
    for (i, line) in lines.iter().enumerate() {
        d.text_scaled(line, [x, hy + i as f32 * step], 0.75, if hover.is_some() { grey() } else { dim() }, false);
    }
}

// ---- Colour picker (2026-11-27 feedback: "better than next next next") ------------------------------------------
// A saturation/brightness square, a hue bar, presets, a hex field and a preview. Clicks and drags on the square and
// bars come through the screen mouse hooks (which can't change settings), so the picked colour waits in PICK until
// "Use colour".

/// The setting being picked and the colour so far as (hue, saturation, value), each 0..1.
static PICK: Mutex<Option<(&'static str, [f32; 3])>> = Mutex::new(None);

fn pick() -> Option<(&'static str, [f32; 3])> {
    *PICK.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_pick(hsv: [f32; 3]) {
    if let Some(p) = PICK.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        p.1 = [hsv[0].rem_euclid(1.0), hsv[1].clamp(0.0, 1.0), hsv[2].clamp(0.0, 1.0)];
    }
}

fn pick_rgb(hsv: [f32; 3]) -> u32 {
    crate::logic::style::hsv(hsv[0], hsv[1], hsv[2]) & 0xFF_FFFF
}

/// Open the picker for colour setting `d`.
fn open_picker(h: &mut dyn ClientHost, d: &'static Def) {
    let (hh, s, v) = crate::logic::style::to_hsv(settings::col(&*h, d.key));
    *PICK.lock().unwrap_or_else(|e| e.into_inner()) = Some((d.key, [hh, s, v]));
    show_page(h, PICKER);
}

const PICK_BODY: f32 = 150.0;

struct PickLayout {
    win: Win,
    square: [f32; 4],
    hue: [f32; 4],
    preview: [f32; 4],
    presets: Vec<[f32; 4]>,
    field: [f32; 4],
}

fn pick_layout(screen: &ScreenView<'_>) -> PickLayout {
    let win = window(screen, PICK_BODY);
    let (x, w, t) = (win.cx(), win.cw(), win.top());
    let sq_w = (w - 70.0).floor();
    let square = [x, t + 14.0, sq_w, 80.0];
    let hue = [x, t + 100.0, sq_w, 10.0];
    let preview = [x + sq_w + 8.0, t + 14.0, w - sq_w - 8.0, 40.0];
    let n = settings::COLOURS.len() as f32;
    let pw = ((w - (n - 1.0) * 3.0) / n).floor();
    let presets = (0..settings::COLOURS.len()).map(|i| [x + i as f32 * (pw + 3.0), t + 118.0, pw, 12.0]).collect();
    let field = [x + sq_w + 8.0, t + 60.0, w - sq_w - 8.0, BTN_H];
    PickLayout { win, square, hue, preview, presets, field }
}

fn inside(r: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3]
}

fn init_picker(screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    let l = pick_layout(screen);
    let hex = pick().map_or(String::new(), |p| format!("{:06X}", pick_rgb(p.1)));
    let _ = hex;
    let field = TextField::new(l.field, 7).hint(Text::literal(tr("sunnylyrics.picker.hex_hint", "Type a hex code"))).on_change(|text: &str, _h: &mut dyn ClientHost| {
        let t = text.trim().trim_start_matches('#');
        if t.len() == 6
            && let Ok(v) = u32::from_str_radix(t, 16)
        {
            let (h, s, v) = crate::logic::style::to_hsv(v);
            set_pick([h, s, v]);
        }
    });
    widgets.add_text_field(field);
    let f = split(l.win.cx(), l.win.foot(), l.win.cw(), 3);
    widgets.add_button(button(f[0], tr("sunnylyrics.picker.use", "Use colour"), |h| {
        if let Some((key, hsv)) = pick()
            && let Some(d) = settings::def(key)
        {
            settings::set_colour(h, d, pick_rgb(hsv));
        }
        show_page(h, SETTINGS);
    }));
    widgets.add_button(button(f[1], tr("sunnylyrics.picker.default", "Default"), |h| {
        if let Some((key, _)) = pick()
            && let Some(d) = settings::def(key)
            && let Kind::Colour(v) = d.kind
        {
            let (hh, s, vv) = crate::logic::style::to_hsv(v);
            set_pick([hh, s, vv]);
        }
        remount(h);
    }));
    widgets.add_button(button(f[2], tr("gui.cancel", "Cancel"), |h| show_page(h, SETTINGS)));
}

fn draw_picker(d: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let l = pick_layout(screen);
    let Some((key, hsv)) = pick() else { return };
    let name = settings::def(key).map_or(String::new(), |d| tr(d.label.0, d.label.1));
    frame(d, l.win, &name);
    let (x, w, t) = (l.win.cx(), l.win.cw(), l.win.top());
    heading(d, [x, t], w, &tr("sunnylyrics.picker.title", "Pick a colour"));
    // The square: saturation left to right, brightness top to bottom, for the hue.
    let [sx, sy, sw, sh] = l.square;
    let cols = (sw / 2.0) as usize;
    for i in 0..cols {
        let s = i as f32 / (cols - 1).max(1) as f32;
        let top = 0xFF00_0000 | crate::logic::style::hsv(hsv[0], s, 1.0);
        d.fill_gradient([sx + i as f32 * 2.0, sy, 2.0, sh], top, 0xFF00_0000);
    }
    let mark = [sx + hsv[1] * (sw - 1.0), sy + (1.0 - hsv[2]) * (sh - 1.0)];
    d.fill([mark[0] - 3.0, mark[1], 7.0, 1.0], 0xFFFF_FFFF);
    d.fill([mark[0], mark[1] - 3.0, 1.0, 7.0], 0xFFFF_FFFF);
    // The hue bar.
    let [hx, hy, hw, hh] = l.hue;
    let segs = (hw / 2.0) as usize;
    for i in 0..segs {
        let c = 0xFF00_0000 | crate::logic::style::hsv(i as f32 / segs as f32, 1.0, 1.0);
        d.fill([hx + i as f32 * 2.0, hy, 2.0, hh], c);
    }
    let hm = hx + hsv[0] * (hw - 1.0);
    d.fill([hm - 1.0, hy - 2.0, 3.0, hh + 4.0], 0xFFFF_FFFF);
    d.fill([hm, hy - 1.0, 1.0, hh + 2.0], 0xFF00_0000);
    // Preview, with the lyric text on it.
    let rgb = pick_rgb(hsv);
    d.fill(l.preview, 0xFF00_0000 | rgb);
    // The colour's hex code under the field (the field itself is for typing one).
    let code = format!("#{rgb:06X}");
    d.text(&code, [l.field[0] + 2.0, l.field[1] + BTN_H + 4.0], white(), false);
    let sample = "♪ La la";
    let tw = d.text_width(sample);
    let dark = crate::logic::style::to_hsv(rgb).2 > 0.6;
    d.text(sample, [l.preview[0] + (l.preview[2] - tw) / 2.0, l.preview[1] + 16.0], if dark { 0xFF20_1A1C } else { 0xFFFF_FFFF }, false);
    // Presets.
    for (r, c) in l.presets.iter().zip(settings::COLOURS) {
        d.fill(*r, theme::argb(theme::STROKE, 0.5));
        d.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF00_0000 | c);
    }
    d.text_scaled(&tr("sunnylyrics.picker.hint", "Click or drag on the square and the bar, pick a preset, or type a hex code."), [x, t + 136.0], 0.75, grey(), false);
}

/// A click or drag on the picker (screen mouse hooks). True when it was ours.
pub fn picker_mouse(screen: &ScreenView<'_>) -> bool {
    if page() != PICKER || pick().is_none() {
        return false;
    }
    let l = pick_layout(screen);
    let m = screen.mouse;
    let Some((_, mut hsv)) = pick() else { return false };
    if inside([l.square[0] - 2.0, l.square[1] - 2.0, l.square[2] + 4.0, l.square[3] + 4.0], m) {
        hsv[1] = (m[0] - l.square[0]) / (l.square[2] - 1.0);
        hsv[2] = 1.0 - (m[1] - l.square[1]) / (l.square[3] - 1.0);
    } else if inside([l.hue[0] - 2.0, l.hue[1] - 3.0, l.hue[2] + 4.0, l.hue[3] + 6.0], m) {
        hsv[0] = ((m[0] - l.hue[0]) / (l.hue[2] - 1.0)).clamp(0.0, 0.999);
    } else if let Some(i) = l.presets.iter().position(|r| inside(*r, m)) {
        let (h, s, v) = crate::logic::style::to_hsv(settings::COLOURS[i]);
        hsv = [h, s, v];
    } else {
        return false;
    }
    set_pick(hsv);
    true
}
