//! The pillars of the core that go through the board.

use std::f64::consts::PI;

use copper_layout::{Path, Vec2, distance};
use ecad_model::geometry::{Contour, PathSegment, Point, mm};

use crate::transformer::{Core, Pillar, Transformer};
use crate::units::{um, up};

/// A hole of the board for a pillar, in micrometres: a rectangle that grew by a radius all around.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opening {
    /// The middle.
    pub(crate) center: Vec2,
    /// Half the rectangle inside the rounded corners.
    pub(crate) half: [i64; 2],
    /// The radius of the corners.
    pub(crate) radius: i64,
}

impl Opening {
    fn new(center: Vec2, pillar: Pillar, gap: f64) -> Self {
        let [width, height] = [um(pillar.width), um(pillar.height)];
        let radius = um(pillar.radius).min(width.min(height) / 2);
        Self {
            center,
            half: [width / 2 - radius, height / 2 - radius],
            radius: radius + um(gap),
        }
    }

    /// The pillar itself, when there is a gap of this width around it.
    pub(crate) const fn without(self, gap: i64) -> Self {
        Self {
            radius: self.radius - gap,
            ..self
        }
    }

    /// Its area in square micrometres.
    pub(crate) fn area(&self) -> f64 {
        let [x, y] = self.reach().map(|reach| reach as f64);
        4.0 * x * y - (4.0 - PI) * (self.radius as f64).powi(2)
    }

    /// How far its edge is from the middle along x and y.
    pub(crate) const fn reach(&self) -> [i64; 2] {
        [self.half[0] + self.radius, self.half[1] + self.radius]
    }

    /// How far its corners are from the middle.
    pub(crate) fn corner(&self) -> i64 {
        let [x, y] = self.half.map(|half| half as f64);
        x.hypot(y).ceil() as i64 + self.radius
    }

    /// The distance of a straight line from its edge, negative inside.
    pub(crate) fn distance(&self, line: [Vec2; 2]) -> f64 {
        let [x, y] = self.half.map(|half| half as f64);
        let at = line.map(|p| p - self.center);
        let inside = |p: Vec2| p.x.abs() <= x && p.y.abs() <= y;
        let corners = [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| Vec2::new(x, y));
        let [a, b, c, d] = corners;
        let nearest = if at.into_iter().any(inside) {
            0.0
        } else {
            let sides = [[a, b], [b, c], [c, d], [d, a]];
            let apart = sides.map(|side| distance(at, side).0);
            apart.into_iter().fold(f64::INFINITY, f64::min)
        };
        nearest - self.radius as f64
    }

    /// Its edge.
    pub(crate) fn contour(&self) -> Contour {
        let [x, y] = self.reach().map(|reach| reach as f64);
        let point = |p: Vec2| Point::from_mm(p.x * 1e-3, p.y * 1e-3);
        let corner = Vec2::new(x, y);
        let radius = mm(self.radius as f64 * 1e-3);
        if self.half == [0, 0] {
            return Contour::circle(point(self.center), radius);
        }
        let mut out = Contour::rounded_rect(
            point(self.center - corner),
            point(self.center + corner),
            radius,
        );
        // A side that is all corner is a line without a length, which design rule checks complain about.
        let mut at = out.start;
        out.segments.retain(|segment| match *segment {
            PathSegment::Line { to } => std::mem::replace(&mut at, to) != to,
            PathSegment::Arc { to, .. } => {
                at = to;
                true
            }
        });
        out
    }
}

/// The pillars of a core.
#[derive(Debug, Clone)]
pub(crate) struct Pillars {
    /// The ones with windings, row by row from the bottom left.
    pub(crate) wound: Vec<Opening>,
    /// The other ones.
    pub(crate) others: Vec<Opening>,
    pub(crate) rows: usize,
    pub(crate) columns: usize,
    /// The distance of the pillars along x and y.
    pub(crate) pitch: [i64; 2],
}

impl Pillars {
    pub(crate) fn new(of: &Transformer) -> Self {
        let pitch = of.pitch.map(um);
        let (rows, columns) = of.core.grid();
        let at = |index: usize, count: usize, pitch: i64| {
            (pitch * (2 * index as i64 - (count as i64 - 1)) / 2) as f64
        };
        let wound = (0..rows).flat_map(|row| {
            (0..columns).map(move |column| {
                let center = Vec2::new(at(column, columns, pitch[0]), at(row, rows, pitch[1]));
                Opening::new(center, of.pillar, of.pillar_gap)
            })
        });
        let others: &[f64] = match of.core {
            Core::Single => &[-1.0, 1.0],
            Core::Pair | Core::Matrix { .. } => &[],
        };
        let others = others.iter().map(|side| {
            let center = Vec2::new(side * pitch[0] as f64, 0.0);
            Opening::new(center, of.outer_pillar, of.pillar_gap)
        });
        Self {
            wound: wound.collect(),
            others: others.collect(),
            rows,
            columns,
            pitch,
        }
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = &Opening> {
        self.wound.iter().chain(&self.others)
    }

    /// The place of a pillar among the wound ones.
    pub(crate) const fn index(&self, row: usize, column: usize) -> usize {
        row * self.columns + column
    }
}

/// Straight pieces along a path in micrometres.
pub(crate) fn chords(path: Path) -> impl Iterator<Item = [Vec2; 2]> {
    let points = path.points(0.5);
    let pairs: Vec<_> = points
        .windows(2)
        .filter_map(|pair| <[Vec2; 2]>::try_from(pair).ok())
        .collect();
    pairs.into_iter()
}

/// The distance from the core of a pillar to the middle of a via that touches its clearance.
pub(crate) fn inner_via(opening: &Opening, copper_gap: i64, via: i64, grid: i64) -> i64 {
    up(opening.radius + copper_gap + via / 2, grid)
}
