//! The way of a footprint to KiCad: the clipboard on the web, where a page in a frame cannot save a file, and a file
//! on the desktop.

use eframe::egui;

/// What the button says, and what a user has to know.
#[cfg(target_arch = "wasm32")]
pub(crate) const BUTTON: [&str; 2] = [
    "Copy for KiCad",
    "Paste it in the footprint editor or on a board",
];
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const BUTTON: [&str; 2] = [
    "Save for KiCad",
    "Writes a .kicad_mod file into the folder that the lab was started in",
];

/// Where it goes.
#[derive(Default)]
pub(crate) struct Exporter {
    /// The folder of the files, empty for the current one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) folder: std::path::PathBuf,
}

impl Exporter {
    /// Exports the footprint `name` and says what happened.
    #[cfg(target_arch = "wasm32")]
    #[expect(clippy::unused_self, reason = "the desktop has a folder")]
    pub(crate) fn export(&self, ctx: &egui::Context, _: &str, text: &str) -> String {
        ctx.copy_text(text.to_owned());
        "Copied".to_owned()
    }

    /// Exports the footprint `name` and says what happened. A file that is there stays as it is.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export(&self, _: &egui::Context, name: &str, text: &str) -> String {
        let plain = |c: char| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        };
        let name: String = name.chars().map(plain).collect();
        let mut file = format!("{name}.kicad_mod");
        let mut count = 1;
        while self.folder.join(&file).exists() {
            count += 1;
            file = format!("{name}_{count}.kicad_mod");
        }
        match std::fs::write(self.folder.join(&file), text) {
            Ok(()) => format!("Saved {file}"),
            Err(e) => format!("Not saved: {e}"),
        }
    }
}
