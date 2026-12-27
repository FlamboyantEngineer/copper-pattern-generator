//! The windings as one part, and its checks.

use copper_layout::{Area, End, Layout, Path, Reach, Trace, Vec2, Wire, smallest_gap};
use ecad_generate::{Figure, Generated, Terminal};
use ecad_model::Diagnostic;
use ecad_model::board::Board;
use ecad_model::geometry::{Contour, Point, Polygon};

use crate::board::Edge;
use crate::build::Build;
use crate::connection::Connection;
use crate::core::{Opening, Pillars, chords};
use crate::ferrite::Body;
use crate::figures::{Measured, figures};
use crate::pour::{Fill, Limits, fill};
use crate::stack::{Sheet, copper_layer, sheets};
use crate::strand::{Coil, Strand};
use crate::transformer::{Pattern, Stack, Transformer, Winding};
use crate::units::um;
use crate::{serpentine, spiral};

/// How exact copper is measured, in micrometres: chords beside curves and rounding.
const MEASURED: f64 = 2.0;

/// Everything about the windings before it is a part. Lengths are in micrometres.
struct Plan<'a> {
    of: &'a Transformer,
    pillars: Pillars,
    sheets: Vec<Sheet>,
    coils: Vec<Coil>,
    edge: Option<Edge>,
    /// The filled copper of each coil, empty without.
    fills: Vec<Vec<Fill>>,
    notes: Vec<Diagnostic>,
}

impl Transformer {
    /// The windings as a footprint.
    ///
    /// Each spiral and each layer of a serpentine is a coil of its own with two pads. Joining them is up to the circuit.
    ///
    /// # Errors
    ///
    /// What makes no transformer or does not fit, with codes that begin with `transformer.`.
    pub fn windings(&self) -> Result<Generated, Vec<Diagnostic>> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(problems);
        }
        let plan = Plan::new(self)?;
        let body = self.ferrite.as_ref();
        let build = Build::new(self, &plan.sheets)?;
        let body = body.map(|of| Body::new(of, self, build.thickness, &plan.pillars));
        let body = body.transpose()?;
        let checked = plan.layout(false);
        let mut problems = plan.close_copper(&checked);
        problems.extend(plan.close_pillars(&checked));
        problems.extend(plan.close_edge(&checked));
        let measured = plan.measure();
        let (measured, mut notes) = match measured {
            Ok(measured) => measured,
            Err(more) => {
                problems.extend(more);
                Default::default()
            }
        };
        if !problems.is_empty() {
            return Err(problems);
        }
        let layout = plan.layout(self.fill);
        let mut made = Generated::new(layout.footprint(&self.name(), &self.description()));
        build.add_to(&mut made.board, self, &plan.sheets);
        if let Some(body) = &body {
            body.add_to(&mut made.board);
        }
        let ends = layout.ends.iter().map(|end| Terminal {
            pad: end.pad.clone(),
            name: end.name.clone(),
            winding: layout.nets.get(end.net).cloned().unwrap_or_default(),
        });
        made.terminals = ends.collect();
        made.figures = figures(self, &plan.sheets, &measured);
        made.figures.push(Figure::new(
            "board_thickness",
            "Board thickness",
            build.thickness,
            "mm",
        ));
        made.figures.extend(body.iter().flat_map(Body::figures));
        made.diagnostics = plan.notes;
        made.diagnostics.append(&mut notes);
        Ok(made)
    }

    /// The windings as a drawing, also where copper is too close and makes no part. `None` when they cannot be drawn.
    pub fn draft(&self) -> Option<Board> {
        if !self.problems().is_empty() {
            return None;
        }
        let layout = Plan::new(self).ok()?.layout(self.fill);
        Some(layout.footprint(&self.name(), &self.description()))
    }

    fn name(&self) -> String {
        let (rows, columns) = self.core.grid();
        let pattern = match self.pattern {
            Pattern::Spiral => "Spiral",
            Pattern::SteppedSpiral(_) => "Stepped",
            Pattern::Serpentine => "Serpentine",
        };
        let layers = match &self.stack {
            Stack::Ratio { layers, .. } => *layers as usize,
            Stack::Layers(layers) => layers.len(),
        };
        let name = format!(
            "Planar_Transformer_{pattern}_{rows}x{columns}_P{}x{}mm_{layers}L",
            self.pitch[0], self.pitch[1]
        );
        name.replace('.', "p")
    }

    fn description(&self) -> String {
        let names: Vec<_> = self.windings.iter().map(Winding::title).collect();
        format!(
            "Windings {} of a planar transformer for pillars of {} by {} mm. Every coil has the pads A, where it starts, \
             and B. Join the coils of a winding in the circuit.",
            names.join(", "),
            self.pillar.width,
            self.pillar.height
        )
    }
}

