//! The Scene style (spec 07, the default): each line appears at a new spot around the scene (above a nearby mob or
//! player, or ahead at a random offset), in its own bright colour with a shadow and glow, letters revealed in time,
//! fading in and out, with silent firework sparkles.

use super::settings::Cfg;
use crate::engine::{Snap, Status};
use crate::logic::style::{self, SCENE};
use crate::sunrise::*;
use std::ops::ControlFlow;
use std::sync::Mutex;

/// The Scene style's own distance and height (blocks), as the World tab's defaults were before Ahead took them over.
const SCENE_DISTANCE: f64 = 3.5;
const SCENE_HEIGHT: f64 = 0.3;
const FADE_IN_MS: f32 = 200.0;
const FADE_OUT_MS: f32 = 500.0;
const RISE: f64 = 0.12;
const ROW_GAP: f64 = 0.27;
const ROW_CHARS: usize = 20;
/// One font pixel of a name tag, in blocks.
const PX: f64 = 0.025;

struct Label {
    rows: Vec<String>,
    colour: u32,
    at: [f64; 3],
    /// Away from the camera (for the shadow and glow copies).
    back: [f64; 3],
    line_start_ms: i64,
    line_ms: i64,
    /// Blocks per font pixel (the name tag's 0.025 until labels can scale).
    px: f64,
    /// Song-time ms the label has been showing / fading (frozen while paused).
    shown: f32,
    fading: Option<f32>,
}

struct Scene {
    epoch: u64,
    index: Option<usize>,
    labels: Vec<Label>,
    colour_i: usize,
    last_anchor: Option<EntityRef>,
    last_frame: i64,
    /// (eye, yaw, pitch) from the last frame, for picking anchors in the tick.
    camera: Option<([f64; 3], f32, f32)>,
    /// A line that needs an anchor (the tick picks it): (line index, rows, start ms, length ms).
    pending: Option<(usize, Vec<String>, i64, i64)>,
    /// A sparkle burst to fire in the tick: (where, colour).
    bursts: Vec<([f64; 3], u32)>,
    ticks: u64,
    /// Follow me: the eased yaw the current line follows.
    follow_yaw: Option<f32>,
}

/// The firework spark particle (ambient sparkles).
static SPARK: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = SPARK.set(r.particle_key("minecraft:firework"));
}

static SCENE_STATE: Mutex<Scene> = Mutex::new(Scene {
    epoch: u64::MAX,
    index: None,
    labels: Vec::new(),
    colour_i: 0,
    last_anchor: None,
    last_frame: 0,
    camera: None,
    pending: None,
    bursts: Vec::new(),
    ticks: 0,
    follow_yaw: None,
});

