//! Two links in one process, each reaching only the other through addresses the test hands it,
//! paired with the right code after a wrong one, sharing sessions both ways, and unpaired.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use iroh::{EndpointAddr, address_lookup::memory::MemoryLookup};
use serde_json::json;
use tokio::sync::mpsc;

use crate::{
    Config, Event, Link, LinkState, Os, Pairing, Relay,
    node::{Node, Options},
};

/// How long a step may take before the test fails. Each step is local, so it takes milliseconds.
const STEP: Duration = Duration::from_secs(20);

struct Side {
    link: Link,
    events: async_channel::Receiver<Event>,
    addr: EndpointAddr,
    memory: MemoryLookup,
    dir: PathBuf,
}

impl Side {
    fn id(&self) -> String {
        self.addr.id.to_string()
    }

    /// Waits for the first event `pick` takes, skipping the others.
    async fn until<T>(&self, what: &str, mut pick: impl FnMut(&Event) -> Option<T>) -> T {
        let wait = async {
            loop {
                let event = self
                    .events
                    .recv()
                    .await
                    .expect("the link should keep running");
                if let Some(found) = pick(&event) {
                    return found;
                }
            }
        };
        tokio::time::timeout(STEP, wait)
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn side(name: &str) -> Side {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "plates-link-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let memory = MemoryLookup::new();
    let config = Config {
        data_dir: dir.clone(),
        name: name.to_string(),
        os: Os::Mac,
        relay: Relay::Off,
    };
    let (events_tx, events) = async_channel::unbounded();
    let options = Options {
        local: Some(memory.clone()),
    };
    let node = Node::bind(config, options, events_tx)
        .await
        .expect("the endpoint should bind");
    let mut addr = node.addr();
    for _ in 0..50 {
        if addr.addrs.iter().next().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        addr = node.addr();
    }
    let (commands, commands_rx) = mpsc::unbounded_channel();
    tokio::spawn(node.run(commands_rx));
    Side {
        link: Link { commands },
        events,
        addr,
        memory,
        dir,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_links_pair_share_sessions_and_unpair() {
    let mac = side("MacBook Pro").await;
    let pc = side("Living room PC").await;
    mac.memory.add_endpoint_info(pc.addr.clone());
    pc.memory.add_endpoint_info(mac.addr.clone());
    let (mac_id, pc_id) = (mac.id(), pc.id());

    mac.link.pair(&pc_id);
    let code = mac
        .until("the code", |e| match e {
            Event::Pairing(Pairing::Code { code, .. }) => Some(code.clone()),
            _ => None,
        })
        .await;
    let request = pc
        .until("the request", |e| match e {
            Event::Request(Some(r)) => Some(r.clone()),
            _ => None,
        })
        .await;
    assert_eq!(request.name, "MacBook Pro");
    assert_eq!(request.tries_left, 3);

    let wrong = format!("{:04}", (code.parse::<u32>().unwrap() + 1) % 10_000);
    pc.link.type_code(request.id, &wrong);
    let after_wrong = pc
        .until("the wrong code's request", |e| match e {
            Event::Request(Some(r)) if r.wrong => Some(r.clone()),
            _ => None,
        })
        .await;
    assert_eq!(after_wrong.tries_left, 2);

    pc.link.type_code(request.id, &code);
    let paired = mac
        .until("the Mac's paired list", |e| match e {
            Event::Paired(peers) if !peers.is_empty() => Some(peers.clone()),
            _ => None,
        })
        .await;
    assert_eq!(paired[0].id, pc_id);
    assert_eq!(paired[0].name, "Living room PC");
    assert!(paired[0].shown);
    mac.until("the pairing's end", |e| {
        matches!(e, Event::Pairing(Pairing::Done { .. })).then_some(())
    })
    .await;
    pc.until("the request's end", |e| {
        matches!(e, Event::Request(None)).then_some(())
    })
    .await;
    let paired = pc
        .until("the PC's paired list", |e| match e {
            Event::Paired(peers) if !peers.is_empty() => Some(peers.clone()),
            _ => None,
        })
        .await;
    assert_eq!(paired[0].id, mac_id);

    let direct = |peer: &str| {
        let peer = peer.to_string();
        move |e: &Event| match e {
            Event::Link {
                peer: p,
                state: LinkState::Direct,
            } if *p == peer => Some(()),
            _ => None,
        }
    };
    mac.until("the Mac's direct link", direct(&pc_id)).await;
    pc.until("the PC's direct link", direct(&mac_id)).await;

    let has = |id: &str| {
        let id = id.to_string();
        move |e: &Event| match e {
            Event::Sessions { sessions, .. } if sessions.iter().any(|(s, _)| *s == id) => Some(()),
            Event::Session { id: s, .. } if *s == id => Some(()),
            _ => None,
        }
    };
    mac.link.publish(vec![(
        "s1".to_string(),
        json!({ "title": "Dataset export" }),
    )]);
    pc.until("the Mac's session on the PC", has("s1")).await;
    pc.link.publish(vec![(
        "t1".to_string(),
        json!({ "title": "Shader rewrite" }),
    )]);
    mac.until("the PC's session on the Mac", has("t1")).await;

    mac.link.publish(Vec::new());
    pc.until("the gone session", |e| match e {
        Event::Gone { id, .. } if id == "s1" => Some(()),
        _ => None,
    })
    .await;

    mac.link.unpair(&pc_id);
    mac.until("the Mac forgetting the PC", |e| match e {
        Event::Paired(peers) if peers.is_empty() => Some(()),
        _ => None,
    })
    .await;
    pc.until("the PC forgetting the Mac", |e| match e {
        Event::Paired(peers) if peers.is_empty() => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn three_wrong_codes_end_the_pairing() {
    let mac = side("MacBook Pro").await;
    let pc = side("Living room PC").await;
    mac.memory.add_endpoint_info(pc.addr.clone());
    pc.memory.add_endpoint_info(mac.addr.clone());

    mac.link.pair(&pc.id());
    let code = mac
        .until("the code", |e| match e {
            Event::Pairing(Pairing::Code { code, .. }) => Some(code.clone()),
            _ => None,
        })
        .await;
    let request = pc
        .until("the request", |e| match e {
            Event::Request(Some(r)) => Some(r.clone()),
            _ => None,
        })
        .await;
    let wrong = format!("{:04}", (code.parse::<u32>().unwrap() + 1) % 10_000);
    for left in [2, 1] {
        pc.link.type_code(request.id, &wrong);
        pc.until("a wrong code's request", |e| match e {
            Event::Request(Some(r)) if r.wrong && r.tries_left == left => Some(()),
            _ => None,
        })
        .await;
    }
    pc.link.type_code(request.id, &wrong);
    let why = mac
        .until("the pairing's end", |e| match e {
            Event::Pairing(Pairing::Ended { why, .. }) => Some(why.clone()),
            _ => None,
        })
        .await;
    assert_eq!(why, "3 wrong codes");
    pc.until("the request's end", |e| {
        matches!(e, Event::Request(None)).then_some(())
    })
    .await;
}

/// Pairs `mac` with `pc` by the right code, and waits for the link to come up both ways.
async fn pair_up(mac: &Side, pc: &Side) {
    mac.memory.add_endpoint_info(pc.addr.clone());
    pc.memory.add_endpoint_info(mac.addr.clone());
    mac.link.pair(&pc.id());
    let code = mac
        .until("the code", |e| match e {
            Event::Pairing(Pairing::Code { code, .. }) => Some(code.clone()),
            _ => None,
        })
        .await;
    let request = pc
        .until("the request", |e| match e {
            Event::Request(Some(r)) => Some(r.clone()),
            _ => None,
        })
        .await;
    pc.link.type_code(request.id, &code);
    for (side, other) in [(mac, pc.id()), (pc, mac.id())] {
        side.until("the link", |e| match e {
            Event::Link {
                peer,
                state: LinkState::Direct,
            } if *peer == other => Some(()),
            _ => None,
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hello_before_the_first_publish_gets_every_session_it_sends() {
    let mac = side("MacBook Pro").await;
    let pc = side("Living room PC").await;
    pair_up(&mac, &pc).await;
    // Neither side has published, so the PC's hello, which wants the Mac's sessions, came first.
    mac.link.publish(vec![(
        "s1".to_string(),
        json!({ "title": "Dataset export" }),
    )]);
    pc.until("the Mac's sessions", |e| match e {
        Event::Sessions { sessions, .. } => {
            assert!(
                !sessions.is_empty(),
                "an empty sessions would take the Mac's tiles off the PC's rack"
            );
            sessions.iter().any(|(id, _)| id == "s1").then_some(())
        }
        Event::Session { .. } => panic!("the first publish should send every session at once"),
        _ => None,
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_on_one_computer_reaches_the_computer_the_session_runs_on() {
    let mac = side("MacBook Pro").await;
    let pc = side("Living room PC").await;
    pair_up(&mac, &pc).await;
    let reads = |turned_at| {
        std::collections::HashMap::from([(
            pc.id(),
            std::collections::BTreeMap::from([("s1".to_string(), turned_at)]),
        )])
    };
    mac.link.reads(reads(5));
    let mac_id = mac.id();
    let read = pc
        .until("the Mac's read", |e| match e {
            Event::Read {
                peer,
                id,
                turned_at,
            } if *peer == mac_id => Some((id.clone(), *turned_at)),
            _ => None,
        })
        .await;
    assert_eq!(read, ("s1".to_string(), 5));
    // A read of a later turn of the same session goes too.
    mac.link.reads(reads(9));
    let later = pc
        .until("the Mac's next read", |e| match e {
            Event::Read { turned_at, .. } => Some(*turned_at),
            _ => None,
        })
        .await;
    assert_eq!(later, 9);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_replaced_pairing_ends_under_its_own_serial() {
    let mac = side("MacBook Pro").await;
    let pc = side("Living room PC").await;
    mac.memory.add_endpoint_info(pc.addr.clone());
    pc.memory.add_endpoint_info(mac.addr.clone());
    let code_serial = |e: &Event| match e {
        Event::Pairing(Pairing::Code { serial, .. }) => Some(*serial),
        _ => None,
    };
    mac.link.pair(&pc.id());
    let first = mac.until("the first code", code_serial).await;
    mac.link.pair(&pc.id());
    let second = mac.until("the second code", code_serial).await;
    assert_ne!(first, second);
    let (serial, why) = mac
        .until("the first pairing's end", |e| match e {
            Event::Pairing(Pairing::Ended { serial, why, .. }) if *serial == first => {
                Some((*serial, why.clone()))
            }
            _ => None,
        })
        .await;
    assert_eq!((serial, why.as_str()), (first, "canceled"));
}
