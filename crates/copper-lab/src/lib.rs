//! A lab for the generators of this repository: the values of one beside its footprint in 2D and 3D.
//!
//! The form comes from the parameters of the generator alone ([`ecad_egui::form`]), as in any other program that
//! shows one. A value that makes no part gives its reason, and the views keep the last part.

#![cfg_attr(
    not(test),
    warn(
        clippy::print_stderr,
        clippy::print_stdout,
        clippy::unwrap_in_result,
        clippy::unwrap_used
    )
)]

#[cfg(not(target_arch = "wasm32"))]
mod cli;
mod design;
mod export;
mod legend;
mod part;
mod shelf;
mod store;

#[cfg(not(target_arch = "wasm32"))]
pub use cli::{Opened, Task, run_arguments};

use std::collections::BTreeSet;
use std::sync::Arc;

use design::Design;
use ecad_egui::form::{figure_list, parameter_form};
use ecad_egui::{
    DrawingView, Highlight, NetHighlighter, Overlay, OverlayKind, Scene3dView, ViewPreset,
    drawing_controls, scene_controls,
};
use ecad_generate::{Generator, Parameter, Values, draft, labels, run};
use ecad_model::{Diagnostic, Severity};
use eframe::egui;
use export::{ABOUT, Exporter, Format};
use part::Part;
use pcb_scene3d::SceneOptions;
use planar_transformer::TransformerGenerator;
use position_sensor::{CoilGenerator, TargetGenerator};
use rusty_components::{
    Banner, Button, DockPane, DockPanel, DockPosition, DropdownMenu, Glyph, List, ListRow,
    Orientation, Pane, PropertyPanel, PropertySection, SegmentedChoice, Select, Size, SplitView,
    Tone, Variant,
};
use shelf::Shelf;
use store::{LAST, Store};

/// The generators, in the order of the bar.
pub const GENERATORS: [&dyn Generator; 3] =
    [&TransformerGenerator, &CoilGenerator, &TargetGenerator];

/// What the coils of a sensor and its target have to have in common.
const SENSOR: [&str; 4] = ["inner_diameter", "outer_diameter", "period", "arc_start"];

/// The width below which the values open over the views, points.
const NARROW: f32 = 760.0;

/// How long values have to rest before the part is made again, seconds.
const PAUSE: f64 = 0.15;

/// Half the side of the box around a fault, in millimetres.
const AROUND: f32 = 0.5;

/// How long the bar says what came of an export, seconds.
const SAID: f64 = 4.0;

/// A generator with the values chosen for it.
struct Bench {
    generator: &'static dyn Generator,
    parameters: Vec<Parameter>,
    values: Values,
}

/// The views of the last part.
struct Views {
    part: Part,
    drawing: DrawingView,
    scene: Scene3dView,
    highlighter: NetHighlighter,
    /// The layers of the board from the side, for a part that has them.
    layers: Option<DrawingView>,
    /// The layers are shown and not the footprint.
    from_side: bool,
    /// Values that make no part are drawn in place of the part.
    refused: bool,
    /// The places that the messages are about.
    places: Vec<Overlay>,
    /// The winding that is lit, by its place in the list.
    winding: Option<usize>,
}

/// The lab.
pub struct Lab {
    benches: Vec<Bench>,
    open: usize,
    views: Option<Views>,
    /// Why the values make no part.
    refused: Vec<String>,
    /// When a value changed last, until the part follows.
    changed: Option<f64>,
    /// Another generator was opened: fit the views to its part.
    refit: bool,
    shelf: Shelf,
    exporter: Exporter,
    /// What came of the last export, and when that was.
    exported: Option<(String, f64)>,
}

impl Lab {
    /// A lab with the generator whose id is `asked`, or the one that was open last. The values are those of the last time.
    pub fn new(cc: &eframe::CreationContext<'_>, asked: Option<&str>) -> Self {
        rusty_theme::install(&cc.egui_ctx, rusty_theme::Flavor::default());
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        Self::with(asked, Store::of_user())
    }

