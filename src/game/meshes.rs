//! Retained text (Sunrise's `prepare_text`, Dev 814d486): a lyric line, a card title or a Scene row is laid out once
//! into a mesh and drawn from it every frame, so a frame no longer re-shapes, re-orders and re-meshes every glyph
//! (the cost that kept the mod over the 0.1 ms frame budget, sunrise#7264). Meshes are made white and opaque; each draw
//! multiplies them by the colour and fade it wants, so one mesh serves a line through its fade in and out.
//!
//! Draw code runs without a host, so it asks with [`get`]: a miss queues the line, and the next render hook makes it
//! with [`prepare`] (outside any GUI drawing group, where `prepare_text` is allowed) and drops meshes unused for a few
//! seconds. A missing or stale mesh only means that one draw takes the old path.

use crate::sunrise::*;
use std::collections::HashMap;
use std::sync::Mutex;

struct Entry {
    mesh: TextMeshRef,
    used: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<String, Entry>,
    want: Vec<(String, Text, WorldTextOptions)>,
    /// Single glyphs by (glyph, kind): the animated styles draw every glyph on its own each frame, so these are found
    /// without building a key string (the 0.1 ms frame budget).
    glyphs: HashMap<(char, Glyph), Entry>,
    want_glyphs: Vec<(char, Glyph)>,
    frame: u64,
}

/// How a single-glyph mesh is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// HUD glyph, plain or with the text shadow.
    Gui,
    GuiShadow,
    /// World glyph (full bright, its left end at the origin), drawn behind blocks or through them.
    World,
    WorldSeeThrough,
}

impl Glyph {
    fn world(self) -> bool {
        matches!(self, Glyph::World | Glyph::WorldSeeThrough)
    }

    fn options(self) -> WorldTextOptions {
        let o = WorldTextOptions::default();
        match self {
            Glyph::Gui => o,
            Glyph::GuiShadow => o.with_shadow(),
            Glyph::World | Glyph::WorldSeeThrough => {
                let mut o = o.with_glowing().with_at([0.0, 0.0]);
                o.see_through = self == Glyph::WorldSeeThrough;
                o.background = 0;
                // A smooth font gets the mod's fine ring instead (`world::ring`): the engine's ring is whole font
                // pixels, a staircase round large smooth letters.
                o.outline = if super::font::styled() { None } else { Some(WORLD_OUTLINE) };
                o
            }
        }
    }
}

/// The fine ring round smooth-font world lyrics: offsets in font pixels (eight ways round) and each copy's colour.
pub const RING: [(f64, f64); 8] = {
    const D: f64 = 0.55 * std::f64::consts::FRAC_1_SQRT_2;
    [(0.55, 0.0), (-0.55, 0.0), (0.0, 0.55), (0.0, -0.55), (D, D), (D, -D), (-D, D), (-D, -D)]
};
pub const RING_ARGB: u32 = 0x4800_0000;

/// World lyrics carry a soft dark ring (the glowing-sign outline), so a bright sky, snow or sand never washes out
/// the light glyphs (PC shots 2026-12-05: yellow on a noon sky). Same mesh, no extra draw.
pub const WORLD_OUTLINE: u32 = 0x8C00_0000;

/// The meshes for `glyphs` (one lock for the lot); a missing one is queued and comes back `None`.
pub fn glyphs(keys: &[(char, Glyph)]) -> Vec<Option<TextMeshRef>> {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let c = g.get_or_insert_with(Cache::default);
    let frame = c.frame;
    let mut out = Vec::with_capacity(keys.len());
    for k in keys {
        match c.glyphs.get_mut(k) {
            Some(e) => {
                e.used = frame;
                out.push(Some(e.mesh));
            }
            None => {
                MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if c.want_glyphs.len() < 256 && !c.want_glyphs.contains(k) {
                    c.want_glyphs.push(*k);
                }
                out.push(None);
            }
        }
    }
    out
}

