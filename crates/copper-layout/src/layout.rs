//! Copper with nets, and the footprint it makes.

use std::collections::BTreeMap;
use std::sync::Arc as Shared;

use ecad_model::board::{
    Board, Component, Graphic, Net, NetId, Pad, PadKind, PadShape, Track, Via as BoardVia, ViaMask,
};
use ecad_model::geometry::{Contour, Point, Polygon, Shape, Size, Stroke, mm};
use ecad_model::layer::{Layer, LayerSpan};

use crate::Vec2;

/// The traces that a piece of copper belongs to. Copper that shares a trace is joined on purpose, so it has no
/// clearance to itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace(Vec<Shared<str>>);

impl Trace {
    /// One trace.
    pub fn new(name: impl AsRef<str>) -> Self {
        Self(vec![name.as_ref().into()])
    }

    /// A piece that joins the traces of both.
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        let names = self.0.iter().chain(&other.0);
        Self(names.cloned().collect())
    }

    /// The names.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(AsRef::as_ref)
    }
}

/// What a piece of copper has besides its shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    /// The layer.
    pub layer: Layer,
    /// The width in millimetres.
    pub width: f64,
    /// The net, a place in [`Layout::nets`].
    pub net: usize,
    /// The traces it belongs to.
    pub trace: Trace,
}

/// The middle of a piece of copper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Path {
    /// A straight piece.
    Line {
        /// Where it starts.
        start: Vec2,
        /// Where it ends.
        end: Vec2,
    },
    /// A piece of a circle, less than a full turn.
    Arc {
        /// The centre of the circle.
        center: Vec2,
        /// The radius.
        radius: f64,
        /// The angle of its start in radians.
        start: f64,
        /// How far it turns in radians, positive from x to y.
        sweep: f64,
    },
}

impl Path {
    /// The point at a part of the way, from 0 to 1.
    pub fn at(self, part: f64) -> Vec2 {
        match self {
            Self::Line { start, end } => start + (end - start) * part,
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => center + Vec2::polar(radius, start + sweep * part),
        }
    }

    /// The length.
    pub fn length(self) -> f64 {
        match self {
            Self::Line { start, end } => start.distance(end),
            Self::Arc { radius, sweep, .. } => (radius * sweep).abs(),
        }
    }

    /// Points along the path. No chord is more than `tolerance` away from it.
    pub fn points(self, tolerance: f64) -> Vec<Vec2> {
        let Self::Arc { radius, .. } = self else {
            return vec![self.at(0.0), self.at(1.0)];
        };
        let chord = (8.0 * radius * tolerance).max(1e-12).sqrt();
        let count = (self.length() / chord).ceil().max(2.0) as u32;
        (0..=count)
            .map(|i| self.at(f64::from(i) / f64::from(count)))
            .collect()
    }

    fn shape(self) -> Shape {
        match self {
            Self::Line { start, end } => Shape::Line {
                start: point(start),
                end: point(end),
            },
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => Shape::Arc {
                center: point(center),
                radius: mm(radius),
                start_angle: start.to_degrees(),
                sweep: sweep.to_degrees(),
            },
        }
    }

    fn mirrored(self) -> Self {
        match self {
            Self::Line { start, end } => Self::Line {
                start: mirrored(start),
                end: mirrored(end),
            },
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => Self::Arc {
                center: mirrored(center),
                radius,
                start: -start,
                sweep: -sweep,
            },
        }
    }
}

const fn mirrored(p: Vec2) -> Vec2 {
    Vec2::new(p.x, -p.y)
}

fn point(p: Vec2) -> Point {
    Point::from_mm(p.x, p.y)
}

/// A via through the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Via {
    /// Its middle.
    pub position: Vec2,
    /// The diameter of the copper in millimetres.
    pub diameter: f64,
    /// The diameter of the hole in millimetres.
    pub drill: f64,
    /// The net, a place in [`Layout::nets`].
    pub net: usize,
    /// The traces it joins.
    pub trace: Trace,
}

/// A filled area of copper.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    /// Its shape in the model's units.
    pub shape: Polygon,
    /// The layer.
    pub layer: Layer,
    /// The net, `None` for copper that connects nothing.
    pub net: Option<usize>,
}

/// A place where a finished coil is connected.
#[derive(Debug, Clone, PartialEq)]
pub struct End {
    /// The number of the pad.
    pub pad: String,
    /// What it is, for people.
    pub name: String,
    /// Its middle.
    pub position: Vec2,
    /// The diameter of the pad in millimetres.
    pub diameter: f64,
    /// The layer the copper ends on.
    pub layer: Layer,
    /// The net, a place in [`Layout::nets`].
    pub net: usize,
    /// The traces it ends.
    pub trace: Trace,
}

/// Copper that makes one part.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The names of the conductors.
    pub nets: Vec<String>,
    /// Tracks.
    pub wires: Vec<(Path, Wire)>,
    /// Vias.
    pub vias: Vec<Via>,
    /// Filled areas.
    pub areas: Vec<Area>,
    /// The ends to connect, in the order of a symbol.
    pub ends: Vec<End>,
    /// The edge of a board that belongs to the part.
    pub outlines: Vec<Contour>,
    /// Openings of the board.
    pub cutouts: Vec<Contour>,
}

