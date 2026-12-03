//! The rack's menus: a popup window of their own at the pointer that opened them, so they can
//! reach past the rack's edges without growing the rack's window.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::*;
use plates_core::{
    SessionState, Tile, TileId,
    install::Connection,
    timer::{MENU_HOURS, MENU_MINUTES, SNOOZE_HOURS},
};

use crate::{
    motion::Rect,
    native,
    popup::{self, Fade, OPEN},
    rack_view::RackView,
    updates::{State, Updates},
    view::{
        AMBER, APPROVAL_TEXT, BLUE, BORDER, GREEN, MUTED, TEAL, TEXT, TEXT2, TILE, WORKING_TEXT,
        YOUR_TURN_TEXT, marker, white,
    },
};

pub const MENU_W: f32 = 156.;

/// The lists of snoozed and archived tiles are wider than the other menus, for their titles.
const LIST_W: f32 = 260.;

/// The rack's own menu is wider still, as wide as the Paired computers page it opens, which
/// still fits inside the 304px rack.
pub(crate) const RACK_MENU_W: f32 = 284.;

/// The rack's menu's height: a 1px border and a 6px pad top and bottom, five 32px rows, and two
/// 11px separators. The Paired computers page grows out of it.
pub(crate) const RACK_MENU_H: f32 = 196.;

/// The width of the list of your computers' sessions, which shows each one's summary line.
const COMPUTER_W: f32 = 300.;

/// The tallest the list of your computers' sessions grows, past which it scrolls: 8 rows and
/// a heading.
const REMOTE_MAX_H: f32 = 13. + 27. + 44. * 8.;

/// How many rows the archive's list shows before it scrolls.
const ARCHIVE_ROWS: usize = 8;

/// Which menu a right-click opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    /// The timer lengths, from a tile's hourglass.
    Timer(TileId),
    /// Plates itself, from the grip band at the rack's top, with whether Plates starts at login,
    /// which the rack reads from the registry as it opens the menu, whether Plates is connected
    /// to Claude Code, as the rack last read it, and how many computers are paired.
    Rack {
        login: bool,
        connection: Option<Connection>,
        paired: usize,
    },
    /// A tile, from its text: whether a finished session's row marks its turn read or unread, and
    /// what the row that takes the tile off the rack does, which the rack works out as it opens
    /// the menu, since the menu's first frame is drawn while the rack is still handling the
    /// click. (read in gpui-pre 0.3.12, src/app.rs, App::open_window) The last field says
    /// whether the session runs on this computer, where "New session here" can open its folder.
    Tile(TileId, Option<bool>, TakeOff, bool),
    /// The snoozed tiles, from the moon in the grip band, with how many there were as it opened.
    Snoozed { count: usize },
    /// The tiles you removed, from the archive's box in the grip band, with how many there were
    /// as it opened.
    Archived { count: usize },
    /// The sessions of your paired computers, from the band's badge, under a heading for each
    /// computer: how many rows, headings, and headings with a second line there were as it opened.
    Remote {
        rows: usize,
        groups: usize,
        notes: usize,
    },
}

/// What the tile menu's last row does to the tile: dismisses a session until it needs you again,
/// clears an ended session's tile, or removes your own tile to the archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeOff {
    Dismiss,
    Clear,
    Remove,
    /// Takes a pinned session of another computer off the rack, back to the remote list.
    Unpin,
}

impl TakeOff {
    /// Whether the menu is a session tile's, whose first row opens a new session in its folder,
    /// rather than your own tile's.
    pub fn on_session(self) -> bool {
        self != TakeOff::Remove
    }
}

