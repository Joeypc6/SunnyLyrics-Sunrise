//! The Sunrise cats on the lyrics panel's title bar, with the launcher's little life: now and then one blinks, flicks
//! an ear or its tail, looks at you, tilts its head, yawns, stretches or grooms; a sleepy one dozes off, dreams and
//! wakes; once in a while one gets up and walks along the top of the panel to a new spot. Clicking a cat makes it look
//! at you (or slow-blink, or flick an ear if asleep).
//!
//! Two cats at a time, from fourteen coats: the launcher's tabby and Siamese (the default pair, "Tabby and Siamese"), and
//! our own coats of the same cat (Ragdoll, black cat, tuxedo, calico, ginger, British Shorthair, odd-eyed white, Maine
//! Coon, Sphynx, Snowshoe, Persian, Norwegian Forest): common looks, not named characters. The long-haired ones
//! (Ragdoll, Maine Coon, Persian, Norwegian Forest) are drawn fluffy: a ruff, fuller cheeks, trousers and a bushy tail
//! with ragged, lighter tips that move with the body. With "Random cats" (the default) each opening of the
//! panel brings a new pair, never the last one again.
//!
//! Behind one switch, [`CATS`] (Sunrise mods can't use Cargo features), so a later version can drop them cleanly:
//! remove this module, `cat_anim.bin`, its calls in `panel::frame`, `lib.rs` and `settings::refresh`,
//! `assets/sunnylyrics/textures/gui/cat/` and the credits in NOTICE and README. The motion has its own setting
//! (`cat_animations`, on by default); the game has no reduced-motion option to follow.
//!
//! Every picture is rendered ahead of time from the Sunrise launcher's `src/cat.rs` (its poses, coats, `actions()`
//! keyframes with their easing, each cat's pace, and the walk cycle), by a throwaway tool: no launcher code ships here.
//! Actions are 12 frames a second, the walk 25. Between actions the tail keeps moving: a slow sway sitting, now and
//! then a tip twitch loafing, a tiny flick asleep (looping clips that start and end on the rest pose, each cat at its
//! own pace with its own pauses, so the two never sway in step; an action waits for the loop to come back to rest).
//! Every frame is one still picture, so the panel costs the same whatever the cats do. Rarely (every few minutes, on
//! a wide panel) they make a heart: the right cat walks over, they sit back to back, and their tails rise and cross
//! into a heart for a few seconds (a slow blink each), under a little accent-coloured heart.
//! Each coat is decoded only when it's picked (rows of runs, frames as row ids). Cat art by xmilon (Sunrise team), from
//! Sunrise (The Sunrise contributors), used with permission; the extra coats are Sunny Lyrics' additions to it.
//! Required Notice: Copyright The Sunrise contributors (https://github.com/sunrise-org/sunrise-launcher),
//! PolyForm Shield 1.0.0. Added 2026-11-27 (the artist said "go ahead"), animated 2026-11-29.
//!
//! Drawn as filled pixel runs, not as a texture: the panel's background pass didn't show the PNG textures in the
//! 2026-11-27 test.

use crate::sunrise::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Whether the cats are drawn.
pub const CATS: bool = true;

/// The "Cat animations" and "Cats" settings, copied here on each client tick (the panel's draw has no host).
static ANIMATE: AtomicBool = AtomicBool::new(true);
static RANDOM: AtomicBool = AtomicBool::new(true);

/// The picked pair ("Choose my cats"): left and right coat.
static PICKED: [AtomicUsize; 2] = [AtomicUsize::new(TABBY), AtomicUsize::new(SIAMESE)];

pub fn set_options(animate: bool, random: bool, pair: [usize; 2]) {
    ANIMATE.store(animate, Ordering::Relaxed);
    RANDOM.store(random, Ordering::Relaxed);
    for (slot, coat) in PICKED.iter().zip(pair) {
        slot.store(coat, Ordering::Relaxed);
    }
}

fn picked() -> [usize; 2] {
    [PICKED[0].load(Ordering::Relaxed), PICKED[1].load(Ordering::Relaxed)]
}

