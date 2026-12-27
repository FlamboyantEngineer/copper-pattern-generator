//! The transformer as a generator, for programs that build forms and tools from parameters.

use ecad_generate::{About, Generated, Generator, Parameter, Values};
use ecad_model::Diagnostic;
use ecad_model::board::Board;

use crate::transformer::{
    Core, Ferrite, LAMINATES, Layer, Order, Outline, Parts, Pattern, Role, Side, Stack,
    Transformer, Winding,
};

const CORE: &str = "Core";
const FERRITE: &str = "Ferrite";
const WINDINGS: &str = "Windings";
const LAYERS: &str = "Layers";
const RULES: &str = "Board rules";
const FIGURES: &str = "For the figures";

const SIDES: [(&str, &str); 4] = [
    ("top", "Top"),
    ("left", "Left"),
    ("bottom", "Bottom"),
    ("right", "Right"),
];

/// The windings of a planar transformer.
#[derive(Debug, Clone, Copy, Default)]
pub struct TransformerGenerator;

impl Generator for TransformerGenerator {
    fn about(&self) -> About {
        About {
            id: "planar-transformer",
            title: "Planar transformer",
            summary: "The windings of a transformer or coupled inductor in the layers of the board, around the pillars of an \
                      E or U core or of a matrix core. Spirals around each pillar or a serpentine past all of them, on 2 \
                      to 32 layers, with openings for the pillars. Every spiral and every serpentine layer is a coil with \
                      two pads, and the circuit joins them. The ferrite core is the 3D model.",
        }
    }

    fn parameters(&self) -> Vec<Parameter> {
        let default = Transformer::default();
        let mut out = core(&default);
        out.extend(ferrite());
        out.extend(windings(&default));
        out.extend(layers());
        out.extend(rules(&default));
        out.extend(magnetics(&default));
        out
    }

    fn generate(&self, values: &Values) -> Result<Generated, Vec<Diagnostic>> {
        Transformer::from_values(values).windings()
    }

    fn draft(&self, values: &Values) -> Option<Board> {
        Transformer::from_values(values).draft()
    }
}

fn length(id: &'static str, label: &'static str, default: f64) -> Parameter {
    Parameter::number(id, label, default, "mm").range(0.0, 1000.0)
}

fn core(default: &Transformer) -> Vec<Parameter> {
    let out = [
        Parameter::choice(
            "core",
            "Core",
            "matrix",
            &[
                ("single", "One wound pillar between two others (E)"),
                ("pair", "Two wound pillars (U)"),
                ("matrix", "Rows and columns of wound pillars"),
            ],
        ),
        Parameter::count("rows", "Rows", 2, [1, 20]).when("core", "matrix"),
        Parameter::count("columns", "Columns", 2, [1, 20]).when("core", "matrix"),
        length("pitch_x", "Pillar pitch, across", default.pitch[0])
            .help("From the middle of one pillar to the next."),
        length("pitch_y", "Pillar pitch, up", default.pitch[1]).when("core", "matrix"),
        length("pillar_width", "Pillar width", default.pillar.width),
        length("pillar_height", "Pillar height", default.pillar.height),
        length(
            "pillar_radius",
            "Pillar corner radius",
            default.pillar.radius,
        )
        .help("Half the width makes a square pillar round."),
        length(
            "outer_pillar_width",
            "Outer pillar width",
            default.outer_pillar.width,
        )
        .when("core", "single"),
        length(
            "outer_pillar_height",
            "Outer pillar height",
            default.outer_pillar.height,
        )
        .when("core", "single"),
        length(
            "outer_pillar_radius",
            "Outer pillar corner radius",
            default.outer_pillar.radius,
        )
        .when("core", "single"),
        length("pillar_gap", "Pillar to board", default.pillar_gap)
            .help("The room between a pillar and its opening in the board."),
        length("copper_gap", "Board opening to copper", default.copper_gap),
        Parameter::choice(
            "outline",
            "Board edge",
            "none",
            &[
                ("none", "None, part of a larger board"),
                ("fit", "Around the windings"),
                ("size", "Of a given size"),
            ],
        ),
        length("outline_width", "Board width", 30.0).when("outline", "size"),
        length("outline_height", "Board height", 30.0).when("outline", "size"),
        length(
            "outline_radius",
            "Board corner radius",
            default.outline_radius,
        )
        .advanced()
        .help("Of a board edge."),
    ];
    out.into_iter().map(|p| p.group(CORE)).collect()
}

