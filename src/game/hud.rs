//! The HUD ribbon (spec 02 "The HUD ribbon"): previous, current (karaoke-filled) and next line on a soft panel,
//! sliding up on each line, with the song chip and status messages.

use super::settings::{Anchor, Cfg, Corner, Layout, Where};
use super::theme;
use crate::engine::{Snap, Status, Track};
use crate::logic::style::{self, Style};
use crate::logic::{ease_out, karaoke};
use crate::sunrise::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const SLIDE_MS: f32 = 220.0;
/// A text row's height: taller with a styled font, whose fallback scripts (CJK, Arabic) reach higher and lower.
fn line_h() -> f32 {
    if super::font::styled() { 12.0 } else { 10.0 }
}

struct Anim {
    /// The active word (line, row, word) and since when (wall ms), for the pop.
    word: Option<(Option<usize>, usize, Option<usize>)>,
    word_since: i64,
    epoch: u64,
    /// The line index shown and when it became current (wall ms).
    index: Option<usize>,
    changed_at: i64,
    slide: bool,
    /// Eased panel width.
    width: f32,
}

static ANIM: Mutex<Anim> = Mutex::new(Anim { word: None, word_since: 0, epoch: u64::MAX, index: None, changed_at: 0, slide: false, width: 0.0 });

fn argb(rgb: u32, alpha: f32) -> u32 {
    // Under the HUD's master fade (`logic::motion`); 1.0 except while the HUD fades in or out.
    ((alpha.clamp(0.0, 1.0) * crate::logic::motion::master() * 255.0).round() as u32) << 24 | (rgb & 0xFF_FFFF)
}

/// A lyric line's width (unscaled): Arabic-script lines are laid out by the mod (`logic::arabic`), the rest by the font.
pub fn line_width(d: &dyn DrawContext, text: &str) -> f32 {
    laid(d, text).0
}

/// A line's width and, for lines the mod lays out, the strings to draw: computed once per text (the 0.1 ms frame
/// budget: no layout or font measuring on the per-frame path).
/// Width, the glyph pieces, and (when it can be) the whole line as one string in the mod's kerning font.
type Laid = (f32, Option<Vec<(String, f32)>>, Option<Text>);
static LAID: crate::logic::arabic::Memo<String, Laid> = crate::logic::arabic::Memo::new(256);

/// The lyric font changed: measure and lay out again.
pub fn font_changed() {
    LAID.clear();
    FONT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *CHAR_W.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn laid(d: &dyn DrawContext, text: &str) -> std::sync::Arc<Laid> {
    use crate::logic::arabic as a;
    LAID.get(text, || match a::laid_out(text, usize::MAX, |s| d.text_width(s)) {
        // Arabic in one of the mod's fonts: the game shapes the line and the font's Arabic fallback draws it joined
        // (2026-12-06: an Arabic song stayed in the game's font whatever the lyric font).
        Some(_) if super::font::styled() && a::applies(text) => (super::font::width(d, text), None, Some(super::font::text(text))),
        Some((w, pieces)) => {
            let one = a::kerned_logical(text, usize::MAX).or_else(|| a::kerned(&pieces, |s| d.text_width(s))).map(|k| {
                let mut st = crate::sunrise::TextStyle::default();
                st.font = Some(a::KERN_FONT.to_string());
                Text::literal(k).with_style(st)
            });
            (w, Some(pieces), one)
        }
        // In a lyric font (or bold): one string in that font.
        None if super::font::active() => (super::font::width(d, text), None, Some(super::font::text(text))),
        None => (d.text_width(text), None, None),
    })
}

/// Draw a lyric line. Arabic-script, Indic and Thai lines are laid out by the mod (`logic::arabic::shaped`) and drawn
/// glyph by glyph from the font's own metrics: joined letters touch, marks sit on their letter, the Hindi ि comes
/// first (2026-11-28 user test: "gaps between letters"). Others go to the font as one string.
pub fn draw_line(d: &mut dyn DrawContext, text: &str, at: [f32; 2], scale: f32, argb: u32, shadow: bool) {
    if defer_line(d, text, at, scale, argb, shadow) {
        if !super::defer::deferring() {
            super::defer::flush(d);
        }
        return;
    }
    draw_line_now(d, text, at, scale, argb, shadow);
}

/// `draw_line` for a row whose layout, key and mesh are kept (`Pre`): the same prims, nothing looked up or built.
fn draw_row_line(d: &mut dyn DrawContext, pre: &Pre, at: [f32; 2], scale: f32, argb: u32) {
    use super::defer::{Fallback, Prim};
    let piecewise = pre.laid.2.is_none() && pre.laid.1.is_some();
    let mesh = if piecewise { None } else { pre.line_mesh() };
    let Some(mesh) = mesh else { return draw_line(d, &pre.text, at, scale, argb, pre.shadow) };
    let clip = super::defer::clip();
    if pre.shadow && pre.soft {
        for (o, k) in SOFT_SHADOW {
            let dark = (((argb >> 24) as f32 * k) as u32) << 24;
            super::defer::push(Prim { mesh, at, scale, shadow_off: Some(o), argb: dark, clip, fallback: None });
        }
    }
    super::defer::push(Prim { mesh, at, scale, shadow_off: None, argb, clip, fallback: Some(Fallback::Line { key: pre.key.clone(), shadow: pre.shadow }) });
    crate::perf_count(1);
    if !super::defer::deferring() {
        super::defer::flush(d);
    }
}

/// Collect a line drawn from its retained mesh for the hook's one GUI group (`defer`); false when it isn't made yet
/// or is drawn some other way.
fn defer_line(d: &mut dyn DrawContext, text: &str, at: [f32; 2], scale: f32, argb: u32, shadow: bool) -> bool {
    use super::defer::{Fallback, Prim};
    let l = crate::span("h.laid", || laid(&*d, text));
    if l.2.is_none() && l.1.is_some() {
        return false;
    }
    let soft = shadow && super::font::styled();
    let engine_shadow = shadow && !soft;
    let key = format!("g{}{}", u8::from(engine_shadow), text);
    let mesh = crate::span("h.mesh_get", || {
        super::meshes::get(&key, || l.2.clone().unwrap_or_else(|| Text::literal(text)), || {
            let o = WorldTextOptions::default();
            if engine_shadow { o.with_shadow() } else { o }
        })
    });
    let Some(mesh) = mesh else { return false };
    let clip = super::defer::clip();
    if soft {
        for (o, k) in SOFT_SHADOW {
            let dark = (((argb >> 24) as f32 * k) as u32) << 24;
            super::defer::push(Prim { mesh, at, scale, shadow_off: Some(o), argb: dark, clip, fallback: None });
        }
    }
    super::defer::push(Prim { mesh, at, scale, shadow_off: None, argb, clip, fallback: Some(Fallback::Line { key: key.into(), shadow }) });
    crate::perf_count(1);
    true
}

/// `draw_line`, drawn at once (not collected).
pub fn draw_line_now(d: &mut dyn DrawContext, text: &str, at: [f32; 2], scale: f32, argb: u32, shadow: bool) {
    let l = crate::span("h.laid", || laid(&*d, text));
    let ops = [crate::sunrise::PoseOp::Translate(at[0], at[1]), crate::sunrise::PoseOp::Scale(scale, scale)];
    // A smooth font's shadow is drawn by the mod a fraction of a font pixel down and right (the engine's steps a whole
    // font pixel: a hard, doubled copy at a large GUI scale, the user's 2026-12-06 shots).
    let soft = shadow && super::font::styled();
    let shadow = shadow && !soft;
    // A line drawn as one string (in the kerning font, or plain) is drawn from its retained mesh, made once.
    if l.2.is_some() || l.1.is_none() {
        let key = format!("g{}{}", u8::from(shadow), text);
        let mesh = crate::span("h.mesh_get", || {
            super::meshes::get(&key, || l.2.clone().unwrap_or_else(|| Text::literal(text)), || {
                let o = WorldTextOptions::default();
                if shadow { o.with_shadow() } else { o }
            })
        });
        if let Some(mesh) = mesh {
            let drawn = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| {
                    if soft {
                        for (o, k) in SOFT_SHADOW {
                            let dark = (((argb >> 24) as f32 * k) as u32) << 24;
                            c.scope(&[crate::sunrise::PoseOp::Translate(o, o)], None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(mesh, dark))?;
                        }
                    }
                    c.draw_text_mesh(mesh, argb)
                })
            });
            if drawn.is_ok() {
                crate::perf_count(1);
                crate::perf_calls(3 + if soft { 2 * SOFT_SHADOW.len() as u64 } else { 0 });
                return;
            }
            super::meshes::forget(&key);
        }
    }
    // One draw for the whole line in the kerning font, scaled about its top left.
    if let Some(t) = &l.2 {
        let drawn = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.text(t, [0.0, 0.0], argb, shadow)));
        if drawn.is_ok() {
            crate::perf_count(1);
            return;
        }
    }
    let Some(pieces) = &l.1 else {
        crate::perf_count(1);
        d.text_scaled(text, at, scale, argb, shadow);
        return;
    };
    crate::perf_count(pieces.len() as u64);
    for (s, x) in pieces {
        d.text_scaled(s, [at[0] + x * scale, at[1]], scale, argb, shadow);
    }
}

/// A smooth font's HUD shadow: copies this many font pixels down and right, at this share of the text's opacity.
const SOFT_SHADOW: [(f32, f32); 2] = [(0.45, 0.42), (0.25, 0.30)];

static WRAPPED: crate::logic::arabic::Memo<(String, u32, u32), Vec<String>> = crate::logic::arabic::Memo::new(256);

/// Word-wrap `text` at `max` px (unscaled width × `scale`) into at most 2 rows, cutting the rest with "…". Memoized
/// per text, scale and width.
pub fn wrap(d: &dyn DrawContext, text: &str, scale: f32, max: f32) -> std::sync::Arc<Vec<String>> {
    WRAPPED.get(&(text.to_string(), scale.to_bits(), max.to_bits()), || wrap_now(d, text, scale, max))
}

