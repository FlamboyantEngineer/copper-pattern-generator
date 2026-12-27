//! The excitation coil: turns outside the receiver coils, and for a part of a turn loops around them.
//!
//! With two layers the second is wound from the outside in. It begins where the first ended and one via joins them.

use std::f64::consts::{PI, TAU};

use copper_layout::{End, Layout, Path, Trace, Vec2, Via, Wire};
use ecad_model::Diagnostic;
use ecad_model::layer::Layer;

use crate::Sensor;
use crate::sensor::error;

pub(crate) const NET: &str = "TX";
/// The pad at its end.
pub(crate) const LAST: &str = "TX-";

/// A place on the coil that can be connected.
#[derive(Debug, Clone)]
struct Spot {
    position: Vec2,
    layer: Layer,
    trace: Trace,
}

/// The distance between the coils that also keeps the vias of the receiver clear.
pub(crate) fn gap(sensor: &Sensor) -> f64 {
    sensor.excitation_gap.max(sensor.rules.via_reach())
}

fn outer_turn(sensor: &Sensor, turn: usize) -> f64 {
    sensor.outer_radius() + gap(sensor) + turn as f64 * sensor.rules.pitch()
}

fn inner_turn(sensor: &Sensor, turn: usize, from: f64) -> f64 {
    from - gap(sensor) - turn as f64 * sensor.rules.pitch()
}

/// The radii of all turns, for the inductance.
pub(crate) fn turn_radii(sensor: &Sensor) -> Vec<f64> {
    let turns = 0..sensor.excitation_turns as usize;
    let mut radii: Vec<f64> = turns.clone().map(|t| outer_turn(sensor, t)).collect();
    if !sensor.is_full_turn() {
        radii.extend(turns.map(|t| inner_turn(sensor, t, sensor.inner_radius())));
    }
    radii.retain(|&r| r > 0.0);
    radii
}

/// Half the angle of the gap where the coil goes from one turn to the next. The pads of its ends are clear of each other.
fn gap_angle(sensor: &Sensor, radius: f64) -> f64 {
    let rules = &sensor.rules;
    let arc = (2.0 * rules.pitch()).max(sensor.excitation_pad() + rules.clearance);
    arc / radius.max(1e-6)
}

/// The boundary between turns that is the middle of the coil.
pub(crate) fn tap_turn(sensor: &Sensor) -> u32 {
    (sensor.excitation_total_turns() / 2).max(1)
}

fn layers(sensor: &Sensor) -> Vec<Layer> {
    let both = [Layer::TOP_COPPER, Layer::BOTTOM_COPPER];
    both.into_iter()
        .take(sensor.excitation_layers() as usize)
        .collect()
}

/// The turns of a layer in the order of the winding.
fn order(sensor: &Sensor, level: usize) -> Vec<usize> {
    let turns = 0..sensor.excitation_turns as usize;
    if level.is_multiple_of(2) {
        turns.collect()
    } else {
        turns.rev().collect()
    }
}

/// The trace of one turn. Each has its own, so that the check of clearances compares neighbours.
fn turn_trace(level: usize, turn: usize) -> Trace {
    Trace::new(format!("excitation layer {} turn {}", level + 1, turn + 1))
}

/// The coil as it is drawn.
struct Winding<'a> {
    sensor: &'a Sensor,
    out: &'a mut Layout,
    net: usize,
    /// The places between two turns.
    between: Vec<Spot>,
    first: Option<Spot>,
    last: Option<Spot>,
}

impl<'a> Winding<'a> {
    fn new(sensor: &'a Sensor, out: &'a mut Layout) -> Self {
        let net = out.net(NET);
        Self {
            sensor,
            out,
            net,
            between: Vec::new(),
            first: None,
            last: None,
        }
    }

    fn wire(&self, layer: Layer, trace: &Trace) -> Wire {
        Wire {
            layer,
            width: self.sensor.rules.trace_width,
            net: self.net,
            trace: trace.clone(),
        }
    }

    fn line(&mut self, from: Vec2, to: Vec2, layer: Layer, trace: &Trace) {
        let wire = self.wire(layer, trace);
        self.out.lines(&[from, to], &wire);
    }

    fn arc(&mut self, radius: f64, from: f64, to: f64, layer: Layer, trace: &Trace) {
        let wire = self.wire(layer, trace);
        self.out.arc(Vec2::ZERO, radius, from, to, &wire);
    }

