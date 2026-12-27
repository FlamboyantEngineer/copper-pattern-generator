//! The coils and the target as generators, for programs that build forms and tools from parameters.

use ecad_generate::{About, Generated, Generator, Parameter, Values};
use ecad_model::Diagnostic;
use ecad_model::board::Board;

use crate::{Centerline, Rules, Sensor, Target, TargetForm};

const COILS: &str = "Coils";
const SHAPE: &str = "Receiver shape";
const EXCITATION: &str = "Excitation";
const RULES: &str = "Board rules";
const TARGET: &str = "Target";

/// The coils of an inductive position sensor.
#[derive(Debug, Clone, Copy, Default)]
pub struct CoilGenerator;

/// The target that turns over them.
#[derive(Debug, Clone, Copy, Default)]
pub struct TargetGenerator;

/// What the coils and their target have in common.
fn common(inner: f64, outer: f64, period: f64, start: f64) -> [Parameter; 4] {
    [
        Parameter::number("inner_diameter", "Inner diameter", inner, "mm")
            .range(0.1, 1000.0)
            .group(COILS)
            .help("Where the receiver coils begin."),
        Parameter::number("outer_diameter", "Outer diameter", outer, "mm")
            .range(0.1, 1000.0)
            .group(COILS)
            .help("Where the receiver coils end. The excitation coil is around them."),
        Parameter::number("period", "Electrical period", period, "°")
            .range(1.0, 360.0)
            .group(COILS)
            .help(
                "The angle after which the signals repeat: 360° divided by a whole number, such as the pole pairs of a \
                 motor.",
            ),
        Parameter::number("arc_start", "Start angle", start, "°")
            .range(-360.0, 360.0)
            .group(COILS)
            .help("Where the coils begin, clockwise from the right."),
    ]
}

impl Generator for CoilGenerator {
    fn about(&self) -> About {
        About {
            id: "position-sensor-coil",
            title: "Position sensor coils",
            summary: "The receiver and excitation coils of an inductive rotary position sensor, as a full turn or an arc. \
                      Two or three receiver coils of one or more windings on two copper layers.",
        }
    }

    fn parameters(&self) -> Vec<Parameter> {
        let default = Sensor::default();
        let [inner, outer, period, start] = common(
            default.inner_diameter,
            default.outer_diameter,
            default.period,
            default.arc_start,
        );
        let mut out = vec![
            inner,
            outer,
            period,
            Parameter::number("arc", "Arc", default.arc, "°")
                .range(1.0, 360.0)
                .group(COILS)
                .help(
                    "The angle the coils cover, 360° for a full turn. It snaps to whole periods.",
                ),
            start,
            Parameter::choice(
                "phases",
                "Receiver coils",
                "2",
                &[("2", "Sine and cosine"), ("3", "Three phases")],
            )
            .group(COILS)
            .help("What the receiver chip needs."),
            Parameter::count(
                "windings",
                "Windings per receiver coil",
                default.windings,
                [1, 12],
            )
            .group(COILS)
            .help(
                "In series. More give a larger signal with fewer harmonics, and more resistance and vias. A turn needs about \
                 two periods more than windings for two receiver coils, and more than twice as many for three.",
            ),
        ];
        out.extend(shape(&default));
        out.extend(excitation(&default));
        out.extend(rules(&default));
        out
    }

    fn generate(&self, values: &Values) -> Result<Generated, Vec<Diagnostic>> {
        Sensor::from_values(values).coils()
    }

    fn draft(&self, values: &Values) -> Option<Board> {
        Sensor::from_values(values).draft()
    }
}

fn shape(default: &Sensor) -> [Parameter; 6] {
    let slope_help = "How far the edge slopes. Keep both the same, or the signal has an offset.";
    [
        Parameter::choice(
            "shape",
            "Shape",
            "cosine",
            &[
                ("cosine", "Cosine"),
                ("modified-cosine", "Modified cosine"),
                ("triangle", "Triangle"),
                ("modified-rectangle", "Modified rectangle"),
            ],
        )
        .group(SHAPE)
        .help(
            "A cosine has the least error with one winding, a modified cosine with several. A rectangle has the largest \
             signal.",
        ),
        Parameter::number("sharpness", "Sharpness", 0.2, "")
            .range(0.0, 0.99)
            .group(SHAPE)
            .when("shape", "modified-cosine")
            .help("0 is a cosine, and near 1 it is a triangle."),
        Parameter::number("inner_slope", "Inner slope", 0.3, "")
            .range(0.01, 1.0)
            .group(SHAPE)
            .when("shape", "modified-rectangle")
            .help(slope_help),
        Parameter::number("outer_slope", "Outer slope", 0.3, "")
            .range(0.01, 1.0)
            .group(SHAPE)
            .when("shape", "modified-rectangle")
            .help(slope_help),
        Parameter::flag("reversal_points", "Reversal points", default.reversal_points)
            .group(SHAPE)
            .advanced()
            .help("Turns the direction of each winding once, so that its ends are next to each other."),
        Parameter::count(
            "points_per_period",
            "Points per period",
            default.points_per_period,
            [8, 2000],
        )
        .group(SHAPE)
        .advanced()
        .help("The straight pieces a period is drawn with."),
    ]
}

