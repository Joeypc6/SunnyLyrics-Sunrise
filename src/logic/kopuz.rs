//! Kopuz support (spec 08): a minimal gRPC-over-HTTP/2 (cleartext, prior knowledge) unary call and the protobuf
//! messages we read, from Kopuz's public API (`kopuz.v1.Kopuz`, docs/api.md and shared/proto/proto/kopuz.proto in
//! https://github.com/Kopuz-org/kopuz, EUPL-1.2). Written by us from that interface description; no Kopuz code used.
//! Pure functions; the socket or pipe is in `crate::kopuz`.

use super::lrc;

// ---- Protobuf (the wire format, just what we read) -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
    Fixed64(u64),
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        v |= ((byte & 0x7F) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Every field of a message, in order. Malformed input ends the list early.
pub fn fields(b: &[u8]) -> Vec<(u32, Val<'_>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(tag) = varint(b, &mut i) else { break };
        let (field, wire) = ((tag >> 3) as u32, tag & 7);
        let v = match wire {
            0 => match varint(b, &mut i) {
                Some(v) => Val::Varint(v),
                None => break,
            },
            1 => match b.get(i..i + 8) {
                Some(s) => {
                    i += 8;
                    Val::Fixed64(u64::from_le_bytes(s.try_into().unwrap_or([0; 8])))
                }
                None => break,
            },
            2 => {
                let Some(n) = varint(b, &mut i) else { break };
                let Some(s) = b.get(i..i + n as usize) else { break };
                i += n as usize;
                Val::Bytes(s)
            }
            5 => match b.get(i..i + 4) {
                Some(s) => {
                    i += 4;
                    Val::Fixed32(u32::from_le_bytes(s.try_into().unwrap_or([0; 4])))
                }
                None => break,
            },
            _ => break,
        };
        out.push((field, v));
    }
    out
}

fn text(v: &Val<'_>) -> String {
    match v {
        Val::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        _ => String::new(),
    }
}

fn num(v: &Val<'_>) -> u64 {
    match v {
        Val::Varint(n) | Val::Fixed64(n) => *n,
        Val::Fixed32(n) => *n as u64,
        Val::Bytes(_) => 0,
    }
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// `TrackRef { string key = 1; }`.
pub fn track_ref(key: &str) -> Vec<u8> {
    let mut out = vec![0x0A];
    put_varint(&mut out, key.len() as u64);
    out.extend_from_slice(key.as_bytes());
    out
}

fn put_bytes(out: &mut Vec<u8>, field: u32, payload: &[u8]) {
    put_varint(out, ((field as u64) << 3) | 2);
    put_varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

fn put_uint(out: &mut Vec<u8>, field: u32, v: u64) {
    put_varint(out, (field as u64) << 3);
    put_varint(out, v);
}

/// `SearchRequest { string query = 1; }`.
pub fn search_request(query: &str) -> Vec<u8> {
    let mut out = Vec::new();
    put_bytes(&mut out, 1, query.as_bytes());
    out
}

/// `SetQueueRequest { mode = REPLACE (1), context = { tracks = { keys = [key] } }, start_index = 0 }`: play `key` now.
pub fn play_key_request(key: &str) -> Vec<u8> {
    let mut keys = Vec::new();
    put_bytes(&mut keys, 1, key.as_bytes());
    let mut context = Vec::new();
    put_bytes(&mut context, 1, &keys);
    let mut out = Vec::new();
    put_uint(&mut out, 1, 1);
    put_bytes(&mut out, 2, &context);
    put_uint(&mut out, 3, 0);
    out
}

/// `Seek { uint64 position_ms = 1; }`.
pub fn seek_request(ms: u64) -> Vec<u8> {
    let mut out = Vec::new();
    put_uint(&mut out, 1, ms);
    out
}

/// A track from `SearchResults.tracks` (TrackInfo: 1 key, 3 title, 4 artist, 7 duration_ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
}

pub fn parse_search(b: &[u8]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (f, v) in fields(b) {
        if f != 1 {
            continue;
        }
        let Val::Bytes(t) = v else { continue };
        let mut h = Hit::default();
        for (g, w) in fields(t) {
            match g {
                1 => h.key = text(&w),
                3 => h.title = text(&w),
                4 => h.artist = text(&w),
                7 => h.duration_ms = num(&w),
                _ => {}
            }
        }
        if !h.key.is_empty() {
            hits.push(h);
        }
    }
    hits
}

/// The hit for a party song: same title (normalised) and, when both lengths are known, within 3 s; the closest in
/// length wins. With `loose` (the host typed a search), the first hit when none matches the title.
pub fn pick_hit(hits: &[Hit], title: &str, duration_ms: i64, loose: bool) -> Option<Hit> {
    let want = crate::logic::names::key(&crate::logic::names::clean_title(title));
    let mut best: Option<(i64, &Hit)> = None;
    for h in hits {
        if crate::logic::names::key(&crate::logic::names::clean_title(&h.title)) != want {
            continue;
        }
        let off = if duration_ms > 0 && h.duration_ms > 0 { (h.duration_ms as i64).saturating_sub(duration_ms).saturating_abs() } else { 0 };
        if off > 3000 {
            continue;
        }
        if best.is_none_or(|b| off < b.0) {
            best = Some((off, h));
        }
    }
    best.map(|b| b.1.clone()).or_else(|| if loose { hits.first().cloned() } else { None })
}

/// What we read of `PlayerState` (fields 2 now_ms, 3 phase, 6 position, 14 row, 16 speed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub now_ms: u64,
    /// 2 playing, 3 paused (enum Phase).
    pub phase: u64,
    pub position_ms: u64,
    pub position_at_ms: u64,
    pub playing: bool,
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub speed: f32,
}

