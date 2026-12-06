//! Settings (spec 03, revised 2026-11-26): one table. Sunrise stores them (registered settings); the Mods screen's
//! Config button opens our own Settings page (`panel`), which shows and changes every one of them. We read them each
//! tick.

use crate::engine::EngineCfg;
use crate::sunrise::*;
use std::sync::OnceLock;

pub const MOD_ID: &str = "sunnylyrics";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Hud,
    World,
    Both,
}

/// The HUD's look (spec 09 "HUD layouts").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Ribbon,
    Card,
    Compact,
    Floating,
    /// Karaoke strip: a full-width band above the hotbar, the current line big and the next one small.
    Strip,
}

/// Where world lyrics go (the World tab's Placement).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Ahead,
    Sky,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Top,
    Hotbar,
    Left,
    Right,
}

/// Where the now-playing card sits (2026-11-27 feedback).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    Off,
    TopRight,
    TopLeft,
}

/// Which app plays the party's song for a member (spec 04/05/08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyPlayer {
    Off,
    Spotify,
    Kopuz,
}

/// Every setting, read for a frame.
#[derive(Clone, Debug)]
pub struct Cfg {
    pub show: Where,
    pub text: u32,
    pub highlight: u32,
    pub shadow: bool,
    pub anchor: Anchor,
    pub hud_x: f32,
    pub hud_y: f32,
    pub hud_scale: f32,
    pub bg_opacity: f32,
    pub prev_next: bool,
    pub song_title: bool,
    pub layout: Layout,
    /// 1, 3 or 5 lines around the current one.
    pub lines_shown: usize,
    /// The now-playing card's corner, and whether it stays (else 5 s when a song starts).
    pub corner: Corner,
    pub corner_always: bool,
    /// Quiet Minecraft's own music while a song plays.
    pub duck_music: bool,
    /// Hide the lyrics after 5 s paused or with nothing playing.
    pub hide_paused: bool,
    /// Word timing offset in ms (spec 09).
    pub word_offset: i64,
    /// The Scene style's follow (Follow me is no longer a placement: always off).
    pub follow: bool,
    pub placement: Placement,
    pub world_distance: f64,
    pub world_height: f64,
    pub world_backdrop: bool,
    pub see_through: bool,
    /// World lyrics take their colour from the surroundings (fire, biome, mobs, the ground).
    pub world_ambient: bool,
    /// 0: lyric colours from the surroundings, 1: the fixed colours (for the styles that use them).
    pub lyric_colours: u32,
    /// The picked cats (coat indexes) when not random.
    pub cat_pair: [usize; 2],
    /// 0 detect, 1 Spotify, 2 Kopuz, 3 a browser: the only app lyrics follow.
    pub music_app: u8,
    /// Lyric font (index into `font::FONTS`) and bold.
    pub font: usize,
    pub bold: bool,
    pub party_player: PartyPlayer,
    pub style: crate::logic::style::Style,
    pub sparkles: bool,
    /// The panel cats move (blink, stretch, walk).
    pub cat_animations: bool,
    /// 0: a random pair each time the panel opens; 1: the launcher's tabby and Siamese.
    pub cat_choice: u32,
    /// World text size (spec 07): by distance now, by scale once name tags scale (sunrise#6143).
    pub text_size: f64,
    /// 0 off, 1 soft, 2 strong.
    pub glow: u32,
    /// Scene line colours: 0 a new bright one each line, 1 the highlight colour, 2 album colours.
    pub scene_colours: u32,
    /// Fades and slides snap instead of easing (off by default).
    pub reduce_motion: bool,
    pub engine: EngineCfg,
}

/// What kind of control a setting has.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle(bool),
    /// Options as (lang key, English) and the default index.
    Choice(&'static [(&'static str, &'static str)], u32),
    /// min, max, step, default, unit shown after the value.
    Range(f64, f64, f64, f64, &'static str),
    Colour(u32),
}

/// One setting: key, (label lang key, English), kind, page, optional (tooltip lang key, English).
pub struct Def {
    pub key: &'static str,
    pub label: (&'static str, &'static str),
    pub kind: Kind,
    pub page: Page,
    pub tip: Option<(&'static str, &'static str)>,
}

/// The Settings page's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Display,
    /// Look presets: tiles, no settings rows.
    Presets,
    Hud,
    World,
    Sync,
    Party,
}

pub const PAGES: [(Page, &str, &str); 6] = [
    (Page::Display, "sunnylyrics.tab.display", "Display"),
    (Page::Presets, "sunnylyrics.tab.presets", "Presets"),
    (Page::Hud, "sunnylyrics.tab.hud", "HUD"),
    (Page::World, "sunnylyrics.tab.world", "World"),
    (Page::Sync, "sunnylyrics.tab.sync", "Sync"),
    (Page::Party, "sunnylyrics.tab.party", "Party"),
];

