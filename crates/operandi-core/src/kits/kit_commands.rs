//! Commands added by kits (kit API 2; docs/KITS.md "Kit commands").
//!
//! A kit's `[[command]]` tables each declare one command: a name, one line
//! of help, its arguments, and `run`, the command lines it runs in order.
//! Once the kit is on, the command works wherever a built-in one does:
//! typed, in forms (menus, pies, toolbars), key maps, scripts, and the MCP
//! bridge's `command_run` when every line it runs has a headless form.
//!
//! This module holds the manifest's command tables and their checks, the
//! table of loaded kit commands, and the headless runner. The table
//! belongs to one session: it rides on the `Editor`
//! (`Editor::added_commands`, set with [`set_kit_commands`]), so two apps
//! or bridges in one process (tests) each see only their own kits. The app registers the same
//! commands in its run-time registry (`Registry::register_kit`) and runs
//! their lines through its own `execute`, so lines that need the window
//! work there too.
//!
//! Registry entries hold `&'static str`s. Kit commands are read at run
//! time, so their strings are interned: each distinct text is leaked once
//! per process, never per load, and reloading the same kit any number of
//! times adds nothing ([`interned_bytes`]).
use crate::command_exec::AddedTable;
use crate::command_registry::{self, Area, Arg, ArgType, Entry, JsonArg, Kind, Unit};
use crate::command_runtime;
use crate::kit_folder::{FoundKit, KitState};
use crate::kits::kit_command_needs::Needs;
use crate::numeric::Quantity;
use crate::{Editor, Result};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// One `[[command]]` table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDecl {
    /// `space.rest` (`bevelKit.insetFlip`): see [`command_runtime::check_kit_command_name`].
    pub name: String,
    /// One line of help.
    pub help: String,
    /// A line that runs it; the name alone when left out.
    #[serde(default)]
    pub example: Option<String>,
    /// The lines make one undo step named after the command. `false` only
    /// for commands whose lines change nothing undoable.
    #[serde(default = "yes")]
    pub undo: bool,
    /// `[[command.arg]]`, in order: the order is also the positional order.
    #[serde(default, rename = "arg")]
    pub args: Vec<ArgDecl>,
    /// The command lines it runs, in order. `{arg}` is the argument's value
    /// as typed (braced when it holds spaces); `{{` and `}}` are braces.
    #[serde(default)]
    pub run: Vec<String>,
    /// Instead of `run` (API 4): the function in the kit's own program that
    /// runs it, with the arguments by name.
    #[serde(default)]
    pub callback: Option<String>,
    /// What a `callback` command does (UIC-225); `edit` when left out.
    #[serde(default)]
    pub effect: Option<Effect>,
    /// What a `callback` command's undo step and progress are called; its
    /// name when left out.
    #[serde(default)]
    pub label: Option<String>,
    /// When it can run; its buttons are grey otherwise.
    #[serde(default)]
    pub needs: Needs,
}

impl CommandDecl {
    pub fn effect(&self) -> Effect {
        self.effect.unwrap_or_default()
    }

    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

/// The class of a `callback` command (UIC-225, CMD-01).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Changes the scene: one undo step.
    #[default]
    Edit,
    /// Changes only the interface.
    Ui,
    /// Acts outside the scene (writes a file, talks to a program).
    SideEffect,
    /// Changes nothing and answers.
    Query,
}

fn yes() -> bool {
    true
}

/// One `[[command.arg]]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArgDecl {
    pub name: String,
    /// One of [`ARG_TYPES`].
    #[serde(rename = "type")]
    pub ty: String,
    /// The value used when it's left out; no default makes it required.
    /// A number or `true`/`false` in the manifest reads as its text.
    #[serde(default, deserialize_with = "scalar")]
    pub default: Option<String>,
    /// The values a `choice` takes.
    #[serde(default)]
    pub choices: Option<Vec<String>>,
    /// Shown in help and in the command's dialog.
    #[serde(default)]
    pub label: Option<String>,
}

/// The argument types a kit command takes.
pub const ARG_TYPES: [&str; 8] = [
    "angle", "boolean", "choice", "distance", "float", "integer", "percent", "text",
];

/// Nested kit commands deeper than this are refused: a loop through two
/// kits' commands (the cycle check sees one kit at a time) ends here.
const MAX_DEPTH: usize = 32;

