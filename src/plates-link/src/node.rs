//! The link's loop: one task that owns the paired list, the links, and the pairing under way,
//! and hears from the rack's commands, from the endpoint's incoming connections, and from the
//! tasks that read and write each link.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    str::FromStr,
    sync::{Arc, RwLock},
    time::{Duration, SystemTime},
};

use iroh::{
    Endpoint, EndpointId, RelayMap, RelayMode, RelayUrl,
    address_lookup::memory::MemoryLookup,
    endpoint::{AfterHandshakeOutcome, Connection, ConnectionError, EndpointHooks, presets},
};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use n0_future::StreamExt;
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};

use crate::{
    Command, Config, Event, LinkState, Pairing, Peer, Relay, Request, files,
    pair::{self, AskEnd, Asked, DIAL_WAIT, Me, Refusal, TRIES},
    wire::{self, DUPLICATE, LINK_ALPN, LinkMsg, NOT_PAIRED, PAIR_ALPN},
};
/// The wait before the first redial after a link closes, which doubles after each failed dial up
/// to `LONGEST_WAIT` (record/areas/link/01-link.md, "The link").
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// How long a computer you declined is turned away.
const DECLINE_HOLDS: Duration = Duration::from_secs(10 * 60);
/// Once a pairing succeeds, the asker dials at once, and the asked waits this long before it
/// dials too. The asker lets the asked in only once it reads `Done`, so a dial from the asked
/// that came first would be turned away with the code that means unpaired, and the asked would
/// forget the computer it just paired.
const ASKED_DIALS_AFTER: Duration = Duration::from_secs(5);
/// How new a link has to be for the duplicate-connection tie-break to keep it over a newer one.
/// A computer dials only while it has no link, so a dial that meets an older link here means the
/// other computer lost that link, as when it quit or restarted within this one's idle timeout,
/// and the new connection replaces it.
const DUPLICATE_WITHIN: Duration = Duration::from_secs(5);

/// How the endpoint is built. Plates builds it from its settings, and the tests build one that
/// reaches only the other test endpoint, through addresses they hand it, so no test leaves the
/// computer.
#[derive(Default)]
pub struct Options {
    pub local: Option<MemoryLookup>,
}

/// Closes a `plates/link/1` connection from an endpoint that isn't paired, before either side
/// sends anything. Any endpoint may open `plates/pair/1`.
#[derive(Debug, Clone)]
struct Gate {
    allowed: Arc<RwLock<HashSet<EndpointId>>>,
}

impl EndpointHooks for Gate {
    async fn after_handshake(&self, conn: &Connection) -> AfterHandshakeOutcome {
        let paired = self
            .allowed
            .read()
            .is_ok_and(|allowed| allowed.contains(&conn.remote_id()));
        if conn.alpn() == LINK_ALPN && !paired {
            AfterHandshakeOutcome::Reject {
                error_code: NOT_PAIRED.into(),
                reason: b"not paired".to_vec(),
            }
        } else {
            AfterHandshakeOutcome::accept()
        }
    }
}

/// What the link's own tasks tell its loop.
enum Internal {
    /// A connection on `plates/link/1`, which this end dialed or accepted.
    Connected {
        conn: Connection,
        dialed: bool,
    },
    DialFailed {
        peer: EndpointId,
    },
    Message {
        peer: EndpointId,
        conn: usize,
        msg: LinkMsg,
    },
    Closed {
        peer: EndpointId,
        conn: usize,
        error: ConnectionError,
    },
    Path {
        peer: EndpointId,
        conn: usize,
        state: LinkState,
    },
    Asked(Asked),
    AskEnded {
        peer: EndpointId,
        serial: u64,
        end: AskEnd,
    },
    Found(EndpointId),
    Lost(EndpointId),
    Named {
        peer: EndpointId,
        name: Option<String>,
    },
}