fn wrap_now(d: &dyn DrawContext, text: &str, scale: f32, max: f32) -> Vec<String> {
    let w = |s: &str| line_width(d, s) * scale;
    if w(text) <= max {
        return vec![text.to_string()];
    }
    let mut rows: Vec<String> = Vec::new();
    let mut cur = String::new();
    // Words too wide for a row (a Chinese, Japanese or Thai line has no spaces) come cut between letter clusters.
    for (word, spaced) in crate::logic::style::pieces(text, |p| w(p) <= max) {
        let next = if cur.is_empty() { word.clone() } else if spaced { format!("{cur} {word}") } else { format!("{cur}{word}") };
        if w(&next) <= max || cur.is_empty() {
            cur = next;
        } else {
            rows.push(std::mem::take(&mut cur));
            cur = word;
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    if rows.len() > 2 {
        let mut second = rows[1..].join(" ");
        while !second.is_empty() && w(&format!("{second}…")) > max {
            second.pop();
        }
        rows.truncate(1);
        rows.push(format!("{}…", second.trim_end()));
    }
    rows
}

/// What one text needs every frame, worked out once: its layout, width, direction, mesh key and the meshes made for it
/// (kept between frames and looked up again when the mesh cache moves, `meshes::generation`). The HUD is drawn on one
/// thread, so these are `Rc`s and `Cell`s, not locks.
struct Pre {
    text: Arc<str>,
    laid: Arc<Laid>,
    /// Unscaled width.
    width: f32,
    rtl: bool,
    whole: bool,
    /// The row's shadow setting and whether the font is a smooth one (soft shadow), when this was made.
    shadow: bool,
    soft: bool,
    /// The line mesh's key: "g<engine shadow><text>".
    key: Arc<str>,
    line: Cell<Option<(TextMeshRef, u64, u64)>>,
    glyph: OnceCell<Rc<GlyphRow>>,
    plain: RefCell<GMesh>,
    shadowed: RefCell<GMesh>,
}

/// A row's glyph meshes by char index (None: a space or not made yet), and when they were looked up.
#[derive(Default)]
struct GMesh {
    v: Rc<Vec<Option<TextMeshRef>>>,
    generation: u64,
    frame: u64,
    complete: bool,
}

impl Pre {
    fn new(d: &dyn DrawContext, text: &str, shadow: bool) -> Pre {
        let laid = laid(d, text);
        let soft = shadow && super::font::styled();
        let engine_shadow = shadow && !soft;
        Pre {
            text: Arc::from(text),
            width: laid.0,
            laid,
            rtl: crate::logic::style::rtl(text),
            whole: crate::logic::style::whole_row(text),
            shadow,
            soft: super::font::styled(),
            key: Arc::from(format!("g{}{}", u8::from(engine_shadow), text)),
            line: Cell::new(None),
            glyph: OnceCell::new(),
            plain: RefCell::default(),
            shadowed: RefCell::default(),
        }
    }

    /// The row's one-string mesh (None while it is queued).
    fn line_mesh(&self) -> Option<TextMeshRef> {
        let (g, f) = (super::meshes::generation(), super::meshes::frame_now());
        if let Some((m, mg, mf)) = self.line.get()
            && mg == g
            && f.wrapping_sub(mf) < super::meshes::REFRESH_FRAMES
        {
            return Some(m);
        }
        let engine_shadow = self.shadow && !(self.shadow && super::font::styled());
        let m = super::meshes::get(&self.key, || self.laid.2.clone().unwrap_or_else(|| Text::literal(&*self.text)), || {
            let o = WorldTextOptions::default();
            if engine_shadow { o.with_shadow() } else { o }
        });
        self.line.set(m.map(|m| (m, super::meshes::generation(), f)));
        m
    }

    fn glyphs(&self, d: &dyn DrawContext) -> Rc<GlyphRow> {
        self.glyph.get_or_init(|| Rc::new(GlyphRow { widths: glyph_widths(d, &self.text), chars: self.text.chars().collect(), spans: style::words(&self.text) })).clone()
    }

    /// The glyph meshes of the row, plain or with the engine's shadow; only rebuilt when the cache moved, or while some
    /// are still being made.
    fn glyph_meshes(&self, row: &GlyphRow, kind: super::meshes::Glyph) -> Rc<Vec<Option<TextMeshRef>>> {
        let cell = if kind == super::meshes::Glyph::GuiShadow { &self.shadowed } else { &self.plain };
        let mut g = cell.borrow_mut();
        let (gen_now, f) = (super::meshes::generation(), super::meshes::frame_now());
        if g.complete && g.generation == gen_now && f.wrapping_sub(g.frame) < super::meshes::REFRESH_FRAMES {
            return g.v.clone();
        }
        let keys: Vec<(char, super::meshes::Glyph)> = row.chars.iter().filter(|c| !c.is_whitespace()).map(|&c| (c, kind)).collect();
        let found = super::meshes::glyphs(&keys);
        let mut it = found.into_iter();
        let v: Vec<Option<TextMeshRef>> = row.chars.iter().map(|c| if c.is_whitespace() { None } else { it.next().flatten() }).collect();
        g.complete = row.chars.iter().zip(&v).all(|(c, m)| c.is_whitespace() || m.is_some());
        g.v = Rc::new(v);
        g.generation = super::meshes::generation();
        g.frame = f;
        g.v.clone()
    }
}

static FONT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// Pre-computed texts by (shadow, text), dropped when the font changes.
    static PRE: RefCell<(u64, bool, [std::collections::HashMap<Arc<str>, Rc<Pre>>; 2])> = RefCell::new((0, false, Default::default()));
    /// The rows of the line on show (`rows_cached`).
    static ROW_CACHE: RefCell<Option<RowsCached>> = const { RefCell::new(None) };
    /// The row buffer the ribbon draws from, kept between frames.
    static ROWBUF: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
}

fn pre_for(d: &dyn DrawContext, text: &str, shadow: bool) -> Rc<Pre> {
    let (epoch, styled) = (FONT_EPOCH.load(std::sync::atomic::Ordering::Relaxed), super::font::styled());
    PRE.with(|p| {
        let mut p = p.borrow_mut();
        if p.0 != epoch || p.1 != styled || p.2[0].len() + p.2[1].len() > 512 {
            *p = (epoch, styled, Default::default());
        }
        if let Some(r) = p.2[usize::from(shadow)].get(text) {
            return r.clone();
        }
        let r = Rc::new(Pre::new(d, text, shadow));
        p.2[usize::from(shadow)].insert(r.text.clone(), r.clone());
        r
    })
}

/// One row to draw.
#[derive(Clone)]
struct Row {
    text: Arc<str>,
    pre: Rc<Pre>,
    scale: f32,
    rgb: u32,
    alpha: f32,
    /// Karaoke: the sung fraction of this row (None = plain).
    fill: Option<f32>,
}

fn mk_row(d: &dyn DrawContext, cfg: &Cfg, text: &str, scale: f32, rgb: u32, alpha: f32, fill: Option<f32>) -> Row {
    let pre = pre_for(d, text, cfg.shadow);
    Row { text: pre.text.clone(), pre, scale, rgb, alpha, fill }
}

/// How the current line's rows get their sung fraction each frame.
#[derive(Clone, Debug)]
struct FillRow {
    /// Index into the rows.
    at: usize,
    len: usize,
    before: usize,
    text_chars: usize,
}

#[derive(Clone, Debug)]
struct Cur {
    line: usize,
    total: usize,
    rows: Vec<FillRow>,
    estimated: bool,
}

/// The sung fraction of one row of the current line, given the line's fill (0..1).
fn cur_fill(fill: f32, total: usize, e: &FillRow) -> f32 {
    let row_fill = ((fill * total as f32 - e.before as f32) / e.len.max(1) as f32).clamp(0.0, 1.0);
    // The prefix is never "sung": scale the fill to the row text after it.
    let prefix = e.text_chars - e.len;
    if prefix > 0 { (prefix as f32 + row_fill * e.len as f32) / e.text_chars as f32 } else { row_fill }
}

/// What the ribbon shows this frame: rows above the current line, the current rows, rows below, plus the
/// current line's index (for the slide).
fn rows(d: &dyn DrawContext, cfg: &Cfg, snap: &Snap, gui_w: f32) -> Option<(Vec<Row>, Option<usize>)> {
    rows_with(d, cfg, snap, gui_w).map(|(r, i, _)| (r, i))
}

fn rows_with(d: &dyn DrawContext, cfg: &Cfg, snap: &Snap, gui_w: f32) -> Option<(Vec<Row>, Option<usize>, Option<Cur>)> {
    let s = cfg.hud_scale;
    let max = gui_w * 0.7;
    let dim = if snap.playing { 1.0 } else { 0.6 };
    let msg = |text: String, alpha: f32| Some((vec![mk_row(d, cfg, &text, s, cfg.text, alpha * dim, None)], None, None));
    let lang = |k: &str, en: &str| super::tr(k, en);
    match &snap.status {
        Status::NoSong(_) => None,
        Status::Searching if snap.status_age > 600 => msg(lang("sunnylyrics.hud.searching", "Looking up lyrics…"), 0.7),
        Status::Searching => None,
        // Kept on, dimmed after 4 s, for the whole song: a blank HUD read as "broken" (2026-11-28 user test).
        Status::NotFound | Status::PlainHidden => {
            msg(lang("sunnylyrics.hud.not_found", "No lyrics found for this song"), 0.4 + 0.4 * fade_out(snap.status_age, 4000))
        }
        Status::Offline { .. } if snap.status_age < 4000 => {
            msg(lang("sunnylyrics.hud.offline", "Lyrics are offline — retrying"), fade_out(snap.status_age, 4000) * 0.8)
        }
        Status::OnlineOff if snap.status_age < 4000 => {
            msg(lang("sunnylyrics.hud.online_off", "No local lyrics (online lookups are off)"), fade_out(snap.status_age, 4000) * 0.8)
        }
        Status::Instrumental => msg(lang("sunnylyrics.hud.instrumental", "♪ Instrumental ♪"), 0.6),
        Status::Ready(track) => {
            let (r, i, c) = track_rows(d, cfg, snap, track, s, max, dim);
            Some((r, i, c))
        }
        _ => None,
    }
}

fn fade_out(age: i64, life: i64) -> f32 {
    (((life - age) as f32) / 800.0).clamp(0.0, 1.0)
}

/// What decides the rows of a synced line: the same key gives the same rows, bar the fills.
#[derive(Clone, PartialEq)]
struct RowsKey {
    track: usize,
    epoch: u64,
    idx: Option<usize>,
    font: u64,
    styled: bool,
    scale: u32,
    width: u32,
    text: u32,
    shadow: bool,
    playing: bool,
    lines_shown: u32,
    prev_next: bool,
}

struct RowsCached {
    key: RowsKey,
    rows: Vec<Row>,
    idx: Option<usize>,
    cur: Option<Cur>,
}

/// `rows`, from the cache while the line stays: only the fills are worked out each frame. Rows go into `buf` (reused
/// between frames: no allocation on a hit). Returns the current line's index (outer None: nothing to show).
fn rows_cached(d: &dyn DrawContext, cfg: &Cfg, snap: &Snap, gui_w: f32, buf: &mut Vec<Row>) -> Option<Option<usize>> {
    buf.clear();
    let Status::Ready(track) = &snap.status else {
        let (r, i) = rows(d, cfg, snap, gui_w)?;
        buf.extend(r);
        return Some(i);
    };
    let n = track.lines.partition_point(|l| l.time_ms <= snap.lyric_time);
    let key = RowsKey {
        track: Arc::as_ptr(track) as usize,
        epoch: snap.epoch,
        idx: n.checked_sub(1),
        font: FONT_EPOCH.load(std::sync::atomic::Ordering::Relaxed),
        styled: super::font::styled(),
        scale: cfg.hud_scale.to_bits(),
        width: gui_w.to_bits(),
        text: cfg.text,
        shadow: cfg.shadow,
        playing: snap.playing,
        lines_shown: cfg.lines_shown as u32,
        prev_next: cfg.prev_next,
    };
    ROW_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|h| h.key != key) {
            let (rows, idx, cur) = rows_with(d, cfg, snap, gui_w)?;
            *c = Some(RowsCached { key, rows, idx, cur });
        }
        let h = c.as_ref()?;
        buf.extend(h.rows.iter().cloned());
        if let Some(cur) = &h.cur {
            let next = track.lines.get(cur.line + 1).map(|l| l.time_ms);
            let fill = karaoke::fill(&track.lines[cur.line], next, snap.word_time);
            for e in &cur.rows {
                buf[e.at].fill = if cur.estimated { None } else { Some(cur_fill(fill, cur.total, e)) };
            }
        }
        Some(h.idx)
    })
}

