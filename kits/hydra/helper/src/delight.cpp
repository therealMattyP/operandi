// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// 3Delight 2.9.223's MaterialX surfaces, measured against Arnold and
// Cycles:
//  - Gloss reflects all the light it gets. `specular_weight` and
//    `specular_ior` do nothing (OpenPBR), but `specular_color` scales it:
//    so the share the surface should reflect, by angle, goes there.
//  - A metal is white whatever its colour. It becomes gloss of that
//    colour over nothing, which is what a metal is.
//  - A coat reflects everything too, and only `coat_weight` could scale
//    it: the coat's share goes there and its tint into what's under it.
//  - A normal map leans along each triangle's own edges, not its UVs. The
//    UVs' directions are sent along on the mesh.
//  - ND_viewdirection_vector3 is as long as the camera is far (4.9 at 5
//    units), where MaterialX and the other renderers make it 1.
#include "delight.h"

#include <pxr/base/gf/vec2f.h>
#include <pxr/base/gf/vec3f.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/base/vt/array.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usdGeom/primvarsAPI.h>
#include <pxr/usd/usdShade/materialBindingAPI.h>
#include <pxr/usd/usdShade/shader.h>

#include <cstdlib>
#include <map>
#include <optional>
#include <vector>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

// A colour or a number: a plain value, or the output it's wired to.
struct Value {
    bool colour = false;
    GfVec3f plain{0.0f};  // a number is in [0]
    UsdShadeConnectionSourceInfo wire;

    bool wired() const { return bool(wire); }
    bool is(float v) const {
        return !wired() && plain[0] == v && (!colour || (plain[1] == v && plain[2] == v));
    }
};

Value plain(float v) { return {false, GfVec3f(v), {}}; }
Value plain_colour(float v) { return {true, GfVec3f(v), {}}; }

// The names one surface node gives what's rewired here.
struct SurfaceNames {
    const char *id, *base, *metal, *specular, *ior, *coat, *coat_ior, *transmission, *subsurface;
    float roughness, coat_roughness;  // when not given
};
const SurfaceNames kSurfaces[] = {
    {"ND_open_pbr_surface_surfaceshader", "base_weight", "base_metalness", "specular_weight",
     "specular_ior", "coat_weight", "coat_ior", "transmission_weight", "subsurface_weight",
     0.3f, 0.0f},
    {"ND_standard_surface_surfaceshader", "base", "metalness", "specular", "specular_IOR", "coat",
     "coat_IOR", "transmission", "subsurface", 0.2f, 0.1f},
};
constexpr float kDefaultIor = 1.5f;

// The share of light a rough surface reflects, by the angle it's seen from
// and its roughness squared: the polynomials of MaterialX's
// mx_ggx_dir_albedo_analytic (Apache-2.0, Contributors to the MaterialX
// Project), a row for each power of the cosine and a column for each of the
// roughness squared.
using Polynomial = float[3][3];
const Polynomial kStraightOver = {
    {0.1003f, 9.748f, -8.245f}, {-0.6303f, -2.038f, 19.99f}, {29.34f, -26.44f, -5.448f}};
const Polynomial kStraightUnder = {
    {1.0f, 8.263f, -7.507f}, {-1.765f, 11.53f, 15.86f}, {28.96f, -36.11f, 33.37f}};
const Polynomial kGrazingOver = {
    {0.9345f, 2.229f, -0.7684f}, {-2.323f, -3.748f, 0.2913f}, {1.424f, 1.436f, 0.6286f}};
const Polynomial kGrazingUnder = {
    {1.0f, 15.94f, 41.26f}, {0.2281f, -55.83f, 300.2f}, {13.08f, 54.9f, -285.1f}};

class Rewirer {
public:
    explicit Rewirer(const UsdShadeShader& surface)
        : surface_(surface),
          stage_(surface.GetPrim().GetStage()),
          parent_(surface.GetPath().GetParentPath()) {}

