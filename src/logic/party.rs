//! Listening parties (spec 04): the wire format, the server's checks and its list of parties (several at once, one per
//! host). No Sunrise types; the game side turns the outgoing list into payload sends. The server holds the truth:
//! clients only ask to start, end, join or leave, and the host sends its song.

use std::collections::{HashMap, VecDeque};

pub const C2S: &str = "sunnylyrics:party_c2s";
pub const S2C: &str = "sunnylyrics:party_s2c";
pub const MAX_STR: usize = 200;
const MAX_MS: i64 = 24 * 3600 * 1000;
pub const MAX_PER_SECOND: u32 = 8;
/// A player's new parties (each invites everyone): this many at once, then one per `START_GAP_MS`.
const START_BURST: i64 = 2;
const START_GAP_MS: i64 = 5000;
/// The client shows one host's invite once per this long, and this many invites a minute in all.
const INVITE_REPEAT_MS: i64 = 30_000;
const INVITES_PER_MINUTE: usize = 5;

/// Which invites the client shows, whatever the server sends.
#[derive(Debug, Default)]
pub struct InviteGate {
    /// (time, host) of those shown in the last minute.
    shown: VecDeque<(i64, String)>,
}

impl InviteGate {
    pub const fn new() -> Self {
        InviteGate { shown: VecDeque::new() }
    }

    pub fn show(&mut self, host: &str, now_ms: i64) -> bool {
        self.shown.retain(|(at, _)| now_ms.saturating_sub(*at) < 60_000);
        let repeat = self.shown.iter().any(|(at, h)| h == host && now_ms.saturating_sub(*at) < INVITE_REPEAT_MS);
        if repeat || self.shown.len() >= INVITES_PER_MINUTE {
            return false;
        }
        self.shown.push_back((now_ms, host.to_string()));
        true
    }
}
/// At most this many parties in the list sent to clients (the newest kept).
pub const MAX_LISTED: usize = 32;

/// A song as the host plays it. An empty title means the host isn't playing anything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongState {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    pub position_ms: i64,
    pub playing: bool,
    pub rate: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToServer {
    Start,
    End,
    /// Join the party hosted by this player.
    Join(u128),
    Leave,
    State(SongState),
    /// The host makes this member the host (2026-11-27: "give others control over the host").
    Handover(u128),
    /// The host lets this member control the host's player too, or stops it ("dual hosting").
    SetCoHost(u128, bool),
    /// A co-host asks the host's player to do this.
    Control(PartyControl),
}

/// What a co-host can ask the host's player to do.
#[derive(Clone, Debug, PartialEq)]
pub enum PartyControl {
    Previous,
    PlayPause,
    Next,
    SeekBy(i64),
    /// Find and play this song (the host's Spotify or Kopuz).
    Play(String),
}

/// The farthest one seek request moves.
pub const MAX_SEEK_MS: i64 = 600_000;

/// At least this long between two co-host requests done on the host's player.
pub const CONTROL_GAP_MS: i64 = 300;

/// Co-hosts' requests waiting on the host's client: one slot, so the latest wins however many arrive (seeks add up),
/// and a cooldown between the ones done.
#[derive(Debug, Default)]
pub struct ControlSlot {
    next: Option<(PartyControl, String)>,
    last_ms: Option<i64>,
}

impl ControlSlot {
    pub const fn new() -> Self {
        ControlSlot { next: None, last_ms: None }
    }

    /// A request from `from` replaces the one waiting; a seek on top of a waiting seek moves by both. A seek by nothing
    /// is no request: seeks that cancel out are dropped.
    pub fn offer(&mut self, cmd: PartyControl, from: String) {
        let cmd = match (&self.next, cmd) {
            (Some((PartyControl::SeekBy(waiting), _)), PartyControl::SeekBy(more)) => PartyControl::SeekBy(waiting.saturating_add(more).clamp(-MAX_SEEK_MS, MAX_SEEK_MS)),
            (_, PartyControl::SeekBy(0)) => return,
            (_, cmd) => cmd,
        };
        self.next = (cmd != PartyControl::SeekBy(0)).then_some((cmd, from));
    }

    /// The request to do now, if one waits and the cooldown has passed.
    pub fn take(&mut self, now_ms: i64) -> Option<(PartyControl, String)> {
        if self.last_ms.is_some_and(|t| (0..CONTROL_GAP_MS).contains(&now_ms.saturating_sub(t))) {
            return None;
        }
        let next = self.next.take()?;
        self.last_ms = Some(now_ms);
        Some(next)
    }

    pub fn clear(&mut self) {
        self.next = None;
    }
}

/// One member as the host and co-hosts see them: (id, name, co-host).
pub type Member = (u128, String, bool);

pub const REFUSED_ALREADY_ON: u8 = 1;
pub const REFUSED_NO_PARTY: u8 = 2;

