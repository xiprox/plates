//! The Paired computers page and the Pair a computer page, in a popup window that opens from the
//! rack's menu where the menu was, and what both pages show, which the rack keeps current as the
//! link reports changes (record/areas/link/01-link.md).

use std::{
    collections::HashMap,
    time::{Duration, Instant, SystemTime},
};

use gpui_kit::*;
use plates_link::{LinkState, Peer};

use crate::{
    menu::clock,
    motion::Rect,
    native,
    popup::{self, Fade, GROW, OPEN},
    rack_view::RackView,
    view::{
        AMBER, GREEN, MUTED, PAIR_BG, PAIR_BUTTON, PAIR_BUTTON_HOVER, PAIR_BUTTON_TEXT, PAIR_TEXT,
        TEXT, TEXT2, TILE,
    },
};

/// How long the Pair a computer page says "Still looking" before it says whether it found any.
const LOOKING: Duration = Duration::from_secs(10);

/// How long a note under the pairing buttons stays, such as why a pairing ended.
const NOTE_FOR: Duration = Duration::from_secs(6);

// The pages lay their parts out at these heights, so the window can be sized to them before GPUI
// lays them out.
const PAD: f32 = 12.;
const GAP: f32 = 8.;
const HEADER_H: f32 = 24.;
const SUB_H: f32 = 32.;
const CARD_H: f32 = 94.;
const LABEL_H: f32 = 22.;
const ROW_H: f32 = 34.;
const LINE_H: f32 = 16.;
const BY_ID_H: f32 = 84.;
const CODE_H: f32 = 132.;

/// How long the page's content takes to slide in when you go from one page to the other, and how
/// far it slides, toward where you went (user, 2026-12-03).
const SLIDE: Duration = Duration::from_millis(160);
const SLIDE_BY: f32 = 8.;

/// How long the spinner in the row that says the page is looking takes to turn once.
const TURN: Duration = Duration::from_millis(900);

/// What both pages show, which the rack keeps current.
#[derive(Clone, Default)]
pub struct Computers {
    /// This computer's endpoint ID, once the link has bound, which "Copy this Mac's ID" copies.
    pub own_id: Option<String>,
    pub peers: Vec<Peer>,
    pub links: HashMap<String, LinkState>,
    /// How many of each computer's sessions the rack shows.
    pub counts: HashMap<String, usize>,
    /// The unpaired copies of Plates on this network, by endpoint ID, with their names.
    pub nearby: Vec<(String, String)>,
    /// When the Pair a computer page began looking, for "Still looking".
    pub looking_since: Option<Instant>,
    /// The pairing this computer started: the other computer's endpoint ID and the code to type
    /// there.
    pub pairing: Option<(String, String)>,
    /// The link's serial for that pairing, which says which pairing an end is for.
    pub pairing_serial: Option<u64>,
    /// The computers whose Unpair's Undo is up, which the page leaves out.
    pub unpairing: Vec<String>,
    /// A line under the pairing buttons, such as why a pairing ended, and until when.
    pub note: Option<(String, Instant)>,
    /// How many pairings this computer started have finished, each of which turns the Pair a
    /// computer page back into the list.
    pub done: u32,
}

impl Computers {
    /// The computers the page lists: the paired ones, less those whose Undo is up.
    fn listed(&self) -> Vec<&Peer> {
        self.peers
            .iter()
            .filter(|p| !self.unpairing.contains(&p.id))
            .collect()
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), Instant::now() + NOTE_FOR));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    List,
    Pair,
}

/// "Mac" or "PC", as the buttons and the request tile call a computer by its OS.
pub(crate) const THIS: &str = if cfg!(target_os = "macos") {
    "Mac"
} else {
    "PC"
};

