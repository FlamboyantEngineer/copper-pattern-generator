//! A made part, ready to be shown.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_draw::board::{BoardOptions, board_drawing};
use ecad_draw::stackup::{StackOptions, side_view};
use ecad_egui::{MemoryModels, Scene3dData};
use ecad_generate::Generated;
use ecad_model::Owner;
use ecad_model::board::{Board, ModelFormat, ModelSource, NetId};
use ecad_model::geometry::{Contour, Point};
use ecad_model::layer::DEFAULT_BOARD_THICKNESS;
use kicad_tools::write::FootprintOptions;
use pcb_scene3d::SceneOptions;

/// What a generator made, with its drawings.
pub(crate) struct Part {
    pub(crate) made: Generated,
    /// The footprint on a small board, for the 3D view. It has the same nets.
    pub(crate) mounted: Board,
    pub(crate) drawing: Arc<ecad_draw::Drawing>,
    pub(crate) scene: Arc<Scene3dData>,
    /// The footprint as KiCad has it on its clipboard, or why there is none.
    pub(crate) kicad: Result<String, String>,
    pub(crate) windings: Vec<Winding>,
    /// The layers of the board from the side, for a generator that decides on them.
    pub(crate) layers: Option<Arc<ecad_draw::Drawing>>,
}

/// The ends that copper joins.
pub(crate) struct Winding {
    pub(crate) name: String,
    /// What to connect, such as `Start of P1`, with the number of its pad.
    pub(crate) ends: Vec<(String, String)>,
    pub(crate) nets: BTreeSet<NetId>,
}

impl Part {
    pub(crate) fn new(made: Generated) -> Self {
        let mounted = mounted(made.board.clone());
        // A part without a model is not drawn as a box.
        let options = SceneOptions {
            placeholders: false,
            ..SceneOptions::default()
        };
        let scene = pcb_scene3d::build_scene(&mounted, &options);
        let scene = Scene3dData::from_scene(&scene, &mounted, &mut MemoryModels::default());
        let kicad = kicad_tools::write::footprint(&made.board, &FootprintOptions::default());
        Self {
            drawing: Arc::new(board_drawing(&made.board, &BoardOptions::default())),
            scene: Arc::new(scene),
            kicad: kicad.map(|file| file.text).map_err(|e| e.to_string()),
            windings: windings(&made),
            layers: layers(&made.board),
            mounted,
            made,
        }
    }

    pub(crate) fn name(&self) -> &str {
        let part = self.made.board.components.first();
        part.map_or("", |part| &part.footprint)
    }

    /// The 3D model of the part as a STEP file, `None` when it has none.
    pub(crate) fn step(&self) -> Option<String> {
        let part = self.made.board.components.first()?;
        let mut models = part.models.iter();
        models.find_map(|model| match &model.source {
            ModelSource::Embedded { data, .. } if model.format == ModelFormat::Step => {
                String::from_utf8(data.to_vec()).ok()
            }
            _ => None,
        })
    }

    /// The size of all copper and drawings of the footprint in millimetres.
    pub(crate) fn size(&self) -> [f64; 2] {
        let all = self.made.board.bbox();
        if all.is_empty() {
            return [0.0; 2];
        }
        let size = all.max - all.min;
        [size.x, size.y].map(ecad_model::geometry::to_mm)
    }

    /// The winding that something in the drawing belongs to, as a place in the list.
    pub(crate) fn winding_of(&self, owner: &Owner) -> Option<usize> {
        let board = &self.made.board;
        let net = match owner {
            Owner::Pad(i) => board.pads.get(*i)?.net,
            Owner::Track(i) => board.tracks.get(*i)?.net,
            Owner::Via(i) => board.vias.get(*i)?.net,
            Owner::Zone(i) => board.zones.get(*i)?.net,
            _ => None,
        }?;
        self.windings.iter().position(|w| w.nets.contains(&net))
    }
}

fn layers(board: &Board) -> Option<Arc<ecad_draw::Drawing>> {
    let options = StackOptions {
        dark: true,
        typical: false,
        ..StackOptions::default()
    };
    let drawn = || side_view(&board.stack(), &[], &options);
    (!board.stackup.is_empty()).then(|| Arc::new(drawn()))
}

fn windings(made: &Generated) -> Vec<Winding> {
    let mut all: Vec<Winding> = Vec::new();
    for terminal in &made.terminals {
        let own = made.board.pads.iter().filter(|p| p.number == terminal.pad);
        let nets = own.filter_map(|pad| pad.net);
        let end = (terminal.name.clone(), terminal.pad.clone());
        if let Some(known) = all.iter_mut().find(|w| w.name == terminal.winding) {
            known.nets.extend(nets);
            known.ends.push(end);
        } else {
            all.push(Winding {
                name: terminal.winding.clone(),
                nets: nets.collect(),
                ends: vec![end],
            });
        }
    }
    all
}

/// The footprint on a board, of 1.6 mm where the generator names no thickness. Without an edge of its own the board ends 1 mm beside it.
fn mounted(mut board: Board) -> Board {
    let area = board.bbox();
    if board.outlines.is_empty() && !area.is_empty() {
        let margin = Point::from_mm(1.0, 1.0);
        let edge = Contour::rect(area.min - margin, area.max + margin);
        board.outlines.push(edge);
    }
    if board.thickness <= 0 {
        board.thickness = DEFAULT_BOARD_THICKNESS;
    }
    board
}