/// A picture's size in texels (the launcher's 48 x 35 cat frame, ground shadow on the last row).
const PIC_W: f32 = 48.0;
const PIC_H: f32 = 35.0;
const ROWS: usize = 35;
/// The heart: the left cat faces away, the right cat sits this many texels to its right (picture to picture), so
/// their tail bases are 10 texels apart (tail base at texel 12 of a right-facing picture).
const HEART_GAP: f32 = 34.0;
/// Walking speed in texels a millisecond (the launcher's 0.055 screen px at 2 px a texel).
const WALK_SPEED: f32 = 0.0275;
/// The default pair: the launcher's tabby (left) and Siamese (right).
const TABBY: usize = 0;
const SIAMESE: usize = 1;

const SIT: u8 = 0;
const LOAF: u8 = 1;

static DATA: &[u8] = include_bytes!("cat_anim.bin");

/// `SUNNYLYRICS_CATS_DEMO` in the game's environment: walks and hearts come within seconds, for testing.
fn demo() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SUNNYLYRICS_CATS_DEMO").is_some())
}

struct Clip {
    name: String,
    from: u8,
    /// The state it ends in (255: where it started).
    to: u8,
    frame_ms: u16,
    weight: f32,
    frames: Vec<u16>,
}

impl Clip {
    fn length(&self) -> i64 {
        self.frames.len() as i64 * i64::from(self.frame_ms)
    }
}

/// One coat, decoded: rows of runs (x, len, ARGB) and frames as one row id per texel row.
struct Coat {
    home: u8,
    rows: Vec<Vec<(u8, u8, u32)>>,
    frames: Vec<[u16; ROWS]>,
    clips: Vec<Clip>,
}

impl Coat {
    fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }
}

struct Cursor<'a>(&'a [u8], usize);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.0.get(self.1..self.1 + n)?;
        self.1 += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
}

/// Reads (or skips, with `keep` false) one coat at the cursor. Format 3, written by the tool.
fn read_coat(c: &mut Cursor<'_>, keep: bool) -> Option<Option<Coat>> {
    let n = c.u8()? as usize;
    c.take(n)?;
    let home = c.u8()?;
    let pn = c.u16()? as usize;
    let mut palette = Vec::new();
    for _ in 0..pn {
        let v = u32::from_le_bytes(c.take(4)?.try_into().ok()?);
        if keep {
            palette.push(v);
        }
    }
    let rn = c.u16()? as usize;
    let mut rows = Vec::with_capacity(if keep { rn } else { 0 });
    for _ in 0..rn {
        let k = c.u8()? as usize;
        let raw = c.take(k * 3)?;
        if keep {
            rows.push(raw.chunks_exact(3).map(|r| Some((r[0], r[1], *palette.get(r[2] as usize)?))).collect::<Option<Vec<_>>>()?);
        }
    }
    let fc = c.u16()? as usize;
    let mut frames = Vec::with_capacity(if keep { fc } else { 0 });
    for _ in 0..fc {
        let raw = c.take(ROWS * 2)?;
        if keep {
            let mut f = [0u16; ROWS];
            for (i, b) in raw.chunks_exact(2).enumerate() {
                f[i] = u16::from_le_bytes([b[0], b[1]]);
            }
            frames.push(f);
        }
    }
    let cn = c.u16()?;
    let mut clips = Vec::new();
    for _ in 0..cn {
        let n = c.u8()? as usize;
        let name = String::from_utf8_lossy(c.take(n)?).into_owned();
        let (from, to) = (c.u8()?, c.u8()?);
        let frame_ms = c.u16()?;
        let weight = f32::from(c.u16()?) / 100.0;
        let k = c.u16()? as usize;
        let raw = c.take(k * 2)?;
        if keep {
            let frames = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            clips.push(Clip { name, from, to, frame_ms, weight, frames });
        }
    }
    Some(keep.then_some(Coat { home, rows, frames, clips }))
}

/// Where each coat starts in the data.
fn offsets() -> &'static [usize] {
    static AT: OnceLock<Vec<usize>> = OnceLock::new();
    AT.get_or_init(|| {
        let mut c = Cursor(DATA, 0);
        let mut at = Vec::new();
        if c.take(4) != Some(b"SLCA".as_slice()) || c.u8() != Some(3) {
            return at;
        }
        let Some(n) = c.u8() else { return at };
        for _ in 0..n {
            let start = c.1;
            if read_coat(&mut c, false).is_none() {
                break;
            }
            at.push(start);
        }
        at
    })
}