    /// The lab with a design of the command line, which goes before what was open last.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn opened(mut self, with: Option<Opened>) -> Self {
        if let Some(Opened(design)) = with {
            self.take(design);
            self.make();
        }
        self
    }

    fn with(asked: Option<&str>, store: Store) -> Self {
        let last = store.read(LAST).unwrap_or_default();
        let mut lab = Self::open(None, store);
        // The one that was open is the last of the list.
        for text in serde_json::from_str::<Vec<String>>(&last).unwrap_or_default() {
            if let Ok(design) = Design::read(&text) {
                lab.take(design);
            }
        }
        if let Some((asked, _)) = asked.and_then(design::named) {
            lab.open = asked;
        }
        lab.make();
        lab
    }

    fn open(asked: Option<&str>, store: Store) -> Self {
        let named = |g: &&dyn Generator| Some(g.about().id) == asked;
        let mut lab = Self {
            benches: GENERATORS.map(Bench::new).into(),
            open: GENERATORS.iter().position(named).unwrap_or(0),
            views: None,
            refused: Vec::new(),
            changed: None,
            refit: true,
            shelf: Shelf::new(store),
            exporter: Exporter::default(),
            exported: None,
        };
        lab.make();
        lab
    }

    /// Puts the values of a design in their generator and opens that.
    fn take(&mut self, design: Design) {
        if let Some(bench) = self.benches.get_mut(design.generator) {
            bench.values = design.values;
            self.open = design.generator;
            self.refit = true;
            self.changed = Some(f64::NEG_INFINITY);
        }
    }

    /// The values of the open generator.
    fn design(&self) -> Design {
        let bench = self.benches.get(self.open);
        Design {
            generator: self.open,
            values: bench.map(|b| b.values.clone()).unwrap_or_default(),
        }
    }

    /// Keeps the values of all generators for the next time.
    fn remember(&self) {
        if !self.shelf.store.is_there() {
            return;
        }
        let all = self.benches.iter().enumerate();
        let others = all.filter(|(at, _)| *at != self.open);
        let others = others.map(|(generator, bench)| Design {
            generator,
            values: bench.values.clone(),
        });
        let all: Vec<_> = others
            .chain([self.design()])
            .map(|design| design.text())
            .collect();
        if let Ok(text) = serde_json::to_string(&all) {
            // The lab works without it.
            let _ = self.shelf.store.write(LAST, &text);
        }
    }

    /// Gives a target the measures of the coils it turns over, and the coils those of their target.
    fn share(&mut self, from: usize) {
        let of_sensor = |bench: &Bench| {
            let id = bench.generator.about().id;
            id.starts_with("position-sensor")
        };
        let Some(source) = self.benches.get(from).filter(|b| of_sensor(b)) else {
            return;
        };
        let shared = SENSOR.map(|id| (id, source.values.get(id).cloned()));
        let Some(bench) = self.benches.get_mut(self.open).filter(|b| of_sensor(b)) else {
            return;
        };
        for (id, value) in shared {
            match value {
                Some(value) => bench.values.set(id, value),
                None => drop(bench.values.remove(id)),
            }
        }
    }

    /// Makes the part of the values, or says why there is none.
    fn make(&mut self) {
        self.remember();
        self.changed = None;
        self.refused.clear();
        let Some(bench) = self.benches.get(self.open) else {
            return;
        };
        let made = match run(bench.generator, &bench.values) {
            Ok(made) => made,
            Err(problems) => {
                self.refused = reasons(&problems, &bench.parameters);
                if let Some(views) = &mut self.views {
                    match draft(bench.generator, &bench.values) {
                        Some(drawn) => {
                            views.refuse(&drawn, &problems, std::mem::take(&mut self.refit));
                        }
                        None => views.restore(),
                    }
                }
                return;
            }
        };
        let part = Part::new(made);
        let refit = std::mem::take(&mut self.refit);
        if let Some(views) = &mut self.views {
            views.follow(part, refit);
        } else {
            self.views = Some(Views::new(part));
        }
    }

    /// One frame of the whole window.
    fn show(&mut self, ui: &mut egui::Ui) {
        if let Some(changed) = self.changed {
            let left = changed + PAUSE - ui.input(|i| i.time);
            if left <= 0.0 {
                self.make();
            } else {
                let left = std::time::Duration::from_secs_f64(left);
                ui.ctx().request_repaint_after(left);
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).inner_margin(0))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| self.bar(ui));
                self.panels(ui);
            });
    }

    /// The choice of a generator, and what can be done with its part.
    fn bar(&mut self, ui: &mut egui::Ui) {
        let before = self.open;
        let narrow = ui.available_width() < NARROW;
        ui.horizontal(|ui| {
            let all = self.benches.iter().enumerate();
            let all = all.map(|(i, b)| (i, b.generator.about().title));
            let all: Vec<_> = all.collect();
            if narrow {
                let choice = Select::new(&mut self.open, all).label("Generator");
                ui.add(choice.size(Size::Sm).width(150.0));
            } else {
                let choice = SegmentedChoice::new(&mut self.open, all).label("Generator");
                ui.add(choice.size(Size::Sm).equal(false));
            }
            self.reset(ui);
            self.export(ui);
            if !narrow {
                self.facts(ui);
            }
        });
        if narrow {
            self.facts(ui);
        }
        if self.open != before {
            self.share(before);
            self.refit = true;
            self.make();
            ui.ctx().request_repaint();
        }
    }

    fn reset(&mut self, ui: &mut egui::Ui) {
        let Some(bench) = self.benches.get_mut(self.open) else {
            return;
        };
        let reset = Button::icon(Glyph::ArrowPath, "Back to the usual values")
            .size(Size::Sm)
            .enabled(bench.values != Values::default());
        if ui.add(reset).clicked() {
            bench.values = Values::default();
            self.refit = true;
            self.changed = Some(f64::NEG_INFINITY);
        }
    }

    /// The button that brings the footprint to KiCad, and for a moment what it did.
    fn export(&mut self, ui: &mut egui::Ui) {
        let Some(part) = self.views.as_ref().map(|v| &v.part) else {
            return;
        };
        // Refused values have no part, and the one in the 3D view is of other values.
        let ready = self.refused.is_empty();
        let mut wanted = None;
        let button = Button::new(Format::KiCad.button())
            .start_glyph(Glyph::DocumentDuplicate)
            .variant(Variant::Outline)
            .size(Size::Sm)
            .enabled(ready && part.kicad.is_ok());
        if ui.add(button).on_hover_text(ABOUT).clicked() {
            wanted = Some(Format::KiCad);
        }
        let more = Button::icon(Glyph::EllipsisHorizontal, "Other files")
            .size(Size::Sm)
            .enabled(ready);
        DropdownMenu::from_button(more).show(ui, |menu| {
            for format in [Format::Svg, Format::Step] {
                let there = format != Format::Step || part.step().is_some();
                if there && menu.item(format.button()).clicked() {
                    wanted = Some(format);
                }
            }
        });
        let now = ui.input(|i| i.time);
        if let (Some(format), Some(views)) = (wanted, &self.views) {
            let shown = |layer: &ecad_draw::DrawLayer| views.drawing.is_visible(&layer.key);
            if let Some(text) = format.text(part, &shown) {
                let said = self.exporter.export(ui.ctx(), part.name(), format, &text);
                self.exported = Some((said, now));
            }
        }
        if let Some((said, at)) = &self.exported {
            let left = at + SAID - now;
            if left > 0.0 {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left));
                ui.label(said);
            } else {
                self.exported = None;
            }
        }
    }

    fn facts(&self, ui: &mut egui::Ui) {
        let Some(part) = self.views.as_ref().map(|v| &v.part) else {
            return;
        };
        let [x, y] = part.size();
        let pads = part.made.board.pads.len();
        let facts = format!("{}, {x:.1} x {y:.1} mm, {pads} pads", part.name());
        ui.add(egui::Label::new(egui::RichText::new(facts).weak()).truncate());
    }

    fn panels(&mut self, ui: &mut egui::Ui) {
        let narrow = ui.available_width() < NARROW;
        let values = DockPane::new("values", "Values").glyph(Glyph::AdjustmentsHorizontal);
        let designs = DockPane::new("designs", "Designs").glyph(Glyph::Folder);
        let open = self.design();
        let mut chosen = None;
        let dock = DockPanel::new("values", "Values")
            .overlay_below(if narrow { f32::INFINITY } else { 0.0 })
            .position(DockPosition::End)
            .default_size(340.0)
            .size_range(260.0..=560.0)
            .min_main_size(320.0)
            .pane(values)
            .pane(designs)
            .show(ui, |pane| {
                let designs = pane.id() == "designs";
                pane.content(|ui| {
                    if designs {
                        chosen = self.shelf.show(ui, &open);
                    } else {
                        self.values(ui);
                    }
                });
            });
        if let Some(design) = chosen {
            self.take(design);
            ui.ctx().request_repaint();
        }
        dock.main(ui, |ui| {
            for reason in &self.refused {
                Banner::new(("refused", reason))
                    .tone(Tone::Danger)
                    .description(reason)
                    .inline(true)
                    .show(ui);
            }
            if let Some(views) = &mut self.views {
                views.show(ui);
            }
        });
    }

    /// The figures, the form and the ends to connect.
    fn values(&mut self, ui: &mut egui::Ui) {
        let Some(bench) = self.benches.get_mut(self.open) else {
            return;
        };
        let title = bench.generator.about().title;
        // The fields of one generator have nothing to do with those of the next.
        ui.push_id(title, |ui| {
            PropertyPanel::new("values").label(title).show(ui, |ui| {
                if let Some(views) = &self.views {
                    let made = &views.part.made;
                    for note in &made.diagnostics {
                        Banner::new(("note", &note.message))
                            .tone(Tone::Info)
                            .description(&note.message)
                            .inline(true)
                            .show(ui);
                    }
                    if !made.figures.is_empty() {
                        PropertySection::new("Figures").show(ui, |ui| {
                            figure_list(ui, &made.figures);
                        });
                    }
                }
                if parameter_form(ui, &bench.parameters, &mut bench.values) {
                    self.changed = Some(ui.input(|i| i.time));
                    ui.ctx().request_repaint();
                }
                if let Some(views) = &mut self.views {
                    views.windings(ui);
                }
            });
        });
    }
}

