//! Lyrics out in the world (spec 02 "In the world"), by the Placement setting:
//! - Left where sung: each line floats where it was sung, then rises and fades.
//! - Follow me: the current line hangs a set distance ahead of the player, facing them at any speed.
//! - In the sky: big lines high up ahead, readable from the ground; older lines roll up and fade.
//! - Ring around me: the lines circle the player, the new one ahead and the older ones swinging off to the left.

use super::settings::{Cfg, Placement, Where};
use crate::engine::{Snap, Status};
use crate::sunrise::*;
use std::sync::Mutex;

const MAX_LABELS: usize = 4;
const FADE_MS: f32 = 4000.0;
const RISE_PER_S: f64 = 0.25;
const ROW_GAP: f64 = 0.27;
const SPLIT_AT: usize = 40;
/// Follow me: how fast the line swings after the view (time constant, ms). Eased by time, not per frame, and the
/// position is pinned to the camera's own (interpolated) eye, so it keeps its distance at any speed: sprint-flight,
/// elytra, riding, falling (2026-12-05 report: it fell behind or drifted off at speed).
pub const FOLLOW_TAU_MS: f32 = 90.0;
/// In the sky: size (times a name tag's), how far ahead and how high, and how slowly it turns after the view.
const SKY_SCALE: f64 = 20.0;
const SKY_AHEAD: f64 = 36.0;
// 12 m up at 36 m ahead: about 18° over the horizon, so a big (20×) two-row line stays under the top of a level view
// (the vertical field of view is the same at 21:9; 16 m clipped its top row in the 2560×1080 shot).
const SKY_UP: f64 = 12.0;
const SKY_TAU_MS: f32 = 700.0;
/// cos 100°: a line further round than this from the view is not drawn.
const BEHIND_COS: f64 = -0.173_648;
/// Ring around me: the angle between neighbouring lines, and how fast they swing to their places.
const RING_STEP: f32 = 65.0;
const RING_TAU_MS: f32 = 180.0;
/// Ring around me: older lines stay round you this long (Left where sung: `FADE_MS`).
const RING_FADE_MS: f32 = 12000.0;
const SKY_FADE_MS: f32 = 2500.0;

struct Label {
    rows: Vec<String>,
    at: [f64; 3],
    /// Playing time since it stopped being current (ms); frozen while paused.
    age: f32,
    current: bool,
    /// How far it has been pushed up (blocks) to make room for the lines after it, and where it is easing to: a new
    /// line appears where the last one was (2026-12-05 VM test: the two overlapped until the old one faded).
    lift: f64,
    lift_to: f64,
    /// Ring around me: its angle (yaw, degrees) and the one it swings to.
    ang: f32,
    ang_to: f32,
    /// Ring around me: the share of the distance that is clear of blocks, eased.
    frac: f64,
}

struct World {
    epoch: u64,
    index: Option<usize>,
    labels: Vec<Label>,
    last_frame: i64,
    /// Follow me: the eased yaw and pitch; In the sky: the slower eased yaw.
    yaw: Option<f32>,
    pitch: f32,
    sky_yaw: Option<f32>,
    /// Open air (2026-12-05 feedback: lines must sit in open air you can see, never in a wall): the eye and the label
    /// offsets this frame asks the client tick to check, what the tick found (the clear share of each offset, 0..1)
    /// and Follow me's eased share.
    ray_eye: [f64; 3],
    rays: Vec<[f64; 3]>,
    clear: Vec<f64>,
    follow_frac: f64,
    /// The sung word (line, row, word) and since when (wall ms), for its bob.
    word: Option<(Option<usize>, usize, Option<usize>)>,
    word_since: i64,
}

static WORLD: Mutex<World> = Mutex::new(World { epoch: u64::MAX, index: None, labels: Vec::new(), last_frame: 0, yaw: None, pitch: 0.0, sky_yaw: None, ray_eye: [0.0; 3], rays: Vec::new(), clear: Vec::new(), follow_frac: 1.0, word: None, word_since: 0 });

