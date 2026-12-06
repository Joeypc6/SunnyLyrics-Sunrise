//! The frame-cost rules (spec `performance.md`) as plain Rust: which rows can be one retained mesh, which draws are
//! skipped, how many host calls a GUI group takes, the retained-mesh sweep rule and the perf log's percentiles.

use crate::logic::style::Style;

/// A row with no per-glyph animation this frame: every glyph shares one position and one colour, so it is drawn as one
/// retained mesh for the row (the sung part is a clipped second draw of the same mesh). Only Classic qualifies: every
/// other style waves, shimmers or colours its glyphs one by one, so its current row stays per-glyph.
pub fn row_is_static(style: Style) -> bool {
    !style.animated() && style.wave() == 0.0
}

/// Whether a glyph of a row of `style` moves on its own this frame (the wave, plus the active word's pop and bounce).
/// A row whose glyphs do not move could take its soft shadow once from the whole-line mesh; every animated style waves
/// (`Style::wave`), so for them the per-glyph shadows stay, each following its glyph.
pub fn glyphs_move(style: Style) -> bool {
    style.animated() && style.wave() != 0.0
}

/// Host draws for a row of `glyphs` visible glyphs: one mesh for a static row, one per glyph otherwise.
pub fn row_draws(is_static: bool, glyphs: usize) -> usize {
    if glyphs == 0 { 0 } else if is_static { 1 } else { glyphs }
}

/// An ARGB draw with alpha 0 changes no pixel: it is not sent to the host.
pub fn visible(argb: u32) -> bool {
    argb >> 24 != 0
}

/// A text copy at `at` with an extra shadow offset `off` (font pixels, in the scaled space) as ONE pose: translate then
/// scale. Equal to `Translate(at) Scale(s) Translate(off)`, which cost a second host scope.
pub fn flat_pose(at: [f32; 2], scale: f32, off: Option<f32>) -> ([f32; 2], f32) {
    let o = off.unwrap_or(0.0) * scale;
    ([at[0] + o, at[1] + o], scale)
}

/// What a GUI group costs the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Calls {
    pub groups: u32,
    pub scopes: u32,
    pub draws: u32,
}

impl Calls {
    pub fn total(self) -> u32 {
        self.groups + self.scopes + self.draws
    }
}

/// Host calls `defer::flush` makes for text items given as (alpha byte, has a clip), in draw order: one group, one
/// scope per run of items under one clip, one scope and one draw per visible item.
pub fn gui_calls(items: &[(u8, Option<[f32; 4]>)]) -> Calls {
    let mut c = Calls::default();
    let vis: Vec<&(u8, Option<[f32; 4]>)> = items.iter().filter(|i| i.0 != 0).collect();
    if vis.is_empty() {
        return c;
    }
    c.groups = 1;
    let mut prev: Option<Option<[f32; 4]>> = None;
    for i in vis {
        if prev != Some(i.1) && i.1.is_some() {
            c.scopes += 1;
        }
        prev = Some(i.1);
        c.scopes += 1;
        c.draws += 1;
    }
    c
}

/// A retained mesh unused for more than `keep` hook calls is swept (`meshes::prepare`).
pub fn stale(frame: u64, used: u64, keep: u64) -> bool {
    frame - used > keep
}

/// Frame-time histogram for the perf log's percentiles: 1 us bins up to `BINS - 1`, the last bin is "more".
pub const BINS: usize = 512;

pub fn bin(ns: u64) -> usize {
    ((ns / 1000) as usize).min(BINS - 1)
}