    fn corner(&mut self, corner: Option<&Corner>, layer: Layer, trace: &Trace) {
        if let Some(corner) = corner {
            let wire = self.wire(layer, trace);
            self.out.wires.push((corner.path, wire));
        }
    }

    fn via(&mut self, position: Vec2, trace: Trace) {
        self.out.vias.push(Via {
            position,
            diameter: self.sensor.rules.via_diameter,
            drill: self.sensor.rules.via_drill,
            net: self.net,
            trace,
        });
    }

    /// The pads of the two ends and of the middle.
    fn finish(self) {
        let tap = self.sensor.excitation_center_tap.then(|| {
            let last = self.between.len().saturating_sub(1);
            let at = (tap_turn(self.sensor) as usize - 1).min(last);
            self.between.get(at).cloned()
        });
        let ends = [
            ("TX+", "TX start", self.first),
            ("TX-", "TX end", self.last),
            ("TXCT", "TX centre tap", tap.flatten()),
        ];
        for (pad, name, spot) in ends {
            if let Some(spot) = spot {
                self.out.ends.push(End {
                    pad: pad.to_owned(),
                    name: name.to_owned(),
                    position: spot.position,
                    diameter: self.sensor.excitation_pad(),
                    drill: None,
                    layer: spot.layer,
                    net: self.net,
                    trace: spot.trace,
                });
            }
        }
    }
}

/// Draws the coil. `innermost` is the least radius the receiver coils use and `span` the angles they cover.
pub(crate) fn draw(
    sensor: &Sensor,
    innermost: f64,
    span: [f64; 2],
    out: &mut Layout,
) -> Result<(), Box<Diagnostic>> {
    if sensor.is_full_turn() {
        draw_turns(sensor, out);
        Ok(())
    } else {
        draw_loops(sensor, innermost, span, out)
    }
}

fn draw_turns(sensor: &Sensor, out: &mut Layout) {
    let layers = layers(sensor);
    let start = sensor.start();
    // One angle for all turns, that of the innermost. So every layer is the one before turned by the gap, and begins
    // exactly where that ended.
    let gap = gap_angle(sensor, outer_turn(sensor, 0));
    let mut coil = Winding::new(sensor, out);
    let mut end_before: Option<(Vec2, Layer, Trace)> = None;
    for (level, &layer) in layers.iter().enumerate() {
        let shift = -2.0 * gap * level as f64;
        let (from, to) = (start + gap + shift, start + TAU - gap + shift);
        let order = order(sensor, level);
        for (place, &turn) in order.iter().enumerate() {
            let radius = outer_turn(sensor, turn);
            let trace = turn_trace(level, turn);
            coil.arc(radius, from, to, layer, &trace);
            let begin = Vec2::polar(radius, from);
            let end = Vec2::polar(radius, to);
            if let Some((junction, lower, before)) = end_before.take() {
                // A via is wider than a track. It goes out of the coil as far as the turn below needs.
                let rules = &sensor.rules;
                let outside = (rules.via_reach() - rules.pitch()).max(0.0);
                let seat = Vec2::polar(radius + outside, junction.angle());
                let joined = before.and(&trace);
                for layer in [lower, layer] {
                    coil.line(junction, seat, layer, &joined);
                }
                coil.via(seat, joined);
            }
            if coil.first.is_none() {
                coil.first = Some(Spot {
                    position: begin,
                    layer,
                    trace: trace.clone(),
                });
            }
            if let Some(&next) = order.get(place + 1) {
                let joined = trace.and(&turn_trace(level, next));
                let over = Vec2::polar(outer_turn(sensor, next), from);
                coil.line(end, over, layer, &joined);
                coil.between.push(Spot {
                    position: end,
                    layer,
                    trace: joined,
                });
            } else {
                end_before = Some((end, layer, trace.clone()));
                coil.last = Some(Spot {
                    position: end,
                    layer,
                    trace,
                });
            }
        }
    }
    coil.finish();
}

/// The shape of the loops around a part of a turn.
///
/// The loops are one family of parallel lines: arcs around the middle, and at both ends straight tracks that are a pitch
/// apart. The corners of all loops are around the same centres, so they are a pitch apart too.
struct Loops {
    outer: Vec<f64>,
    inner: Vec<f64>,
    pitch: f64,
    low: f64,
    high: f64,
    corner: f64,
}

impl Loops {
    /// What line `index` is turned by at a radius, so that it stays its distance from the first. An angle that is the
    /// distance divided by the radius would bring leaning lines too close.
    fn offset(&self, index: usize, radius: f64) -> f64 {
        (index as f64 * self.pitch / radius.max(1e-6))
            .min(1.0)
            .asin()
    }

