//! The target of a sensor: the part that moves over the coils.
//!
//! It is metal over half of each electrical period. The field of the excitation coil makes currents in it that weaken the
//! receiver coils below.

use std::cmp::Ordering;
use std::f64::consts::TAU;

use copper_layout::{Area, Layout, Vec2};
use ecad_generate::{Figure, Generated};
use ecad_model::Diagnostic;
use ecad_model::geometry::{Contour, PathSegment, Point, Polygon};
use ecad_model::layer::Layer;

use crate::sensor::{error, period_problem, whole_periods};

/// How a target is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetForm {
    /// Copper on a round board of its own.
    Board,
    /// The shape alone as the edge of a board, to cut or stamp from metal.
    Cut,
}

/// A target. Lengths are in millimetres and angles in degrees. Diameters, period and start are those of the coils.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The inner diameter of the receiver coils.
    pub inner_diameter: f64,
    /// The outer diameter of the receiver coils.
    pub outer_diameter: f64,
    /// The angle of one electrical period.
    pub period: f64,
    /// The angle at which the coils begin.
    pub arc_start: f64,
    /// The part of each period that is metal, between 0 and 1. A half gives a clean sine.
    pub coverage: f64,
    /// How far the metal reaches past the coils on both sides.
    pub margin: f64,
    /// How it is made.
    pub form: TargetForm,
    /// The board left around the copper.
    pub edge_margin: f64,
    /// The diameter of a disc that joins the petals, 0 for separate ones.
    pub hub_diameter: f64,
    /// The diameter of the hole for the shaft, 0 for none.
    pub bore_diameter: f64,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            inner_diameter: 26.0,
            outer_diameter: 45.0,
            period: 72.0,
            arc_start: 0.0,
            coverage: 0.5,
            margin: 0.5,
            form: TargetForm::Board,
            edge_margin: 1.0,
            hub_diameter: 12.0,
            bore_diameter: 0.0,
        }
    }
}

impl Target {
    fn inner(&self) -> f64 {
        self.inner_diameter / 2.0 - self.margin
    }

    fn outer(&self) -> f64 {
        self.outer_diameter / 2.0 + self.margin
    }

    fn hub(&self) -> f64 {
        (self.hub_diameter / 2.0).min(self.inner())
    }

    fn has_hub(&self) -> bool {
        self.hub_diameter > 0.0
    }

    /// What is wrong with the values.
    pub fn check(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let more = |a: f64, b: f64| a.partial_cmp(&b) == Some(Ordering::Greater);
        for (id, value) in [
            ("margin", self.margin),
            ("edge_margin", self.edge_margin),
            ("hub_diameter", self.hub_diameter),
            ("bore_diameter", self.bore_diameter),
        ] {
            if value.is_nan() || value < 0.0 {
                out.push(error(id, "target.negative", "This cannot be negative."));
            }
        }
        if !more(self.outer_diameter, self.inner_diameter) {
            let message = "The outer diameter has to be larger than the inner one.";
            out.push(error("outer_diameter", "target.diameters", message));
        }
        if whole_periods(self.period).is_none() {
            out.push(period_problem(self.period));
        }
        if !(more(self.coverage, 0.0) && more(1.0, self.coverage)) {
            let message = "The coverage has to be between 0 and 1.";
            out.push(error("coverage", "target.coverage", message));
        }
        if !more(self.inner(), 0.0) {
            let message =
                "The margin reaches past the middle. Take less or a larger inner diameter.";
            out.push(error("margin", "target.margin", message).about("inner_diameter"));
        }
        let bore = self.bore_diameter / 2.0;
        if out.is_empty() && bore > 0.0 {
            let (metal, what) = if self.has_hub() {
                (self.hub(), "hub")
            } else {
                (self.inner(), "petals")
            };
            if bore + self.edge_margin >= metal {
                let message = format!(
                    "A bore of {} mm leaves no {} mm to the {what}. Take a smaller bore or edge margin.",
                    self.bore_diameter, self.edge_margin
                );
                let problem = error("bore_diameter", "target.bore", message);
                out.push(problem.about("edge_margin").about("hub_diameter"));
            }
        }
        out
    }

