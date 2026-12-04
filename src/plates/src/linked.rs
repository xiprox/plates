//! The rack's side of the link to your other computers (record/areas/link/01-link.md): it starts
//! the link, shares this computer's sessions, takes in the other computers' sessions as tiles,
//! and runs the Paired computers page and the request tile that pairing puts on the rack.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use plates_core::{git, remote};
use plates_link::{Config, Event, Link, LinkState, Os, Pairing, Peer, Request};
use serde_json::Value;

use crate::{
    computers::{Computers, ComputersView},
    menu::RACK_MENU_W,
    motion::Rect,
    native,
    rack_view::{MOON_H, MOON_INSET, RackView},
};

/// How long a session's branch, as `git` reads it, holds before the rack reads it again.
const BRANCH_HOLDS: Duration = Duration::from_secs(30);

/// The link, and what the rack last sent and heard over it.
pub(crate) struct Linked {
    pub(crate) link: Link,
    /// The computers you paired, as the link last reported them.
    peers: Vec<Peer>,
    /// What the rack last shared, which it shares again only when it changes.
    published: Vec<(String, Value)>,
    /// The other computers' sessions whose turn the rack last said you read here.
    reads: HashMap<String, BTreeMap<String, u64>>,
    /// Each folder's branch, and when it was read.
    branches: HashMap<PathBuf, (Instant, Option<String>)>,
}

impl Linked {
    fn branch(&mut self, folder: &Path, now: Instant) -> Option<String> {
        if let Some((at, branch)) = self.branches.get(folder)
            && now.duration_since(*at) < BRANCH_HOLDS
        {
            return branch.clone();
        }
        let branch = git::branch(folder);
        self.branches
            .insert(folder.to_path_buf(), (now, branch.clone()));
        branch
    }

    fn name_of(&self, peer: &str) -> String {
        self.peers
            .iter()
            .find(|p| p.id == peer)
            .map_or_else(|| peer.chars().take(10).collect(), |p| p.name.clone())
    }
}

/// Starts the link, with the relay `settings.json` names, and this computer's name.
pub(crate) fn start(
    data_dir: &Path,
    settings_file: &Path,
) -> (Link, async_channel::Receiver<Event>) {
    plates_link::start(Config {
        data_dir: data_dir.to_path_buf(),
        name: native::computer_name(),
        os: if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Windows
        },
        relay: crate::settings::relay(settings_file),
    })
}

impl RackView {
    /// Starts the link and the task that hands its events to the rack, unless this is the
    /// showcase, which shares nothing.
    pub(crate) fn start_link(
        &mut self,
        data_dir: &Path,
        settings_file: &Path,
        cx: &mut Context<Self>,
    ) {
        if self.showcase {
            return;
        }
        let (link, events) = start(data_dir, settings_file);
        self.linked = Some(Linked {
            link,
            peers: Vec::new(),
            published: Vec::new(),
            reads: HashMap::new(),
            branches: HashMap::new(),
        });
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.link_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        self.link_task = Some(task);
        // The link answers a computer that wants this one's sessions with what the rack last
        // shared, so the rack shares at once rather than at its first tick.
        self.publish();
    }

    /// Shares this computer's sessions with the computers you paired, when any changed since the
    /// last time. The tick calls it once a second.
    pub(crate) fn publish(&mut self) {
        let Some(linked) = self.linked.as_mut() else {
            return;
        };
        let now = Instant::now();
        let shared: Vec<(String, Value)> = self
            .rack
            .local_sessions()
            .map(|s| {
                let branch = linked.branch(&s.folder, now);
                let tasks = self.task_lists.get(s.list_key());
                (s.id.clone(), remote::share(s, branch, tasks))
            })
            .collect();
        if shared != linked.published {
            linked.link.publish(shared.clone());
            linked.published = shared;
        }
        // A turn you read here is read on the computer the session runs on too (user,
        // 2026-12-04).
        let reads = self.rack.reads_for_others();
        if reads != linked.reads {
            linked.link.reads(reads.clone());
            linked.reads = reads;
        }
        let counts = self.remote_counts();
        self.computers.update_in_place(|c| c.counts = counts);
    }