impl State {
    /// The position now (the daemon's clock pairs `now_ms` with the anchor's `at_ms`).
    pub fn position_now(&self) -> u64 {
        if self.playing && self.now_ms >= self.position_at_ms {
            let rate = if self.speed > 0.0 { self.speed as f64 } else { 1.0 };
            self.position_ms + ((self.now_ms - self.position_at_ms) as f64 * rate) as u64
        } else {
            self.position_ms
        }
    }
}

pub fn parse_state(b: &[u8]) -> State {
    let mut s = State::default();
    for (f, v) in fields(b) {
        match f {
            2 => s.now_ms = num(&v),
            3 => s.phase = num(&v),
            6 => {
                if let Val::Bytes(p) = v {
                    for (pf, pv) in fields(p) {
                        match pf {
                            1 => s.position_ms = num(&pv),
                            2 => s.position_at_ms = num(&pv),
                            3 => s.playing = num(&pv) != 0,
                            _ => {}
                        }
                    }
                }
            }
            14 => {
                if let Val::Bytes(r) = v {
                    for (rf, rv) in fields(r) {
                        match rf {
                            1 => s.key = text(&rv),
                            3 => s.title = text(&rv),
                            4 => s.artist = text(&rv),
                            5 => s.album = text(&rv),
                            7 => s.duration_ms = num(&rv),
                            _ => {}
                        }
                    }
                }
            }
            16 => {
                if let Val::Fixed32(bits) = v {
                    s.speed = f32::from_bits(bits);
                }
            }
            _ => {}
        }
    }
    s
}

/// Kopuz `Lyrics` as LRC text: synced lines (word chunks as enhanced `<mm:ss.xx>` marks, background vocals left
/// out) or, with no synced lines, the plain text. None when it has neither.
pub fn lyrics_to_lrc(b: &[u8]) -> Option<(String, bool)> {
    let mut plain = None;
    let mut lines = Vec::new();
    for (f, v) in fields(b) {
        match (f, v) {
            (1, v) => plain = Some(text(&v)),
            (2, Val::Bytes(l)) => {
                let (mut start, mut txt, mut chunks, mut background) = (0u64, String::new(), Vec::new(), false);
                for (lf, lv) in fields(l) {
                    match lf {
                        1 => start = num(&lv),
                        3 => txt = text(&lv),
                        4 => {
                            if let Val::Bytes(c) = lv {
                                let (mut cs, mut ct) = (0u64, String::new());
                                for (cf, cv) in fields(c) {
                                    match cf {
                                        1 => cs = num(&cv),
                                        2 => ct = text(&cv),
                                        _ => {}
                                    }
                                }
                                chunks.push((cs, ct));
                            }
                        }
                        6 => background = num(&lv) != 0,
                        _ => {}
                    }
                }
                if !background {
                    lines.push((start, txt, chunks));
                }
            }
            _ => {}
        }
    }
    if !lines.is_empty() {
        let mut out = String::new();
        for (start, txt, chunks) in lines {
            out.push_str(&format!("[{}]", lrc::mmss(start as i64)));
            if chunks.is_empty() {
                out.push_str(&txt);
            } else {
                for (cs, ct) in chunks {
                    out.push_str(&format!("<{}>", lrc::mmss(cs as i64)));
                    out.push_str(&ct);
                }
            }
            out.push('\n');
        }
        return Some((out, true));
    }
    plain.filter(|p| !p.trim().is_empty()).map(|p| (p, false))
}

// ---- gRPC over HTTP/2 (one unary call on a fresh connection) -------------------------------------------------------

pub const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
const DATA: u8 = 0;
const HEADERS: u8 = 1;
const RST_STREAM: u8 = 3;
const SETTINGS: u8 = 4;
const PING: u8 = 6;
const GOAWAY: u8 = 7;
const END_STREAM: u8 = 1;
const END_HEADERS: u8 = 4;
const ACK: u8 = 1;

