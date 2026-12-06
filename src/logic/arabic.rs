//! Arabic-script lines laid out by the mod (2026-11-28 user test: the game's font leaves a gap between every two
//! glyphs, so joined Arabic letters came apart). Each letter is turned into its joined form (isolated, final, initial
//! or medial, from Unicode's Arabic Presentation Forms) and the line is put in visual order, right to left with any
//! Latin words or numbers kept left to right. The HUD and the Scene then draw glyph by glyph and close the gap where
//! two letters join. Written from the Unicode joining rules; no game or library code.

/// One glyph to draw, in left-to-right drawing order.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    /// What to draw: one presentation form, or any other character as is.
    pub text: String,
    /// Marks (harakat) drawn over this glyph, not advancing.
    pub marks: String,
    /// It joins the glyph drawn just left of it: draw that one overlapping the font's gap.
    pub join_left: bool,
    /// The char index in the logical line where this glyph starts (for reveals and karaoke).
    pub logical: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Join {
    /// Joins only the letter before it (logically), i.e. the one to its right.
    Right,
    /// Joins both neighbours.
    Dual,
}

/// A letter's joined forms: the isolated form's code point and how it joins. Right-joining letters have isolated and
/// final forms (iso, iso + 1); dual-joining ones also initial (iso + 2) and medial (iso + 3).
fn forms(c: char) -> Option<(u32, Join)> {
    use Join::{Dual as D, Right as R};
    let f = match c {
        'آ' => (0xFE81, R),
        'أ' => (0xFE83, R),
        'ؤ' => (0xFE85, R),
        'إ' => (0xFE87, R),
        'ئ' => (0xFE89, D),
        'ا' => (0xFE8D, R),
        'ب' => (0xFE8F, D),
        'ة' => (0xFE93, R),
        'ت' => (0xFE95, D),
        'ث' => (0xFE99, D),
        'ج' => (0xFE9D, D),
        'ح' => (0xFEA1, D),
        'خ' => (0xFEA5, D),
        'د' => (0xFEA9, R),
        'ذ' => (0xFEAB, R),
        'ر' => (0xFEAD, R),
        'ز' => (0xFEAF, R),
        'س' => (0xFEB1, D),
        'ش' => (0xFEB5, D),
        'ص' => (0xFEB9, D),
        'ض' => (0xFEBD, D),
        'ط' => (0xFEC1, D),
        'ظ' => (0xFEC5, D),
        'ع' => (0xFEC9, D),
        'غ' => (0xFECD, D),
        'ف' => (0xFED1, D),
        'ق' => (0xFED5, D),
        'ك' => (0xFED9, D),
        'ل' => (0xFEDD, D),
        'م' => (0xFEE1, D),
        'ن' => (0xFEE5, D),
        'ه' => (0xFEE9, D),
        'و' => (0xFEED, R),
        'ى' => (0xFEEF, R),
        'ي' => (0xFEF1, D),
        // Persian and Urdu letters (Presentation Forms-A).
        'ٹ' => (0xFB66, D),
        'پ' => (0xFB56, D),
        'چ' => (0xFB7A, D),
        'ڈ' => (0xFB88, R),
        'ژ' => (0xFB8A, R),
        'ڑ' => (0xFB8C, R),
        'ک' => (0xFB8E, D),
        'گ' => (0xFB92, D),
        'ں' => (0xFB9E, R),
        'ھ' => (0xFBAA, D),
        'ہ' => (0xFBA6, D),
        'ی' => (0xFBFC, D),
        'ے' => (0xFBAE, R),
        _ => return None,
    };
    Some(f)
}

/// Joins both sides but has no forms of its own: the tatweel (a stretch) and the zero-width joiner.
fn is_joiner(c: char) -> bool {
    matches!(c, '\u{0640}' | '\u{200D}')
}

/// Harakat and other Arabic marks: drawn on the letter, skipped when finding a letter's neighbours.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06DC}' | '\u{06DF}'..='\u{06E4}' | '\u{06E7}'..='\u{06E8}' | '\u{06EA}'..='\u{06ED}')
}

/// The lam-alef ligature for the alef after a lam: its isolated form (the final form is the next code point).
fn lam_alef(alef: char) -> Option<u32> {
    match alef {
        'آ' => Some(0xFEF5),
        'أ' => Some(0xFEF7),
        'إ' => Some(0xFEF9),
        'ا' => Some(0xFEFB),
        _ => None,
    }
}

