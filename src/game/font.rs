//! The lyric font (2026-12-06): the game's own, or one of the mod's fonts (free fonts under the SIL Open Font Licence
//! or Apache 2.0, in `assets/sunnylyrics/font`, credited in `NOTICE`), and bold. Every lyric text the mod makes (HUD
//! lines and glyphs, world lines and glyphs, Scene rows) comes from [`text`]; a change clears the measured widths and
//! the retained meshes so they are made again in the new font.

use crate::sunrise::*;

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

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

/// The lyric font and bold, packed (font << 1 | bold): read many times a frame, so an atomic, not a lock.
static NOW: AtomicU32 = AtomicU32::new(0);

/// Set the font and bold (on each client tick); a change clears what was made in the old font.
pub fn set(font: usize, bold: bool) {
    let font = font.min(FONTS.len() - 1);
    if NOW.swap((font as u32) << 1 | u32::from(bold), Ordering::Relaxed) == (font as u32) << 1 | u32::from(bold) {
        return;
    }
    super::hud::font_changed();
    super::meshes::forget_all();
}

pub fn now() -> (usize, bool) {
    let v = NOW.load(Ordering::Relaxed);
    ((v >> 1) as usize, v & 1 == 1)
}

/// Whether lyrics draw in anything but the plain default font.
pub fn active() -> bool {
    let (f, bold) = now();
    f != 0 || bold
}

/// Whether lyrics draw in one of the mod's fonts (not the game's own, bold or not). Those fonts carry Arabic,
/// Cyrillic and Japanese/Chinese fallbacks in their own look, so lines in those scripts take the font too.
pub fn styled() -> bool {
    now().0 != 0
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
    st.font = FONTS[f].map(|id| format!("{id}{}", TIERS[usize::from(TIER.load(Ordering::Relaxed)).min(TIERS.len() - 1)].1));
    if bold {
        st.bold = Some(true);
    }
    Text::literal(s).with_style(st)
}

/// The world copies of each font: about this many texels to the em, and the file suffix. A line picks the smallest
/// that is at least as sharp as it shows on screen (2026-12-06: "as crisp as the HUD even when close"). Every glyph
/// shares the engine's one 512-row glyph strip, so the biggest is kept for short lines (it fits two rows of glyphs).
pub const TIERS: [(f32, &str); 3] = [(128.0, "_world"), (184.0, "_world2"), (248.0, "_world3")];
/// The most distinct characters a line may have for each copy (they must all fit the strip at once, with the HUD's
/// glyphs), and each font's biggest copy: the tall script fonts and the 8-bit one stop at the middle one (measured
/// from the glyph outlines: at 248 texels Pacifico and Neonderthaw fit one row of glyphs, Press Start 2P about 40).
const TIER_CHARS: [usize; 3] = [usize::MAX, 40, 22];
const MAX_TIER: [usize; 11] = [0, 2, 1, 1, 2, 2, 2, 2, 1, 2, 2];
static TIER: AtomicU8 = AtomicU8::new(0);
/// The window's height in pixels (from the client tick), for how big a world line shows.
pub static WINDOW_H: AtomicU32 = AtomicU32::new(1080);

/// The world copy for a line whose font pixel shows `screen_px` pixels tall, with `distinct` different characters:
/// switches to it (dropping world meshes made in another) when it differs.
pub fn pick_world_tier(screen_px: f32, distinct: usize) {
    let f = now().0.min(SIZES.len() - 1);
    let need = screen_px * SIZES[f] * 0.85;
    let mut t = TIERS.iter().position(|(texels, _)| *texels >= need).unwrap_or(TIERS.len() - 1).min(MAX_TIER[f]);
    while t > 0 && distinct > TIER_CHARS[t] {
        t -= 1;
    }
    if TIER.swap(t as u8, Ordering::Relaxed) != t as u8 {
        super::meshes::forget_world();
    }
}

/// Each font's em size in GUI pixels (its json `size`), in `FONTS` order.
const SIZES: [f32; 11] = [8.0, 11.0, 15.0, 8.0, 12.0, 8.0, 10.0, 11.0, 11.0, 11.0, 10.0];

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