impl MenuKind {
    pub fn height(self) -> f32 {
        match self {
            // A 6px pad top and bottom, a 23px heading, six 32px rows to remind you in, a 27px
            // heading, four 32px rows to snooze for, and a 1px border.
            MenuKind::Timer(_) => 384.,
            MenuKind::Rack { .. } => RACK_MENU_H,
            // A 6px pad top and bottom, a 32px row each, and a 1px border.
            MenuKind::Tile(_, read, take_off, here) => {
                let rows =
                    1 + usize::from(read.is_some()) + usize::from(take_off.on_session() && here);
                14. + 32. * rows as f32
            }
            // A 6px pad top and bottom, a 23px heading, a 32px row per tile, and a 1px border.
            MenuKind::Snoozed { count } => 37. + 32. * count as f32,
            // The same with a 27px heading, which holds the Clear all button, and rows up to
            // `ARCHIVE_ROWS`, past which they scroll.
            MenuKind::Archived { count } => 41. + 32. * count.min(ARCHIVE_ROWS) as f32,
            // A 6px pad top and bottom, a 27px heading for each computer, 16px more for one that
            // can't be reached, a 44px row per session, and a 1px border, up to `REMOTE_MAX_H`,
            // past which the list scrolls.
            MenuKind::Remote {
                rows,
                groups,
                notes,
            } => (13. + 27. * groups as f32 + 16. * notes as f32 + 44. * rows as f32)
                .min(REMOTE_MAX_H),
        }
    }

    pub fn width(self) -> f32 {
        match self {
            MenuKind::Rack { .. } => RACK_MENU_W,
            MenuKind::Snoozed { .. } | MenuKind::Archived { .. } => LIST_W,
            MenuKind::Remote { .. } => COMPUTER_W,
            _ => MENU_W,
        }
    }

    /// Whether the menu opens from the grip band, under the band at the rack's right, rather
    /// than at the pointer: the snoozed and archived lists, and the rack's own menu, which is as
    /// wide as they are and would otherwise reach past the rack's right edge from the grip.
    pub fn opens_under_band(self) -> bool {
        matches!(
            self,
            MenuKind::Rack { .. }
                | MenuKind::Snoozed { .. }
                | MenuKind::Archived { .. }
                | MenuKind::Remote { .. }
        )
    }
}

pub struct MenuView {
    rack: WeakEntity<RackView>,
    kind: MenuKind,
    hwnd: isize,
    /// Whether the mouse buttons have been up since the menu opened, so the right-click that
    /// opened it doesn't close it.
    armed: bool,
    fade: Fade,
    /// Where the menu starts, `popup::DROP` short of where it settles, and where it settles, in
    /// physical pixels, and whether it has settled there, for Windows, where the menu moves
    /// itself frame by frame.
    from: Rect,
    to: Rect,
    settled: bool,
    /// The snoozed or archived tiles as they stood when the rack opened the list of them, with
    /// when each archived one was removed. The menu can't read the rack while drawing, since GPUI
    /// draws a new window once before open_window returns, and the rack is still handling the
    /// click then, so the read panics and Plates aborts. (read in gpui-pre 0.3.12, src/app.rs,
    /// App::open_window)
    listed: Vec<(Tile, Option<SystemTime>)>,
    /// Where an update stands. It's an entity of its own, so the menu can read it in its first
    /// frame while the rack still handles the click, as `listed` explains, and redraw when it
    /// changes.
    updates: Entity<Updates>,
    /// The listed sessions of a computer that are pinned to the rack, for their pins.
    pinned: Vec<TileId>,
    /// When Start at login's switch last flipped, for its knob's slide.
    login_moved: Option<Instant>,
}

impl MenuView {
    pub fn new(
        rack: WeakEntity<RackView>,
        kind: MenuKind,
        (from, to): (Rect, Rect),
        (listed, pinned): (Vec<(Tile, Option<SystemTime>)>, Vec<TileId>),
        updates: Entity<Updates>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hwnd = native::hwnd_of(window);
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        let fade = Fade::new(hwnd);
        // The menu fades in as it moves the last few pixels to where it settles, away from what
        // opened it (user, 2026-12-03). On Windows, DWM draws the shadow at full strength around
        // the whole window, so it waits for the fade to finish rather than outline a menu that
        // isn't there yet.
        cx.spawn(async move |_, cx| {
            native::take_over(hwnd);
            native::set_bounds(hwnd, from);
            if cfg!(target_os = "macos") {
                Fade::reveal(hwnd, Some(to));
            } else {
                native::set_shadow(hwnd, false);
                cx.background_executor().timer(OPEN).await;
                native::set_shadow(hwnd, true);
            }
        })
        .detach();
        MenuView {
            rack,
            kind,
            hwnd,
            armed: false,
            fade,
            from,
            to,
            settled: cfg!(target_os = "macos"),
            listed,
            updates,
            pinned,
            login_moved: None,
        }
    }