/// Colour presets the colour buttons cycle through.
pub const COLOURS: [u32; 10] = [0xFFFFFF, 0xFFD54A, 0xFF8A3D, 0xFF5C8A, 0xE070FF, 0x8A7CFF, 0x4FC3F7, 0x4DE0B0, 0x9BE15D, 0xB8B8C4];

use Kind::*;
use Page::*;

/// The lyric fonts (`font::FONTS` has their ids, in the same order).
pub const FONT_OPTIONS: &[(&str, &str)] = &[
    ("sunnylyrics.font.default", "Minecraft"),
    ("sunnylyrics.font.neon", "Neon"),
    ("sunnylyrics.font.neon_script", "Neon script"),
    ("sunnylyrics.font.arcade", "Arcade"),
    ("sunnylyrics.font.terminal", "Terminal"),
    ("sunnylyrics.font.pixel", "Pixel"),
    ("sunnylyrics.font.sign", "Sign"),
    ("sunnylyrics.font.retro", "Retro"),
    ("sunnylyrics.font.handwritten", "Handwritten"),
    ("sunnylyrics.font.marker", "Marker"),
    ("sunnylyrics.font.space", "Space"),
];

/// The fourteen cat coats, in `cat_anim.bin`'s order.
pub const COAT_OPTIONS: &[(&str, &str)] = &[
    ("sunnylyrics.coat.tabby", "Tabby"),
    ("sunnylyrics.coat.siamese", "Siamese"),
    ("sunnylyrics.coat.ragdoll", "Ragdoll"),
    ("sunnylyrics.coat.black", "Black cat"),
    ("sunnylyrics.coat.tuxedo", "Tuxedo"),
    ("sunnylyrics.coat.calico", "Calico"),
    ("sunnylyrics.coat.ginger", "Ginger"),
    ("sunnylyrics.coat.british", "British Shorthair"),
    ("sunnylyrics.coat.odd_eyed", "Odd-eyed white"),
    ("sunnylyrics.coat.maine_coon", "Maine Coon"),
    ("sunnylyrics.coat.sphynx", "Sphynx"),
    ("sunnylyrics.coat.snowshoe", "Snowshoe"),
    ("sunnylyrics.coat.persian", "Persian"),
    ("sunnylyrics.coat.norwegian", "Norwegian Forest"),
];

/// Whether a setting does anything with the others as they are; the Settings page hides those that don't.
pub fn applies(cfg: &Cfg, key: &str) -> bool {
    match key {
        "scene_colours" => cfg.style == crate::logic::style::Style::Scene,
        "lyric_colours" => uses_fixed_colours(cfg),
        "text_colour" | "highlight_colour" => uses_fixed_colours(cfg) && cfg.lyric_colours == 1,
        "world_backdrop" => cfg.style == crate::logic::style::Style::Classic,
        "corner_always" => cfg.corner != Corner::Off,
        "cat_left" | "cat_right" => cfg.cat_choice == 1,
        _ => true,
    }
}

/// The styles that draw in the text and highlight colours: Classic, and Scene with "Highlight colour".
pub fn uses_fixed_colours(cfg: &Cfg) -> bool {
    use crate::logic::style::Style;
    cfg.style == Style::Classic || (cfg.style == Style::Scene && cfg.scene_colours == 1)
}

