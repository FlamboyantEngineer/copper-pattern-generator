//! The smallest gap between copper of different traces.

use std::collections::HashMap;

use ecad_model::layer::Layer;

use crate::{Layout, Vec2};

/// How far a chord may lie beside its arc, in millimetres.
const CHORD: f64 = 5e-4;

/// The closest place of two pieces of copper that are not joined on purpose.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    /// The distance of their edges in millimetres, negative when they overlap. Arcs are measured as chords, so it can
    /// be a micrometre too small.
    pub width: f64,
    /// Where it is.
    pub at: Vec2,
    /// The layer, `None` for two vias.
    pub layer: Option<Layer>,
    /// The traces on both sides.
    pub between: [String; 2],
}

/// What the check needs of the rules, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// Gaps wider than this are of no interest.
    pub gap: f64,
    /// What the radius of a via grows by, since copper keeps a distance to the hole too.
    pub around_vias: f64,
}

/// A piece of copper as a straight line with round ends.
struct Item {
    ends: [Vec2; 2],
    half: f64,
    layer: Option<Layer>,
    trace: Vec<usize>,
}

/// The numbers of trace names.
#[derive(Default)]
struct Names<'a> {
    numbers: HashMap<&'a str, usize>,
    names: Vec<&'a str>,
}

impl<'a> Names<'a> {
    fn number(&mut self, name: &'a str) -> usize {
        *self.numbers.entry(name).or_insert_with(|| {
            self.names.push(name);
            self.names.len() - 1
        })
    }

    fn list(&self, numbers: &[usize]) -> String {
        let names = numbers.iter().filter_map(|&n| self.names.get(n).copied());
        names.collect::<Vec<_>>().join(", ")
    }
}

/// The smallest gap between traces of `layout` that have nothing in common, `None` when none is closer than
/// `reach`.
pub fn smallest_gap(layout: &Layout, reach: Reach) -> Option<Gap> {
    let mut names = Names::default();
    let mut items = Vec::new();
    for (path, wire) in &layout.wires {
        let trace: Vec<usize> = wire.trace.names().map(|n| names.number(n)).collect();
        for pair in path.points(CHORD).windows(2) {
            if let &[start, end] = pair {
                items.push(Item {
                    ends: [start, end],
                    half: wire.width / 2.0,
                    layer: Some(wire.layer),
                    trace: trace.clone(),
                });
            }
        }
    }
    for via in &layout.vias {
        items.push(Item {
            ends: [via.position; 2],
            half: via.diameter / 2.0 + reach.around_vias,
            layer: None,
            trace: via.trace.names().map(|n| names.number(n)).collect(),
        });
    }
    for end in &layout.ends {
        items.push(Item {
            ends: [end.position; 2],
            half: end.diameter / 2.0,
            layer: end.drill.is_none().then_some(end.layer),
            trace: end.trace.names().map(|n| names.number(n)).collect(),
        });
    }

    // Every piece is in all cells it comes within `reach` of on one side, so two that are close share one.
    let cell = reach.gap.max(0.05) * 2.0;
    let place = |v: f64| (v / cell).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut corners = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let [a, b] = item.ends;
        let around = item.half + reach.gap / 2.0;
        let first = (place(a.x.min(b.x) - around), place(a.y.min(b.y) - around));
        corners.push(first);
        for x in first.0..=place(a.x.max(b.x) + around) {
            for y in first.1..=place(a.y.max(b.y) + around) {
                grid.entry((x, y)).or_default().push(index);
            }
        }
    }
    let mut best: Option<(f64, Vec2, usize, usize)> = None;
    let mut cells: Vec<_> = grid.into_iter().collect();
    // The order of a hash map differs from run to run, and of equal gaps the first is reported.
    cells.sort_unstable();
    for (cell, here) in cells {
        for (n, &i) in here.iter().enumerate() {
            for &j in here.iter().skip(n + 1) {
                let (Some(a), Some(b)) = (items.get(i), items.get(j)) else {
                    continue;
                };
                let apart = matches!((a.layer, b.layer), (Some(a), Some(b)) if a != b);
                // Two pieces share a rectangle of cells, and its first one is where they are measured.
                let first = match (corners.get(i), corners.get(j)) {
                    (Some(a), Some(b)) => (a.0.max(b.0), a.1.max(b.1)),
                    _ => continue,
                };
                if apart || first != cell || a.trace.iter().any(|t| b.trace.contains(t)) {
                    continue;
                }
                let (distance, at) = distance(a.ends, b.ends);
                let gap = distance - a.half - b.half;
                if best.is_none_or(|(least, ..)| gap < least) {
                    best = Some((gap, at, i, j));
                }
            }
        }
    }
    let (width, at, i, j) = best.filter(|(width, ..)| *width <= reach.gap)?;
    let (a, b) = (items.get(i)?, items.get(j)?);
    Some(Gap {
        width,
        at,
        layer: a.layer.or(b.layer),
        between: [names.list(&a.trace), names.list(&b.trace)],
    })
}

/// The distance of two straight lines and the middle of the closest place.
pub fn distance([a0, a1]: [Vec2; 2], [b0, b1]: [Vec2; 2]) -> (f64, Vec2) {
    let (along_a, along_b) = (a1 - a0, b1 - b0);
    let denominator = along_a.cross(along_b);
    if denominator.abs() > 1e-18 {
        let between = b0 - a0;
        let t = between.cross(along_b) / denominator;
        let u = between.cross(along_a) / denominator;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return (0.0, a0 + along_a * t);
        }
    }
    let ends = [
        (a0, [b0, b1]),
        (a1, [b0, b1]),
        (b0, [a0, a1]),
        (b1, [a0, a1]),
    ];
    let mut best = (f64::INFINITY, a0);
    for (point, [from, to]) in ends {
        let along = to - from;
        let squared = along.dot(along);
        let part = if squared <= 1e-18 {
            0.0
        } else {
            ((point - from).dot(along) / squared).clamp(0.0, 1.0)
        };
        let closest = from + along * part;
        let distance = point.distance(closest);
        if distance < best.0 {
            best = (distance, (point + closest) * 0.5);
        }
    }
    best
}