/// One line of the party list.
#[derive(Clone, Debug, PartialEq)]
pub struct PartyInfo {
    pub host: u128,
    pub host_name: String,
    pub title: String,
    pub artist: String,
    pub listeners: u16,
    pub playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToClient {
    Invite { host: String },
    Joined { host: String, is_host: bool },
    State { host: String, members: u16, song: SongState },
    Ended,
    Refused { reason: u8, host: String },
    /// Every party on the server, live.
    List(Vec<PartyInfo>),
    /// The party's members (host and co-hosts get it).
    Members(Vec<Member>),
    /// You are (or are no longer) a co-host.
    Role { co_host: bool },
    /// (Host only) a co-host's request for your player.
    Control { cmd: PartyControl, from: String },
}

fn put_control(b: &mut Vec<u8>, c: &PartyControl) {
    match c {
        PartyControl::Previous => b.push(1),
        PartyControl::PlayPause => b.push(2),
        PartyControl::Next => b.push(3),
        PartyControl::SeekBy(ms) => {
            b.push(4);
            b.extend_from_slice(&ms.clamp(&-MAX_SEEK_MS, &MAX_SEEK_MS).to_le_bytes());
        }
        PartyControl::Play(q) => {
            b.push(5);
            put_str(b, q);
        }
    }
}

// ---- Wire --------------------------------------------------------------------------------------------------------

fn put_str(b: &mut Vec<u8>, s: &str) {
    let s = cut(s);
    let bytes = s.as_bytes();
    b.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    b.extend_from_slice(bytes);
}

fn put_song(b: &mut Vec<u8>, s: &SongState) {
    put_str(b, &s.title);
    put_str(b, &s.artist);
    put_str(b, &s.album);
    b.extend_from_slice(&s.duration_ms.to_le_bytes());
    b.extend_from_slice(&s.position_ms.to_le_bytes());
    b.push(s.playing as u8);
    b.extend_from_slice(&s.rate.to_le_bytes());
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u128(&mut self) -> Option<u128> {
        self.take(16).map(|b| u128::from_le_bytes(b.try_into().unwrap_or([0; 16])))
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8).map(|b| i64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
    }
    fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|b| f32::from_le_bytes(b.try_into().unwrap_or([0; 4])))
    }
    /// A string of at most `MAX_STR` characters, whatever the packet claims.
    fn str(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        let b = self.take(n)?;
        // That many characters never need more than four bytes each.
        Some(cut(&String::from_utf8_lossy(&b[..b.len().min(MAX_STR * 4)])))
    }
    fn control(&mut self) -> Option<PartyControl> {
        Some(match self.u8()? {
            1 => PartyControl::Previous,
            2 => PartyControl::PlayPause,
            3 => PartyControl::Next,
            4 => PartyControl::SeekBy(self.i64()?.clamp(-MAX_SEEK_MS, MAX_SEEK_MS)),
            5 => PartyControl::Play(self.str()?),
            _ => return None,
        })
    }

    fn song(&mut self) -> Option<SongState> {
        let song = SongState {
            title: self.str()?,
            artist: self.str()?,
            album: self.str()?,
            duration_ms: self.i64()?,
            position_ms: self.i64()?,
            playing: self.u8()? != 0,
            rate: self.f32()?,
        };
        Some(song.sanitize())
    }
}

impl ToServer {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        match self {
            ToServer::Start => b.push(1),
            ToServer::End => b.push(2),
            ToServer::Join(host) => {
                b.push(3);
                b.extend_from_slice(&host.to_le_bytes());
            }
            ToServer::Leave => b.push(4),
            ToServer::State(s) => {
                b.push(5);
                put_song(&mut b, s);
            }
            ToServer::Handover(m) => {
                b.push(6);
                b.extend_from_slice(&m.to_le_bytes());
            }
            ToServer::SetCoHost(m, on) => {
                b.push(7);
                b.extend_from_slice(&m.to_le_bytes());
                b.push(*on as u8);
            }
            ToServer::Control(c) => {
                b.push(8);
                put_control(&mut b, c);
            }
        }
        b
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = Reader(b);
        Some(match r.u8()? {
            1 => ToServer::Start,
            2 => ToServer::End,
            3 => ToServer::Join(r.u128()?),
            4 => ToServer::Leave,
            5 => ToServer::State(r.song()?),
            6 => ToServer::Handover(r.u128()?),
            7 => ToServer::SetCoHost(r.u128()?, r.u8()? != 0),
            8 => ToServer::Control(r.control()?),
            _ => return None,
        })
    }
}

impl ToClient {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        match self {
            ToClient::Invite { host } => {
                b.push(10);
                put_str(&mut b, host);
            }
            ToClient::Joined { host, is_host } => {
                b.push(11);
                put_str(&mut b, host);
                b.push(*is_host as u8);
            }
            ToClient::State { host, members, song } => {
                b.push(12);
                put_str(&mut b, host);
                b.extend_from_slice(&members.to_le_bytes());
                put_song(&mut b, song);
            }
            ToClient::Ended => b.push(13),
            ToClient::Refused { reason, host } => {
                b.push(14);
                b.push(*reason);
                put_str(&mut b, host);
            }
            ToClient::List(list) => {
                b.push(15);
                b.extend_from_slice(&(list.len() as u16).to_le_bytes());
                for p in list {
                    b.extend_from_slice(&p.host.to_le_bytes());
                    put_str(&mut b, &p.host_name);
                    put_str(&mut b, &p.title);
                    put_str(&mut b, &p.artist);
                    b.extend_from_slice(&p.listeners.to_le_bytes());
                    b.push(p.playing as u8);
                }
            }
            ToClient::Members(list) => {
                b.push(16);
                let list = &list[..list.len().min(MAX_MEMBERS_SENT)];
                b.extend_from_slice(&(list.len() as u16).to_le_bytes());
                for (id, name, co) in list {
                    b.extend_from_slice(&id.to_le_bytes());
                    put_str(&mut b, name);
                    b.push(*co as u8);
                }
            }
            ToClient::Role { co_host } => {
                b.push(17);
                b.push(*co_host as u8);
            }
            ToClient::Control { cmd, from } => {
                b.push(18);
                put_control(&mut b, cmd);
                put_str(&mut b, from);
            }
        }
        b
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = Reader(b);
        Some(match r.u8()? {
            10 => ToClient::Invite { host: r.str()? },
            11 => ToClient::Joined { host: r.str()?, is_host: r.u8()? != 0 },
            12 => ToClient::State { host: r.str()?, members: r.u16()?, song: r.song()? },
            13 => ToClient::Ended,
            14 => ToClient::Refused { reason: r.u8()?, host: r.str()? },
            15 => {
                // Any beyond what a server sends are left unread.
                let n = (r.u16()? as usize).min(MAX_LISTED);
                let mut list = Vec::with_capacity(n);
                for _ in 0..n {
                    list.push(PartyInfo { host: r.u128()?, host_name: r.str()?, title: r.str()?, artist: r.str()?, listeners: r.u16()?, playing: r.u8()? != 0 });
                }
                ToClient::List(list)
            }
            16 => {
                let n = (r.u16()? as usize).min(MAX_MEMBERS_SENT);
                let mut list = Vec::with_capacity(n);
                for _ in 0..n {
                    list.push((r.u128()?, r.str()?, r.u8()? != 0));
                }
                ToClient::Members(list)
            }
            17 => ToClient::Role { co_host: r.u8()? != 0 },
            18 => ToClient::Control { cmd: r.control()?, from: r.str()? },
            _ => return None,
        })
    }
}

