//! The analysis configuration the opt-in rules read, in Archify's shape (`code-analysis --config file.json`): a key
//! the rules do not know is left alone, a key they read is validated whole or refused, never checked by halves.

use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;
use serde_json::Value;

use crate::bank::rules::{
    BOUNDARIES_FROM, BOUNDARIES_GLOBS, BOUNDARIES_LAYERS, BOUNDARIES_ONE_OF, BOUNDARIES_RULES, BOUNDARIES_SHAPE,
    BOUNDARIES_UNKNOWN, CONFIG_BOUNDARIES, CONFIG_DUPLICATES, DUPLICATES_BOOLEAN, DUPLICATES_BYTES,
    DUPLICATES_CONSISTENT, DUPLICATES_ENABLED, DUPLICATES_EXACT, DUPLICATES_EXECUTABLE, DUPLICATES_EXECUTABLE_NAMED,
    DUPLICATES_IDENTIFIERS, DUPLICATES_IDENTIFIERS_ONE_OF, DUPLICATES_KNOWN, DUPLICATES_LINES, DUPLICATES_OBJECT,
    DUPLICATES_TIMEOUT, DUPLICATES_TOKENS, DUPLICATES_UNSUPPORTED, DUPLICATES_WHOLE_PREFIX, Whole,
};

/// A configuration the rules refuse, with Archify's reason.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Invalid(pub String);

/// One layer: its name and the files it claims, by glob.
#[derive(Debug, Clone)]
pub struct Layer {
    pub name: String,
    globs: Vec<GlobMatcher>,
}

/// What a rule says a layer may not depend on: a closed list (`allow`) or a black list (`disallow`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    Allow(Vec<String>),
    Disallow(Vec<String>),
}

/// One boundary rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boundary {
    pub from: String,
    pub reach: Reach,
    pub reason: Option<String>,
}

impl Boundary {
    /// Whether this rule forbids its layer to depend on `to`.
    #[must_use]
    pub fn forbids(&self, to: &str) -> bool {
        match &self.reach {
            Reach::Allow(allowed) => !allowed.iter().any(|l| l == to),
            Reach::Disallow(denied) => denied.iter().any(|l| l == to),
        }
    }
}

/// The declared layers, in declaration order, and the rules between them.
#[derive(Debug, Clone, Default)]
pub struct Boundaries {
    pub layers: Vec<Layer>,
    pub rules: Vec<Boundary>,
}

impl Boundaries {
    /// The layer of a file: the first declared whose globs match it.
    #[must_use]
    pub fn layer_of(&self, path: &str) -> Option<&str> {
        self.layers
            .iter()
            .find(|layer| layer.globs.iter().any(|glob| glob.is_match(path)))
            .map(|layer| layer.name.as_str())
    }

    /// The first rule of layer `from` that forbids `to`.
    #[must_use]
    pub fn forbidding(&self, from: &str, to: &str) -> Option<&Boundary> {
        self.rules.iter().find(|rule| rule.from == from && rule.forbids(to))
    }
}

/// A rule as written: exactly one of `allow` and `disallow`.
#[derive(Deserialize)]
struct Written {
    from: String,
    allow: Option<Vec<String>>,
    disallow: Option<Vec<String>>,
    reason: Option<String>,
}

/// What the duplicate rule was asked: how long a match must be and whether names count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duplicates {
    pub min_tokens: usize,
    pub min_lines: usize,
    /// Names match by the shape of their repetitions (`identifiers: "consistent"`), not by their text.
    pub consistent: bool,
    /// A file with more bytes is left out.
    pub max_file_bytes: usize,
}

/// What the opt-in rules were configured with; nothing, when the file says nothing about them.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub boundaries: Option<Boundaries>,
    pub duplicates: Option<Duplicates>,
}

impl Settings {
    fn invalid(message: impl Into<String>) -> Invalid {
        Invalid(message.into())
    }

    /// A glob as Archify reads one: `*` stays inside a segment, `**/` spans any, braces alternate.
    fn parse_glob(glob: &str) -> Result<GlobMatcher, Invalid> {
        GlobBuilder::new(glob)
            .literal_separator(true)
            .build()
            .map(|g| g.compile_matcher())
            .map_err(|e| Self::invalid(format!("{glob}: {e}")))
    }

    fn parse_layers(raw: &Value) -> Result<Vec<Layer>, Invalid> {
        let layers = raw
            .as_object()
            .filter(|layers| !layers.is_empty())
            .ok_or_else(|| Self::invalid(BOUNDARIES_LAYERS))?;
        layers
            .iter()
            .map(|(name, globs)| {
                let list = match globs {
                    Value::String(one) => vec![one.as_str()],
                    Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
                    _ => Vec::new(),
                };
                let whole = globs.as_array().is_none_or(|many| many.len() == list.len());
                (whole && !list.is_empty() && list.iter().all(|g| !g.is_empty()))
                    .then_some(list)
                    .ok_or_else(|| Self::invalid(format!("Layer \"{name}\" {BOUNDARIES_GLOBS}")))?
                    .into_iter()
                    .map(Self::parse_glob)
                    .collect::<Result<Vec<_>, _>>()
                    .map(|globs| Layer {
                        name: name.clone(),
                        globs,
                    })
            })
            .collect()
    }

