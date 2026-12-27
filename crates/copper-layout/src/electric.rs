//! What copper does to a current.

/// The resistivity of copper at 20 °C in ohm metres.
pub const COPPER_RESISTIVITY: f64 = 1.724e-8;

/// The resistance to direct current at 20 °C in ohms, of a track with its length and width in millimetres and its
/// thickness in micrometres. `None` for one without a cross section.
pub fn resistance(length: f64, width: f64, thickness: f64) -> Option<f64> {
    let area = width * 1e-3 * thickness * 1e-6;
    (area > 0.0).then(|| COPPER_RESISTIVITY * length * 1e-3 / area)
}