impl<'a> Plan<'a> {
    fn new(of: &'a Transformer) -> Result<Self, Vec<Diagnostic>> {
        let sheets = sheets(of)?;
        let pillars = Pillars::new(of);
        let coils = match of.pattern {
            Pattern::Spiral | Pattern::SteppedSpiral(_) => spiral::coils(of, &pillars, &sheets)?,
            Pattern::Serpentine => serpentine::coils(of, &pillars, &sheets)?,
        };
        let edge = Edge::new(of, &pillars, &sheets, &coils);
        let mut plan = Self {
            of,
            pillars,
            sheets,
            coils,
            edge,
            fills: Vec::new(),
            notes: Vec::new(),
        };
        let last = plan.sheets.len();
        let inner = plan
            .coils
            .iter()
            .filter(|coil| !coil.vias && coil.layer > 0 && coil.layer + 1 < last);
        let inner = inner.count();
        if inner > 0 {
            let message = format!(
                "{} pads are on inner layers. Tracks there reach them, and vias beside them. Spirals can also have vias of \
                 their own at the ends.",
                2 * inner
            );
            let note = Diagnostic::info("transformer.inner-pads", message);
            plan.notes.push(note.about("layers"));
        }
        let bare = |(_, sheet): &(usize, &Sheet)| sheet.winding.is_none();
        for (index, _) in plan.sheets.iter().enumerate().filter(bare) {
            let message = format!("Layer {} has no winding.", index + 1);
            let note = Diagnostic::info("transformer.bare-layer", message);
            plan.notes.push(note.about("layers"));
        }
        if of.fill {
            plan.fill();
        }
        Ok(plan)
    }

    /// Widens the copper of every layer.
    fn fill(&mut self) {
        self.fills = vec![Vec::new(); self.coils.len()];
        for (index, sheet) in self.sheets.iter().enumerate() {
            let here: Vec<usize> = (0..self.coils.len())
                .filter(|&at| self.coils.get(at).is_some_and(|coil| coil.layer == index))
                .collect();
            let coils: Vec<&Coil> = here.iter().filter_map(|&at| self.coils.get(at)).collect();
            if coils.is_empty() {
                continue;
            }
            let vias = self.coils.iter().enumerate().filter(|(_, coil)| coil.vias);
            let vias = vias.flat_map(|(at, coil)| {
                // The first turn touches its inner via, and the outer one is beyond the clearance of the last.
                let own = here.iter().position(|&other| other == at);
                coil.strands
                    .iter()
                    .flat_map(move |strand| [(own, strand.start), (None, strand.end)])
            });
            let vias: Vec<_> = vias.collect();
            let limits = Limits {
                pillars: &self.pillars,
                copper_gap: um(self.of.copper_gap),
                edge: self.edge.as_ref(),
                width: sheet.width,
                clearance: sheet.clearance,
                vias: &vias,
                via_radius: um(self.of.rules.via_diameter) / 2,
            };
            let (fills, clear) = fill(&coils, &limits);
            for (at, fill) in here.into_iter().zip(fills) {
                if let Some(slot) = self.fills.get_mut(at) {
                    *slot = fill;
                }
            }
            if !clear {
                let message = format!(
                    "The filled copper of layer {} is closer than the clearance in places. It is as wide as the track.",
                    index + 1
                );
                let note = Diagnostic::warning("transformer.fill", message);
                self.notes.push(note.about("fill").about("track_width"));
            }
        }
    }

    /// The copper in millimetres, as tracks or as filled areas.
    fn layout(&self, filled: bool) -> Layout {
        let mut out = Layout {
            copper_layers: self.sheets.len() as u8,
            outlines: self.edge.iter().map(Edge::contour).collect(),
            cutouts: self.pillars.all().map(Opening::contour).collect(),
            ..Layout::default()
        };
        for (index, winding) in self.of.windings.iter().enumerate() {
            let own = self.coils.iter().enumerate();
            for (at, coil) in own.filter(|(_, coil)| coil.winding == index) {
                let Some(sheet) = self.sheets.get(coil.layer) else {
                    continue;
                };
                let name = format!("{}-{}", winding.name, coil.name);
                let fills = if filled {
                    self.fills.get(at).map_or(&[][..], Vec::as_slice)
                } else {
                    &[]
                };
                self.draw(&mut out, &name, coil, sheet, fills);
            }
        }
        out
    }

