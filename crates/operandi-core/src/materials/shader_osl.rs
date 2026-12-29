//! The shader tree's folded value (`shader_eval::Expr`) as an OSL texture
//! shader, so renderers that take OSL (the Octane bridge kit, through its
//! scene snapshot) render Operandi's own procedural patterns, blends and
//! image layers with the same sums the viewport (`shader_wgsl`) and the
//! renderer (`Expr::eval_at`) do. Like `shader_wgsl`, this only writes the
//! one evaluated value out as code; it doesn't evaluate the tree again.
//!
//! The shader is `shader OperandiTexture(output color result)`, with one
//! `string imgN [[ widget = "filename" ]]` parameter per image it reads, so
//! the renderer shows the files as inputs. Numbers are written into the
//! code (a renderer compiles the shader once per change; Octane keeps it in
//! the node, so an ORBX needs no .osl file).
//!
//! Provisional: positions and normals are read in OSL's "world" space and
//! UVs from the global `u`, `v` (the renderer's first UV set); Cellular
//! patterns use a cell search of their own, close to the viewport's but not
//! bit-equal. Graph layers' node sums (`Expr::Func`) aren't written yet:
//! such a value gives `None`, and the caller keeps its constant or image.
use crate::shader_eval::{Expr, FaceKind, GeometryInput, ImageLookup, Mix};
use crate::shader_tree::Filtering;
use crate::texture_locator::{FalloffType, Tiling};
use std::collections::HashMap;
use std::fmt::Write as _;

/// The shared OSL functions (a port of pattern.wgsl and shader_wgsl's
/// helpers).
pub const PRELUDE: &str = include_str!("shader_osl_prelude.osl");

/// Past this many statements a value isn't written (a runaway tree would
/// make a shader too slow to compile).
const MAX_STATEMENTS: usize = 4000;

/// An OSL texture shader for one value.
#[derive(Clone, Debug, PartialEq)]
pub struct OslShader {
    /// The whole shader: the prelude and `shader OperandiTexture`.
    pub code: String,
    /// The image files it reads, in parameter order (`img0`, `img1`...).
    pub images: Vec<String>,
}

/// Whether `e` is worth a shader: it changes across a surface and isn't
/// just one image read through the mesh's UVs (the plain image path does
/// that as well and needs no compiling).
pub fn worth_a_shader(e: &Expr) -> bool {
    match e {
        Expr::Const(_) => false,
        Expr::ImageColor(l) => !matches!(
            &l.vector,
            Expr::MeshUv { repeat, rotation, .. } if *repeat == [1., 1.] && *rotation == 0.
        ),
        Expr::Nodes(n) => worth_a_shader(&n.lowered),
        _ => true,
    }
}

/// `e` as an OSL texture shader, or `None` when it can't be written (a
/// graph layer's node sum, an image without a file, too large). `image`
/// gives an image's file path.
pub fn translate(e: &Expr, image: &dyn Fn(u64) -> Option<String>) -> Option<OslShader> {
    let mut g = Gen {
        lines: Vec::new(),
        memo: HashMap::new(),
        images: Vec::new(),
        image,
        failed: false,
    };
    let out = g.emit(e);
    if g.failed || g.lines.len() > MAX_STATEMENTS {
        return None;
    }
    let mut code = String::from(PRELUDE);
    code.push_str("\nshader OperandiTexture(\n");
    for (i, path) in g.images.iter().enumerate() {
        let _ = writeln!(
            code,
            "  string img{i} = \"{}\" [[ string widget = \"filename\" ]],",
            escape(path)
        );
    }
    code.push_str("  output color result = 0)\n{\n");
    code.push_str("  point op_p = transform(\"world\", P);\n");
    code.push_str("  vector op_n = normalize(transform(\"world\", N));\n");
    for line in &g.lines {
        let _ = writeln!(code, "  {line}");
    }
    let _ = writeln!(code, "  result = color({out}[0], {out}[1], {out}[2]);\n}}");
    Some(OslShader {
        code,
        images: g.images,
    })
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A number as an OSL literal (non-finite numbers as 0).
fn num(x: f64) -> String {
    if !x.is_finite() {
        return "0.0".into();
    }
    let s = format!("{x:?}");
    if x < 0. { format!("({s})") } else { s }
}

fn vec3(a: f64, b: f64, c: f64) -> String {
    format!("vector({}, {}, {})", num(a), num(b), num(c))
}

struct Gen<'a> {
    lines: Vec<String>,
    /// Equal code shares one temporary (the fold clones the layer below
    /// into several places of a blend).
    memo: HashMap<String, String>,
    images: Vec<String>,
    image: &'a dyn Fn(u64) -> Option<String>,
    failed: bool,
}

