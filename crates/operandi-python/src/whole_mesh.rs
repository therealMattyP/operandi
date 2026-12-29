//! `operandi.Mesh` (operandi_mesh.py) and the ways a mesh reaches it: a kit's
//! Mesh Stack step, `operandi.mesh_read` and `operandi.mesh_write`.
use crate::embed::{call_host, ensure, traceback};
use crate::{Reply, Request};
use operandi_core::kit_meshop::FullOpCall;
use operandi_core::kits::mesh_packet::item::{PacketWrite, ReadOptions, Subdivided};
use pyo3::exceptions::{PyRuntimeError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyModule};
use std::ffi::CString;

const OPERANDI_MESH_PY: &str = include_str!("operandi_mesh.py");

/// Installs the module, for operandi.py to import from.
pub(crate) fn setup(py: Python<'_>) -> PyResult<()> {
    let code = CString::new(OPERANDI_MESH_PY).expect("no NUL in operandi_mesh.py");
    let module = PyModule::from_code(py, &code, c"operandi_mesh.py", c"operandi_mesh")?;
    py.import("sys")?
        .getattr("modules")?
        .set_item("operandi_mesh", module)
}

/// Calls a step's `function(mesh, values, last)` with the packet's mesh and
/// gives its answer's packet. `run` is what operandi_mesh.py makes of the
/// answer: `_run` or `_run_selection`.
fn step<'py>(
    run: &str,
    function: &Bound<'py, PyAny>,
    packet: &[u8],
    values: &serde_json::Value,
    last: Bound<'py, PyAny>,
) -> PyResult<Vec<u8>> {
    let py = function.py();
    let values = py
        .import("json")?
        .call_method1("loads", (values.to_string(),))?;
    let answer = py
        .import("operandi_mesh")?
        .call_method1(run, (function, PyBytes::new(py, packet), values, last))?;
    bytes_of(&answer)
}

/// A packet Python made: a bytearray, or bytes.
fn bytes_of(packet: &Bound<'_, PyAny>) -> PyResult<Vec<u8>> {
    if let Ok(bytes) = packet.cast::<PyBytes>() {
        return Ok(bytes.as_bytes().to_vec());
    }
    Ok(packet.cast::<pyo3::types::PyByteArray>()?.to_vec())
}

/// One line for the step's row: the exception, not where it was raised.
fn short(py: Python<'_>, e: &PyErr) -> String {
    let text = traceback(py, e);
    let last = text.trim_end().lines().last();
    last.unwrap_or("failed").to_owned()
}

/// A worker kit's step (`effect = "mesh"`) or tool (`[[tool]]`):
/// `(mesh, values, context)`. A tool's arguments have a `tool` part.
pub(crate) fn evaluate(
    callback: &Py<PyAny>,
    arguments: &serde_json::Value,
    packet: &[u8],
) -> Result<Vec<u8>, String> {
    Python::attach(|py| {
        let run = || {
            let time = arguments["seconds"].as_f64();
            if let Some(tool) = arguments.get("tool") {
                return run_tool(callback.bind(py), packet, &arguments["values"], time, tool);
            }
            let context = context(py, arguments)?;
            step(
                "_run",
                callback.bind(py),
                packet,
                &arguments["values"],
                context,
            )
        };
        run().map_err(|e| short(py, &e))
    })
}

/// A tool's call, or with `forget` only word of the packets that Operandi no
/// longer needs kept.
fn run_tool(
    function: &Bound<'_, PyAny>,
    packet: &[u8],
    values: &serde_json::Value,
    time: Option<f64>,
    tool: &serde_json::Value,
) -> PyResult<Vec<u8>> {
    let py = function.py();
    let module = py.import("operandi_mesh")?;
    let json = py.import("json")?;
    let read = |value: &serde_json::Value| json.call_method1("loads", (value.to_string(),));
    if let Some(numbers) = tool.get("forget") {
        module.call_method1("_forget", (read(numbers)?,))?;
        return Ok(Vec::new());
    }
    let data = PyBytes::new(py, packet);
    let answer = module.call_method1(
        "_run_tool",
        (function, data, read(values)?, time, read(tool)?),
    )?;
    bytes_of(&answer)
}

/// A kit's falloff: `(mesh, values, context)`, for a weight at every point.
pub(crate) fn falloff(
    callback: &Py<PyAny>,
    arguments: &serde_json::Value,
    packet: &[u8],
) -> Result<Vec<u8>, String> {
    Python::attach(|py| {
        let run = || {
            let (function, tool) = (callback.bind(py), &arguments["tool"]);
            if tool.get("forget").is_some() {
                return run_tool(function, packet, &serde_json::Value::Null, None, tool);
            }
            let json = py.import("json")?;
            let read = |value: &serde_json::Value| json.call_method1("loads", (value.to_string(),));
            let data = PyBytes::new(py, packet);
            let answer = py.import("operandi_mesh")?.call_method1(
                "_run_weights",
                (function, data, read(&arguments["values"])?, read(tool)?),
            )?;
            bytes_of(&answer)
        };
        run().map_err(|e| short(py, &e))
    })
}

