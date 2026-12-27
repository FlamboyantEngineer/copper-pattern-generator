//! The generators without a window, for scripts.

use std::fmt::Write as _;
use std::path::PathBuf;

use ecad_generate::{Generator, Kind, Value, Values, run};

use crate::design::{Design, named};
use crate::export::Format;
use crate::part::Part;
use crate::{GENERATORS, reasons};

/// What the arguments of the program ask for.
#[derive(Debug, PartialEq)]
pub enum Task {
    /// Open the window, with a design when one was given.
    Window(Option<Opened>),
    /// Write this text and end.
    Say(String),
}

/// What a window opens with.
#[derive(Debug, PartialEq)]
pub struct Opened(pub(crate) Design);

/// How to use the program.
const USAGE: &str = "\
copperlab [GENERATOR] [PARAMETER=VALUE]...             opens the window
copperlab GENERATOR [PARAMETER=VALUE]... --out FILE    writes FILE, .kicad_mod, .svg, .step or .json (the values)
copperlab GENERATOR [PARAMETER=VALUE]... --figures     writes the figures and notes only
copperlab GENERATOR --parameters                       lists the parameters with their usual values

--design FILE   takes the generator and the values of a design (.json), which others on the line replace
--force         writes over a file that is there
A list, such as the layers of a transformer, is given as JSON: 'windings=[{\"name\":\"P1\",\"role\":\"primary\"}]'

Generators:
";

/// Does what the arguments ask for, up to a window.
///
/// # Errors
///
/// What is wrong with the arguments, the values or the file.
pub fn run_arguments(arguments: impl Iterator<Item = String>) -> Result<Task, String> {
    let mut asked = Asked::default();
    let mut rest = arguments;
    while let Some(argument) = rest.next() {
        let mut file = |what: &str| {
            let file = rest.next();
            file.map(PathBuf::from)
                .ok_or_else(|| format!("{what} needs a file."))
        };
        match argument.as_str() {
            "--help" | "-h" => return Ok(Task::Say(usage())),
            "--out" => asked.out = Some(file("--out")?),
            "--design" => {
                let file = file("--design")?;
                let text = std::fs::read_to_string(&file);
                let text = text.map_err(|e| format!("{}: {e}", file.display()))?;
                asked.design = Some(Design::read(&text)?);
            }
            "--figures" => asked.figures = true,
            "--parameters" => asked.parameters = true,
            "--force" => asked.force = true,
            other if other.starts_with("--") => {
                return Err(format!("There is no option {other}. Try --help."));
            }
            other => match other.split_once('=') {
                Some((id, value)) => asked.values.push((id.to_owned(), value.to_owned())),
                None => asked.generator = Some(other.to_owned()),
            },
        }
    }
    asked.answer()
}

fn usage() -> String {
    let mut out = USAGE.to_owned();
    for generator in GENERATORS {
        let about = generator.about();
        let _ = writeln!(out, "  {:<24} {}", about.id, about.title);
    }
    out
}

#[derive(Default)]
struct Asked {
    generator: Option<String>,
    design: Option<Design>,
    values: Vec<(String, String)>,
    out: Option<PathBuf>,
    figures: bool,
    parameters: bool,
    force: bool,
}

impl Asked {
    fn answer(self) -> Result<Task, String> {
        let by_name = match &self.generator {
            Some(id) => {
                let found = named(id).ok_or_else(|| {
                    format!("There is no generator {id}. --help lists all of them.")
                })?;
                Some(found.0)
            }
            None => None,
        };
        let given = by_name.is_some() || self.design.is_some() || !self.values.is_empty();
        let mut design = self.design.unwrap_or(Design {
            generator: by_name.unwrap_or(0),
            values: Values::default(),
        });
        if by_name.is_some_and(|at| at != design.generator) {
            return Err("The design is of another generator.".to_owned());
        }
        let Some(generator) = GENERATORS.get(design.generator).copied() else {
            return Err("There is no such generator.".to_owned());
        };
        for (id, text) in &self.values {
            design.values.set(id.as_str(), value(generator, id, text)?);
        }
        if self.parameters {
            return Ok(Task::Say(parameters(generator)));
        }
        if self.out.is_none() && !self.figures {
            return Ok(Task::Window(given.then_some(Opened(design))));
        }
        let made = run(generator, &design.values)
            .map_err(|problems| reasons(&problems, &generator.parameters()).join("\n"))?;
        let part = Part::new(made);
        let mut said = describe(&part);
        if let Some(file) = &self.out {
            let json = file.extension().is_some_and(|e| e == "json");
            let text = if json {
                Some(design.text())
            } else {
                let format = Format::of(file);
                let format = format.ok_or("A file ends with .kicad_mod, .svg, .step or .json.")?;
                format.text(&part, &|layer| layer.visible)
            };
            let text = text.ok_or("The part has nothing for a file of this kind.")?;
            if file.exists() && !self.force {
                return Err(format!(
                    "{} is there already. --force writes over it.",
                    file.display()
                ));
            }
            std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            let _ = writeln!(said, "Wrote {}", file.display());
        }
        Ok(Task::Say(said))
    }
}

/// The value of an argument, as its parameter needs it.
fn value(generator: &dyn Generator, id: &str, text: &str) -> Result<Value, String> {
    let all = generator.parameters();
    let parameter = all.iter().find(|p| p.id == id);
    let parameter = parameter
        .ok_or_else(|| format!("There is no parameter {id}. --parameters lists all of them."))?;
    let wrong = |wanted: &str| format!("{id} is {text}. It has to be {wanted}.");
    match &parameter.kind {
        Kind::Number { .. } | Kind::Count { .. } => {
            let number: f64 = text.parse().map_err(|_| wrong("a number"))?;
            Ok(number.into())
        }
        Kind::Flag => {
            let flag: bool = text.parse().map_err(|_| wrong("true or false"))?;
            Ok(flag.into())
        }
        Kind::Choice { .. } | Kind::Text => Ok(text.into()),
        Kind::List { .. } => {
            let rows: Vec<Values> =
                serde_json::from_str(text).map_err(|e| wrong(&format!("a list as JSON ({e})")))?;
            Ok(rows.into())
        }
        _ => Err(format!("{id} cannot be given on the command line.")),
    }
}

fn parameters(generator: &dyn Generator) -> String {
    let mut out = String::new();
    for parameter in generator.parameters() {
        let usual = serde_json::to_string(&parameter.default).unwrap_or_default();
        let unit = match &parameter.kind {
            Kind::Number { unit, .. } => unit,
            _ => "",
        };
        let usual = usual.strip_suffix(".0").unwrap_or(&usual);
        let line = format!("{}={usual} {unit}", parameter.id);
        let _ = writeln!(out, "{}", line.trim_end());
        let about = format!("{}. {}", parameter.label, parameter.help);
        let _ = writeln!(out, "    {}", about.trim_end());
        if let Kind::Choice { options } = &parameter.kind {
            for option in options {
                let _ = writeln!(out, "    {}: {}", option.id, option.label);
            }
        }
    }
    out
}

/// The name, figures and notes of a part.
fn describe(part: &Part) -> String {
    let mut out = format!("{}\n", part.name());
    for figure in &part.made.figures {
        let value = (figure.value * 1e4).round() / 1e4;
        let line = format!("{}: {value} {}", figure.label, figure.unit);
        let _ = writeln!(out, "{}", line.trim_end());
    }
    for note in &part.made.diagnostics {
        let _ = writeln!(out, "{}", note.message);
    }
    out
}
