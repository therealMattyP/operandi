//! One description of a light for every snapshot (Kit hooks P1, B1): the
//! render snapshot (ORS, written by the Cycles hand-off) and the kit query
//! `operandi.scene.snapshot` both read it, so a live bridge and a helper
//! renderer see the same light. It lives in core so builds without Cycles
//! (headless MCP) describe lights too.
use super::kit_channel_rows::user_values;
use super::render_snapshot::{Light, LightLinks, LightVisibility};
use crate::camera_light::{AreaShape, Frame, LightFalloff, LightKind, LinkMode, ShadowType};
use glam::DVec3;

/// Every light that renders, in item order, in Operandi's own terms and
/// units. `mesh` is left unset: only the render's own mesh list knows
/// which of its meshes glows for a cylinder or mesh light.
pub fn lights(scene: &crate::Scene, notes: &mut Vec<String>) -> Vec<Light> {
    scene
        .items
        .iter()
        .filter_map(|item| light(scene, item, notes))
        .collect()
}

/// `item`'s light as [`lights`] gives it; `None` when it isn't a light,
/// doesn't render or has no usable world frame.
pub fn light(scene: &crate::Scene, item: &crate::Item, notes: &mut Vec<String>) -> Option<Light> {
    let l = item.light.as_ref()?;
    if !l.renders(scene.shows(item)) {
        return None;
    }
    let world = scene.world_matrix(item.id).ok()?;
    let frame = Frame::from_matrix(world)?;
    let (kind, unit) = match l.kind {
        LightKind::Directional => ("distant", "W/m2"),
        LightKind::Point => ("point", "W/sr"),
        LightKind::Spot => ("spot", "W/sr"),
        LightKind::Area => ("area", "W/sr/m2"),
        LightKind::Portal => ("portal", "W/sr/m2"),
        LightKind::Cylinder => ("cylinder", "W/sr/m2"),
        LightKind::Mesh => ("mesh", "W/sr/m2"),
        LightKind::Photometric => ("photometric", "W/sr"),
        LightKind::Dome => ("dome", "W/sr/m2"),
    };
    if l.kind == LightKind::Directional && l.sun.enabled {
        notes.push(format!(
            "{}: Physical Sun's own strength isn't in the snapshot yet; intensity is the light's",
            item.name
        ));
    }
    let size = [
        l.width * world.transform_vector3(DVec3::X).length(),
        l.height * world.transform_vector3(DVec3::Y).length(),
    ];
    let area_like = matches!(l.kind, LightKind::Area | LightKind::Portal);
    let has_radius = matches!(
        l.kind,
        LightKind::Point | LightKind::Spot | LightKind::Cylinder | LightKind::Photometric
    );
    let spot = l.kind == LightKind::Spot;
    let falloffs = matches!(l.kind, LightKind::Point | LightKind::Spot | LightKind::Area);
    let members = |g: Option<u64>| g.map(|g| scene.group_members(g)).unwrap_or_default();
    Some(Light {
        id: item.id,
        name: item.name.clone(),
        kind: kind.into(),
        transform: frame_rows(frame.position, frame.right, frame.up, frame.forward),
        colour: l.color.map(|c| c as f32),
        // The light material's Enable and Opacity scale it, as in the
        // Cycles hand-off; Dissolve is reported apart.
        intensity: l.intensity * l.material_factor() * (1.0 - l.dissolve),
        intensity_unit: unit.into(),
        dissolve: l.dissolve,
        size: area_like.then_some(size),
        shape: area_like.then(|| {
            match l.shape {
                AreaShape::Rectangular => "rectangle",
                AreaShape::Elliptical => "ellipse",
            }
            .into()
        }),
        radius: has_radius.then_some(l.radius),
        length: (l.kind == LightKind::Cylinder).then_some(l.length),
        angle_degrees: (l.kind == LightKind::Directional).then(|| l.spread_angle.to_degrees()),
        cone_degrees: spot.then(|| l.cone_angle.to_degrees()),
        edge_degrees: spot.then(|| l.soft_edge.to_degrees()),
        falloff: falloffs.then(|| {
            match l.falloff {
                LightFalloff::None => "none",
                LightFalloff::InverseDistance => "linear",
                LightFalloff::InverseDistanceSquared => "inverse_square",
            }
            .into()
        }),
        ies_path: (l.kind == LightKind::Photometric && !l.photometry_file.is_empty())
            .then(|| absolute(&l.photometry_file)),
        shadows: l.shadow != ShadowType::None,
        shadow_colour: l.stored.shadow_color.map(|c| c as f32),
        visibility: LightVisibility {
            camera: l.visible_to_camera,
            diffuse: l.affect_diffuse > 0.0,
            specular: l.affect_specular > 0.0,
            reflection: l.stored.visible_to_reflection,
            refraction: l.stored.visible_to_refraction,
        },
        light_group: (!l.lpe_label.is_empty()).then(|| l.lpe_label.clone()),
        links: l
            .linking
            .as_ref()
            .filter(|k| k.control)
            .map(|k| LightLinks {
                mode: match k.mode {
                    LinkMode::Include => "include",
                    LinkMode::Exclude => "exclude",
                }
                .into(),
                items: members(k.group),
            }),
        mesh: None,
        user_channels: user_values(scene, item.id),
    })
}

/// Row-major 3×4 from a frame: right, up and back (−forward) as the
/// columns, so the thing looks down its own −Z.
pub fn frame_rows(position: DVec3, right: DVec3, up: DVec3, forward: DVec3) -> [f32; 12] {
    let back = -forward;
    let cols = [right, up, back, position];
    let mut out = [0f32; 12];
    for r in 0..3 {
        for (c, col) in cols.iter().enumerate() {
            out[r * 4 + c] = col[r] as f32;
        }
    }
    out
}

/// `path` made absolute against the working folder, as snapshots send
/// file paths; unchanged when that fails.
pub fn absolute(path: &str) -> String {
    std::path::absolute(path).map_or_else(|_| path.to_owned(), |p| p.to_string_lossy().into_owned())
}