/// A default given as a string, number or boolean.
fn scalar<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Scalar {
        Text(String),
        Int(i64),
        Float(f64),
        Bool(bool),
    }
    Ok(Some(match Scalar::deserialize(d)? {
        Scalar::Text(s) => s,
        Scalar::Int(i) => i.to_string(),
        Scalar::Float(f) => f.to_string(),
        Scalar::Bool(b) => b.to_string(),
    }))
}

/// Checks a manifest's command tables (`KitManifest::check`).
pub fn check_decls(api_version: u32, decls: &[CommandDecl]) -> Result<()> {
    if decls.is_empty() {
        return Ok(());
    }
    if api_version < 2 {
        return Err(format!(
            "[[command]]: commands need kit API 2 (this kit says api_version = {api_version})"
        ));
    }
    let reserved = command_runtime::built_in_reserved();
    let mut names = BTreeSet::new();
    for c in decls {
        command_runtime::check_kit_command_name(&c.name, reserved)?;
        if !names.insert(c.name.to_ascii_lowercase()) {
            return Err(format!("Command {} is declared twice", c.name));
        }
        if c.help.trim().is_empty() || c.help.contains('\n') {
            return Err(format!("Command {} needs one line of help", c.name));
        }
        c.needs.check(&c.name)?;
        let mut arg_names = BTreeSet::new();
        for a in &c.args {
            check_arg(&c.name, a)?;
            if !arg_names.insert(a.name.to_ascii_lowercase()) {
                return Err(format!("{}: argument {} is declared twice", c.name, a.name));
            }
        }
        if let Some(callback) = &c.callback {
            check_callback(api_version, c, callback)?;
            continue;
        }
        if c.effect.is_some() || c.label.is_some() {
            return Err(format!(
                "Command {}: effect and label belong to a command with a callback",
                c.name
            ));
        }
        if c.run.is_empty() {
            return Err(format!("Command {} runs no lines (run = [...])", c.name));
        }
        if c.run.len() > 1 && c.args.iter().any(|a| a.default.as_deref() == Some("?")) {
            return Err(format!(
                "Command {}: a ? default makes it a query, and a query runs one line",
                c.name
            ));
        }
        for line in &c.run {
            if line.trim().is_empty() {
                return Err(format!("Command {}: a run line is empty", c.name));
            }
            let first = line.split_whitespace().next().unwrap_or_default();
            if first.contains(['{', '}']) {
                return Err(format!(
                    "Command {}: \"{line}\" must start with a command name, not an argument",
                    c.name
                ));
            }
            for p in placeholders(line).map_err(|e| format!("Command {}: {e}", c.name))? {
                if !c.args.iter().any(|a| a.name.eq_ignore_ascii_case(&p)) {
                    return Err(format!(
                        "Command {}: \"{line}\" names {{{p}}}, which isn't one of its arguments",
                        c.name
                    ));
                }
            }
        }
    }
    check_callback_lines(decls)?;
    check_cycles(decls)
}

fn check_callback(api_version: u32, c: &CommandDecl, callback: &str) -> Result<()> {
    let name = &c.name;
    if api_version < 4 {
        return Err(format!(
            "Command {name}: callback needs kit API 4 (this kit says api_version = {api_version})"
        ));
    }
    if !c.run.is_empty() {
        return Err(format!("Command {name}: give run or callback, not both"));
    }
    if !c.undo {
        return Err(format!(
            "Command {name}: a callback command says what it does with effect, not undo"
        ));
    }
    let shaped = callback.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && callback
            .chars()
            .all(|c| c == '_' || c.is_ascii_alphanumeric());
    if !shaped {
        return Err(format!(
            "Command {name}: callback must name a function (\"{callback}\")"
        ));
    }
    if c.label
        .as_ref()
        .is_some_and(|l| l.trim().is_empty() || l.chars().any(char::is_control))
    {
        return Err(format!("Command {name}: its label is one line of text"));
    }
    Ok(())
}

/// A callback takes its own turn, after the command that asked for it: more
/// lines would run before it.
fn check_callback_lines(decls: &[CommandDecl]) -> Result<()> {
    let is_callback = |line: &String| {
        let first = line.split_whitespace().next().unwrap_or_default();
        decls
            .iter()
            .any(|d| d.callback.is_some() && d.name.eq_ignore_ascii_case(first))
    };
    match decls
        .iter()
        .find(|c| c.run.len() > 1 && c.run.iter().any(is_callback))
    {
        Some(c) => Err(format!(
            "Command {}: a command with a callback can only be the one line of another",
            c.name
        )),
        None => Ok(()),
    }
}

