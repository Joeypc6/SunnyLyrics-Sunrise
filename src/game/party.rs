//! The listening party on Sunrise (spec 04): two optional payload channels, the server's party, and the client's
//! sends (the host's song every second and on each change).

use super::settings::MOD_ID;
use super::tr;
use crate::engine;
use crate::logic::party::{self, Server, ToClient, ToServer};
use crate::sunrise::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct ServerSide {
    party: Server,
    /// Online players with their names (from the login hooks).
    online: HashMap<u128, String>,
}

static SERVER: Mutex<Option<ServerSide>> = Mutex::new(None);

fn server<R>(f: impl FnOnce(&mut ServerSide) -> R) -> R {
    let mut g = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| ServerSide { party: Server::default(), online: HashMap::new() }))
}

/// The panel must remount its buttons (the party changed while it is open).
pub static PANEL_DIRTY: AtomicBool = AtomicBool::new(false);

/// An unasked-for host role is logged once.
static WARNED: AtomicBool = AtomicBool::new(false);
/// Whether an offer of the hosting was open at the last tick (the panel remounts when it runs out).
static OFFER_OPEN: AtomicBool = AtomicBool::new(false);

static INVITES: Mutex<party::InviteGate> = Mutex::new(party::InviteGate::new());

struct ServerIn;
struct ClientIn;

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    // Optional: clients and servers without Sunny Lyrics connect as usual.
    let mut reg = payloads.registrar("2").optional();
    reg.play_to_server(PayloadId(party::C2S.into()), Arc::new(ServerIn));
    reg.play_to_client(PayloadId(party::S2C.into()), Some(Arc::new(ClientIn)));
}

// ---- Server ------------------------------------------------------------------------------------------------------

fn deliver(host: &mut dyn ServerHost, out: party::Out) {
    for (to, msg) in out {
        if let Some(p) = host.player(to) {
            let _ = p.send_payload(host, &PayloadId(party::S2C.into()), PayloadBytes(msg.encode()));
        }
    }
}

impl IPayloadHandler for ServerIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let Some(msg) = ToServer::decode(&payload.0) else { return Ok(()) };
        let now = crate::platform::now_ms();
        let out = server(|s| {
            let name = s.online.get(&uuid).cloned().unwrap_or_else(|| "?".into());
            let online: Vec<u128> = s.online.keys().copied().collect();
            s.party.handle(uuid, &name, msg, &online, now)
        });
        deliver(host, out);
        Ok(())
    }
}

pub fn server_starting() {
    *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn logged_in(host: &mut dyn ServerHost, player: u128, name: &str) {
    let out = server(|s| {
        s.online.insert(player, name.to_string());
        s.party.login(player)
    });
    deliver(host, out);
}

pub fn logged_out(host: &mut dyn ServerHost, player: u128) {
    let out = server(|s| {
        s.online.remove(&player);
        let online: Vec<u128> = s.online.keys().copied().collect();
        s.party.logout(player, &online)
    });
    deliver(host, out);
}

// ---- Client ------------------------------------------------------------------------------------------------------

impl IPayloadHandler for ClientIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Some(msg) = ToClient::decode(&payload.0) else { return Ok(()) };
        let mut note: Option<String> = None;
        match msg {
            ToClient::Invite { host } => {
                if !INVITES.lock().unwrap_or_else(|e| e.into_inner()).show(&host, crate::platform::now_ms()) {
                    return Ok(());
                }
                note = Some(tr("sunnylyrics.party.invite", "♪ %s started a listening party: open the Lyrics panel to join").replace("%s", &host));
                engine::party_invite(host);
            }
            ToClient::Joined { host, is_host } => {
                let text = if is_host {
                    tr("sunnylyrics.party.started", "Your listening party is on")
                } else {
                    tr("sunnylyrics.party.joined", "Listening with %s").replace("%s", &host)
                };
                note = Some(match engine::party_joined(host, is_host) {
                    engine::Joined::Applied => text,
                    engine::Joined::Offered => tr("sunnylyrics.party.offered", "You're offered the party's hosting: open the Lyrics panel to accept"),
                    engine::Joined::Ignored => {
                        if !WARNED.swap(true, Ordering::Relaxed) {
                            eprintln!("sunnylyrics: ignored a party host role this player never asked for");
                        }
                        return Ok(());
                    }
                });
                LAST_SENT.lock().unwrap_or_else(|e| e.into_inner()).take();
            }
            ToClient::State { host, members, song } => {
                // Every second while in a party: no panel remount for these.
                engine::party_state(host, members, song);
                return Ok(());
            }
            ToClient::List(list) => engine::party_list(list),
            ToClient::Members(list) => engine::party_members(list),
            ToClient::Role { co_host } => {
                note = Some(if co_host {
                    tr("sunnylyrics.party.co_host_on", "You can now control the party's music")
                } else {
                    tr("sunnylyrics.party.co_host_off", "You no longer control the party's music")
                });
                engine::party_role(co_host);
            }
            ToClient::Control { cmd, from } => {
                // A co-host's request: our own player does it, as if we'd pressed the button.
                if engine::is_host() {
                    CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).offer(cmd, from);
                }
                return Ok(());
            }
            ToClient::Ended => {
                note = Some(tr("sunnylyrics.party.ended", "The listening party has ended"));
                engine::party_ended();
            }
            ToClient::Refused { reason, .. } => {
                engine::party_refused();
                note = Some(if reason == party::REFUSED_ALREADY_ON {
                    tr("sunnylyrics.party.already_on", "You're already hosting a party")
                } else {
                    tr("sunnylyrics.party.none", "That party has ended")
                });
            }
        }
        PANEL_DIRTY.store(true, Ordering::Relaxed);
        if let Some(n) = note
            && let Ok(h) = cx.client_host()
        {
            let _ = h.set_overlay_message(Text::literal(n), false);
        }
        Ok(())
    }
}

