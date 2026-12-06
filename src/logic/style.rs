//! Colour and motion styles (spec 06): palettes, the flowing gradient, rainbow hues, the active word's pop, the wave
//! and shimmer, and album-art colours. Pure functions; the HUD and world code draw with them.

use super::ease_out;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Classic,
    Vibrant,
    Rainbow,
    Album,
    /// Lines placed around the scene (spec 07), the default.
    Scene,
}

impl Style {
    pub fn from_index(i: u32) -> Self {
        match i {
            0 => Style::Classic,
            2 => Style::Rainbow,
            1 => Style::Vibrant,
            3 => Style::Album,
            _ => Style::Scene,
        }
    }

    pub fn index(self) -> u32 {
        match self {
            Style::Classic => 0,
            Style::Vibrant => 1,
            Style::Rainbow => 2,
            Style::Album => 3,
            Style::Scene => 4,
        }
    }

    pub fn animated(self) -> bool {
        self != Style::Classic
    }

    /// Wave amplitude in GUI px at size 1.
    pub fn wave(self) -> f32 {
        match self {
            Style::Classic => 0.0,
            Style::Rainbow => 1.3,
            _ => 0.8,
        }
    }
}

pub const VIBRANT: [u32; 3] = [0xFFD54A, 0xFF7A59, 0xFF4FA3];
/// The Scene style's line colours (spec 07), in order.
pub const SCENE: [u32; 5] = [0xFFE45C, 0xFFB347, 0xF5B8FF, 0xFFD6E8, 0x9FE8FF];

/// Scale a colour's brightness by `k`.
pub fn darken(c: u32, k: f32) -> u32 {
    lerp(0x000000, c, k.clamp(0.0, 1.0))
}

/// Word-wrap at `width` chars into at most `max_rows` rows, cutting the rest with "…" (spec 07 "Rows").
pub fn wrap_chars(text: &str, width: usize, max_rows: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let mut cur = String::new();
    for (word, spaced) in pieces(text, |w| w.chars().count() <= width) {
        let len = cur.chars().count();
        let gap = usize::from(spaced && len > 0);
        if len > 0 && len + gap + word.chars().count() > width {
            rows.push(std::mem::take(&mut cur));
        } else if gap == 1 {
            cur.push(' ');
        }
        cur.push_str(&word);
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    if rows.len() > max_rows {
        let rest = rows[max_rows - 1..].join(" ");
        rows.truncate(max_rows - 1);
        let mut last: String = rest.chars().take(width.saturating_sub(1)).collect();
        last = last.trim_end().to_string();
        last.push('…');
        rows.push(last);
    }
    rows
}

/// How long the letters take to appear (spec 07 "Reveal").
pub fn reveal_ms(letters: usize, line_ms: i64) -> f32 {
    (45.0 * letters as f32).min(0.6 * line_ms.max(1) as f32).min(1200.0).max(1.0)
}

// ---- Colour ----------------------------------------------------------------------------------------------------------

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

fn pack(c: [f32; 3]) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) << 16 | b(c[1]) << 8 | b(c[2])
}

pub fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let (x, y) = (rgb(a), rgb(b));
    pack([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t])
}

/// Move `c` toward white by `t`.
pub fn lighten(c: u32, t: f32) -> u32 {
    lerp(c, 0xFFFFFF, t.clamp(0.0, 1.0))
}

pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    pack(match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    })
}

