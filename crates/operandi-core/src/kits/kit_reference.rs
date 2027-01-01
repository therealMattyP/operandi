//! Reading reference-style kit folders, and the port report (kits phase
//! 2, step 2; docs/KITS.md "Reference-style kits").
//!
//! A reference-style kit is a folder written for the reference app: an
//! `index.cfg` at its top (XML, root `configuration` with a `kit`
//! attribute), more `.cfg` files it imports, scripts and other files.
//! This module reads such a folder **without running anything** and says,
//! part by part, what Operandi does with it ([`PART_RULES`]): works,
//! partly, not yet (and in which step), or never. It also lists the
//! command names the kit uses that Operandi doesn't have.
//!
//! In step 2 a reference-style kit adds nothing when it's on; the report
//! is the to-do list. Later steps flip rows of [`PART_RULES`] to `Works`.
use crate::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

/// The file that makes a folder a reference-style kit.
pub const INDEX_FILE: &str = "index.cfg";

/// What Operandi does with one kind of part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Works,
    Partly,
    NotYet,
    Never,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Works => "works",
            Status::Partly => "partly",
            Status::NotYet => "not yet",
            Status::Never => "never",
        }
    }
}

/// One row of the classifier.
#[derive(Clone, Copy, Debug)]
pub struct PartRule {
    /// The part's kind: an atom `type`, or one of the file kinds
    /// (`config`, `script`, `lxserv`, `other_script`, `compiled`).
    pub kind: &'static str,
    /// What one of them is called in the report ("forms").
    pub noun: &'static str,
    pub status: Status,
    /// The step that makes it work, while it's not yet.
    pub step: Option<u8>,
    /// Why, for parts that never will.
    pub why: &'static str,
}

const fn rule(
    kind: &'static str,
    noun: &'static str,
    status: Status,
    step: Option<u8>,
) -> PartRule {
    PartRule {
        kind,
        noun,
        status,
        step,
        why: "",
    }
}

const fn never(kind: &'static str, noun: &'static str, why: &'static str) -> PartRule {
    PartRule {
        kind,
        noun,
        status: Status::Never,
        step: None,
        why,
    }
}

/// The classifier: what each kind of part does in Operandi now. One
/// table, so a later step flips its rows to `Works` here and nowhere else.
/// Atom types not listed are "not yet", named by their type. A kind
/// `Type.part` is one sort of entry inside atoms of `Type`.
pub const PART_RULES: &[PartRule] = &[
    rule("config", "config files", Status::Works, Some(2)),
    rule(
        "CommandHelp",
        "command help entries",
        Status::NotYet,
        Some(3),
    ),
    rule("ScriptSystem", "script aliases", Status::NotYet, Some(3)),
    rule("InputRemapping", "key mappings", Status::NotYet, Some(3)),
    rule(
        "InputRemapping.Event",
        "mouse mappings",
        Status::NotYet,
        Some(3),
    ),
    rule("UIElements", "icons", Status::NotYet, Some(3)),
    rule("UIElements.Image", "images", Status::NotYet, Some(3)),
    rule("Attributes", "forms", Status::NotYet, Some(4)),
    // Form controls that embed a view (ref, vt, vp, attrform ...).
    rule(
        "Attributes.view",
        "embedded views in forms",
        Status::NotYet,
        None,
    ),
    rule("script", "scripts (.py)", Status::NotYet, Some(5)),
    rule(
        "lxserv",
        "commands loaded at start (.py in lxserv)",
        Status::NotYet,
        Some(6),
    ),
    rule("UserValues", "user values", Status::NotYet, Some(6)),
    never(
        "other_script",
        "Perl or Lua scripts",
        "Operandi runs Python only",
    ),
    never(
        "compiled",
        "compiled plug-ins",
        "compiled for the reference app; rewrite as a helper or in Python",
    ),
];

/// Atom types that count as compiled plug-ins.
const COMPILED_ATOMS: [&str; 2] = ["Extensions32", "Extensions64"];

fn rule_for(kind: &str) -> Option<&'static PartRule> {
    PART_RULES.iter().find(|r| r.kind == kind)
}

// ------------------------------------------------- the kit's files

/// A kit's files by path inside it (`/` between folders). Only config and
/// script files carry their contents; the rest are names.
#[derive(Clone, Debug, Default)]
pub struct KitFiles {
    files: BTreeMap<String, Vec<u8>>,
}

/// Largest kit zip read.
const MAX_ZIP: u64 = 2 * 1024 * 1024 * 1024;

fn wants_contents(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".cfg", ".py", ".toml"].iter().any(|e| lower.ends_with(e))
}

impl KitFiles {
    /// A kit folder or a `.zip` of one (the kit at its top or inside one
    /// folder).
    pub fn read(path: &Path) -> Result<Self> {
        if path.is_dir() {
            let mut files = BTreeMap::new();
            walk(path, path, &mut files)?;
            return Ok(KitFiles { files });
        }
        let bytes = operandi_files::read_whole(path, MAX_ZIP)?;
        if !crate::interchange::zip::is_zip(&bytes) {
            return Err(format!(
                "{} is neither a kit folder nor a .zip",
                path.display()
            ));
        }
        let list: Vec<(String, Vec<u8>)> =
            crate::kit_folder::unwrap_top_folder(crate::interchange::zip::read_with_modes(&bytes)?)
                .into_iter()
                .map(|(n, b, _)| (n, b))
                .collect();
        Ok(Self::from_list(list))
    }