fn joins_forward(c: char) -> bool {
    is_joiner(c) || forms(c).is_some_and(|f| f.1 == Join::Dual)
}

fn joins_back(c: char) -> bool {
    is_joiner(c) || forms(c).is_some()
}

/// Whether the mod lays this line out itself: it reads right to left and has Arabic-script letters.
pub fn applies(text: &str) -> bool {
    super::style::rtl(text) && text.chars().any(|c| forms(c).is_some())
}

/// Strong direction of a character: Some(true) right to left, Some(false) left to right, None neutral (spaces,
/// punctuation, marks). Digits count as left to right (they read that way inside Arabic too).
fn strong(c: char) -> Option<bool> {
    if super::style::is_rtl_char(c) {
        if is_mark(c) || matches!(c, '\u{060C}' | '\u{061B}' | '\u{061F}' | '\u{06D4}') {
            return None;
        }
        return Some(true);
    }
    if c.is_alphanumeric() {
        return Some(false);
    }
    None
}

fn mirror(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '<' => '>',
            '>' => '<',
            '«' => '»',
            '»' => '«',
            c => c,
        })
        .collect()
}

/// The line's glyphs in drawing order (left to right on screen).
pub fn layout(text: &str) -> Vec<Glyph> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let prev_letter = |i: usize| (0..i).rev().find(|&j| !is_mark(chars[j])).map(|j| chars[j]);
    let next_letter = |i: usize| (i + 1..n).find(|&j| !is_mark(chars[j]));
    // Logical units: (glyph, marks, joins the next logical letter, start index, strong direction).
    let mut units: Vec<(String, String, bool, usize, Option<bool>)> = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if is_mark(c) {
            if let Some(u) = units.last_mut() {
                u.1.push(c);
            } else {
                units.push((c.to_string(), String::new(), false, i, None));
            }
            i += 1;
            continue;
        }
        let joins_prev = prev_letter(i).is_some_and(joins_forward) && joins_back(c);
        // Lam followed by an alef: one ligature, which joins only the letter before it.
        if c == 'ل'
            && let Some(j) = next_letter(i)
            && let Some(lig) = lam_alef(chars[j])
        {
            let cp = lig + u32::from(joins_prev);
            let mut marks: String = chars[i + 1..j].iter().collect();
            let unit_start = i;
            i = j + 1;
            while i < n && is_mark(chars[i]) {
                marks.push(chars[i]);
                i += 1;
            }
            units.push((char::from_u32(cp).unwrap_or(c).to_string(), marks, false, unit_start, Some(true)));
            continue;
        }
        let glyph = match forms(c) {
            Some((iso, join)) => {
                let joins_next = join == Join::Dual && next_letter(i).is_some_and(|j| joins_back(chars[j]));
                let off = match (joins_prev, joins_next) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (true, true) => 3,
                };
                units.push((char::from_u32(iso + off).unwrap_or(c).to_string(), String::new(), joins_next, i, Some(true)));
                i += 1;
                continue;
            }
            None => c.to_string(),
        };
        let joins_next = is_joiner(c) && next_letter(i).is_some_and(|j| joins_back(chars[j]));
        units.push((glyph, String::new(), joins_next, i, strong(c)));
        i += 1;
    }
    // Resolve neutrals: between two strong runs of the same direction they take it, otherwise right to left (the
    // line's direction).
    let dirs: Vec<Option<bool>> = units.iter().map(|u| u.4).collect();
    let resolved: Vec<bool> = (0..units.len())
        .map(|k| match dirs[k] {
            Some(r) => r,
            None => {
                let before = dirs[..k].iter().rev().find_map(|d| *d);
                let after = dirs[k + 1..].iter().find_map(|d| *d);
                !(before == Some(false) && after == Some(false))
            }
        })
        .collect();
    // Runs in logical order, then drawn right to left: the runs reversed, and inside a right-to-left run the glyphs.
    let mut runs: Vec<(bool, Vec<usize>)> = Vec::new();
    for (k, &r) in resolved.iter().enumerate() {
        match runs.last_mut() {
            Some(run) if run.0 == r => run.1.push(k),
            _ => runs.push((r, vec![k])),
        }
    }
    let mut out = Vec::with_capacity(units.len());
    for (r, mut ks) in runs.into_iter().rev() {
        if r {
            ks.reverse();
        }
        for k in ks {
            let u = &units[k];
            let text = if r { mirror(&u.0) } else { u.0.clone() };
            out.push(Glyph { text, marks: u.1.clone(), join_left: u.2 && r, logical: u.3 });
        }
    }
    out
}

