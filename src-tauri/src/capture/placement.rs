//! Where the capture window opens. macOS lays its screens out side by side in
//! points, whatever the pixel density of each. Tauri multiplies every value by
//! a scale: a screen's by its own, the pointer's by the primary screen's. So
//! each is turned back into points before they are compared.

use tauri::{LogicalPosition, PhysicalPosition, PhysicalRect, PhysicalSize};

type Point = LogicalPosition<f64>;

/// A rectangle in points, from its top left.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn in_points(position: PhysicalPosition<i32>, size: PhysicalSize<u32>, scale: f64) -> Self {
        let (position, size) = (position.to_logical(scale), size.to_logical(scale));
        Self { x: position.x, y: position.y, width: size.width, height: size.height }
    }

    fn contains(&self, point: Point) -> bool {
        (self.x..self.x + self.width).contains(&point.x) && (self.y..self.y + self.height).contains(&point.y)
    }
}

/// A screen, and the part of it the menu bar and the Dock leave free.
#[derive(Debug, Clone, Copy)]
pub(super) struct Screen {
    whole: Area,
    free: Area,
}

impl Screen {
    pub(super) fn new(
        position: PhysicalPosition<i32>,
        size: PhysicalSize<u32>,
        work_area: &PhysicalRect<i32, u32>,
        scale: f64,
    ) -> Self {
        Self {
            whole: Area::in_points(position, size, scale),
            free: Area::in_points(work_area.position, work_area.size, scale),
        }
    }
}

/// The top left of a window `width` points wide: centred across the screen the
/// pointer is on, a fifth of the way down. `None` when it is on none of them.
pub(super) fn beside_the_pointer(screens: &[Screen], pointer: Point, width: f64) -> Option<Point> {
    let free = screens.iter().find(|screen| screen.whole.contains(pointer))?.free;
    Some(Point::new(free.x + (free.width - width) / 2.0, free.y + free.height / 5.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f64 = 680.0;
    const ON_THE_LAPTOP: Point = Point::new(416.0, 223.0);
    const ON_THE_MONITOR: Point = Point::new(2452.0, 288.0);

    fn screen(position: (i32, i32), size: (u32, u32), menu_bar: u32, scale: f64) -> Screen {
        let work_area = PhysicalRect {
            position: PhysicalPosition::new(position.0, position.1 + menu_bar as i32),
            size: PhysicalSize::new(size.0, size.1 - menu_bar),
        };
        Screen::new(position.into(), size.into(), &work_area, scale)
    }

    /// A laptop screen of two pixels to the point, 1512 × 982 points.
    fn laptop() -> Screen {
        screen((0, 0), (3024, 1964), 66, 2.0)
    }

    /// A monitor of one pixel to the point on the laptop's right, 2560 × 1440.
    fn monitor() -> Screen {
        screen((1512, 0), (2560, 1440), 0, 1.0)
    }

    fn placed(screens: &[Screen], pointer: (f64, f64)) -> Option<Point> {
        beside_the_pointer(screens, pointer.into(), WIDTH).map(|at| Point::new(at.x.round(), at.y.round()))
    }

    #[test]
    fn it_opens_on_the_screen_the_pointer_is_on_wherever_on_it_that_is() {
        for corner in [(1.0, 1.0), (1511.0, 1.0), (1.0, 981.0), (1046.0, 566.0), (1511.0, 981.0)] {
            assert_eq!(placed(&[laptop(), monitor()], corner), Some(ON_THE_LAPTOP), "{corner:?}");
            assert_eq!(placed(&[laptop()], corner), Some(ON_THE_LAPTOP), "{corner:?} with one screen");
        }
        for corner in [(1512.0, 0.0), (4071.0, 1.0), (2000.0, 500.0), (4071.0, 1439.0)] {
            assert_eq!(placed(&[laptop(), monitor()], corner), Some(ON_THE_MONITOR), "{corner:?}");
        }
    }

    #[test]
    fn a_screen_left_of_and_above_the_primary_one_is_found_too() {
        let above_left = screen((-2560, -1440), (2560, 1440), 0, 1.0);
        assert_eq!(placed(&[laptop(), above_left], (-1.0, -1.0)), Some(Point::new(-1620.0, -1152.0)));
        assert_eq!(placed(&[laptop(), above_left], (0.0, 0.0)), Some(ON_THE_LAPTOP));
    }

    #[test]
    fn a_pointer_on_no_screen_has_no_place() {
        assert_eq!(placed(&[laptop(), monitor()], (100.0, 1200.0)), None);
        assert_eq!(placed(&[], (0.0, 0.0)), None);
    }
}