    /// Shows where Plates' connection to Claude Code stands in the rack's menu, as the rack read
    /// it again while the menu was open.
    pub fn set_connection(&mut self, now: Option<Connection>, cx: &mut Context<Self>) {
        if let MenuKind::Rack { connection, .. } = &mut self.kind
            && *connection != now
        {
            *connection = now;
            cx.notify();
        }
    }

    fn row(id: impl Into<ElementId>, label: &str) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .rounded(px(6.))
            .text_size(px(13.))
            .text_color(rgb(TEXT))
            .hover(|s| s.bg(rgb(BORDER)))
            // A label too long for its row ends in an ellipsis, so what follows it stays whole.
            .child(div().min_w_0().truncate().child(label.to_string()))
    }

    // A heading over a menu's rows, 23px tall, or 27px with `top` above it to part it from the
    // rows before it.
    fn heading(text: &'static str, top: f32) -> AnyElement {
        div()
            .pt(px(top))
            .pb(px(4.))
            .px(px(10.))
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(MUTED))
            .child(text)
            .into_any_element()
    }

    // The timer's menu has two parts: lengths to remind you in, which keep the tile on the rack
    // with its timer, and lengths to snooze it for, which take it off the rack until then
    // (user, 2026-11-16).
    fn timer_items(&self, tile: TileId, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut items = vec![Self::heading("REMIND ME IN", 6.)];
        for m in MENU_MINUTES {
            items.push(
                Self::row(("minutes", u64::from(m)), &format!("{m} min"))
                    .on_click(Self::pick(tile, m, cx))
                    .into_any_element(),
            );
        }
        for h in MENU_HOURS {
            items.push(
                Self::row(("hours", u64::from(h)), &hours(h, ""))
                    .on_click(Self::pick(tile, h * 60, cx))
                    .into_any_element(),
            );
        }
        items.push(Self::heading("SNOOZE", 10.));
        for h in SNOOZE_HOURS {
            items.push(
                Self::row(("snooze", u64::from(h)), &hours(h, "For "))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.rack
                            .update(cx, |rack, cx| rack.snooze_for(tile, h, cx))
                            .ok();
                        this.fade.close(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        items.push(
            Self::row("tomorrow", "Until tomorrow")
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.rack
                        .update(cx, |rack, cx| rack.pick_tomorrow(tile, cx))
                        .ok();
                    this.fade.close(window, cx);
                }))
                .into_any_element(),
        );
        items
    }

    // Each snoozed tile, with its marker as it stands now and when it comes back, and a click
    // brings it back now (user, 2026-11-16).
    fn snoozed_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut items = vec![Self::heading("SNOOZED", 6.)];
        let now = SystemTime::now();
        let offset = native::utc_offset();
        let hours24 = native::uses_24_hour_clock();
        let rows: Vec<_> = self
            .listed
            .iter()
            .map(|(t, _)| (t.id, marker(t, false), t.title(), t.timer.later_ends()))
            .collect();
        for (id, mark, title, ends) in rows {
            let when = ends
                .map(|e| back_at(e, now, offset, hours24))
                .unwrap_or_default();
            items.push(
                div()
                    .id(("snoozed", id.0))
                    .h(px(32.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(rgb(BORDER)))
                    .child(mark)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(rgb(TEXT))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.5))
                            .text_color(rgb(MUTED))
                            .child(when),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.rack.update(cx, |rack, cx| rack.wake(id, cx)).ok();
                        this.fade.close(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        items
    }

    // The tiles you removed, newest first, each with its marker as it stands now and how long ago
    // you removed it, and a click brings one back. Clear all forgets them (user, 2026-11-16).
    fn archived_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = SystemTime::now();
        let clear = div()
            .id("clear")
            .px(px(7.))
            .py(px(2.))
            .rounded(px(5.))
            .text_size(px(11.))
            .text_color(rgb(MUTED))
            .hover(|s| s.bg(rgb(BORDER)).text_color(rgb(TEXT)))
            .child("Clear all")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.rack.update(cx, |rack, cx| rack.clear_archive(cx)).ok();
                this.close(window, cx);
            }));
        let heading = div()
            .h(px(27.))
            .pl(px(10.))
            .pr(px(3.))
            .pb(px(4.))
            .flex()
            .items_end()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("DISMISSED"),
            )
            .child(clear);
        let rows: Vec<_> = self
            .listed
            .iter()
            .map(|(t, at)| (t.id, marker(t, false), t.title(), *at))
            .collect();
        let rows = rows.into_iter().map(|(id, mark, title, at)| {
            let when = at.map(|at| ago(at, now)).unwrap_or_default();
            let row: SharedString = format!("archived-{}", id.0).into();
            // Hovering a row swaps how long ago you removed it for an × that forgets it, as Clear
            // all forgets every row (user, 2026-11-17).
            let forget = div()
                .id(("forget", id.0))
                .absolute()
                .top(px(-4.))
                .right(px(-6.))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .opacity(0.)
                .group_hover(row.clone(), |s| s.opacity(1.))
                .hover(|s| s.bg(white(0.08)))
                .child(
                    svg()
                        .path("plates/x.svg")
                        .size(px(14.))
                        .text_color(rgb(MUTED)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.forget(id, window, cx);
                }));
            div()
                .id(("archived", id.0))
                .group(row.clone())
                .flex_none()
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(6.))
                .hover(|s| s.bg(rgb(BORDER)))
                .child(mark)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(rgb(TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .text_size(px(11.5))
                        .text_color(rgb(MUTED))
                        .child(div().group_hover(row, |s| s.opacity(0.)).child(when))
                        .child(forget),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.rack.update(cx, |rack, cx| rack.unarchive(id, cx)).ok();
                    this.fade.close(window, cx);
                }))
        });
        vec![
            heading.into_any_element(),
            div()
                .id("archive-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element(),
        ]
    }

    /// What picking a length does: starts the tile's timer for `minutes` and closes the menu.
    fn pick(
        tile: TileId,
        minutes: u32,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.rack
                .update(cx, |rack, cx| rack.pick_minutes(tile, minutes, cx))
                .ok();
            this.fade.close(window, cx);
        })
    }

    // The rack's menu, in two groups and Quit: what Plates is connected to, Claude Code and your
    // other computers, then how Plates runs, at login and at which version (user, 2026-12-03).
    fn rack_items(
        &self,
        login: bool,
        connection: Option<Connection>,
        paired: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = (paired > 0).then(|| paired.to_string());
        vec![
            self.claude_code_row(connection, cx),
            Self::row("computers", "Paired computers")
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.5))
                        .text_color(rgb(MUTED))
                        .children(count)
                        .child(
                            svg()
                                .path("plates/chevron-right.svg")
                                .size(px(14.))
                                .text_color(rgb(MUTED)),
                        ),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.close(window, cx);
                    this.rack
                        .update(cx, |rack, cx| rack.open_computers(cx))
                        .ok();
                }))
                .into_any_element(),
            separator(),
            // Plates starts at login only once you turn it on, here or in the tray's menu, since
            // it adds Plates to what the OS runs when you sign in (user, 2026-11-16). The switch
            // flips in place and leaves the menu open, as a setting does.
            Self::row("login", "Start at login")
                .child(crate::view::switch(login, self.login_moved))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    let MenuKind::Rack { login, .. } = &mut this.kind else {
                        return;
                    };
                    if !native::set_start_at_login(!*login) {
                        eprintln!("Couldn't change whether Plates starts at login.");
                    }
                    *login = native::starts_at_login();
                    this.login_moved = Some(Instant::now());
                    this.rack.update(cx, |rack, _| rack.login_changed()).ok();
                    cx.notify();
                }))
                .into_any_element(),
            self.update_row(cx),
            separator(),
            Self::row("quit", "Quit Plates")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if this.rack.update(cx, |rack, cx| rack.quit(cx)).is_err() {
                        cx.quit();
                    }
                }))
                .into_any_element(),
        ]
    }

    // Claude Code's row says where the connection stands, since "Connect to Claude Code" with a
    // check mark read as an action still to do (user, 2026-12-03). While Plates is connected, the
    // state gives way to "Disconnect…" with the pointer on the row, as a dismissed tile's time
    // gives way to its ×, and otherwise a button says what a click does. A click anywhere on the
    // row asks before it changes anything, as the tray's item does
    // (record/areas/hooks/01-claude-code-hooks.md).
    fn claude_code_row(
        &self,
        connection: Option<Connection>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row: SharedString = "claude-code".into();
        let right = match connection {
            Some(Connection::On) => div()
                .flex_none()
                .relative()
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(rgb(MUTED))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .group_hover(row.clone(), |s| s.opacity(0.))
                        .child(dot(GREEN))
                        .child("Connected"),
                )
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .text_color(rgb(TEXT2))
                        .opacity(0.)
                        .group_hover(row.clone(), |s| s.opacity(1.))
                        .child("Disconnect\u{2026}"),
                ),
            Some(Connection::Stale) => div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(dot(AMBER))
                .child(row_button("Update", row.clone())),
            Some(Connection::Off) | None => row_button("Connect", row.clone()),
        };
        Self::row("claude-code", "Claude Code")
            .group(row)
            .child(right)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.rack
                    .update(cx, |rack, cx| rack.connect_from_menu(cx))
                    .ok();
                this.close(window, cx);
            }))
            .into_any_element()
    }

    // The row for updates says where an update stands, with the version that runs at its right,
    // or the teal dot once an update is ready. A click looks again, and keeps the menu open while
    // the row follows the look, or installs a ready update, after which the rack quits for the
    // updater (record/areas/build/01-updates.md).
    fn update_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let (state, version) = {
            let updates = self.updates.read(cx);
            (updates.state.clone(), updates.version.clone())
        };
        let label = match &state {
            State::NotInstalled => "Development build".to_string(),
            State::Idle => "Check for updates".to_string(),
            State::Checking => "Checking for updates…".to_string(),
            State::UpToDate => "Up to date".to_string(),
            State::Failed => "Couldn't check for updates".to_string(),
            State::Downloading(v) => format!("Downloading {v}…"),
            State::Ready(v) => format!("Update to {v}"),
            State::Installing => "Updating…".to_string(),
        };
        let right = if matches!(state, State::Ready(_)) {
            div()
                .flex_none()
                .size(px(7.))
                .rounded_full()
                .bg(rgb(TEAL))
                .into_any_element()
        } else {
            div()
                .flex_none()
                .text_size(px(11.5))
                .text_color(rgb(MUTED))
                .child(version)
                .into_any_element()
        };
        Self::row("update", &label)
            .child(right)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let state = this.updates.read(cx).state.clone();
                match state {
                    State::Ready(_) => {
                        this.updates.update(cx, |updates, cx| updates.install(cx));
                    }
                    State::Idle | State::UpToDate | State::Failed => {
                        this.updates.update(cx, |updates, cx| updates.check(cx));
                    }
                    _ => {}
                }
            }))
            .into_any_element()
    }

    fn tile_items(
        &self,
        tile: TileId,
        read: Option<bool>,
        take_off: TakeOff,
        here: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut items = Vec::new();
        // A session on another computer has its folder there, and the rack starts sessions on
        // this computer only (user, 2026-12-03).
        if take_off.on_session() && here {
            items.push(
                Self::row("new-session", "New session here")
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.rack
                            .update(cx, |rack, cx| rack.new_session(Some(tile), cx))
                            .ok();
                        this.close(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        if let Some(read) = read {
            let label = if read {
                "Mark as read"
            } else {
                "Mark as unread"
            };
            items.push(
                Self::row("read", label)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.rack
                            .update(cx, |rack, cx| rack.set_read(tile, read, cx))
                            .ok();
                        this.close(window, cx);
                    }))
                    .into_any_element(),
            );
        }
        let label = match take_off {
            TakeOff::Dismiss => "Dismiss",
            TakeOff::Clear => "Clear",
            TakeOff::Remove => "Remove",
            TakeOff::Unpin => "Unpin",
        };
        items.push(
            Self::row("take-off", label)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.rack
                        .update(cx, |rack, cx| rack.take_off(tile, cx))
                        .ok();
                    this.close(window, cx);
                }))
                .into_any_element(),
        );
        items
    }

    // Your paired computers' sessions, under a heading for each computer, the ones that need you
    // first: a click on one opens it, which pins it to the rack, and its pin puts it on the rack
    // or takes it off with the list left open (user, 2026-12-03).
    fn remote_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let computer_of = |t: &Tile| {
            t.session()
                .and_then(|s| s.remote.as_ref())
                .map(|r| (r.computer.clone(), r.name.clone(), r.unreachable_since))
        };
        let mut items: Vec<AnyElement> = Vec::new();
        let mut last: Option<String> = None;
        for (t, _) in &self.listed {
            let Some((computer, name, down)) = computer_of(t) else {
                continue;
            };
            if last.as_ref() != Some(&computer) {
                let count = self
                    .listed
                    .iter()
                    .filter(|(o, _)| computer_of(o).is_some_and(|(c, _, _)| c == computer))
                    .count();
                let unit = if count == 1 { "session" } else { "sessions" };
                let note = down.map(|since| {
                    div()
                        .h(px(16.))
                        .px(px(10.))
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(crate::computers::unreachable_since(since))
                });
                items.push(
                    div()
                        .h(px(27.))
                        .px(px(10.))
                        .pb(px(4.))
                        .flex()
                        .items_end()
                        .justify_between()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.to_uppercase()),
                        )
                        .child(format!("{count} {unit}"))
                        .into_any_element(),
                );
                items.extend(note.map(IntoElement::into_any_element));
                last = Some(computer);
            }
            let dim = if down.is_some() { 0.45 } else { 1. };
            let id = t.id;
            let pinned = self.pinned.contains(&id);
            let (line, color) = list_line(t);
            // The pin's hover box is 32px in the 44px row, 6px from its right edge, so the box is
            // as far from the row's right edge as from its top and bottom.
            let pin = div()
                .id(("pin", id.0))
                .flex_none()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .hover(|s| s.bg(white(0.08)))
                .child(
                    svg()
                        .path("plates/pin.svg")
                        .size(px(15.))
                        .text_color(rgb(if pinned { BLUE } else { MUTED })),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let on = this
                        .rack
                        .update(cx, |rack, cx| rack.toggle_pin(id, cx))
                        .unwrap_or(false);
                    this.pinned.retain(|p| *p != id);
                    if on {
                        this.pinned.push(id);
                    }
                    cx.notify();
                }));
            let row = div()
                .id(("listed", id.0))
                .opacity(dim)
                .flex_none()
                .h(px(44.))
                .pl(px(10.))
                .pr(px(6.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(6.))
                .hover(|s| s.bg(rgb(BORDER)))
                .child(marker(t, false))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(TEXT))
                                .child(t.title()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(rgb(color))
                                .child(line),
                        ),
                )
                .child(pin)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.rack
                        .update(cx, |rack, cx| rack.open_listed(id, cx))
                        .ok();
                    this.close(window, cx);
                }));
            items.push(row.into_any_element());
        }
        vec![
            div()
                .id("remote-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(items)
                .into_any_element(),
        ]
    }

    // Forgets an archived tile and takes its row out of the list, which shrinks from the bottom,
    // under the badge it opened from, or closes once it's empty.
    fn forget(&mut self, id: TileId, window: &mut Window, cx: &mut Context<Self>) {
        self.rack
            .update(cx, |rack, cx| rack.forget_archived(id, cx))
            .ok();
        self.listed.retain(|(t, _)| t.id != id);
        if self.listed.is_empty() {
            self.close(window, cx);
            return;
        }
        let was = self.kind.height();
        self.kind = MenuKind::Archived {
            count: self.listed.len(),
        };
        let r = native::window_rect(self.hwnd);
        let scale = (r.bottom - r.top) / f64::from(was);
        let bottom = r.top + f64::from(self.kind.height()) * scale;
        native::set_bounds(self.hwnd, Rect { bottom, ..r });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rack.update(cx, |rack, _| rack.menu_closed()).ok();
        self.fade.close(window, cx);
    }

    /// Fades the menu out and removes it, for the rack, which has already let it go.
    pub fn fade_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fade.close(window, cx);
    }
}

