//! The Retarget Biped's Root module (ACS3 `std.bpdRetargetRoot`): the
//! pelvis joint, the Main box that moves and turns the whole body above
//! the Base, and the Hips ring at the spine's start that turns the
//! pelvis about it. The Spine and the Legs plug into its Hips socket.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From `Presets/Rigs/Retarget_Biped.lxp` (spec RB-03):
//! guides `Root_BaseEdit` (the pelvis) and `Root_Tip` (tied to the
//! Spine's first segment); joints `Root_Main` at the pelvis (deforming)
//! and the leaf `Root_Tip`; controllers `Root_Main` (a flat box at the
//! pelvis, not on the ground) and its child `Root_Hips` (a ring at the
//! tip, turning only).
use crate::Result;
use crate::acs3_controllers::ControllerPlan;
use crate::rigging::acs3_modules::{Ctrls, Joints, ModuleInstance};

/// The pelvis guide's piece.
pub const BASE_EDIT: &str = "baseEdit";

/// The Root's joints: `main` at its Base Edit guide, then the leaf `tip`
/// on the guide its module names (the Spine's first segment).
pub(crate) fn joints(j: &mut Joints, m: &ModuleInstance) -> Result<()> {
    let p = (j.at)(&m.role(BASE_EDIT))?;
    let main = j.push(m.role("main"), None, p, false);
    let tip = m
        .tip
        .as_deref()
        .ok_or("the Retarget Root needs its tip guide")?;
    let p = (j.at)(tip)?;
    j.push(m.role("tip"), Some(&main), p, true);
    Ok(())
}

/// Main at the pelvis driving no joint, and the Hips under it at the
/// tip, driving the pelvis joint.
pub(crate) fn controllers(c: &mut Ctrls, m: &ModuleInstance) {
    let main = c.push(m, m.role("main"), "Main", None, "main");
    set_last(c, |p| p.at = Some((m.role("main"), m.role("main"))));
    c.push(m, m.role("hips"), "Hips", Some(&main), "hips");
    set_last(c, |p| {
        p.at = Some((m.role("tip"), m.role("main")));
        p.drive = Some(m.role("main"));
    });
}

fn set_last(c: &mut Ctrls, f: impl FnOnce(&mut ControllerPlan)) {
    if let Some(p) = c.out.last_mut() {
        f(p);
    }
}