fn excitation(default: &Sensor) -> Vec<Parameter> {
    let shown = Parameter::flag("excitation", "Excitation coil", default.excitation)
        .group(EXCITATION)
        .help(
            "Off for the receiver coils alone, when the coil that is driven is a part of its own.",
        );
    let coil = [
        Parameter::count(
            "excitation_turns",
            "Turns per layer",
            default.excitation_turns,
            [1, 100],
        )
        .group(EXCITATION)
        .help("Many chips need 1 to 2 µH. With less their driver has to give more current."),
        Parameter::flag(
            "excitation_two_layers",
            "On both layers",
            default.excitation_two_layers,
        )
        .group(EXCITATION)
        .help("Twice the turns and nearly four times the inductance in the same width."),
        Parameter::flag(
            "excitation_center_tap",
            "Centre tap",
            default.excitation_center_tap,
        )
        .group(EXCITATION)
        .help("Brings out the middle, for drivers that feed the coil there."),
        Parameter::number(
            "excitation_gap",
            "Gap to the receiver coils",
            default.excitation_gap,
            "mm",
        )
        .range(0.0, 50.0)
        .group(EXCITATION),
        Parameter::number(
            "excitation_corner_radius",
            "Corner radius",
            default.excitation_corner_radius,
            "mm",
        )
        .range(0.0, 50.0)
        .group(EXCITATION)
        .advanced()
        .help("Of the innermost turn when the coils are no full turn."),
        Parameter::number(
            "excitation_frequency",
            "Frequency",
            default.excitation_frequency,
            "MHz",
        )
        .range(0.01, 100.0)
        .group(EXCITATION)
        .help("For the size of the capacitors only. Take the one of the chip."),
    ];
    let coil = coil.into_iter().map(|p| p.when("excitation", true));
    std::iter::once(shown).chain(coil).collect()
}

fn rules(default: &Sensor) -> [Parameter; 8] {
    let rules = default.rules;
    [
        Parameter::number("trace_width", "Track width", rules.trace_width, "mm")
            .range(0.02, 10.0)
            .group(RULES),
        Parameter::number("clearance", "Clearance", rules.clearance, "mm")
            .range(0.02, 10.0)
            .group(RULES),
        Parameter::number("via_drill", "Via drill", rules.via_drill, "mm")
            .range(0.05, 5.0)
            .group(RULES),
        Parameter::number("via_diameter", "Via diameter", rules.via_diameter, "mm")
            .range(0.1, 10.0)
            .group(RULES),
        Parameter::number("hole_clearance", "Hole to copper", rules.hole_clearance, "mm")
            .range(0.01, 10.0)
            .group(RULES)
            .advanced()
            .help("The least distance from a hole to copper of another net. It matters for vias with a thin ring."),
        Parameter::count("copper_layers", "Copper layers of the board", default.copper_layers, [2, 32])
            .group(RULES)
            .advanced()
            .help("The coils are on the two outer ones."),
        Parameter::number("copper_thickness", "Copper thickness", default.copper_thickness, "µm")
            .range(1.0, 1000.0)
            .group(RULES)
            .advanced()
            .help("For the resistance."),
        Parameter::number("board_thickness", "Board thickness", default.board_thickness, "mm")
            .range(0.05, 10.0)
            .group(RULES)
            .advanced()
            .help("For the inductance of two layers. A thin board also lets less of the excitation into the receiver coils."),
    ]
}