/// The `q` (0..1) percentile in us of a histogram, 0 when empty.
pub fn percentile(hist: &[u32], q: f64) -> usize {
    let total: u64 = hist.iter().map(|&c| c as u64).sum();
    if total == 0 {
        return 0;
    }
    let want = ((total as f64 * q).ceil() as u64).max(1);
    let mut seen = 0u64;
    for (us, &c) in hist.iter().enumerate() {
        seen += c as u64;
        if seen >= want {
            return us;
        }
    }
    hist.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A non-animating row of each style is static; the animating ones are not.
    #[test]
    fn t_perf_1_row_static() {
        assert!(row_is_static(Style::Classic));
        for s in [Style::Vibrant, Style::Rainbow, Style::Album, Style::Scene] {
            assert!(!row_is_static(s), "{s:?}");
        }
    }

    /// Every animated style moves its glyphs, so none may share a whole-row shadow (it would not follow the wave).
    #[test]
    fn t_perf_7_moving_glyphs_keep_their_shadows() {
        for s in [Style::Vibrant, Style::Rainbow, Style::Album, Style::Scene] {
            assert!(glyphs_move(s), "{s:?}");
        }
        assert!(!glyphs_move(Style::Classic));
    }

    /// Alpha 0 is not sent; visible ones are, and a group of only hidden items makes no host call at all.
    #[test]
    fn t_perf_2_skip_zero_alpha() {
        assert!(!visible(0x00FF_FFFF) && visible(0x01FF_FFFF) && visible(0xFF00_0000));
        assert_eq!(gui_calls(&[(0, None), (0, None)]), Calls::default());
        let c = gui_calls(&[(0, None), (200, None), (0, None), (9, None)]);
        assert_eq!((c.groups, c.scopes, c.draws), (1, 2, 2));
    }

    /// A static row is one draw, an animated row one per glyph (as before).
    #[test]
    fn t_perf_3_one_mesh_per_static_row() {
        assert_eq!(row_draws(true, 24), 1);
        assert_eq!(row_draws(false, 24), 24);
        assert_eq!(row_draws(true, 0), 0);
    }

    /// A text copy with its shadow takes one scope, not two: calls per visible item stay at scope plus draw, shadow or not.
    #[test]
    fn t_perf_4_one_scope_per_item() {
        // 4 copies of a line (3 soft shadows and the face), then a clipped run of 2.
        let clip = Some([0.0, 0.0, 50.0, 12.0]);
        let c = gui_calls(&[(80, None), (80, None), (80, None), (255, None), (255, clip), (255, clip)]);
        assert_eq!((c.groups, c.scopes, c.draws), (1, 6 + 1, 6));
        assert_eq!(c.total(), 14);
    }

    /// The flat pose lands every point where `Translate(at) Scale(s) Translate(off)` did (within 0.01 px).
    #[test]
    fn t_perf_5_same_geometry() {
        for (at, s, off) in [([10.0f32, 20.0], 1.0f32, Some(1.0f32)), ([-3.5, 7.25], 2.0, Some(0.35)), ([0.0, 0.0], 0.75, None), ([100.0, 4.0], 3.0, Some(0.5))] {
            let (p, k) = flat_pose(at, s, off);
            for local in [[0.0f32, 0.0], [5.0, 8.0], [-2.0, 3.5]] {
                let o = off.unwrap_or(0.0);
                let old = [at[0] + s * (o + local[0]), at[1] + s * (o + local[1])];
                let new = [p[0] + k * local[0], p[1] + k * local[1]];
                assert!((old[0] - new[0]).abs() < 0.01 && (old[1] - new[1]).abs() < 0.01, "{old:?} {new:?}");
            }
        }
    }

    /// Meshes unused for more than the keep window are swept, used ones are not.
    #[test]
    fn t_perf_6_cache_sweep() {
        assert!(!stale(1000, 1000, 480) && !stale(1000, 520, 480) && stale(1000, 519, 480));
    }

    #[test]
    fn percentiles_of_a_window() {
        let mut h = vec![0u32; BINS];
        for ns in (0..1000u64).map(|i| (i % 100 + 1) * 1000) {
            h[bin(ns)] += 1;
        }
        assert_eq!(percentile(&h, 0.5), 50);
        assert_eq!(percentile(&h, 0.9), 90);
        assert_eq!(percentile(&h[..0], 0.5), 0);
        assert_eq!(bin(10_000_000), BINS - 1);
    }
}
