//! What a sensor is made to, and what follows from it.

use std::f64::consts::PI;

use ecad_model::Diagnostic;

use crate::centerline::Centerline;

/// The rules of the board maker, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// The width of all tracks.
    pub trace_width: f64,
    /// The least distance between copper.
    pub clearance: f64,
    /// The hole of a via.
    pub via_drill: f64,
    /// The copper of a via.
    pub via_diameter: f64,
    /// The least distance from a hole to copper of something else. It matters when a via has a thin ring.
    pub hole_clearance: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            trace_width: 0.15,
            clearance: 0.15,
            via_drill: 0.3,
            via_diameter: 0.6,
            hole_clearance: 0.25,
        }
    }
}

impl Rules {
    /// The distance between the middles of two tracks side by side.
    pub fn pitch(&self) -> f64 {
        self.trace_width + self.clearance
    }

    /// The radius a via has for the clearance between copper, so that one distance covers the rule for its hole too.
    pub fn via_radius(&self) -> f64 {
        self.via_diameter / 2.0 + self.around_vias()
    }

    /// What the rule for holes adds to the radius of a via.
    pub fn around_vias(&self) -> f64 {
        let ring = (self.via_diameter - self.via_drill) / 2.0;
        (self.hole_clearance - ring - self.clearance).max(0.0)
    }

    /// The distance from the middle of a via to that of a track beside it.
    pub fn via_reach(&self) -> f64 {
        self.via_radius() + self.clearance + self.trace_width / 2.0
    }
}

/// The coils of an inductive position sensor. Lengths are in millimetres and angles in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensor {
    /// Where the receiver coils begin.
    pub inner_diameter: f64,
    /// Where the receiver coils end.
    pub outer_diameter: f64,
    /// The angle of one electrical period.
    pub period: f64,
    /// The angle the coils cover, 360 for a full turn. It snaps to whole periods.
    pub arc: f64,
    /// The angle at which they begin, clockwise from the right as KiCad shows it.
    pub arc_start: f64,
    /// The receiver coils: 2 for sine and cosine, or 3.
    pub phases: u32,
    /// The windings in series of each receiver coil.
    pub windings: u32,
    /// The shape of the receiver coils.
    pub centerline: Centerline,
    /// Whether each winding is cut and turned once, which connects them with one level less.
    pub reversal_points: bool,
    /// The straight pieces a period is drawn with.
    pub points_per_period: u32,
    /// Whether there is an excitation coil. Without one the receiver coils are the part.
    pub excitation: bool,
    /// The turns of the excitation coil on each of its layers.
    pub excitation_turns: u32,
    /// Winds the excitation coil on both outer layers.
    pub excitation_two_layers: bool,
    /// Brings out the middle of the excitation coil.
    pub excitation_center_tap: bool,
    /// The least distance between excitation and receiver coils.
    pub excitation_gap: f64,
    /// The radius of the innermost corners of an excitation coil that is no full turn.
    pub excitation_corner_radius: f64,
    /// The frequency for the capacitors, in megahertz.
    pub excitation_frequency: f64,
    /// The rules of the board maker.
    pub rules: Rules,
    /// The copper layers of the board. The coils are on the two outer ones.
    pub copper_layers: u32,
    /// The thickness of the copper in micrometres.
    pub copper_thickness: f64,
    /// The thickness of the board.
    pub board_thickness: f64,
}

impl Default for Sensor {
    fn default() -> Self {
        Self {
            inner_diameter: 26.0,
            outer_diameter: 45.0,
            period: 72.0,
            arc: 360.0,
            arc_start: 0.0,
            phases: 2,
            windings: 1,
            centerline: Centerline::Cosine,
            reversal_points: true,
            points_per_period: 180,
            excitation: true,
            excitation_turns: 3,
            excitation_two_layers: false,
            excitation_center_tap: false,
            excitation_gap: 0.6,
            excitation_corner_radius: 1.0,
            excitation_frequency: 4.0,
            rules: Rules::default(),
            copper_layers: 2,
            copper_thickness: 35.0,
            board_thickness: 1.6,
        }
    }
}

