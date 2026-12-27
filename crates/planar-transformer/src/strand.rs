//! A conductor drawn from one end to the other.

use std::f64::consts::TAU;

use copper_layout::{Path, Vec2};

/// A conductor in micrometres.
#[derive(Debug, Clone)]
pub(crate) struct Strand {
    /// Where it starts.
    pub(crate) start: Vec2,
    /// Where it ends.
    pub(crate) end: Vec2,
    pub(crate) pieces: Vec<Path>,
    /// How many pieces at its start and at its end lead to vias and are no part of a turn.
    pub(crate) leads: [usize; 2],
}

impl Strand {
    pub(crate) const fn new(start: Vec2) -> Self {
        Self {
            start,
            end: start,
            pieces: Vec::new(),
            leads: [0; 2],
        }
    }

    pub(crate) fn line(&mut self, to: Vec2) {
        if to != self.end {
            let start = self.end;
            self.pieces.push(Path::Line { start, end: to });
            self.end = to;
        }
    }

    pub(crate) fn curve(&mut self, a: Vec2, b: Vec2, to: Vec2) {
        if to != self.end {
            self.pieces.push(Path::Curve([self.end, a, b, to]));
            self.end = to;
        }
    }

    pub(crate) fn arc(&mut self, center: Vec2, to: Vec2, clockwise: bool) {
        if to == self.end {
            return;
        }
        let start = (self.end - center).angle();
        let turn = (to - center).angle() - start;
        let sweep = if clockwise {
            -(-turn).rem_euclid(TAU)
        } else {
            turn.rem_euclid(TAU)
        };
        self.pieces.push(Path::Arc {
            center,
            radius: self.end.distance(center),
            start,
            sweep,
        });
        self.end = to;
    }

    pub(crate) fn length(&self) -> f64 {
        self.pieces.iter().map(|piece| piece.length()).sum()
    }

    pub(crate) fn leads_length(&self) -> f64 {
        let leads = self.pieces.iter().enumerate();
        let leads = leads.filter(|(at, _)| self.is_lead(*at));
        leads.map(|(_, piece)| piece.length()).sum()
    }

    /// Whether a piece is no part of a turn.
    pub(crate) fn is_lead(&self, piece: usize) -> bool {
        let [first, last] = self.leads;
        piece < first || piece + last >= self.pieces.len()
    }

    /// The same seen with x or y the other way round.
    pub(crate) fn mirrored(&self, [x, y]: [bool; 2]) -> Self {
        let sign = |flip: bool| if flip { -1.0 } else { 1.0 };
        let map = |p: Vec2| Vec2::new(p.x * sign(x), p.y * sign(y));
        let mut out = Self::new(map(self.start));
        for piece in &self.pieces {
            let to = map(piece.at(1.0));
            match *piece {
                Path::Line { .. } => out.line(to),
                Path::Curve([_, a, b, end]) => out.curve(map(a), map(b), map(end)),
                Path::Arc { center, sweep, .. } => {
                    // The end of an arc by its angle is off by rounding, and the ends are whole micrometres.
                    let to = Vec2::new(to.x.round(), to.y.round());
                    out.arc(map(center), to, (sweep < 0.0) != (x != y));
                }
            }
        }
        out
    }
}

/// The copper of one winding on one layer, around one pillar or past all of them.
#[derive(Debug, Clone)]
pub(crate) struct Coil {
    /// Its name in the connection of its winding, such as `L1.2`.
    pub(crate) name: String,
    pub(crate) winding: usize,
    pub(crate) layer: usize,
    /// Its parallel conductors.
    pub(crate) strands: Vec<Strand>,
    /// How far filled copper may reach from the middle of a conductor.
    pub(crate) reach: Option<i64>,
    /// The turns around each wound pillar in quarters, positive counter-clockwise.
    pub(crate) quarters: Vec<i32>,
    /// Whether its ends are vias.
    pub(crate) vias: bool,
}