impl Render for MenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The menu never takes keyboard focus, so the OS doesn't tell it about a click elsewhere.
        // While it's open, it reads the mouse buttons each frame instead, and a press outside it
        // closes it.
        let down = native::left_button_down() || native::right_button_down();
        if !down {
            self.armed = true;
        } else if self.armed
            && !self.fade.is_closing()
            && !native::window_rect(self.hwnd).contains(native::cursor_pos())
        {
            self.close(window, cx);
        }
        window.request_animation_frame();
        if !self.settled {
            let k = f64::from(popup::eased(self.fade.opened(), OPEN));
            let r = popup::between(self.from, self.to, k);
            let hwnd = self.hwnd;
            // GPUI can't take the WM_MOVE a SetWindowPos sends while it draws, as
            // RackView::place says, so the move waits for a task.
            cx.foreground_executor()
                .spawn(async move { native::set_bounds(hwnd, r) })
                .detach();
            self.settled = k >= 1.;
        }

        let items = match self.kind {
            MenuKind::Timer(tile) => self.timer_items(tile, cx),
            MenuKind::Rack {
                login,
                connection,
                paired,
            } => self.rack_items(login, connection, paired, cx),
            MenuKind::Tile(tile, read, take_off, here) => {
                self.tile_items(tile, read, take_off, here, cx)
            }
            MenuKind::Snoozed { .. } => self.snoozed_items(cx),
            MenuKind::Archived { .. } => self.archived_items(cx),
            MenuKind::Remote { .. } => self.remote_items(cx),
        };
        // A closing menu still shows as it fades, and a cover over it takes the pointer, so its
        // rows neither light up nor take a second click.
        let cover = self
            .fade
            .is_closing()
            .then(|| div().absolute().size_full().occlude());
        div()
            .relative()
            .opacity(self.fade.shown())
            .size_full()
            .font_family("Inter")
            .line_height(relative(1.21))
            .p(px(6.))
            .flex()
            .flex_col()
            // A row's 6px corners sit 7px inside the menu's edge, its 1px border and 6px pad, so
            // the menu's corners are 13px, and a highlighted row's corner runs parallel to the
            // menu's, as far from it as the row's sides are.
            .rounded(px(13.))
            .bg(rgb(TILE))
            .border_1()
            .border_color(rgb(0x34363C))
            .children(items)
            .children(cover)
    }
}

