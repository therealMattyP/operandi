//! `operandi.view.camera` (kit API 2): the active 3D view's eye, in the
//! shape `operandi.scene.snapshot` gives the render camera, so a bridge to
//! an outside renderer can follow the viewport while the user navigates
//! (the Octane Live Bridge's camera follows the view). It needs the window,
//! so the app answers it; a script outside the app gets "isn't a query".
use crate::command_handlers::Commands;
use crate::*;
use operandi_core::command_registry::{self as table, Area};
use serde_json::{Value, json};

pub(crate) const VIEW_CAMERA: &str = "operandi.view.camera";

/// The aspect a view of `rect` has; 16:9 before the first frame.
fn aspect_of(rect: Rect) -> f64 {
    if rect.is_positive() {
        f64::from(rect.width()) / f64::from(rect.height())
    } else {
        16.0 / 9.0
    }
}

/// The view's eye: frame rows (row 2 the view's back), the horizontal field
/// of view at the view's aspect, the projection (the fixed views Top, Front
/// ... are orthographic) with its picture width, the orbit distance as the
/// focus distance, and the view's aspect and size in points.
pub(crate) fn view_camera(camera: &Camera, rect: Rect) -> Value {
    let (eye, right, up, forward) = camera.basis();
    let back = -forward;
    let aspect = aspect_of(rect);
    // The view's scale is `height * lens / depth`: its half height spans
    // 1 / (2 lens) at unit depth.
    let lens = camera.lens.max(f64::MIN_POSITIVE);
    let half_h = 1.0 / (2.0 * lens);
    let ortho = camera.view != View::Perspective;
    let mut c = json!({
        "view": camera.view_label(),
        "through": camera.looks_through(),
        "world": [
            [right.x, right.y, right.z, 0.0],
            [up.x, up.y, up.z, 0.0],
            [back.x, back.y, back.z, 0.0],
            [eye.x, eye.y, eye.z, 1.0],
        ],
        "fov": (2.0 * (half_h * aspect).atan()).to_degrees(),
        "projection": if ortho { "orthographic" } else { "perspective" },
        "lens_shift": [0.0, 0.0],
        "focus_distance": camera.distance,
        "dof": false,
        "aperture_radius": 0.0,
        "aspect": aspect,
        "size": [rect.width().max(0.0), rect.height().max(0.0)],
    });
    if ortho && let Value::Object(o) = &mut c {
        // An orthographic view spans distance / lens from bottom to top.
        o.insert("ortho_width".into(), json!(camera.distance / lens * aspect));
    }
    c
}

impl Operandi {
    /// The answer to `line` when it is an app query a script may ask.
    pub(crate) fn app_query(&self, line: &str) -> Option<String> {
        let name = line.split_whitespace().next()?;
        if name.eq_ignore_ascii_case(crate::window_layout::tool_tab_order::COMMAND) {
            return self.tab_order_query(line.trim_start().get(name.len()..)?);
        }
        if name == crate::project_query::PROJECT_PATHS {
            return Some(self.project_paths_answer());
        }
        if name == crate::project_query::SCENE_FILE {
            return Some(self.scene_file_answer());
        }
        (name == VIEW_CAMERA).then(|| self.view_camera_answer().to_string())
    }

    /// The view's eye, with the id of the camera item it looks through
    /// (`camera`): Operandi moves that item only when a navigation ends, so
    /// a bridge takes the view's eye for it meanwhile.
    fn view_camera_answer(&self) -> Value {
        let mut v = view_camera(&self.camera, self.viewport_rect);
        if self.camera.looks_through()
            && let (Some(id), Value::Object(o)) = (self.through_camera(), &mut v)
        {
            o.insert("camera".into(), json!(id));
        }
        v
    }
}

/// Registers the command, so it is listed and typing it shows the answer.
pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            VIEW_CAMERA,
            Area::View,
            "Reads the active 3D view's eye as JSON, in the shape operandi.scene.snapshot gives the render camera (world rows, horizontal fov, projection, ortho_width), with the view's aspect: for a bridge whose renderer follows the viewport.",
        )
        .operandi()
        .query(),
        |a, _| a.status = view_camera(&a.camera, a.viewport_rect).to_string(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(w, h))
    }

    #[test]
    fn the_view_camera_sits_at_the_eye_and_looks_like_the_view() {
        let cam = Camera::default();
        let v = view_camera(&cam, rect(800., 400.));
        let (eye, _, _, forward) = cam.basis();
        let row = |i: usize| -> DVec3 {
            let r = &v["world"][i];
            DVec3::new(
                r[0].as_f64().unwrap(),
                r[1].as_f64().unwrap(),
                r[2].as_f64().unwrap(),
            )
        };
        assert!((row(3) - eye).length() < 1e-9);
        assert!(
            (row(2) + forward).length() < 1e-9,
            "row 2 is the view's back"
        );
        assert_eq!(v["projection"], "perspective");
        assert_eq!(v["aspect"], 2.0);
        // Half height 1/(2 lens) at unit depth, twice that across at 2:1.
        let half_w = (v["fov"].as_f64().unwrap() / 2.0).to_radians().tan();
        assert!((half_w - 2.0 / (2.0 * cam.lens)).abs() < 1e-9);
        assert_eq!(v["through"], false);
    }

    #[test]
    fn a_fixed_view_is_orthographic_with_its_width() {
        let cam = Camera {
            view: View::Front,
            ..Camera::default()
        };
        let v = view_camera(&cam, rect(600., 300.));
        assert_eq!(v["projection"], "orthographic");
        let width = v["ortho_width"].as_f64().unwrap();
        assert!((width - cam.distance / cam.lens * 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_script_in_the_app_asks_for_the_view() {
        let app = crate::tests::box_app();
        let text = app.app_query(VIEW_CAMERA).expect("the app answers it");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(v["world"].is_array());
        assert!(app.app_query("operandi.scene.snapshot").is_none());
    }
}
