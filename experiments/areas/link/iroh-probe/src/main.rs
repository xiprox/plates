//! A probe of iroh 1.5 for a link between two copies of Plates, one on each computer.
//!
//! `serve` stands in for the computer whose sessions are shared: it accepts the link and sends a
//! line every 2s, as Plates would send a tile's change. `dial` stands in for the computer that
//! shows them, and prints how long each step took and which path, relay or direct, carries the
//! link. `browse` lists the copies mDNS finds on the local network.
//!
//! Usage:
//!   iroh-probe serve --key <file> [--allow <endpoint id>]... [--no-relay]
//!   iroh-probe dial <ticket or endpoint id> --key <file> [--relay-only] [--no-relay] [--seconds <n>]
//!   iroh-probe browse [--seconds <n>]

use std::{
    collections::HashSet,
    path::Path,
    str::FromStr,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, SecretKey,
    endpoint::{AfterHandshakeOutcome, Connection, EndpointHooks, presets},
};
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use iroh_tickets::endpoint::EndpointTicket;
use n0_future::StreamExt;
use tokio::io::{AsyncBufReadExt, BufReader};

const ALPN: &[u8] = b"plates/link-probe/0";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Relay {
    /// n0's relays and its DNS lookup, as `presets::N0` sets them, plus mDNS.
    On,
    /// No relay and no DNS lookup, so only mDNS or a ticket's addresses can find a peer.
    Off,
    /// n0's relays with every direct transport removed, so the link can only go through a relay.
    Only,
}

struct Args {
    rest: Vec<String>,
}

impl Args {
    fn flag(&mut self, name: &str) -> bool {
        let before = self.rest.len();
        self.rest.retain(|a| a != name);
        before != self.rest.len()
    }

    fn values(&mut self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(i) = self.rest.iter().position(|a| a == name) {
            self.rest.remove(i);
            if i < self.rest.len() {
                out.push(self.rest.remove(i));
            }
        }
        out
    }

    fn value(&mut self, name: &str) -> Option<String> {
        self.values(name).pop()
    }
}

static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn say(line: impl AsRef<str>) {
    let t = START.get_or_init(Instant::now).elapsed();
    println!("[{:>8.3}s] {}", t.as_secs_f64(), line.as_ref());
}

fn unix_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Loads the endpoint's secret key from a file, making one the first time, so a copy keeps the
/// same endpoint ID from run to run as Plates would.
fn key(path: &str) -> Result<SecretKey> {
    let path = Path::new(path);
    if let Ok(bytes) = std::fs::read(path) {
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| anyhow!("{} isn't 32 bytes", path.display()))?;
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, key.to_bytes())?;
    Ok(key)
}

/// Lets in only the endpoint IDs on the list, or anyone while the list is empty.
#[derive(Debug, Clone)]
struct Allow(Arc<HashSet<EndpointId>>);

impl EndpointHooks for Allow {
    async fn after_handshake(&self, conn: &Connection) -> AfterHandshakeOutcome {
        let id = conn.remote_id();
        if self.0.is_empty() || self.0.contains(&id) {
            AfterHandshakeOutcome::accept()
        } else {
            say(format!("rejected {} after the handshake: not on the allow list", id.fmt_short()));
            AfterHandshakeOutcome::Reject { error_code: 403u32.into(), reason: b"not paired".to_vec() }
        }
    }
}

