//! What the windings do.

use std::f64::consts::PI;

use copper_layout::COPPER_RESISTIVITY;
use ecad_generate::Figure;

use crate::stack::Sheet;
use crate::transformer::{Role, Transformer};

/// The permeability of a vacuum in henries per metre.
const VACUUM: f64 = 4.0e-7 * PI;

/// By how much the resistance of copper grows per °C.
const COPPER_WARMING: f64 = 0.003_93;

/// What was measured of a winding.
#[derive(Debug, Clone, Default)]
pub(crate) struct Measured {
    /// Quarter turns around each wound pillar.
    pub(crate) quarters: Vec<i32>,
    /// The length of all its conductors in millimetres.
    pub(crate) length: f64,
    /// Its length over the width and the thickness in micrometres, with its coils joined.
    pub(crate) squares: f64,
    pub(crate) coils: usize,
}

impl Measured {
    /// The turns around all pillars. A serpentine goes the other way around the next one, where the field is the other
    /// way too.
    fn turns(&self) -> f64 {
        f64::from(self.quarters.iter().map(|q| q.abs()).sum::<i32>()) / 4.0
    }
}

/// The least depth of a current in copper at this frequency and temperature, in micrometres.
fn skin_depth(resistivity: f64, frequency: f64) -> f64 {
    (resistivity / (PI * frequency * 1e3 * VACUUM)).sqrt() * 1e6
}

pub(crate) fn figures(of: &Transformer, sheets: &[Sheet], windings: &[Measured]) -> Vec<Figure> {
    let mut out = Vec::new();
    let magnetics = &of.magnetics;
    let resistivity = COPPER_RESISTIVITY * (1.0 + COPPER_WARMING * (magnetics.temperature - 20.0));
    let area = of.pillar.area();
    let per_turn = if magnetics.inductance_factor > 0.0 {
        magnetics.inductance_factor * 1e-3
    } else {
        VACUUM * magnetics.permeability * area * 1e-6 / (magnetics.path_length * 1e-3) * 1e6
    };
    let primary = of.windings.iter().position(|w| w.role == Role::Primary);
    let primary = primary.and_then(|at| Some((of.windings.get(at)?, windings.get(at)?)));
    for (winding, measured) in of.windings.iter().zip(windings) {
        let name = &winding.name;
        let id = name.to_lowercase();
        let turns = measured.turns();
        let mut add = |what: &str, label: &str, value: f64, unit: &'static str, note: String| {
            let figure = Figure::new(
                format!("{id}_{what}"),
                format!("{name} {label}"),
                value,
                unit,
            );
            out.push(if note.is_empty() {
                figure
            } else {
                figure.note(note)
            });
        };
        let note = if measured.coils > 1 {
            format!(
                "Of its {} coils when they are joined as \"{}\". The part has the pads for that and no copper between \
                 them.",
                measured.coils, winding.connection
            )
        } else {
            String::new()
        };
        add("turns", "turns, all pillars", turns, "", note);
        if let Some((first, primary)) = primary
            && first.name != *name
            && turns > 0.0
        {
            let label = format!("turns ratio {} to it", first.name);
            add("ratio", &label, primary.turns() / turns, "", String::new());
        }
        add(
            "length",
            "track length",
            measured.length,
            "mm",
            String::new(),
        );
        let ohms = resistivity * measured.squares * 1e6;
        let note = format!(
            "Direct current at {} °C, without vias.",
            magnetics.temperature
        );
        add("resistance", "resistance", ohms * 1e3, "mΩ", note);
        let note = if magnetics.inductance_factor > 0.0 {
            "From the inductance factor of the core.".to_owned()
        } else {
            "From the permeability and the length of the field lines, without gaps. Measure it."
                .to_owned()
        };
        // The turns around all wound pillars are in series for the field.
        let inductance = per_turn * turns * turns;
        add(
            "inductance",
            "magnetizing inductance",
            inductance,
            "µH",
            note,
        );
    }
    out.push(Figure::new(
        "pillar_area",
        "Cross section of a pillar",
        area,
        "mm²",
    ));
    let depth = skin_depth(resistivity, magnetics.frequency);
    let used = sheets.iter().filter(|sheet| sheet.winding.is_some());
    let thickest = used.map(|sheet| sheet.thickness).fold(0.0, f64::max);
    let note = if thickest > 2.0 * depth {
        "The current does not fill the thickest copper."
    } else {
        "The copper is thinner than two of these, so the current fills it."
    };
    let label = format!("Skin depth at {} kHz", magnetics.frequency);
    out.push(Figure::new("skin_depth", label, depth, "µm").note(note));
    out
}
