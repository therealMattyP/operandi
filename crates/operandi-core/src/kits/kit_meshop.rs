//! Mesh operations from kits (KIT-1, kits plan K7;
//! docs/KITS.md).
//!
//! A kit's `[[meshop]]` becomes an entry in the one op table
//! (meshop_types.rs) that built-ins use: it shows in Add Operator, saves
//! its values, links other items and runs in the Mesh Stack like any op,
//! again whenever its input, values, links or (with `time`) the scene time
//! change. A scene with the op opens without the kit too: the op loads as a
//! placeholder that keeps its values, and runs once the kit is on.
//!
//! An API 2 op is computed by a function of the kit's Python part,
//! `function(mesh, values, time)` returning a mesh. Core doesn't know
//! Python: the app installs a [`Runner`] (operandi-python) that calls it.
//! The function must be pure: it gets plain data and gives plain data
//! back, and can't call Operandi (evaluation may run at any time).
//! With `data = "full"` the function gets the whole mesh as a packet
//! (`mesh_packet.rs`) and what it leaves alone stays.
//! The API 4 adapter uses `kit_meshop_bulk` and the same operation table.
use super::kit_meshop_bulk::{Effect, WorkerBinding, WorkerMeshOp};
use super::mesh_packet::{self, Outgoing};
use crate::Result;
use crate::kit_manifest::{MeshOpData, MeshOpDecl, MeshOpField};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote};
use crate::script_mesh::MeshData;
use crate::{Face, Mesh};
use glam::DVec3;
use serde_json::{Map, Value, json};
use std::sync::{Arc, OnceLock};

/// One call into a kit's op function.
#[derive(Clone, Debug)]
pub struct KitOpCall {
    pub kit: String,
    pub function: String,
    /// The op's input (item space).
    pub mesh: MeshData,
    /// The Selection input's polygons, when the op has one and it picks.
    pub selection: Option<Vec<u32>>,
    /// Linked items (Item / Items values) as (id, name, mesh in this
    /// item's space).
    pub links: Vec<(u64, String, MeshData)>,
    pub values: Value,
    /// The scene time, seconds.
    pub time: f64,
}

/// Computes a kit op: the app's bridge into Python.
pub type Runner = dyn Fn(&KitOpCall) -> Result<MeshData> + Send + Sync;

static RUNNER: OnceLock<Box<Runner>> = OnceLock::new();

/// Installs the runner (once, by the app or a test).
pub fn set_runner(runner: Box<Runner>) {
    let _ = RUNNER.set(runner);
}

/// One call into a kit's op function that gets the whole mesh.
pub struct FullOpCall<'a> {
    pub kit: &'a str,
    pub function: &'a str,
    /// The input, selection, falloff and linked items (mesh_packet.rs).
    pub packet: Vec<u8>,
    pub values: &'a Value,
    /// The scene time, seconds.
    pub time: f64,
}

/// Computes a kit op with `data = "full"`: the reply's packet.
pub type FullRunner = dyn Fn(&FullOpCall<'_>) -> Result<Vec<u8>> + Send + Sync;

static FULL_RUNNER: OnceLock<Box<FullRunner>> = OnceLock::new();

/// Installs the runner for whole meshes, beside [`set_runner`]'s.
pub fn set_full_runner(runner: Box<FullRunner>) {
    let _ = FULL_RUNNER.set(runner);
}

/// Kits whose ops may run now (on, Python started).
static ON: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Marks a kit's ops as runnable or not (turned on / off).
pub fn set_kit_on(kit: &str, on: bool) {
    let mut set = ON.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        set.insert(kit.to_owned());
    } else {
        set.remove(kit);
    }
}

pub(super) fn kit_on(kit: &str) -> bool {
    ON.lock().unwrap_or_else(|e| e.into_inner()).contains(kit)
}

/// The saved type id of a kit's op: `<kit>.<name>.item`.
pub fn type_id(kit: &str, name: &str) -> String {
    format!("{kit}.{name}.item")
}