    // How many sessions each computer sent, pinned or not.
    fn remote_counts(&self) -> HashMap<String, usize> {
        self.rack
            .remote_computers()
            .into_iter()
            .map(|c| {
                let n = self.rack.sessions_of(&c).len();
                (c, n)
            })
            .collect()
    }

    fn link_event(&mut self, event: Event, cx: &mut Context<Self>) {
        let now = SystemTime::now();
        let mut rack_changed = false;
        match event {
            Event::Ready { id } => self.computers.update_in_place(|c| c.own_id = Some(id)),
            Event::Paired(peers) => {
                // A computer you unpaired, here or there, or whose switch you turned off, takes
                // its tiles with it, and so does one sessions.json held tiles of that the paired
                // list lacks, such as one unpaired as Plates quit.
                for computer in self.rack.remote_computers() {
                    if peers.iter().all(|p| p.id != computer) {
                        rack_changed |= self.rack.drop_computer(&computer);
                    }
                }
                for p in peers.iter().filter(|p| !p.shown) {
                    rack_changed |= self.rack.drop_computer(&p.id);
                }
                if let Some(linked) = self.linked.as_mut() {
                    linked.peers = peers.clone();
                }
                self.computers.update_in_place(|c| {
                    c.unpairing.retain(|id| peers.iter().any(|p| &p.id == id));
                    c.peers = peers;
                });
            }
            Event::Link { peer, state } => {
                let since = match state {
                    LinkState::Down { since } => Some(since),
                    LinkState::Direct | LinkState::Relay => None,
                };
                rack_changed |= self.rack.set_unreachable(&peer, since);
                self.computers.update_in_place(|c| {
                    c.links.insert(peer, state);
                });
            }
            Event::Sessions { peer, sessions } => {
                let name = self.peer_name(&peer);
                let shared = sessions
                    .iter()
                    .filter_map(|(_, v)| remote::read(v))
                    .collect();
                self.rack.mirror_all(&peer, &name, shared, now);
                rack_changed = true;
            }
            Event::Session { peer, session, .. } => {
                if let Some(shared) = remote::read(&session) {
                    let name = self.peer_name(&peer);
                    self.rack.mirror(&peer, &name, shared, now);
                    rack_changed = true;
                }
            }
            Event::Gone { peer, id } => rack_changed |= self.rack.forget_remote(&peer, &id),
            Event::Read { id, turned_at, .. } => {
                rack_changed |= self.rack.read_elsewhere(&id, turned_at, now);
            }
            Event::Nearby(nearby) => self.computers.update_in_place(|c| c.nearby = nearby),
            Event::Pairing(Pairing::Code { peer, code, serial }) => {
                self.computers.update_in_place(|c| {
                    c.pairing = Some((peer, code));
                    c.pairing_serial = Some(serial);
                });
            }
            // A pairing's end clears the page only while that pairing is the one it shows, since
            // the end of one you replaced with another can come after the new one's code.
            Event::Pairing(Pairing::Done { serial, .. }) => {
                self.computers.update_in_place(|c| {
                    if c.pairing_serial == Some(serial) {
                        c.pairing = None;
                        c.pairing_serial = None;
                    }
                    c.done += 1;
                    c.looking_since = None;
                });
                if let Some(linked) = &self.linked {
                    linked.link.browse(false);
                }
            }
            Event::Pairing(Pairing::Ended { why, serial, .. }) => {
                let note = ended_note(&why);
                self.computers.update_in_place(|c| {
                    if c.pairing_serial != Some(serial) {
                        return;
                    }
                    c.pairing = None;
                    c.pairing_serial = None;
                    if let Some(note) = note {
                        c.note(note);
                    }
                });
            }
            Event::Request(request) => self.show_request(request, cx),
        }
        if rack_changed {
            self.after_change(cx);
        }
        self.computers.notify(cx);
        cx.notify();
    }