pub const DEFS: &[Def] = &[
    Def { key: "show", label: ("sunnylyrics.setting.show", "Show lyrics"), kind: Choice(&[("sunnylyrics.option.hud", "On the HUD"), ("sunnylyrics.option.world", "In the world"), ("sunnylyrics.option.both", "Both")], 1), page: Display, tip: Some(("sunnylyrics.setting.show.tooltip", "Finds your song through the system media controls on Windows, and with playerctl on Linux.")) },
    Def { key: "style", label: ("sunnylyrics.setting.style", "Style"), kind: Choice(&[("sunnylyrics.option.classic", "Classic"), ("sunnylyrics.option.vibrant", "Vibrant"), ("sunnylyrics.option.rainbow", "Rainbow"), ("sunnylyrics.option.album", "Album colours"), ("sunnylyrics.option.scene", "Scene")], 0), page: Display, tip: Some(("sunnylyrics.setting.style.tooltip", "Scene: lines appear around you in the world. Classic: plain colours. Vibrant: flowing colours and bouncing words. Rainbow: every letter its own colour. Album colours: from the cover art.")) },
    Def { key: "scene_colours", label: ("sunnylyrics.setting.scene_colours", "Scene colours"), kind: Choice(&[("sunnylyrics.option.scene_mix", "A new colour each line"), ("sunnylyrics.option.scene_highlight", "Highlight colour"), ("sunnylyrics.option.scene_album", "Album colours")], 0), page: Display, tip: Some(("sunnylyrics.setting.scene_colours.tooltip", "The Scene style's line colours.")) },
    Def { key: "lyric_colours", label: ("sunnylyrics.setting.lyric_colours", "Lyric colours"), kind: Choice(&[("sunnylyrics.option.colours_around", "From the surroundings"), ("sunnylyrics.option.colours_fixed", "Fixed colours")], 0), page: Display, tip: Some(("sunnylyrics.setting.lyric_colours.tooltip", "From the surroundings: the lyrics take on the colours around you (fiery by a fire, purple in a warped forest, green by zombies). Fixed colours: the text and highlight colours below.")) },
    Def { key: "text_colour", label: ("sunnylyrics.setting.text_colour", "Text colour"), kind: Colour(0xFFFFFF), page: Display, tip: None },
    Def { key: "highlight_colour", label: ("sunnylyrics.setting.highlight_colour", "Highlight colour"), kind: Colour(0xFFD54A), page: Display, tip: None },
    Def { key: "font", label: ("sunnylyrics.setting.font", "Font"), kind: Choice(FONT_OPTIONS, 0), page: Display, tip: Some(("sunnylyrics.setting.font.tooltip", "The lyrics' font, on the HUD and in the world.")) },
    Def { key: "bold", label: ("sunnylyrics.setting.bold", "Bold"), kind: Toggle(false), page: Display, tip: None },
    Def { key: "shadow", label: ("sunnylyrics.setting.shadow", "Text shadow"), kind: Toggle(true), page: Display, tip: None },
    Def { key: "corner", label: ("sunnylyrics.setting.corner", "Now-playing card"), kind: Choice(&[("sunnylyrics.option.corner_off", "Off"), ("sunnylyrics.option.corner_right", "Top right"), ("sunnylyrics.option.corner_left", "Top left")], 2), page: Display, tip: Some(("sunnylyrics.setting.corner.tooltip", "A card with the cover, the song and the time, for 5 seconds when a song starts (or always, below).")) },
    Def { key: "corner_always", label: ("sunnylyrics.setting.corner_always", "Keep the card shown"), kind: Toggle(true), page: Display, tip: Some(("sunnylyrics.setting.corner_always.tooltip", "Shows the now-playing card for as long as a song is playing.")) },
    Def { key: "duck_music", label: ("sunnylyrics.setting.duck_music", "Quiet Minecraft's music"), kind: Toggle(true), page: Display, tip: Some(("sunnylyrics.setting.duck_music.tooltip", "Fades the game's own music out while your song plays, and back in after.")) },
    Def { key: "hide_paused", label: ("sunnylyrics.setting.hide_paused", "Hide when paused"), kind: Toggle(true), page: Display, tip: Some(("sunnylyrics.setting.hide_paused.tooltip", "Hides the lyrics 5 seconds after your music pauses or stops.")) },
    Def { key: "reduce_motion", label: ("sunnylyrics.setting.reduce_motion", "Reduce motion"), kind: Toggle(false), page: Display, tip: Some(("sunnylyrics.setting.reduce_motion.tooltip", "Turns off the fades and slides: lines, the HUD and the settings screen change at once.")) },
    Def { key: "hud_layout", label: ("sunnylyrics.setting.hud_layout", "HUD layout"), kind: Choice(&[("sunnylyrics.option.ribbon", "Ribbon"), ("sunnylyrics.option.card", "Card"), ("sunnylyrics.option.compact", "Compact"), ("sunnylyrics.option.floating", "Floating"), ("sunnylyrics.option.strip", "Karaoke strip")], 0), page: Hud, tip: Some(("sunnylyrics.setting.hud_layout.tooltip", "Ribbon: lines on a soft panel. Card: a dark glass card with the song and a progress bar. Compact: one line. Floating: text only. Karaoke strip: a wide band with the line big and the next one below.")) },
    Def { key: "lines_shown", label: ("sunnylyrics.setting.lines_shown", "Lines shown"), kind: Choice(&[("sunnylyrics.option.lines_1", "1"), ("sunnylyrics.option.lines_3", "3"), ("sunnylyrics.option.lines_5", "5")], 1), page: Hud, tip: None },
    Def { key: "hud_position", label: ("sunnylyrics.setting.hud_position", "Position"), kind: Choice(&[("sunnylyrics.option.top", "Top"), ("sunnylyrics.option.hotbar", "Above the hotbar"), ("sunnylyrics.option.left", "Left"), ("sunnylyrics.option.right", "Right")], 1), page: Hud, tip: None },
    Def { key: "hud_scale", label: ("sunnylyrics.setting.hud_scale", "Text size"), kind: Range(0.5, 3.0, 0.05, 1.25, "×"), page: Hud, tip: None },
    Def { key: "bg_opacity", label: ("sunnylyrics.setting.bg_opacity", "Background"), kind: Range(0.0, 1.0, 0.05, 0.35, ""), page: Hud, tip: None },
    Def { key: "hud_x", label: ("sunnylyrics.setting.hud_x", "Move sideways"), kind: Range(-200.0, 200.0, 1.0, 0.0, ""), page: Hud, tip: None },
    Def { key: "hud_y", label: ("sunnylyrics.setting.hud_y", "Move up / down"), kind: Range(-200.0, 200.0, 1.0, 0.0, ""), page: Hud, tip: None },
    Def { key: "prev_next", label: ("sunnylyrics.setting.prev_next", "Lines around the current one"), kind: Toggle(true), page: Hud, tip: None },
    Def { key: "song_title", label: ("sunnylyrics.setting.song_title", "Song title chip"), kind: Toggle(true), page: Hud, tip: None },
    Def { key: "world_placement", label: ("sunnylyrics.setting.world_placement", "Placement"), kind: Choice(&[("sunnylyrics.option.ahead", "Ahead"), ("sunnylyrics.option.sky", "Sky")], 0), page: World, tip: Some(("sunnylyrics.setting.world_placement.tooltip", "Ahead: each line out in front of you, to the right and the left in turn. Sky: lines up on a ring round you, ahead, right and left in turn, facing down at you.")) },
    Def { key: "world_distance", label: ("sunnylyrics.setting.world_distance", "Distance"), kind: Range(3.0, 24.0, 1.0, 15.0, " m"), page: World, tip: Some(("sunnylyrics.setting.world_distance.tooltip", "How far out Ahead puts each line.")) },
    Def { key: "world_height", label: ("sunnylyrics.setting.world_height", "Height"), kind: Range(-2.0, 5.0, 0.5, 2.5, " m"), page: World, tip: None },
    Def { key: "text_size", label: ("sunnylyrics.setting.text_size", "Text size"), kind: Range(0.5, 2.0, 0.05, 1.0, "×"), page: World, tip: Some(("sunnylyrics.setting.text_size.tooltip", "How big the lyrics in the world are.")) },
    Def { key: "glow", label: ("sunnylyrics.setting.glow", "Glow"), kind: Choice(&[("sunnylyrics.option.glow_off", "Off"), ("sunnylyrics.option.glow_soft", "Soft"), ("sunnylyrics.option.glow_strong", "Strong")], 1), page: World, tip: None },
    Def { key: "sparkles", label: ("sunnylyrics.setting.sparkles", "Sparkles"), kind: Toggle(true), page: World, tip: None },
    Def { key: "cat_animations", label: ("sunnylyrics.setting.cat_animations", "Cat animations"), kind: Toggle(true), page: Display, tip: Some(("sunnylyrics.setting.cat_animations.tooltip", "The two cats on the lyrics panel blink, stretch, doze and now and then walk to a new spot. Click one to say hello.")) },
    Def { key: "cat_choice", label: ("sunnylyrics.setting.cat_choice", "Cats"), kind: Choice(&[("sunnylyrics.option.cats_random", "Random cats"), ("sunnylyrics.option.cats_pick", "Choose my cats")], 0), page: Display, tip: Some(("sunnylyrics.setting.cat_choice.tooltip", "Random cats: a new pair of cats each time you open the panel, from fourteen coats. Choose my cats: pick the left and the right cat.")) },
    Def { key: "cat_left", label: ("sunnylyrics.setting.cat_left", "Left cat"), kind: Choice(COAT_OPTIONS, 0), page: Display, tip: None },
    Def { key: "cat_right", label: ("sunnylyrics.setting.cat_right", "Right cat"), kind: Choice(COAT_OPTIONS, 1), page: Display, tip: None },
    Def { key: "world_backdrop", label: ("sunnylyrics.setting.world_backdrop", "Backdrop (Classic)"), kind: Toggle(false), page: World, tip: None },
    Def { key: "see_through", label: ("sunnylyrics.setting.see_through", "See through walls"), kind: Toggle(true), page: World, tip: None },
    Def { key: "offset", label: ("sunnylyrics.setting.offset", "Line timing"), kind: Range(-5000.0, 5000.0, 10.0, 0.0, " ms"), page: Sync, tip: Some(("sunnylyrics.setting.offset.tooltip", "Positive values show each line earlier. Applies to every song.")) },
    Def { key: "word_offset", label: ("sunnylyrics.setting.word_offset", "Word timing"), kind: Range(-1000.0, 1000.0, 10.0, 0.0, " ms"), page: Sync, tip: Some(("sunnylyrics.setting.word_offset.tooltip", "Moves only the word-by-word fill and reveal. Positive values light each word earlier.")) },
    Def { key: "music_app", label: ("sunnylyrics.setting.music_app", "Music app"), kind: Choice(&[("sunnylyrics.option.app_detect", "Detect"), ("sunnylyrics.option.app_spotify", "Spotify"), ("sunnylyrics.option.app_kopuz", "Kopuz"), ("sunnylyrics.option.app_browser", "Browser")], 0), page: Sync, tip: Some(("sunnylyrics.setting.music_app.tooltip", "Detect: the song your system says is playing. Spotify, Kopuz or Browser: only that app's song, even when others play too; nothing when it isn't playing.")) },
    Def { key: "fetch_online", label: ("sunnylyrics.setting.fetch_online", "Fetch lyrics online (LRCLIB)"), kind: Toggle(true), page: Sync, tip: Some(("sunnylyrics.setting.fetch_online.tooltip", "Only the song's title, artist, album and length are sent to lrclib.net.")) },
    Def { key: "use_local", label: ("sunnylyrics.setting.use_local", "Use local .lrc files"), kind: Toggle(true), page: Sync, tip: None },
    Def { key: "plain", label: ("sunnylyrics.setting.plain", "Plain lyrics"), kind: Choice(&[("sunnylyrics.option.spread", "Spread over the song"), ("sunnylyrics.option.hide", "Don't show")], 0), page: Sync, tip: None },
    Def { key: "party_player", label: ("sunnylyrics.setting.party_player", "Party player"), kind: Choice(&[("sunnylyrics.option.player_off", "Off"), ("sunnylyrics.option.player_spotify", "Spotify"), ("sunnylyrics.option.player_kopuz", "Kopuz")], 0), page: Party, tip: Some(("sunnylyrics.setting.party_player.tooltip", "In a listening party, plays the party's song on your own Spotify (Premium and your own app id) or in Kopuz, at the host's position.")) },
];