pub struct ComputersView {
    rack: WeakEntity<RackView>,
    state: Entity<Computers>,
    page: Page,
    hwnd: isize,
    /// Whether the mouse buttons have been up since the page opened, so the click that opened
    /// it doesn't close it.
    armed: bool,
    /// The window's rectangle on screen, in physical pixels, at its full height when it opened.
    /// The window keeps its left, top, and right edges while its height eases.
    bounds: Rect,
    /// The height the window eases from, the height it eases to, and when it started, in the
    /// rack's logical pixels, so the page grows out of the menu that opened it and grows or
    /// shrinks as what it holds changes, rather than snapping (user, 2026-12-03).
    ease: (f32, f32, Instant),
    /// The height the window was last given.
    applied: f32,
    fade: Fade,
    /// When you last went from one page to the other, and which way: 1 into Pair a computer, and
    /// -1 back out of it.
    slid: Option<(Instant, f32)>,
    /// How many pairings had finished when the page last looked.
    done: u32,
    /// When each computer's switch last flipped, for its knob's slide.
    flipped: HashMap<String, Instant>,
    /// When the page opened, which the spinner turns from.
    opened: Instant,
}

impl ComputersView {
    pub fn new(
        rack: WeakEntity<RackView>,
        state: Entity<Computers>,
        bounds: Rect,
        // The height of the menu the page opens from, where the menu was, and the page's own.
        (from, height): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hwnd = native::hwnd_of(window);
        let done = state.read(cx).done;
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let fade = Fade::new(hwnd);
        let scale = (bounds.bottom - bounds.top) / f64::from(height);
        let start = Rect {
            bottom: bounds.top + f64::from(from) * scale,
            ..bounds
        };
        cx.spawn(async move |_, cx| {
            native::take_over(hwnd);
            native::set_bounds(hwnd, start);
            if cfg!(target_os = "macos") {
                Fade::reveal(hwnd, None);
            } else {
                native::set_shadow(hwnd, false);
                cx.background_executor().timer(OPEN).await;
                native::set_shadow(hwnd, true);
            }
        })
        .detach();
        ComputersView {
            rack,
            state,
            page: Page::List,
            hwnd,
            armed: false,
            bounds,
            ease: (from, height, Instant::now()),
            applied: from,
            fade,
            slid: None,
            done,
            flipped: HashMap::new(),
            opened: Instant::now(),
        }
    }

    /// The height the page needs for what `state` holds, which the rack opens the window at.
    pub fn height_for(state: &Computers) -> f32 {
        let page = if state.listed().is_empty() {
            Page::Pair
        } else {
            Page::List
        };
        Self::blocks_height(&Self::layout(state, page))
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rack
            .update(cx, |rack, cx| rack.computers_closed(cx))
            .ok();
        self.fade.close(window, cx);
    }

    // The window's height this frame, as it eases toward the page's.
    fn height_now(&self) -> f32 {
        let (from, to, at) = self.ease;
        from + (to - from) * popup::eased(at, GROW)
    }

