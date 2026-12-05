//! Lyrics out in the world (spec 02 "In the world"): each line floats where it was sung, then rises and fades; or,
//! in Follow mode, the current line hangs in front of the player, easing after the view.

use super::settings::{Cfg, Where};
use crate::engine::{Snap, Status};
use crate::sunrise::*;
use std::sync::Mutex;

const MAX_LABELS: usize = 4;
const FADE_MS: f32 = 4000.0;
const RISE_PER_S: f64 = 0.25;
const ROW_GAP: f64 = 0.27;
const SPLIT_AT: usize = 40;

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
}

struct World {
    epoch: u64,
    index: Option<usize>,
    labels: Vec<Label>,
    last_frame: i64,
    yaw: Option<f32>,
    /// The sung word (line, row, word) and since when (wall ms), for its bob.
    word: Option<(Option<usize>, usize, Option<usize>)>,
    word_since: i64,
}

static WORLD: Mutex<World> = Mutex::new(World { epoch: u64::MAX, index: None, labels: Vec::new(), last_frame: 0, yaw: None, word: None, word_since: 0 });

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

fn ahead(eye: [f64; 3], yaw_deg: f32, cfg: &Cfg) -> [f64; 3] {
    let yaw = (yaw_deg as f64).to_radians();
    // Glide lead (spec 09): flying fast, lines sit where you're going.
    let lead = glide_lead();
    [eye[0] - yaw.sin() * cfg.world_distance + lead[0], eye[1] + cfg.world_height - 0.5 + lead[1], eye[2] + yaw.cos() * cfg.world_distance + lead[2]]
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
fn mesh_tag(d: &mut dyn WorldDrawContext, at: [f64; 3], right: [f64; 3], text: &str, centre: bool, see_through: bool, backdrop: bool, argb: u32) -> bool {
    const S: f32 = 0.025;
    let key = format!("n{}{}{}|{text}", centre as u8, see_through as u8, backdrop as u8);
    let width = |d: &dyn WorldDrawContext| if centre { d.text_width(&Text::literal(text)) } else { 0.0 };
    let options = || {
        let mut o = crate::sunrise::WorldTextOptions::default().with_glowing().with_at([-width(&*d) / 2.0, 0.0]);
        o.see_through = see_through;
        o.background = if backdrop { 0x3F00_0000 } else { 0 };
        o
    };
    let Some(mesh) = super::meshes::get(&key, || Text::literal(text), options) else { return false };
    let (rx, rz) = (right[0] as f32, right[2] as f32);
    let pose = [rx * S, 0.0, -rz * S, 0.0, 0.0, -S, 0.0, 0.0, rz * S, 0.0, rx * S, 0.0];
    crate::perf_count(1);
    if d.draw_text_mesh(mesh, [at[0], at[1] + 0.5, at[2]], pose, argb).is_ok() {
        return true;
    }
    super::meshes::forget(&key);
    false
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
    if !visible || cfg.show == Where::Hud {
        return;
    }
    let eye = view.camera_entity_eye.unwrap_or(view.camera.position);
    let cam_yaw = view.camera.yaw;
    // Follow mode: the yaw eases after the view (0.15 a frame, the short way round).
    let yaw = match w.yaw {
        Some(y) => {
            let diff = ((cam_yaw - y + 540.0).rem_euclid(360.0)) - 180.0;
            y + diff * 0.15
        }
        None => cam_yaw,
    };
    w.yaw = Some(yaw);

    let Status::Ready(track) = &snap.status else {
        w.labels.clear();
        return;
    };
    let idx = track.line_at(snap.lyric_time);
    if idx != w.index {
        w.index = idx;
        for l in &mut w.labels {
            l.current = false;
        }
        if let Some(i) = idx
            && !track.lines[i].text.is_empty()
        {
            let at = ahead(eye, cam_yaw, cfg);
            let rows = split(&track.lines[i].text);
            // The older lines move up by the new line's height, so they stack above it instead of under it.
            let room = rows.len() as f64 * ROW_GAP + 0.08;
            for l in &mut w.labels {
                l.lift_to += room;
            }
            w.labels.push(Label { rows, at, age: 0.0, current: true, lift: 0.0, lift_to: 0.0 });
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
    }
    w.labels.retain(|l| l.current || l.age < FADE_MS);
    while w.labels.len() > MAX_LABELS {
        w.labels.remove(0);
    }
    // Styles (spec 06): glyph colours, words that move on their own, drift, tilt.
    let animated = cfg.style.animated();
    let pal = super::hud::palette(cfg, snap);
    let secs = snap.lyric_time as f64 / 1000.0;
    let tau = std::f64::consts::TAU;
    let yaw_r = (view.camera.yaw as f64).to_radians();
    let right = [-yaw_r.cos(), 0.0, -yaw_r.sin()];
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
        let (pos, base_rgb, alpha) = if l.current {
            let pos = if cfg.follow { ahead(eye, yaw, cfg) } else { l.at };
            (pos, cfg.highlight, 255u8)
        } else {
            if cfg.follow {
                continue;
            }
            let k = (l.age / FADE_MS).clamp(0.0, 1.0);
            let rise = RISE_PER_S * l.age as f64 / 1000.0;
            ([l.at[0], l.at[1] + rise + l.lift, l.at[2]], cfg.text, (200.0 * (1.0 - k) + 26.0 * k) as u8)
        };
        // Drift: a slow sway and bob of the whole line.
        let pos = if animated {
            let sway = 0.06 * (secs * tau / 5.1).sin();
            let bob = 0.04 * (secs * tau / 3.7).sin();
            [pos[0] + right[0] * sway, pos[1] + bob, pos[2] + right[2] * sway]
        } else {
            pos
        };
        if l.current {
            active_pos = Some(pos);
        }
        let n = l.rows.len();
        let mut char_base = 0usize;
        for (r, row) in l.rows.iter().enumerate() {
            let y = pos[1] + (n - 1 - r) as f64 * ROW_GAP;
            // Styled modes never get the name-tag box (one box per word looked bad); Classic follows the setting.
            let opts = NameTagOptions::new(l.current && cfg.see_through, cfg.world_backdrop && !animated, 0xFF).with_faded_alpha(alpha).with_exact_light();
            let (st, bg) = (l.current && cfg.see_through, cfg.world_backdrop && !animated);
            if !animated {
                if !mesh_tag(d, [pos[0], y, pos[2]], right, row, true, st, bg, argb(base_rgb, alpha)) {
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
                    for (k, &(s0, s1)) in spans.iter().enumerate() {
                        let before: f32 = widths[..s0].iter().sum();
                        let ww: f32 = widths[s0..s1].iter().sum();
                        let u = side * ((before + ww / 2.0 - row_w / 2.0) * 0.025) as f64;
                        let lift = if active == Some(k) { 0.08 * crate::logic::style::bounce(age) as f64 / 3.0 } else { 0.0 };
                        let at = [pos[0] + right[0] * u, y + u * tilt + lift, pos[2] + right[2] * u];
                        // A word in a shaping script or with marks is one span (the game shapes within a span's run),
                        // coloured as its middle; others colour glyph by glyph.
                        // From meshes: a whole word (shaping scripts, right-to-left rows) in its middle colour, other
                        // words glyph by glyph from the word's left end, each glyph's mesh shared by every line.
                        let word: String = row_chars[s0..s1].iter().collect();
                        let drawn = if whole || side < 0.0 {
                            mesh_tag(d, at, right, &word, true, st, false, argb(colour_of((s0 + s1) / 2), alpha))
                        } else {
                            let mut x = -(ww as f64) / 2.0;
                            for j in s0..s1 {
                                let (c, w) = (row_chars[j].to_string(), widths[j] as f64);
                                let g = [at[0] + right[0] * x * 0.025, at[1], at[2] + right[2] * x * 0.025];
                                if !mesh_tag(d, g, right, &c, false, st, false, argb(colour_of(j), alpha)) {
                                    // Not made yet: this glyph as a name tag, centred where its mesh will be.
                                    let mid = [g[0] + right[0] * w * 0.0125, g[1], g[2] + right[2] * w * 0.0125];
                                    let _ = d.name_tag(mid, &styled(&c, colour_of(j)), opts);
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
                // Widths unknown yet (no HUD frame): the whole row, coloured glyph by glyph.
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
}