fn check_arg(command: &str, a: &ArgDecl) -> Result<()> {
    let shaped = a.name.starts_with(|c: char| c.is_ascii_alphabetic())
        && a.name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !shaped {
        return Err(format!(
            "{command}: argument \"{}\" must be letters, digits or _, starting with a letter",
            a.name
        ));
    }
    if !ARG_TYPES.contains(&a.ty.as_str()) {
        return Err(format!(
            "{command}: argument {} has type \"{}\"; use {}",
            a.name,
            a.ty,
            ARG_TYPES.join(", ")
        ));
    }
    if a.ty == "choice" && a.choices.as_ref().is_none_or(Vec::is_empty) {
        return Err(format!("{command}: choice {} lists no choices", a.name));
    }
    if a.ty != "choice" && a.choices.is_some() {
        return Err(format!(
            "{command}: {} has choices but isn't type = \"choice\"",
            a.name
        ));
    }
    if let Some(d) = &a.default {
        check_value(command, a, d)?;
    }
    Ok(())
}

/// A command whose lines lead back to itself through the kit's commands.
fn check_cycles(decls: &[CommandDecl]) -> Result<()> {
    let index = |name: &str| decls.iter().position(|d| d.name.eq_ignore_ascii_case(name));
    let calls: Vec<Vec<usize>> = decls
        .iter()
        .map(|d| {
            d.run
                .iter()
                .filter_map(|l| l.split_whitespace().next().and_then(index))
                .collect()
        })
        .collect();
    fn walk(at: usize, calls: &[Vec<usize>], path: &mut Vec<usize>) -> Option<Vec<usize>> {
        if let Some(start) = path.iter().position(|&p| p == at) {
            let mut chain = path[start..].to_vec();
            chain.push(at);
            return Some(chain);
        }
        path.push(at);
        for &next in &calls[at] {
            if let Some(chain) = walk(next, calls, path) {
                return Some(chain);
            }
        }
        path.pop();
        None
    }
    for start in 0..decls.len() {
        if let Some(chain) = walk(start, &calls, &mut Vec::new()) {
            let names: Vec<&str> = chain.iter().map(|&i| decls[i].name.as_str()).collect();
            return Err(format!(
                "Command {} calls itself: {}",
                names[0],
                names.join(" → ")
            ));
        }
    }
    Ok(())
}

/// The `{name}`s a run line uses. `{{` and `}}` are literal braces.
fn placeholders(line: &str) -> Result<Vec<String>> {
    let mut found = Vec::new();
    substitute(line, |name| {
        found.push(name.to_owned());
        Some(String::new())
    })?;
    Ok(found)
}

