//! The now-playing card's backdrop and colour swatch as one dynamic texture (0.1.4): baked on the client tick when
//! the swatch's colours change (or the cover arrives or goes) and drawn with one blit, instead of a fill per band row.
//! Baked at one texel per GUI pixel from the very fills it replaces, so it is exact at GUI scale 1 and above it only
//! the swatch's slanted band edges can sit a pixel off. While the card fades, and whenever there is no texture, the
//! fills draw it as before.

use super::hud::{TOAST_H, TOAST_W, swatch};
use super::theme;
use crate::sunrise::*;
use std::sync::Mutex;

const ID: &str = "sunnylyrics:dynamic/card";
const W: u32 = TOAST_W as u32;
const H: u32 = TOAST_H as u32;

/// What the texture shows: the card, with the swatch in these colours, or without one (the cover covers that square).
pub type Key = Option<[u32; 3]>;

pub fn key(cover: bool, pal: &[u32; 3]) -> Key {
    (!cover).then_some(*pal)
}

struct Cache {
    /// What is on the GPU now.
    baked: Option<Key>,
    /// What the game refused: not tried again until something else is wanted.
    failed: Option<Key>,
    created: bool,
}

impl Cache {
    const fn new() -> Cache {
        Cache { baked: None, failed: None, created: false }
    }

    /// Bake and `upload` (told whether the texture exists) only when `want` is neither shown nor refused.
    fn step(&mut self, want: Key, upload: impl FnOnce(bool, &[u8]) -> bool) {
        if self.baked == Some(want) || self.failed == Some(want) {
            return;
        }
        if upload(self.created, &bake(want)) {
            (self.baked, self.failed, self.created) = (Some(want), None, true);
        } else {
            (self.baked, self.failed) = (None, Some(want));
        }
    }
}

static CACHE: Mutex<Cache> = Mutex::new(Cache::new());

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

fn id() -> Option<&'static Identifier> {
    static PARSED: std::sync::OnceLock<Option<Identifier>> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| Identifier::parse_namespaced(ID)).as_ref()
}

/// The fills the card is made of, collected.
#[derive(Default)]
struct Rects(Vec<([f32; 4], u32)>);

impl DrawContext for Rects {
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        self.0.push((rect, argb));
    }
}

/// The card's pixels (RGBA, straight alpha): its fills laid over each other, a pixel being in a rect when its centre is.
fn bake(key: Key) -> Vec<u8> {
    let mut r = Rects::default();
    theme::card(&mut r, [0.0, 0.0, TOAST_W, TOAST_H], 1.0);
    if let Some(pal) = key {
        swatch(&mut r, 4.0, 4.0, TOAST_H - 8.0, &pal, 1.0);
    }
    let mut out = vec![0u8; (W * H * 4) as usize];
    for ([x, y, w, h], argb) in r.0 {
        let [a, red, green, blue] = argb.to_be_bytes();
        let span = |from: f32, len: f32, max: u32| ((from - 0.5).ceil().max(0.0) as u32)..((from + len - 0.5).ceil().max(0.0) as u32).min(max);
        for py in span(y, h, H) {
            for px in span(x, w, W) {
                let i = ((py * W + px) * 4) as usize;
                over(&mut out[i..i + 4], [red, green, blue, a]);
            }
        }
    }
    out
}

/// Source over destination, both straight alpha.
fn over(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as u32;
    if sa == 255 || dst[3] == 0 {
        dst.copy_from_slice(&src);
        return;
    }
    // Alphas in 1/255², so the colour mix divides only once.
    let (s, d) = (sa * 255, dst[3] as u32 * (255 - sa));
    let total = s + d;
    for c in 0..3 {
        dst[c] = ((src[c] as u32 * s + dst[c] as u32 * d + total / 2) / total) as u8;
    }
    dst[3] = ((total + 127) / 255) as u8;
}

