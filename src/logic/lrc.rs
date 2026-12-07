//! The LRC lyric format (spec 01 "LRC format we read"): time tags, offset, headers, enhanced word times.

/// One timed lyric line. Empty `text` is a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub time_ms: i64,
    pub text: String,
    /// Enhanced LRC word marks: (char index into `text`, time in ms), ascending.
    pub marks: Vec<(usize, i64)>,
}

/// A line that runs into a long instrumental ends this long after it starts (or sooner, when its words end), so the
/// lyrics show a gap instead of holding the last sung line across the music (2026-11-27: "parts where just music is
/// playing desync by a mile").
pub const GAP_AFTER_MS: i64 = 8000;
/// Pauses shorter than this are kept as they are.
pub const GAP_MIN_MS: i64 = 12000;
/// Time tags and offsets beyond these belong to no song; bounding them keeps all later time arithmetic in range.
const MAX_MINUTES: i64 = 100_000;
const MAX_OFFSET_MS: i64 = 24 * 3600 * 1000;

/// Insert an empty line where a line is followed by more than [`GAP_MIN_MS`] of music: [`GAP_AFTER_MS`] after it
/// starts, or 1.5 s after its last word mark. Lines must be sorted.
pub fn add_gaps(lines: &mut Vec<Line>) {
    let mut out = Vec::with_capacity(lines.len() + 4);
    for i in 0..lines.len() {
        let line = lines[i].clone();
        let next = lines.get(i + 1).map(|n| n.time_ms);
        out.push(line.clone());
        if line.text.is_empty() {
            continue;
        }
        if let Some(n) = next
            && n.saturating_sub(line.time_ms) > GAP_MIN_MS
        {
            let end = match line.marks.last() {
                Some(&(_, ms)) => ms.saturating_add(1500).min(line.time_ms.saturating_add(GAP_AFTER_MS)),
                None => line.time_ms.saturating_add(GAP_AFTER_MS),
            };
            if end < n {
                out.push(Line { time_ms: end, text: String::new(), marks: Vec::new() });
            }
        }
    }
    *lines = out;
}

/// Parsed lyrics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// Synced lines, sorted by time. Empty for plain lyrics.
    pub lines: Vec<Line>,
    /// Plain lines (a file or result without time tags).
    pub plain: Vec<String>,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
}

impl Lyrics {
    pub fn is_synced(&self) -> bool {
        !self.lines.is_empty()
    }

    /// The index of the last line starting at or before `t`.
    pub fn line_at(&self, t: i64) -> Option<usize> {
        let n = self.lines.partition_point(|l| l.time_ms <= t);
        n.checked_sub(1)
    }

    /// Plain lyrics timed over the song (spec 02 "Plain lyrics only"): a 5 % lead-in, then even steps over 90 %.
    pub fn spread_plain(plain: &[String], duration_ms: i64) -> Vec<Line> {
        let lines: Vec<&String> = plain.iter().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() || duration_ms <= 0 {
            return Vec::new();
        }
        let lead = duration_ms / 20;
        let step = duration_ms.saturating_mul(9) / 10 / lines.len() as i64;
        lines.iter().enumerate().map(|(k, t)| Line { time_ms: lead.saturating_add((k as i64).saturating_mul(step)), text: t.trim().to_string(), marks: Vec::new() }).collect()
    }
}

/// `mm:ss.xx` for `ms` (an LRC time tag's inside).
pub fn mmss(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}.{:02}", ms / 60_000, ms / 1000 % 60, ms % 1000 / 10)
}

/// Parse `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx` into milliseconds.
fn parse_time(s: &str) -> Option<i64> {
    let (m, rest) = s.split_once(':')?;
    let m: i64 = m.trim().parse().ok()?;
    let (sec, frac) = match rest.split_once(['.', ':']) {
        Some((a, b)) => (a, b),
        None => (rest, ""),
    };
    let sec: i64 = sec.trim().parse().ok()?;
    if !(0..60).contains(&sec) || !(0..=MAX_MINUTES).contains(&m) {
        return None;
    }
    let frac = frac.trim();
    let ms = if frac.is_empty() {
        0
    } else {
        if !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits: String = frac.chars().take(3).collect();
        let v: i64 = digits.parse().ok()?;
        match digits.len() {
            1 => v * 100,
            2 => v * 10,
            _ => v,
        }
    };
    Some(m * 60_000 + sec * 1000 + ms)
}

/// Take the leading `[..]` tags off a line: (time tags, header tags as (key, value), the rest).
fn split_tags(mut line: &str) -> (Vec<i64>, Vec<(String, String)>, &str) {
    let mut times = Vec::new();
    let mut heads = Vec::new();
    loop {
        let t = line.trim_start();
        if !t.starts_with('[') {
            break;
        }
        let Some(end) = t.find(']') else { break };
        let inner = &t[1..end];
        if let Some(ms) = parse_time(inner) {
            times.push(ms);
        } else if let Some((k, v)) = inner.split_once(':')
            && !k.is_empty()
            && k.bytes().all(|b| b.is_ascii_alphabetic())
        {
            heads.push((k.to_ascii_lowercase(), v.trim().to_string()));
        } else {
            break;
        }
        line = &t[end + 1..];
    }
    (times, heads, line)
}