    // Goes to the other page, its content sliding in from the side you went toward.
    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            let toward = if page == Page::Pair { 1. } else { -1. };
            self.slid = Some((Instant::now(), toward));
        }
    }

    fn blocks_height(blocks: &[Block]) -> f32 {
        let inner: f32 = blocks.iter().map(|b| b.height()).sum::<f32>()
            + GAP * blocks.len().saturating_sub(1) as f32;
        inner + 2. * PAD + 2.
    }

    // The parts of a page, top to bottom: the list of computers, or with nothing paired, the
    // Pair a computer page under the list's title, as its empty state (user, 2026-12-03).
    fn layout(state: &Computers, page: Page) -> Vec<Block> {
        let listed = state.listed();
        let empty = listed.is_empty();
        let mut blocks = Vec::new();
        if page == Page::List && !empty {
            blocks.push(Block::Header {
                back: false,
                pair: true,
            });
            blocks.push(Block::Subtitle);
            blocks.extend(listed.iter().map(|p| Block::Card(p.id.clone())));
            return blocks;
        }
        blocks.push(Block::Header {
            back: !empty,
            pair: false,
        });
        if empty {
            blocks.push(Block::Subtitle);
        }
        blocks.push(Block::Label("ON THIS NETWORK"));
        let nearby: Vec<&(String, String)> = state
            .nearby
            .iter()
            .filter(|(id, _)| state.peers.iter().all(|p| &p.id != id))
            .collect();
        let pairing = state.pairing.as_ref().map(|(peer, _)| peer.clone());
        // A pairing with an endpoint ID you pasted has no row of its own, so its code comes first.
        if let Some(peer) = &pairing
            && nearby.iter().all(|(id, _)| id != peer)
        {
            blocks.push(Block::Code(peer.clone()));
        }
        for (id, _) in &nearby {
            if pairing.as_ref() == Some(id) {
                blocks.push(Block::Code(id.clone()));
            } else {
                blocks.push(Block::Nearby(id.clone()));
            }
        }
        let looking = state
            .looking_since
            .is_some_and(|since| since.elapsed() < LOOKING);
        let found = !nearby.is_empty() || pairing.is_some();
        if looking {
            blocks.push(Block::Looking { found });
        } else if !found {
            blocks.push(Block::NoneFound);
        }
        blocks.push(Block::Label("NOT ON THIS NETWORK"));
        blocks.push(Block::ById);
        if state
            .note
            .as_ref()
            .is_some_and(|(_, until)| *until > Instant::now())
        {
            blocks.push(Block::Note);
        }
        blocks
    }
}

/// One part of a page, laid out at its own height.
enum Block {
    Header {
        back: bool,
        pair: bool,
    },
    Subtitle,
    Card(String),
    Label(&'static str),
    Nearby(String),
    Code(String),
    /// The row that says the page is still looking, after any it found.
    Looking {
        found: bool,
    },
    /// The row that says the page looked and found none.
    NoneFound,
    /// How to pair a computer on another network, with its two buttons.
    ById,
    Note,
}

impl Block {
    fn height(&self) -> f32 {
        match self {
            Block::Header { .. } => HEADER_H,
            Block::Subtitle => SUB_H,
            Block::Card(_) => CARD_H,
            Block::Label(_) => LABEL_H,
            Block::Nearby(_) | Block::Looking { .. } | Block::NoneFound => ROW_H,
            Block::Code(_) => CODE_H,
            Block::Note => LINE_H,
            Block::ById => BY_ID_H,
        }
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    styled_button(id, label, 0x2A2B2F, 0x34363C, 0xD8D8DC)
}

// The buttons inside a pairing's blue box, in its blue-gray.
fn pair_button(id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
    styled_button(id, label, PAIR_BUTTON, PAIR_BUTTON_HOVER, PAIR_BUTTON_TEXT)
}

fn styled_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    bg: u32,
    hover: u32,
    color: u32,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let label = (!label.is_empty()).then_some(label);
    div()
        .id(id)
        .flex_none()
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(rgb(bg))
        .hover(move |s| s.bg(rgb(hover)))
        .text_size(px(11.5))
        .text_color(rgb(color))
        .children(label)
}

fn icon(path: &'static str, color: u32) -> Svg {
    svg()
        .flex_none()
        .path(path)
        .size(px(16.))
        .text_color(rgb(color))
}

// A row for what the page hasn't found, dashed where a found computer's row is filled.
fn pending_row(h: Pixels) -> Div {
    div()
        .h(h)
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(rgb(0x2C2D31))
        .text_size(px(12.))
        .text_color(rgb(MUTED))
}

/// An endpoint ID is 64 hexadecimal digits, as iroh writes it.
fn is_endpoint_id(text: &str) -> bool {
    text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit())
}