/// `line` with each `{name}` replaced by `value(name)`.
fn substitute(line: &str, mut value: impl FnMut(&str) -> Option<String>) -> Result<String> {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => {
                            return Err(format!(
                                "\"{line}\" has a {{ without }} (write {{{{ for a brace)"
                            ));
                        }
                    }
                }
                let v = value(name.trim())
                    .ok_or_else(|| format!("\"{line}\" names an unknown {{{name}}}"))?;
                out.push_str(&v);
            }
            '}' => {
                return Err(format!(
                    "\"{line}\" has a }} without {{ (write }}}} for a brace)"
                ));
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

/// Whether `value` suits the argument. `?` (a query) suits any.
fn check_value(command: &str, a: &ArgDecl, value: &str) -> Result<()> {
    let v = value.trim();
    if v == "?" {
        return Ok(());
    }
    let number = |s: &str| s.parse::<f64>().is_ok_and(f64::is_finite);
    let ok = match a.ty.as_str() {
        "integer" => v.parse::<i64>().is_ok(),
        "float" => number(v),
        // A number, with a unit when given one (`5cm`, `50%`, `30deg`).
        "percent" | "distance" | "angle" => {
            number(v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%'))
        }
        "boolean" => ["true", "false", "on", "off", "yes", "no", "1", "0"]
            .iter()
            .any(|b| b.eq_ignore_ascii_case(v)),
        "choice" => a
            .choices
            .iter()
            .flatten()
            .any(|c| c.eq_ignore_ascii_case(v)),
        _ => true,
    };
    if ok {
        return Ok(());
    }
    let want = match a.ty.as_str() {
        "integer" => "a whole number".to_owned(),
        "float" => "a number".to_owned(),
        "percent" => "a percentage (0.5 or 50%)".to_owned(),
        "distance" => "a distance (0.1 or 10cm)".to_owned(),
        "angle" => "an angle (0.5 or 30deg)".to_owned(),
        "boolean" => "true or false".to_owned(),
        _ => format!(
            "one of {}",
            a.choices
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Err(format!(
        "{command}: {} must be {want} (got \"{value}\")",
        a.name
    ))
}

/// `text` as the plain value a callback gets.
fn typed_value(command: &str, a: &ArgDecl, text: &str) -> Result<Value> {
    if a.ty == "text" {
        return Ok(Value::from(text));
    }
    let v = text.trim();
    let bad = || format!("{command}: {} can't be \"{text}\"", a.name);
    if v == "?" {
        return Err(bad());
    }
    check_value(command, a, v)?;
    // A plain number is metres, whatever unit the person's fields show: a
    // recorded line means the same everywhere.
    let number = |quantity| match v.parse::<f64>() {
        Ok(n) => Ok(Value::from(n)),
        Err(_) => crate::numeric::parse_quantity(v, quantity)
            .map(Value::from)
            .map_err(|e| format!("{command}: {}: {e}", a.name)),
    };
    match a.ty.as_str() {
        "integer" => v.parse::<i64>().map(Value::from).map_err(|_| bad()),
        "float" => v.parse::<f64>().map(Value::from).map_err(|_| bad()),
        "percent" => number(Quantity::ScaleFactor),
        "distance" => number(Quantity::Distance),
        "angle" => number(Quantity::Angle),
        "boolean" => crate::command_args::boolean(&a.name, v).map(Value::from),
        _ => a
            .choices
            .iter()
            .flatten()
            .find(|c| c.eq_ignore_ascii_case(v))
            .map(|c| Value::from(c.as_str()))
            .ok_or_else(bad),
    }
}

// ------------------------------------------------- loaded commands

/// A command of a kit that's on.
#[derive(Clone, Debug)]
pub struct KitCommand {
    pub kit_id: String,
    /// The kit's folder.
    pub kit_dir: std::path::PathBuf,
    /// The kit's name, as help shows it ("from kit Bevel Kit").
    pub kit_name: String,
    pub decl: CommandDecl,
    /// Its registry entry (interned strings): headless when every line it
    /// runs is, so the MCP bridge can run it.
    pub entry: Entry,
}

impl KitCommand {
    /// The words after the command's name, by `name:value` or position.
    pub fn bind_words(&self, words: &[String]) -> Result<Vec<Option<String>>> {
        let names: Vec<&str> = self.decl.args.iter().map(|a| a.name.as_str()).collect();
        let bound = crate::command_args::bind(&self.decl.name, words, &names)?;
        Ok(bound.into_iter().map(|v| v.map(str::to_owned)).collect())
    }

    /// JSON arguments (`command_run`): strings as they are, numbers and
    /// booleans as their text.
    pub fn bind_json(&self, args: &Map<String, Value>) -> Result<Vec<Option<String>>> {
        if let Some(unknown) = args
            .keys()
            .find(|k| !self.decl.args.iter().any(|a| a.name == **k))
        {
            let names: Vec<&str> = self.decl.args.iter().map(|a| a.name.as_str()).collect();
            return Err(format!(
                "{} has no argument \"{unknown}\"; {}",
                self.decl.name,
                if names.is_empty() {
                    "it takes no arguments".to_owned()
                } else {
                    format!("it takes {}", names.join(", "))
                }
            ));
        }
        self.decl
            .args
            .iter()
            .map(|a| match args.get(&a.name) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.clone())),
                Some(v @ (Value::Number(_) | Value::Bool(_))) => Ok(Some(v.to_string())),
                Some(_) => Err(format!(
                    "{}: {} must be a string, number or boolean",
                    self.decl.name, a.name
                )),
            })
            .collect()
    }

    /// Whether these values ask (`?`) rather than act.
    pub fn asks(&self, given: &[Option<String>]) -> bool {
        if self.decl.callback.is_some() {
            return false;
        }
        self.decl.args.iter().enumerate().any(|(i, a)| {
            given
                .get(i)
                .cloned()
                .flatten()
                .or_else(|| a.default.clone())
                .is_some_and(|v| v.trim() == "?")
        })
    }

    /// Whether an argument without a default is left out.
    pub fn lacks_argument(&self, given: &[Option<String>]) -> bool {
        let mut args = self.decl.args.iter().enumerate();
        args.any(|(i, arg)| arg.default.is_none() && !matches!(given.get(i), Some(Some(_))))
    }

    /// `text` as a plain value of `arg`, one of this command's arguments:
    /// metres, degrees, fractions, true or false.
    pub fn typed(&self, arg: &ArgDecl, text: &str) -> Result<Value> {
        typed_value(&self.decl.name, arg, text)
    }

    /// The value of argument `i`, its default filled in.
    fn value_of(&self, i: usize, given: &[Option<String>]) -> Result<String> {
        let arg = &self.decl.args[i];
        given
            .get(i)
            .cloned()
            .flatten()
            .or_else(|| arg.default.clone())
            .ok_or_else(|| format!("{}: Missing required argument {}", self.decl.name, arg.name))
    }

    /// A callback's arguments as plain values: metres, degrees, fractions,
    /// true or false, and a choice as the kit spells it.
    pub fn values(&self, given: &[Option<String>]) -> Result<Map<String, Value>> {
        let args = self.decl.args.iter().enumerate();
        args.map(|(i, a)| {
            let text = self.value_of(i, given)?;
            Ok((a.name.clone(), typed_value(&self.decl.name, a, &text)?))
        })
        .collect()
    }

    /// The lines to run for these values: defaults filled in, values
    /// checked, `{arg}`s replaced.
    pub fn lines(&self, given: &[Option<String>]) -> Result<Vec<String>> {
        let name = &self.decl.name;
        let mut values = BTreeMap::new();
        for (i, a) in self.decl.args.iter().enumerate() {
            let value = self.value_of(i, given)?;
            check_value(name, a, &value)?;
            values.insert(a.name.to_ascii_lowercase(), value);
        }
        if self.asks(given) && self.decl.run.len() != 1 {
            return Err(format!(
                "{name} can't answer ?: it runs {} lines",
                self.decl.run.len()
            ));
        }
        self.decl
            .run
            .iter()
            .map(|line| {
                substitute(line, |p| {
                    values.get(&p.to_ascii_lowercase()).map(|v| {
                        if v.is_empty() || v.contains(char::is_whitespace) {
                            format!("{{{v}}}")
                        } else {
                            v.clone()
                        }
                    })
                })
            })
            .collect()
    }

    /// Help's line about the arguments' labels, when any has one.
    pub fn labels(&self) -> Option<String> {
        let labelled: Vec<String> = self
            .decl
            .args
            .iter()
            .filter_map(|a| a.label.as_ref().map(|l| format!("{} ({l})", a.name)))
            .collect();
        (!labelled.is_empty()).then(|| format!("Arguments: {}.", labelled.join(", ")))
    }
}

/// What loading the kits' commands found.
#[derive(Debug, Default)]
pub struct CommandLoad {
    /// In kit folder order, then manifest order.
    pub commands: Vec<KitCommand>,
    /// (kit id, problem): commands left out.
    pub problems: Vec<(String, String)>,
}

/// The commands of every kit in `kits` that `state` has on. A name two
/// kits claim stays with the first by folder name; the other kit loads
/// without it. Doesn't touch any table: pass the result to
/// [`set_kit_commands`] or [`command_table`].
pub fn load(kits: &[FoundKit], state: &KitState) -> CommandLoad {
    let mut load = CommandLoad::default();
    let mut owner: HashMap<String, String> = HashMap::new();
    let mut decls: Vec<(String, String, CommandDecl)> = Vec::new();
    let mut dirs = Vec::new();
    for found in kits {
        let id = found.id();
        let Ok(manifest) = &found.manifest else {
            continue;
        };
        // Off, or a reference-style kit not for this platform: not loaded.
        if !state.is_on(found) || found.reference.as_ref().is_some_and(|r| !r.platform_ok) {
            continue;
        }
        let left_out = found.problems.iter().map(|p| (id.clone(), p.clone()));
        load.problems.extend(left_out);
        for decl in &manifest.commands {
            let key = decl.name.to_ascii_lowercase();
            if let Some(other) = owner.get(&key) {
                load.problems.push((
                    id.clone(),
                    format!("{} is already {other}'s command", decl.name),
                ));
                continue;
            }
            owner.insert(key, manifest.kit.name.clone());
            decls.push((id.clone(), manifest.kit.name.clone(), decl.clone()));
            dirs.push(found.dir.clone());
        }
    }
    let headless: Vec<bool> = (0..decls.len())
        .map(|i| runs_headless(i, &decls, &mut Vec::new()))
        .collect();
    load.commands = decls
        .into_iter()
        .zip(headless)
        .zip(dirs)
        .map(|(((kit_id, kit_name, decl), headless), kit_dir)| {
            let entry = entry_for(&decl, headless);
            KitCommand {
                kit_id,
                kit_dir,
                kit_name,
                decl,
                entry,
            }
        })
        .collect();
    load
}

/// Every line of command `i` names a headless built-in or a headless kit
/// command.
fn runs_headless(i: usize, decls: &[(String, String, CommandDecl)], path: &mut Vec<usize>) -> bool {
    if decls[i].2.callback.is_some() || path.contains(&i) || path.len() > MAX_DEPTH {
        return false;
    }
    path.push(i);
    let all = decls[i].2.run.iter().all(|line| {
        let first = line.split_whitespace().next().unwrap_or_default();
        if let Some(j) = decls
            .iter()
            .position(|d| d.2.name.eq_ignore_ascii_case(first))
        {
            return runs_headless(j, decls, path);
        }
        command_registry::find(first).is_some_and(|e| e.flags.headless)
    });
    path.pop();
    all
}

/// The registry entry of a declared command, from interned strings.
fn entry_for(decl: &CommandDecl, headless: bool) -> Entry {
    let mut entry = command_registry::script(intern(&decl.name), Area::Tools, intern(&decl.help))
        .example(intern(decl.example.as_deref().unwrap_or(&decl.name)))
        .args(intern_args(&decl.args));
    if decl.callback.is_some() {
        entry = match decl.effect() {
            Effect::Edit => entry.undo(),
            Effect::Ui => entry.ui(),
            Effect::SideEffect => entry.side_effect(),
            Effect::Query => entry.query(),
        };
    } else if decl.undo {
        entry = entry.undo();
    } else {
        // UIC-225 / CMD-01: every command has a class; lines that change
        // nothing undoable make a quiet one.
        entry = entry.quiet();
    }
    if headless {
        entry = entry.on_editor(intern(&decl.help), intern_json_args(&decl.args), run_entry);
    }
    debug_assert_eq!(entry.kind, Kind::Script);
    entry
}

/// `Entry::json.run` for a kit command: runs it on the editor.
fn run_entry(
    e: &mut Editor,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Option<crate::Command>> {
    let kit = find(e, name).ok_or_else(|| format!("Unknown command {name}"))?;
    let given = kit.bind_json(args)?;
    run(e, &kit, &given).map(|_| None)
}

// ------------------------------------------------- the table

/// One session's kit commands: what `Editor::added_commands` holds.
struct KitTable(Vec<Arc<KitCommand>>);

/// A session's table of `commands` (those of the kits that are on), for
/// `Editor::added_commands`. Setting it on an editor replaces all its kit
/// commands; an app keeps the table and hands it to its editor (it is
/// shared, not copied).
pub fn command_table(commands: impl IntoIterator<Item = Arc<KitCommand>>) -> AddedTable {
    crate::command_exec::set_added_commands(crate::command_exec::AddedCommands {
        spec,
        run_json: |e, name, args| {
            find(e, name).map(|kit| match kit.entry.json {
                Some(json) => (json.run)(e, kit.entry.name, args),
                None => Err(format!(
                    "{name} needs the running app: not all of its lines run without a window"
                )),
            })
        },
        answer,
        run_words: |e, words| {
            let kit = find(e, words.first()?)?;
            Some(run_words(e, &kit, &words[1..]))
        },
    });
    AddedTable::new(KitTable(commands.into_iter().collect()))
}

/// Gives `e` these kit commands (and only these).
pub fn set_kit_commands(e: &mut Editor, commands: Vec<KitCommand>) {
    e.added_commands = command_table(commands.into_iter().map(Arc::new));
}

/// The kit commands `e` has.
pub fn kit_commands(e: &Editor) -> &[Arc<KitCommand>] {
    e.added_commands
        .get::<KitTable>()
        .map_or(&[], |t| t.0.as_slice())
}

/// The kit command named `name` (any case) that `e` has.
pub fn find(e: &Editor, name: &str) -> Option<Arc<KitCommand>> {
    let name = name.trim();
    kit_commands(e)
        .iter()
        .find(|c| c.decl.name.eq_ignore_ascii_case(name))
        .cloned()
}

/// The headless spec of a kit command `e` has (`command_exec::spec_in`).
pub fn spec(e: &Editor, name: &str) -> Option<crate::command_exec::CommandSpec> {
    let kit = find(e, name)?;
    let json = kit.entry.json?;
    Some(crate::command_exec::CommandSpec {
        name: kit.entry.name,
        about: json.about,
        args: json.args,
    })
}

// ------------------------------------------------- running headless

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Runs a kit command's lines on `e` (no window): one undo step named
/// after the command when it's undoable. A line that fails stops the rest
/// and leaves `e` as it was; its message is the command's error. A query
/// (`?`) answers with its one line's answer.
pub fn run(e: &mut Editor, kit: &KitCommand, given: &[Option<String>]) -> Result<Option<String>> {
    if kit.decl.callback.is_some() {
        return Err(format!(
            "{} needs its kit's program, which isn't running here",
            kit.decl.name
        ));
    }
    let lines = kit.lines(given)?;
    if kit.asks(given) {
        return answer_line(e, &lines[0])
            .unwrap_or_else(|| Err(format!("{} isn't a query", kit.decl.name)))
            .map(Some);
    }
    if let Some(why) = kit.decl.needs.unmet(&e.scene) {
        return Err(format!("{}: {why}", kit.decl.name));
    }
    let depth = DEPTH.with(|d| d.get());
    if depth >= MAX_DEPTH {
        return Err(format!("{}: kit commands nested too deep", kit.decl.name));
    }
    DEPTH.with(|d| d.set(depth + 1));
    let before = e.clone();
    let mark = e.history_mark();
    let ran = lines
        .iter()
        .try_for_each(|line| match crate::command_line::run_line(e, line) {
            Some(r) => r.map(|_| ()),
            None => {
                let first = line.split_whitespace().next().unwrap_or(line);
                Err(format!(
                    "{first} needs the running app (it has no headless form)"
                ))
            }
        });
    DEPTH.with(|d| d.set(depth));
    match ran {
        Err(message) => {
            *e = before;
            Err(message)
        }
        Ok(()) => {
            if kit.decl.undo && e.steps_since(mark) > 0 {
                crate::command_exec::fold_steps(e, mark, &kit.decl.name);
            }
            Ok(None)
        }
    }
}

/// A typed line naming a kit command (its words after the name).
pub fn run_words(e: &mut Editor, kit: &KitCommand, words: &[String]) -> Result<Option<String>> {
    let given = kit.bind_words(words)?;
    run(e, kit, &given)
}

/// The answer when `given` names a kit command and asks (`?`); `None`
/// when it names none or acts (`command_exec::answer`).
pub fn answer(e: &Editor, given: &str, args: &Map<String, Value>) -> Option<Result<String>> {
    let kit = find(e, given)?;
    let values = match kit.bind_json(args) {
        Ok(v) => v,
        Err(error) => return Some(Err(error)),
    };
    if !kit.asks(&values) {
        return None;
    }
    Some(kit.lines(&values).and_then(|lines| {
        answer_line(e, &lines[0]).unwrap_or_else(|| Err(format!("{given} isn't a query")))
    }))
}

/// The answer to a typed query line on `e` alone: a kit command's, or a
/// headless built-in's. `None` for a line that acts.
pub fn answer_line(e: &Editor, line: &str) -> Option<Result<String>> {
    let words = match crate::command_line::tokens(line) {
        Ok(w) => w,
        Err(error) => return Some(Err(error.into())),
    };
    let first = words.first()?;
    if let Some(kit) = find(e, first) {
        let values = match kit.bind_words(&words[1..]) {
            Ok(v) => v,
            Err(error) => return Some(Err(error)),
        };
        if !kit.asks(&values) {
            return None;
        }
        return Some(kit.lines(&values).and_then(|lines| {
            answer_line(e, &lines[0]).unwrap_or_else(|| Err(format!("{first} isn't a query")))
        }));
    }
    let entry = command_registry::find(first)?;
    crate::command_exec::spec(entry.name)?;
    match crate::command_line::json_args(entry.name, &words[1..]) {
        Ok(args) => crate::command_exec::answer(e, first, &args),
        Err(error) => Some(Err(error)),
    }
}

// ------------------------------------------------- interning

/// Interned texts and slices, each leaked once per process.
#[derive(Default)]
struct Interned {
    strings: BTreeSet<&'static str>,
    choices: HashMap<Vec<&'static str>, &'static [&'static str]>,
    args: HashMap<String, &'static [Arg]>,
    json_args: HashMap<String, &'static [JsonArg]>,
}

static INTERNED: Mutex<Option<Interned>> = Mutex::new(None);

thread_local! {
    static INTERNED_BYTES: Cell<usize> = const { Cell::new(0) };
}

fn count_interned(bytes: usize) {
    INTERNED_BYTES.set(INTERNED_BYTES.get() + bytes);
}

fn with_interned<T>(f: impl FnOnce(&mut Interned) -> T) -> T {
    let mut guard = INTERNED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Interned::default))
}

fn intern_in(t: &mut Interned, s: &str) -> &'static str {
    if let Some(&have) = t.strings.get(s) {
        return have;
    }
    let leaked: &'static str = Box::leak(s.to_owned().into_boxed_str());
    count_interned(s.len());
    t.strings.insert(leaked);
    leaked
}

