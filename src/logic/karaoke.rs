//! How much of the current line is sung (spec 02 "Karaoke fill").

use super::lrc::Line;

/// The longest a line takes to fill without word marks.
pub const MAX_FILL_MS: i64 = 6000;

/// The sung fraction of `line` (0..1) at lyric time `t`, given the next line's start (if any). With word marks the
/// result is a fraction of characters: the fill reaches mark k's character at its time, linear between marks.
pub fn fill(line: &Line, next_start: Option<i64>, t: i64) -> f32 {
    let chars = line.text.chars().count().max(1) as f32;
    let end_time = next_start.unwrap_or(line.time_ms + MAX_FILL_MS).min(line.time_ms + MAX_FILL_MS).max(line.time_ms + 1);
    if line.marks.is_empty() {
        return ((t - line.time_ms) as f32 / (end_time - line.time_ms) as f32).clamp(0.0, 1.0);
    }
    // Points (time, char): the marks, then the line end at the next line's start (or the last mark + 1 s).
    let mut pts: Vec<(i64, f32)> = line.marks.iter().map(|&(c, ms)| (ms, c as f32)).collect();
    let last = pts.last().map_or(line.time_ms, |p| p.0);
    let end = next_start.map_or(last + 1000, |n| n.min(last + MAX_FILL_MS)).max(last + 1);
    if pts.last().map(|p| p.1) != Some(chars) {
        pts.push((end, chars));
    }
    if t <= pts[0].0 {
        return pts[0].1 / chars;
    }
    for w in pts.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t < t1 {
            let f = if t1 > t0 { (t - t0) as f32 / (t1 - t0) as f32 } else { 1.0 };
            return (c0 + (c1 - c0) * f) / chars;
        }
    }
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, t: i64, marks: Vec<(usize, i64)>) -> Line {
        Line { time_ms: t, text: text.into(), marks }
    }

    #[test]
    fn t_kar_1_linear() {
        let l = line("abcd", 1000, vec![]);
        assert!((fill(&l, Some(3000), 2000) - 0.5).abs() < 1e-6);
        assert_eq!(fill(&l, Some(60_000), 7000), 1.0);
        assert_eq!(fill(&l, None, 500), 0.0);
    }

    #[test]
    fn t_kar_2_marks() {
        // "Hello": "Hel" from 1000, "lo" from 1500, next line at 2000.
        let l = line("Hello", 1000, vec![(0, 1000), (3, 1500)]);
        assert!((fill(&l, Some(2000), 1500) - 0.6).abs() < 1e-6);
        assert!((fill(&l, Some(2000), 1250) - 0.3).abs() < 1e-6);
        assert_eq!(fill(&l, Some(2000), 2500), 1.0);
    }
}
