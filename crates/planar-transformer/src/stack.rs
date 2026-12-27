//! The layers with their windings.

use ecad_model::Diagnostic;
use ecad_model::layer::Layer;

use crate::transformer::{Order, Pattern, Role, Side, Stack, Transformer};
use crate::units::um;
use crate::{core::Pillars, serpentine};

/// A layer with everything decided. Lengths are in micrometres.
#[derive(Debug, Clone)]
pub(crate) struct Sheet {
    /// The place of its winding in the list of windings.
    pub(crate) winding: Option<usize>,
    pub(crate) turns: u32,
    pub(crate) mirror: [bool; 2],
    pub(crate) width: i64,
    pub(crate) clearance: i64,
    /// The thickness of its copper in micrometres.
    pub(crate) thickness: f64,
    pub(crate) via_side: Option<Side>,
}

/// The layers from the top.
///
/// # Errors
///
/// `transformer.layers` and `transformer.winding`: layers and windings that do not fit together.
pub(crate) fn sheets(of: &Transformer) -> Result<Vec<Sheet>, Vec<Diagnostic>> {
    let bare = Sheet {
        winding: None,
        turns: 1,
        mirror: [false; 2],
        width: um(of.rules.track_width),
        clearance: um(of.rules.clearance),
        thickness: of.rules.copper_thickness,
        via_side: None,
    };
    let layers = match &of.stack {
        Stack::Ratio {
            primary,
            secondary,
            layers,
            order,
        } => from_ratio(of, [*primary, *secondary], *layers as usize, *order, &bare)?,
        Stack::Layers(layers) => {
            let mut out = Vec::new();
            for (index, layer) in layers.iter().enumerate() {
                let winding = match &layer.winding {
                    None => None,
                    Some(name) => {
                        let at = of.windings.iter().position(|w| w.name == *name);
                        Some(at.ok_or_else(|| {
                            let message =
                                format!("Layer {} is for {name}, which is no winding.", index + 1);
                            vec![Diagnostic::error("transformer.winding", message).about("layers")]
                        })?)
                    }
                };
                out.push(Sheet {
                    winding,
                    turns: layer.turns,
                    mirror: [layer.mirror_x, layer.mirror_y],
                    width: layer.track_width.map_or(bare.width, um),
                    clearance: layer.clearance.map_or(bare.clearance, um),
                    thickness: layer.copper_thickness.unwrap_or(bare.thickness),
                    via_side: match of.pattern {
                        Pattern::Spiral | Pattern::SteppedSpiral(_) => layer.via_side,
                        Pattern::Serpentine => None,
                    },
                });
            }
            out
        }
    };
    let mut problems = Vec::new();
    if !(2..=32).contains(&layers.len()) {
        let message = format!(
            "The board has {} copper layers, and it needs 2 to 32.",
            layers.len()
        );
        problems.push(Diagnostic::error("transformer.layers", message).about("layers"));
    }
    for (index, winding) in of.windings.iter().enumerate() {
        if !layers.iter().any(|layer| layer.winding == Some(index)) {
            let message = format!("No layer has the winding {}.", winding.name);
            problems.push(Diagnostic::error("transformer.winding", message).about("windings"));
        }
    }
    for (index, layer) in layers.iter().enumerate() {
        let used = layer.winding.is_some();
        if used && (layer.turns < 1 || layer.width < 1 || layer.clearance < 1) {
            let message = format!(
                "Layer {} needs at least one turn, and a track width and a clearance above 0.",
                index + 1
            );
            problems.push(Diagnostic::error("transformer.layers", message).about("layers"));
        }
    }
    problems.extend(shared_sides(&layers));
    if problems.is_empty() {
        Ok(layers)
    } else {
        Err(problems)
    }
}

/// Vias go through all layers, so those of two layers on one side would join their coils.
fn shared_sides(layers: &[Sheet]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        let used = |l: &Sheet| l.winding.is_some() && l.via_side.is_some();
        let same = |l: &&Sheet| used(l) && l.via_side == layer.via_side;
        if used(layer) && layers.iter().take(index).any(|l| same(&l)) {
            let message = format!(
                "The vias of layer {} are on the side of those of another layer and would join both. Take another side.",
                index + 1
            );
            out.push(Diagnostic::error("transformer.via-side", message).about("layers"));
        }
    }
    out
}

fn from_ratio(
    of: &Transformer,
    turns: [u32; 2],
    layers: usize,
    order: Order,
    bare: &Sheet,
) -> Result<Vec<Sheet>, Vec<Diagnostic>> {
    let [primary, secondary] = turns.map(|turns| turns as usize);
    let of_role = |role: Role| of.windings.iter().position(|w| w.role == role);
    let windings = [of_role(Role::Primary), of_role(Role::Secondary)];
    if layers < primary + secondary {
        let message = format!(
            "{primary} primary and {secondary} secondary layers do not fit on {layers} copper layers. A layer has one \
             turn here. List the layers yourself for more turns on one."
        );
        return Err(vec![
            Diagnostic::error("transformer.layers", message).about("layer_count"),
        ]);
    }
    if order == Order::FieldBalanced {
        // The method that shares the turns of an outer layer between both outer ones takes a layer more.
        let (rows, columns) = of.core.grid();
        let pillars = (rows * columns).max(2);
        let more = usize::from(
            [primary, secondary]
                .iter()
                .any(|turns| turns % pillars == 0),
        );
        if layers < 3 + more || primary + secondary < 2 {
            let message = format!("A balanced field needs {} copper layers.", 3 + more);
            return Err(vec![
                Diagnostic::error("transformer.layers", message).about("layer_count"),
            ]);
        }
    }
    let sequence = match order {
        Order::Separate => [vec![0; primary], vec![1; secondary]].concat(),
        Order::Interleaved | Order::FieldBalanced => alternate(primary, secondary),
    };
    let mut out = vec![bare.clone(); layers];
    let top = sequence.len().div_ceil(2);
    let mut seen = [0_u32; 2];
    // Every second layer of a winding. A spiral mirrored both ways is the same.
    let second = match of.pattern {
        Pattern::Spiral | Pattern::SteppedSpiral(_) => [true; 2],
        Pattern::Serpentine => serpentine::completing(&Pillars::new(of)),
    };
    for (index, &role) in sequence.iter().enumerate() {
        let layer = if index < top {
            index
        } else {
            layers - (sequence.len() - index)
        };
        let (Some(sheet), Some(count)) = (out.get_mut(layer), seen.get_mut(role)) else {
            continue;
        };
        sheet.winding = windings.get(role).copied().flatten();
        if *count % 2 == 1 {
            sheet.mirror = second;
        }
        *count += 1;
        if order == Order::FieldBalanced && (layer == 0 || layer + 1 == layers) {
            sheet.width *= 2;
        }
    }
    Ok(out)
}

/// The windings in turns, starting with the one of more layers.
fn alternate(primary: usize, secondary: usize) -> Vec<usize> {
    let first = usize::from(primary < secondary);
    let mut left = [primary, secondary];
    let mut out = Vec::new();
    while left != [0, 0] {
        let wanted = (out.len() + first) % 2;
        let role = if left[wanted] > 0 { wanted } else { 1 - wanted };
        left[role] -= 1;
        out.push(role);
    }
    out
}

/// The layer of the board at a place counted from the top.
pub(crate) const fn copper_layer(index: usize, count: usize) -> Layer {
    if index == 0 {
        Layer::TOP_COPPER
    } else if index + 1 == count {
        Layer::BOTTOM_COPPER
    } else {
        Layer::Copper(index as u8)
    }
}