    fn low_at(&self, index: usize, radius: f64) -> f64 {
        self.low - self.offset(index, radius)
    }

    fn high_at(&self, index: usize, radius: f64) -> f64 {
        self.high + self.offset(index, radius)
    }

    fn low_point(&self, index: usize, radius: f64) -> Vec2 {
        Vec2::polar(radius, self.low_at(index, radius))
    }

    fn outer(&self, turn: usize) -> f64 {
        self.outer.get(turn).copied().unwrap_or_default()
    }

    fn inner(&self, turn: usize) -> f64 {
        self.inner.get(turn).copied().unwrap_or_default()
    }

    /// The straight track at the end of the arc.
    fn crossing(&self, turn: usize) -> [Vec2; 2] {
        let at = |radius| Vec2::polar(radius, self.high_at(turn, radius));
        [at(self.outer(turn)), at(self.inner(turn))]
    }

    /// Two points of line `index` at the start of the arc.
    fn low_line(&self, index: usize) -> [Vec2; 2] {
        let last = self.outer.len().saturating_sub(1);
        [self.inner(last), self.outer(last)].map(|radius| self.low_point(index, radius))
    }

    /// The radius of the corners of the innermost loop.
    fn bend(&self) -> f64 {
        let (outer, inner) = (self.outer(0), self.inner(0));
        self.corner.min((outer - inner).min(outer) * 0.4)
    }
}

/// How the start of a loop's arcs and the step to the next loop share the lines at the start of the arc.
struct Steps {
    /// The line that the outer and the inner arc of each turn start at.
    outer_line: Vec<usize>,
    inner_line: Vec<usize>,
}

impl Steps {
    /// The step from a turn to the next goes along the line of the wider one, which has room beside it.
    fn new(order: &[usize]) -> Self {
        let mut outer_line: Vec<usize> = (0..order.len()).collect();
        let mut inner_line = outer_line.clone();
        let mut set = |lines: Inner, turn: usize, line: usize| {
            let lines = match lines {
                Inner::Yes => &mut inner_line,
                Inner::No => &mut outer_line,
            };
            if let Some(entry) = lines.get_mut(turn) {
                *entry = line;
            }
        };
        for pair in order.windows(2) {
            if let &[turn, next] = pair {
                if next > turn {
                    set(Inner::Yes, turn, next);
                } else {
                    set(Inner::No, next, turn);
                }
            }
        }
        // The two open ends have no step. They stop where the lines of the others say, or the first arc would reach
        // into the corner of a step beside it.
        if let (&[first, second, ..], &[.., before, last]) = (order, order) {
            let out = second > first;
            let lead = first.max(second);
            let tail = before.max(last);
            set(Inner::No, first, if out { lead - 1 } else { lead + 1 });
            set(Inner::Yes, last, if out { tail + 1 } else { tail - 1 });
        }
        Self {
            outer_line,
            inner_line,
        }
    }
}

enum Inner {
    Yes,
    No,
}

fn draw_loops(
    sensor: &Sensor,
    innermost: f64,
    [low, high]: [f64; 2],
    out: &mut Layout,
) -> Result<(), Box<Diagnostic>> {
    let turns = 0..sensor.excitation_turns as usize;
    let base = sensor.inner_radius().min(innermost);
    // The straight tracks are just beside the receiver coils.
    let guard = gap_angle(sensor, sensor.outer_radius()) * 2.0;
    let loops = Loops {
        outer: turns.clone().map(|t| outer_turn(sensor, t)).collect(),
        inner: turns.map(|t| inner_turn(sensor, t, base)).collect(),
        pitch: sensor.rules.pitch(),
        low: low - guard,
        high: high + guard,
        corner: sensor.excitation_corner_radius,
    };
    if loops.inner.iter().any(|&r| r <= 0.0) {
        let message = "The excitation coil has no room inside. Take a larger inner diameter or fewer excitation turns.";
        let problem = error("inner_diameter", "sensor.no-room-inside", message);
        return Err(problem.about("excitation_turns").into());
    }
    if loops.high - loops.low >= TAU {
        let message = "The ends of the excitation coil meet. Take a shorter arc or a full turn.";
        return Err(error("arc", "sensor.arc", message).into());
    }
    let mut coil = Winding::new(sensor, out);
    let layers = layers(sensor);
    for level in 0..layers.len() {
        draw_loop_layer(&loops, &layers, level, &mut coil);
    }
    coil.finish();
    Ok(())
}

