//! The receiver coils before their windings are connected.
//!
//! All windings of all phases are one family of contours. Contour `u` of `2 M`, where `M` is the number of windings of
//! all phases, has the radius `a · r(p φ − u π / M) + o`. Those from `M` on are the negative sides of the first `M`. The
//! angle counts in steps `n` of the distance between two windings. Contour `u` is at an end of the radius, and has a via
//! there, where `n − u` is a multiple of `M`: at the outer end when the multiple is even.
//!
//! The same parity gives the layer. Two contours cross where one has an even and the other an odd multiple, so each
//! crossing is on opposite layers and two layers are enough.

use copper_layout::{Trace, Vec2};
use ecad_model::layer::Layer;

use crate::Sensor;

/// A change of layers at an end of the radius.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turn {
    /// The angle in steps.
    pub n: i64,
    pub position: Vec2,
}

/// One side of one winding.
#[derive(Debug, Clone)]
pub(crate) struct Contour {
    pub u: usize,
    pub phase: usize,
    pub trace: Trace,
    /// The angles in steps where it starts and ends.
    pub span: [f64; 2],
    pub turns: Vec<Turn>,
    /// The copper between two turns.
    pub runs: Vec<(Layer, Vec<Vec2>)>,
}

/// An end of a contour that is no full turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tip {
    Start,
    Finish,
}

impl Contour {
    /// The angle in steps, the place and the layer of an end.
    pub fn tip(&self, tip: Tip) -> Option<(f64, Vec2, Layer)> {
        let (run, n) = match tip {
            Tip::Start => (self.runs.first()?, self.span[0]),
            Tip::Finish => (self.runs.last()?, self.span[1]),
        };
        let place = match tip {
            Tip::Start => run.1.first()?,
            Tip::Finish => run.1.last()?,
        };
        Some((n, *place, run.0))
    }
}

/// All contours.
#[derive(Debug, Clone)]
pub(crate) struct Receiver {
    /// The windings of all phases.
    pub windings: usize,
    /// The steps of the arc.
    pub steps: i64,
    /// The angle of a step in radians.
    step: f64,
    start: f64,
    /// The step that is at the start of the arc.
    origin: f64,
    pub contours: Vec<Contour>,
}

/// The layer of contour `u` around the angle `n`.
fn layer(n: f64, u: usize, windings: usize) -> Layer {
    let multiple = ((n - u as f64) / windings as f64).floor() as i64;
    if multiple.rem_euclid(2) == 0 {
        Layer::TOP_COPPER
    } else {
        Layer::BOTTOM_COPPER
    }
}

/// Whether the via of contour `u` at the angle `n` is at the inner end.
pub(crate) fn is_inner(n: i64, u: usize, windings: usize) -> bool {
    (n - u as i64).div_euclid(windings as i64).rem_euclid(2) == 1
}

impl Receiver {
    pub fn new(sensor: &Sensor) -> Self {
        let windings = sensor.all_windings() as usize;
        let periods = i64::from(sensor.periods_in_arc());
        let m = windings as i64;
        let steps = 2 * m * periods;
        let closed = sensor.is_full_turn();
        // A part of a turn is cut where the radius is in the middle. There both sides of a winding meet at one point
        // on opposite layers, and a via joins them.
        let origin = if closed { 0.0 } else { 1.5 * windings as f64 };
        let mut out = Self {
            windings,
            steps,
            step: sensor.step(),
            start: sensor.start(),
            origin,
            contours: Vec::new(),
        };
        let amplitude = (sensor.outer_radius() - sensor.inner_radius()) / 2.0;
        let at = |n: f64, u: usize| {
            let angle = (n - u as f64) * std::f64::consts::PI / windings as f64;
            let radius = amplitude * sensor.centerline.at(angle) + sensor.mean_radius();
            Vec2::polar(radius, out.angle(n))
        };
        let per_step = f64::from(sensor.points_per_period) / (2 * windings) as f64;
        let per_step = per_step.round_ties_even().max(2.0);
        let in_phase = sensor.windings as usize;

        let mut contours = Vec::new();
        for u in 0..2 * windings {
            let first = u % windings;
            let all = (0..2 * periods + 3).map(|k| first as i64 + k * m);
            let begin = if closed {
                first as f64
            } else {
                first as f64 + 1.5 * windings as f64
            };
            let span = [begin, begin + steps as f64];
            let turns: Vec<Turn> = all
                .filter(|&n| {
                    if closed {
                        n < steps
                    } else {
                        span[0] < n as f64 && (n as f64) < span[1]
                    }
                })
                .map(|n| {
                    let radius = if is_inner(n, u, windings) {
                        sensor.inner_radius()
                    } else {
                        sensor.outer_radius()
                    };
                    Turn {
                        n,
                        position: Vec2::polar(radius, out.angle(n as f64)),
                    }
                })
                .collect();
            let mut bounds = vec![span[0]];
            bounds.extend(turns.iter().map(|t| t.n as f64));
            bounds.push(span[1]);
            let mut runs = Vec::new();
            for pair in bounds.windows(2) {
                let &[from, to] = pair else { continue };
                if to <= from {
                    continue;
                }
                let count = (per_step * (to - from)).round_ties_even().max(2.0) as u32;
                let points = (0..=count)
                    .map(|i| at(from + (to - from) * f64::from(i) / f64::from(count), u))
                    .collect();
                runs.push((layer(f64::midpoint(from, to), u, windings), points));
            }
            let (phase, winding) = (first / in_phase, first % in_phase);
            // Each winding is two lines around the mean radius, one there and one back.
            let side = if u < windings { "there" } else { "back" };
            contours.push(Contour {
                u,
                phase,
                trace: Trace::new(format!(
                    "receiver {} winding {} {side}",
                    phase + 1,
                    winding + 1
                )),
                span,
                turns,
                runs,
            });
        }
        out.contours = contours;
        out
    }

    /// The angle in radians of a place in steps.
    pub fn angle(&self, n: f64) -> f64 {
        self.start + (n - self.origin) * self.step
    }

    /// The angles in radians between which all copper is.
    pub fn span(&self) -> [f64; 2] {
        let low = self.contours.iter().map(|c| c.span[0]);
        let high = self.contours.iter().map(|c| c.span[1]);
        [
            self.angle(low.fold(f64::INFINITY, f64::min)),
            self.angle(high.fold(f64::NEG_INFINITY, f64::max)),
        ]
    }
}
