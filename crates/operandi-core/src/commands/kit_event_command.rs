//! `tool.event`: presses, drags and keys for a kit's event tool as a line,
//! which is how the history keeps them and how an agent uses such a tool.
use crate::command_registry::{Area, ArgType, Entry, Unit, arg, jreq, script};
use crate::{Command, Editor, Result};
use operandi_kit_api::tool_event::ToolEvent;
use serde::Deserialize;
use serde_json::{Map, Value};

const NAME: &str = "tool.event";

pub(crate) const ENTRY: Entry = script(NAME, Area::Tools, "Sends presses, drags, releases and keys to the kit's tool that is on.")
    .args(&[
        arg("tool", ArgType::Text, Unit::None),
        arg("events", ArgType::Json, Unit::None),
    ])
    .on_editor(
        "Use a kit's event tool that is on (tool.set starts it) as the pointer and the keyboard would, one event after the other; every answer of the kit is there when the command returns. A press, its drags and its release are one undo step.",
        &[
            jreq("tool", "string", "The tool, as kit.<kit id>.<tool id>."),
            jreq(
                "events",
                "array",
                "Objects with kind (press, drag, release or key) and what the tool reads of: position [x, y, z] (world metres; left out, it is snapped, hit.position or plane), snapped, plane, hit {item, polygon, position, normal}, ray {origin, direction}, screen [x, y], handle (the id of a mark the tool drew), button (left), key (one of the tool's keys), shift, control, alt, command. A press needs its release.",
            ),
        ],
        parse,
    )
    .undo()
    .operandi()
    .example(
        r#"tool.event kit.scatter.place {[{"kind":"press","position":[0,0,0]},{"kind":"release","position":[0,0,0]}]}"#,
    );

fn parse(_: &mut Editor, _: &str, args: &Map<String, Value>) -> Result<Option<Command>> {
    let tool = args.get("tool").and_then(Value::as_str);
    let events = args.get("events").ok_or("tool.event needs events")?;
    let events = Vec::<ToolEvent>::deserialize(events)
        .map_err(|error| format!("The events of tool.event: {error}"))?;
    Ok(Some(Command::KitToolEvents {
        tool: tool.ok_or("tool.event needs a tool")?.to_owned(),
        events,
        record: false,
    }))
}

/// The line that sends `events` again. Braces keep the JSON as it is: no
/// text in an event can have one (a key is one of a tool's `keys`).
pub(crate) fn line(tool: &str, events: &[ToolEvent]) -> String {
    let events = serde_json::to_string(events).unwrap_or_default();
    format!("{NAME} {tool} {{{events}}}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_kit_api::tool_event::EventKind;

    #[test]
    fn the_line_comes_back_as_the_same_events() {
        let press = ToolEvent {
            position: Some([0.1, -2.5e-7, 3.]),
            handle: Some(4),
            shift: true,
            ..ToolEvent::new(EventKind::Press)
        };
        let events = vec![press, ToolEvent::new(EventKind::Release)];
        let line = line("kit.a.b", &events);
        let command = crate::command_line::command_for_line(&mut Editor::default(), &line);
        let Some(Ok(Some(Command::KitToolEvents {
            tool, events: back, ..
        }))) = command
        else {
            panic!("{line}");
        };
        assert_eq!((tool.as_str(), back), ("kit.a.b", events));
        // The history shows lines in their canonical form.
        assert!(
            crate::command_record::canonical_line(&line).contains(r#"[{"kind":"press""#),
            "{line}"
        );
    }
}