/// The centres that the corners of all loops are around: at the outer and inner arc of the crossing, and of the steps.
struct Seats {
    top: Option<Vec2>,
    foot: Option<Vec2>,
    leave: Option<Vec2>,
    land: Option<Vec2>,
}

impl Seats {
    fn new(loops: &Loops, outwards: Option<bool>) -> Self {
        let bend = loops.bend();
        let (outer, inner) = (loops.outer(0), loops.inner(0));
        let crossing = loops.crossing(0);
        let near = |ring: f64, angle: f64| Vec2::polar(ring, angle);
        let top = near(outer - bend, loops.high_at(0, outer) - bend / outer);
        let foot = near(inner + bend, loops.high_at(0, inner) - bend / inner);
        // A step goes along the wider loop's line, so which of its ends has that line depends on the direction.
        let lines = outwards.map(|out| if out { [1, 0] } else { [0, 1] });
        let step = |line: usize, radius: f64, ring: f64| {
            let hint = near(ring, loops.low_at(line, radius) + bend / radius);
            seat(ring, loops.low_line(line), bend, hint)
        };
        Self {
            top: seat(outer - bend, crossing, bend, top),
            foot: seat(inner + bend, crossing, bend, foot),
            leave: lines.and_then(|[leave, _]| step(leave, inner, inner + bend)),
            land: lines.and_then(|[_, land]| step(land, outer, outer - bend)),
        }
    }
}

/// An angle on the turn of `base`.
fn turned(base: f64, point: Vec2) -> f64 {
    let by = point.angle() - base;
    base + by - TAU * (by / TAU).round_ties_even()
}

fn draw_loop_layer(loops: &Loops, layers: &[Layer], level: usize, coil: &mut Winding<'_>) {
    let Some(&layer) = layers.get(level) else {
        return;
    };
    let sensor = coil.sensor;
    let order = order(sensor, level);
    let steps = Steps::new(&order);
    let outwards = order.first().zip(order.get(1)).map(|(a, b)| b > a);
    let seats = Seats::new(loops, outwards);
    let line_of = |lines: &[usize], turn: usize| lines.get(turn).copied().unwrap_or(turn);
    // The straight track of a step, from the inner arc of a turn to the outer one of the next.
    let step = |turn: usize, next: usize| {
        let line = turn.max(next);
        [
            loops.low_point(line, loops.inner(turn)),
            loops.low_point(line, loops.outer(next)),
        ]
    };
    for (place, &turn) in order.iter().enumerate() {
        let trace = turn_trace(level, turn);
        let (outer, inner) = (loops.outer(turn), loops.inner(turn));
        let outer_line = line_of(&steps.outer_line, turn);
        let inner_line = line_of(&steps.inner_line, turn);
        let next = order.get(place + 1).copied();
        let before = place.checked_sub(1).and_then(|p| order.get(p)).copied();

        let crossing = loops.crossing(turn);
        let top = Corner::new(seats.top, outer, crossing);
        let foot = Corner::new(seats.foot, inner, crossing);
        // An open end is cut back as if it had a corner, so it is in line with the others.
        let leave = next.map_or_else(|| loops.low_line(inner_line), |next| step(turn, next));
        let leave = Corner::new(seats.leave, inner, leave);
        let land = before.map_or_else(|| loops.low_line(outer_line), |b| step(b, turn));
        let land = Corner::new(seats.land, outer, land);

        let cut = |angle: f64, corner: Option<&Corner>| {
            corner.map_or(angle, |corner| turned(angle, corner.on_arc))
        };
        let outer_low = cut(loops.low_at(outer_line, outer), land.as_ref());
        let outer_high = cut(loops.high_at(turn, outer), top.as_ref());
        let inner_high = cut(loops.high_at(turn, inner), foot.as_ref());
        let inner_low = cut(loops.low_at(inner_line, inner), leave.as_ref());

        // Along the outside, across, and back along the inside.
        coil.arc(outer, outer_low, outer_high, layer, &trace);
        coil.corner(top.as_ref(), layer, &trace);
        let from = top.as_ref().map_or(crossing[0], |c| c.on_line);
        let to = foot.as_ref().map_or(crossing[1], |c| c.on_line);
        coil.line(from, to, layer, &trace);
        coil.corner(foot.as_ref(), layer, &trace);
        coil.arc(inner, inner_high, inner_low, layer, &trace);

        let spot = |position| Spot {
            position,
            layer,
            trace: trace.clone(),
        };
        if coil.first.is_none() {
            coil.first = Some(spot(Vec2::polar(outer, outer_low)));
        }
        coil.last = Some(spot(Vec2::polar(inner, inner_low)));

        let line_start = |corner: Option<&Corner>, line: usize, radius: f64| {
            corner.map_or_else(|| loops.low_point(line, radius), |c| c.on_line)
        };
        if level > 0 && place == 0 {
            // From the layer before, along the line both share.
            let joined = turn_trace(level - 1, turn).and(&trace);
            let seat = loops.low_point(outer_line, handoff_radius(sensor, loops.inner(turn)));
            let end = line_start(land.as_ref(), outer_line, outer);
            coil.line(seat, end, layer, &joined);
            coil.corner(land.as_ref(), layer, &joined);
        }
        if let Some(next) = next {
            let [tail, tip] = step(turn, next);
            let landing = Corner::new(seats.land, loops.outer(next), [tail, tip]);
            let joined = trace.and(&turn_trace(level, next));
            let from = leave.as_ref().map_or(tail, |c| c.on_line);
            let to = landing.as_ref().map_or(tip, |c| c.on_line);
            coil.corner(leave.as_ref(), layer, &joined);
            coil.line(from, to, layer, &joined);
            coil.corner(landing.as_ref(), layer, &joined);
            coil.between.push(Spot {
                position: from,
                layer,
                trace: joined,
            });
        } else if level + 1 < layers.len() {
            let joined = trace.and(&turn_trace(level + 1, turn));
            let seat = loops.low_point(inner_line, handoff_radius(sensor, inner));
            coil.corner(leave.as_ref(), layer, &joined);
            let from = line_start(leave.as_ref(), inner_line, inner);
            coil.line(from, seat, layer, &joined);
            coil.via(seat, joined);
        }
    }
}

