//! The same capability names and independent versions apply to both bindings.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, num::NonZeroU32, str::FromStr};

/// A name with one or more qualified components, and a positive major.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Requirement {
    name: String,
    major: NonZeroU32,
}

impl Requirement {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn major(&self) -> u32 {
        self.major.get()
    }
}

impl fmt::Display for Requirement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}@{}", self.name, self.major)
    }
}

impl FromStr for Requirement {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            format!(
                "Invalid capability {text:?}; expected a name and positive major (scene.raycast@1)"
            )
        };
        let (name, major) = text.split_once('@').ok_or_else(invalid)?;
        if !name.contains('.')
            || !name.split('.').all(valid_segment)
            || !major.starts_with(|c: char| matches!(c, '1'..='9'))
            || !major.bytes().all(|c| c.is_ascii_digit())
        {
            return Err(invalid());
        }
        Ok(Self {
            name: name.into(),
            major: major.parse().map_err(|_| invalid())?,
        })
    }
}

fn valid_segment(segment: &str) -> bool {
    segment.starts_with(|c: char| c.is_ascii_lowercase())
        && segment
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capability {
    pub minor: u32,
    /// Named limits in the units published by the capability.
    #[serde(default)]
    pub limits: BTreeMap<String, u64>,
}

/// Offer only capabilities whose required slots and local implementations are present.
pub type Catalog = BTreeMap<Requirement, Capability>;

/// Resolve the exact major in the negotiated catalog for a binding's runtime query.
pub fn query(catalog: &Catalog, name: &str, major: u32) -> Option<Capability> {
    let requirement = format!("{name}@{major}").parse().ok()?;
    catalog.get(&requirement).cloned()
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Requirements {
    entries: BTreeMap<Requirement, bool>,
}

impl Requirements {
    pub fn parse(required: &[String], optional: &[String]) -> Result<Self, String> {
        let mut entries = BTreeMap::new();
        for (list, required) in [(required, true), (optional, false)] {
            for text in list {
                let key = text.parse()?;
                if entries.insert(key, required).is_some() {
                    return Err(format!("Capability {text} is declared twice"));
                }
            }
        }
        Ok(Self { entries })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolve everything before the caller publishes any registration.
    pub fn negotiate(&self, offered: &Catalog) -> Result<Catalog, String> {
        let mut negotiated = Catalog::new();
        for (requirement, required) in &self.entries {
            if let Some(capability) = offered.get(requirement) {
                negotiated.insert(requirement.clone(), capability.clone());
            } else if *required {
                return Err(format!("Required capability {requirement} is unavailable"));
            }
        }
        Ok(negotiated)
    }
}
