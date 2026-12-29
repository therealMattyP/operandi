//! One `operandi.put_items` entry: read from its dict into an [`ItemPut`],
//! with errors that name the entry.
use crate::embed::points_of;
use operandi_core::RotationOrder;
use operandi_core::item_put::{ItemPut, PutKind, PutParent, PutRef};
use operandi_core::script_mesh::{self, MeshData, WeldInput};
use pyo3::buffer::{Element, PyBuffer};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::collections::{BTreeMap, BTreeSet};

/// The keys an entry can have.
const KEYS: [&str; 19] = [
    "item",
    "instance_of",
    "instance_of_entry",
    "mesh_from",
    "mesh_from_entry",
    "rotation",
    "rotation_order",
    "scale",
    "kind",
    "name",
    "parent",
    "parent_entry",
    "points",
    "polygons",
    "material",
    "tags",
    "visible",
    "weld",
    "position",
];

/// The keys an entry's `weld` can have.
const WELD_KEYS: [&str; 10] = [
    "groups_tag",
    "positions",
    "indices",
    "faces",
    "normals",
    "groups",
    "hard_angle",
    "scale",
    "z_up_to_y_up",
    "center",
];

/// Entry number `n` of the call and its dict (or the entry's `weld` dict).
struct Entry<'a, 'py> {
    py: Python<'py>,
    n: usize,
    d: &'a Bound<'py, PyDict>,
}

/// What an entry's `points` or `weld` gives.
#[derive(Default)]
struct MeshPart {
    mesh: Option<MeshData>,
    normals: Option<Vec<Vec<[f64; 3]>>>,
    hard_edges: Option<BTreeSet<(u32, u32)>>,
    /// The welded points' centre, unless the entry gives a position.
    position: Option<[f64; 3]>,
    /// The tag that keeps the CAD faces, and its value.
    group_tag: Option<(String, String)>,
}