impl Bench {
    fn new(generator: &'static dyn Generator) -> Self {
        Self {
            generator,
            parameters: generator.parameters(),
            values: Values::default(),
        }
    }
}

/// The messages, each with the fields to change. The layers of a board can all have the same fault, so there
/// are no more than three.
fn reasons(problems: &[Diagnostic], parameters: &[Parameter]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for problem in problems {
        let fields = labels(parameters, problem.items.iter().map(String::as_str));
        let reason = if fields.is_empty() {
            problem.message.clone()
        } else {
            format!("{} ({})", problem.message, fields.join(", "))
        };
        if !all.contains(&reason) {
            all.push(reason);
        }
    }
    if let Some(more @ 1..) = all.len().checked_sub(3) {
        all.truncate(3);
        all.push(format!("And {more} more like these."));
    }
    all
}

/// Markers at the places of the messages: red for faults, amber for the rest.
fn places(of: &[Diagnostic]) -> Vec<Overlay> {
    let marked = of.iter().filter_map(|note| Some((note, note.at?)));
    marked
        .map(|(note, at)| {
            let [x, y] = ecad_draw::pt(at);
            let around = ecad_draw::Bounds {
                min: [x - AROUND, y - AROUND],
                max: [x + AROUND, y + AROUND],
            };
            Overlay {
                kind: OverlayKind::Zone(around),
                color: match note.severity {
                    Severity::Error => egui::Color32::from_rgb(0xef, 0x44, 0x44),
                    Severity::Warning | Severity::Info => egui::Color32::from_rgb(0xf5, 0x9e, 0x0b),
                },
                label: None,
                active: true,
            }
        })
        .collect()
}

