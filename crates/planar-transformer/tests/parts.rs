//! The windings as footprints: pads, nets, vias, what is refused, and both file formats.

use std::collections::BTreeSet;

use altium_tools::write::{LibraryOptions, pcblib};
use ecad_generate::{Generated, Values, run};
use ecad_model::board::PadKind;
use ecad_model::geometry::Shape;
use ecad_model::layer::Layer as CopperLayer;
use kicad_tools::write::{FootprintOptions, footprint};
use planar_transformer::{
    Core, Layer, Order, Outline, Pattern, Role, Side, Stack, Transformer, TransformerGenerator,
    Winding,
};

fn layer(winding: &str, turns: u32) -> Layer {
    Layer {
        winding: Some(winding.to_owned()),
        turns,
        ..Layer::default()
    }
}

/// Four layers with vias on the four sides.
fn with_vias() -> Transformer {
    let sides = [Side::Top, Side::Left, Side::Bottom, Side::Right];
    let layers = ["P1", "S1", "P1", "S1"]
        .iter()
        .zip(sides)
        .map(|(name, side)| Layer {
            via_side: Some(side),
            ..layer(name, 3)
        });
    Transformer {
        pitch: [16.0, 16.0],
        stack: Stack::Layers(layers.collect()),
        ..Transformer::default()
    }
}

fn serpentine(rows: u32, columns: u32) -> Transformer {
    Transformer {
        core: Core::Matrix { rows, columns },
        pattern: Pattern::Serpentine,
        stack: Stack::Ratio {
            primary: 2,
            secondary: 2,
            layers: 4,
            order: Order::Interleaved,
        },
        ..Transformer::default()
    }
}

fn codes(of: &Transformer) -> Vec<String> {
    let problems = of.windings().unwrap_err();
    problems.into_iter().map(|d| d.code).collect()
}

