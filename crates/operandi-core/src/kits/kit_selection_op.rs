//! `[[selection_op]]`: a Mesh Stack selection step whose rule comes from a
//! kit (kit platform design 4.3).
//!
//! The kit's function gets the mesh a step works on, the selection made so
//! far, and its values, and answers which points, edges or polygons it
//! picks. Enable, Invert, Blend Mode, Convert From and Space stay
//! Operandi's, as for the built-in rules (`meshops/meshop_selection.rs`).
//!
//! In a scene the row is a [`KitPick`]: the rule's id, its label and its
//! values. The kit itself is looked up each time the row is read
//! ([`KitPick::find`]), so a scene opens and saves unchanged without the
//! kit, and its steps run again when the kit is turned on, off or reloaded.
use super::kit_fields::{check_value, default_value};
use super::kit_manifest::{KitInfo, MeshOpField, check_fields, id_shaped};
use super::kit_meshop::kind_of;
use super::kit_meshop_bulk::{MeshCall, MeshRunner, is_callback_name};
use super::kit_tool_decl::TOOL_FIELD_KINDS;
use super::mesh_packet::{self, Outgoing, next_basis};
use crate::geometry::shared::WeakShared;
use crate::meshop_selection::{Blend, SelKind};
use crate::meshop_types::{Field, SelElement};
use crate::{Face, Mesh, MeshAttributes, Result, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// The most characters a rule's label has; it stands in a menu.
const MAX_LABEL: usize = 64;

/// The answers kept for one mesh. A row that is picked in the list shows
/// its result on every frame, and must not ask the kit each time.
const KEPT_PER_MESH: usize = 16;

/// Names a value can't have, because `selop.edit` uses them for the row.
const ROW_KEYS: [&str; 9] = [
    "type",
    "enable",
    "invert",
    "blendmode",
    "convertfrom",
    "tightconvert",
    "space",
    "op",
    "values",
];

/// One `[[selection_op]]` table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionOpDecl {
    /// Lower-case letters, digits and `_`. The rule's saved id is
    /// `<kit id>.<id>.selop`.
    pub id: String,
    pub label: String,
    /// A sentence of help, shown under the rule's values.
    #[serde(default)]
    pub hint: Option<String>,
    pub callback: String,
    /// What the function gets and answers with. Without it, whatever the
    /// step the row is on works on.
    #[serde(default)]
    pub picks: Option<Picks>,
    /// The Blend Mode of a new row.
    #[serde(default)]
    blend: NewBlend,
    /// The rule measures the mesh, so the row offers Space: Model or World.
    #[serde(default)]
    pub space: bool,
    /// The answer depends on the scene time.
    #[serde(default)]
    pub time: bool,
    #[serde(default, rename = "field")]
    pub fields: Vec<MeshOpField>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Picks {
    Points,
    Edges,
    Polygons,
}

/// [`Blend`] as a manifest writes it. Add unless the kit says otherwise
/// (MSS-10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NewBlend {
    #[default]
    Add,
    Override,
    Subtract,
    Multiply,
}

impl SelectionOpDecl {
    pub fn element(&self) -> Option<SelElement> {
        self.picks.map(|picks| match picks {
            Picks::Points => SelElement::Point,
            Picks::Edges => SelElement::Edge,
            Picks::Polygons => SelElement::Polygon,
        })
    }

    pub fn blend(&self) -> Blend {
        match self.blend {
            NewBlend::Add => Blend::Add,
            NewBlend::Override => Blend::Override,
            NewBlend::Subtract => Blend::Subtract,
            NewBlend::Multiply => Blend::Multiply,
        }
    }

    fn check(&self) -> Result<()> {
        if !id_shaped(&self.id) {
            return Err(format!(
                "Selection operation id \"{}\" must be lower-case letters, digits or _, starting \
                 with a letter",
                self.id
            ));
        }
        let owner = format!("Selection operation {}", self.id);
        let label = self.label.trim();
        if label.is_empty()
            || label.chars().count() > MAX_LABEL
            || label.chars().any(char::is_control)
        {
            return Err(format!(
                "{owner} needs a label of 1 to {MAX_LABEL} characters"
            ));
        }
        if !is_callback_name(&self.callback) {
            return Err(format!("{owner} needs a worker callback name"));
        }
        if let Some(field) = self
            .fields
            .iter()
            .find(|f| ROW_KEYS.contains(&f.key.as_str()))
        {
            return Err(format!(
                "{owner}: a value can't be named {}, which is a setting of every selection row",
                field.key
            ));
        }
        check_fields(&owner, &self.fields, &TOOL_FIELD_KINDS)
    }
}

/// The checked `[[selection_op]]`s of a manifest.
pub(super) fn parse(tables: Vec<toml::Table>) -> Result<Vec<SelectionOpDecl>> {
    let mut decls: Vec<SelectionOpDecl> = Vec::with_capacity(tables.len());
    for table in tables {
        let decl: SelectionOpDecl = toml::Value::Table(table)
            .try_into()
            .map_err(|e: toml::de::Error| format!("[[selection_op]]: {}", e.message()))?;
        decl.check()?;
        if decls.iter().any(|d| d.id == decl.id) {
            return Err(format!("Selection operation {} is listed twice", decl.id));
        }
        decls.push(decl);
    }
    Ok(decls)
}

