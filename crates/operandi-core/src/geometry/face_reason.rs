//! Why `Mesh::validate` refused a polygon, in words a script's writer can
//! act on: which points the polygon has and what is wrong with them.
//! Validation itself keeps its short messages; the callers that take a
//! mesh from a script add this.
use crate::Mesh;
use glam::DVec3;

/// The most corners `Mesh::validate` takes on one polygon.
pub(crate) const MAX_CORNERS: usize = 4096;
/// Points listed in a message; a longer polygon's list is cut.
const LISTED_POINTS: usize = 8;

impl Mesh {
    /// `validate`, with a refused polygon's points and the reason added to
    /// the message.
    pub(crate) fn validate_explained(&self) -> crate::Result<()> {
        self.validate().map_err(|why| {
            self.refused_polygon(&why).map_or_else(
                || why.clone(),
                |face| format!("{why}: {}", self.polygon_problem(face)),
            )
        })
    }

    /// The polygon `validate`'s message `why` is about, if it names one.
    fn refused_polygon(&self, why: &str) -> Option<usize> {
        let number = why
            .strip_prefix("Degenerate face ")
            .or_else(|| why.strip_prefix("Invalid face "))?;
        number.parse().ok().filter(|&f| f < self.faces.len())
    }

    /// What is wrong with polygon `face`, and its points.
    fn polygon_problem(&self, face: usize) -> String {
        let corners = &self.faces[face].vertices;
        let shown = corners
            .iter()
            .take(LISTED_POINTS)
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let more = if corners.len() > LISTED_POINTS {
            ", ..."
        } else {
            ""
        };
        format!(
            "its points are [{shown}{more}] and {}",
            self.corner_problem(corners)
        )
    }

    fn corner_problem(&self, corners: &[u32]) -> String {
        if let Some(missing) = corners.iter().find(|&&v| v as usize >= self.vertices.len()) {
            return format!(
                "there is no point {missing} (the mesh has {}, numbered from 0)",
                self.vertices.len()
            );
        }
        if let Some((i, v)) = corners
            .iter()
            .enumerate()
            .find(|(i, v)| corners[..*i].contains(v))
        {
            return format!("point {v} is used again at corner {i}");
        }
        if corners.len() < 3 {
            return "a polygon needs at least 3".into();
        }
        if corners.len() > MAX_CORNERS {
            return format!("a polygon can have at most {MAX_CORNERS}");
        }
        let at = |v: u32| self.vertices[v as usize];
        for (i, &a) in corners.iter().enumerate() {
            if let Some(&b) = corners[i + 1..].iter().find(|&&b| at(b) == at(a)) {
                return format!("points {a} and {b} are at the same place, {}", place(at(a)));
            }
        }
        "they enclose no area (they are all in one line, or the outline cancels itself out)".into()
    }
}

fn place(p: DVec3) -> String {
    format!("({}, {}, {})", p.x, p.y, p.z)
}