/// A link to a paired computer that's up.
struct Live {
    conn: Connection,
    /// The endpoint that dialed it, which decides which of two connections stays.
    dialer: EndpointId,
    /// When it opened, which the duplicate-connection tie-break reads.
    opened: Instant,
    out: mpsc::UnboundedSender<LinkMsg>,
    /// Whether the other computer's `hello` has arrived. The link reports `Direct` or `Relay`
    /// only after it has, so a connection the other end has already lost doesn't show as up.
    heard: bool,
    /// Whether the other computer's last `hello` wanted this computer's sessions.
    wants: bool,
    /// Whether that `hello` came before the rack's first publish, so the first publish owes it
    /// every session at once.
    owed: bool,
    /// The sessions last sent, which the next publish is diffed against.
    sent: BTreeMap<String, serde_json::Value>,
    /// The reads last sent, which the next change of the rack's reads is diffed against.
    sent_reads: BTreeMap<String, u64>,
    tasks: Vec<JoinHandle<()>>,
}

impl Live {
    fn send(&self, msg: LinkMsg) {
        let _ = self.out.send(msg);
    }

    fn end(self, code: u32, reason: &[u8]) {
        self.conn.close(code.into(), reason);
        for task in self.tasks {
            task.abort();
        }
    }
}

/// The pairing this computer started, as the asker.
struct Asking {
    serial: u64,
    cancel: mpsc::UnboundedSender<()>,
}

/// The request to pair this computer shows, as the asked.
struct Open {
    request: Request,
    answers: mpsc::UnboundedSender<pair::Answer>,
}

pub struct Node {
    ep: Endpoint,
    mdns: Option<MdnsAddressLookup>,
    me: Me,
    paired_file: PathBuf,
    events: async_channel::Sender<Event>,
    allowed: Arc<RwLock<HashSet<EndpointId>>>,
    started: SystemTime,
    /// The paired list `bind` loaded, which `run` takes as it starts.
    loaded: Vec<Peer>,
}

/// What the loop keeps between messages.
#[derive(Default)]
struct State {
    paired: Vec<Peer>,
    /// The sessions the rack last published, or `None` before its first publish, when this
    /// computer doesn't yet know its sessions and so can't send them.
    published: Option<BTreeMap<String, serde_json::Value>>,
    /// Each paired computer's sessions whose turn you read here, each with the `turned_at` the
    /// session took its state at on that computer's clock, as the rack last gave them.
    reads: HashMap<EndpointId, BTreeMap<String, u64>>,
    /// The serial the next pairing this computer starts takes.
    next_pairing: u64,
    links: HashMap<EndpointId, Live>,
    dials: HashMap<EndpointId, JoinHandle<()>>,
    states: HashMap<EndpointId, LinkState>,
    asking: Option<Asking>,
    open: Option<Open>,
    next_request: u64,
    declined: HashMap<EndpointId, Instant>,
    browsing: Option<JoinHandle<()>>,
    nearby: BTreeMap<EndpointId, String>,
    naming: HashSet<EndpointId>,
}

fn path_state(conn: &Connection) -> Option<LinkState> {
    conn.paths().iter().find(|p| p.is_selected()).map(|p| {
        if p.is_relay() {
            LinkState::Relay
        } else {
            LinkState::Direct
        }
    })
}

/// Whether the other end closed the connection with `code`.
fn closed_with(error: &ConnectionError, code: u32) -> bool {
    matches!(error, ConnectionError::ApplicationClosed(close) if close.error_code == code.into())
}