impl Views {
    fn new(part: Part) -> Self {
        let mut drawing = DrawingView::new(part.drawing.clone());
        drawing.set_gpu(true);
        // The generators put the origin of a part at that of the board.
        drawing.origin = Some([0.0, 0.0]);
        legend::first_layers(&mut drawing);
        let mut scene = Scene3dView::new(part.scene.clone());
        scene.camera.preset(ViewPreset::Iso);
        scene.fit();
        legend::first_scene_layers(&mut scene);
        let places = places(&part.made.diagnostics);
        Self {
            layers: part.layers.clone().map(DrawingView::new),
            from_side: false,
            refused: false,
            places,
            part,
            drawing,
            scene,
            highlighter: NetHighlighter::new(SceneOptions::default()),
            winding: None,
        }
    }

    /// Shows another part. The views stay where they are, unless it has another size.
    fn follow(&mut self, part: Part, refit: bool) {
        let refit = refit || part.scene.bounds != self.part.scene.bounds;
        let lit = self.winding.and_then(|i| self.part.windings.get(i));
        self.winding = lit.and_then(|lit| {
            let mut all = part.windings.iter();
            all.position(|w| w.name == lit.name)
        });
        self.refused = false;
        self.places = places(&part.made.diagnostics);
        match (&mut self.layers, &part.layers) {
            (Some(view), Some(layers)) => view.set_drawing(layers.clone()),
            (view, layers) => *view = layers.clone().map(DrawingView::new),
        }
        self.drawing.set_drawing(part.drawing.clone());
        self.scene.set_data(part.scene.clone());
        self.highlighter.clear();
        self.part = part;
        if refit {
            self.drawing.fit();
            self.scene.fit();
        }
    }