/// Returns the row buffer to its place when the draw is over, whichever way it ends.
struct BufGuard(Vec<Row>);

impl BufGuard {
    fn take() -> BufGuard {
        BufGuard(ROWBUF.with(|b| std::mem::take(&mut *b.borrow_mut())))
    }
}

impl Drop for BufGuard {
    fn drop(&mut self) {
        let mut v = std::mem::take(&mut self.0);
        v.clear();
        ROWBUF.with(|b| *b.borrow_mut() = v);
    }
}

fn track_rows(d: &dyn DrawContext, cfg: &Cfg, snap: &Snap, track: &Track, s: f32, max: f32, dim: f32) -> (Vec<Row>, Option<usize>, Option<Cur>) {
    let t = snap.lyric_time;
    let n = track.lines.partition_point(|l| l.time_ms <= t);
    let idx = n.checked_sub(1);
    let small = s * 0.8;
    let mut out = Vec::new();
    let mut cur_info = None;
    let side = |i: usize, far: bool, out: &mut Vec<Row>| {
        let text = &track.lines[i].text;
        if !text.is_empty() {
            for r in wrap(d, text, small, max).iter() {
                out.push(mk_row(d, cfg, r, small, cfg.text, if far { 0.25 } else { 0.45 } * dim, None));
            }
        }
    };
    // Lines shown (spec 09): 1, 3 or 5; "previous and next" off means the current line only.
    let around = if cfg.prev_next { (cfg.lines_shown.saturating_sub(1)) / 2 } else { 0 };
    if let Some(i) = idx {
        for k in (1..=around).rev() {
            if i >= k {
                side(i - k, k > 1, &mut out);
            }
        }
    }
    let next_start = track.lines.get(n).map(|l| l.time_ms);
    let current = idx.map(|i| &track.lines[i]);
    let gap = current.is_none_or(|l| l.text.is_empty());
    if gap {
        out.push(mk_row(d, cfg, "♪", s, cfg.text, dim, None));
    } else if let Some(line) = current {
        let fill = karaoke::fill(line, next_start, snap.word_time);
        let rows = wrap(d, &line.text, s, max);
        let total: usize = rows.iter().map(|r| r.chars().count()).sum::<usize>().max(1);
        let mut before = 0usize;
        let est = if track.estimated { "≈ " } else { "" };
        let paused = if snap.playing { "" } else { "❚❚ " };
        let mut fills = Vec::new();
        for (k, r) in rows.iter().enumerate() {
            let len = r.chars().count();
            let text = if k == 0 { format!("{paused}{est}{r}") } else { r.clone() };
            let fr = FillRow { at: out.len(), len, before, text_chars: text.chars().count() };
            before += len;
            let f = cur_fill(fill, total, &fr);
            fills.push(fr);
            out.push(mk_row(d, cfg, &text, s, cfg.text, dim, if track.estimated { None } else { Some(f) }));
        }
        cur_info = Some(Cur { line: idx.unwrap_or(0), total, rows: fills, estimated: track.estimated });
    }
    for k in 0..around {
        if n + k < track.lines.len() {
            side(n + k, k > 0, &mut out);
        }
    }
    (out, idx, cur_info)
}

/// Glyph widths in font pixels, measured by the HUD's font (also read by the world labels, spec 06).
static CHAR_W: Mutex<Option<std::collections::HashMap<char, f32>>> = Mutex::new(None);

/// Measure every glyph of `text`, remembering them; returns each glyph's width.
struct GlyphRow {
    widths: Vec<f32>,
    chars: Vec<char>,
    spans: Vec<(usize, usize)>,
}

fn glyph_widths(d: &dyn DrawContext, text: &str) -> Vec<f32> {
    // Never call the game while holding CHAR_W (the world draw reads it too): find the new glyphs, measure them
    // unlocked, then store them.
    let missing: Vec<char> = {
        let g = CHAR_W.lock().unwrap_or_else(|e| e.into_inner());
        text.chars().filter(|c| g.as_ref().is_none_or(|m| !m.contains_key(c))).collect()
    };
    let measured: Vec<(char, f32)> = missing
        .into_iter()
        .map(|c| {
            let mut b = [0u8; 4];
            (c, super::font::width(d, c.encode_utf8(&mut b)))
        })
        .collect();
    let mut g = CHAR_W.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(Default::default);
    map.extend(measured);
    text.chars().map(|c| map.get(&c).copied().unwrap_or(0.0)).collect()
}

/// Measure the glyphs of `text` with the game's font outside drawing (`ClientHost::text_width`), on the client tick:
/// the world labels need widths even when the HUD draws nothing.
pub fn measure_host(host: &dyn ClientHost, text: &str) {
    let missing: Vec<char> = {
        let g = CHAR_W.lock().unwrap_or_else(|e| e.into_inner());
        let mut m: Vec<char> = text.chars().filter(|c| g.as_ref().is_none_or(|m| !m.contains_key(c))).collect();
        m.sort_unstable();
        m.dedup();
        // A few new glyphs a tick: a new song's first Thai or Arabic line measured at once hitched a tick for 1.8 ms
        // (2026-11-29 perf log; budget: no hitch over 1 ms). The rest follow on the next ticks.
        m.truncate(6);
        m
    };
    if missing.is_empty() {
        return;
    }
    let measured: Vec<(char, f32)> = missing.into_iter().map(|c| (c, host.text_width(&super::font::text(&c.to_string())) as f32)).collect();
    CHAR_W.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).extend(measured);
}

/// Widths of `text`'s glyphs if all were measured already (for the world labels).
pub fn known_widths(text: &str) -> Option<Vec<f32>> {
    let g = CHAR_W.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.as_ref()?;
    text.chars().map(|c| map.get(&c).copied()).collect()
}

/// The highlight colour: the surroundings' colour when "Lyric colours" says so, else the setting.
fn hl(cfg: &Cfg) -> u32 {
    if cfg.world_ambient { super::ambient::colour().unwrap_or(cfg.highlight) } else { cfg.highlight }
}

/// The palette for this frame's style.
pub fn palette(cfg: &Cfg, snap: &Snap) -> [u32; 3] {
    match cfg.style {
        Style::Album => snap.palette.unwrap_or(style::VIBRANT),
        _ => style::VIBRANT,
    }
}

/// With `SUNNYLYRICS_PERF`, once: probe the game's glyph widths (`lib::perf_probe_widths`).
pub fn probe(d: &mut dyn DrawContext) {
    crate::perf_probe_widths(|g| d.text_width(g));
}

/// Whether the game's HUD is shown (F1 hides it), asked of the host at most once a GUI hook.
pub struct Gate<'a> {
    host: &'a dyn ClientHost,
    shown: Cell<Option<bool>>,
}