fn ferrite() -> Vec<Parameter> {
    let default = Ferrite::default();
    let [plate_width, plate_height] = default.plate;
    let out = [
        length("pillar_length", "Distance of the plates", default.pillar_length)
            .help("The length of the pillars. The board is in the middle between the plates."),
        length("plate_thickness", "Plate thickness", default.plate_thickness),
        length("plate_width", "Plate width", plate_width).help("0 to end at the outer pillars."),
        length("plate_height", "Plate height", plate_height).help("0 to end at the outer pillars."),
        length("plate_radius", "Plate corner radius", default.plate_radius),
        Parameter::choice(
            "parts",
            "Parts",
            "halves",
            &[
                ("halves", "Two equal halves (E and E)"),
                ("plate", "Pillars below, a plate on top (E and I)"),
            ],
        ),
        length("air_gap", "Air gap", default.air_gap).help(
            "In the wound pillars, for the model only. The figures have it when the inductance factor or the permeability \
             does.",
        ),
    ];
    let shown = Parameter::flag("ferrite", "3D model of the core", true).help(
        "Two plates with the pillars between them, and a courtyard that keeps other parts away.",
    );
    let out = out.into_iter().map(|p| p.when("ferrite", true));
    let all = std::iter::once(shown).chain(out);
    all.map(|p| p.group(FERRITE)).collect()
}

fn windings(default: &Transformer) -> Vec<Parameter> {
    let rows = default.windings.iter().map(|winding| {
        Values::default()
            .with("name", winding.name.as_str())
            .with("role", role_id(winding.role))
            .with("connection", winding.connection.as_str())
    });
    let columns = vec![
        Parameter::text("name", "Name", "").help("Letters and digits, such as P1."),
        Parameter::text("label", "Label", "").help("What it is for, such as 5 V. For people only."),
        Parameter::choice(
            "role",
            "Side",
            "secondary",
            &[("primary", "Primary"), ("secondary", "Secondary")],
        ),
        Parameter::text("connection", "Coils joined", "series").help(
            "For the figures: series, parallel, or coils with + for series, | for parallel, ! for reversed and brackets, \
             such as (L1.1 + L3.1) | (L1.2 + L3.2). L1.2 is the coil of layer 1 around pillar 2, counted from the bottom \
             left, and L1 that of a serpentine or a single pillar.",
        ),
    ];
    let out = [
        Parameter::list("windings", "Windings", "winding", columns, [2, 12], rows.collect()),
        Parameter::choice(
            "pattern",
            "Pattern",
            "spiral",
            &[
                ("spiral", "Spirals"),
                ("stepped", "Spirals with a step per turn"),
                ("serpentine", "Serpentine"),
            ],
        )
        .help(
            "A spiral goes around one pillar. A serpentine goes half around each and needs a mirrored layer to complete \
             the turns.",
        ),
        Parameter::choice("step_side", "Side of the steps", "top", &SIDES).when("pattern", "stepped"),
        Parameter::flag("fill", "Fill the room with copper", default.fill)
            .help("Makes the copper as wide as the clearance allows, for less resistance."),
        length("pad_diameter", "Pad diameter", default.pad_diameter)
            .advanced()
            .help("Of the pads at the ends, 0 for as wide as the track. Filled copper has pads as wide as the track."),
        length("lead_radius", "Lead radius", default.lead_radius)
            .advanced()
            .help("With which an outer lead turns to its via."),
    ];
    out.into_iter().map(|p| p.group(WINDINGS)).collect()
}

