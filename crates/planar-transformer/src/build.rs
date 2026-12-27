//! The board through its thickness.

use ecad_model::Diagnostic;
use ecad_model::board::Board;
use ecad_model::geometry::mm;
use ecad_model::layer::{StackEntry, StackMaterial};

use crate::stack::Sheet;
use crate::transformer::{Laminate, Stack, Transformer};

/// The least distance of two copper layers in millimetres.
const THINNEST: f64 = 0.01;

/// The thickness of the board and of what is between its copper layers, in millimetres.
pub(crate) struct Build {
    pub(crate) thickness: f64,
    between: Vec<f64>,
    laminate: Laminate,
}

impl Build {
    /// Shares the room of the board between the layers that have no distance of their own.
    ///
    /// # Errors
    ///
    /// `transformer.board-thickness`: copper and distances that leave no room for the others.
    pub(crate) fn new(of: &Transformer, sheets: &[Sheet]) -> Result<Self, Vec<Diagnostic>> {
        let gaps = sheets.len().saturating_sub(1);
        let own: Vec<Option<f64>> = match &of.stack {
            Stack::Ratio { .. } => vec![None; gaps],
            Stack::Layers(layers) => layers
                .iter()
                .take(gaps)
                .map(|l| l.dielectric_below)
                .collect(),
        };
        let copper = sheets.iter().map(|s| s.thickness * 1e-3).sum::<f64>();
        let taken = copper + own.iter().flatten().sum::<f64>();
        let open = own.iter().filter(|gap| gap.is_none()).count();
        let (thickness, share) = if open == 0 {
            (taken, 0.0)
        } else {
            let share = (of.board_thickness - taken) / open as f64;
            (of.board_thickness, share)
        };
        if open > 0 && share < THINNEST {
            let message = format!(
                "The copper and the given distances of the layers take {taken:.3} mm, which leaves no room for the others \
                 in a board of {} mm.",
                of.board_thickness
            );
            let problem = Diagnostic::error("transformer.board-thickness", message);
            return Err(vec![problem.about("board_thickness").about("layers")]);
        }
        Ok(Self {
            thickness,
            between: own.into_iter().map(|gap| gap.unwrap_or(share)).collect(),
            laminate: of.laminate,
        })
    }

    /// Gives a board its thickness and its layers. A copper layer has the name of its winding.
    pub(crate) fn add_to(&self, board: &mut Board, of: &Transformer, sheets: &[Sheet]) {
        board.thickness = mm(self.thickness);
        for (index, sheet) in sheets.iter().enumerate() {
            let place = if index == 0 {
                "Top".to_owned()
            } else if index + 1 == sheets.len() {
                "Bottom".to_owned()
            } else {
                format!("Layer {}", index + 1)
            };
            let winding = sheet.winding.and_then(|at| of.windings.get(at));
            board.stackup.push(StackEntry {
                layer: Some(crate::stack::copper_layer(index, sheets.len())),
                material: StackMaterial::Copper,
                thickness: mm(sheet.thickness * 1e-3),
                name: match winding {
                    None => place,
                    Some(winding) if sheet.turns > 1 => {
                        format!("{place}: {} x {}", winding.name, sheet.turns)
                    }
                    Some(winding) => format!("{place}: {}", winding.name),
                },
                ..StackEntry::default()
            });
            if let Some(gap) = self.between.get(index) {
                board.stackup.push(StackEntry {
                    material: StackMaterial::Dielectric,
                    thickness: mm(*gap),
                    name: format!("Dielectric {}", index + 1),
                    dielectric_constant: Some(self.laminate.permittivity),
                    substance: self.laminate.name.to_owned(),
                    ..StackEntry::default()
                });
            }
        }
    }
}
