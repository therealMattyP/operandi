//! `operandi --check-bundled-usd`: proves a packaged app's OpenUSD works
//! where it was installed (scripts/build-release.sh runs it on the Linux
//! AppImage before packing it). It writes a one-box scene to a USD file in
//! a scratch folder and reads it back, so the bridge library, OpenUSD, the
//! libraries they load and OpenUSD's plugin descriptions must all be found
//! from the app's own folders.
use glam::DVec3;
use operandi_core::interchange::ExportFormat;
use operandi_core::{Mesh, Result, Scene};

/// Polygons in the check's box.
const BOX_POLYGONS: usize = 6;

/// Writes and reads back a box; the text says which OpenUSD did it.
pub fn run() -> Result<String> {
    if !crate::available() {
        return Err("this build has no working OpenUSD (USD export isn't available)".into());
    }
    let mut scene = Scene::default();
    scene.items.clear();
    scene.new_mesh()?;
    let item = scene.items.last_mut().ok_or("no item was made")?;
    item.name = "Box".into();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1)?.into();

    let folder = std::env::temp_dir().join(format!("operandi-usd-check-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let result = round_trip(&scene, &folder);
    // The scratch folder goes whatever happened.
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn round_trip(scene: &Scene, folder: &std::path::Path) -> Result<String> {
    let path = folder.join("check.usda");
    crate::export(&path, scene, ExportFormat::Usda)?;
    let read = crate::import(&path, &Default::default())?;
    let polygons: usize = read.scene.items.iter().map(|i| i.mesh.faces.len()).sum();
    if polygons != BOX_POLYGONS {
        return Err(format!(
            "the box came back with {polygons} polygons, not {BOX_POLYGONS}"
        ));
    }
    Ok(format!(
        "OpenUSD {} wrote and read back a box\n",
        crate::usd_version().unwrap_or_default()
    ))
}

#[cfg(all(test, feature = "usd"))]
mod tests {
    #[test]
    fn the_packaged_check_passes_with_openusd() {
        let text = super::run().unwrap();
        assert!(text.contains("wrote and read back a box"), "{text}");
    }
}