/// A glyph's ink width, advance and first ink column in GUI px at scale 1, from the game's Unifont (`arabic_metrics`):
/// ink is half its pixel width, the advance `width / 2 + 1` as the game's Unihex provider computes it, the column where
/// its ink starts in its cell. None for glyphs not in the table.
pub fn metrics(glyph: &str) -> Option<(f32, f32, f32)> {
    let c = glyph.chars().next()? as u32;
    let t = super::arabic_metrics::WIDTHS;
    let i = t.binary_search_by_key(&c, |e| e.0).ok()?;
    let w = u32::from(t[i].2);
    Some((w as f32 / 2.0, (w / 2 + 1) as f32, f32::from(t[i].1) / 2.0))
}

/// A placed glyph: its x (GUI px at scale 1, from the line's left) and its marks with theirs.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub marks: Vec<(String, f32)>,
}

/// Where each glyph goes, and the line's width. A glyph that joins the one to its left is moved left by that one's gap
/// (advance minus ink), so the two touch. Marks go where the font draws them over a letter in the same cell: the
/// game draws a glyph from its first ink column, so a mark sits at the letter's x minus the letter's first column plus
/// its own. `measure` gives the width of glyphs outside the table (Latin, digits, spaces).
pub fn place(glyphs: &[Glyph], measure: impl Fn(&str) -> f32) -> (Vec<Placed>, f32) {
    let mut x = 0.0;
    let mut gap = 0.0;
    let mut out = Vec::with_capacity(glyphs.len());
    for g in glyphs {
        let (ink, adv, left) = metrics(&g.text).unwrap_or_else(|| {
            let w = measure(&g.text);
            (w, w, 0.0)
        });
        if g.join_left {
            x -= gap;
        }
        let marks = g
            .marks
            .chars()
            .map(|m| {
                let mut b = [0u8; 4];
                let m = m.encode_utf8(&mut b).to_string();
                let ml = metrics(&m).map_or(0.0, |v| v.2);
                let mx = x - left + ml;
                (m, mx)
            })
            .collect();
        out.push(Placed { x, marks });
        x += adv;
        gap = adv - ink;
    }
    (out, x)
}

/// A shaped line ready to draw: its width and the strings to draw with their x (GUI px at scale 1). Only the glyphs
/// whose logical index is below `show` are kept (`usize::MAX` = all). Glyphs that sit exactly where the game's own
/// string layout would put them are merged into one string (left-to-right, non-joining glyphs: Thai and Indic letters,
/// Latin words), so a line costs a few draws instead of one per glyph (the 0.1 ms frame budget, 2026-11-28). Marks
/// and right-to-left glyphs stay single: the game would move them.
pub fn laid_out(text: &str, show: usize, measure: impl Fn(&str) -> f32) -> Option<(f32, Vec<(String, f32)>)> {
    let glyphs = shaped(text)?;
    let (placed, width) = place(&glyphs, &measure);
    let mut out: Vec<(String, f32)> = Vec::new();
    // The open run: its index in `out` and where the game would draw the next char of it.
    let mut run: Option<(usize, f32)> = None;
    for (g, p) in glyphs.iter().zip(placed) {
        if g.logical >= show {
            run = None;
            continue;
        }
        let adv = metrics(&g.text).map_or_else(|| measure(&g.text), |m| m.1);
        let plain = !g.text.chars().any(|c| super::style::is_rtl_char(c) || super::style::is_mark(c));
        match run {
            Some((i, end)) if plain && !g.join_left && (p.x - end).abs() < 0.01 => {
                out[i].0.push_str(&g.text);
                run = Some((i, end + adv));
            }
            _ => {
                out.push((g.text.clone(), p.x));
                run = plain.then_some((out.len() - 1, p.x + adv));
            }
        }
        for (m, mx) in p.marks {
            out.push((m, mx));
        }
    }
    Some((width, out))
}

/// The mod's font for lyric rows (`assets/sunnylyrics/font/lyrics.json`): the game's default glyphs plus spacing
/// characters U+E000..=U+E080 that move the pen by -32..=+32 font pixels in half-pixel steps.
pub const KERN_FONT: &str = "sunnylyrics:lyrics";