pub fn to_hsv(c: u32) -> (f32, f32, f32) {
    let [r, g, b] = rgb(c);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

/// A cyclic gradient through the palette's three stops at position `t` (0..1).
pub fn gradient(p: &[u32; 3], t: f32) -> u32 {
    let t = t.rem_euclid(1.0) * 3.0;
    let i = (t.floor() as usize).min(2);
    lerp(p[i], p[(i + 1) % 3], t - i as f32)
}

/// The colours of glyph `i` of `n` at `secs`: (sung colour, unsung colour, glow colour).
pub fn glyph_colours(style: Style, p: &[u32; 3], i: usize, n: usize, secs: f32, text: u32, highlight: u32) -> (u32, u32, u32) {
    match style {
        Style::Classic => (highlight, text, highlight),
        Style::Rainbow => {
            let h = 0.045 * i as f32 + 0.22 * secs;
            (hsv(h, 1.0, 1.0), hsv(h, 0.35, 1.0), hsv(h, 1.0, 1.0))
        }
        Style::Vibrant | Style::Album | Style::Scene => {
            let c = gradient(p, i as f32 / n.max(12) as f32 + 0.18 * secs);
            (c, lerp(text, 0x000000, 0.15), c)
        }
    }
}

/// `gradient` with the three stops unpacked once (a row asks for it once per glyph): the same arithmetic, so the same
/// colours.
pub struct Gradient {
    from: [[f32; 3]; 3],
    delta: [[f32; 3]; 3],
}

impl Gradient {
    pub fn new(p: &[u32; 3]) -> Gradient {
        let c = [rgb(p[0]), rgb(p[1]), rgb(p[2])];
        let mut delta = [[0.0; 3]; 3];
        for i in 0..3 {
            for k in 0..3 {
                delta[i][k] = c[(i + 1) % 3][k] - c[i][k];
            }
        }
        Gradient { from: c, delta }
    }

    pub fn at(&self, t: f32) -> u32 {
        let t = t.rem_euclid(1.0) * 3.0;
        let i = (t.floor() as usize).min(2);
        let f = t - i as f32;
        let (a, d) = (&self.from[i], &self.delta[i]);
        pack([a[0] + d[0] * f, a[1] + d[1] * f, a[2] + d[2] * f])
    }
}

/// Rainbow's per-glyph hues at one `secs`: (sung, unsung) of glyph `i`, worked out once and kept while `secs` stays
/// (the HUD row and a world row of the same frame share them).
#[derive(Default)]
pub struct Hues {
    secs_bits: u32,
    v: Vec<(u32, u32)>,
}

impl Hues {
    pub fn get(&mut self, secs: f32, i: usize) -> (u32, u32) {
        if self.secs_bits != secs.to_bits() {
            self.secs_bits = secs.to_bits();
            self.v.clear();
        }
        while self.v.len() <= i {
            let h = 0.045 * self.v.len() as f32 + 0.22 * secs;
            self.v.push((hsv(h, 1.0, 1.0), hsv(h, 0.35, 1.0)));
        }
        self.v[i]
    }
}

/// `glyph_colours` for a row, with the per-row parts (the gradient, the unsung colour of the gradient styles) and
/// Rainbow's hues prepared once. Same colours.
pub struct RowColours<'a> {
    pub style: Style,
    pub grad: Gradient,
    pub dark: u32,
    pub highlight: u32,
    pub text: u32,
    pub hues: &'a mut Hues,
}

impl RowColours<'_> {
    pub fn new<'a>(style: Style, p: &[u32; 3], text: u32, highlight: u32, hues: &'a mut Hues) -> RowColours<'a> {
        RowColours { style, grad: Gradient::new(p), dark: lerp(text, 0x000000, 0.15), highlight, text, hues }
    }

    pub fn of(&mut self, i: usize, n: usize, secs: f32) -> (u32, u32, u32) {
        match self.style {
            Style::Classic => (self.highlight, self.text, self.highlight),
            Style::Rainbow => {
                let (sung, unsung) = self.hues.get(secs, i);
                (sung, unsung, sung)
            }
            Style::Vibrant | Style::Album | Style::Scene => {
                let c = self.grad.at(i as f32 / n.max(12) as f32 + 0.18 * secs);
                (c, self.dark, c)
            }
        }
    }
}

/// `wave(style, i, secs)` for glyphs 0..n by the sine's angle-addition recurrence (a multiply-add a glyph, no `sin`),
/// worked out in f64 so it stays within 1e-6 of the direct value.
pub fn wave_table(style: Style, secs: f32, n: usize, out: &mut Vec<f32>) {
    out.clear();
    let amp = style.wave();
    let (a0, step) = (3.2 * secs as f64, 0.45f64);
    let (s0, c0) = a0.sin_cos();
    let (sd, cd) = step.sin_cos();
    let (mut s, mut c) = (s0, c0);
    for _ in 0..n {
        out.push(s as f32 * amp);
        let ns = s * cd + c * sd;
        c = c * cd - s * sd;
        s = ns;
    }
}