    fn draw(&self, out: &mut Layout, name: &str, coil: &Coil, sheet: &Sheet, fills: &[Fill]) {
        let net = out.net(name);
        let layer = copper_layer(coil.layer, self.sheets.len());
        let width = sheet.width as f64 * 1e-3;
        let rules = &self.of.rules;
        let pad = if coil.vias {
            rules.via_diameter
        } else if self.of.fill {
            width
        } else {
            self.of.pad_diameter.max(width)
        };
        let near = (sheet.width + sheet.clearance) as f64;
        let mut traces: [Vec<Trace>; 2] = Default::default();
        for (index, strand) in coil.strands.iter().enumerate() {
            let joints = Joints::new(strand, format!("{name}/{index}"));
            for (at, piece) in strand.pieces.iter().enumerate() {
                if !fills.is_empty() && !strand.is_lead(at) {
                    continue;
                }
                let wire = Wire {
                    layer,
                    width,
                    net,
                    trace: joints.after(at, near),
                };
                match piece.scaled(1e-3) {
                    Path::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    } => out.arc(center, radius, start, start + sweep, &wire),
                    path @ (Path::Line { .. } | Path::Curve(_)) => out.wires.push((path, wire)),
                }
            }
            let near = near + pad * 1e3;
            let [first, last] = &mut traces;
            first.push(joints.at_start(near));
            last.push(joints.at_end(near));
        }
        for fill in fills {
            let points: Vec<_> = fill.outline.iter().map(|p| point(*p * 1e-3)).collect();
            out.areas.push(Area {
                shape: Polygon::simple(Contour::from_points(&points)),
                layer,
                net: Some(net),
            });
        }
        let starts = coil.strands.iter().map(|strand| strand.start * 1e-3);
        let stops = coil.strands.iter().map(|strand| strand.end * 1e-3);
        let places = [starts.collect::<Vec<_>>(), stops.collect()];
        for ((places, traces), letter) in places.iter().zip(traces).zip(["A", "B"]) {
            let trace = traces.iter().fold(Trace::default(), |all, t| all.and(t));
            let (Some(&from), Some(&to)) = (places.first(), places.last()) else {
                continue;
            };
            // Parallel conductors are joined at their ends.
            let wire = Wire {
                layer,
                width,
                net,
                trace: trace.clone(),
            };
            out.lines(&[from, to], &wire);
            out.ends.push(End {
                pad: format!("{name}{letter}"),
                name: format!("{} of {name}", if letter == "A" { "Start" } else { "End" }),
                position: (from + to) * 0.5,
                diameter: pad,
                drill: coil.vias.then_some(rules.via_drill),
                layer,
                net,
                trace,
            });
        }
    }

    /// Copper of a layer that is too close to other copper.
    fn close_copper(&self, layout: &Layout) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            let layer = copper_layer(index, self.sheets.len());
            let here = Layout {
                wires: layout
                    .wires
                    .iter()
                    .filter(|(_, w)| w.layer == layer)
                    .cloned()
                    .collect(),
                ends: layout
                    .ends
                    .iter()
                    .filter(|end| end.drill.is_some() || end.layer == layer)
                    .cloned()
                    .collect(),
                ..Layout::default()
            };
            let clearance = sheet.clearance as f64 * 1e-3;
            let reach = Reach {
                gap: clearance - MEASURED * 1e-3,
                around_vias: 0.0,
            };
            let Some(gap) = smallest_gap(&here, reach) else {
                continue;
            };
            let how = if gap.width <= 0.0 {
                "touch".to_owned()
            } else {
                format!("are only {:.3} mm apart", gap.width)
            };
            let coil = |traces: &str| {
                let first = traces.split(", ").next().unwrap_or_default();
                first.split('/').next().unwrap_or_default().to_owned()
            };
            let [a, b] = gap.between.each_ref().map(|traces| coil(traces));
            let who = if a == b {
                format!("Two turns of {a} {how}")
            } else {
                format!("{a} and {b} {how}")
            };
            let message = format!(
                "{who} on layer {} at ({:.2}, {:.2}) mm. The clearance is {clearance} mm. Take fewer turns, a narrower \
                 track, smaller vias or pads, or a larger pitch.",
                index + 1,
                gap.at.x,
                gap.at.y
            );
            let mut note = Diagnostic::error("transformer.clearance", message);
            note.at = Some(point(gap.at));
            out.push(note.about("clearance").about("layers").about("pitch_x"));
        }
        out
    }

    /// Copper too close to the opening of a pillar.
    fn close_pillars(&self, layout: &Layout) -> Option<Diagnostic> {
        let gap = um(self.of.copper_gap) as f64;
        let (apart, at) = copper(layout)
            .flat_map(|(line, half)| {
                let pillars = self.pillars.all();
                pillars.map(move |pillar| (pillar.distance(line) - half, line[0]))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        if apart >= gap - MEASURED {
            return None;
        }
        let message = format!(
            "Copper at ({:.2}, {:.2}) mm is {:.3} mm from the opening of a pillar, less than {} mm.",
            at.x * 1e-3,
            at.y * 1e-3,
            apart * 1e-3,
            self.of.copper_gap
        );
        let mut note = Diagnostic::error("transformer.pillar-clearance", message);
        note.at = Some(point(at * 1e-3));
        Some(note.about("copper_gap").about("pitch_x"))
    }

    /// Copper or pillars outside the board.
    fn close_edge(&self, layout: &Layout) -> Option<Diagnostic> {
        let edge = self.edge.as_ref()?;
        let clearance = self.sheets.iter().map(|s| s.clearance).max().unwrap_or(0) as f64;
        let copper = copper(layout).map(|(line, half)| edge.inside(line[1]) - half - clearance);
        let pillars = self.pillars.all().flat_map(|pillar| {
            let [x, y] = pillar.reach().map(|reach| reach as f64);
            let corners = [(-x, -y), (x, -y), (x, y), (-x, y)];
            corners.map(|(x, y)| edge.inside(pillar.center + Vec2::new(x, y)) - clearance)
        });
        let least = copper.chain(pillars).fold(f64::INFINITY, f64::min);
        (least < -MEASURED).then(|| {
            let message = format!(
                "The board is {:.2} mm too small on one side for the windings and pillars.",
                -least * 1e-3
            );
            Diagnostic::error("transformer.outline", message)
                .about("outline_width")
                .about("outline_height")
        })
    }

    /// The turns and lengths of all windings.
    fn measure(&self) -> Result<(Vec<Measured>, Vec<Diagnostic>), Vec<Diagnostic>> {
        let mut out = Vec::new();
        let mut notes = Vec::new();
        let mut problems = Vec::new();
        for (index, winding) in self.of.windings.iter().enumerate() {
            let own = self.coils.iter().enumerate();
            let own: Vec<_> = own.filter(|(_, coil)| coil.winding == index).collect();
            let names: Vec<_> = own.iter().map(|(_, coil)| coil.name.as_str()).collect();
            let connection = match Connection::parse(&winding.connection, &winding.name, &names) {
                Ok(connection) => connection,
                Err(problem) => {
                    problems.push(*problem);
                    continue;
                }
            };
            let turns: Vec<_> = own
                .iter()
                .map(|(_, coil)| coil.quarters.as_slice())
                .collect();
            let Some(quarters) = connection.turns(&turns) else {
                let message = format!(
                    "Coils of {} that are parallel do not have the same turns in the same direction around every pillar, \
                     so a current would circulate in them. Reverse one with \"!\" or join others.",
                    winding.name
                );
                let note = Diagnostic::error("transformer.parallel-coils", message);
                problems.push(note.about("windings"));
                continue;
            };
            let used = own
                .iter()
                .filter_map(|(_, coil)| self.sheets.get(coil.layer));
            let sections = used.map(|sheet| sheet.width as f64 * sheet.thickness * 1e-6);
            let section = sections.fold(f64::INFINITY, f64::min);
            let mut length = 0.0;
            let mut squares = Vec::new();
            for (at, coil) in &own {
                let Some(sheet) = self.sheets.get(coil.layer) else {
                    continue;
                };
                let lengths = || coil.strands.iter().map(Strand::length);
                length += lengths().sum::<f64>() * 1e-3;
                let fills = self.fills.get(*at).filter(|fills| !fills.is_empty());
                let parts: Vec<f64> = match fills {
                    Some(fills) => {
                        let strands = coil.strands.iter().zip(fills);
                        let sum = |(strand, fill): (&Strand, &Fill)| {
                            fill.squares + strand.leads_length() / sheet.width as f64
                        };
                        strands.map(sum).collect()
                    }
                    None => lengths()
                        .map(|length| length / sheet.width as f64)
                        .collect(),
                };
                // Parallel conductors of a coil share the current by their conductance.
                let conductance: f64 = parts.iter().map(|part| 1.0 / part).sum();
                squares.push(1.0 / conductance / sheet.thickness);
            }
            if quarters.iter().all(|q| *q == 0) {
                let message = format!(
                    "The coils of {} cancel each other, so it has no turns. Mirror a layer another way, or reverse a coil.",
                    winding.name
                );
                let note = Diagnostic::warning("transformer.no-turns", message);
                notes.push(note.about("layers").about("windings"));
            }
            let uneven = quarters
                .windows(2)
                .any(|pair| pair[0].abs() != pair[1].abs());
            if uneven {
                let each: Vec<_> = quarters
                    .iter()
                    .map(|q| (f64::from(*q) / 4.0).to_string())
                    .collect();
                let message = format!(
                    "{} does not go around every pillar the same number of times: {}. {}",
                    winding.name,
                    each.join(", "),
                    match self.of.pattern {
                        Pattern::Serpentine => format!(
                            "A second layer that is mirrored {} completes the turns.",
                            match serpentine::completing(&self.pillars) {
                                [true, true] => "both ways",
                                [true, false] => "left to right",
                                [false, _] => "top to bottom",
                            }
                        ),
                        Pattern::Spiral | Pattern::SteppedSpiral(_) =>
                            "Give the layers of each pillar the same turns.".to_owned(),
                    }
                );
                let note = Diagnostic::warning("transformer.uneven-turns", message);
                notes.push(note.about("layers").about("windings"));
            }
            out.push(Measured {
                quarters,
                length,
                section,
                squares: connection.resistance(&squares),
                coils: own.len(),
            });
        }
        if problems.is_empty() {
            Ok((out, notes))
        } else {
            Err(problems)
        }
    }
}

/// Straight pieces of copper in micrometres with half their width.
fn copper(layout: &Layout) -> impl Iterator<Item = ([Vec2; 2], f64)> {
    let wires = layout.wires.iter().flat_map(|(path, wire)| {
        let half = wire.width * 500.0;
        let scaled = path.scaled(1e3);
        chords(scaled).map(move |line| (line, half))
    });
    let ends = layout.ends.iter();
    wires.chain(ends.map(|end| ([end.position * 1e3; 2], end.diameter * 500.0)))
}

fn point(p: Vec2) -> Point {
    Point::from_mm(p.x, p.y)
}

/// Which pieces of a conductor are neighbours along it, so that they are close on purpose.
struct Joints {
    name: String,
    lengths: Vec<f64>,
}

impl Joints {
    fn new(strand: &Strand, name: String) -> Self {
        Self {
            name,
            lengths: strand.pieces.iter().map(|piece| piece.length()).collect(),
        }
    }

    fn trace(&self, pieces: impl Iterator<Item = usize>) -> Trace {
        let names = pieces.map(|at| Trace::new(format!("{}/{at}", self.name)));
        names.fold(Trace::default(), |all, name| all.and(&name))
    }

    /// The piece and those that begin less than `near` after its end.
    fn after(&self, at: usize, near: f64) -> Trace {
        let next = self.lengths.iter().enumerate().skip(at + 1);
        self.trace(std::iter::once(at))
            .and(&self.within(next, near))
    }

    /// The pieces that begin less than `near` after the start.
    fn at_start(&self, near: f64) -> Trace {
        self.within(self.lengths.iter().enumerate(), near)
    }

    /// The pieces that end less than `near` before the end.
    fn at_end(&self, near: f64) -> Trace {
        self.within(self.lengths.iter().enumerate().rev(), near)
    }

    fn within<'a>(&self, pieces: impl Iterator<Item = (usize, &'a f64)>, near: f64) -> Trace {
        let mut way = 0.0;
        let close = pieces.take_while(move |(_, length)| {
            let close = way < near;
            way += **length;
            close
        });
        self.trace(close.map(|(at, _)| at))
    }
}
