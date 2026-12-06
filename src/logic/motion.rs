//! Motion and layout maths for the UI polish (0.1.3): easing curves, fades that move toward a target a few floats at a
//! time, a progress bar that glides over seeks, a master alpha for the HUD, and the Settings page's scrolling layout.
//! No Sunrise types; nothing here allocates per frame.

use std::sync::atomic::{AtomicU32, Ordering};

/// Ease-out cubic, 0..1 (the line slide).
pub fn ease_out(t: f32) -> f32 {
    super::ease_out(t)
}

/// Ease-in-out (smoothstep), 0..1: fades in and out start and end softly.
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The HUD's fade-in and fade-out, in ms.
pub const HUD_IN_MS: f32 = 200.0;
pub const HUD_OUT_MS: f32 = 240.0;
/// The Settings screen's fade-in, in ms.
pub const PANEL_IN_MS: f32 = 160.0;
/// A progress bar's glide toward a jumped position, as a time constant in ms.
pub const BAR_TAU_MS: f32 = 90.0;
/// Frames longer than this count as this long (a hitch or a pause must not skip a fade).
const MAX_DT_MS: i64 = 100;

/// A fade: `p` moves linearly toward 0 or 1 at the given speed, `value` is its eased shape.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    p: f32,
    at: i64,
    started: bool,
}

impl Fade {
    pub const fn new() -> Self {
        Fade { p: 0.0, at: 0, started: false }
    }

    /// Start from `p` at `now` (a screen that opens at 0 so it fades in).
    pub fn restart(&mut self, p: f32, now: i64) {
        self.p = p.clamp(0.0, 1.0);
        self.at = now;
        self.started = true;
    }

    /// Move toward `on` (1) or off (0) over `in_ms` / `out_ms` and return the eased value. The first call snaps to the
    /// target (the HUD does not fade in when the game starts), and `reduce` snaps every call.
    pub fn step(&mut self, now: i64, on: bool, in_ms: f32, out_ms: f32, reduce: bool) -> f32 {
        let target = if on { 1.0 } else { 0.0 };
        if !self.started || reduce {
            self.started = true;
            self.p = target;
            self.at = now;
            return target;
        }
        let dt = (now - self.at).clamp(0, MAX_DT_MS) as f32;
        self.at = now;
        let ms = if on { in_ms } else { out_ms }.max(1.0);
        let d = dt / ms;
        self.p = if on { (self.p + d).min(1.0) } else { (self.p - d).max(0.0) };
        self.value()
    }

    /// The eased value, 0..1.
    pub fn value(&self) -> f32 {
        ease_in_out(self.p)
    }

    /// Whether it is between off and on.
    pub fn moving(&self) -> bool {
        self.p > 0.0 && self.p < 1.0
    }
}

impl Default for Fade {
    fn default() -> Self {
        Self::new()
    }
}

/// A bar fraction that glides toward `target`: the exponential step for `dt_ms`. A first value, `reduce`, or a
/// near-miss snaps. Used so a seek moves the progress bar instead of jumping it.
pub fn glide(cur: f32, target: f32, dt_ms: i64, tau_ms: f32, reduce: bool) -> f32 {
    if reduce || (target - cur).abs() < 0.002 {
        return target;
    }
    let dt = dt_ms.clamp(0, MAX_DT_MS) as f32;
    let k = 1.0 - (-dt / tau_ms.max(1.0)).exp();
    cur + (target - cur) * k
}

/// A progress bar's displayed fraction: glides to the playing position over a seek, snaps on a new song.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    cur: f32,
    at: i64,
    epoch: u64,
}

impl Bar {
    pub const fn new() -> Self {
        Bar { cur: 0.0, at: 0, epoch: u64::MAX }
    }

    pub fn step(&mut self, now: i64, epoch: u64, target: f32, reduce: bool) -> f32 {
        if epoch != self.epoch {
            self.epoch = epoch;
            self.cur = target;
        } else {
            self.cur = glide(self.cur, target, now - self.at, BAR_TAU_MS, reduce);
        }
        self.at = now;
        self.cur
    }
}

