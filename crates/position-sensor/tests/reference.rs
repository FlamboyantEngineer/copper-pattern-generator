//! Compares the coils with those of kicad-ips-coil-generator, whose boards pass KiCad's design rule check. `reference.json` holds what it made: lengths, counts, ends and figures.

use std::collections::BTreeMap;

use copper_layout::{Layout, Path, Reach, smallest_gap};
use ecad_generate::{Generator, Value, Values, resolve};
use ecad_model::layer::Layer;
use position_sensor::{CoilGenerator, Sensor};
use serde_json::Value as Json;

fn values(json: &Json) -> Values {
    let map = json.as_object().unwrap();
    let pairs = map.iter().map(|(id, value)| {
        let value = match value {
            Json::Bool(flag) => Value::from(*flag),
            Json::String(text) => Value::from(text.as_str()),
            number => Value::from(number.as_f64().unwrap()),
        };
        (id.clone(), value)
    });
    pairs.collect()
}

fn layer(layer: Layer) -> &'static str {
    if layer == Layer::TOP_COPPER {
        "F.Cu"
    } else {
        "B.Cu"
    }
}

fn near(a: f64, b: &Json, within: f64) -> bool {
    (a - b.as_f64().unwrap()).abs() <= within
}

fn compare(name: &str, layout: &Layout, case: &Json) {
    let mut lengths: BTreeMap<String, f64> = BTreeMap::new();
    let mut arcs = 0;
    for (path, wire) in &layout.wires {
        let key = format!("{} {}", layout.nets[wire.net], layer(wire.layer));
        *lengths.entry(key).or_default() += path.length();
        arcs += usize::from(matches!(path, Path::Arc { .. }));
    }
    let expected = case["lengths"].as_object().unwrap();
    assert_eq!(lengths.len(), expected.len(), "{name}");
    for (key, length) in &lengths {
        assert!(
            near(*length, &expected[key], 2e-3),
            "{name}: {key} {length}"
        );
    }
    assert_eq!(arcs, case["arcs"], "{name}");
    assert_eq!(layout.wires.len() - arcs, case["lines"], "{name}");
    assert_eq!(layout.vias.len(), case["vias"][0], "{name}");
    let places = layout.vias.iter().map(|via| {
        let at = via.position;
        at.x * at.x + 3.0 * at.y * at.y
    });
    assert!(near(places.sum(), &case["vias"][1], 1e-2), "{name}");
    let ends = case["ends"].as_array().unwrap();
    assert_eq!(layout.ends.len(), ends.len(), "{name}");
    for expected in ends {
        let found = layout.ends.iter().any(|end| {
            layout.nets[end.net] == expected[0]
                && layer(end.layer) == expected[1]
                && near(end.position.x, &expected[2], 1e-3)
                && near(end.position.y, &expected[3], 1e-3)
        });
        assert!(found, "{name}: no end at {expected}");
    }
}

/// CP-POS-1.4, CP-POS-2.1 to CP-POS-2.5, CP-POS-3.1 to CP-POS-3.5, CP-POS-4.1 to CP-POS-4.3
#[test]
fn coils_match_the_reference() {
    let cases: Vec<Json> = serde_json::from_str(include_str!("reference.json")).unwrap();
    assert!(cases.len() > 40);
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let values = resolve(&CoilGenerator.parameters(), &values(&case["values"])).unwrap();
        let sensor = Sensor::from_values(&values);
        let made = sensor.layout();
        if case["refused"] == true {
            assert!(made.is_err(), "{name}");
            continue;
        }
        let layout = made.unwrap();
        compare(name, &layout, case);
        let reach = Reach {
            gap: 1.0,
            around_vias: sensor.rules.around_vias(),
        };
        let gap = smallest_gap(&layout, reach).unwrap().width;
        assert!(near(gap, &case["gap"], 2e-3), "{name}: gap {gap}");
        if gap < 0.0 {
            continue;
        }
        let part = sensor.coils().unwrap();
        for (id, key) in [
            ("amplitude_gain", "signal"),
            ("harmonic_ratio", "harmonics"),
            ("tx_inductance", "inductance"),
        ] {
            let figure = part.figures.iter().find(|figure| figure.id == id).unwrap();
            assert!(near(figure.value, &case[key], 1e-4), "{name}: {id}");
        }
    }
}