/// A worker kit's selection step (`[[selection_op]]`):
/// `(mesh, values, context)`, answering what it picks.
pub(crate) fn selection(
    callback: &Py<PyAny>,
    arguments: &serde_json::Value,
    packet: &[u8],
) -> Result<Vec<u8>, String> {
    Python::attach(|py| {
        let run = || {
            let context = context(py, arguments)?;
            step(
                "_run_selection",
                callback.bind(py),
                packet,
                &arguments["values"],
                context,
            )
        };
        run().map_err(|e| short(py, &e))
    })
}

/// The `operandi.Context` of a Mesh Stack step.
fn context<'py>(py: Python<'py>, arguments: &serde_json::Value) -> PyResult<Bound<'py, PyAny>> {
    py.import("operandi_mesh")?
        .getattr("Context")?
        .call1((arguments["seconds"].as_f64(),))
}

/// An event for a kit's tool: `(event, values, context)`. Both packets are
/// [`operandi_kit_api::tool_event::pack`]s.
pub(crate) fn tool_event(
    callback: &Py<PyAny>,
    arguments: &serde_json::Value,
    packet: &[u8],
) -> Result<Vec<u8>, String> {
    use operandi_kit_api::tool_event::{pack, unpack};
    Python::attach(|py| {
        let run = || {
            let function = callback.bind(py);
            if let Some(tool) = arguments.get("tool") {
                return run_tool(function, packet, &serde_json::Value::Null, None, tool);
            }
            let (told, mesh) = unpack(packet).map_err(PyRuntimeError::new_err)?;
            let answer = py
                .import("operandi_mesh")?
                .call_method1("_run_event", (function, told, PyBytes::new(py, mesh)))?;
            let (step, meshes): (String, Bound<'_, PyAny>) = answer.extract()?;
            Ok(pack(&step, &bytes_of(&meshes)?))
        };
        run().map_err(|e| short(py, &e))
    })
}

/// A step of a kit in this process with `data = "full"`:
/// `(mesh, values, time)`, as without it.
pub(crate) fn run_step(call: &FullOpCall<'_>) -> Result<Vec<u8>, String> {
    ensure()?;
    Python::attach(|py| {
        let run = || {
            let module = py
                .import("sys")?
                .getattr("modules")?
                .get_item(call.kit)
                .map_err(|_| {
                    PyRuntimeError::new_err(format!("the kit {} isn't running", call.kit))
                })?;
            let time = call.time.into_pyobject(py)?.into_any();
            step(
                "_run",
                &module.getattr(call.function)?,
                &call.packet,
                call.values,
                time,
            )
        };
        run().map_err(|e| short(py, &e))
    })
}

fn levels(value: &Bound<'_, PyAny>) -> PyResult<Subdivided> {
    if value.is_none() {
        return Ok(Subdivided::No);
    }
    if let Ok(on) = value.cast::<PyBool>() {
        return Ok(if on.is_true() {
            Subdivided::AsShown
        } else {
            Subdivided::No
        });
    }
    value
        .extract()
        .map(Subdivided::Level)
        .map_err(|_| PyTypeError::new_err("subdivided is True or a level from 0 to 6"))
}

/// The packet of `item`'s mesh, or the refusal.
#[pyfunction]
pub(crate) fn packet_read(
    py: Python<'_>,
    item: Option<u64>,
    evaluated: bool,
    subdivided: &Bound<'_, PyAny>,
    world: bool,
) -> PyResult<(bool, Py<PyAny>)> {
    let options = ReadOptions {
        evaluated,
        subdivided: levels(subdivided)?,
        world,
    };
    let packet = match call_host(py, Request::PacketRead(item, options))? {
        // Made here, without Python's lock or the app's turn.
        Reply::Packet(packet) => py.detach(move || packet.into_bytes()),
        Reply::Failed(e) => Err(e),
        _ => Err("No mesh".into()),
    };
    Ok(match packet {
        Ok(bytes) => (true, PyBytes::new(py, &bytes).into_any().unbind()),
        Err(e) => (false, e.into_pyobject(py)?.into_any().unbind()),
    })
}

/// Writes a packet: `(basis, notes)`, or the refusal.
#[pyfunction]
pub(crate) fn packet_write(
    py: Python<'_>,
    packet: &Bound<'_, PyAny>,
    source: Option<u64>,
    target: Option<u64>,
) -> PyResult<(Option<String>, Option<u64>, Vec<String>)> {
    let write = PacketWrite {
        source,
        target,
        packet: bytes_of(packet)?,
    };
    Ok(match call_host(py, Request::PacketWrite(write))? {
        Reply::Written(written) => (None, written.basis, written.notes),
        Reply::Failed(e) => (Some(e), None, Vec::new()),
        _ => (Some("Couldn't write the mesh".into()), None, Vec::new()),
    })
}
