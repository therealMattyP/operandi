//! What a kit adds to Operandi's own menus, toolbox, toolbars and pies
//! (`[[form]]`), and its keys (`[[keymap]]`); docs/KITS.md. The manifest
//! only names the files and lines: the app reads the forms, places them
//! below the person's own, and takes everything back when the kit is off
//! (app `kits/kit_forms.rs`, `kits/kit_keys.rs`).
use super::kit_manifest::{KitManifest, check_inside};
use crate::Result;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Longest toolbox tab name, so a kit's tab fits the strip.
const MAX_TAB: usize = 24;
/// Longest key text (`Ctrl+Shift+Numpad 5` is far shorter).
const MAX_CHORD: usize = 32;
/// Most forms and most keys one kit may add.
const MOST: usize = 200;

/// One `[[form]]`: a form file in the kit folder.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormDecl {
    /// The form, a `.json` file inside the kit folder. Its `id` starts
    /// `kit.<kit id>.`; its `slot` says where it goes.
    pub file: String,
    /// Makes the form a toolbox tab of this name.
    #[serde(default)]
    pub tab: Option<String>,
    /// The tool set the tab is in (Model without one).
    #[serde(default)]
    pub tool_set: Option<String>,
}

/// One `[[keymap]]`: a key for a command line.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeymapDecl {
    /// The line the key runs: the kit's own command or Operandi's.
    pub line: String,
    /// The key, as the Input Map writes it (`Ctrl+Shift+L`).
    pub chord: String,
    /// Works only in the layout of this name.
    #[serde(default)]
    pub layout: Option<String>,
    /// Where the pointer must be, what must be selected and which tool
    /// must be active: the words `operandi.key.bind` takes.
    #[serde(default)]
    pub panel: Option<String>,
    #[serde(default)]
    pub modes: Option<String>,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub active_tool: Option<String>,
}

fn blank(text: Option<&String>) -> bool {
    text.is_some_and(|t| t.trim().is_empty())
}

impl FormDecl {
    fn check(&self) -> Result<()> {
        check_inside(&self.file)?;
        let what = format!("Form \"{}\"", self.file);
        if !self.file.to_ascii_lowercase().ends_with(".json") {
            return Err(format!("{what} must be a .json file"));
        }
        if let Some(tab) = &self.tab
            && (tab.trim().is_empty() || tab.chars().count() > MAX_TAB)
        {
            return Err(format!("{what}: tab must be 1 to {MAX_TAB} characters"));
        }
        if self.tool_set.is_some() && self.tab.is_none() {
            return Err(format!("{what}: tool_set needs a tab"));
        }
        Ok(())
    }
}

impl KitManifest {
    /// `[[form]]` and `[[keymap]]`: files inside the kit, lines the kit may
    /// run, nothing listed twice.
    pub(super) fn check_interface(&self) -> Result<()> {
        if self.forms.is_empty() && self.keymaps.is_empty() {
            return Ok(());
        }
        if self.kit.api_version < 2 {
            return Err("[[form]] and [[keymap]] need api_version = 2 or later".into());
        }
        if self.forms.len() > MOST || self.keymaps.len() > MOST {
            return Err(format!(
                "A kit can add {MOST} [[form]]s and {MOST} [[keymap]]s"
            ));
        }
        let mut files = BTreeSet::new();
        for form in &self.forms {
            form.check()?;
            if !files.insert(form.file.as_str()) {
                return Err(format!("Form \"{}\" is listed twice", form.file));
            }
        }
        for (i, key) in self.keymaps.iter().enumerate() {
            let what = format!("Key \"{}\"", key.chord);
            if key.chord.trim().is_empty() || key.chord.len() > MAX_CHORD {
                return Err(format!("{what} for \"{}\" isn't a key", key.line));
            }
            self.check_line(&key.line, &what)?;
            let scope = [
                &key.layout,
                &key.panel,
                &key.modes,
                &key.tool,
                &key.active_tool,
            ];
            if scope.into_iter().any(|word| blank(word.as_ref())) {
                return Err(format!(
                    "{what}: leave layout, panel, modes, tool or active_tool out rather than empty"
                ));
            }
            if self.keymaps[..i].contains(key) {
                return Err(format!("{what} is listed twice for \"{}\"", key.line));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(api: u32, tables: &str) -> Result<KitManifest> {
        KitManifest::parse(&format!(
            "[kit]\nid = \"toy\"\nname = \"Toy\"\nversion = \"1.0.0\"\napi_version = {api}\nlicence = \"MIT\"\n{tables}"
        ))
    }

    #[test]
    fn forms_and_keys_read_with_everything_optional_left_out() {
        let kit = parse(
            2,
            r#"
[[form]]
file = "forms/tools.json"
[[form]]
file = "forms/tab.json"
tab = "Toy"
tool_set = "UV"
[[keymap]]
line = "tool.set Move"
chord = "Ctrl+Shift+Alt+L"
layout = "Model"
"#,
        )
        .unwrap();
        assert_eq!(kit.forms[0].tab, None);
        assert_eq!(kit.forms[1].tool_set.as_deref(), Some("UV"));
        assert_eq!(kit.keymaps[0].layout.as_deref(), Some("Model"));
        assert_eq!(kit.keymaps[0].panel, None);
    }

    #[test]
    fn a_wrong_form_or_key_is_refused_saying_why() {
        for (api, tables, says) in [
            (1, "[[form]]\nfile = \"a.json\"", "api_version = 2"),
            (2, "[[form]]\nfile = \"../a.json\"", "inside the kit folder"),
            (2, "[[form]]\nfile = \"a.txt\"", ".json"),
            (2, "[[form]]\nfile = \"a.json\"\ntab = \" \"", "tab must be"),
            (
                2,
                "[[form]]\nfile = \"a.json\"\ntool_set = \"UV\"",
                "needs a tab",
            ),
            (
                2,
                "[[form]]\nfile = \"a.json\"\n[[form]]\nfile = \"a.json\"",
                "listed twice",
            ),
            (
                2,
                "[[keymap]]\nline = \"toy.nothing\"\nchord = \"L\"",
                "isn't one of this kit's",
            ),
            (
                2,
                "[[keymap]]\nline = \"tool.set Move\"\nchord = \"\"",
                "isn't a key",
            ),
            (
                2,
                "[[keymap]]\nline = \"tool.set Move\"\nchord = \"L\"\npanel = \"\"",
                "rather than empty",
            ),
        ] {
            let error = parse(api, tables).unwrap_err();
            assert!(error.contains(says), "{tables}: {error}");
        }
    }
}
