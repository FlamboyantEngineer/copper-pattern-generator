//! Points in millimetres.

use std::ops::{Add, Mul, Sub};

/// A point or a direction in millimetres.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec2 {
    /// To the right.
    pub x: f64,
    /// Up in a [`Layout`](crate::Layout) that becomes a footprint.
    pub y: f64,
}

impl Vec2 {
    /// The centre.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// A point.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The point at a distance and an angle, in radians, from the centre.
    pub fn polar(radius: f64, angle: f64) -> Self {
        Self::new(radius * angle.cos(), radius * angle.sin())
    }

    /// The distance from the centre.
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// The distance to another point.
    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    /// The angle seen from the centre, in radians.
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }

    /// The scalar product.
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// The length of the vector product, positive when `other` is to the left.
    pub fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    /// The direction with a length of 1, `None` for a point.
    pub fn unit(self) -> Option<Self> {
        let length = self.length();
        (length >= 1e-12).then(|| self * (1.0 / length))
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;

    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}
