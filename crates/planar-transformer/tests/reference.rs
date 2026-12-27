//! Compares the windings with those of matrix-transformer-generator. `reference.json` holds what it made: tracks and filled areas in micrometres, and the turns, length, resistance and inductance of each winding.

use std::collections::BTreeSet;

use ecad_generate::{Generated, Value, Values, run};
use ecad_model::geometry::{Point, Shape};
use ecad_model::layer::Layer;
use planar_transformer::TransformerGenerator;
use serde_json::Value as Json;

fn values(json: &Json) -> Values {
    let pairs = json.as_object().unwrap().iter().map(|(id, value)| {
        let value = match value {
            Json::Bool(flag) => Value::from(*flag),
            Json::String(text) => Value::from(text.as_str()),
            Json::Array(rows) => Value::List(rows.iter().map(values).collect()),
            number => Value::from(number.as_f64().unwrap()),
        };
        (id.clone(), value)
    });
    pairs.collect()
}

/// Whole micrometres.
fn micro(p: Point) -> [i64; 2] {
    [p.x, p.y].map(|v| (v as f64 / 1000.0).round() as i64)
}

fn index(made: &Generated, layer: Layer) -> i64 {
    match layer {
        Layer::BOTTOM_COPPER => i64::from(made.board.copper_layer_count) - 1,
        Layer::Copper(at) => i64::from(at),
        other => panic!("copper on {other:?}"),
    }
}

/// The ends, the layer and the width of a track, and the points that shape a curve.
fn tracks(made: &Generated) -> BTreeSet<Vec<i64>> {
    let mut out = BTreeSet::new();
    for track in &made.board.tracks {
        let mut line = match &track.shape {
            Shape::Line { start, end } => [micro(*start), micro(*end)].concat(),
            Shape::Bezier { points } => points.iter().flat_map(|p| micro(*p)).collect(),
            Shape::Arc { center, radius, .. } => [
                micro(*center),
                [(*radius as f64 / 1000.0).round() as i64, 0],
            ]
            .concat(),
            other => panic!("a track of {other:?}"),
        };
        line.push(index(made, track.layer));
        line.push(track.width / 1000);
        out.insert(line);
    }
    out
}

fn expected(tracks: &Json) -> BTreeSet<Vec<i64>> {
    let mut out = BTreeSet::new();
    for track in tracks.as_array().unwrap() {
        let numbers: Vec<i64> = track
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_i64().unwrap())
            .collect();
        out.insert(match numbers[0] {
            // An arc by its ends, its middle, its direction, the layer and the width.
            2 => {
                let away = [numbers[1] - numbers[5], numbers[2] - numbers[6]].map(|v| v as f64);
                let radius = away[0].hypot(away[1]).round() as i64;
                vec![numbers[5], numbers[6], radius, 0, numbers[8], numbers[9]]
            }
            _ => numbers[1..].to_vec(),
        });
    }
    out
}

fn figure(made: &Generated, id: &str) -> f64 {
    made.figures.iter().find(|f| f.id == id).unwrap().value
}

/// CP-TRA-3, CP-TRA-4, CP-TRA-5.1, CP-TRA-7
#[test]
fn the_windings_are_those_of_the_reference() {
    let cases: Vec<Json> = serde_json::from_str(include_str!("reference.json")).unwrap();
    assert!(cases.len() > 15);
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let made = run(&TransformerGenerator, &values(&case["values"])).unwrap();
        let filled = !case["regions"].as_array().unwrap().is_empty();
        if filled {
            compare_areas(name, &made, &case["regions"]);
        } else {
            let (ours, theirs) = (tracks(&made), expected(&case["tracks"]));
            let missing: Vec<_> = theirs.difference(&ours).collect();
            assert!(missing.is_empty(), "{name}: {missing:?}");
            // Only the pieces that join parallel conductors are more.
            let more = ours.difference(&theirs);
            let joins = |t: &&Vec<i64>| t.len() == 6 && t[1] == t[3];
            assert!(more.into_iter().all(|t| joins(&t)), "{name}");
        }
        for (winding, values) in ["p1", "s1"]
            .iter()
            .zip(case["windings"].as_array().unwrap())
        {
            let near = |id: &str, expected: f64, part: f64| {
                let value = figure(&made, &format!("{winding}_{id}"));
                assert!(
                    (value - expected).abs() <= part * expected.abs(),
                    "{name}: {winding} {id} is {value}, expected {expected}"
                );
            };
            let of = |at: usize| values[at].as_f64().unwrap();
            near("turns", of(0), 1e-9);
            near("length", of(1), 1e-4);
            near("inductance", of(3) * 1e6, 1e-9);
            if filled {
                assert!(
                    figure(&made, &format!("{winding}_resistance")) < of(2) * 1e3,
                    "{name}"
                );
            } else {
                near("resistance", of(2) * 1e3, 1e-3);
            }
        }
    }
}

fn compare_areas(name: &str, made: &Generated, areas: &Json) {
    let mut ours: Vec<Vec<i64>> = Vec::new();
    for area in made.board.graphics.iter().filter(|g| g.layer.is_copper()) {
        let Shape::Polygon(polygon) = &area.shape else {
            continue;
        };
        let points = polygon.outline.flatten(1.0);
        let mut line = vec![index(made, area.layer)];
        line.extend(points.iter().flat_map(|p| micro(*p)));
        ours.push(line);
    }
    ours.sort();
    let mut theirs: Vec<Vec<i64>> = serde_json::from_value(areas.clone()).unwrap();
    theirs.sort();
    assert_eq!(ours.len(), theirs.len(), "{name}");
    for (ours, theirs) in ours.iter().zip(&theirs) {
        assert_eq!(ours.len(), theirs.len(), "{name}");
        assert!(
            ours.iter().zip(theirs).all(|(a, b)| a.abs_diff(*b) <= 2),
            "{name}"
        );
    }
}
