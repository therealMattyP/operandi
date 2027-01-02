//! `tool.attr falloff.linear start.X 0.5`: a falloff's own settings by
//! command, with or without a tool on (GitHub #3220). They are the rows of
//! the falloff's section in Tool Properties and go the same way, so a live
//! tool follows and each line is one undo step.
//!
//! `falloff.<type>` is the first falloff of that type, `falloff.<number>`
//! the one with that number, as in `Reset Falloff 2`.
use super::falloff_panel::{FalloffFields, FalloffP, auto_size_layer, section_name};
use crate::tool_form::{Bind, Field, ToolFields};
use crate::*;

const OWNER: &str = "falloff.";
const AUTO_SIZE: &str = "autoSize";
const AXES: [&str; 3] = ["X", "Y", "Z"];
const QUERY: &str = "?";

type Answer = std::result::Result<Option<String>, String>;

/// A name without its punctuation and case, as `tool.attr` compares them.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.collect::<String>().to_ascii_lowercase()
}

/// The type a section's title names: "Soft Selection Falloff" is
/// `softselection`.
fn type_word(falloff: Falloff) -> String {
    let title = section_name(falloff);
    plain(title.strip_suffix(" Falloff").unwrap_or(title))
}

/// The layer `which` names: a number from 1, or a type.
fn layer_of(stack: &FalloffP, which: &str) -> std::result::Result<usize, String> {
    if let Ok(number) = which.parse::<usize>() {
        let layer = number.checked_sub(1).filter(|i| *i < stack.layers.len());
        return layer.ok_or_else(|| "There is no falloff with that number".to_owned());
    }
    let word = plain(which);
    let found = stack.layers.iter().position(|l| type_word(l.0) == word);
    found.ok_or_else(|| format!("No {which} falloff is on; turn it on with the Falloff command"))
}

/// A field of one layer: its name in a script, and for an X/Y/Z row the
/// name of the three together.
struct Named<'a> {
    field: &'a Field<FalloffP>,
    name: String,
    group: Option<String>,
}

fn named<'a>(field: &'a Field<FalloffP>, layer: usize) -> Option<Named<'a>> {
    let key = field.row.key.strip_prefix(&format!("falloff{layer}_"))?;
    let axis = field.link_axis.and_then(|a| AXES.get(a));
    let Some(axis) = axis else {
        let name = key.to_owned();
        return Some(Named {
            field,
            name,
            group: None,
        });
    };
    let group = key.trim_end_matches(|c: char| c.is_ascii_digit());
    Some(Named {
        field,
        name: format!("{group}.{axis}"),
        group: Some(group.to_owned()),
    })
}

impl Named<'_> {
    fn is(&self, attr: &str) -> bool {
        // An axis row's label is only "Y", so it goes by its name.
        let by_label = self.group.is_none() && plain(&self.field.row.label) == attr;
        by_label || plain(&self.name) == attr
    }
}

/// The X, Y and Z of `{x y z}`.
fn three_words(value: &str) -> Option<[&str; 3]> {
    let split = value.split([' ', ',']).filter(|w| !w.is_empty());
    split.collect::<Vec<_>>().try_into().ok()
}

impl Operandi {
    /// `tool.attr <owner> <attr> <value|?>` when `owner` names a falloff;
    /// `None` when it names something else.
    pub(crate) fn falloff_attr(&mut self, owner: &str, attr: &str, value: &str) -> Option<Answer> {
        let (start, which) = owner.split_at_checked(OWNER.len())?;
        if !start.eq_ignore_ascii_case(OWNER) {
            return None;
        }
        let Some(stack) = FalloffP::of(&self.editor) else {
            return Some(Err("No falloff is active".into()));
        };
        Some(layer_of(&stack, which).and_then(|i| self.layer_attr(stack, i, &plain(attr), value)))
    }

    fn layer_attr(&mut self, stack: FalloffP, layer: usize, attr: &str, value: &str) -> Answer {
        if attr == plain(AUTO_SIZE) {
            return self.auto_size_by_command(layer, stack.layers[layer].0, value);
        }
        let form = FalloffFields::form(self, &stack);
        let fields = form.fields();
        let rows: Vec<Named> = fields.iter().filter_map(|f| named(f, layer)).collect();
        let group: Vec<&Field<FalloffP>> = rows
            .iter()
            .filter(|r| r.group.as_deref().is_some_and(|g| plain(g) == attr))
            .map(|r| r.field)
            .collect();
        let row = rows.iter().find(|r| r.is(attr));
        let places = !group.is_empty() || row.is_some_and(|r| r.group.is_some());
        let answer = if group.len() == AXES.len() {
            self.vector_attr(stack, &group, value)
        } else if let Some(row) = row {
            let key = row.field.row.key.clone();
            self.tool_attr_form::<FalloffFields>(&key, value)
                .unwrap_or_else(|| Err("No falloff is active".into()))
        } else {
            let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
            return Err(format!(
                "This falloff has no setting \"{attr}\"; it has {}",
                names.join(", ")
            ));
        };
        if places && value != QUERY && answer.is_ok() && layer == 0 {
            self.falloff_is_placed();
        }
        answer
    }

    /// All three of an X/Y/Z group at once: `start {0 1 0}`.
    fn vector_attr(
        &mut self,
        mut stack: FalloffP,
        group: &[&Field<FalloffP>],
        value: &str,
    ) -> Answer {
        if value == QUERY {
            let numbers = group.iter().filter_map(|f| match &f.bind {
                Bind::Number { get, .. } => Some(get(&stack).to_string()),
                _ => None,
            });
            return Ok(Some(numbers.collect::<Vec<_>>().join(" ")));
        }
        if let Some(why) = group.iter().find_map(|f| f.disabled_tip.as_ref()) {
            return Err(why.clone());
        }
        let words = three_words(value).ok_or("Give three numbers: {x y z}")?;
        for (field, word) in group.iter().zip(words) {
            if let Bind::Number { set, .. } = &field.bind {
                set(&mut stack, field.parse_number(self, word)?)?;
            }
        }
        let keys = group.iter().map(|f| f.row.key.clone()).collect();
        if self.publish_form::<FalloffFields>(stack, keys) {
            Ok(None)
        } else {
            Err(self.status.clone())
        }
    }

    /// The Auto Size X, Y and Z buttons of a Linear falloff.
    fn auto_size_by_command(&mut self, layer: usize, falloff: Falloff, value: &str) -> Answer {
        if !matches!(falloff, Falloff::Linear(_)) {
            return Err(format!("{AUTO_SIZE} is for a Linear falloff"));
        }
        if self.editor.open_tool_ignores_falloff() {
            return Err(operandi_core::tool_card::IGNORES_FALLOFF.into());
        }
        let axis = AXES.iter().position(|a| a.eq_ignore_ascii_case(value));
        let axis = axis.ok_or_else(|| format!("{AUTO_SIZE} takes x, y or z"))?;
        if auto_size_layer(self, layer, Some(axis)) {
            Ok(None)
        } else {
            Err(self.status.clone())
        }
    }

    /// The first falloff stands where a command put it, so the next press
    /// in the view is the tool's and doesn't draw the falloff again.
    fn falloff_is_placed(&mut self) {
        let placed = self.editor.spatial_falloff;
        if placed.is_some_and(|f| f.has_handles()) {
            self.falloff_draw_armed = false;
        }
    }
}