impl Node {
    pub async fn bind(
        config: Config,
        options: Options,
        events: async_channel::Sender<Event>,
    ) -> Result<Node, String> {
        let key = files::key(&files::key_path(&config.data_dir)).map_err(|e| e.to_string())?;
        let paired = files::load_paired(&files::paired_path(&config.data_dir));
        let allowed = Arc::new(RwLock::new(
            paired
                .iter()
                .filter_map(|p| EndpointId::from_str(&p.id).ok())
                .collect::<HashSet<_>>(),
        ));
        let builder = if options.local.is_some() {
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
        } else {
            match &config.relay {
                Relay::N0 => Endpoint::builder(presets::N0),
                Relay::Off => Endpoint::builder(presets::N0DisableRelay),
                Relay::Custom(url) => {
                    let url = RelayUrl::from_str(url)
                        .map_err(|e| format!("the relay setting {url:?} isn't a URL: {e}"))?;
                    Endpoint::builder(presets::N0)
                        .relay_mode(RelayMode::Custom(RelayMap::from(url)))
                }
            }
        };
        let gate = Gate {
            allowed: allowed.clone(),
        };
        let ep = builder
            .secret_key(key)
            .alpns(vec![PAIR_ALPN.to_vec(), LINK_ALPN.to_vec()])
            .hooks(gate)
            .bind()
            .await
            .map_err(|e| e.to_string())?;
        let lookup = ep.address_lookup().map_err(|e| e.to_string())?;
        let mdns = match options.local {
            Some(memory) => {
                lookup.add(memory);
                None
            }
            None => {
                let mdns = MdnsAddressLookup::builder()
                    .build(ep.id())
                    .map_err(|e| e.to_string())?;
                lookup.add(mdns.clone());
                Some(mdns)
            }
        };
        let node = Node {
            ep,
            mdns,
            me: Me {
                name: config.name,
                os: config.os,
            },
            paired_file: files::paired_path(&config.data_dir),
            events,
            allowed,
            started: SystemTime::now(),
            loaded: paired,
        };
        node.emit(Event::Ready {
            id: node.ep.id().to_string(),
        });
        node.emit(Event::Paired(node.loaded.clone()));
        Ok(node)
    }

    /// This endpoint's addresses, which a test hands the other test endpoint.
    #[cfg(test)]
    pub fn addr(&self) -> iroh::EndpointAddr {
        self.ep.addr()
    }

    fn emit(&self, event: Event) {
        let _ = self.events.try_send(event);
    }