    void gloss(const SurfaceNames& n) {
        const Value metal = read(n.metal, plain(0));
        const Value specular = read(n.specular, plain(1));
        const Value tint = read("specular_color", plain_colour(1));
        Value base = times(read("base_color", plain_colour(0.8f)), read(n.base, plain(1)));
        Value gloss = times(times(tint, reflected(read(n.ior, plain(kDefaultIor)),
                                                  read("specular_roughness", plain(n.roughness)))), specular);
        if (!metal.is(0)) {
            gloss = plus(times(gloss, rest(metal)), times(times(base, specular), metal));
            for (const char* part : {n.transmission, n.subsurface}) {
                const Value amount = read(part, plain(0));
                if (!amount.is(0)) write(part, times(amount, rest(metal)));
            }
            base = times(base, rest(metal));
        }
        const Value coat = read(n.coat, plain(0));
        if (!coat.is(0)) {
            const Value coat_tint = read("coat_color", plain_colour(1));
            if (!coat_tint.is(1)) {
                const Value through =
                    plus(times(plain_colour(1), rest(coat)), times(coat_tint, coat));
                base = times(base, through);
                gloss = times(gloss, through);
                write("coat_color", plain_colour(1));
            }
            const bool openpbr = std::string(n.coat) == "coat_weight";
            write(n.coat, times(coat, reflected(read(n.coat_ior, plain(openpbr ? 1.6f : 1.5f)),
                                              read("coat_roughness", plain(n.coat_roughness)))));
        }
        write(n.metal, plain(0));
        write(n.specular, plain(1));
        write("specular_color", gloss);
        write(n.base, plain(1));
        write("base_color", base);
    }

private:
    // --- the surface's inputs

    Value read(const std::string& name, Value fallback) {
        const UsdShadeInput input = surface_.GetInput(TfToken(name));
        if (!input) return fallback;
        const auto sources = input.GetConnectedSources();
        if (!sources.empty()) {
            fallback.wire = sources[0];
            return fallback;
        }
        VtValue v;
        if (!input.Get(&v)) return fallback;
        if (fallback.colour && v.IsHolding<GfVec3f>()) fallback.plain = v.UncheckedGet<GfVec3f>();
        else if (!fallback.colour && v.IsHolding<float>()) fallback.plain = GfVec3f(v.UncheckedGet<float>());
        // A colour written in another space is only right where a renderer
        // converts it, so it's read there instead of worked with here.
        const TfToken space = input.GetAttr().GetColorSpace();
        if (fallback.colour && !space.IsEmpty() && space != "lin_rec709") {
            UsdShadeShader constant = node("ND_constant_color3", true);
            UsdShadeInput value = constant.CreateInput(TfToken("value"), SdfValueTypeNames->Color3f);
            value.Set(fallback.plain);
            value.GetAttr().SetColorSpace(space);
            fallback.wire = out(constant);
        }
        return fallback;
    }

    void write(const std::string& name, const Value& v) {
        surface_.GetPrim().RemoveProperty(TfToken("inputs:" + name));
        set(surface_, name, v);
    }

    // --- nodes beside the surface

    UsdShadeShader node(const std::string& id, bool colour, bool vector = false) {
        SdfPath path;
        do {
            path = parent_.AppendChild(TfToken("delight_" + std::to_string(++count_)));
        } while (stage_->GetPrimAtPath(path));
        UsdShadeShader shader = UsdShadeShader::Define(stage_, path);
        shader.CreateIdAttr().Set(TfToken(id));
        shader.CreateOutput(TfToken("out"), vector   ? SdfValueTypeNames->Float3
                                            : colour ? SdfValueTypeNames->Color3f
                                                     : SdfValueTypeNames->Float);
        return shader;
    }
    static UsdShadeConnectionSourceInfo out(const UsdShadeShader& shader) {
        return UsdShadeConnectionSourceInfo(shader.GetOutput(TfToken("out")));
    }
    static void set(UsdShadeShader shader, const std::string& name, const Value& v) {
        UsdShadeInput input = shader.CreateInput(
            TfToken(name), v.colour ? SdfValueTypeNames->Color3f : SdfValueTypeNames->Float);
        if (v.wired()) input.ConnectToSource(v.wire);
        else if (v.colour) input.Set(v.plain);
        else input.Set(v.plain[0]);
    }
    // `a` and `b` through a two-input node; a colour goes first.
    Value both(const char* kind, const Value& a, const Value& b) {
        const std::string type = !a.colour ? "float" : b.colour ? "color3" : "color3FA";
        UsdShadeShader shader = node("ND_" + std::string(kind) + "_" + type, a.colour);
        set(shader, "in1", a);
        set(shader, "in2", b);
        return {a.colour, GfVec3f(0), out(shader)};
    }