    /// Files given as (path, contents).
    pub fn from_list(list: Vec<(String, Vec<u8>)>) -> Self {
        KitFiles {
            files: list
                .into_iter()
                .map(|(n, b)| {
                    let n = n.replace('\\', "/");
                    let b = if wants_contents(&n) { b } else { Vec::new() };
                    (n, b)
                })
                .collect(),
        }
    }

    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    fn text(&self, path: &str) -> Option<String> {
        self.files
            .get(path)
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }

    fn names(&self) -> impl Iterator<Item = &String> {
        self.files.keys()
    }
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out)?;
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let bytes = if wants_contents(&rel) {
            std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            Vec::new()
        };
        out.insert(rel, bytes);
    }
    Ok(())
}

// ------------------------------------------------- the report

/// One row of the report: a kind of part, how many, where.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: String,
    /// "12 forms (Attributes)".
    pub label: String,
    pub status: Status,
    pub count: usize,
    /// Where they are (`file` or `file:line`), sorted.
    pub files: Vec<String>,
    pub step: Option<u8>,
    pub why: String,
}

/// A command name the kit uses that Operandi doesn't have.
#[derive(Clone, Debug, PartialEq)]
pub struct Unknown {
    pub name: String,
    pub count: usize,
    /// `file:line` where it was first seen.
    pub first_seen: String,
}

/// What reading a reference-style kit found.
#[derive(Clone, Debug, PartialEq)]
pub struct PortReport {
    /// The kit's Operandi id: its `kit` value in lower case, or kit.toml's.
    pub id: String,
    /// Its name as written (or kit.toml's).
    pub name: String,
    pub version: Option<String>,
    /// kit.toml's licence; `None` for a kit with only index.cfg.
    pub licence: Option<String>,
    /// Its load conditions hold on this platform.
    pub platform_ok: bool,
    pub parts: Vec<Part>,
    /// Imports refused or not found, conditions taken as true, and
    /// elements that aren't atoms.
    pub notes: Vec<String>,
    /// Command names it uses that Operandi has, sorted.
    pub known: Vec<String>,
    /// Ones it doesn't, most used first.
    pub unknown: Vec<Unknown>,
    /// `tool.set` ids it uses that Operandi doesn't have, most used first.
    pub unknown_tools: Vec<Unknown>,
}

impl PortReport {
    /// Parts (rows) with each status.
    pub fn count(&self, status: Status) -> usize {
        self.parts.iter().filter(|p| p.status == status).count()
    }

    /// The kit list's line: "reference-style kit: N parts work, M not yet
    /// (run operandi.kit.check)".
    pub fn summary(&self) -> String {
        let never = self.count(Status::Never);
        let never = if never > 0 {
            format!(", {never} never")
        } else {
            String::new()
        };
        let partly = self.count(Status::Partly);
        let partly = if partly > 0 {
            format!(", {partly} partly")
        } else {
            String::new()
        };
        format!(
            "reference-style kit: {} parts work{partly}, {} not yet{never} (run operandi.kit.check)",
            self.count(Status::Works),
            self.count(Status::NotYet)
        )
    }

    /// The report as text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let id = match &self.version {
            Some(v) => format!("{} {v}", self.id),
            None => self.id.clone(),
        };
        out.push_str(&format!("{} ({id}), reference-style kit\n", self.name));
        if !self.platform_ok {
            out.push_str("  not for this platform: its load conditions are false here\n");
        }
        for p in &self.parts {
            let mut label = p.label.clone();
            if p.status == Status::Never && !p.files.is_empty() {
                let mut shown: Vec<&str> = p.files.iter().take(2).map(String::as_str).collect();
                if p.files.len() > 2 {
                    shown.push("…");
                }
                label.push_str(&format!(" ({})", shown.join(", ")));
            }
            let tail = match (p.status, p.step) {
                (Status::Never, _) => p.why.clone(),
                (Status::Works, _) => String::new(),
                (_, Some(step)) => format!("step {step}"),
                (_, None) => "later".to_owned(),
            };
            let line = format!("  {:<9} {label}", p.status.label());
            if tail.is_empty() {
                out.push_str(&format!("{line}\n"));
            } else {
                let dots = 56usize.saturating_sub(line.chars().count() + 1).max(3);
                out.push_str(&format!("{line} {} {tail}\n", ".".repeat(dots)));
            }
        }
        for note in &self.notes {
            out.push_str(&format!("  note      {note}\n"));
        }
        let used = self.known.len() + self.unknown.len();
        out.push_str(&format!(
            "  Commands: {used} used, {} known, {} unknown{}\n",
            self.known.len(),
            self.unknown.len(),
            if self.unknown.is_empty() { "" } else { ":" }
        ));
        for u in &self.unknown {
            out.push_str(&format!("    {} ({}, {})\n", u.name, u.count, u.first_seen));
        }
        if !self.unknown_tools.is_empty() {
            out.push_str(&format!("  Tools: {} unknown:\n", self.unknown_tools.len()));
            for u in &self.unknown_tools {
                out.push_str(&format!("    {} ({}, {})\n", u.name, u.count, u.first_seen));
            }
        }
        out.trim_end().to_owned()
    }

    /// The report as JSON (the MCP bridge's form).
    pub fn json(&self) -> Value {
        json!({
            "kit": self.id,
            "name": self.name,
            "version": self.version,
            "platform_ok": self.platform_ok,
            "parts": self.parts.iter().map(|p| json!({
                "kind": p.kind,
                "status": p.status.label(),
                "count": p.count,
                "files": p.files,
                "step": p.step,
            })).collect::<Vec<_>>(),
            "notes": self.notes,
            "commands": {
                "known": self.known,
                "unknown": self.unknown.iter().map(|u| json!({
                    "name": u.name,
                    "count": u.count,
                    "first_seen": u.first_seen,
                })).collect::<Vec<_>>(),
                "unknown_tools": self.unknown_tools.iter().map(|u| json!({
                    "name": u.name,
                    "count": u.count,
                    "first_seen": u.first_seen,
                })).collect::<Vec<_>>(),
            },
        })
    }
}