/// `pieces` (from [`laid_out`]) as ONE string in [`KERN_FONT`], spacing characters moving the pen to each piece: a
/// Thai or Indic row costs one draw instead of one per letter and mark (the 0.1 ms frame budget). None for a row with
/// right-to-left letters: the game re-shapes and reorders those inside a string, so they stay separate pieces.
/// `advance` gives the game's advance of a char outside the metrics table.
pub fn kerned(pieces: &[(String, f32)], advance: impl Fn(&str) -> f32) -> Option<String> {
    if pieces.iter().any(|(s, _)| s.chars().any(|c| super::style::is_rtl_char(c) || (0x0600..=0x06FF).contains(&(c as u32)))) {
        return None;
    }
    let mut out = String::new();
    let mut pen = 0.0f32;
    for (s, x) in pieces {
        let mut half = ((x - pen) * 2.0).round() as i32;
        pen += half as f32 / 2.0;
        while half != 0 {
            let step = half.clamp(-64, 64);
            out.push(char::from_u32(0xE000 + (step + 64) as u32)?);
            half -= step;
        }
        out.push_str(s);
        for c in s.chars() {
            let mut b = [0u8; 4];
            let cs: &str = c.encode_utf8(&mut b);
            pen += metrics(cs).map_or_else(|| advance(cs), |m| m.1);
        }
    }
    Some(out)
}

/// An Arabic-script row (its first `show` chars, logical order) as ONE string in [`KERN_FONT`] that the game shapes
/// and orders itself: after each letter that joins the next, a spacing mark (U+0653 = -1 px, U+0654 = -0.5 px in the
/// font) pulls the next letter onto it, closing the font's gap. The marks are transparent to joining and stay with
/// their letter in the bidi run, so the game's own forms and order are kept. None when the row has harakat (the game
/// would turn them into spacing forms; those rows stay glyph by glyph) or isn't Arabic script.
pub fn kerned_logical(text: &str, show: usize) -> Option<String> {
    if !applies(text) || text.chars().any(|c| matches!(c as u32, 0x064B..=0x065F | 0x0670)) {
        return None;
    }
    let glyphs = layout(text);
    // Half-pixels to pull back before each logical index.
    let mut pull: std::collections::HashMap<usize, i32> = std::collections::HashMap::new();
    for j in 1..glyphs.len() {
        if glyphs[j].join_left {
            let left = &glyphs[j - 1];
            let (ink, adv, _) = metrics(&left.text)?;
            *pull.entry(left.logical).or_default() += ((adv - ink) * 2.0).round() as i32;
        }
    }
    let mut out = String::new();
    for (i, c) in text.chars().enumerate().take(show) {
        if let Some(&h) = pull.get(&i) {
            out.extend(std::iter::repeat_n('\u{653}', (h / 2) as usize));
            if h % 2 == 1 {
                out.push('\u{654}');
            }
        }
        out.push(c);
    }
    Some(out)
}

/// A small bounded memo for per-line layouts (computed on change, read every frame). Cleared when it grows past
/// `cap` entries; values are shared, so a hit costs one lock and one clone of an `Arc`.
pub struct Memo<K, V> {
    map: std::sync::Mutex<Option<std::collections::HashMap<K, std::sync::Arc<V>>>>,
    cap: usize,
}

impl<K: std::hash::Hash + Eq, V> Memo<K, V> {
    pub const fn new(cap: usize) -> Self {
        Self { map: std::sync::Mutex::new(None), cap }
    }

    /// Forget everything (the lyric font changed).
    pub fn clear(&self) {
        *self.map.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// The value for `key`, owning the key and computing the value only on a miss.
    pub fn get<Q>(&self, key: &Q, make: impl FnOnce() -> V) -> std::sync::Arc<V>
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ToOwned<Owned = K> + ?Sized,
    {
        if let Some(v) = self.map.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(key)) {
            return v.clone();
        }
        let v = std::sync::Arc::new(make());
        let mut g = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(Default::default);
        if m.len() >= self.cap {
            m.clear();
        }
        m.insert(key.to_owned(), v.clone());
        v
    }
}

/// The mod's own layout for a line the game's font draws badly, or None: Arabic script (joined forms, right to left;
/// [`layout`]) and the Indic and Thai/Lao scripts ([`indic_layout`]).
pub fn shaped(text: &str) -> Option<Vec<Glyph>> {
    if applies(text) {
        Some(layout(text))
    } else if indic_applies(text) {
        Some(indic_layout(text))
    } else {
        None
    }
}

/// Indic (Devanagari to Malayalam, Sinhala) and Thai/Lao letters.
fn is_indic(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0DFF | 0x0E00..=0x0EFF)
}