impl ComputersView {
    fn render_block(&self, block: &Block, state: &Computers, cx: &mut Context<Self>) -> AnyElement {
        let h = px(block.height());
        match block {
            Block::Header { back, pair } => {
                let title = if *back {
                    "Pair a computer"
                } else {
                    "Paired computers"
                };
                // The back button is a button as "+ Pair" is, rather than a bare chevron, which read
                // as a small square (user, 2026-12-03).
                let back = back.then(|| {
                    div()
                        .id("back")
                        .flex_none()
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(rgb(0x2A2B2F))
                        .hover(|s| s.bg(rgb(0x34363C)))
                        .child(icon("plates/chevron-left.svg", TEXT2).size(px(14.)))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.go(Page::List);
                            this.rack
                                .update(cx, |rack, cx| rack.computers_browse(false, cx))
                                .ok();
                            cx.notify();
                        }))
                });
                let pair = pair.then(|| {
                    button("pair", "")
                        .gap(px(4.))
                        .child(icon("plates/plus.svg", TEXT2).size(px(13.)))
                        .child("Pair")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.go(Page::Pair);
                            this.rack
                                .update(cx, |rack, cx| rack.computers_browse(true, cx))
                                .ok();
                            cx.notify();
                        }))
                });
                div()
                    .h(h)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .children(back)
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title),
                            ),
                    )
                    .children(pair)
                    .into_any_element()
            }
            Block::Subtitle => div()
                .h(h)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(rgb(MUTED))
                .child(
                    "Open Plates on the other computer, then pair it here. Your own tiles stay on each computer.",
                )
                .into_any_element(),
            Block::Card(id) => self.card(id, state, cx),
            // A heading over what the page found, set as the menus' headings are, so it doesn't
            // read as one of the rows under it (user, 2026-12-03).
            Block::Label(text) => div()
                .h(h)
                .px(px(2.))
                .flex()
                .items_end()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child(*text)
                .into_any_element(),
            Block::Nearby(id) => {
                let name = state
                    .nearby
                    .iter()
                    .find(|(n, _)| n == id)
                    .map_or_else(String::new, |(_, name)| name.clone());
                let peer = id.clone();
                div()
                    .h(h)
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .bg(rgb(TILE))
                    .child(icon("plates/computer.svg", MUTED))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(TEXT))
                            .child(name),
                    )
                    .child(button(("pair-nearby", hash(id)), "Pair").on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.rack
                                .update(cx, |rack, cx| rack.computers_pair(&peer, cx))
                                .ok();
                        },
                    )))
                    .into_any_element()
            }
            Block::Code(id) => {
                let name = state
                    .nearby
                    .iter()
                    .find(|(n, _)| n == id)
                    .map_or_else(|| format!("{}…", &id[..id.len().min(10)]), |(_, n)| n.clone());
                let code = state
                    .pairing
                    .as_ref()
                    .map(|(_, c)| c.clone())
                    .unwrap_or_default();
                div()
                    .h(h)
                    .px(px(12.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .bg(rgb(PAIR_BG))
                    .child(
                        div()
                            .h(px(18.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon("plates/computer.svg", 0x74AEFF))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(TEXT))
                                    .truncate()
                                    .child(name),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(10.))
                            .h(px(14.))
                            .text_size(px(11.))
                            .text_color(rgb(PAIR_TEXT))
                            .child("Type this code on that computer"),
                    )
                    .child(
                        div()
                            .mt(px(10.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .font_family(crate::view::MONO)
                            .text_size(px(24.))
                            .text_color(rgb(TEXT))
                            .children(code.chars().map(|c| div().child(c.to_string()))),
                    )
                    .child(
                        div().mt(px(12.)).flex().child(
                            pair_button("cancel", "Cancel").on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.rack
                                        .update(cx, |rack, cx| rack.computers_cancel(cx))
                                        .ok();
                                },
                            )),
                        ),
                    )
                    .into_any_element()
            }
            // While the page looks, a dashed row with a turning spinner holds the place of the
            // computers it may still find.
            Block::Looking { found } => {
                let turned = std::f32::consts::TAU
                    * (self.opened.elapsed().as_secs_f32() / TURN.as_secs_f32()).fract();
                pending_row(h)
                    .child(
                        icon("plates/spinner.svg", MUTED)
                            .with_transformation(Transformation::rotate(radians(turned))),
                    )
                    .child(if *found {
                        "Looking for more\u{2026}"
                    } else {
                        "Looking for Plates on this network\u{2026}"
                    })
                    .into_any_element()
            }
            Block::NoneFound => pending_row(h)
                .pr(px(6.))
                .child(div().flex_1().child("No other Plates found"))
                .child(button("look-again", "Look again").on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.rack
                            .update(cx, |rack, cx| rack.computers_browse(true, cx))
                            .ok();
                    },
                )))
                .into_any_element(),
            Block::ById => {
                let own = state.own_id.clone();
                div()
                    .h(h)
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .rounded(px(8.))
                    .bg(rgb(TILE))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(rgb(TEXT2))
                            .child(format!(
                                "Copy this {THIS}'s ID, then choose Paste an ID on the other computer."
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(button("copy-id", format!("Copy this {THIS}'s ID")).on_click(
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(id) = &own {
                                        cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                                        this.rack
                                            .update(cx, |rack, cx| {
                                                rack.computers_note(
                                                    "Copied. Paste it on the other computer.",
                                                    cx,
                                                )
                                            })
                                            .ok();
                                    }
                                }),
                            ))
                            .child(button("paste-id", "Paste an ID").on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    let text = cx
                                        .read_from_clipboard()
                                        .and_then(|c| c.text())
                                        .map(|t| t.trim().to_string())
                                        .unwrap_or_default();
                                    if is_endpoint_id(&text) {
                                        this.rack
                                            .update(cx, |rack, cx| rack.computers_pair(&text, cx))
                                            .ok();
                                    } else {
                                        this.rack
                                            .update(cx, |rack, cx| {
                                                rack.computers_note(
                                                    "The clipboard holds no ID from Plates.",
                                                    cx,
                                                )
                                            })
                                            .ok();
                                    }
                                },
                            ))),
                    )
                    .into_any_element()
            }
            Block::Note => div()
                .h(h)
                .flex()
                .items_center()
                .text_size(px(11.))
                .text_color(rgb(AMBER))
                .truncate()
                .children(state.note.as_ref().map(|(t, _)| t.clone()))
                .into_any_element(),
        }
    }

    // A paired computer's card: its name, how the link runs and how many of its sessions show,
    // then its switch and Unpair, the two things you do to it (user, 2026-12-03).
    fn card(&self, id: &str, state: &Computers, cx: &mut Context<Self>) -> AnyElement {
        let Some(peer) = state.peers.iter().find(|p| p.id == id).cloned() else {
            return div().h(px(CARD_H)).into_any_element();
        };
        let (dot, how) = match state.links.get(id) {
            Some(LinkState::Direct) => (Some(GREEN), "Direct".to_string()),
            Some(LinkState::Relay) => (None, "Via relay".to_string()),
            Some(LinkState::Down { since }) => (None, unreachable_since(*since)),
            None => (None, "Connecting".to_string()),
        };
        let count = state.counts.get(id).copied().unwrap_or(0);
        let status = if peer.shown {
            let unit = if count == 1 { "session" } else { "sessions" };
            format!("{how} · {count} {unit}")
        } else {
            how
        };
        let shown = peer.shown;
        let (switch_peer, unpair_peer) = (peer.id.clone(), peer.id.clone());
        let switch = crate::view::switch(shown, self.flipped.get(id).copied());
        div()
            .h(px(CARD_H))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(rgb(TILE))
            .child(
                div()
                    .h(px(33.))
                    .flex()
                    .items_start()
                    .gap(px(9.))
                    .child(icon("plates/computer.svg", MUTED).mt(px(1.)))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .truncate()
                                    .child(peer.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(11.))
                                    .text_color(rgb(MUTED))
                                    .children(
                                        dot.map(|c| div().size(px(6.)).rounded_full().bg(rgb(c))),
                                    )
                                    .child(status),
                            ),
                    ),
            )
            .child(div().mt(px(9.)).mb(px(8.)).h(px(1.)).bg(rgb(0x2C2D31)))
            .child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id(("switch", hash(id)))
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .text_size(px(12.))
                            .text_color(rgb(0xC8C8CC))
                            .child(switch)
                            .child("Show its sessions")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.flipped.insert(switch_peer.clone(), Instant::now());
                                this.rack
                                    .update(cx, |rack, cx| {
                                        rack.computers_show(&switch_peer, !shown, cx)
                                    })
                                    .ok();
                            })),
                    )
                    .child(button(("unpair", hash(id)), "Unpair").on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.rack
                                .update(cx, |rack, cx| rack.computers_unpair(&unpair_peer, cx))
                                .ok();
                        },
                    ))),
            )
            .into_any_element()
    }
}