const AXES: [usize; 3] = [0, 1, 2];

impl Gen<'_> {
    /// A `vector` temporary holding `code`.
    fn bind(&mut self, code: String) -> String {
        if let Some(t) = self.memo.get(&code) {
            return t.clone();
        }
        let name = format!("t{}", self.lines.len());
        self.lines.push(format!("vector {name} = {code};"));
        self.memo.insert(code, name.clone());
        name
    }
    /// A statement of its own (array declarations, out-parameters).
    fn stmt(&mut self, ty: &str, code: String) -> String {
        if let Some(t) = self.memo.get(&code) {
            return t.clone();
        }
        let name = format!("t{}", self.lines.len());
        self.lines.push(format!("{ty} {name}{code};"));
        self.memo.insert(code, name.clone());
        name
    }
    fn fail(&mut self) -> String {
        self.failed = true;
        "vector(0.0)".into()
    }
    /// The value of `e`, as the name of a `vector`.
    fn emit(&mut self, e: &Expr) -> String {
        if self.failed {
            return "vector(0.0)".into();
        }
        match e {
            Expr::Nodes(n) => self.emit(&n.lowered),
            Expr::Const(c) => self.bind(vec3(c[0], c[1], c[2])),
            Expr::ImageColor(l) => self.sample(l, false),
            Expr::ImageAlpha(l) => self.sample(l, true),
            Expr::Locator(_)
            | Expr::Planar { .. }
            | Expr::Wrap { .. }
            | Expr::Probe { .. }
            | Expr::Normal(_)
            | Expr::FaceWeight { .. }
            | Expr::Facing(..)
            | Expr::Falloff { .. }
            | Expr::MeshUv { .. }
            | Expr::Tile(..)
            | Expr::Inside(..) => self.emit_placement(e),
            Expr::Pattern(l) | Expr::CellRandom(l) => {
                let v = self.emit(&l.vector);
                let (mode, k) = l.pattern.packed(l.axis);
                let list: Vec<String> = k.iter().map(|x| num(f64::from(*x))).collect();
                let arr = self.stmt("float", format!("[12] = {{ {} }}", list.join(", ")));
                if matches!(e, Expr::Pattern(_)) {
                    self.bind(format!("vector(op_pat({mode}, {arr}, {v}))"))
                } else {
                    self.bind(format!("op_cell_random({mode}, {arr}, {v})"))
                }
            }
            Expr::BiasGain(a, bias, gain) => {
                let v = self.emit(a);
                self.bind(format!(
                    "vector(op_gain({}, op_bias({}, {v}[0])))",
                    num(*gain),
                    num(*bias)
                ))
            }
            Expr::HsvVary {
                color,
                random,
                amounts,
            } => {
                let c = self.emit(color);
                let r = self.emit(random);
                self.bind(format!(
                    "op_hsv_vary({c}, {r}, {})",
                    vec3(amounts[0], amounts[1], amounts[2])
                ))
            }
            Expr::Luma(a) => {
                let v = self.emit(a);
                self.bind(format!(
                    "vector(dot({v}, vector(0.2126, 0.7152, 0.0722)))"
                ))
            }
            Expr::Channel(a, k) => {
                let v = self.emit(a);
                self.bind(format!("vector({v}[{}])", (*k).min(2)))
            }
            Expr::Gamma(a, p) => {
                let v = self.emit(a);
                self.bind(format!("op_gamma({v}, {})", num(*p)))
            }
            Expr::Mix { mode, fac, a, b } => {
                let f = self.emit(fac);
                let x = self.emit(a);
                let y = self.emit(b);
                let m = mix_name(*mode);
                self.bind(format!("op_mix_{m}({x}, {y}, clamp({f}[0], 0.0, 1.0))"))
            }
            Expr::Geometry(GeometryInput::Incidence) => self.bind(
                "vector(degrees(acos(clamp(dot(normalize(N), -normalize(I)), -1.0, 1.0))))".into(),
            ),
            // As the viewport: no other view inputs or mesh attributes yet,
            // and nothing occludes (provisional).
            Expr::Geometry(_) | Expr::Attribute { .. } => self.bind("vector(0.0)".into()),
            Expr::Occlusion { .. } => self.bind("vector(1.0)".into()),
            Expr::LocatorIncidence(p) => self.bind(format!(
                "vector(degrees(acos(clamp(dot(op_normalize_or_keep(op_n), op_normalize_or_keep({} - op_p)), -1.0, 1.0))))",
                vec3(p[0], p[1], p[2])
            )),
            Expr::DistanceTo(p) => {
                self.bind(format!("vector(length(op_p - {}))", vec3(p[0], p[1], p[2])))
            }
            Expr::Hsv {
                of,
                hue_scale,
                hue_shift,
                saturation_scale,
            } => {
                let v = self.emit(of);
                self.bind(format!(
                    "op_hsv({v}, {}, {}, {})",
                    num(*hue_scale),
                    num(*hue_shift / 360.),
                    num(*saturation_scale)
                ))
            }
            Expr::Ramp {
                input,
                lo,
                hi,
                stops,
                alpha,
            } => {
                if stops.is_empty() {
                    return self.bind("vector(0.0)".into());
                }
                let x = self.emit(input);
                let rgb: Vec<String> = stops.iter().map(|s| vec3(s[0], s[1], s[2])).collect();
                let a: Vec<String> = stops.iter().map(|s| num(s[3])).collect();
                let n = stops.len();
                let rgb = self.stmt("vector", format!("[{n}] = {{ {} }}", rgb.join(", ")));
                let a = self.stmt("float", format!("[{n}] = {{ {} }}", a.join(", ")));
                self.bind(format!(
                    "op_ramp({x}[0], {}, {}, {rgb}, {a}, {})",
                    num(*lo),
                    num(*hi),
                    i32::from(*alpha)
                ))
            }
            Expr::Dots { of, field } => {
                let p = self.emit(of);
                let centres: Vec<String> = (field.points().iter())
                    .map(|c| vec3(c[0], c[1], c[2]))
                    .collect();
                let n = centres.len();
                let c = self.stmt("vector", format!("[{n}] = {{ {} }}", centres.join(", ")));
                self.bind(format!("op_dots({p}, {c}, {})", num(field.radius())))
            }
            Expr::Func(_) => self.fail(),
        }
    }
    /// Where a texture is looked up: positions, projections, tiling and
    /// what a face or falloff lets through.
    fn emit_placement(&mut self, e: &Expr) -> String {
        match e {
            Expr::Locator(m) => {
                let row = |k: usize| {
                    format!(
                        "dot({}, op_p) + {}",
                        vec3(m[k * 4], m[k * 4 + 1], m[k * 4 + 2]),
                        num(m[k * 4 + 3])
                    )
                };
                self.bind(format!("vector({}, {}, {})", row(0), row(1), row(2)))
            }
            Expr::Planar {
                of,
                axis,
                centre,
                repeat,
                mirror,
            } => {
                let l = self.emit(of);
                let (mut u, mut v) = match axis {
                    0 => (format!("-{l}[2]"), format!("{l}[1]")),
                    1 => (format!("{l}[0]"), format!("-{l}[2]")),
                    _ => (format!("{l}[0]"), format!("{l}[1]")),
                };
                if mirror & 1 != 0 {
                    u = format!("-({u})");
                }
                if mirror & 2 != 0 {
                    v = format!("-({v})");
                }
                let c = num(*centre);
                self.bind(format!(
                    "vector(({u} + {c}) * {}, ({v} + {c}) * {}, 0.0)",
                    num(repeat[0]),
                    num(repeat[1])
                ))
            }
            Expr::Wrap {
                of,
                axis,
                spherical,
                centre,
                repeat,
            } => {
                let l = self.emit(of);
                let a = usize::from((*axis).min(2));
                let (f, t, a) = (AXES[(a + 1) % 3], AXES[(a + 2) % 3], AXES[a]);
                let u0 = format!("atan2({l}[{t}], {l}[{f}]) / 6.283185307179586");
                let v0 = if *spherical {
                    format!("atan2({l}[{a}], hypot({l}[{f}], {l}[{t}])) / 3.141592653589793")
                } else {
                    format!("{l}[{a}]")
                };
                let c = num(*centre);
                self.bind(format!(
                    "vector(({u0} + {c}) * {}, ({v0} + {c}) * {}, 0.0)",
                    num(repeat[0]),
                    num(repeat[1])
                ))
            }
            Expr::Probe { of, axis, repeat } => {
                let l = self.emit(of);
                let a = usize::from((*axis).min(2));
                let (r, u, z) = (AXES[(a + 2) % 3], AXES[a], AXES[(a + 1) % 3]);
                let p = self.bind(format!("op_probe(vector({l}[{r}], {l}[{u}], {l}[{z}]))"));
                self.bind(format!(
                    "vector({p}[0] * {}, {p}[1] * {}, 0.0)",
                    num(repeat[0]),
                    num(repeat[1])
                ))
            }
            _ => self.emit_coverage(e),
        }
    }
    /// [`Self::emit_placement`] for normals, faces, falloffs, UVs and tiles.
    fn emit_coverage(&mut self, e: &Expr) -> String {
        match e {
            Expr::Normal(m) => {
                let row =
                    |k: usize| format!("dot({}, op_n)", vec3(m[k * 3], m[k * 3 + 1], m[k * 3 + 2]));
                self.bind(format!(
                    "op_normalize_or_keep(vector({}, {}, {}))",
                    row(0),
                    row(1),
                    row(2)
                ))
            }
            Expr::FaceWeight { normal, face, kind } => {
                let n = self.emit(normal);
                let code = match kind {
                    FaceKind::Signed => format!(
                        "vector(op_face_signed({n}, {}, {}))",
                        face % 3,
                        i32::from(*face < 3)
                    ),
                    FaceKind::Dominant => {
                        format!("vector(op_dominant({n}) == {face} ? 1.0 : 0.0)")
                    }
                    FaceKind::Power(k) => {
                        format!(
                            "vector(op_face_power({n}, {}, {}))",
                            (*face).min(2),
                            num(*k)
                        )
                    }
                };
                self.bind(code)
            }
            Expr::Facing(normal, axis) => {
                let n = self.emit(normal);
                let a = (*axis).min(2);
                self.bind(format!("vector({n}[{a}] > 0.0 ? 1.0 : 0.0)"))
            }
            Expr::Falloff { of, kind, amount } => {
                let l = self.emit(of);
                let d = self.bind(format!(
                    "vector(abs({l}[0] * {}), abs({l}[1] * {}), abs({l}[2] * {}))",
                    num(amount[0]),
                    num(amount[1]),
                    num(amount[2])
                ));
                let reach = match kind {
                    FalloffType::Cubic => format!("op_max3({d})"),
                    FalloffType::Spherical => format!("length({d})"),
                    FalloffType::LinearX => format!("{d}[0]"),
                    FalloffType::LinearY => format!("{d}[1]"),
                    FalloffType::LinearZ => format!("{d}[2]"),
                };
                self.bind(format!("vector(clamp(1.0 - {reach}, 0.0, 1.0))"))
            }
            Expr::MeshUv {
                repeat, rotation, ..
            } => {
                let (sin, cos) = if *rotation == 0. {
                    (0., 1.)
                } else {
                    rotation.to_radians().sin_cos()
                };
                self.bind(format!(
                    "op_uv(u, v, {}, {}, {}, {})",
                    num(repeat[0]),
                    num(repeat[1]),
                    num(sin),
                    num(cos)
                ))
            }
            Expr::Tile(a, tiling) => {
                let v = self.emit(a);
                let m = tiling.map(tiling_code);
                self.bind(format!(
                    "vector(op_tile({v}[0], {}), op_tile({v}[1], {}), {v}[2])",
                    m[0], m[1]
                ))
            }
            Expr::Inside(a, clip) => {
                let v = self.emit(a);
                let test = |k: usize| {
                    if clip[k] {
                        format!("({v}[{k}] >= 0.0 && {v}[{k}] <= 1.0)")
                    } else {
                        "1".to_string()
                    }
                };
                self.bind(format!("vector(({} && {}) ? 1.0 : 0.0)", test(0), test(1)))
            }
            _ => unreachable!("emit sends placements only"),
        }
    }
    /// An image's colour (or alpha, as a grey) at a lookup.
    fn sample(&mut self, l: &ImageLookup, alpha: bool) -> String {
        let Some(path) = (self.image)(l.image).filter(|p| !p.is_empty()) else {
            return self.fail();
        };
        let slot = match self.images.iter().position(|p| *p == path) {
            Some(i) => i,
            None => {
                self.images.push(path);
                self.images.len() - 1
            }
        };
        let interp = match l.filtering {
            Filtering::Nearest => "closest",
            Filtering::Bilinear => "linear",
            Filtering::Bicubic => "smartcubic",
        };
        let wrap = match l.extension {
            Tiling::Repeat => "periodic",
            Tiling::Mirror => "mirror",
            Tiling::Edge => "clamp",
            Tiling::Reset => "black",
        };
        let uv = self.emit(&l.vector);
        // OSL's t runs down the picture; Operandi's v runs up.
        let key = format!("img{slot}|{uv}|{wrap}|{interp}");
        let (c, a) = match self.memo.get(&key) {
            Some(c) => (c.clone(), format!("{c}a")),
            None => {
                let c = format!("t{}", self.lines.len());
                let a = format!("{c}a");
                self.lines.push(format!("float {a} = 1.0;"));
                self.lines.push(format!(
                    "color {c} = texture(img{slot}, {uv}[0], 1.0 - {uv}[1], \"wrap\", \"{wrap}\", \"interp\", \"{interp}\", \"alpha\", {a});"
                ));
                self.memo.insert(key, c.clone());
                (c, a)
            }
        };
        if alpha {
            self.bind(format!("vector({a})"))
        } else {
            self.bind(format!("vector({c}[0], {c}[1], {c}[2])"))
        }
    }
}

