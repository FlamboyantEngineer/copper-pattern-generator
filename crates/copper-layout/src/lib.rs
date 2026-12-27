//! Copper drawn by formula: coils, windings and the like.
//!
//! A generator puts tracks, arcs, vias and areas in a [`Layout`], in millimetres and with the conductor each belongs
//! to. The layout knows its smallest [gap](smallest_gap) and becomes a [footprint](Layout::footprint) with nets.
//!
//! # Examples
//!
//! ```
//! use copper_layout::{Layout, Trace, Vec2, Wire};
//! use ecad_model::layer::Layer;
//!
//! let mut layout = Layout::default();
//! let net = layout.net("coil");
//! let wire = Wire { layer: Layer::TOP_COPPER, width: 0.2, net, trace: Trace::new("turn 1") };
//! layout.arc(Vec2::ZERO, 5.0, 0.0, 6.0, &wire);
//! assert!((layout.length(net) - 30.0).abs() < 1e-9);
//! assert_eq!(layout.footprint("Coil", "One turn").tracks.len(), 2);
//! ```

#![cfg_attr(
    not(test),
    warn(
        clippy::print_stderr,
        clippy::print_stdout,
        clippy::unwrap_in_result,
        clippy::unwrap_used
    )
)]

mod clearance;
mod electric;
mod layout;
mod vector;

pub use clearance::{Gap, Reach, distance, smallest_gap};
pub use electric::{COPPER_RESISTIVITY, resistance};
pub use layout::{Area, End, Layout, Path, Trace, Via, Wire};
pub use vector::Vec2;