/// A glyph draw answered stale: make it again.
pub fn forget_glyph(k: (char, Glyph)) {
    bump();
    DRAW_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(c) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.glyphs.remove(&k);
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Bumped whenever a mesh a caller may hold a copy of can be gone: a stale draw (`forget*`), a new font, a sweep that
/// destroyed some. Callers that keep `TextMeshRef`s between frames (the HUD's row cache) drop them when it moves.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Hook calls so far (`prepare` runs once per hook call): callers that keep refs look the meshes up again now and then,
/// so the sweep sees them used.
static FRAME_NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn frame_now() -> u64 {
    FRAME_NOW.load(std::sync::atomic::Ordering::Relaxed)
}

fn bump() {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Hook calls a held mesh ref may go without a lookup (well under `KEEP_FRAMES`).
pub const REFRESH_FRAMES: u64 = 64;
/// Meshes to destroy on the next `prepare` (the lyric font changed).
static DROPPED: Mutex<Vec<TextMeshRef>> = Mutex::new(Vec::new());

/// The lyric font changed: every mesh is made again in the new font.
pub fn forget_all() {
    bump();
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = g.as_mut() {
        let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
        dropped.extend(c.map.drain().map(|(_, e)| e.mesh));
        dropped.extend(c.glyphs.drain().map(|(_, e)| e.mesh));
        c.want.clear();
        c.want_glyphs.clear();
    }
}

/// Drop the world meshes (lines and glyphs) so they are made again: the world font's resolution changed.
pub fn forget_world() {
    bump();
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = g.as_mut() {
        let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
        let lines: Vec<String> = c.map.keys().filter(|k| k.starts_with('n')).cloned().collect();
        for k in lines {
            if let Some(e) = c.map.remove(&k) {
                dropped.push(e.mesh);
            }
        }
        let glyphs: Vec<(char, Glyph)> = c.glyphs.keys().filter(|k| k.1.world()).copied().collect();
        for k in glyphs {
            if let Some(e) = c.glyphs.remove(&k) {
                dropped.push(e.mesh);
            }
        }
        c.want.retain(|w| !w.0.starts_with('n'));
        c.want_glyphs.retain(|k| !k.1.world());
    }
}

/// Hook calls (two a frame: the GUI and the world) a mesh may go unused before it is destroyed (about 4 s at 60 fps).
const KEEP_FRAMES: u64 = 480;
/// Most meshes made in one hook call, so a page of new lines doesn't hitch a frame.
const MAKE_PER_CALL: usize = 12;
/// Hook calls between looks for unused meshes.
const SWEEP_EVERY: u64 = 64;

/// The mesh for `key` if it's made; otherwise it is queued (`text` and `options` are only built then).
/// Under `SUNNYLYRICS_PERF`: misses, failed draws and failed `prepare_text` calls since the last follow probe line.
pub static MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static DRAW_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static PREP_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Under `SUNNYLYRICS_PERF`: meshes made, the slowest `prepare_text` and the slowest `prepare` call (ns), and meshes
/// destroyed, since the last perf line.
pub static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static MAKE_MAX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static PREPARE_MAX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static DESTROYED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn get(key: &str, text: impl FnOnce() -> Text, options: impl FnOnce() -> WorldTextOptions) -> Option<TextMeshRef> {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let c = g.get_or_insert_with(Cache::default);
    if let Some(e) = c.map.get_mut(key) {
        e.used = c.frame;
        return Some(e.mesh);
    }
    MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if c.want.len() < 64 && !c.want.iter().any(|w| w.0 == key) {
        c.want.push((key.to_string(), text(), options()));
    }
    None
}

/// A draw answered stale: forget the mesh, so it's made again.
pub fn forget(key: &str) {
    bump();
    DRAW_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(c) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.map.remove(key);
    }
}

/// The private key a queued glyph travels under through `prepare` (a NUL can't start a lyric key).
fn glyph_key(c: char, kind: Glyph) -> String {
    format!("\0{}{c}", kind as u8)
}

fn parse_glyph_key(k: &str) -> Option<(char, Glyph)> {
    let mut it = k.strip_prefix('\0')?.chars();
    let kind = match it.next()? {
        '0' => Glyph::Gui,
        '1' => Glyph::GuiShadow,
        '2' => Glyph::World,
        '3' => Glyph::WorldSeeThrough,
        _ => return None,
    };
    let c = it.next()?;
    it.next().is_none().then_some((c, kind))
}

/// Once per render hook, outside any GUI drawing group: make the queued meshes and destroy the ones not drawn lately.
pub fn prepare(host: &dyn ClientHost) {
    use std::sync::atomic::Ordering::Relaxed;
    let t0 = crate::perf_on().then(std::time::Instant::now);
    let (want, old) = {
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let c = g.get_or_insert_with(Cache::default);
        c.frame += 1;
        let frame = c.frame;
        FRAME_NOW.store(frame, Relaxed);
        let n = c.want.len().min(MAKE_PER_CALL);
        let mut want: Vec<_> = c.want.drain(..n).collect();
        // Glyphs are small: up to 4x as many a call.
        let m = c.want_glyphs.len().min(MAKE_PER_CALL * 4);
        want.extend(c.want_glyphs.drain(..m).map(|(ch, kind)| (glyph_key(ch, kind), if kind.world() { super::font::world_text(&ch.to_string()) } else { super::font::text(&ch.to_string()) }, kind.options())));
        // Unused meshes are looked for every SWEEP_EVERY calls, not every frame (the 0.1 ms frame budget: two full
        // map scans a frame); nothing is allocated when there is nothing to drop.
        let mut old: Vec<TextMeshRef> = Vec::new();
        if frame.is_multiple_of(SWEEP_EVERY) {
            c.map.retain(|_, e| {
                let keep = !crate::logic::perf::stale(frame, e.used, KEEP_FRAMES);
                if !keep {
                    old.push(e.mesh);
                }
                keep
            });
            c.glyphs.retain(|_, e| {
                let keep = !crate::logic::perf::stale(frame, e.used, KEEP_FRAMES);
                if !keep {
                    old.push(e.mesh);
                }
                keep
            });
        }
        {
            let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
            if !dropped.is_empty() {
                old.append(&mut dropped);
            }
        }
        (want, old)
    };
    if !old.is_empty() {
        bump();
    }
    if t0.is_some() {
        DESTROYED.fetch_add(old.len() as u64, Relaxed);
    }
    for mesh in old {
        let _ = mesh.destroy(host);
    }
    let made: Vec<(String, TextMeshRef)> = want.into_iter().filter_map(|(k, t, o)| match {
            let t1 = t0.map(|_| std::time::Instant::now());
            let r = host.prepare_text(&t, o);
            if let Some(t1) = t1 {
                MADE.fetch_add(1, Relaxed);
                MAKE_MAX.fetch_max(t1.elapsed().as_nanos() as u64, Relaxed);
            }
            r
        } {
            Ok(m) => Some((k, m)),
            Err(e) => {
                if PREP_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 5 && crate::perf_on() {
                    eprintln!("sunnylyrics mesh: prepare_text failed for {k:?}: {e:?}");
                }
                None
            }
        })
        .collect();
    if let Some(t0) = t0 {
        PREPARE_MAX.fetch_max(t0.elapsed().as_nanos() as u64, Relaxed);
    }
    if made.is_empty() {
        return;
    }
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let c = g.get_or_insert_with(Cache::default);
    let frame = c.frame;
    for (k, mesh) in made {
        let old = match parse_glyph_key(&k) {
            Some(g) => c.glyphs.insert(g, Entry { mesh, used: frame }),
            None => c.map.insert(k, Entry { mesh, used: frame }),
        };
        if let Some(e) = old {
            // Made twice (queued again before the first was stored): keep one.
            bump();
            let _ = e.mesh.destroy(host);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Queued glyphs come back to the glyph map under the same key, and lyric keys never look like one.
    #[test]
    fn glyph_keys_round_trip() {
        for kind in [Glyph::Gui, Glyph::GuiShadow, Glyph::World, Glyph::WorldSeeThrough] {
            for c in ['a', 'ก', '\u{093F}', '😀', '\0'] {
                assert_eq!(parse_glyph_key(&glyph_key(c, kind)), Some((c, kind)));
            }
        }
        assert_eq!(parse_glyph_key("n001|a"), None);
        assert_eq!(parse_glyph_key("\u{0}0ab"), None);
    }
}