// A line between a menu's groups of rows, 11px with its margins.
fn separator() -> AnyElement {
    div()
        .flex_none()
        .h(px(1.))
        .mx(px(4.))
        .my(px(5.))
        .bg(rgb(0x2C2D31))
        .into_any_element()
}

fn dot(color: u32) -> Div {
    div().flex_none().size(px(6.)).rounded_full().bg(rgb(color))
}

// A button at the end of a menu row, which says what clicking the row does. The row's own hover
// color is the button's resting one, so the button lightens with the row to stay visible.
fn row_button(label: &'static str, row: SharedString) -> Div {
    div()
        .flex_none()
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(rgb(0x2A2B2F))
        .group_hover(row, |s| s.bg(rgb(0x3A3C42)))
        .text_size(px(11.5))
        .text_color(rgb(0xD8D8DC))
        .child(label)
}

// The line a listed session shows under its title, in its tile's colors.
fn list_line(t: &Tile) -> (String, u32) {
    let Some(s) = t.session() else {
        return (String::new(), MUTED);
    };
    let summary = s.summary.clone().unwrap_or_default();
    match s.state {
        SessionState::NeedsApproval => (summary, APPROVAL_TEXT),
        SessionState::YourTurn if s.read => (summary, TEXT2),
        SessionState::YourTurn => (summary, YOUR_TURN_TEXT),
        SessionState::Unread => (summary, TEXT),
        SessionState::Done => (summary, TEXT2),
        SessionState::Working => (s.line.clone().unwrap_or_default(), WORKING_TEXT),
        SessionState::Waiting => (summary, TEXT2),
        SessionState::New => ("New session".to_string(), WORKING_TEXT),
        SessionState::Ended => ("Ended".to_string(), MUTED),
    }
}

