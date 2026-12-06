//! Smooth world lyrics (2026-12-06, the user: "not a single pixelation, even close"). The game draws font glyphs from
//! bitmaps sampled texel by texel, so a line bigger on screen than its glyph bitmap shows steps however sharp the
//! copy. Here the mod draws the world lyrics itself in its own fonts (the same TTF chains as `assets/sunnylyrics/font`,
//! built in by `sdf_fonts`): each glyph becomes a signed distance field (how far each texel is from the outline), and
//! a shader of the mod's (`shaders/core/sdf_text.fsh`) cuts the edge from it at any size, smooth from far away to
//! nose-close, with the dark ring drawn the same way.
//!
//! Glyph fields are made on a worker thread and packed into one dynamic texture (`ATLAS` square), uploaded on the
//! client tick. A row whose glyphs are not all made yet is drawn the old way (the game's text) for those frames. The
//! whole song's characters are asked for when its lyrics load, so that is rare.

use super::sdf_fonts::{CHAINS, FILES};
use crate::sunrise::*;
use ab_glyph::{Font, FontRef, PxScale};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};

/// The atlas side in texels.
const ATLAS: u32 = 2048;
/// Atlas texels per font pixel.
const R: f32 = 6.0;
/// Texels of distance kept either side of the outline (one font pixel).
const SPREAD: f32 = 6.0;
/// The outline is rasterised this many times finer than the field, for the distance transform.
const FINE: usize = 4;
/// The solid block (fully inside) at the atlas origin, for backdrops.
const SOLID: u32 = 8;
const TEX: &str = "sunnylyrics:sdf_atlas";

fn tex_id() -> Option<Identifier> {
    Identifier::parse_namespaced(TEX)
}

/// One TTF of a chain: its em in font pixels and the provider's shift (font pixels, y down).
struct Face {
    font: FontRef<'static>,
    size: f32,
    shift: (f32, f32),
    skip: HashSet<char>,
}

impl Face {
    fn has(&self, c: char) -> bool {
        !self.skip.contains(&c) && self.font.glyph_id(c).0 != 0
    }

    fn advance(&self, c: char) -> f32 {
        let units = self.font.units_per_em().unwrap_or(1000.0);
        self.font.h_advance_unscaled(self.font.glyph_id(c)) * self.size / units
    }
}