/// A kit's op type in the table.
pub struct KitOp {
    kit: String,
    kit_name: String,
    id: String,
    label: String,
    folder: String,
    function: String,
    worker: Option<(Arc<WorkerBinding>, Effect)>,
    /// `data = "full"`.
    full: bool,
    selection: bool,
    time: bool,
    fields: Vec<Field>,
    defaults: Value,
}

pub(super) fn kind_of(f: &MeshOpField) -> FieldKind {
    match f.kind.as_str() {
        "distance" => FieldKind::Distance,
        "angle" => FieldKind::Angle,
        "percent" => FieldKind::Percent,
        "number" => FieldKind::Number,
        "count" => FieldKind::Count {
            min: f.min.unwrap_or(0),
            max: f.max.unwrap_or(1000),
        },
        "choice" => FieldKind::Choice(f.choices.iter().map(|c| c.clone().into()).collect()),
        "check" => FieldKind::Check,
        "text" => FieldKind::Text,
        "item" => FieldKind::Item,
        _ => FieldKind::Items,
    }
}

/// A field's default as JSON, checked against its kind.
pub fn default_value(f: &MeshOpField) -> Result<Value> {
    let given = f.default.as_ref().map(|v| match v {
        toml::Value::String(s) => json!(s),
        toml::Value::Integer(i) => json!(i),
        toml::Value::Float(x) => json!(x),
        toml::Value::Boolean(b) => json!(b),
        toml::Value::Array(a) => json!(
            a.iter()
                .filter_map(toml::Value::as_integer)
                .collect::<Vec<_>>()
        ),
        _ => Value::Null,
    });
    let v = match f.kind.as_str() {
        "distance" | "angle" | "percent" | "number" => given.unwrap_or(json!(0.0)),
        "count" => given.unwrap_or(json!(f.min.unwrap_or(0))),
        "choice" | "item" => given.unwrap_or(json!(0)),
        "check" => given.unwrap_or(json!(false)),
        "text" => given.unwrap_or(json!("")),
        _ => given.unwrap_or(json!([])),
    };
    check_value(f, &v).map(|()| v)
}

/// Whether `v` fits field `f` (its kind, range and choices).
pub fn check_value(f: &MeshOpField, v: &Value) -> Result<()> {
    let bad = || Err(format!("{} must be a {}", f.key, f.kind));
    match f.kind.as_str() {
        "distance" | "angle" | "percent" | "number" => match v.as_f64() {
            Some(x) if x.is_finite() => Ok(()),
            _ => bad(),
        },
        "count" => match v.as_u64() {
            Some(n)
                if n >= u64::from(f.min.unwrap_or(0)) && n <= u64::from(f.max.unwrap_or(1000)) =>
            {
                Ok(())
            }
            _ => Err(format!(
                "{} must be a whole number {} to {}",
                f.key,
                f.min.unwrap_or(0),
                f.max.unwrap_or(1000)
            )),
        },
        "choice" => match v.as_u64() {
            Some(n) if (n as usize) < f.choices.len() => Ok(()),
            _ => bad(),
        },
        "item" => v
            .as_u64()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be an item id", f.key)),
        "check" => v
            .as_bool()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be true or false", f.key)),
        "text" => v
            .as_str()
            .map(|_| ())
            .ok_or_else(|| format!("{} must be a text", f.key)),
        _ => match v.as_array() {
            Some(a) if a.iter().all(|x| x.as_u64().is_some()) => Ok(()),
            _ => Err(format!("{} must be a list of item ids", f.key)),
        },
    }
}

impl KitOp {
    pub fn new(kit: &str, kit_name: &str, decl: &MeshOpDecl) -> Result<Self> {
        let mut defaults = Map::new();
        for f in &decl.fields {
            defaults.insert(f.key.clone(), default_value(f)?);
        }
        Ok(Self {
            kit: kit.into(),
            kit_name: kit_name.into(),
            id: type_id(kit, &decl.name),
            label: decl.label.clone(),
            folder: decl.folder.clone(),
            function: decl.function.clone().unwrap_or_else(|| decl.name.clone()),
            worker: None,
            full: decl.data == Some(MeshOpData::Full),
            selection: decl.selection,
            time: decl.time,
            fields: decl
                .fields
                .iter()
                .map(|f| Field {
                    key: f.key.clone().into(),
                    label: f.label.clone().into(),
                    kind: kind_of(f),
                })
                .collect(),
            defaults: Value::Object(defaults),
        })
    }
    pub(super) fn new_worker(
        kit: &str,
        kit_name: &str,
        op: &WorkerMeshOp,
        worker: Arc<WorkerBinding>,
    ) -> Result<Self> {
        let mut def = Self::new(kit, kit_name, &op.decl)?;
        def.function = op.callback().into();
        def.worker = Some((worker, op.effect()));
        Ok(def)
    }