// How long ago you removed a tile: "just now", "12m ago", "3h ago", "yesterday", or "4d ago".
fn ago(at: SystemTime, now: SystemTime) -> String {
    let minutes = now.duration_since(at).unwrap_or_default().as_secs() / 60;
    match minutes {
        0 => "just now".to_string(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        1440..2880 => "yesterday".to_string(),
        _ => format!("{}d ago", minutes / 1440),
    }
}

// Seconds since 1970 on the local clock.
fn local_secs(t: SystemTime, utc_offset: i64) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
        + utc_offset
}

/// A time of day on the clock you read, such as "18:22", or "6:22 PM" on a 12-hour clock.
pub(crate) fn clock(t: SystemTime, utc_offset: i64, hours24: bool) -> String {
    let at = local_secs(t, utc_offset);
    let (hour, minute) = (at.rem_euclid(86_400) / 3600, at.rem_euclid(3600) / 60);
    if hours24 {
        format!("{hour:02}:{minute:02}")
    } else {
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
    }
}

// A length in hours as a menu row says it, after `lead`: "1 hour", or "For 2 hours".
fn hours(h: u32, lead: &str) -> String {
    let unit = if h == 1 { "hour" } else { "hours" };
    format!("{lead}{h} {unit}")
}

// When a snoozed tile comes back, in local time on the clock the OS shows you: "Returns 4:30 PM"
// or "Returns 16:30" later today, and "Returns tomorrow 4:00 AM" or "Returns tomorrow 04:00" on
// a later day (user, 2026-11-16).
fn back_at(ends: SystemTime, now: SystemTime, utc_offset: i64, hours24: bool) -> String {
    let (at, today) = (local_secs(ends, utc_offset), local_secs(now, utc_offset));
    let clock = clock(ends, utc_offset, hours24);
    if at.div_euclid(86_400) == today.div_euclid(86_400) {
        format!("Returns {clock}")
    } else {
        format!("Returns tomorrow {clock}")
    }
}

