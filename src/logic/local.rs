//! The player's own lyric files (spec 01 "Local file"): `config/sunnylyrics/lyrics/`, `Artist - Title.lrc` or
//! `Title.lrc` (a `.txt` of the same name is plain lyrics), compared by normalised name, subfolders included.

use super::names::{clean_artist, clean_title, key};
use std::path::{Path, PathBuf};

pub const README: &str = "Sunny Lyrics: your own lyric files\n\
\n\
Put .lrc files (synced lyrics) or .txt files (plain lyrics) in this folder or any folder inside it.\n\
Name each file after the song:\n\
\n\
    Artist - Title.lrc\n\
    Title.lrc\n\
\n\
Case, spaces and punctuation don't matter. A file here wins over lyrics found online.\n\
Press Reload on the Lyrics panel after adding files while a song plays.\n";

fn files(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 4 {
                files(&p, out, depth + 1);
            }
        } else if matches!(p.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("lrc" | "txt")) {
            out.push(p);
        }
    }
}

/// The best file for the song: `Artist - Title` beats `Title`; `.lrc` beats `.txt`.
pub fn find(dir: &Path, artist: &str, title: &str) -> Option<PathBuf> {
    let mut all = Vec::new();
    files(dir, &mut all, 0);
    let titles = [key(title), key(&clean_title(title))];
    let artists = [key(artist), key(&clean_artist(artist))];
    let mut best: Option<(u8, PathBuf)> = None;
    for p in all {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let lrc = p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("lrc"));
        let mut score = 0u8;
        if let Some((a, t)) = stem.split_once(" - ") {
            if artists.iter().any(|x| !x.is_empty() && *x == key(a)) && titles.contains(&key(t)) {
                score = 4;
            }
        }
        if score == 0 && titles.iter().any(|x| !x.is_empty() && *x == key(stem)) {
            score = 2;
        }
        if score == 0 {
            continue;
        }
        score += lrc as u8;
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, p));
        }
    }
    best.map(|b| b.1)
}

/// Read a lyric file as text (UTF-8, a BOM dropped, invalid bytes replaced).
pub fn read(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let s = String::from_utf8_lossy(&bytes).into_owned();
    Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_name() {
        let dir = std::env::temp_dir().join(format!("sunnylyrics-test-{}", std::process::id()));
        let sub = dir.join("albums");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("Song.txt"), "plain").unwrap();
        std::fs::write(sub.join("The Band - Song!.lrc"), "[00:01.00]x").unwrap();
        std::fs::write(dir.join("Other.lrc"), "[00:01.00]y").unwrap();
        let f = find(&dir, "The Band", "Song (Remastered 2011)").unwrap();
        assert!(f.ends_with("The Band - Song!.lrc"));
        let g = find(&dir, "Someone", "song").unwrap();
        assert!(g.ends_with("Song.txt"));
        assert!(find(&dir, "x", "Missing").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
