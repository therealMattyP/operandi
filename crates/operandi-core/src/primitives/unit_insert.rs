//! Unit Cone, Torus and Capsule (Ctrl-click / Shift-click on their Create
//! panel cells), like the unit Cube, Sphere, Cylinder and Ellipsoid: a
//! primitive about 1 m across at the work plane's centre, made at once as one
//! undo step. Ctrl-click adds it to the active mesh; Shift-click makes a
//! new mesh for it. Each is its tool's reset shape (unit-primitive-2026-11-05):
//! Cone ±0.5 × ±0.75, Torus 1.5 m across, Capsule 1.5 m tall.
use crate::*;

/// The unit shapes beyond Cube/Sphere/Cylinder/Ellipsoid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitShape {
    Cone,
    Torus,
    Capsule,
    /// Plane Item (plane_item.rs, MT5).
    Plane,
    /// Teapot Item (teapot.rs, MT6-05).
    Teapot,
}
impl UnitShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cone => "Cone",
            Self::Torus => "Torus",
            Self::Capsule => "Capsule",
            Self::Plane => "Plane",
            Self::Teapot => "Teapot",
        }
    }
}

impl Scene {
    /// The empty mesh item a Shift-click fills with a unit shape: named
    /// after the shape and numbered (PCL-20), directly before the item picked
    /// first and under the same parent, or last with nothing selected
    /// (PCL-21, PCL-22f). Its own position, rotation and scale stay 0, 0, 1:
    /// the caller maps the shape's points into it, so it shows at world size
    /// under any parent (PCL-23).
    pub(crate) fn new_unit_mesh(&mut self, shape: &str) -> Result<()> {
        let anchor = self.picked_items().first().copied();
        let render_camera = self.render_camera();
        self.new_mesh_named(Some(self.free_name(shape)))?;
        self.place_last_item(anchor, true, render_camera);
        Ok(())
    }
}

impl Editor {
    /// The unit shape's geometry: the tool's reset shape, whatever its
    /// last-used settings (unit-primitive-2026-11-05 rules 9 and 11).
    pub fn unit_shape_geometry(&self, shape: UnitShape) -> Result<Mesh> {
        match shape {
            UnitShape::Cone => cone_geometry(&ConeParameters::default()),
            UnitShape::Torus => ShapeParameters::Torus(TorusParameters::default()).geometry(),
            UnitShape::Capsule => ShapeParameters::Capsule(CapsuleParameters::default()).geometry(),
            UnitShape::Plane => Ok(crate::plane_item::plane_item_geometry()),
            UnitShape::Teapot => crate::teapot::teapot_geometry(&Default::default()),
        }
    }

    pub(crate) fn insert_shape_unit(
        &mut self,
        shape: UnitShape,
        destination: UnitDestination,
    ) -> Result<()> {
        let name = shape.label();
        if self.session.has_active_task() || self.selection_start.is_some() {
            return Err(format!(
                "Drop or Cancel the active tool and finish selection before Unit {name}"
            ));
        }
        self.scene.validate()?;
        let mut scene = self.scene.clone();
        if destination == UnitDestination::NewMesh {
            let next = scene.next_id.max(self.next_item_id);
            if next >= u64::MAX - 1 || scene.items.len() >= crate::MAX_SCENE_ITEMS {
                return Err("Scene item/identity budget exhausted".into());
            }
            scene.next_id = next;
            scene.new_unit_mesh(name)?;
        } else {
            // PNM-02..04, PNM-D1: the last selected mesh, else a new one,
            // in this same step.
            self.unit_target(&mut scene)?;
        }
        let item = scene.active().ok_or_else(|| {
            format!("Select a mesh for Unit {name}; Shift-click makes a new mesh")
        })?;
        if item.backdrop.is_some() {
            return Err(BACKDROP_NO_GEOMETRY.into());
        }
        if !item.is_mesh() {
            return Err(LOCATOR_NO_GEOMETRY.into());
        }
        if destination == UnitDestination::ExistingMesh && !scene.shows(item) {
            return Err(format!(
                "Unit {name} needs one visible mesh; Shift-click makes a new mesh"
            ));
        }
        let item_id = item.id;
        let geometry = self.new_shape_in_world(&scene, self.unit_shape_geometry(shape)?)?;
        // At the work plane's centre (WPT-11, WPT-14), mapped into a moved mesh's local space
        // (provisional, PRIM-MOVED-Q01).
        let geometry = scene.mesh_world_to_local(item_id, geometry)?;
        geometry.validate()?;
        append_geometry(
            &mut scene.active_mut().ok_or("Select a mesh")?.mesh,
            geometry,
        )?;
        scene.validate()?;
        let before = std::mem::replace(&mut self.scene, scene);
        self.next_item_id = self.next_item_id.max(self.scene.next_id);
        self.record(format!("Unit {name}"), before);
        Ok(())
    }
}