/// Client tick: bake and upload what the card should show, if it is not there yet.
pub fn tick(host: &mut dyn ClientHost, want: Key) {
    let Some(id) = id() else { return };
    cache().step(want, |created, rgba| {
        let r = if created { host.update_dynamic_texture(id, W, H, rgba) } else { host.create_dynamic_texture(id, W, H, 1, rgba) };
        match r {
            // Lost with the graphics device: make it again.
            Err(DynamicTextureError::Unknown) => host.create_dynamic_texture(id, W, H, 1, rgba),
            Err(DynamicTextureError::NameTaken) => host.update_dynamic_texture(id, W, H, rgba),
            r => r,
        }
        .is_ok()
    });
}

/// The game is closing: free the texture.
pub fn release(host: &mut dyn ClientHost) {
    let mut c = cache();
    if c.created
        && let Some(id) = id()
    {
        let _ = host.release_dynamic_texture(id);
    }
    *c = Cache::new();
}

/// Draw the opaque card at `[x, y]` from the texture; false when it does not hold `want` (draw the fills instead).
pub fn draw(d: &mut dyn DrawContext, want: Key, [x, y]: [f32; 2]) -> bool {
    if cache().baked != Some(want) {
        return false;
    }
    let Some(id) = id() else { return false };
    let size = [W as i32, H as i32];
    let r = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.texture(id, [x, y, TOAST_W, TOAST_H], GuiBlitRegion::new([0.0, 0.0], size, size), 0xFFFF_FFFF));
    if let Err(e) = r {
        let mut c = cache();
        c.baked = None;
        // A texture the game lost is made again on the next tick; any other refusal stays with the fills.
        if !matches!(e, GuiDrawError::UnknownTexture) {
            c.failed = Some(want);
        }
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALS: [[u32; 3]; 2] = [[0xFF4FA3, 0xFFD54A, 0x3366CC], [0x101010, 0x808080, 0xF0F0F0]];

    /// The fills the corner card drew before the texture.
    fn old_fills(key: Key) -> Vec<([f32; 4], u32)> {
        let mut r = Rects::default();
        theme::card(&mut r, [0.0, 0.0, TOAST_W, TOAST_H], 1.0);
        if let Some(pal) = key {
            swatch(&mut r, 4.0, 4.0, TOAST_H - 8.0, &pal, 1.0);
        }
        r.0
    }

    /// Those fills painted at `scale` device pixels a GUI pixel, blended in floating point: RGBA, straight alpha.
    fn paint(fills: &[([f32; 4], u32)], scale: u32) -> Vec<[f64; 4]> {
        let (w, h) = (W * scale, H * scale);
        let mut g = vec![[0.0f64; 4]; (w * h) as usize];
        for &(r, argb) in fills {
            let [a, red, green, blue] = argb.to_be_bytes().map(f64::from);
            for py in 0..h {
                for px in 0..w {
                    let (cx, cy) = ((px as f32 + 0.5) / scale as f32, (py as f32 + 0.5) / scale as f32);
                    if cx < r[0] || cx >= r[0] + r[2] || cy < r[1] || cy >= r[1] + r[3] {
                        continue;
                    }
                    let p = &mut g[(py * w + px) as usize];
                    let sa = a / 255.0;
                    let da = p[3] / 255.0 * (1.0 - sa);
                    let out = sa + da;
                    if out > 0.0 {
                        *p = [(red * sa + p[0] * da) / out, (green * sa + p[1] * da) / out, (blue * sa + p[2] * da) / out, out * 255.0];
                    }
                }
            }
        }
        g
    }

    fn same(a: [f64; 4], texel: &[u8]) -> bool {
        (0..4).all(|c| (a[c] - texel[c] as f64).abs() <= 0.51)
    }

    fn texel(tex: &[u8], x: u32, y: u32) -> &[u8] {
        &tex[((y * W + x) * 4) as usize..][..4]
    }

    #[test]
    fn texture_is_the_old_painting_at_gui_scale_1() {
        for k in [None, Some(PALS[0]), Some(PALS[1])] {
            let (tex, old) = (bake(k), paint(&old_fills(k), 1));
            assert_eq!(tex.len(), (W * H * 4) as usize);
            for y in 0..H {
                for x in 0..W {
                    assert!(same(old[(y * W + x) as usize], texel(&tex, x, y)), "{k:?} at {x},{y}: {:?} / {:?}", old[(y * W + x) as usize], texel(&tex, x, y));
                }
            }
        }
    }

    /// Blown up nearest, the texture differs from the fills only on edge pixels: where it does, it shows the colour
    /// the fills had one device pixel away.
    #[test]
    fn texture_differs_only_on_edges_at_gui_scales_2_and_3() {
        for scale in [2u32, 3] {
            for pal in PALS {
                let (tex, old) = (bake(Some(pal)), paint(&old_fills(Some(pal)), scale));
                let (w, h) = (W * scale, H * scale);
                let mut off = 0;
                for y in 0..h {
                    for x in 0..w {
                        let new = texel(&tex, x / scale, y / scale);
                        if same(old[(y * w + x) as usize], new) {
                            continue;
                        }
                        off += 1;
                        let near = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|ny| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|nx| same(old[(ny * w + nx) as usize], new)));
                        assert!(near, "scale {scale} at {x},{y}");
                    }
                }
                // Two slanted edges in a 32 px square.
                assert!(off <= 2 * 32 * scale, "scale {scale}: {off} pixels");
            }
        }
        // Without the swatch every edge is on a GUI pixel: no difference at all.
        let (tex, old) = (bake(None), paint(&old_fills(None), 3));
        assert!((0..H * 3).all(|y| (0..W * 3).all(|x| same(old[(y * W * 3 + x) as usize], texel(&tex, x / 3, y / 3)))));
    }

    #[test]
    fn rebakes_only_when_the_key_changes() {
        let mut c = Cache::new();
        let mut uploads = Vec::new();
        let (a, b) = (Some(PALS[0]), Some(PALS[1]));
        for want in [a, a, a, b, b, None, None, a] {
            c.step(want, |created, _| {
                uploads.push((created, want));
                true
            });
        }
        assert_eq!(uploads, [(false, a), (true, b), (true, None), (true, a)]);
        // A refused bake is not tried every tick; the next change is.
        let mut tries = 0;
        for want in [b, b, b, None] {
            c.step(want, |_, _| {
                tries += 1;
                false
            });
        }
        assert_eq!((tries, c.baked), (2, None));
        assert_eq!(key(true, &PALS[0]), None);
        assert_eq!(key(false, &PALS[0]), a);
    }

    /// Counts the calls into the game; a `draw_gui` group is taken as accepted.
    #[derive(Default)]
    struct Calls {
        fills: usize,
        groups: usize,
    }

    impl DrawContext for Calls {
        fn fill(&mut self, _: [f32; 4], _: u32) {
            self.fills += 1;
        }
        fn draw_gui(&mut self, _: &mut dyn FnMut(&mut dyn GuiCanvas) -> Result<(), GuiDrawError>) -> Result<(), GuiDrawError> {
            self.groups += 1;
            Ok(())
        }
    }

    /// The only test on the shared cache.
    #[test]
    fn one_group_replaces_the_cards_fills() {
        let want = key(false, &PALS[0]);
        let mut before = Calls::default();
        assert!(!draw(&mut before, want, [0.0, 0.0]), "nothing baked yet");
        theme::card(&mut before, [0.0, 0.0, TOAST_W, TOAST_H], 1.0);
        swatch(&mut before, 4.0, 4.0, TOAST_H - 8.0, &PALS[0], 1.0);
        cache().step(want, |_, _| true);
        let mut after = Calls::default();
        assert!(draw(&mut after, want, [0.0, 0.0]));
        assert!(!draw(&mut after, key(false, &PALS[1]), [0.0, 0.0]), "another palette: fills until baked");
        // The blit is one group and one call in it.
        let (old, new) = (before.fills + before.groups, after.fills + 2 * after.groups);
        println!("card host calls a frame: {old} -> {new}");
        assert_eq!((after.fills, after.groups), (0, 1));
        assert!(old - new >= 40, "{old} -> {new}");
        *cache() = Cache::new();
    }
}
