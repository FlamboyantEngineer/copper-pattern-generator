//! The windings of a receiver coil in series.
//!
//! A coil is `2 n` closed contours, the two sides of its `n` windings, that `2 n − 1` connections make one conductor
//! (Eq. 38). A connection takes a via at the inner end out of two contours and joins the open ends on both layers below
//! the coils. Its two tracks lie on top of each other and carry the current in opposite directions, so it adds no signal.
//! It turns the second contour round. So it always joins a positive with a negative side, or they would cancel.

use std::collections::BTreeSet;

use copper_layout::{End, Layout, Trace, Vec2, Via, Wire};
use ecad_model::Diagnostic;
use ecad_model::layer::Layer;

use crate::Sensor;
use crate::receiver::{Receiver, Tip};
use crate::sensor::error;

const LAYERS: [Layer; 2] = [Layer::TOP_COPPER, Layer::BOTTOM_COPPER];

/// The places a search for connections may try. Sensors that can be made take a few hundred.
const SEARCH_LIMIT: u32 = 50_000;

/// The net of the receiver coil of a phase, and its name for people.
pub(crate) fn coil_name(phase: usize, phases: u32) -> String {
    match (phases, phase) {
        (2, 0) => "RX_SIN".to_owned(),
        (2, _) => "RX_COS".to_owned(),
        _ => format!("RX_P{}", phase + 1),
    }
}

fn receiver_end(phase: usize, common: bool, sensor: &Sensor) -> (String, String) {
    let coil = coil_name(phase, sensor.phases);
    if common {
        (format!("RX{}-", phase + 1), format!("{coil} common"))
    } else {
        (format!("RX{}+", phase + 1), format!("{coil} signal"))
    }
}

/// How the angles of two connections lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relation {
    Apart,
    Contains,
    Within,
    /// They overlap in part. One of them would have to go through the other.
    Crossing,
}

/// The relation of two spans on a circle of `steps`.
fn relation(a: [i64; 2], b: [i64; 2], steps: i64) -> Relation {
    let mut out = Relation::Apart;
    for shift in [-steps, 0, steps] {
        let (low, high) = (b[0] + shift, b[1] + shift);
        if high <= a[0] || low >= a[1] {
            continue;
        }
        let here = if a[0] <= low && high <= a[1] {
            Relation::Contains
        } else if low <= a[0] && a[1] <= high {
            Relation::Within
        } else {
            return Relation::Crossing;
        };
        if out == Relation::Apart {
            out = here;
        } else if out != here {
            return Relation::Crossing;
        }
    }
    out
}

/// A connection below the coils.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ring {
    phase: usize,
    contours: [usize; 2],
    /// The angles in steps. The second is the turn's equal that is nearest to the first.
    angles: [i64; 2],
}

impl Ring {
    fn span(&self) -> [i64; 2] {
        let [a, b] = self.angles;
        [a.min(b), a.max(b)]
    }
}

/// The connections of coils that go all the way round.
#[derive(Debug, Clone)]
pub(crate) struct Rings {
    rings: Vec<Ring>,
    /// The contour and the angle where the coil of each phase is open.
    opened: Vec<(usize, i64)>,
}

/// Which contours are in series already.
#[derive(Debug, Clone)]
struct Groups(Vec<usize>);

impl Groups {
    fn root(&self, mut u: usize) -> usize {
        while let Some(&up) = self.0.get(u) {
            if up == u {
                break;
            }
            u = up;
        }
        u
    }

    fn join(&mut self, a: usize, b: usize) {
        if let Some(entry) = self.0.get_mut(a) {
            *entry = b;
        }
    }
}

struct Search<'a> {
    sensor: &'a Sensor,
    windings: usize,
    steps: i64,
    opened: Vec<(usize, i64)>,
    tries: u32,
    placed: Vec<Ring>,
    /// The vias that are taken, by contour and period.
    taken: BTreeSet<(usize, i64)>,
}