// ------------------------------------------------- reading

/// Reads a kit folder or zip (`operandi.kit.check`): its index.cfg, and
/// its kit.toml when it has one too. Runs nothing.
pub fn check(path: &Path) -> Result<PortReport> {
    check_with(path, &[])
}

/// [`check`], counting `kit_commands` (other kits' commands the session
/// has on) as commands Operandi has.
pub fn check_with(path: &Path, kit_commands: &[&str]) -> Result<PortReport> {
    let files = KitFiles::read(path)?;
    let manifest = match files.text(crate::kit_manifest::MANIFEST_FILE) {
        Some(text) => Some(crate::kit_manifest::KitManifest::parse(&text)?),
        None => None,
    };
    if !files.has(INDEX_FILE) {
        return Err(match manifest {
            Some(m) => format!(
                "{} is an Operandi kit ({}), not a reference-style kit: it has no {INDEX_FILE}",
                path.display(),
                m.kit.id
            ),
            None => format!("{} has no {INDEX_FILE} at its top", path.display()),
        });
    }
    read_with(
        &files,
        manifest.as_ref(),
        std::env::consts::OS,
        kit_commands,
    )
}

/// Reads `files` as a reference-style kit for platform `os` (Rust's
/// `std::env::consts::OS`). `manifest` is the kit's kit.toml, when it has
/// one: it gives the id, name, version and licence. An unreadable
/// index.cfg is an error naming the file and line; an imported file that
/// can't be read is a note in the report, and the rest is checked.
pub fn read(
    files: &KitFiles,
    manifest: Option<&crate::kit_manifest::KitManifest>,
    os: &str,
) -> Result<PortReport> {
    read_with(files, manifest, os, &[])
}

/// [`read`], counting `kit_commands` as commands Operandi has. The kit's
/// own `[[command]]`s always count.
pub fn read_with(
    files: &KitFiles,
    manifest: Option<&crate::kit_manifest::KitManifest>,
    os: &str,
    kit_commands: &[&str],
) -> Result<PortReport> {
    let text = files
        .text(INDEX_FILE)
        .ok_or_else(|| format!("No {INDEX_FILE} at the kit's top"))?;
    let (root, cleaned) =
        split_root(&text).map_err(|(line, e)| format!("{INDEX_FILE}:{line}: {e}"))?;
    if root.name != "configuration" {
        return Err(format!(
            "{INDEX_FILE}: the root element is <{}>, not <configuration>",
            root.name
        ));
    }
    let kit_name = root
        .attrs
        .iter()
        .find(|(n, _)| n == "kit")
        .map(|(_, v)| v.clone())
        .ok_or_else(|| format!("{INDEX_FILE}: the configuration element needs a kit attribute"))?;
    let shaped = kit_name.starts_with(|c: char| c.is_ascii_alphabetic())
        && kit_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !shaped {
        return Err(format!(
            "{INDEX_FILE}: kit \"{kit_name}\" must be letters, digits or _, starting with a letter"
        ));
    }
    let (id, name, version, licence) = match manifest {
        Some(m) => (
            m.kit.id.clone(),
            m.kit.name.clone(),
            Some(m.kit.version.clone()),
            Some(m.kit.licence.clone()),
        ),
        None => {
            let id = kit_name.to_ascii_lowercase();
            crate::kit_manifest::check_id(&id)?;
            let version = root
                .attrs
                .iter()
                .find(|(n, _)| n == "version")
                .map(|(_, v)| v.clone());
            (id, kit_name.clone(), version, None)
        }
    };
    let mut reader = Reader {
        files,
        kit_name: kit_name.clone(),
        read: BTreeSet::new(),
        unreadable: BTreeSet::new(),
        notes: Vec::new(),
        atoms: BTreeMap::new(),
        commands: Vec::new(),
        aliases: BTreeSet::new(),
        kit_commands: manifest
            .iter()
            .flat_map(|m| m.commands.iter().map(|c| c.name.as_str()))
            .chain(kit_commands.iter().copied())
            .map(str::to_ascii_lowercase)
            .collect(),
    };
    let (platform_ok, condition_notes) = conditions(&root.attrs, os);
    reader.notes.extend(condition_notes);
    reader.read.insert(INDEX_FILE.to_owned());
    reader.read_config(INDEX_FILE, &cleaned)?;
    Ok(reader.report(id, name, version, licence, platform_ok))
}

