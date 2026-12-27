//! What a planar transformer is made of.

/// The part of the core that windings go around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Core {
    /// One wound pillar with an outer one on each side, such as an E core.
    Single,
    /// Two wound pillars, such as a U core.
    Pair,
    /// Rows and columns of wound pillars between two plates.
    Matrix {
        /// The rows.
        rows: u32,
        /// The columns.
        columns: u32,
    },
}

impl Core {
    /// The rows and columns of wound pillars.
    pub(crate) const fn grid(self) -> (usize, usize) {
        match self {
            Self::Single => (1, 1),
            Self::Pair => (1, 2),
            Self::Matrix { rows, columns } => (rows as usize, columns as usize),
        }
    }
}

/// The cross section of a pillar in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pillar {
    /// Along x.
    pub width: f64,
    /// Along y.
    pub height: f64,
    /// The radius of the corners, at most half the shorter side. That makes a square one round.
    pub radius: f64,
}

impl Pillar {
    /// The area in square millimetres.
    pub fn area(self) -> f64 {
        let radius = self.radius.min(self.width.min(self.height) / 2.0);
        self.width * self.height - (4.0 - std::f64::consts::PI) * radius * radius
    }
}

/// The two parts of a core, which are put together around the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parts {
    /// Two equal parts whose pillars meet in the middle, such as two E cores.
    Halves,
    /// All pillars on the lower part and a plate on top, such as an E and an I core.
    Plate,
}

/// The ferrite of the core, for the 3D model. Lengths are in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Ferrite {
    /// How it is parted.
    pub parts: Parts,
    /// The size of the plates along x and y, 0 to end at the outer pillars.
    pub plate: [f64; 2],
    /// The radius of their corners.
    pub plate_radius: f64,
    /// The thickness of each plate.
    pub plate_thickness: f64,
    /// The distance of the plates, with the board in the middle between them.
    pub pillar_length: f64,
    /// The air gap in the wound pillars. The outer pillars of [`Core::Single`] have none.
    pub air_gap: f64,
}

impl Default for Ferrite {
    fn default() -> Self {
        Self {
            parts: Parts::Halves,
            plate: [0.0; 2],
            plate_radius: 0.0,
            plate_thickness: 2.5,
            pillar_length: 2.0,
            air_gap: 0.0,
        }
    }
}

/// A side of a pillar as seen on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Up.
    Top,
    /// Left.
    Left,
    /// Down.
    Bottom,
    /// Right.
    Right,
}

/// How a winding goes around the pillars of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// A spiral around each pillar whose radius grows all the time.
    Spiral,
    /// A spiral around each pillar of closed turns with a step to the next one on one side.
    SteppedSpiral(Side),
    /// One conductor that passes all pillars, half around each and on the other side of the next.
    Serpentine,
}

/// The order of layers that follow from a turns ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// All of the primary, then all of the secondary.
    Separate,
    /// The windings take turns, which lowers the leakage and the loss at high frequency.
    Interleaved,
    /// Like interleaved, with wider copper on the two outer layers, which carry the field of one side only.
    FieldBalanced,
}

/// The layers of the board.
#[derive(Debug, Clone, PartialEq)]
pub enum Stack {
    /// Layers of one turn each, or half a turn for a serpentine, for the first primary and the first secondary winding.
    Ratio {
        /// The layers of the primary winding.
        primary: u32,
        /// The layers of the secondary winding.
        secondary: u32,
        /// All copper layers. The ones that are left are in the middle.
        layers: u32,
        /// Their order.
        order: Order,
    },
    /// Each layer as given, from the top.
    Layers(Vec<Layer>),
}