fn file(name: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// Each font's chain of faces (`font::FONTS` order), parsed once.
fn chains() -> &'static Vec<Vec<Face>> {
    static C: OnceLock<Vec<Vec<Face>>> = OnceLock::new();
    C.get_or_init(|| {
        CHAINS
            .iter()
            .map(|json| {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
                let Some(ps) = v["providers"].as_array() else { return Vec::new() };
                ps.iter()
                    .filter(|p| p["type"] == "ttf")
                    .filter_map(|p| {
                        let name = p["file"].as_str()?.split(':').nth(1)?;
                        let font = FontRef::try_from_slice(file(name)?).ok()?;
                        let size = p["size"].as_f64().unwrap_or(11.0) as f32;
                        let s = p["shift"].as_array();
                        let at = |i: usize| s.and_then(|s| s.get(i)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let skip = match &p["skip"] {
                            serde_json::Value::String(s) => s.chars().collect(),
                            serde_json::Value::Array(a) => a.iter().filter_map(|s| s.as_str()).flat_map(str::chars).collect(),
                            _ => HashSet::new(),
                        };
                        Some(Face { font, size, shift: (at(0), at(1)), skip })
                    })
                    .collect()
            })
            .collect()
    })
}

/// The face of font `f` that draws `c`, if any.
fn face(f: usize, c: char) -> Option<(usize, &'static Face)> {
    chains().get(f)?.iter().enumerate().find(|(_, x)| x.has(c))
}

/// Whether the smooth text is on: a font of the mod's chosen (the game's own font is drawn by the game).
/// `State::created`, readable without the lock (`active` runs many times a frame).
static CREATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn active() -> bool {
    let (f, _) = super::font::now();
    f != 0 && CREATED.load(std::sync::atomic::Ordering::Relaxed) && chains().get(f).is_some_and(|c| !c.is_empty())
}

/// A character's advance in font pixels in the current font (bold adds a pixel, as the game's bold).
pub fn advance(c: char) -> f32 {
    let (f, bold) = super::font::now();
    let b = if bold { 1.0 } else { 0.0 };
    match face(f, c) {
        Some((_, x)) => x.advance(c) + b,
        // Not in any face: drawn by the game (the row falls back), measured as the game's 6.
        None => 6.0 + b,
    }
}

/// A text's width in font pixels in the current font, as drawn here (Arabic-script rows shaped).
pub fn width(text: &str) -> f32 {
    glyph_run(text).iter().map(|g| if g.mark { 0.0 } else { advance(g.c) }).sum()
}

/// A drawn glyph: the character (a presentation form for Arabic) and whether it is a mark over the one before.
struct Run {
    c: char,
    mark: bool,
}

/// The glyphs a row draws, left to right: Arabic-script rows in their joined forms and visual order.
fn glyph_run(text: &str) -> Vec<Run> {
    if crate::logic::arabic::applies(text) {
        let mut out = Vec::new();
        for g in crate::logic::arabic::layout(text) {
            out.extend(g.text.chars().map(|c| Run { c, mark: false }));
            out.extend(g.marks.chars().map(|c| Run { c, mark: true }));
        }
        return out;
    }
    text.chars().map(|c| Run { c, mark: false }).collect()
}

/// A made glyph: its quad in font pixels from the pen (x right, y down from the baseline) and its atlas rectangle.
#[derive(Clone, Copy)]
struct Made {
    quad: [f32; 4],
    uv: [f32; 4],
}

#[derive(Clone, Copy)]
enum Slot {
    Asked,
    Blank,
    Ready(Made),
}

/// A field from the worker: font, generation, char, and the field (None: nothing to draw, a space).
struct Field {
    font: usize,
    generation: u64,
    c: char,
    field: Option<(u32, u32, Vec<u8>, [f32; 2])>,
}

struct State {
    font: usize,
    generation: u64,
    slots: HashMap<char, Slot>,
    /// Shelf packing: the cursor and the current shelf's height.
    x: u32,
    y: u32,
    shelf: u32,
    created: bool,
    jobs: Option<Sender<(usize, u64, char)>>,
    done: Option<Receiver<Field>>,
    /// Characters asked for while the atlas was full (made after the reset).
    again: Vec<char>,
}

static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(|| {
    Mutex::new(State {
    font: usize::MAX,
    generation: 0,
    slots: HashMap::new(),
    x: SOLID,
    y: 0,
    shelf: SOLID,
    created: false,
    jobs: None,
        done: None,
        again: Vec::new(),
    })
});

fn worker() -> (Sender<(usize, u64, char)>, Receiver<Field>) {
    let (jobs, rx) = channel::<(usize, u64, char)>();
    let (tx, done) = channel::<Field>();
    let _ = std::thread::Builder::new().name("sunnylyrics-sdf".into()).spawn(move || {
        while let Ok((font, generation, c)) = rx.recv() {
            let field = face(font, c).and_then(|(_, x)| make_field(x, c));
            if tx.send(Field { font, generation, c, field }).is_err() {
                break;
            }
        }
    });
    (jobs, done)
}

/// Ask for every character of `text` (made in the background; a new font starts afresh).
pub fn want(text: &str) {
    let (f, _) = super::font::now();
    if f == 0 {
        return;
    }
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.font != f {
        s.font = f;
        s.generation += 1;
        s.slots.clear();
        s.again.clear();
        (s.x, s.y, s.shelf) = (SOLID, 0, SOLID);
    }
    if s.jobs.is_none() {
        let (j, d) = worker();
        s.jobs = Some(j);
        s.done = Some(d);
    }
    let generation = s.generation;
    for r in glyph_run(text) {
        if r.c.is_whitespace() || s.slots.contains_key(&r.c) {
            continue;
        }
        s.slots.insert(r.c, Slot::Asked);
        if let Some(j) = &s.jobs {
            let _ = j.send((f, generation, r.c));
        }
    }
}

/// Client tick: make the atlas, and pack and upload the fields made since.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(id) = tex_id() else { return };
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.created {
        let mut rgba = vec![0u8; (ATLAS * ATLAS * 4) as usize];
        for y in 0..SOLID {
            for x in 0..SOLID {
                let i = ((y * ATLAS + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255; 4]);
            }
        }
        let r = match host.create_dynamic_texture(&id, ATLAS, ATLAS, 1, &rgba) {
            Err(DynamicTextureError::NameTaken) => host.update_dynamic_texture(&id, ATLAS, ATLAS, &rgba),
            r => r,
        };
        if r.is_err() {
            return;
        }
        s.created = true;
        CREATED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let Some(done) = s.done.take() else { return };
    let mut budget = 64;
    while budget > 0 {
        let Ok(f) = done.try_recv() else { break };
        budget -= 1;
        if f.generation != s.generation || f.font != s.font {
            continue;
        }
        let Some((w, h, field, at)) = f.field else {
            s.slots.insert(f.c, Slot::Blank);
            continue;
        };
        // Shelf packing, two texels apart; a full atlas starts again (what is on screen is asked for again).
        if s.x + w + 2 > ATLAS {
            s.y += s.shelf + 2;
            (s.x, s.shelf) = (0, 0);
        }
        if s.y + h + 2 > ATLAS {
            s.generation += 1;
            s.slots.clear();
            (s.x, s.y, s.shelf) = (SOLID, 0, SOLID);
            s.again.push(f.c);
            continue;
        }
        let (cx, cy) = (s.x, s.y);
        s.x += w + 2;
        s.shelf = s.shelf.max(h);
        // The field with a clear texel all round: the gaps may still hold an older font's glyphs (a font change
        // packs from the start again), which the linear filter at a quad's edge would show as a faint line.
        let (bw, bh) = (w + 2, h + 2);
        let mut rgba = vec![0u8; (bw * bh * 4) as usize];
        for j in 0..h {
            for i in 0..w {
                let k = (((j + 1) * bw + i + 1) * 4) as usize;
                rgba[k..k + 4].copy_from_slice(&[255, 255, 255, field[(j * w + i) as usize]]);
            }
        }
        if host.update_dynamic_texture_region(&id, 0, [cx, cy], [bw, bh], &rgba).is_err() {
            s.slots.remove(&f.c);
            continue;
        }
        let (x, y) = (cx + 1, cy + 1);
        let a = ATLAS as f32;
        let made = Made {
            quad: [at[0], at[1], at[0] + w as f32 / R, at[1] + h as f32 / R],
            uv: [x as f32 / a, y as f32 / a, (x + w) as f32 / a, (y + h) as f32 / a],
        };
        s.slots.insert(f.c, Slot::Ready(made));
    }
    s.done = Some(done);
    if !s.again.is_empty() {
        let again: String = std::mem::take(&mut s.again).into_iter().collect();
        drop(s);
        want(&again);
    }
}

/// Forget the atlas (a resource reload or a lost device makes it again).
pub fn forget() {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.created = false;
    CREATED.store(false, std::sync::atomic::Ordering::Relaxed);
    s.generation += 1;
    s.slots.clear();
    (s.x, s.y, s.shelf) = (SOLID, 0, SOLID);
    *PIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The signed distance field of `c` in `x`: its size, texels (0.5 the outline, 1 a font pixel inside, 0 one outside)
/// and its top left from the pen in font pixels (y down, the baseline at 0).
fn make_field(x: &Face, c: char) -> Option<(u32, u32, Vec<u8>, [f32; 2])> {
    let units = x.font.units_per_em().unwrap_or(1000.0);
    let fine = FINE as f32;
    let ppem = x.size * R * fine;
    let scale = PxScale::from(ppem * x.font.height_unscaled() / units);
    let g = x.font.glyph_id(c).with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
    let outline = x.font.outline_glyph(g)?;
    let b = outline.px_bounds();
    let pad = (SPREAD * fine) as usize + FINE;
    let (bw, bh) = (b.width().ceil() as usize, b.height().ceil() as usize);
    if bw == 0 || bh == 0 {
        return None;
    }
    let (lw, lh) = ((bw + 2 * pad).div_ceil(FINE), (bh + 2 * pad).div_ceil(FINE));
    let (fw, fh) = (lw * FINE, lh * FINE);
    let mut cover = vec![0f32; fw * fh];
    outline.draw(|px, py, v| {
        let (i, j) = (px as usize + pad, py as usize + pad);
        if i < fw && j < fh {
            cover[j * fw + i] = v;
        }
    });
    let inside: Vec<bool> = cover.iter().map(|&v| v >= 0.5).collect();
    let to_out = edt(&inside, fw, fh, true);
    let to_in = edt(&inside, fw, fh, false);
    let mut field = vec![0u8; lw * lh];
    for j in 0..lh {
        for i in 0..lw {
            // The fine texels' mean signed distance (inside positive), in field texels.
            let mut sum = 0.0;
            for dj in 0..FINE {
                for di in 0..FINE {
                    let k = (j * FINE + dj) * fw + i * FINE + di;
                    sum += if inside[k] { to_out[k].sqrt() - 0.5 } else { -(to_in[k].sqrt() - 0.5) };
                }
            }
            let d = sum / (fine * fine) / fine;
            field[j * lw + i] = ((0.5 + d / (2.0 * SPREAD)).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    let k = R * fine;
    let at = [(b.min.x - pad as f32) / k + x.shift.0, (b.min.y - pad as f32) / k + x.shift.1];
    Some((lw as u32, lh as u32, field, at))
}

/// Squared Euclidean distance (fine texels) from each texel to the nearest texel that is `!from_inside` — for inside
/// texels with `from_inside`, the distance to the outside, and the other way round (Felzenszwalb and Huttenlocher).
fn edt(inside: &[bool], w: usize, h: usize, from_inside: bool) -> Vec<f32> {
    const INF: f32 = 1e20;
    let mut d: Vec<f32> = inside.iter().map(|&v| if v == from_inside { INF } else { 0.0 }).collect();
    let n = w.max(h);
    let (mut f, mut out, mut v, mut z) = (vec![0f32; n], vec![0f32; n], vec![0usize; n], vec![0f32; n + 1]);
    for x in 0..w {
        for y in 0..h {
            f[y] = d[y * w + x];
        }
        edt_1d(&f[..h], &mut out[..h], &mut v, &mut z);
        for y in 0..h {
            d[y * w + x] = out[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&d[y * w..y * w + w]);
        edt_1d(&f[..w], &mut out[..w], &mut v, &mut z);
        d[y * w..y * w + w].copy_from_slice(&out[..w]);
    }
    d
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = v[k];
            s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break;
            }
        }
        if s <= z[k] {
            // k == 0 and the new parabola is lower everywhere.
            v[0] = q;
            z[0] = f32::NEG_INFINITY;
            z[1] = f32::INFINITY;
            continue;
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        *out = dq * dq + f[p];
    }
}

// ---- Drawing ----

/// The eight pipelines: through walls or not, the ring pass or the letters, bold or not.
const PIPE_IDS: [&str; 8] = [
    "sunnylyrics:sdf_text",
    "sunnylyrics:sdf_text_bold",
    "sunnylyrics:sdf_text_ring",
    "sunnylyrics:sdf_text_ring_bold",
    "sunnylyrics:sdf_text_x",
    "sunnylyrics:sdf_text_bold_x",
    "sunnylyrics:sdf_text_ring_x",
    "sunnylyrics:sdf_text_ring_bold_x",
];

fn pipe_index(through: bool, ring: bool, bold: bool) -> usize {
    usize::from(through) * 4 + usize::from(ring) * 2 + usize::from(bold)
}

/// `Hooks::register_render_pipelines`: the smooth text's pipelines (optional: a failed shader keeps the game's text).
pub fn register_pipelines(event: &mut RegisterRenderPipelinesEvent<'_>) {
    for (i, id) in PIPE_IDS.iter().enumerate() {
        let (Some(pid), Some(frag), Some(vert)) =
            (Identifier::parse_namespaced(id), Identifier::parse_namespaced("sunnylyrics:core/sdf_text"), Identifier::parse_namespaced("minecraft:core/position_tex_color"))
        else {
            continue;
        };
        let depth = if i >= 4 { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
        let mut p = RenderPipeline::new(pid, frag, PipelineBlend::Translucent, depth)
            .vertex_shader(vert)
            .cull(false)
            .sampler("SdfAtlas", Sampler::new(SamplerFilter::Linear, SamplerAddress::ClampToEdge))
            .optional();
        if i & 2 != 0 {
            p = p.define("RING");
        }
        if i & 1 != 0 {
            p = p.define("BOLD");
        }
        event.register(p);
    }
}

static PIPES: Mutex<Option<[Option<RenderPipelineRef>; 8]>> = Mutex::new(None);

fn pipes(host: &dyn ClientHost) -> [Option<RenderPipelineRef>; 8] {
    let mut p = PIPES.lock().unwrap_or_else(|e| e.into_inner());
    if p.is_none() {
        let assets = host.render_assets();
        *p = Some(PIPE_IDS.map(|id| Identifier::parse_namespaced(id).and_then(|id| assets.render_pipeline(&id).ok())));
    }
    p.unwrap_or([None; 8])
}

/// A quad waiting for this frame's flush: its corners (world), atlas rectangle, colour and pipeline.
struct Quad {
    corners: [[f64; 3]; 4],
    uv: [f32; 4],
    argb: u32,
    pipe: usize,
}

static QUEUE: Mutex<Vec<Quad>> = Mutex::new(Vec::new());
/// Whether this frame's pipelines resolved (set by `begin`).
static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The world draw starts: resolve the pipelines (a row draws smooth only when they and its glyphs are there).
pub fn begin(host: &dyn ClientHost) {
    let ok = active() && pipes(host).iter().all(Option::is_some);
    READY.store(ok, std::sync::atomic::Ordering::Relaxed);
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// A text placement: the text's top left, the right and down directions (blocks a font pixel) and the colour.
pub struct Place {
    pub origin: [f64; 3],
    pub right: [f64; 3],
    pub down: [f64; 3],
    pub through: bool,
    pub ring: bool,
}

impl Place {
    fn at(&self, x: f64, y: f64) -> [f64; 3] {
        let (o, r, d) = (self.origin, self.right, self.down);
        [o[0] + r[0] * x + d[0] * y, o[1] + r[1] * x + d[1] * y, o[2] + r[2] * x + d[2] * y]
    }
}

/// Whether every glyph of `text` is made (asking for the rest when not), so a caller can draw it smooth in parts.
pub fn ready(text: &str) -> bool {
    if !READY.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let all = {
        let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        glyph_run(text).iter().all(|r| r.c.is_whitespace() || matches!(s.slots.get(&r.c), Some(Slot::Ready(_) | Slot::Blank)))
    };
    if !all {
        want(text);
    }
    all
}

/// Queue `text` drawn smooth from `p` (its top left; `left` font pixels across first), or false (not ready: the
/// caller draws it the game's way). `backdrop`: the game's text background behind it.
pub fn text(p: &Place, left: f32, text: &str, argb: u32, backdrop: Option<u32>) -> bool {
    if !READY.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let (_, bold) = super::font::now();
    let run = glyph_run(text);
    let mut quads = Vec::with_capacity(run.len() + 1);
    {
        let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let mut pen = left;
        for r in &run {
            if r.c.is_whitespace() {
                pen += advance(r.c);
                continue;
            }
            let slot = s.slots.get(&r.c).copied();
            match slot {
                Some(Slot::Ready(m)) => {
                    let base = 7.0;
                    let (x0, y0, x1, y1) = (pen + m.quad[0], base + m.quad[1], pen + m.quad[2], base + m.quad[3]);
                    let corners = [p.at(x0 as f64, y0 as f64), p.at(x0 as f64, y1 as f64), p.at(x1 as f64, y1 as f64), p.at(x1 as f64, y0 as f64)];
                    if p.ring {
                        quads.push(Quad { corners, uv: m.uv, argb, pipe: pipe_index(p.through, true, bold) });
                    }
                    quads.push(Quad { corners, uv: m.uv, argb, pipe: pipe_index(p.through, false, bold) });
                }
                Some(Slot::Blank) => {}
                // Not made yet, or in no face of the font: the game draws this row.
                _ => {
                    drop(s);
                    want(text);
                    return false;
                }
            }
            if !r.mark {
                pen += advance(r.c);
            }
        }
        if let Some(bg) = backdrop {
            let (x0, x1) = (left - 1.0, pen + 1.0);
            let corners = [p.at(x0 as f64, -1.0), p.at(x0 as f64, 9.0), p.at(x1 as f64, 9.0), p.at(x1 as f64, -1.0)];
            let solid = 0.5 / ATLAS as f32;
            quads.insert(0, Quad { corners, uv: [solid, solid, solid * 2.0, solid * 2.0], argb: bg, pipe: pipe_index(p.through, false, false) });
        }
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).extend(quads);
    true
}

/// The world draw ends: everything queued this frame, one draw per pipeline.
pub fn flush(host: &dyn ClientHost, d: &mut dyn WorldDrawContext, camera: [f64; 3]) {
    let quads = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    if quads.is_empty() {
        return;
    }
    let Some(id) = tex_id() else { return };
    let pipes = pipes(host);
    // Every ring first, then every letter over them.
    for k in [2, 3, 6, 7, 0, 1, 4, 5] {
        let Some(pipe) = &pipes[k] else { continue };
        let mut bytes: Vec<u8> = Vec::new();
        let mut n = 0u32;
        for q in quads.iter().filter(|q| q.pipe == k) {
            let uvs = [[q.uv[0], q.uv[1]], [q.uv[0], q.uv[3]], [q.uv[2], q.uv[3]], [q.uv[2], q.uv[1]]];
            let [a, r, g, b] = q.argb.to_be_bytes();
            for (c, uv) in q.corners.iter().zip(uvs) {
                for v in [c[0] - camera[0], c[1] - camera[1], c[2] - camera[2]] {
                    bytes.extend_from_slice(&(v as f32).to_le_bytes());
                }
                bytes.extend_from_slice(&uv[0].to_le_bytes());
                bytes.extend_from_slice(&uv[1].to_le_bytes());
                bytes.extend_from_slice(&[r, g, b, a]);
            }
            n += 4;
        }
        if n == 0 {
            continue;
        }
        let bindings = DrawBindings::new().texture("SdfAtlas", TextureSource::DynamicTexture(&id));
        if d.draw_vertices(*pipe, &[&bytes], None, MeshDraw::vertices(0..n), &bindings).is_err() {
            super::meshes::DRAW_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chain_loads_and_draws_latin() {
        for f in 1..CHAINS.len() {
            let c = &chains()[f];
            assert!(!c.is_empty(), "font {f} has no faces");
            assert!(face(f, 'A').is_some(), "font {f} draws no A");
        }
    }

    #[test]
    fn a_field_is_inside_at_the_middle_and_outside_at_the_edge() {
        let (_, x) = face(10, 'O').expect("space draws O");
        let (w, h, field, _) = make_field(x, 'O').expect("O has an outline");
        assert!(w > 10 && h > 10);
        // The border texels are a font pixel out: fully outside.
        assert!(field[0] < 10 && field[(w * h - 1) as usize] < 10);
        // The O's stroke (about a font pixel wide) is inside along its middle: half a font pixel in.
        assert!(field.iter().any(|&v| v > 170));
    }

    #[test]
    fn the_distance_transform_is_exact_on_a_line() {
        let mut inside = vec![false; 9];
        inside[4] = true;
        let d = edt(&inside, 9, 1, false);
        assert_eq!(d, vec![16.0, 9.0, 4.0, 1.0, 0.0, 1.0, 4.0, 9.0, 16.0]);
    }

    #[test]
    fn cjk_and_arabic_have_faces() {
        assert!(face(10, '光').is_some());
        assert!(face(10, 'ب').is_some());
        assert!(face(10, 'Ж').is_some());
    }

    /// The game's TTF provider maps chars with `codepoint_ids`, which gives each glyph to one codepoint only: a
    /// codepoint sharing a glyph (Arabic isolated forms share the base letter's) would fall to another font, tiny.
    #[test]
    fn every_arabic_codepoint_has_its_own_glyph() {
        for (name, bytes) in FILES {
            let font = FontRef::try_from_slice(bytes).expect(name);
            let listed: HashSet<char> = font.codepoint_ids().map(|(_, c)| c).collect();
            for c in (0x0600..=0x06FF).chain(0xFE70..=0xFEFF).filter_map(char::from_u32) {
                if font.glyph_id(c).0 != 0 {
                    assert!(listed.contains(&c), "{name}: U+{:04X} shares a glyph", c as u32);
                }
            }
        }
    }
}
