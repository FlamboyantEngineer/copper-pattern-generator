//! How the coils of a winding are joined.

use ecad_model::Diagnostic;

/// Coils in series and in parallel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Connection {
    /// A coil by its place in the list, and whether it is reversed.
    Coil(usize, bool),
    Series(Vec<Self>),
    Parallel(Vec<Self>),
}

/// The deepest brackets.
const DEEPEST: usize = 50;

impl Connection {
    /// The connection of the coils with these `names` that `text` says.
    ///
    /// # Errors
    ///
    /// `transformer.connection` for a text that is none, or that does not have every coil once.
    pub(crate) fn parse(
        text: &str,
        winding: &str,
        names: &[&str],
    ) -> Result<Self, Box<Diagnostic>> {
        let all = || (0..names.len()).map(|coil| Self::Coil(coil, false));
        match text.trim() {
            "" | "series" => return Ok(Self::Series(all().collect())),
            "parallel" => return Ok(Self::Parallel(all().collect())),
            _ => {}
        }
        let mut parser = Parser {
            rest: text,
            names,
            used: vec![false; names.len()],
        };
        let problem = |message: String| {
            let message = format!("The connection of {winding}: {message}");
            Box::new(Diagnostic::error("transformer.connection", message).about("windings"))
        };
        let out = parser.parallel(0).map_err(problem)?;
        if !parser.rest.trim().is_empty() {
            return Err(problem(format!("\"{}\" is left over.", parser.rest.trim())));
        }
        let missing: Vec<_> = names
            .iter()
            .zip(&parser.used)
            .filter_map(|(name, used)| (!used).then_some(*name))
            .collect();
        if missing.is_empty() {
            Ok(out)
        } else {
            Err(problem(format!("{} is missing.", missing.join(", "))))
        }
    }

    /// The turns around each pillar, given those of each coil. `None` when parallel coils differ.
    pub(crate) fn turns(&self, coils: &[&[i32]]) -> Option<Vec<i32>> {
        match self {
            Self::Coil(at, reversed) => {
                let sign = if *reversed { -1 } else { 1 };
                Some(coils.get(*at)?.iter().map(|turns| sign * turns).collect())
            }
            Self::Series(items) => {
                let mut sum: Vec<i32> = Vec::new();
                for item in items {
                    let turns = item.turns(coils)?;
                    sum.resize(turns.len(), 0);
                    for (sum, turns) in sum.iter_mut().zip(turns) {
                        *sum += turns;
                    }
                }
                Some(sum)
            }
            Self::Parallel(items) => {
                let mut items = items.iter().map(|item| item.turns(coils));
                let first = items.next()??;
                items
                    .all(|turns| turns.as_ref() == Some(&first))
                    .then_some(first)
            }
        }
    }

    /// The resistance, given that of each coil.
    pub(crate) fn resistance(&self, coils: &[f64]) -> f64 {
        match self {
            Self::Coil(at, _) => coils.get(*at).copied().unwrap_or_default(),
            Self::Series(items) => items.iter().map(|item| item.resistance(coils)).sum(),
            Self::Parallel(items) => {
                let conductance: f64 = items.iter().map(|item| 1.0 / item.resistance(coils)).sum();
                1.0 / conductance
            }
        }
    }
}

struct Parser<'a> {
    rest: &'a str,
    names: &'a [&'a str],
    used: Vec<bool>,
}

impl Parser<'_> {
    fn take(&mut self, sign: char) -> bool {
        match self.rest.trim_start().strip_prefix(sign) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn parallel(&mut self, depth: usize) -> Result<Connection, String> {
        let first = self.series(depth)?;
        let mut items = vec![first];
        while self.take('|') {
            items.push(self.series(depth)?);
        }
        Ok(Connection::Parallel(items))
    }

    fn series(&mut self, depth: usize) -> Result<Connection, String> {
        let first = self.coil(depth)?;
        let mut items = vec![first];
        while self.take('+') {
            items.push(self.coil(depth)?);
        }
        Ok(Connection::Series(items))
    }

    fn coil(&mut self, depth: usize) -> Result<Connection, String> {
        let reversed = self.take('!');
        if !reversed && self.take('(') {
            if depth >= DEEPEST {
                return Err("The brackets are too deep.".to_owned());
            }
            let inside = self.parallel(depth + 1)?;
            return if self.take(')') {
                Ok(inside)
            } else {
                Err("A bracket is not closed.".to_owned())
            };
        }
        self.rest = self.rest.trim_start();
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '.')
            .unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        let at = self.names.iter().position(|n| n.eq_ignore_ascii_case(name));
        let Some(at) = at else {
            let known = self.names.join(", ");
            return Err(format!("\"{name}\" is no coil of it. They are {known}."));
        };
        match self.used.get_mut(at) {
            Some(used) if !*used => *used = true,
            _ => return Err(format!("{name} is there twice.")),
        }
        Ok(Connection::Coil(at, reversed))
    }
}
