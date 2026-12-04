# Link: sessions from your other computers

> **Note**
> The [hooks log's 2026-12-04 entry](../hooks/log.md#2026-12-04-the-first-remote-control-id-of-a-pc-session-opens-an-archived-copy-on-the-mac-and-the-macs-app-adds-each-new-id-to-the-end) found that the Mac's Claude desktop app adds each new Remote Control ID to the end of a session's list, and that on the Mac the first ID of one of the PC's sessions opened an archived copy, the session marked archived.
> So a remote tile opens the last ID, where [Remote tiles](#remote-tiles) says the first.
> The opening paragraph and Remote tiles cite a 2026-12-03 click on the PC as opening the session, and that click most likely opened an archived copy too.
> Whether the last ID opens the session live is unverified on both OSes until a click on a remote tile that opens it shows the session live.

> **Note**
> The [link log's 2026-12-03 entry](log.md#2026-12-03-iroh-links-the-mac-and-the-pc-directly-at-a-2ms-to-8ms-round-trip-and-the-mac-sees-the-pcs-end-gone-35s-after-it-dies) measured the link between the Mac and the PC.
> The link closed about 35s after the PC's probe was killed, so a computer's tiles dim when its link closes, without waiting for the redial that [Unreachable computers](#unreachable-computers) says must fail first.
> How long a sleep or a drop of Wi-Fi takes to close the link stays untested.
> The same entry found that Windows Defender Firewall prompts when the probe first listens on the PC, and adds inbound Block rules for it on the Private profile until you click Allow, which settles that part of [Left open](#left-open) for the probe.

```text
Purpose:     How the rack shows the sessions that run on your other computers, and how you pair those computers.
Depends on:  005-share-sessions-between-computers (../../decisions/005-share-sessions-between-computers.md), 01-core (../core/01-core.md), 02-tiles (../rack/02-tiles.md), 01-window (../rack/01-window.md), and 01-claude-code-hooks (../hooks/01-claude-code-hooks.md).
Decides:     What a remote tile shows and does, the remote badge and list, pinning and visiting, what stays on each computer, what an unreachable computer's tiles show, the Paired computers page, how you pair two computers, the link's two protocols, and what Plates saves for the link.
```

Each copy of Plates sends its sessions to the copies on the computers you paired it with, over the iroh link [decision 005](../../decisions/005-share-sessions-between-computers.md) chose, and each rack counts the ones off its rack in a badge in its grip band, which opens a list you pin or open sessions from.
In this document, a remote session is one that runs on another computer, the remote badge is the grip band's badge for remote sessions, the remote list is the list it opens, and a remote tile is the tile of a remote session on this computer's rack, either one you pinned or one visiting, as a session you open from the remote list does until you open another ([Remote tiles](#remote-tiles)).
Clicking a remote tile opens the session in this computer's Claude desktop app through Remote Control (measured on Windows, unverified on macOS, as [Remote tiles](#remote-tiles) says), a turn you read on either computer is read on both, and the rest of what you do to the tile, such as pinning it or setting its timer, stays on this computer (user, 2026-12-02 to 2026-12-04).
You pair two computers by clicking Pair on one and typing the 4-digit code it shows on the other (user, 2026-12-03).
The examples pair a Mac named MacBook Pro with a Windows PC named Living room PC, and the images in [mockups/](mockups/) draw each screen.

## Remote tiles

![The Mac's rack, with the remote badge counting 3 sessions off the rack, and two of Living room PC's sessions pinned, the second with its computer chip open](mockups/rack.png)

- A remote session starts off the rack, in the remote list, until you pin it to the rack (user, 2026-12-03).
- While any remote session is off the rack, the remote badge sits in the grip band, leftmost of the badges at its right, before the dismissed list's badge and the moon (user, 2026-12-03).
  It shows a screen and how many remote sessions are off the rack, in the blue-gray of a pairing's text and with no tint behind them, as the moon's badge shows how many tiles are snoozed (user, 2026-12-03).
  When any of them needs you, a dot shows beside the count in the most urgent need's color: orange for an approval, then amber for your turn, then green for an unread turn.
  Nothing rings.

![The remote list, with Living room PC's sessions under its name, and the two pinned ones' pins blue](mockups/computer-list.png)

- Clicking the remote badge opens the remote list under the band, where the dismissed list opens.
  It holds every remote session under a heading for each computer, computers in the order of their names, and the ones that need you first within each.
  A heading has the computer's name in capitals at its left, "LIVING ROOM PC", and how many sessions it sent at its right, "5 sessions".
  Under the heading of a computer that can't be reached, a second line says since when, such as "Unreachable since 14:02", and its rows dim as [Unreachable computers](#unreachable-computers) says.
- Each row has the session's marker, title, summary line, and a pin, which is blue for a session pinned to the rack.
  The pin puts the session on the rack, or takes a pinned one off, and leaves the list open.
  Clicking a row closes the list and opens the session as clicking a remote tile does.
- A session you open from the list without pinning it visits the rack.
  Its tile goes where a pinned one's would, and stays only until you open another session from Plates: click another session's tile or its hover card, click a row in the remote list, or start a session with New session, the hotkey, or a tile's "New session here" (user, 2026-12-03).
  Then it goes back to the remote list.
  Opening another session in the Claude desktop app itself leaves the visiting tile on the rack, and so does clicking one of your own tiles, which opens no session.
  The list's pin, or "Pin" in the visiting tile's menu, keeps it as a pinned one.
- A remote tile goes in the place [01-core](../core/01-core.md#tiles) gives a new session's tile, with the summary line, timer, tone, hover card, pull request chip, and task list [02-tiles](../rack/02-tiles.md) gives a local session's tile.
  A turn that ended with a ping rings the tone at this computer's first tick after the session's message arrives, rather than by the ping's own time, which is on the other computer's clock (user, 2026-12-04).
  Each 1s tick here rings for pings timed since the tick before it (read in `src/plates/src/rack_view.rs`, `RackView::tick`, and `src/plates-core/src/rack.rs`, `Rack::pinged_between`).
  The other computer sends its sessions once a second, so a ping arrives up to about 1s after its own time, and if a tick ran here in between, about half the time, a tone timed by the ping would never ring.
  A ping in the `sessions` message a link opens with rings nothing, since it can be hours old.
  A session you pin starts with no timer, since a timer that ran while it was off the rack would ring the moment you pinned it.
- A remote tile's marker is a diamond with rounded corners where a local session's tile has a dot, in the dot's colors, filled where the dot is filled and outlined where it's a ring (user, 2026-12-03).
  So the marker column, and the docked strip, which shows markers alone, tell remote sessions apart, as a square tells your own tiles apart.
  The diamond sits in the dot's slot, so the chip that starts its title lines up with a local tile's title.
  Where a local waiting session's tile shows two bars, a remote one gets the outlined gray diamond an ended one has.
- Its title starts with a computer chip, a blue-gray screen in a small box with a blue tint (user, 2026-12-03).
  Resting the pointer on the chip opens no hover card.
  Instead the chip widens over 160ms to show the computer's name in place of the title, in the blue-gray of its screen, and the title hides as it starts (user, 2026-12-03).
  Moving off the chip narrows it over 120ms, and the title comes back once it has.
  The hover card's folder line ([02-tiles](../rack/02-tiles.md#the-hover-card), item 5) starts with the computer's name, such as "Living room PC · analytics · main".
- Clicking a remote tile opens `claude://code/<id>`, where `<id>` is the first of the session's Remote Control IDs.
  On the PC, the first of a Mac session's 7 IDs opened that session in the Claude desktop app (measured on Windows 11 25H2, 2026-12-03, [hooks log](../hooks/log.md#2026-12-03-on-windows-a-remote-control-id-opens-another-computers-session)).
  The other computer's Plates reads the IDs from `bridgeSessionIds` in its Claude desktop app's file for the session, which the app writes on macOS 27.2.1 and on Windows 11 25H2 ([hooks log, 2026-12-02](../hooks/log.md#2026-12-02-a-link-with-a-sessions-remote-control-id-opens-it-on-another-computer), [hooks log, 2026-12-03](../hooks/log.md#2026-12-03-on-windows-a-remote-control-id-opens-another-computers-session)).
  Whether the first ID opens every session is unverified, since the other 6 weren't tried, and opening each ID of a session that has several would settle it.
  Whether the Mac's app opens one of the PC's sessions is unverified until a click on the Mac, on the tile of one of the PC's sessions, settles it.
  Clicking the tile of a remote session that has no Remote Control ID, such as one in a terminal, does nothing, as clicking the tile of a local session the app doesn't keep does ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#opening-a-session)).
- A pinned remote tile's menu has a local session tile's rows with two changes: it has no "New session here", since the session's folder is on the other computer, and its last row is "Unpin" where a local session's is "Dismiss".
  A visiting tile's menu ends in "Pin" and then "Dismiss", and Dismiss, or a swipe, sends it back to the remote list with no Undo, since the list opens it again in one click.
  The rack's New session, and the hotkey, start a session on this computer (user, 2026-12-03).
- Unpin, or a swipe on a pinned tile, takes the tile off the rack and back into the remote list, stops its timer, and leaves an Undo row that starts with "Unpinned", as Dismiss leaves one that starts with "Dismissed" (user, 2026-12-03).
- Pinning, snoozing, and setting a timer change this computer's rack only, and each rack gives a remote tile a place of its own (user, 2026-12-02 and 2026-12-03).
- A turn you read on either computer is read on both (user, 2026-12-04).
  So when you read one of the PC's unread turns on the PC, its tile on the Mac shows the turn read, as a click on it there would, and it stops counting toward the dot on the Mac's remote badge.
  A computer reads a turn the first time the other says you read it, and not on later messages about that turn, so a turn you mark unread stays unread on the computer you marked it on until the session's next turn.
- The other computer sends each session's parent, so a sub-session you pin sits under its parent's tile if you've pinned the parent, as [02-tiles](../rack/02-tiles.md#layout) says, and where a new session's tile goes if you haven't.
  Pinning the parent later moves the sub-session under it, and unpinning a parent takes its pinned sub-sessions off with it.
- A remote tile ends and clears as a local one does ([02-tiles](../rack/02-tiles.md#session-tiles)), and an ended session you haven't pinned leaves the remote list when its tile would have cleared.

## Unreachable computers

- When the link to a computer closes and the dial 1s later fails, that computer's tiles, and its rows in the remote list, draw at 45% opacity, and each tile's summary line says when the link closed, such as "Unreachable since 14:02", in the muted color (user, 2026-12-02).
  Their timers keep running here, so a timer you set on one still rings.
- When the link opens again, the other computer sends all its sessions, as [The link](#the-link) says, and each of its tiles takes the state that arrives.
  A tile whose session the other computer no longer has shrinks out, as a cleared tile does.
- How long Plates takes to notice that a link closed, such as after the other computer sleeps or drops its Wi-Fi, is unverified, and running the probe between the PC and the Mac will measure it ([link log](log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).

## Paired computers

![The Paired computers page with nothing paired, and with two computers paired](mockups/paired-computers.png)

- The grip band's menu has a "Paired computers" row under Claude Code's ([01-window](../rack/01-window.md#menus)) (user, 2026-12-02 and 2026-12-03).
  Clicking it opens the Paired computers page where the menu was, as wide as the menu, and the page fades in over 140ms as it grows out of the menu's rectangle to its own height over 180ms, while the menu fades out.
- Under its title, "Paired computers", the page says "Open Plates on the other computer, then pair it here. Your own tiles stay on each computer." (user, 2026-12-03).
- Under each paired computer's name, its card says how the link runs, and while its switch is on, how many of its sessions show here, such as "Direct · 1 session".
  How the link runs is "Direct" with a green dot, "Via relay", or "Unreachable since 14:02".
- Below a line, the card holds a "Show its sessions" switch and an Unpair button, the only two things you do to a paired computer (user, 2026-12-03).
- The card says "Direct" while the connection's selected path goes directly to the other computer's IP address, and "Via relay" while it goes through a relay, which iroh reports for each path (read in iroh 1.5.0, `src/endpoint/connection.rs`, `Connection::paths`, and `src/socket/remote_map/remote_state/path_watcher.rs`, `Path::is_ip` and `Path::is_relay`, which [the probe](../../../experiments/areas/link/iroh-probe/) prints).
- A computer's switch is on once you pair it.
  Turning it off takes that computer's tiles off this rack and leaves the computer paired (user, 2026-12-02).
  The other computer's own switch decides whether this computer's sessions show there.
- Unpair shrinks the card out with an Undo button, as dismissing a tile does ([02-tiles](../rack/02-tiles.md#session-tiles)), and once the Undo goes, this computer forgets the other and closes the link with code 403, which tells the other to forget this one (user, 2026-12-03).
  If you unpair Living room PC on the Mac while the PC can't be reached, the PC finds out when it next dials: the Mac closes that connection with code 403 too, and the PC drops the Mac from its Paired computers page.
- "+ Pair", at the page's top right, opens the Pair a computer page, and that page's back button, a 24px button with a chevron at its title's left, returns to Paired computers (user, 2026-12-03).
- Opening Pair a computer slides its content in 8px from the right, and going back slides Paired computers' content in 8px from the left, each fading in over 160ms, while the window's height eases to the new page's over 180ms, as it does whenever what the page holds changes its height (user, 2026-12-03).
- With nothing paired, the Paired computers page holds what the Pair a computer page holds, under its own title and subtitle (user, 2026-12-03).
- Every action on the two pages and on the request tile is a button, so Cancel on the Mac and Decline on the PC, which both end a pairing, look alike.

## Pairing

![Pairing: the Mac shows a code, the PC's rack asks for it, and after a wrong code](mockups/pairing.png)

The Pair a computer page lists, under the heading "ON THIS NETWORK", each unpaired copy of Plates that multicast DNS (mDNS) finds on the local network, by its computer's name, with a Pair button.
Its headings are 11px semibold capitals in the muted color, as the timer menu's "REMIND ME IN" is, so they don't read as rows of what the page found (user, 2026-12-03).
Plates looks for as long as the page is open.
For the page's first 10s, a dashed row under the list turns a spinner and says "Looking for Plates on this network…", or "Looking for more…" once Plates has found one.
After that the row goes, or, if Plates found none, says "No other Plates found" beside a Look again button, which brings the looking row back for another 10s.
Under "NOT ON THIS NETWORK", a box says "Copy this Mac's ID, then choose Paste an ID on the other computer." above the two buttons that pair a computer mDNS can't reach, as [Pairing by ID](#pairing-by-id) says.

To pair the Mac with Living room PC:

1. On the Mac, open "Paired computers" from the grip band's menu.
   You'll see the Paired computers page where the menu was, and, if nothing is paired yet, Living room PC under "ON THIS NETWORK".
2. If a computer is paired already, click + Pair.
   You'll see Living room PC under "ON THIS NETWORK".
3. Click Pair beside Living room PC.
   Its row becomes a card that says "Type this code on that computer", with 4 random digits and a Cancel button.
4. Go to the PC.
   Its rack shows a request tile at its top, "MacBook Pro wants to pair", with "Type the code the Mac shows", four boxes, and a Decline button.
   The title names the Mac by its computer name, and the line under it calls it "the Mac" or "the PC" by its OS.
5. Click the first box, and type the code the Mac shows.
   The boxes take the keyboard as the field for adding a tile does ([01-window](../rack/01-window.md#focus)).
   When you type the fourth digit, you'll see the request tile shrink out, and the Mac's page turn back into Paired computers with a card for Living room PC.
   If the digits were wrong, you'll see the boxes clear, and the line above them say "Not the Mac's code. 2 tries left." in the approval text color ([02-tiles](../rack/02-tiles.md#colors-and-type)).

- After a third wrong code, both computers end the pairing: the request tile shrinks out, and the Mac's card turns back into a row with Pair.
- Cancel on the Mac, or Decline on the PC, ends the pairing on both.
- A pairing you haven't finished 5 minutes after it started ends on both computers.
- On the Mac's side, a code that fails the proof of the key ([Why a typed code](#why-a-typed-code)) counts as a wrong code.
  On the PC's side, a failed proof ends the pairing, since only a computer that never ran the exchange with the code can fail there.
- The page says why a pairing ended, such as "The other computer declined.", except one you canceled.
- A computer shows one request at a time, and turns away a request from a computer you declined in the last 10 minutes.

### Why a typed code

- The code stops a computer you didn't mean from pairing with either of yours, such as another copy of Plates on the network that calls itself Living room PC.
- The two computers run the code through SPAKE2, a password-authenticated key exchange (PAKE), with their endpoint IDs as its identities, so a computer that doesn't know the code can test one guess per pairing (documented, [RFC 9382](https://www.rfc-editor.org/rfc/rfc9382)).
  An endpoint ID is the public key iroh names a computer by ([The link](#the-link)).
  Each computer pairs only after the other proves it holds the key that the exchange gave it, which only a computer that knew the code can do.
  With 3 tries, a computer that guesses pairs 3 times in 10,000.
- Outside SPAKE2, the code never crosses the link, hashed or otherwise, since anyone holding a hash of a 4-digit code can try all 10,000 codes against it.
- The RustCrypto `spake2` crate, whose newest stable release on crates.io is 0.4.0 as of 2026-12-03, implements SPAKE2 and leaves the proof of the key to us, as a second round trip after its `finish` (documented, [spake2 0.4.0](https://docs.rs/spake2/0.4.0/spake2/)).
- The code is 4 digits rather than 6 because you carry it to another room in your head (user, 2026-12-03).
- Comparing codes, with both computers showing the same digits and you clicking Pair on the second, would leave the first computer taking the second's word that you'd clicked, so a fake computer could pair with the Mac unseen.
  Typing the code closes that gap and still takes one walk to the other computer (user, 2026-12-03).

### Pairing by ID

- "Copy this Mac's ID", or "Copy this PC's ID" on Windows, copies this computer's endpoint ID as text, which holds no IP address.
- "Paste an ID", on the other computer, dials the pasted endpoint ID and starts a pairing as Pair does, so the computer you pasted on shows the 4 digits, and the one you copied from shows the request tile.
- iroh finds a computer from its endpoint ID alone through n0's DNS, which holds the address of the computer's relay ([link log](log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)), so with the relay off, a pasted endpoint ID reaches a computer on the local network only (unverified, as [Saving](#saving) says).

### Computer names

- Each copy sends its computer's name, the name the OS gives it, over `plates/pair/1` to a copy that asks, and in its `hello` to each paired computer.
  On macOS, that's the Computer Name in Sharing settings, which `scutil --get ComputerName` prints, and on Windows, the host name `GetComputerNameExW` gives for `ComputerNamePhysicalDnsHostname`, which keeps the capitals you typed.
  Whether each reads as the name you know is unverified until a paired computer's page shows it.
- Plates sets no user data on its endpoint (`Builder::user_data_for_address_lookup`), because iroh publishes an endpoint's user data to n0's DNS server as well as over mDNS (read in iroh 1.5.0, `src/address_lookup/pkarr.rs`, `PkarrPublisher::update_endpoint_data`, and in iroh-dns 1.5.0, `src/endpoint_info.rs`, `EndpointData::apply_filter`, which keeps the user data when it filters out the addresses).

## The link

- Each copy has one iroh endpoint, built with iroh's `presets::N0`, which adds n0's relays and DNS lookup, and with the mDNS lookup from `iroh-mdns-address-lookup` 0.6.1 added (read in iroh 1.5.0, `src/endpoint/presets.rs`, `N0`).
  [Saving](#saving) says how the `relay` setting changes that build.
- Its secret key is its identity, and its endpoint ID is the public key iroh derives from it.
  Plates makes the secret key at its first start.
- A connection names one of two protocols, by its Application-Layer Protocol Negotiation (ALPN) name:
  - `plates/pair/1`, which any endpoint may open, asks a copy for its computer's name, and pairs two computers.
  - `plates/link/1` carries sessions between paired computers.
- The endpoint's `after_handshake` hook reads the protocol from `Connection::alpn`, and closes, with code 403, a `plates/link/1` connection from an endpoint that isn't paired, before either side sends anything, as the probe's hook did (read in iroh 1.5.0, `src/endpoint/hooks.rs`, `EndpointHooks::after_handshake`, and `src/endpoint/connection.rs`, `Connection::alpn`; [link log](log.md#2026-12-02-iroh-links-two-endpoints-on-one-mac-directly-in-3ms-or-through-n0s-relay-in-73ms-and-turns-away-a-key-that-isnt-paired)).
- Each copy dials each paired computer when it starts, and again 1s after the link to it closes, waiting twice as long after each failed dial, up to 60s.
  Right after a pairing, the computer that asked dials at once, and the computer you typed the code on waits 5s, since a dial that arrives before the other computer has saved the pairing is turned away with 403, which reads as an unpair.
  If two connections between the same two computers are open, both keep the one dialed by the computer whose endpoint ID comes first, compared byte by byte.
- On `plates/link/1`, each side opens a unidirectional stream (`Connection::open_uni`, iroh 1.5.0) and sends JSON messages on it, one per line:

| Message | Sent | Holds |
| --- | --- | --- |
| `hello` | first, and again when the sender's switch for the other computer changes | the sender's computer name, and whether it wants the other's sessions, which is its "Show its sessions" switch for the other computer |
| `sessions` | after a `hello` that wants sessions | every session the sender has |
| `session` | when one session changes, while the other wants sessions | that session |
| `gone` | when the sender stops having a session | the session's ID |
| `read` | when you read, on the sender, the turn of a session that runs on the receiver | the session's ID, and `turned_at`: when the session took its state on the receiver, such as when Claude finished the turn, in milliseconds since 1970 on the receiver's clock |

- A session in a message holds what its tile shows: its ID, parent, Remote Control IDs, title, state and when it started, summary line, last turn's message, wrap-up, background tasks, pull request, folder and branch, task list, whether its turn ended with a ping, and `read`, which says whether you read its turn on the sender.
- A sender sends a turn you read, which its rack shows done, with the state unread and the `read` field true, so a copy from before 0.14.0, which ignores the field, shows it unread.
  Each copy skips a line it can't parse, so a copy from before 0.14.0 skips `read` messages and stays linked.
- The receiver of a `read` message reads the turn only if its own `turned_at` for the session matches, so a `read` that arrives after the session's next turn reads nothing.
  It reads each turn for the first `read` only, and saves which turn that was, so the same `read` sent again as a link opens doesn't undo a turn you marked unread since.
- A sender also sends `read` after the receiver's first `hello` on each link, for each turn you read that the receiver hasn't sent with its `read` field true, so a read you made while the link was closed arrives when it opens.
- A sender sends every session it has, those it dismissed included, since a dismissal stays on the computer you made it on.
- How many bytes a link sends in a day is unmeasured ([decision 005](../../decisions/005-share-sessions-between-computers.md)).

## Saving

- In Plates' data folder, `link.key` holds the secret key, and `paired.json` holds each paired computer's endpoint ID, name, and "Show its sessions" switch.
- Remote sessions go to `sessions.json` with the local ones, each with its computer's endpoint ID and `pinned`, true only for a session you pinned, so after a restart the pinned ones keep their places and timers, a visiting one waits in the remote list, and the remote badge counts it with the rest ([01-core](../core/01-core.md#saving)).
  Until their link opens, they show as unreachable since the time Plates started.
  Each also keeps `sent`, the state the other computer last sent and its `turned_at`, `read_there`, the `turned_at` of the last turn that computer said you read there, and `read_here`, the `turned_at` of the last turn you read here, so a turn you read or marked unread here stays that way when the other computer sends it again after a restart.
- Each session in `sessions.json`, local or remote, keeps its `turned_at`, so after a restart of the computer it runs on, a turn you read there doesn't reach the other computer as a new turn.
- `settings.json` holds the relay as `relay`, which Plates reads when it starts, and you change by editing `settings.json` while Plates is closed ([decision 005](../../decisions/005-share-sessions-between-computers.md)):
  - Missing, the endpoint uses `presets::N0` as it comes, with n0's relays.
  - A relay's URL, such as `"https://relay.example.com"`, is parsed as a `RelayUrl`, `url`, and adds `relay_mode(RelayMode::Custom(RelayMap::from(url)))` to the build, so the link uses your relay (read in iroh 1.5.0, `src/endpoint.rs`, `Builder::relay_mode` and `RelayMode`, and iroh-relay 1.5.0, `src/relay_map.rs`, `From<RelayUrl> for RelayMap`).
  - `"off"` builds with `presets::N0DisableRelay`, which only turns the relays off (read in iroh 1.5.0, `src/endpoint/presets.rs`, `N0DisableRelay`).
    `PkarrPublisher`'s default filter then publishes no address to n0's DNS, which leaves the link on the local network only (read in iroh 1.5.0, `src/address_lookup/pkarr.rs`, `PkarrPublisherBuilder::new` and `AddrFilter::relay_only`).
    The preset's own doc comment says its DNS lookup publishes IP addresses, so this is unverified, and looking up the endpoint ID on n0's DNS with the relay off would settle it.

## Left open

- We haven't run a link between two computers, so a path through a network address translator (NAT), and whether Windows Defender Firewall's prompt or macOS's Local Network permission prompt appears for Plates, are unverified until the probe runs between the PC and the Mac.
- Plates.app's Info.plist has no `NSLocalNetworkUsageDescription`, since the release's `vpk pack` writes the plist, so what macOS's Local Network prompt says for Plates, and whether it appears, is unverified until Plates runs from its release on the Mac.
