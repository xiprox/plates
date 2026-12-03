# 005: Plates shows your other computers' sessions, over an iroh link

The rack shows the sessions running on your other computers: the copy of Plates on each of them sends its sessions over an [iroh](https://docs.iroh.computer/) link.
The link goes directly between the two computers where it can, and otherwise through the public relays run by n0.computer, which iroh uses by default ([public relays](https://docs.iroh.computer/iroh-services/relays/public.md)).
Decided by the user on 2026-12-02.
They asked first for the sessions on "my LAN computer in the other room", and for a link that works "everywhere" if we could build one, and of n0's relays said "for now, let's just go public".
This reverses the first non-goal in [01-aims](../areas/product/01-aims.md), "Syncing tiles or sessions between the PC and the Mac", for sessions: your own tiles stay on the computer you add them on.

## Context

The user runs Claude Code sessions on a Windows PC in another room, and drives them from the Mac through the Claude desktop app's Remote Control.
The Mac's rack doesn't show them: Claude Code runs a session's hooks on the computer that runs the session, and `plates-hook` forwards each event to a receiver on `127.0.0.1`, that computer's own Plates ([01-claude-code-hooks](../areas/hooks/01-claude-code-hooks.md)).
The Mac's Claude app lists the PC's sessions, but Remote Control reaches a session through the Anthropic API ([hooks log](../areas/hooks/log.md#2026-11-15-no-supported-channel-puts-a-message-into-a-claude-desktop-app-session)), and neither of the app's Remote Control state files on the Mac holds the PC's sessions ([hooks log](../areas/hooks/log.md#2026-12-02-the-claude-desktop-apps-remote-control-state-files-hold-only-the-macs-own-sessions)).

## Options

1. **Hook events sent from the PC's `plates-hook` to the Mac's Plates.**
   It needs no link between the two copies of Plates, but the events sent while the Mac sleeps are lost.
   The Mac also can't read the PC's transcripts and the app's session files, where Plates finds titles, turn ends, and archived sessions, or the PC's tasks folder, where it finds task lists ([01-task-list](../areas/tasks/01-task-list.md)).
2. **A Model Context Protocol (MCP) server on the Mac that the PC's sessions call to add and change their tiles.**
   Claude calls a tool only when it chooses to, and a session waiting on your approval can't call one, which is the state a tile most needs to show (unverified; watching whether a session calls an MCP tool while its permission prompt is open would settle it).
3. **A link of our own between the two copies of Plates, on the local network.**
   Sending the tiles is the small part: pairing, encryption, and turning away other devices on the network would be ours to write and test, and the link would reach only the local network.
4. **An iroh link between the two copies of Plates, with n0's public relays.**
   iroh names each copy by an Ed25519 key, encrypts each connection with TLS, and checks the key at each end (documented, [iroh 1.5.0](https://docs.rs/iroh/1.5.0/iroh/)).
   The `iroh-mdns-address-lookup` 0.6.1 crate finds a copy on the local network by multicast DNS (mDNS), and n0's relays carry the link where the two computers can't reach each other directly (measured on one Mac, as the paragraph after this list says).
   It grows Plates' macOS release binary from 32.3MB to 44.9MB, with only iroh's `tls-ring` feature on ([link log](../areas/link/log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).
   n0's relays see the two computers' IP addresses, when they talk, and how much, though not what they say (documented, [public relays](https://docs.iroh.computer/iroh-services/relays/public.md)).
   n0 calls its public relays "suitable for development and hobby use only" on that page, while its page on DNS lookup welcomes "production systems using the public relays if you find performance acceptable" ([DNS address lookup](https://docs.iroh.computer/connecting/dns-address-lookup.md)).
5. **An iroh link through a relay we host.**
   It would carry the link anywhere without n0, at the cost of a service we run and secure for everyone who uses Plates.

We ran iroh 1.5.0 only between two endpoints on one Mac (measured on macOS 27.2.1, 2026-12-02, [link log](../areas/link/log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).
We haven't tested a link between two computers, a path through a NAT, or a computer that sleeps or drops its Wi-Fi, or whether macOS's Local Network permission prompt or Windows Defender Firewall's prompt appears for Plates, and running the probe between the PC and the Mac would settle them.

## Decision

Option 4, with n0's public relays on from the start (user, 2026-12-02).
It reaches past the local network, which option 3 can't, and gives us the keys and encryption option 3 would have us write, without the service option 5 would have us run.
The user judged a link's traffic too small for n0 to mind: "Our plates is gonna be such insignificant traffic that they wouldn't care".
We haven't measured the bytes a link sends.
Without n0's relays or one of your own, the link works on the local network only (user, 2026-12-02).

## What it commits us to

- Plates runs on every computer whose sessions you want to see from another.
- Each copy of Plates keeps an iroh secret key in its data folder, and if a copy loses its key, you pair it again.
- A copy sends sessions only to the computers you paired, and closes a connection for sessions from any other endpoint as soon as iroh's handshake shows which endpoint dialed, before sending it anything ([link log](../areas/link/log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).
  An endpoint that isn't paired can only ask for this computer's name and ask to pair.
- The relay's address is one setting, so a relay of your own replaces n0's without a new release.

[01-link](../areas/link/01-link.md) says how you pair two copies.
