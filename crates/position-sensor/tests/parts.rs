//! The coils and the target as footprints, up to the files.

use altium_tools::write::{LibraryOptions, pcblib};
use ecad_generate::{Generated, Values, run};
use ecad_model::board::PadShape;
use ecad_model::geometry::Shape;
use ecad_model::layer::Layer;
use kicad_tools::write::{FootprintOptions, footprint};
use position_sensor::{CoilGenerator, Sensor, TargetGenerator};

fn coils(values: &Values) -> Generated {
    run(&CoilGenerator, values).unwrap()
}

fn codes(values: &Values) -> Vec<String> {
    let problems = run(&CoilGenerator, values).unwrap_err();
    problems.into_iter().map(|d| d.code).collect()
}

/// CP-LAY-3.1, CP-LAY-3.2, CP-POS-5.1
#[test]
fn every_coil_has_its_pads_and_is_a_net_tie() {
    let made = coils(
        &Values::default()
            .with("excitation_turns", 4.0)
            .with("excitation_center_tap", true),
    );
    let pads: Vec<_> = made.terminals.iter().map(|t| t.pad.as_str()).collect();
    assert_eq!(pads, ["TX+", "TXCT", "TX-", "RX1+", "RX1-", "RX2+", "RX2-"]);
    let board = &made.board;
    assert_eq!(board.components[0].net_ties.len(), 3);
    assert_eq!(board.components[0].net_ties[2], ["TX+", "TX-", "TXCT"]);
    let net = |pad: &str| board.pads.iter().find(|p| p.number == pad).unwrap().net;
    let distinct: std::collections::BTreeSet<_> = pads.iter().map(|pad| net(pad)).collect();
    assert_eq!(distinct.len(), 7);
    // The copper of a coil goes with its first pad.
    assert!(
        board
            .tracks
            .iter()
            .all(|t| [net("RX1+"), net("RX2+"), net("TX+")].contains(&t.net))
    );
}

/// CP-POS-1.5: three receiver coils are named by their phase.
#[test]
fn three_phases_have_three_coils() {
    let values = Values::default().with("phases", "3").with("period", 60.0);
    let made = coils(&values);
    assert_eq!(made.terminals.len(), 8);
    assert_eq!(made.terminals[6].pad, "RX3+");
    assert_eq!(made.terminals[6].winding, "RX_P3");
}

/// CP-LAY-3.4: the files hold the copper, and only Altium has no word for pads that are all joined.
#[test]
fn both_formats_take_the_coils() {
    let made = coils(&Values::default().with("excitation_two_layers", true));
    let kicad = footprint(&made.board, &FootprintOptions::default()).unwrap();
    assert!(kicad.diagnostics.is_empty(), "{:?}", kicad.diagnostics);
    assert!(kicad.text.contains("net_tie_pad_groups"));
    let altium = pcblib(
        std::slice::from_ref(&made.board),
        &LibraryOptions::default(),
    );
    let back = altium_tools::read_pcblib("", &altium.bytes).unwrap();
    let read = &back.footprints[0];
    assert_eq!(read.tracks.len(), made.board.tracks.len());
    assert_eq!(read.pads.len(), made.board.pads.len());
    assert_eq!(read.vias.len(), made.board.vias.len());
}

/// CP-POS-1.1, CP-POS-1.2, CP-POS-1.3
#[test]
fn values_that_make_no_sensor_are_refused() {
    let refused = |id: &str, value: f64| codes(&Values::default().with(id, value));
    assert_eq!(refused("period", 100.0), ["sensor.period"]);
    assert_eq!(refused("outer_diameter", 20.0), ["sensor.diameters"]);
    assert_eq!(refused("via_diameter", 0.3), ["sensor.via-ring"]);
    assert_eq!(refused("period", 360.0), ["sensor.no-connection"]);
    assert_eq!(refused("inner_diameter", 2.0), ["sensor.via-crowding"]);
    let tap = Values::default()
        .with("excitation_turns", 1.0)
        .with("excitation_center_tap", true);
    assert_eq!(codes(&tap), ["sensor.center-tap"]);
}

/// Coils with too little room.
fn touching() -> Values {
    Values::default()
        .with("phases", "3")
        .with("windings", 3.0)
        .with("period", 90.0)
        .with("arc", 180.0)
        .with("inner_diameter", 48.8)
        .with("outer_diameter", 70.8)
}

/// CP-POS-5.4
#[test]
fn coils_that_touch_are_refused() {
    let dense = touching();
    let problems = run(&CoilGenerator, &dense).unwrap_err();
    assert_eq!(problems[0].code, "sensor.short");
    assert!(problems[0].at.is_some());
    // A modified cosine keeps the lines of one coil apart.
    let shaped = dense
        .with("shape", "modified-cosine")
        .with("sharpness", 0.4);
    assert_eq!(coils(&shaped).terminals.len(), 8);
}

/// CP-POS-1.4, CP-POS-4.2, CP-POS-5.3
#[test]
fn changes_are_said() {
    let notes = |values: &Values| -> Vec<String> {
        coils(values)
            .diagnostics
            .into_iter()
            .map(|d| d.code)
            .collect()
    };
    assert!(
        notes(&Values::default().with("arc", 200.0)).contains(&"sensor.arc-snapped".to_owned())
    );
    assert!(
        notes(&Values::default().with("excitation_gap", 0.0))
            .contains(&"sensor.gap-raised".to_owned())
    );
    let odd = Values::default().with("excitation_center_tap", true);
    assert!(notes(&odd).contains(&"sensor.uneven-tap".to_owned()));
    let sharp = Values::default()
        .with("shape", "modified-rectangle")
        .with("inner_slope", 0.4);
    assert!(notes(&sharp).contains(&"sensor.not-differential".to_owned()));
    assert_eq!(notes(&Values::default()), Vec::<String>::new());
}

