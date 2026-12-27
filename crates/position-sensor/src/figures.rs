//! What the coils do, by formulas of the paper and rough estimates. None of it replaces a simulation or a measurement.

use std::f64::consts::{PI, TAU};

use copper_layout::{Layout, resistance};
use ecad_generate::Figure;

use crate::{Sensor, excitation};

/// The vacuum permeability in henries per metre.
const MU0: f64 = 4.0e-7 * PI;

/// The signal of `windings` in series over that of one, for the electrical angle between two of them (Eq. 28).
pub fn amplitude_gain(shift: f64, windings: u32) -> f64 {
    let single = shift.cos() - 1.0;
    if single.abs() < 1e-12 {
        return f64::from(windings);
    }
    (((shift * f64::from(windings)).cos() - 1.0) / single)
        .max(0.0)
        .sqrt()
}

/// How much of the harmonic `order` is left, over that of one winding (Eq. 33).
pub fn harmonic_ratio(shift: f64, windings: u32, order: u32) -> f64 {
    amplitude_gain(f64::from(order) * shift, windings) / amplitude_gain(shift, windings)
}

/// The part of the circle at the inner diameter that the vias take, less than 1 when they fit (Eq. 46).
pub fn via_crowding(sensor: &Sensor) -> f64 {
    let vias = f64::from(2 * sensor.all_windings() * sensor.periodicity());
    vias * sensor.rules.via_diameter / (PI * sensor.inner_diameter)
}

/// An estimate of the inductance of the excitation coil in microhenries, as flat round turns.
pub fn excitation_inductance(sensor: &Sensor) -> f64 {
    let radii = excitation::turn_radii(sensor);
    if radii.is_empty() {
        return 0.0;
    }
    let mean = radii.iter().sum::<f64>() / radii.len() as f64;
    let turns = radii.len() as f64 * f64::from(sensor.excitation_layers());
    let wire = (sensor.rules.trace_width / 2.0).max(1e-3);
    let shape = ((8.0 * mean / wire).ln() - 2.0).max(0.0);
    let mut henries = MU0 * turns * turns * mean * 1e-3 * shape;
    if sensor.excitation_layers() > 1 {
        // Two coils on top of each other share nearly all of their field.
        let apart = sensor.layer_separation() / mean;
        let coupling = (1.0 + apart * apart).powf(-1.5);
        henries *= f64::midpoint(1.0, coupling);
    }
    henries * 1e6 * sensor.arc / 360.0
}

/// The most inductance `length` millimetres of track can have as one loop, in microhenries.
fn loop_inductance(sensor: &Sensor, length: f64) -> f64 {
    let around = sensor.rules.trace_width * 1e-3 + sensor.copper_thickness * 1e-6;
    let length = length * 1e-3;
    if length <= 0.0 {
        return 0.0;
    }
    let shape = ((2.0 * length / around).ln() - 0.75).max(0.0);
    MU0 / TAU * length * shape * 1e6
}

pub(crate) fn figures(sensor: &Sensor, layout: &Layout) -> Vec<Figure> {
    let mut out = Vec::new();
    let shift = PI / f64::from(sensor.all_windings());
    // Three phases cancel the third harmonic themselves.
    let order = if sensor.phases == 2 { 3 } else { 5 };
    out.push(Figure::new(
        "periods",
        "Electrical periods",
        f64::from(sensor.periods_in_arc()),
        "",
    ));
    out.push(Figure::new("arc", "Covered arc", sensor.covered_arc(), "°"));
    out.push(
        Figure::new(
            "amplitude_gain",
            "Signal over one winding",
            amplitude_gain(shift, sensor.windings),
            "",
        )
        .note("By formula."),
    );
    out.push(
        Figure::new(
            "harmonic_ratio",
            "Strongest harmonic over one winding",
            harmonic_ratio(shift, sensor.windings, order),
            "",
        )
        .note(format!(
            "Harmonic {order}, by formula. Less is a smaller error of the angle."
        )),
    );
    out.push(Figure::new(
        "via_crowding",
        "Inner circle taken by vias",
        via_crowding(sensor) * 100.0,
        "%",
    ));
    for (net, name) in layout.nets.iter().enumerate() {
        let length = layout.length(net);
        let id = name.to_lowercase();
        out.push(Figure::new(
            format!("{id}_length"),
            format!("{name} track length"),
            length,
            "mm",
        ));
        let ohms = resistance(length, sensor.rules.trace_width, sensor.copper_thickness);
        if let Some(ohms) = ohms {
            let label = format!("{name} resistance");
            let figure = Figure::new(format!("{id}_resistance"), label, ohms, "Ω");
            out.push(figure.note("Direct current at 20 °C, without the vias."));
        }
        if name != excitation::NET {
            let label = format!("{name} inductance, at most");
            let value = loop_inductance(sensor, length);
            let note =
                "As one loop. The parts of a receiver coil cancel each other, so it has less.";
            out.push(Figure::new(format!("{id}_inductance_limit"), label, value, "µH").note(note));
        }
    }
    let inductance = excitation_inductance(sensor);
    let label = "TX inductance";
    out.push(
        Figure::new("tx_inductance", label, inductance, "µH")
            .note("A rough estimate without the target, planes and wires. Measure it."),
    );
    let omega = TAU * sensor.excitation_frequency * 1e6;
    if inductance > 0.0 {
        let total = 1e12 / (omega * omega * inductance * 1e-6);
        out.push(
            Figure::new(
                "tank_capacitor",
                "Capacitor at each excitation pin",
                2.0 * total,
                "pF",
            )
            .note(format!(
                "One from each pin to ground, for {} MHz.",
                sensor.excitation_frequency
            )),
        );
    }
    out
}