fn scene() -> std::sync::MutexGuard<'static, Scene> {
    SCENE_STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn forward(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// A cheap random in 0..1 from a seed.
fn rnd(seed: u64, k: u32) -> f64 {
    let h = seed.wrapping_add(k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed >> 29);
    let h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn styled(text: &str, rgb: u32) -> Text {
    let mut st = crate::sunrise::TextStyle::default();
    st.color = Some(format!("#{:06X}", rgb & 0xFF_FFFF));
    super::font::apply(&mut st);
    Text::literal(text).with_style(st)
}

/// Client tick: anchor a new line, fire sparkles (spec 07).
pub fn tick(host: &mut dyn ClientHost, cfg: &Cfg, snap: &Snap, sparkles: bool) {
    let (pending, camera, bursts, ticks, last_anchor) = {
        let mut s = scene();
        s.ticks += 1;
        (s.pending.take(), s.camera, std::mem::take(&mut s.bursts), s.ticks, s.last_anchor)
    };
    let seed = crate::platform::now_ms() as u64 ^ ticks;
    if let (Some((index, rows, start, line_ms)), Some((eye, yaw, pitch))) = (pending, camera) {
        let (target, anchor) = pick_anchor(&*host, eye, yaw, pitch, last_anchor, seed, SCENE_HEIGHT);
        let d = sub(target, eye);
        let dist = len(d).max(0.001);
        let dir = [d[0] / dist, d[1] / dist, d[2] / dist];
        let (keep, px) = placement(dist, cfg);
        // Glide lead (spec 09): flying fast, the new line appears where you're going.
        let lead = super::world::glide_lead();
        let at = [eye[0] + dir[0] * keep + lead[0], eye[1] + dir[1] * keep + lead[1], eye[2] + dir[2] * keep + lead[2]];
        let mut s = scene();
        if s.index == Some(index) {
            // Colours from the surroundings win over the Scene colours setting.
            let around = if cfg.world_ambient { super::ambient::colour() } else { None };
            let colour = around.unwrap_or_else(|| match cfg.scene_colours {
                1 => cfg.highlight & 0xFF_FFFF,
                2 => snap.palette.unwrap_or(style::VIBRANT)[s.colour_i % 3],
                _ => SCENE[s.colour_i % SCENE.len()],
            });
            s.colour_i += 1;
            for l in &mut s.labels {
                l.fading.get_or_insert(0.0);
            }
            s.labels.push(Label { rows, colour, at, back: [dir[0] * 0.01, dir[1] * 0.01, dir[2] * 0.01], line_start_ms: start, line_ms, px, shown: 0.0, fading: None });
            s.last_anchor = anchor;
            // No firework burst per line any more: even small ones ringed the text (2026-11-28 party test). The
            // ambient sparkles stay, further out.
            let _ = (sparkles, dir);
        }
    }
    if !sparkles {
        return;
    }
    for (at, colour) in bursts {
        let others = [SCENE[(seed % 5) as usize], SCENE[((seed / 5) % 5) as usize]];
        let req = FireworksRequest {
            at,
            velocity: [0.0; 3],
            explosions: vec![FireworkExplosion { shape: FireworkShape::SmallBall, colors: vec![colour, others[0], others[1]], fade_colors: vec![0xFFFFFF], trail: false, twinkle: true }],
            audible: false,
        };
        let _ = host.create_fireworks(&req);
    }
    // Ambient sparkles around the player every 1.5 s while the song plays.
    if snap.playing
        && matches!(snap.status, Status::Ready(_))
        && ticks % 30 == 0
        && let Some((eye, _, _)) = camera
    {
        let a = rnd(seed, 1) * std::f64::consts::TAU;
        // 6..10 blocks out: close ones filled the view with big particles (2026-11-27 test).
        let r = 6.0 + rnd(seed, 2) * 4.0;
        let at = [eye[0] + a.cos() * r, eye[1] - 0.5 + rnd(seed, 3) * 3.0, eye[2] + a.sin() * r];
        // Firework sparks, not fireworks: an explosion's flash lit a big pink haze over the lyrics (2026-11-28).
        if let Some(key) = SPARK.get() {
            for k in 0..5u32 {
                let p = [at[0] + (rnd(seed, 10 + k) - 0.5) * 1.5, at[1] + rnd(seed, 20 + k), at[2] + (rnd(seed, 30 + k) - 0.5) * 1.5];
                let v = [(rnd(seed, 40 + k) - 0.5) * 0.04, 0.02 + rnd(seed, 50 + k) * 0.03, (rnd(seed, 60 + k) - 0.5) * 0.04];
                let _ = host.add_particle(&ParticleOptions::simple(*key), p, v);
            }
        }
    }
}

/// How far along the line to the anchor the label sits, and its size (blocks per font pixel). The text should look
/// as big as a name tag World distance ÷ Size away (spec 07 "Size").
#[cfg(any())]
fn placement_name_tags(dist: f64, cfg: &Cfg) -> (f64, f64) {
    // Name tags can't be scaled on this SDK (sunrise#6143): bring the label nearer instead.
    (dist.min((SCENE_DISTANCE / cfg.text_size).clamp(1.5, 12.0)), PX)
}

fn placement(dist: f64, cfg: &Cfg) -> (f64, f64) {
    // Scaled labels can sit at the anchor (up to 16 blocks) and still read at the chosen size.
    let keep = dist.min(16.0);
    (keep, PX * keep / (SCENE_DISTANCE / cfg.text_size).max(0.5))
}

fn tag_options(see_through: bool, alpha: u8, _px: f64) -> NameTagOptions {
    let o = NameTagOptions::new(see_through, false, 0xFF).with_faded_alpha(alpha).with_exact_light();
    let o = o.with_scale(_px as f32);
    o
}

/// One Scene row with `WorldDrawContext::text` (sunrise#6173, behind `--cfg sunnylyrics_posed_text` until the pinned
/// SDK has it): upright, facing the camera's yaw, `px` blocks per font pixel. The first `show` letters are drawn from
/// the row's left edge; a soft glow sits behind, then the text with a dark outline, full bright.
#[allow(clippy::too_many_arguments)]
fn posed_row(d: &mut dyn WorldDrawContext, at: [f64; 3], right: [f64; 3], back: [f64; 3], px: f64, row: &str, show: usize, colour: u32, a: f32, glow_level: u32) {
    use crate::sunrise::WorldTextOptions;
    let s = px as f32;
    // Columns: text x → camera right, text y (down) → world down, text z → toward the camera.
    // That is a name tag's basis without the pitch, so the front (+z) always faces the camera: `right` comes from the
    // live camera yaw every frame, so the back-face culling in #6347 never hides a row. Errors (`NonFinite` for an
    // overflowing pose) only skip the row.
    if smooth_row(at, right, back, px, row, show, colour, a, glow_level) {
        return;
    }
    let (rx, rz) = (right[0] as f32, right[2] as f32);
    let (bx, bz) = (rz * -1.0, rx);
    let pose = [rx * s, 0.0, bx * s, 0.0, 0.0, -s, 0.0, 0.0, rz * s, 0.0, bz * s, 0.0];
    // What to draw, laid out once per row and reveal step (the 0.1 ms frame budget): see `row_pieces`.
    let laid = row_pieces(&*d, row, show);
    let (full, pieces, whole) = (laid.0, laid.1.as_slice(), &laid.2);
    let argb = |rgb: u32, alpha: f32| ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (rgb & 0xFF_FFFF);
    let left = -full / 2.0;
    let (spread, glow_a) = match glow_level {
        0 => (0.0, 0.0),
        1 => (0.6, 0.28),
        _ => (1.2, 0.42),
    };
    // Each copy is drawn from a retained mesh made at full alpha and faded by the draw (`meshes`), so the row is laid
    // out once per reveal step, not every frame; the old per-frame call stays as the fallback.
    // `kind`: 0..=2 the glow copies, 3 the see-through copy, 4 + i the sharp pieces. The key strings are made once per
    // (row, colour, glow, reveal step), not each frame.
    let key = |kind: &str, i: usize| {
        let code = match kind {
            "g" => i,
            "s" => 3,
            _ => 4 + i,
        } as u32;
        super::hud::memo_str(row, colour, (show as u32) << 16 | (glow_level as u32) << 12 | code, || format!("w{kind}{i}|{colour:x}|{glow_level}|{show}|{row}"))
    };
    let draw = |d: &mut dyn WorldDrawContext, key: std::sync::Arc<str>, origin: [f64; 3], text: &Text, full: WorldTextOptions, fade: f32| {
        if let Some(mesh) = super::meshes::get(&key, || text.clone(), || full) {
            if !crate::logic::perf::visible(argb(0xFF_FFFF, fade)) {
                return;
            }
            crate::perf_calls(1);
            if d.draw_text_mesh(mesh, origin, pose, argb(0xFF_FFFF, fade)).is_ok() {
                return;
            }
            super::meshes::forget(&key);
        }
        let mut o = full;
        o.color = argb(o.color, (o.color >> 24) as f32 / 255.0 * fade);
        if let Some(c) = o.outline {
            o.outline = Some(argb(c, (c >> 24) as f32 / 255.0 * fade));
        }
        let _ = d.text(origin, pose, text, o);
    };
    if glow_a > 0.0 {
        // One soft copy behind (no outline: that is nine quads a glyph), standing in for the four offset copies it once
        // took (the 0.1 ms frame budget); Strong adds a second, wider pair of copies.
        let glow = argb(style::lighten(colour, 0.35), glow_a);
        let behind = [at[0] + back[0] * 3.0, at[1] + back[1] * 3.0, at[2] + back[2] * 3.0];
        let o = WorldTextOptions::default().with_glowing().with_color(glow).with_at([left + whole.1 + spread, spread]);
        draw(d, key("g", 0), behind, &whole.0, o, a);
        crate::perf_count(1);
        if spread > 1.0 {
            for (i, off) in [[-spread, -spread], [-spread, spread]].into_iter().enumerate() {
                let o = WorldTextOptions::default().with_glowing().with_color(glow).with_at([left + whole.1 + off[0], off[1]]);
                draw(d, key("g", i + 1), behind, &whole.0, o, a);
            }
            crate::perf_count(2);
        }
    }
    // A faint copy that shows through blocks (as vanilla name tags have), so grass or a hill in front doesn't hide a
    // row (2026-11-28 sharp-text test). The glow and this copy are soft, so they take the row as one string (the game's
    // own layout); only the sharp text below uses the mod's glyph layout.
    let ghost = WorldTextOptions::default().with_see_through().with_color(argb(colour, 0.3)).with_at([left + whole.1, 0.0]);
    draw(d, key("s", 0), at, &whole.0, ghost, a);
    crate::perf_count(1 + pieces.len() as u64);
    for (i, (text, px)) in pieces.iter().enumerate() {
        let o = WorldTextOptions::default()
            .with_glowing()
            .with_color(argb(colour, 1.0))
            .with_outline(argb(style::darken(colour, 0.18), 0.85))
            .with_at([left + px, 0.0]);
        draw(d, key("m", i), at, text, o, a);
    }
}

/// `posed_row` in the mod's smooth text (`sdf`), when the row's glyphs are made: the same glow, see-through copy and
/// ringed letters, smooth at any distance. False: the caller draws it the game's way.
#[allow(clippy::too_many_arguments)]
fn smooth_row(at: [f64; 3], right: [f64; 3], back: [f64; 3], px: f64, row: &str, show: usize, colour: u32, a: f32, glow_level: u32) -> bool {
    if !super::sdf::ready(row) {
        return false;
    }
    let (shown, left) = smooth_text(row, show);
    let shown = &*shown;
    let argb = |rgb: u32, alpha: f32| ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (rgb & 0xFF_FFFF);
    let place = |origin: [f64; 3], through: bool, ring: bool| super::sdf::Place {
        origin,
        right: [right[0] * px, right[1] * px, right[2] * px],
        down: [0.0, -px, 0.0],
        through,
        ring,
    };
    let (spread, glow_a) = match glow_level {
        0 => (0.0, 0.0),
        1 => (0.6, 0.28),
        _ => (1.2, 0.42),
    };
    if glow_a > 0.0 {
        let glow = argb(style::lighten(colour, 0.35), glow_a * a);
        let behind = [at[0] + back[0] * 3.0, at[1] + back[1] * 3.0, at[2] + back[2] * 3.0];
        let offs: &[[f32; 2]] = if spread > 1.0 { &[[1.2, 1.2], [-1.2, -1.2], [-1.2, 1.2]] } else { &[[0.6, 0.6]] };
        for off in offs {
            let o = [behind[0] + right[0] * px * off[0] as f64, behind[1] - px * off[1] as f64, behind[2] + right[2] * px * off[0] as f64];
            super::sdf::text(&place(o, false, false), left, shown, glow, None);
        }
    }
    // The faint copy through blocks, then the ringed letters.
    super::sdf::text(&place(at, true, false), left, shown, argb(colour, 0.3 * a), None);
    super::sdf::text(&place(at, false, true), left, shown, argb(colour, a), None);
    crate::perf_count(1);
    true
}

/// A row's width, its pieces (the sharp text) and the revealed part as one string with its x (the soft copies).
type Pieces = (f32, Vec<(Text, f32)>, (Text, f32));
static PIECES: crate::logic::arabic::Memo<(String, usize), Pieces> = crate::logic::arabic::Memo::new(256);

/// A row's width and its pieces to draw, each with its x offset from the row's left edge, for the first `show` chars.
/// Reveals whole letter clusters only (a Thai or Hindi mark never shows without its letter). Rows the mod lays out
/// (Arabic script, Indic, Thai: `logic::arabic::laid_out`) show the glyphs reached so far in place, so an Arabic row
/// grows from the right. Others are one piece, the revealed prefix, at the left edge (the right one for other
/// right-to-left text). Memoized per row and reveal step.
fn row_pieces(d: &dyn WorldDrawContext, row: &str, show: usize) -> std::sync::Arc<Pieces> {
    // The last few asked for, found without building a key string.
    thread_local! {
        static LOCAL: std::cell::RefCell<Vec<(String, usize, std::sync::Arc<Pieces>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    if let Some(p) = LOCAL.with(|l| l.borrow().iter().find(|e| e.1 == show && e.0 == row).map(|e| e.2.clone())) {
        return p;
    }
    let p = row_pieces_memo(d, row, show);
    LOCAL.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() >= 24 {
            l.remove(0);
        }
        l.push((row.to_string(), show, p.clone()));
    });
    p
}

fn smooth_text(row: &str, show: usize) -> (std::sync::Arc<str>, f32) {
    // (row, show) -> the revealed text and the left edge, kept while the line reveals; looked up again every so often
    // (the smooth font's widths may change as its glyphs are made).
    thread_local! {
        static SMOOTH: std::cell::RefCell<Vec<(String, usize, u64, std::sync::Arc<str>, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let f = super::meshes::frame_now();
    if let Some(e) = SMOOTH.with(|l| l.borrow().iter().find(|e| e.1 == show && e.0 == row && f.wrapping_sub(e.2) < 256).map(|e| (e.3.clone(), e.4))) {
        return e;
    }
    let sh = style::clusters(row).iter().map(|c| c.1).find(|&e| e >= show).unwrap_or(show);
    let shown: String = row.chars().take(sh).collect();
    let full = super::sdf::width(row);
    let left = -full / 2.0 + if style::rtl(row) { full - super::sdf::width(&shown) } else { 0.0 };
    let shown: std::sync::Arc<str> = shown.into();
    SMOOTH.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|e| !(e.1 == show && e.0 == row));
        if l.len() >= 24 {
            l.remove(0);
        }
        l.push((row.to_string(), show, f, shown.clone(), left));
    });
    (shown, left)
}

fn row_pieces_memo(d: &dyn WorldDrawContext, row: &str, show: usize) -> std::sync::Arc<Pieces> {
    PIECES.get(&(row.to_string(), show), || {
        let show = style::clusters(row).iter().map(|c| c.1).find(|&e| e >= show).unwrap_or(show);
        let measure = |s: &str| d.text_width(&Text::literal(s.to_string()));
        // The revealed part as one string, at the left edge (the right one for right-to-left text) of a row `full` wide.
        let whole = |full: f32| {
            let text = Text::literal(row.chars().take(show).collect::<String>());
            let left = if crate::logic::style::rtl(row) { full - d.text_width(&text) } else { 0.0 };
            (text, left)
        };
        let in_font = |k: String| {
            let mut st = crate::sunrise::TextStyle::default();
            st.font = Some(crate::logic::arabic::KERN_FONT.to_string());
            Text::literal(k).with_style(st)
        };
        // Arabic in one of the mod's fonts: one string the game shapes, drawn by the font's Arabic fallback.
        if super::font::styled() && crate::logic::arabic::applies(row) {
            let full = d.text_width(&super::font::text(row));
            let t = super::font::text(&row.chars().take(show).collect::<String>());
            let left = full - d.text_width(&t);
            return (full, vec![(t.clone(), left)], (t, left));
        }
        // Arabic-script rows: one string the game shapes, its joins closed by the font's pull marks.
        if let Some(k) = crate::logic::arabic::kerned_logical(row, show) {
            let full = crate::logic::arabic::laid_out(row, usize::MAX, measure).map_or_else(|| measure(row), |l| l.0);
            let t = in_font(k);
            let left = if crate::logic::style::rtl(row) { full - d.text_width(&t) } else { 0.0 };
            // The soft copies use the same string, so they sit exactly under the sharp text.
            return (full, vec![(t.clone(), left)], (t, left));
        }
        if let Some((width, pieces)) = crate::logic::arabic::laid_out(row, show, measure) {
            // Thai and Indic rows: one kerned string in the mod's font, not one draw per letter and mark.
            if let Some(k) = crate::logic::arabic::kerned(&pieces, measure) {
                let t = in_font(k);
                return (width, vec![(t.clone(), 0.0)], (t, 0.0));
            }
            (width, pieces.into_iter().map(|(s, x)| (Text::literal(s), x)).collect(), whole(width))
        } else {
            let full = measure(row);
            let w = whole(full);
            (full, vec![w.clone()], w)
        }
    })
}

/// The anchor point for a new line and the entity it sits on, if any (spec 07 "Anchor").
fn pick_anchor(host: &dyn ClientHost, eye: [f64; 3], yaw: f32, pitch: f32, last: Option<EntityRef>, seed: u64, height: f64) -> ([f64; 3], Option<EntityRef>) {
    let fwd = forward(yaw, pitch);
    let me = host.local_player().map(|p| p.entity());
    let mut best: Option<(f64, [f64; 3], EntityRef)> = None;
    if let Some(level) = host.level(host.dimension()) {
        let r = 20.0;
        let _ = level.visit_entities_in(host, [eye[0] - r, eye[1] - r, eye[2] - r], [eye[0] + r, eye[1] + r, eye[2] + r], &mut |e| {
            if Some(e) == me {
                return ControlFlow::Continue(());
            }
            let Some([lo, hi]) = e.bounding_box(host) else { return ControlFlow::Continue(()) };
            let top = [(lo[0] + hi[0]) / 2.0, hi[1] + 0.7, (lo[2] + hi[2]) / 2.0];
            let d = sub(top, eye);
            let dist = len(d);
            if !(5.0..=20.0).contains(&dist) {
                return ControlFlow::Continue(());
            }
            let cos = (d[0] * fwd[0] + d[1] * fwd[1] + d[2] * fwd[2]) / dist;
            if cos < 32f64.to_radians().cos() || !in_view(d, yaw, pitch) {
                return ControlFlow::Continue(());
            }
            let mut score = (dist - 10.0).abs() / 10.0 + (1.0 - cos) * 8.0;
            if Some(e) == last {
                score += 5.0;
            }
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, top, e));
            }
            ControlFlow::Continue(())
        });
    }
    if let Some((_, top, e)) = best {
        return (top, Some(e));
    }
    // Ahead where you look, turned by up to ±18° and raised 2..10° (plus the Height setting), always inside the view
    // (2026-11-27: lines spawned just above the screen when looking down).
    let turn = (rnd(seed, 7) - 0.5) * 36.0;
    let lift = 2.0 + rnd(seed, 8) * 8.0 + (height * 6.0).clamp(-10.0, 10.0);
    let dir = forward(yaw + turn as f32, (pitch - lift as f32).clamp(-80.0, 80.0));
    ([eye[0] + dir[0] * 10.0, eye[1] + dir[1] * 10.0, eye[2] + dir[2] * 10.0], None)
}

