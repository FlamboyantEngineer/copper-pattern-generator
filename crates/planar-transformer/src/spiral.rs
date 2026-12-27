//! Spirals around each pillar.
//!
//! A spiral is drawn in a frame of its own: `normal` points from the middle of the pillar to the side where turns begin
//! and `tangent` the way it goes on.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use copper_layout::Vec2;
use ecad_model::Diagnostic;

use crate::core::{Opening, Pillars, inner_via};
use crate::stack::Sheet;
use crate::strand::{Coil, Strand};
use crate::transformer::{Pattern, Side, Transformer};
use crate::units::{snap, um, up};

/// The distance from the core of a pillar to the turns of a layer, in micrometres.
#[derive(Debug, Clone, Copy)]
struct Rings {
    /// To the middle of the track where the first turn begins.
    first: i64,
    /// From one turn to the next.
    pitch: i64,
    turns: u32,
    /// The room a stepped spiral leaves for the step of its first turn.
    step: i64,
    /// The grid of the corners.
    grid: i64,
}

impl Rings {
    fn last(&self) -> i64 {
        self.first + self.pitch * i64::from(self.turns) + self.step
    }
}

/// All spirals of the stack.
///
/// # Errors
///
/// `transformer.too-many-turns` when they do not fit between the pillars.
pub(crate) fn coils(
    of: &Transformer,
    pillars: &Pillars,
    sheets: &[Sheet],
) -> Result<Vec<Coil>, Vec<Diagnostic>> {
    let Some(shape) = pillars.wound.first() else {
        return Ok(Vec::new());
    };
    let used = || {
        sheets
            .iter()
            .enumerate()
            .filter(|(_, s)| s.winding.is_some())
    };
    let rings: Vec<_> = used()
        .map(|(index, sheet)| (index, sheet, rings(of, shape, sheets, index, sheet)))
        .collect();
    let mut problems = Vec::new();
    for &(index, sheet, rings) in &rings {
        for (axis, count) in [(0, pillars.columns), (1, pillars.rows)] {
            let reach = shape.half[axis] + rings.last() + sheet.width / 2;
            let room = pillars.pitch[axis];
            if count > 1 && 2 * reach + sheet.clearance > room {
                let message = format!(
                    "{} turns on layer {} reach {} mm from the middle of a pillar, and the next pillar with its turns is \
                     only {} mm away. Take fewer turns, a narrower track or a larger pitch.",
                    rings.turns,
                    index + 1,
                    reach as f64 / 1000.0,
                    room as f64 / 1000.0
                );
                let note = Diagnostic::error("transformer.too-many-turns", message);
                problems.push(note.about("layers").about(["pitch_x", "pitch_y"][axis]));
                break;
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    // Vias go through all layers, so an outer one is outside the turns of every layer.
    let via = um(of.rules.via_diameter);
    let grid = um(of.rules.grid);
    let beyond = |(_, sheet, rings): &(usize, &Sheet, Rings)| {
        rings.last() + up(sheet.width / 2 + sheet.clearance + via / 2, grid)
    };
    let outer_via = rings.iter().map(beyond).max().unwrap_or_default();

    let mut out = Vec::new();
    for (layer, sheet, rings) in rings {
        for (index, pillar) in pillars.wound.iter().enumerate() {
            let clockwise = sheet.mirror[0] == sheet.mirror[1];
            let sense = if clockwise { -4 } else { 4 };
            let mut quarters = vec![0; pillars.wound.len()];
            if let Some(own) = quarters.get_mut(index) {
                *own = sense * rings.turns as i32;
            }
            let name = if pillars.wound.len() > 1 {
                format!("L{}.{}", layer + 1, index + 1)
            } else {
                format!("L{}", layer + 1)
            };
            out.push(Coil {
                name,
                winding: sheet.winding.unwrap_or_default(),
                layer,
                strands: vec![strand(of, pillar, sheet, rings, outer_via, clockwise)],
                reach: (rings.turns > 1).then_some((rings.pitch - sheet.clearance) / 2),
                quarters,
                vias: sheet.via_side.is_some(),
            });
        }
    }
    Ok(out)
}

fn rings(
    of: &Transformer,
    shape: &Opening,
    sheets: &[Sheet],
    index: usize,
    sheet: &Sheet,
) -> Rings {
    let grid = um(of.rules.grid);
    let via = um(of.rules.via_diameter);
    let copper_gap = um(of.copper_gap);
    let half = sheet.width / 2;
    let stepped = matches!(of.pattern, Pattern::SteppedSpiral(_));
    // A curve is measured by chords up to 1 µm beside it, and there is one on both sides of the gap.
    let mut apart = sheet.width + sheet.clearance + 2;
    if stepped {
        // A step goes one pitch out over two along the side, which brings it closer to the turn it leaves by √5 / 2.
        apart = (apart as f64 * 5_f64.sqrt() / 2.0).ceil() as i64;
    }
    let pitch = up(apart, grid);
    let mut first = up(shape.radius + copper_gap + half, grid) + grid;
    let mut fine = grid;
    let hole = inner_via(shape, copper_gap, via, grid);
    if sheet.via_side.is_some() {
        // The first turn begins flush with the outside of its via.
        let offset = if via / 2 >= half {
            via / 2 - half
        } else {
            via / 2 + half
        };
        first = hole + offset;
        fine = divisor(grid, offset);
    }
    let others = sheets
        .iter()
        .enumerate()
        .any(|(other, s)| other != index && s.winding.is_some() && s.via_side.is_some());
    if others {
        first = first.max(up(hole + via / 2 + sheet.clearance + half + 1, grid));
    }
    Rings {
        first,
        pitch,
        turns: sheet.turns,
        step: if stepped && sheet.via_side.is_some() && sheet.turns > 1 {
            pitch
        } else {
            0
        },
        grid: fine,
    }
}

const fn divisor(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// One spiral around one pillar.
fn strand(
    of: &Transformer,
    pillar: &Opening,
    sheet: &Sheet,
    rings: Rings,
    outer_via: i64,
    clockwise: bool,
) -> Strand {
    let side = match (sheet.via_side, of.pattern) {
        (Some(side), _) | (None, Pattern::SteppedSpiral(side)) => side,
        (None, Pattern::Spiral | Pattern::Serpentine) => Side::Right,
    };
    let frame = Frame::new(pillar, side, clockwise, rings.grid);
    let stepped = matches!(of.pattern, Pattern::SteppedSpiral(_));
    let Rings {
        first,
        pitch,
        turns,
        step,
        ..
    } = rings;
    let first = first as f64;
    let pitch_f = pitch as f64;
    if sheet.via_side.is_none() {
        let mut pen = Pen::new(frame);
        if stepped {
            pen.stepped(turns, first, pitch_f, 0.0);
        } else {
            pen.smooth(turns, first, pitch_f, 0.0);
        }
        return pen.finish(pillar);
    }

    let grid = um(of.rules.grid);
    let via = um(of.rules.via_diameter);
    let inner = inner_via(pillar, um(of.copper_gap), via, grid);
    let last = rings.last();
    let gap = up(sheet.width / 2 + sheet.clearance + via / 2, grid);
    let wanted = if of.lead_radius > 0.0 {
        um(of.lead_radius)
    } else {
        sheet.width
    };
    let bend = up(wanted, grid).min(gap).min(last) as f64;
    let mut pen = Pen::new(frame);
    pen.line(frame.normal + inner as f64, 0.0);
    // The lead goes straight out to the first turn.
    pen.line(frame.normal + first, 0.0);
    let leads = pen.pieces();
    if stepped && turns > 1 {
        // The first turn grows all the time, so that no step crosses the lead.
        pen.smooth(1, first, pitch_f, 0.0);
        pen.stepped(turns - 1, first + pitch_f + step as f64, pitch_f, bend);
    } else {
        pen.smooth(turns, first, pitch_f, bend);
    }
    let from = frame.normal + frame.along(last as f64, bend);
    let center = frame.point(from + bend, -bend);
    let to = frame.point(from + bend, 0.0);
    let mut strand = pen.finish(pillar);
    let turned = strand.pieces.len();
    strand.arc(center, to, !clockwise);
    strand.line(frame.point(frame.normal + outer_via as f64, 0.0));
    strand.leads = [leads, strand.pieces.len() - turned];
    strand
}

/// The directions of a spiral.
#[derive(Debug, Clone, Copy)]
struct Frame {
    center: Vec2,
    out: Vec2,
    on: Vec2,
    /// Half the core of the pillar along `out`.
    normal: f64,
    /// Half the core of the pillar along `on`.
    tangent: f64,
    grid: i64,
}

impl Frame {
    fn new(pillar: &Opening, side: Side, clockwise: bool, grid: i64) -> Self {
        let (out, on) = match side {
            Side::Top => ((0.0, 1.0), (1.0, 0.0)),
            Side::Left => ((-1.0, 0.0), (0.0, 1.0)),
            Side::Bottom => ((0.0, -1.0), (-1.0, 0.0)),
            Side::Right => ((1.0, 0.0), (0.0, -1.0)),
        };
        let [x, y] = pillar.half.map(|half| half as f64);
        let (normal, tangent) = match side {
            Side::Top | Side::Bottom => (y, x),
            Side::Left | Side::Right => (x, y),
        };
        Self {
            center: pillar.center,
            out: Vec2::new(out.0, out.1),
            on: Vec2::new(on.0, on.1) * if clockwise { 1.0 } else { -1.0 },
            normal,
            tangent,
            grid,
        }
    }

    fn point(&self, normal: f64, tangent: f64) -> Vec2 {
        let p = self.center + self.out * normal + self.on * tangent;
        Vec2::new(snap(p.x, self.grid), snap(p.y, self.grid))
    }

    /// How far a turn of `radius` is from the core at `beside` of the middle of the side.
    fn along(&self, radius: f64, beside: f64) -> f64 {
        let corner = (beside - self.tangent).max(0.0);
        (radius * radius - corner * corner).max(0.0).sqrt()
    }
}

struct Pen {
    frame: Frame,
    strand: Option<Strand>,
}

impl Pen {
    const fn new(frame: Frame) -> Self {
        Self {
            frame,
            strand: None,
        }
    }

    fn pieces(&self) -> usize {
        self.strand.as_ref().map_or(0, |strand| strand.pieces.len())
    }

    fn finish(self, pillar: &Opening) -> Strand {
        self.strand.unwrap_or_else(|| Strand::new(pillar.center))
    }

    fn line(&mut self, normal: f64, tangent: f64) {
        let to = self.frame.point(normal, tangent);
        match &mut self.strand {
            Some(strand) => strand.line(to),
            None => self.strand = Some(Strand::new(to)),
        }
    }

    /// A bend around a corner of the core from one angle to another while the radius grows.
    fn corner(&mut self, normal: f64, tangent: f64, [from, to]: [f64; 2], [start, end]: [f64; 2]) {
        if to <= from {
            return;
        }
        let bow = 4.0 / 3.0 * ((to - from) / 4.0).tan();
        let growth = (end - start) / 3.0;
        let at = |radius: f64, angle: f64, ahead: f64| {
            let (sin, cos) = angle.sin_cos();
            let point = Vec2::new(normal, tangent)
                + Vec2::new(cos, sin) * radius
                + Vec2::new(-sin, cos) * ahead;
            self.frame.point(point.x, point.y)
        };
        let a = at(start + growth, from, bow * start);
        let b = at(end - growth, to, -bow * end);
        let to = at(end, to, 0.0);
        if let Some(strand) = &mut self.strand {
            strand.curve(a, b, to);
        }
    }

    /// Turns whose radius grows all the way. With a `bend`, the last one ends that far before the side's middle.
    fn smooth(&mut self, turns: u32, first: f64, pitch: f64, bend: f64) {
        let Frame {
            normal, tangent, ..
        } = self.frame;
        for turn in 0..turns {
            let inner = first + pitch * f64::from(turn);
            let corner = PI * (inner + pitch / 2.0) / 2.0;
            // The radius grows with the way along the four sides and corners.
            let ways = [
                tangent,
                corner,
                normal * 2.0,
                corner,
                tangent * 2.0,
                corner,
                normal * 2.0,
                corner,
                tangent,
            ];
            let all: f64 = ways.iter().sum();
            let mut done = 0.0;
            let mut radii = [inner; 9];
            for (radius, way) in radii.iter_mut().zip(ways) {
                *radius = inner + snap(pitch * done / all, self.frame.grid);
                done += way;
            }
            let end = inner + pitch;
            let [r0, r1, r2, r3, r4, r5, r6, r7, r8] = radii;
            self.line(normal + r0, 0.0);
            self.line(normal + r1, tangent);
            self.corner(normal, tangent, [0.0, FRAC_PI_2], [r1, r2]);
            self.line(-normal, tangent + r3);
            self.corner(-normal, tangent, [FRAC_PI_2, PI], [r3, r4]);
            self.line(-normal - r5, -tangent);
            self.corner(-normal, -tangent, [PI, 1.5 * PI], [r5, r6]);
            self.line(normal, -tangent - r7);
            if turn + 1 == turns && bend > 0.0 {
                let short = ((bend - tangent).max(0.0) / end).min(1.0).asin();
                self.corner(normal, -tangent, [1.5 * PI, TAU - short], [r7, end]);
                if bend < tangent {
                    self.line(normal + end, -bend);
                }
            } else {
                self.corner(normal, -tangent, [1.5 * PI, TAU], [r7, r8]);
                self.line(normal + end, 0.0);
            }
        }
    }

    /// Turns of one radius each with a step to the next. With a `bend`, the last one ends that far before the side's
    /// middle.
    fn stepped(&mut self, turns: u32, first: f64, pitch: f64, bend: f64) {
        let Frame {
            normal, tangent, ..
        } = self.frame;
        // So far on both sides of the middle, the step keeps the clearance to the turn it leaves.
        let gap = pitch;
        for turn in 0..turns {
            let radius = first + pitch * f64::from(turn);
            let round = [radius; 2];
            let short = ((gap - tangent).max(0.0) / radius).min(1.0).asin();
            self.line(normal + self.frame.along(radius, gap), gap);
            if gap < tangent {
                self.line(normal + radius, tangent);
            }
            self.corner(normal, tangent, [short, FRAC_PI_2], round);
            self.line(-normal, tangent + radius);
            self.corner(-normal, tangent, [FRAC_PI_2, PI], round);
            self.line(-normal - radius, -tangent);
            self.corner(-normal, -tangent, [PI, 1.5 * PI], round);
            self.line(normal, -tangent - radius);
            self.corner(normal, -tangent, [1.5 * PI, TAU - short], round);
            if gap < tangent {
                self.line(normal + radius, -gap);
            }
            let next = radius + pitch;
            if turn + 1 == turns && bend > 0.0 {
                self.line(normal + self.frame.along(next, bend), -bend);
            } else {
                self.line(normal + self.frame.along(next, gap), gap);
            }
        }
    }
}
