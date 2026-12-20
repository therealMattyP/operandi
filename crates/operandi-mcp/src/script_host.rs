//! The MCP bridge's own calls for Python scripts: `operandi.item_get`,
//! `operandi.select`, `operandi.tool_run` ... run the same functions the
//! bridge's tools do, so a script reaches what an MCP client reaches
//! (transforms, component selection, interactive tools) without leaving
//! Python. [`BridgeHost`] is the host `python_run` uses; the app's host
//! answers through [`call`] too.
use crate::bridge::Result;
use operandi_core::Editor;
use serde_json::{Map, Value};

/// The calls a script may make, sorted. Each is the MCP tool of the same
/// name, minus the staging the bridge adds around it (the whole script is
/// already one undo step).
pub const CALLS: &[&str] = &[
    "item_get",
    "meshop_set",
    "select",
    "selection_op",
    "tool_run",
];

/// Runs the bridge call `name` on `e`. Calls that change the scene answer
/// with the selection afterwards (mode, active item and each mode's list).
pub fn call(e: &mut Editor, name: &str, args: &Map<String, Value>) -> Result<Value> {
    let changed = match name {
        "item_get" => return crate::properties::item_get(e, args),
        "meshop_set" => crate::properties::meshop_set(e, args),
        "select" => crate::bridge::select(e, args),
        "selection_op" => crate::bridge::selection_op(e, args),
        "tool_run" => crate::bridge::tool_run(e, args),
        _ => {
            return Err(format!(
                "{name} isn't a bridge call scripts can make; they are: {}",
                CALLS.join(", ")
            ));
        }
    };
    changed.map(|()| crate::bridge::selection_json(e))
}

/// An editor as a script's host with the bridge's calls: what
/// `python_run` runs scripts on.
pub struct BridgeHost<'a>(pub &'a mut Editor);

impl operandi_python::Host for BridgeHost<'_> {
    fn run(&mut self, line: &str) -> std::result::Result<Option<String>, String> {
        operandi_python::EditorHost(self.0).run(line)
    }
    fn editor(&mut self) -> &mut Editor {
        self.0
    }
    fn bridge(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value> {
        call(self.0, name, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_stay_sorted() {
        assert!(CALLS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn an_unknown_call_is_refused_by_name() {
        let mut e = Editor::default();
        let err = call(&mut e, "scene_new", &Map::new()).unwrap_err();
        assert!(err.contains("scene_new isn't a bridge call"), "{err}");
    }
}