    /// Whether the function sees the falloffs and may start from nothing.
    /// An op that gets only points and polygons can do neither.
    fn sees_everything(&self) -> bool {
        self.worker.is_some() || self.full
    }

    /// Runs the function of an op with `data = "full"`.
    fn run_full(&self, ctx: &OpContext, values: &Value) -> Result<Mesh> {
        let runner = FULL_RUNNER.get().ok_or("Python scripting isn't on")?;
        let outgoing = Outgoing::step(ctx)?;
        let reply = runner(&FullOpCall {
            kit: &self.kit,
            function: &self.function,
            packet: outgoing.encode()?,
            values,
            time: ctx.time.seconds(),
        })?;
        step_result(ctx, mesh_packet::apply(&reply, ctx.input, outgoing.basis)?)
    }

    fn decl_field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key == key)
    }
}

/// A step's new mesh, with what couldn't follow said on its row.
pub(super) fn step_result(ctx: &OpContext, applied: mesh_packet::Applied) -> Result<Mesh> {
    for text in applied.notes {
        ctx.note(OpNote {
            item: 0,
            text,
            problem: false,
        });
    }
    Ok(applied.mesh)
}

fn data_of(mesh: &Mesh) -> MeshData {
    MeshData {
        points: mesh.vertices.iter().map(|p| p.to_array()).collect(),
        polygons: mesh.faces.iter().map(|f| f.vertices.clone()).collect(),
    }
}

