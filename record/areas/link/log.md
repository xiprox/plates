# Link: log

What we found about the link that carries one computer's sessions to another computer's rack, newest entry first.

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
