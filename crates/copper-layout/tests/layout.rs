//! Layouts, their gaps and their footprints.

use std::f64::consts::TAU;

use copper_layout::{End, Layout, Path, Reach, Trace, Vec2, Via, Wire, smallest_gap};
use ecad_model::layer::Layer;

fn wire(net: usize, name: &str) -> Wire {
    Wire {
        layer: Layer::TOP_COPPER,
        width: 0.2,
        net,
        trace: Trace::new(name),
    }
}

fn reach(gap: f64) -> Reach {
    Reach {
        gap,
        around_vias: 0.0,
    }
}

/// CP-LAY-1.2: a full turn is two arcs, since an arc from a point to itself says nothing.
#[test]
fn a_full_turn_is_split() {
    let mut layout = Layout::default();
    let net = layout.net("coil");
    layout.arc(Vec2::ZERO, 5.0, 0.0, TAU, &wire(net, "turn"));
    assert!(layout.wires.len() >= 2);
    assert!(
        layout
            .wires
            .iter()
            .all(|(path, _)| matches!(path, Path::Arc { .. }))
    );
    assert!((layout.length(net) - TAU * 5.0).abs() < 1e-9);
}

/// CP-LAY-1.4
#[test]
fn a_mirrored_layout_keeps_its_lengths() {
    let mut layout = Layout::default();
    let net = layout.net("coil");
    layout.arc(Vec2::ZERO, 5.0, 0.0, 1.0, &wire(net, "turn"));
    let (length, end) = (layout.length(net), layout.wires[0].0.at(1.0));
    let layout = layout.mirrored();
    let turned = layout.wires[0].0.at(1.0);
    assert!((layout.length(net) - length).abs() < 1e-9);
    assert!((turned.x - end.x).abs() < 1e-9 && (turned.y + end.y).abs() < 1e-9);
}

/// CP-LAY-2.1, CP-LAY-2.2
#[test]
fn gaps_are_between_traces_with_nothing_in_common() {
    let mut layout = Layout::default();
    let net = layout.net("coil");
    let line = |y: f64| [Vec2::new(0.0, y), Vec2::new(10.0, y)];
    layout.lines(&line(0.0), &wire(net, "a"));
    layout.lines(&line(1.0), &wire(net, "b"));
    let mut below = wire(net, "c");
    below.layer = Layer::BOTTOM_COPPER;
    layout.lines(&line(0.1), &below);
    let gap = smallest_gap(&layout, reach(2.0)).unwrap();
    assert!((gap.width - 0.8).abs() < 1e-9);
    assert_eq!(gap.between, ["a", "b"]);
    assert!(smallest_gap(&layout, reach(0.5)).is_none());

    // A via joins the two layers and belongs to both of its traces.
    layout.vias.push(Via {
        position: Vec2::new(5.0, 0.05),
        diameter: 0.6,
        drill: 0.3,
        net,
        trace: Trace::new("a").and(&Trace::new("c")),
    });
    let gap = smallest_gap(&layout, reach(2.0)).unwrap();
    assert!((gap.width - 0.55).abs() < 1e-9, "{gap:?}");
}

/// CP-LAY-3.1
#[test]
fn copper_goes_with_the_first_end() {
    let mut layout = Layout::default();
    let net = layout.net("coil");
    layout.lines(&[Vec2::ZERO, Vec2::new(3.0, 0.0)], &wire(net, "a"));
    for (pad, x) in [("1", 0.0), ("2", 3.0)] {
        layout.ends.push(End {
            pad: pad.to_owned(),
            name: pad.to_owned(),
            position: Vec2::new(x, 0.0),
            diameter: 0.5,
            drill: None,
            layer: Layer::TOP_COPPER,
            net,
            trace: Trace::new("a"),
        });
    }
    let board = layout.footprint("Coil", "A line");
    assert_eq!(board.tracks[0].net, board.pads[0].net);
    assert_ne!(board.pads[0].net, board.pads[1].net);
    assert_eq!(board.components[0].net_ties, [["1", "2"]]);
}

/// CP-LAY-1.3
#[test]
fn a_curve_has_the_length_and_the_gap_of_its_shape() {
    // The usual curve for a quarter of a circle, within 0.03 % of its radius.
    let handle = 5.0 * 0.552_284_75;
    let quarter = Path::Curve([
        Vec2::new(5.0, 0.0),
        Vec2::new(5.0, handle),
        Vec2::new(handle, 5.0),
        Vec2::new(0.0, 5.0),
    ]);
    assert!((quarter.length() - TAU / 4.0 * 5.0).abs() < 2e-3);
    let mut layout = Layout::default();
    let net = layout.net("coil");
    layout.wires.push((quarter, wire(net, "a")));
    layout.arc(Vec2::ZERO, 4.0, 0.0, TAU / 4.0, &wire(net, "b"));
    let gap = smallest_gap(&layout, reach(2.0)).unwrap();
    assert!((gap.width - 0.8).abs() < 4e-3, "{}", gap.width);
}

/// CP-LAY-3.2, CP-LAY-3.3
#[test]
fn a_drilled_end_is_copper_on_every_layer() {
    let mut layout = Layout::default();
    let (net, other) = (layout.net("coil"), layout.net("other"));
    layout.lines(&[Vec2::ZERO, Vec2::new(3.0, 0.0)], &wire(net, "a"));
    layout.ends.push(End {
        pad: "1".to_owned(),
        name: "1".to_owned(),
        position: Vec2::ZERO,
        diameter: 0.6,
        drill: Some(0.3),
        layer: Layer::TOP_COPPER,
        net,
        trace: Trace::new("a"),
    });
    let mut below = wire(other, "c");
    below.layer = Layer::BOTTOM_COPPER;
    layout.lines(&[Vec2::new(0.0, 1.0), Vec2::new(3.0, 1.0)], &below);
    let gap = smallest_gap(&layout, reach(2.0)).unwrap();
    assert!((gap.width - 0.6).abs() < 1e-9, "{}", gap.width);
}
