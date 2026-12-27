//! The ferrite of the core: two parts around the board, as a 3D model of the footprint.

use std::f64::consts::FRAC_PI_2;

use copper_layout::Vec2;
use ecad_generate::Figure;
use ecad_model::Diagnostic;
use ecad_model::board::{Board, Graphic, Model3d, ModelFormat, ModelSource};
use ecad_model::geometry::{Polygon, Shape, Stroke, mm};
use ecad_model::layer::{Layer, Side};
use footprint_tools::Model;
use footprint_tools::export::step::{StepInfo, write};
use footprint_tools::model::colors::FERRITE;
use footprint_tools::solid::{Material, Solid};

use crate::board::Edge;
use crate::core::{Opening, Pillars};
use crate::transformer::{Ferrite, Parts, Transformer};
use crate::units::um;

/// The edges in a quarter of a round pillar. The STEP file has the exact surface.
const QUARTER: u32 = 12;

/// How far other parts stay away from the plates, in micrometres.
const ROOM: f64 = 250.0;

/// The width of the lines of the courtyard, in millimetres.
const COURTYARD: f64 = 0.05;

/// The width of the line of their edge on the fabrication layer, in millimetres.
const FABRICATION: f64 = 0.1;

/// The core with everything decided. Lengths are in micrometres and heights are above the top of the board.
pub(crate) struct Body<'a> {
    of: &'a Ferrite,
    plate: Edge,
    /// The pillars without the room around them, and whether each is wound.
    pillars: Vec<(Opening, bool)>,
    /// The sides of the plates that face the board, the lower one first.
    inside: [f64; 2],
}