    pub async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let (internal, mut inbox) = mpsc::unbounded_channel();
        let mut state = State {
            paired: std::mem::take(&mut self.loaded),
            ..State::default()
        };
        for peer in state.paired.clone() {
            let Ok(id) = EndpointId::from_str(&peer.id) else {
                continue;
            };
            self.set_state(
                &mut state,
                id,
                LinkState::Down {
                    since: self.started,
                },
            );
            self.dial(&mut state, &internal, id, Duration::ZERO);
        }
        let shut = loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Shutdown(done)) => break Some(done),
                    Some(command) => self.command(&mut state, &internal, command),
                    None => break None,
                },
                Some(message) = inbox.recv() => self.internal(&mut state, &internal, message),
                incoming = self.ep.accept() => match incoming {
                    Some(incoming) => self.accept(incoming, &internal),
                    None => break None,
                },
            }
        };
        // A link ended with a code other than the one that means unpaired, so the other computer
        // dims this one's tiles and dials again.
        for (_, live) in state.links.drain() {
            live.end(0, b"quit");
        }
        for (_, dial) in state.dials.drain() {
            dial.abort();
        }
        if let Some(task) = state.browsing.take() {
            task.abort();
        }
        self.ep.close().await;
        if let Some(done) = shut {
            let _ = done.send(());
        }
    }

    fn accept(
        &self,
        incoming: iroh::endpoint::Incoming,
        internal: &mpsc::UnboundedSender<Internal>,
    ) {
        let internal = internal.clone();
        let me = self.me.clone();
        let me_id = self.ep.id();
        tokio::spawn(async move {
            let Ok(conn) = incoming.await else {
                return;
            };
            if conn.alpn() == PAIR_ALPN {
                let (asked, mut asks) = mpsc::unbounded_channel();
                let forward = internal.clone();
                tokio::spawn(async move {
                    while let Some(a) = asks.recv().await {
                        if forward.send(Internal::Asked(a)).is_err() {
                            break;
                        }
                    }
                });
                pair::answer(conn, me, me_id, asked).await;
            } else if conn.alpn() == LINK_ALPN {
                let _ = internal.send(Internal::Connected {
                    conn,
                    dialed: false,
                });
            }
        });
    }

    fn peer_index(state: &State, id: &EndpointId) -> Option<usize> {
        let hex = id.to_string();
        state.paired.iter().position(|p| p.id == hex)
    }

    fn save(&self, state: &State) {
        files::save_paired(&self.paired_file, &state.paired);
        if let Ok(mut allowed) = self.allowed.write() {
            *allowed = state
                .paired
                .iter()
                .filter_map(|p| EndpointId::from_str(&p.id).ok())
                .collect();
        }
        self.emit(Event::Paired(state.paired.clone()));
    }

    fn set_state(&self, state: &mut State, peer: EndpointId, to: LinkState) {
        if state.states.get(&peer) == Some(&to) {
            return;
        }
        // A link that's down stays down since it first went down.
        if let (Some(LinkState::Down { .. }), LinkState::Down { .. }) =
            (state.states.get(&peer), to)
        {
            return;
        }
        state.states.insert(peer, to);
        self.emit(Event::Link {
            peer: peer.to_string(),
            state: to,
        });
    }

    /// Dials `peer` after `delay`, and again after each failed dial, waiting twice as long each
    /// time up to `LONGEST_WAIT`, until a link to it is up.
    fn dial(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        peer: EndpointId,
        delay: Duration,
    ) {
        if state.links.contains_key(&peer)
            || state.dials.get(&peer).is_some_and(|d| !d.is_finished())
        {
            return;
        }
        let ep = self.ep.clone();
        let internal = internal.clone();
        let task = tokio::spawn(async move {
            sleep(delay).await;
            let mut wait = FIRST_WAIT;
            loop {
                if let Ok(Ok(conn)) = timeout(DIAL_WAIT, ep.connect(peer, LINK_ALPN)).await {
                    let _ = internal.send(Internal::Connected { conn, dialed: true });
                    return;
                }
                if internal.send(Internal::DialFailed { peer }).is_err() {
                    return;
                }
                sleep(wait).await;
                wait = (wait * 2).min(LONGEST_WAIT);
            }
        });
        state.dials.insert(peer, task);
    }

    fn command(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        command: Command,
    ) {
        match command {
            Command::Publish(sessions) => {
                let published: BTreeMap<_, _> = sessions.into_iter().collect();
                for live in state.links.values_mut() {
                    if live.owed {
                        send_all(live, &published);
                    } else if live.wants {
                        send_changes(live, &published);
                    }
                }
                state.published = Some(published);
            }
            Command::Reads(reads) => {
                state.reads = reads
                    .into_iter()
                    .filter_map(|(peer, reads)| Some((EndpointId::from_str(&peer).ok()?, reads)))
                    .collect();
                for (peer, live) in &mut state.links {
                    send_reads(live, state.reads.get(peer));
                }
            }
            Command::SetShown(peer, shown) => {
                let Some(p) = state.paired.iter_mut().find(|p| p.id == peer) else {
                    return;
                };
                if p.shown == shown {
                    return;
                }
                p.shown = shown;
                self.save(state);
                if let Some(live) = EndpointId::from_str(&peer)
                    .ok()
                    .and_then(|id| state.links.get(&id))
                {
                    live.send(self.hello(shown));
                }
            }
            Command::Pair(text) => self.start_pairing(state, internal, text),
            Command::CancelPairing => {
                if let Some(asking) = &state.asking {
                    let _ = asking.cancel.send(());
                }
            }
            Command::TypeCode(id, digits) => {
                if let Some(open) = state.open.as_ref().filter(|o| o.request.id == id) {
                    let _ = open.answers.send(pair::Answer::Typed(digits));
                }
            }
            Command::Decline(id) => {
                if let Some(open) = state.open.as_ref().filter(|o| o.request.id == id) {
                    let _ = open.answers.send(pair::Answer::Decline);
                }
            }
            Command::Unpair(peer) => {
                let Ok(id) = EndpointId::from_str(&peer) else {
                    return;
                };
                self.forget(state, id);
            }
            Command::Browse(on) => self.browse(state, internal, on),
            // `run` takes this one itself, since it ends the loop.
            Command::Shutdown(_) => {}
        }
    }

    fn hello(&self, wants: bool) -> LinkMsg {
        LinkMsg::Hello {
            name: self.me.name.clone(),
            os: self.me.os,
            wants,
        }
    }

    fn start_pairing(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        text: String,
    ) {
        state.next_pairing += 1;
        let serial = state.next_pairing;
        let Ok(peer) = EndpointId::from_str(&text) else {
            self.emit(Event::Pairing(Pairing::Ended {
                peer: text,
                why: "not an ID".to_string(),
                serial,
            }));
            return;
        };
        if peer == self.ep.id() {
            self.emit(Event::Pairing(Pairing::Ended {
                peer: text,
                why: "this computer".to_string(),
                serial,
            }));
            return;
        }
        if let Some(asking) = state.asking.take() {
            let _ = asking.cancel.send(());
        }
        let code = pair::new_code();
        self.emit(Event::Pairing(Pairing::Code {
            peer: peer.to_string(),
            code: code.clone(),
            serial,
        }));
        let (cancel, canceled) = mpsc::unbounded_channel();
        state.asking = Some(Asking { serial, cancel });
        let ep = self.ep.clone();
        let me = self.me.clone();
        let internal = internal.clone();
        tokio::spawn(async move {
            let end = pair::ask(ep, me, peer, code, canceled).await;
            let _ = internal.send(Internal::AskEnded { peer, serial, end });
        });
    }

    fn browse(&self, state: &mut State, internal: &mpsc::UnboundedSender<Internal>, on: bool) {
        // While the page is closed, mDNS's `Expired` events go unheard, so the list it found
        // goes with it, and the next look starts afresh.
        if !on {
            if let Some(task) = state.browsing.take() {
                task.abort();
            }
            state.nearby.clear();
            state.naming.clear();
            return;
        }
        self.emit(Event::Nearby(nearby_list(state)));
        if state.browsing.is_some() {
            return;
        }
        let Some(mdns) = self.mdns.clone() else {
            return;
        };
        let internal = internal.clone();
        state.browsing = Some(tokio::spawn(async move {
            let mut found = mdns.subscribe().await;
            while let Some(event) = found.next().await {
                let sent = match event {
                    DiscoveryEvent::Discovered { endpoint_info, .. } => {
                        internal.send(Internal::Found(endpoint_info.endpoint_id))
                    }
                    DiscoveryEvent::Expired { endpoint_id } => {
                        internal.send(Internal::Lost(endpoint_id))
                    }
                    _ => Ok(()),
                };
                if sent.is_err() {
                    break;
                }
            }
        }));
    }

    /// Saves a computer you just paired, and dials it after `dial_after`.
    fn add_peer(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        peer: EndpointId,
        (name, os): (String, crate::Os),
        dial_after: Duration,
    ) {
        match Self::peer_index(state, &peer) {
            Some(i) => {
                state.paired[i].name = name;
                state.paired[i].os = os;
            }
            None => state.paired.push(Peer {
                id: peer.to_string(),
                name,
                os,
                shown: true,
            }),
        }
        self.save(state);
        if state.nearby.remove(&peer).is_some() {
            self.emit(Event::Nearby(nearby_list(state)));
        }
        state.states.remove(&peer);
        self.set_state(
            state,
            peer,
            LinkState::Down {
                since: SystemTime::now(),
            },
        );
        self.dial(state, internal, peer, dial_after);
    }

    /// Forgets `peer`, and closes its link with the code that tells it to forget this computer.
    fn forget(&self, state: &mut State, peer: EndpointId) {
        let Some(i) = Self::peer_index(state, &peer) else {
            return;
        };
        state.paired.remove(i);
        self.save(state);
        if let Some(live) = state.links.remove(&peer) {
            live.end(NOT_PAIRED, b"unpaired");
        }
        if let Some(dial) = state.dials.remove(&peer) {
            dial.abort();
        }
        state.states.remove(&peer);
    }

    fn internal(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        message: Internal,
    ) {
        match message {
            Internal::Connected { conn, dialed } => self.connected(state, internal, conn, dialed),
            Internal::DialFailed { peer } => {
                if !state.links.contains_key(&peer) && Self::peer_index(state, &peer).is_some() {
                    self.set_state(
                        state,
                        peer,
                        LinkState::Down {
                            since: SystemTime::now(),
                        },
                    );
                }
            }
            Internal::Message { peer, conn, msg } => {
                if state
                    .links
                    .get(&peer)
                    .is_some_and(|l| l.conn.stable_id() == conn)
                {
                    self.message(state, peer, msg);
                }
            }
            Internal::Closed { peer, conn, error } => {
                if !state
                    .links
                    .get(&peer)
                    .is_some_and(|l| l.conn.stable_id() == conn)
                {
                    return;
                }
                if let Some(live) = state.links.remove(&peer) {
                    live.end(0, b"closed");
                }
                if closed_with(&error, NOT_PAIRED) {
                    // The other computer unpaired this one.
                    self.forget(state, peer);
                    return;
                }
                if !closed_with(&error, DUPLICATE) {
                    self.set_state(
                        state,
                        peer,
                        LinkState::Down {
                            since: SystemTime::now(),
                        },
                    );
                }
                self.dial(state, internal, peer, FIRST_WAIT);
            }
            Internal::Path {
                peer,
                conn,
                state: to,
            } => {
                if state
                    .links
                    .get(&peer)
                    .is_some_and(|l| l.conn.stable_id() == conn && l.heard)
                {
                    self.set_state(state, peer, to);
                }
            }
            Internal::Asked(asked) => self.asked(state, internal, asked),
            Internal::AskEnded { peer, serial, end } => {
                if state.asking.as_ref().is_some_and(|a| a.serial == serial) {
                    state.asking = None;
                }
                match end {
                    AskEnd::Paired { name, os } => {
                        self.add_peer(state, internal, peer, (name, os), Duration::ZERO);
                        self.emit(Event::Pairing(Pairing::Done {
                            peer: peer.to_string(),
                            serial,
                        }));
                    }
                    AskEnd::Ended(why) => self.emit(Event::Pairing(Pairing::Ended {
                        peer: peer.to_string(),
                        why,
                        serial,
                    })),
                }
            }
            Internal::Found(peer) => {
                let known = peer == self.ep.id()
                    || Self::peer_index(state, &peer).is_some()
                    || state.nearby.contains_key(&peer)
                    || !state.naming.insert(peer);
                if known {
                    return;
                }
                let ep = self.ep.clone();
                let internal = internal.clone();
                tokio::spawn(async move {
                    let name = pair::ask_name(&ep, peer).await.map(|(name, _)| name);
                    let _ = internal.send(Internal::Named { peer, name });
                });
            }
            Internal::Named { peer, name } => {
                state.naming.remove(&peer);
                if let Some(name) = name.filter(|_| Self::peer_index(state, &peer).is_none()) {
                    state.nearby.insert(peer, name);
                    self.emit(Event::Nearby(nearby_list(state)));
                }
            }
            Internal::Lost(peer) => {
                if state.nearby.remove(&peer).is_some() {
                    self.emit(Event::Nearby(nearby_list(state)));
                }
            }
        }
    }

    fn connected(
        &self,
        state: &mut State,
        internal: &mpsc::UnboundedSender<Internal>,
        conn: Connection,
        dialed: bool,
    ) {
        let peer = conn.remote_id();
        let Some(i) = Self::peer_index(state, &peer) else {
            conn.close(NOT_PAIRED.into(), b"not paired");
            return;
        };
        let me = self.ep.id();
        let dialer = if dialed { me } else { peer };
        if let Some(live) = state.links.get(&peer) {
            // Both ends dial, so two connections can open at once. Both keep the one the lower
            // endpoint ID dialed, or the newer of two that one endpoint dialed. A link older than
            // `DUPLICATE_WITHIN` gives way to the new connection.
            let first = if me.as_bytes() < peer.as_bytes() {
                me
            } else {
                peer
            };
            let fresh = live.opened.elapsed() < DUPLICATE_WITHIN;
            if fresh && live.dialer != dialer && live.dialer == first {
                conn.close(DUPLICATE.into(), b"duplicate");
                return;
            }
            if let Some(old) = state.links.remove(&peer) {
                old.end(DUPLICATE, b"duplicate");
            }
        }
        if let Some(dial) = state.dials.remove(&peer) {
            dial.abort();
        }
        let id = conn.stable_id();
        let (out, mut outbox) = mpsc::unbounded_channel::<LinkMsg>();
        let mut tasks = Vec::new();
        let writer = conn.clone();
        tasks.push(tokio::spawn(async move {
            let Ok(mut send) = writer.open_uni().await else {
                return;
            };
            while let Some(msg) = outbox.recv().await {
                if !wire::write(&mut send, &msg).await {
                    break;
                }
            }
        }));
        let reader = conn.clone();
        let to_loop = internal.clone();
        tasks.push(tokio::spawn(async move {
            let Ok(recv) = reader.accept_uni().await else {
                return;
            };
            let mut lines = wire::reader(recv);
            // A line this version can't read, such as a message a later version added, is
            // skipped rather than ending the link.
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<LinkMsg>(&line) else {
                    continue;
                };
                if to_loop
                    .send(Internal::Message {
                        peer,
                        conn: id,
                        msg,
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        let watched = conn.clone();
        let to_loop = internal.clone();
        tasks.push(tokio::spawn(async move {
            let error = watched.closed().await;
            let _ = to_loop.send(Internal::Closed {
                peer,
                conn: id,
                error,
            });
        }));
        let watched = conn.clone();
        let to_loop = internal.clone();
        tasks.push(tokio::spawn(async move {
            let mut paths = watched.paths_stream();
            while paths.next().await.is_some() {
                if let Some(state) = path_state(&watched)
                    && to_loop
                        .send(Internal::Path {
                            peer,
                            conn: id,
                            state,
                        })
                        .is_err()
                {
                    break;
                }
            }
        }));
        let live = Live {
            conn,
            dialer,
            opened: Instant::now(),
            out,
            heard: false,
            wants: false,
            owed: false,
            sent: BTreeMap::new(),
            sent_reads: BTreeMap::new(),
            tasks,
        };
        live.send(self.hello(state.paired[i].shown));
        state.links.insert(peer, live);
    }

    fn message(&self, state: &mut State, peer: EndpointId, msg: LinkMsg) {
        let Some(i) = Self::peer_index(state, &peer) else {
            return;
        };
        let shown = state.paired[i].shown;
        let hex = peer.to_string();
        match msg {
            LinkMsg::Hello { name, os, wants } => {
                if state.paired[i].name != name || state.paired[i].os != os {
                    state.paired[i].name = name;
                    state.paired[i].os = os;
                    self.save(state);
                }
                let Some(live) = state.links.get_mut(&peer) else {
                    return;
                };
                let first = !live.heard;
                live.heard = true;
                live.wants = wants;
                live.owed = false;
                match (&state.published, wants) {
                    (Some(published), true) => send_all(live, published),
                    // Before the rack's first publish, an empty `sessions` would take every one
                    // of this computer's tiles off the other rack, so the first publish sends
                    // them instead.
                    (None, true) => live.owed = true,
                    (_, false) => live.sent.clear(),
                }
                if first {
                    send_reads(live, state.reads.get(&peer));
                }
                if first && let Some(to) = path_state(&live.conn) {
                    self.set_state(state, peer, to);
                }
            }
            LinkMsg::Sessions { sessions } if shown => self.emit(Event::Sessions {
                peer: hex,
                sessions,
            }),
            LinkMsg::Session { id, session } if shown => self.emit(Event::Session {
                peer: hex,
                id,
                session,
            }),
            LinkMsg::Gone { id } if shown => self.emit(Event::Gone { peer: hex, id }),
            LinkMsg::Read { id, turned_at } => self.emit(Event::Read {
                peer: hex,
                id,
                turned_at,
            }),
            _ => {}
        }
    }

    fn asked(&self, state: &mut State, internal: &mpsc::UnboundedSender<Internal>, asked: Asked) {
        let shown_id = state.open.as_ref().map(|o| o.request.id);
        match asked {
            Asked::Open {
                peer,
                name,
                os,
                reply,
            } => {
                let declined = state
                    .declined
                    .get(&peer)
                    .is_some_and(|at| at.elapsed() < DECLINE_HOLDS);
                if declined {
                    let _ = reply.send(Err(Refusal::Declined));
                    return;
                }
                if state.open.is_some() {
                    let _ = reply.send(Err(Refusal::Busy));
                    return;
                }
                state.next_request += 1;
                let (answers, typed) = mpsc::unbounded_channel();
                let request = Request {
                    id: state.next_request,
                    name,
                    os,
                    tries_left: TRIES,
                    wrong: false,
                };
                if reply.send(Ok((request.id, typed))).is_err() {
                    return;
                }
                self.emit(Event::Request(Some(request.clone())));
                state.open = Some(Open { request, answers });
            }
            Asked::Wrong { id, tries_left } if shown_id == Some(id) => {
                if let Some(open) = &mut state.open {
                    open.request.tries_left = tries_left;
                    open.request.wrong = true;
                    self.emit(Event::Request(Some(open.request.clone())));
                }
            }
            Asked::Paired {
                id,
                peer,
                name,
                os,
                added,
            } if shown_id == Some(id) => {
                state.open = None;
                self.emit(Event::Request(None));
                self.add_peer(state, internal, peer, (name, os), ASKED_DIALS_AFTER);
                let _ = added.send(());
            }
            Asked::Declined { id, peer } if shown_id == Some(id) => {
                state.declined.insert(peer, Instant::now());
                state.open = None;
                self.emit(Event::Request(None));
            }
            Asked::Ended { id } if shown_id == Some(id) => {
                state.open = None;
                self.emit(Event::Request(None));
            }
            _ => {}
        }
    }
}

/// Sends `live` every session at once, as a `sessions` that replaces what it had.
fn send_all(live: &mut Live, published: &BTreeMap<String, serde_json::Value>) {
    let sessions = published.clone().into_iter().collect();
    live.send(LinkMsg::Sessions { sessions });
    live.sent = published.clone();
    live.owed = false;
}

/// Sends `live` the sessions that changed since it last got them, and a `gone` for each that
/// went.
fn send_changes(live: &mut Live, published: &BTreeMap<String, serde_json::Value>) {
    for (id, session) in published {
        if live.sent.get(id) != Some(session) {
            live.send(LinkMsg::Session {
                id: id.clone(),
                session: session.clone(),
            });
        }
    }
    for id in live.sent.keys() {
        if !published.contains_key(id) {
            live.send(LinkMsg::Gone { id: id.clone() });
        }
    }
    live.sent = published.clone();
}

/// Sends `live` a `read` for each of its sessions whose read changed since it last got them. A
/// read that goes, such as after you mark the tile unread, sends nothing, since an unread stays
/// on the computer you marked it on.
fn send_reads(live: &mut Live, reads: Option<&BTreeMap<String, u64>>) {
    let reads = reads.cloned().unwrap_or_default();
    for (id, &turned_at) in &reads {
        if live.sent_reads.get(id) != Some(&turned_at) {
            live.send(LinkMsg::Read {
                id: id.clone(),
                turned_at,
            });
        }
    }
    live.sent_reads = reads;
}

fn nearby_list(state: &State) -> Vec<(String, String)> {
    state
        .nearby
        .iter()
        .map(|(id, name)| (id.to_string(), name.clone()))
        .collect()
}