/// CP-POS-5.2
#[test]
fn figures_follow_the_values() {
    let figure = |values: &Values, id: &str| {
        let made = coils(values);
        made.figures.into_iter().find(|f| f.id == id).unwrap().value
    };
    let thin = Values::default();
    let thick = Values::default().with("copper_thickness", 70.0);
    let id = "rx_sin_resistance";
    assert!((figure(&thin, id) / figure(&thick, id) - 2.0).abs() < 1e-9);
    let (slow, fast) = (thin.clone().with("excitation_frequency", 2.0), thin);
    let id = "tank_capacitor";
    assert!((figure(&slow, id) / figure(&fast, id) - 4.0).abs() < 1e-9);
}

/// CP-POS-3.1: `arc_start` turns the coils clockwise, as KiCad shows them.
#[test]
fn the_start_turns_the_coils() {
    let start = |angle: f64| {
        let sensor = Sensor {
            arc: 72.0,
            arc_start: angle,
            ..Sensor::default()
        };
        let layout = sensor.layout().unwrap();
        let first = layout.ends.first().unwrap().position;
        first.y.atan2(first.x).to_degrees()
    };
    assert!((start(0.0) - start(30.0) - 30.0).abs() < 1e-6);
}

fn target(values: &Values) -> Generated {
    run(&TargetGenerator, values).unwrap()
}

/// CP-POS-6.1, CP-POS-6.2, CP-POS-6.3
#[test]
fn a_target_is_copper_on_a_round_board() {
    let made = target(&Values::default().with("bore_diameter", 6.0));
    let board = &made.board;
    assert_eq!(
        (
            board.graphics.len(),
            board.outlines.len(),
            board.cutouts.len()
        ),
        (1, 1, 1)
    );
    assert_eq!(board.graphics[0].layer, Layer::TOP_COPPER);
    let Shape::Polygon(copper) = &board.graphics[0].shape else {
        panic!("not a polygon");
    };
    // The copper keeps 1 mm to the edge of the bore too.
    assert_eq!(copper.holes[0].start.x, 4_000_000);
    // Half a ring of 12.5 to 23 mm and the hub of 6 mm less the hole of 4 mm.
    let expected = std::f64::consts::PI * (f64::midpoint(23.0_f64.powi(2), 6.0_f64.powi(2)) - 16.0);
    let area = copper.outline.signed_area().abs() / 1e12 - std::f64::consts::PI * 16.0;
    assert!((area - expected).abs() < 0.1, "{area} {expected}");
    let islands = target(&Values::default().with("hub_diameter", 0.0));
    assert_eq!(islands.board.graphics.len(), 5);
    assert!(islands.board.graphics.iter().all(|g| g.net.is_none()));
    assert!(board.pads.iter().all(|pad| pad.shape == PadShape::Circle));
}

/// CP-POS-6.4, CP-POS-6.5
#[test]
fn a_target_can_be_cut_from_metal() {
    let cut = target(
        &Values::default()
            .with("form", "cut")
            .with("bore_diameter", 6.0),
    );
    let count = [&cut.board.outlines, &cut.board.cutouts].map(Vec::len);
    assert_eq!((cut.board.graphics.len(), count), (0, [1, 1]));
    let problems = run(
        &TargetGenerator,
        &Values::default().with("bore_diameter", 11.0),
    );
    let problems = problems.unwrap_err();
    assert_eq!(problems[0].code, "target.bore");
    assert_eq!(
        problems[0].items,
        ["bore_diameter", "edge_margin", "hub_diameter"]
    );
}

/// CP-POS-3.6
#[test]
fn the_receiver_coils_can_be_the_whole_part() {
    // The tap of a coil that is not there is no fault.
    let alone = Values::default()
        .with("excitation", false)
        .with("excitation_turns", 1.0)
        .with("excitation_center_tap", true);
    let (made, both) = (coils(&alone), coils(&Values::default()));
    let pads: Vec<_> = made.terminals.iter().map(|t| t.pad.as_str()).collect();
    assert_eq!(pads, ["RX1+", "RX1-", "RX2+", "RX2-"]);
    assert!(made.figures.iter().all(|f| !f.id.starts_with("tx")));
    assert_eq!(made.board.components[0].net_ties.len(), 2);
    assert!(made.board.bbox().width() < both.board.bbox().width());
    assert_eq!(made.board.vias.len(), both.board.vias.len());
}

/// CP-POS-5.5
#[test]
fn coils_that_touch_can_be_drawn() {
    let drawn = ecad_generate::draft(&CoilGenerator, &touching()).unwrap();
    assert_eq!(drawn.components.len(), 1);
    assert!(drawn.tracks.len() > 100, "{}", drawn.tracks.len());
    let none = Values::default().with("inner_diameter", 200.0);
    assert!(ecad_generate::draft(&CoilGenerator, &none).is_none());
}

/// CP-POS-5.2
#[test]
fn the_smallest_gap_and_the_curves_are_figures() {
    let figure = |values: &Values, id: &str| {
        let made = coils(values);
        made.figures.into_iter().find(|f| f.id == id).unwrap()
    };
    let gap = figure(&Values::default(), "smallest_gap");
    assert!((0.149..=0.3).contains(&gap.value), "{gap:?}");
    let coarse = Values::default().with("points_per_period", 90.0);
    let [fine, coarse] = [Values::default(), coarse].map(|v| figure(&v, "chord_error").value);
    // Half the points make four times the deviation.
    assert!((coarse / fine - 4.0).abs() < 0.01, "{coarse} {fine}");
}