/// "Unreachable since 14:02", on the clock you read.
pub(crate) fn unreachable_since(since: SystemTime) -> String {
    format!(
        "Unreachable since {}",
        clock(since, native::utc_offset(), native::uses_24_hour_clock())
    )
}

// An element ID from an endpoint ID, for the buttons of each computer.
fn hash(id: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}

impl Render for ComputersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The page never takes keyboard focus, so, as a menu does, it reads the mouse buttons each
        // frame, and a press outside it closes it.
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

        // The view can't hold the state across the calls below, which take `cx`, so it draws a
        // copy, which holds a few dozen small fields.
        let state = self.state.read(cx).clone();
        if state.done != self.done {
            self.done = state.done;
            self.go(Page::List);
        }
        let blocks = Self::layout(&state, self.page);
        let height = Self::blocks_height(&blocks);
        if (height - self.ease.1).abs() > 0.5 {
            self.ease = (self.height_now(), height, Instant::now());
        }
        // The window's top stays put while its bottom follows the height, as the dismissed list's
        // does when you forget a row. The page is drawn at the height of this frame and clips
        // what's below it, so nothing on it moves while the window grows or shrinks.
        let now = self.height_now();
        if (now - self.applied).abs() > 0.1 {
            self.applied = now;
            let bottom = self.bounds.top + f64::from(now) * native::scale(window);
            let r = Rect {
                bottom,
                ..self.bounds
            };
            let hwnd = self.hwnd;
            // GPUI can't take the WM_MOVE a SetWindowPos sends while it draws, as
            // RackView::place says, so the move waits for a task.
            cx.foreground_executor()
                .spawn(async move { native::set_bounds(hwnd, r) })
                .detach();
        }
        let (shift, shown) = match self.slid {
            Some((at, toward)) => {
                let k = popup::eased(at, SLIDE);
                (toward * SLIDE_BY * (1. - k), k)
            }
            None => (0., 1.),
        };
        let children: Vec<AnyElement> = blocks
            .iter()
            .map(|b| self.render_block(b, &state, cx))
            .collect();
        // A closing page still shows as it fades, and a cover over it takes the pointer.
        let cover = self
            .fade
            .is_closing()
            .then(|| div().absolute().size_full().occlude());
        div()
            .relative()
            .opacity(self.fade.shown())
            .w_full()
            .h(px(now))
            .overflow_hidden()
            .font_family("Inter")
            .line_height(relative(1.21))
            .p(px(PAD))
            .rounded(px(14.))
            .bg(rgb(0x141416))
            .border_1()
            .border_color(rgb(0x34363C))
            .child(
                div()
                    .flex_none()
                    .relative()
                    .left(px(shift))
                    .opacity(shown)
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .children(children),
            )
            .children(cover)
    }
}