/// The Settings page's section heading a setting sits under: (lang key, English). The page shows a heading whenever
/// this changes between neighbouring rows.
pub fn section(key: &str) -> (&'static str, &'static str) {
    match key {
        "show" | "style" | "scene_colours" | "lyric_colours" | "text_colour" | "highlight_colour" | "font" | "bold" | "shadow" => ("sunnylyrics.section.lyrics", "Lyrics"),
        "corner" | "corner_always" | "duck_music" | "hide_paused" | "reduce_motion" => ("sunnylyrics.section.behaviour", "Behaviour"),
        "cat_animations" | "cat_choice" | "cat_left" | "cat_right" => ("sunnylyrics.section.cats", "Panel cats"),
        "hud_layout" | "lines_shown" => ("sunnylyrics.section.layout", "Layout"),
        "hud_position" | "hud_scale" | "bg_opacity" | "hud_x" | "hud_y" => ("sunnylyrics.section.position", "Position and size"),
        "prev_next" | "song_title" => ("sunnylyrics.section.details", "Details"),
        "world_placement" | "world_distance" | "world_height" => ("sunnylyrics.section.placement", "Placement"),
        "text_size" | "glow" | "sparkles" | "world_backdrop" | "see_through" => ("sunnylyrics.section.appearance", "Appearance"),
        "offset" | "word_offset" => ("sunnylyrics.section.timing", "Timing"),
        "music_app" | "fetch_online" | "use_local" | "plain" => ("sunnylyrics.section.source", "Music and lyrics source"),
        "party_player" => ("sunnylyrics.section.party", "Listening party"),
        _ => ("sunnylyrics.section.other", "Other"),
    }
}