/// The function's mesh as the op's result. Polygons keep the input's
/// first material.
fn mesh_of(data: MeshData, input: &Mesh) -> Result<Mesh> {
    let material = input
        .faces
        .first()
        .map_or(crate::material::DEFAULT_MATERIAL.to_owned(), |f| {
            f.material.to_string()
        });
    let faces: Vec<Face> = data
        .polygons
        .into_iter()
        .map(|vertices| Face {
            vertices,
            uv: None,
            material: material.as_str().into(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    let mesh = Mesh {
        vertices: data.points.into_iter().map(DVec3::from_array).collect(),
        faces: crate::Shared::new(faces),
        ..Default::default()
    };
    mesh.validate()?;
    Ok(mesh)
}

/// Reads values of `kind` back from a field's JSON (`check_value` with
/// the manifest's field rebuilt from the table entry).
fn field_check(field: &Field, v: &Value) -> Result<()> {
    let (kind, min, max, choices) = match &field.kind {
        FieldKind::Distance => ("distance", None, None, Vec::new()),
        FieldKind::Angle => ("angle", None, None, Vec::new()),
        FieldKind::Percent => ("percent", None, None, Vec::new()),
        FieldKind::Number => ("number", None, None, Vec::new()),
        FieldKind::Count { min, max } => ("count", Some(*min), Some(*max), Vec::new()),
        FieldKind::Choice(c) => (
            "choice",
            None,
            None,
            c.iter().map(|x| x.to_string()).collect(),
        ),
        FieldKind::Check => ("check", None, None, Vec::new()),
        FieldKind::Text | FieldKind::LongText | FieldKind::Font | FieldKind::MeshLayer => {
            ("text", None, None, Vec::new())
        }
        FieldKind::Item | FieldKind::AnyItem => ("item", None, None, Vec::new()),
        FieldKind::Items | FieldKind::Locators | FieldKind::AlongPath | FieldKind::Hidden => {
            ("items", None, None, Vec::new())
        }
    };
    check_value(
        &MeshOpField {
            key: field.key.to_string(),
            label: String::new(),
            kind: kind.into(),
            default: None,
            min,
            max,
            choices,
            hint: None,
            port: None,
            after: None,
        },
        v,
    )
}

impl OpDef for KitOp {
    fn legacy_kit(&self) -> Option<&str> {
        self.worker.is_none().then_some(self.kit.as_str())
    }
    fn outdated(&self, values: &Value) -> bool {
        !self
            .read(self.version(), values)
            .is_ok_and(|read| read == *values)
    }

    fn id(&self) -> &str {
        &self.id
    }
    fn label(&self) -> &str {
        &self.label
    }
    fn folder(&self) -> &str {
        &self.folder
    }
    fn takes_selection(&self) -> bool {
        self.selection
    }
    fn takes_falloffs(&self) -> bool {
        self.sees_everything()
    }
    fn applies_falloff_weights(&self) -> bool {
        self.sees_everything()
    }
    fn runs_without_polygons(&self) -> bool {
        self.sees_everything()
    }
    fn scene_reads(&self, _: &Value, _: &crate::Scene, _: u64) -> Vec<f64> {
        self.worker
            .as_ref()
            .map(|(worker, _)| worker.revision())
            .into_iter()
            .collect()
    }
    fn fields(&self) -> &[Field] {
        &self.fields
    }
    fn defaults(&self) -> Value {
        self.defaults.clone()
    }
    fn read(&self, version: u32, values: &Value) -> Result<Value> {
        if version != self.version() {
            return Err(format!(
                "Saved by a newer {} (version {version} of this operation)",
                self.kit_name
            ));
        }
        let given = values
            .as_object()
            .ok_or("The values must be named values")?;
        let mut out = self.defaults.as_object().cloned().unwrap_or_default();
        for (k, v) in given {
            let field = self
                .decl_field(k)
                .ok_or_else(|| format!("{} has no value {k}", self.label))?;
            field_check(field, v)?;
            out.insert(k.clone(), v.clone());
        }
        Ok(Value::Object(out))
    }
    fn uses_time(&self) -> bool {
        self.time
    }
    fn run(&self, ctx: &OpContext, values: &Value) -> Result<Mesh> {
        if let Some((worker, effect)) = &self.worker {
            let values = self.read(self.version(), values)?;
            return worker
                .run(*effect, &self.function, self.time, ctx, &values)
                .map_err(|error| format!("{}: {error}", self.label));
        }
        if !kit_on(&self.kit) {
            return Err(format!("{} needs the kit {} on", self.label, self.kit_name));
        }
        if self.full {
            return self
                .run_full(ctx, values)
                .map_err(|error| format!("{}: {error}", self.label));
        }
        let runner = RUNNER
            .get()
            .ok_or_else(|| format!("{} needs Python scripting", self.label))?;
        let links = ctx
            .sources()?
            .into_iter()
            .map(|s| (s.item, s.name.clone(), data_of(&s.local_mesh())))
            .collect();
        let call = KitOpCall {
            kit: self.kit.clone(),
            function: self.function.clone(),
            mesh: data_of(ctx.input),
            selection: if self.selection {
                ctx.selection.map(<[u32]>::to_vec)
            } else {
                None
            },
            links,
            values: values.clone(),
            time: ctx.time.seconds(),
        };
        let out = runner(&call).map_err(|e| format!("{}: {e}", self.label))?;
        mesh_of(out, ctx.input)
    }
}

/// Puts a kit's ops in the table each time the kit starts. They replace
/// what an earlier version of the kit put there, so an updated kit's new
/// fields, labels and functions work without a restart. Steps already in a
/// scene keep their values (`OpKind::revived`). Returns the problems.
pub fn register_kit_ops(kit: &str, kit_name: &str, decls: &[MeshOpDecl]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut defs: Vec<Arc<dyn OpDef>> = Vec::new();
    let mut unread = Vec::new();
    for d in decls {
        match KitOp::new(kit, kit_name, d) {
            Ok(op) => defs.push(Arc::new(op)),
            Err(e) => {
                unread.push(type_id(kit, &d.name));
                problems.push(e);
            }
        }
    }
    problems.extend(crate::meshop_types::replace_kit_types(kit, defs, &unread));
    problems
        .into_iter()
        .map(|e| format!("Kit {kit}: {e}"))
        .collect()
}