impl<'a> Gate<'a> {
    pub fn new(host: &'a dyn ClientHost) -> Gate<'a> {
        Gate { host, shown: Cell::new(None) }
    }

    pub fn visible(&self) -> bool {
        self.shown.get().unwrap_or_else(|| {
            let v = self.host.hud_mode() == HudMode::AllVisible;
            self.shown.set(Some(v));
            v
        })
    }
}

/// Draw the ribbon. `visible` is the toggle key's state.
pub fn draw(_host: &dyn ClientHost, d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap, gate: &Gate) {
    probe(d);
    // The world labels' glyph widths are measured on the client tick (`measure_host`), not here: nothing per frame.
    if cfg.show == Where::World || !gate.visible() {
        return;
    }
    let [gw, gh] = d.size();
    match cfg.layout {
        Layout::Compact => return draw_compact(d, cfg, snap),
        Layout::Card => return crate::span("h.card", || draw_card(d, cfg, snap)),
        Layout::Strip => return crate::span("h.strip", || draw_strip(d, cfg, snap)),
        _ => {}
    }
    let mut guard = BufGuard::take();
    let Some(idx) = crate::span("h.rows", || rows_cached(&*d, cfg, snap, gw, &mut guard.0)) else { return };
    let rows = &guard.0[..];
    let now = crate::platform::frame_ms();
    let mut anim = ANIM.lock().unwrap_or_else(|e| e.into_inner());
    if anim.epoch != snap.epoch {
        anim.epoch = snap.epoch;
        anim.index = idx;
        anim.changed_at = now;
        anim.slide = false;
    } else if anim.index != idx {
        anim.slide = anim.index.is_some() && idx > anim.index;
        anim.index = idx;
        anim.changed_at = now;
    }
    let since_change = (now - anim.changed_at) as f32;
    let p = if cfg.reduce_motion { 1.0 } else { ease_out(since_change / SLIDE_MS) };
    let s = cfg.hud_scale;
    let animated = cfg.style.animated();
    let slide = if anim.slide { (1.0 - p) * line_h() * s } else { 0.0 };
    let fade_in = if anim.slide || anim.index.is_some() { 0.35 + 0.65 * p } else { 1.0 };
    // The new line scales in from 0.92 (spec 06 "Line change pulse").
    let grow = if animated && anim.slide { 0.92 + 0.08 * p } else { 1.0 };

    let block_h: f32 = rows.iter().map(|r| line_h() * r.scale).sum::<f32>();
    let block_w = rows.iter().map(|r| r.pre.width * r.scale).fold(0.0f32, f32::max);
    // Ease the panel width toward the text width.
    if anim.width <= 0.0 {
        anim.width = block_w;
    }
    anim.width += (block_w - anim.width) * 0.2;
    let pw = anim.width + 12.0 + if animated { 4.0 } else { 0.0 };
    let ph = block_h + 8.0 + if animated { 4.0 } else { 0.0 };
    let pal = palette(cfg, snap);
    let (cx, top) = match cfg.anchor {
        Anchor::Top => (gw / 2.0, 6.0),
        Anchor::Hotbar => (gw / 2.0, gh - 62.0 - ph),
        Anchor::Left => (6.0 + pw / 2.0, (gh - ph) / 2.0),
        Anchor::Right => (gw - 6.0 - pw / 2.0, (gh - ph) / 2.0),
    };
    let (cx, top) = (cx + cfg.hud_x, top + cfg.hud_y);
    let x0 = cx - pw / 2.0;
    let floating = cfg.layout == Layout::Floating;
    if cfg.bg_opacity > 0.0 && !floating {
        let bg = argb(0x000000, cfg.bg_opacity);
        d.fill([x0 + 1.0, top, pw - 2.0, ph], bg);
        d.fill([x0, top + 1.0, 1.0, ph - 2.0], bg);
        d.fill([x0 + pw - 1.0, top + 1.0, 1.0, ph - 2.0], bg);
    }
    let secs = snap.lyric_time as f32 / 1000.0;
    if animated && anim.slide && since_change < 400.0 && !floating {
        // The pulse: the backdrop flashes the palette's first colour and fades.
        let a = 0.3 * (1.0 - since_change / 400.0);
        let c = if cfg.style == Style::Rainbow { style::hsv(secs * 0.22, 1.0, 1.0) } else { pal[0] };
        d.fill([x0 + 1.0, top, pw - 2.0, ph], argb(c, a));
    }
    // Song chip above the panel: 5 s, then a 1 s fade.
    if cfg.song_title
        && cfg.corner == Corner::Off
        && let Some(song) = &snap.song
        && snap.song_age < 6000
    {
        let a = (((6000 - snap.song_age) as f32) / 1000.0).clamp(0.0, 1.0);
        let name = if song.artist.is_empty() { song.title.clone() } else { format!("{} — {}", song.title, song.artist) };
        let chip = match &snap.party {
            Some(p) if p.follows() => format!("♪ {} · {}: {name}", super::tr("sunnylyrics.hud.party", "Party"), p.host),
            _ => format!("♪ {name}"),
        };
        let cs = (s * 0.75).max(0.5);
        let w = d.text_width(&chip) * cs;
        let colour = if animated { pal[0] } else { hl(cfg) };
        d.text_scaled(&chip, [cx - w / 2.0, top - line_h() * cs - 2.0], cs, argb(colour, a * 0.9), cfg.shadow);
    }
    let y = top + 4.0 + slide + if animated { 2.0 } else { 0.0 };
    crate::span("h.draw_rows", || draw_rows(d, cfg, &pal, rows, cx, y, fade_in, grow, secs, now, &mut anim));
}

/// Draw `rows` centred on `cx` from `y` down (the ribbon, Floating and Card share it).
#[allow(clippy::too_many_arguments)]
fn draw_rows(d: &mut dyn DrawContext, cfg: &Cfg, pal: &[u32; 3], rows: &[Row], cx: f32, y0: f32, fade_in: f32, grow: f32, secs: f32, now: i64, anim: &mut Anim) {
    let s = cfg.hud_scale;
    // A row with no per-glyph animation (Classic) is drawn whole from one retained mesh; the others per glyph.
    let animated = !crate::logic::perf::row_is_static(cfg.style);
    let mut y = y0;
    let mut current_row = 0usize;
    for row in rows {
        let h = line_h() * row.scale;
        let w = row.pre.width * row.scale;
        let x = cx - w / 2.0;
        let is_current = row.fill.is_some() || row.scale == s;
        let alpha = row.alpha * if is_current { fade_in } else { 1.0 };
        let ty = y + (h - 8.0 * row.scale) / 2.0;
        // Right-to-left lines, shaping scripts (Indic, Thai, …) and lines with combining marks are drawn whole: the
        // game joins, reorders and stacks them only within one string.
        let (rtl, whole) = (row.pre.rtl, row.pre.whole);
        match (animated && !whole, row.fill) {
            (true, Some(f)) => {
                draw_glyphs(d, cfg, pal, &row.pre, [x, ty], row.scale * grow, f, alpha, secs, now, anim, current_row);
                current_row += 1;
            }
            (true, None) => {
                let tint = if cfg.style == Style::Rainbow { style::hsv(secs * 0.22, 0.35, 1.0) } else { pal[0] };
                draw_row_line(d, &row.pre, [x, ty], row.scale, argb(style::lerp(row.rgb, tint, 0.25), alpha));
            }
            (false, fill) => {
                let sung = if animated { pal[0] } else { hl(cfg) };
                // A row sung through is drawn once in the sung colour; one not yet reached, once in the plain one.
                if fill.is_some_and(|f| f >= 0.999) {
                    draw_row_line(d, &row.pre, [x, ty], row.scale, argb(sung, alpha));
                    y += h;
                    continue;
                }
                draw_row_line(d, &row.pre, [x, ty], row.scale, argb(row.rgb, alpha));
                if let Some(f) = fill
                    && f > 0.0
                {
                    // The sung part grows from the line's start: the left edge, or the right one for right-to-left.
                    let sung_w = (w * f).max(0.0) + 0.5;
                    let clip = if rtl { [x + w - sung_w, y - 1.0, sung_w + 0.5, h + 2.0] } else { [x, y - 1.0, sung_w, h + 2.0] };
                    let (scale, colour) = (row.scale, argb(sung, alpha));
                    let _ = super::defer::scissored(d, clip, &mut |d: &mut dyn DrawContext| {
                        draw_row_line(d, &row.pre, [x, ty], scale, colour);
                    });
                }
            }
        }
        y += h;
    }
}

/// One glyph's draws this frame (the glow copy, then the glyph), by char index, kept in a buffer between frames.
struct GItem {
    j: usize,
    glow: Option<([f32; 2], f32, u32)>,
    at: [f32; 2],
    scale: f32,
    argb: u32,
}

/// Per-frame tables for the glyph rows, kept between frames.
#[derive(Default)]
struct Fx {
    wave: Vec<f32>,
    hues: style::Hues,
}

thread_local! {
    static FX: RefCell<Fx> = RefCell::new(Fx::default());
    static BATCH: RefCell<Vec<GItem>> = const { RefCell::new(Vec::new()) };
}

/// One karaoke row, glyph by glyph (spec 06 "Motion on the HUD"): colour per glyph, glow, wave, shimmer and the active
/// word's pop and bounce.
#[allow(clippy::too_many_arguments)]
fn draw_glyphs(
    d: &mut dyn DrawContext,
    cfg: &Cfg,
    pal: &[u32; 3],
    pre: &Pre,
    at: [f32; 2],
    scale: f32,
    fill: f32,
    alpha: f32,
    secs: f32,
    now: i64,
    anim: &mut Anim,
    row: usize,
) {
    use super::meshes::Glyph;
    // Per text, once: glyph widths, chars and word spans, and the glyph meshes (no lookups, allocation or locks a
    // frame once a line is known).
    let info = crate::span("gl.prep", || pre.glyphs(&*d));
    let (widths, chars, spans) = (&info.widths, &info.chars, &info.spans);
    let n = chars.len();
    let sung = fill * n as f32;
    let active = style::active_word(&spans, sung);
    let key = (anim.index, row, active);
    if anim.word != Some(key) {
        anim.word = Some(key);
        anim.word_since = now;
    }
    let age = (now - anim.word_since) as f32;
    let sung_count = sung.floor() as usize;
    let soft = super::font::styled();
    let plain = pre.glyph_meshes(&info, Glyph::Gui);
    let shaded = if cfg.shadow && !soft { pre.glyph_meshes(&info, Glyph::GuiShadow) } else { plain.clone() };
    let mut batch = BATCH.with(|b| std::mem::take(&mut *b.borrow_mut()));
    batch.clear();
    let mut fx = FX.with(|f| std::mem::take(&mut *f.borrow_mut()));
    let hlc = hl(cfg);
    style::wave_table(cfg.style, secs, n, &mut fx.wave);
    let mut cols = style::RowColours::new(cfg.style, pal, cfg.text, hlc, &mut fx.hues);
    let mut x = at[0];
    for (j, c) in chars.iter().enumerate() {
        let cw = widths[j] * scale;
        if c.is_whitespace() {
            x += cw;
            continue;
        }
        let in_active = active.is_some_and(|a| j >= spans[a].0 && j < spans[a].1);
        let g = if in_active { style::pop(age) } else { 1.0 };
        let lift = if in_active { style::bounce(age) } else { 0.0 };
        let dy = (fx.wave[j] - lift) * scale;
        let (sung_c, unsung_c, glow_c) = cols.of(j, n, secs);
        let part = (sung - j as f32).clamp(0.0, 1.0);
        let colour = if part >= 1.0 {
            style::lighten(sung_c, style::shimmer(j, sung_count, secs))
        } else {
            style::lerp(unsung_c, sung_c, part)
        };
        let gs = scale * g;
        let gw = widths[j] * gs;
        let gx = x + cw / 2.0 - gw / 2.0;
        let gy = at[1] + dy + 4.0 * scale - 4.0 * gs;
        // The glow: one copy a quarter larger about the glyph's centre (about a font pixel round it), where four
        // offset copies were (the 0.1 ms frame budget).
        let glow = (part > 0.0).then(|| ([gx - gw * 0.125, gy - 8.0 * gs * 0.125], gs * 1.25, argb(glow_c, 0.45 * alpha * part)));
        batch.push(GItem { j, glow, at: [gx, gy], scale: gs, argb: argb(colour, alpha) });
        x += cw;
    }
    drop(cols);
    FX.with(|f| *f.borrow_mut() = fx);
    crate::span("gl.batch", || draw_batch(d, cfg, &batch, chars, &plain, &shaded, soft));
    BATCH.with(|b| *b.borrow_mut() = batch);
}

/// Collect the row's draws (soft shadows first, then each glyph's glow and glyph, as before) for the hook's one GUI
/// group; any without a mesh yet as plain scaled text.
fn draw_batch(d: &mut dyn DrawContext, cfg: &Cfg, items: &[GItem], chars: &[char], plain: &[Option<TextMeshRef>], shaded: &[Option<TextMeshRef>], soft: bool) {
    use super::defer::{Fallback, Prim};
    use super::meshes::Glyph;
    let clip = super::defer::clip();
    let main_kind = if cfg.shadow && !soft { Glyph::GuiShadow } else { Glyph::Gui };
    // A smooth font: the soft shadow as in `draw_line`, not the engine's whole-pixel one.
    if soft && cfg.shadow {
        for it in items {
            let Some(mesh) = shaded[it.j] else { continue };
            for (o, share) in SOFT_SHADOW {
                let dark = (((it.argb >> 24) as f32 * share) as u32) << 24;
                super::defer::push(Prim { mesh, at: it.at, scale: it.scale, shadow_off: Some(o), argb: dark, clip, fallback: None });
            }
        }
    }
    let mut count = 0u64;
    for it in items {
        let c = chars[it.j];
        if let Some((gat, gscale, gargb)) = it.glow {
            count += 1;
            match plain[it.j] {
                Some(mesh) => super::defer::push(Prim { mesh, at: gat, scale: gscale, shadow_off: None, argb: gargb, clip, fallback: Some(Fallback::Glyph { key: (c, Glyph::Gui), shadow: false }) }),
                None => {
                    let mut b = [0u8; 4];
                    d.text_scaled(c.encode_utf8(&mut b), gat, gscale, gargb, false);
                }
            }
        }
        count += 1;
        match shaded[it.j] {
            Some(mesh) => super::defer::push(Prim { mesh, at: it.at, scale: it.scale, shadow_off: None, argb: it.argb, clip, fallback: Some(Fallback::Glyph { key: (c, main_kind), shadow: cfg.shadow }) }),
            None => {
                let mut b = [0u8; 4];
                d.text_scaled(c.encode_utf8(&mut b), it.at, it.scale, it.argb, cfg.shadow);
            }
        }
    }
    crate::perf_count(count);
    if !super::defer::deferring() {
        super::defer::flush(d);
    }
}

// ---- Spec 09: the now-playing toast, the Card and Compact layouts ----

pub(super) const TOAST_W: f32 = 176.0;
pub(super) const TOAST_H: f32 = 40.0;
const TOAST_IN: f32 = 250.0;
const TOAST_STAY: f32 = 5000.0;

/// `text` cut with "…" to fit `max` px at `scale`, measured in the lyric font it is drawn in (2026-12-06: a card title
/// in the Sign font ran past the card's edge).
/// Strings made from a text, by (text, a, b): kept while they are asked for each frame (the strip and compact layouts
/// cut or prefix the same text every frame). Dropped when the font changes.
pub(super) fn memo_str(text: &str, a: u32, b: u32, make: impl FnOnce() -> String) -> Arc<str> {
    thread_local! {
        static STRS: RefCell<(u64, Vec<(String, u32, u32, Arc<str>)>)> = const { RefCell::new((0, Vec::new())) };
    }
    let epoch = FONT_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    STRS.with(|c| {
        let mut c = c.borrow_mut();
        if c.0 != epoch {
            *c = (epoch, Vec::new());
        }
        if let Some(e) = c.1.iter().find(|e| e.1 == a && e.2 == b && e.0 == text) {
            return e.3.clone();
        }
        let out: Arc<str> = Arc::from(make());
        if c.1.len() >= 64 {
            c.1.remove(0);
        }
        c.1.push((text.to_string(), a, b, out.clone()));
        out
    })
}

fn ellipsize(d: &dyn DrawContext, text: &str, scale: f32, max: f32) -> Arc<str> {
    memo_str(text, scale.to_bits(), max.to_bits(), || ellipsize_now(d, text, scale, max))
}

fn ellipsize_now(d: &dyn DrawContext, text: &str, scale: f32, max: f32) -> String {
    if line_width(d, text) * scale <= max {
        return text.to_string();
    }
    let mut t: String = text.to_string();
    while !t.is_empty() && line_width(d, &format!("{t}…")) * scale > max {
        t.pop();
    }
    format!("{}…", t.trim_end())
}

/// Text `width` px wide in a box `w` px wide at `[x, y]`, `h` tall: drawn as is when it fits, else scrolling right to
/// left in a loop (2026-12-06: "the title should be moving from right to left when not fit"), resting at its start
/// for a moment each round. `since` is how long it has been shown (ms); `draw` draws it with its left edge at an x.
pub fn marquee(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], width: f32, since: i64, draw: &mut dyn FnMut(&mut dyn DrawContext, f32)) {
    if width <= w {
        draw(d, x);
        return;
    }
    const REST_MS: f32 = 1800.0;
    const SPEED: f32 = 24.0;
    let gap = 28.0_f32.max(w * 0.25);
    let period = width + gap;
    let round = REST_MS + period / SPEED * 1000.0;
    let t = (since.max(0) as f32) % round;
    let off = ((t - REST_MS).max(0.0) * SPEED / 1000.0).round();
    let _ = super::defer::scissored(d, [x, y, w, h], &mut |d: &mut dyn DrawContext| {
        draw(d, x - off);
        if off > 0.0 {
            draw(d, x - off + period);
        }
    });
}