fn notes(made: &Generated) -> Vec<&str> {
    made.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

fn figure(made: &Generated, id: &str) -> f64 {
    made.figures.iter().find(|f| f.id == id).unwrap().value
}

/// CP-TRA-6.1, CP-TRA-1.3
#[test]
fn every_spiral_is_a_coil_with_two_pads() {
    let made = Transformer::default().windings().unwrap();
    // Four layers with a turn around each of four pillars.
    assert_eq!(made.terminals.len(), 32);
    assert_eq!(made.terminals[0].pad, "P1-L1.1A");
    assert_eq!(made.terminals[0].winding, "P1-L1.1");
    assert_eq!(made.board.components[0].net_ties.len(), 16);
    assert_eq!(made.board.cutouts.len(), 4);
    assert_eq!(made.board.outlines.len(), 0);
    assert_eq!(made.board.copper_layer_count, 4);
    let nets: BTreeSet<_> = made.board.pads.iter().map(|p| p.net).collect();
    assert_eq!(nets.len(), 32);
    assert_eq!(notes(&made), ["transformer.inner-pads"]);
}

/// CP-TRA-1.3
#[test]
fn an_e_core_has_openings_for_its_outer_pillars() {
    let of = Transformer {
        core: Core::Single,
        ..Transformer::default()
    };
    let made = of.windings().unwrap();
    assert_eq!(made.board.cutouts.len(), 3);
    assert_eq!(made.terminals[0].pad, "P1-L1A");
}

/// CP-TRA-2.2, CP-TRA-2.3
#[test]
fn a_ratio_makes_the_stack() {
    let order = |order, layers| {
        let stack = Stack::Ratio {
            primary: 3,
            secondary: 1,
            layers,
            order,
        };
        let of = Transformer {
            stack,
            ..Transformer::default()
        };
        of.windings()
    };
    let sequence = |made: &Generated| -> Vec<String> {
        let first = made
            .terminals
            .iter()
            .filter(|t| t.winding.ends_with(".1") && t.pad.ends_with('A'));
        let mut pads: Vec<_> = first.map(|t| t.pad.clone()).collect();
        pads.sort_by_key(|pad| pad.split("-L").nth(1).map(str::to_owned));
        pads.iter().map(|pad| pad[..5].to_owned()).collect()
    };
    let made = order(Order::Interleaved, 5).unwrap();
    assert_eq!(sequence(&made), ["P1-L1", "S1-L2", "P1-L4", "P1-L5"]);
    assert!(notes(&made).contains(&"transformer.bare-layer"));
    let made = order(Order::Separate, 4).unwrap();
    assert_eq!(sequence(&made), ["P1-L1", "P1-L2", "P1-L3", "S1-L4"]);
    let made = order(Order::FieldBalanced, 4).unwrap();
    let width = |layer| {
        made.board
            .tracks
            .iter()
            .find(|t| t.layer == layer)
            .unwrap()
            .width
    };
    assert_eq!(
        width(CopperLayer::TOP_COPPER),
        2 * width(CopperLayer::Copper(1))
    );
    let few = order(Order::Interleaved, 3).unwrap_err();
    assert_eq!(few[0].code, "transformer.layers");
}

/// CP-TRA-3.4, CP-TRA-3.5
#[test]
fn vias_go_through_the_board_without_a_short() {
    for pattern in [Pattern::Spiral, Pattern::SteppedSpiral(Side::Top)] {
        for fill in [false, true] {
            let of = Transformer {
                pattern,
                fill,
                ..with_vias()
            };
            let made = of.windings().unwrap();
            let pads = &made.board.pads;
            assert!(
                pads.iter()
                    .all(|p| p.kind == PadKind::ThroughHole && p.drill.is_some())
            );
            assert_eq!(pads.len(), 32);
            // The outer vias of all layers are equally far out, beyond the turns of every layer.
            assert!(!notes(&made).contains(&"transformer.inner-pads"));
        }
    }
    let mut of = with_vias();
    if let Stack::Layers(layers) = &mut of.stack {
        layers[2].via_side = Some(Side::Top);
    }
    assert_eq!(codes(&of), ["transformer.via-side"]);
}

/// CP-TRA-4.3: with a second layer the serpentine goes around every pillar once, whatever the rows and columns.
#[test]
fn two_serpentine_layers_complete_the_turns() {
    for (rows, columns) in [(1, 2), (2, 2), (2, 3), (4, 2), (1, 4)] {
        let made = serpentine(rows, columns).windings().unwrap();
        let turns = figure(&made, "p1_turns");
        let pillars = f64::from(rows * columns);
        assert!((turns - pillars).abs() < 1e-9, "{rows}x{columns}: {turns}");
        assert!(
            !notes(&made).contains(&"transformer.uneven-turns"),
            "{rows}x{columns}"
        );
    }
}

/// CP-TRA-4.2, CP-TRA-6.2
#[test]
fn layers_that_undo_each_other_are_told() {
    let mut of = serpentine(1, 2);
    let second = |name: &str| Layer {
        mirror_y: true,
        ..layer(name, 1)
    };
    of.stack = Stack::Layers(vec![
        layer("P1", 1),
        layer("S1", 1),
        second("S1"),
        second("P1"),
    ]);
    let made = of.windings().unwrap();
    assert!(notes(&made).contains(&"transformer.no-turns"));
    of.stack = Stack::Layers(vec![layer("P1", 1), layer("S1", 1)]);
    of.core = Core::Matrix {
        rows: 2,
        columns: 2,
    };
    assert!(notes(&of.windings().unwrap()).contains(&"transformer.uneven-turns"));
}

/// CP-TRA-5.2: filled copper has less resistance than a track, with and without vias.
#[test]
fn filled_copper_carries_more() {
    let single = Transformer {
        core: Core::Single,
        ..Transformer::default()
    };
    for of in [single, serpentine(2, 2)] {
        let filled = Transformer {
            fill: true,
            ..of.clone()
        };
        let (thin, wide) = (of.windings().unwrap(), filled.windings().unwrap());
        let resistance = |made: &Generated| figure(made, "p1_resistance");
        assert!(resistance(&wide) < 0.7 * resistance(&thin));
        let areas = wide.board.graphics.iter();
        let areas = areas.filter(|g| matches!(g.shape, Shape::Polygon(_)) && g.net.is_some());
        assert_eq!(areas.count() * 2, wide.terminals.len());
    }
}

/// CP-TRA-6.2, CP-TRA-6.3
#[test]
fn a_connection_joins_the_coils() {
    let joined = |text: &str| {
        let mut of = Transformer {
            core: Core::Single,
            stack: Stack::Layers(vec![
                layer("P1", 2),
                layer("S1", 1),
                layer("P1", 2),
                layer("P1", 4),
            ]),
            ..Transformer::default()
        };
        of.windings[0].connection = text.to_owned();
        of.windings()
    };
    let turns = |text: &str| figure(&joined(text).unwrap(), "p1_turns");
    assert!((turns("series") - 8.0).abs() < 1e-9);
    assert!((turns("(L1 | L3) + L4") - 6.0).abs() < 1e-9);
    assert!((turns("(l1 + l3) | l4") - 4.0).abs() < 1e-9);
    assert!((turns("L1 + L3 + !L4")).abs() < 1e-9);
    let half = figure(&joined("(L1 | L3) + L4").unwrap(), "p1_resistance");
    assert!(half < figure(&joined("series").unwrap(), "p1_resistance"));
    let refused = |text: &str| joined(text).unwrap_err()[0].code.clone();
    assert_eq!(refused("parallel"), "transformer.parallel-coils");
    for text in [
        "L1",
        "L1 + L3 + L4 + L1",
        "L1 + L3 + L9",
        "(L1 + L3 + L4",
        "L1 + L3 + L4)",
        "+",
    ] {
        assert_eq!(refused(text), "transformer.connection", "{text}");
    }
    let deep = format!("{}L1", "(".repeat(100_000));
    assert_eq!(refused(&deep), "transformer.connection");
}

/// CP-TRA-7.1
#[test]
fn more_than_two_windings_have_ratios_to_the_first() {
    let of = Transformer {
        windings: vec![
            Winding::new("P1", Role::Primary),
            Winding::new("S1", Role::Secondary),
            Winding::new("AUX", Role::Secondary),
        ],
        stack: Stack::Layers(vec![layer("P1", 6), layer("S1", 2), layer("AUX", 1)]),
        core: Core::Single,
        ..Transformer::default()
    };
    let made = of.windings().unwrap();
    assert!((figure(&made, "s1_ratio") - 3.0).abs() < 1e-9);
    assert!((figure(&made, "aux_ratio") - 6.0).abs() < 1e-9);
}

/// CP-TRA-1.1, CP-TRA-1.2, CP-TRA-2.1, CP-TRA-3.3, CP-TRA-4.1
#[test]
fn values_that_make_no_transformer_are_refused() {
    let refused = |id: &str, value: f64| {
        let problems = run(&TransformerGenerator, &Values::default().with(id, value)).unwrap_err();
        assert!(problems.iter().all(|d| !d.items.is_empty()), "{id}");
        problems[0].code.clone()
    };
    assert_eq!(refused("pitch_x", 0.0), "transformer.size");
    assert_eq!(refused("pitch_x", 5.0), "transformer.pillars");
    assert_eq!(refused("via_drill", 0.7), "transformer.via-ring");
    assert_eq!(refused("track_width", 4.0), "transformer.too-many-turns");
    let mut of = Transformer::default();
    of.pitch[0] = f64::NAN;
    assert_eq!(codes(&of), ["transformer.size"]);
    let mut of = Transformer::default();
    of.windings[1].name = "p1".to_owned();
    assert_eq!(codes(&of), ["transformer.winding"]);
    let mut of = Transformer {
        stack: Stack::Layers(vec![layer("P1", 1), layer("X", 1)]),
        ..Transformer::default()
    };
    assert_eq!(codes(&of), ["transformer.winding"]);
    of.stack = Stack::Layers(vec![layer("P1", 9), layer("S1", 1)]);
    assert_eq!(codes(&of), ["transformer.too-many-turns"]);
    let mut of = serpentine(2, 2);
    of.pitch[1] = 12.0;
    assert_eq!(codes(&of), ["transformer.uneven-pitch"]);
}

/// CP-TRA-6.4: pads that are too wide touch the next turn.
#[test]
fn copper_that_touches_is_refused() {
    let of = Transformer {
        pad_diameter: 1.5,
        stack: Stack::Layers(vec![layer("P1", 3), layer("S1", 1)]),
        ..Transformer::default()
    };
    let problems = of.windings().unwrap_err();
    assert_eq!(problems[0].code, "transformer.clearance");
    assert!(problems[0].at.is_some());
}

/// CP-TRA-1.4
#[test]
fn the_board_has_an_edge_when_it_is_asked_for() {
    let mut of = Transformer {
        outline: Outline::Fit,
        ..Transformer::default()
    };
    assert_eq!(of.windings().unwrap().board.outlines.len(), 1);
    of.outline = Outline::Size {
        width: 17.0,
        height: 40.0,
    };
    assert_eq!(codes(&of), ["transformer.outline"]);
}

/// CP-LAY-3.4
#[test]
fn both_formats_take_the_windings() {
    let filled = Transformer {
        fill: true,
        ..serpentine(2, 2)
    };
    for of in [Transformer::default(), with_vias(), filled] {
        let made = of.windings().unwrap();
        let kicad = footprint(&made.board, &FootprintOptions::default()).unwrap();
        let told = kicad.diagnostics.iter().map(|d| d.code.as_str());
        // KiCad reads the height off the model.
        assert_eq!(told.collect::<Vec<_>>(), ["kicad.lib.height-not-written"]);
        let altium = pcblib(
            std::slice::from_ref(&made.board),
            &LibraryOptions::default(),
        );
        // A library has no nets, and that all pads belong together is only in the words of the net tie.
        let told = altium.diagnostics.iter().map(|d| d.code.as_str());
        let known = [
            "altium.lib.net-tie-approximated",
            "altium.lib.net-not-written",
        ];
        assert!(told.into_iter().all(|code| known.contains(&code)));
        let back = altium_tools::read_pcblib("", &altium.bytes).unwrap();
        let read = &back.footprints[0];
        assert_eq!(read.pads.len(), made.board.pads.len());
        // Curves become short straight tracks.
        assert!(read.tracks.len() >= made.board.tracks.len());
    }
}

/// CP-TRA-2.4, CP-TRA-2.5
#[test]
fn the_board_has_its_layers_with_their_distances() {
    let mut of = with_vias();
    let Stack::Layers(layers) = &mut of.stack else {
        panic!("no list of layers");
    };
    let count = layers.len();
    let copper: f64 = 0.035 * count as f64;
    layers[0].dielectric_below = Some(0.2);
    let sheets = |of: &Transformer| -> Vec<(String, f64)> {
        let made = of.windings().unwrap();
        let all = made.board.stackup.iter();
        all.map(|e| (e.name.clone(), ecad_model::geometry::to_mm(e.thickness)))
            .collect()
    };
    let shared = sheets(&of);
    assert_eq!(shared.len(), 2 * count - 1);
    assert!(shared[0].0.starts_with("Top: "), "{}", shared[0].0);
    let total: f64 = shared.iter().map(|(_, thickness)| thickness).sum();
    assert!((shared[1].1 - 0.2).abs() < 1e-6 && (total - 1.6).abs() < 1e-3);

    // The last one has nothing below.
    let Stack::Layers(layers) = &mut of.stack else {
        panic!("no list of layers");
    };
    for layer in layers.iter_mut() {
        layer.dielectric_below = Some(0.3);
    }
    let made = of.windings().unwrap();
    let own = copper + 0.3 * (count - 1) as f64;
    assert!((figure(&made, "board_thickness") - own).abs() < 1e-9);
    assert_eq!(made.board.thickness, ecad_model::geometry::mm(own));

    let Stack::Layers(layers) = &mut of.stack else {
        panic!("no list of layers");
    };
    layers[0].dielectric_below = Some(3.0);
    layers[1].dielectric_below = None;
    assert_eq!(codes(&of), ["transformer.board-thickness"]);
}

/// CP-TRA-6.5
#[test]
fn copper_that_touches_can_be_drawn() {
    let crowded = Transformer {
        pad_diameter: 1.5,
        ..Transformer::default()
    };
    assert_eq!(codes(&crowded)[0], "transformer.clearance");
    let drawn = crowded.draft().unwrap();
    assert_eq!(drawn.pads.len(), 32);
    let none = Transformer {
        pitch: [5.0, 5.0],
        ..Transformer::default()
    };
    assert!(none.draft().is_none());
}

/// CP-TRA-7.1, CP-TRA-7.4
#[test]
fn a_winding_is_described_for_people_and_for_the_circuit() {
    let mut of = Transformer::default();
    of.windings[1].label = "5 V".to_owned();
    let made = of.windings().unwrap();
    let find = |id: &str| made.figures.iter().find(|f| f.id == id).unwrap();
    assert_eq!(find("s1_turns").label, "S1 (5 V) turns, all pillars");
    let note = &find("p1_turns").note;
    assert!(note.starts_with("3 around each pillar."), "{note}");
    assert!(note.contains("half-layer method"), "{note}");
    // One turn at 100 kHz: 2 pi f L in ohms, with L in microhenries.
    let expected = std::f64::consts::TAU * 0.1 * find("p1_inductance").value;
    assert!((find("p1_reactance").value - expected).abs() < 1e-9);
    assert!((find("p1_section").value - 0.25 * 0.035).abs() < 1e-12);

    of.magnetics.resistivity *= 2.0;
    let twice = figure(&of.windings().unwrap(), "p1_resistance");
    assert!((twice / find("p1_resistance").value - 2.0).abs() < 1e-9);
}