    /// Fills the Paired computers page with the showcase's made-up computers: the one whose
    /// session the showcase's rack shows, and one more that's down.
    pub(crate) fn showcase_computers(&mut self) {
        let now = SystemTime::now();
        let counts = self.remote_counts();
        self.computers.update_in_place(|c| {
            c.peers = crate::showcase::computers();
            for p in &c.peers {
                let state = match counts.get(&p.id) {
                    Some(_) => LinkState::Direct,
                    None => LinkState::Down {
                        since: now - Duration::from_secs(40 * 60),
                    },
                };
                c.links.insert(p.id.clone(), state);
            }
            c.counts = counts;
        });
    }

    /// The list the band's badge opens, with how many rows, headings, and second lines under
    /// a heading it has as the rack stands.
    pub(crate) fn remote_list_kind(&self) -> crate::menu::MenuKind {
        let computers = self.rack.remote_computers();
        let notes = computers
            .iter()
            .filter(|c| {
                self.rack.sessions_of(c).iter().any(|(t, _)| {
                    t.session()
                        .and_then(|s| s.remote.as_ref())
                        .is_some_and(|r| r.unreachable_since.is_some())
                })
            })
            .count();
        crate::menu::MenuKind::Remote {
            rows: computers
                .iter()
                .map(|c| self.rack.sessions_of(c).len())
                .sum(),
            groups: computers.len(),
            notes,
        }
    }

    /// Every session of your paired computers, grouped by computer in the order of their names,
    /// and within each, the ones that need you first, with whether each is pinned.
    pub(crate) fn listed_sessions(&self) -> Vec<(plates_core::Tile, bool)> {
        use plates_core::SessionState;
        let rank = |t: &plates_core::Tile| match t.session().map(|s| s.state) {
            Some(SessionState::NeedsApproval) => 0,
            Some(SessionState::YourTurn) => 1,
            Some(SessionState::Unread) => 2,
            Some(SessionState::Working) => 3,
            Some(SessionState::Waiting) => 4,
            Some(SessionState::New) => 5,
            Some(SessionState::Done) => 6,
            Some(SessionState::Ended) | None => 7,
        };
        let name_of = |t: &plates_core::Tile| {
            t.session()
                .and_then(|s| s.remote.as_ref())
                .map(|r| (r.name.clone(), r.computer.clone()))
                .unwrap_or_default()
        };
        let mut all: Vec<(plates_core::Tile, bool)> = self
            .rack
            .remote_computers()
            .iter()
            .flat_map(|c| self.rack.sessions_of(c))
            .map(|(t, pinned)| (t.clone(), pinned))
            .collect();
        all.sort_by_key(|(t, _)| (name_of(t), rank(t)));
        all
    }

    /// Pins a session from the remote list, which keeps a visiting one, or takes a pinned one
    /// off the rack, and returns whether it's pinned now.
    pub(crate) fn toggle_pin(&mut self, id: plates_core::TileId, cx: &mut Context<Self>) -> bool {
        let now = SystemTime::now();
        let pinned = if self.rack.pin(id, now) || self.rack.keep(id) {
            true
        } else {
            self.rack.unpin(id, now);
            false
        };
        self.after_change(cx);
        pinned
    }

    /// Opens a session from the remote list. One you haven't pinned visits the rack while you're
    /// on it, and goes back to the list once you open another session from Plates, unless you
    /// pin it (user, 2026-12-03).
    pub(crate) fn open_listed(&mut self, id: plates_core::TileId, cx: &mut Context<Self>) {
        self.menu = None;
        if self.rack.visit(id, SystemTime::now()) {
            self.after_change(cx);
        }
        self.open_tile(id, cx);
    }

    /// Keeps the visiting session on the rack, from its tile's menu.
    pub(crate) fn keep_visit(&mut self, id: plates_core::TileId, cx: &mut Context<Self>) {
        self.menu = None;
        if self.rack.keep(id) {
            self.after_change(cx);
        }
    }

    // Opening another session from Plates sends a visiting one back to the remote list.
    pub(crate) fn leave_visit(
        &mut self,
        opening: Option<plates_core::TileId>,
        cx: &mut Context<Self>,
    ) {
        let visiting = self.rack.visiting();
        if visiting.is_some()
            && visiting != opening
            && self.rack.end_visit(SystemTime::now()).is_some()
        {
            self.after_change(cx);
        }
    }

