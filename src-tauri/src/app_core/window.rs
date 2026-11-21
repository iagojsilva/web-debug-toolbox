//! Initial placement of the main window: centered on its monitor with a margin of 10% of the
//! monitor's work area on every side (so 80% × 80%), never below the configured minimum size.

use tauri::{PhysicalPosition, PhysicalSize, Runtime, WebviewWindow};

/// Fraction of the work area left free on each side.
pub const MARGIN_FRACTION: f64 = 0.10;
/// Minimum window size in logical pixels (matches `minWidth`/`minHeight` in tauri.conf.json).
pub const MIN_LOGICAL: (f64, f64) = (960.0, 600.0);

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Window rectangle for a monitor work area: 10% margin per side, centered. The minimum size
/// (scaled to physical pixels) wins over the margin, but the window never exceeds the work area.
pub fn default_geometry(work_area: Rect, scale_factor: f64) -> Rect {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let fit = |avail: u32, min_logical: f64| -> u32 {
        let wanted = (f64::from(avail) * (1.0 - 2.0 * MARGIN_FRACTION)).round() as u32;
        let min = (min_logical * scale).round() as u32;
        wanted.max(min).min(avail)
    };
    let width = fit(work_area.width, MIN_LOGICAL.0);
    let height = fit(work_area.height, MIN_LOGICAL.1);
    Rect {
        x: work_area.x + ((work_area.width - width) / 2) as i32,
        y: work_area.y + ((work_area.height - height) / 2) as i32,
        width,
        height,
    }
}

/// Sizes and centers `window` on its monitor (or the primary one), then shows it. The window is
/// created hidden (`"visible": false`) so it does not flash at the config size first. Placement
/// failures are logged and the window is shown anyway.
pub fn place_and_show<R: Runtime>(window: &WebviewWindow<R>) {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
        // Wayland: a hidden window has no current monitor and there is no primary one.
        .or_else(|| {
            window
                .available_monitors()
                .ok()
                .and_then(|m| m.into_iter().next())
        });
    if let Some(m) = monitor {
        let wa = m.work_area();
        let rect = default_geometry(
            Rect {
                x: wa.position.x,
                y: wa.position.y,
                width: wa.size.width,
                height: wa.size.height,
            },
            m.scale_factor(),
        );
        if let Err(e) = window.set_size(PhysicalSize::new(rect.width, rect.height)) {
            eprintln!("warning: could not size the main window: {e}");
        }
        // Ignored by Wayland compositors, which place new windows themselves.
        if let Err(e) = window.set_position(PhysicalPosition::new(rect.x, rect.y)) {
            eprintln!("warning: could not position the main window: {e}");
        }
    } else {
        eprintln!("warning: no monitor found; keeping the configured window size");
        let _ = window.center();
    }
    if let Err(e) = window.show() {
        eprintln!("warning: could not show the main window: {e}");
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
