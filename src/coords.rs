//! Screen coordinates and dimensions.
//! Ported from `app/src/coords.h`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Position {
    pub point: Point,
    pub screen_size: Size,
}

impl Position {
    pub fn new(x: i32, y: i32, width: u16, height: u16) -> Self {
        Self {
            point: Point { x, y },
            screen_size: Size { width, height },
        }
    }
}
