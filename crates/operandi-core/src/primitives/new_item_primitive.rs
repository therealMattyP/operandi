//! Drawing a primitive as a new item (Jason, 2026-12-24: the Dynamic
//! Toolbox's Items tools). `Command::PrimitiveInNewItem` picks the ordinary
//! primitive tool on a new Mesh item named after the shape, instead of on
//! the selected mesh. From there it is the same tool: dragged out, edited
//! and dropped as ever.
//!
//! The new item is made the way a primitive with no mesh makes one (PNM-D1,
//! primitive_target.rs): its own "New Mesh" step, taken back if the tool
//! closes with nothing drawn.
use crate::{ActiveTask, Command, Editor, Result, ShapeKind, Tool};

/// The primitives that can be drawn as a new item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewItemPrimitive {
    Cube,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Capsule,
    Ellipsoid,
    Text,
}

impl NewItemPrimitive {
    pub const ALL: [Self; 8] = [
        Self::Cube,
        Self::Sphere,
        Self::Cylinder,
        Self::Cone,
        Self::Torus,
        Self::Capsule,
        Self::Ellipsoid,
        Self::Text,
    ];

    /// The tool's name, which the new item takes too (unit-primitive
    /// rule 10 names a unit shape's item the same way).
    pub fn label(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Torus => "Torus",
            Self::Capsule => "Capsule",
            Self::Ellipsoid => "Ellipsoid",
            Self::Text => "Text",
        }
    }

    /// The shape a command line names, in any case.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.label().eq_ignore_ascii_case(word))
    }

    /// The command that picks the ordinary tool.
    fn start(self) -> Command {
        match self {
            Self::Cube => Command::Activate(Tool::Box),
            Self::Sphere => Command::Activate(Tool::Sphere),
            Self::Cylinder => Command::Activate(Tool::Cylinder),
            Self::Cone => Command::ArmCone,
            Self::Torus => Command::ArmShape(ShapeKind::Torus),
            Self::Capsule => Command::ArmShape(ShapeKind::Capsule),
            Self::Ellipsoid => Command::ArmEllipsoid,
            Self::Text => Command::ArmShape(ShapeKind::Text),
        }
    }

    /// The task open while that tool is on.
    fn task(self) -> ActiveTask {
        match self {
            Self::Cube => ActiveTask::Live(Tool::Box),
            Self::Sphere => ActiveTask::Live(Tool::Sphere),
            Self::Cylinder => ActiveTask::Live(Tool::Cylinder),
            Self::Cone => ActiveTask::Cone,
            Self::Torus => ActiveTask::Shape(ShapeKind::Torus),
            Self::Capsule => ActiveTask::Shape(ShapeKind::Capsule),
            Self::Ellipsoid => ActiveTask::Ellipsoid,
            Self::Text => ActiveTask::Shape(ShapeKind::Text),
        }
    }
}

impl Editor {
    /// Whether `shape`'s tool is open on a mesh it made for itself. The
    /// same tool on a mesh that was already there doesn't count.
    pub fn draws_in_new_item(&self, shape: NewItemPrimitive) -> bool {
        self.session.primitive_mesh.is_some() && self.session.active_task() == Some(shape.task())
    }

    /// `Command::PrimitiveInNewItem`: the same button again drops the tool;
    /// any other open tool is dropped first, keeping its work. Everything
    /// runs on a staged copy, so a refusal leaves the open tool, the scene
    /// and the history as they were.
    pub(crate) fn primitive_in_new_item(&mut self, shape: NewItemPrimitive) -> Result<()> {
        if self.selection_start.is_some() {
            return Err("Finish the selection gesture before starting a tool".into());
        }
        if self.draws_in_new_item(shape) {
            return self.dispatch(Command::Drop);
        }
        let mut staged = Box::new(self.clone());
        if staged.session.has_active_task() || staged.i2_active() {
            staged.dispatch(Command::Drop)?;
            if staged.session.has_active_task() || staged.i2_active() {
                return Err("Finish the current tool before starting another".into());
            }
            // An empty mesh the last primitive made goes before this one's.
            staged.settle_primitive_mesh()?;
        }
        staged.dispatch(Command::NewNamedMesh(shape.label().into()))?;
        let mesh = staged.scene.selection.item;
        staged.dispatch(shape.start())?;
        staged.session.primitive_mesh = mesh;
        *self = *staged;
        Ok(())
    }

    /// For another tool picked before anything was drawn: this editor with
    /// the primitive closed, its empty item gone and the mesh that was
    /// selected back, so the tool works on that mesh and no empty item
    /// stays behind. `None` when `cmd` isn't that: the same tool again (it
    /// drops), a shape already drawn, or no mesh to go back to (PNM-D1).
    pub(crate) fn without_empty_new_item(&self, cmd: &Command) -> Option<Box<Editor>> {
        let made = self.session.primitive_mesh?;
        let picked = match cmd {
            Command::Activate(tool) => ActiveTask::Live(*tool),
            Command::ArmCone => ActiveTask::Cone,
            Command::ArmEllipsoid => ActiveTask::Ellipsoid,
            Command::ArmShape(kind) => ActiveTask::Shape(*kind),
            Command::ArmSpike => ActiveTask::Spike,
            Command::ArmBridge => ActiveTask::Bridge,
            Command::ArmReduction => ActiveTask::Reduction,
            Command::ArmChannelHaul => ActiveTask::ChannelHaul,
            _ => return None,
        };
        if self.session.active_task() == Some(picked) {
            return None;
        }
        let mut staged = Box::new(self.clone());
        staged.dispatch(Command::Drop).ok()?;
        let went_back = staged.scene.item(made).is_none()
            && staged.scene.active().is_some_and(|item| item.is_mesh());
        went_back.then_some(staged)
    }
}
