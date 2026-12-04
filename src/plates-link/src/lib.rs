//! The link that carries the sessions of one computer's Plates to the racks of the computers you
//! paired it with, over iroh, and the pairing by a 4-digit code that comes first, as
//! record/areas/link/01-link.md designs them.
//!
//! `start` runs the link on a thread of its own, since iroh needs tokio and the rack runs on
//! GPUI's. The rack talks to it through `Link`, whose methods return at once, and hears from it
//! through the `Event` channel.

mod files;
mod node;
mod pair;
#[cfg(test)]
mod tests;
mod wire;

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    thread,
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// An endpoint ID in hex, as iroh's `EndpointId` prints it.
pub type PeerId = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Mac,
    Windows,
}

/// Which relays carry the link where the two computers can't reach each other directly: n0's,
/// one of your own by its URL, or none, as `settings.json`'s `relay` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Relay {
    N0,
    Custom(String),
    Off,
}

pub struct Config {
    /// Plates' data folder, which holds `link.key` and `paired.json`.
    pub data_dir: PathBuf,
    /// This computer's name, as the OS gives it, which the other computers show.
    pub name: String,
    pub os: Os,
    pub relay: Relay,
}

/// A computer you paired, and whether this computer shows its sessions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: PeerId,
    pub name: String,
    pub os: Os,
    pub shown: bool,
}

/// How the link to a paired computer runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Direct,
    Relay,
    Down { since: SystemTime },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// This computer's endpoint ID, once the endpoint is bound, for "Copy this Mac's ID".
    Ready {
        id: PeerId,
    },
    /// The whole paired list, after loading `paired.json` and after each change.
    Paired(Vec<Peer>),
    /// How the link to a paired computer runs, on each change. A paired computer starts down,
    /// since the time the link started.
    Link {
        peer: PeerId,
        state: LinkState,
    },
    /// All of a peer's sessions, which replace what this computer had from it.
    Sessions {
        peer: PeerId,
        sessions: Vec<(String, serde_json::Value)>,
    },
    Session {
        peer: PeerId,
        id: String,
        session: serde_json::Value,
    },
    Gone {
        peer: PeerId,
        id: String,
    },
    /// You read the turn of one of this computer's sessions on `peer`: the turn the session took
    /// its state at, `turned_at`, in milliseconds since 1970 on this computer's clock.
    Read {
        peer: PeerId,
        id: String,
        turned_at: u64,
    },
    /// The unpaired copies of Plates that mDNS finds, with their names, while browsing.
    Nearby(Vec<(PeerId, String)>),
    /// On the computer you started a pairing on: the code to show, or how the pairing ended.
    Pairing(Pairing),
    /// On the other computer: the request tile to show, or `None` to take it away.
    Request(Option<Request>),
}

/// A pairing this computer started. Each carries the pairing's serial, which tells a pairing's
/// end from the end of one it replaced, since starting a second pairing cancels the first, and
/// the first's end can arrive after the second's code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pairing {
    /// The 4 digits to show, as text, such as "0482".
    Code {
        peer: PeerId,
        code: String,
        serial: u64,
    },
    Done {
        peer: PeerId,
        serial: u64,
    },
    /// The pairing ended without pairing, such as after a Decline or 3 wrong codes.
    Ended {
        peer: PeerId,
        why: String,
        serial: u64,
    },
}

/// A request to pair, which the rack shows as a tile with four boxes for the code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    /// The name of the computer that asks.
    pub name: String,
    pub os: Os,
    pub tries_left: u8,
    /// Whether the last code typed was wrong.
    pub wrong: bool,
}

/// What the rack asks of the link.
#[derive(Debug)]
enum Command {
    Publish(Vec<(String, serde_json::Value)>),
    Reads(HashMap<PeerId, BTreeMap<String, u64>>),
    SetShown(PeerId, bool),
    Pair(PeerId),
    CancelPairing,
    TypeCode(u64, String),
    Decline(u64),
    Unpair(PeerId),
    Browse(bool),
    /// Ends the links and closes the endpoint, then says so on the channel.
    Shutdown(std::sync::mpsc::SyncSender<()>),
}

