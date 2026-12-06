//! The lyric font (2026-12-06): the game's own, or one of the mod's fonts (free fonts under the SIL Open Font Licence
//! or Apache 2.0, in `assets/sunnylyrics/font`, credited in `NOTICE`), and bold. Every lyric text the mod makes (HUD
//! lines and glyphs, world lines and glyphs, Scene rows) comes from [`text`]; a change clears the measured widths and
//! the retained meshes so they are made again in the new font.

use crate::sunrise::*;
use std::sync::Mutex;

/// The font ids, in the order of `settings::FONT_OPTIONS` (None: the game's default font).
pub const FONTS: [Option<&str>; 11] = [
    None,
    Some("sunnylyrics:neon"),
    Some("sunnylyrics:neon_script"),
    Some("sunnylyrics:arcade"),
    Some("sunnylyrics:terminal"),
    Some("sunnylyrics:pixel"),
    Some("sunnylyrics:sign"),
    Some("sunnylyrics:retro"),
    Some("sunnylyrics:handwritten"),
    Some("sunnylyrics:marker"),
    Some("sunnylyrics:space"),
];

static NOW: Mutex<(usize, bool)> = Mutex::new((0, false));

/// Set the font and bold (on each client tick); a change clears what was made in the old font.
pub fn set(font: usize, bold: bool) {
    let font = font.min(FONTS.len() - 1);
    {
        let mut g = NOW.lock().unwrap_or_else(|e| e.into_inner());
        if *g == (font, bold) {
            return;
        }
        *g = (font, bold);
    }
    super::hud::font_changed();
    super::meshes::forget_all();
}

fn now() -> (usize, bool) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether lyrics draw in anything but the plain default font.
pub fn active() -> bool {
    let (f, bold) = now();
    f != 0 || bold
}

/// The font to measure with.
pub fn id() -> Identifier {
    let id = FONTS[now().0].unwrap_or("minecraft:default");
    Identifier::parse_namespaced(id).unwrap_or_else(|| Identifier::parse_namespaced("minecraft:default").expect("valid id"))
}

/// `s` as lyric text: in the lyric font, bold when set.
pub fn text(s: &str) -> Text {
    let (f, bold) = now();
    if f == 0 && !bold {
        return Text::literal(s);
    }
    let mut st = TextStyle::default();
    st.font = FONTS[f].map(str::to_string);
    if bold {
        st.bold = Some(true);
    }
    Text::literal(s).with_style(st)
}

/// `s` as world lyric text: the same font made at a much higher resolution (`<font>_world.json`, about 120 texels a
/// glyph), since a world line can fill the screen and the GUI copy (4 texels a pixel) went blurry and blocky there
/// (PC shots 2026-12-06). The widths are the same as the GUI copy's.
pub fn world_text(s: &str) -> Text {
    let (f, bold) = now();
    if f == 0 && !bold {
        return Text::literal(s);
    }
    let mut st = TextStyle::default();
    st.font = FONTS[f].map(|id| format!("{id}_world"));
    if bold {
        st.bold = Some(true);
    }
    Text::literal(s).with_style(st)
}

/// The style for a styled Scene row: the lyric font and bold on top of `st`.
pub fn apply(st: &mut TextStyle) {
    let (f, bold) = now();
    if let Some(id) = FONTS[f] {
        st.font = Some(id.to_string());
    }
    if bold {
        st.bold = Some(true);
    }
}

/// `text`'s width in GUI pixels in the lyric font (`d.text_width` for the plain default font).
pub fn width(d: &dyn DrawContext, s: &str) -> f32 {
    if !active() {
        return d.text_width(s);
    }
    d.with_tooltip_font(&id(), |f| f.width(&text(s)).unwrap_or(0) as f32)
}
