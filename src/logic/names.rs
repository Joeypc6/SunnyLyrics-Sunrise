//! Normalising song names (spec 01 "Normalising names").

/// Title suffixes we drop, matched case-insensitively at a ` - ` split or as a bracketed part.
const DASH_SUFFIXES: &[&str] = &["remaster", "live", "radio edit", "single version", "mono", "stereo", "edit"];
/// A bracketed part is dropped when it starts with one of these...
const BRACKET_STARTS: &[&str] = &["feat.", "feat ", "ft.", "ft ", "featuring ", "with "];
/// ...or contains one of these, or is exactly "audio".
const BRACKET_HAS: &[&str] = &["official", "lyric", "visuali", "remaster", "explicit"];

fn drop_bracket(inner: &str) -> bool {
    BRACKET_STARTS.iter().any(|b| inner.starts_with(b)) || BRACKET_HAS.iter().any(|b| inner.contains(b)) || inner == "audio"
}

/// The title with versions, features and video tags removed.
pub fn clean_title(title: &str) -> String {
    let mut t = title.trim().to_string();
    // Bracketed parts: "(feat. X)", "[Official Video]".
    loop {
        let lower = t.to_ascii_lowercase();
        let mut cut = None;
        for (open, close) in [('(', ')'), ('[', ']')] {
            let mut from = 0;
            while let Some(s) = lower[from..].find(open).map(|i| i + from) {
                let Some(e) = lower[s..].find(close).map(|i| i + s) else { break };
                let inner = lower[s + 1..e].trim();
                if drop_bracket(inner) {
                    cut = Some((s, e + 1));
                    break;
                }
                from = e + 1;
            }
            if cut.is_some() {
                break;
            }
        }
        match cut {
            Some((s, e)) => t = format!("{}{}", &t[..s], &t[e..]).trim().to_string(),
            None => break,
        }
    }
    // " - Remastered 2011", " - Live at ...".
    if let Some(i) = t.rfind(" - ") {
        let tail = t[i + 3..].to_ascii_lowercase();
        if DASH_SUFFIXES.iter().any(|s| tail.starts_with(s)) || tail.contains("remaster") || tail.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) {
            t.truncate(i);
        }
    }
    let collapsed: Vec<&str> = t.split_whitespace().collect();
    collapsed.join(" ")
}

/// The first artist, without YouTube channel decorations.
pub fn clean_artist(artist: &str) -> String {
    let mut a = artist.trim();
    for sep in [", ", " & ", " feat. ", " ft. ", " x ", " X ", "; ", " / "] {
        if let Some(i) = a.find(sep) {
            a = &a[..i];
        }
    }
    let mut a = a.trim().to_string();
    if let Some(s) = a.strip_suffix(" - Topic") {
        a = s.to_string();
    }
    if a.len() > 4 && a.ends_with("VEVO") {
        a.truncate(a.len() - 4);
    }
    a.trim().to_string()
}

/// Browser tabs report "Artist - Title" as the title, with no artist or the channel's name as the artist
/// ("Katy Perry - The One That Got Away (Official Music Video)" by "KatyPerryVEVO"): split it.
pub fn split_browser_title(title: &str, artist: &str) -> (String, String) {
    if let Some((a, t)) = title.split_once(" - ")
        && !a.trim().is_empty()
        && !t.trim().is_empty()
        && (artist.trim().is_empty() || is_channel(artist, a))
    {
        return (t.trim().to_string(), a.trim().to_string());
    }
    (title.trim().to_string(), artist.trim().to_string())
}

/// Whether `artist` is a video channel's name rather than the song's artist: a VEVO or " - Topic" channel, or the
/// same letters as the title's artist part ("KatyPerry" and "Katy Perry").
fn is_channel(artist: &str, title_artist: &str) -> bool {
    let a = artist.trim();
    if a.ends_with("VEVO") || a.ends_with(" - Topic") || a.to_ascii_lowercase().ends_with("official") {
        return true;
    }
    let (ka, kt) = (key(&clean_artist(a)), key(&clean_artist(title_artist)));
    // Containment only for names of 4+ letters, so "Real" isn't the channel of "A".
    !ka.is_empty() && !kt.is_empty() && (ka == kt || (ka.len() >= 4 && kt.len() >= 4 && (ka.contains(&kt) || kt.contains(&ka))))
}

/// Whether a title is a video's ("(Official Music Video)", "[Lyric Video]", "(Official Visualizer)"): the song in it
/// may run shorter than the video.
pub fn is_video_title(title: &str) -> bool {
    let l = title.to_ascii_lowercase();
    ["video", "visuali", "(official", "[official", "(lyric", "[lyric", "(audio", "[audio", "(mv)", "[mv]"].iter().any(|n| l.contains(n))
}

