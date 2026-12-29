//! Starting a kit's `[[tool]]`: `tool.set kit.<kit id>.<tool id> on`, and
//! its entry in the Kits menu. `tool.attr` then sets its values like any
//! tool's (`tools/kit_tool_form.rs` lists them).
use super::kit_ui::KitMenu;
use crate::form::command_form::Control;
use crate::*;
use operandi_core::kit_manifest::{KITS_MENU, MANIFEST_FILE, MenuDecl};
use operandi_core::kit_tools;
use operandi_core::kits::kit_folder::{FoundKit, KitState};
use operandi_core::kits::kit_tool_decl;
use operandi_kit_host::RunningKit;

/// The menu entries of the kit's tools that none of the `written`
/// `[[menu]]` lines starts: Kits > the kit > the tool.
fn menu_entries(kit: &RunningKit<'_>, written: &[KitMenu]) -> Vec<KitMenu> {
    let tools = kit.tools.iter();
    tools
        .map(|tool| (tool, kit_tools::name(kit.id, &tool.id)))
        .filter(|(_, name)| !written.iter().any(|menu| starts(&menu.decl.command, name)))
        .map(|(tool, name)| KitMenu {
            kit: kit.id.to_owned(),
            decl: MenuDecl {
                path: format!("{KITS_MENU}/{}/{}", plain(kit.name), plain(&tool.label)),
                command: format!("tool.set {name} on"),
                key: None,
                separator_before: false,
            },
            python: false,
        })
        .collect()
}

/// Whether menu line `line` starts the tool `name`.
fn starts(line: &str, name: &str) -> bool {
    started_tool(line).is_some_and(|tool| tool.eq_ignore_ascii_case(name))
}

/// The kit's tool that `line` is about, when it is a `tool.set` line.
fn started_tool(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace();
    (words.next() == Some("tool.set"))
        .then(|| words.map(|word| word.trim_start_matches("preset:")))?
        .find(|word| kit_tools::is_name(word))
}

/// A slash would make one more submenu.
fn plain(text: &str) -> String {
    text.replace('/', " ")
}

impl Operandi {
    /// The Kits menu's entries: the kits' own, then a line for each tool
    /// they don't start.
    pub(crate) fn kit_menu_entries(&self) -> Vec<KitMenu> {
        let written = &self.kit_ui.menus;
        let running = self.kit_pythons.workers.running();
        let tools = running.flat_map(|kit| menu_entries(&kit, written));
        written.iter().cloned().chain(tools).collect()
    }

    /// Looks up the pictures of the tools of the kits that are on. Returns
    /// what couldn't be shown, as (kit id, problem).
    pub(super) fn sync_kit_tool_pictures(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
    ) -> Vec<(String, String)> {
        let mut problems = Vec::new();
        self.kit_ui.tool_pictures.clear();
        for kit in found.iter().filter(|kit| state.is_on(kit)) {
            // A kit that can't be read says so where its worker starts.
            let tools = std::fs::read_to_string(kit.dir.join(MANIFEST_FILE))
                .ok()
                .and_then(|text| kit_tool_decl::declared(&text).ok())
                .unwrap_or_default();
            let id = kit.id();
            for tool in &tools {
                let Some(icon) = &tool.icon else { continue };
                match super::kit_icons::picture(&kit.dir, icon) {
                    Ok(path) => {
                        let name = kit_tools::name(&id, &tool.id).to_ascii_lowercase();
                        let path = path.display().to_string();
                        self.kit_ui.tool_pictures.insert(name, path);
                    }
                    Err(why) => problems.push((id.clone(), format!("Tool {}: {why}", tool.id))),
                }
            }
        }
        problems
    }

    /// The picture file a button wears: its own, or without any icon its
    /// kit tool's.
    pub(crate) fn control_picture_file(&self, control: &Control) -> Option<String> {
        if control.icon_file.is_some() || control.icon.is_some() {
            return control.icon_file.clone();
        }
        let tool = started_tool(control.command.as_deref()?)?;
        let pictures = &self.kit_ui.tool_pictures;
        pictures.get(&tool.to_ascii_lowercase()).cloned()
    }

    /// `tool.set kit.<kit id>.<tool id> on|off|?`.
    pub(crate) fn kit_tool_set(&mut self, name: &str, mode: &str) {
        let Some(tool) = kit_tools::named(name) else {
            self.refuse_line(format!("No kit that is on has a tool {name}"));
            return;
        };
        let live = self.editor.session.live.as_ref().map(|l| l.tool);
        let is_live = live == Some(Tool::Kit(tool));
        match mode.to_ascii_lowercase().as_str() {
            "on" | "1" if is_live => {}
            "on" | "1" => self.activate(Tool::Kit(tool)),
            "off" | "0" if is_live => self.run(Command::Drop),
            "off" | "0" if live.is_none() => self.status = "Ready".into(),
            "off" | "0" => {
                self.refuse_line("Another tool is active; targeted off refused".into());
            }
            "?" => self.status = if is_live { "1" } else { "0" }.into(),
            _ => self.refuse_line("Unsupported tool.set mode; use on, off or ?".into()),
        }
    }

    /// `tool.attr <owner>` names the kit's tool that is on; `Ok` when no
    /// kit's tool is concerned.
    pub(crate) fn kit_tool_owns(&self, owner: &str) -> Result<()> {
        let live = self.editor.session.live.as_ref().map(|l| l.tool);
        match live {
            Some(Tool::Kit(tool)) if tool.info().name.eq_ignore_ascii_case(owner) => Ok(()),
            Some(Tool::Kit(tool)) => Err(format!(
                "{owner} isn't the active tool ({} is)",
                tool.info().name
            )),
            _ if kit_tools::is_name(owner) => Err(format!("Start {owner} first")),
            _ => Ok(()),
        }
    }

    fn refuse_line(&mut self, message: String) {
        self.status.clone_from(&message);
        self.last_failure = Some(message);
    }
}