#[cfg(test)]
mod tests {
    // Only what the test needs, since the module's glob import of GPUI brings a `test` attribute
    // of its own, which shadows the standard one.
    use super::{ago, back_at};
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn ago_counts_minutes_hours_and_days() {
        let now = UNIX_EPOCH + Duration::from_secs(10 * 86_400);
        let before = |s: u64| now - Duration::from_secs(s);
        assert_eq!(ago(before(30), now), "just now");
        assert_eq!(ago(before(12 * 60), now), "12m ago");
        assert_eq!(ago(before(3 * 3600 + 59), now), "3h ago");
        assert_eq!(ago(before(30 * 3600), now), "yesterday");
        assert_eq!(ago(before(4 * 86_400), now), "4d ago");
    }

    #[test]
    fn a_return_time_follows_the_clock_you_read() {
        let now = UNIX_EPOCH + Duration::from_secs(14 * 3600 + 37 * 60);
        let at = |h: u64, m: u64| UNIX_EPOCH + Duration::from_secs(h * 3600 + m * 60);
        assert_eq!(back_at(at(18, 22), now, 0, false), "Returns 6:22 PM");
        assert_eq!(back_at(at(18, 22), now, 0, true), "Returns 18:22");
        assert_eq!(back_at(at(12, 5), now, 0, false), "Returns 12:05 PM");
        assert_eq!(
            back_at(at(28, 0), now, 0, false),
            "Returns tomorrow 4:00 AM"
        );
        assert_eq!(
            back_at(at(24, 30), now, 0, false),
            "Returns tomorrow 12:30 AM"
        );
        assert_eq!(back_at(at(28, 0), now, 0, true), "Returns tomorrow 04:00");
    }
}
