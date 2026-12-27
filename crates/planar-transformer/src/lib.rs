//! The windings of planar transformers and coupled inductors, in the layers of the board.
//!
//! A [`Transformer`] has a [`Core`] whose pillars go through the board, a [`Stack`] of layers and [`Winding`]s.
//! [`Transformer::windings`] makes them one footprint, in which every spiral and every layer of a serpentine is a coil
//! with a net and two pads, and gives the turns, resistances and inductances. The [`Ferrite`] of the core is its 3D model. [`TransformerGenerator`] offers it to
//! programs that know only [`ecad_generate::Generator`].
//!
//! # Examples
//!
//! ```
//! use planar_transformer::{Core, Transformer};
//!
//! let transformer = Transformer { core: Core::Pair, ..Transformer::default() };
//! let made = transformer.windings().unwrap();
//! // Four layers around two pillars, with two pads each.
//! assert_eq!(made.terminals.len(), 16);
//! let ratio = made.figures.iter().find(|f| f.id == "s1_ratio").unwrap();
//! assert!((ratio.value - 3.0).abs() < 1e-9);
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

mod board;
mod build;
mod check;
mod connection;
mod core;
mod ferrite;
mod figures;
mod generator;
mod pour;
mod serpentine;
mod spiral;
mod stack;
mod strand;
mod transformer;
mod units;
mod windings;

pub use generator::TransformerGenerator;
pub use transformer::{
    Core, Ferrite, LAMINATES, Laminate, Layer, Magnetics, Order, Outline, Parts, Pattern, Pillar,
    Role, Rules, Side, Stack, Transformer, Winding,
};
