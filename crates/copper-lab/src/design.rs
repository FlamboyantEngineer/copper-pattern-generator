//! A generator with its values as a text, to keep, to send and to open again.

use ecad_generate::{Generator, Values, resolve};

use crate::{GENERATORS, reasons};

/// The place of a generator in [`GENERATORS`] with values that differ from the usual ones.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Design {
    pub(crate) generator: usize,
    pub(crate) values: Values,
}

/// The names of the parts of the text.
const GENERATOR: &str = "generator";
const VALUES: &str = "values";

impl Design {
    /// The design as JSON.
    pub(crate) fn text(&self) -> String {
        let id = GENERATORS.get(self.generator).map_or("", |g| g.about().id);
        let design = serde_json::json!({ GENERATOR: id, VALUES: self.values });
        serde_json::to_string_pretty(&design).unwrap_or_default()
    }

    /// The design of a text.
    ///
    /// # Errors
    ///
    /// Why it is none, in a sentence for people. Values have to fit their parameters.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let mut design: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("This is no design: {e}."))?;
        let id = design.get(GENERATOR).and_then(|id| id.as_str());
        let id = id.ok_or("This is no design: it names no generator.")?;
        let (generator, made_by) =
            named(id).ok_or_else(|| format!("There is no generator {id}."))?;
        let values = design.get_mut(VALUES).map(serde_json::Value::take);
        let values: Values = serde_json::from_value(values.unwrap_or_default())
            .map_err(|e| format!("The values of the design cannot be read: {e}."))?;
        let parameters = made_by.parameters();
        match resolve(&parameters, &values) {
            Ok(_) => Ok(Self { generator, values }),
            Err(problems) => Err(reasons(&problems, &parameters).join(" ")),
        }
    }
}

/// The generator with this id and its place.
pub(crate) fn named(id: &str) -> Option<(usize, &'static dyn Generator)> {
    let mut all = GENERATORS.into_iter().enumerate();
    all.find(|(_, generator)| generator.about().id == id)
}