    Value times(const Value& a, const Value& b) {
        if (b.colour && !a.colour) return times(b, a);
        if (b.is(1)) return a;
        if (a.is(1) && a.colour == b.colour) return b;
        if (!a.wired() && !b.wired()) return {a.colour, GfCompMult(a.plain, b.plain), {}};
        if (a.is(0) || b.is(0)) return {a.colour, GfVec3f(0), {}};
        return both("multiply", a, b);
    }
    Value plus(const Value& a, const Value& b) {
        if (b.is(0)) return a;
        if (a.is(0) && a.colour == b.colour) return b;
        if (!a.wired() && !b.wired()) return {a.colour, a.plain + b.plain, {}};
        return both("add", a, b);
    }
    // 1 - v
    Value rest(const Value& v) {
        if (!v.wired()) return plain(1 - v.plain[0]);
        return both("subtract", plain(1), v);
    }

    // The share a surface of index `ior` reflects where it's seen from, as
    // 3Delight has no angle of its own to give.
    Value reflected(const Value& ior, const Value& roughness) {
        Value straight;
        if (ior.wired()) {
            const Value ratio = both("divide", both("subtract", ior, plain(1)), both("add", ior, plain(1)));
            straight = both("multiply", ratio, ratio);
        } else {
            const float r = (ior.plain[0] - 1) / (ior.plain[0] + 1);
            straight = plain(r * r);
        }
        if (straight.is(0)) return straight;
        const Value rough = times(roughness, roughness);
        return plus(times(share(kStraightOver, kStraightUnder, rough), straight),
                    share(kGrazingOver, kGrazingUnder, rough));
    }

    Value share(const Polynomial& over, const Polynomial& under, const Value& rough) {
        return within_one(both("divide", at(over, rough), at(under, rough)));
    }

    Value at(const Polynomial& p, const Value& rough) {
        const auto power = [&](int row) {
            const float* c = p[row];
            return plus(times(plus(times(plain(c[2]), rough), plain(c[1])), rough), plain(c[0]));
        };
        return plus(times(plus(times(facing(), power(2)), power(1)), facing()), power(0));
    }

    Value within_one(const Value& v) {
        UsdShadeShader clamp = node("ND_clamp_float", false);
        set(clamp, "in", v);
        return {false, GfVec3f(0), out(clamp)};
    }

    // |normal . view|: 1 seen straight on, 0 at the outline.
    Value facing() {
        if (facing_) return *facing_;
        auto direction = [&](const char* id) {
            UsdShadeShader shader = node(id, false, true);
            shader.CreateInput(TfToken("space"), SdfValueTypeNames->String).Set(std::string("world"));
            return out(shader);
        };
        // A bumped or normal-mapped surface turns with its map.
        UsdShadeConnectionSourceInfo normal;
        for (const char* name : {"geometry_normal", "normal"}) {
            const UsdShadeInput input = surface_.GetInput(TfToken(name));
            if (!input) continue;
            const auto sources = input.GetConnectedSources();
            if (!sources.empty()) normal = sources[0];
        }
        if (!normal) normal = direction("ND_normal_vector3");
        UsdShadeShader dot = node("ND_dotproduct_vector3", false);
        dot.CreateInput(TfToken("in1"), SdfValueTypeNames->Float3).ConnectToSource(normal);
        dot.CreateInput(TfToken("in2"), SdfValueTypeNames->Float3)
            .ConnectToSource(direction("ND_viewdirection_vector3"));
        UsdShadeShader size = node("ND_absval_float", false);
        size.CreateInput(TfToken("in"), SdfValueTypeNames->Float).ConnectToSource(out(dot));
        facing_ = within_one({false, GfVec3f(0), out(size)});
        return *facing_;
    }

