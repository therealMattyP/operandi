//! Deleting a value wire into a Mesh Stack step (NG-288c, Sylvain's QA,
//! 2026-12-25). Outside a stack's frame the wire is a rig link: deleting
//! or cutting it removes the link and both its ports stay, mapped, as any
//! rig wire's do (NG-128c, in core). Inside
//! the frame, the stretch from the frame's bank to the step stands for the
//! step's value port: deleting or cutting it unmaps the value, which takes
//! the step's port, the frame's port and the link away.

use operandi_core::stack_values;

/// The line deleting a frame's value stretch `id` (`bank/in:op5.count`)
/// runs on stack level `level`: the value unmapped, with its links.
pub(super) fn bank_unmap(level: &str, id: &str) -> Option<String> {
    let name = id.strip_prefix("bank/")?;
    // The value's other side stays (NG-17b).
    let (channel, side) = match name.split_once(':') {
        Some(("in", c)) => (c, " side:input"),
        Some((_, c)) => (c, " side:output"),
        None => (name, ""),
    };
    let (op, key) = stack_values::split(channel)?;
    Some(format!(
        "operandi.graph.map level:{level} node:op:{op} channel:{key} as:none{side}"
    ))
}
