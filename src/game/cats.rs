//! The two Sunrise cats (the website's and the launcher's Siamese and tabby) sitting on the lyrics panel's title bar.
//!
//! Behind one switch, [`CATS`] (Sunrise mods can't use Cargo features), so a later version can drop them cleanly:
//! remove this module, `cat_pixels.rs`, its one call in `panel::frame`, `assets/sunnylyrics/textures/gui/cat/` and the
//! credits in NOTICE and README.
//!
//! The pictures are rendered once from the Sunrise launcher's `src/cat.rs` (its `picture` of the rest poses, itself
//! ported from sunrise-org/sunny `frontend/site/art/cat.ts`), by a throwaway tool: no launcher code ships here.
//! Cat art by xmilon (Sunrise team), from Sunrise (The Sunrise contributors), used with permission; Required Notice: Copyright The Sunrise contributors
//! (https://github.com/sunrise-org/sunrise-launcher), PolyForm Shield 1.0.0. Added 2026-11-27; the artist
//! said "go ahead".
//!
//! Drawn as filled pixel runs (`cat_pixels.rs`), not as a texture: the panel's background pass didn't show the PNG
//! textures in the 2026-11-27 test.

use super::cat_pixels::{SIAMESE_SIT, TABBY_LOAF};
use mod_api::*;

/// Whether the cats are drawn.
pub const CATS: bool = true;

/// A picture's size in texels (the launcher's 48 x 35 cat frame, ground shadow on the last row).
const PIC_W: f32 = 48.0;
const PIC_H: f32 = 35.0;

fn draw(d: &mut dyn DrawContext, runs: &[(u8, u8, u8, u32)], [x, y]: [f32; 2], scale: f32) {
    for &(rx, ry, n, argb) in runs {
        d.fill([x + rx as f32 * scale, y + ry as f32 * scale, n as f32 * scale, scale], argb);
    }
}

/// The cats on the panel's title bar `[x, y, w, h]`: the tabby loafing at the left, the Siamese sitting at the right
/// (both facing right, as on the site), standing on the bar at 3/4 size. With no room above the window (a large GUI
/// scale puts it near the top: why they didn't show in the 2026-11-27 test) they sit inside the bar, smaller, after
/// the title (`title_end`).
pub fn on_title_bar(d: &mut dyn DrawContext, screen_top: f32, [x, y, w, h]: [f32; 4], title_end: f32) {
    let room = y - screen_top;
    if room >= PIC_H * 0.75 - 2.0 {
        let s = 0.75;
        let top = y - PIC_H * s + 2.0 * s;
        draw(d, TABBY_LOAF, [x + 10.0, top], s);
        draw(d, SIAMESE_SIT, [x + w - 10.0 - PIC_W * s, top], s);
    } else {
        let s = (h - 2.0) / PIC_H;
        let top = y + h - PIC_H * s;
        draw(d, TABBY_LOAF, [title_end + 4.0, top], s);
        draw(d, SIAMESE_SIT, [title_end + 4.0 + PIC_W * s * 0.8, top], s);
    }
}
