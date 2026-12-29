//! Gradient ramps keep thin stripes and hard steps (AI skills testing,
//! materials list): 64 even samples blurred or missed them.
use operandi_core::gradient::{Curve, Key, KeyShape, RAMP_SAMPLES};
use operandi_core::shader_eval::ramp_at;

fn curve(keys: &[(f64, f64, KeyShape)]) -> Curve<f64> {
    Curve {
        keys: (keys.iter())
            .map(|&(at, out, shape)| Key { at, out, shape })
            .collect(),
    }
}

/// The curve as the renderer reads it.
fn rendered(c: &Curve<f64>, x: f64) -> f64 {
    let (lo, hi) = c.span().unwrap();
    let stops: Vec<[f64; 4]> = c
        .table(lo, hi, c.ramp_samples())
        .iter()
        .map(|v| [*v; 4])
        .collect();
    ramp_at(&stops, lo, hi, x)[0]
}

#[test]
fn a_plain_curve_keeps_its_samples() {
    use KeyShape::{Linear, Smooth};
    let c = curve(&[(0., 0., Smooth), (0.5, 1., Linear), (1., 0., Smooth)]);
    assert_eq!(c.ramp_samples(), RAMP_SAMPLES);
    let flat = curve(&[(0., 1., Smooth), (0.001, 1., Smooth), (1., 1., Smooth)]);
    assert_eq!(flat.ramp_samples(), RAMP_SAMPLES);
}

/// A dial's ticks: thirty, 0.4 % wide, all white in the middle.
#[test]
fn thin_ticks_all_show() {
    use KeyShape::Linear;
    let mut keys = vec![(0., 0., Linear)];
    let centres: Vec<f64> = (1..30).map(|k| k as f64 / 30.).collect();
    for c in &centres {
        keys.extend([
            (c - 0.0021, 0., Linear),
            (c - 0.002, 1., Linear),
            (c + 0.002, 1., Linear),
            (c + 0.0021, 0., Linear),
        ]);
    }
    keys.push((1., 0., Linear));
    let c = curve(&keys);
    for x in &centres {
        assert!(rendered(&c, *x) > 0.99, "tick at {x}: {}", rendered(&c, *x));
        assert!(rendered(&c, x + 0.004) < 0.01, "gap after {x}");
    }
}

#[test]
fn a_stepped_curve_changes_where_its_key_is() {
    use KeyShape::Stepped;
    let c = curve(&[(0., 0., Stepped), (0.51, 1., Stepped), (1., 1., Stepped)]);
    assert!(rendered(&c, 0.509) < 0.01);
    assert!(rendered(&c, 0.511) > 0.99);
}