async fn endpoint(key: SecretKey, relay: Relay, allow: Option<Allow>, accept: bool) -> Result<(Endpoint, MdnsAddressLookup)> {
    let begun = Instant::now();
    let mut builder = match relay {
        Relay::Off => Endpoint::builder(presets::N0DisableRelay),
        Relay::On | Relay::Only => Endpoint::builder(presets::N0),
    }
    .secret_key(key);
    if relay == Relay::Only {
        builder = builder.clear_ip_transports();
    }
    if let Some(allow) = allow {
        builder = builder.hooks(allow);
    }
    if accept {
        builder = builder.alpns(vec![ALPN.to_vec()]);
    }
    let ep = builder.bind().await.context("binding the endpoint")?;
    say(format!("bound {} in {:?} (relay {relay:?})", ep.id(), begun.elapsed()));
    let mdns = MdnsAddressLookup::builder().build(ep.id()).context("starting mDNS")?;
    ep.address_lookup().context("address lookup")?.add(mdns.clone());
    if relay != Relay::Off {
        let begun = Instant::now();
        match tokio::time::timeout(Duration::from_secs(15), ep.online()).await {
            Ok(()) => say(format!("online in {:?}, home relay reached", begun.elapsed())),
            Err(_) => say("not online after 15s"),
        }
    }
    Ok((ep, mdns))
}

fn describe_paths(conn: &Connection) -> String {
    let paths = conn.paths();
    let mut parts = Vec::new();
    for p in paths.iter() {
        let kind = if p.is_relay() { "relay" } else if p.is_ip() { "direct" } else { "other" };
        let mark = if p.is_selected() { "*" } else { "" };
        parts.push(format!("{mark}{kind} {:?} rtt {:?}", p.remote_addr(), p.rtt()));
    }
    if parts.is_empty() { "no paths".into() } else { parts.join(" | ") }
}

/// Prints every change to the link's paths, with which one carries the traffic marked `*`.
fn watch_paths(conn: Connection, label: &'static str) {
    tokio::spawn(async move {
        let mut last = String::new();
        let mut stream = conn.paths_stream();
        while stream.next().await.is_some() {
            let now = describe_paths(&conn);
            if now != last {
                say(format!("{label} paths: {now}"));
                last = now;
            }
        }
    });
}

async fn serve(mut args: Args) -> Result<()> {
    let key = key(&args.value("--key").context("--key <file>")?)?;
    let allow: HashSet<EndpointId> =
        args.values("--allow").iter().map(|s| EndpointId::from_str(s)).collect::<Result<_, _>>()?;
    let relay = if args.flag("--no-relay") { Relay::Off } else { Relay::On };
    let (ep, _mdns) = endpoint(key, relay, Some(Allow(Arc::new(allow))), true).await?;
    say(format!("ticket {}", EndpointTicket::new(ep.addr())));
    say(format!("addr {:?}", ep.addr()));
    while let Some(incoming) = ep.accept().await {
        tokio::spawn(async move {
            let conn = match incoming.await {
                Ok(conn) => conn,
                Err(e) => {
                    say(format!("incoming failed: {e:#}"));
                    return;
                }
            };
            let peer = conn.remote_id().fmt_short();
            say(format!("accepted {peer}"));
            watch_paths(conn.clone(), "serve");
            let result: Result<()> = async {
                let mut send = conn.open_uni().await?;
                send.write_all(format!("snapshot 0 {}\n", unix_ms()).as_bytes()).await?;
                for n in 1.. {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    send.write_all(format!("update {n} {}\n", unix_ms()).as_bytes()).await?;
                }
                Ok(())
            }
            .await;
            say(format!("link to {peer} ended: {}", result.err().map(|e| format!("{e:#}")).unwrap_or_default()));
        });
    }
    Ok(())
}

fn target(s: &str) -> Result<EndpointAddr> {
    if let Ok(ticket) = EndpointTicket::from_str(s) {
        return Ok(ticket.endpoint_addr().clone());
    }
    Ok(EndpointAddr::from(EndpointId::from_str(s).context("neither a ticket nor an endpoint id")?))
}