/// The album palette (or Vibrant) as three diagonal bands in a `size` square.
pub(super) fn swatch(d: &mut dyn DrawContext, x: f32, y: f32, size: f32, pal: &[u32; 3], alpha: f32) {
    let n = size as i32;
    let (b1, b2) = (2.0 * size / 3.0, 4.0 * size / 3.0);
    // Opaque: the last band fills the square and the first two are laid over it (a third fewer fills, the same
    // pixels). Fading: each band only where it shows.
    let opaque = alpha >= 0.999;
    // Opaque: the rows whose middle band runs the full width (the first rows) are one fill of that band's colour, and
    // the last band is laid only under the rows after them (same pixels: every later fill is opaque too).
    let full = if opaque { (0..n).take_while(|&row| (b2 - row as f32).clamp(0.0, size) >= size).count() as i32 } else { 0 };
    if opaque {
        if full > 0 {
            d.fill([x, y, size, full as f32], argb(pal[1], alpha));
        }
        if full < n {
            d.fill([x, y + full as f32, size, size - full as f32], argb(pal[2], alpha));
        }
    }
    for row in 0..n {
        let r = row as f32;
        let cut1 = (b1 - r).clamp(0.0, size);
        let cut2 = (b2 - r).clamp(0.0, size);
        if opaque {
            if cut2 > 0.0 && row >= full {
                d.fill([x, y + r, cut2, 1.0], argb(pal[1], alpha));
            }
            if cut1 > 0.0 {
                d.fill([x, y + r, cut1, 1.0], argb(pal[0], alpha));
            }
            continue;
        }
        if cut1 > 0.0 {
            d.fill([x, y + r, cut1, 1.0], argb(pal[0], alpha));
        }
        if cut2 > cut1 {
            d.fill([x + cut1, y + r, cut2 - cut1, 1.0], argb(pal[1], alpha));
        }
        if size > cut2 {
            d.fill([x + cut2, y + r, size - cut2, 1.0], argb(pal[2], alpha));
        }
    }
}