/// The root tag of a config file, read by hand: its attribute names may
/// repeat (`and`, `or`), which XML parsers refuse.
struct RootTag {
    name: String,
    attrs: Vec<(String, String)>,
}

/// The root tag and the text with that tag's attributes taken out (line
/// breaks kept, so later lines keep their numbers). Errors carry a line.
fn split_root(text: &str) -> std::result::Result<(RootTag, String), (usize, String)> {
    let line_at = |i: usize| text[..i].matches('\n').count() + 1;
    let mut i = 0;
    let bytes = text.as_bytes();
    let start = loop {
        let Some(off) = text[i..].find('<') else {
            return Err((line_at(text.len()), "no root element".into()));
        };
        let at = i + off;
        let rest = &text[at..];
        let skip_to = |end: &str| rest.find(end).map(|e| at + e + end.len());
        let next = if rest.starts_with("<?") {
            skip_to("?>")
        } else if rest.starts_with("<!--") {
            skip_to("-->")
        } else if rest.starts_with("<!") {
            skip_to(">")
        } else {
            break at;
        };
        i = next.ok_or_else(|| (line_at(at), "unclosed declaration or comment".to_owned()))?;
    };
    let mut j = start + 1;
    while j < bytes.len()
        && !(bytes[j] as char).is_whitespace()
        && bytes[j] != b'>'
        && bytes[j] != b'/'
    {
        j += 1;
    }
    let name = text[start + 1..j].to_owned();
    if name.is_empty() {
        return Err((line_at(start), "a tag without a name".into()));
    }
    let mut attrs = Vec::new();
    let close = loop {
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        if j >= bytes.len() {
            return Err((line_at(start), format!("the <{name}> tag isn't closed")));
        }
        if bytes[j] == b'>' {
            break (j + 1, ">");
        }
        if text[j..].starts_with("/>") {
            break (j + 2, "/>");
        }
        let a = j;
        while j < bytes.len()
            && bytes[j] != b'='
            && !(bytes[j] as char).is_whitespace()
            && bytes[j] != b'>'
        {
            j += 1;
        }
        let attr = text[a..j].to_owned();
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'=' {
            return Err((line_at(a), format!("attribute {attr} has no value")));
        }
        j += 1;
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        let quote = bytes.get(j).copied().filter(|q| *q == b'"' || *q == b'\'');
        let Some(quote) = quote else {
            return Err((
                line_at(j.min(text.len())),
                format!("attribute {attr}'s value needs quotes"),
            ));
        };
        let v = j + 1;
        let Some(end) = text[v..].find(quote as char) else {
            return Err((line_at(j), format!("attribute {attr}'s value isn't closed")));
        };
        attrs.push((attr, unescape(&text[v..v + end])));
        j = v + end + 1;
    };
    let (end, closing) = close;
    let breaks = "\n".repeat(text[start..end].matches('\n').count());
    let cleaned = format!("{}<{name}{breaks}{closing}{}", &text[..start], &text[end..]);
    Ok((RootTag { name, attrs }, cleaned))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The root's `and` / `or` conditions, left to right from true, on `os`.
/// Version tests count as true and are noted.
fn conditions(attrs: &[(String, String)], os: &str) -> (bool, Vec<String>) {
    let mut result = true;
    let mut notes = Vec::new();
    for (op, value) in attrs.iter().filter(|(n, _)| n == "and" || n == "or") {
        let v = value.trim();
        let (not, key) = match v.strip_prefix('!') {
            Some(k) => (true, k.trim()),
            None => (false, v),
        };
        let truth = match key.to_ascii_lowercase().as_str() {
            "mac" | "osx" => os == "macos",
            "win" | "nt" => os == "windows",
            "unix" => os == "linux",
            "app64" => true,
            "app32" | "x86" => false,
            k if k.contains([']', '[', '=', '<', '>']) => {
                notes.push(format!(
                    "{INDEX_FILE}: version test {op}=\"{v}\" taken as true"
                ));
                true
            }
            _ => {
                notes.push(format!(
                    "{INDEX_FILE}: unknown condition {op}=\"{v}\" taken as true"
                ));
                true
            }
        };
        let truth = truth != not;
        result = if op == "and" {
            result && truth
        } else {
            result || truth
        };
    }
    (result, notes)
}

/// Tally of one atom type.
#[derive(Default)]
struct Tally {
    count: usize,
    files: Vec<String>,
}

struct Reader<'a> {
    files: &'a KitFiles,
    kit_name: String,
    /// Config files read so far (each once).
    read: BTreeSet<String>,
    /// Those of them that couldn't be read.
    unreadable: BTreeSet<String>,
    notes: Vec<String>,
    atoms: BTreeMap<String, Tally>,
    /// (command line, where), in reading order.
    commands: Vec<(String, String)>,
    /// Script aliases the kit names (ScriptSystem keys), lower case.
    aliases: BTreeSet<String>,
    /// Kit commands that count as Operandi's (the kit's own, and those the
    /// session has on), lower case.
    kit_commands: BTreeSet<String>,
}