    fn parse_rule(index: usize, raw: &Value, known: &[&str]) -> Result<Boundary, Invalid> {
        let at = index + 1;
        let written: Written =
            serde_json::from_value(raw.clone()).map_err(|e| Self::invalid(format!("Rule {at}: {e}")))?;
        known
            .contains(&written.from.as_str())
            .then_some(())
            .ok_or_else(|| Self::invalid(format!("Rule {at} {BOUNDARIES_FROM} \"{}\".", written.from)))?;
        let reach = match (written.allow, written.disallow) {
            (Some(allow), None) => Reach::Allow(allow),
            (None, Some(disallow)) => Reach::Disallow(disallow),
            _ => return Err(Self::invalid(format!("Rule {at} {BOUNDARIES_ONE_OF}"))),
        };
        let (Reach::Allow(names) | Reach::Disallow(names)) = &reach;
        names
            .iter()
            .find(|name| !known.contains(&name.as_str()))
            .map_or(Ok(()), |name| {
                Err(Self::invalid(format!("Rule {at} {BOUNDARIES_UNKNOWN} \"{name}\".")))
            })?;
        Ok(Boundary {
            from: written.from,
            reach,
            reason: written.reason.filter(|r| !r.is_empty()),
        })
    }

    fn parse_boundaries(raw: &Value) -> Result<Boundaries, Invalid> {
        let object = raw.as_object().ok_or_else(|| Self::invalid(BOUNDARIES_SHAPE))?;
        let layers = Self::parse_layers(object.get("layers").unwrap_or(&Value::Null))?;
        let known = layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>();
        let rules = object
            .get("rules")
            .and_then(Value::as_array)
            .filter(|rules| !rules.is_empty())
            .ok_or_else(|| Self::invalid(BOUNDARIES_RULES))?
            .iter()
            .enumerate()
            .map(|(index, rule)| Self::parse_rule(index, rule, &known))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Boundaries { layers, rules })
    }

    fn refused(field: &str, reason: &str) -> Invalid {
        Self::invalid(format!("{CONFIG_DUPLICATES}.{field} {reason}"))
    }

    /// A whole number within its limit however the document spells it (`5` or `5.0`), or what it is when unset.
    fn whole(object: &serde_json::Map<String, Value>, (key, max, default): Whole) -> Result<usize, Invalid> {
        object
            .get(key)
            .map_or(Some(default), |raw| {
                raw.as_number()
                    .and_then(|n| n.to_string().trim_end_matches(".0").parse::<u64>().ok())
                    .filter(|n| (1..=max).contains(n))
            })
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
            .ok_or_else(|| Self::refused(key, &format!("{DUPLICATES_WHOLE_PREFIX}{max}.")))
    }

    /// The duplicate rule as configured; `None` when it is switched off, whatever else the object says.
    fn parse_duplicates(raw: &Value) -> Result<Option<Duplicates>, Invalid> {
        let object = raw
            .as_object()
            .ok_or_else(|| Self::refused(DUPLICATES_ENABLED, DUPLICATES_OBJECT))?;
        match object.get(DUPLICATES_ENABLED).and_then(Value::as_bool) {
            None => return Err(Self::refused(DUPLICATES_ENABLED, DUPLICATES_BOOLEAN)),
            Some(false) => return Ok(None),
            Some(true) => {}
        }
        object
            .keys()
            .find(|key| !DUPLICATES_KNOWN.contains(&key.as_str()))
            .map_or(Ok(()), |key| Err(Self::refused(key, DUPLICATES_UNSUPPORTED)))?;
        let min_tokens = Self::whole(object, DUPLICATES_TOKENS)?;
        let min_lines = Self::whole(object, DUPLICATES_LINES)?;
        Self::whole(object, DUPLICATES_TIMEOUT)?;
        let max_file_bytes = Self::whole(object, DUPLICATES_BYTES)?;
        let consistent = match object.get(DUPLICATES_IDENTIFIERS).and_then(Value::as_str) {
            None if !object.contains_key(DUPLICATES_IDENTIFIERS) => false,
            Some(DUPLICATES_EXACT) => false,
            Some(DUPLICATES_CONSISTENT) => true,
            _ => return Err(Self::refused(DUPLICATES_IDENTIFIERS, DUPLICATES_IDENTIFIERS_ONE_OF)),
        };
        object
            .get(DUPLICATES_EXECUTABLE)
            .is_none_or(|raw| {
                raw.as_str()
                    .is_some_and(|name| !name.trim().is_empty() && !name.contains('\0'))
            })
            .then_some(())
            .ok_or_else(|| Self::refused(DUPLICATES_EXECUTABLE, DUPLICATES_EXECUTABLE_NAMED))?;
        Ok(Some(Duplicates {
            min_tokens,
            min_lines,
            consistent,
            max_file_bytes,
        }))
    }

    /// The settings a configuration document gives.
    ///
    /// # Errors
    /// The document is not JSON, or a key the rules read is malformed.
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let document: Value = serde_json::from_str(text).map_err(|e| Self::invalid(e.to_string()))?;
        let boundaries = document
            .get(CONFIG_BOUNDARIES)
            .filter(|raw| !raw.is_null())
            .map(Self::parse_boundaries)
            .transpose()?;
        let duplicates = document
            .get(CONFIG_DUPLICATES)
            .map(Self::parse_duplicates)
            .transpose()?
            .flatten();
        Ok(Self { boundaries, duplicates })
    }
}

#[cfg(test)]
mod tests;