pub fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

static KEYS: OnceLock<Vec<(&'static str, SettingKey)>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut keys = Vec::new();
    for d in DEFS {
        let spec = match d.kind {
            Toggle(v) => SettingSpec::toggle(d.key, d.label.0, v),
            Choice(opts, v) => SettingSpec::choice(d.key, d.label.0, opts.iter().map(|o| o.0), v as usize),
            Range(min, max, step, v, _) => SettingSpec::range(d.key, d.label.0, min, max, step, v),
            Colour(v) => SettingSpec::color(d.key, d.label.0, v),
        };
        let spec = match d.tip {
            Some(t) => spec.tooltip(t.0),
            None => spec,
        };
        if let Ok(k) = r.register_setting(spec) {
            let _ = r.categorize_setting(d.key, PAGES.iter().find(|p| p.0 == d.page).map_or("Display", |p| p.2));
            keys.push((d.key, k));
        }
    }
    let _ = KEYS.set(keys);
    // The Mods screen's Config button opens our own Settings page.
    let _ = r.register_config_screen(std::sync::Arc::new(|_h: &dyn ClientHost| {
        super::panel::open_settings_page();
        true
    }));
}

pub fn key(name: &str) -> Option<SettingKey> {
    KEYS.get()?.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

fn default_of(k: &str) -> (bool, u32, f64) {
    match def(k).map(|d| d.kind) {
        Some(Toggle(v)) => (v, 0, 0.0),
        Some(Choice(_, v)) => (false, v, 0.0),
        Some(Range(_, _, _, v, _)) => (false, 0, v),
        Some(Colour(v)) => (false, v, 0.0),
        None => (false, 0, 0.0),
    }
}

pub fn b(h: &dyn ClientHost, k: &str) -> bool {
    key(k).and_then(|key| h.setting_bool(key).ok()).unwrap_or(default_of(k).0)
}
pub fn c(h: &dyn ClientHost, k: &str) -> u32 {
    key(k).and_then(|key| h.setting_choice(key).ok()).unwrap_or(default_of(k).1)
}
pub fn f(h: &dyn ClientHost, k: &str) -> f64 {
    let (min, max) = match def(k).map(|d| d.kind) {
        Some(Range(min, max, ..)) => (min, max),
        _ => (f64::MIN, f64::MAX),
    };
    key(k).and_then(|key| h.setting_f64(key).ok()).filter(|v| v.is_finite()).unwrap_or(default_of(k).2).clamp(min, max)
}
pub fn col(h: &dyn ClientHost, k: &str) -> u32 {
    key(k).and_then(|key| h.setting_color(key).ok()).unwrap_or(default_of(k).1) & 0xFF_FFFF
}

static CACHED: std::sync::Mutex<Option<std::sync::Arc<Cfg>>> = std::sync::Mutex::new(None);

/// The settings as of the last client tick: the render hooks read this every frame instead of asking the game for
/// some 36 values each time (the 0.1 ms frame budget, 2026-11-28).
pub fn cached(h: &dyn ClientHost) -> std::sync::Arc<Cfg> {
    if let Some(c) = CACHED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return c;
    }
    refresh(h)
}