/// Split a long line into two rows at the space nearest the middle.
fn split(text: &str) -> Vec<String> {
    if text.chars().count() <= SPLIT_AT {
        return vec![text.to_string()];
    }
    let mid = text.len() / 2;
    let cut = text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).min_by_key(|i| i.abs_diff(mid));
    match cut {
        Some(i) => vec![text[..i].trim().to_string(), text[i..].trim().to_string()],
        // No spaces (Chinese, Japanese, Thai): halve it between letter clusters.
        None => match crate::logic::style::halve(text) {
            Some((a, b)) => vec![a, b],
            None => vec![text.to_string()],
        },
    }
}

/// Left where sung: where a new line goes, ahead of the view plus the glide lead (spec 09: flying fast, lines are
/// left where you're going, not behind you).
fn sung_at(eye: [f64; 3], yaw_deg: f32, cfg: &Cfg) -> [f64; 3] {
    let yaw = (yaw_deg as f64).to_radians();
    let lead = glide_lead();
    [eye[0] - yaw.sin() * cfg.world_distance + lead[0], eye[1] + cfg.world_height - 0.5 + lead[1], eye[2] + yaw.cos() * cfg.world_distance + lead[2]]
}

/// The share of the way to go that easing with time constant `tau_ms` covers in `dt_ms`: the same feel at 30 or
/// 300 frames a second.
pub fn ease_k(dt_ms: f32, tau_ms: f32) -> f32 {
    1.0 - (-dt_ms.max(0.0) / tau_ms).exp()
}

/// `from` eased toward `to` by `k`, the short way round.
fn ease_angle(from: f32, to: f32, k: f32) -> f32 {
    from + (((to - from + 540.0).rem_euclid(360.0)) - 180.0) * k
}