fn layers() -> Vec<Parameter> {
    let optional = |id, label, unit| {
        Parameter::number(id, label, 0.0, unit)
            .range(0.0, 1000.0)
            .advanced()
            .help("0 for that of the board rules.")
    };
    let mut via_sides = vec![("none", "None")];
    via_sides.extend(SIDES);
    let columns = vec![
        Parameter::text("winding", "Winding", "").help("Its name, or nothing for a layer without one."),
        Parameter::count("turns", "Turns", 1, [1, 200])
            .help("Of each spiral, or the parallel conductors of a serpentine."),
        Parameter::flag("mirror_x", "Mirrored left to right", false)
            .help("Turns the direction of the current around the pillars. With both mirrors it stays."),
        Parameter::flag("mirror_y", "Mirrored top to bottom", false),
        Parameter::choice("via_side", "Vias at the ends", "none", &via_sides).help(
            "The side of the pillar where vias take both ends of a spiral through the board. Each layer needs another side.",
        ),
        optional("track_width", "Track width", "mm"),
        optional("clearance", "Clearance", "mm"),
        optional("copper_thickness", "Copper thickness", "µm"),
        optional("dielectric_below", "Distance to the next layer", "mm").help(
            "To the copper below, 0 for an equal share of what the board has left. When all have one, they make the \
             thickness of the board. The last layer has none.",
        ),
    ];
    let row = |winding: &str, mirrored: bool| {
        Values::default()
            .with("winding", winding)
            .with("mirror_x", mirrored)
            .with("mirror_y", mirrored)
    };
    let rows = vec![
        row("P1", false),
        row("S1", false),
        row("P1", true),
        row("S1", true),
    ];
    let ratio = |p: Parameter| p.when("stack", "ratio");
    let out = [
        Parameter::choice(
            "stack",
            "Layers",
            "ratio",
            &[("ratio", "From the turns ratio"), ("list", "One by one")],
        ),
        ratio(
            Parameter::count("primary_turns", "Primary layers", 3, [1, 31])
                .help("With one turn each, or half a turn of a serpentine."),
        ),
        ratio(Parameter::count("secondary_turns", "Secondary layers", 1, [1, 31])),
        ratio(
            Parameter::count("layer_count", "Copper layers", 4, [2, 32])
                .help("The ones without a winding are in the middle."),
        ),
        ratio(
            Parameter::choice(
                "order",
                "Order",
                "interleaved",
                &[
                    ("interleaved", "Interleaved"),
                    ("separate", "Separate"),
                    ("field-balanced", "Interleaved with wide outer layers"),
                ],
            )
            .help(
                "Interleaved windings have less leakage inductance and less loss at high frequencies. Separate ones have \
                 less capacitance between them.",
            ),
        ),
        Parameter::list("layers", "Layers from the top", "layer", columns, [2, 32], rows)
            .when("stack", "list"),
    ];
    out.into_iter().map(|p| p.group(LAYERS)).collect()
}

fn rules(default: &Transformer) -> Vec<Parameter> {
    let rules = default.rules;
    let out = [
        length(
            "board_thickness",
            "Board thickness",
            default.board_thickness,
        )
        .help("With all copper, without the solder mask."),
        Parameter::choice(
            "laminate",
            "Laminate",
            LAMINATES[0].name,
            &LAMINATES.map(|l| (l.name, l.name)),
        )
        .advanced()
        .help("For the list of layers. No figure depends on it."),
        length("track_width", "Track width", rules.track_width),
        length("clearance", "Clearance", rules.clearance),
        length("via_diameter", "Via diameter", rules.via_diameter),
        length("via_drill", "Via drill", rules.via_drill),
        Parameter::number(
            "copper_thickness",
            "Copper thickness",
            rules.copper_thickness,
            "µm",
        )
        .range(1.0, 1000.0),
        length("grid", "Grid", rules.grid)
            .advanced()
            .help("Corners of the tracks are on it. A coarse one makes uneven curves."),
    ];
    out.into_iter().map(|p| p.group(RULES)).collect()
}