/// Read the settings now and keep them for [`cached`] (once a client tick).
pub fn refresh(h: &dyn ClientHost) -> std::sync::Arc<Cfg> {
    let c = std::sync::Arc::new(read(h));
    super::cats::set_options(c.cat_animations, c.cat_choice == 0, c.cat_pair);
    crate::platform::set_music_app(c.music_app);
    super::font::set(c.font, c.bold);
    *CACHED.lock().unwrap_or_else(|e| e.into_inner()) = Some(c.clone());
    c
}

pub fn lyrics_dir(h: &dyn ClientHost) -> std::path::PathBuf {
    h.config_dir().join("sunnylyrics").join("Lyrics")
}

pub fn read(h: &dyn ClientHost) -> Cfg {
    let mut cfg = Cfg {
        show: match c(h, "show") {
            0 => Where::Hud,
            1 => Where::World,
            _ => Where::Both,
        },
        text: col(h, "text_colour"),
        highlight: col(h, "highlight_colour"),
        shadow: b(h, "shadow"),
        anchor: match c(h, "hud_position") {
            0 => Anchor::Top,
            2 => Anchor::Left,
            3 => Anchor::Right,
            _ => Anchor::Hotbar,
        },
        hud_x: f(h, "hud_x") as f32,
        hud_y: f(h, "hud_y") as f32,
        hud_scale: f(h, "hud_scale") as f32,
        bg_opacity: f(h, "bg_opacity") as f32,
        prev_next: b(h, "prev_next"),
        song_title: b(h, "song_title"),
        layout: match c(h, "hud_layout") {
            1 => Layout::Card,
            2 => Layout::Compact,
            3 => Layout::Floating,
            4 => Layout::Strip,
            _ => Layout::Ribbon,
        },
        lines_shown: match c(h, "lines_shown") {
            0 => 1,
            2 => 5,
            _ => 3,
        },
        corner: match c(h, "corner") {
            0 => Corner::Off,
            2 => Corner::TopLeft,
            _ => Corner::TopRight,
        },
        corner_always: b(h, "corner_always"),
        duck_music: b(h, "duck_music"),
        hide_paused: b(h, "hide_paused"),
        word_offset: f(h, "word_offset").round() as i64,
        follow: false,
        placement: match c(h, "world_placement") {
            1 => Placement::Sky,
            _ => Placement::Ahead,
        },
        world_distance: f(h, "world_distance"),
        world_height: f(h, "world_height"),
        world_backdrop: b(h, "world_backdrop"),
        see_through: b(h, "see_through"),
        world_ambient: false,
        lyric_colours: c(h, "lyric_colours").min(1),
        cat_pair: [(c(h, "cat_left") as usize).min(COAT_OPTIONS.len() - 1), (c(h, "cat_right") as usize).min(COAT_OPTIONS.len() - 1)],
        music_app: c(h, "music_app").min(3) as u8,
        font: (c(h, "font") as usize).min(FONT_OPTIONS.len() - 1),
        bold: b(h, "bold"),
        party_player: match c(h, "party_player") {
            1 => PartyPlayer::Spotify,
            2 => PartyPlayer::Kopuz,
            _ => PartyPlayer::Off,
        },
        style: crate::logic::style::Style::from_index(c(h, "style")),
        sparkles: b(h, "sparkles"),
        cat_animations: b(h, "cat_animations"),
        cat_choice: c(h, "cat_choice").min(1),
        text_size: f(h, "text_size"),
        glow: c(h, "glow").min(2),
        scene_colours: c(h, "scene_colours").min(2),
        reduce_motion: b(h, "reduce_motion"),
        engine: EngineCfg {
            fetch_online: b(h, "fetch_online"),
            use_local: b(h, "use_local"),
            spread_plain: c(h, "plain") == 0,
            offset_ms: f(h, "offset").round() as i64,
            lyrics_dir: lyrics_dir(h),
        },
    };
    cfg.world_ambient = cfg.lyric_colours == 0 && uses_fixed_colours(&cfg);
    cfg
}