impl Reader<'_> {
    /// One config file, already split from its root tag.
    fn read_config(&mut self, path: &str, cleaned: &str) -> Result<()> {
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let doc = roxmltree::Document::parse_with_options(cleaned, options).map_err(|e| {
            let pos = e.pos();
            format!("{path}:{}: {e}", pos.row)
        })?;
        let root = doc.root_element();
        if root.tag_name().name() != "configuration" {
            return Err(format!(
                "{path}: the root element is <{}>, not <configuration>",
                root.tag_name().name()
            ));
        }
        let line = |n: roxmltree::Node| doc.text_pos_at(n.range().start).row;
        for child in root.children().filter(|n| n.is_element()) {
            let at = format!("{path}:{}", line(child));
            match child.tag_name().name() {
                "import" => {
                    let target = child.text().unwrap_or_default().trim().to_owned();
                    match self.resolve(path, &target) {
                        Ok(found) => {
                            for file in found {
                                self.import(&file, &at);
                            }
                        }
                        Err(why) => self.notes.push(format!("{at}: import {target} {why}")),
                    }
                }
                "atom" => {
                    let ty = child.attribute("type").unwrap_or("untyped").to_owned();
                    let hashes = |t: &str| {
                        child
                            .descendants()
                            .filter(|n| n.has_tag_name("hash") && n.attribute("type") == Some(t))
                            .count()
                    };
                    // What one entry of each known type is (step 2 spec
                    // answer): forms are Sheets, key mappings Regions ...
                    let entries = match ty.as_str() {
                        "Attributes" => hashes("Sheet"),
                        "InputRemapping" => {
                            self.tally("InputRemapping.Event", hashes("Event"), &at);
                            hashes("Region")
                        }
                        "CommandHelp" => hashes("Command"),
                        "ScriptSystem" => hashes("ScriptAlias"),
                        "UIElements" => {
                            self.tally("UIElements.Image", hashes("Image"), &at);
                            hashes("Icon")
                        }
                        "UserValues" => hashes("Definition"),
                        _ => child.children().filter(|n| n.is_element()).count().max(1),
                    };
                    self.tally(&ty, entries, &at);
                    self.collect(&ty, child, path, &line);
                }
                other => self
                    .notes
                    .push(format!("{at}: <{other}> isn't an atom; left out")),
            }
        }
        Ok(())
    }

    /// Counts `count` parts of `kind` at `at` (nothing when 0).
    fn tally(&mut self, kind: &str, count: usize, at: &str) {
        if count == 0 {
            return;
        }
        let tally = self.atoms.entry(kind.to_owned()).or_default();
        tally.count += count;
        tally.files.push(at.to_owned());
    }

    /// A file that can't be read becomes a note (file, line, reason), and
    /// the rest of the kit is still checked: published kits have files
    /// that strict XML refuses.
    fn import(&mut self, file: &str, at: &str) {
        if !self.read.insert(file.to_owned()) {
            return;
        }
        let Some(text) = self.files.text(file) else {
            let why = if self.files.has(file) {
                "isn't UTF-8 text; left out"
            } else {
                "not found"
            };
            self.notes.push(format!("{at}: import {file} {why}"));
            return;
        };
        let read = split_root(&text)
            .map_err(|(line, e)| format!("{file}:{line}: {e}"))
            .and_then(|(_, cleaned)| self.read_config(file, &cleaned));
        if let Err(why) = read {
            self.unreadable.insert(file.to_owned());
            self.notes.push(format!("{why}; file left out"));
        }
    }

    /// The config files an import names: one file, or every .cfg under a
    /// folder (sorted). `Err` says why it was refused.
    fn resolve(&self, from: &str, target: &str) -> std::result::Result<Vec<String>, String> {
        let target = target.replace('\\', "/");
        let alias = format!("kit_{}:", self.kit_name);
        let (base, rest) = match target.get(..alias.len()) {
            Some(head) if head.eq_ignore_ascii_case(&alias) => {
                (String::new(), &target[alias.len()..])
            }
            _ => {
                let dir = from.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                (dir, target.as_str())
            }
        };
        if rest.starts_with('/') || rest.contains(':') {
            return Err("is outside the kit folder (refused)".into());
        }
        let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
        for c in Path::new(rest).components() {
            match c {
                Component::Normal(s) => parts.push(s.to_str().unwrap_or_default()),
                Component::ParentDir => {
                    if parts.pop().is_none() {
                        return Err("is outside the kit folder (refused)".into());
                    }
                }
                Component::CurDir => {}
                _ => return Err("is outside the kit folder (refused)".into()),
            }
        }
        let joined = parts.join("/");
        if self.files.has(&joined) {
            return Ok(vec![joined]);
        }
        let prefix = if joined.is_empty() {
            String::new()
        } else {
            format!("{joined}/")
        };
        let found: Vec<String> = self
            .files
            .names()
            .filter(|n| n.starts_with(&prefix) && n.to_ascii_lowercase().ends_with(".cfg"))
            .cloned()
            .collect();
        if found.is_empty() {
            Err("not found".into())
        } else {
            Ok(found)
        }
    }

    /// Command lines and script aliases inside an atom: a form control's
    /// `val="cmd <line>"`, a key mapping's Region text, a ScriptAlias key.
    fn collect(
        &mut self,
        ty: &str,
        atom: roxmltree::Node,
        path: &str,
        line: &dyn Fn(roxmltree::Node) -> u32,
    ) {
        let typed = |n: &roxmltree::Node, tag: &str, t: &str| {
            n.has_tag_name(tag) && n.attribute("type") == Some(t)
        };
        for n in atom.descendants().filter(|n| n.is_element() && *n != atom) {
            let at = format!("{path}:{}", line(n));
            match ty {
                "Attributes" if typed(&n, "list", "Control") => {
                    let val = n.attribute("val").unwrap_or_default().trim();
                    let (word, rest) = val.split_once(char::is_whitespace).unwrap_or((val, ""));
                    match word {
                        "cmd" if !rest.trim().is_empty() => {
                            self.commands.push((rest.trim().to_owned(), at));
                        }
                        // Another form placed here, or a divider.
                        "cmd" | "sub" | "div" => {}
                        // ref, vt, vp, vpgroup, attrform, layer,
                        // presetbrowserview ...: an embedded view.
                        _ => self.tally("Attributes.view", 1, &at),
                    }
                }
                "InputRemapping" if typed(&n, "hash", "Region") => {
                    let text = n.text().map(str::trim).unwrap_or_default();
                    if !text.is_empty() {
                        self.commands.push((text.to_owned(), at));
                    }
                }
                "ScriptSystem" if typed(&n, "hash", "ScriptAlias") => {
                    if let Some(key) = n.attribute("key") {
                        self.aliases
                            .insert(key.trim_start_matches('@').to_ascii_lowercase());
                    }
                }
                _ => {}
            }
        }
    }

    fn report(
        mut self,
        id: String,
        name: String,
        version: Option<String>,
        licence: Option<String>,
        platform_ok: bool,
    ) -> PortReport {
        // Files: scripts and compiled plug-ins.
        let mut by_kind: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        let names: Vec<String> = self.files.names().cloned().collect();
        for file in &names {
            let lower = file.to_ascii_lowercase();
            let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
            let kind = match ext {
                "py" => {
                    let in_lxserv = file
                        .split('/')
                        .rev()
                        .skip(1)
                        .any(|d| d.eq_ignore_ascii_case("lxserv"));
                    self.scan_python(file);
                    if in_lxserv { "lxserv" } else { "script" }
                }
                "pl" | "lua" => "other_script",
                "lx" | "dll" | "dylib" | "so" => "compiled",
                _ => continue,
            };
            by_kind.entry(kind).or_default().push(file.clone());
        }
        let mut parts = Vec::new();
        let read: Vec<String> = self.read.difference(&self.unreadable).cloned().collect();
        let imports = read.len() - 1;
        parts.push(Part {
            kind: "config".into(),
            label: format!(
                "{INDEX_FILE}, {imports} import{}",
                if imports == 1 { "" } else { "s" }
            ),
            status: Status::Works,
            count: read.len(),
            files: read,
            step: Some(2),
            why: String::new(),
        });
        // Compiled atoms join the compiled files' row.
        let mut compiled_atoms = 0;
        let mut compiled_where = Vec::new();
        for ty in COMPILED_ATOMS {
            if let Some(t) = self.atoms.remove(ty) {
                compiled_atoms += t.count;
                compiled_where.extend(t.files);
            }
        }
        for r in PART_RULES.iter().skip(1) {
            let (count, mut files, label) = match r.kind {
                "script" | "lxserv" | "other_script" | "compiled" => {
                    let mut files = by_kind.remove(r.kind).unwrap_or_default();
                    let mut count = files.len();
                    if r.kind == "compiled" {
                        count += compiled_atoms;
                        files.append(&mut compiled_where);
                    }
                    (count, files, format!("{count} {}", r.noun))
                }
                ty => match self.atoms.remove(ty) {
                    Some(t) => {
                        let base = ty.split('.').next().unwrap_or(ty);
                        (t.count, t.files, format!("{} {} ({base})", t.count, r.noun))
                    }
                    None => continue,
                },
            };
            if count == 0 {
                continue;
            }
            files.sort();
            files.dedup();
            parts.push(Part {
                kind: r.kind.into(),
                label,
                status: r.status,
                count,
                files,
                step: r.step,
                why: r.why.into(),
            });
        }
        // Atom types the table doesn't know: not yet, by name.
        for (ty, t) in std::mem::take(&mut self.atoms) {
            debug_assert!(rule_for(&ty).is_none());
            let mut files = t.files;
            files.sort();
            parts.push(Part {
                label: format!("{} {ty} entries", t.count),
                kind: ty,
                status: Status::NotYet,
                count: t.count,
                files,
                step: None,
                why: String::new(),
            });
        }
        let (known, unknown, unknown_tools) = self.command_names();
        PortReport {
            id,
            name,
            version,
            licence,
            platform_ok,
            parts,
            notes: self.notes,
            known,
            unknown,
            unknown_tools,
        }
    }

    /// String literals passed to lx.eval, lx.eval1 and lx.evalN: a plain
    /// text scan, nothing run or imported.
    fn scan_python(&mut self, file: &str) {
        let Some(text) = self.files.text(file) else {
            return;
        };
        for (line, literal) in eval_literals(&text) {
            self.commands.push((literal, format!("{file}:{line}")));
        }
    }

    /// Command names used (known, unknown) and unknown `tool.set` ids.
    /// A line's leading `!`, `!!` or `+` is dropped before its first word.
    fn command_names(&self) -> (Vec<String>, Vec<Unknown>, Vec<Unknown>) {
        // Lower-case name -> (as first written, count, first seen, known).
        type Seen = BTreeMap<String, (String, usize, String, bool)>;
        let mut seen: Seen = BTreeMap::new();
        let mut tools: Seen = BTreeMap::new();
        let note = |map: &mut Seen, word: &str, at: &str, known: &dyn Fn(&str) -> bool| {
            let entry = map
                .entry(word.to_ascii_lowercase())
                .or_insert_with(|| (word.to_owned(), 0, at.to_owned(), known(word)));
            entry.1 += 1;
        };
        for (line, at) in &self.commands {
            let line = line.trim_start().trim_start_matches(['!', '+']);
            let mut words = line.split_whitespace();
            let Some(word) = words.next() else {
                continue;
            };
            note(&mut seen, word, at, &|w| self.known(w));
            if word.eq_ignore_ascii_case("tool.set")
                && let Some(tool) = words.next()
            {
                let tool = tool.trim_matches(['{', '}', '"', '\'']);
                note(&mut tools, tool, at, &known_tool);
            }
        }
        let split = |map: Seen| {
            let mut known = Vec::new();
            let mut unknown = Vec::new();
            for (name, count, first_seen, is_known) in map.into_values() {
                if is_known {
                    known.push(name);
                } else {
                    unknown.push(Unknown {
                        name,
                        count,
                        first_seen,
                    });
                }
            }
            known.sort_by_key(|n| n.to_ascii_lowercase());
            unknown.sort_by(|a, b| {
                b.count.cmp(&a.count).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            });
            (known, unknown)
        };
        let (known, unknown) = split(seen);
        let (_, unknown_tools) = split(tools);
        (known, unknown, unknown_tools)
    }

    /// A command Operandi has (built-ins, aliases, old spellings, kit
    /// commands), or a `@` script the kit itself has (an alias or a file).
    fn known(&self, word: &str) -> bool {
        if let Some(script) = word.strip_prefix('@') {
            let lower = script.to_ascii_lowercase();
            return self.aliases.contains(&lower)
                || self.files.names().any(|n| {
                    let n = n.to_ascii_lowercase();
                    n == lower || n.ends_with(&format!("/{lower}"))
                });
        }
        crate::command_registry::find(word).is_some()
            || self.kit_commands.contains(&word.to_ascii_lowercase())
    }
}