// ---- Checks ------------------------------------------------------------------------------------------------------

fn cut(s: &str) -> String {
    s.chars().take(MAX_STR).collect()
}

impl SongState {
    /// Every field within its limits (spec 04 "The server"). Both sides do this to what arrives.
    pub fn sanitize(self) -> SongState {
        SongState {
            title: cut(&self.title),
            artist: cut(&self.artist),
            album: cut(&self.album),
            duration_ms: self.duration_ms.clamp(0, MAX_MS),
            position_ms: self.position_ms.clamp(0, MAX_MS),
            playing: self.playing,
            rate: if self.rate.is_finite() { self.rate.clamp(0.25, 4.0) } else { 1.0 },
        }
    }
}

// ---- The server's parties ----------------------------------------------------------------------------------------

/// At most this many members in a `Members` message.
pub const MAX_MEMBERS_SENT: usize = 64;

#[derive(Debug)]
struct Party {
    host: u128,
    host_name: String,
    /// The host first.
    members: Vec<u128>,
    last: Option<SongState>,
    /// Members' names (from their join).
    names: HashMap<u128, String>,
    /// Members who may control the host's player.
    co_hosts: Vec<u128>,
}

impl Party {
    fn new(host: u128, host_name: String) -> Self {
        let mut names = HashMap::new();
        names.insert(host, host_name.clone());
        Party { host, host_name, members: vec![host], last: None, names, co_hosts: Vec::new() }
    }

    fn member_list(&self) -> ToClient {
        ToClient::Members(
            self.members
                .iter()
                .filter(|&&m| m != self.host)
                .map(|&m| (m, self.names.get(&m).cloned().unwrap_or_else(|| "?".into()), self.co_hosts.contains(&m)))
                .collect(),
        )
    }

    /// The host and co-hosts get the member list.
    fn tell_members(&self, out: &mut Out) {
        let l = self.member_list();
        out.push((self.host, l.clone()));
        out.extend(self.co_hosts.iter().map(|&c| (c, l.clone())));
    }
}

/// Every party on the server (one per host), with per-player rate limits.
#[derive(Debug, Default)]
pub struct Server {
    parties: Vec<Party>,
    rate: HashMap<u128, (i64, u32)>,
    /// Per player, the time their starts so far are paid up to. Kept over End and logout.
    starts: HashMap<u128, i64>,
}

pub type Out = Vec<(u128, ToClient)>;

impl Server {
    pub fn count(&self) -> usize {
        self.parties.len()
    }

    pub fn members_of(&self, host: u128) -> usize {
        self.parties.iter().find(|p| p.host == host).map_or(0, |p| p.members.len())
    }

    fn allow(&mut self, from: u128, now_ms: i64) -> bool {
        let e = self.rate.entry(from).or_insert((now_ms, 0));
        if now_ms - e.0 >= 1000 {
            *e = (now_ms, 0);
        }
        e.1 += 1;
        e.1 <= MAX_PER_SECOND
    }

    fn may_start(&mut self, from: u128, now_ms: i64) -> bool {
        let paid = self.starts.entry(from).or_insert(now_ms);
        let at = (*paid).max(now_ms);
        if at - now_ms > (START_BURST - 1) * START_GAP_MS {
            return false;
        }
        *paid = at + START_GAP_MS;
        true
    }

    fn state_for(p: &Party) -> Option<ToClient> {
        p.last.clone().map(|song| ToClient::State { host: p.host_name.clone(), members: p.members.len() as u16, song })
    }

    /// The list every client shows (newest last, at most MAX_LISTED).
    pub fn list(&self) -> ToClient {
        let skip = self.parties.len().saturating_sub(MAX_LISTED);
        ToClient::List(
            self.parties
                .iter()
                .skip(skip)
                .map(|p| PartyInfo {
                    host: p.host,
                    host_name: p.host_name.clone(),
                    title: p.last.as_ref().map(|s| s.title.clone()).unwrap_or_default(),
                    artist: p.last.as_ref().map(|s| s.artist.clone()).unwrap_or_default(),
                    listeners: p.members.len() as u16,
                    playing: p.last.as_ref().is_some_and(|s| s.playing),
                })
                .collect(),
        )
    }