/// Five decorative equaliser bars (they follow the song time, not the audio: Sunrise gives mods no levels).
fn equaliser(d: &mut dyn DrawContext, x: f32, bottom: f32, h: f32, playing: bool, secs: f32, colour: u32, alpha: f32) {
    for i in 0..5 {
        let f = i as f32;
        let level = if playing { 0.3 + 0.7 * ((secs * (4.0 + f * 1.3) + f * 1.7).sin() * 0.5 + 0.5) } else { 0.15 };
        let bh = (h * level).max(1.0);
        d.fill([x + f * 3.0, bottom - bh, 2.0, bh], argb(colour, alpha));
    }
}

fn progress(snap: &Snap) -> Option<f32> {
    let dur = snap.song.as_ref()?.duration_ms;
    // Eased over a seek (`logic::motion::Bar`); the same value for every bar drawn in a frame.
    (dur > 0).then(|| super::bar_progress(snap.epoch, (snap.position as f32 / dur as f32).clamp(0.0, 1.0)))
}

pub(super) fn card_palette(cfg: &Cfg, snap: &Snap) -> [u32; 3] {
    match cfg.style {
        Style::Classic => [hl(cfg), style::lighten(hl(cfg), 0.3), style::darken(hl(cfg), 0.4)],
        _ => snap.palette.unwrap_or(style::VIBRANT),
    }
}

fn mmss(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The corner card's time and "by" strings, formatted again only when the second, the song, the party or play/pause
/// changes (not every frame).
fn card_text(snap: &Snap, song: &Arc<crate::engine::Song>) -> (Arc<str>, Arc<str>) {
    type Key = (usize, usize, i64, i64, bool);
    thread_local! {
        static CARD_TEXT: RefCell<Option<(Key, Arc<str>, Arc<str>)>> = const { RefCell::new(None) };
    }
    let key: Key = (Arc::as_ptr(song) as usize, snap.party.as_ref().map_or(0, |p| Arc::as_ptr(p) as usize), snap.position.max(0) / 1000, song.duration_ms.max(0) / 1000, snap.playing);
    CARD_TEXT.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((k, t, b)) = c.as_ref()
            && *k == key
        {
            return (t.clone(), b.clone());
        }
        let time = if song.duration_ms > 0 { format!("{} / {}", mmss(snap.position), mmss(song.duration_ms)) } else { mmss(snap.position) };
        let time = if snap.playing { time } else { format!("❚❚ {time}") };
        let by = match &snap.party {
            Some(p) if p.follows() => format!("{} · {}", super::tr("sunnylyrics.hud.party", "Party"), p.host),
            _ => song.artist.clone(),
        };
        let (t, b): (Arc<str>, Arc<str>) = (time.into(), by.into());
        *c = Some((key, t.clone(), b.clone()));
        (t, b)
    })
}

/// The now-playing card (2026-11-27 feedback): cover, title, artist and time in the top-right or top-left corner.
/// It slides in when a song starts and out 5 s later, or stays while music plays ("Keep the card shown"). Drawn even
/// when the lyrics are hidden.
pub fn draw_corner(host: &dyn ClientHost, d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap, gate: &Gate) {
    // Not over the lyrics panel (its cats and the card met in the 2026-11-27 test): the panel shows the song anyway.
    if cfg.corner == Corner::Off || !gate.visible() || host.mod_screen() == Some(super::settings::MOD_ID) {
        return;
    }
    let Some(song) = &snap.song else { return };
    let idle = super::idle(snap);
    let age = snap.song_age as f32;
    let shown = if cfg.corner_always && !idle {
        ease_out((age / TOAST_IN).min(1.0))
    } else if age > TOAST_STAY + 2.0 * TOAST_IN || (idle && age > TOAST_IN) {
        return;
    } else if age < TOAST_IN {
        ease_out(age / TOAST_IN)
    } else if age > TOAST_STAY + TOAST_IN {
        1.0 - ease_out((age - TOAST_STAY - TOAST_IN) / TOAST_IN)
    } else {
        1.0
    };
    let [gw, _] = d.size();
    let off = (TOAST_W + 8.0) * (1.0 - shown);
    let x = match cfg.corner {
        Corner::TopLeft => 6.0 - off,
        _ => gw - 6.0 - TOAST_W + off,
    }
    .round();
    let y = 6.0;
    let a = shown.clamp(0.0, 1.0);
    let pal = card_palette(cfg, snap);
    // Fully shown: the backdrop (and the swatch, with no cover) is one blit of the baked texture.
    let has_cover = super::art::ready(snap);
    let baked = theme::argb(0, a) >> 24 == 255 && crate::span("c.card", || super::card::draw(d, super::card::key(has_cover, &pal), [x, y]));
    if !baked {
        crate::span("c.card", || theme::card(d, [x, y, TOAST_W, TOAST_H], a));
    }
    let cover = [x + 4.0, y + 4.0, TOAST_H - 8.0, TOAST_H - 8.0];
    crate::span("c.cover", || {
        if (has_cover || !baked) && !super::art::draw(d, snap, cover, a) {
            swatch(d, cover[0], cover[1], cover[2], &pal, a);
        }
    });
    let text_x = x + TOAST_H;
    let text_w = TOAST_W - TOAST_H - 6.0;
    let since = snap.song_age;
    let tpre = pre_for(&*d, &song.title, true);
    marquee(d, [text_x, y + 4.0, text_w, 12.0], tpre.width, since, &mut |d, tx| draw_row_line(d, &tpre, [tx, y + 6.0], 1.0, argb(theme::TEXT, a)));
    let (time, by) = card_text(snap, song);
    let (tpre2, bpre) = (pre_for(&*d, &time, false), pre_for(&*d, &by, false));
    let tw = tpre2.width * 0.75;
    marquee(d, [text_x, y + 16.0, text_w, 9.0], bpre.width * 0.75, since, &mut |d, tx| draw_row_line(d, &bpre, [tx, y + 17.0], 0.75, argb(theme::TEXT2, a)));
    draw_row_line(d, &tpre2, [x + TOAST_W - 6.0 - tw, y + 26.0], 0.75, argb(theme::MUTED, a));
    let secs = snap.position as f32 / 1000.0;
    crate::span("c.eq", || equaliser(d, text_x, y + 32.0, 6.0, snap.playing, secs, theme::ACCENT_HI, a));
    if let Some(f) = progress(snap) {
        let bar = [x + TOAST_H, y + TOAST_H - 4.0, TOAST_W - TOAST_H - 6.0, 2.0];
        d.fill(bar, argb(theme::TEXT, 0.15 * a));
        d.fill([bar[0], bar[1], bar[2] * f, 2.0], argb(theme::ACCENT_HI, a));
    }
}

/// A dark glass card: soft-cornered fill and a light 1 px border (the launcher's look now: `theme::card`).
#[allow(dead_code)]
fn glass(d: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], alpha: f32) {
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], argb(0x0C0C12, alpha));
    let edge = argb(0xFFFFFF, 0.25 * alpha / 0.78_f32.max(0.01));
    d.fill([x + 1.0, y, w - 2.0, 1.0], edge);
    d.fill([x + 1.0, y + h - 1.0, w - 2.0, 1.0], edge);
    d.fill([x, y + 1.0, 1.0, h - 2.0], edge);
    d.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], edge);
}

/// Where a HUD block of `w × h` goes for the anchor setting.
fn place(cfg: &Cfg, gw: f32, gh: f32, w: f32, h: f32) -> (f32, f32) {
    let (x, y) = match cfg.anchor {
        Anchor::Top => ((gw - w) / 2.0, 6.0),
        Anchor::Hotbar => ((gw - w) / 2.0, gh - 62.0 - h),
        Anchor::Left => (6.0, (gh - h) / 2.0),
        Anchor::Right => (gw - 6.0 - w, (gh - h) / 2.0),
    };
    ((x + cfg.hud_x).round(), (y + cfg.hud_y).round())
}

/// The Card layout: header (swatch, title, artist), the lyric lines, a progress bar.
fn draw_card(d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap) {
    let Some(song) = &snap.song else { return };
    let [gw, gh] = d.size();
    let s = cfg.hud_scale;
    let w = (176.0 * s).clamp(160.0, gw * 0.8).round();
    let mut guard = BufGuard::take();
    let _ = rows_cached(&*d, cfg, snap, (w - 16.0) / 0.7, &mut guard.0);
    let rows = &guard.0[..];
    let idx = match &snap.status {
        Status::Ready(t) => t.line_at(snap.lyric_time),
        _ => None,
    };
    let body: f32 = rows.iter().map(|r| line_h() * r.scale).sum();
    let header = 26.0;
    let h = 6.0 + header + if rows.is_empty() { 0.0 } else { 4.0 + body } + 8.0;
    let (x, y) = place(cfg, gw, gh, w, h);
    let pal = card_palette(cfg, snap);
    let dim = if snap.playing { 1.0 } else { 0.7 };
    theme::card(d, [x, y, w, h], (cfg.bg_opacity / 0.88).clamp(0.8, 1.0));
    if !super::art::draw(d, snap, [x + 6.0, y + 6.0, 20.0, 20.0], 1.0) {
        swatch(d, x + 6.0, y + 6.0, 20.0, &pal, 1.0);
    }
    let tw = w - 32.0 - 24.0;
    let since = snap.song_age;
    let (tpre, apre) = (pre_for(&*d, &song.title, true), pre_for(&*d, &song.artist, false));
    marquee(d, [x + 31.0, y + 5.0, tw, 12.0], tpre.width, since, &mut |d, tx| draw_row_line(d, &tpre, [tx, y + 7.0], 1.0, argb(0xFFFFFF, dim)));
    marquee(d, [x + 31.0, y + 17.0, tw, 9.0], apre.width * 0.75, since, &mut |d, tx| draw_row_line(d, &apre, [tx, y + 18.0], 0.75, argb(0xB8B8C4, dim)));
    let secs = snap.lyric_time as f32 / 1000.0;
    equaliser(d, x + w - 20.0, y + 24.0, 14.0, snap.playing, secs, pal[0], dim);
    if !rows.is_empty() {
        let now = crate::platform::frame_ms();
        let mut anim = ANIM.lock().unwrap_or_else(|e| e.into_inner());
        if anim.epoch != snap.epoch || anim.index != idx {
            anim.epoch = snap.epoch;
            anim.index = idx;
            anim.changed_at = now;
        }
        let p = if cfg.reduce_motion { 1.0 } else { ease_out((now - anim.changed_at) as f32 / SLIDE_MS) };
        let fade_in = 0.35 + 0.65 * p;
        let top = y + 6.0 + header + 4.0;
        let clip = [x + 1.0, top - 1.0, w - 2.0, body + 2.0];
        let _ = super::defer::scissored(d, clip, &mut |d: &mut dyn DrawContext| {
            draw_rows(d, cfg, &pal, rows, x + w / 2.0, top, fade_in, 1.0, secs, now, &mut anim);
        });
    }
    d.fill([x + 1.0, y + h - 3.0, w - 2.0, 2.0], argb(0xFFFFFF, 0.15));
    if let Some(f) = progress(snap) {
        d.fill([x + 1.0, y + h - 3.0, (w - 2.0) * f, 2.0], argb(pal[0], 1.0));
    }
}

