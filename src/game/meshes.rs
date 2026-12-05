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
    frame: u64,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Hook calls (two a frame: the GUI and the world) a mesh may go unused before it is destroyed (about 4 s at 60 fps).
const KEEP_FRAMES: u64 = 480;
/// Most meshes made in one hook call, so a page of new lines doesn't hitch a frame.
const MAKE_PER_CALL: usize = 12;

/// The mesh for `key` if it's made; otherwise it is queued (`text` and `options` are only built then).
/// Under `SUNNYLYRICS_PERF`: misses, failed draws and failed `prepare_text` calls since the last follow probe line.
pub static MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static DRAW_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static PREP_ERRORS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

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
    DRAW_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(c) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.map.remove(key);
    }
}

/// Once per render hook, outside any GUI drawing group: make the queued meshes and destroy the ones not drawn lately.
pub fn prepare(host: &dyn ClientHost) {
    let (want, old) = {
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let c = g.get_or_insert_with(Cache::default);
        c.frame += 1;
        let frame = c.frame;
        let n = c.want.len().min(MAKE_PER_CALL);
        let want: Vec<_> = c.want.drain(..n).collect();
        let stale: Vec<String> = c.map.iter().filter(|(_, e)| frame - e.used > KEEP_FRAMES).map(|(k, _)| k.clone()).collect();
        let old: Vec<TextMeshRef> = stale.iter().filter_map(|k| c.map.remove(k)).map(|e| e.mesh).collect();
        (want, old)
    };
    for mesh in old {
        let _ = mesh.destroy(host);
    }
    let made: Vec<(String, TextMeshRef)> = want.into_iter().filter_map(|(k, t, o)| match host.prepare_text(&t, o) {
            Ok(m) => Some((k, m)),
            Err(e) => {
                if PREP_ERRORS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 5 && crate::perf_on() {
                    eprintln!("sunnylyrics mesh: prepare_text failed for {k:?}: {e:?}");
                }
                None
            }
        })
        .collect();
    if made.is_empty() {
        return;
    }
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let c = g.get_or_insert_with(Cache::default);
    let frame = c.frame;
    for (k, mesh) in made {
        if let Some(e) = c.map.insert(k, Entry { mesh, used: frame }) {
            // Made twice (queued again before the first was stored): keep one.
            let _ = e.mesh.destroy(host);
        }
    }
}