impl Search<'_> {
    /// The angle of the via at the inner end that contour `u` has in a period.
    fn inner_via(&self, u: usize, period: i64) -> i64 {
        (u as i64 + self.windings as i64 * (2 * period + 1)).rem_euclid(self.steps)
    }

    fn contours(&self, phase: usize) -> Vec<usize> {
        let count = self.sensor.windings as usize;
        let first = phase * count;
        (first..first + count)
            .flat_map(|u| [u, u + self.windings])
            .collect()
    }

    /// All connections of a phase that join two contours which are not in series, the shortest first, each with the
    /// periods of its vias.
    fn moves(&self, phase: usize, groups: &Groups) -> Vec<(Ring, [i64; 2])> {
        let periods = i64::from(self.sensor.periodicity());
        let own = self.contours(phase);
        let mut out = Vec::new();
        for &a in own.iter().filter(|&&u| u < self.windings) {
            for &b in own.iter().filter(|&&u| u >= self.windings) {
                if groups.root(a) == groups.root(b) {
                    continue;
                }
                for at_a in (0..periods).filter(|&p| !self.taken.contains(&(a, p))) {
                    let n_a = self.inner_via(a, at_a);
                    for at_b in (0..periods).filter(|&p| !self.taken.contains(&(b, p))) {
                        let n = self.inner_via(b, at_b);
                        // The way round that is shorter; of two equal ones the one within the turn.
                        let near = [n, n - self.steps, n + self.steps];
                        let n_b = near.into_iter().min_by_key(|n| (n - n_a).abs());
                        let ring = Ring {
                            phase,
                            contours: [a, b],
                            angles: [n_a, n_b.unwrap_or(n)],
                        };
                        out.push((ring, [at_a, at_b]));
                    }
                }
            }
        }
        out.sort_by_key(|(ring, periods)| {
            let [a, b] = ring.angles;
            ((b - a).abs(), ring.contours, ring.angles, *periods)
        });
        out
    }

    fn fits(&self, ring: &Ring) -> bool {
        let span = ring.span();
        let over_an_end = self.opened.iter().any(|&(_, n)| {
            let turns = [n - self.steps, n, n + self.steps];
            turns.iter().any(|&n| span[0] < n && n < span[1])
        });
        !over_an_end
            && self
                .placed
                .iter()
                .all(|other| relation(span, other.span(), self.steps) != Relation::Crossing)
    }

    /// Places the connections that are left. A first choice that fits can leave no place for a later one, so this goes
    /// back and tries the next.
    fn place(&mut self, mut phase: usize, mut left: u32, mut groups: Groups) -> bool {
        if left == 0 {
            phase += 1;
            if phase == self.sensor.phases as usize {
                return true;
            }
            left = 2 * self.sensor.windings - 1;
            groups = self.apart();
        }
        for (ring, [at_a, at_b]) in self.moves(phase, &groups) {
            self.tries += 1;
            if self.tries >= SEARCH_LIMIT {
                return false;
            }
            if !self.fits(&ring) {
                continue;
            }
            let [a, b] = ring.contours;
            let mut joined = groups.clone();
            joined.join(groups.root(a), groups.root(b));
            self.taken.extend([(a, at_a), (b, at_b)]);
            self.placed.push(ring);
            if self.place(phase, left - 1, joined) {
                return true;
            }
            self.placed.pop();
            self.taken.remove(&(a, at_a));
            self.taken.remove(&(b, at_b));
        }
        false
    }

    fn apart(&self) -> Groups {
        Groups((0..2 * self.windings).collect())
    }
}

impl Rings {
    pub fn new(sensor: &Sensor, receiver: &Receiver) -> Result<Self, Box<Diagnostic>> {
        let mut search = Search {
            sensor,
            windings: receiver.windings,
            steps: receiver.steps,
            opened: Vec::new(),
            tries: 0,
            placed: Vec::new(),
            taken: BTreeSet::new(),
        };
        // The ends come first, since no connection may cover them.
        for phase in 0..sensor.phases as usize {
            let u = phase * sensor.windings as usize;
            search.taken.insert((u, 0));
            search.opened.push((u, search.inner_via(u, 0)));
        }
        let groups = search.apart();
        if search.place(0, 2 * sensor.windings - 1, groups) {
            return Ok(Self {
                rings: search.placed,
                opened: search.opened,
            });
        }
        let message = format!(
            "The {} windings of {} phases cannot be connected without a crossing. Take a shorter period or fewer windings.",
            sensor.windings, sensor.phases
        );
        let problem = error("windings", "sensor.no-connection", message);
        Err(problem.about("period").into())
    }

    /// Whether the via of a contour at this angle is taken out.
    pub fn takes(&self, u: usize, n: i64, steps: i64) -> bool {
        let ends = self.rings.iter().flat_map(|r| {
            let [a, b] = r.contours;
            let [n_a, n_b] = r.angles;
            [(a, n_a.rem_euclid(steps)), (b, n_b.rem_euclid(steps))]
        });
        ends.chain(self.opened.iter().copied())
            .any(|end| end == (u, n))
    }

    /// How deep a connection is: below all that lie within it.
    fn level(&self, ring: &Ring, steps: i64) -> usize {
        let others = self.rings.iter().filter(|other| *other != ring);
        others
            .filter(|other| relation(ring.span(), other.span(), steps) == Relation::Contains)
            .count()
    }