/// Latin letters with accents (Turkish, Western and Central European) as their plain letter; anything else unchanged.
fn fold_char(c: char) -> &'static str {
    match c {
        'ş' | 'ś' | 'š' | 'ș' => "s",
        'Ş' | 'Ś' | 'Š' | 'Ș' => "S",
        'ğ' => "g",
        'Ğ' => "G",
        'ı' | 'í' | 'ì' | 'î' | 'ï' => "i",
        'İ' | 'Í' | 'Ì' | 'Î' | 'Ï' => "I",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Ć' | 'Č' => "C",
        'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' | 'ő' => "o",
        'Ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ø' | 'Ő' => "O",
        'ü' | 'ú' | 'ù' | 'û' | 'ű' | 'ů' => "u",
        'Ü' | 'Ú' | 'Ù' | 'Û' | 'Ű' | 'Ů' => "U",
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' | 'ą' => "a",
        'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' | 'Ă' | 'Ą' => "A",
        'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' => "e",
        'É' | 'È' | 'Ê' | 'Ë' | 'Ę' | 'Ě' => "E",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ý' | 'ÿ' => "y",
        'Ý' => "Y",
        'ž' | 'ź' | 'ż' => "z",
        'Ž' | 'Ź' | 'Ż' => "Z",
        'ł' => "l",
        'Ł' => "L",
        'ř' => "r",
        'Ř' => "R",
        'ț' | 'ţ' | 'ť' => "t",
        'Ț' | 'Ţ' | 'Ť' => "T",
        'ď' => "d",
        'Ď' => "D",
        'ß' => "ss",
        _ => "",
    }
}

/// Arabic marks a spelling may or may not carry: the short vowels and other harakat, the superscript alef, and the
/// tatweel (a stretch, not a letter).
fn is_arabic_mark(c: char) -> bool {
    matches!(c, '\u{0610}'..='\u{061A}' | '\u{0640}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}')
}

/// `s` with accented Latin letters folded to plain ones ("Karataş" → "Karatas") and Arabic marks dropped; used for a
/// second LRCLIB try and for comparing names.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_arabic_mark(c) {
            continue;
        }
        match fold_char(c) {
            "" => out.push(c),
            f => out.push_str(f),
        }
    }
    out
}

/// Lower case, letters and digits only (any script), accents folded and Arabic marks dropped.
pub fn key(s: &str) -> String {
    fold(s).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_nam_1_titles() {
        assert_eq!(clean_title("Song - Remastered 2011"), "Song");
        assert_eq!(clean_title("Song (feat. X)"), "Song");
        assert_eq!(clean_title("Song [Official Video]"), "Song");
        assert_eq!(clean_title("Song (Live) - 2009 Remaster"), "Song (Live)");
        assert_eq!(clean_title("(Don't Fear) The Reaper"), "(Don't Fear) The Reaper");
        assert_eq!(clean_title("Left (Left Behind)"), "Left (Left Behind)");
        assert_eq!(clean_title("Stayin - Alive"), "Stayin - Alive");
    }

    #[test]
    fn t_nam_2_artists() {
        assert_eq!(clean_artist("A, B & C"), "A");
        assert_eq!(clean_artist("Band - Topic"), "Band");
        assert_eq!(clean_artist("BandVEVO"), "Band");
    }

    #[test]
    fn t_nam_3_browser() {
        assert_eq!(split_browser_title("Band - Song", ""), ("Song".into(), "Band".into()));
        assert_eq!(split_browser_title("A - B", "Real"), ("A - B".into(), "Real".into()));
        assert_eq!(
            split_browser_title("Katy Perry - The One That Got Away (Official Music Video)", "KatyPerryVEVO"),
            ("The One That Got Away (Official Music Video)".into(), "Katy Perry".into())
        );
        assert_eq!(split_browser_title("Daft Punk - One More Time", "Daft Punk"), ("One More Time".into(), "Daft Punk".into()));
        assert_eq!(clean_title("The One That Got Away (Official Music Video)"), "The One That Got Away");
        assert!(is_video_title("Song (Official Music Video)"));
        assert!(!is_video_title("Song"));
    }

    #[test]
    fn t_nam_4_key() {
        assert_eq!(key("Don't Stop!"), "dontstop");
        // Turkish: dotted and dotless i, cedillas and breves fold; any case.
        assert_eq!(key("Nil KARATAŞ"), "nilkaratas");
        assert_eq!(key("İstanbul Ağlıyor"), "istanbulagliyor");
        assert_eq!(key("Şımarık"), key("Simarik"));
        // Arabic letters stay; harakat and tatweel go.
        assert_eq!(key("سَلامـ"), "سلام");
        assert_eq!(fold("Barış Manço"), "Baris Manco");
        assert_eq!(fold("عمرو دياب"), "عمرو دياب");
    }
}