// ---- Master alpha ------------------------------------------------------------------------------------------------

/// The alpha every HUD and panel colour is multiplied by while drawing (f32 bits). 1.0 means untouched.
static MASTER: AtomicU32 = AtomicU32::new(0x3F80_0000);

pub fn set_master(a: f32) {
    MASTER.store(a.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

pub fn master() -> f32 {
    f32::from_bits(MASTER.load(Ordering::Relaxed))
}

/// `argb` with its alpha multiplied by `m`.
pub fn scale_alpha(argb: u32, m: f32) -> u32 {
    if m >= 0.999 {
        return argb;
    }
    let a = ((argb >> 24) as f32 * m.clamp(0.0, 1.0)).round() as u32;
    (a << 24) | (argb & 0xFF_FFFF)
}

/// `argb` under the master alpha.
pub fn fade(argb: u32) -> u32 {
    scale_alpha(argb, master())
}

// ---- The Settings page's scrolling layout --------------------------------------------------------------------------

/// A setting row's height and a section heading's height, in GUI px (a 2 px grid).
pub const ROW_H: f32 = 22.0;
pub const HEAD_H: f32 = 14.0;

/// Height of item `i`: a heading (`true`) or a row.
pub fn item_h(heading: bool) -> f32 {
    if heading { HEAD_H } else { ROW_H }
}

/// The height of all `heads` (true = heading) items.
pub fn total_h(heads: &[bool]) -> f32 {
    heads.iter().map(|h| item_h(*h)).sum()
}

/// How many items from `first` fit in `room` px (at least one when any are left).
pub fn fit_count(heads: &[bool], first: usize, room: f32) -> usize {
    let mut used = 0.0;
    let mut n = 0;
    for h in heads.iter().skip(first) {
        let ih = item_h(*h);
        if used + ih > room + 0.01 {
            break;
        }
        used += ih;
        n += 1;
    }
    if n == 0 && first < heads.len() { 1 } else { n }
}

/// The largest first item that still fills the window to its end: scrolling stops there.
pub fn max_first(heads: &[bool], room: f32) -> usize {
    let mut used = 0.0;
    let mut first = heads.len();
    while first > 0 {
        let ih = item_h(heads[first - 1]);
        if used + ih > room + 0.01 {
            break;
        }
        used += ih;
        first -= 1;
    }
    first
}

/// The first item after scrolling by `by` items, kept inside 0..=max.
pub fn scrolled(heads: &[bool], room: f32, first: usize, by: i32) -> usize {
    let max = max_first(heads, room) as i64;
    (first as i64 + by as i64).clamp(0, max) as usize
}

/// The scrollbar thumb inside a track `[y, h]`: `(thumb_y, thumb_h)`; the thumb is at least 8 px.
pub fn thumb(heads: &[bool], room: f32, first: usize, track: [f32; 2]) -> (f32, f32) {
    let total = total_h(heads).max(1.0);
    let above: f32 = heads.iter().take(first).map(|h| item_h(*h)).sum();
    let th = (track[1] * (room / total).min(1.0)).max(8.0).min(track[1]);
    let span = (track[1] - th).max(0.0);
    let max_above = (total - room).max(1.0);
    (track[0] + span * (above / max_above).clamp(0.0, 1.0), th)
}

/// Whether two rectangles `[x, y, w, h]` overlap by more than a sliver.
pub fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] + 0.01 < b[0] + b[2] && b[0] + 0.01 < a[0] + a[2] && a[1] + 0.01 < b[1] + b[3] && b[1] + 0.01 < a[1] + a[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_runs_from_zero_to_one_and_is_monotone() {
        for f in [ease_out, ease_in_out] {
            assert_eq!(f(0.0), 0.0);
            assert!((f(1.0) - 1.0).abs() < 1e-6);
            assert_eq!(f(-1.0), 0.0);
            assert!((f(2.0) - 1.0).abs() < 1e-6);
            let mut last = 0.0;
            for i in 0..=100 {
                let v = f(i as f32 / 100.0);
                assert!(v >= last - 1e-6);
                last = v;
            }
        }
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-6);
        // Ease-in-out starts slower than linear, ease-out faster.
        assert!(ease_in_out(0.1) < 0.1);
        assert!(ease_out(0.1) > 0.1);
    }

    #[test]
    fn fade_snaps_on_the_first_call_then_eases() {
        let mut f = Fade::new();
        assert_eq!(f.step(1000, true, 200.0, 240.0, false), 1.0);
        // Off: 240 ms to reach 0, in 16 ms steps.
        let mut t = 1000;
        let mut last = 1.0;
        let mut frames = 0;
        while f.step(t, false, 200.0, 240.0, false) > 0.0 {
            t += 16;
            frames += 1;
            let v = f.value();
            assert!(v <= last);
            last = v;
            assert!(frames < 40, "fade-out must finish");
        }
        assert!((14..=17).contains(&frames), "about 240 ms: {frames}");
        assert!(!f.moving());
    }

    #[test]
    fn fade_in_is_the_same_length_and_a_hitch_does_not_skip_it() {
        let mut f = Fade::new();
        f.step(0, false, 200.0, 240.0, false);
        // One 5 s hitch counts as one capped frame, not the whole fade.
        let v = f.step(5000, true, 200.0, 240.0, false);
        assert!(v > 0.0 && v <= 0.5, "{v}");
        assert!(f.moving());
        let mut t = 5000;
        for _ in 0..20 {
            t += 16;
            f.step(t, true, 200.0, 240.0, false);
        }
        assert_eq!(f.value(), 1.0);
    }

    #[test]
    fn reduce_motion_snaps() {
        let mut f = Fade::new();
        f.step(0, true, 200.0, 240.0, true);
        assert_eq!(f.step(16, false, 200.0, 240.0, true), 0.0);
        assert_eq!(f.step(32, true, 200.0, 240.0, true), 1.0);
        assert_eq!(glide(0.1, 0.9, 16, BAR_TAU_MS, true), 0.9);
    }

    #[test]
    fn restart_fades_in_from_zero() {
        let mut f = Fade::new();
        f.restart(0.0, 100);
        let a = f.step(116, true, PANEL_IN_MS, PANEL_IN_MS, false);
        assert!(a > 0.0 && a < 0.1);
        let mut t = 116;
        while f.step(t, true, PANEL_IN_MS, PANEL_IN_MS, false) < 1.0 {
            t += 16;
            assert!(t < 1000);
        }
        assert!(t - 100 <= 190);
    }

    #[test]
    fn glide_moves_toward_the_target_and_settles() {
        let mut v = 0.0;
        for _ in 0..8 {
            let n = glide(v, 1.0, 16, BAR_TAU_MS, false);
            assert!(n > v && n <= 1.0);
            v = n;
        }
        for _ in 0..200 {
            v = glide(v, 1.0, 16, BAR_TAU_MS, false);
        }
        assert_eq!(v, 1.0);
        // Normal playback (tiny steps) is snapped, not lagged.
        assert_eq!(glide(0.5, 0.5005, 16, BAR_TAU_MS, false), 0.5005);
        // Going backwards (a seek back) glides too.
        assert!(glide(0.9, 0.1, 16, BAR_TAU_MS, false) < 0.9);
    }

    #[test]
    fn bar_follows_playback_and_glides_over_a_seek() {
        let mut b = Bar::new();
        assert_eq!(b.step(0, 7, 0.20, false), 0.20);
        // Playing: tiny steps are followed exactly.
        assert_eq!(b.step(16, 7, 0.2001, false), 0.2001);
        // A seek forward glides, the same frame's second call does not move it again.
        let a = b.step(32, 7, 0.8, false);
        assert!(a > 0.2001 && a < 0.8);
        assert_eq!(b.step(32, 7, 0.8, false), a);
        // A new song snaps.
        assert_eq!(b.step(48, 8, 0.05, false), 0.05);
    }

    #[test]
    fn alpha_scaling() {
        assert_eq!(scale_alpha(0xFF11_2233, 1.0), 0xFF11_2233);
        assert_eq!(scale_alpha(0xFF11_2233, 0.0), 0x0011_2233);
        assert_eq!(scale_alpha(0x8000_00FF, 0.5), 0x4000_00FF);
        set_master(0.5);
        assert_eq!(fade(0xFF00_0000), 0x8000_0000);
        set_master(1.0);
        assert_eq!(fade(0xFF00_0000), 0xFF00_0000);
    }

    fn items(rows: usize, heads_every: usize) -> Vec<bool> {
        let mut v = Vec::new();
        for i in 0..rows {
            if i % heads_every == 0 {
                v.push(true);
            }
            v.push(false);
        }
        v
    }

    #[test]
    fn scroll_stays_inside_and_fills_the_window() {
        let it = items(17, 6);
        let room = 7.0 * ROW_H;
        let max = max_first(&it, room);
        assert!(max > 0 && max < it.len());
        // The window at the end holds the last item, and one item less would leave a gap at the end.
        assert!(total_h(&it[max..]) <= room + 0.01);
        assert!(total_h(&it[max - 1..]) > room);
        assert_eq!(scrolled(&it, room, 0, -3), 0);
        assert_eq!(scrolled(&it, room, 0, 2), 2);
        assert_eq!(scrolled(&it, room, max, 5), max);
        // Everything fits: no scrolling.
        assert_eq!(max_first(&items(3, 6), 10.0 * ROW_H), 0);
    }

    #[test]
    fn fit_count_never_exceeds_the_room() {
        let it = items(17, 6);
        for rooms in [3.0, 5.0, 7.0, 9.0] {
            let room = rooms * ROW_H;
            for first in 0..it.len() {
                let n = fit_count(&it, first, room);
                assert!(n >= 1);
                if n > 1 {
                    assert!(total_h(&it[first..first + n]) <= room + 0.01);
                }
            }
        }
    }

    /// The window's rows at 1280x720 with GUI scale 2 (640x360) and 3 (427x240): each shown item sits below the one
    /// before it, inside the room, and no row overlaps another or the footer.
    #[test]
    fn no_overlaps_at_gui_scale_2_and_3() {
        for (sw, sh) in [(640.0_f32, 360.0_f32), (426.0, 240.0)] {
            // The panel's chrome: title 20 + 6, tab row 24, hint 22, footer 20 + 8, 4 px screen margin.
            let room = sh - 4.0 - (20.0 + 6.0 + 6.0 + 20.0 + 8.0) - 24.0 - 22.0;
            assert!(room >= 3.0 * ROW_H, "{sw}x{sh}: at least three rows fit ({room})");
            let it = items(17, 6);
            for first in 0..=max_first(&it, room) {
                let n = fit_count(&it, first, room);
                let mut y = 0.0;
                let mut rects: Vec<[f32; 4]> = Vec::new();
                for h in &it[first..first + n] {
                    rects.push([0.0, y, sw.min(300.0), item_h(*h)]);
                    y += item_h(*h);
                }
                assert!(y <= room + 0.01, "{sw}x{sh} first {first}: {y} > {room}");
                for (i, a) in rects.iter().enumerate() {
                    for b in &rects[i + 1..] {
                        assert!(!overlap(*a, *b), "{sw}x{sh} first {first}");
                    }
                }
            }
        }
    }

    #[test]
    fn thumb_stays_in_its_track() {
        let it = items(17, 6);
        let room = 6.0 * ROW_H;
        let track = [10.0, 100.0];
        let mut last = track[0];
        for first in 0..=max_first(&it, room) {
            let (y, h) = thumb(&it, room, first, track);
            assert!(h >= 8.0 && y >= track[0] - 0.01 && y + h <= track[0] + track[1] + 0.01);
            assert!(y >= last - 0.01);
            last = y;
        }
        let (y, h) = thumb(&it, room, max_first(&it, room), track);
        assert!((y + h - 110.0).abs() < 0.5, "the thumb ends at the track's end");
    }
}
