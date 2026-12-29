//! A user's own toolbox tabs (Jason, 2026-12-22: "we will want the option
//! to load it into a tab on the tool bar OR float it"). Any form (a
//! Dynamic Toolbox, a toolbox form made with + New) can become a tab of a
//! tool set, after that set's built-in tabs. The list is app-wide, kept
//! in the layouts' state file like the tab order (tool_tab_order.rs).
//!
//! - `operandi.toolbox.addTab form:<id> [set:<tool set>]` adds it to the
//!   set (default the current one) and opens it.
//! - `operandi.toolbox.removeTab form:<id>` takes it off again; the form
//!   itself stays.
//!
//! A user tab is `Category::User(n)`, the n-th entry here; the tabs of
//! the kits that are on count on after them, and aren't saved. Saved names
//! (tab order, a layout's open tab) write it as `form:<id>`.
use crate::toolbox::{Category, ToolSet};
use crate::*;
use serde::{Deserialize, Serialize};

pub(crate) const ADD: &str = "operandi.toolbox.addTab";
pub(crate) const REMOVE: &str = "operandi.toolbox.removeTab";
/// A user tab's saved name starts with this.
const KEY_PREFIX: &str = "form:";
/// How many user tabs there can be (`Category::User` holds a byte).
const MOST: usize = u8::MAX as usize;

/// One user tab: the form it draws and the tool set it shows in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserTab {
    pub form: String,
    pub set: String,
}

pub(crate) fn register(r: &mut crate::commands::command_handlers::Commands) {
    crate::commands::command_handlers::on_words(r, &[ADD, REMOVE], |app, call| {
        let result = if call.entry.name == ADD {
            app.add_user_tab(call.rest)
        } else {
            app.remove_user_tab(call.rest)
        };
        match result {
            Ok(message) => app.status = message,
            Err(message) => {
                app.last_failure = Some(message.clone());
                app.status = message;
            }
        }
    });
}

impl Operandi {
    /// The tabs `Category::User` counts: the user's, then the kits'
    /// (kits/kit_forms.rs), each with its form and tool set.
    fn added_tabs(&self) -> impl Iterator<Item = (&str, Option<ToolSet>)> {
        let own = self.layouts.user_tabs.iter();
        let kits = self.kit_ui.tabs.iter();
        own.map(|t| (t.form.as_str(), ToolSet::named(&t.set)))
            .chain(kits.map(|t| (t.form.as_str(), Some(t.set))))
            .take(MOST)
    }

    /// Whether an added tab shows: not a kit's tab the user put elsewhere
    /// as their own, nor one whose kit is off.
    fn added_tab_shows(&self, at: usize, form: &str) -> bool {
        let users = at < self.layouts.user_tabs.len();
        (users || !self.is_user_tab(form))
            && (!form.starts_with("kit.") || self.forms.get(form).is_some())
    }

    /// `set`'s tabs: its built-in ones, then the user's (in the order
    /// added), then the kits'.
    pub(crate) fn set_tabs(&self, set: ToolSet) -> Vec<Category> {
        let mut tabs = set.tabs();
        tabs.extend(
            self.added_tabs()
                .enumerate()
                .filter(|(i, (form, of))| *of == Some(set) && self.added_tab_shows(*i, form))
                .map(|(i, _)| Category::User(i as u8)),
        );
        tabs
    }

    /// The first set, in bar order, with `tab` among its tabs.
    pub(crate) fn set_with_tab(&self, tab: Category) -> Option<ToolSet> {
        ToolSet::ALL
            .iter()
            .copied()
            .find(|set| self.set_tabs(*set).contains(&tab))
    }

    /// The form tab `c` draws.
    pub(crate) fn tab_form(&self, c: Category) -> String {
        match c {
            Category::User(i) => self
                .added_tabs()
                .nth(usize::from(i))
                .map(|(form, _)| form.to_owned())
                .unwrap_or_default(),
            built_in => crate::toolbox::form_for(built_in).to_owned(),
        }
    }