/// The Compact layout: one line on a thin bar with a 1 px progress line.
/// Karaoke strip (2026-12-05 feedback): a band across the whole screen, at the top or above the hotbar, with the
/// current line big and filling as it is sung, and the next line small under it.
fn draw_strip(d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap) {
    let Status::Ready(t) = &snap.status else { return };
    let Some(i) = t.line_at(snap.lyric_time) else { return };
    let [gw, gh] = d.size();
    let (big, small) = (cfg.hud_scale * 1.4, cfg.hud_scale * 0.85);
    let line = &t.lines[i];
    let text = ellipsize(&*d, if line.text.is_empty() { "♪" } else { &line.text }, big, gw - 24.0);
    let next = t.lines.get(i + 1).map(|n| ellipsize(&*d, &n.text, small, gw - 24.0)).filter(|n| !n.is_empty());
    let tpre = pre_for(&*d, &text, cfg.shadow);
    let h = line_h() * big + line_h() * small + 12.0;
    let y = match cfg.anchor {
        Anchor::Top => 4.0,
        _ => gh - 62.0 - h,
    } + cfg.hud_y;
    let pal = card_palette(cfg, snap);
    let accent = if cfg.style.animated() { pal[0] } else { hl(cfg) };
    let dim = if snap.playing { 1.0 } else { 0.6 };
    if cfg.bg_opacity > 0.0 {
        d.fill([0.0, y, gw, h], argb(0x000000, cfg.bg_opacity));
        d.fill([0.0, y, gw, 1.0], argb(accent, 0.6 * dim));
    }
    let tw = tpre.width * big;
    let tx = (gw - tw) / 2.0 + cfg.hud_x;
    let ty = y + 4.0;
    draw_row_line(d, &tpre, [tx, ty], big, argb(cfg.text, dim));
    if !t.estimated && !line.text.is_empty() {
        let f = karaoke::fill(line, t.lines.get(i + 1).map(|n| n.time_ms), snap.word_time);
        if f > 0.0 {
            let sung_w = tw * f + 0.5;
            let clip = if tpre.rtl { [tx + tw - sung_w, y, sung_w, h] } else { [tx, y, sung_w, h] };
            let _ = super::defer::scissored(d, clip, &mut |d: &mut dyn DrawContext| draw_row_line(d, &tpre, [tx, ty], big, argb(accent, dim)));
        }
    }
    if let Some(next) = &next {
        let npre = pre_for(&*d, next, cfg.shadow);
        let nw = npre.width * small;
        draw_row_line(d, &npre, [(gw - nw) / 2.0 + cfg.hud_x, ty + line_h() * big + 3.0], small, argb(cfg.text, 0.55 * dim));
    }
    if let Some(f) = progress(snap) {
        d.fill([0.0, y + h - 1.0, gw * f, 1.0], argb(accent, 0.8 * dim));
    }
}

fn draw_compact(d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap) {
    let Some(song) = &snap.song else { return };
    let [gw, gh] = d.size();
    let s = cfg.hud_scale * 0.9;
    let (text, fill) = match &snap.status {
        Status::Ready(t) => match t.line_at(snap.lyric_time).map(|i| (i, &t.lines[i])) {
            Some((i, l)) if !l.text.is_empty() => {
                let next = t.lines.get(i + 1).map(|n| n.time_ms);
                (l.text.clone(), if t.estimated { None } else { Some(karaoke::fill(l, next, snap.word_time)) })
            }
            _ => ("♪".to_string(), None),
        },
        _ if song.artist.is_empty() => (song.title.clone(), None),
        _ => (format!("{} — {}", song.title, song.artist), None),
    };
    let text = ellipsize(&*d, &text, s, gw * 0.7);
    let prefix = "♪ ";
    let full = memo_str(&text, u32::MAX, 0, || format!("{prefix}{text}"));
    let fpre = pre_for(&*d, &full, cfg.shadow);
    let tw = fpre.width * s;
    let (w, h) = (tw + 12.0, line_h() * s + 5.0);
    let (x, y) = place(cfg, gw, gh, w, h);
    let pal = card_palette(cfg, snap);
    let dim = if snap.playing { 1.0 } else { 0.6 };
    if cfg.bg_opacity > 0.0 {
        d.fill([x, y, w, h], argb(0x000000, cfg.bg_opacity));
    }
    let ty = y + 3.0;
    draw_row_line(d, &fpre, [x + 6.0, ty], s, argb(cfg.text, dim));
    if let Some(f) = fill
        && f > 0.0
    {
        let pw = pre_for(&*d, prefix, cfg.shadow).width * s;
        let sung_w = (tw - pw) * f + 0.5;
        // Right to left: the game puts the "♪ " prefix at the right end and the line runs leftwards from it.
        let clip = if crate::logic::style::rtl(&text) { [x + 6.0 + tw - pw - sung_w, y, sung_w, h] } else { [x + 6.0 + pw, y, sung_w, h] };
        let colour = argb(if cfg.style.animated() { pal[0] } else { hl(cfg) }, dim);
        let _ = super::defer::scissored(d, clip, &mut |d: &mut dyn DrawContext| draw_row_line(d, &fpre, [x + 6.0, ty], s, colour));
    }
    if let Some(f) = progress(snap) {
        d.fill([x, y + h - 1.0, w * f, 1.0], argb(pal[0], 0.9 * dim));
    }
}

// ---- The settings preview (2026-12-06) ---------------------------------------------------------------------------

static PREVIEW_ANIM: Mutex<Anim> = Mutex::new(Anim { word: None, word_since: 0, epoch: u64::MAX, index: None, changed_at: 0, slide: false, width: 0.0 });

/// How long each sample line plays in the preview.
const PREVIEW_LINE_MS: i64 = 3200;