fn tiling_code(t: Tiling) -> u32 {
    match t {
        Tiling::Reset => 0,
        Tiling::Repeat => 1,
        Tiling::Mirror => 2,
        Tiling::Edge => 3,
    }
}

fn mix_name(m: Mix) -> &'static str {
    match m {
        Mix::Blend => "blend",
        Mix::Add => "add",
        Mix::Multiply => "multiply",
        Mix::Subtract => "subtract",
        Mix::Screen => "screen",
        Mix::Divide => "divide",
        Mix::Difference => "difference",
        Mix::Darken => "darken",
        Mix::Lighten => "lighten",
        Mix::Overlay => "overlay",
        Mix::Dodge => "dodge",
        Mix::Burn => "burn",
        Mix::SoftLight => "soft_light",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shader_eval::{ImageLookup, PatternLookup};

    fn checker() -> Expr {
        let pattern =
            crate::procedural::Procedural::new(crate::procedural::ProceduralKind::Checker).pattern;
        Expr::Pattern(Box::new(PatternLookup {
            pattern,
            axis: 1,
            vector: Expr::mesh_uv(None, [4., 4.], 0.),
        }))
    }

    #[test]
    fn a_pattern_blend_becomes_one_shader() {
        let e = Expr::mix(
            Mix::Blend,
            checker(),
            Expr::Const([1., 0., 0.]),
            Expr::Const([0., 0., 1.]),
        );
        assert!(worth_a_shader(&e));
        let s = translate(&e, &|_| None).unwrap();
        assert!(s.code.contains("shader OperandiTexture("));
        assert!(s.code.contains("op_pat("));
        assert!(s.code.contains("op_mix_blend("));
        assert!(s.code.contains("result = color("));
        assert!(s.images.is_empty());
        // Nothing of WGSL left over in the port.
        for wgsl in [
            "let ", "var ", "u32", "f32", "vec3<", "select(", "fn ", "switch",
        ] {
            assert!(!s.code.contains(wgsl), "{wgsl}");
        }
    }

    #[test]
    fn images_become_file_parameters_and_plain_images_need_no_shader() {
        let plain = Expr::ImageColor(Box::new(ImageLookup::uv(7, Filtering::Bilinear)));
        assert!(!worth_a_shader(&plain));
        assert!(!worth_a_shader(&Expr::Const([0.5; 3])));
        let e = Expr::mix(Mix::Multiply, checker(), plain.clone(), plain);
        let s = translate(&e, &|id| {
            (id == 7).then(|| "/tex/wood \"1\".png".to_string())
        })
        .unwrap();
        assert_eq!(s.images, ["/tex/wood \"1\".png"]);
        assert!(
            s.code.contains(
                r#"string img0 = "/tex/wood \"1\".png" [[ string widget = "filename" ]],"#
            )
        );
        // One lookup, shared by both inputs of the blend.
        assert_eq!(s.code.matches("texture(img0").count(), 1);
        // An image without a file can't be written.
        assert!(translate(&e, &|_| None).is_none());
    }

    #[test]
    fn a_graph_node_sum_is_not_written_yet() {
        let e = Expr::Func(Box::new(crate::shader_eval::FuncCall {
            func: crate::shader_func::Func::Math {
                op: crate::shader_func::MathOp::Add,
                clamp: false,
            },
            args: vec![checker(), checker()],
        }));
        assert!(translate(&e, &|_| None).is_none());
    }

    #[test]
    fn numbers_are_osl_literals() {
        assert_eq!(num(1.0), "1.0");
        assert_eq!(num(-0.5), "(-0.5)");
        assert_eq!(num(f64::NAN), "0.0");
        assert_eq!(vec3(0.25, -1., 2.), "vector(0.25, (-1.0), 2.0)");
    }
}