/// Coat `i`, decoded the first time it's needed.
fn coat(i: usize) -> Option<&'static Coat> {
    static COATS: OnceLock<Vec<OnceLock<Option<Coat>>>> = OnceLock::new();
    let all = COATS.get_or_init(|| offsets().iter().map(|_| OnceLock::new()).collect());
    all.get(i)?
        .get_or_init(|| {
            let mut c = Cursor(DATA, *offsets().get(i)?);
            read_coat(&mut c, true).flatten()
        })
        .as_ref()
}

/// One cat's day: its coat and state, what it's playing, where it is.
struct Life {
    coat: usize,
    state: u8,
    playing: Option<(usize, i64)>,
    /// The clip under way plays backwards (from its end pose to its start, ending in its `from` state).
    reversed: bool,
    last: usize,
    next_at: i64,
    /// Texels from its home spot, and a walk under way: (from, to, since).
    offset: f32,
    walk: Option<(f32, f32, i64)>,
    /// The idle tail loop under way (since), when the next one starts, and this cat's own pace for it.
    idle: Option<i64>,
    idle_next: i64,
    idle_pace: f32,
    /// Turned to face left (the left cat, for the heart).
    facing_left: bool,
}

impl Life {
    fn new(coat_i: usize, now: i64, seed: &mut u64) -> Self {
        let state = coat(coat_i).map_or(SIT, |c| c.home);
        Life {
            coat: coat_i,
            state,
            playing: None,
            reversed: false,
            last: usize::MAX,
            next_at: now + between(seed, [1000.0, 4000.0]),
            offset: 0.0,
            walk: None,
            idle: None,
            idle_next: now + between(seed, [0.0, 1500.0]),
            idle_pace: 0.8 + 0.45 * random(seed),
            facing_left: false,
        }
    }

    fn home(&self) -> u8 {
        coat(self.coat).map_or(SIT, |c| c.home)
    }

    /// The idle loop for its state, and how long one round of it lasts at this cat's pace.
    fn idle_clip(&self) -> Option<(&'static Clip, i64)> {
        let coat = coat(self.coat)?;
        let name = match self.state {
            SIT => "idle sit",
            LOAF => "idle loaf",
            _ => "idle sleep",
        };
        let clip = &coat.clips[coat.clip(name)?];
        Some((clip, (clip.length() as f32 * self.idle_pace) as i64))
    }
}

/// The shared heart: the right cat walking over, then both playing it (since).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Heart {
    Walking,
    Playing(i64),
}