    pub fn draw(
        &self,
        sensor: &Sensor,
        receiver: &Receiver,
        out: &mut Layout,
    ) -> Result<(), Box<Diagnostic>> {
        let inner = sensor.inner_radius();
        for ring in &self.rings {
            let level = self.level(ring, receiver.steps);
            let radius = ring_radius(sensor, level);
            if radius <= 0.0 {
                let message = "The connections of the windings have no room inside. Take a larger inner diameter or fewer \
                               windings.";
                let problem = error("inner_diameter", "sensor.no-room-inside", message);
                return Err(problem.about("windings").into());
            }
            let net = out.net(&coil_name(ring.phase, sensor.phases));
            let [a, b] = ring.contours;
            let [from, to] = ring.angles.map(|n| receiver.angle(n as f64));
            let own = Trace::new(format!("connection {a}-{b}"));
            let joined = |u: usize| {
                let contour = receiver.contours.get(u);
                contour.map_or_else(|| own.clone(), |c| own.and(&c.trace))
            };
            for layer in LAYERS {
                let wire = |trace: Trace| Wire {
                    layer,
                    width: sensor.rules.trace_width,
                    net,
                    trace,
                };
                let radial = |angle| [Vec2::polar(inner, angle), Vec2::polar(radius, angle)];
                out.lines(&radial(from), &wire(joined(a)));
                out.arc(Vec2::ZERO, radius, from, to, &wire(own.clone()));
                out.lines(&radial(to), &wire(joined(b)));
            }
        }
        // The ends stay where the coil was opened: at one place on opposite layers.
        for (phase, &(u, n)) in self.opened.iter().enumerate() {
            let Some(contour) = receiver.contours.get(u) else {
                continue;
            };
            let net = out.net(&coil_name(phase, sensor.phases));
            for (layer, common) in LAYERS.into_iter().zip([false, true]) {
                let (pad, name) = receiver_end(phase, common, sensor);
                out.ends.push(End {
                    pad,
                    name,
                    position: Vec2::polar(inner, receiver.angle(n as f64)),
                    diameter: sensor.receiver_pad(),
                    drill: None,
                    layer,
                    net,
                    trace: contour.trace.clone(),
                });
            }
        }
        Ok(())
    }
}

/// The radius of the connections that have `level` others within them.
pub(crate) fn ring_radius(sensor: &Sensor, level: usize) -> f64 {
    sensor.inner_radius() - sensor.rules.via_reach() - level as f64 * sensor.rules.pitch()
}

/// Connects coils that are a part of a turn, and gives them their ends.
///
/// The two sides of a winding meet at both ends of the arc, on opposite layers, so a via joins them. The next winding is
/// one step further. A short track in the gap between the coils goes there.
pub(crate) fn join_open(sensor: &Sensor, receiver: &Receiver, out: &mut Layout) {
    let count = sensor.windings as usize;
    let rules = &sensor.rules;
    for phase in 0..sensor.phases as usize {
        let net = out.net(&coil_name(phase, sensor.phases));
        let side = |winding: usize, negative: bool| {
            let u = phase * count + winding + if negative { receiver.windings } else { 0 };
            receiver.contours.get(u)
        };
        // From the positive side of the first winding to the negative side of the last, in turn at both ends.
        let chain = (0..count).flat_map(|w| [(w, false), (w, true)]);
        let chain: Vec<_> = chain.filter_map(|(w, n)| side(w, n)).collect();
        for (index, pair) in chain.windows(2).enumerate() {
            let &[a, b] = pair else { continue };
            let tip = if index % 2 == 0 {
                Tip::Finish
            } else {
                Tip::Start
            };
            let (Some((n_a, from, layer_a)), Some((n_b, to, layer_b))) = (a.tip(tip), b.tip(tip))
            else {
                continue;
            };
            let trace = Trace::new(format!("connection {}-{}", a.u, b.u))
                .and(&a.trace)
                .and(&b.trace);
            let mut via = |position| {
                out.vias.push(Via {
                    position,
                    diameter: rules.via_diameter,
                    drill: rules.via_drill,
                    net,
                    trace: trace.clone(),
                });
            };
            if from.distance(to) < 1e-9 {
                via(from);
                continue;
            }
            let angle = receiver.angle(f64::midpoint(n_a, n_b));
            let middle = Vec2::polar(sensor.mean_radius(), angle);
            if layer_a != layer_b {
                via(middle);
            }
            for (layer, ends) in [(layer_a, [from, middle]), (layer_b, [middle, to])] {
                let wire = Wire {
                    layer,
                    width: rules.trace_width,
                    net,
                    trace: trace.clone(),
                };
                out.lines(&ends, &wire);
            }
        }
        // The chain has an even number of sides, so both of its ends are at the start of the arc.
        let ends = [chain.first(), chain.last()].into_iter().flatten();
        for (contour, common) in ends.zip([false, true]) {
            let Some((_, position, layer)) = contour.tip(Tip::Start) else {
                continue;
            };
            let (pad, name) = receiver_end(phase, common, sensor);
            out.ends.push(End {
                pad,
                name,
                position,
                diameter: sensor.receiver_pad(),
                drill: None,
                layer,
                net,
                trace: contour.trace.clone(),
            });
        }
    }
}