/// The radius of the via between the layers: as far below the innermost loop as its clearance needs.
fn handoff_radius(sensor: &Sensor, inner: f64) -> f64 {
    let pitch = sensor.rules.pitch();
    let reach = sensor.rules.via_reach();
    let drop = (reach * reach - pitch * pitch).max(0.0).sqrt() - pitch;
    (inner - drop.max(0.0)).max(1e-3)
}

/// The centre of a corner: `offset` beside a straight line and at the distance `ring` from the middle. Of the four such
/// places it is the one nearest to `hint`.
fn seat(ring: f64, [a, b]: [Vec2; 2], offset: f64, hint: Vec2) -> Option<Vec2> {
    let along = (b - a).unit()?;
    let across = Vec2::new(-along.y, along.x);
    let mut best: Option<(f64, Vec2)> = None;
    for side in [offset, -offset] {
        let shifted = a + across * side;
        let foot = shifted - along * shifted.dot(along);
        let left = ring * ring - foot.dot(foot);
        if left < 0.0 {
            continue;
        }
        for way in [left.sqrt(), -left.sqrt()] {
            let point = foot + along * way;
            let distance = point.distance(hint);
            if best.is_none_or(|(least, _)| distance < least) {
                best = Some((distance, point));
            }
        }
    }
    best.map(|(_, point)| point)
}

/// A rounded corner between an arc around the middle and a straight line.
#[derive(Debug, Clone, Copy)]
struct Corner {
    on_arc: Vec2,
    on_line: Vec2,
    path: Path,
}

impl Corner {
    /// The corner around `seat` between the arc of a radius and a line. The radius of the corner follows from the seat, so
    /// loops with one seat have corners around one centre.
    fn new(seat: Option<Vec2>, arc: f64, [a, b]: [Vec2; 2]) -> Option<Self> {
        let center = seat?;
        let reach = center.length();
        let radius = (arc - reach).abs();
        if reach < 1e-9 || radius < 1e-9 {
            return None;
        }
        let on_arc = center * (arc / reach);
        let along = (b - a).unit()?;
        let on_line = a + along * (center - a).dot(along);
        let start = (on_arc - center).angle();
        let sweep = (on_line - center).angle() - start;
        let sweep = sweep - TAU * (sweep / TAU).round_ties_even();
        // At half a turn the two ends are opposite, which is no corner.
        if PI - sweep.abs() < 1e-9 {
            return None;
        }
        let path = Path::Arc {
            center,
            radius,
            start,
            sweep,
        };
        Some(Self {
            on_arc,
            on_line,
            path,
        })
    }
}