impl Sensor {
    /// The sensor of the values for [`CoilGenerator`]. What is not among them has its default.
    pub fn from_values(values: &Values) -> Self {
        let mut out = Self::default();
        let Rules {
            trace_width,
            clearance,
            via_drill,
            via_diameter,
            hole_clearance,
        } = &mut out.rules;
        for (id, into) in [
            ("inner_diameter", &mut out.inner_diameter),
            ("outer_diameter", &mut out.outer_diameter),
            ("period", &mut out.period),
            ("arc", &mut out.arc),
            ("arc_start", &mut out.arc_start),
            ("excitation_gap", &mut out.excitation_gap),
            (
                "excitation_corner_radius",
                &mut out.excitation_corner_radius,
            ),
            ("excitation_frequency", &mut out.excitation_frequency),
            ("trace_width", trace_width),
            ("clearance", clearance),
            ("via_drill", via_drill),
            ("via_diameter", via_diameter),
            ("hole_clearance", hole_clearance),
            ("copper_thickness", &mut out.copper_thickness),
            ("board_thickness", &mut out.board_thickness),
        ] {
            values.read_number(id, into);
        }
        for (id, into) in [
            ("windings", &mut out.windings),
            ("points_per_period", &mut out.points_per_period),
            ("excitation_turns", &mut out.excitation_turns),
            ("copper_layers", &mut out.copper_layers),
        ] {
            values.read_count(id, into);
        }
        for (id, into) in [
            ("reversal_points", &mut out.reversal_points),
            ("excitation", &mut out.excitation),
            ("excitation_two_layers", &mut out.excitation_two_layers),
            ("excitation_center_tap", &mut out.excitation_center_tap),
        ] {
            values.read_flag(id, into);
        }
        if values.text("phases") == Some("3") {
            out.phases = 3;
        }
        out.centerline = match values.text("shape") {
            Some("modified-cosine") => {
                let mut sharpness = 0.2;
                values.read_number("sharpness", &mut sharpness);
                Centerline::ModifiedCosine { sharpness }
            }
            Some("triangle") => Centerline::Triangle,
            Some("modified-rectangle") => {
                let (mut inner_slope, mut outer_slope) = (0.3, 0.3);
                values.read_number("inner_slope", &mut inner_slope);
                values.read_number("outer_slope", &mut outer_slope);
                Centerline::ModifiedRectangle {
                    inner_slope,
                    outer_slope,
                }
            }
            _ => Centerline::Cosine,
        };
        out
    }
}

impl Generator for TargetGenerator {
    fn about(&self) -> About {
        About {
            id: "position-sensor-target",
            title: "Position sensor target",
            summary: "The metal petals that turn over the coils of an inductive position sensor, as copper on a round board \
                      or as an outline to cut. Give it the diameters and the period of the coils.",
        }
    }

    fn parameters(&self) -> Vec<Parameter> {
        let default = Target::default();
        let mut out: Vec<_> = common(
            default.inner_diameter,
            default.outer_diameter,
            default.period,
            default.arc_start,
        )
        .into();
        out.extend([
            Parameter::choice(
                "form",
                "Made as",
                "board",
                &[("board", "Copper on a board"), ("cut", "Cut from metal")],
            )
            .group(TARGET),
            Parameter::number("coverage", "Coverage", default.coverage, "")
                .range(0.01, 0.99)
                .group(TARGET)
                .help("The part of each period that is metal. A half gives a clean sine."),
            Parameter::number("margin", "Overlap", default.margin, "mm")
                .range(0.0, 50.0)
                .group(TARGET)
                .help("How far the metal reaches past the receiver coils on both sides."),
            Parameter::number("hub_diameter", "Hub diameter", default.hub_diameter, "mm")
                .range(0.0, 1000.0)
                .group(TARGET)
                .help("A disc that joins the petals, 0 for separate ones."),
            Parameter::number(
                "bore_diameter",
                "Bore diameter",
                default.bore_diameter,
                "mm",
            )
            .range(0.0, 1000.0)
            .group(TARGET)
            .help("The hole for the shaft, 0 for none."),
            Parameter::number(
                "edge_margin",
                "Board edge to copper",
                default.edge_margin,
                "mm",
            )
            .range(0.0, 50.0)
            .group(TARGET),
        ]);
        out
    }

    fn generate(&self, values: &Values) -> Result<Generated, Vec<Diagnostic>> {
        Target::from_values(values).part()
    }
}

impl Target {
    /// The target of the values for [`TargetGenerator`]. What is not among them has its default.
    pub fn from_values(values: &Values) -> Self {
        let mut out = Self::default();
        for (id, into) in [
            ("inner_diameter", &mut out.inner_diameter),
            ("outer_diameter", &mut out.outer_diameter),
            ("period", &mut out.period),
            ("arc_start", &mut out.arc_start),
            ("coverage", &mut out.coverage),
            ("margin", &mut out.margin),
            ("edge_margin", &mut out.edge_margin),
            ("hub_diameter", &mut out.hub_diameter),
            ("bore_diameter", &mut out.bore_diameter),
        ] {
            values.read_number(id, into);
        }
        if values.text("form") == Some("cut") {
            out.form = TargetForm::Cut;
        }
        out
    }
}
