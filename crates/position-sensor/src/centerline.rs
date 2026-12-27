//! The shapes of a receiver coil: a radius from -1 to 1 for each electrical angle.
//!
//! The mean of the radius over a period is 0, so that a field without direction gives no signal. The numbers of
//! equations are those of the paper that the crate's specification names.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use ecad_model::Diagnostic;

use crate::sensor::error;

/// The shape of a receiver coil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Centerline {
    /// A cosine, which has the least error of the angle (Eq. 13).
    Cosine,
    /// Between a cosine at 0 and a triangle at 1, for windings side by side (Eq. 24).
    ModifiedCosine {
        /// The part of a triangle, from 0 to less than 1.
        sharpness: f64,
    },
    /// Straight lines (Eq. 22).
    Triangle,
    /// Nearly a rectangle, for the largest signal (Eq. 23).
    ModifiedRectangle {
        /// How far the inner edge slopes, more than 0 to 1.
        inner_slope: f64,
        /// How far the outer edge slopes. The mean is 0 only when both are the same.
        outer_slope: f64,
    },
}

impl Centerline {
    /// The radius at an electrical angle in radians.
    pub fn at(self, angle: f64) -> f64 {
        let x = angle.rem_euclid(TAU);
        match self {
            Self::Cosine => x.cos(),
            // Closer to 1 the formula divides 0 by 0, and the shape is a triangle.
            Self::ModifiedCosine { sharpness: e } if e < 1.0 - 1e-9 => {
                let x = if x < PI { x } else { TAU - x };
                ((1.0 - e) * x + FRAC_PI_2 * e).cos() / (FRAC_PI_2 * e).cos()
            }
            Self::ModifiedCosine { .. } | Self::Triangle => {
                if x < PI {
                    1.0 - x / FRAC_PI_2
                } else {
                    x / FRAC_PI_2 - 3.0
                }
            }
            Self::ModifiedRectangle {
                inner_slope,
                outer_slope,
            } => {
                let quarter = x / FRAC_PI_2;
                if x < FRAC_PI_2 {
                    1.0 - outer_slope * quarter
                } else if x < PI {
                    inner_slope * (2.0 - quarter) - 1.0
                } else if x < 3.0 * FRAC_PI_2 {
                    inner_slope * (quarter - 2.0) - 1.0
                } else {
                    outer_slope * (quarter - 4.0) + 1.0
                }
            }
        }
    }

    pub(crate) fn check(self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        match self {
            Self::Cosine | Self::Triangle => {}
            Self::ModifiedCosine { sharpness } => {
                if !(0.0..1.0).contains(&sharpness) {
                    let message = "The sharpness has to be from 0 to less than 1.";
                    out.push(error("sharpness", "sensor.shape", message));
                }
            }
            Self::ModifiedRectangle {
                inner_slope,
                outer_slope,
            } => {
                for (id, slope) in [("inner_slope", inner_slope), ("outer_slope", outer_slope)] {
                    if !(slope > 0.0 && slope <= 1.0) {
                        let message = "The slope has to be more than 0 and at most 1.";
                        out.push(error(id, "sensor.shape", message));
                    }
                }
                if out.is_empty() && (inner_slope - outer_slope).abs() > 1e-9 {
                    let message = "With different slopes a field without direction gives a signal, which is an offset \
                                   of the position.";
                    let note = Diagnostic::warning("sensor.not-differential", message);
                    out.push(note.about("inner_slope").about("outer_slope"));
                }
            }
        }
        out
    }
}