/// A copper layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// The name of its winding, `None` for a layer without one.
    pub winding: Option<String>,
    /// The turns of each spiral, or the parallel conductors of a serpentine.
    pub turns: u32,
    /// Mirrored left to right. That turns the direction of the current around the pillars.
    pub mirror_x: bool,
    /// Mirrored top to bottom. That turns the direction too, so both together keep it.
    pub mirror_y: bool,
    /// The width of the track in millimetres, `None` for that of the rules.
    pub track_width: Option<f64>,
    /// The clearance in millimetres, `None` for that of the rules.
    pub clearance: Option<f64>,
    /// The thickness of the copper in micrometres, `None` for that of the rules.
    pub copper_thickness: Option<f64>,
    /// The distance to the next copper layer below in millimetres, `None` for an equal share of what the board has left.
    /// The last layer has none.
    pub dielectric_below: Option<f64>,
    /// The side of the pillar where vias take both ends of a spiral to the outer layers, `None` for ends on the layer.
    pub via_side: Option<Side>,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            winding: None,
            turns: 1,
            mirror_x: false,
            mirror_y: false,
            track_width: None,
            clearance: None,
            copper_thickness: None,
            dielectric_below: None,
            via_side: None,
        }
    }
}

/// Which side of the transformer a winding is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The side that is driven. The turns ratios are to the first of these.
    Primary,
    /// A side that takes power.
    Secondary,
}

/// A winding.
#[derive(Debug, Clone, PartialEq)]
pub struct Winding {
    /// Its short name, such as `P1`.
    pub name: String,
    /// What it is for, such as `5 V`. Empty when there is nothing to say.
    pub label: String,
    /// Its side.
    pub role: Role,
    /// How its coils are joined in the circuit: `series`, `parallel`, or coils with `+` for series, `|` for parallel, `!`
    /// for reversed and brackets, such as `(L1.1 + L3.1) | (L1.2 + L3.2)`.
    pub connection: String,
}

impl Winding {
    /// A winding with all coils in series.
    pub fn new(name: &str, role: Role) -> Self {
        Self {
            name: name.to_owned(),
            label: String::new(),
            role,
            connection: "series".to_owned(),
        }
    }

    /// The name with the label.
    pub(crate) fn title(&self) -> String {
        if self.label.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.label)
        }
    }
}

/// The edge of the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outline {
    /// The transformer is a part of a larger board, which has its own edge.
    None,
    /// A rectangle around all copper and pillars.
    Fit,
    /// A rectangle of this size in millimetres around the middle.
    Size {
        /// Along x.
        width: f64,
        /// Along y.
        height: f64,
    },
}

/// What is between the copper layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laminate {
    /// Its name.
    pub name: &'static str,
    /// Its relative permittivity.
    pub permittivity: f64,
}

/// The laminates to choose from. The permittivity is a nominal one, and that of a real board depends on its glass, its
/// resin and the frequency.
pub const LAMINATES: [Laminate; 12] = [
    Laminate::new("FR-4", 4.3),
    Laminate::new("Isola FR408HR", 3.68),
    Laminate::new("Panasonic MEGTRON 6", 3.34),
    Laminate::new("Isola I-Tera MT40", 3.45),
    Laminate::new("Isola Astra MT77", 3.0),
    Laminate::new("Rogers RO4003C", 3.55),
    Laminate::new("Rogers RO4350B", 3.66),
    Laminate::new("Rogers RO4360G2", 6.4),
    Laminate::new("Rogers RT/duroid 5880", 2.2),
    Laminate::new("Rogers RT/duroid 6002", 2.94),
    Laminate::new("Polyimide", 3.4),
    Laminate::new("PTFE", 2.1),
];

impl Laminate {
    const fn new(name: &'static str, permittivity: f64) -> Self {
        Self { name, permittivity }
    }
}

/// What the board maker can do, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// The width of the tracks.
    pub track_width: f64,
    /// The least distance of copper of different turns.
    pub clearance: f64,
    /// The diameter of the vias.
    pub via_diameter: f64,
    /// The diameter of their holes.
    pub via_drill: f64,
    /// Corners and ends of tracks are on this grid.
    pub grid: f64,
    /// The thickness of the copper in micrometres.
    pub copper_thickness: f64,
}