fn intern(s: &str) -> &'static str {
    with_interned(|t| intern_in(t, s))
}

fn arg_of(t: &mut Interned, a: &ArgDecl) -> Arg {
    let ty = match a.ty.as_str() {
        "integer" => ArgType::Int,
        "float" | "percent" | "distance" | "angle" => ArgType::Float,
        "boolean" => ArgType::Bool,
        "choice" => {
            let names: Vec<&'static str> = a
                .choices
                .iter()
                .flatten()
                .map(|c| intern_in(t, c))
                .collect();
            let slice = match t.choices.get(&names) {
                Some(&s) => s,
                None => {
                    let s: &'static [&'static str] = Box::leak(names.clone().into_boxed_slice());
                    count_interned(std::mem::size_of_val(s));
                    t.choices.insert(names, s);
                    s
                }
            };
            ArgType::Choice(slice)
        }
        _ => ArgType::Text,
    };
    let unit = match a.ty.as_str() {
        "percent" => Unit::Percent,
        "distance" => Unit::Distance,
        "angle" => Unit::Angle,
        _ => Unit::None,
    };
    Arg {
        name: intern_in(t, &a.name),
        ty,
        unit,
        default: a.default.as_deref().map(|d| intern_in(t, d)),
        optional: a.default.is_some(),
    }
}