/// The settings panel's preview in `rect`: three sample lines (our own) looping in the current style, colours, layout
/// and effects, over a little sky. `world`: show it as world lyrics (the World tab: glow, backdrop, colours from the
/// surroundings) instead of the HUD layout.
pub fn draw_preview(d: &mut dyn DrawContext, cfg: &Cfg, snap: &Snap, [x, y, w, h]: [f32; 4], world: bool) {
    let now = crate::platform::now_ms();
    let lines = [
        super::tr("sunnylyrics.preview.line1", "Here comes the morning sun"),
        super::tr("sunnylyrics.preview.line2", "Every word lights up in time"),
        super::tr("sunnylyrics.preview.line3", "Sing along, the sky is gold"),
    ];
    let n = now.div_euclid(PREVIEW_LINE_MS);
    let i = n.rem_euclid(3) as usize;
    let since = now.rem_euclid(PREVIEW_LINE_MS) as f32;
    let fill = (since / (PREVIEW_LINE_MS as f32 * 0.8)).clamp(0.0, 1.0);
    // A little game view: sky over a strip of grass.
    d.fill_gradient([x, y, w, h - 5.0], argb(0x6E9BE8, 1.0), argb(0xA8C6F5, 1.0));
    d.fill([x, y + h - 5.0, w, 2.0], argb(0x5D9B34, 1.0));
    d.fill([x, y + h - 3.0, w, 3.0], argb(0x79553A, 1.0));
    let mut c = cfg.clone();
    let around = if cfg.world_ambient { super::ambient::colour() } else { None };
    if let Some(a) = around {
        c.highlight = a;
    }
    let pal = match around {
        Some(a) => crate::logic::ambient::palette(a),
        None => palette(cfg, snap),
    };
    let layout = if world { Layout::Floating } else { cfg.layout };
    let around_rows = cfg.prev_next && cfg.lines_shown > 1 && layout != Layout::Compact;
    // The song's own lines when it has synced lyrics (as the HUD would show them now); else the samples.
    let real = match &snap.status {
        Status::Ready(_) => rows(&*d, cfg, snap, w / 0.7).map(|r| r.0).filter(|r| r.iter().any(|row| row.fill.is_some())),
        _ => None,
    };
    let real_song = real.is_some();
    let mut rows = match real {
        Some(mut r) => {
            // The world and the Compact layout show only the current line.
            if world || layout == Layout::Compact || !around_rows {
                r.retain(|row| row.fill.is_some());
            }
            // One row above and one below the current line (a long line around it wraps to more rows, which ran over
            // the top of the box: PC shot 2026-12-06 10.01.21).
            if let (Some(a), Some(b)) = (r.iter().position(|row| row.fill.is_some()), r.iter().rposition(|row| row.fill.is_some())) {
                r.truncate(b + 2);
                r.drain(..a.saturating_sub(1));
            }
            let base = cfg.hud_scale.max(0.1);
            for row in &mut r {
                row.scale /= base;
            }
            r
        }
        None => {
            let mut r = Vec::new();
            if around_rows && layout != Layout::Strip {
                r.push(mk_row(&*d, cfg, &lines[(i + 2) % 3], 0.75, cfg.text, 0.55, None));
            }
            r.push(mk_row(&*d, cfg, &lines[i], 1.0, cfg.text, 1.0, Some(fill)));
            if around_rows {
                r.push(mk_row(&*d, cfg, &lines[(i + 1) % 3], 0.75, cfg.text, 0.55, None));
            }
            r
        }
    };
    // Fit the rows in the box: the widest at most the box's width, all of them within its height.
    let big = if layout == Layout::Strip { 1.25 } else { 1.0 };
    let widest = rows.iter().map(|r| line_width(&*d, &r.text) * r.scale).fold(0.0f32, f32::max).max(1.0);
    let tall: f32 = rows.iter().map(|r| line_h() * r.scale).sum::<f32>().max(1.0);
    // The "Preview" tag takes the box's top 9 px.
    let s = (big * cfg.hud_scale.clamp(0.75, 1.5)).min((w - 20.0) / widest).min((h - 20.0) / tall);
    for row in &mut rows {
        row.scale *= s;
    }
    c.hud_scale = rows.iter().find(|r| r.fill.is_some()).map_or(s, |r| r.scale);
    let block_h: f32 = rows.iter().map(|r| line_h() * r.scale).sum();
    let block_w = rows.iter().map(|r| line_width(&*d, &r.text) * r.scale).fold(0.0f32, f32::max);
    let cx = x + w / 2.0;
    let top = y + 9.0 + ((h - 14.0 - block_h) / 2.0).floor();
    let (pw, ph) = (block_w + 12.0, block_h + 6.0);
    let x0 = cx - pw / 2.0;
    match layout {
        Layout::Floating if world && cfg.world_backdrop => d.fill([x0, top - 3.0, pw, ph], argb(0x000000, 0.45)),
        Layout::Floating => {}
        Layout::Card => {
            theme::card(d, [x0 - 4.0, top - 4.0, pw + 8.0, ph + 6.0], 1.0);
            d.fill([x0, top + block_h + 2.0, pw, 1.0], argb(0xFFFFFF, 0.2));
            let done = if real_song { progress(snap).unwrap_or(0.0) } else { (n.rem_euclid(3) as f32 + fill) / 3.0 };
            d.fill([x0, top + block_h + 2.0, pw * done, 1.0], argb(if c.style.animated() { pal[0] } else { c.highlight }, 1.0));
        }
        Layout::Strip => d.fill([x, top - 3.0, w, ph], argb(0x000000, cfg.bg_opacity.max(0.35))),
        _ if cfg.bg_opacity > 0.0 => {
            let bg = argb(0x000000, cfg.bg_opacity);
            d.fill([x0 + 1.0, top - 3.0, pw - 2.0, ph], bg);
            d.fill([x0, top - 2.0, 1.0, ph - 2.0], bg);
            d.fill([x0 + pw - 1.0, top - 2.0, 1.0, ph - 2.0], bg);
        }
        _ => {}
    }
    // World lyrics glow: a soft halo in the line's colour behind the current line.
    if world && cfg.glow > 0 {
        let (a, reach) = if cfg.glow >= 2 { (0.32, 2.0) } else { (0.18, 1.0) };
        let tint = if c.style.animated() { pal[0] } else { c.highlight };
        let mut ry = top;
        for r in &rows {
            if r.fill.is_some() {
                let cy = ry + (line_h() * r.scale - 8.0 * r.scale) / 2.0;
                let gx = cx - line_width(&*d, &r.text) * r.scale / 2.0;
                for [ox, oy] in [[-reach, 0.0], [reach, 0.0], [0.0, -reach], [0.0, reach]] {
                    draw_line(d, &r.text, [gx + ox, cy + oy], r.scale, argb(tint, a), false);
                }
            }
            ry += line_h() * r.scale;
        }
    }
    let p = if real_song { 1.0 } else { ease_out(since / SLIDE_MS) };
    let grow = if c.style.animated() { 0.92 + 0.08 * p } else { 1.0 };
    let mut anim = PREVIEW_ANIM.lock().unwrap_or_else(|e| e.into_inner());
    draw_rows(d, &c, &pal, &rows, cx, top, 0.35 + 0.65 * p, grow, now as f32 / 1000.0, now, &mut anim);
    // Sparkles in the world (a few twinkling dots round the line).
    if world && cfg.sparkles {
        for k in 0..6 {
            let t = now as f32 / 1000.0 + k as f32 * 1.7;
            let a = (t * 2.3).sin().max(0.0);
            let sx = x + w * (0.12 + 0.76 * ((k as f32 * 0.37 + t * 0.03).fract()));
            let sy = y + 4.0 + (h - 14.0) * ((k as f32 * 0.61).fract());
            d.fill([sx, sy, 1.0, 1.0], argb(0xFFFFFF, a * 0.9));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cached rows' per-frame fill is the formula `track_rows` used to compute inline.
    #[test]
    fn cached_fill_matches_the_old_formula() {
        for (fill, rows) in [(0.0f32, vec![(10usize, 0usize)]), (0.37, vec![(10, 0), (6, 10)]), (0.8, vec![(12, 0), (9, 12)]), (1.0, vec![(5, 0)])] {
            let total: usize = rows.iter().map(|r| r.0).sum::<usize>().max(1);
            for (k, &(len, before)) in rows.iter().enumerate() {
                // A first row may carry a "❚❚ " prefix of 3 chars.
                for prefix in [0usize, 3] {
                    let prefix = if k == 0 { prefix } else { 0 };
                    let text_chars = len + prefix;
                    let row_fill = ((fill * total as f32 - before as f32) / len.max(1) as f32).clamp(0.0, 1.0);
                    let old = if prefix > 0 { (prefix as f32 + row_fill * len as f32) / text_chars as f32 } else { row_fill };
                    let new = cur_fill(fill, total, &FillRow { at: k, len, before, text_chars });
                    assert_eq!(old, new);
                }
            }
        }
    }

    /// The row buffer keeps its capacity from frame to frame (no allocation on a cache hit).
    #[test]
    fn row_buffer_keeps_capacity() {
        {
            let mut g = BufGuard::take();
            g.0.reserve(16);
        }
        let g = BufGuard::take();
        assert!(g.0.capacity() >= 16 && g.0.is_empty());
    }

    /// The same key means the same rows; any setting that changes a row changes the key.
    #[test]
    fn rows_key_equality() {
        let k = RowsKey { track: 1, epoch: 2, idx: Some(3), font: 0, styled: false, scale: 1.0f32.to_bits(), width: 320.0f32.to_bits(), text: 0xFFFFFF, shadow: true, playing: true, lines_shown: 3, prev_next: true };
        assert!(k == k.clone());
        for other in [
            RowsKey { idx: Some(4), ..k.clone() },
            RowsKey { epoch: 9, ..k.clone() },
            RowsKey { font: 1, ..k.clone() },
            RowsKey { playing: false, ..k.clone() },
            RowsKey { scale: 1.5f32.to_bits(), ..k.clone() },
            RowsKey { width: 400.0f32.to_bits(), ..k.clone() },
            RowsKey { shadow: false, ..k.clone() },
            RowsKey { lines_shown: 5, ..k.clone() },
        ] {
            assert!(k != other);
        }
    }

    /// A string made from a text is made once and handed out again as the same allocation.
    #[test]
    fn memo_str_hits_share_one_allocation() {
        let mut made = 0;
        let a = memo_str("some title", 7, 9, || {
            made += 1;
            "some title…".to_string()
        });
        let b = memo_str("some title", 7, 9, || unreachable!());
        assert!(Arc::ptr_eq(&a, &b) && made == 1);
        let c = memo_str("some title", 8, 9, || "other".to_string());
        assert_eq!(&*c, "other");
    }

    /// Records fills so the swatch's pixels can be compared.
    #[derive(Default)]
    struct Fills(Vec<([f32; 4], u32)>);

    impl DrawContext for Fills {
        fn fill(&mut self, rect: [f32; 4], argb: u32) {
            self.0.push((rect, argb));
        }
    }

    /// Paint fills in order on a grid of `scale`x pixels (a pixel is set when its centre is inside the rect).
    fn paint(fills: &[([f32; 4], u32)], size: usize, scale: f32) -> Vec<u32> {
        let n = (size as f32 * scale) as usize;
        let mut g = vec![0u32; n * n];
        for &(r, c) in fills {
            for py in 0..n {
                for px in 0..n {
                    let (cx, cy) = ((px as f32 + 0.5) / scale, (py as f32 + 0.5) / scale);
                    if cx >= r[0] && cx < r[0] + r[2] && cy >= r[1] && cy < r[1] + r[3] {
                        g[py * n + px] = c;
                    }
                }
            }
        }
        g
    }

    /// The opaque swatch with its first rows merged lays down the same pixels as one fill a row (at GUI scales 1 to 4).
    #[test]
    fn swatch_merge_keeps_the_pixels() {
        let pal = [0xFF4FA3, 0xFFD54A, 0x3366CC];
        for size in [20.0f32, 32.0] {
            let mut new = Fills::default();
            swatch(&mut new, 0.0, 0.0, size, &pal, 1.0);
            // The old drawing: the whole square, then a band per row.
            let mut old = Fills::default();
            let (b1, b2) = (2.0 * size / 3.0, 4.0 * size / 3.0);
            old.0.push(([0.0, 0.0, size, size], argb(pal[2], 1.0)));
            for row in 0..size as i32 {
                let r = row as f32;
                let (cut1, cut2) = ((b1 - r).clamp(0.0, size), (b2 - r).clamp(0.0, size));
                if cut2 > 0.0 {
                    old.0.push(([0.0, r, cut2, 1.0], argb(pal[1], 1.0)));
                }
                if cut1 > 0.0 {
                    old.0.push(([0.0, r, cut1, 1.0], argb(pal[0], 1.0)));
                }
            }
            for scale in [1.0f32, 2.0, 3.0, 4.0] {
                assert_eq!(paint(&new.0, size as usize, scale), paint(&old.0, size as usize, scale), "size {size} scale {scale}");
            }
            assert!(new.0.len() < old.0.len());
        }
    }
}