/// The unit vector for a yaw and pitch (degrees, the game's: yaw 0 looks south, pitch down is positive).
fn dir(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let (y, p) = ((yaw_deg as f64).to_radians(), (pitch_deg as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// A label's right-hand direction when it faces a viewer looking along `yaw_deg`.
fn right_of(yaw_deg: f32) -> [f64; 3] {
    let y = (yaw_deg as f64).to_radians();
    [-y.cos(), 0.0, -y.sin()]
}

/// Follow me: the line's place, `distance` along the eased view from the eye. The pitch is followed at 0.6 (up to
/// 40°), so looking down a dive or up a climb keeps it on screen.
fn follow_at(eye: [f64; 3], yaw: f32, pitch: f32, cfg: &Cfg) -> [f64; 3] {
    let v = dir(yaw, (pitch * 0.6).clamp(-40.0, 40.0));
    let k = cfg.world_distance;
    [eye[0] + v[0] * k, eye[1] + v[1] * k + cfg.world_height - 0.5, eye[2] + v[2] * k]
}

static GLIDE: std::sync::Mutex<crate::logic::glide::Glide> = std::sync::Mutex::new(crate::logic::glide::Glide::new());

/// The camera position each frame (world draw), for the glide lead.
pub fn track_camera(view: &WorldRenderView<'_>) {
    let pos = view.camera_entity_eye.unwrap_or(view.camera.position);
    GLIDE.lock().unwrap_or_else(|e| e.into_inner()).update(pos, crate::platform::now_ms());
}

/// How far ahead new world lyrics go now.
pub fn glide_lead() -> [f64; 3] {
    GLIDE.lock().unwrap_or_else(|e| e.into_inner()).lead()
}

fn styled(text: &str, rgb: u32) -> Text {
    let mut st = crate::sunrise::TextStyle::default();
    st.color = Some(format!("#{:06X}", rgb & 0xFF_FFFF));
    Text::literal(text).with_style(st)
}

/// One world label from a retained mesh (the 0.1 ms frame budget): `text` laid out once, white and full bright, then
/// tinted `argb` each frame, so colours and fades still change per frame. Placed as a name tag is (its top 0.5 above
/// `at`, a name tag's size), upright and facing the camera's yaw. `centre` centres it on `at`; otherwise `at` is its
/// left end. False when there is no mesh yet (the caller draws the name tag instead).
#[allow(clippy::too_many_arguments)]
fn mesh_tag(d: &mut dyn WorldDrawContext, at: [f64; 3], right: [f64; 3], scale: f64, text: &str, centre: bool, see_through: bool, backdrop: bool, argb: u32) -> bool {
    let s = 0.025 * scale as f32;
    let (rx, rz) = (right[0] as f32, right[2] as f32);
    let pose = [rx * s, 0.0, -rz * s, 0.0, 0.0, -s, 0.0, 0.0, rz * s, 0.0, rx * s, 0.0];
    let origin = [at[0], at[1] + 0.5 * scale, at[2]];
    // A single glyph (the animated styles draw lines glyph by glyph): the glyph cache, with no key string to build.
    let mut it = text.chars();
    if let (Some(c), None, false, false) = (it.next(), it.next(), centre, backdrop) {
        let k = glyph_key(c, see_through);
        return glyph_tag(d, super::meshes::glyphs(&[k])[0], k, at, right, scale, argb);
    }
    let key = format!("n{}{}{}|{text}", centre as u8, see_through as u8, backdrop as u8);
    let width = |d: &dyn WorldDrawContext| if centre { d.text_width(&Text::literal(text)) } else { 0.0 };
    let options = || {
        let mut o = crate::sunrise::WorldTextOptions::default().with_glowing().with_at([-width(&*d) / 2.0, 0.0]);
        o.see_through = see_through;
        o.background = if backdrop { 0x3F00_0000 } else { 0 };
        o.outline = if backdrop { None } else { Some(super::meshes::WORLD_OUTLINE) };
        o
    };
    let Some(mesh) = super::meshes::get(&key, || Text::literal(text), options) else { return false };
    crate::perf_count(1);
    if d.draw_text_mesh(mesh, origin, pose, argb).is_ok() {
        return true;
    }
    super::meshes::forget(&key);
    false
}

fn glyph_key(c: char, see_through: bool) -> (char, super::meshes::Glyph) {
    use super::meshes::Glyph;
    (c, if see_through { Glyph::WorldSeeThrough } else { Glyph::World })
}

/// One glyph from its cached mesh (looked up for the whole row at once), its left end at `at`. False when the mesh is
/// not made yet.
fn glyph_tag(d: &mut dyn WorldDrawContext, mesh: Option<crate::sunrise::TextMeshRef>, k: (char, super::meshes::Glyph), at: [f64; 3], right: [f64; 3], scale: f64, argb: u32) -> bool {
    let Some(mesh) = mesh else { return false };
    let s = 0.025 * scale as f32;
    let (rx, rz) = (right[0] as f32, right[2] as f32);
    let pose = [rx * s, 0.0, -rz * s, 0.0, 0.0, -s, 0.0, 0.0, rz * s, 0.0, rx * s, 0.0];
    crate::perf_count(1);
    if d.draw_text_mesh(mesh, [at[0], at[1] + 0.5 * scale, at[2]], pose, argb).is_ok() {
        return true;
    }
    super::meshes::forget_glyph(k);
    false
}

/// Follow me under `SUNNYLYRICS_PERF`: every 2 s the game log gets the player's top speed and the line's distance from
/// the eye and angle off the view centre (min..max), the evidence that it keeps its place at any speed.
struct Probe {
    since: i64,
    last: Option<([f64; 3], i64)>,
    speed: f64,
    dist: (f64, f64),
    off: (f64, f64),
}
static PROBE: Mutex<Probe> = Mutex::new(Probe { since: 0, last: None, speed: 0.0, dist: (f64::MAX, 0.0), off: (f64::MAX, 0.0) });

/// Once a client tick: how much of each offset the last frame asked about is clear of blocks, by rays from the eye
/// to the label's middle and to points 1.3 m to each side (a line is about 3 m wide), on the shapes the third-person
/// camera stops on (glass and bars let it through). A hit pulls the label in to 0.6 m before the block, at least
/// 0.8 m from the eye; an unloaded column counts as clear.
pub fn clear_tick(host: &dyn ClientHost) {
    let (eye, rays) = {
        let w = WORLD.lock().unwrap_or_else(|e| e.into_inner());
        (w.ray_eye, w.rays.clone())
    };
    if rays.is_empty() {
        return;
    }
    let Some(level) = host.level(host.dimension()) else { return };
    let share = |o: [f64; 3]| -> f64 {
        let len = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
        if len < 1e-6 {
            return 1.0;
        }
        let to = [eye[0] + o[0] * (len + 0.6) / len, eye[1] + o[1] * (len + 0.6) / len, eye[2] + o[2] * (len + 0.6) / len];
        match level.clip(host, eye, to, ClipBlock::Visual, ClipFluid::None, CollisionContext::Empty) {
            Ok(ClipOutcome::Hit(h)) if !h.miss => {
                let d = ((h.location[0] - eye[0]).powi(2) + (h.location[1] - eye[1]).powi(2) + (h.location[2] - eye[2]).powi(2)).sqrt();
                ((d - 0.6).max(0.8) / len).min(1.0)
            }
            _ => 1.0,
        }
    };
    let clear: Vec<f64> = rays
        .iter()
        .map(|&o| {
            let flat = (o[0] * o[0] + o[2] * o[2]).sqrt().max(1e-6);
            let side = [-o[2] / flat * 1.3, 0.0, o[0] / flat * 1.3];
            let ends = [[o[0] + side[0], o[1], o[2] + side[2]], [o[0] - side[0], o[1], o[2] - side[2]]];
            ends.iter().fold(share(o), |m, &e| m.min(share(e)))
        })
        .collect();
    WORLD.lock().unwrap_or_else(|e| e.into_inner()).clear = clear;
}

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

fn follow_probe(eye: [f64; 3], at: [f64; 3], yaw: f32, pitch: f32, now: i64) {
    let mut p = PROBE.lock().unwrap_or_else(|e| e.into_inner());
    let d = [at[0] - eye[0], at[1] + 0.5 - eye[1], at[2] - eye[2]];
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
        crate::perf_line(format!("sunnylyrics follow: top speed {:.1} m/s, distance {:.2}..{:.2} m, off view {:.1}..{:.1} deg, mesh misses {miss}, draw errors {derr}, prepare errors {perr}", p.speed, p.dist.0, p.dist.1, p.off.0, p.off.1));
        *p = Probe { since: now, last: p.last, speed: 0.0, dist: (f64::MAX, 0.0), off: (f64::MAX, 0.0) };
    }
}

fn argb(rgb: u32, alpha: u8) -> u32 {
    (alpha as u32) << 24 | (rgb & 0xFF_FFFF)
}

pub fn draw(view: &WorldRenderView<'_>, d: &mut dyn WorldDrawContext, cfg: &Cfg, snap: &Snap, visible: bool) {
    let mut w = WORLD.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::platform::now_ms();
    let dt = if w.last_frame == 0 { 0.0 } else { (now - w.last_frame).clamp(0, 250) as f32 };
    w.last_frame = now;
    if w.epoch != snap.epoch {
        w.epoch = snap.epoch;
        w.labels.clear();
        w.index = None;
    }
    if crate::perf_on() {
        why(0, now);
    }
    if !visible || cfg.show == Where::Hud {
        if crate::perf_on() {
            why(if visible { 2 } else { 1 }, now);
        }
        return;
    }
    let eye = view.camera_entity_eye.unwrap_or(view.camera.position);
    let (cam_yaw, cam_pitch) = (view.camera.yaw, view.camera.pitch);
    let place = cfg.placement;
    // Follow me and In the sky: the view eased by time (the short way round).
    let k = ease_k(dt, FOLLOW_TAU_MS);
    let yaw = w.yaw.map_or(cam_yaw, |y| ease_angle(y, cam_yaw, k));
    w.pitch = if w.yaw.is_some() { w.pitch + (cam_pitch - w.pitch) * k } else { cam_pitch };
    w.yaw = Some(yaw);
    let sky_yaw = w.sky_yaw.map_or(cam_yaw, |y| ease_angle(y, cam_yaw, ease_k(dt, SKY_TAU_MS)));
    w.sky_yaw = Some(sky_yaw);

    let Status::Ready(track) = &snap.status else {
        if crate::perf_on() {
            why(3, now);
        }
        w.labels.clear();
        return;
    };
    let idx = track.line_at(snap.lyric_time);
    if crate::perf_on() && !w.labels.iter().any(|l| l.current) && idx.is_none_or(|i| track.lines[i].text.is_empty()) {
        why(4, now);
        WHY_T.store(snap.lyric_time, std::sync::atomic::Ordering::Relaxed);
    }
    if idx != w.index {
        w.index = idx;
        for l in &mut w.labels {
            l.current = false;
        }
        if let Some(i) = idx
            && !track.lines[i].text.is_empty()
        {
            let at = sung_at(eye, cam_yaw, cfg);
            // Pulled in to stay in front of a wall (the share the tick found for this direction).
            let f = if place == Placement::Sung { w.clear.first().copied().unwrap_or(1.0) } else { 1.0 };
            let at = [eye[0] + (at[0] - eye[0]) * f, at[1], eye[2] + (at[2] - eye[2]) * f];
            let rows = split(&track.lines[i].text);
            // The older lines move up by the new line's height, so they stack above it instead of under it.
            let room = rows.len() as f64 * ROW_GAP + 0.08;
            for l in &mut w.labels {
                l.lift_to += room;
            }
            // Ring around me: the new line ahead, the older ones a step further left each.
            for (k, l) in w.labels.iter_mut().rev().enumerate() {
                l.ang_to = cam_yaw - (k + 1) as f32 * RING_STEP;
            }
            w.labels.push(Label { rows, at, age: 0.0, current: true, lift: 0.0, lift_to: 0.0, ang: cam_yaw, ang_to: cam_yaw, frac: 1.0 });
        }
    }
    // Age the old lines while the song plays; drop the faded and the extras.
    let playing = snap.playing;
    for l in &mut w.labels {
        if !l.current && playing {
            l.age += dt;
        }
        // Ease toward the room made for newer lines (about a fifth of a second).
        l.lift += (l.lift_to - l.lift) * (dt as f64 / 60.0).min(1.0);
        l.ang = ease_angle(l.ang, l.ang_to, ease_k(dt, RING_TAU_MS));
    }
    // Open air: the offsets for the tick to check, and the eased clear shares (in fast, out slowly).
    let ease_frac = |f: f64, to: f64| f + (to - f) * ease_k(dt, if to < f { 50.0 } else { 300.0 }) as f64;
    let lift = [0.0, 0.4, 0.0];
    let off = |at: [f64; 3]| [at[0] - eye[0] + lift[0], at[1] - eye[1] + lift[1], at[2] - eye[2] + lift[2]];
    let ring_r = cfg.world_distance.max(3.5) + 1.0;
    let ring_at = |ang: f32| {
        let v = dir(ang, 0.0);
        [eye[0] + v[0] * ring_r, eye[1] + cfg.world_height - 0.5, eye[2] + v[2] * ring_r]
    };
    let rays: Vec<[f64; 3]> = match place {
        Placement::Follow => vec![off(follow_at(eye, yaw, w.pitch, cfg))],
        Placement::Sung => vec![off(sung_at(eye, cam_yaw, cfg))],
        Placement::Ring => w.labels.iter().map(|l| off(ring_at(l.ang))).collect(),
        Placement::Sky => Vec::new(),
    };
    let clear = if w.clear.len() == rays.len() { w.clear.clone() } else { vec![1.0; rays.len()] };
    w.follow_frac = if place == Placement::Follow { ease_frac(w.follow_frac, clear[0]) } else { 1.0 };
    if place == Placement::Ring {
        for (l, c) in w.labels.iter_mut().zip(&clear) {
            l.frac = ease_frac(l.frac, *c);
        }
    }
    w.ray_eye = eye;
    w.rays = rays;
    // In the sky an older line rises a 20× line-height and soon meets the top of the view: it fades faster.
    let fade_ms = match place {
        Placement::Ring => RING_FADE_MS,
        Placement::Sky => SKY_FADE_MS,
        _ => FADE_MS,
    };
    w.labels.retain(|l| l.current || l.age < fade_ms);
    while w.labels.len() > MAX_LABELS {
        w.labels.remove(0);
    }
    // Styles (spec 06): glyph colours, words that move on their own, drift, tilt.
    let animated = cfg.style.animated();
    let pal = super::hud::palette(cfg, snap);
    let secs = snap.lyric_time as f64 / 1000.0;
    let tau = std::f64::consts::TAU;
    let cam_right = right_of(cam_yaw);
    let (cam_pos, cam_fwd) = (view.camera.position, dir(cam_yaw, 0.0));
    let sky = dir(sky_yaw, 0.0);
    let sky_at = [eye[0] + sky[0] * SKY_AHEAD, eye[1] + SKY_UP, eye[2] + sky[2] * SKY_AHEAD];
    // The current line's fill and active word.
    let (fill_chars, line_len) = match idx {
        Some(i) => {
            let line = &track.lines[i];
            let next = track.lines.get(i + 1).map(|l| l.time_ms);
            let n = line.text.chars().count();
            (crate::logic::karaoke::fill(line, next, snap.word_time) * n as f32, n)
        }
        None => (0.0, 0),
    };
    let _ = line_len;
    let now_w = now;
    let mut active_pos = None;
    let word_state = (w.word, w.word_since);
    let mut new_word = word_state;
    for l in &w.labels {
        // Where, facing which way, and how big (times a name tag).
        let fade = (l.age / fade_ms).clamp(0.0, 1.0);
        let old_alpha = (200.0 * (1.0 - fade) + 26.0 * fade) as u8;
        let (pos, right, sc) = match place {
            Placement::Sung if l.current => (l.at, cam_right, 1.0),
            Placement::Sung => ([l.at[0], l.at[1] + RISE_PER_S * l.age as f64 / 1000.0 + l.lift, l.at[2]], cam_right, 1.0),
            Placement::Follow if l.current => {
                let at = follow_at(eye, yaw, w.pitch, cfg);
                let f = w.follow_frac;
                let at = [eye[0] + (at[0] - eye[0]) * f, eye[1] + (at[1] - eye[1]) * f, eye[2] + (at[2] - eye[2]) * f];
                if crate::perf_on() {
                    follow_probe(eye, at, cam_yaw, cam_pitch, now);
                }
                // Pulled in before a wall, it shrinks with the distance, so it looks the same size and stays whole.
                (at, cam_right, f.max(0.15))
            }
            Placement::Follow => continue,
            Placement::Sky => ([sky_at[0], sky_at[1] + l.lift * SKY_SCALE, sky_at[2]], cam_right, SKY_SCALE),
            Placement::Ring => {
                // A line is about 3-4 m wide: at 4.5 m and 65° apart, neighbours do not overlap.
                let at = ring_at(l.ang);
                let at = [eye[0] + (at[0] - eye[0]) * l.frac, at[1], eye[2] + (at[2] - eye[2]) * l.frac];
                (at, right_of(l.ang), l.frac.max(0.15))
            }
        };
        let (base_rgb, alpha) = if l.current { (cfg.highlight, 255u8) } else { (cfg.text, old_alpha) };
        // Only meshes scale: a big line waits a frame for its mesh rather than flash up name-tag size.
        let small = sc == 1.0;
        // The sky is far off: hills and trees must not hide it.
        let sky_through = place == Placement::Sky;
        // Drift: a slow sway and bob of the whole line.
        let pos = if animated {
            let sway = 0.06 * sc * (secs * tau / 5.1).sin();
            let bob = 0.04 * sc * (secs * tau / 3.7).sin();
            [pos[0] + right[0] * sway, pos[1] + bob, pos[2] + right[2] * sway]
        } else {
            pos
        };
        if l.current {
            active_pos = Some(pos);
        }
        // Behind the camera (over 100° off the view, which leaves the widest field of view and a line's half-width
        // in): no draws. Ring around me keeps lines 65° apart all round, so this halves its glyph draws.
        let to = [pos[0] - cam_pos[0], 0.0, pos[2] - cam_pos[2]];
        let flat = (to[0] * to[0] + to[2] * to[2]).sqrt();
        if flat > 1.0 && (to[0] * cam_fwd[0] + to[2] * cam_fwd[2]) / flat < BEHIND_COS {
            continue;
        }
        let n = l.rows.len();
        let mut char_base = 0usize;
        for (r, row) in l.rows.iter().enumerate() {
            let y = pos[1] + (n - 1 - r) as f64 * ROW_GAP * sc;
            // Styled modes never get the name-tag box (one box per word looked bad); Classic follows the setting.
            let opts = NameTagOptions::new(l.current && cfg.see_through, cfg.world_backdrop && !animated, 0xFF).with_faded_alpha(alpha).with_exact_light();
            let (st, bg) = ((l.current && cfg.see_through) || sky_through, cfg.world_backdrop && !animated);
            if !animated {
                if !mesh_tag(d, [pos[0], y, pos[2]], right, sc, row, true, st, bg, argb(base_rgb, alpha)) && small {
                    let _ = d.name_tag([pos[0], y, pos[2]], &styled(row, base_rgb), opts);
                }
                continue;
            }
            let row_chars: Vec<char> = row.chars().collect();
            let total = row_chars.len().max(1);
            // Sung glyphs (for older lines: all of them).
            let sung_in_row = if l.current { (fill_chars - char_base as f32).clamp(0.0, total as f32) } else { total as f32 };
            let colour_of = |j: usize| -> u32 {
                let (sung_c, unsung_c, _) = crate::logic::style::glyph_colours(cfg.style, &pal, char_base + j, total, secs as f32, cfg.text, cfg.highlight);
                let part = (sung_in_row - j as f32).clamp(0.0, 1.0);
                crate::logic::style::lerp(unsung_c, sung_c, part)
            };
            let spans = crate::logic::style::words(row);
            let active = if l.current { crate::logic::style::active_word(&spans, sung_in_row) } else { None };
            if l.current {
                let key = (w.index, r, active);
                if new_word.0 != Some(key) {
                    new_word = (Some(key), now_w);
                }
            }
            let age = (now_w - new_word.1) as f32;
            match super::hud::known_widths(row) {
                // One label per word, laid out along the camera's right, so the sung word can bob on its own.
                Some(widths) => {
                    let row_w: f32 = widths.iter().sum();
                    // Right to left: the first word sits at the right end.
                    let side = if crate::logic::style::rtl(row) { -1.0 } else { 1.0 };
                    let whole = crate::logic::style::whole_row(row);
                    let tilt = 0.03 * (secs * tau / 7.0).sin();
                    // Every glyph mesh of the row under one cache lock.
                    let row_meshes = if whole || side < 0.0 { Vec::new() } else { super::meshes::glyphs(&row_chars.iter().map(|&c| glyph_key(c, st)).collect::<Vec<_>>()) };
                    for (k, &(s0, s1)) in spans.iter().enumerate() {
                        let before: f32 = widths[..s0].iter().sum();
                        let ww: f32 = widths[s0..s1].iter().sum();
                        let u = side * ((before + ww / 2.0 - row_w / 2.0) * 0.025) as f64 * sc;
                        let lift = if active == Some(k) { 0.08 * sc * crate::logic::style::bounce(age) as f64 / 3.0 } else { 0.0 };
                        let at = [pos[0] + right[0] * u, y + u * tilt + lift, pos[2] + right[2] * u];
                        // A word in a shaping script or with marks is one span (the game shapes within a span's run),
                        // coloured as its middle; others colour glyph by glyph.
                        // From meshes: a whole word (shaping scripts, right-to-left rows) in its middle colour, other
                        // words glyph by glyph from the word's left end, each glyph's mesh shared by every line.
                        let word: String = row_chars[s0..s1].iter().collect();
                        let drawn = if whole || side < 0.0 {
                            mesh_tag(d, at, right, sc, &word, true, st, false, argb(colour_of((s0 + s1) / 2), alpha)) || !small
                        } else {
                            let mut x = -(ww as f64) / 2.0;
                            for j in s0..s1 {
                                let w = widths[j] as f64;
                                let g = [at[0] + right[0] * x * 0.025 * sc, at[1], at[2] + right[2] * x * 0.025 * sc];
                                if !glyph_tag(d, row_meshes[j], glyph_key(row_chars[j], st), g, right, sc, argb(colour_of(j), alpha)) && small {
                                    // Not made yet: this glyph as a name tag, centred where its mesh will be.
                                    let mid = [g[0] + right[0] * w * 0.0125, g[1], g[2] + right[2] * w * 0.0125];
                                    let _ = d.name_tag(mid, &styled(&row_chars[j].to_string(), colour_of(j)), opts);
                                }
                                x += w;
                            }
                            true
                        };
                        if drawn {
                            continue;
                        }
                        let text = if whole {
                            styled(&word, colour_of((s0 + s1) / 2))
                        } else {
                            let mut text = Text::literal("");
                            for j in s0..s1 {
                                text = text.append(styled(&row_chars[j].to_string(), colour_of(j)));
                            }
                            text
                        };
                        let _ = d.name_tag(at, &text, opts);
                    }
                }
                // Widths unknown yet (no HUD frame): the whole row, coloured glyph by glyph (name-tag size only).
                None if !small => {}
                None if crate::logic::style::whole_row(row) => {
                    let _ = d.name_tag([pos[0], y, pos[2]], &styled(row, colour_of(total / 2)), opts);
                }
                None => {
                    let mut text = Text::literal("");
                    for (j, c) in row_chars.iter().enumerate() {
                        text = text.append(styled(&c.to_string(), colour_of(j)));
                    }
                    let _ = d.name_tag([pos[0], y, pos[2]], &text, opts);
                }
            }
            char_base += total + 1;
        }
    }
    w.word = new_word.0;
    w.word_since = new_word.1;
    // Where the notes rise from (spec 06 "Notes").
    *NOTES_AT.lock().unwrap_or_else(|e| e.into_inner()) = if animated && snap.playing { active_pos.map(|p| (p, now)) } else { None };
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

    #[test]
    fn splits_long_lines() {
        assert_eq!(split("short"), vec!["short".to_string()]);
        let rows = split("this is a rather long lyric line that goes on and on");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.len() < 35));
    }

    /// Follow me eases by time: a 90° turn ends in the same place at 30 or 240 frames a second, and is all but done
    /// in a third of a second.
    #[test]
    fn follow_easing_ignores_frame_rate() {
        let run = |fps: f32| {
            let dt = 1000.0 / fps;
            let mut y = 0.0f32;
            for _ in 0..(fps * 0.3) as usize {
                y = ease_angle(y, 90.0, ease_k(dt, FOLLOW_TAU_MS));
            }
            y
        };
        let (slow, fast) = (run(30.0), run(240.0));
        assert!((slow - fast).abs() < 0.5, "{slow} vs {fast}");
        assert!(fast > 86.0, "{fast}");
        // The short way round: from 350° to 10° goes up through 360°.
        assert!(ease_angle(350.0, 10.0, 0.5) > 350.0);
    }

    /// The follow direction is a unit vector, so the line sits exactly the set distance from the eye.
    #[test]
    fn follow_direction_is_unit() {
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 30.0), (-135.0, -40.0), (720.0, 10.0)] {
            let v = dir(yaw, pitch);
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-9);
        }
        // Yaw 0 looks south (+z); a right vector is level and square to it.
        let (v, r) = (dir(0.0, 0.0), right_of(0.0));
        assert!(v[2] > 0.99 && (v[0] * r[0] + v[2] * r[2]).abs() < 1e-9 && r[1] == 0.0);
    }
}
