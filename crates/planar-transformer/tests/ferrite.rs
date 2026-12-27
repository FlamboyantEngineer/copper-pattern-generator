//! The ferrite core: its size and volume, the model in both file formats, and what is refused.

use altium_tools::write::{LibraryOptions, pcblib};
use ecad_generate::{Generated, Values, run};
use ecad_model::board::{Board, ModelSource};
use ecad_model::geometry::{BBox, mm};
use ecad_model::layer::{Layer, Side};
use kicad_tools::write::{FootprintOptions, footprint};
use planar_transformer::{Core, Ferrite, Parts, Pillar, Transformer, TransformerGenerator};

const CORES: [Core; 3] = [
    Core::Single,
    Core::Pair,
    Core::Matrix {
        rows: 3,
        columns: 3,
    },
];

fn with(core: Core, ferrite: Ferrite) -> Transformer {
    Transformer {
        core,
        ferrite: Some(ferrite),
        ..Transformer::default()
    }
}

fn figure(made: &Generated, id: &str) -> f64 {
    made.figures.iter().find(|f| f.id == id).unwrap().value
}

fn step(board: &Board) -> String {
    let models = &board.components[0].models;
    assert_eq!(models.len(), 1);
    let ModelSource::Embedded { name, data } = &models[0].source else {
        panic!("a file of its own");
    };
    assert!(name.ends_with("_core.step"), "{name}");
    String::from_utf8(data.to_vec()).unwrap()
}

fn yard(board: &Board, layer: Layer) -> BBox {
    let own = board.graphics.iter().filter(|g| g.layer == layer);
    own.fold(BBox::EMPTY, |mut all, g| {
        all.union(&g.shape.bbox());
        all
    })
}

/// CP-TRA-8.1, CP-TRA-8.2: whatever the core and its parts, there are two bodies with a cylinder for each round pillar.
#[test]
fn a_core_is_two_solid_parts() {
    for core in CORES {
        for parts in [Parts::Halves, Parts::Plate] {
            let ferrite = Ferrite {
                parts,
                ..Ferrite::default()
            };
            let made = with(core, ferrite).windings().unwrap();
            let step = step(&made.board);
            for name in ["core_bottom", "core_top"] {
                let body = format!("MANIFOLD_SOLID_BREP('{name}'");
                assert_eq!(step.matches(&body).count(), 1, "{core:?} {parts:?} {name}");
            }
            assert!(step.contains("CYLINDRICAL_SURFACE"));
            // Every edge is shared by two faces, once in each direction.
            let edges = step.lines().filter_map(|l| l.split_once("=EDGE_CURVE("));
            for (edge, _) in edges {
                for sense in [".T.", ".F."] {
                    let used = step.matches(&format!("*,*,{edge},{sense})")).count();
                    assert_eq!(used, 1, "{core:?} {parts:?} {edge}");
                }
            }
        }
    }
}

/// CP-TRA-8.1, CP-TRA-8.3, CP-TRA-8.5
#[test]
fn the_plates_end_at_the_pillars_or_have_a_size() {
    let square = Pillar {
        width: 4.0,
        height: 6.0,
        radius: 0.0,
    };
    let mut of = Transformer {
        pillar: square,
        pitch: [12.0, 12.0],
        ..with(Core::Pair, Ferrite::default())
    };
    let made = of.windings().unwrap();
    // Two plates of 16 by 6 by 2.5 mm and two pillars of 4 by 6 by 2 mm.
    assert!((figure(&made, "core_volume") - 576.0).abs() < 1e-6);
    assert!((figure(&made, "core_height") - 7.0).abs() < 1e-9);
    assert!((figure(&made, "core_above") - 2.7).abs() < 1e-9);
    assert_eq!(made.board.components[0].height, Some(mm(2.7)));
    assert_eq!(made.board.thickness, mm(1.6));
    for side in [Side::Top, Side::Bottom] {
        let yard = yard(&made.board, Layer::Courtyard(side));
        assert_eq!([yard.max.x, yard.max.y], [mm(8.25), mm(3.25)]);
    }

    of.ferrite = Some(Ferrite {
        plate: [20.0, 10.0],
        plate_radius: 2.0,
        air_gap: 0.5,
        ..Ferrite::default()
    });
    let made = of.windings().unwrap();
    let plates = 2.0 * 2.5 * (200.0 - (4.0 - std::f64::consts::PI) * 4.0);
    let expected = plates + 2.0 * 24.0 * 1.5;
    assert!((figure(&made, "core_volume") - expected).abs() < 1e-6);
}

