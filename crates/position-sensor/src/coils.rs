//! All coils of a sensor as one part.

use copper_layout::{Gap, Layout, Path, Reach, Via, Wire, smallest_gap};
use ecad_generate::{Generated, Terminal};
use ecad_model::{Diagnostic, Severity, board::Board, geometry::Point};

use crate::connection::{self, Rings, coil_name};
use crate::receiver::Receiver;
use crate::sensor::error;
use crate::{Sensor, excitation, figures};

/// Chords lie inside their arc, so a gap can be measured this much too small, in millimetres.
const MEASURED: f64 = 1e-3;

impl Sensor {
    /// The copper of all coils, with y up.
    ///
    /// # Errors
    ///
    /// The errors of [`check`](Self::check), and the reason when the coils have no room or cannot be connected.
    pub fn layout(&self) -> Result<Layout, Vec<Diagnostic>> {
        let mut problems = self.check();
        problems.retain(|d| d.severity == Severity::Error);
        if problems.is_empty() {
            self.draw().map_err(|problem| vec![*problem])
        } else {
            Err(problems)
        }
    }

    fn draw(&self) -> Result<Layout, Box<Diagnostic>> {
        let crowding = figures::via_crowding(self);
        if crowding >= 1.0 {
            let message = format!(
                "The vias at the inner diameter need {:.0} % of its circle. Take a larger inner diameter, a longer period, \
                 fewer windings or phases, or smaller vias.",
                crowding * 100.0
            );
            let problem = error("inner_diameter", "sensor.via-crowding", message);
            return Err(problem
                .about("period")
                .about("windings")
                .about("via_diameter")
                .into());
        }
        let receiver = Receiver::new(self);
        let rings = self
            .is_full_turn()
            .then(|| Rings::new(self, &receiver))
            .transpose()?;
        let mut out = Layout::default();
        for contour in &receiver.contours {
            let net = out.net(&coil_name(contour.phase, self.phases));
            for (layer, points) in &contour.runs {
                let wire = Wire {
                    layer: *layer,
                    width: self.rules.trace_width,
                    net,
                    trace: contour.trace.clone(),
                };
                out.lines(points, &wire);
            }
            for turn in &contour.turns {
                let taken = |rings: &Rings| rings.takes(contour.u, turn.n, receiver.steps);
                if !rings.as_ref().is_some_and(taken) {
                    out.vias.push(Via {
                        position: turn.position,
                        diameter: self.rules.via_diameter,
                        drill: self.rules.via_drill,
                        net,
                        trace: contour.trace.clone(),
                    });
                }
            }
        }
        match rings {
            Some(rings) => rings.draw(self, &receiver, &mut out)?,
            None => connection::join_open(self, &receiver, &mut out),
        }
        if self.excitation {
            excitation::draw(self, innermost(&out), receiver.span(), &mut out)?;
        }
        // Angles run clockwise here, as KiCad shows them, since its y goes down.
        Ok(out.mirrored())
    }

    /// The coils as a footprint.
    ///
    /// # Errors
    ///
    /// Those of [`layout`](Self::layout), and `sensor.short` when coils touch.
    pub fn coils(&self) -> Result<Generated, Vec<Diagnostic>> {
        let layout = self.layout()?;
        let closest = self.closest(&layout);
        let close = closest.as_ref().and_then(|gap| self.closeness(gap));
        if let Some(short) = close.as_ref().filter(|d| d.severity == Severity::Error) {
            return Err(vec![short.clone()]);
        }
        let mut made = Generated::new(layout.footprint(&self.name(), &self.description()));
        let ends = layout.ends.iter().map(|end| Terminal {
            pad: end.pad.clone(),
            name: end.name.clone(),
            winding: layout.nets.get(end.net).cloned().unwrap_or_default(),
        });
        made.terminals = ends.collect();
        // The coil that is driven comes first, as in a transformer, with its middle between its ends.
        made.terminals
            .sort_by_key(|t| (t.winding != excitation::NET, t.pad == excitation::LAST));
        made.figures = figures::figures(self, &layout, closest.as_ref());
        made.diagnostics = self.check();
        made.diagnostics.extend(self.notes());
        made.diagnostics.extend(close);
        Ok(made)
    }

    /// The coils as a drawing, also where they touch and make no part. `None` when they cannot be drawn.
    pub fn draft(&self) -> Option<Board> {
        let layout = self.layout().ok()?;
        Some(layout.footprint(&self.name(), &self.description()))
    }