/// Remove `<mm:ss.xx>` word marks, recording their char positions.
fn strip_marks(text: &str) -> (String, Vec<(usize, i64)>) {
    let mut out = String::new();
    let mut marks = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else { break };
        let inner = &rest[start + 1..start + end];
        out.push_str(&rest[..start]);
        if let Some(ms) = parse_time(inner) {
            marks.push((out.chars().count(), ms));
        } else {
            out.push_str(&rest[start..start + end + 1]);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    (out, marks)
}

/// Remove characters the game's font draws as broken glyphs (the user saw a red mark between two words): control and
/// format characters (zero-width spaces and joiners, direction marks, BOM, soft hyphens, variation selectors); odd
/// spaces become plain spaces.
pub fn clean_text(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\t' | '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => Some(' '),
            '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// Brackets typed for the eye in a right-to-left line: lyric sites often carry `(أنا ... حيل (حيل` where the writer
/// meant `أنا ... حيل (حيل)`, the closing bracket typed as an opening one at the line's start (it looked right in a
/// right-to-left editor). Drawn by the bidirectional rules, such a line shows a bracket on each row, neither closed.
/// When a right-to-left line opens a bracket kind at its start, opens it again, and never closes it, the first one
/// becomes the closing bracket at the end (and the mirror case for a line that only closes).
pub fn fix_rtl_brackets(text: &str) -> String {
    if !super::style::rtl(text) {
        return text.to_string();
    }
    let mut t = text.trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        let opens = t.matches(open).count();
        let closes = t.matches(close).count();
        if closes == 0 && opens >= 2 && t.starts_with(open) {
            t = format!("{}{close}", t[open.len_utf8()..].trim_start());
        } else if opens == 0 && closes >= 2 && t.ends_with(close) {
            t = format!("{open}{}", t[..t.len() - close.len_utf8()].trim_end());
        }
    }
    t
}

/// Parse an LRC (or plain) lyric text.
pub fn parse(src: &str) -> Lyrics {
    let mut ly = Lyrics::default();
    let mut offset = 0i64;
    let mut untimed = Vec::new();
    for raw in src.lines() {
        let raw = clean_text(raw);
        let raw = raw.as_str();
        let (times, heads, rest) = split_tags(raw);
        for (k, v) in heads {
            match k.as_str() {
                "offset" => offset = v.trim_start_matches('+').parse::<i64>().unwrap_or(0).clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS),
                "ar" => ly.artist = Some(v),
                "ti" => ly.title = Some(v),
                "al" => ly.album = Some(v),
                _ => {}
            }
        }
        if times.is_empty() {
            if !raw.trim_start().starts_with('[') {
                untimed.push(fix_rtl_brackets(raw.trim()));
            }
            continue;
        }
        let (text, marks) = strip_marks(rest.trim());
        let text = fix_rtl_brackets(text.trim());
        for t in times {
            ly.lines.push(Line { time_ms: t, text: text.clone(), marks: marks.clone() });
        }
    }
    if ly.lines.is_empty() {
        // Plain: keep the text, dropping leading and trailing blank lines.
        let first = untimed.iter().position(|l| !l.is_empty()).unwrap_or(untimed.len());
        let last = untimed.iter().rposition(|l| !l.is_empty()).map_or(first, |i| i + 1);
        ly.plain = untimed[first..last].to_vec();
    } else {
        // `[offset:+ms]`: positive shows lines earlier.
        for l in &mut ly.lines {
            l.time_ms -= offset;
            for m in &mut l.marks {
                m.1 -= offset;
            }
        }
        ly.lines.sort_by_key(|l| l.time_ms);
    }
    ly
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_extreme_times() {
        // Times no song has are dropped, offsets no song needs are bounded.
        let big = format!("[{}:00]a\n[00:01.00]<{}:00>b\n", i64::MAX, i64::MAX);
        assert_eq!(parse(&big).lines.len(), 1);
        for offset in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
            let mut l = parse(&format!("[offset:{offset}]\n[00:00.00]<00:00.00>a\n[100000:59.999]b")).lines;
            assert_eq!(l.len(), 2);
            add_gaps(&mut l);
        }
        let plain: Vec<String> = (0..50).map(|i| format!("l{i}")).collect();
        let mut spread = Lyrics::spread_plain(&plain, i64::MAX);
        add_gaps(&mut spread);
        assert!(spread.iter().all(|l| l.time_ms >= 0));
        let mut far = vec![Line { time_ms: i64::MIN, text: "a".into(), marks: vec![(0, i64::MAX)] }, Line { time_ms: i64::MAX, text: "b".into(), marks: vec![] }];
        add_gaps(&mut far);
    }

    #[test]
    fn t_lrc_1_basic() {
        let l = parse("[00:12.34]Hello");
        assert_eq!(l.lines, vec![Line { time_ms: 12_340, text: "Hello".into(), marks: vec![] }]);
    }

    #[test]
    fn t_lrc_2_fractions() {
        assert_eq!(parse("[01:02.5]x").lines[0].time_ms, 62_500);
        assert_eq!(parse("[01:02.500]x").lines[0].time_ms, 62_500);
        assert_eq!(parse("[1:02]x").lines[0].time_ms, 62_000);
    }

    #[test]
    fn t_lrc_3_repeat_sorted() {
        let l = parse("[00:05.00]B\n[00:01.00][00:03.00]Echo");
        let t: Vec<_> = l.lines.iter().map(|l| (l.time_ms, l.text.as_str())).collect();
        assert_eq!(t, vec![(1000, "Echo"), (3000, "Echo"), (5000, "B")]);
    }

    #[test]
    fn t_lrc_4_offset() {
        assert_eq!(parse("[offset:+500]\n[00:02.00]a").lines[0].time_ms, 1500);
        assert_eq!(parse("[offset:-250]\n[00:02.00]a").lines[0].time_ms, 2250);
    }

    #[test]
    fn t_lrc_5_headers() {
        let l = parse("[ar:Band]\n[ti:Song]\n[al:Disc]");
        assert_eq!(l.artist.as_deref(), Some("Band"));
        assert_eq!(l.title.as_deref(), Some("Song"));
        assert_eq!(l.album.as_deref(), Some("Disc"));
        assert!(l.lines.is_empty() && l.plain.is_empty());
    }

    #[test]
    fn t_lrc_6_word_marks() {
        let l = parse("[00:01.00]<00:01.00>Hel<00:01.50>lo");
        assert_eq!(l.lines[0].text, "Hello");
        assert_eq!(l.lines[0].marks, vec![(0, 1000), (3, 1500)]);
    }

    #[test]
    fn t_lrc_7_gap() {
        let l = parse("[00:01.00]a\n[00:09.00]");
        assert_eq!(l.lines[1].text, "");
    }

    #[test]
    fn t_lrc_10_clean() {
        let l = parse("[00:01.00]never looked\u{200B} her\u{00A0}way\u{FEFF}\r");
        assert_eq!(l.lines[0].text, "never looked her way");
        assert_eq!(clean_text("a\u{200D}b\tc"), "ab c");
        assert_eq!(fix_rtl_brackets("(أنا أختلف عن اللي شفتهم حيل (حيل"), "أنا أختلف عن اللي شفتهم حيل (حيل)");
        assert_eq!(fix_rtl_brackets("حيل (حيل)"), "حيل (حيل)");
        assert_eq!(fix_rtl_brackets("(oh) (oh"), "(oh) (oh");
        assert_eq!(fix_rtl_brackets("(حيل"), "(حيل");
    }

    #[test]
    fn t_lrc_8_plain() {
        let l = parse("\nFirst line\nSecond\n\n");
        assert!(!l.is_synced());
        assert_eq!(l.plain, vec!["First line".to_string(), "Second".to_string()]);
    }

    #[test]
    fn t_lrc_9_line_at() {
        let l = parse("[00:01.00]a\n[00:03.00]b");
        assert_eq!(l.line_at(500), None);
        assert_eq!(l.line_at(1000), Some(0));
        assert_eq!(l.line_at(2999), Some(0));
        assert_eq!(l.line_at(3000), Some(1));
        assert_eq!(l.line_at(99_000), Some(1));
    }

    #[test]
    fn t_pln_1_spread() {
        let plain: Vec<String> = (0..10).map(|i| format!("l{i}")).collect();
        let lines = Lyrics::spread_plain(&plain, 200_000);
        for (k, l) in lines.iter().enumerate() {
            assert_eq!(l.time_ms, 10_000 + k as i64 * 18_000);
        }
    }

    #[test]
    fn t_lrc_gaps() {
        let l = |t: i64, s: &str| Line { time_ms: t, text: s.into(), marks: Vec::new() };
        let mut v = vec![l(1000, "a"), l(3000, "b"), l(40_000, "c")];
        add_gaps(&mut v);
        assert_eq!(v.iter().map(|x| (x.time_ms, x.text.as_str())).collect::<Vec<_>>(), vec![(1000, "a"), (3000, "b"), (11_000, ""), (40_000, "c")]);
        let mut w = vec![Line { time_ms: 0, text: "x".into(), marks: vec![(0, 0), (1, 2000)] }, l(30_000, "y")];
        add_gaps(&mut w);
        assert_eq!(w[1].time_ms, 3500);
    }
}