    /// The name tab `c` is saved under: a built-in tab's label, or
    /// `form:<id>`.
    pub(crate) fn tab_key(&self, c: Category) -> String {
        match c {
            Category::User(_) => format!("{KEY_PREFIX}{}", self.tab_form(c)),
            built_in => built_in.label().to_owned(),
        }
    }

    /// The tab a saved name or command line names.
    pub(crate) fn tab_named(&self, name: &str) -> Option<Category> {
        let name = name.trim();
        if let Some(form) = name.strip_prefix(KEY_PREFIX) {
            let i = self.added_tabs().position(|(f, _)| f == form.trim())?;
            return Some(Category::User(i as u8));
        }
        Category::named(name)
    }

    /// The tab's name on the strip: a user tab shows its form's name, a
    /// kit's tab the name the kit gave it.
    pub(crate) fn user_tab_label(&self, c: Category) -> Option<String> {
        let Category::User(_) = c else {
            return None;
        };
        let form = self.tab_form(c);
        if let Some(tab) = self.kit_ui.tabs.iter().find(|t| t.form == form) {
            return Some(tab.label.clone());
        }
        Some(
            self.forms
                .get(&form)
                .map_or_else(|| form.clone(), |f| f.label.clone()),
        )
    }

    /// Whether form `id` is a toolbox tab of the user's.
    pub(crate) fn is_user_tab(&self, id: &str) -> bool {
        self.layouts.user_tabs.iter().any(|t| t.form == id)
    }

    fn add_user_tab(&mut self, rest: &str) -> std::result::Result<String, String> {
        let words = command::tokens(rest).map_err(str::to_owned)?;
        let a = operandi_core::command_args::bind(ADD, &words, &["form", "set"])?;
        let form = a[0]
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .ok_or("Give form: (the form to show as a tab)")?
            .to_owned();
        if self.forms.get(&form).is_none() {
            return Err(format!("There is no form {form}"));
        }
        if crate::form::inline_path::is_inline(&form) {
            return Err("Only a whole form can be a tab".into());
        }
        let set = match a[1] {
            Some(name) => ToolSet::named(name).ok_or_else(|| format!("No tool set {name}"))?,
            None => self.layouts.tool_set,
        };
        if let Some(i) = self.layouts.user_tabs.iter().position(|t| t.form == form) {
            // Already a tab: it moves to the set asked for.
            self.layouts.user_tabs[i].set = set.label().to_owned();
        } else {
            if self.layouts.user_tabs.len() >= MOST {
                return Err(format!("There can be {MOST} tabs of your own"));
            }
            self.layouts.user_tabs.push(UserTab {
                form: form.clone(),
                set: set.label().to_owned(),
            });
        }
        self.write_layouts_state();
        if let Some(tab) = self.tab_named(&format!("{KEY_PREFIX}{form}")) {
            self.layouts.tool_set = set;
            self.layouts.uv_tab = false;
            self.category = tab;
        }
        Ok(format!("{form} is a tab of the {} set", set.label()))
    }

    fn remove_user_tab(&mut self, rest: &str) -> std::result::Result<String, String> {
        let words = command::tokens(rest).map_err(str::to_owned)?;
        let a = operandi_core::command_args::bind(REMOVE, &words, &["form"])?;
        let form = a[0].map(str::trim).unwrap_or_default().to_owned();
        let Some(i) = self.layouts.user_tabs.iter().position(|t| t.form == form) else {
            return Err(format!("{form} isn't one of your tabs"));
        };
        // Tabs after it move down one; the open tab follows its form.
        let open = matches!(self.category, Category::User(_)).then(|| self.tab_key(self.category));
        self.layouts.user_tabs.remove(i);
        self.category = open
            .and_then(|key| self.tab_named(&key))
            .or_else(|| self.layouts.tool_set.first_category())
            .unwrap_or_default();
        self.write_layouts_state();
        Ok(format!("{form} is no longer a tab"))
    }
}