/// A kit's rule on a selection row, as a scene keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitPick {
    /// `<kit id>.<rule id>.selop`.
    pub op: String,
    /// The rule's and the kit's names, to say what is missing without it.
    pub label: String,
    pub kit: String,
    /// What isn't here is at the kit's default.
    #[serde(default)]
    pub values: Map<String, Value>,
    /// The kit, while the row is read for evaluation. Never saved.
    #[serde(skip)]
    live: Option<Live>,
}

/// A rule that is on, and the time it is asked about. Part of what a step
/// compares, so another one runs the step again.
#[derive(Clone)]
struct Live {
    rule: Arc<KitSelectionOp>,
    /// Only for a rule with `time = true`.
    seconds: Option<f64>,
}

impl PartialEq for Live {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.rule, &other.rule)
            && self.seconds.map(f64::to_bits) == other.seconds.map(f64::to_bits)
    }
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at {:?}", self.rule.id, self.seconds)
    }
}

impl KitPick {
    /// The rule, while its kit is on.
    pub fn rule(&self) -> Option<Arc<KitSelectionOp>> {
        match &self.live {
            Some(live) => Some(live.rule.clone()),
            None => rule(&self.op),
        }
    }

    /// Looks the kit up, before the row is evaluated.
    pub(crate) fn find(&mut self) {
        self.live = rule(&self.op).map(|rule| Live {
            rule,
            seconds: None,
        });
    }

    /// The row as a scene keeps it.
    pub(crate) fn forget(&mut self) {
        self.live = None;
    }

    pub(crate) fn uses_time(&self) -> bool {
        self.rule().is_some_and(|rule| rule.decl.time)
    }

    pub(crate) fn at(&mut self, seconds: f64) {
        if let Some(live) = &mut self.live {
            live.seconds = live.rule.decl.time.then_some(seconds);
        }
    }

    /// Whether the kit accepts the values. Without the kit nothing can be
    /// said against them.
    pub(crate) fn check(&self) -> Result<()> {
        self.rule()
            .map_or(Ok(()), |rule| rule.checked(&self.values).map(|_| ()))
    }

    /// What the rule works in, when it isn't what the step asks for.
    pub(crate) fn element(&self) -> Option<SelElement> {
        self.live.as_ref()?.rule.decl.element()
    }

    /// The elements the rule picks. With `ask` off the kit isn't asked:
    /// only an answer it already gave will do.
    pub(crate) fn picks(
        &self,
        mesh: &Mesh,
        element: SelElement,
        below: &[u32],
        ask: bool,
    ) -> Result<Vec<u32>> {
        let Live { rule, seconds } = self
            .live
            .as_ref()
            .ok_or_else(|| format!("“{}” needs the kit {} on", self.label, self.kit))?;
        let question = Question {
            faces: mesh.faces.downgrade(),
            attributes: mesh.attributes.downgrade(),
            points: points_hash(mesh),
            element,
            below: below.to_vec(),
            values: Value::Object(rule.checked(&self.values)?),
            seconds: *seconds,
        };
        if let Some(known) = rule.known(&question, mesh) {
            return Ok(known);
        }
        if !ask {
            return Err(format!("“{}” hasn't answered yet", self.label));
        }
        let answer = rule
            .ask(mesh, &question)
            .map_err(|e| format!("“{}”: {e}", self.label))?;
        rule.keep(question, answer.clone());
        Ok(answer)
    }
}

/// Everything an answer depends on.
struct Question {
    faces: WeakShared<Vec<Face>>,
    attributes: WeakShared<MeshAttributes>,
    points: u64,
    element: SelElement,
    below: Vec<u32>,
    values: Value,
    seconds: Option<f64>,
}

impl Question {
    /// The same question about `mesh`.
    fn same(&self, other: &Self, mesh: &Mesh) -> bool {
        self.faces.is(&mesh.faces)
            && self.attributes.is(&mesh.attributes)
            && self.points == other.points
            && self.element == other.element
            && self.below == other.below
            && self.values == other.values
            && self.seconds.map(f64::to_bits) == other.seconds.map(f64::to_bits)
    }
}

fn points_hash(mesh: &Mesh) -> u64 {
    let mut hash = DefaultHasher::new();
    for point in &mesh.vertices {
        for x in point.to_array() {
            x.to_bits().hash(&mut hash);
        }
    }
    hash.finish()
}

/// A rule whose kit is on.
pub struct KitSelectionOp {
    id: String,
    kit: String,
    decl: SelectionOpDecl,
    fields: Vec<Field>,
    binding: Arc<Binding>,
    known: Mutex<Vec<(Question, Vec<u32>)>>,
}

struct Binding {
    /// Off once the kit is.
    active: AtomicBool,
    run: Box<MeshRunner>,
}

/// The rules of the kits that are on, in the order kits came on.
static ON: RwLock<Vec<Arc<KitSelectionOp>>> = RwLock::new(Vec::new());