    UsdShadeShader surface_;
    UsdStageRefPtr stage_;
    SdfPath parent_;
    int count_ = 0;
    std::optional<Value> facing_;
};

// The UV primvar the picture behind `shader` is laid out by.
std::string uvs_behind(const UsdShadeShader& shader, int depth = 0) {
    if (!shader || depth > 32) return "";
    TfToken id;
    shader.GetIdAttr().Get(&id);
    if (TfStringStartsWith(id.GetString(), "ND_texcoord")) return "st";
    if (id == "ND_geompropvalue_vector2") {
        std::string name;
        if (const UsdShadeInput in = shader.GetInput(TfToken("geomprop"))) in.Get(&name);
        return name;
    }
    for (const UsdShadeInput& input : shader.GetInputs()) {
        for (const UsdShadeConnectionSourceInfo& from : input.GetConnectedSources()) {
            const std::string found = uvs_behind(UsdShadeShader(from.source.GetPrim()), depth + 1);
            if (!found.empty()) return found;
        }
    }
    // A picture with no coordinates wired reads the first set.
    return TfStringStartsWith(id.GetString(), "ND_image_") ||
                   TfStringStartsWith(id.GetString(), "ND_tiledimage_")
               ? "st"
               : "";
}

std::string frame_primvar(const std::string& uv, const char* port) { return uv + "_" + port; }

constexpr const char* kFrame[] = {"tangent", "bitangent"};

// Makes `view`, a direction to the viewer, one unit long: it becomes the
// node that does so, reading a new one beside it, and what read it still does.
void one_unit_long(UsdShadeShader view) {
    const TfToken space("space");
    UsdShadeShader raw = UsdShadeShader::Define(
        view.GetPrim().GetStage(),
        view.GetPath().GetParentPath().AppendChild(
            TfToken(view.GetPrim().GetName().GetString() + "_raw")));
    raw.CreateIdAttr().Set(TfToken("ND_viewdirection_vector3"));
    if (const UsdShadeInput asked = view.GetInput(space)) {
        std::string name;
        if (asked.Get(&name)) raw.CreateInput(space, SdfValueTypeNames->String).Set(name);
        view.GetPrim().RemoveProperty(asked.GetFullName());
    }
    view.GetIdAttr().Set(TfToken("ND_normalize_vector3"));
    view.CreateInput(TfToken("in"), SdfValueTypeNames->Float3)
        .ConnectToSource(raw.CreateOutput(TfToken("out"), SdfValueTypeNames->Float3));
}

}  // namespace

bool delight_workarounds(const std::string& renderer) {
    const char* wanted = std::getenv("OPERANDI_3DELIGHT_WORKAROUNDS");
    if (wanted && *wanted) return std::string(wanted) != "0";
    return renderer == "nsi";
}

std::set<std::string> delight_material(const UsdShadeMaterial& material) {
    // Listed first: rewiring adds prims.
    std::vector<UsdShadeShader> shaders;
    for (const UsdPrim& prim : UsdPrimRange(material.GetPrim())) {
        if (UsdShadeShader shader{prim}) shaders.push_back(shader);
    }
    std::set<std::string> uvs;
    for (const UsdShadeShader& shader : shaders) {
        TfToken id;
        shader.GetIdAttr().Get(&id);
        for (const SurfaceNames& names : kSurfaces) {
            if (id == names.id) Rewirer(shader).gloss(names);
        }
        if (!TfStringStartsWith(id.GetString(), "ND_normalmap")) continue;
        if (shader.GetInput(TfToken("tangent")) || shader.GetInput(TfToken("bitangent"))) continue;
        const std::string uv = uvs_behind(shader);
        if (uv.empty()) continue;
        uvs.insert(uv);
        for (const char* port : kFrame) {
            const TfToken name(shader.GetPrim().GetName().GetString() + "_" + port);
            UsdShadeShader read = UsdShadeShader::Define(
                shader.GetPrim().GetStage(), shader.GetPath().GetParentPath().AppendChild(name));
            read.CreateIdAttr().Set(TfToken("ND_geompropvalue_vector3"));
            read.CreateInput(TfToken("geomprop"), SdfValueTypeNames->String).Set(frame_primvar(uv, port));
            UsdShadeShader(shader).CreateInput(TfToken(port), SdfValueTypeNames->Float3)
                .ConnectToSource(read.CreateOutput(TfToken("out"), SdfValueTypeNames->Float3));
        }
    }
    // Last, for the ones the gloss reads too.
    std::vector<UsdShadeShader> views;
    for (const UsdPrim& prim : UsdPrimRange(material.GetPrim())) {
        const UsdShadeShader shader{prim};
        TfToken id;
        if (shader && shader.GetIdAttr().Get(&id) && id == "ND_viewdirection_vector3") {
            views.push_back(shader);
        }
    }
    for (const UsdShadeShader& view : views) one_unit_long(view);
    return uvs;
}

