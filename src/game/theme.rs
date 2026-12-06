//! The Sunrise launcher's look (its default "Dawn" theme: warm dark glass, a sunrise sky, an orange accent), so the
//! panel and the HUD cards match the launcher and the website (2026-11-27 feedback). Colours as the launcher's
//! `themes.rs` and `paint.rs` define them; drawn with plain fills and gradients.

use crate::sunrise::*;

/// The sky behind the window, top to bottom.
pub const SKY: [u32; 6] = [0x1F1A1C, 0x2C2427, 0x3B2F2E, 0x5A4034, 0x8F5E3E, 0xD9935A];
/// Glass card and its raised (selected) shade.
pub const CARD: u32 = 0x362C2F;
#[allow(dead_code)]
pub const CARD_RAISED: u32 = 0x43373A;
const CARD_ALPHA: f32 = 0.88;
/// Hairlines: a warm light at 12 %.
pub const STROKE: u32 = 0xF7C9A2;
/// The accent (fills, the Play button) and its light shade (text, rings, bars).
pub const ACCENT: u32 = 0xB4552F;
pub const ACCENT_HI: u32 = 0xF4B98C;
pub const TEXT: u32 = 0xFBF1E6;
pub const TEXT2: u32 = 0xEADCCF;
pub const MUTED: u32 = 0xD2C1B6;

pub fn argb(rgb: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (rgb & 0xFF_FFFF)
}

/// Fill every `(rect, argb)` in order in ONE GUI draw (two triangles a rectangle): the 0.1 ms frame budget, a host
/// call each was most of a card's cost. Falls back to one `fill` a rectangle if the group is refused.
pub fn fills(d: &mut dyn DrawContext, rects: &[([f32; 4], u32)]) {
    let mut tris: Vec<[GuiVertex; 3]> = Vec::with_capacity(rects.len() * 2);
    for &([x, y, w, h], argb) in rects {
        if w <= 0.0 || h <= 0.0 || argb >> 24 == 0 {
            continue;
        }
        let v = |x: f32, y: f32| GuiVertex { pos: [x, y], argb };
        tris.push([v(x, y), v(x + w, y), v(x + w, y + h)]);
        tris.push([v(x, y), v(x + w, y + h), v(x, y + h)]);
    }
    if tris.is_empty() {
        return;
    }
    if d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.triangles(&tris)).is_err() {
        for &(r, a) in rects {
            d.fill(r, a);
        }
    }
}

/// A glass card: the Dawn card colour with a 1 px warm hairline and slightly cut corners, at `alpha` (0..1).
pub fn card(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let fill = argb(CARD, CARD_ALPHA * a);
    let edge = argb(STROKE, 0.22 * a);
    fills(
        d,
        &[
            ([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fill),
            ([x + 2.0, y, w - 4.0, 1.0], edge),
            ([x + 2.0, y + h - 1.0, w - 4.0, 1.0], edge),
            ([x, y + 2.0, 1.0, h - 4.0], edge),
            ([x + w - 1.0, y + 2.0, 1.0, h - 4.0], edge),
            // The corner pixels, so the hairline turns the corner.
            ([x + 1.0, y + 1.0, 1.0, 1.0], edge),
            ([x + w - 2.0, y + 1.0, 1.0, 1.0], edge),
            ([x + 1.0, y + h - 2.0, 1.0, 1.0], edge),
            ([x + w - 2.0, y + h - 2.0, 1.0, 1.0], edge),
        ],
    );
}

/// The sunrise sky in `rect`: the six stops as five vertical gradients.
pub fn sky(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], alpha: f32) {
    let band = h / (SKY.len() - 1) as f32;
    for i in 0..SKY.len() - 1 {
        let top = y + band * i as f32;
        let bottom = if i == SKY.len() - 2 { y + h } else { (top + band).round() };
        d.fill_gradient([x, top.round(), w, bottom - top.round()], argb(SKY[i], alpha), argb(SKY[i + 1], alpha));
    }
}

/// The accent title bar: a gradient from the light accent to the accent, with a soft glow line under it.
pub fn title_bar(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    d.fill_gradient([x, y, w, h], argb(0xC8693F, 1.0), argb(ACCENT, 1.0));
    d.fill([x, y, w, 1.0], argb(ACCENT_HI, 0.55));
    d.fill([x, y + h, w, 1.0], argb(0x000000, 0.35));
}

/// A section heading: light-accent caps text over a hairline.
#[allow(dead_code)]
pub fn heading(d: &mut dyn DrawContext, [x, y]: [f32; 2], w: f32, text: &str) {
    d.text(text, [x, y], argb(ACCENT_HI, 1.0), false);
    d.fill([x, y + 9.0, w, 1.0], argb(STROKE, 0.18));
}