/// The value a setting shows.
pub fn value_text(h: &dyn ClientHost, d: &Def) -> String {
    match d.kind {
        Toggle(_) => {
            if b(h, d.key) {
                super::tr("sunnylyrics.value.on", "On")
            } else {
                super::tr("sunnylyrics.value.off", "Off")
            }
        }
        Choice(opts, _) => {
            let i = (c(h, d.key) as usize).min(opts.len() - 1);
            super::tr(opts[i].0, opts[i].1)
        }
        Range(_, _, step, _, unit) => {
            let v = f(h, d.key);
            if step >= 1.0 {
                let n = v.round() as i64;
                if n == 0 { format!("0{unit}") } else { format!("{n:+}{unit}") }
            } else {
                format!("{v:.2}{unit}")
            }
        }
        Colour(_) => String::new(),
    }
}

/// Click on a setting's main button: flip, next option, next colour.
pub fn cycle(h: &mut dyn ClientHost, d: &Def) {
    let Some(k) = key(d.key) else { return };
    let v = match d.kind {
        Toggle(_) => SettingValue::Toggle(!b(&*h, d.key)),
        Choice(opts, _) => SettingValue::Choice(((c(&*h, d.key) as usize) + 1) % opts.len()),
        Colour(_) => {
            let now = col(&*h, d.key);
            let i = COLOURS.iter().position(|c| *c == now).map_or(0, |i| (i + 1) % COLOURS.len());
            SettingValue::Color(COLOURS[i])
        }
        Range(..) => return,
    };
    let _ = h.set_setting(k, v);
}

/// A range setting moved by `steps` steps.
/// Set colour setting `d` to `rgb` (the colour picker).
pub fn set_colour(h: &mut dyn ClientHost, d: &Def, rgb: u32) {
    if let Some(k) = key(d.key) {
        let _ = h.set_setting(k, SettingValue::Color(rgb & 0xFF_FFFF));
    }
}

pub fn step(h: &mut dyn ClientHost, d: &Def, steps: f64) {
    let (Some(k), Range(min, max, step, ..)) = (key(d.key), d.kind) else { return };
    let v = ((f(&*h, d.key) + steps * step) / step).round() * step;
    let _ = h.set_setting(k, SettingValue::Range(v.clamp(min, max)));
}

/// A look preset (the Presets tab): style, font, bold, text and highlight colours and world glow, in one click.
pub struct Look {
    pub name: (&'static str, &'static str),
    /// `Style` index (0 Classic, 1 Vibrant, 2 Rainbow, 3 Album, 4 Scene) and `font::FONTS` index.
    pub style: u32,
    pub font: u32,
    pub bold: bool,
    pub text: u32,
    pub highlight: u32,
    /// 0 off, 1 soft, 2 strong.
    pub glow: u32,
}

pub const LOOKS: &[Look] = &[
    Look { name: ("sunnylyrics.look.clean", "Clean"), style: 0, font: 0, bold: false, text: 0xE8F1FF, highlight: 0x9FD3FF, glow: 0 },
    Look { name: ("sunnylyrics.look.neon", "Neon"), style: 0, font: 1, bold: false, text: 0xC9A8FF, highlight: 0xFF6BF3, glow: 2 },
    Look { name: ("sunnylyrics.look.music", "MUSIC"), style: 0, font: 6, bold: false, text: 0xFFF1D6, highlight: 0xFFD54A, glow: 1 },
    Look { name: ("sunnylyrics.look.rainbow", "Rainbow wave"), style: 2, font: 0, bold: true, text: 0xFFFFFF, highlight: 0xFFD54A, glow: 1 },
    Look { name: ("sunnylyrics.look.karaoke", "Karaoke"), style: 0, font: 0, bold: true, text: 0xFFFFFF, highlight: 0xFF9A3D, glow: 0 },
    Look { name: ("sunnylyrics.look.sunset", "Sunset"), style: 1, font: 7, bold: false, text: 0xFFE3C2, highlight: 0xFF7A59, glow: 1 },
    Look { name: ("sunnylyrics.look.retro", "RETRO"), style: 0, font: 4, bold: false, text: 0x9BF5C8, highlight: 0x4DE0B0, glow: 1 },
    Look { name: ("sunnylyrics.look.midnight", "Midnight"), style: 0, font: 10, bold: false, text: 0x9DB4FF, highlight: 0xD8E4FF, glow: 1 },
    Look { name: ("sunnylyrics.look.dreamy", "Dreamy"), style: 0, font: 8, bold: false, text: 0xD9C8FF, highlight: 0xF4A8FF, glow: 1 },
    Look { name: ("sunnylyrics.look.poster", "POSTER"), style: 0, font: 3, bold: false, text: 0xFFD54A, highlight: 0xFF5C8A, glow: 0 },
];

fn set_value(h: &mut dyn ClientHost, k: &str, v: SettingValue) {
    if let Some(key) = key(k) {
        let _ = h.set_setting(key, v);
    }
}