fn magnetics(default: &Transformer) -> Vec<Parameter> {
    let magnetics = default.magnetics;
    let out = [
        Parameter::number("frequency", "Frequency", magnetics.frequency, "kHz").range(0.001, 10_000.0),
        Parameter::number("temperature", "Copper temperature", magnetics.temperature, "°C")
            .range(-100.0, 300.0),
        Parameter::number("resistivity", "Copper resistivity", magnetics.resistivity, "nΩ m")
            .range(0.1, 10_000.0)
            .advanced()
            .help("At 20 °C."),
        Parameter::number("warming", "Resistance per °C", magnetics.warming, "%")
            .range(0.0, 10.0)
            .advanced()
            .help("By how much the resistance grows with each °C above 20 °C."),
        Parameter::number(
            "inductance_factor",
            "Inductance factor",
            magnetics.inductance_factor,
            "nH",
        )
        .range(0.0, 10_000.0)
        .help(
            "The inductance of one turn from the data sheet of the core, also named AL. 0 calculates it from the \
             permeability.",
        ),
        Parameter::number("permeability", "Permeability", magnetics.permeability, "")
            .range(1.0, 10_000.0)
            .advanced()
            .help("Without an inductance factor: that of the core with its gaps."),
        length("magnetic_length", "Length of the field lines", magnetics.path_length)
            .advanced()
            .help("Without an inductance factor: once around the core."),
    ];
    out.into_iter().map(|p| p.group(FIGURES)).collect()
}

const fn role_id(role: Role) -> &'static str {
    match role {
        Role::Primary => "primary",
        Role::Secondary => "secondary",
    }
}

fn side(id: Option<&str>) -> Option<Side> {
    match id? {
        "top" => Some(Side::Top),
        "left" => Some(Side::Left),
        "bottom" => Some(Side::Bottom),
        "right" => Some(Side::Right),
        _ => None,
    }
}

fn count(values: &Values, id: &str, mut default: u32) -> u32 {
    values.read_count(id, &mut default);
    default
}

fn number(values: &Values, id: &str, mut default: f64) -> f64 {
    values.read_number(id, &mut default);
    default
}