    fn peer_name(&self, peer: &str) -> String {
        self.linked
            .as_ref()
            .map_or_else(|| peer.to_string(), |l| l.name_of(peer))
    }

    /// Opens the Paired computers page under the grip band, where the rack's menu was, growing
    /// out of the menu's rectangle as the menu fades.
    pub(crate) fn open_computers(&mut self, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.close_card(cx);
        if let Some(window) = self.computers_window.take() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
        let empty = self.computers.read(cx).peers.is_empty();
        if empty {
            self.computers_browse(true, cx);
        }
        // The page draws what the entity holds, so the entity takes the rack's copy first.
        self.computers.notify(cx);
        let height = ComputersView::height_for(self.computers.read(cx));
        let s = self.scale;
        let r = native::window_rect(self.hwnd);
        let area = native::edges_at((r.left, r.top)).area;
        let (w, h) = (f64::from(RACK_MENU_W) * s, f64::from(height) * s);
        let x = (r.right - f64::from(1. + MOON_INSET) * s - w)
            .clamp(area.left, (area.right - w).max(area.left));
        let y = r.top + f64::from(1. + MOON_INSET + MOON_H + 4.) * s;
        let bounds = Rect::new((x, y), (w, h));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px((x / s) as f32), px((y / s) as f32)),
                size(px(RACK_MENU_W), px(height)),
            ))),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            inactive_frame_interval: None,
            ..Default::default()
        };
        let rack = cx.entity().downgrade();
        let state = self.computers.entity();
        match cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                ComputersView::new(
                    rack,
                    state,
                    bounds,
                    (crate::menu::RACK_MENU_H, height),
                    window,
                    cx,
                )
            })
        }) {
            Ok(window) => self.computers_window = Some(window),
            Err(e) => eprintln!("Couldn't open the Paired computers page: {e}"),
        }
    }

    /// The page closed itself, at a press outside it.
    pub(crate) fn computers_closed(&mut self, cx: &mut Context<Self>) {
        self.computers_window = None;
        self.computers_browse(false, cx);
    }

    /// Whether the Pair a computer page shows, while which the link asks each copy of Plates it
    /// finds on the network for its name.
    pub(crate) fn computers_browse(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(linked) = &self.linked {
            linked.link.browse(on);
        }
        self.computers.update_in_place(|c| {
            c.looking_since = on.then(Instant::now);
            if !on {
                c.nearby.clear();
            }
        });
        self.computers.notify(cx);
    }

    pub(crate) fn computers_pair(&mut self, peer: &str, cx: &mut Context<Self>) {
        if let Some(linked) = &self.linked {
            linked.link.pair(peer);
        }
        self.computers.notify(cx);
    }

    pub(crate) fn computers_note(&mut self, text: &str, cx: &mut Context<Self>) {
        self.computers.update_in_place(|c| c.note(text));
        self.computers.notify(cx);
    }

    pub(crate) fn computers_cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(linked) = &self.linked {
            linked.link.cancel_pairing();
        }
        self.computers.update_in_place(|c| c.pairing = None);
        self.computers.notify(cx);
    }

    /// Turns a computer's "Show its sessions" switch on or off. Turning it off takes its tiles
    /// off at once, before the link's answer comes.
    pub(crate) fn computers_show(&mut self, peer: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(linked) = &self.linked {
            linked.link.set_shown(peer, on);
        }
        if !on && self.rack.drop_computer(peer) {
            self.after_change(cx);
        }
        self.computers.update_in_place(|c| {
            if let Some(p) = c.peers.iter_mut().find(|p| p.id == peer) {
                p.shown = on;
            }
        });
        self.computers.notify(cx);
    }

    /// Unpairs a computer once the Undo row the click leaves has gone, as dismissing a tile does
    /// (user, 2026-12-03).
    pub(crate) fn computers_unpair(&mut self, peer: &str, cx: &mut Context<Self>) {
        let name = self.peer_name(peer);
        self.computers
            .update_in_place(|c| c.unpairing.push(peer.to_string()));
        self.computers.notify(cx);
        self.unpair_later(peer.to_string(), name, cx);
    }

    /// Unpairs a computer for good, as its Undo row goes. The rack redraws at its next tick.
    pub(crate) fn unpair_now(&mut self, peer: &str) {
        if let Some(linked) = &self.linked {
            linked.link.unpair(peer);
        }
        if self.rack.drop_computer(peer) {
            self.sessions_dirty = true;
        }
    }

    /// Brings a computer back to the page, from its Unpair's Undo.
    pub(crate) fn undo_unpair(&mut self, peer: &str, cx: &mut Context<Self>) {
        self.computers
            .update_in_place(|c| c.unpairing.retain(|id| id != peer));
        self.computers.notify(cx);
    }

    // The request tile that a pairing started on another computer puts at the rack's top, and
    // takes away when it ends. It grows in and shrinks out as a tile does. A wrong code empties
    // the boxes for the next try.
    fn show_request(&mut self, request: Option<Request>, cx: &mut Context<Self>) {
        let now = Instant::now();
        let tries_were = self.request.as_ref().map(|r| r.tries_left);
        match &request {
            Some(r) => {
                if r.wrong && tries_were != Some(r.tries_left) {
                    self.code_clear = true;
                }
                match self.request_row.as_mut().filter(|row| !row.leaving) {
                    Some(row) => row.request = r.clone(),
                    None => {
                        self.request_row = Some(RequestRow {
                            request: r.clone(),
                            since: now,
                            leaving: false,
                        })
                    }
                }
            }
            None => {
                if let Some(row) = self.request_row.as_mut().filter(|row| !row.leaving) {
                    row.leaving = true;
                    row.since = now;
                }
                self.code_clear = true;
                // The boxes held the keyboard until now, so it goes back to the app you were in.
                self.release_code(true);
            }
        }
        self.request = request;
        cx.notify();
    }

    /// The four digits typed into the request tile's boxes.
    pub(crate) fn type_code(&mut self, digits: &str) {
        if let (Some(linked), Some(request)) = (&self.linked, &self.request) {
            linked.link.type_code(request.id, digits);
        }
    }

    /// Decline on the request tile.
    pub(crate) fn decline_request(&mut self, cx: &mut Context<Self>) {
        if let (Some(linked), Some(request)) = (&self.linked, &self.request) {
            linked.link.decline(request.id);
        }
        self.show_request(None, cx);
    }

    /// Gives the request tile's boxes the keyboard, as the field for adding a tile takes it, so
    /// you can type the code (record/areas/rack/01-window.md#focus). Only one of the two holds
    /// it at a time, so an open field closes first.
    pub(crate) fn start_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.field.is_some() {
            self.end_field(window, cx);
        }
        if self.code_focus.is_none() {
            self.code_focus = Some(CodeFocus {
                prev_focus: native::foreground_window(),
                been_active: window.is_window_active(),
            });
        }
        let hwnd = self.hwnd;
        native::allow_activation(hwnd, true);
        self.code_input.update(cx, |s, cx| s.focus(window, cx));
        cx.spawn_in(window, async move |this, cx| {
            native::set_foreground(hwnd);
            this.update_in(cx, |this, window, cx| {
                this.code_input.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Ends typing in the boxes, as the field ends: Esc and the request's end hand the keyboard
    /// back to the window that had it, and a press elsewhere on the rack, the field taking the
    /// keyboard, or another app coming to the front leaves it where it went.
    pub(crate) fn release_code(&mut self, hand_back: bool) {
        let Some(focus) = self.code_focus.take() else {
            return;
        };
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            if hand_back {
                native::set_foreground(focus.prev_focus);
            }
            native::allow_activation(hwnd, false);
        });
    }

    /// What the boxes hold after a keystroke: the digits typed, at most four. The fourth sends
    /// the code to the other computer, and the boxes keep it until the answer, which empties them
    /// for another try after a wrong one.
    pub(crate) fn code_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.code_input.read(cx).value().to_string();
        let digits: String = value.chars().filter(char::is_ascii_digit).take(4).collect();
        if digits != value {
            self.code_input
                .update(cx, |s, cx| s.set_value(digits.clone(), window, cx));
        }
        if digits.len() == 4 && self.code_sent.as_deref() != Some(digits.as_str()) {
            self.type_code(&digits);
            self.code_sent = Some(digits);
        }
        cx.notify();
    }

    /// Empties the boxes once a wrong code's answer or the request's end asked for it, which
    /// needs the window, so the rack's frame does it.
    pub(crate) fn clear_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.code_clear) {
            return;
        }
        self.code_sent = None;
        self.code_input
            .update(cx, |s, cx| s.set_value(String::new(), window, cx));
    }
}

