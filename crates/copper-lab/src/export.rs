//! The files of a part and their way out: the clipboard on the web, where a page in a frame cannot save a file, and a
//! file on the desktop.

use ecad_draw::DrawLayer;
use eframe::egui;

use crate::part::Part;

/// A file that a part can be written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// The footprint for KiCad.
    KiCad,
    /// The drawing of the footprint.
    Svg,
    /// The 3D model of the part.
    Step,
}

/// Files, which only the desktop has.
#[cfg(not(target_arch = "wasm32"))]
impl Format {
    pub(crate) const ALL: [Self; 3] = [Self::KiCad, Self::Svg, Self::Step];

    /// The ending of its files.
    pub(crate) const fn ending(self) -> &'static str {
        match self {
            Self::KiCad => "kicad_mod",
            Self::Svg => "svg",
            Self::Step => "step",
        }
    }

    /// The format of a file by its ending.
    pub(crate) fn of(file: &std::path::Path) -> Option<Self> {
        let ending = file.extension()?.to_str()?.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.ending() == ending)
    }
}

impl Format {
    /// What the button says.
    pub(crate) const fn button(self) -> &'static str {
        if cfg!(target_arch = "wasm32") {
            match self {
                Self::KiCad => "Copy for KiCad",
                Self::Svg => "Copy drawing as SVG",
                Self::Step => "Copy core as STEP",
            }
        } else {
            match self {
                Self::KiCad => "Save for KiCad",
                Self::Svg => "Save drawing as SVG",
                Self::Step => "Save core as STEP",
            }
        }
    }

    /// The part in this format, `None` for one that it has nothing for. A drawing has the layers that are `shown`.
    pub(crate) fn text(self, part: &Part, shown: &dyn Fn(&DrawLayer) -> bool) -> Option<String> {
        match self {
            Self::KiCad => part.kicad.as_ref().ok().cloned(),
            Self::Svg => Some(ecad_svg::render_drawing(&part.drawing, shown)),
            Self::Step => part.step(),
        }
    }
}

/// What a user has to know about the way out.
pub(crate) const ABOUT: &str = if cfg!(target_arch = "wasm32") {
    "Paste it in the footprint editor or on a board"
} else {
    "Writes a .kicad_mod file into the folder that the lab was started in"
};

/// Where files go.
#[derive(Default)]
pub(crate) struct Exporter {
    /// Their folder, empty for the current one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) folder: std::path::PathBuf,
}

impl Exporter {
    /// Exports a part and says what happened.
    #[cfg(target_arch = "wasm32")]
    #[expect(clippy::unused_self, reason = "the desktop has a folder")]
    pub(crate) fn export(&self, ctx: &egui::Context, _: &str, _: Format, text: &str) -> String {
        ctx.copy_text(text.to_owned());
        "Copied".to_owned()
    }

    /// Exports the part `name` and says what happened. A file that is there stays as it is.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn export(
        &self,
        _: &egui::Context,
        name: &str,
        format: Format,
        text: &str,
    ) -> String {
        let plain = |c: char| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        };
        let name: String = name.chars().map(plain).collect();
        let ending = format.ending();
        let mut file = format!("{name}.{ending}");
        let mut count = 1;
        while self.folder.join(&file).exists() {
            count += 1;
            file = format!("{name}_{count}.{ending}");
        }
        match std::fs::write(self.folder.join(&file), text) {
            Ok(()) => format!("Saved {file}"),
            Err(e) => format!("Not saved: {e}"),
        }
    }
}
