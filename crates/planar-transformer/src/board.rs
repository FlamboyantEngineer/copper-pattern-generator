//! The edge of the board.

use copper_layout::Vec2;
use ecad_model::geometry::{Contour, Point, mm};

use crate::core::{Opening, Pillars, chords};
use crate::stack::Sheet;
use crate::strand::Coil;
use crate::transformer::{Outline, Transformer};
use crate::units::um;

/// A rectangle with round corners around the middle, in micrometres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Edge {
    /// Half its width and height.
    half: Vec2,
    radius: f64,
}

impl Edge {
    /// The edge of the board, `None` when the transformer is a part of a larger one.
    pub(crate) fn new(
        of: &Transformer,
        pillars: &Pillars,
        sheets: &[Sheet],
        coils: &[Coil],
    ) -> Option<Self> {
        let radius = um(of.outline_radius) as f64;
        match of.outline {
            Outline::None => None,
            Outline::Size { width, height } => {
                let half = Vec2::new((um(width) / 2) as f64, (um(height) / 2) as f64);
                Some(Self {
                    half,
                    radius: radius.min(half.x.min(half.y)),
                })
            }
            Outline::Fit => {
                let gap = um(of.copper_gap);
                let mut far = Vec2::ZERO;
                let mut reach = |p: Vec2, more: Vec2| {
                    far.x = far.x.max(p.x.abs() + more.x);
                    far.y = far.y.max(p.y.abs() + more.y);
                };
                for pillar in pillars.all() {
                    let [x, y] = pillar.reach().map(|reach| (reach + gap) as f64);
                    reach(pillar.center, Vec2::new(x, y));
                }
                let pad = (um(of.pad_diameter) / 2) as f64;
                let via = (um(of.rules.via_diameter) / 2) as f64;
                for coil in coils {
                    let half = sheets.get(coil.layer).map_or(0, |sheet| sheet.width / 2);
                    let half = if of.fill {
                        coil.reach.unwrap_or(half).max(half)
                    } else {
                        half
                    } as f64;
                    let end = if coil.vias { via } else { pad.max(half) };
                    for strand in &coil.strands {
                        for piece in &strand.pieces {
                            for p in chords(*piece).flatten() {
                                reach(p, Vec2::new(half, half));
                            }
                        }
                        reach(strand.start, Vec2::new(end, end));
                        reach(strand.end, Vec2::new(end, end));
                    }
                }
                let clearance = sheets
                    .iter()
                    .map(|sheet| sheet.clearance)
                    .max()
                    .unwrap_or(0) as f64;
                // Whole tenths of a millimetre. The radius is on top, so that round corners cut nothing off.
                let whole = |v: f64| ((v + clearance + radius) / 100.0).ceil() * 100.0;
                Some(Self {
                    half: Vec2::new(whole(far.x), whole(far.y)),
                    radius,
                })
            }
        }
    }

    /// A rectangle of half this width and height, with round corners where there is room.
    pub(crate) const fn new_rect(half: Vec2, radius: f64) -> Self {
        Self {
            half,
            radius: radius.min(half.x).min(half.y),
        }
    }

    /// The same with more all around.
    pub(crate) const fn grown(self, by: f64) -> Self {
        Self {
            half: Vec2::new(self.half.x + by, self.half.y + by),
            radius: self.radius + by,
        }
    }

    /// The same as a rectangle that grew by its radius.
    pub(crate) const fn opening(&self) -> Opening {
        Opening {
            center: Vec2::ZERO,
            half: [
                (self.half.x - self.radius).round() as i64,
                (self.half.y - self.radius).round() as i64,
            ],
            radius: self.radius.round() as i64,
        }
    }

    /// Whether a pillar is inside.
    pub(crate) fn covers(&self, pillar: &Opening) -> bool {
        let [x, y] = pillar.half.map(|half| half as f64);
        let corners = [(-x, -y), (x, -y), (x, y), (-x, y)];
        let radius = pillar.radius as f64;
        corners.into_iter().all(|(x, y)| {
            // Half a micrometre is lost where lengths are rounded.
            self.inside(pillar.center + Vec2::new(x, y)) >= radius - 0.51
        })
    }

    /// How far a point is from the edge, negative outside.
    pub(crate) fn inside(&self, p: Vec2) -> f64 {
        let beyond = Vec2::new(
            p.x.abs() - (self.half.x - self.radius),
            p.y.abs() - (self.half.y - self.radius),
        );
        if beyond.x <= 0.0 || beyond.y <= 0.0 {
            (self.radius - beyond.x).min(self.radius - beyond.y)
        } else {
            self.radius - beyond.length()
        }
    }

    pub(crate) fn contour(&self) -> Contour {
        let corner = Point::from_mm(self.half.x * 1e-3, self.half.y * 1e-3);
        Contour::rounded_rect(
            Point::new(-corner.x, -corner.y),
            corner,
            mm(self.radius * 1e-3),
        )
    }
}