/// CP-TRA-8.2: the outer pillars of an E core have no gap.
#[test]
fn the_gap_is_in_the_wound_pillars() {
    let volume = |core, air_gap| {
        let ferrite = Ferrite {
            air_gap,
            ..Ferrite::default()
        };
        figure(&with(core, ferrite).windings().unwrap(), "core_volume")
    };
    let pillar = Transformer::default().pillar.area();
    for (core, wound) in CORES.into_iter().zip([1.0, 2.0, 9.0]) {
        let less = volume(core, 0.0) - volume(core, 0.2);
        assert!((less - 0.2 * wound * pillar).abs() < 1e-6, "{core:?}");
    }
}

/// CP-TRA-8.4
#[test]
fn a_core_that_does_not_fit_is_refused() {
    let refused = |values: &[(&str, f64)]| {
        let mut all = Values::default();
        for (id, value) in values {
            all.set(*id, *value);
        }
        let problems = run(&TransformerGenerator, &all).unwrap_err();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].items.contains(&values[0].0.to_owned()));
        problems[0].code.clone()
    };
    assert_eq!(refused(&[("board_thickness", 2.4)]), "transformer.ferrite");
    assert_eq!(refused(&[("air_gap", 2.0)]), "transformer.ferrite");
    assert_eq!(refused(&[("plate_width", 14.9)]), "transformer.ferrite");
    // The corners of the plates may be as round as the pillars in them.
    assert_eq!(refused(&[("plate_radius", 2.6)]), "transformer.ferrite");
    let round = Values::default().with("plate_radius", 2.5);
    assert!(run(&TransformerGenerator, &round).is_ok());
    assert_eq!(refused(&[("plate_thickness", 0.0)]), "transformer.size");
}

/// CP-TRA-8.6
#[test]
fn the_core_can_be_left_out() {
    let values = Values::default().with("ferrite", false);
    let made = run(&TransformerGenerator, &values).unwrap();
    assert_eq!(made.board.components[0].models.len(), 0);
    assert!(yard(&made.board, Layer::Courtyard(Side::Top)).is_empty());
    assert!(made.figures.iter().all(|f| f.id != "core_volume"));
    let with_core = run(&TransformerGenerator, &Values::default()).unwrap();
    assert_eq!(with_core.board.tracks, made.board.tracks);
    assert_eq!(with_core.board.pads, made.board.pads);
}

/// CP-TRA-8.6: the files hold the model.
#[test]
fn both_formats_keep_the_core() {
    let made = Transformer::default().windings().unwrap();
    let wanted = step(&made.board);
    let kicad = footprint(&made.board, &FootprintOptions::default()).unwrap();
    let kicad = kicad_tools::read_footprint("core.kicad_mod", &kicad.text).unwrap();
    let altium = pcblib(
        std::slice::from_ref(&made.board),
        &LibraryOptions::default(),
    );
    let altium = altium_tools::read_pcblib("", &altium.bytes).unwrap();
    // KiCad's file has blanks behind the end.
    let same = |board: &Board| step(board).trim_end() == wanted.trim_end();
    assert!(same(&kicad.footprints[0]), "KiCad");
    assert!(same(&altium.footprints[0]), "Altium");
}