impl<'py> Entry<'_, 'py> {
    fn error(&self, message: impl std::fmt::Display) -> PyErr {
        PyValueError::new_err(format!("entry {}: {message}", self.n))
    }

    /// The key's value; `None` in Python is the same as leaving it out.
    fn get(&self, key: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
        Ok(self.d.get_item(key)?.filter(|v| !v.is_none()))
    }

    fn value<T>(&self, key: &str) -> PyResult<Option<T>>
    where
        T: for<'a> FromPyObject<'a, 'py, Error = PyErr>,
    {
        self.get(key)?.map(|v| v.extract()).transpose()
    }

    /// Refuses a key that isn't in `known`; `what` names it in the error.
    fn check_keys(&self, known: &[&str], what: &str) -> PyResult<()> {
        for k in self.d.keys() {
            let k: String = k.extract()?;
            if !known.contains(&k.as_str()) {
                let known = known.join(", ");
                return Err(self.error(format!("unknown {what} {k:?} (use {known})")));
            }
        }
        Ok(())
    }

    /// A list of numbers: a buffer (numpy, `array`) or a plain list.
    fn numbers<T>(&self, key: &str) -> PyResult<Vec<T>>
    where
        T: Element + for<'a> FromPyObject<'a, 'py, Error = PyErr>,
    {
        match self.get(key)? {
            None => Ok(Vec::new()),
            Some(v) => match PyBuffer::<T>::get(&v) {
                Ok(b) => b.to_vec(self.py),
                Err(_) => v.extract(),
            },
        }
    }

    fn kind(&self) -> PyResult<PutKind> {
        match self.value::<String>("kind")?.as_deref() {
            None | Some("mesh") => Ok(PutKind::Mesh),
            Some("group") => Ok(PutKind::Group),
            Some(k) => Err(self.error(format!("kind is \"mesh\" or \"group\", not {k:?}"))),
        }
    }

    fn parent(&self) -> PyResult<Option<PutParent>> {
        Ok(match (self.get("parent")?, self.get("parent_entry")?) {
            (Some(_), Some(_)) => {
                return Err(self.error("give parent or parent_entry, not both"));
            }
            (Some(p), None) => Some(if p.extract::<String>().is_ok_and(|s| s == "root") {
                PutParent::Root
            } else {
                PutParent::Item(p.extract()?)
            }),
            (None, Some(k)) => Some(PutParent::Entry(k.extract()?)),
            (None, None) => None,
        })
    }

    /// Another item by its id (`key`) or by its entry (`key` + `_entry`).
    fn reference(&self, key: &str) -> PyResult<Option<PutRef>> {
        let entry_key = format!("{key}_entry");
        Ok(match (self.get(key)?, self.get(&entry_key)?) {
            (Some(_), Some(_)) => {
                return Err(self.error(format!("give {key} or {entry_key}, not both")));
            }
            (Some(i), None) => Some(PutRef::Item(i.extract()?)),
            (None, Some(k)) => Some(PutRef::Entry(k.extract()?)),
            (None, None) => None,
        })
    }

    fn mesh(&self) -> PyResult<MeshPart> {
        match (self.get("points")?, self.get("weld")?) {
            (Some(_), Some(_)) => Err(self.error("give points or weld, not both")),
            (None, Some(w)) => {
                let d = w
                    .cast::<PyDict>()
                    .map_err(|_| self.error("weld is a dict"))?;
                Entry { d, ..*self }.weld()
            }
            (Some(points), None) => Ok(MeshPart {
                mesh: Some(MeshData {
                    points: points_of(self.py, &points)?,
                    polygons: self.value("polygons")?.unwrap_or_default(),
                }),
                ..MeshPart::default()
            }),
            (None, None) if self.get("polygons")?.is_some() => {
                Err(self.error("polygons need points"))
            }
            (None, None) => Ok(MeshPart::default()),
        }
    }

    /// The mesh a `weld` dict (this entry's `d`) makes.
    fn weld(&self) -> PyResult<MeshPart> {
        let scale = self.value("scale")?.unwrap_or(1.0);
        let z_up_to_y_up = self.value("z_up_to_y_up")?.unwrap_or(false);
        let center = self.value("center")?.unwrap_or(false);
        self.check_keys(&WELD_KEYS, "weld key")?;
        let hard_angle = self.value("hard_angle")?;
        let groups_tag: Option<String> = self.value("groups_tag")?;
        let positions: Vec<f32> = self.numbers("positions")?;
        let indices: Vec<i32> = self.numbers("indices")?;
        let faces: Vec<i32> = self.numbers("faces")?;
        let normals: Vec<f32> = self.numbers("normals")?;
        let groups: Vec<i32> = self.numbers("groups")?;
        let welded = script_mesh::weld(&WeldInput {
            positions: &positions,
            indices: &indices,
            faces: &faces,
            normals: &normals,
            groups: &groups,
            hard_angle,
            scale,
            z_up_to_y_up,
            center,
        })
        .map_err(|e| self.error(e))?;
        // Nothing left to draw: the item stays as it was.
        if welded.mesh.polygons.is_empty() {
            return Ok(MeshPart::default());
        }
        let group_tag = groups_tag.map(|tag| {
            // No CAD faces given: an old tag would be wrong now.
            let text = if groups.is_empty() {
                String::new()
            } else {
                operandi_core::polygon_groups::encode(&welded.polygon_groups)
            };
            (tag, text)
        });
        Ok(MeshPart {
            mesh: Some(welded.mesh),
            normals: welded.corner_normals,
            hard_edges: Some(welded.hard_edges),
            position: welded.center,
            group_tag,
        })
    }

    /// `rotation_order`, by the name Rotation Order shows.
    fn rotation_order(&self) -> PyResult<Option<RotationOrder>> {
        let Some(word) = self.value::<String>("rotation_order")? else {
            return Ok(None);
        };
        let mut orders = RotationOrder::ALL.into_iter();
        let order = orders.find(|o| o.label().eq_ignore_ascii_case(&word));
        order.map(Some).ok_or_else(|| {
            let known = "XYZ, ZXY, XZY, YXZ, YZX or ZYX";
            self.error(format!("rotation_order is {known}, not {word}"))
        })
    }

    /// The entry's `tags`, sorted, then the one that keeps the CAD faces.
    fn tags(&self, group_tag: Option<(String, String)>) -> PyResult<Vec<(String, String)>> {
        let given: BTreeMap<String, String> = self.value("tags")?.unwrap_or_default();
        let mut tags: Vec<_> = given.into_iter().collect();
        if let Some((kind, value)) = group_tag {
            tags.retain(|(k, _)| *k != kind);
            tags.push((kind, value));
        }
        Ok(tags)
    }
}

/// One `operandi.put_items` entry, from its dict.
pub(crate) fn item_put_of<'py>(
    py: Python<'py>,
    n: usize,
    d: &Bound<'py, PyDict>,
) -> PyResult<ItemPut> {
    let entry = Entry { py, n, d };
    entry.check_keys(&KEYS, "key")?;
    let kind = entry.kind()?;
    let parent = entry.parent()?;
    let part = entry.mesh()?;
    let tags = entry.tags(part.group_tag)?;
    Ok(ItemPut {
        item: entry.value("item")?,
        kind,
        name: entry.value("name")?,
        parent,
        mesh: part.mesh,
        normals: part.normals,
        hard_edges: part.hard_edges,
        position: entry.value("position")?.or(part.position),
        material: entry.value("material")?,
        tags,
        visible: entry.value("visible")?,
        rotation: entry.value("rotation")?,
        rotation_order: entry.rotation_order()?,
        scale: entry.value("scale")?,
        instance_of: entry.reference("instance_of")?,
        mesh_from: entry.reference("mesh_from")?,
    })
}