/// The periods in a full turn when `period`, in degrees, divides one.
pub(crate) fn whole_periods(period: f64) -> Option<u32> {
    let count = 360.0 / period;
    let whole = count.round();
    let fits = period > 0.0 && (count - whole).abs() <= 1e-6 && whole >= 1.0;
    fits.then_some(whole as u32)
}

pub(crate) fn period_problem(period: f64) -> Diagnostic {
    let message = format!(
        "A period of {period}° does not divide a full turn into whole periods. Take 360° divided by a whole number."
    );
    error("period", "sensor.period", message)
}

/// An error about the parameter `id`.
pub(crate) fn error(id: &str, code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(code, message).about(id)
}

impl Sensor {
    pub(crate) fn inner_radius(&self) -> f64 {
        self.inner_diameter / 2.0
    }

    pub(crate) fn outer_radius(&self) -> f64 {
        self.outer_diameter / 2.0
    }

    pub(crate) fn mean_radius(&self) -> f64 {
        f64::midpoint(self.outer_radius(), self.inner_radius())
    }

    pub(crate) fn start(&self) -> f64 {
        self.arc_start.to_radians()
    }

    /// The electrical periods in a full turn.
    pub fn periodicity(&self) -> u32 {
        (360.0 / self.period).round() as u32
    }

    /// Whether the coils go all the way round.
    pub fn is_full_turn(&self) -> bool {
        (self.arc - 360.0).abs() < 1e-9
    }

    /// The whole periods the coils cover. A part of one would leave an offset that does not depend on the position.
    pub fn periods_in_arc(&self) -> u32 {
        (self.arc / self.period).round().max(1.0) as u32
    }

    /// The angle the coils cover in the end.
    pub fn covered_arc(&self) -> f64 {
        if self.is_full_turn() {
            360.0
        } else {
            f64::from(self.periods_in_arc()) * self.period
        }
    }

    /// The windings of all receiver coils.
    pub(crate) fn all_windings(&self) -> u32 {
        self.phases * self.windings
    }

    /// The angle in radians between two windings next to each other.
    pub(crate) fn step(&self) -> f64 {
        PI / f64::from(self.all_windings() * self.periodicity())
    }

    /// The diameter of the pads at the ends of a receiver coil.
    pub(crate) fn receiver_pad(&self) -> f64 {
        self.rules.via_diameter.max(self.rules.trace_width * 3.0)
    }

    /// The diameter of the pads on the excitation coil, which stay clear of the next turn.
    pub(crate) fn excitation_pad(&self) -> f64 {
        let rules = &self.rules;
        let room = 2.0 * (rules.pitch() - rules.clearance - rules.trace_width / 2.0);
        rules.trace_width.max(self.receiver_pad().min(room))
    }

    /// The layers the excitation coil is wound on. A third one would have to begin where the second ended and could only
    /// get there across the turns.
    pub(crate) fn excitation_layers(&self) -> u32 {
        if self.excitation_two_layers { 2 } else { 1 }
    }

    /// The turns of the excitation coil in series.
    pub fn excitation_total_turns(&self) -> u32 {
        self.excitation_turns * self.excitation_layers()
    }

    /// The distance between two copper layers next to each other.
    pub(crate) fn layer_separation(&self) -> f64 {
        let copper = f64::from(self.copper_layers) * self.copper_thickness * 1e-3;
        let gaps = f64::from(self.copper_layers.saturating_sub(1).max(1));
        ((self.board_thickness - copper) / gaps).max(1e-3)
    }