    /// Shows what refused values look like, with the places of the faults. The 3D view keeps the last part.
    fn refuse(&mut self, drawn: &ecad_model::Board, problems: &[Diagnostic], refit: bool) {
        self.refused = true;
        self.places = places(problems);
        self.from_side = false;
        let options = ecad_draw::board::BoardOptions::default();
        let drawing = ecad_draw::board::board_drawing(drawn, &options);
        self.drawing.set_drawing(Arc::new(drawing));
        if refit {
            self.drawing.fit();
        }
    }

    /// Shows the last part again in place of refused values.
    fn restore(&mut self) {
        if std::mem::take(&mut self.refused) {
            self.places = places(&self.part.made.diagnostics);
            self.drawing.set_drawing(self.part.drawing.clone());
        }
    }

    /// The footprint and the board beside each other, or one above the other in a narrow window.
    fn show(&mut self, ui: &mut egui::Ui) {
        let room = ui.available_size();
        let orientation = if room.x < room.y {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        SplitView::new("views")
            .orientation(orientation)
            .pane(Pane::percent("2D").default_size(50.0).min(20.0))
            .pane(Pane::percent("3D").default_size(50.0).min(20.0))
            .show(ui, |ui, pane| {
                let rect = ui.max_rect();
                if pane == "2D" {
                    self.footprint(ui, rect);
                } else {
                    self.board(ui, rect);
                }
                ui.advance_cursor_after_rect(rect);
            });
    }

    fn lit(&self) -> BTreeSet<usize> {
        let lit = self.winding.and_then(|i| self.part.windings.get(i));
        lit.map(|w| w.nets.clone()).unwrap_or_default()
    }

    /// The footprint, or the layers of the board from the side.
    fn footprint(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if let Some(layers) = self.layers.as_mut().filter(|_| self.from_side) {
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                layers.show(ui, &Highlight::default(), &[]);
            });
            legend::controls(ui, rect, |ui| drawing_controls(ui, layers));
        } else {
            self.top(ui, rect);
        }
        if self.layers.is_some() && !self.refused {
            legend::corner(ui, rect, |ui| {
                let choice = [(false, "Footprint"), (true, "Layers")];
                let choice = SegmentedChoice::new(&mut self.from_side, choice).label("View");
                ui.add(choice.size(Size::Sm).equal(false));
            });
        }
    }

    fn top(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        // The copper of refused values has other numbers than that of the part.
        let nets = if self.refused {
            BTreeSet::new()
        } else {
            self.lit()
        };
        let highlight = Highlight {
            dim_others: !nets.is_empty(),
            nets,
            ..Highlight::default()
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            let events = self.drawing.show(ui, &highlight, &self.places);
            if let Some(owners) = events.clicked.filter(|_| !self.refused) {
                self.winding = owners.iter().find_map(|o| self.part.winding_of(o));
                ui.ctx().request_repaint();
            }
        });
        legend::controls(ui, rect, |ui| drawing_controls(ui, &mut self.drawing));
        legend::drawing(ui, rect, &mut self.drawing);
    }

    fn board(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let nets = self.lit();
        let board = &self.part.mounted;
        self.scene
            .show_nets(ui.ctx(), &mut self.highlighter, board, &nets);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            self.scene.show(ui, &BTreeSet::new());
        });
        legend::controls(ui, rect, |ui| {
            scene_controls(ui, &mut self.scene);
        });
        legend::scene(ui, rect, &mut self.scene, board);
    }

    /// The windings with their ends. A click lights one up in both views, a second one ends that.
    fn windings(&mut self, ui: &mut egui::Ui) {
        if self.part.windings.is_empty() {
            return;
        }
        let count = self.part.windings.len();
        PropertySection::new("Windings")
            .count(count)
            .show(ui, |ui| {
                let list = List::new("windings").label("Windings").show(ui, |list| {
                    for (i, winding) in self.part.windings.iter().enumerate() {
                        let ends = winding.ends.iter().map(|(_, pad)| pad.as_str());
                        let ends = ends.collect::<Vec<_>>().join(", ");
                        let row = ListRow::new(i.to_string(), &winding.name).meta(ends);
                        list.row(row.size(Size::Sm).action().current(self.winding == Some(i)));
                    }
                });
                if let Some(pressed) = list.pressed.and_then(|key| key.parse().ok()) {
                    self.winding = (self.winding != Some(pressed)).then_some(pressed);
                    ui.ctx().request_repaint();
                }
            });
    }
}

