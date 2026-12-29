//! LightWave edge weights ("Set CC Sharpness" in Modeler) and Operandi's
//! edge weights.
//!
//! Storage, read from cubes saved by Modeler in LightWave 2025.0.5: an
//! LWO3 per-polygon weight map (`VMAD` `WGHT`) named "Edge Weight",
//! after a `VMPA` chunk {0, 6}. Each polygon that has the edge holds one
//! value, on the corner where the edge starts: the edge runs from that
//! corner to the polygon's next corner.
//!
//! Values, measured in Layout 2025.0.5 (Object Info `meshInfo` of the
//! frozen subpatch cube, compared with Operandi's Catmull-Clark surface):
//! LightWave's creases have the same shape as Operandi's at the sharpness
//! in [`TABLE`] (worst point gap 0.0002 on a 2-unit cube), 1.0 is fully
//! sharp, and values above 1.0 make no crease. Between table rows the
//! value is a straight-line step.

/// The map's name.
pub(crate) const MAP_NAME: &str = "Edge Weight";

/// Operandi's sharpness for an edge weight of 1 (`weight × 10`, the
/// sharpest it stores).
pub(crate) const OPERANDI_MAX_SHARPNESS: f64 = 10.0;

/// (LightWave value, Operandi sharpness), rising; measured on a cube at
/// level 8 against Layout's surface. Values held out of the table came
/// within 0.0015 of Layout's shape on a 2-unit cube. From about 0.96 up
/// the crease is all but fully sharp; the last row is LightWave's fully
/// sharp 1.0, stored as Operandi's sharpest.
const TABLE: &[(f64, f64)] = &[
    (0.0, 0.0),
    (0.02, 0.0961),
    (0.05, 0.1883),
    (0.1, 0.3121),
    (0.15, 0.4191),
    (0.2, 0.5165),
    (0.3, 0.6934),
    (0.4, 0.8538),
    (0.45, 0.9286),
    (0.5, 0.9999),
    (0.6, 1.5184),
    (0.7, 1.9436),
    (0.75, 2.4274),
    (0.8, 2.9093),
    (0.82, 3.1546),
    (0.85, 3.7415),
    (0.88, 4.5293),
    (0.9, 5.2142),
    (0.92, 6.1627),
    (0.94, 7.2669),
    (0.96, 7.9012),
    (1.0, OPERANDI_MAX_SHARPNESS),
];

/// `x` looked up in rising `rows`, by a straight-line step.
fn step(rows: &[(f64, f64)], x: f64) -> f64 {
    for pair in rows.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if x <= x1 {
            return y0 + (x - x0) / (x1 - x0) * (y1 - y0);
        }
    }
    rows.last().map_or(0.0, |r| r.1)
}

/// The Operandi edge weight for a LightWave value; `None` where LightWave
/// makes no crease (0 or less, above 1, not a number).
pub(crate) fn from_lightwave(value: f64) -> Option<f64> {
    if !(value > 0.0 && value <= 1.0) {
        return None;
    }
    Some(step(TABLE, value) / OPERANDI_MAX_SHARPNESS)
}

/// The LightWave value for an Operandi edge weight above 0 (at most 1).
pub(crate) fn to_lightwave(weight: f64) -> f64 {
    let sharpness = weight.clamp(0.0, 1.0) * OPERANDI_MAX_SHARPNESS;
    let rows: Vec<(f64, f64)> = TABLE.iter().map(|&(l, s)| (s, l)).collect();
    step(&rows, sharpness)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_rows_convert_both_ways() {
        for &(lw, sharpness) in TABLE.iter().skip(1) {
            let weight = from_lightwave(lw).unwrap();
            assert!((weight * OPERANDI_MAX_SHARPNESS - sharpness).abs() < 1e-12);
            assert!((to_lightwave(weight) - lw).abs() < 1e-12);
        }
    }

    #[test]
    fn values_without_a_crease_give_none() {
        for lw in [0.0, -0.5, 1.5, 2.0, f64::NAN] {
            assert_eq!(from_lightwave(lw), None, "{lw}");
        }
    }

    #[test]
    fn in_between_values_round_trip() {
        for i in 1..=100 {
            let lw = f64::from(i) / 100.0;
            let back = to_lightwave(from_lightwave(lw).unwrap());
            assert!((back - lw).abs() < 1e-9, "{lw} {back}");
        }
    }
}
