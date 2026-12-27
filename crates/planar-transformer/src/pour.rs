//! Copper as wide as there is room for.
//!
//! Each conductor is a row of samples, and each sample has a width to the left and to the right of its travel.

use std::collections::HashMap;

use copper_layout::{Path, Vec2, distance};

use crate::board::Edge;
use crate::core::Pillars;
use crate::strand::{Coil, Strand};

/// Samples so close along the conductor are not another turn of it.
const NEIGHBOURS: usize = 12;
/// What rounding may take, in micrometres.
const GUARD: i64 = 2;
/// The steps in which the extra width is taken back.
const STEPS: i64 = 1024;
/// How much less than the clearance is still the clearance, in micrometres.
const EXACT: f64 = 1e-6;
/// The same for tracks, whose curves are measured along chords.
const MEASURED: f64 = 4.0;

/// What limits the copper of a layer, in micrometres.
pub(crate) struct Limits<'a> {
    pub(crate) pillars: &'a Pillars,
    /// The least distance to the opening of a pillar.
    pub(crate) copper_gap: i64,
    pub(crate) edge: Option<&'a Edge>,
    /// The width of the track without extra copper.
    pub(crate) width: i64,
    pub(crate) clearance: i64,
    /// The middles of vias with the place of the coil among those of the layer that may touch them.
    pub(crate) vias: &'a [(Option<usize>, Vec2)],
    pub(crate) via_radius: i64,
}

/// The turns of a conductor as filled copper, without its leads.
#[derive(Debug, Clone)]
pub(crate) struct Fill {
    /// Its edge.
    pub(crate) outline: Vec<Vec2>,
    /// The length along its middle over the width, whose product with the resistance of a square is the resistance.
    pub(crate) squares: f64,
}