void add_uv_frame(const UsdGeomMesh& mesh, const std::set<std::string>& uvs) {
    if (uvs.empty()) return;
    VtVec3fArray points, normals;
    VtIntArray corners, counts;
    mesh.GetPointsAttr().Get(&points);
    mesh.GetNormalsAttr().Get(&normals);
    mesh.GetFaceVertexIndicesAttr().Get(&corners);
    mesh.GetFaceVertexCountsAttr().Get(&counts);
    if (corners.size() != counts.size() * 3) return;  // triangles only
    UsdGeomPrimvarsAPI primvars(mesh);
    for (const std::string& uv : uvs) {
        VtVec2fArray at;
        const UsdGeomPrimvar source = primvars.GetPrimvar(TfToken(uv));
        if (!source || !source.ComputeFlattened(&at) || at.size() != corners.size()) continue;
        VtVec3fArray along(corners.size()), across(corners.size());
        for (size_t t = 0; t + 2 < corners.size(); t += 3) {
            const GfVec3d a(points[corners[t]]);
            const GfVec3d e1 = GfVec3d(points[corners[t + 1]]) - a, e2 = GfVec3d(points[corners[t + 2]]) - a;
            const GfVec2d d1(at[t + 1] - at[t]), d2(at[t + 2] - at[t]);
            // Mirrored UVs turn the first direction round; the second
            // follows from it and the normal.
            const double side = d1[0] * d2[1] - d1[1] * d2[0] < 0 ? -1 : 1;
            const GfVec3d u = (e1 * d2[1] - e2 * d1[1]) * side;
            const GfVec3d face = GfCross(e1, e2);
            for (size_t c = t; c < t + 3; ++c) {
                const GfVec3d n =
                    (normals.size() == corners.size() ? GfVec3d(normals[c]) : face).GetNormalized();
                const GfVec3d x = (u - n * GfDot(u, n)).GetNormalized();
                along[c] = GfVec3f(x);
                across[c] = GfVec3f(GfCross(n, x) * side);
            }
        }
        // Vectors, so they turn with the mesh.
        const VtVec3fArray* const values[] = {&along, &across};
        for (int k = 0; k < 2; ++k) {
            primvars
                .CreatePrimvar(TfToken(frame_primvar(uv, kFrame[k])), SdfValueTypeNames->Vector3fArray,
                               UsdGeomTokens->faceVarying)
                .Set(*values[k]);
        }
    }
}

void delight_stage(const UsdStageRefPtr& stage) {
    std::vector<UsdShadeMaterial> materials;
    std::vector<UsdGeomMesh> meshes;
    for (const UsdPrim& prim : stage->Traverse()) {
        if (UsdShadeMaterial material{prim}) materials.push_back(material);
        if (UsdGeomMesh mesh{prim}) meshes.push_back(mesh);
    }
    std::map<SdfPath, std::set<std::string>> uvs;
    for (const UsdShadeMaterial& m : materials) uvs[m.GetPath()] = delight_material(m);
    for (const UsdGeomMesh& mesh : meshes) {
        const UsdShadeMaterial worn = UsdShadeMaterialBindingAPI(mesh).ComputeBoundMaterial();
        if (worn) add_uv_frame(mesh, uvs[worn.GetPath()]);
    }
}

}  // namespace operandi_hydra