    fn broadcast_list(&self, online: &[u128], out: &mut Out) {
        let l = self.list();
        out.extend(online.iter().map(|&p| (p, l.clone())));
    }

    /// Remove `who` from the party they are a member of (not one they host); true when they were in one.
    fn leave_member(&mut self, who: u128, out: &mut Out, tell: bool) -> bool {
        let Some(p) = self.parties.iter_mut().find(|p| p.host != who && p.members.contains(&who)) else { return false };
        p.members.retain(|&m| m != who);
        p.co_hosts.retain(|&m| m != who);
        p.names.remove(&who);
        p.tell_members(out);
        if tell {
            out.push((who, ToClient::Ended));
        }
        if let Some(s) = Self::state_for(p) {
            out.extend(p.members.iter().filter(|&&m| m != p.host).map(|&m| (m, s.clone())));
        }
        true
    }

    /// End the party `host` hosts; true when there was one.
    fn end(&mut self, host: u128, out: &mut Out, tell_host: bool) -> bool {
        let Some(i) = self.parties.iter().position(|p| p.host == host) else { return false };
        let p = self.parties.remove(i);
        out.extend(p.members.into_iter().filter(|&m| tell_host || m != host).map(|m| (m, ToClient::Ended)));
        true
    }

    /// A message from player `from` (named `name`), with the players online now.
    pub fn handle(&mut self, from: u128, name: &str, msg: ToServer, online: &[u128], now_ms: i64) -> Out {
        if !self.allow(from, now_ms) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut list_changed = false;
        match msg {
            ToServer::Start => {
                if self.parties.iter().any(|p| p.host == from) {
                    out.push((from, ToClient::Refused { reason: REFUSED_ALREADY_ON, host: cut(name) }));
                } else if self.may_start(from, now_ms) {
                    // Too soon after the last ones: dropped without a word, so Start/End toggles can't flood invites.
                    self.leave_member(from, &mut out, false);
                    let host_name = cut(name);
                    self.parties.push(Party::new(from, host_name.clone()));
                    out.push((from, ToClient::Joined { host: host_name.clone(), is_host: true }));
                    for &p in online.iter().filter(|&&p| p != from) {
                        out.push((p, ToClient::Invite { host: host_name.clone() }));
                    }
                    list_changed = true;
                }
            }
            ToServer::End => list_changed = self.end(from, &mut out, true),
            ToServer::Join(host) => {
                if !self.parties.iter().any(|p| p.host == host) || host == from {
                    out.push((from, ToClient::Refused { reason: REFUSED_NO_PARTY, host: String::new() }));
                } else {
                    // One party at a time: a host joining another ends their own; a member moves.
                    self.end(from, &mut out, false);
                    self.leave_member(from, &mut out, false);
                    let p = self.parties.iter_mut().find(|p| p.host == host).expect("checked above");
                    if !p.members.contains(&from) {
                        p.members.push(from);
                    }
                    p.names.insert(from, cut(name));
                    out.push((from, ToClient::Joined { host: p.host_name.clone(), is_host: false }));
                    p.tell_members(&mut out);
                    // Everyone in it sees the new count; the newcomer gets the song at once.
                    let p = self.parties.iter().find(|p| p.host == host).expect("checked above");
                    if let Some(s) = Self::state_for(p) {
                        out.extend(p.members.iter().filter(|&&m| m != p.host).map(|&m| (m, s.clone())));
                    }
                    list_changed = true;
                }
            }
            ToServer::Leave => {
                list_changed = self.end(from, &mut out, true) | self.leave_member(from, &mut out, true);
            }
            ToServer::Handover(to) => {
                if let Some(p) = self.parties.iter_mut().find(|p| p.host == from)
                    && to != from
                    && p.members.contains(&to)
                    && !self.parties.iter().any(|q| q.host == to)
                {
                    let p = self.parties.iter_mut().find(|p| p.host == from).expect("checked above");
                    p.host = to;
                    p.host_name = p.names.get(&to).cloned().unwrap_or_else(|| "?".into());
                    p.co_hosts.retain(|&m| m != to);
                    // The new host first in the list.
                    p.members.retain(|&m| m != to);
                    p.members.insert(0, to);
                    for &m in &p.members {
                        out.push((m, ToClient::Joined { host: p.host_name.clone(), is_host: m == to }));
                    }
                    for &c in &p.co_hosts {
                        out.push((c, ToClient::Role { co_host: true }));
                    }
                    p.tell_members(&mut out);
                    list_changed = true;
                }
            }
            ToServer::SetCoHost(who, on) => {
                if let Some(p) = self.parties.iter_mut().find(|p| p.host == from)
                    && who != from
                    && p.members.contains(&who)
                {
                    p.co_hosts.retain(|&m| m != who);
                    if on {
                        p.co_hosts.push(who);
                    }
                    out.push((who, ToClient::Role { co_host: on }));
                    if !on {
                        out.push((who, ToClient::Members(Vec::new())));
                    }
                    p.tell_members(&mut out);
                }
            }
            ToServer::Control(cmd) => {
                if let Some(p) = self.parties.iter().find(|p| p.co_hosts.contains(&from)) {
                    let cmd = match cmd {
                        PartyControl::Play(q) => PartyControl::Play(cut(&q)),
                        c => c,
                    };
                    out.push((p.host, ToClient::Control { cmd, from: cut(name) }));
                }
            }
            ToServer::State(song) => {
                if let Some(p) = self.parties.iter_mut().find(|p| p.host == from) {
                    let song = song.sanitize();
                    // The list shows the song and whether it plays: send it again only when those change.
                    list_changed = p.last.as_ref().is_none_or(|l| l.title != song.title || l.artist != song.artist || l.playing != song.playing);
                    p.last = Some(song);
                    if let Some(s) = Self::state_for(p) {
                        out.extend(p.members.iter().filter(|&&m| m != from).map(|&m| (m, s.clone())));
                    }
                }
            }
        }
        if list_changed {
            self.broadcast_list(online, &mut out);
        }
        out
    }