async fn dial(mut args: Args) -> Result<()> {
    let key = key(&args.value("--key").context("--key <file>")?)?;
    let relay = if args.flag("--relay-only") {
        Relay::Only
    } else if args.flag("--no-relay") {
        Relay::Off
    } else {
        Relay::On
    };
    let seconds: u64 = args.value("--seconds").map(|s| s.parse()).transpose()?.unwrap_or(30);
    let Some(to) = args.rest.first().cloned() else { bail!("dial needs a ticket or an endpoint id") };
    let to = target(&to)?;
    let (ep, _mdns) = endpoint(key, relay, None, false).await?;
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut down_since: Option<Instant> = None;
    let mut links = 0;
    while Instant::now() < end {
        let begun = Instant::now();
        let conn = match tokio::time::timeout(Duration::from_secs(20), ep.connect(to.clone(), ALPN)).await {
            Ok(Ok(conn)) => conn,
            Ok(Err(e)) => {
                say(format!("connect failed after {:?}: {e:#}", begun.elapsed()));
                down_since.get_or_insert(begun);
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            Err(_) => {
                say("connect timed out after 20s");
                down_since.get_or_insert(begun);
                continue;
            }
        };
        links += 1;
        say(format!("connected in {:?}: {}", begun.elapsed(), describe_paths(&conn)));
        if let Some(since) = down_since.take() {
            say(format!("link was down for {:?}", since.elapsed()));
        }
        watch_paths(conn.clone(), "dial");
        let mut lines = match conn.accept_uni().await {
            Ok(recv) => BufReader::new(recv).lines(),
            Err(e) => {
                say(format!("no stream: {e:#}"));
                down_since.get_or_insert(Instant::now());
                continue;
            }
        };
        let mut first = true;
        // The server sends a line every 2s, so a longer wait means the other computer slept
        // or its network stopped carrying the link.
        let mut last_line: Option<Instant> = None;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, lines.next_line()).await {
                Err(_) => break,
                Ok(Ok(Some(line))) => {
                    if first {
                        say(format!("first line {:?} after {:?}", line, begun.elapsed()));
                        first = false;
                    }
                    let now = Instant::now();
                    if let Some(gap) = last_line.map(|t| now - t).filter(|g| *g > Duration::from_secs(5)) {
                        say(format!("gap of {gap:?} before {line:?}"));
                    }
                    last_line = Some(now);
                }
                Ok(Ok(None)) | Ok(Err(_)) => {
                    say(format!("link closed: {:?}", conn.close_reason()));
                    down_since = Some(Instant::now());
                    break;
                }
            }
        }
        if Instant::now() >= end {
            say(format!("done: final paths {}", describe_paths(&conn)));
            conn.close(0u32.into(), b"done");
        }
    }
    say(format!("{links} link(s) in {seconds}s"));
    ep.close().await;
    Ok(())
}

async fn browse(mut args: Args) -> Result<()> {
    let seconds: u64 = args.value("--seconds").map(|s| s.parse()).transpose()?.unwrap_or(10);
    let (ep, mdns) = endpoint(SecretKey::generate(), Relay::Off, None, false).await?;
    let mut events = mdns.subscribe().await;
    let end = tokio::time::sleep(Duration::from_secs(seconds));
    tokio::pin!(end);
    loop {
        tokio::select! {
            _ = &mut end => break,
            event = events.next() => match event {
                Some(DiscoveryEvent::Discovered { endpoint_info, .. }) => say(format!("found {endpoint_info:?}")),
                Some(DiscoveryEvent::Expired { endpoint_id }) => say(format!("expired {}", endpoint_id.fmt_short())),
                Some(_) => {}
                None => break,
            },
        }
    }
    ep.close().await;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    START.get_or_init(Instant::now);
    let mut all: Vec<String> = std::env::args().skip(1).collect();
    if all.is_empty() {
        bail!("usage: iroh-probe serve|dial|browse …");
    }
    let command = all.remove(0);
    let args = Args { rest: all };
    match command.as_str() {
        "serve" => serve(args).await,
        "dial" => dial(args).await,
        "browse" => browse(args).await,
        other => bail!("unknown command {other}"),
    }
}