impl eframe::App for Lab {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// Starts the lab in the page's `<canvas id="copper-lab">`. A `#` and the id of a generator in the address opens
/// that one.
///
/// # Panics
///
/// When the page has no window, document or such canvas.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use wasm_bindgen::JsCast;
    // It fails when the page has a logger already, which then goes on.
    let _ = eframe::WebLogger::init(log::LevelFilter::Warn);
    wasm_bindgen_futures::spawn_local(async {
        let window = web_sys::window().expect("a window");
        let document = window.document().expect("a document");
        let asked = window.location().hash().ok();
        let canvas = document
            .get_element_by_id("copper-lab")
            .expect("a canvas with id copper-lab")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("a canvas");
        let options = eframe::WebOptions {
            depth_buffer: 24,
            ..Default::default()
        };
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                options,
                Box::new(move |cc| {
                    let asked = asked.as_deref().and_then(|a| a.strip_prefix('#'));
                    Ok(Box::new(Lab::new(cc, asked)))
                }),
            )
            .await;
        if let Some(loading) = document.get_element_by_id("loading") {
            match result {
                Ok(()) => loading.remove(),
                Err(e) => loading.set_inner_html(&format!("<p>Could not start: {e:?}</p>")),
            }
        }
    });
}

#[cfg(test)]
mod tests;
