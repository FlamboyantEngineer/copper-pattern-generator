//! The panel of designs: keep the values under a name, open them again, and hand them on as a text.

use eframe::egui;
use rusty_components::{Banner, Button, Glyph, PropertySection, Size, TextField, Tone, Variant};

use crate::design::Design;
use crate::store::{Store, is_name};

/// What the user types in the panel, and what came of the last button.
#[derive(Default)]
pub(crate) struct Shelf {
    pub(crate) store: Store,
    /// The names in the store, read again after each change.
    names: Option<Vec<String>>,
    name: String,
    pasted: String,
    said: Option<(Tone, String)>,
}

impl Shelf {
    pub(crate) fn new(store: Store) -> Self {
        Self {
            store,
            ..Self::default()
        }
    }

    /// Shows the panel for the design that is open. Returns another one that the user opens.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, open: &Design) -> Option<Design> {
        let mut chosen = None;
        if let Some((tone, said)) = &self.said {
            Banner::new("said")
                .tone(*tone)
                .description(said)
                .inline(true)
                .show(ui);
        }
        PropertySection::new("Kept designs").show(ui, |ui| {
            if self.store.is_there() {
                chosen = self.kept(ui, open);
            } else {
                ui.label("This page cannot keep designs. Copy them as text and keep that.");
            }
        });
        PropertySection::new("As text").show(ui, |ui| {
            let copy = Button::new("Copy design")
                .start_glyph(Glyph::DocumentDuplicate)
                .variant(Variant::Outline)
                .size(Size::Sm);
            if ui.add(copy).clicked() {
                ui.ctx().copy_text(open.text());
                self.said = Some((Tone::Success, "The design is on the clipboard.".to_owned()));
            }
            TextField::new("Design from a text", &mut self.pasted)
                .placeholder("Paste it here")
                .multiline(true)
                .rows(3, Some(8))
                .show(ui);
            let read = Button::new("Open the text")
                .variant(Variant::Outline)
                .size(Size::Sm)
                .enabled(!self.pasted.trim().is_empty());
            if ui.add(read).clicked() {
                chosen = self.open(&self.pasted.clone(), "The design of the text is open.");
                if chosen.is_some() {
                    self.pasted.clear();
                }
            }
        });
        chosen
    }

    fn kept(&mut self, ui: &mut egui::Ui, open: &Design) -> Option<Design> {
        let mut chosen = None;
        TextField::new("Name", &mut self.name)
            .placeholder("Such as 48 V to 12 V")
            .show(ui);
        let name = self.name.trim().to_owned();
        let keep = Button::new("Keep design")
            .variant(Variant::Outline)
            .size(Size::Sm)
            .enabled(!name.is_empty());
        if ui.add(keep).clicked() {
            self.said = Some(self.keep(&name, open));
            self.names = None;
        }
        let names = self.names.get_or_insert_with(|| self.store.names()).clone();
        for name in names {
            ui.horizontal(|ui| {
                let remove = Button::icon(Glyph::Trash, format!("Delete {name}")).size(Size::Sm);
                if ui.add(remove.variant(Variant::Ghost)).clicked() {
                    self.store.remove(&name);
                    self.names = None;
                    self.said = Some((Tone::Info, format!("{name} is deleted.")));
                }
                let show = Button::new(&name).variant(Variant::Ghost).size(Size::Sm);
                if ui.add(show).on_hover_text("Open this design").clicked() {
                    let text = self.store.read(&name).unwrap_or_default();
                    chosen = self.open(&text, &format!("{name} is open."));
                    if chosen.is_some() {
                        self.name.clone_from(&name);
                    }
                }
            });
        }
        chosen
    }

    fn keep(&self, name: &str, open: &Design) -> (Tone, String) {
        if !is_name(name) {
            let said = "A name has letters, digits, spaces and simple signs such as - and _.";
            return (Tone::Danger, said.to_owned());
        }
        match self.store.write(name, &open.text()) {
            Ok(()) => (Tone::Success, format!("{name} is kept.")),
            Err(why) => (Tone::Danger, format!("{name} is not kept. {why}")),
        }
    }

    fn open(&mut self, text: &str, done: &str) -> Option<Design> {
        match Design::read(text) {
            Ok(design) => {
                self.said = Some((Tone::Success, done.to_owned()));
                Some(design)
            }
            Err(why) => {
                self.said = Some((Tone::Danger, why));
                None
            }
        }
    }
}