/// What the Pair a computer page says about a pairing that ended, from the reason the link
/// gives, or nothing for one you canceled yourself.
fn ended_note(why: &str) -> Option<String> {
    Some(match why {
        "canceled" => return None,
        "declined" => "The other computer declined.".to_string(),
        "5 minutes" => "The code ran out after 5 minutes.".to_string(),
        "3 wrong codes" => "Three wrong codes ended the pairing.".to_string(),
        "unreachable" => "That computer can't be reached.".to_string(),
        "busy" => "That computer is pairing with another.".to_string(),
        "not an ID" => "That isn't an ID from Plates.".to_string(),
        "this computer" => "That's this computer's own ID.".to_string(),
        other => format!("The pairing ended: {other}."),
    })
}

/// The state both pages show, kept by the rack, which updates it in place and tells the open
/// page to draw again.
pub(crate) struct Shared {
    entity: Entity<Computers>,
    /// The state as the rack last changed it, which goes to the entity at the next `notify`.
    state: Computers,
}

impl Shared {
    pub(crate) fn new(cx: &mut App) -> Self {
        Shared {
            entity: cx.new(|_| Computers::default()),
            state: Computers::default(),
        }
    }

    pub(crate) fn read(&self, _: &App) -> &Computers {
        &self.state
    }