/// Whether the mod lays this line out itself as Indic or Thai text.
pub fn indic_applies(text: &str) -> bool {
    !super::style::rtl(text) && text.chars().any(is_indic)
}

/// A vowel sign written before the consonant it follows in the text (the Devanagari ि and its kin).
fn is_pre_base(c: char) -> bool {
    let u = c as u32;
    ((0x0900..0x0B00).contains(&u) && u & 0x7F == 0x3F) || matches!(u, 0x09C7..=0x09C8 | 0x0B47 | 0x0BC6..=0x0BC8 | 0x0D46..=0x0D48 | 0x0DD9..=0x0DDB)
}

/// A sign drawn on its letter, taking no room of its own: the Indic non-spacing signs (the virama, nukta, the vowel
/// signs above and below, candrabindu, anusvara), Thai and Lao vowels and tone marks above and below, and combining
/// accents.
fn is_non_spacing(c: char) -> bool {
    let u = c as u32;
    if (0x0900..0x0D80).contains(&u) {
        return matches!(u & 0x7F, 0x00..=0x02 | 0x3A | 0x3C | 0x41..=0x48 | 0x4D | 0x51..=0x57 | 0x62..=0x63) && !is_pre_base(c);
    }
    matches!(u, 0x0300..=0x036F | 0x0DCA | 0x0DD2..=0x0DD4 | 0x0DD6 | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x0EB1 | 0x0EB4..=0x0EBC | 0x0EC8..=0x0ECE)
}

/// Scripts whose letters hang from one headline (Devanagari, Bengali, Gurmukhi): letters of a word touch.
fn has_headline(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0A7F)
}

