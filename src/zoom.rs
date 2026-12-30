//! How big the pages are shown.

use serde::{Deserialize, Serialize};

/// The steps of Ctrl+ and Ctrl-, as fractions of the true size.
const STEPS: [f32; 16] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Zoom {
    /// Each page as wide as the window.
    Width,
    /// Each page whole in the window.
    Page,
    /// A fraction of the true size.
    Percent(f32),
}

impl Zoom {
    /// The next step above or below the size in use.
    pub fn step(now: f32, up: bool) -> Self {
        let next = if up {
            STEPS.iter().copied().find(|&s| s > now + 0.005).unwrap_or(4.0)
        } else {
            STEPS.iter().copied().rev().find(|&s| s < now - 0.005).unwrap_or(0.25)
        };
        Self::Percent(next)
    }
}

/// The size on screen of a page of so many points, in a window with that much room.
pub fn page_size(zoom: Zoom, (w, h): (f32, f32), (room_w, room_h): (f32, f32)) -> (f32, f32) {
    let (room_w, room_h) = (room_w.max(100.0), room_h.max(100.0));
    let width = match zoom {
        Zoom::Width => room_w,
        Zoom::Page => room_w.min(room_h * w / h),
        // A point is 1/72 of an inch, a pixel of the screen 1/96.
        Zoom::Percent(scale) => w * 96.0 / 72.0 * scale.clamp(0.25, 4.0),
    };
    (width, width * h / w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_up_and_down_and_stop_at_the_ends() {
        assert_eq!(Zoom::step(1.0, true), Zoom::Percent(1.1));
        assert_eq!(Zoom::step(1.0, false), Zoom::Percent(0.9));
        assert_eq!(Zoom::step(1.18, true), Zoom::Percent(1.25));
        assert_eq!(Zoom::step(4.0, true), Zoom::Percent(4.0));
        assert_eq!(Zoom::step(0.25, false), Zoom::Percent(0.25));
    }

    #[test]
    fn a_whole_page_fits_both_ways() {
        let (w, h) = page_size(Zoom::Page, (600.0, 800.0), (900.0, 400.0));
        assert_eq!((w, h), (300.0, 400.0));
    }
}
