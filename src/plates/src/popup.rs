//! A popup window that grows out of a rectangle on the rack, as the hover card grows out of its
//! tile and the pull request chip's pop-out grows out of the chip. Each opens in a window of its
//! own, so it can reach past the rack's edges.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::*;

use crate::{
    motion::Rect,
    native,
    rows::{ease_out, progress},
};

/// How long a popup takes to grow to its full size (user, 2026-11-15).
pub const GROW: Duration = Duration::from_millis(180);

/// The options for a popup's window, which opens over `from`, a rectangle on screen in physical
/// pixels, at the rack's `scale`. It never takes the keyboard.
pub fn options(from: Rect, scale: f64) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(
                px((from.left / scale) as f32),
                px((from.top / scale) as f32),
            ),
            size(
                px(((from.right - from.left) / scale) as f32),
                px(((from.bottom - from.top) / scale) as f32),
            ),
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
    }
}

/// How long a menu, or the Paired computers page, takes to fade in as it opens, and how far a
/// menu moves toward where it settles as it does (user, 2026-12-03).
pub const OPEN: Duration = Duration::from_millis(140);
pub const DROP: f64 = 6.;

/// How long a menu, or the Paired computers page, takes to fade out as it closes. A click on one
/// of its rows acts at once, without waiting for the fade.
pub const CLOSE: Duration = Duration::from_millis(90);

/// How far through `length` the time since `at` is, eased out, from 0 to 1.
pub fn eased(at: Instant, length: Duration) -> f32 {
    ease_out(progress(Instant::now(), at, length))
}

/// A popup's fade, in as it opens and out as it closes, after which the popup's window goes.
///
/// On macOS, the window server runs the fade, since GPUI once stopped drawing a menu's frames
/// partway through a fade it drew itself, leaving the menu see-through. The window server moved
/// a menu into place that way, and that its fade runs too, and finishes if GPUI stops drawing,
/// is unverified until someone watches a menu open on the Mac (record/areas/rack/log.md,
/// 2026-12-03). On Windows, GPUI draws the popup at `shown`.
pub struct Fade {
    hwnd: isize,
    opened: Instant,
    closing: Option<Instant>,
    /// Whether a close has started, for the task that opens the popup, which turns Windows'
    /// shadow on once the fade in ends and mustn't once the popup is going.
    closed: Rc<Cell<bool>>,
}

impl Fade {
    /// Opens the popup: puts its window `hwnd` at `from`, and fades it in, moving it to `to` on
    /// macOS if one is given. The view calls it from its `new`, inside `open_window`, which draws
    /// a frame before it returns, so on macOS the window turns see-through before then. On
    /// Windows, the view moves the window to `to` itself, with `Steps`.
    pub fn open<V: 'static>(
        hwnd: isize,
        from: Rect,
        to: Option<Rect>,
        cx: &mut Context<V>,
    ) -> Self {
        #[cfg(target_os = "macos")]
        native::set_alpha(hwnd, 0.);
        let closed = Rc::new(Cell::new(false));
        let gone = closed.clone();
        cx.spawn(async move |_, cx| {
            native::take_over(hwnd);
            native::set_bounds(hwnd, from);
            #[cfg(target_os = "macos")]
            {
                native::animate(hwnd, to, 1., OPEN.as_secs_f64());
                let _ = (cx, gone);
            }
            // DWM draws the shadow at full strength from the moment it's on, so it waits for the
            // fade to finish rather than outline a popup that isn't there yet (unverified, as
            // record/areas/rack/01-window.md says under Menus).
            #[cfg(not(target_os = "macos"))]
            {
                let _ = to;
                native::set_shadow(hwnd, false);
                cx.background_executor().timer(OPEN).await;
                if !gone.get() {
                    native::set_shadow(hwnd, true);
                }
            }
        })
        .detach();
        Fade {
            hwnd,
            opened: Instant::now(),
            closing: None,
            closed,
        }
    }

    /// How opaque GPUI draws the popup this frame: always 1 on macOS, where the window server
    /// fades it.
    pub fn shown(&self) -> f32 {
        if cfg!(target_os = "macos") {
            return 1.;
        }
        let open = eased(self.opened, OPEN);
        match self.closing {
            Some(at) => open * (1. - eased(at, CLOSE)),
            None => open,
        }
    }

    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }

    /// Fades the popup out, then removes its window. A second call does nothing.
    pub fn close<V: 'static>(&mut self, window: &mut Window, cx: &mut Context<V>) {
        if self.closing.is_some() {
            return;
        }
        self.closing = Some(Instant::now());
        self.closed.set(true);
        #[cfg(target_os = "macos")]
        native::animate(self.hwnd, None, 0., CLOSE.as_secs_f64());
        // The shadow goes as the fade out starts, rather than outline a popup that's going, as
        // `open` says.
        #[cfg(not(target_os = "macos"))]
        native::set_shadow(self.hwnd, false);
        let handle = window.window_handle();
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(CLOSE).await;
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        })
        .detach();
    }
}

