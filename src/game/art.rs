//! The song's cover on the HUD: the media session's album art, uploaded as a dynamic texture when the song changes
//! (2026-11-27 feedback: "show the song image on the corner too").

use crate::engine::Snap;
use crate::platform::ART_SIZE;
use crate::sunrise::*;
use std::sync::{Arc, Mutex};

const ID: &str = "sunnylyrics:dynamic/cover";

struct State {
    /// The pixels on the GPU now (compared by pointer: the engine keeps one `Arc` per song).
    shown: Option<Arc<Vec<u8>>>,
    created: bool,
}

static STATE: Mutex<State> = Mutex::new(State { shown: None, created: false });

/// The cover's texture id, parsed once.
fn id() -> Option<&'static Identifier> {
    static PARSED: std::sync::OnceLock<Option<Identifier>> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| Identifier::parse_namespaced(ID)).as_ref()
}

/// Client tick: upload a new cover when the song's art changes.
pub fn tick(host: &mut dyn ClientHost, snap: &Snap) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(art) = &snap.art else {
        s.shown = None;
        return;
    };
    if s.shown.as_ref().is_some_and(|a| Arc::ptr_eq(a, art)) {
        return;
    }
    let Some(id) = id() else { return };
    let r = if s.created { host.update_dynamic_texture(&id, ART_SIZE, ART_SIZE, art) } else { host.create_dynamic_texture(&id, ART_SIZE, ART_SIZE, 1, art) };
    let r = match r {
        // Lost with the graphics device, or created before a reload: make it again.
        Err(DynamicTextureError::Unknown) => host.create_dynamic_texture(&id, ART_SIZE, ART_SIZE, 1, art),
        Err(DynamicTextureError::NameTaken) => host.update_dynamic_texture(&id, ART_SIZE, ART_SIZE, art),
        r => r,
    };
    if r.is_ok() {
        s.created = true;
        s.shown = Some(art.clone());
    }
}

/// Whether the cover for `snap`'s song is on the GPU.
pub fn ready(snap: &Snap) -> bool {
    let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    match (&s.shown, &snap.art) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

/// Draw the cover in `rect` at `alpha`; false when there is none (draw a placeholder instead).
pub fn draw(d: &mut dyn DrawContext, snap: &Snap, rect: [f32; 4], alpha: f32) -> bool {
    if !ready(snap) {
        return false;
    }
    let Some(id) = id() else { return false };
    let tint = ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | 0xFF_FFFF;
    let side = ART_SIZE as i32;
    d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.texture(&id, rect, GuiBlitRegion::new([0.0, 0.0], [side, side], [side, side]), tint)).is_ok()
}
