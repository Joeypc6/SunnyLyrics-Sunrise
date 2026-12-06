//! Lyrics out in the world (spec 02 "In the world"), one line at a time, by the Placement setting:
//! - Ahead: each new line is placed out ahead of you, to the right and the left in turn, above eye height, and stays
//!   there facing you; it is carried along only when you move fast.
//! - Sky: each new line goes up on a ring round you, ahead, to the right and to the left in turn, leaning back to face
//!   down at you.
//!
//! Lines are drawn through walls by default ("See through walls"), so a line out past a hill still reads.

use super::settings::{Cfg, Placement, Where};
use crate::engine::{Snap, Status};
use crate::sunrise::*;
use std::sync::Mutex;

/// A line's size: this many times a name tag's at the set Text size of 1, and its rows: wrapped at this many font
/// pixels, each row this many font pixels high.
const TEXT_SCALE: f64 = 3.125;
const WRAP_PX: f32 = 110.0;
const ROW_PX_PLAIN: f64 = 10.0;
/// A row's height in font pixels: taller with a styled font (its CJK and Arabic fallbacks reach higher).
fn row_px() -> f64 {
    if super::font::styled() { 13.0 } else { ROW_PX_PLAIN }
}
/// Ahead: how far either side of the view a line goes (degrees, 65-100% of it, the sides taking turns) and how much
/// its height varies (blocks either way).
const SIDE_SPREAD: f64 = 50.0;
const HEIGHT_JITTER: f64 = 0.6;
/// Ahead: moving fast, a new line goes further out by this much travel time (s), at most this far (blocks), and is
/// that much bigger.
const SPEED_LEAD_S: f64 = 0.5;
const MAX_LEAD: f64 = 40.0;
/// Below this speed (blocks/s) a line stays where it was placed; from it to the full speed it is carried along more
/// and more of the way you move.
const FOLLOW_START: f64 = 7.0;
const FOLLOW_FULL: f64 = 20.0;
/// How far a line's height may drift from where it belongs (blocks): a jump stays inside it, so the line does not bob;
/// flying or falling further carries the line along with you. It settles back (per second) once you move level.
const DEAD_ZONE: f64 = 1.5;
const SETTLE_RATE: f64 = 2.5;
/// A jump of the camera this far in one frame (blocks) is a teleport: the line glides after it (time constant, s), or
/// jumps there when it is further than `GLIDE_MAX`.
const TELEPORT_MIN: f64 = 2.5;
const GLIDE_TAU_S: f64 = 0.05;
const GLIDE_MAX: f64 = 48.0;
/// Sky: the ring's radius and height (blocks), the turn between lines (degrees: ahead, right, left) and the random
/// turn added to each.
const SKY_RADIUS: f64 = 20.0;
const SKY_HEIGHT: f64 = 14.0;
const SKY_SPREAD: f64 = 70.0;
const SKY_JITTER: f64 = 8.0;
/// cos 100°: a line further round than this from the view is not drawn.
const BEHIND_COS: f64 = -0.173_648;
/// Follow me's old easing time constant (ms), still used by the Scene style's own follow.
pub const FOLLOW_TAU_MS: f32 = 90.0;

/// The line shown and where it is.
struct Line {
    rows: Vec<String>,
    /// Per row, what is worked out once for the line (`RowInfo`).
    infos: std::cell::RefCell<Vec<Option<RowInfo>>>,
    /// The top of its first row is 0.5 above this point.
    at: [f64; 3],
    /// Its size, times a name tag's.
    scale: f64,
    /// Sky: placed on the ring (it then faces the eye, leaning back).
    sky: bool,
}

/// One animated row's per-line facts: chars, words, glyph widths (as drawn), each word's start and width, its text when
/// drawn whole, and the glyph meshes; rebuilt when the mesh cache moves or every so often (the glyph widths and
/// meshes arrive a little after the line does).
struct RowInfo {
    sdf: bool,
    st: bool,
    generation: u64,
    frame: u64,
    complete: bool,
    chars: Vec<char>,
    spans: Vec<(usize, usize)>,
    widths: Option<Vec<f32>>,
    side: f64,
    whole: bool,
    row_w: f32,
    before: Vec<f32>,
    ww: Vec<f32>,
    words: Vec<String>,
    meshes: Vec<Option<crate::sunrise::TextMeshRef>>,
}

impl RowInfo {
    fn valid(&self, st: bool) -> bool {
        self.complete
            && self.st == st
            && self.sdf == super::sdf::active()
            && self.generation == super::meshes::generation()
            && super::meshes::frame_now().wrapping_sub(self.frame) < super::meshes::REFRESH_FRAMES
    }

    fn build(row: &str, st: bool) -> RowInfo {
        let chars: Vec<char> = row.chars().collect();
        let spans = crate::logic::style::words(row);
        let sdf = super::sdf::active();
        let frame = super::meshes::frame_now();
        let mut info = RowInfo { sdf, st, generation: super::meshes::generation(), frame, complete: false, chars, spans, widths: None, side: 1.0, whole: false, row_w: 0.0, before: Vec::new(), ww: Vec::new(), words: Vec::new(), meshes: Vec::new() };
        let measured = if sdf { Some(info.chars.iter().map(|&c| super::sdf::advance(c)).collect()) } else { super::hud::known_widths(row) };
        let Some(mut widths) = measured else { return info };
        // Right to left: the first word sits at the right end.
        info.side = if crate::logic::style::rtl(row) { -1.0 } else { 1.0 };
        info.whole = crate::logic::style::whole_row(row);
        let whole = info.whole || info.side < 0.0;
        // Smooth text draws a shaped word whole (joined letters are narrower than the letters alone): each word's
        // letters share its drawn width, so the words sit as close as in the line (PC shot fixes-sdf4, Arabic spread).
        if sdf && whole {
            for &(s0, s1) in &info.spans {
                let word: String = info.chars[s0..s1].iter().collect();
                let ww = super::sdf::width(&word) / (s1 - s0).max(1) as f32;
                widths[s0..s1].iter_mut().for_each(|w| *w = ww);
            }
        }
        info.row_w = widths.iter().sum();
        info.before = info.spans.iter().map(|&(s0, _)| widths[..s0].iter().sum()).collect();
        info.ww = info.spans.iter().map(|&(s0, s1)| widths[s0..s1].iter().sum()).collect();
        if whole {
            info.words = info.spans.iter().map(|&(s0, s1)| info.chars[s0..s1].iter().collect()).collect();
        } else {
            info.meshes = super::meshes::glyphs(&info.chars.iter().map(|&c| glyph_key(c, st)).collect::<Vec<_>>());
        }
        info.complete = info.spans.iter().all(|&(s0, s1)| whole || (s0..s1).all(|j| info.meshes[j].is_some()));
        info.widths = Some(widths);
        info
    }
}