/// A `tool.set` id Operandi has (`TOOL_IDS`, or an old id it renames).
fn known_tool(id: &str) -> bool {
    crate::command_registry::TOOL_IDS
        .iter()
        .any(|t| t.eq_ignore_ascii_case(id))
        || crate::command_names::renamed_tool(id).is_some()
}

/// (line, text) of each string literal passed straight to `lx.eval`,
/// `lx.eval1` or `lx.evalN` in Python source.
fn eval_literals(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(off) = text[from..].find("lx.eval") {
        let at = from + off;
        from = at + "lx.eval".len();
        let boundary = at == 0 || {
            let c = bytes[at - 1] as char;
            !(c.is_ascii_alphanumeric() || c == '_' || c == '.')
        };
        if !boundary {
            continue;
        }
        let mut j = from;
        if matches!(bytes.get(j), Some(b'1') | Some(b'N')) {
            j += 1;
        }
        let skip_ws = |mut k: usize| {
            while k < bytes.len() && (bytes[k] as char).is_whitespace() {
                k += 1;
            }
            k
        };
        j = skip_ws(j);
        if bytes.get(j) != Some(&b'(') {
            continue;
        }
        j = skip_ws(j + 1);
        while j < bytes.len()
            && matches!(
                bytes[j],
                b'r' | b'R' | b'u' | b'U' | b'f' | b'F' | b'b' | b'B'
            )
        {
            j += 1;
        }
        let Some(&q) = bytes.get(j).filter(|q| **q == b'"' || **q == b'\'') else {
            continue;
        };
        let triple = text[j..].starts_with(&String::from_utf8(vec![q; 3]).unwrap_or_default());
        let open = if triple { 3 } else { 1 };
        let start = j + open;
        let mut k = start;
        let mut literal = String::new();
        let closed = loop {
            if k >= bytes.len() {
                break false;
            }
            let c = bytes[k];
            if c == b'\\' && k + 1 < bytes.len() {
                literal.push(bytes[k + 1] as char);
                k += 2;
                continue;
            }
            if c == q
                && (!triple
                    || text[k..].starts_with(&String::from_utf8(vec![q; 3]).unwrap_or_default()))
            {
                break true;
            }
            if c == b'\n' && !triple {
                break false;
            }
            // Keep multi-byte characters whole.
            let ch = text[k..].chars().next().unwrap_or(' ');
            literal.push(ch);
            k += ch.len_utf8();
        };
        if closed {
            let line = text[..at].matches('\n').count() + 1;
            out.push((line, literal));
            from = k;
        }
    }
    out
}