/// Whether direction `d` from the eye is well inside the view: within 26° sideways and 16° up or down of where the
/// camera looks (a 70° field of view on a wide screen, with room for two rows of text).
fn in_view(d: [f64; 3], yaw: f32, pitch: f32) -> bool {
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let d_yaw = (-d[0]).atan2(d[2]).to_degrees() as f32;
    let d_pitch = (-d[1]).atan2(flat).to_degrees() as f32;
    let dy = ((d_yaw - yaw + 540.0).rem_euclid(360.0)) - 180.0;
    dy.abs() <= 26.0 && (d_pitch - pitch).abs() <= 16.0
}

/// World draw: note the camera, notice new lines, draw every label with its shadow and glow.
// The name-tag fallback after the posed path is unreachable once posed text is on (kept for older bases).
#[allow(unreachable_code)]
pub fn draw(view: &WorldRenderView<'_>, d: &mut dyn WorldDrawContext, cfg: &Cfg, snap: &Snap, visible: bool) {
    let glow_level = cfg.glow;
    let mut s = scene();
    let now = crate::platform::frame_ms();
    let dt = if s.last_frame == 0 { 0.0 } else { (now - s.last_frame).clamp(0, 250) as f32 };
    s.last_frame = now;
    let eye = view.camera_entity_eye.unwrap_or(view.camera.position);
    s.camera = Some((eye, view.camera.yaw, view.camera.pitch));
    if s.epoch != snap.epoch {
        s.epoch = snap.epoch;
        s.labels.clear();
        s.index = None;
        s.pending = None;
    }
    let Status::Ready(track) = &snap.status else {
        s.labels.clear();
        return;
    };
    let idx = track.line_at(snap.lyric_time);
    if idx != s.index {
        s.index = idx;
        for l in &mut s.labels {
            l.fading.get_or_insert(0.0);
        }
        s.pending = idx.filter(|&i| !track.lines[i].text.is_empty()).map(|i| {
            let line = &track.lines[i];
            let next = track.lines.get(i + 1).map_or(line.time_ms + 6000, |n| n.time_ms);
            (i, style::wrap_chars(&line.text, ROW_CHARS, 3), line.time_ms, next - line.time_ms)
        });
    }
    let playing = snap.playing;
    for l in &mut s.labels {
        if playing {
            l.shown += dt;
            if let Some(f) = &mut l.fading {
                *f += dt;
            }
        }
    }
    s.labels.retain(|l| l.fading.is_none_or(|f| f < FADE_OUT_MS));
    if !visible {
        return;
    }
    let yaw_r = (view.camera.yaw as f64).to_radians();
    let right = [-yaw_r.cos(), 0.0, -yaw_r.sin()];
    // Follow me (2026-11-27: it did nothing in Scene): the current line stays ahead of you, easing after the view.
    let follow_at = if cfg.follow {
        let target = view.camera.yaw;
        let y = match s.follow_yaw {
            // Eased by time, not by frame, so it keeps up at any frame rate (2026-12-05: it fell behind in fast flight).
            Some(y) => y + (((target - y + 540.0).rem_euclid(360.0)) - 180.0) * super::world::ease_k(dt, super::world::FOLLOW_TAU_MS),
            None => target,
        };
        s.follow_yaw = Some(y);
        let (keep, _) = placement(SCENE_DISTANCE.max(2.0), cfg);
        let dir = forward(y, (view.camera.pitch * 0.5).clamp(-30.0, 30.0));
        Some([eye[0] + dir[0] * keep, eye[1] + dir[1] * keep + SCENE_HEIGHT, eye[2] + dir[2] * keep])
    } else {
        s.follow_yaw = None;
        None
    };
    for l in &s.labels {
        let l_at = match follow_at {
            Some(p) if l.fading.is_none() => p,
            _ => l.at,
        };
        let fade_in = (l.shown / FADE_IN_MS).clamp(0.0, 1.0);
        let fade_out = l.fading.map_or(1.0, |f| 1.0 - (f / FADE_OUT_MS).clamp(0.0, 1.0));
        let a = fade_in * fade_out;
        if a <= 0.1 {
            continue;
        }
        let rise = RISE * (1.0 - crate::logic::ease_out(fade_in) as f64);
        // Letters revealed so far (all of them once the line has moved on).
        let letters: usize = l.rows.iter().map(|r| r.chars().count()).sum();
        let revealed = if l.fading.is_some() {
            letters
        } else {
            let t = (snap.word_time - l.line_start_ms) as f32;
            ((t / style::reveal_ms(letters, l.line_ms)).clamp(0.0, 1.0) * letters as f32).ceil() as usize
        };
        let n = l.rows.len();
        let mut left = revealed;
        for (r, row) in l.rows.iter().enumerate() {
            let count = row.chars().count();
            let show = left.min(count);
            left -= show;
            if show == 0 {
                continue;
            }
            let y = l_at[1] - rise + (n - 1 - r) as f64 * ROW_GAP * l.px / PX;
            // Posed world text (sunrise#6173): one scaled, outlined draw per row, left edge kept while it grows.
            {
                posed_row(d, [l_at[0], y, l_at[2]], right, l.back, l.px, row, show, l.colour, a, glow_level);
                continue;
            }
            // Keep the row's left edge while it grows (needs the font widths).
            let (text, shift) = match super::hud::known_widths(row) {
                Some(w) => {
                    let full: f32 = w.iter().sum();
                    let part: f32 = w[..show].iter().sum();
                    (row.chars().take(show).collect::<String>(), ((part - full) / 2.0) as f64 * l.px)
                }
                None if show < count => continue,
                None => (row.clone(), 0.0),
            };
            let base = [l_at[0] + right[0] * shift, y, l_at[2] + right[2] * shift];
            let px = l.px;
            let tag = |d: &mut dyn WorldDrawContext, off: [f64; 2], back: f64, rgb: u32, alpha: f32, crisp: bool| {
                let at = [
                    base[0] + right[0] * off[0] + l.back[0] * back,
                    base[1] + off[1] + l.back[1] * back,
                    base[2] + right[2] * off[0] + l.back[2] * back,
                ];
                // Crisp: the opaque copy in the world pass (the faded through-wall copy at the lowest visible alpha),
                // so shader blur and bloom of translucent passes don't soften it (spec 07 "Sharpness").
                let alpha = if crisp { 26 } else { (alpha * 255.0).clamp(26.0, 255.0) as u8 };
                let _ = d.name_tag(at, &styled(&text, rgb), tag_options(crisp, alpha, px));
            };
            // A drop shadow one font pixel down-right, then the text, crisp once it's in. Name tags can't be scaled or
            // outlined yet, so the glow and the half-pixel outline copies are gone: stacked, they looked blurry and
            // pixelated (2026-11-27). The posed path above (sunrise#6347) draws a real outline and glow.
            let dark = style::darken(l.colour, 0.18);
            if glow_level > 0 {
                tag(d, [px, -px], 2.0, dark, 0.85 * a, false);
            }
            tag(d, [0.0, 0.0], 0.0, l.colour, a, a >= 0.99);
        }
    }
}