struct World {
    epoch: u64,
    index: Option<usize>,
    line: Option<Line>,
    last_frame: i64,
    last_eye: Option<[f64; 3]>,
    /// The height above the eye the line belongs at, and (Ahead) the next side.
    above_eye: f64,
    right_next: bool,
    /// Sky: the next turn (0 ahead, 1 right, 2 left).
    sky_step: usize,
    /// What is left of a teleport for the line to glide after.
    glide_left: [f64; 3],
    /// The sung word (line, row, word) and since when (wall ms), for its bob.
    word: Option<(Option<usize>, usize, Option<usize>)>,
    word_since: i64,
}

static WORLD: Mutex<World> = Mutex::new(World {
    epoch: u64::MAX,
    index: None,
    line: None,
    last_frame: 0,
    last_eye: None,
    above_eye: 0.0,
    right_next: false,
    sky_step: 0,
    glide_left: [0.0; 3],
    word: None,
    word_since: 0,
});

/// A line's rows: whole words up to `WRAP_PX` font pixels a row (a word too wide for a row comes cut between letter
/// clusters). `width` measures a piece of text in font pixels.
fn wrap(text: &str, width: impl Fn(&str) -> f32) -> Vec<String> {
    if width(text) <= WRAP_PX {
        return vec![text.to_string()];
    }
    let mut rows: Vec<String> = Vec::new();
    let mut cur = String::new();
    for (word, spaced) in crate::logic::style::pieces(text, |p| width(p) <= WRAP_PX) {
        let next = if cur.is_empty() { word.clone() } else if spaced { format!("{cur} {word}") } else { format!("{cur}{word}") };
        if width(&next) <= WRAP_PX || cur.is_empty() {
            cur = next;
        } else {
            rows.push(std::mem::take(&mut cur));
            cur = word;
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

/// A text's width in font pixels from the measured glyph widths (6 a glyph when not measured yet).
fn text_px(s: &str) -> f32 {
    match super::hud::known_widths(s) {
        Some(w) => w.iter().sum(),
        None => s.chars().count() as f32 * 6.0,
    }
}

/// The share of the way to go that easing with time constant `tau_ms` covers in `dt_ms`: the same feel at 30 or
/// 300 frames a second.
pub fn ease_k(dt_ms: f32, tau_ms: f32) -> f32 {
    1.0 - (-dt_ms.max(0.0) / tau_ms).exp()
}

/// The unit vector for a yaw and pitch (degrees, the game's: yaw 0 looks south, pitch down is positive).
fn dir(yaw_deg: f64, pitch_deg: f64) -> [f64; 3] {
    let (y, p) = (yaw_deg.to_radians(), pitch_deg.to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// A label's right-hand direction when it faces a viewer looking along `yaw_deg`.
fn right_of(yaw_deg: f64) -> [f64; 3] {
    let y = yaw_deg.to_radians();
    [-y.cos(), 0.0, -y.sin()]
}

/// How a line faces: its right and its up (both unit, square to each other).
#[derive(Clone, Copy)]
struct Facing {
    right: [f64; 3],
    up: [f64; 3],
}

impl Facing {
    /// Square-on to a view along `yaw` and `pitch` (degrees, the game's).
    fn view(yaw: f64, pitch: f64) -> Facing {
        let (f, p) = (dir(yaw, 0.0), pitch.to_radians());
        // Looking down (pitch > 0) the top leans away along the view, so the line stays square to it.
        Facing { right: right_of(yaw), up: [p.sin() * f[0], p.cos(), p.sin() * f[2]] }
    }

    /// `p` moved `x` along the right and `y` along the up.
    fn at(&self, p: [f64; 3], x: f64, y: f64) -> [f64; 3] {
        [p[0] + self.right[0] * x + self.up[0] * y, p[1] + self.right[1] * x + self.up[1] * y, p[2] + self.right[2] * x + self.up[2] * y]
    }

    /// `p` moved `z` blocks out of the face (towards the viewer; negative goes behind).
    fn out(&self, p: [f64; 3], z: f64) -> [f64; 3] {
        let (r, u) = (self.right, self.up);
        let n = [r[1] * u[2] - r[2] * u[1], r[2] * u[0] - r[0] * u[2], r[0] * u[1] - r[1] * u[0]];
        [p[0] + n[0] * z, p[1] + n[1] * z, p[2] + n[2] * z]
    }

    /// The text pose for a mesh `s` blocks a font pixel: x along the right, y down the up, z out of the face.
    fn pose(&self, s: f32) -> [f32; 12] {
        let (r, u) = (self.right, self.up);
        let n = [r[1] * u[2] - r[2] * u[1], r[2] * u[0] - r[0] * u[2], r[0] * u[1] - r[1] * u[0]];
        let c = |v: f64| v as f32 * s;
        [c(r[0]), -c(u[0]), c(n[0]), 0.0, c(r[1]), -c(u[1]), c(n[1]), 0.0, c(r[2]), -c(u[2]), c(n[2]), 0.0]
    }
}

static GLIDE: std::sync::Mutex<crate::logic::glide::Glide> = std::sync::Mutex::new(crate::logic::glide::Glide::new());

/// The camera position each frame (world draw): its smoothed velocity, for the speed lead and the follow.
pub fn track_camera(view: &WorldRenderView<'_>) {
    let pos = view.camera_entity_eye.unwrap_or(view.camera.position);
    GLIDE.lock().unwrap_or_else(|e| e.into_inner()).update(pos, crate::platform::now_ms());
}

/// How far ahead the Scene style puts new lines now.
pub fn glide_lead() -> [f64; 3] {
    GLIDE.lock().unwrap_or_else(|e| e.into_inner()).lead()
}

fn velocity() -> [f64; 3] {
    GLIDE.lock().unwrap_or_else(|e| e.into_inner()).velocity()
}

/// Whether the camera entity rides something (a horse, boat, minecart...), read on the client tick.
static RIDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Client tick: whether the camera entity rides something.
pub fn riding_tick(host: &dyn ClientHost) {
    let riding = host.camera_entity().and_then(|e| e.is_passenger(host)).unwrap_or(false);
    RIDING.store(riding, std::sync::atomic::Ordering::Relaxed);
}

/// How much of your movement a placed line is carried along by at `speed` (blocks/s, level).
fn follow_share(speed: f64) -> f64 {
    ((speed - FOLLOW_START) / (FOLLOW_FULL - FOLLOW_START)).clamp(0.0, 1.0)
}

/// A cheap random number in 0..1 from `seed`.
fn unit(seed: u64) -> f64 {
    let h = seed.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((h ^ (h >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Ahead: where a new line goes, and its size. `speed` is the level speed (blocks/s).
fn place_ahead(eye: [f64; 3], yaw: f64, (right, seed): (bool, u64), (distance, height): (f64, f64), speed: f64, view: &View) -> ([f64; 3], f64, f64) {
    let base = distance.max(1.0);
    let dist = base + (speed * SPEED_LEAD_S).min(MAX_LEAD);
    // Never so high that the line's top is out of a level view (a near distance: 2026-12-06 PC run, the line sat
    // above the screen).
    let up = (height + (unit(seed ^ 0x5555) * 2.0 - 1.0) * HEIGHT_JITTER).min(base * view.tan_v() - LINE_TOP - view.pad - 0.05);
    // Never further round than leaves the whole line on screen in a level view (its size grows with the distance, so
    // checking at the set distance is enough).
    let rows = (up + LINE_TOP, up + LINE_TOP - view.tall);
    let turn = view.max_turn(SIDE_SPREAD * (0.65 + unit(seed) * 0.35), view.half_width, base, rows, false);
    let v = dir(yaw + if right { turn } else { -turn }, 0.0);
    ([eye[0] + v[0] * dist, eye[1] + up, eye[2] + v[2] * dist], up, dist / base)
}

/// Sky: where a new line goes on the ring, and its size (its distance over the Ahead distance).
fn place_sky(eye: [f64; 3], yaw: f64, step: usize, distance: f64, seed: u64, view: &View) -> ([f64; 3], f64) {
    // Turned no further than leaves the whole line on screen in a level view, then low enough that its top stays
    // inside that view too (a point off to the side shows higher on screen, so the room shrinks with the turn). The
    // width is taken at the full height, which is never smaller.
    let wide_k = SKY_RADIUS.hypot(SKY_HEIGHT) / distance.max(1.0);
    let wanted = [0.0, 1.0, -1.0][step % 3] * SKY_SPREAD + (unit(seed) * 2.0 - 1.0) * SKY_JITTER;
    let turn = view.max_turn(wanted, view.half_width * wide_k, SKY_RADIUS, (0.0, 0.0), true);
    let (ahead, _) = outer_end(turn, view.half_width * wide_k, SKY_RADIUS, true);
    let height = SKY_HEIGHT.min(ahead * view.tan_v() - (LINE_TOP + view.pad) * wide_k - DRIFT_ROOM).max(0.0);
    let v = dir(yaw + turn, 0.0);
    ([eye[0] + v[0] * SKY_RADIUS, eye[1] + height, eye[2] + v[2] * SKY_RADIUS], SKY_RADIUS.hypot(height) / distance.max(1.0))
}

/// A line's outer end (the one further from the middle of a level view): how far ahead it is and how far out to the
/// side, in blocks.
fn outer_end(turn: f64, half_width: f64, dist: f64, faces_eye: bool) -> (f64, f64) {
    let (sin, cos) = turn.abs().to_radians().sin_cos();
    if faces_eye { (dist * cos - half_width * sin, dist * sin + half_width * cos) } else { (dist * cos, dist * sin + half_width) }
}

/// The share of the field of view a new line may use (the rest is margin).
const SCREEN_SHARE: f64 = 0.9;
/// A line's top is this far over its spot (blocks, at size 1); the rows hang below.
const LINE_TOP: f64 = 0.5;
/// Room left for the slow sway and bob of a drifting line (blocks).
const DRIFT_ROOM: f64 = 0.3;

/// The view a new line is placed for: half the field of view up and across (degrees), and the line's half width and
/// height in blocks at the Ahead distance.
struct View {
    v_half: f64,
    h_half: f64,
    half_width: f64,
    tall: f64,
    /// Room kept over the line's top for glyphs that reach above their row (blocks at the set distance and full
    /// size): the styled fonts' CJK and Arabic fallbacks do (PC shots fixes-ui9, the first row cut at the top).
    pad: f64,
}

impl View {
    fn of(camera: &crate::sunrise::Camera, half_width: f64, tall: f64) -> View {
        let v_half = (camera.fov_degrees as f64 / 2.0).clamp(10.0, 80.0);
        // The projection's x and y scales give the aspect ratio.
        let (px, py) = (camera.projection[0] as f64, camera.projection[5] as f64);
        let aspect = if px.abs() > 1e-6 && py.is_finite() { (py / px).abs().clamp(0.5, 4.0) } else { 16.0 / 9.0 };
        let h_half = (v_half.to_radians().tan() * aspect).atan().to_degrees();
        View { v_half, h_half, half_width, tall, pad: 0.0 }
    }

    fn tan_h(&self) -> f64 {
        (self.h_half * SCREEN_SHARE).to_radians().tan()
    }

    fn tan_v(&self) -> f64 {
        (self.v_half * SCREEN_SHARE).to_radians().tan()
    }

    /// Whether a line `half_width` blocks wide, `dist` blocks out at `turn` degrees off a level view, with its top and
    /// bottom `rows` blocks over the eye, is all on screen (by where it projects, not by angles). An Ahead line faces
    /// the screen; a Sky line faces the eye, so its outer end comes nearer and shows further out and higher.
    fn fits(&self, turn: f64, half_width: f64, dist: f64, (top, bottom): (f64, f64), faces_eye: bool) -> bool {
        let (ahead, out) = outer_end(turn, half_width, dist, faces_eye);
        ahead > 0.5 && out / ahead <= self.tan_h() && top.abs().max(bottom.abs()) / ahead <= self.tan_v()
    }

    /// The share (0.2..=1) of its size a line keeps so that, placed straight ahead at the set distance and height (or on
    /// the Sky ring), all of it is on screen. The line's top is `LINE_TOP` over its point at any size.
    fn shrink(&self, placement: Placement, distance: f64, height: f64) -> f64 {
        let mut k = 1.0;
        while k > 0.2 {
            let ok = match placement {
                Placement::Ahead => {
                    // The top stays `LINE_TOP` over the point whatever the size, so only the width and the bottom
                    // row decide.
                    let low = (height - HEIGHT_JITTER).min(distance.max(1.0) * self.tan_v() - LINE_TOP - self.pad - 0.05);
                    let bottom = low + LINE_TOP - self.tall * k;
                    self.fits(0.0, self.half_width * k, distance.max(1.0), (bottom, bottom), false)
                }
                Placement::Sky => {
                    let wide_k = SKY_RADIUS.hypot(SKY_HEIGHT) / distance.max(1.0);
                    let (ahead, _) = outer_end(0.0, self.half_width * k * wide_k, SKY_RADIUS, true);
                    self.fits(0.0, self.half_width * k * wide_k, SKY_RADIUS, (0.0, 0.0), true)
                        && (self.tall * k + LINE_TOP + self.pad) * wide_k + DRIFT_ROOM <= ahead * self.tan_v() * 2.0
                }
            };
            if ok {
                break;
            }
            k *= 0.93;
        }
        k.max(0.2)
    }

    /// The turn nearest `wanted` (same side) that leaves the line all on screen; none if even straight ahead is too
    /// wide.
    fn max_turn(&self, wanted: f64, half_width: f64, dist: f64, rows: (f64, f64), faces_eye: bool) -> f64 {
        let mut a = wanted.abs();
        while a > 0.0 && !self.fits(a, half_width, dist, rows, faces_eye) {
            a = (a - 0.5).max(0.0);
        }
        a.copysign(wanted)
    }
}

/// Sky: square-on to the eye, leaning back by the angle it is seen up at. `mid` is the middle of the line.
fn sky_facing(eye: [f64; 3], mid: [f64; 3]) -> Facing {
    let (dx, dy, dz) = (mid[0] - eye[0], mid[1] - eye[1], mid[2] - eye[2]);
    let flat = dx.hypot(dz);
    if flat < 1e-4 {
        return Facing::view(0.0, 0.0);
    }
    let yaw = (-dx).atan2(dz).to_degrees();
    // Seen up at `a`, the line faces down at you: the view's pitch is -a.
    Facing::view(yaw, -dy.atan2(flat).to_degrees())
}

/// One world label from a retained mesh (the 0.1 ms frame budget): `text` laid out once, white and full bright, then
/// tinted `argb` each frame, so colours and fades still change per frame. Placed as a name tag is (its top 0.5 times
/// the scale up from `at`, a name tag's size times `scale`), facing `f`. `centre` centres it on `at`; otherwise `at` is
/// its left end. False when there is no mesh yet.
#[allow(clippy::too_many_arguments)]
fn mesh_tag(d: &mut dyn WorldDrawContext, at: [f64; 3], f: &Facing, scale: f64, text: &str, centre: bool, see_through: bool, backdrop: bool, argb: u32) -> bool {
    crate::span("w.line", || mesh_tag_in(d, at, f, scale, text, centre, see_through, backdrop, argb))
}

#[allow(clippy::too_many_arguments)]
fn mesh_tag_in(d: &mut dyn WorldDrawContext, at: [f64; 3], f: &Facing, scale: f64, text: &str, centre: bool, see_through: bool, backdrop: bool, argb: u32) -> bool {
    // A single glyph (the animated styles draw lines glyph by glyph): the glyph cache, with no key string to build.
    let mut it = text.chars();
    if let (Some(c), None, false, false) = (it.next(), it.next(), centre, backdrop) {
        let k = glyph_key(c, see_through);
        return glyph_tag(d, super::meshes::glyphs(&[k])[0], k, at, f, scale, argb);
    }
    // Smooth (the mod's own text from distance fields) when its glyphs are made.
    let origin = f.at(at, 0.0, 0.5 * scale);
    if super::sdf::active() {
        let place = smooth_place(origin, f, scale, see_through, !backdrop);
        let left = if centre { -super::sdf::width(text) / 2.0 } else { 0.0 };
        if super::sdf::text(&place, left, text, argb, backdrop.then_some(0x3F00_0000)) {
            return true;
        }
    }
    if !crate::logic::perf::visible(argb) {
        return true;
    }
    let ring = !backdrop && super::font::styled();
    let width = |d: &dyn WorldDrawContext| if centre { d.text_width(&super::font::world_text(text)) } else { 0.0 };
    let options = || {
        let mut o = crate::sunrise::WorldTextOptions::default().with_glowing().with_at([-width(&*d) / 2.0, 0.0]);
        o.see_through = see_through;
        o.background = if backdrop { 0x3F00_0000 } else { 0 };
        o.outline = if backdrop || ring { None } else { Some(super::meshes::WORLD_OUTLINE) };
        o
    };
    let flags = centre as u32 | (see_through as u32) << 1 | (backdrop as u32) << 2 | (ring as u32) << 3;
    let key = super::hud::memo_str(text, flags, 0xFFFF_FFFE, || format!("n{}{}{}{}|{text}", centre as u8, see_through as u8, backdrop as u8, ring as u8));
    let Some(mesh) = crate::span("w.get", || super::meshes::get(&key, || super::font::world_text(text), options)) else { return false };
    crate::perf_count(1);
    crate::perf_calls(1 + if ring { 8 } else { 0 });
    if ring {
        ring_draw(d, mesh, f.at(at, 0.0, 0.5 * scale), f, scale, argb);
    }
    if crate::span("w.host", || d.draw_text_mesh(mesh, f.at(at, 0.0, 0.5 * scale), f.pose(0.025 * scale as f32), argb)).is_ok() {
        return true;
    }
    super::meshes::forget(&key);
    false
}

fn glyph_key(c: char, see_through: bool) -> (char, super::meshes::Glyph) {
    use super::meshes::Glyph;
    (c, if see_through { Glyph::WorldSeeThrough } else { Glyph::World })
}

/// Where smooth text goes: its top left at `origin`, a font pixel `0.025 × scale` blocks along the facing's right and
/// down its up.
fn smooth_place(origin: [f64; 3], f: &Facing, scale: f64, through: bool, ring: bool) -> super::sdf::Place {
    let px = 0.025 * scale;
    let (r, u) = (f.right, f.up);
    super::sdf::Place { origin, right: [r[0] * px, r[1] * px, r[2] * px], down: [-u[0] * px, -u[1] * px, -u[2] * px], through, ring }
}

/// A smooth font's dark ring: the line's own mesh drawn dark eight ways round, a little over half a font pixel out and
/// just behind the face, so its edge is as smooth as the letters (the engine's outline steps whole font pixels: a
/// staircase round big smooth letters, the user's 2026-12-06 11.18 shots). Fades with the text.
fn ring_draw(d: &mut dyn WorldDrawContext, mesh: crate::sunrise::TextMeshRef, at: [f64; 3], f: &Facing, scale: f64, argb: u32) {
    let px = 0.025 * scale;
    let a = ((argb >> 24) * (super::meshes::RING_ARGB >> 24)) / 255;
    if a == 0 {
        return;
    }
    let dark = a << 24;
    let back = f.out(at, -0.004 * scale);
    for (dx, dy) in super::meshes::RING {
        let _ = d.draw_text_mesh(mesh, f.at(back, dx * px, -dy * px), f.pose(px as f32), dark);
    }
}

/// One glyph from its cached mesh (looked up for the whole row at once), its left end at `at`. False when the mesh is
/// not made yet.
fn glyph_tag(d: &mut dyn WorldDrawContext, mesh: Option<crate::sunrise::TextMeshRef>, k: (char, super::meshes::Glyph), at: [f64; 3], f: &Facing, scale: f64, argb: u32) -> bool {
    crate::span("w.glyph", || glyph_tag_in(d, mesh, k, at, f, scale, argb))
}

fn glyph_tag_in(d: &mut dyn WorldDrawContext, mesh: Option<crate::sunrise::TextMeshRef>, k: (char, super::meshes::Glyph), at: [f64; 3], f: &Facing, scale: f64, argb: u32) -> bool {
    if super::sdf::active() {
        let place = smooth_place(f.at(at, 0.0, 0.5 * scale), f, scale, k.1 == super::meshes::Glyph::WorldSeeThrough, true);
        let mut b = [0u8; 4];
        if super::sdf::text(&place, 0.0, k.0.encode_utf8(&mut b), argb, None) {
            return true;
        }
    }
    let Some(mesh) = mesh else { return false };
    if !crate::logic::perf::visible(argb) {
        return true;
    }
    crate::perf_count(1);
    crate::perf_calls(1 + if super::font::styled() { 8 } else { 0 });
    if super::font::styled() {
        ring_draw(d, mesh, f.at(at, 0.0, 0.5 * scale), f, scale, argb);
    }
    if crate::span("w.host", || d.draw_text_mesh(mesh, f.at(at, 0.0, 0.5 * scale), f.pose(0.025 * scale as f32), argb)).is_ok() {
        return true;
    }
    super::meshes::forget_glyph(k);
    false
}

/// Under `SUNNYLYRICS_PERF`: every 2 s the game log gets the player's top speed and the line's distance from the eye
/// and angle off the view centre (min..max), the evidence of where it sits and how it follows.
struct Probe {
    since: i64,
    last: Option<([f64; 3], i64)>,
    speed: f64,
    dist: (f64, f64),
    off: (f64, f64),
}
static PROBE: Mutex<Probe> = Mutex::new(Probe { since: 0, last: None, speed: 0.0, dist: (f64::MAX, 0.0), off: (f64::MAX, 0.0) });

/// Under `SUNNYLYRICS_PERF`: world draws in the last 2 s and why they drew nothing (hidden, HUD only, no lyrics, no
/// current line), printed every 2 s.
static WHY: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
static WHY_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// The song time at the last draw with no line.
static WHY_T: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);

fn why(slot: usize, now: i64) {
    use std::sync::atomic::Ordering::Relaxed;
    WHY[slot].fetch_add(1, Relaxed);
    let at = WHY_AT.load(Relaxed);
    if slot == 0 && now - at >= 2000 && WHY_AT.compare_exchange(at, now, Relaxed, Relaxed).is_ok() && at != 0 {
        let n: Vec<u64> = WHY.iter().map(|c| c.swap(0, Relaxed)).collect();
        crate::perf_line(format!("sunnylyrics world: {} draws; empty: {} hidden, {} HUD only, {} no lyrics, {} no line (song time then {} ms)", n[0], n[1], n[2], n[3], n[4], WHY_T.swap(i64::MIN, Relaxed)));
    }
}

fn place_probe(eye: [f64; 3], mid: [f64; 3], yaw: f64, pitch: f64, now: i64) {
    let mut p = PROBE.lock().unwrap_or_else(|e| e.into_inner());
    let d = [mid[0] - eye[0], mid[1] - eye[1], mid[2] - eye[2]];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let f = dir(yaw, pitch);
    let off = ((d[0] * f[0] + d[1] * f[1] + d[2] * f[2]) / dist.max(1e-9)).clamp(-1.0, 1.0).acos().to_degrees();
    if let Some((e, t)) = p.last
        && now > t
    {
        let m = ((eye[0] - e[0]).powi(2) + (eye[1] - e[1]).powi(2) + (eye[2] - e[2]).powi(2)).sqrt();
        p.speed = p.speed.max(m * 1000.0 / (now - t) as f64);
    }
    p.last = Some((eye, now));
    p.dist = (p.dist.0.min(dist), p.dist.1.max(dist));
    p.off = (p.off.0.min(off), p.off.1.max(off));
    if p.since == 0 {
        p.since = now;
    }
    if now - p.since >= 2000 {
        use std::sync::atomic::Ordering::Relaxed;
        let m = &super::meshes::MISSES;
        let (miss, derr, perr) = (m.swap(0, Relaxed), super::meshes::DRAW_ERRORS.swap(0, Relaxed), super::meshes::PREP_ERRORS.load(Relaxed));
        crate::perf_line(format!("sunnylyrics follow: top speed {:.1} m/s, distance {:.2}..{:.2} m, off view {:.1}..{:.1} deg, riding {}, ambient {}, mesh misses {miss}, draw errors {derr}, prepare errors {perr}", p.speed, p.dist.0, p.dist.1, p.off.0, p.off.1, RIDING.load(Relaxed), super::ambient::colour().map_or("none".to_string(), |c| format!("#{c:06x} ({})", super::ambient::debug()))));
        *p = Probe { since: now, last: p.last, speed: 0.0, dist: (f64::MAX, 0.0), off: (f64::MAX, 0.0) };
    }
}

fn argb(rgb: u32, alpha: u8) -> u32 {
    (alpha as u32) << 24 | (rgb & 0xFF_FFFF)
}

pub fn draw(view: &WorldRenderView<'_>, d: &mut dyn WorldDrawContext, cfg: &Cfg, snap: &Snap, visible: bool) {
    let mut w = WORLD.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::platform::frame_ms();
    let dt_s = if w.last_frame == 0 { 0.0 } else { (now - w.last_frame).clamp(0, 250) as f64 / 1000.0 };
    w.last_frame = now;
    if w.epoch != snap.epoch {
        w.epoch = snap.epoch;
        w.line = None;
        w.index = None;
    }
    if crate::perf_on() {
        why(0, now);
    }
    let eye = view.camera_entity_eye.unwrap_or(view.camera.position);
    let last_eye = w.last_eye.replace(eye);
    if !visible || cfg.show == Where::Hud {
        if crate::perf_on() {
            why(if visible { 2 } else { 1 }, now);
        }
        return;
    }
    let (cam_yaw, cam_pitch) = (view.camera.yaw as f64, view.camera.pitch as f64);
    let Status::Ready(track) = &snap.status else {
        if crate::perf_on() {
            why(3, now);
        }
        w.line = None;
        return;
    };
    let idx = track.line_at(snap.lyric_time);
    if crate::perf_on() && w.line.is_none() && idx.is_none_or(|i| track.lines[i].text.is_empty()) {
        why(4, now);
        WHY_T.store(snap.lyric_time, std::sync::atomic::Ordering::Relaxed);
    }
    let vel = velocity();
    let speed = vel[0].hypot(vel[2]);
    // A new line: placed afresh, the last one gone (one line at a time).
    if idx != w.index {
        w.index = idx;
        w.line = None;
        if let Some(i) = idx
            && !track.lines[i].text.is_empty()
        {
            let seed = (track.lines[i].time_ms as u64).wrapping_mul(31) ^ snap.epoch;
            // Measured with the font the line is drawn in (the estimate from the HUD's glyphs runs short for other
            // scripts and styled fonts: rows ran off the sides, PC shot fixes-ui8).
            let smooth = super::sdf::active();
            if smooth {
                // The song's characters, made in the background before their lines come.
                let all: String = track.lines.iter().map(|l| l.text.as_str()).collect();
                super::sdf::want(&track.lines[i].text);
                super::sdf::want(&all);
            }
            let measure = |s: &str| if smooth { super::sdf::width(s) } else { d.text_width(&super::font::world_text(s)).max(text_px(s) * 0.5) };
            let rows = wrap(&track.lines[i].text, measure);
            // The widest row's half width in blocks at the set distance (a name tag's font pixel is 0.025 blocks).
            let widest = rows.iter().map(|r| measure(r)).fold(0.0f32, f32::max) as f64;
            let px = 0.025 * TEXT_SCALE * cfg.text_size;
            let mut fit = View::of(view.camera, widest / 2.0 * px, rows.len() as f64 * row_px() * px);
            fit.pad = if super::font::styled() { 5.0 } else { 1.0 } * px;
            // Too big to be all on screen even straight ahead (a large text size, a narrow or short window): smaller,
            // so no row runs off the top or the sides (PC shot 2026-12-06 09.58.15).
            let shrink = fit.shrink(cfg.placement, cfg.world_distance, cfg.world_height);
            let fit = View { half_width: fit.half_width * shrink, tall: fit.tall * shrink, pad: fit.pad * shrink, ..fit };
            let (at, scale, sky) = match cfg.placement {
                Placement::Sky => {
                    let step = w.sky_step;
                    w.sky_step = (step + 1) % 3;
                    let (at, k) = place_sky(eye, cam_yaw, step, cfg.world_distance, seed, &fit);
                    w.above_eye = at[1] - eye[1];
                    (at, k, true)
                }
                Placement::Ahead => {
                    w.right_next = !w.right_next;
                    let (at, up, k) = place_ahead(eye, cam_yaw, (w.right_next, seed), (cfg.world_distance, cfg.world_height), speed, &fit);
                    w.above_eye = up;
                    (at, k, false)
                }
            };
            w.glide_left = [0.0; 3];
            let sc = TEXT_SCALE * cfg.text_size * scale * shrink;
            // How tall one font pixel of this line shows (screen pixels): the world font copy sharp enough for it.
            let dist = ((at[0] - eye[0]).powi(2) + (at[1] - eye[1]).powi(2) + (at[2] - eye[2]).powi(2)).sqrt().max(0.5);
            let tan_half = 1.0 / (view.camera.projection[5] as f64).abs().max(1e-3);
            let screen_h = f64::from(super::font::WINDOW_H.load(std::sync::atomic::Ordering::Relaxed));
            let font_px = 0.025 * sc / dist / tan_half * screen_h / 2.0;
            let mut seen: Vec<char> = track.lines[i].text.chars().filter(|c| !c.is_whitespace()).collect();
            seen.sort_unstable();
            seen.dedup();
            super::font::pick_world_tier(font_px as f32, seen.len());
            w.line = Some(Line { rows, infos: Default::default(), at, scale: sc, sky });
        }
    } else if let (Some(before), Some(_)) = (last_eye, w.line.as_ref()) {
        // Moving: a teleport glides the line after you; fast travel carries it along (level only).
        let moved = [eye[0] - before[0], eye[1] - before[1], eye[2] - before[2]];
        let jump = (moved[0] * moved[0] + moved[1] * moved[1] + moved[2] * moved[2]).sqrt();
        let expected = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt() * dt_s;
        if jump >= TELEPORT_MIN && jump > expected * 3.0 {
            for (g, m) in w.glide_left.iter_mut().zip(moved) {
                *g += m;
            }
        } else {
            // Riding, the line always comes along (as when moving fast).
            let k = if RIDING.load(std::sync::atomic::Ordering::Relaxed) { 1.0 } else { follow_share(speed) };
            if let Some(l) = w.line.as_mut() {
                l.at[0] += moved[0] * k;
                l.at[2] += moved[2] * k;
            }
        }
        let left = w.glide_left;
        let left_len = (left[0] * left[0] + left[1] * left[1] + left[2] * left[2]).sqrt();
        let step = if left_len > GLIDE_MAX { 1.0 } else { 1.0 - (-dt_s / GLIDE_TAU_S).exp() };
        if left_len > 1e-3 {
            if let Some(l) = w.line.as_mut() {
                for (a, d) in l.at.iter_mut().zip(left) {
                    *a += d * step;
                }
            }
            for (g, d) in w.glide_left.iter_mut().zip(left) {
                *g -= d * step;
            }
        } else {
            w.glide_left = [0.0; 3];
        }
        // The height comes along up and down past a small band (so flying never leaves the line below or above you,
        // moving the other way), and settles back while you move level.
        let above = w.above_eye;
        if let Some(l) = w.line.as_mut() {
            let belongs = eye[1] + above;
            l.at[1] = l.at[1].clamp(belongs - DEAD_ZONE, belongs + DEAD_ZONE);
            let off = l.at[1] - belongs;
            if vel[1].abs() < 0.5 && off.abs() > 1e-3 {
                l.at[1] -= off * (1.0 - (-SETTLE_RATE * dt_s).exp());
            }
        }
    }
    let Some(line) = w.line.as_ref() else { return };

    // Styles (spec 06): glyph colours, words that move on their own, drift, tilt.
    let animated = cfg.style.animated();
    // Colours from the surroundings: the highlight and the flowing palette become the colour of what is around.
    let around = if cfg.world_ambient { super::ambient::colour() } else { None };
    let pal = match around {
        Some(c) => crate::logic::ambient::palette(c),
        None => super::hud::palette(cfg, snap),
    };
    let highlight = around.unwrap_or(cfg.highlight);
    let secs = snap.lyric_time as f64 / 1000.0;
    let tau = std::f64::consts::TAU;
    let sc = line.scale;
    let n = line.rows.len();
    let row_gap = row_px() * 0.025 * sc;
    // The line's middle (its top is 0.5 over `at`).
    let mid = [line.at[0], line.at[1] + 0.5 - row_gap * n as f64 / 2.0, line.at[2]];
    let f = if line.sky { sky_facing(eye, mid) } else { Facing::view(cam_yaw, cam_pitch) };
    // Drift: a slow sway and bob of the whole line.
    let pos = if animated {
        let sway = 0.06 * sc * (secs * tau / 5.1).sin();
        let bob = 0.04 * sc * (secs * tau / 3.7).sin();
        f.at(line.at, sway, bob)
    } else {
        line.at
    };
    if crate::perf_on() {
        place_probe(eye, mid, cam_yaw, cam_pitch, now);
    }
    // Behind the camera (over 100° off the view): no draws.
    let cam_pos = view.camera.position;
    let cam_fwd = dir(cam_yaw, 0.0);
    let to = [mid[0] - cam_pos[0], 0.0, mid[2] - cam_pos[2]];
    let flat = (to[0] * to[0] + to[2] * to[2]).sqrt();
    let behind = flat > 1.0 && (to[0] * cam_fwd[0] + to[2] * cam_fwd[2]) / flat < BEHIND_COS;
    // Where the notes rise from (spec 06 "Notes").
    *NOTES_AT.lock().unwrap_or_else(|e| e.into_inner()) = if animated && snap.playing { Some((mid, now)) } else { None };
    if behind {
        return;
    }
    // The current line's fill and active word.
    let fill_chars = match idx {
        Some(i) => {
            let l = &track.lines[i];
            let next = track.lines.get(i + 1).map(|l| l.time_ms);
            crate::logic::karaoke::fill(l, next, snap.word_time) * l.text.chars().count() as f32
        }
        None => 0.0,
    };
    let (base_rgb, alpha) = (highlight, 255u8);
    let st = cfg.see_through;
    let bg = cfg.world_backdrop && !animated;
    let mut new_word = (w.word, w.word_since);
    let mut char_base = 0usize;
    for (r, row) in line.rows.iter().enumerate() {
        // Row r's top is r rows down from the line's top; a mesh's top sits 0.5 × the scale over its point.
        let y = 0.5 - 0.5 * sc - r as f64 * row_gap;
        if !animated {
            let _ = mesh_tag(d, f.at(pos, 0.0, y), &f, sc, row, true, st, bg, argb(base_rgb, alpha));
            char_base += row.chars().count() + 1;
            continue;
        }
        // What does not change while the line stays (chars, words, widths, glyph meshes) is worked out once, not each frame.
        let mut infos = line.infos.borrow_mut();
        if infos.len() <= r {
            infos.resize_with(r + 1, || None);
        }
        if !infos[r].as_ref().is_some_and(|i| i.valid(st)) {
            infos[r] = Some(RowInfo::build(row, st));
        }
        let Some(info) = infos[r].as_ref() else { continue };
        let row_chars = &info.chars;
        let total = row_chars.len().max(1);
        let sung_in_row = (fill_chars - char_base as f32).clamp(0.0, total as f32);
        let colour_of = |j: usize| -> u32 {
            let (sung_c, unsung_c, _) = crate::logic::style::glyph_colours(cfg.style, &pal, char_base + j, total, secs as f32, cfg.text, highlight);
            let part = (sung_in_row - j as f32).clamp(0.0, 1.0);
            crate::logic::style::lerp(unsung_c, sung_c, part)
        };
        let spans = &info.spans;
        let active = crate::logic::style::active_word(spans, sung_in_row);
        let key = (w.index, r, active);
        if new_word.0 != Some(key) {
            new_word = (Some(key), now);
        }
        let age = (now - new_word.1) as f32;
        let Some(widths) = &info.widths else {
            // Widths not measured yet (the first frames): the whole row in its middle colour.
            let _ = mesh_tag(d, f.at(pos, 0.0, y), &f, sc, row, true, st, false, argb(colour_of(total / 2), alpha));
            char_base += total + 1;
            continue;
        };
        let (side, whole, row_w) = (info.side, info.whole, info.row_w);
        let tilt = 0.03 * (secs * tau / 7.0).sin();
        for (k, &(s0, s1)) in spans.iter().enumerate() {
            let ww = info.ww[k];
            let u = side * ((info.before[k] + ww / 2.0 - row_w / 2.0) * 0.025) as f64 * sc;
            let lift = if active == Some(k) { 0.08 * sc * crate::logic::style::bounce(age) as f64 / 3.0 } else { 0.0 };
            let at = f.at(pos, u, y + u * tilt + lift);
            // A whole word (shaping scripts, right-to-left rows) in its middle colour; other words glyph by glyph
            // from the word's left end, each glyph's mesh shared by every line.
            if whole || side < 0.0 {
                let _ = mesh_tag(d, at, &f, sc, &info.words[k], true, st, false, argb(colour_of((s0 + s1) / 2), alpha));
            } else {
                let mut x = -(ww as f64) / 2.0;
                for j in s0..s1 {
                    let g = f.at(at, x * 0.025 * sc, 0.0);
                    let _ = glyph_tag(d, info.meshes[j], glyph_key(row_chars[j], st), g, &f, sc, argb(colour_of(j), alpha));
                    x += widths[j] as f64;
                }
            }
        }
        char_base += total + 1;
    }
    w.word = new_word.0;
    w.word_since = new_word.1;
}

/// The current line's position for the note particles and when the world draw last wrote it, read by the client tick.
/// Only a fresh one counts: the draw stops writing when the song stops, the lyrics go or the world style is off, and a
/// stale position kept notes rising over nothing (2026-11-27 test).
static NOTES_AT: Mutex<Option<([f64; 3], i64)>> = Mutex::new(None);
static NOTE: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = NOTE.set(r.particle_key("minecraft:note"));
}

/// Client tick: a note particle near the current line every 6 ticks while the song plays.
pub fn notes_tick(host: &mut dyn ClientHost, tick: u64, song_secs: f64) {
    if tick % 6 != 0 {
        return;
    }
    let Some((at, when)) = *NOTES_AT.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    if crate::platform::now_ms() - when > 300 {
        return;
    }
    let Some(key) = NOTE.get() else { return };
    // A cheap scatter from the tick count.
    let h = tick.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let f = |shift: u32| ((h >> shift) & 0xFFFF) as f64 / 65535.0;
    let pos = [at[0] + (f(0) - 0.5) * 1.6, at[1] + 0.2 + f(16) * 0.4, at[2] + (f(32) - 0.5) * 1.6];
    // The note particle takes its colour from the x velocity (0..1 around the colour wheel).
    let colour = (song_secs * 0.05).rem_euclid(1.0);
    let _ = host.add_particle(&ParticleOptions::simple(*key), pos, [colour, 0.0, 0.0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view wide and tall enough that nothing is held back.
    fn wide() -> View {
        View { v_half: 89.0, h_half: 89.0, half_width: 0.0, tall: 0.0, pad: 0.0 }
    }

    /// At the default 70° field of view and 16:9, in a level view, every new Ahead and Sky line projects all on
    /// screen (three rows of the widest text).
    #[test]
    fn new_lines_fit_the_screen() {
        let v_half: f64 = 35.0;
        let h_half = (v_half.to_radians().tan() * 16.0 / 9.0).atan().to_degrees();
        let px = 0.025 * TEXT_SCALE;
        let view = View { v_half, h_half, half_width: 55.0 * px, tall: 3.0 * row_px() * px, pad: 0.0 };
        let (tan_h, tan_v) = (h_half.to_radians().tan(), v_half.to_radians().tan());
        for seed in 0..50u64 {
            for right in [true, false] {
                for height in [-2.0, 2.5, 5.0] {
                    let (at, up, _) = place_ahead([0.0; 3], 0.0, (right, seed), (15.0, height), 0.0, &view);
                    let z = at[2];
                    assert!((at[0].abs() + view.half_width) / z <= tan_h, "{at:?}");
                    assert!((up + LINE_TOP).abs().max((up + LINE_TOP - view.tall).abs()) / z <= tan_v, "{at:?}");
                }
            }
            for step in 0..3 {
                let (at, k) = place_sky([0.0; 3], 0.0, step, 15.0, seed, &view);
                // The outer end of a line facing the eye: out along the ring's tangent.
                let (flat, hw) = (at[0].hypot(at[2]), view.half_width * k);
                let (x, z) = (at[0].abs() + hw * at[2] / flat, at[2] - hw * at[0].abs() / flat);
                assert!(x / z <= tan_h, "{at:?}");
                assert!((at[1] + (LINE_TOP + DRIFT_ROOM) * k) / z <= tan_v, "{at:?}");
            }
        }
    }

    /// A normal line keeps its size; one too big for the screen (an ultrawide's short height, a large text size) is
    /// made smaller until its rows and width fit straight ahead.
    #[test]
    fn big_lines_shrink_to_fit() {
        let v_half: f64 = 35.0;
        let h_half = (v_half.to_radians().tan() * 21.0 / 9.0).atan().to_degrees();
        let px = 0.025 * TEXT_SCALE;
        let normal = View { v_half, h_half, half_width: 40.0 * px, tall: 2.0 * row_px() * px, pad: 0.0 };
        assert_eq!(normal.shrink(Placement::Ahead, 15.0, 2.5), 1.0);
        let big = View { half_width: normal.half_width * 3.0, tall: normal.tall * 12.0, ..normal };
        for placement in [Placement::Ahead, Placement::Sky] {
            let k = big.shrink(placement, 15.0, 2.5);
            assert!(k < 1.0 && k >= 0.2, "{k}");
        }
        let k = big.shrink(Placement::Ahead, 15.0, 2.5);
        let bottom = 2.5 - HEIGHT_JITTER + LINE_TOP - big.tall * k;
        assert!(big.fits(0.0, big.half_width * k, 15.0, (bottom, bottom), false));
    }

    #[test]
    fn wraps_at_the_row_width() {
        let px = |s: &str| s.chars().count() as f32 * 6.0;
        assert_eq!(wrap("short", px), vec!["short".to_string()]);
        let rows = wrap("She said she didn't have no man to call her own", px);
        assert!(rows.len() >= 3, "{rows:?}");
        assert!(rows.iter().all(|r| px(r) <= WRAP_PX), "{rows:?}");
        assert_eq!(rows.join(" "), "She said she didn't have no man to call her own");
    }

    /// Ahead: a line 15 m out at the speed of a walk, 2.5 ± 0.6 m above the eye, 32.5-50° to the side asked for.
    #[test]
    fn ahead_sits_out_to_the_side() {
        for seed in 0..50u64 {
            for right in [true, false] {
                let (at, up, k) = place_ahead([0.0; 3], 0.0, (right, seed), (15.0, 2.5), 4.0, &wide());
                let dist = at[0].hypot(at[2]);
                assert!((dist - 17.0).abs() < 1e-9 && (k - 17.0 / 15.0).abs() < 1e-9, "{dist} {k}");
                assert!((up - 2.5).abs() <= HEIGHT_JITTER + 1e-9 && (at[1] - up).abs() < 1e-12);
                // Looking south (+z): the right is west (-x).
                let ang = (-at[0]).atan2(at[2]).to_degrees();
                let want = if right { 1.0 } else { -1.0 };
                assert!(ang * want >= 32.4 && ang * want <= 50.1, "{ang}");
            }
        }
    }

    /// Sky: ahead, then right, then left, 20 m round and 14 m up.
    #[test]
    fn sky_goes_ahead_right_left() {
        let angs: Vec<f64> = (0..3)
            .map(|s| {
                let (at, k) = place_sky([0.0; 3], 0.0, s, 15.0, 7, &wide());
                assert!((at[0].hypot(at[2]) - SKY_RADIUS).abs() < 1e-9 && at[1] == SKY_HEIGHT);
                assert!((k - SKY_RADIUS.hypot(SKY_HEIGHT) / 15.0).abs() < 1e-9);
                (-at[0]).atan2(at[2]).to_degrees()
            })
            .collect();
        assert!(angs[0].abs() <= SKY_JITTER + 1e-9);
        assert!((angs[1] - SKY_SPREAD).abs() <= SKY_JITTER + 1e-9 && (angs[2] + SKY_SPREAD).abs() <= SKY_JITTER + 1e-9, "{angs:?}");
    }

    /// Carried along only past walking speed, fully at 20 blocks/s.
    #[test]
    fn follows_only_when_fast() {
        assert_eq!(follow_share(5.6), 0.0);
        assert!(follow_share(13.5) > 0.4 && follow_share(13.5) < 0.6);
        assert_eq!(follow_share(25.0), 1.0);
    }

    /// The facing is square: right and up are unit and at right angles at any view; a sky line seen up at 35° leans
    /// back to face the eye.
    #[test]
    fn facing_is_square() {
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 30.0), (-135.0, -40.0), (720.0, 80.0)] {
            let f = Facing::view(yaw, pitch);
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            assert!((dot(f.right, f.right) - 1.0).abs() < 1e-9 && (dot(f.up, f.up) - 1.0).abs() < 1e-9 && dot(f.right, f.up).abs() < 1e-9);
            // Square to the view.
            assert!(dot(f.up, dir(yaw, pitch)).abs() < 1e-9);
        }
        let f = sky_facing([0.0; 3], [0.0, 14.0, 20.0]);
        let to = [0.0, 14.0 / 20f64.hypot(14.0), 20.0 / 20f64.hypot(14.0)];
        assert!((f.up[0] * to[0] + f.up[1] * to[1] + f.up[2] * to[2]).abs() < 1e-9);
        assert!(f.up[2] < 0.0, "leans back, top toward the eye");
    }

    /// A row whose glyphs are not measured yet is drawn whole and looked at again next frame (never kept).
    #[test]
    fn unmeasured_rows_are_not_kept() {
        let info = RowInfo::build("zzzqqq unmeasured", false);
        assert!(info.widths.is_none() && !info.complete && !info.valid(false));
        assert_eq!(info.chars.len(), 17);
        assert_eq!(info.spans, vec![(0, 6), (7, 17)]);
    }
}