fn intern_args(args: &[ArgDecl]) -> &'static [Arg] {
    with_interned(|t| {
        let built: Vec<Arg> = args.iter().map(|a| arg_of(t, a)).collect();
        let key = format!("{built:?}");
        if let Some(&have) = t.args.get(&key) {
            return have;
        }
        let leaked: &'static [Arg] = Box::leak(built.into_boxed_slice());
        count_interned(std::mem::size_of_val(leaked));
        t.args.insert(key, leaked);
        leaked
    })
}

fn intern_json_args(args: &[ArgDecl]) -> &'static [JsonArg] {
    with_interned(|t| {
        let built: Vec<JsonArg> = args
            .iter()
            .map(|a| {
                let kind = match a.ty.as_str() {
                    "integer" => "integer",
                    "float" => "number",
                    "boolean" => "boolean",
                    // Units and choices go as text (`10cm`, `30deg`).
                    _ => "string",
                };
                let mut about = a.label.clone().unwrap_or_else(|| a.name.clone());
                about.push_str(&format!(" ({})", a.ty));
                if let Some(c) = &a.choices {
                    about.push_str(&format!(": {}", c.join(", ")));
                }
                match &a.default {
                    Some(d) => about.push_str(&format!("; default {d}.")),
                    None => about.push('.'),
                }
                JsonArg {
                    name: intern_in(t, &a.name),
                    kind,
                    required: a.default.is_none(),
                    about: intern_in(t, &about),
                }
            })
            .collect();
        let key = format!("{built:?}");
        if let Some(&have) = t.json_args.get(&key) {
            return have;
        }
        let leaked: &'static [JsonArg] = Box::leak(built.into_boxed_slice());
        count_interned(std::mem::size_of_val(leaked));
        t.json_args.insert(key, leaked);
        leaked
    })
}

/// Bytes this thread has interned for kit commands so far. Loading the same
/// kits again adds nothing (a test reloads a kit 100 times, while tests on
/// other threads load theirs).
pub fn interned_bytes() -> usize {
    INTERNED_BYTES.get()
}