pub fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let n = payload.len() as u32;
    let mut out = vec![(n >> 16) as u8, (n >> 8) as u8, n as u8, kind, flags];
    out.extend_from_slice(&(stream & 0x7FFF_FFFF).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn hpack_str(out: &mut Vec<u8>, s: &str) {
    // Not Huffman-coded; 7-bit length prefix (our strings are short).
    out.push(s.len().min(126) as u8);
    out.extend_from_slice(s.as_bytes());
}

/// Everything the client sends for a unary call to `path` with `message`: preface, SETTINGS, HEADERS, DATA.
pub fn request(path: &str, message: &[u8]) -> Vec<u8> {
    let mut hb = vec![0x83, 0x86]; // :method POST, :scheme http (static table 3 and 6)
    hb.push(0x04); // :path, literal without indexing, name from static table 4
    hpack_str(&mut hb, path);
    hb.push(0x01); // :authority (static 1)
    hpack_str(&mut hb, "localhost");
    for (k, v) in [("content-type", "application/grpc"), ("te", "trailers")] {
        hb.push(0x00); // literal without indexing, new name
        hpack_str(&mut hb, k);
        hpack_str(&mut hb, v);
    }
    let mut body = vec![0u8];
    body.extend_from_slice(&(message.len() as u32).to_be_bytes());
    body.extend_from_slice(message);
    let mut out = PREFACE.to_vec();
    out.extend(frame(SETTINGS, 0, 0, &[]));
    out.extend(frame(HEADERS, END_HEADERS, 1, &hb));
    out.extend(frame(DATA, END_STREAM, 1, &body));
    out
}

/// What to do with one received frame.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Keep reading; send these bytes first (acks, window updates).
    More(Vec<u8>),
    /// The response is complete.
    Done,
    /// The call failed.
    Failed,
}

/// Feed one frame of the response; DATA for stream 1 is appended to `data`.
pub fn on_frame(kind: u8, flags: u8, stream: u32, payload: &[u8], data: &mut Vec<u8>) -> Step {
    match kind {
        DATA if stream == 1 => {
            data.extend_from_slice(payload);
            let n = (payload.len() as u32).to_be_bytes();
            // Give the window back so long answers keep flowing.
            let mut out = frame(8, 0, 0, &n);
            out.extend(frame(8, 0, 1, &n));
            if flags & END_STREAM != 0 { Step::Done } else { Step::More(if payload.is_empty() { Vec::new() } else { out }) }
        }
        HEADERS if stream == 1 && flags & END_STREAM != 0 => Step::Done,
        SETTINGS if flags & ACK == 0 => Step::More(frame(SETTINGS, ACK, 0, &[])),
        PING if flags & ACK == 0 => Step::More(frame(PING, ACK, 0, payload)),
        RST_STREAM if stream == 1 => Step::Failed,
        GOAWAY => Step::Failed,
        _ => Step::More(Vec::new()),
    }
}

/// The protobuf message inside gRPC's 5-byte framing (uncompressed only).
pub fn grpc_message(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 5 || data[0] != 0 {
        return None;
    }
    let n = u32::from_be_bytes([data[1], data[2], data[3], data[4]]) as usize;
    data.get(5..5 + n)
}