/// The kit list's view of a folder with an index.cfg: its report, or why
/// it can't load. `manifest` is its kit.toml, when it has one.
pub fn read_folder(
    dir: &Path,
    manifest: Option<&crate::kit_manifest::KitManifest>,
) -> Result<PortReport> {
    let files = KitFiles::read(dir)?;
    read(&files, manifest, std::env::consts::OS)
}

/// The kit.toml stand-in for a kit with only an index.cfg: its id, name
/// and version, licence "not stated", and no Operandi parts.
pub fn stand_in_manifest(report: &PortReport) -> crate::kit_manifest::KitManifest {
    crate::kit_manifest::KitManifest {
        kit: crate::kit_manifest::KitInfo {
            id: report.id.clone(),
            name: report.name.clone(),
            version: report
                .version
                .clone()
                .unwrap_or_else(|| "(no version)".into()),
            api_version: crate::kit_manifest::KIT_API_VERSION,
            licence: "not stated".into(),
            authors: Vec::new(),
            description: String::new(),
            homepage: None,
            update_repo: None,
            notice: None,
            min_operandi: None,
        },
        importers: Vec::new(),
        commands: Vec::new(),
        python: None,
        permissions: Default::default(),
        meshops: Vec::new(),
        menus: Vec::new(),
        panels: Vec::new(),
        settings: Vec::new(),
        views: Vec::new(),
        renderers: Vec::new(),
        hydra: None,
        items: Vec::new(),
        materials: Vec::new(),
        forms: Vec::new(),
        keymaps: Vec::new(),
        properties: Vec::new(),
    }
}