/// Whether the server takes party messages (it has Sunny Lyrics).
pub fn server_has_party(host: &dyn ClientHost) -> bool {
    host.has_channel(&PayloadId(party::C2S.into()))
}

pub fn send(host: &mut dyn ClientHost, msg: ToServer) {
    engine::party_asked(&msg);
    let _ = host.send_payload_to_server(&PayloadId(party::C2S.into()), PayloadBytes(msg.encode()));
}

/// The panel's "Accept hosting".
pub fn accept_hosting(host: &mut dyn ClientHost) {
    if engine::accept_hosting(crate::platform::now_ms()) {
        LAST_SENT.lock().unwrap_or_else(|e| e.into_inner()).take();
        PANEL_DIRTY.store(true, Ordering::Relaxed);
        let _ = host.set_overlay_message(Text::literal(tr("sunnylyrics.party.started", "Your listening party is on")), false);
    }
}

/// Co-hosts' requests waiting for the client tick (which has a mutable host): the latest one only.
static CONTROLS: Mutex<party::ControlSlot> = Mutex::new(party::ControlSlot::new());

/// Client tick: do the co-hosts' latest request on our player, at most one per cooldown.
fn run_controls(host: &mut dyn ClientHost) {
    // Only a host does them: one still waiting when the party ends or passes on is dropped.
    if !engine::is_host() {
        CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    }
    let todo = CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).take(crate::platform::now_ms());
    let Some((cmd, from)) = todo else { return };
    use crate::platform::Control;
    let what = match cmd {
        party::PartyControl::Previous => Some(Control::Previous),
        party::PartyControl::PlayPause => Some(Control::PlayPause),
        party::PartyControl::Next => Some(Control::Next),
        party::PartyControl::SeekBy(ms) => Some(Control::SeekBy(ms)),
        party::PartyControl::Play(q) => {
            super::panel::play_for_party(q);
            None
        }
    };
    if let Some(c) = what {
        crate::platform::control(c);
    }
    let _ = host.set_overlay_message(Text::literal(tr("sunnylyrics.party.controlled", "%s changed the music").replace("%s", &from)), false);
}

/// A party control from this player: done on our own player when we host, sent to the host when we're a co-host.
pub fn control(host: &mut dyn ClientHost, cmd: party::PartyControl) {
    if engine::is_host() || !engine::snap(0).party.as_ref().is_some_and(|p| p.co_host) {
        let c = match cmd {
            party::PartyControl::Previous => crate::platform::Control::Previous,
            party::PartyControl::PlayPause => crate::platform::Control::PlayPause,
            party::PartyControl::Next => crate::platform::Control::Next,
            party::PartyControl::SeekBy(ms) => crate::platform::Control::SeekBy(ms),
            party::PartyControl::Play(q) => {
                super::panel::play_for_party(q);
                return;
            }
        };
        super::player_control(host, c);
    } else {
        send(host, ToServer::Control(cmd));
    }
}

/// What the host last sent: (wall ms, title, playing, epoch).
static LAST_SENT: Mutex<Option<(i64, String, bool, u64)>> = Mutex::new(None);

/// Client tick: the host sends its song every second and at once on a change; an open panel remounts on news.
pub fn client_tick(host: &mut dyn ClientHost, offset_ms: i64) {
    let open = engine::host_offer();
    if OFFER_OPEN.swap(open, Ordering::Relaxed) != open {
        PANEL_DIRTY.store(true, Ordering::Relaxed);
    }
    if PANEL_DIRTY.swap(false, Ordering::Relaxed) && host.mod_screen() == Some(MOD_ID) {
        super::panel::refresh(host);
    }
    run_controls(host);
    if !engine::is_host() {
        return;
    }
    let now = crate::platform::now_ms();
    let state = engine::host_state();
    let epoch = engine::snap(offset_ms).epoch;
    let mut last = LAST_SENT.lock().unwrap_or_else(|e| e.into_inner());
    let due = match &*last {
        None => true,
        Some((at, title, playing, ep)) => now - at >= 1000 || *title != state.title || *playing != state.playing || *ep != epoch,
    };
    if due {
        *last = Some((now, state.title.clone(), state.playing, epoch));
        drop(last);
        send(host, ToServer::State(state));
    }
}

/// Leaving a server: forget the party on this client.
pub fn logging_out() {
    CONTROLS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    engine::party_reset();
    LAST_SENT.lock().unwrap_or_else(|e| e.into_inner()).take();
}