    fn notes(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let gap = excitation::gap(self);
        if self.excitation && gap > self.excitation_gap + 1e-9 {
            let message = format!(
                "The excitation coil is {gap:.3} mm from the receiver coils and not {} mm, to keep clear of their vias.",
                self.excitation_gap
            );
            out.push(Diagnostic::info("sensor.gap-raised", message).about("excitation_gap"));
        }
        if self.excitation && self.excitation_center_tap && self.excitation_total_turns() % 2 == 1 {
            let message = format!(
                "The centre tap is after {} of {} turns, since an odd number has no middle.",
                excitation::tap_turn(self),
                self.excitation_total_turns()
            );
            out.push(Diagnostic::warning("sensor.uneven-tap", message).about("excitation_turns"));
        }
        if self.copper_layers > 2 {
            let message = "The coils are on the two outer copper layers only.";
            out.push(Diagnostic::info("sensor.outer-layers", message).about("copper_layers"));
        }
        out
    }

    /// The closest place of the copper, `None` when it is more than two clearances wide.
    fn closest(&self, layout: &Layout) -> Option<Gap> {
        let reach = Reach {
            gap: self.rules.clearance * 2.0,
            around_vias: self.rules.around_vias(),
        };
        smallest_gap(layout, reach)
    }

    /// What is wrong with the closest place when it is closer than the clearance: an error where coils touch.
    fn closeness(&self, gap: &Gap) -> Option<Diagnostic> {
        if gap.width >= self.rules.clearance - MEASURED {
            return None;
        }
        let [a, b] = &gap.between;
        let place = format!("at ({:.2}, {:.2}) mm", gap.at.x, gap.at.y);
        let help =
            "Take a larger outer diameter, fewer windings, a modified cosine, or finer rules.";
        // Two vias are each larger by what their holes need.
        let mut note = if gap.width + 2.0 * self.rules.around_vias() < 0.0 {
            let message = format!("{a} and {b} touch {place}. {help}");
            Diagnostic::error("sensor.short", message)
        } else {
            let message = format!(
                "{a} and {b} are {:.3} mm apart {place}, less than the clearance of {} mm. {help}",
                gap.width, self.rules.clearance
            );
            Diagnostic::warning("sensor.clearance", message)
        };
        note = note
            .about("clearance")
            .about("outer_diameter")
            .about("windings");
        note.at = Some(Point::from_mm(gap.at.x, gap.at.y));
        Some(note)
    }

    fn name(&self) -> String {
        let arc = if self.is_full_turn() {
            "full".to_owned()
        } else {
            format!("{}deg", self.covered_arc())
        };
        let name = format!(
            "IPS_Coil_ID{}_OD{}_p{}_m{}_nw{}_tx{}_{arc}",
            self.inner_diameter,
            self.outer_diameter,
            self.periodicity(),
            self.phases,
            self.windings,
            if self.excitation {
                self.excitation_turns
            } else {
                0
            }
        );
        name.replace('.', "p")
    }

    fn description(&self) -> String {
        let arc = if self.is_full_turn() {
            "full turn".to_owned()
        } else {
            format!("{}° arc", self.covered_arc())
        };
        let excitation = if self.excitation {
            format!(", {} excitation turns", self.excitation_total_turns())
        } else {
            String::new()
        };
        let roles = if self.phases == 2 {
            " RX1 is sine and RX2 cosine."
        } else {
            ""
        };
        format!(
            "Coils of an inductive position sensor, {} to {} mm, {arc}, {}° per electrical period, {} phases with {} \
             windings{excitation}.{roles} RXn+ goes to a receiver pin and RXn- to the common node.",
            self.inner_diameter, self.outer_diameter, self.period, self.phases, self.windings
        )
    }
}

/// The least radius of the copper so far.
fn innermost(layout: &Layout) -> f64 {
    let wires = layout.wires.iter().map(|(path, _)| match *path {
        Path::Line { .. } | Path::Curve(_) => path.at(0.0).length().min(path.at(1.0).length()),
        // The arcs of the receiver coils are all around the middle.
        Path::Arc { radius, .. } => radius,
    });
    let vias = layout.vias.iter().map(|via| via.position.length());
    wires.chain(vias).fold(f64::INFINITY, f64::min)
}