struct World {
    heart: Option<Heart>,
    next_heart: i64,
    cats: [Life; 2],
    seed: u64,
    next_walk: i64,
    last_frame: i64,
    /// The pair shown last, so a new pick isn't the same again.
    pair: [usize; 2],
    random: bool,
    /// Where each cat was drawn (for clicks), in GUI px.
    rects: [[f32; 4]; 2],
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn random(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

fn between(seed: &mut u64, [a, b]: [f32; 2]) -> i64 {
    (a + (b - a) * random(seed)) as i64
}

/// Two different coats, not the pair `last` (either way round).
fn pick_pair(seed: &mut u64, last: [usize; 2]) -> [usize; 2] {
    let n = offsets().len().max(2);
    for _ in 0..64 {
        let a = (random(seed) * n as f32) as usize % n;
        let b = (random(seed) * n as f32) as usize % n;
        if a != b && !(a == last[0] && b == last[1]) && !(a == last[1] && b == last[0]) {
            return [a, b];
        }
    }
    [TABBY, SIAMESE]
}

impl World {
    fn new(now: i64, random_pick: bool) -> Self {
        let mut seed = (now as u64) | 1;
        let pair = if random_pick { pick_pair(&mut seed, [TABBY, SIAMESE]) } else { picked() };
        let cats = [Life::new(pair[0], now, &mut seed), Life::new(pair[1], now, &mut seed)];
        let (next_walk, next_heart) = if demo() {
            (now + 4000, now + 15000)
        } else {
            (now + between(&mut seed, [6000.0, 15000.0]), now + between(&mut seed, [180_000.0, 360_000.0]))
        };
        World { heart: None, next_heart, cats, seed, next_walk, last_frame: now, pair, random: random_pick, rects: [[0.0; 4]; 2] }
    }

    fn busy(&self, i: usize) -> bool {
        let c = &self.cats[i];
        c.playing.is_some() || c.walk.is_some()
    }

    /// A new pair of cats (the panel was opened again, or the option changed).
    fn repick(&mut self, now: i64, random_pick: bool) {
        self.random = random_pick;
        self.pair = if random_pick { pick_pair(&mut self.seed, self.pair) } else { picked() };
        for i in 0..2 {
            self.cats[i] = Life::new(self.pair[i], now, &mut self.seed);
        }
        self.heart = None;
    }

    /// The shared heart's steps. `meet` is the right cat's offset (texels) to sit back to back with the left one, or
    /// None when the panel has no room. True while the heart is under way (the cats do nothing else then).
    fn heart_step(&mut self, now: i64, meet: Option<f32>) -> bool {
        match self.heart {
            None => {
                // The right cat may start from wherever its last walk left it; the left one must be home.
                let quiet = self.cats.iter().all(|c| c.playing.is_none() && c.walk.is_none() && c.idle.is_none())
                    && self.cats[0].offset == 0.0;
                if meet.is_none() || !quiet || now < self.next_heart {
                    return false;
                }
                // A loafing or sleeping cat sits up first (a loaf-home cat would almost never be sitting then): "lie
                // down" backwards from the loaf, "wake and sit up" from sleep. The heart starts once both sit.
                let mut waiting = false;
                for c in &mut self.cats {
                    let (name, reversed) = match c.state {
                        SIT => continue,
                        LOAF => ("lie down", true),
                        _ => ("wake and sit up", false),
                    };
                    if let Some(k) = coat(c.coat).and_then(|co| co.clip(name)) {
                        c.playing = Some((k, now));
                        c.reversed = reversed;
                        waiting = true;
                    }
                }
                if waiting {
                    return true;
                }
                let Some(to) = meet else { return false };
                self.cats[0].facing_left = true;
                self.cats[1].walk = Some((self.cats[1].offset, to, now));
                self.heart = Some(Heart::Walking);
                true
            }
            Some(Heart::Walking) => {
                if self.cats[1].walk.is_none() {
                    for c in &mut self.cats {
                        if let Some(k) = coat(c.coat).and_then(|co| co.clip("heart")) {
                            c.playing = Some((k, now));
                        }
                    }
                    self.heart = Some(Heart::Playing(now));
                }
                true
            }
            Some(Heart::Playing(_)) => {
                if self.cats.iter().any(|c| c.playing.is_some()) {
                    return true;
                }
                // Over: the left cat turns back, the walker goes home soon.
                self.cats[0].facing_left = false;
                self.heart = None;
                self.next_heart = now + if demo() { 20_000 } else { between(&mut self.seed, [240_000.0, 480_000.0]) };
                self.next_walk = now + between(&mut self.seed, [1500.0, 3500.0]);
                false
            }
        }
    }

    /// Moves both cats' days on to `now`. `room` is how far each may walk from home (texels; 0 = no walks).
    fn advance(&mut self, now: i64, room: [f32; 2], meet: Option<f32>) {
        // A panel opened after a while: a cat may stroll over soon.
        if now - self.last_frame > 1500 && random(&mut self.seed) < 0.5 {
            self.next_walk = self.next_walk.min(now + 1500);
        }
        self.last_frame = now;
        let hearting = self.heart_step(now, meet);
        for i in 0..2 {
            let other_busy = self.busy(1 - i);
            let seed = &mut self.seed;
            let c = &mut self.cats[i];
            let home = c.home();
            let Some(coat) = coat(c.coat) else { continue };
            let list = &coat.clips;
            if let Some((k, since)) = c.playing {
                if now - since >= list[k].length() {
                    if c.reversed {
                        c.state = list[k].from;
                        c.reversed = false;
                    } else if list[k].to != 255 {
                        c.state = list[k].to;
                    }
                    c.last = k;
                    c.playing = None;
                    c.next_at = now + between(seed, [1500.0, 5000.0]);
                }
                continue;
            }
            if let Some((from, to, since)) = c.walk {
                let gone = (now - since) as f32 * WALK_SPEED;
                if gone >= (to - from).abs() {
                    c.offset = to;
                    c.walk = None;
                    c.next_at = now + between(seed, [1500.0, 5000.0]);
                } else {
                    c.offset = from + gone * (to - from).signum();
                }
                continue;
            }
            // The tail loop: a round runs to its end (back at rest) before anything else starts.
            if let Some(since) = c.idle {
                if c.idle_clip().is_some_and(|(_, len)| now - since < len) {
                    continue;
                }
                c.idle = None;
                c.idle_next = now + between(seed, [200.0, 1800.0]);
            }
            if hearting {
                continue;
            }
            if now < c.next_at || other_busy {
                if now >= c.idle_next && c.idle_clip().is_some() {
                    c.idle = Some(now);
                }
                continue;
            }
            // A walk, when it's time and this cat is sitting up: toward the middle, and back home the next time.
            if now >= self.next_walk && c.state == SIT && room[i].abs() > 8.0 {
                let to = if c.offset != 0.0 { 0.0 } else { room[i] * (0.5 + 0.5 * random(seed)) };
                c.walk = Some((c.offset, to, now));
                self.next_walk = now + if demo() { between(seed, [3000.0, 6000.0]) } else { between(seed, [5000.0, 14000.0]) };
                continue;
            }
            // Otherwise one of its actions, the launcher's weights; the cat drifts back to its home state.
            let walk_due = now >= self.next_walk && room[i].abs() > 8.0;
            let options: Vec<(usize, f32)> = list
                .iter()
                .enumerate()
                .filter(|(k, a)| a.from == c.state && a.weight > 0.0 && *k != c.last && a.frame_ms > 0 && a.name != "walk")
                .filter(|(_, a)| !(home == SIT && a.name == "lie down"))
                .map(|(k, a)| {
                    // Due a walk but lying or loafing: get up first (walks start sitting up).
                    let up = if walk_due && c.state != SIT && a.to == SIT { 6.0 } else { 1.0 };
                    (k, a.weight * up * if c.state != home && a.to == home { 3.0 } else { 1.0 })
                })
                .collect();
            let total: f32 = options.iter().map(|o| o.1).sum();
            let mut pick = random(seed) * total;
            if let Some(&(k, _)) = options.iter().find(|o| {
                pick -= o.1;
                pick <= 0.0
            }) {
                c.playing = Some((k, now));
            } else {
                c.next_at = now + 1500;
            }
        }
    }

    /// Cat `i`'s coat and the frame to draw now, and whether to mirror it (facing left).
    fn frame(&self, i: usize, now: i64) -> Option<(&'static Coat, &'static [u16; ROWS], bool)> {
        let c = &self.cats[i];
        let coat = coat(c.coat)?;
        if let Some((from, to, since)) = c.walk {
            let w = &coat.clips[coat.clip("walk")?];
            let f = ((now - since) / i64::from(w.frame_ms.max(1))) as usize % w.frames.len();
            return Some((coat, coat.frames.get(w.frames[f] as usize)?, to < from));
        }
        if let Some((k, since)) = c.playing {
            let a = &coat.clips[k];
            let f = (((now - since) / i64::from(a.frame_ms.max(1))) as usize).min(a.frames.len() - 1);
            let f = if c.reversed { a.frames.len() - 1 - f } else { f };
            return Some((coat, coat.frames.get(a.frames[f] as usize)?, c.facing_left));
        }
        if let (Some(since), Some((a, _))) = (c.idle, c.idle_clip()) {
            let f = (((now - since) as f32 / (f32::from(a.frame_ms.max(1)) * c.idle_pace)) as usize).min(a.frames.len() - 1);
            return Some((coat, coat.frames.get(a.frames[f] as usize)?, c.facing_left));
        }
        let rest = match c.state {
            SIT => "rest sit",
            LOAF => "rest loaf",
            _ => "rest sleep",
        };
        let r = &coat.clips[coat.clip(rest)?];
        Some((coat, coat.frames.get(r.frames[0] as usize)?, c.facing_left))
    }
}

fn draw(d: &mut dyn DrawContext, coat: &Coat, frame: &[u16; ROWS], [x, y]: [f32; 2], scale: f32, mirror: bool) {
    for (ry, &id) in frame.iter().enumerate() {
        let Some(row) = coat.rows.get(id as usize) else { continue };
        for &(rx, n, argb) in row {
            let rx = if mirror { PIC_W - f32::from(rx) - f32::from(n) } else { f32::from(rx) };
            d.fill([x + rx * scale, y + ry as f32 * scale, f32::from(n) * scale, scale], argb);
        }
    }
}

/// The cats on the panel's title bar `[x, y, w, h]`: one at the left, one at the right (both facing right, as on the
/// site), standing on the bar at 3/4 size. With no room above the window (a large GUI scale puts it near the top: why
/// they didn't show in the 2026-11-27 test) they sit inside the bar, smaller, after the title (`title_end`), and don't
/// walk.
pub fn on_title_bar(d: &mut dyn DrawContext, screen_top: f32, [x, y, w, h]: [f32; 4], title_end: f32) {
    let room = y - screen_top;
    let above = room >= PIC_H * 0.75 - 2.0;
    let (s, top, homes) = if above {
        let s = 0.75;
        (s, y - PIC_H * s + 2.0 * s, [x + 10.0, x + w - 10.0 - PIC_W * s])
    } else {
        let s = (h - 2.0) / PIC_H;
        (s, y + h - PIC_H * s, [title_end + 4.0, title_end + 4.0 + PIC_W * s * 0.8])
    };
    let now = crate::platform::now_ms();
    let random_pick = RANDOM.load(Ordering::Relaxed);
    let mut g = WORLD.lock().unwrap_or_else(|e| e.into_inner());
    let world = g.get_or_insert_with(|| World::new(now, random_pick));
    // A new pair when the panel opens again (no frame for a while), or when the option changes.
    if (random_pick && now - world.last_frame > 1500) || random_pick != world.random || (!random_pick && world.pair != picked()) {
        world.repick(now, random_pick);
    }
    if ANIMATE.load(Ordering::Relaxed) {
        // Each may walk up to a third of the bar toward the middle, never past it; none on a narrow or in-bar panel.
        // Above the bar each walks toward the middle, up to a third of the bar; inside the bar (a large GUI scale) the
        // right cat walks right along the bar, short of the page name at its right end. None on a narrow panel.
        let room = if !(w >= 220.0) {
            [0.0, 0.0]
        } else if above {
            let walk = ((w / 2.0 - 20.0 - PIC_W * s) / s).min(w / 3.0 / s).max(0.0);
            [walk, -walk]
        } else {
            [0.0, ((x + w - 90.0 - homes[1] - PIC_W * s) / s).max(0.0)]
        };
        // The heart needs the right cat to reach the left one: its offset to sit back to back.
        let meet = (homes[0] + HEART_GAP * s - homes[1]) / s;
        let meet = (room[1] != 0.0 && meet < -2.0).then_some(meet);
        // A walk from the other placement (the short main page puts them above, the tall settings page in the bar)
        // never carries over: each cat stays within its own range here, so none lands on the title.
        for (i, (c, r)) in world.cats.iter_mut().zip(room).enumerate() {
            // The right cat may also be on its way to the heart.
            let reach = if i == 1 { meet.map_or(r, |m| m.min(r)) } else { r };
            let (lo, hi) = (reach.min(0.0), r.max(0.0));
            if c.offset < lo || c.offset > hi {
                c.offset = c.offset.clamp(lo, hi);
                c.walk = None;
            }
        }
        world.advance(now, room, meet);
    } else {
        world.heart = None;
        for c in &mut world.cats {
            c.playing = None;
            c.walk = None;
            c.idle = None;
            c.facing_left = false;
            c.offset = 0.0;
            c.state = c.home();
            c.next_at = i64::MAX;
        }
        world.last_frame = now;
    }
    for i in 0..2 {
        let at = [homes[i] + world.cats[i].offset * s, top];
        if let Some((coat, frame, mirror)) = world.frame(i, now) {
            draw(d, coat, frame, at, s, mirror);
        }
        world.rects[i] = [at[0], at[1], PIC_W * s, PIC_H * s];
    }
    // The little heart above the pair, fading in and out while their tails hold the shape.
    if let Some(Heart::Playing(since)) = world.heart {
        let t = (now - since) as f32;
        let a = ((t - 900.0) / 400.0).min((3300.0 - t) / 400.0).clamp(0.0, 1.0);
        if a > 0.0 {
            let cx = homes[1] + world.cats[1].offset * s + 7.0 * s;
            let ty = top - 4.0 * s;
            let colour = ((a * 255.0) as u32) << 24 | super::theme::ACCENT_HI;
            for (row, bits) in [0b01010u8, 0b11111, 0b11111, 0b01110, 0b00100].into_iter().enumerate() {
                for col in 0..5 {
                    if bits & (0b10000 >> col) != 0 {
                        d.fill([cx + (col as f32 - 2.5) * s, ty + row as f32 * s, s, s], colour);
                    }
                }
            }
        }
    }
}

/// A click at `m` (GUI px) on a cat: it looks at you, or slow-blinks, or flicks an ear in its sleep. True when it hit.
pub fn click(m: [f32; 2]) -> bool {
    if !CATS || !ANIMATE.load(Ordering::Relaxed) {
        return false;
    }
    let mut g = WORLD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(world) = g.as_mut() else { return false };
    let now = crate::platform::now_ms();
    for i in 0..2 {
        let [x, y, w, h] = world.rects[i];
        // The picture's middle: the cat, not the empty corners of its frame.
        if m[0] < x + w * 0.15 || m[0] > x + w * 0.85 || m[1] < y + h * 0.2 || m[1] > y + h {
            continue;
        }
        if world.heart.is_some() {
            return true;
        }
        let roll = random(&mut world.seed);
        let c = &mut world.cats[i];
        // Walking (2026-12-06: "clicking on a walking cat does nothing"): it stops where it is, still facing the way
        // it went, and looks up at you, or blinks, yawns or stretches. Its next walk takes it home.
        if let Some((from, to, _)) = c.walk.take() {
            c.facing_left = to < from;
            c.state = SIT;
            c.next_at = now + 2500;
        }
        // Most often it looks at you; now and then something else it does in that pose.
        let names: &[&str] = match c.state {
            SIT => &["look at you", "look at you", "slow blink", "yawn", "big stretch"],
            LOAF => &["slow blink", "slow blink", "yawn"],
            _ => &["ear flick", "ear flick", "dream"],
        };
        let Some(coat) = coat(c.coat) else { return true };
        let first = ((roll * names.len() as f32) as usize).min(names.len() - 1);
        let found = (0..names.len()).map(|j| names[(first + j) % names.len()]).find_map(|name| coat.clips.iter().position(|a| a.name == name && a.from == c.state));
        if let Some(k) = found {
            c.idle = None;
            c.reversed = false;
            c.playing = Some((k, now));
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walking cat that is clicked stops where it is, sits facing the way it went and plays a reaction.
    #[test]
    fn a_clicked_walking_cat_stops_and_reacts() {
        let now = crate::platform::now_ms();
        let mut w = World::new(now, false);
        w.cats[0].walk = Some((0.0, 30.0, now - 200));
        w.cats[0].offset = 5.0;
        w.rects[0] = [100.0, 100.0, 48.0, 35.0];
        *WORLD.lock().unwrap() = Some(w);
        assert!(click([124.0, 120.0]), "the click hits the cat");
        let g = WORLD.lock().unwrap();
        let c = &g.as_ref().unwrap().cats[0];
        assert!(c.walk.is_none(), "the walk stops");
        assert_eq!((c.state, c.offset, c.facing_left), (SIT, 5.0, false), "sitting where it stopped, facing on");
        assert!(c.playing.is_some(), "a reaction plays");
    }

    #[test]
    fn t_cat_anim() {
        assert_eq!(offsets().len(), 14, "fourteen coats");
        for i in 0..14 {
            let c = coat(i).expect("decodes");
            for name in ["rest sit", "rest loaf", "rest sleep", "idle sit", "idle loaf", "idle sleep", "heart", "walk", "blink", "slow blink", "look at you", "yawn", "big stretch", "doze off", "dream", "wake and sit up", "lie down"] {
                assert!(c.clip(name).is_some(), "{i} {name}");
            }
            for clip in &c.clips {
                for &f in &clip.frames {
                    let runs: usize = c.frames[f as usize].iter().filter_map(|&r| c.rows.get(r as usize)).map(Vec::len).sum();
                    assert!(runs > 50, "every frame a cat");
                }
            }
        }
        assert_eq!((coat(TABBY).unwrap().home, coat(SIAMESE).unwrap().home), (LOAF, SIT), "the default pair rests as before");
        // A day: from rest, both cats act within 12 s, never both at once.
        let mut w = World::new(1000, false);
        w.next_walk = i64::MAX;
        let mut both = false;
        for t in (1000..120_000).step_by(16) {
            w.advance(t, [0.0, 0.0], None);
            both |= w.busy(0) && w.busy(1);
        }
        assert!(!both, "never both at once");
        assert!(w.cats.iter().all(|c| c.last != usize::MAX), "both acted");
        // The tail loops start and end on the rest pose.
        for i in 0..14 {
            let c = coat(i).unwrap();
            for (idle, rest) in [("idle sit", "rest sit"), ("idle loaf", "rest loaf"), ("idle sleep", "rest sleep")] {
                let (a, r) = (&c.clips[c.clip(idle).unwrap()], &c.clips[c.clip(rest).unwrap()]);
                assert_eq!(a.frames[0], r.frames[0], "{i} {idle} starts at rest");
            }
        }
        // Between actions a cat's tail loop runs.
        let mut w = World::new(0, false);
        w.next_walk = i64::MAX;
        let mut looped = false;
        for t in (0..6000).step_by(16) {
            w.advance(t, [0.0, 0.0], None);
            looped |= w.cats.iter().any(|c| c.idle.is_some());
        }
        assert!(looped, "the tail moves between actions");
        // A walk goes out and back, mirrored on the way out for the right-hand cat (it walks left).
        let mut w = World::new(0, false);
        w.cats[1].next_at = 0;
        w.next_walk = 0;
        w.cats[0].next_at = i64::MAX;
        w.advance(10, [40.0, -40.0], None);
        assert!(w.cats[1].walk.is_some());
        assert_eq!(w.frame(1, 20).map(|f| f.2), Some(true));
        w.next_walk = i64::MAX; // (walks come every few seconds now: no walk home in this check)
        for t in (10..20_000).step_by(16) {
            w.advance(t, [40.0, -40.0], None);
        }
        assert!(w.cats[1].walk.is_none() && w.cats[1].offset < 0.0);
        // The heart: the left cat turns, the right one walks over, both play it, then the walker goes home.
        let mut w = World::new(0, false);
        for c in &mut w.cats {
            c.state = SIT;
            c.next_at = i64::MAX;
            c.idle_next = i64::MAX;
        }
        w.next_walk = i64::MAX;
        w.next_heart = 0;
        let mut seen = (false, false);
        for t in (0..30_000).step_by(16) {
            w.advance(t, [60.0, -60.0], Some(-40.0));
            seen.0 |= w.cats[0].facing_left && w.cats[1].walk.is_some();
            seen.1 |= matches!(w.heart, Some(Heart::Playing(_))) && w.cats.iter().all(|c| c.playing.is_some());
        }
        assert!(seen.0 && seen.1, "turn, walk over, heart together");
        assert!(w.heart.is_none() && !w.cats[0].facing_left, "and back to normal");
        // From the default pair at rest (the tabby loafing), the tabby sits up first, then they make the heart.
        let mut w = World::new(0, false);
        assert_eq!(w.cats[0].state, LOAF);
        for c in &mut w.cats {
            c.next_at = i64::MAX;
            c.idle_next = i64::MAX;
        }
        w.next_walk = i64::MAX;
        w.next_heart = 0;
        let mut hearted = false;
        for t in (0..40_000).step_by(16) {
            w.advance(t, [60.0, -60.0], Some(-40.0));
            hearted |= matches!(w.heart, Some(Heart::Playing(_)));
        }
        assert!(hearted, "a loafing cat sits up and joins the heart");
        // Random pairs: two different coats, never the last pair back to back.
        let mut seed = 7u64;
        let mut last = [TABBY, SIAMESE];
        for _ in 0..200 {
            let p = pick_pair(&mut seed, last);
            assert!(p[0] != p[1] && p != last && p != [last[1], last[0]]);
            last = p;
        }
    }
}