/// The rack's handle on the link. Cloning it is cheap, and each method returns at once.
#[derive(Clone)]
pub struct Link {
    commands: mpsc::UnboundedSender<Command>,
}

impl Link {
    fn send(&self, command: Command) {
        // The link's thread ends only when the endpoint can't bind, and then a command has
        // nothing to act on.
        let _ = self.commands.send(command);
    }

    /// Every local session this computer shares, by session ID, as JSON. The link diffs against
    /// what it last sent each peer and sends only the changes.
    pub fn publish(&self, sessions: Vec<(String, serde_json::Value)>) {
        self.send(Command::Publish(sessions));
    }

    /// The other computers' sessions whose turn you read here, by computer, each with the
    /// `turned_at` the session took its state at, on its computer's clock. The link sends each
    /// computer a `read` for each one it hasn't sent it yet.
    pub fn reads(&self, reads: HashMap<PeerId, BTreeMap<String, u64>>) {
        self.send(Command::Reads(reads));
    }

    /// This computer's "Show its sessions" switch for `peer`.
    pub fn set_shown(&self, peer: &str, shown: bool) {
        self.send(Command::SetShown(peer.to_string(), shown));
    }

    /// Starts pairing with a nearby computer or a pasted endpoint ID, as the computer you start
    /// on, which shows the code.
    pub fn pair(&self, peer: &str) {
        self.send(Command::Pair(peer.trim().to_string()));
    }

    /// Cancel, on the computer you started on.
    pub fn cancel_pairing(&self) {
        self.send(Command::CancelPairing);
    }

    /// The four digits typed into request `request`, on the other computer.
    pub fn type_code(&self, request: u64, digits: &str) {
        self.send(Command::TypeCode(request, digits.to_string()));
    }

    /// Decline, on the other computer.
    pub fn decline(&self, request: u64) {
        self.send(Command::Decline(request));
    }

    /// Forgets `peer` and closes its link with code 403, which tells it to forget this computer.
    pub fn unpair(&self, peer: &str) {
        self.send(Command::Unpair(peer.to_string()));
    }

    /// Whether the Pair a computer page is open, while which the link asks each unpaired copy
    /// that mDNS finds for its name.
    pub fn browse(&self, on: bool) {
        self.send(Command::Browse(on));
    }

    /// Ends each link, so the other computer dims this one's tiles at once rather than after its
    /// idle timeout of about 35s (record/areas/link/log.md, 2026-12-03), and closes the endpoint.
    /// The rack calls it as Plates quits. The commands sent before it, such as an Unpair whose
    /// Undo row was up, go first, since the link takes commands in order. It returns once that's
    /// done, or after `SHUTDOWN_WAIT`, so a link that hangs can't hold up the quit.
    pub fn shutdown(&self) {
        let (done, finished) = std::sync::mpsc::sync_channel(1);
        self.send(Command::Shutdown(done));
        let _ = finished.recv_timeout(SHUTDOWN_WAIT);
    }
}

/// The longest `Link::shutdown` holds up a quit.
const SHUTDOWN_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

/// Starts the link on a thread of its own with its own tokio runtime, and returns at once.
pub fn start(config: Config) -> (Link, async_channel::Receiver<Event>) {
    let (commands, commands_rx) = mpsc::unbounded_channel();
    let (events, events_rx) = async_channel::unbounded();
    let spawned = thread::Builder::new()
        .name("plates-link".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    eprintln!("Couldn't start the link's runtime, so no other computer's sessions will show: {e}");
                    return;
                }
            };
            runtime.block_on(async move {
                match node::Node::bind(config, node::Options::default(), events).await {
                    Ok(node) => node.run(commands_rx).await,
                    Err(e) => eprintln!(
                        "Couldn't start the link, so no other computer's sessions will show: {e}"
                    ),
                }
            });
        });
    if let Err(e) = spawned {
        eprintln!(
            "Couldn't start the link's thread, so no other computer's sessions will show: {e}"
        );
    }
    (Link { commands }, events_rx)
}