/// Shimmer: how much to lighten sung glyph `i` (a 3-glyph band sweeping every 2.4 s).
pub fn shimmer(i: usize, sung: usize, secs: f32) -> f32 {
    if sung == 0 {
        return 0.0;
    }
    let span = sung as f32 + 6.0;
    let head = (secs / 2.4).fract() * span - 3.0;
    let d = (i as f32 - head).abs();
    if d < 1.5 { 0.35 * (1.0 - d / 1.5) } else { 0.0 }
}

/// Wave offset of glyph `i` (GUI px at size 1).
pub fn wave(style: Style, i: usize, secs: f32) -> f32 {
    (3.2 * secs + 0.45 * i as f32).sin() * style.wave()
}

// ---- The active word -------------------------------------------------------------------------------------------------

// ---- Scripts: marks, clusters, line breaks (2026-11-28 "all languages") --------------------------------------------

/// A mark drawn on the letter before it: the combining diacritics, Hebrew points, Arabic harakat, the Indic and
/// Southeast Asian dependent vowel signs and viramas, kana voicing marks, variation selectors and the joiners.
pub fn is_mark(c: char) -> bool {
    let u = c as u32;
    // The Indic blocks (Devanagari to Malayalam, 0x0900..0x0D7F) share one layout: signs at 0x00..0x03, dependent
    // vowels and the virama at 0x3A..0x4F, stress marks at 0x51..0x57 and vowel signs at 0x62..0x63 of each block.
    if (0x0900..0x0D80).contains(&u) {
        let o = u & 0x7F;
        return matches!(o, 0x00..=0x03 | 0x3A..=0x4F | 0x51..=0x57 | 0x62..=0x63);
    }
    matches!(u,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x0D81..=0x0D83 | 0x0DCA..=0x0DDF | 0x0DF2..=0x0DF3
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x0EB1 | 0x0EB4..=0x0EBC | 0x0EC8..=0x0ECE
        | 0x0F18..=0x0F19 | 0x0F35 | 0x0F37 | 0x0F39 | 0x0F71..=0x0F84 | 0x0F86..=0x0F87 | 0x0F8D..=0x0FBC
        | 0x102B..=0x103E | 0x1056..=0x1059 | 0x105E..=0x1060 | 0x1062..=0x1064 | 0x1067..=0x106D | 0x1071..=0x1074 | 0x1082..=0x108D
        | 0x17B4..=0x17D3 | 0x17DD | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200C..=0x200D | 0x20D0..=0x20FF
        | 0x302A..=0x302F | 0x3099..=0x309A | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0100..=0xE01EF)
}

/// A virama (it joins the next consonant into a conjunct): offset 0x4D of each Indic block, Sinhala's, Myanmar's, Khmer's.
fn is_virama(c: char) -> bool {
    let u = c as u32;
    ((0x0900..0x0D80).contains(&u) && u & 0x7F == 0x4D) || matches!(u, 0x0DCA | 0x1039 | 0x103A | 0x17D2)
}

/// Whether `c` belongs to the letter before it (never break or animate them apart).
pub fn joins_prev(prev: char, c: char) -> bool {
    is_mark(c) || is_virama(prev) || prev == '\u{200D}'
}

/// A script whose letters change shape or order with their neighbours: Indic, Sinhala, Thai, Lao, Tibetan, Myanmar,
/// Khmer, Mongolian and the like. The game draws them per code point at best, so lines in them are drawn whole.
fn is_complex_char(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0FFF | 0x1000..=0x109F | 0x1780..=0x18AF | 0x1A00..=0x1AAF | 0xA8E0..=0xA8FF | 0xA9E0..=0xA9FF | 0xAA60..=0xAA7F)
}

