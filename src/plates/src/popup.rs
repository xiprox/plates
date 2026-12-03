//! A popup window that grows out of a rectangle on the rack, as the hover card grows out of its
//! tile and the pull request chip's pop-out grows out of the chip. Each opens in a window of its
//! own, so it can reach past the rack's edges.

use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::{motion::Rect, native};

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
/// of its rows acts at once, and only the menu's fading waits.
pub const CLOSE: Duration = Duration::from_millis(90);

// How far through `length` the time since `at` is, eased out, from 0 to 1.
pub fn eased(at: Instant, length: Duration) -> f32 {
    let t = (at.elapsed().as_secs_f32() / length.as_secs_f32()).min(1.);
    1. - (1. - t).powi(3)
}

/// A popup's fade, in as it opens and out as it closes, after which the popup's window goes.
///
/// On macOS, the window server fades the window, since GPUI once stopped drawing a menu's frames
/// partway through a fade it drew itself, leaving the menu see-through
/// (record/areas/rack/log.md, 2026-11-24). On Windows, GPUI draws the popup at `shown`.
pub struct Fade {
    hwnd: isize,
    opened: Instant,
    closing: Option<Instant>,
}

impl Fade {
    /// Starts the popup see-through on macOS. The view calls it from its `new`, inside
    /// `open_window`, which draws a frame before it returns, so the popup never shows before it
    /// fades in.
    pub fn new(hwnd: isize) -> Self {
        #[cfg(target_os = "macos")]
        native::set_alpha(hwnd, 0.);
        Fade {
            hwnd,
            opened: Instant::now(),
            closing: None,
        }
    }

    /// Fades the popup in on macOS, moving it to `to` as it does if one is given. On Windows,
    /// `shown` fades it frame by frame, and `to` is the view's to reach.
    pub fn reveal(hwnd: isize, to: Option<Rect>) {
        #[cfg(target_os = "macos")]
        native::animate(hwnd, to, 1., OPEN.as_secs_f64());
        #[cfg(not(target_os = "macos"))]
        let _ = (hwnd, to);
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

    pub fn opened(&self) -> Instant {
        self.opened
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
        // DWM draws the shadow at full strength around the whole window, so it goes as the fade
        // starts rather than outline a popup that's going.
        #[cfg(target_os = "macos")]
        native::animate(self.hwnd, None, 0., CLOSE.as_secs_f64());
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

/// A popup's growth from the rectangle it opens over to its full size.
pub struct Grow {
    hwnd: isize,
    /// The rectangle on screen, in physical pixels, the popup grows from.
    from: Rect,
    start: Option<Instant>,
    shadow: bool,
    applied: Option<(i32, i32, i32, i32)>,
}

impl Grow {
    /// Takes over the popup's window `hwnd` and sets it over `from`. DWM draws the shadow around
    /// the whole window, so the shadow waits for the popup to finish growing, as the menu's waits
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
            from,
            start: None,
            shadow: false,
            applied: Some(key(from)),
        }
    }

    /// Sizes the window for this frame of the growth toward `full`, and returns whether the popup
    /// has reached it.
    pub fn step<V: 'static>(&mut self, full: Rect, cx: &mut Context<V>) -> bool {
        let start = *self.start.get_or_insert_with(Instant::now);
        let t = (start.elapsed().as_secs_f64() / GROW.as_secs_f64()).min(1.);
        let k = 1. - (1. - t).powi(3);
        let f = self.from;
        let lerp = |a: f64, b: f64| a + (b - a) * k;
        let r = Rect {
            left: lerp(f.left, full.left),
            top: lerp(f.top, full.top),
            right: lerp(f.right, full.right),
            bottom: lerp(f.bottom, full.bottom),
        };
        let hwnd = self.hwnd;
        if self.applied != Some(key(r)) {
            self.applied = Some(key(r));
            // GPUI can't take the WM_MOVE a SetWindowPos sends while it draws, as the rack's
            // RackView::place says, so the move waits for a task.
            cx.foreground_executor()
                .spawn(async move { native::set_bounds(hwnd, r) })
                .detach();
        }
        let grown = t >= 1.;
        if grown && !self.shadow {
            self.shadow = true;
            cx.foreground_executor()
                .spawn(async move { native::set_shadow(hwnd, true) })
                .detach();
        }
        grown
    }
}

/// The rectangle `k` of the way from `a` to `b`.
pub fn between(a: Rect, b: Rect, k: f64) -> Rect {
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
