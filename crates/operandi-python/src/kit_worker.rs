//! The API 4 Python binding runs only inside a dedicated kit child.
//!
//! The callbacks run on the thread that reads the pipe and only work out
//! their reply. The kit's jobs (its start and stop, posted work, timers) run
//! on a thread of their own and may call Operandi through the `operandi`
//! module, the same one scripts import (kit_worker/jobs.rs).

use operandi_kit_api::capability::Catalog;
use operandi_kit_api::fixture::EvaluationKind;
use operandi_kit_worker::{Loaded, Outbox};
use std::path::Path;

#[cfg(feature = "python")]
mod jobs;

pub struct Binding<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub root: &'a Path,
    pub dependencies: &'a Path,
    pub path: &'a str,
    pub tag: &'a str,
    pub source: &'a [u8],
    pub catalog: &'a Catalog,
    pub evaluations: &'a [(EvaluationKind, &'a str)],
    /// The functions its commands name.
    pub commands: &'a [&'a str],
    pub wheels: &'a [(&'a str, Option<&'a str>)],
}

pub fn load(binding: Binding<'_>, outbox: &Outbox) -> Result<Loaded, String> {
    #[cfg(feature = "python")]
    {
        binding_impl::load(binding, outbox)
    }
    #[cfg(not(feature = "python"))]
    {
        let _ = (binding, outbox);
        Err("This build has no Python runtime".into())
    }
}