/// Whether a row must be drawn as one string (no glyph-by-glyph motion): right to left, a shaping script, or any
/// combining mark (a mark drawn alone lands beside its letter instead of on it).
pub fn whole_row(text: &str) -> bool {
    rtl(text) || text.chars().any(|c| is_mark(c) || is_complex_char(c))
}

/// Letter clusters of `text` as char index ranges: a letter with its marks (and a conjunct across a virama).
pub fn clusters(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        match out.last_mut() {
            Some(last) if i > 0 && joins_prev(chars[i - 1], c) => last.1 = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

/// The words of `text` for wrapping, each with whether a space comes before it: a word that does not `fit` is cut
/// between letter clusters into pieces that do (Chinese, Japanese and Thai lines have no spaces between words), the
/// pieces joined with no space.
pub fn pieces(text: &str, fits: impl Fn(&str) -> bool) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        if fits(word) {
            out.push((word.to_string(), true));
            continue;
        }
        let chars: Vec<char> = word.chars().collect();
        let mut cur = String::new();
        let mut first = true;
        for (a, b) in clusters(word) {
            let cl: String = chars[a..b].iter().collect();
            let next = format!("{cur}{cl}");
            if cur.is_empty() || fits(&next) {
                cur = next;
            } else {
                out.push((std::mem::take(&mut cur), first));
                first = false;
                cur = cl;
            }
        }
        if !cur.is_empty() {
            out.push((cur, first));
        }
    }
    out
}

/// Cut a row with no spaces in two at the cluster boundary nearest its middle (for the world style's two rows).
pub fn halve(text: &str) -> Option<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mid = chars.len() / 2;
    let cut = clusters(text).iter().map(|c| c.0).filter(|&i| i > 0).min_by_key(|&i| i.abs_diff(mid))?;
    Some((chars[..cut].iter().collect(), chars[cut..].iter().collect()))
}

/// A right-to-left script letter: Hebrew, Arabic (with its supplements and presentation forms), Syriac, Thaana, N'Ko
/// and the other RTL blocks.
pub fn is_rtl_char(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}

/// Whether a line reads right to left: its first letter (any script) is a right-to-left one, as the Unicode
/// bidirectional algorithm picks a paragraph's direction. The game reorders and joins such text itself when it draws
/// a whole string, so these lines are drawn whole (never glyph by glyph) and their karaoke fill runs from the right.
pub fn rtl(text: &str) -> bool {
    for c in text.chars() {
        if is_rtl_char(c) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// Word spans (char start, char end exclusive) of `text`.
pub fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, chars.len()));
    }
    out
}

/// The word holding char position `pos` (the fill), if any.
pub fn active_word(spans: &[(usize, usize)], pos: f32) -> Option<usize> {
    spans.iter().position(|&(s, e)| pos >= s as f32 && pos < e as f32)
}

/// The active word's scale `age` ms after it became active.
pub fn pop(age_ms: f32) -> f32 {
    if age_ms <= 0.0 {
        1.0
    } else if age_ms < 120.0 {
        1.0 + 0.22 * ease_out(age_ms / 120.0)
    } else {
        1.06 + 0.16 * (1.0 - ((age_ms - 120.0) / 260.0).clamp(0.0, 1.0))
    }
}

/// The active word's lift (px at size 1, upward positive).
pub fn bounce(age_ms: f32) -> f32 {
    if (0.0..260.0).contains(&age_ms) { 3.0 * (std::f32::consts::PI * age_ms / 260.0).sin() } else { 0.0 }
}

// ---- Album colours ---------------------------------------------------------------------------------------------------