/// A popup window's move from one rectangle toward another over `length`, easing out, a step on
/// each frame GPUI draws.
pub struct Steps {
    hwnd: isize,
    /// The rectangle on screen, in physical pixels, the window moves from.
    from: Rect,
    length: Duration,
    start: Option<Instant>,
    applied: Option<(i32, i32, i32, i32)>,
}

impl Steps {
    pub fn new(hwnd: isize, from: Rect, length: Duration) -> Self {
        Steps {
            hwnd,
            from,
            length,
            start: None,
            applied: Some(key(from)),
        }
    }

    /// Moves the window for this frame toward `to`, and returns whether it has reached it.
    pub fn step<V: 'static>(&mut self, to: Rect, cx: &mut Context<V>) -> bool {
        let start = *self.start.get_or_insert_with(Instant::now);
        let k = eased(start, self.length);
        let r = between(self.from, to, f64::from(k));
        if self.applied != Some(key(r)) {
            self.applied = Some(key(r));
            let hwnd = self.hwnd;
            // GPUI can't take the WM_MOVE a SetWindowPos sends while it draws, as the rack's
            // RackView::place says, so the move waits for a task.
            cx.foreground_executor()
                .spawn(async move { native::set_bounds(hwnd, r) })
                .detach();
        }
        k >= 1.
    }
}

/// A popup's growth from the rectangle it opens over to its full size.
pub struct Grow {
    hwnd: isize,
    steps: Steps,
    shadow: bool,
}

impl Grow {
    /// Takes over the popup's window `hwnd` and sets it over `from`. DWM draws the shadow around
    /// the whole window, so the shadow waits for the popup to finish growing, as a menu's waits
    /// for its fade.
    pub fn new<V: 'static>(hwnd: isize, from: Rect, cx: &mut Context<V>) -> Self {
        cx.spawn(async move |_, _| {
            native::take_over(hwnd);
            native::set_bounds(hwnd, from);
            native::set_shadow(hwnd, false);
        })
        .detach();
        Grow {
            hwnd,
            steps: Steps::new(hwnd, from, GROW),
            shadow: false,
        }
    }

    /// Sizes the window for this frame of the growth toward `full`, and returns whether the popup
    /// has reached it.
    pub fn step<V: 'static>(&mut self, full: Rect, cx: &mut Context<V>) -> bool {
        let grown = self.steps.step(full, cx);
        if grown && !self.shadow {
            self.shadow = true;
            let hwnd = self.hwnd;
            cx.foreground_executor()
                .spawn(async move { native::set_shadow(hwnd, true) })
                .detach();
        }
        grown
    }
}

/// The rectangle `k` of the way from `a` to `b`.
fn between(a: Rect, b: Rect, k: f64) -> Rect {
    let lerp = |a: f64, b: f64| a + (b - a) * k;
    Rect {
        left: lerp(a.left, b.left),
        top: lerp(a.top, b.top),
        right: lerp(a.right, b.right),
        bottom: lerp(a.bottom, b.bottom),
    }
}

fn key(r: Rect) -> (i32, i32, i32, i32) {
    (
        r.left.round() as i32,
        r.top.round() as i32,
        (r.right - r.left).round() as i32,
        (r.bottom - r.top).round() as i32,
    )
}
