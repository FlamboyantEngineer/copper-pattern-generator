//! Whole micrometres, the unit in which windings are laid out.

/// A length in millimetres as micrometres.
pub(crate) fn um(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

/// The next multiple of the grid.
pub(crate) const fn up(value: i64, grid: i64) -> i64 {
    let over = value.rem_euclid(grid);
    if over == 0 {
        value
    } else {
        value + grid - over
    }
}

/// The nearest multiple of the grid.
pub(crate) fn snap(value: f64, grid: i64) -> f64 {
    (value / grid as f64).round() * grid as f64
}