/// Three vivid colours from BGRA pixels (spec 06 "Album colours"); None for a grey picture.
pub fn album_palette(bgra: &[u8]) -> Option<[u32; 3]> {
    let mut bins = [(0f32, [0f32; 3]); 12];
    for px in bgra.chunks_exact(4) {
        if px[3] < 128 {
            continue;
        }
        let c = (px[2] as u32) << 16 | (px[1] as u32) << 8 | px[0] as u32;
        let (h, s, v) = to_hsv(c);
        let w = s * v;
        if w < 0.12 {
            continue;
        }
        let b = ((h * 12.0) as usize).min(11);
        bins[b].0 += w;
        let rgbv = rgb(c);
        for k in 0..3 {
            bins[b].1[k] += rgbv[k] * w;
        }
    }
    let mut order: Vec<usize> = (0..12).filter(|&b| bins[b].0 > 0.0).collect();
    order.sort_by(|a, b| bins[*b].0.total_cmp(&bins[*a].0));
    let total: f32 = bins.iter().map(|b| b.0).sum();
    let pixels = (bgra.len() / 4).max(1) as f32;
    if order.is_empty() || total / pixels < 0.03 {
        return None;
    }
    let mut picked: Vec<u32> = Vec::new();
    for b in order {
        let w = bins[b].0;
        let avg = pack([bins[b].1[0] / w, bins[b].1[1] / w, bins[b].1[2] / w]);
        let (h, s, v) = to_hsv(avg);
        let far = picked.iter().all(|&p| {
            let d = (to_hsv(p).0 - h).abs();
            d.min(1.0 - d) >= 40.0 / 360.0
        });
        if far {
            picked.push(hsv(h, s.max(0.55), v.max(0.85)));
        }
        if picked.len() == 3 {
            break;
        }
    }
    let first = picked[0];
    let (h, s, v) = to_hsv(first);
    while picked.len() < 3 {
        let shift = if picked.len() == 1 { 0.08 } else { -0.08 };
        picked.push(hsv(h + shift, s, v));
    }
    Some([picked[0], picked[1], picked[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sty_scripts() {
        // Marks stay with their letter: Thai, Devanagari (a conjunct across the virama), Vietnamese decomposed.
        assert_eq!(clusters("ที่"), vec![(0, 3)]);
        assert_eq!(clusters("क्षा"), vec![(0, 4)]);
        assert_eq!(clusters("e\u{301}a"), vec![(0, 2), (2, 3)]);
        assert_eq!(clusters("日本"), vec![(0, 1), (1, 2)]);
        assert!(whole_row("रब्बा ने तुझको"));
        assert!(whole_row("ที่คอยตลอดมา"));
        assert!(!whole_row("古びた思い出の埃を払う"));
        assert!(!whole_row("Nắng ấm xa dần rồi"));
        assert!(!whole_row("이젠 얼굴 한 번"));
        // A Japanese line with no spaces wraps between characters; a Thai one never splits a cluster.
        let rows = wrap_chars("古びた思い出の埃を払う", 6, 3);
        assert_eq!(rows, vec!["古びた思い出", "の埃を払う"]);
        let thai = wrap_chars("ที่คอยตลอดมา", 4, 3);
        assert!(thai.iter().all(|r| !r.starts_with('\u{0E35}') && !r.starts_with('\u{0E48}')));
        assert_eq!(thai.concat(), "ที่คอยตลอดมา");
        assert_eq!(wrap_chars("a b c", 3, 3), vec!["a b", "c"]);
        assert_eq!(halve("晴天的雨"), Some(("晴天".into(), "的雨".into())));
    }

    #[test]
    fn t_sty_rtl() {
        assert!(rtl("بيروت"));
        assert!(rtl("❚❚ ≈ يا ليل"));
        assert!(rtl("שלום"));
        assert!(!rtl("Bıraktılar ellerin ellerine"));
        assert!(!rtl("Hello سلام"));
        assert!(!rtl("♪"));
    }

    #[test]
    fn t_sty_1_hsv() {
        assert_eq!(hsv(0.0, 1.0, 1.0), 0xFF0000);
        assert_eq!(hsv(1.0 / 3.0, 1.0, 1.0), 0x00FF00);
        assert_eq!(hsv(0.5, 0.0, 1.0), 0xFFFFFF);
        let (h, s, v) = to_hsv(0x0000FF);
        assert!((h - 2.0 / 3.0).abs() < 1e-4 && s == 1.0 && v == 1.0);
    }

    #[test]
    fn t_sty_2_gradient() {
        assert_eq!(gradient(&VIBRANT, 0.0), VIBRANT[0]);
        assert_eq!(gradient(&VIBRANT, 1.0 / 3.0), VIBRANT[1]);
        assert_eq!(gradient(&VIBRANT, 2.0 / 3.0), VIBRANT[2]);
        assert_eq!(gradient(&VIBRANT, 1.0), VIBRANT[0]);
    }

    #[test]
    fn t_sty_3_words() {
        let w = words("Hello  big world");
        assert_eq!(w, vec![(0, 5), (7, 10), (11, 16)]);
        assert_eq!(active_word(&w, 8.5), Some(1));
        assert_eq!(active_word(&w, 6.0), None);
    }

    #[test]
    fn t_sty_4_pop() {
        assert_eq!(pop(0.0), 1.0);
        assert!((pop(120.0) - 1.22).abs() < 1e-5);
        assert!((pop(380.0) - 1.06).abs() < 1e-5);
        assert!((pop(5000.0) - 1.06).abs() < 1e-5);
        assert_eq!(bounce(300.0), 0.0);
    }

    #[test]
    fn t_scn_wrap_reveal() {
        let rows = wrap_chars("When I held her near she would tell me how she feels", 20, 3);
        assert_eq!(rows, vec!["When I held her near".to_string(), "she would tell me".to_string(), "how she feels".to_string()]);
        let long = wrap_chars("one two three four five six seven eight nine ten eleven twelve thirteen", 20, 3);
        assert_eq!(long.len(), 3);
        assert!(long[2].ends_with('…') && long[2].chars().count() <= 20);
        assert_eq!(reveal_ms(10, 10_000), 450.0);
        assert_eq!(reveal_ms(100, 10_000), 1200.0);
        assert_eq!(reveal_ms(10, 500), 300.0);
        assert_eq!(Style::from_index(4), Style::Scene);
        assert_eq!(Style::from_index(1), Style::Vibrant);
    }

    #[test]
    fn t_sty_5_album() {
        let mut px = Vec::new();
        for i in 0..64 {
            px.extend_from_slice(if i < 32 { &[0, 0, 220, 255] } else { &[220, 0, 0, 255] });
        }
        let p = album_palette(&px).unwrap();
        let hues: Vec<f32> = p.iter().map(|c| to_hsv(*c).0).collect();
        assert!(hues.iter().any(|h| *h < 0.02 || *h > 0.98), "{p:06X?}");
        assert!(hues.iter().any(|h| (*h - 2.0 / 3.0).abs() < 0.02), "{p:06X?}");
        let grey: Vec<u8> = (0..64).flat_map(|_| [128u8, 128, 128, 255]).collect();
        assert_eq!(album_palette(&grey), None);
    }

    /// The row colour helpers give exactly the colours `glyph_colours` does, and the wave recurrence stays within
    /// float error of the direct sine.
    #[test]
    fn t_perf_fx_same_colours_and_wave() {
        let pals = [VIBRANT, [0x112233, 0xAABBCC, 0x00FF80]];
        let mut hues = Hues::default();
        for style in [Style::Classic, Style::Vibrant, Style::Rainbow, Style::Album, Style::Scene] {
            for p in &pals {
                for secs in [0.0f32, 1.337, 91.25, 3600.5] {
                    let mut rc = RowColours::new(style, p, 0xF0F0F0, 0xFFD54A, &mut hues);
                    for n in [1usize, 12, 40, 150] {
                        for i in 0..n {
                            assert_eq!(rc.of(i, n, secs), glyph_colours(style, p, i, n, secs, 0xF0F0F0, 0xFFD54A), "{style:?} {i}/{n} {secs}");
                        }
                    }
                }
            }
            for secs in [0.0f32, 2.5, 77.7, 3600.0] {
                let mut v = Vec::new();
                wave_table(style, secs, 200, &mut v);
                for (i, w) in v.iter().enumerate() {
                    assert!((w - wave(style, i, secs)).abs() < 1e-3, "{style:?} {i} {secs}: {w} vs {}", wave(style, i, secs));
                }
            }
        }
    }
}