/// An Indic or Thai line in drawing order: each letter cluster's pre-base vowel sign moved before it, signs that take
/// no room put on the letter before them, and the letters of a headline word joined.
pub fn indic_layout(text: &str) -> Vec<Glyph> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Glyph> = Vec::new();
    for (a, b) in super::style::clusters(text) {
        let first = out.len();
        let mut pre: Option<Glyph> = None;
        for (i, &c) in chars.iter().enumerate().take(b).skip(a) {
            if matches!(c, '\u{200C}' | '\u{200D}') {
                continue;
            }
            if is_non_spacing(c) && out.len() > first {
                out.last_mut().map(|g| g.marks.push(c));
                continue;
            }
            let g = Glyph { text: c.to_string(), marks: String::new(), join_left: false, logical: a.min(i) };
            if is_pre_base(c) {
                pre = Some(g);
            } else {
                out.push(g);
            }
        }
        if let Some(p) = pre {
            out.insert(first, p);
        }
    }
    for k in 1..out.len() {
        let (l, r) = (out[k - 1].text.chars().next(), out[k].text.chars().next());
        out[k].join_left = l.zip(r).is_some_and(|(l, r)| has_headline(l) && has_headline(r));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cps(g: &[Glyph]) -> Vec<u32> {
        g.iter().map(|g| g.text.chars().next().unwrap() as u32).collect()
    }

    #[test]
    fn t_ara_forms() {
        // "بيت": initial beh, medial yeh, final teh; drawn right to left so the list starts with the last letter.
        let g = layout("بيت");
        assert_eq!(cps(&g), vec![0xFE96, 0xFEF4, 0xFE91]);
        assert_eq!(g.iter().map(|g| g.join_left).collect::<Vec<_>>(), vec![false, true, true]);
        // An alef never joins forward: "اب" is two isolated letters.
        assert_eq!(cps(&layout("اب")), vec![0xFE8F, 0xFE8D]);
        // Lam-alef ligature, final after a joining letter: "سلا".
        assert_eq!(cps(&layout("سلا")), vec![0xFEFC, 0xFEB3]);
        // Harakat ride on their letter.
        let m = layout("بَ");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].marks, "\u{064E}");
    }

    #[test]
    fn t_ara_place() {
        // Joined letters touch: each starts where the one to its left ends.
        let g = layout("تملي");
        let (xs, _) = place(&g, |_| 4.0);
        for k in 1..g.len() {
            if g[k].join_left {
                let ink = metrics(&g[k - 1].text).unwrap().0;
                assert_eq!(xs[k].x, xs[k - 1].x + ink, "{k}");
            }
        }
        assert!(metrics("\u{FEE4}").is_some());
    }

    #[test]
    fn t_laid_runs() {
        // Thai letters without marks merge into one string at x 0; a mark stays its own piece.
        let (_, p) = laid_out("กขค", usize::MAX, |_| 4.0).unwrap();
        assert_eq!(p, vec![("กขค".to_string(), 0.0)]);
        let (_, p) = laid_out("กิข", usize::MAX, |_| 4.0).unwrap();
        assert!(p.iter().any(|(s, _)| s == "\u{E34}"), "{p:?}");
        assert!(p.len() < 4, "{p:?}");
        // Arabic glyphs stay single (the game would reorder them); the reveal keeps the reached letters only.
        let (w, p) = laid_out("تملي", usize::MAX, |_| 4.0).unwrap();
        assert_eq!(p.len(), 4);
        let (w2, p2) = laid_out("تملي", 2, |_| 4.0).unwrap();
        assert_eq!((w, p2.len()), (w2, 2));
        // Kerned: one string, spacing chars before each piece that isn't where the pen is; none for Arabic.
        let k = kerned(&[("ab".into(), 0.0), ("c".into(), 9.0), ("x".into(), 2.5)], |_| 4.0).unwrap();
        // "ab" ends at 8: +1 to reach 9; "c" ends at 13: -10.5 to reach 2.5.
        assert_eq!(k, format!("ab{}c{}x", char::from_u32(0xE000 + 64 + 2).unwrap(), char::from_u32(0xE000 + 64 - 21).unwrap()));
        assert!(kerned(&[("\u{FEE4}".into(), 0.0)], |_| 4.0).is_none());
        // Arabic as one string: a pull mark before each letter that the previous one joins; none before a letter
        // after a non-joining one (ا doesn't join the next), none with harakat.
        let k = kerned_logical("تملي", usize::MAX).unwrap();
        assert_eq!(k.chars().filter(|c| matches!(c, '\u{653}' | '\u{654}')).count(), 3, "{k:?}");
        assert!(k.starts_with('ت') && k.ends_with('ي'));
        let k = kerned_logical("ابا", usize::MAX).unwrap();
        assert_eq!(k.chars().filter(|c| matches!(c, '\u{653}' | '\u{654}')).count(), 1, "{k:?}");
        assert!(kerned_logical("تَملي", usize::MAX).is_none());
        assert_eq!(kerned_logical("تملي", 2).unwrap().chars().filter(|c| !matches!(c, '\u{653}' | '\u{654}')).count(), 2);
        // The memo computes once.
        static M: Memo<u32, u32> = Memo::new(2);
        let mut n = 0;
        assert_eq!(*M.get(&1, || { n += 1; 7 }), 7);
        assert_eq!(*M.get(&1, || { n += 1; 8 }), 7);
        assert_eq!(n, 1);
    }

    #[test]
    fn t_indic() {
        // "कि": the i sign is drawn before the consonant; "कु": the u sign sits on it.
        let g = indic_layout("कि");
        assert_eq!(g.iter().map(|g| g.text.clone()).collect::<Vec<_>>(), vec!["ि", "क"]);
        let u = indic_layout("कु");
        assert_eq!((u.len(), u[0].marks.as_str()), (1, "ु"));
        // Letters of a word join along the headline; a space breaks it.
        let w = indic_layout("कल कल");
        assert_eq!(w.iter().map(|g| g.join_left).collect::<Vec<_>>(), vec![false, true, false, false, true]);
        // Thai: tone marks and upper vowels ride on the consonant; no joining.
        let t = indic_layout("ที่");
        assert_eq!((t.len(), t[0].marks.chars().count()), (1, 2));
        assert!(shaped("ที่").is_some() && shaped("Hello").is_none() && shaped("تملي").is_some());
    }

    #[test]
    fn layout_memo_accepts_a_borrowed_line() {
        let memo = Memo::<String, u32>::new(2);
        let line = String::from("Over the morning hills");
        let first = memo.get(line.as_str(), || 7);
        let second = memo.get("Over the morning hills", || panic!("cached lines must reuse their layout"));
        assert!(std::sync::Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn t_ara_bidi() {
        // Words reverse order; a Latin word and a number keep theirs.
        let g = layout("في 2024 Love قلبي");
        let s: String = g.iter().map(|g| g.text.clone()).collect();
        assert!(s.contains("2024 Love"), "{s}");
        // The first logical word ("في") is drawn last (rightmost).
        assert_eq!(g.last().unwrap().logical, 0);
        assert!(applies("تملي معاك"));
        assert!(!applies("שלום"));
        assert!(!applies("Hello"));
    }
}
