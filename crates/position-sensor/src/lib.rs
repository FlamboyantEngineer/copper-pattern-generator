//! The coils of inductive position sensors, and the targets that turn over them.
//!
//! A [`Sensor`] has two or three receiver coils and an excitation coil around them. [`Sensor::coils`] makes them one
//! footprint with a net for each coil, the figures to choose the parts around it by, and notes about what was changed.
//! A [`Target`] is the metal that moves. [`CoilGenerator`] and [`TargetGenerator`] offer both to programs that know
//! only [`ecad_generate::Generator`].
//!
//! # Examples
//!
//! ```
//! use position_sensor::Sensor;
//!
//! let sensor = Sensor { windings: 2, ..Sensor::default() };
//! let coils = sensor.coils().unwrap();
//! assert_eq!(coils.terminals.len(), 6);
//! assert_eq!(coils.board.nets.len(), 6);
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

mod centerline;
mod coils;
mod connection;
mod excitation;
mod figures;
mod generator;
mod receiver;
mod sensor;
mod target;

pub use centerline::Centerline;
pub use figures::{amplitude_gain, excitation_inductance, harmonic_ratio, via_crowding};
pub use generator::{CoilGenerator, TargetGenerator};
pub use sensor::{Rules, Sensor};
pub use target::{Target, TargetForm};