fn rule(id: &str) -> Option<Arc<KitSelectionOp>> {
    let on = ON.read().unwrap_or_else(|e| e.into_inner());
    // A kit that is reloaded may be there twice for a moment.
    on.iter().rev().find(|rule| rule.id == id).cloned()
}

/// Every rule that is on, for the Add browser and `selop.create`.
pub fn on() -> Vec<Arc<KitSelectionOp>> {
    ON.read().unwrap_or_else(|e| e.into_inner()).clone()
}

impl KitSelectionOp {
    /// The saved id, `<kit id>.<rule id>.selop`.
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kit_name(&self) -> &str {
        &self.kit
    }

    pub fn decl(&self) -> &SelectionOpDecl {
        &self.decl
    }

    /// Its values, for a form.
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    pub fn defaults(&self) -> Map<String, Value> {
        let defaults = self.decl.fields.iter().map(|field| {
            // Checked when the manifest was read.
            let value = default_value(field).unwrap_or(Value::Null);
            (field.key.clone(), value)
        });
        defaults.collect()
    }

    /// What a new row holds.
    pub fn kind(&self) -> SelKind {
        SelKind::Kit(KitPick {
            op: self.id.clone(),
            label: self.decl.label.clone(),
            kit: self.kit.clone(),
            values: self.defaults(),
            live: None,
        })
    }

    /// `values` complete: what isn't given is at its default.
    fn checked(&self, values: &Map<String, Value>) -> Result<Map<String, Value>> {
        let mut all = self.defaults();
        for (key, value) in values {
            // A value an older version of the kit had is kept in the scene
            // and not handed over.
            if let Some(field) = self.decl.fields.iter().find(|f| f.key == *key) {
                check_value(field, value).map_err(|e| format!("“{}”: {e}", self.decl.label))?;
                all.insert(key.clone(), value.clone());
            }
        }
        Ok(all)
    }

    fn known(&self, question: &Question, mesh: &Mesh) -> Option<Vec<u32>> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        let same = known.iter().find(|(asked, _)| asked.same(question, mesh));
        same.map(|(_, answer)| answer.clone())
    }

    fn keep(&self, question: Question, answer: Vec<u32>) {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.retain(|(asked, _)| asked.faces.is_alive() && asked.attributes.is_alive());
        let about = |(asked, _): &(Question, _)| asked.faces.is_same(&question.faces);
        if known.iter().filter(|k| about(k)).count() >= KEPT_PER_MESH
            && let Some(oldest) = known.iter().position(about)
        {
            known.remove(oldest);
        }
        known.push((question, answer));
    }

    fn ask(&self, mesh: &Mesh, question: &Question) -> Result<Vec<u32>> {
        let on = || {
            let on = self.binding.active.load(Ordering::Acquire);
            on.then_some(())
                .ok_or_else(|| format!("the kit {} was turned off", self.kit))
        };
        on()?;
        let basis = next_basis();
        let mut outgoing = Outgoing::new(mesh, basis);
        outgoing.selection = Some((question.element, &question.below));
        let reply = (self.binding.run)(MeshCall {
            callback: &self.decl.callback,
            packet: outgoing.encode()?,
            values: &question.values,
            time: question.seconds,
        })?;
        on()?;
        let picked = mesh_packet::picked((*reply).as_ref(), mesh, basis)?
            .ok_or("it didn't say what it picks")?;
        let (element, numbers) = picked.numbers(mesh);
        if element != question.element {
            return Err(format!(
                "it answered with {}, not {}",
                element.plural(),
                question.element.plural()
            ));
        }
        Ok(numbers)
    }
}

/// The rules of one kit that is on. Drop it before the kit's worker goes.
pub struct KitSelectionOps {
    binding: Arc<Binding>,
}

impl KitSelectionOps {
    pub fn register(kit: &KitInfo, decls: &[SelectionOpDecl], run: Box<MeshRunner>) -> Self {
        let binding = Arc::new(Binding {
            active: AtomicBool::new(true),
            run,
        });
        let rules = decls.iter().map(|decl| {
            Arc::new(KitSelectionOp {
                id: format!("{}.{}.selop", kit.id, decl.id),
                kit: kit.name.clone(),
                fields: decl
                    .fields
                    .iter()
                    .map(|f| Field {
                        key: f.key.clone().into(),
                        label: f.label.clone().into(),
                        kind: kind_of(f),
                    })
                    .collect(),
                decl: decl.clone(),
                binding: binding.clone(),
                known: Mutex::default(),
            })
        });
        ON.write().unwrap_or_else(|e| e.into_inner()).extend(rules);
        Self { binding }
    }
}

impl Drop for KitSelectionOps {
    fn drop(&mut self) {
        self.binding.active.store(false, Ordering::Release);
        ON.write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|rule| !Arc::ptr_eq(&rule.binding, &self.binding));
    }
}

/// Whether a scene has a selection step from a kit, for its file's version.
pub(crate) fn has_kit_selection_ops(scene: &Scene) -> bool {
    let mut kinds = scene.selection_items.items.iter().map(|item| &item.kind);
    kinds.any(|kind| matches!(kind, SelKind::Kit(_)))
}