#[cfg(feature = "python")]
mod binding_impl {
    use super::*;
    use operandi_kit_api::fixture::{Reply, Request};
    use operandi_kit_worker::Callback;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyList, PyModule};
    use std::collections::BTreeMap;
    use std::ffi::CString;

    pub(super) fn load(binding: Binding<'_>, outbox: &Outbox) -> Result<Loaded, String> {
        crate::embed::initialize_kit_process(outbox.clone())?;
        let entry = Python::attach(|py| initialize(py, binding)).map_err(|e| e.to_string())?;
        Ok(Loaded {
            jobs: Some(Box::new(super::jobs::PythonJobs::start(outbox.clone())?)),
            start: entry.start,
            stop: entry.stop,
            callback: callback(entry),
        })
    }

    fn callback(entry: EntryPoints) -> Callback {
        let EntryPoints {
            callback,
            bulk: bulk_callback,
            evaluations,
            ..
        } = entry;
        Box::new(move |request, bytes| {
            if let operandi_kit_api::fixture::Target::Evaluate { kind, callback } = &request.target
            {
                let callable = evaluations
                    .get(&(*kind, callback.clone()))
                    .ok_or("Worker callback was not declared")?;
                match kind {
                    EvaluationKind::ItemDraw => return draw_item(callable, request),
                    EvaluationKind::Mesh
                    | EvaluationKind::ToolEvent
                    | EvaluationKind::Falloff
                    | EvaluationKind::Selection => {
                        return whole_mesh(callable, *kind, request, &bytes);
                    }
                    _ => {}
                }
                return evaluate(callable, request, bytes);
            }
            if callback.is_none() && request.target == operandi_kit_api::fixture::Target::Echo {
                return Ok((Reply::Echo { value: request }, Vec::new()));
            }
            let input = serde_json::to_string(&request).map_err(|e| e.to_string())?;
            let (body, bulk) = Python::attach(|py| -> PyResult<(String, Vec<u8>)> {
                let json = PyModule::import(py, "json")?;
                let request = json.call_method1("loads", (input,))?;
                let (reply, bulk) = if bytes.is_empty() {
                    let callback = callback.as_ref().ok_or_else(|| {
                        pyo3::exceptions::PyTypeError::new_err("Kit entry has no callback")
                    })?;
                    (callback.call1(py, (request,))?.into_bound(py), Vec::new())
                } else {
                    let callback = bulk_callback.as_ref().ok_or_else(|| {
                        pyo3::exceptions::PyTypeError::new_err("Kit entry has no callback_bulk")
                    })?;
                    callback
                        .call1(py, (request, PyBytes::new(py, &bytes)))?
                        .into_bound(py)
                        .extract()?
                };
                Ok((json.call_method1("dumps", (reply,))?.extract()?, bulk))
            })
            .map_err(|e| e.to_string())?;
            let reply = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid Python kit reply: {e}"))?;
            Ok((reply, bulk))
        })
    }

    fn evaluate(
        callback: &Py<PyAny>,
        request: Request,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Vec<u8>), String> {
        let operandi_kit_api::interaction::Input::Evaluate { arguments } = request.input else {
            return Err("Invalid evaluation callback input".into());
        };
        let (values, bulk) = Python::attach(|py| -> PyResult<(String, Vec<u8>)> {
            let json = PyModule::import(py, "json")?;
            let arguments = json.call_method1("loads", (arguments.to_string(),))?;
            let (values, bytes): (Bound<'_, PyAny>, Vec<u8>) = callback
                .call1(py, (arguments, PyBytes::new(py, &bytes)))?
                .into_bound(py)
                .extract()?;
            Ok((json.call_method1("dumps", (values,))?.extract()?, bytes))
        })
        .map_err(|e| e.to_string())?;
        let values = serde_json::from_str(&values)
            .map_err(|e| format!("Invalid kit evaluation values: {e}"))?;
        Ok((
            Reply::Evaluated {
                basis: request.basis,
                values,
            },
            bulk,
        ))
    }

    /// A step that returns a mesh and a falloff get an `operandi.Mesh`, an
    /// event tool may.
    fn whole_mesh(
        callback: &Py<PyAny>,
        kind: EvaluationKind,
        request: Request,
        bytes: &[u8],
    ) -> Result<(Reply, Vec<u8>), String> {
        let operandi_kit_api::interaction::Input::Evaluate { arguments } = request.input else {
            return Err("Invalid evaluation callback input".into());
        };
        let answer = match kind {
            EvaluationKind::ToolEvent => {
                crate::whole_mesh::tool_event(callback, &arguments, bytes)?
            }
            EvaluationKind::Falloff => crate::whole_mesh::falloff(callback, &arguments, bytes)?,
            EvaluationKind::Selection => crate::whole_mesh::selection(callback, &arguments, bytes)?,
            _ => crate::whole_mesh::evaluate(callback, &arguments, bytes)?,
        };
        Ok((
            Reply::Evaluated {
                basis: request.basis,
                values: Vec::new(),
            },
            answer,
        ))
    }

    /// An item drawing callback takes the request's arguments and returns
    /// its draw list: a list of draw primitives as dictionaries, the same
    /// shape tool replies use. The host validates the whole list.
    fn draw_item(callback: &Py<PyAny>, request: Request) -> Result<(Reply, Vec<u8>), String> {
        let operandi_kit_api::interaction::Input::Evaluate { arguments } = request.input else {
            return Err("Invalid item drawing input".into());
        };
        let (draw, bulk) = Python::attach(|py| -> PyResult<(String, Vec<u8>)> {
            let json = PyModule::import(py, "json")?;
            let arguments = json.call_method1("loads", (arguments.to_string(),))?;
            let draw = callback.call1(py, (arguments,))?.into_bound(py);
            draw_pack(py)?.call1((draw,))?.extract()
        })
        .map_err(|e| e.to_string())?;
        let draw = serde_json::from_str(&draw).map_err(|e| format!("Invalid item drawing: {e}"))?;
        Ok((
            Reply::Drawn {
                basis: request.basis,
                draw,
            },
            bulk,
        ))
    }

    /// `pack(draw) -> (json, bulk)`: an item drawing as JSON, with each
    /// ray marched surface's numbers moved into the bulk bytes
    /// (`params_packet`), so a drag step sends no JSON numbers. A kit may
    /// give them as any sequence of numbers or as an `array("f")`, which
    /// is copied as it is.
    fn draw_pack(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
        const NAME: &str = "_operandi_draw_pack";
        let module = match PyModule::import(py, NAME) {
            Ok(module) => module,
            Err(_) => PyModule::from_code(
                py,
                c"
import array, json, sys

def pack(draw):
    bulk = bytearray()
    for entry in draw if isinstance(draw, list) else ():
        primitive = entry.get('primitive') if isinstance(entry, dict) else None
        if not isinstance(primitive, dict) or primitive.get('kind') != 'sdf':
            continue
        params = primitive.pop('params', None)
        if params is None:
            continue
        if isinstance(params, array.array) and params.typecode == 'f':
            floats = params
        else:
            floats = array.array('f', params)
        if sys.byteorder != 'little':
            floats = array.array('f', floats)
            floats.byteswap()
        bulk.extend(bytes(-len(bulk) % 8))
        primitive['params_packet'] = [len(bulk), len(floats)]
        bulk.extend(floats.tobytes())
    return json.dumps(draw), bytes(bulk)
",
                c"operandi_draw_pack.py",
                c"_operandi_draw_pack",
            )?,
        };
        module.getattr("pack")
    }

    type Evaluations = BTreeMap<(EvaluationKind, String), Py<PyAny>>;

    struct EntryPoints {
        callback: Option<Py<PyAny>>,
        bulk: Option<Py<PyAny>>,
        evaluations: Evaluations,
        start: bool,
        stop: bool,
    }

    fn optional_callable(module: &Bound<'_, PyModule>, name: &str) -> PyResult<Option<Py<PyAny>>> {
        match module.getattr(name) {
            Ok(function) if function.is_callable() => Ok(Some(function.unbind())),
            Ok(_) => Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "{name} must be callable"
            ))),
            Err(err) if err.is_instance_of::<pyo3::exceptions::PyAttributeError>(module.py()) => {
                Ok(None)
            }
            Err(err) => Err(err),
        }
    }

    fn initialize(py: Python<'_>, binding: Binding<'_>) -> PyResult<EntryPoints> {
        let Binding {
            id,
            name,
            root,
            dependencies,
            path,
            tag,
            source,
            catalog,
            evaluations,
            commands,
            wheels,
        } = binding;
        let sys = PyModule::import(py, "sys")?;
        check_tags(py, &sys, tag, wheels)?;
        // Printed text goes to the Script Console, never into the pipe.
        crate::embed::setup(py)?;
        sys.setattr("dont_write_bytecode", true)?;
        let paths = sys.getattr("path")?.cast_into::<PyList>()?;
        install_runtime(py, catalog, wheels)?;
        // Python's import machinery only uses strings in sys.path.
        paths.append(root.as_os_str())?;
        paths.append(dependencies.as_os_str())?;
        let error = |e: std::ffi::NulError| pyo3::exceptions::PyValueError::new_err(e.to_string());
        let source = CString::new(source).map_err(error)?;
        let path = root.join(path);
        let filename = CString::new(path.to_string_lossy().as_bytes()).map_err(error)?;
        let module = PyModule::from_code(py, &source, &filename, c"operandi_kit_entry")?;
        let own_folder = path.parent().unwrap_or(root);
        PyModule::import(py, "operandi")?.call_method1(
            "_kit_adopt",
            (id, name, root.as_os_str(), own_folder.as_os_str(), &module),
        )?;
        let start = optional_callable(&module, "start")?.is_some();
        let stop = optional_callable(&module, "stop")?.is_some();
        let callback = optional_callable(&module, "callback")?;
        if callback.is_none()
            && ((evaluations.is_empty() && commands.is_empty())
                || ["tool.input", "ui.widget", "scene.events"]
                    .iter()
                    .any(|name| operandi_kit_api::capability::query(catalog, name, 1).is_some()))
        {
            return Err(pyo3::exceptions::PyTypeError::new_err(
                "Kit entry needs callback(request)",
            ));
        }
        let bulk = optional_callable(&module, "callback_bulk")?;
        let mut resolved = Evaluations::new();
        let missing = |name: &str| {
            pyo3::exceptions::PyTypeError::new_err(format!("Kit entry is missing {name}"))
        };
        for &(kind, name) in evaluations {
            let function = optional_callable(&module, name)?.ok_or_else(|| missing(name))?;
            resolved.insert((kind, name.to_owned()), function);
        }
        for &name in commands {
            optional_callable(&module, name)?.ok_or_else(|| missing(name))?;
        }
        Ok(EntryPoints {
            callback,
            bulk,
            evaluations: resolved,
            start,
            stop,
        })
    }

    fn check_tags(
        py: Python<'_>,
        sys: &Bound<'_, PyModule>,
        tag: &str,
        wheels: &[(&str, Option<&str>)],
    ) -> PyResult<()> {
        let actual: String = sys
            .getattr("implementation")?
            .getattr("cache_tag")?
            .extract()?;
        let error = pyo3::exceptions::PyRuntimeError::new_err;
        if actual != tag {
            return Err(error(format!(
                "Python kit needs {tag}, this build supplies {actual}"
            )));
        }
        let platform = PyModule::import(py, "sysconfig")?
            .call_method0("get_platform")?
            .extract::<String>()?
            .replace(['-', '.'], "_");
        for (name, required) in wheels
            .iter()
            .filter_map(|(name, tag)| tag.map(|tag| (name, tag)))
        {
            if required != platform {
                return Err(error(format!(
                    "{name} needs wheel platform {required}; this Python supplies {platform}"
                )));
            }
        }
        Ok(())
    }

    fn install_runtime(
        py: Python<'_>,
        catalog: &Catalog,
        wheels: &[(&str, Option<&str>)],
    ) -> PyResult<()> {
        // Load the standard-library codec before exposing any kit import paths.
        let json = PyModule::import(py, "json")?;
        let caps: BTreeMap<_, _> = catalog
            .iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
        let caps = serde_json::to_string(&caps)
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
        let runtime = PyModule::from_code(
            py,
            c"
def capability(name, major):
    return _capabilities.get(f'{name}@{major}')

def has_dependency(name):
    return name.lower().replace('_', '-') in _dependencies

def target():
    return _target
",
            c"operandi_kit.py",
            c"operandi_kit",
        )?;
        runtime.setattr("_capabilities", json.call_method1("loads", (caps,))?)?;
        let names = wheels.iter().map(|(name, _)| *name).collect::<Vec<_>>();
        runtime.setattr("_dependencies", PyList::new(py, names)?)?;
        runtime.setattr(
            "_target",
            operandi_core::kits::kit_manifest::this_platform(),
        )?;
        Ok(())
    }
}