    /// A player logged out (`online` no longer lists them): their party ends, or they leave the one they were in.
    pub fn logout(&mut self, who: u128, online: &[u128]) -> Out {
        self.rate.remove(&who);
        let mut out = Vec::new();
        let changed = self.end(who, &mut out, false) | self.leave_member(who, &mut out, false);
        if changed {
            self.broadcast_list(online, &mut out);
        }
        out.retain(|(to, _)| *to != who);
        out
    }

    /// A player logged in: the list (with the parties to join).
    pub fn login(&self, who: u128) -> Out {
        vec![(who, self.list())]
    }
}

/// Spec 04 "Members' timing": the member's own player counts when it plays the party's song.
pub fn same_song(own_key: &str, own_duration_ms: i64, party_key: &str, party_duration_ms: i64) -> bool {
    own_key == party_key && (own_duration_ms == 0 || party_duration_ms == 0 || own_duration_ms.abs_diff(party_duration_ms) <= 2000)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Hostile packets: nothing panics, nothing grows without bound ----

    fn raw_str(b: &mut Vec<u8>, s: &[u8]) {
        b.extend_from_slice(&(s.len() as u16).to_le_bytes());
        b.extend_from_slice(s);
    }

    /// A song as a hostile server writes it: nothing cut or clamped.
    fn raw_song(b: &mut Vec<u8>, text: &[u8], duration: i64, position: i64, rate: f32) {
        for _ in 0..3 {
            raw_str(b, text);
        }
        b.extend_from_slice(&duration.to_le_bytes());
        b.extend_from_slice(&position.to_le_bytes());
        b.push(1);
        b.extend_from_slice(&rate.to_le_bytes());
    }

    #[test]
    fn t_sec_lists_are_clamped() {
        let one = |b: &mut Vec<u8>| {
            b.extend_from_slice(&7u128.to_le_bytes());
            for _ in 0..3 {
                raw_str(b, b"x");
            }
            b.extend_from_slice(&1u16.to_le_bytes());
            b.push(1);
        };
        let mut b = vec![15];
        b.extend_from_slice(&u16::MAX.to_le_bytes());
        for _ in 0..u16::MAX {
            one(&mut b);
        }
        let Some(ToClient::List(l)) = ToClient::decode(&b) else { panic!("decode") };
        assert_eq!(l.len(), MAX_LISTED);
        assert!(l.capacity() <= MAX_LISTED);
        let mut b = vec![16];
        b.extend_from_slice(&u16::MAX.to_le_bytes());
        for _ in 0..u16::MAX {
            b.extend_from_slice(&7u128.to_le_bytes());
            raw_str(&mut b, b"x");
            b.push(0);
        }
        let Some(ToClient::Members(m)) = ToClient::decode(&b) else { panic!("decode") };
        assert_eq!(m.len(), MAX_MEMBERS_SENT);
        // A count of all ones with nothing behind it.
        for tag in [15, 16] {
            assert_eq!(ToClient::decode(&[tag, 0xFF, 0xFF, 0xFF, 0xFF]), None);
        }
    }

    #[test]
    fn t_sec_strings_are_cut() {
        let long = vec![b'a'; u16::MAX as usize];
        let junk = vec![0xFF; u16::MAX as usize];
        let wide = "\u{1F600}".repeat(10_000);
        let short = |s: &str| assert!(s.chars().count() <= MAX_STR, "{}", s.len());
        for text in [&long[..], &junk[..], wide.as_bytes()] {
            let mut b = vec![10];
            raw_str(&mut b, text);
            let Some(ToClient::Invite { host }) = ToClient::decode(&b) else { panic!("decode") };
            short(&host);
            assert_eq!(host.chars().count(), MAX_STR);
            let mut b = vec![12];
            raw_str(&mut b, text);
            b.extend_from_slice(&3u16.to_le_bytes());
            raw_song(&mut b, text, 1000, 0, 1.0);
            let Some(ToClient::State { host, song, .. }) = ToClient::decode(&b) else { panic!("decode") };
            for s in [&host, &song.title, &song.artist, &song.album] {
                short(s);
            }
            let mut b = vec![18, 5];
            raw_str(&mut b, text);
            raw_str(&mut b, text);
            let Some(ToClient::Control { cmd: PartyControl::Play(q), from }) = ToClient::decode(&b) else { panic!("decode") };
            short(&q);
            short(&from);
        }
    }

    #[test]
    fn t_sec_numbers_are_clamped() {
        for n in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
            for rate in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 0.0, -1.0] {
                let mut b = vec![12];
                raw_str(&mut b, b"h");
                b.extend_from_slice(&u16::MAX.to_le_bytes());
                raw_song(&mut b, b"t", n, n, rate);
                let Some(ToClient::State { song, .. }) = ToClient::decode(&b) else { panic!("decode") };
                assert!((0..=MAX_MS).contains(&song.duration_ms), "{}", song.duration_ms);
                assert!((0..=MAX_MS).contains(&song.position_ms), "{}", song.position_ms);
                assert!((0.25..=4.0).contains(&song.rate), "{}", song.rate);
            }
            let mut b = vec![18, 4];
            b.extend_from_slice(&n.to_le_bytes());
            raw_str(&mut b, b"x");
            let Some(ToClient::Control { cmd: PartyControl::SeekBy(ms), .. }) = ToClient::decode(&b) else { panic!("decode") };
            assert!((-600_000..=600_000).contains(&ms));
            for other in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                let _ = same_song("a", n, "a", other);
            }
        }
    }

    #[test]
    fn t_sec_truncated_and_junk_packets() {
        let mut state = vec![12];
        raw_str(&mut state, b"host");
        state.extend_from_slice(&3u16.to_le_bytes());
        raw_song(&mut state, b"title", i64::MAX, i64::MIN, f32::NAN);
        let info = PartyInfo { host: 1, host_name: "h".into(), title: "t".into(), artist: "a".into(), listeners: 1, playing: true };
        let all = [
            state,
            ToClient::List(vec![info; 3]).encode(),
            ToClient::Members(vec![(1, "m".into(), true); 3]).encode(),
            ToClient::Control { cmd: PartyControl::Play("q".into()), from: "f".into() }.encode(),
            ToClient::Refused { reason: 1, host: "h".into() }.encode(),
        ];
        for b in all {
            for n in 0..b.len() {
                assert_eq!(ToClient::decode(&b[..n]), None, "cut at {n}");
            }
            assert!(ToClient::decode(&b).is_some());
        }
        for tag in 0..=255u8 {
            for fill in [0x00, 0x01, 0x7F, 0xFF] {
                for len in [0, 1, 2, 17, 64, 1000] {
                    let mut b = vec![tag];
                    b.resize(1 + len, fill);
                    let _ = ToClient::decode(&b);
                    let _ = ToServer::decode(&b);
                }
            }
        }
    }

    fn song(t: &str) -> SongState {
        SongState { title: t.into(), artist: "A".into(), album: "".into(), duration_ms: 200_000, position_ms: 5000, playing: true, rate: 1.0 }
    }

    fn lists(out: &Out) -> Vec<(u128, Vec<PartyInfo>)> {
        out.iter().filter_map(|(to, m)| if let ToClient::List(l) = m { Some((*to, l.clone())) } else { None }).collect()
    }

    #[test]
    fn t_pty_1_wire() {
        for m in [ToServer::Start, ToServer::End, ToServer::Join(7 << 100 | 3), ToServer::Leave, ToServer::State(song("x"))] {
            assert_eq!(ToServer::decode(&m.encode()), Some(m));
        }
        let info = PartyInfo { host: 9, host_name: "Kim".into(), title: "Song".into(), artist: "Band".into(), listeners: 3, playing: true };
        let cs = [
            ToClient::Invite { host: "Kim".into() },
            ToClient::Joined { host: "Kim".into(), is_host: false },
            ToClient::State { host: "Kim".into(), members: 3, song: song("é") },
            ToClient::Ended,
            ToClient::Refused { reason: 1, host: "Kim".into() },
            ToClient::List(vec![info.clone(), PartyInfo { host: 1, ..info }]),
            ToClient::List(vec![]),
        ];
        for m in cs {
            let b = m.encode();
            assert_eq!(ToClient::decode(&b), Some(m));
            assert!(ToClient::decode(&b[..b.len() - 1]).is_none());
        }
        assert_eq!(ToServer::decode(&[5, 9]), None);
        assert_eq!(ToServer::decode(&[3, 1]), None);
        assert_eq!(ToServer::decode(&[]), None);
    }

    #[test]
    fn t_pty_2_several_parties() {
        let mut s = Server::default();
        let online = [1, 2, 3, 4];
        let out = s.handle(1, "One", ToServer::Start, &online, 0);
        assert!(out.contains(&(1, ToClient::Joined { host: "One".into(), is_host: true })));
        assert!(out.contains(&(2, ToClient::Invite { host: "One".into() })));
        assert_eq!(lists(&out).len(), 4, "everyone gets the list");
        let out = s.handle(2, "Two", ToServer::Start, &online, 0);
        let l = &lists(&out)[0].1;
        assert_eq!(l.iter().map(|p| p.host_name.as_str()).collect::<Vec<_>>(), vec!["One", "Two"]);
        // A second start by the same host is refused.
        assert_eq!(s.handle(1, "One", ToServer::Start, &online, 10)[0], (1, ToClient::Refused { reason: REFUSED_ALREADY_ON, host: "One".into() }));
        assert_eq!(s.count(), 2);
    }

    #[test]
    fn t_pty_3_join_moves() {
        let mut s = Server::default();
        let online = [1, 2, 3];
        assert_eq!(s.handle(3, "Three", ToServer::Join(1), &online, 0)[0], (3, ToClient::Refused { reason: REFUSED_NO_PARTY, host: String::new() }));
        s.handle(1, "One", ToServer::Start, &online, 0);
        s.handle(2, "Two", ToServer::Start, &online, 0);
        s.handle(1, "One", ToServer::State(song("x")), &online, 10);
        let out = s.handle(3, "Three", ToServer::Join(1), &online, 20);
        assert_eq!(out[0], (3, ToClient::Joined { host: "One".into(), is_host: false }));
        assert!(out.contains(&(3, ToClient::State { host: "One".into(), members: 2, song: song("x") })));
        // Moving to party 2 leaves party 1.
        s.handle(3, "Three", ToServer::Join(2), &online, 30);
        assert_eq!((s.members_of(1), s.members_of(2)), (1, 2));
        // A host joining another party ends their own.
        let out = s.handle(1, "One", ToServer::Join(2), &online, 40);
        assert_eq!(s.count(), 1);
        assert_eq!(s.members_of(2), 3);
        assert!(lists(&out).iter().all(|(_, l)| l.len() == 1));
    }

    #[test]
    fn t_pty_4_relay_and_list() {
        let mut s = Server::default();
        let online = [1, 2, 3];
        s.handle(1, "Host", ToServer::Start, &online, 0);
        s.handle(2, "Two", ToServer::Join(1), &online, 0);
        let out = s.handle(1, "Host", ToServer::State(song("y")), &online, 2000);
        let states: Vec<u128> = out.iter().filter(|(_, m)| matches!(m, ToClient::State { .. })).map(|o| o.0).collect();
        assert_eq!(states, vec![2]);
        assert_eq!(lists(&out)[0].1[0].title, "y", "a new song updates the list");
        // The same song again: relayed, but no new list.
        let out = s.handle(1, "Host", ToServer::State(song("y")), &online, 3000);
        assert!(lists(&out).is_empty());
        // A member's state is ignored.
        assert!(s.handle(2, "Two", ToServer::State(song("z")), &online, 3000).is_empty());
    }

    #[test]
    fn t_pty_5_sanitize() {
        let s = SongState { title: "a".repeat(500), position_ms: -5, rate: 9.0, ..song("") }.sanitize();
        assert_eq!(s.title.chars().count(), MAX_STR);
        assert_eq!(s.rate, 4.0);
        assert_eq!(s.position_ms, 0);
        assert_eq!(SongState { rate: f32::NAN, ..song("") }.sanitize().rate, 1.0);
    }

    #[test]
    fn t_pty_6_rate_limit() {
        let mut s = Server::default();
        s.handle(1, "Host", ToServer::Start, &[1, 2], 0);
        s.handle(2, "Two", ToServer::Join(1), &[1, 2], 0);
        let mut relayed = 0;
        for i in 0..20 {
            relayed += s.handle(1, "Host", ToServer::State(song("x")), &[1, 2], 100 + i).iter().filter(|(_, m)| matches!(m, ToClient::State { .. })).count();
        }
        // The Start counted as one of the 8 in that second.
        assert_eq!(relayed, 7);
    }

    #[test]
    fn t_pty_7_logout_and_leave() {
        let mut s = Server::default();
        s.handle(1, "Host", ToServer::Start, &[1, 2, 3], 0);
        s.handle(2, "Two", ToServer::Join(1), &[1, 2, 3], 0);
        s.handle(3, "Three", ToServer::Join(1), &[1, 2, 3], 0);
        s.logout(3, &[1, 2]);
        assert_eq!(s.members_of(1), 2);
        let out = s.handle(2, "Two", ToServer::Leave, &[1, 2], 2000);
        assert!(out.contains(&(2, ToClient::Ended)));
        s.handle(2, "Two", ToServer::Join(1), &[1, 2], 3000);
        let out = s.logout(1, &[2]);
        assert!(out.contains(&(2, ToClient::Ended)));
        assert_eq!(lists(&out), vec![(2, vec![])], "the list empties when the host leaves");
        assert_eq!(s.count(), 0);
        assert_eq!(s.login(5), vec![(5, ToClient::List(vec![]))]);
    }

    #[test]
    fn t_pty_8_same_song() {
        assert!(same_song("a|b|100", 200_000, "a|b|100", 201_500));
        assert!(!same_song("a|b|100", 200_000, "a|b|100", 205_000));
        assert!(!same_song("a|c|100", 200_000, "a|b|100", 200_000));
    }

    /// A hostile server's burst of Control packets: one slot, one thread, one control per cooldown.
    #[test]
    fn t_sec_control_burst() {
        use crate::logic::worker::Worker;
        use std::sync::mpsc;
        let (done, got) = mpsc::channel();
        let worker = Worker::new("t-control", 4, move |c: PartyControl| {
            let _ = done.send((c, std::thread::current().id()));
        });
        let mut slot = ControlSlot::new();
        // 10 000 packets inside one cooldown, a client tick after each.
        for i in 0..10_000 {
            let packet = ToClient::Control { cmd: PartyControl::Play(i.to_string()), from: "x".into() }.encode();
            let Some(ToClient::Control { cmd, from }) = ToClient::decode(&packet) else { panic!("decode") };
            slot.offer(cmd, from);
            if i == 0 {
                worker.push(slot.take(1000).unwrap().0);
            } else {
                assert!(slot.take(1000 + i % CONTROL_GAP_MS).is_none());
            }
        }
        // After the cooldown only the latest is left.
        worker.push(slot.take(1000 + CONTROL_GAP_MS).unwrap().0);
        assert!(slot.take(1000 + 10 * CONTROL_GAP_MS).is_none());
        let a = got.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        let b = got.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!((a.0, b.0), (PartyControl::Play("0".into()), PartyControl::Play("9999".into())));
        assert_eq!(a.1, b.1);
        assert!(got.recv_timeout(std::time::Duration::from_millis(100)).is_err());
    }

    #[test]
    fn t_sec_start_end_flood_invites_little() {
        let mut s = Server::default();
        let online = [1, 2];
        let invites = |out: Out| out.iter().filter(|(_, m)| matches!(m, ToClient::Invite { .. })).count();
        // A minute of Start/End toggles as fast as the message limit lets them through.
        let mut n = 0;
        for i in 0..480i64 {
            let msg = if i % 2 == 0 { ToServer::Start } else { ToServer::End };
            n += invites(s.handle(1, "A", msg, &online, i * 125));
        }
        // Two at once, then one every 5 s.
        assert_eq!(n, 13);
        assert_eq!(s.count(), 0, "End is never dropped");
        // Logging out and in again doesn't reset it.
        let mut n = 0;
        for i in 0..100 {
            n += invites(s.handle(3, "C", ToServer::Start, &online, 100_000 + i));
            s.logout(3, &online);
        }
        assert_eq!(n, 2 * online.len());
    }

    #[test]
    fn t_sec_invites_shown_are_capped() {
        let shown = |hosts: &dyn Fn(i64) -> String| {
            let mut gate = InviteGate::new();
            (0..1000).filter(|&i| gate.show(&hosts(i), 1000 + i)).count()
        };
        assert_eq!(shown(&|_| "A".into()), 1);
        assert_eq!(shown(&|i| format!("host {i}")), INVITES_PER_MINUTE);
        // Later ones show again.
        let mut gate = InviteGate::new();
        assert!(gate.show("A", 0));
        assert!(!gate.show("A", INVITE_REPEAT_MS - 1));
        assert!(gate.show("A", INVITE_REPEAT_MS));
        assert!(gate.show("A", 100_000));
    }

    /// Quick +10 s presses inside one cooldown add up instead of replacing each other.
    #[test]
    fn t_sec_seeks_add_up() {
        let mut slot = ControlSlot::new();
        let seek = |slot: &mut ControlSlot, ms| slot.offer(PartyControl::SeekBy(ms), "x".into());
        let mut now = 1000;
        let mut take = |slot: &mut ControlSlot| {
            now += CONTROL_GAP_MS;
            slot.take(now).map(|c| c.0)
        };
        for ms in [10_000, 10_000, 10_000, -10_000] {
            seek(&mut slot, ms);
        }
        assert_eq!(take(&mut slot), Some(PartyControl::SeekBy(20_000)));
        // Done seeks don't count again.
        seek(&mut slot, 10_000);
        assert_eq!(take(&mut slot), Some(PartyControl::SeekBy(10_000)));
        for sign in [1, -1] {
            for _ in 0..1000 {
                seek(&mut slot, sign * 10_000);
            }
            assert_eq!(take(&mut slot), Some(PartyControl::SeekBy(sign * MAX_SEEK_MS)));
        }
        seek(&mut slot, i64::MAX);
        seek(&mut slot, i64::MAX);
        assert_eq!(take(&mut slot), Some(PartyControl::SeekBy(MAX_SEEK_MS)));
        // Seeks that cancel out are dropped, and a seek by nothing replaces nothing.
        seek(&mut slot, 10_000);
        seek(&mut slot, -10_000);
        assert_eq!(take(&mut slot), None);
        slot.offer(PartyControl::Next, "x".into());
        seek(&mut slot, 0);
        assert_eq!(take(&mut slot), Some(PartyControl::Next));
        seek(&mut slot, 0);
        assert_eq!(take(&mut slot), None);
        // Another command replaces a waiting seek, and the other way round.
        seek(&mut slot, 10_000);
        slot.offer(PartyControl::Next, "x".into());
        assert_eq!(take(&mut slot), Some(PartyControl::Next));
        slot.offer(PartyControl::Next, "x".into());
        seek(&mut slot, 10_000);
        assert_eq!(take(&mut slot), Some(PartyControl::SeekBy(10_000)));
    }

    #[test]
    fn t_par_cohost() {
        let mut s = Server::default();
        let online = [1u128, 2, 3];
        s.handle(1, "Host", ToServer::Start, &online, 0);
        s.handle(2, "Bee", ToServer::Join(1), &online, 0);
        s.handle(3, "Cat", ToServer::Join(1), &online, 0);
        // Not a co-host yet: control is dropped.
        let out = s.handle(2, "Bee", ToServer::Control(PartyControl::Next), &online, 2000);
        assert!(out.is_empty());
        // Only the host can make co-hosts.
        assert!(s.handle(3, "Cat", ToServer::SetCoHost(2, true), &online, 2000).is_empty());
        let out = s.handle(1, "Host", ToServer::SetCoHost(2, true), &online, 2000);
        assert!(out.contains(&(2, ToClient::Role { co_host: true })));
        assert!(out.contains(&(1, ToClient::Members(vec![(2, "Bee".into(), true), (3, "Cat".into(), false)]))));
        let out = s.handle(2, "Bee", ToServer::Control(PartyControl::SeekBy(10_000)), &online, 4000);
        assert_eq!(out, vec![(1, ToClient::Control { cmd: PartyControl::SeekBy(10_000), from: "Bee".into() })]);
        // Handover: Cat hosts, everyone is told.
        let out = s.handle(1, "Host", ToServer::Handover(3), &online, 6000);
        assert!(out.contains(&(3, ToClient::Joined { host: "Cat".into(), is_host: true })));
        assert!(out.contains(&(1, ToClient::Joined { host: "Cat".into(), is_host: false })));
        assert_eq!(s.members_of(3), 3);
        assert_eq!(s.members_of(1), 0);
        // Wire round trip.
        for m in [ToServer::Handover(7), ToServer::SetCoHost(9, true), ToServer::Control(PartyControl::Play("song".into()))] {
            assert_eq!(ToServer::decode(&m.encode()), Some(m));
        }
        for m in [ToClient::Members(vec![(5, "A".into(), true)]), ToClient::Role { co_host: false }, ToClient::Control { cmd: PartyControl::PlayPause, from: "B".into() }] {
            assert_eq!(ToClient::decode(&m.encode()), Some(m));
        }
    }
}