/// What the figures are calculated with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Magnetics {
    /// The inductance of one turn in nanohenries from the data sheet of the core, 0 to calculate it from the
    /// permeability.
    pub inductance_factor: f64,
    /// The effective permeability of the core.
    pub permeability: f64,
    /// The length of the field lines in the core in millimetres.
    pub path_length: f64,
    /// The frequency in kilohertz.
    pub frequency: f64,
    /// The temperature of the copper in °C.
    pub temperature: f64,
    /// The resistivity of the copper at 20 °C in nanoohm metres.
    pub resistivity: f64,
    /// By how much of it the resistivity grows, in percent per °C.
    pub warming: f64,
}

/// A planar transformer.
#[derive(Debug, Clone, PartialEq)]
pub struct Transformer {
    /// The core.
    pub core: Core,
    /// The distance of the pillars along x and y in millimetres.
    pub pitch: [f64; 2],
    /// The wound pillars.
    pub pillar: Pillar,
    /// The outer pillars of [`Core::Single`].
    pub outer_pillar: Pillar,
    /// The ferrite of the core, `None` for a footprint without a model of it.
    pub ferrite: Option<Ferrite>,
    /// The thickness of the board in millimetres, copper included. Layers that all have a distance of their own
    /// ([`Layer::dielectric_below`]) make the board as thick as they are together.
    pub board_thickness: f64,
    /// What is between its copper layers.
    pub laminate: Laminate,
    /// The distance from a pillar to the edge of its opening in the board, in millimetres.
    pub pillar_gap: f64,
    /// The least distance from that edge to copper, in millimetres.
    pub copper_gap: f64,
    /// How the windings go around the pillars.
    pub pattern: Pattern,
    /// Whether the copper is as wide as there is room for.
    pub fill: bool,
    /// The layers.
    pub stack: Stack,
    /// The windings.
    pub windings: Vec<Winding>,
    /// The edge of the board.
    pub outline: Outline,
    /// The radius of its corners in millimetres.
    pub outline_radius: f64,
    /// The radius with which an outer lead turns to its via, in millimetres.
    pub lead_radius: f64,
    /// The diameter of the pads at the ends in millimetres, 0 for as wide as the track.
    pub pad_diameter: f64,
    /// The rules of the board.
    pub rules: Rules,
    /// For the figures.
    pub magnetics: Magnetics,
}

impl Transformer {
    /// How many pillars windings go around.
    pub(crate) const fn pillar_count(&self) -> usize {
        let (rows, columns) = self.core.grid();
        rows * columns
    }
}

impl Default for Transformer {
    fn default() -> Self {
        Self {
            core: Core::Matrix {
                rows: 2,
                columns: 2,
            },
            pitch: [10.0, 10.0],
            pillar: Pillar {
                width: 5.0,
                height: 5.0,
                radius: 2.5,
            },
            outer_pillar: Pillar {
                width: 2.5,
                height: 5.0,
                radius: 0.0,
            },
            ferrite: Some(Ferrite::default()),
            board_thickness: 1.6,
            laminate: LAMINATES[0],
            pillar_gap: 0.2,
            copper_gap: 0.3,
            pattern: Pattern::Spiral,
            fill: false,
            stack: Stack::Ratio {
                primary: 3,
                secondary: 1,
                layers: 4,
                order: Order::Interleaved,
            },
            windings: vec![
                Winding::new("P1", Role::Primary),
                Winding::new("S1", Role::Secondary),
            ],
            outline: Outline::None,
            outline_radius: 2.0,
            lead_radius: 0.25,
            pad_diameter: 0.0,
            rules: Rules {
                track_width: 0.25,
                clearance: 0.1,
                via_diameter: 0.6,
                via_drill: 0.3,
                grid: 0.01,
                copper_thickness: 35.0,
            },
            magnetics: Magnetics {
                inductance_factor: 0.0,
                permeability: 2000.0,
                path_length: 40.0,
                frequency: 100.0,
                temperature: 20.0,
                resistivity: copper_layout::COPPER_RESISTIVITY * 1e9,
                warming: 0.393,
            },
        }
    }
}