/// The conductors of a layer, and whether they keep the clearance everywhere. A conductor is never narrower than its
/// track.
pub(crate) fn fill(coils: &[&Coil], limits: &Limits<'_>) -> (Vec<Vec<Fill>>, bool) {
    let mut drafts = Vec::new();
    let strands: Vec<(usize, &Coil, Samples)> = coils
        .iter()
        .enumerate()
        .flat_map(|(index, coil)| {
            let strands = coil.strands.iter();
            strands.map(move |strand| (index, *coil, samples(strand)))
        })
        .collect();
    let mut near = Near::default();
    for (own, (.., samples)) in strands.iter().enumerate() {
        near.add(own, &samples.all);
    }
    for (own, (index, coil, samples)) in strands.iter().enumerate() {
        let vias = limits.vias.iter();
        let vias: Vec<_> = vias
            .filter_map(|(of, at)| (*of != Some(*index)).then_some(*at))
            .collect();
        let draft = Draft::new((own, samples), &near, &vias, coil.reach, limits);
        drafts.push((*index, draft));
    }
    // The widths are right at each sample, and the edges between samples can still cross. All conductors of a layer give
    // up the same part of their extra width, so that parallel ones stay alike.
    let nominal = limits.width / 2;
    let safe = |part: i64, tolerance: f64| {
        let outlines: Vec<_> = drafts
            .iter()
            .map(|(_, d)| d.outline(nominal, part))
            .collect();
        let to_vias = (limits.via_radius + limits.clearance) as f64 - tolerance;
        let clear = |(outline, (index, _)): (&Vec<Vec2>, &(usize, Draft<'_>))| {
            let others = limits.vias.iter().filter(|(of, _)| *of != Some(*index));
            others.into_iter().all(|(_, via)| {
                let sides = outline.windows(2);
                sides
                    .filter_map(|side| <[Vec2; 2]>::try_from(side).ok())
                    .all(|side| distance(side, [*via; 2]).0 >= to_vias)
            })
        };
        outlines.iter().zip(&drafts).all(clear)
            && apart(&outlines, limits.clearance as f64 - tolerance)
    };
    let part = if safe(STEPS, EXACT) {
        STEPS
    } else {
        let (mut good, mut bad) = (0, STEPS);
        while bad - good > 1 {
            let middle = i64::midpoint(good, bad);
            if safe(middle, EXACT) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        good
    };
    let clear = part > 0 || safe(0, MEASURED);
    let mut out = vec![Vec::new(); coils.len()];
    for (index, draft) in drafts {
        if let Some(out) = out.get_mut(index) {
            out.push(Fill {
                outline: draft.outline(nominal, part),
                squares: draft.squares(nominal, part),
            });
        }
    }
    (out, clear)
}

/// Whole micrometres along a conductor.
struct Samples {
    all: Vec<Vec2>,
    /// The first sample of its turns, after the lead.
    first: usize,
    /// How many samples its turns have.
    count: usize,
}

fn samples(strand: &Strand) -> Samples {
    let mut out: Vec<Vec2> = vec![strand.start];
    let (mut first, mut last) = (0, 0);
    for (index, path) in strand.pieces.iter().enumerate() {
        let points = match *path {
            Path::Line { .. } | Path::Curve(_) => path.points(1.0),
            // A sample every 4° at least.
            Path::Arc { sweep, .. } => {
                let steps = (sweep.abs().to_degrees() / 4.0 - 1e-9).ceil().max(2.0) as u32;
                (0..=steps)
                    .map(|i| path.at(f64::from(i) / f64::from(steps)))
                    .collect()
            }
        };
        for p in points {
            let p = Vec2::new(p.x.round_ties_even(), p.y.round_ties_even());
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
        if !strand.is_lead(index) {
            last = out.len() - 1;
        } else if last == 0 {
            first = out.len() - 1;
        }
    }
    Samples {
        all: out,
        first,
        count: (last + 1).saturating_sub(first),
    }
}

/// Samples by the square millimetre they are in.
#[derive(Default)]
struct Near(HashMap<[i64; 2], Vec<(usize, usize, Vec2)>>);

impl Near {
    fn cell(v: f64) -> i64 {
        (v / 1000.0).floor() as i64
    }

    fn add(&mut self, own: usize, points: &[Vec2]) {
        for (at, &p) in points.iter().enumerate() {
            let cell = [Self::cell(p.x), Self::cell(p.y)];
            self.0.entry(cell).or_default().push((own, at, p));
        }
    }

    /// The samples of all conductors no more than `reach` away, and some more.
    fn around(&self, p: Vec2, reach: f64) -> impl Iterator<Item = &(usize, usize, Vec2)> {
        let across = Self::cell(p.x - reach)..=Self::cell(p.x + reach);
        let cells = across.flat_map(move |x| {
            (Self::cell(p.y - reach)..=Self::cell(p.y + reach)).map(move |y| [x, y])
        });
        cells.filter_map(|cell| self.0.get(&cell)).flatten()
    }
}

struct Draft<'a> {
    middle: &'a [Vec2],
    /// The direction to the left at each sample.
    normals: Vec<Vec2>,
    /// The widths to the left and to the right.
    widths: Vec<[i64; 2]>,
}

impl<'a> Draft<'a> {
    fn new(
        (own, samples): (usize, &'a Samples),
        near: &Near,
        vias: &[Vec2],
        reach: Option<i64>,
        limits: &Limits<'_>,
    ) -> Self {
        let turns = samples.first..samples.first + samples.count;
        let middle = samples.all.get(turns).unwrap_or_default();
        let normals: Vec<_> = (0..middle.len()).map(|at| normal(middle, at)).collect();
        let nominal = limits.width / 2;
        let clearance = limits.clearance as f64;
        let mut widths = Vec::with_capacity(middle.len());
        for (at, (&point, &normal)) in middle.iter().zip(&normals).enumerate() {
            // No conductor is wider than the largest part this crate makes.
            let mut room = [reach.unwrap_or(1_000_000); 2];
            let mut limit = |most: [i64; 2]| {
                room = [room[0].min(most[0]), room[1].min(most[1])];
            };
            // The openings and the edge bind both sides, so that a conductor with an open board on one side does not
            // flood it.
            for pillar in limits.pillars.all() {
                let apart = pillar.distance([point; 2]) - limits.copper_gap as f64;
                limit([apart.round_ties_even() as i64; 2]);
            }
            if let Some(edge) = limits.edge {
                limit([edge.inside(point).round() as i64 - limits.clearance; 2]);
            }
            for via in vias {
                let clearance = clearance + limits.via_radius as f64;
                limit(room_to(*via - point, normal, clearance));
            }
            // Copper further away than twice the width and the clearance cannot be in the way.
            let far = 2.0 * room[0].max(room[1]).max(0) as f64 + clearance;
            for &(strand, sample, p) in near.around(point, far) {
                if strand != own || (at + samples.first).abs_diff(sample) >= NEIGHBOURS {
                    let most = room_to(p - point, normal, clearance);
                    room = [room[0].min(most[0]), room[1].min(most[1])];
                }
            }
            let room = room.map(|room| room - GUARD);
            widths.push(room.map(|room| room.max(nominal)));
        }
        Self {
            middle,
            normals,
            widths: smooth(&widths),
        }
    }

    /// The widths at each sample with a part of the extra width.
    fn scaled(
        &self,
        nominal: i64,
        part: i64,
    ) -> impl DoubleEndedIterator<Item = [i64; 2]> + ExactSizeIterator {
        let scale = move |width: i64| nominal + (width - nominal).max(0) * part / STEPS;
        self.widths.iter().map(move |widths| widths.map(scale))
    }

    fn outline(&self, nominal: i64, part: i64) -> Vec<Vec2> {
        let samples = || {
            self.middle
                .iter()
                .zip(&self.normals)
                .zip(self.scaled(nominal, part))
        };
        let at = |p: Vec2| Vec2::new(p.x.round_ties_even(), p.y.round_ties_even());
        let left = samples().map(|((p, normal), [left, _])| at(*p + *normal * left as f64));
        let right = samples().rev();
        let right = right.map(|((p, normal), [_, right])| at(*p - *normal * right as f64));
        let mut out: Vec<Vec2> = left.chain(right).collect();
        out.dedup();
        if out.len() > 3 && out.first() == out.last() {
            out.pop();
        }
        out
    }

    fn squares(&self, nominal: i64, part: i64) -> f64 {
        let widths: Vec<_> = self
            .scaled(nominal, part)
            .map(|[left, right]| (left + right) as f64)
            .collect();
        let pieces = self.middle.windows(2).zip(widths.windows(2));
        pieces
            .map(|(p, w)| p[0].distance(p[1]) / f64::midpoint(w[0], w[1]).max(1.0))
            .sum()
    }
}

/// How wide copper may be on both sides when copper at `to` grows by the same.
///
/// Growing by `h` along the normal `n` keeps the clearance `c` when `|to - h n| >= c + h`. Solved for `h` that is
/// `(|to|² - c²) / (2 (to · n + c))`, and there is no limit when the other copper is behind.
fn room_to(to: Vec2, normal: Vec2, clearance: f64) -> [i64; 2] {
    let ahead = to.dot(normal);
    [ahead, -ahead].map(|ahead| {
        let below = 2.0 * (ahead + clearance);
        if below <= 0.0 {
            i64::MAX
        } else {
            ((to.dot(to) - clearance * clearance) / below).floor() as i64
        }
    })
}

/// The mean of five neighbours where it is less, since a sudden change of the width makes an edge with teeth.
fn smooth(widths: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mean = |at: usize, side: usize| {
        let near = widths.iter().skip(at.saturating_sub(2)).take(at.min(2) + 3);
        let (sum, count) = near.fold((0, 0), |(sum, n), w| (sum + w[side], n + 1));
        sum / count.max(1)
    };
    let sample = |(at, own): (usize, &[i64; 2])| [own[0].min(mean(at, 0)), own[1].min(mean(at, 1))];
    widths.iter().enumerate().map(sample).collect()
}

fn normal(points: &[Vec2], at: usize) -> Vec2 {
    let before = points.get(at.saturating_sub(1));
    let after = points.get(at + 1).or_else(|| points.last());
    let along = match (before, after) {
        (Some(before), Some(after)) => *after - *before,
        _ => Vec2::ZERO,
    };
    let along = along.unit().unwrap_or_default();
    Vec2::new(-along.y, along.x)
}

/// Whether the edges of polygons keep the clearance to each other and to themselves.
fn apart(outlines: &[Vec<Vec2>], clearance: f64) -> bool {
    struct Side {
        ends: [Vec2; 2],
        low: Vec2,
        high: Vec2,
        outline: usize,
        /// How far its ends are along the outline, and the length of that.
        way: [f64; 2],
        all: f64,
    }
    let mut sides = Vec::new();
    for (outline, points) in outlines.iter().enumerate() {
        if points.len() < 3 {
            return false;
        }
        let next = points.iter().cycle().skip(1);
        let all = points
            .iter()
            .zip(next.clone())
            .map(|(a, b)| a.distance(*b))
            .sum();
        let mut way = 0.0;
        for (&a, &b) in points.iter().zip(next) {
            let from = way;
            way += a.distance(b);
            sides.push(Side {
                ends: [a, b],
                low: Vec2::new(a.x.min(b.x), a.y.min(b.y)),
                high: Vec2::new(a.x.max(b.x), a.y.max(b.y)),
                outline,
                way: [from, way],
                all,
            });
        }
    }
    sides.sort_by(|a, b| a.low.x.total_cmp(&b.low.x));
    sides.iter().enumerate().all(|(at, a)| {
        let near = sides.iter().skip(at + 1);
        let near = near.take_while(|b| b.low.x < a.high.x + clearance);
        near.into_iter().all(|b| {
            // Neighbours along an outline are close to each other without a gap between them.
            let (first, second) = if a.way[0] < b.way[0] { (a, b) } else { (b, a) };
            let between = second.way[0] - first.way[1];
            let around = a.all - second.way[1] + first.way[0];
            let joined = a.outline == b.outline && between.min(around) < 1.5 * clearance;
            joined
                || a.high.y + clearance <= b.low.y
                || b.high.y + clearance <= a.low.y
                || distance(a.ends, b.ends).0 >= clearance
        })
    })
}