/// Is this media-session app Kopuz?
pub fn is_kopuz_app(app: &str) -> bool {
    app.to_ascii_lowercase().contains("kopuz")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_extreme_hit_lengths() {
        for n in [0, 1, i64::MAX as u64, u64::MAX] {
            let hits = [Hit { key: "k".into(), title: "t".into(), duration_ms: n, ..Hit::default() }];
            for d in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                let _ = pick_hit(&hits, "t", d, false);
            }
        }
    }

    fn put_field(out: &mut Vec<u8>, field: u32, wire: u8, payload: &[u8]) {
        put_varint(out, ((field << 3) | wire as u32) as u64);
        if wire == 2 {
            put_varint(out, payload.len() as u64);
        }
        out.extend_from_slice(payload);
    }

    fn v(n: u64) -> Vec<u8> {
        let mut o = Vec::new();
        put_varint(&mut o, n);
        o
    }

    #[test]
    fn t_kpz_4_play_search_seek() {
        assert_eq!(search_request("ab"), vec![0x0A, 2, b'a', b'b']);
        assert_eq!(seek_request(300), vec![0x08, 0xAC, 0x02]);
        // mode 1, context { tracks { keys "k" } }, start_index 0.
        assert_eq!(play_key_request("k"), vec![0x08, 1, 0x12, 5, 0x0A, 3, 0x0A, 1, b'k', 0x18, 0]);
        let mut track = Vec::new();
        put_field(&mut track, 1, 2, b"lib:1");
        put_field(&mut track, 3, 2, b"Song (Remastered 2011)");
        put_field(&mut track, 4, 2, b"Band");
        track.extend([0x38]);
        track.extend(v(200_500));
        let mut other = Vec::new();
        put_field(&mut other, 1, 2, b"lib:2");
        put_field(&mut other, 3, 2, b"Other");
        let mut body = Vec::new();
        put_field(&mut body, 1, 2, &other);
        put_field(&mut body, 1, 2, &track);
        let hits = parse_search(&body);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[1].duration_ms, 200_500);
        assert_eq!(pick_hit(&hits, "Song", 201_000, false).map(|h| h.key), Some("lib:1".into()));
        assert_eq!(pick_hit(&hits, "Song", 210_000, false), None);
        assert_eq!(pick_hit(&hits, "Nope", 0, true).map(|h| h.key), Some("lib:2".into()));
    }

    #[test]
    fn t_kpz_1_state() {
        let mut pos = Vec::new();
        put_field(&mut pos, 1, 0, &v(10_000));
        put_field(&mut pos, 2, 0, &v(500));
        put_field(&mut pos, 3, 0, &v(1));
        let mut row = Vec::new();
        put_field(&mut row, 1, 2, b"lib:42");
        put_field(&mut row, 3, 2, "Sóng".as_bytes());
        put_field(&mut row, 4, 2, b"Band");
        put_field(&mut row, 7, 0, &v(200_000));
        let mut st = Vec::new();
        put_field(&mut st, 1, 0, &v(7));
        put_field(&mut st, 2, 0, &v(2500));
        put_field(&mut st, 3, 0, &v(2));
        put_field(&mut st, 6, 2, &pos);
        put_field(&mut st, 14, 2, &row);
        let s = parse_state(&st);
        assert_eq!((s.key.as_str(), s.title.as_str(), s.artist.as_str(), s.duration_ms), ("lib:42", "Sóng", "Band", 200_000));
        assert!(s.playing);
        assert_eq!(s.position_now(), 12_000);
    }

    #[test]
    fn t_kpz_2_lyrics() {
        let chunk = |s: u64, t: &str| {
            let mut c = Vec::new();
            put_field(&mut c, 1, 0, &v(s));
            put_field(&mut c, 2, 2, t.as_bytes());
            c
        };
        let mut line = Vec::new();
        put_field(&mut line, 1, 0, &v(1000));
        put_field(&mut line, 3, 2, b"Hello");
        put_field(&mut line, 4, 2, &chunk(1000, "Hel"));
        put_field(&mut line, 4, 2, &chunk(1500, "lo"));
        let mut bg = Vec::new();
        put_field(&mut bg, 1, 0, &v(1200));
        put_field(&mut bg, 3, 2, b"(ooh)");
        put_field(&mut bg, 6, 0, &v(1));
        let mut ly = Vec::new();
        put_field(&mut ly, 2, 2, &line);
        put_field(&mut ly, 2, 2, &bg);
        let (lrc_text, synced) = lyrics_to_lrc(&ly).unwrap();
        assert!(synced);
        let parsed = lrc::parse(&lrc_text);
        assert_eq!(parsed.lines.len(), 1);
        assert_eq!(parsed.lines[0].text, "Hello");
        assert_eq!(parsed.lines[0].marks, vec![(0, 1000), (3, 1500)]);
        let mut plain = Vec::new();
        put_field(&mut plain, 1, 2, b"just words");
        assert_eq!(lyrics_to_lrc(&plain), Some(("just words".into(), false)));
        assert_eq!(lyrics_to_lrc(&[]), None);
    }

    #[test]
    fn t_kpz_3_http2() {
        let req = request("/kopuz.v1.Kopuz/GetLyrics", &track_ref("k"));
        assert!(req.starts_with(PREFACE));
        // SETTINGS (empty) then HEADERS on stream 1.
        let after = &req[PREFACE.len()..];
        assert_eq!(&after[..9], &[0, 0, 0, SETTINGS, 0, 0, 0, 0, 0]);
        assert_eq!(after[9 + 3], HEADERS);
        let mut data = Vec::new();
        assert_eq!(on_frame(SETTINGS, 0, 0, &[], &mut data), Step::More(frame(SETTINGS, ACK, 0, &[])));
        let body = [0u8, 0, 0, 0, 2, 0x0A, 0x00];
        assert!(matches!(on_frame(DATA, 0, 1, &body, &mut data), Step::More(_)));
        assert_eq!(on_frame(HEADERS, END_STREAM | END_HEADERS, 1, &[], &mut data), Step::Done);
        assert_eq!(grpc_message(&data), Some(&[0x0A, 0x00][..]));
        assert_eq!(on_frame(GOAWAY, 0, 0, &[0; 8], &mut data), Step::Failed);
        assert!(is_kopuz_app("Kopuz.Desktop") && is_kopuz_app("kopuz") && !is_kopuz_app("Spotify.exe"));
    }
}