impl Layout {
    /// The place of a conductor, which is added when it is new.
    pub fn net(&mut self, name: &str) -> usize {
        if let Some(at) = self.nets.iter().position(|n| n == name) {
            return at;
        }
        self.nets.push(name.to_owned());
        self.nets.len() - 1
    }

    /// Adds tracks through `points`. Points at the same place are joined.
    pub fn lines(&mut self, points: &[Vec2], wire: &Wire) {
        for pair in points.windows(2) {
            if let &[start, end] = pair
                && start.distance(end) > 1e-9
            {
                self.wires.push((Path::Line { start, end }, wire.clone()));
            }
        }
    }

    /// Adds an arc around `center` from one angle to another, in radians. More than half a turn becomes several arcs,
    /// since formats that store an arc by three points cannot tell those well.
    pub fn arc(&mut self, center: Vec2, radius: f64, from: f64, to: f64, wire: &Wire) {
        let sweep = to - from;
        if sweep.abs() < 1e-12 {
            return;
        }
        let pieces = (sweep.abs() / std::f64::consts::PI).ceil().max(1.0) as u32;
        let sweep = sweep / f64::from(pieces);
        for i in 0..pieces {
            let start = from + sweep * f64::from(i);
            let path = Path::Arc {
                center,
                radius,
                start,
                sweep,
            };
            self.wires.push((path, wire.clone()));
        }
    }

    /// The length of the tracks of a conductor in millimetres.
    pub fn length(&self, net: usize) -> f64 {
        let own = self.wires.iter().filter(|(_, wire)| wire.net == net);
        own.map(|(path, _)| path.length()).sum()
    }

    /// The same copper seen with y the other way round, without outlines and areas, which are in the model's units
    /// already.
    #[must_use]
    pub fn mirrored(mut self) -> Self {
        for (path, _) in &mut self.wires {
            *path = path.mirrored();
        }
        for via in &mut self.vias {
            via.position = mirrored(via.position);
        }
        for end in &mut self.ends {
            end.position = mirrored(end.position);
        }
        self
    }

    /// The footprint: one part at the origin. Copper has the net of the first end of its conductor, every other end has
    /// a net of its own, and the ends of a conductor are a net tie.
    pub fn footprint(&self, name: &str, description: &str) -> Board {
        let mut nets: Vec<Net> = Vec::new();
        let mut net_of = |name: &str| -> NetId {
            if let Some(at) = nets.iter().position(|n| n.name == name) {
                return at;
            }
            nets.push(Net::new(name.to_owned()));
            nets.len() - 1
        };
        // The conductor's copper goes with the first of its ends.
        let main: Vec<NetId> = (0..self.nets.len())
            .map(|net| {
                let first = self.ends.iter().find(|end| end.net == net);
                let own = self.nets.get(net).map_or("", String::as_str);
                net_of(first.map_or(own, |end| &end.pad))
            })
            .collect();
        let pads = self.ends.iter().map(|end| {
            let side = mm(end.diameter);
            Pad {
                component: Some(0),
                number: end.pad.clone(),
                kind: PadKind::Smd,
                position: point(end.position),
                shape: PadShape::Circle,
                size: Size::new(side, side),
                copper: Some(LayerSpan {
                    from: end.layer,
                    to: end.layer,
                }),
                net: Some(net_of(&end.pad)),
                ..Pad::default()
            }
        });
        let pads = pads.collect();
        let mut ties: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for end in &self.ends {
            let group = ties.entry(end.net).or_default();
            if !group.contains(&end.pad) {
                group.push(end.pad.clone());
            }
        }
        let net_ties = ties.into_values().filter(|group| group.len() > 1);

        let tracks = self.wires.iter().map(|(path, wire)| Track {
            component: Some(0),
            net: main.get(wire.net).copied(),
            ..Track::new(wire.layer, mm(wire.width), path.shape())
        });
        let vias = self.vias.iter().map(|via| BoardVia {
            component: Some(0),
            position: point(via.position),
            diameter: mm(via.diameter),
            drill: mm(via.drill),
            span: LayerSpan::THROUGH,
            net: main.get(via.net).copied(),
            mask: [ViaMask::Covered; 2],
            layer_diameters: Vec::new(),
            protection: ecad_model::board::ViaProtection::default(),
            id: None,
        });
        let areas = self.areas.iter().map(|area| Graphic {
            component: Some(0),
            net: area.net.and_then(|net| main.get(net).copied()),
            filled: true,
            ..Graphic::new(
                area.layer,
                Shape::Polygon(area.shape.clone()),
                Stroke::default(),
            )
        });
        let part = Component {
            footprint: name.to_owned(),
            properties: BTreeMap::from([("description".to_owned(), description.to_owned())]),
            net_ties: net_ties.collect(),
            ..Component::default()
        };
        Board {
            components: vec![part],
            pads,
            tracks: tracks.collect(),
            vias: vias.collect(),
            graphics: areas.collect(),
            outlines: self.outlines.clone(),
            cutouts: self.cutouts.clone(),
            copper_layer_count: 2,
            nets,
            ..Board::default()
        }
    }
}