/// Use look `i` (its colours as fixed colours).
pub fn apply_look(h: &mut dyn ClientHost, i: usize) {
    let Some(l) = LOOKS.get(i) else { return };
    set_value(h, "style", SettingValue::Choice(l.style as usize));
    set_value(h, "font", SettingValue::Choice(l.font as usize));
    set_value(h, "bold", SettingValue::Toggle(l.bold));
    set_value(h, "text_colour", SettingValue::Color(l.text));
    set_value(h, "highlight_colour", SettingValue::Color(l.highlight));
    set_value(h, "glow", SettingValue::Choice(l.glow as usize));
    set_value(h, "lyric_colours", SettingValue::Choice(1));
}

/// The look the settings are on now, if any.
pub fn look_now(cfg: &Cfg) -> Option<usize> {
    LOOKS.iter().position(|l| {
        cfg.style.index() == l.style && cfg.font == l.font as usize && cfg.bold == l.bold && cfg.text & 0xFF_FFFF == l.text && cfg.highlight & 0xFF_FFFF == l.highlight && cfg.glow == l.glow && cfg.lyric_colours == 1
    })
}

/// Set choice setting `k` to option `v`.
pub fn set_choice(h: &mut dyn ClientHost, k: &str, v: u32) {
    if let Some(key) = key(k) {
        let _ = h.set_setting(key, SettingValue::Choice(v as usize));
    }
}

/// One of the `;` panel's Placement presets: its name (lang key, English) and the show, HUD layout and world placement
/// options it sets (`None` leaves that setting as it is).
pub struct Preset {
    pub name: (&'static str, &'static str),
    pub show: u32,
    pub layout: Option<u32>,
    pub place: Option<u32>,
}

const fn preset(key: &'static str, en: &'static str, show: u32, layout: Option<u32>, place: Option<u32>) -> Preset {
    Preset { name: (key, en), show, layout, place }
}

pub const PRESETS: [Preset; 3] = [
    preset("sunnylyrics.preset.ahead", "Ahead", 1, None, Some(0)),
    preset("sunnylyrics.preset.sky", "Sky", 1, None, Some(1)),
    // HUD keeps the chosen layout (Ribbon, Card...).
    preset("sunnylyrics.preset.hud", "HUD", 0, None, None),
];

/// The preset the settings match now (world: by placement), if any.
pub fn preset_now(h: &dyn ClientHost) -> Option<usize> {
    let (show, place) = (c(h, "show"), c(h, "world_placement"));
    match show {
        0 => Some(2),
        1 => PRESETS.iter().position(|p| p.show == 1 && p.place == Some(place.min(1))),
        _ => None,
    }
}

/// Switch to the next preset.
pub fn next_preset(h: &mut dyn ClientHost) {
    let i = preset_now(&*h).map_or(0, |i| (i + 1) % PRESETS.len());
    let Preset { show, layout, place, .. } = PRESETS[i];
    set_choice(h, "show", show);
    if let Some(v) = layout {
        set_choice(h, "hud_layout", v);
    }
    if let Some(v) = place {
        set_choice(h, "world_placement", v);
    }
}

/// Back to the default.
pub fn reset(h: &mut dyn ClientHost, d: &Def) {
    let Some(k) = key(d.key) else { return };
    let v = match d.kind {
        Toggle(v) => SettingValue::Toggle(v),
        Choice(_, v) => SettingValue::Choice(v as usize),
        Range(_, _, _, v, _) => SettingValue::Range(v),
        Colour(v) => SettingValue::Color(v),
    };
    let _ = h.set_setting(k, v);
}

/// A plain `Cfg` for tests.
#[cfg(test)]
pub fn test_cfg() -> Cfg {
    Cfg {
        show: Where::Both,
        text: 0xFFFFFF,
        highlight: 0xFFD54A,
        shadow: true,
        anchor: Anchor::Top,
        hud_x: 0.0,
        hud_y: 0.0,
        hud_scale: 1.0,
        bg_opacity: 0.5,
        prev_next: true,
        song_title: true,
        layout: Layout::Ribbon,
        lines_shown: 3,
        corner: Corner::TopLeft,
        corner_always: true,
        duck_music: false,
        hide_paused: false,
        word_offset: 0,
        follow: false,
        placement: Placement::Ahead,
        world_distance: 15.0,
        world_height: 0.0,
        world_backdrop: false,
        see_through: false,
        world_ambient: false,
        lyric_colours: 1,
        cat_pair: [0, 1],
        music_app: 0,
        font: 0,
        bold: false,
        party_player: PartyPlayer::Off,
        style: crate::logic::style::Style::Classic,
        sparkles: false,
        cat_animations: false,
        cat_choice: 0,
        text_size: 1.0,
        glow: 1,
        scene_colours: 0,
        engine: EngineCfg { fetch_online: false, use_local: false, spread_plain: false, offset_ms: 0, lyrics_dir: std::path::PathBuf::new() },
    }
}