impl Transformer {
    /// The transformer of the values for [`TransformerGenerator`]. What is not among them has its default.
    pub fn from_values(values: &Values) -> Self {
        let mut out = Self::default();
        let [pitch_x, pitch_y] = &mut out.pitch;
        let rules = &mut out.rules;
        let magnetics = &mut out.magnetics;
        for (id, into) in [
            ("pitch_x", pitch_x),
            ("pitch_y", pitch_y),
            ("pillar_width", &mut out.pillar.width),
            ("pillar_height", &mut out.pillar.height),
            ("pillar_radius", &mut out.pillar.radius),
            ("outer_pillar_width", &mut out.outer_pillar.width),
            ("outer_pillar_height", &mut out.outer_pillar.height),
            ("outer_pillar_radius", &mut out.outer_pillar.radius),
            ("board_thickness", &mut out.board_thickness),
            ("pillar_gap", &mut out.pillar_gap),
            ("copper_gap", &mut out.copper_gap),
            ("outline_radius", &mut out.outline_radius),
            ("lead_radius", &mut out.lead_radius),
            ("pad_diameter", &mut out.pad_diameter),
            ("track_width", &mut rules.track_width),
            ("clearance", &mut rules.clearance),
            ("via_diameter", &mut rules.via_diameter),
            ("via_drill", &mut rules.via_drill),
            ("copper_thickness", &mut rules.copper_thickness),
            ("grid", &mut rules.grid),
            ("frequency", &mut magnetics.frequency),
            ("temperature", &mut magnetics.temperature),
            ("resistivity", &mut magnetics.resistivity),
            ("warming", &mut magnetics.warming),
            ("inductance_factor", &mut magnetics.inductance_factor),
            ("permeability", &mut magnetics.permeability),
            ("magnetic_length", &mut magnetics.path_length),
        ] {
            values.read_number(id, into);
        }
        values.read_flag("fill", &mut out.fill);
        let laminate = LAMINATES.into_iter();
        let mut laminate = laminate.filter(|l| Some(l.name) == values.text("laminate"));
        out.laminate = laminate.next().unwrap_or(out.laminate);
        out.core = match values.text("core") {
            Some("single") => Core::Single,
            Some("pair") => Core::Pair,
            _ => Core::Matrix {
                rows: count(values, "rows", 2),
                columns: count(values, "columns", 2),
            },
        };
        let mut shown = true;
        values.read_flag("ferrite", &mut shown);
        out.ferrite = shown.then(|| Ferrite::from_values(values));
        out.outline = match values.text("outline") {
            Some("fit") => Outline::Fit,
            Some("size") => Outline::Size {
                width: number(values, "outline_width", 30.0),
                height: number(values, "outline_height", 30.0),
            },
            _ => Outline::None,
        };
        out.pattern = match values.text("pattern") {
            Some("stepped") => {
                Pattern::SteppedSpiral(side(values.text("step_side")).unwrap_or(Side::Top))
            }
            Some("serpentine") => Pattern::Serpentine,
            _ => Pattern::Spiral,
        };
        let windings = values.rows("windings");
        if !windings.is_empty() {
            out.windings = windings.iter().map(winding).collect();
        }
        out.stack = if values.text("stack") == Some("list") {
            Stack::Layers(values.rows("layers").iter().map(layer).collect())
        } else {
            Stack::Ratio {
                primary: count(values, "primary_turns", 3),
                secondary: count(values, "secondary_turns", 1),
                layers: count(values, "layer_count", 4),
                order: match values.text("order") {
                    Some("separate") => Order::Separate,
                    Some("field-balanced") => Order::FieldBalanced,
                    _ => Order::Interleaved,
                },
            }
        };
        out
    }
}

impl Ferrite {
    fn from_values(values: &Values) -> Self {
        let mut out = Self::default();
        let [plate_width, plate_height] = &mut out.plate;
        for (id, into) in [
            ("plate_width", plate_width),
            ("plate_height", plate_height),
            ("plate_radius", &mut out.plate_radius),
            ("plate_thickness", &mut out.plate_thickness),
            ("pillar_length", &mut out.pillar_length),
            ("air_gap", &mut out.air_gap),
        ] {
            values.read_number(id, into);
        }
        if values.text("parts") == Some("plate") {
            out.parts = Parts::Plate;
        }
        out
    }
}

fn winding(values: &Values) -> Winding {
    let role = match values.text("role") {
        Some("primary") => Role::Primary,
        _ => Role::Secondary,
    };
    let mut out = Winding::new(values.text("name").unwrap_or_default().trim(), role);
    values.read_text("connection", &mut out.connection);
    let label = values.text("label").unwrap_or_default().trim();
    label.clone_into(&mut out.label);
    out
}

fn layer(values: &Values) -> Layer {
    let mut out = Layer {
        turns: count(values, "turns", 1),
        via_side: side(values.text("via_side")),
        ..Layer::default()
    };
    let name = values.text("winding").unwrap_or_default().trim();
    out.winding = (!name.is_empty()).then(|| name.to_owned());
    values.read_flag("mirror_x", &mut out.mirror_x);
    values.read_flag("mirror_y", &mut out.mirror_y);
    let own = |id: &str| Some(number(values, id, 0.0)).filter(|v| *v > 0.0);
    out.track_width = own("track_width");
    out.clearance = own("clearance");
    out.copper_thickness = own("copper_thickness");
    out.dielectric_below = own("dielectric_below");
    out
}