impl<'a> Body<'a> {
    /// The core of a transformer around a board of this thickness in millimetres.
    ///
    /// # Errors
    ///
    /// `transformer.ferrite`: a board that does not fit between the plates, a gap that leaves nothing of the pillars, or
    /// plates that do not cover them.
    pub(crate) fn new(
        of: &'a Ferrite,
        transformer: &Transformer,
        board: f64,
        around: &Pillars,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut problems = Vec::new();
        let mut refuse = |message: String, ids: &[&str]| {
            let problem = Diagnostic::error("transformer.ferrite", message);
            problems.push(ids.iter().fold(problem, |p, id| p.about(*id)));
        };
        let length = of.pillar_length;
        if length < board {
            let message = format!(
                "A board of {board:.3} mm does not fit between plates that are {length} mm apart."
            );
            refuse(message, &["pillar_length", "board_thickness"]);
        }
        if of.air_gap >= length {
            let message = format!(
                "An air gap of {} mm leaves nothing of pillars of {length} mm.",
                of.air_gap
            );
            refuse(message, &["air_gap", "pillar_length"]);
        }

        let gap = um(transformer.pillar_gap);
        let wound = around.wound.iter().map(|p| (p.without(gap), true));
        let others = around.others.iter().map(|p| (p.without(gap), false));
        let pillars: Vec<_> = wound.chain(others).collect();
        let mut half = Vec2::ZERO;
        for (pillar, _) in &pillars {
            let [x, y] = pillar.reach().map(|reach| reach as f64);
            half.x = half.x.max(pillar.center.x.abs() + x);
            half.y = half.y.max(pillar.center.y.abs() + y);
        }
        let given = |size: f64, fit: f64| if size > 0.0 { size * 500.0 } else { fit };
        let [width, height] = of.plate;
        let half = Vec2::new(given(width, half.x), given(height, half.y));
        let plate = Edge::new_rect(half, um(of.plate_radius) as f64);
        if pillars.iter().any(|(pillar, _)| !plate.covers(pillar)) {
            let message = "The plates of the core do not cover its pillars. Take larger ones, or a smaller radius for their \
                           corners.";
            refuse(
                message.to_owned(),
                &["plate_width", "plate_height", "plate_radius"],
            );
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        // The board is in the middle between the plates.
        let top = (length - board) * 500.0;
        Ok(Self {
            of,
            plate,
            pillars,
            inside: [top - length * 1000.0, top],
        })
    }

    /// Where the pillars of the lower part end and those of the upper part start.
    fn ends(&self, wound: bool) -> [f64; 2] {
        let gap = if wound { self.of.air_gap * 1000.0 } else { 0.0 };
        let [low, high] = self.inside;
        match self.of.parts {
            Parts::Halves => {
                let middle = f64::midpoint(low, high);
                [middle - gap / 2.0, middle + gap / 2.0]
            }
            Parts::Plate => [high - gap, high],
        }
    }

    /// The two parts, each one body.
    fn solids(&self) -> Vec<Solid> {
        let [low, high] = self.inside;
        let thickness = self.of.plate_thickness * 1000.0;
        let plate = ring(&self.plate.opening());
        let mut out = Vec::new();
        for (name, heights, upper) in [
            ("core_bottom", [low - thickness, low], false),
            ("core_top", [high, high + thickness], true),
        ] {
            let body = |ring: &[[f64; 2]], [from, to]: [f64; 2]| {
                Solid::prism(name, FERRITE, Material::Body, ring, from * 1e-3, to * 1e-3)
            };
            let mut pieces = vec![body(&plate, heights)];
            for (pillar, wound) in &self.pillars {
                let [end, start] = self.ends(*wound);
                let heights = if upper { [start, high] } else { [low, end] };
                if heights[1] - heights[0] >= 1.0 {
                    pieces.push(body(&ring(pillar), heights));
                }
            }
            match Solid::joined(&pieces.iter().collect::<Vec<_>>()) {
                Some(one) => out.push(one),
                None => out.append(&mut pieces),
            }
        }
        out
    }

    /// Adds the model to a footprint, with a courtyard on both sides of the board, since the plates cover both.
    pub(crate) fn add_to(&self, board: &mut Board) {
        let Some(part) = board.components.first_mut() else {
            return;
        };
        let name = format!("{}_core", part.footprint);
        let model = Model {
            solids: self.solids(),
            markings: Vec::new(),
        };
        let info = StepInfo {
            name: name.clone(),
            description: "Ferrite core of a planar transformer".to_owned(),
            ..StepInfo::default()
        };
        part.models.push(Model3d {
            source: ModelSource::Embedded {
                name: format!("{name}.step"),
                data: write(&model, &info).into_bytes().into(),
            },
            format: ModelFormat::Step,
            ..Model3d::from_path("")
        });
        part.height = Some(mm(self.above()));
        let pillars = self
            .pillars
            .iter()
            .map(|(pillar, _)| (pillar.contour(), Layer::Fabrication(Side::Top), FABRICATION));
        let plates = [
            (
                self.plate.grown(ROOM),
                Layer::Courtyard(Side::Top),
                COURTYARD,
            ),
            (
                self.plate.grown(ROOM),
                Layer::Courtyard(Side::Bottom),
                COURTYARD,
            ),
            (self.plate, Layer::Fabrication(Side::Top), FABRICATION),
        ];
        let plates = plates.map(|(edge, layer, width)| (edge.opening().contour(), layer, width));
        for (edge, layer, width) in plates.into_iter().chain(pillars) {
            let shape = Shape::Polygon(Polygon::simple(edge));
            board.graphics.push(Graphic {
                component: Some(0),
                ..Graphic::new(
                    layer,
                    shape,
                    Stroke {
                        width: mm(width),
                        ..Stroke::default()
                    },
                )
            });
        }
    }

    /// The height above the board in millimetres.
    fn above(&self) -> f64 {
        self.inside[1] * 1e-3 + self.of.plate_thickness
    }

    /// Its size and volume.
    pub(crate) fn figures(&self) -> [Figure; 3] {
        let pillars = self.pillars.iter().map(|(pillar, wound)| {
            let gap = if *wound { self.of.air_gap } else { 0.0 };
            pillar.area() * 1e-6 * (self.of.pillar_length - gap)
        });
        let plates = 2.0 * self.plate.opening().area() * 1e-6 * self.of.plate_thickness;
        let total = self.of.pillar_length + 2.0 * self.of.plate_thickness;
        [
            Figure::new("core_height", "Height of the core", total, "mm"),
            Figure::new(
                "core_above",
                "Height of the core above the board",
                self.above(),
                "mm",
            )
            .note("As much is below the board."),
            Figure::new(
                "core_volume",
                "Volume of the ferrite",
                plates + pillars.sum::<f64>(),
                "mm³",
            )
            .note("The loss of the core is this times the loss density from the data sheet of the material."),
        ]
    }
}

/// The edge of a pillar or a plate in millimetres, counter-clockwise.
fn ring(of: &Opening) -> Vec<[f64; 2]> {
    let [x, y] = of.half.map(|half| half as f64);
    let radius = of.radius as f64;
    let edges = if of.radius == 0 { 0 } else { QUARTER };
    let corners = [(x, y), (-x, y), (-x, -y), (x, -y)];
    let mut out: Vec<Vec2> = Vec::new();
    for (turn, (x, y)) in (0_u32..).zip(corners) {
        let middle = of.center + Vec2::new(x, y);
        for i in 0..=edges {
            let part = f64::from(i) / f64::from(edges.max(1));
            out.push(middle + Vec2::polar(radius, (f64::from(turn) + part) * FRAC_PI_2));
        }
    }
    // A side that is all corner has no length.
    out.dedup_by(|a, b| a.distance(*b) < 1e-3);
    if let [first, .., last] = out.as_slice()
        && first.distance(*last) < 1e-3
    {
        out.pop();
    }
    out.into_iter().map(|p| [p.x * 1e-3, p.y * 1e-3]).collect()
}