    /// What is wrong with the values, and what to know about them. Without an error the coils can be tried.
    pub fn check(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let rules = &self.rules;
        let positive = [
            ("inner_diameter", "The inner diameter", self.inner_diameter),
            ("arc", "The arc", self.arc),
            ("trace_width", "The trace width", rules.trace_width),
            ("clearance", "The clearance", rules.clearance),
            ("via_drill", "The via drill", rules.via_drill),
            ("via_diameter", "The via diameter", rules.via_diameter),
            ("hole_clearance", "The hole clearance", rules.hole_clearance),
            (
                "excitation_frequency",
                "The frequency",
                self.excitation_frequency,
            ),
            (
                "copper_thickness",
                "The copper thickness",
                self.copper_thickness,
            ),
            (
                "board_thickness",
                "The board thickness",
                self.board_thickness,
            ),
        ];
        for (id, name, value) in positive {
            // Written so that a value that is no number fails too.
            if value.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || value.is_infinite() {
                out.push(error(
                    id,
                    "sensor.not-positive",
                    format!("{name} has to be more than 0."),
                ));
            }
        }
        for (id, name, value, least) in [
            ("phases", "phases", self.phases, 2),
            ("windings", "windings", self.windings, 1),
            (
                "excitation_turns",
                "excitation turns",
                self.excitation_turns,
                1,
            ),
            (
                "points_per_period",
                "points per period",
                self.points_per_period,
                8,
            ),
            ("copper_layers", "copper layers", self.copper_layers, 2),
        ] {
            if value < least {
                let message = format!("There have to be at least {least} {name}.");
                out.push(error(id, "sensor.too-few", message));
            }
        }
        for (id, name, value) in [
            ("excitation_gap", "The excitation gap", self.excitation_gap),
            (
                "excitation_corner_radius",
                "The corner radius",
                self.excitation_corner_radius,
            ),
        ] {
            if value.is_nan() || value < 0.0 {
                out.push(error(
                    id,
                    "sensor.negative",
                    format!("{name} cannot be negative."),
                ));
            }
        }
        if self.outer_diameter.partial_cmp(&self.inner_diameter)
            != Some(std::cmp::Ordering::Greater)
        {
            let message = format!(
                "The outer diameter of {} mm has to be larger than the inner one of {} mm.",
                self.outer_diameter, self.inner_diameter
            );
            out.push(error("outer_diameter", "sensor.diameters", message));
        }
        let periods = whole_periods(self.period);
        if periods.is_none() {
            out.push(period_problem(self.period));
        }
        if self.arc > 360.0 {
            out.push(error(
                "arc",
                "sensor.arc",
                "The arc is more than a full turn.",
            ));
        }
        if rules.via_diameter <= rules.via_drill {
            let message = "The via diameter has to be larger than its drill.";
            out.push(error("via_diameter", "sensor.via-ring", message));
        }
        out.extend(self.centerline.check());
        let copper = f64::from(self.copper_layers) * self.copper_thickness * 1e-3;
        if self.board_thickness < copper {
            let message = format!(
                "A board of {} mm has no room for {} layers of {} µm copper.",
                self.board_thickness, self.copper_layers, self.copper_thickness
            );
            out.push(error("board_thickness", "sensor.board-thickness", message));
        }
        if self.excitation && self.excitation_center_tap && self.excitation_turns < 2 {
            let message = "A centre tap needs at least two excitation turns.";
            out.push(error("excitation_turns", "sensor.center-tap", message));
        }
        if let Some(periods) = periods {
            // A connection between the windings exists only then.
            let needed = if self.reversal_points {
                2 * periods
            } else {
                periods
            };
            if needed <= self.phases {
                let message = format!(
                    "With {periods} periods in a turn the windings of {} phases cannot be connected. Take a shorter period{}.",
                    self.phases,
                    if self.reversal_points {
                        ""
                    } else {
                        ", or reversal points"
                    }
                );
                out.push(error("period", "sensor.no-connection", message));
            }
        }
        if out.is_empty() && (self.covered_arc() - self.arc).abs() > 1e-6 {
            let message = format!(
                "The coils cover {}° and not {}°, since a part of a period would add an offset to the signal.",
                self.covered_arc(),
                self.arc
            );
            out.push(Diagnostic::warning("sensor.arc-snapped", message).about("arc"));
        }
        out
    }
}
