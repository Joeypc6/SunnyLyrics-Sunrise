//! The HUD's retained-text draws, collected and sent as ONE GUI group per hook (sunnylyrics 0.1.3). Each `draw_gui`
//! group costs the game far more than the draws inside it (PC cost model, 2026-12-06: a group a line took 4-6 times as
//! long as the same lines in one group), and the ribbon, the card and the now-playing corner made a group per line or
//! per glyph row. Text is drawn from the draw list's end, so it sits on the fills drawn before it (a panel, a cover)
//! exactly as it did; text under a scissor keeps its clip as the scope's.

use crate::sunrise::*;
use std::cell::{Cell, RefCell};

use super::meshes::Glyph;

/// What to draw by hand when a mesh turns out stale or the group is refused.
pub enum Fallback {
    /// A lyric line (its mesh key, "g<shadow><text>"), and whether the engine's shadow was asked for.
    Line { key: std::sync::Arc<str>, shadow: bool },
    /// One glyph.
    Glyph { key: (char, Glyph), shadow: bool },
}

pub struct Prim {
    pub mesh: TextMeshRef,
    pub at: [f32; 2],
    pub scale: f32,
    /// A soft shadow copy: its offset in font pixels.
    pub shadow_off: Option<f32>,
    pub argb: u32,
    pub clip: Option<[f32; 4]>,
    pub fallback: Option<Fallback>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static CLIP: Cell<Option<[f32; 4]>> = const { Cell::new(None) };
    static PEND: RefCell<Vec<Prim>> = const { RefCell::new(Vec::new()) };
}

/// The GUI hook starts collecting text.
pub fn begin() {
    ON.with(|o| o.set(true));
}

/// The GUI hook is done: draw what was collected.
pub fn end(d: &mut dyn DrawContext) {
    flush(d);
    ON.with(|o| o.set(false));
}

pub fn deferring() -> bool {
    ON.with(Cell::get)
}

/// The scissor the text being drawn now is under, if any.
pub fn clip() -> Option<[f32; 4]> {
    CLIP.with(Cell::get)
}

pub fn push(p: Prim) {
    // Alpha 0 changes no pixel: not sent to the host.
    if !crate::logic::perf::visible(p.argb) {
        return;
    }
    PEND.with(|v| v.borrow_mut().push(p));
}

/// `d.with_scissor`, remembering the clip for text collected inside it.
pub fn scissored(d: &mut dyn DrawContext, rect: [f32; 4], draw: &mut dyn FnMut(&mut dyn DrawContext)) -> Result<(), GuiClipRefusal> {
    let prev = CLIP.with(Cell::get);
    let now = match prev {
        Some(p) => {
            let (x0, y0) = (p[0].max(rect[0]), p[1].max(rect[1]));
            let (x1, y1) = ((p[0] + p[2]).min(rect[0] + rect[2]), (p[1] + p[3]).min(rect[1] + rect[3]));
            [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
        }
        None => rect,
    };
    CLIP.with(|c| c.set(Some(now)));
    let r = d.with_scissor(rect, draw);
    CLIP.with(|c| c.set(prev));
    r
}

/// Draw everything collected, in order, in one group; whatever the game refuses is drawn by hand.
pub fn flush(d: &mut dyn DrawContext) {
    let items = PEND.with(|v| std::mem::take(&mut *v.borrow_mut()));
    if items.is_empty() {
        return;
    }
    let mut failed: Vec<usize> = Vec::new();
    if crate::perf_on() {
        let shape: Vec<(u8, Option<[f32; 4]>)> = items.iter().map(|p| ((p.argb >> 24) as u8, p.clip)).collect();
        crate::perf_calls(crate::logic::perf::gui_calls(&shape).total() as u64);
    }
    let drawn = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
        // Runs of items under one scissor share one scope (a scope with a clip costs the game more than an item).
        let mut k = 0;
        while k < items.len() {
            let clip = items[k].clip;
            let end = k + items[k..].iter().take_while(|p| p.clip == clip).count();
            let mut run = |c: &mut dyn GuiCanvas| -> Result<(), GuiDrawError> {
                for (j, p) in items[k..end].iter().enumerate() {
                    // One scope a copy: a shadow's offset is folded into the translate (it took a second scope).
                    let (at, s) = crate::logic::perf::flat_pose(p.at, p.scale, p.shadow_off);
                    let ops = [PoseOp::Translate(at[0], at[1]), PoseOp::Scale(s, s)];
                    let r = c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(p.mesh, p.argb));
                    if r.is_err() {
                        failed.push(k + j);
                    }
                }
                Ok(())
            };
            let _ = match clip {
                Some(clip) => c.scope(&[], Some(clip), &mut |c: &mut dyn GuiCanvas| run(c)),
                None => run(c),
            };
            k = end;
        }
        Ok(())
    });
    for (k, p) in items.iter().enumerate() {
        let Some(fb) = &p.fallback else { continue };
        if drawn.is_ok() && !failed.contains(&k) {
            continue;
        }
        let mut by_hand = |d: &mut dyn DrawContext| match fb {
            Fallback::Line { key, shadow } => {
                super::meshes::forget(key);
                super::hud::draw_line_now(d, &key[2..], p.at, p.scale, p.argb, *shadow);
            }
            Fallback::Glyph { key, shadow } => {
                super::meshes::forget_glyph(*key);
                let mut b = [0u8; 4];
                d.text_scaled(key.0.encode_utf8(&mut b), p.at, p.scale, p.argb, *shadow);
            }
        };
        match p.clip {
            Some(clip) => {
                let _ = d.with_scissor(clip, &mut |d: &mut dyn DrawContext| by_hand(d));
            }
            None => by_hand(d),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts host group opens; everything else is unimplemented and would panic if the flush touched it.
    #[derive(Default)]
    struct Count {
        groups: u32,
    }

    impl DrawContext for Count {
        fn draw_gui(&mut self, _f: &mut dyn FnMut(&mut dyn GuiCanvas) -> Result<(), GuiDrawError>) -> Result<(), GuiDrawError> {
            self.groups += 1;
            Ok(())
        }
    }

    /// With nothing collected (the HUD off, no card), a hook makes no host draw call at all.
    #[test]
    fn nothing_collected_makes_no_host_call() {
        let mut d = Count::default();
        begin();
        end(&mut d);
        flush(&mut d);
        assert_eq!(d.groups, 0);
    }
}