    /// The edges of the metal: one around petals with a hub, else one for each petal.
    fn metal(&self) -> Vec<Contour> {
        let count = whole_periods(self.period).unwrap_or(1);
        let step = TAU / f64::from(count);
        let half = step * self.coverage / 2.0;
        // The angles run clockwise as those of the coils, and the model's y goes up.
        let start = self.arc_start.to_radians() + step / 2.0;
        let petal = |i: u32| {
            let middle = -(start + step * f64::from(i));
            [middle + half, middle - half]
        };
        let (inner, outer) = (self.inner(), self.outer());
        if !self.has_hub() {
            let single = (0..count).map(|i| {
                let [from, to] = petal(i);
                Contour {
                    start: at(outer, from),
                    segments: vec![
                        arc(outer, from, to),
                        PathSegment::Line { to: at(inner, to) },
                        arc(inner, to, from),
                        PathSegment::Line {
                            to: at(outer, from),
                        },
                    ],
                }
            });
            return single.collect();
        }
        let hub = self.hub();
        let mut segments = Vec::new();
        for i in 0..count {
            let [from, to] = petal(i);
            segments.push(PathSegment::Line {
                to: at(outer, from),
            });
            segments.push(arc(outer, from, to));
            segments.push(PathSegment::Line { to: at(hub, to) });
            segments.push(arc(hub, to, to - (step - 2.0 * half)));
        }
        vec![Contour {
            start: at(hub, petal(0)[0]),
            segments,
        }]
    }

    /// The target as a footprint.
    ///
    /// # Errors
    ///
    /// Those of [`check`](Self::check).
    pub fn part(&self) -> Result<Generated, Vec<Diagnostic>> {
        let problems = self.check();
        if !problems.is_empty() {
            return Err(problems);
        }
        let circle = |radius: f64| Contour::circle(Point::ZERO, ecad_model::geometry::mm(radius));
        let bore = self.bore_diameter / 2.0;
        let mut layout = Layout::default();
        let edges = self.metal();
        match self.form {
            TargetForm::Cut => {
                layout.outlines = edges;
                // Without a hub there is nothing in the middle to drill.
                if bore > 0.0 && self.has_hub() {
                    layout.cutouts.push(circle(bore));
                }
            }
            TargetForm::Board => {
                let mut hole = Vec::new();
                if bore > 0.0 {
                    layout.cutouts.push(circle(bore));
                    if self.has_hub() {
                        hole.push(circle(bore + self.edge_margin));
                    }
                }
                let areas = edges.into_iter().map(|outline| Area {
                    shape: Polygon {
                        outline,
                        holes: hole.clone(),
                    },
                    layer: Layer::TOP_COPPER,
                    // It connects nothing. Petals with one net would be reported as not connected.
                    net: None,
                });
                layout.areas = areas.collect();
                layout
                    .outlines
                    .push(circle(self.outer() + self.edge_margin));
            }
        }
        let periods = whole_periods(self.period).unwrap_or(1);
        let name = format!(
            "IPS_Target_ID{}_OD{}_p{periods}",
            self.inner_diameter, self.outer_diameter
        );
        let description = format!(
            "Target of an inductive position sensor with {periods} periods in a turn, for coils from {} to {} mm. It turns \
             around the middle of the coils.",
            self.inner_diameter, self.outer_diameter
        );
        let mut made = Generated::new(layout.footprint(&name.replace('.', "p"), &description));
        made.figures = vec![
            Figure::new("petals", "Petals", f64::from(periods), ""),
            Figure::new(
                "inner_radius",
                "Inner radius of the petals",
                self.inner(),
                "mm",
            ),
            Figure::new(
                "outer_radius",
                "Outer radius of the petals",
                self.outer(),
                "mm",
            ),
        ];
        Ok(made)
    }
}

fn at(radius: f64, angle: f64) -> Point {
    let p = Vec2::polar(radius, angle);
    Point::from_mm(p.x, p.y)
}

/// The arc around the middle from one angle to another, in radians.
fn arc(radius: f64, from: f64, to: f64) -> PathSegment {
    PathSegment::Arc {
        center: Point::ZERO,
        to: at(radius, to),
        sweep: (to - from).to_degrees(),
    }
}