/// `operandi.kit.check`'s answer on `e`: the report as text, or as JSON
/// text with `format:json`. The kit commands `e` has count as known.
pub fn answer(
    e: &crate::Editor,
    name: &str,
    args: &serde_json::Map<String, Value>,
) -> Option<Result<String>> {
    if name != "operandi.kit.check" {
        return None;
    }
    Some((|| {
        let path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or("operandi.kit.check needs path:<kit folder or .zip>")?;
        let known: Vec<&str> = crate::kit_commands::kit_commands(e)
            .iter()
            .map(|c| c.decl.name.as_str())
            .collect();
        let report = check_with(Path::new(path), &known)?;
        match args.get("format").and_then(Value::as_str).unwrap_or("text") {
            "text" => Ok(report.text()),
            "json" => serde_json::to_string_pretty(&report.json()).map_err(|e| e.to_string()),
            other => Err(format!("format is text or json, not {other}")),
        }
    })())
}

/// `operandi.kit.check`'s editor handler: it only answers (see [`answer`]).
pub fn run(
    e: &mut crate::Editor,
    name: &str,
    args: &serde_json::Map<String, Value>,
) -> Result<Option<crate::Command>> {
    answer(e, name, args).unwrap_or_else(|| Err(format!("Unknown command {name}")))?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zipped_reference_style_kit_installs_and_checks() {
        let root = std::env::temp_dir().join(format!("operandi-refzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let index = "<configuration kit=\"Tiny\">\n<atom type=\"UIElements\"><hash type=\"Icon\" key=\"i\"/></atom>\n</configuration>\n";
        let zip = crate::interchange::zip::write(&[
            ("demo-1.2/index.cfg", index.as_bytes()),
            ("demo-1.2/icons/a.png", b"png".as_slice()),
        ])
        .unwrap();
        let path = root.join("tiny.zip");
        std::fs::write(&path, zip).unwrap();
        let report = check(&path).unwrap();
        assert_eq!(report.id, "tiny");
        assert_eq!(report.parts[1].label, "1 icons (UIElements)");
        let kits = root.join("Kits");
        assert_eq!(
            crate::kit_folder::install(&path, &kits, false).unwrap(),
            "tiny"
        );
        assert!(kits.join("tiny/icons/a.png").is_file());
    }

    #[test]
    fn eval_literals_are_found_without_running_anything() {
        let source = "lx.eval(\"a.b 1\")\nx = lx.eval1( 'c.d ?' )\nlx.evalN(r\"\"\"e.f\nmore\"\"\")\nmylx.eval(\"no\")\nlx.eval(name)\nlx.eval(\"g \\\"q\\\"\")\n";
        let found = eval_literals(source);
        assert_eq!(
            found,
            [
                (1, "a.b 1".to_owned()),
                (2, "c.d ?".to_owned()),
                (3, "e.f\nmore".to_owned()),
                (7, "g \"q\"".to_owned()),
            ]
        );
    }
}
