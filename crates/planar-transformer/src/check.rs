//! Values that make no transformer.

use ecad_model::Diagnostic;

use crate::transformer::{Core, Layer, Outline, Role, Stack, Transformer};

/// The most turns, pillars and coils of a kind.
const MANY: u32 = 500;

impl Transformer {
    /// What is wrong with the values themselves. They say nothing yet about copper that does not fit.
    pub(crate) fn problems(&self) -> Vec<Diagnostic> {
        let mut out = self.sizes();
        out.extend(self.names());
        if out.is_empty() {
            out.extend(self.openings());
        }
        out
    }

    /// Lengths that are no lengths.
    fn sizes(&self) -> Vec<Diagnostic> {
        let rules = &self.rules;
        let magnetics = &self.magnetics;
        let [pitch_x, pitch_y] = self.pitch;
        let mut above_zero = vec![
            ("pitch_x", pitch_x),
            ("pitch_y", pitch_y),
            ("pillar_width", self.pillar.width),
            ("pillar_height", self.pillar.height),
            ("track_width", rules.track_width),
            ("clearance", rules.clearance),
            ("via_diameter", rules.via_diameter),
            ("via_drill", rules.via_drill),
            ("grid", rules.grid),
            ("copper_thickness", rules.copper_thickness),
            ("permeability", magnetics.permeability),
            ("magnetic_length", magnetics.path_length),
            ("frequency", magnetics.frequency),
            ("resistivity", magnetics.resistivity),
        ];
        if self.core == Core::Single {
            above_zero.push(("outer_pillar_width", self.outer_pillar.width));
            above_zero.push(("outer_pillar_height", self.outer_pillar.height));
        }
        above_zero.push(("board_thickness", self.board_thickness));
        let mut least_zero = vec![
            ("pillar_radius", self.pillar.radius),
            ("outer_pillar_radius", self.outer_pillar.radius),
            ("pillar_gap", self.pillar_gap),
            ("copper_gap", self.copper_gap),
            ("outline_radius", self.outline_radius),
            ("lead_radius", self.lead_radius),
            ("pad_diameter", self.pad_diameter),
            ("inductance_factor", magnetics.inductance_factor),
            ("warming", magnetics.warming),
        ];
        if let Some(ferrite) = &self.ferrite {
            above_zero.push(("plate_thickness", ferrite.plate_thickness));
            above_zero.push(("pillar_length", ferrite.pillar_length));
            least_zero.push(("plate_width", ferrite.plate[0]));
            least_zero.push(("plate_height", ferrite.plate[1]));
            least_zero.push(("plate_radius", ferrite.plate_radius));
            least_zero.push(("air_gap", ferrite.air_gap));
        }
        if let Outline::Size { width, height } = self.outline {
            above_zero.push(("outline_width", width));
            above_zero.push(("outline_height", height));
        }
        // Lengths are whole micrometres, and none is longer than ten metres.
        let bad = above_zero
            .into_iter()
            .filter(|(_, v)| !(1e-3..=1e4).contains(v));
        let negative = least_zero
            .into_iter()
            .filter(|(_, v)| !(0.0..=1e4).contains(v));
        let mut out: Vec<_> = bad
            .chain(negative)
            .map(|(id, value)| {
                let message = format!("{} cannot be {value}.", id.replace('_', " "));
                Diagnostic::error("transformer.size", message).about(id)
            })
            .collect();
        if rules.via_drill >= rules.via_diameter {
            let message =
                "The hole of a via is as large as the via, so there is no copper around it.";
            out.push(Diagnostic::error("transformer.via-ring", message).about("via_drill"));
        }
        if !(-273.0..=1000.0).contains(&magnetics.temperature) {
            let message = "The temperature is none that copper can have.";
            out.push(Diagnostic::error("transformer.size", message).about("temperature"));
        }
        let (rows, columns) = self.core.grid();
        if !(1..=MANY as usize).contains(&rows.saturating_mul(columns)) {
            let message = format!("A matrix has 1 to {MANY} pillars.");
            out.push(
                Diagnostic::error("transformer.size", message)
                    .about("rows")
                    .about("columns"),
            );
        }
        let too_many = match &self.stack {
            Stack::Ratio {
                primary,
                secondary,
                layers,
                ..
            } => [*primary, *secondary, *layers].iter().any(|n| *n > MANY),
            Stack::Layers(layers) => layers.iter().any(|layer| layer.turns > MANY),
        };
        if too_many {
            let message = format!("There can be no more than {MANY} turns.");
            out.push(Diagnostic::error("transformer.size", message).about("layers"));
        }
        if let Stack::Layers(layers) = &self.stack {
            let bad = |layer: &Layer| {
                let own = [
                    layer.track_width,
                    layer.clearance,
                    layer.copper_thickness,
                    layer.dielectric_below,
                ];
                own.into_iter()
                    .flatten()
                    .any(|v| !(1e-3..=1e4).contains(&v))
            };
            if layers.iter().any(bad) {
                let message =
                    "A layer has a track width, clearance, thickness or distance that is none.";
                out.push(Diagnostic::error("transformer.size", message).about("layers"));
            }
        }
        out
    }

    /// Windings that cannot be told apart, or a side without one.
    fn names(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let mut add = |message: String| {
            out.push(Diagnostic::error("transformer.winding", message).about("windings"));
        };
        for role in [Role::Primary, Role::Secondary] {
            if !self.windings.iter().any(|w| w.role == role) {
                let side = match role {
                    Role::Primary => "primary",
                    Role::Secondary => "secondary",
                };
                add(format!("There is no {side} winding."));
            }
        }
        for (index, winding) in self.windings.iter().enumerate() {
            let name = &winding.name;
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if name.is_empty() || !name.chars().all(plain) {
                add(format!(
                    "\"{name}\" is no name for a winding. Take letters and digits, such as P1."
                ));
            }
            let before = self.windings.iter().take(index);
            if before
                .into_iter()
                .any(|w| w.name.eq_ignore_ascii_case(name))
            {
                add(format!("Two windings are named {name}."));
            }
        }
        out
    }

    /// Openings of the board that meet.
    fn openings(&self) -> Option<Diagnostic> {
        let (rows, columns) = self.core.grid();
        let gap = 2.0 * self.pillar_gap;
        let across = match self.core {
            Core::Single => f64::midpoint(self.pillar.width, self.outer_pillar.width),
            Core::Pair | Core::Matrix { .. } => self.pillar.width,
        };
        let meets_x = (columns > 1 || self.core == Core::Single) && across + gap >= self.pitch[0];
        let meets_y = rows > 1 && self.pillar.height + gap >= self.pitch[1];
        let id = match (meets_x, meets_y) {
            (true, _) => "pitch_x",
            (false, true) => "pitch_y",
            (false, false) => return None,
        };
        let message = "The openings for the pillars meet. Take a larger pitch or smaller pillars.";
        Some(Diagnostic::error("transformer.pillars", message).about(id))
    }
}