    pub(crate) fn entity(&self) -> Entity<Computers> {
        self.entity.clone()
    }

    pub(crate) fn update_in_place(&mut self, f: impl FnOnce(&mut Computers)) {
        f(&mut self.state);
    }

    /// Copies the state to the entity the page reads, and has the page draw it.
    pub(crate) fn notify<T>(&self, cx: &mut Context<T>) {
        let state = self.state.clone();
        self.entity.update(cx, |c, cx| {
            *c = state;
            cx.notify();
        });
    }
}

/// Who had the keyboard before the request tile's boxes took it, and whether the rack's window
/// has been active since, after which losing activation ends typing, as it ends the field.
pub(crate) struct CodeFocus {
    prev_focus: isize,
    pub(crate) been_active: bool,
}

/// The request tile, with when it began growing in or shrinking out.
pub(crate) struct RequestRow {
    pub(crate) request: Request,
    since: Instant,
    pub(crate) leaving: bool,
}

impl RequestRow {
    /// How far the tile has grown, from 0 to 1, eased as a tile's row is (rows.rs).
    pub(crate) fn factor(&self, now: Instant) -> f32 {
        use crate::rows::{ENTER, LEAVE, ease_in_out, ease_out, progress};
        if self.leaving {
            1. - ease_in_out(progress(now, self.since, LEAVE))
        } else {
            ease_out(progress(now, self.since, ENTER))
        }
    }

    pub(crate) fn animating(&self, now: Instant) -> bool {
        let over = if self.leaving {
            crate::rows::LEAVE
        } else {
            crate::rows::ENTER
        };
        now.duration_since(self.since) < over
    }

    /// Whether it has finished shrinking out, so the rack can let it go.
    pub(crate) fn gone(&self, now: Instant) -> bool {
        self.leaving && !self.animating(now)
    }
}

/// The request tile's boxes, an input the rack draws as four boxes.
pub(crate) fn code_input(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx))
}
