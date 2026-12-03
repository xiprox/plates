# Link: log

What we found about the link that carries one computer's sessions to another computer's rack, newest entry first.

## 2026-12-03: iroh links the Mac and the PC directly at a 2ms to 8ms round trip, and the Mac sees the PC's end gone 35s after it dies

**Asked:** does the link [01-link](01-link.md) designs work between the Mac and the Windows PC on one local network, in both directions and through n0's relay?
Does either OS ask about it, and how long does one end take to notice that the other is gone?

**Expected:** a direct path over the local network, with the relay as a fallback, as between two endpoints on one Mac ([2026-12-02 entry](#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).
A Windows Defender Firewall prompt on the PC.
About 30s to notice, since iroh closes a connection after 30s without packets, and sends a keep-alive every 5s (read in noq-proto 1.5.0, `src/config/transport.rs`, `TransportConfig::default`, and iroh 1.5.0, `src/socket.rs`, `HEARTBEAT_INTERVAL`).

**Found:** the probe ran between the Mac, on macOS 27.2.1, and the PC, on Windows 11 25H2, on one local network, driven by a Claude Code session on each computer (measured 2026-12-03, [the Mac's results](../../../experiments/areas/link/results/2026-12-03-iroh-mac-dials-pc.txt), [the PC's results](../../../experiments/areas/link/results/2026-12-03-iroh-pc-and-mac.txt)).

- The Mac's first dial to the PC connected through `euc1-1.relay.n0.iroh.link` in 100ms, and moved to the direct path over the local network 80ms later, with a round trip of 3ms, where it stayed for 120s.
  Its later dials with relays on connected on the direct path from the start, in 5ms to 7ms, except the one that waited for the PC's restarted probe.
- Each direct link also found a second direct path, through the network's public IP address, at 4ms to 37ms, which iroh never selected.
- With the Mac's direct transports removed, the link came up through the relay in 63ms, with a round trip of 63ms, and held for 120s.
- On the PC, mDNS found the Mac's serve in 0.80s.
  Its record carried the Mac's local and public addresses and its relay, and no user data.
- The PC's dial to the Mac connected through the relay in 133ms and moved to the direct path 76ms later, at 2ms to 4ms, and its relay-only dial connected in 65ms.
  Both held for 60s.
  Both used the key the PC's serve was running with, so for those 2 minutes two endpoints on the PC shared one endpoint ID, and how the relay treats that is untested.
- 21s into a dial, the PC session killed its serve with `Stop-Process -Force`, so serve sent no close.
  About 20s after the kill, the Mac's dial moved from the direct path to the relay, and about 35s after it, the link closed with `TimedOut`.
  The move fits iroh closing an idle direct path after 15s (read in iroh 1.5.0, `src/socket.rs`, `PATH_MAX_IDLE_TIMEOUT`), and the close came about 5s later than the 30s we expected; why each came when it did is unverified.
  The probe's next dial gave up at its own 20s limit, and the one after connected 0.5s after the PC's new serve came online, 60s after the kill.
  We matched times across the two computers with the PC's clock about 2.8s behind the Mac's, judged from when each side logged the same connection.
- Windows Defender Firewall prompted when serve first started on the PC, and Windows added inbound Block rules for `iroh-probe.exe`, for TCP and UDP on the Private profile, 0.9s after serve started.
  Clicking Allow turned both into Allow rules, still for the Private profile only, which is the profile of the PC's network.
  The Mac's dials began after the Allow, so what the Block rules did to a link is untested, and nobody captured the prompt's wording.
- On the Mac, the probe, started from a shell inside the Claude desktop app, reached the PC over the local network in both directions.
  Whether macOS asks Plates for Local Network access is unverified, since macOS may have judged the probe by the Claude app's permission, and a Plates build of its own dialing the PC would settle it.
- The PC never slept: nobody put it to sleep during either of two 300s dials meant to span a 60s sleep, so both held throughout, and the PC's System log has no sleep event on 2026-12-03 through 08:41:14 UTC.
  So sleep stays untested, as do a drop of Wi-Fi and a path through a network address translator (NAT).

**Changed:** a computer's tiles dim when its link closes, rather than after a redial fails, since the close already comes about 35s after the other end is gone, and a redial to a computer that's gone fails only at the dial's timeout.
The probe's dial logs any wait over 5s between the lines it receives.

**Affects:** [01-link](01-link.md).

## 2026-12-02: iroh links two endpoints on one Mac directly in 3ms, or through n0's relay in 73ms, and turns away a key that isn't paired

**Asked:** can iroh 1.5.0 carry the link [decision 005](../../decisions/005-share-sessions-between-computers.md) needs?
That is: find the other computer on the local network without an address typed in, fall back to a relay, let in only a paired key, and cost little enough to run all day.

**Expected:** yes to the first three, from iroh's documentation, with the cost unknown.

**Found:** we ran both ends of [the probe](../../../experiments/areas/link/iroh-probe/) on one Mac, one serving a line every 2s and one dialing it by its endpoint ID alone (measured on macOS 27.2.1, 2026-12-02, [results](../../../experiments/areas/link/results/2026-12-02-iroh-on-one-mac.txt)).

- With n0's relays on, each end reached its relay in 0.49s to 0.57s, and the link came up in 2.6ms on the local network address, with its first line 3.8ms after the dial began.
  n0's DNS record for an endpoint holds only its relay's address (documented, [DNS address lookup](https://docs.iroh.computer/connecting/dns-address-lookup.md)), so the local address came from mDNS.
- With the dialing end's direct transports removed, the link came up through `euc1-1.relay.n0.iroh.link` in 73ms, with a round trip of 71ms to 73ms and its first line after 153ms.
- With the relays off on both ends, mDNS alone found the server, and the link came up in 1.05s.
- A server that allows one key let a second key finish iroh's handshake, then closed it with code 403 before it sent any data, while the allowed key got its first line 160ms after dialing.
- mDNS found both of the servers running on the network in 0.7s and 1.3s.
  Each record carries an endpoint's addresses, its public IP address among them, and iroh lets an endpoint add data of its own, such as a computer's name (read in iroh 1.5.0, `src/endpoint.rs`, `Builder::user_data_for_address_lookup`).
- With a link held open for 5 minutes and a line sent every 2s, each end used 0.53s of CPU time between the 30s mark and the 5-minute mark, about 0.2% of one core, and held 16MB of resident memory.
  Each end kept both a direct path and its relay connection open throughout.
- Linking iroh, its mDNS lookup, and its tickets into Plates 0.9.1 grew the macOS release binary from 32.3MB to 46.9MB with iroh's default features, and to 44.9MB with only its `tls-ring` feature ([results](../../../experiments/areas/link/results/2026-12-02-plates-size-with-iroh.txt)).
  Stripped of symbols, the same three builds were 24.8MB, 35.5MB, and 34.1MB.
  Plates 0.9.1 already links tokio and rustls, through `gpui-component`'s `gpui-kit-assets`, and rustls through Velopack's `ureq` too (read with `cargo tree -i` on Plates 0.9.1).
  Which of iroh's crates make up the growth is unverified, and `cargo bloat` on the iroh build would settle it.

We haven't run the probe across two computers, so we haven't tested a real local network, a path through a NAT, or a computer that sleeps or drops its Wi-Fi, or whether macOS's Local Network permission prompt or Windows Defender Firewall's prompt appears.

**Changed:** decision 005 chose iroh, with n0's public relays.

**Affects:** [decision 005](../../decisions/005-share-sessions-between-computers.md).
