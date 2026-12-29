// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Render snapshot -> USD stage. Everything is authored to the USD and
// UsdLux specifications rather than to Storm's habits, so the same stage
// suits any Hydra renderer; what Storm itself can't show is the
// renderer's limit, not something to fake here (a note says so instead).
//
//   /World/Camera                the render camera
//   /World/Geometry/G<i>_<name>  one per snapshot mesh
//   /World/Lights/L<i>_<name>    one per light the stage can carry
//   /World/Environment           the world as a dome light
//   /World/Looks/M<i>_<name>     materials: OpenPBR as MaterialX nodes,
//                                with a UsdPreviewSurface beside it
//   /Prototypes/P<i>             (class) meshes that have copies
#include "stage.h"

#include "arnold.h"
#include "delight.h"
#include "helper.h"

#include <pxr/base/gf/rotation.h>
#include <pxr/base/tf/stringUtils.h>
#include <pxr/usd/sdf/layer.h>
#include <pxr/usd/sdf/types.h>
#include <pxr/usd/usd/references.h>
#include <pxr/usd/usdGeom/camera.h>
#include <pxr/usd/usdGeom/mesh.h>
#include <pxr/usd/usdGeom/metrics.h>
#include <pxr/usd/usdGeom/primvarsAPI.h>
#include <pxr/usd/usdGeom/scope.h>
#include <pxr/usd/usdGeom/xform.h>
#include <pxr/usd/usdLux/cylinderLight.h>
#include <pxr/usd/usdLux/diskLight.h>
#include <pxr/usd/usdLux/distantLight.h>
#include <pxr/usd/usdLux/domeLight.h>
#include <pxr/usd/usdLux/rectLight.h>
#include <pxr/usd/usdLux/shadowAPI.h>
#include <pxr/usd/usdLux/shapingAPI.h>
#include <pxr/usd/usdLux/sphereLight.h>
#include <pxr/usd/usdMtlx/materialXConfigAPI.h>
#include <pxr/usd/usdShade/material.h>
#include <pxr/usd/usdShade/materialBindingAPI.h>
#include <pxr/usd/usdShade/nodeGraph.h>
#include <pxr/usd/usdShade/shader.h>

#include <MaterialXCore/Generated.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <filesystem>
#include <functional>
#include <map>
#include <set>
#include <sstream>

PXR_NAMESPACE_USING_DIRECTIVE
namespace fs = std::filesystem;

namespace operandi_hydra {

size_t storm_picture_limit() {
    if (const char* v = std::getenv("OPERANDI_HYDRA_MATERIALX_IMAGES"); v && *v) {
        return *v == '0' ? 0 : BuildOptions::no_limit;
    }
    // Storm's own: up to four for a dome light and the light on every
    // object, and with shadows a fixed row of shadow maps
    // (HdStSimpleLightingShader::GetMaxShadows), used or not. Shadows can
    // come on in a live view with the materials as they are, so the row
    // always counts, but for Metal, where shadows are off.
    constexpr size_t dome = 4;
#ifdef __APPLE__
    return 64 - dome;
#else
    constexpr size_t shadow_maps = 16;
    return 32 - shadow_maps - dome;
#endif
}

namespace {

// "<prefix><index>_<name>", a valid prim name.
TfToken prim_name(const char* prefix, size_t index, const std::string& name) {
    std::string clean = TfMakeValidIdentifier(name.empty() ? "item" : name);
    if (clean.size() > 48) clean.resize(48);
    return TfToken(std::string(prefix) + std::to_string(index) + "_" + clean);
}

void set_transform(const UsdGeomXformable& x, const GfMatrix4d& m) {
    x.MakeMatrixXform().Set(m);
}

// ---------------------------------------------------------------- camera

void build_camera(const JsObject& json, BuiltScene* out) {
    const JsObject* render = object_at(json, "render");
    const JsObject* cam = object_at(json, "camera");
    const double pixel_aspect = render ? number_at(*render, "pixel_aspect", 1.0) : 1.0;
    const double aspect = double(out->width) * pixel_aspect / double(out->height);
    out->camera = SdfPath("/World/Camera");
    UsdGeomCamera camera = UsdGeomCamera::Define(out->stage, out->camera);
    if (!cam) {
        out->notes.push_back("The snapshot has no camera; the picture is framed from +Z");
        set_transform(camera, GfMatrix4d(1.0).SetTranslate(GfVec3d(0, 0, 5)));
        return;
    }
    set_transform(camera, transform_at(*cam, "transform"));
    std::string projection = string_at(*cam, "projection", "perspective");
    if (projection == "spherical" || projection == "cylindrical") {
        out->notes.push_back("Storm can't draw " + projection +
                             " (panorama) cameras; rendered as a perspective camera");
        projection = "perspective";
    }
    // Apertures and focal length are in tenths of a scene unit in USD; only
    // their ratio matters for a perspective camera.
    if (projection == "orthographic") {
        const double h = std::max(number_at(*cam, "ortho_height", 1.0), 1e-6) * 10.0;
        camera.CreateProjectionAttr().Set(UsdGeomTokens->orthographic);
        camera.CreateVerticalApertureAttr().Set(float(h));
        camera.CreateHorizontalApertureAttr().Set(float(h * aspect));
    } else {
        const double fov = std::clamp(number_at(*cam, "fov_degrees", 40.0), 0.01, 179.0);
        const double vertical = 24.0;
        camera.CreateProjectionAttr().Set(UsdGeomTokens->perspective);
        camera.CreateVerticalApertureAttr().Set(float(vertical));
        camera.CreateHorizontalApertureAttr().Set(float(vertical * aspect));
        camera.CreateFocalLengthAttr().Set(
            float(vertical * 0.5 / std::tan(fov * 0.5 * M_PI / 180.0)));
    }
    float vertical = 0, horizontal = 0;
    camera.GetVerticalApertureAttr().Get(&vertical);
    camera.GetHorizontalApertureAttr().Get(&horizontal);
    const std::vector<double> shift = numbers_at(*cam, "film_shift");
    if (shift.size() == 2) {
        camera.CreateHorizontalApertureOffsetAttr().Set(float(shift[0] * horizontal * 0.5));
        camera.CreateVerticalApertureOffsetAttr().Set(float(shift[1] * vertical * 0.5));
    }
    const std::vector<double> clip = numbers_at(*cam, "clip");
    if (clip.size() == 2 && clip[0] > 0 && clip[1] > clip[0]) {
        camera.CreateClippingRangeAttr().Set(GfVec2f(float(clip[0]), float(clip[1])));
    }
    if (const JsObject* dof = object_at(*cam, "dof")) {
        // Authored for renderers that do depth of field; Storm doesn't.
        camera.CreateFocusDistanceAttr().Set(float(number_at(*dof, "focus_distance", 1.0)));
        camera.CreateFStopAttr().Set(float(number_at(*dof, "f_stop", 0.0)));
        out->notes.push_back("Storm doesn't draw depth of field");
    }
}

// ---------------------------------------------------------------- lights

void build_lights(const JsObject& json, BuiltScene* out, std::set<size_t>* meshes_replaced) {
    const JsArray* lights = array_at(json, "lights");
    if (!lights) return;
    const SdfPath root("/World/Lights");
    UsdGeomScope::Define(out->stage, root);
    std::set<std::string> left_out_kinds;
    std::vector<std::string> mesh_lights, unshaped_falloff, linked;
    for (size_t i = 0; i < lights->size(); ++i) {
        if (!(*lights)[i].IsObject()) continue;
        const JsObject& l = (*lights)[i].GetJsObject();
        const std::string kind = string_at(l, "kind");
        const std::string name = string_at(l, "name", kind);
        const SdfPath path = root.AppendChild(prim_name("L", i, name));
        const GfVec3f colour = vec3_at(l, "colour", GfVec3f(1));
        const double intensity = number_at(l, "intensity", 1.0);
        UsdLuxLightAPI light;
        UsdGeomXformable xform;
        auto sphere = [&](double radius_of_point) {
            // UsdLux sphere: intensity is the radiance of its surface, so a
            // radiant intensity I (W/sr) over a sphere of radius r is
            // I / (π r²). A point light (r = 0) is a point treated as a
            // sphere of radius 1/√π, which makes intensity I itself.
            UsdLuxSphereLight s = UsdLuxSphereLight::Define(out->stage, path);
            double r = radius_of_point;
            if (r <= 0) {
                r = 1.0 / std::sqrt(M_PI);
                s.CreateTreatAsPointAttr().Set(true);
            }
            s.CreateRadiusAttr().Set(float(r));
            s.CreateIntensityAttr().Set(float(intensity / (M_PI * r * r)));
            light = UsdLuxLightAPI(s);
            xform = s;
            return s;
        };
        if (kind == "distant") {
            UsdLuxDistantLight d = UsdLuxDistantLight::Define(out->stage, path);
            // normalize: intensity is the irradiance it gives, as the
            // snapshot's W/m² (Cycles' sun strength) is.
            d.CreateNormalizeAttr().Set(true);
            d.CreateAngleAttr().Set(float(std::max(number_at(l, "angle_degrees", 0.0), 0.0)));
            d.CreateIntensityAttr().Set(float(intensity));
            light = UsdLuxLightAPI(d);
            xform = d;
        } else if (kind == "point") {
            sphere(number_at(l, "radius", 0.0));
        } else if (kind == "spot" || kind == "photometric") {
            UsdLuxSphereLight s = sphere(number_at(l, "radius", 0.0));
            UsdLuxShapingAPI shaping = UsdLuxShapingAPI::Apply(s.GetPrim());
            if (kind == "spot") {
                const double cone = std::clamp(number_at(l, "cone_degrees", 90.0), 0.0, 180.0);
                const double edge = std::max(number_at(l, "edge_degrees", 0.0), 0.0);
                shaping.CreateShapingConeAngleAttr().Set(float(cone * 0.5));
                shaping.CreateShapingConeSoftnessAttr().Set(
                    float(cone > 0 ? std::clamp(edge / (cone * 0.5), 0.0, 1.0) : 0.0));
            } else {
                // For renderers that read IES profiles; Storm doesn't.
                const std::string ies = string_at(l, "ies_path");
                if (!ies.empty()) shaping.CreateShapingIesFileAttr().Set(SdfAssetPath(ies));
                out->notes.push_back(name + ": Storm lights it as a point light, without "
                                            "its IES profile");
            }
        } else if (kind == "area") {
            const std::vector<double> size = numbers_at(l, "size");
            const double w = size.size() == 2 ? size[0] : 1.0;
            const double h = size.size() == 2 ? size[1] : 1.0;
            if (string_at(l, "shape") == "ellipse") {
                UsdLuxDiskLight d = UsdLuxDiskLight::Define(out->stage, path);
                d.CreateRadiusAttr().Set(float((w + h) * 0.25));
                if (std::abs(w - h) > 1e-6 * std::max(w, h)) {
                    out->notes.push_back(name + ": USD disk lights are round; the ellipse is "
                                                "drawn as a disk of the same mean size");
                }
                light = UsdLuxLightAPI(d);
                xform = d;
            } else {
                UsdLuxRectLight r = UsdLuxRectLight::Define(out->stage, path);
                r.CreateWidthAttr().Set(float(w));
                r.CreateHeightAttr().Set(float(h));
                light = UsdLuxLightAPI(r);
                xform = r;
            }
            light.CreateIntensityAttr().Set(float(intensity));
        } else if (kind == "cylinder") {
            UsdLuxCylinderLight c = UsdLuxCylinderLight::Define(out->stage, path);
            c.CreateLengthAttr().Set(float(number_at(l, "length", 1.0)));
            c.CreateRadiusAttr().Set(float(number_at(l, "radius", 0.5)));
            c.CreateIntensityAttr().Set(float(intensity));
            light = UsdLuxLightAPI(c);
            xform = c;
            // The light stands in for its glowing surface ("use the mesh or
            // the light, not both").
            if (has(l, "mesh")) meshes_replaced->insert(size_t(number_at(l, "mesh", -1)));
        } else if (kind == "mesh") {
            // Its surface glows through its material's emission instead.
            mesh_lights.push_back(name);
            continue;
        } else if (kind == "dome") {
            // Already in world.dome_radiance (the Environment dome).
            continue;
        } else {
            // portal (only guides Cycles' sampling) and kinds this helper
            // doesn't know.
            left_out_kinds.insert(kind);
            continue;
        }
        set_transform(xform, transform_at(l, "transform"));
        light.CreateColorAttr().Set(colour);
        if (!flag_at(l, "shadows", true)) {
            UsdLuxShadowAPI::Apply(light.GetPrim()).CreateShadowEnableAttr().Set(false);
        } else {
            out->casts_shadows = true;
            if (kind != "distant") out->shadows_beyond_distant = true;
        }
        const std::string falloff = string_at(l, "falloff", "inverse_square");
        if (falloff != "inverse_square") unshaped_falloff.push_back(name);
        if (has(l, "links")) linked.push_back(name);
    }
    if (!mesh_lights.empty()) {
        out->notes.push_back("Storm doesn't light the scene from glowing surfaces; these mesh "
                             "lights only glow: " + TfStringJoin(mesh_lights, ", "));
    }
    if (!left_out_kinds.empty()) {
        out->notes.push_back("Left out (no Storm equivalent): " +
                             TfStringJoin(std::vector<std::string>(left_out_kinds.begin(),
                                                                   left_out_kinds.end()),
                                          ", ") + " lights");
    }
    if (!unshaped_falloff.empty()) {
        out->notes.push_back("USD lights always fall off with the inverse square; "
                             "linear or no falloff isn't carried: " +
                             TfStringJoin(unshaped_falloff, ", "));
    }
    if (!linked.empty()) {
        out->notes.push_back("Light linking isn't carried to Storm yet: " +
                             TfStringJoin(linked, ", "));
    }
}

// ---------------------------------------------------------------- world

GfVec3f mix(const GfVec3f& a, const GfVec3f& b, double t) {
    return a + (b - a) * float(t);
}

// The world's colour at height s (the sine of the elevation), from the
// snapshot's layer formulas (ors.md, "world").
GfVec3f world_colour(const JsObject& world, double s) {
    GfVec3f sum = vec3_at(world, "dome_radiance", GfVec3f(0));
    const JsArray* layers = array_at(world, "layers");
    if (!layers) return sum;
    for (const JsValue& v : *layers) {
        if (!v.IsObject()) continue;
        const JsObject& layer = v.GetJsObject();
        std::vector<GfVec3f> c(4, GfVec3f(0));
        if (const JsArray* colours = array_at(layer, "colours")) {
            for (size_t i = 0; i < 4 && i < colours->size(); ++i) {
                if (!(*colours)[i].IsArray()) continue;
                const JsArray& rgb = (*colours)[i].GetJsArray();
                if (rgb.size() == 3) {
                    c[i] = GfVec3f(float(number(rgb[0])), float(number(rgb[1])),
                                   float(number(rgb[2])));
                }
            }
        }
        const GfVec3f &zenith = c[0], &sky = c[1], &ground = c[2], &nadir = c[3];
        const std::vector<double> exponents = numbers_at(layer, "exponents");
        const double sky_exp = exponents.size() == 2 ? exponents[0] : 1.0;
        const double ground_exp = exponents.size() == 2 ? exponents[1] : 1.0;
        const std::string kind = string_at(layer, "kind", "constant");
        GfVec3f colour;
        if (kind == "gradient2") {
            colour = mix(nadir, zenith, (1.0 + s) * 0.5);
        } else if (kind == "gradient4" || kind == "sky") {
            colour = s >= 0 ? mix(zenith, sky, std::pow(1.0 - s, sky_exp))
                            : mix(nadir, ground, std::pow(1.0 - std::abs(s), ground_exp));
        } else if (kind == "overcast") {
            colour = s >= 0 ? zenith * float((1.0 + 2.0 * s) / 3.0) : nadir;
        } else {
            colour = zenith;
        }
        sum += colour * float(number_at(layer, "intensity", 1.0) * number_at(layer, "opacity", 1.0));
    }
    return sum;
}

// A latitude-longitude picture of the world's colours, 64x32, in the kit
// cache (named by its contents, so a Render Range writes it once).
std::string bake_world(const JsObject& world, const std::string& cache_dir, std::string* error) {
    const int width = 64, height = 32;
    Picture picture;
    picture.width = width;
    picture.height = height;
    picture.rgba.resize(size_t(width) * height * 4);
    size_t hash = 0;
    for (int y = 0; y < height; ++y) {
        const double elevation = M_PI * 0.5 - M_PI * (y + 0.5) / height;
        const GfVec3f c = world_colour(world, std::sin(elevation));
        for (int x = 0; x < width; ++x) {
            float* p = &picture.rgba[(size_t(y) * width + x) * 4];
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
            p[3] = 1.0f;
        }
        hash = hash * 1000003u ^ std::hash<float>()(c[0]) ^ (std::hash<float>()(c[1]) << 1) ^
               (std::hash<float>()(c[2]) << 2);
    }
    fs::path dir = cache_dir.empty() ? fs::temp_directory_path() / "operandi-hydra" : fs::path(cache_dir);
    std::error_code ec;
    fs::create_directories(dir / "world", ec);
    std::ostringstream name;
    name << "world-" << std::hex << hash << ".exr";
    const fs::path file = dir / "world" / name.str();
    if (fs::is_regular_file(file)) return file.string();
    const fs::path partial = dir / "world" / (name.str() + ".part.exr");
    if (!write_picture(picture, partial.string(), error)) return "";
    fs::rename(partial, file, ec);
    if (ec) {
        *error = "Couldn't save the world picture in " + dir.string();
        return "";
    }
    return file.string();
}

void build_world(const JsObject& json, const BuildOptions& options, BuiltScene* out) {
    const JsObject* render = object_at(json, "render");
    const bool transparent = render && flag_at(*render, "transparent_film", false);
    const JsObject* world = object_at(json, "world");
    const JsArray* layers = world ? array_at(*world, "layers") : nullptr;
    const GfVec3f dome = world ? vec3_at(*world, "dome_radiance", GfVec3f(0)) : GfVec3f(0);
    out->clear = GfVec4f(0, 0, 0, transparent ? 0.0f : 1.0f);
    if (!world || ((!layers || layers->empty()) && dome == GfVec3f(0))) {
        out->dome_visible = false;
        return;
    }
    bool camera_sees = !transparent;
    std::string image;
    double image_intensity = 1.0;
    std::vector<double> to_image;
    bool sky = false, other_textures = false;
    for (const JsValue& v : layers ? *layers : JsArray()) {
        if (!v.IsObject()) continue;
        const JsObject& layer = v.GetJsObject();
        if (string_at(layer, "kind") == "sky") sky = true;
        if (const JsArray* seen = array_at(layer, "visibility"); seen && !seen->empty() &&
                                                                 (*seen)[0].IsBool()) {
            camera_sees = camera_sees && (*seen)[0].GetBool();
        }
        for (const JsValue& t : array_at(layer, "textures") ? *array_at(layer, "textures") : JsArray()) {
            if (!t.IsObject()) continue;
            const JsObject& tex = t.GetJsObject();
            const bool usable = string_at(tex, "kind") == "image" &&
                                string_at(tex, "projection", "latlong") == "latlong" &&
                                number_at(tex, "opacity", 1.0) >= 0.999 &&
                                string_at(tex, "blend", "blend") == "blend" &&
                                !flag_at(tex, "invert", false) && !string_at(tex, "image").empty();
            if (usable) {
                if (!image.empty()) other_textures = true;
                image = string_at(tex, "image");
                image_intensity = number_at(layer, "intensity", 1.0) * number_at(layer, "opacity", 1.0);
                to_image = numbers_at(tex, "to_image");
            } else {
                other_textures = true;
            }
        }
    }
    UsdLuxDomeLight light = UsdLuxDomeLight::Define(out->stage, SdfPath("/World/Environment"));
    // A DomeLight's picture has +Y at its top, as the snapshot's world.
    if (!image.empty()) {
        light.CreateTextureFileAttr().Set(SdfAssetPath(image));
        light.CreateTextureFormatAttr().Set(TfToken("latlong"));
        light.CreateIntensityAttr().Set(float(image_intensity));
        if (to_image.size() == 9) {
            // to_image takes world directions into the picture's frame; the
            // dome's transform takes its own frame into the world: the
            // inverse, which for a rotation is the transpose.
            const GfMatrix3d r(to_image[0], to_image[1], to_image[2], to_image[3], to_image[4],
                               to_image[5], to_image[6], to_image[7], to_image[8]);
            GfMatrix4d m(1.0);
            m.SetRotateOnly(r);  // row-vector: rows of r are the picture's axes in the world
            set_transform(light, m);
        }
        out->notes.push_back("Storm lights from the world's picture only; its colours, "
                             "gradients and dome lights under the picture are left out");
        if (other_textures) {
            out->notes.push_back("Only the top full-strength lat-long picture of the world is "
                                 "carried; other world texture layers are left out");
        }
    } else {
        std::string error;
        const std::string baked = bake_world(*world, options.cache_dir, &error);
        if (baked.empty()) {
            out->notes.push_back("The world was left out: " + error);
            light.GetPrim().SetActive(false);
        } else {
            light.CreateTextureFileAttr().Set(SdfAssetPath(baked));
            light.CreateTextureFormatAttr().Set(TfToken("latlong"));
            light.CreateIntensityAttr().Set(1.0f);
        }
        if (sky) {
            out->notes.push_back("The physical sky is drawn from its four-colour "
                                 "approximation (no sun disc)");
        }
        if (other_textures) out->notes.push_back("World texture layers aren't carried yet");
    }
    out->dome_visible = camera_sees;
}

// ---------------------------------------------------------------- materials

// The primvar a mesh's UV set is written as.
std::string primvar_for_uv(const std::string& uv) {
    return uv == "default" ? "st" : "uv_" + TfMakeValidIdentifier(uv);
}
// The primvar a mesh's corner attribute (a vertex map) is written as.
std::string primvar_for_attribute(const std::string& name) {
    return "attr_" + TfMakeValidIdentifier(name);
}

SdfValueTypeName mtlx_type(const std::string& type) {
    static const std::map<std::string, SdfValueTypeName> types = {
        {"float", SdfValueTypeNames->Float},     {"integer", SdfValueTypeNames->Int},
        {"boolean", SdfValueTypeNames->Bool},    {"color3", SdfValueTypeNames->Color3f},
        {"color4", SdfValueTypeNames->Color4f},  {"vector2", SdfValueTypeNames->Float2},
        {"vector3", SdfValueTypeNames->Float3},  {"vector4", SdfValueTypeNames->Float4},
        {"filename", SdfValueTypeNames->Asset},  {"string", SdfValueTypeNames->String},
        {"matrix33", SdfValueTypeNames->Matrix3d}, {"matrix44", SdfValueTypeNames->Matrix4d}};
    auto it = types.find(type);
    return it == types.end() ? SdfValueTypeNames->Token : it->second;
}

// MaterialX's text for a value ("1, 0.5, 0") as USD holds it; empty when
// it isn't one.
VtValue mtlx_value(const std::string& type, const std::string& text) {
    if (type == "filename") return VtValue(SdfAssetPath(text));
    if (type == "string") return VtValue(text);
    if (type == "boolean") return VtValue(TfStringTrim(text) == "true");
    if (type == "integer") return VtValue(int(TfStringToLong(TfStringTrim(text))));
    std::vector<double> n;
    for (const std::string& part : TfStringSplit(text, ",")) {
        n.push_back(TfStringToDouble(TfStringTrim(part)));
    }
    auto f = [&](size_t i) { return float(n[i]); };
    if (type == "float" && n.size() == 1) return VtValue(f(0));
    if (type == "vector2" && n.size() == 2) return VtValue(GfVec2f(f(0), f(1)));
    if ((type == "vector3" || type == "color3") && n.size() == 3) {
        return VtValue(GfVec3f(f(0), f(1), f(2)));
    }
    if ((type == "vector4" || type == "color4") && n.size() == 4) {
        return VtValue(GfVec4f(f(0), f(1), f(2), f(3)));
    }
    if (type == "matrix33" && n.size() == 9) {
        return VtValue(GfMatrix3d(n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8]));
    }
    if (type == "matrix44" && n.size() == 16) {
        return VtValue(GfMatrix4d(n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8], n[9],
                                  n[10], n[11], n[12], n[13], n[14], n[15]));
    }
    return VtValue();
}

// Writes a snapshot material's `network` (docs/guide/src/kits/ors.md) as
// UsdShade prims under a node graph at `root`.
struct NetworkWriter {
    UsdStageRefPtr stage;
    SdfPath root;
    // By "<graph>/<node>", "/<node>" outside every graph.
    std::map<std::string, UsdShadeShader> shaders;
    std::map<std::string, UsdShadeNodeGraph> graphs;
    size_t pictures = 0;

    bool write(const JsObject& json, std::string* why) {
        const JsArray* nodes = array_at(json, "nodes");
        if (!nodes) {
            *why = "its network has no nodes";
            return false;
        }
        UsdShadeNodeGraph::Define(stage, root);
        static const JsArray none;
        const JsArray* listed = array_at(json, "graphs");
        const JsArray& node_graphs = listed ? *listed : none;
        // Every prim and output first, then the inputs that wire them.
        for (const JsValue& v : node_graphs) {
            if (!v.IsObject()) continue;
            const JsObject& g = v.GetJsObject();
            const std::string name = string_at(g, "name");
            UsdShadeNodeGraph graph = UsdShadeNodeGraph::Define(stage, child(root, name));
            each(g, "outputs", [&](const JsObject& o) {
                graph.CreateOutput(TfToken(string_at(o, "name")), mtlx_type(string_at(o, "type")));
            });
            graphs[name] = graph;
        }
        for (const JsValue& v : *nodes) {
            if (!v.IsObject()) continue;
            const JsObject& n = v.GetJsObject();
            const std::string name = string_at(n, "name"), scope = string_at(n, "graph", "");
            SdfPath parent = root;
            if (!scope.empty()) {
                auto g = graphs.find(scope);
                if (g == graphs.end()) {
                    *why = "node " + name + " is in a missing node graph";
                    return false;
                }
                parent = g->second.GetPath();
            }
            UsdShadeShader shader = UsdShadeShader::Define(stage, child(parent, name));
            shader.CreateIdAttr().Set(TfToken(string_at(n, "id")));
            if (array_at(n, "outputs")) {
                each(n, "outputs", [&](const JsObject& o) {
                    shader.CreateOutput(TfToken(string_at(o, "name")),
                                        mtlx_type(string_at(o, "type")));
                });
            } else {
                shader.CreateOutput(TfToken("out"), mtlx_type(string_at(n, "type")));
            }
            shaders[scope + "/" + name] = shader;
        }
        for (const JsValue& v : *nodes) {
            if (!v.IsObject()) continue;
            const JsObject& n = v.GetJsObject();
            const std::string scope = string_at(n, "graph", "");
            UsdShadeShader shader = shaders[scope + "/" + string_at(n, "name")];
            const std::string id = string_at(n, "id");
            each(n, "inputs", [&](const JsObject& in) {
                const std::string name = string_at(in, "name"), type = string_at(in, "type");
                UsdShadeInput input = shader.CreateInput(TfToken(name), mtlx_type(type));
                // Mesh data goes by the primvar it was written as.
                if (name == "geomprop" && TfStringStartsWith(id, "ND_geompropvalue") &&
                    has(in, "value")) {
                    const std::string value = string_at(in, "value");
                    input.Set(TfStringEndsWith(id, "vector2") ? primvar_for_uv(value)
                                                              : primvar_for_attribute(value));
                    return;
                }
                set(input, in, scope);
            });
        }
        for (const JsValue& v : node_graphs) {
            if (!v.IsObject()) continue;
            const JsObject& g = v.GetJsObject();
            const std::string name = string_at(g, "name");
            UsdShadeNodeGraph graph = graphs[name];
            each(g, "inputs", [&](const JsObject& in) {
                UsdShadeInput input = graph.CreateInput(TfToken(string_at(in, "name")),
                                                        mtlx_type(string_at(in, "type")));
                set(input, in, "");
            });
            each(g, "outputs", [&](const JsObject& o) {
                const UsdShadeConnectionSourceInfo from = source(o, name);
                if (from) graph.GetOutput(TfToken(string_at(o, "name"))).ConnectToSource(from);
            });
        }
        return true;
    }

private:
    template <typename F>
    static void each(const JsObject& o, const char* key, F&& f) {
        const JsArray* list = array_at(o, key);
        if (!list) return;
        for (const JsValue& v : *list) {
            if (v.IsObject()) f(v.GetJsObject());
        }
    }

    // A free prim path for `name` under `parent`.
    SdfPath child(const SdfPath& parent, const std::string& name) const {
        const std::string clean = TfMakeValidIdentifier(name);
        SdfPath path = parent.AppendChild(TfToken(clean));
        for (int k = 1; stage->GetPrimAtPath(path); ++k) {
            path = parent.AppendChild(TfToken(clean + "_" + std::to_string(k)));
        }
        return path;
    }

    // What `in`, read in node graph `scope`, is wired to: another node's
    // output, a node graph's, or the graph's own input. Invalid for a
    // plain value.
    UsdShadeConnectionSourceInfo source(const JsObject& in, const std::string& scope) {
        const TfToken output(string_at(in, "output", "out"));
        if (has(in, "connect")) {
            auto it = shaders.find(scope + "/" + string_at(in, "connect"));
            if (it != shaders.end()) return UsdShadeConnectionSourceInfo(it->second.GetOutput(output));
        } else if (has(in, "graph")) {
            auto it = graphs.find(string_at(in, "graph"));
            if (it != graphs.end()) return UsdShadeConnectionSourceInfo(it->second.GetOutput(output));
        } else if (has(in, "interface")) {
            auto it = graphs.find(scope);
            if (it != graphs.end()) {
                return UsdShadeConnectionSourceInfo(
                    it->second.CreateInput(TfToken(string_at(in, "interface")),
                                           mtlx_type(string_at(in, "type"))));
            }
        }
        return UsdShadeConnectionSourceInfo();
    }

    void set(UsdShadeInput& input, const JsObject& in, const std::string& scope) {
        if (const UsdShadeConnectionSourceInfo from = source(in, scope)) {
            input.ConnectToSource(from);
        } else if (has(in, "value")) {
            const std::string type = string_at(in, "type"), text = string_at(in, "value");
            const VtValue value = mtlx_value(type, text);
            if (!value.IsEmpty()) input.Set(value);
            if (type == "filename" && !text.empty()) ++pictures;
        }
        const std::string space = string_at(in, "colorspace", "");
        if (!space.empty()) input.GetAttr().SetColorSpace(TfToken(space));
    }
};

// One material's networks: the MaterialX (OpenPBR) one and the
// UsdPreviewSurface one, built side by side from the flat form.
class MaterialBuilder {
public:
    MaterialBuilder(const UsdStageRefPtr& stage, const SdfPath& path, std::vector<std::string>* notes,
                    const std::string& name)
        : stage_(stage), path_(path), notes_(notes), name_(name) {
        material_ = UsdShadeMaterial::Define(stage, path);
        // Say which MaterialX the OpenPBR network is written in (OpenPBR is
        // new in 1.39). Renderers that bring their own MaterialX shaders
        // (3Delight) otherwise assume 1.38 and find no OpenPBR.
        UsdMtlxMaterialXConfigAPI::Apply(material_.GetPrim())
            .CreateConfigMtlxVersionAttr(VtValue(std::to_string(MATERIALX_MAJOR_VERSION) + "." +
                                                 std::to_string(MATERIALX_MINOR_VERSION)));
        openpbr_ = shader("OpenPBR", "ND_open_pbr_surface_surfaceshader");
        preview_ = shader("PreviewSurface", "UsdPreviewSurface");
        material_.CreateSurfaceOutput(TfToken("mtlx"))
            .ConnectToSource(openpbr_.CreateOutput(TfToken("out"), SdfValueTypeNames->Token));
        material_.CreateSurfaceOutput().ConnectToSource(
            preview_.CreateOutput(TfToken("surface"), SdfValueTypeNames->Token));
    }

    UsdShadeMaterial material() const { return material_; }

    // The whole material as MaterialX standard nodes (the snapshot's
    // `network`: nodes, node graphs and the surface node), in place of the
    // OpenPBR network built from the flat form. The UsdPreviewSurface twin
    // stays the flat form's. False with `why` set when it can't be read;
    // the flat network is then left as it was.
    bool network(const JsObject& json, std::string* why) {
        const SdfPath root = path_.AppendChild(TfToken("Network"));
        NetworkWriter w{stage_, root, {}, {}};
        if (!w.write(json, why)) {
            stage_->RemovePrim(root);
            return false;
        }
        const std::string terminal = string_at(json, "terminal");
        auto surface = w.shaders.find("/" + terminal);
        if (surface == w.shaders.end()) {
            *why = "its surface node is missing";
            stage_->RemovePrim(root);
            return false;
        }
        // Wires leave a node graph through its own output.
        UsdShadeNodeGraph graph(stage_->GetPrimAtPath(root));
        UsdShadeOutput out = graph.CreateOutput(TfToken("surface"), SdfValueTypeNames->Token);
        out.ConnectToSource(surface->second.CreateOutput(TfToken("out"), SdfValueTypeNames->Token));
        material_.CreateSurfaceOutput(TfToken("mtlx")).ConnectToSource(out);
        for (const SdfPath& p : flat_mtlx_) stage_->RemovePrim(p);
        flat_mtlx_.clear();
        pictures_ = w.pictures;
        return true;
    }

    // How many pictures the MaterialX network reads.
    size_t pictures() const { return pictures_; }

    // Leave the MaterialX network out of Storm's choice, so Storm draws
    // the UsdPreviewSurface twin (it prefers a material's MaterialX output;
    // storm_picture_limit says when that is needed).
    void prefer_preview_surface() {
        material_.GetPrim().RemoveProperty(TfToken("outputs:mtlx:surface"));
    }

    // OpenPBR parameter `param` (a colour or a float) from the flat
    // value `v`; `preview` names the UsdPreviewSurface input it also
    // feeds (empty for none), `preview_scale` multiplies it there.
    void param(const std::string& param, const JsValue& v, bool colour, const std::string& preview,
               double preview_scale = 1.0) {
        const SdfValueTypeName type = colour ? SdfValueTypeNames->Color3f : SdfValueTypeNames->Float;
        UsdShadeInput in = openpbr_.CreateInput(TfToken(param), type);
        UsdShadeInput prev;
        if (!preview.empty()) {
            prev = preview_.CreateInput(TfToken(preview), colour ? SdfValueTypeNames->Color3f
                                                                 : SdfValueTypeNames->Float);
        }
        if (v.IsObject()) {
            image(param, v.GetJsObject(), colour, in, prev, preview_scale);
            return;
        }
        if (colour && v.IsArray() && v.GetJsArray().size() == 3) {
            const JsArray& a = v.GetJsArray();
            const GfVec3f c(float(number(a[0])), float(number(a[1])), float(number(a[2])));
            in.Set(c);
            if (prev) prev.Set(c * float(preview_scale));
        } else if (!colour) {
            const float f = float(number(v));
            in.Set(f);
            if (prev) prev.Set(f * float(preview_scale));
        }
    }

    void openpbr_float(const std::string& param, float value) {
        openpbr_.CreateInput(TfToken(param), SdfValueTypeNames->Float).Set(value);
    }
    void openpbr_bool(const std::string& param, bool value) {
        openpbr_.CreateInput(TfToken(param), SdfValueTypeNames->Bool).Set(value);
    }
    void preview_float(const std::string& input, float value) {
        preview_.CreateInput(TfToken(input), SdfValueTypeNames->Float).Set(value);
    }
    void preview_colour(const std::string& input, const GfVec3f& value) {
        preview_.CreateInput(TfToken(input), SdfValueTypeNames->Color3f).Set(value);
    }

    // geometry_normal: a tangent-space normal map, read raw.
    void normal_map(const JsObject& read) {
        const std::string file = string_at(read, "image");
        if (file.empty()) return;
        ++pictures_;
        UsdShadeShader img = shader("normal_image", "ND_image_vector3");
        img.CreateInput(TfToken("file"), SdfValueTypeNames->Asset).Set(SdfAssetPath(file));
        connect_uv(img, read, "normal");
        UsdShadeShader map = shader("normal_map", "ND_normalmap_float");
        map.CreateInput(TfToken("in"), SdfValueTypeNames->Vector3f)
            .ConnectToSource(img.CreateOutput(TfToken("out"), SdfValueTypeNames->Vector3f));
        openpbr_.CreateInput(TfToken("geometry_normal"), SdfValueTypeNames->Vector3f)
            .ConnectToSource(map.CreateOutput(TfToken("out"), SdfValueTypeNames->Vector3f));
        UsdShadeShader tex = preview_texture("normal", read, "raw");
        tex.CreateInput(TfToken("scale"), SdfValueTypeNames->Float4).Set(GfVec4f(2, 2, 2, 1));
        tex.CreateInput(TfToken("bias"), SdfValueTypeNames->Float4).Set(GfVec4f(-1, -1, -1, 0));
        preview_.CreateInput(TfToken("normal"), SdfValueTypeNames->Normal3f)
            .ConnectToSource(tex.CreateOutput(TfToken("rgb"), SdfValueTypeNames->Float3));
    }

private:
    UsdShadeShader shader(const std::string& name, const char* id) {
        UsdShadeShader s = UsdShadeShader::Define(stage_, path_.AppendChild(TfToken(name)));
        s.CreateIdAttr().Set(TfToken(id));
        if (TfStringStartsWith(id, "ND_")) flat_mtlx_.push_back(s.GetPath());
        return s;
    }

    static TfToken mtlx_wrap(const std::string& wrap) {
        if (wrap == "mirror") return TfToken("mirror");
        if (wrap == "extend") return TfToken("clamp");
        if (wrap == "clip") return TfToken("constant");
        return TfToken("periodic");
    }
    static TfToken preview_wrap(const std::string& wrap) {
        if (wrap == "mirror") return TfToken("mirror");
        if (wrap == "extend") return TfToken("clamp");
        if (wrap == "clip") return TfToken("black");
        return TfToken("repeat");
    }

    // What an image read adds to its UVs after repeat and rotation.
    static GfVec2f offset_of(const JsObject& read) {
        const std::vector<double> o = numbers_at(read, "offset");
        return o.size() == 2 ? GfVec2f(float(o[0]), float(o[1])) : GfVec2f(0);
    }

    // Texture coordinates for an image node: the UV set, through
    // place2d for repeat and rotation.
    void connect_uv(UsdShadeShader& img, const JsObject& read, const std::string& tag) {
        const std::string uv = string_at(read, "uv", "");
        UsdShadeShader coords;
        if (uv.empty() || uv == "default") {
            coords = shader(tag + "_uv", "ND_texcoord_vector2");
        } else {
            coords = shader(tag + "_uv", "ND_geompropvalue_vector2");
            coords.CreateInput(TfToken("geomprop"), SdfValueTypeNames->String)
                .Set(primvar_for_uv(uv));
        }
        UsdShadeOutput uv_out = coords.CreateOutput(TfToken("out"), SdfValueTypeNames->Float2);
        const std::vector<double> t = numbers_at(read, "transform");
        const GfVec2f moved = offset_of(read);
        if (t.size() == 3 && (t[0] != 1 || t[1] != 1 || t[2] != 0 || moved != GfVec2f(0))) {
            UsdShadeShader place = shader(tag + "_place", "ND_place2d_vector2");
            place.CreateInput(TfToken("texcoord"), SdfValueTypeNames->Float2).ConnectToSource(uv_out);
            // place2d divides by scale: repeating twice is scale 0.5.
            place.CreateInput(TfToken("scale"), SdfValueTypeNames->Float2)
                .Set(GfVec2f(float(t[0] != 0 ? 1.0 / t[0] : 1.0), float(t[1] != 0 ? 1.0 / t[1] : 1.0)));
            place.CreateInput(TfToken("rotate"), SdfValueTypeNames->Float).Set(float(t[2]));
            // place2d takes its offset away.
            place.CreateInput(TfToken("offset"), SdfValueTypeNames->Float2).Set(-moved);
            uv_out = place.CreateOutput(TfToken("out"), SdfValueTypeNames->Float2);
        }
        img.CreateInput(TfToken("texcoord"), SdfValueTypeNames->Float2).ConnectToSource(uv_out);
        const TfToken wrap = mtlx_wrap(string_at(read, "wrap", "repeat"));
        img.CreateInput(TfToken("uaddressmode"), SdfValueTypeNames->String).Set(wrap.GetString());
        img.CreateInput(TfToken("vaddressmode"), SdfValueTypeNames->String).Set(wrap.GetString());
    }

    UsdShadeShader preview_texture(const std::string& tag, const JsObject& read,
                                   const std::string& space) {
        UsdShadeShader tex = shader(tag + "_texture", "UsdUVTexture");
        tex.CreateInput(TfToken("file"), SdfValueTypeNames->Asset)
            .Set(SdfAssetPath(string_at(read, "image")));
        tex.CreateInput(TfToken("sourceColorSpace"), SdfValueTypeNames->Token)
            .Set(TfToken(space == "srgb" ? "sRGB" : "raw"));
        const TfToken wrap = preview_wrap(string_at(read, "wrap", "repeat"));
        tex.CreateInput(TfToken("wrapS"), SdfValueTypeNames->Token).Set(wrap);
        tex.CreateInput(TfToken("wrapT"), SdfValueTypeNames->Token).Set(wrap);
        const std::string uv = string_at(read, "uv", "");
        UsdShadeShader reader = shader(tag + "_st", "UsdPrimvarReader_float2");
        reader.CreateInput(TfToken("varname"), SdfValueTypeNames->Token)
            .Set(TfToken(uv.empty() || uv == "default" ? "st" : primvar_for_uv(uv)));
        UsdShadeOutput st = reader.CreateOutput(TfToken("result"), SdfValueTypeNames->Float2);
        const std::vector<double> t = numbers_at(read, "transform");
        const GfVec2f moved = offset_of(read);
        if (t.size() == 3 && (t[0] != 1 || t[1] != 1 || t[2] != 0 || moved != GfVec2f(0))) {
            UsdShadeShader place = shader(tag + "_st_transform", "UsdTransform2d");
            place.CreateInput(TfToken("in"), SdfValueTypeNames->Float2).ConnectToSource(st);
            place.CreateInput(TfToken("scale"), SdfValueTypeNames->Float2)
                .Set(GfVec2f(float(t[0]), float(t[1])));
            place.CreateInput(TfToken("rotation"), SdfValueTypeNames->Float).Set(float(t[2]));
            place.CreateInput(TfToken("translation"), SdfValueTypeNames->Float2).Set(moved);
            st = place.CreateOutput(TfToken("result"), SdfValueTypeNames->Float2);
        }
        tex.CreateInput(TfToken("st"), SdfValueTypeNames->Float2).ConnectToSource(st);
        return tex;
    }

    // An image read feeding `in` (OpenPBR) and `prev` (preview surface).
    void image(const std::string& param, const JsObject& read, bool colour, UsdShadeInput& in,
               UsdShadeInput& prev, double preview_scale) {
        const std::string file = string_at(read, "image");
        if (file.empty()) return;
        ++pictures_;
        const std::string channel = string_at(read, "channel", colour ? "rgb" : "r");
        const std::string space = string_at(read, "colour_space", colour ? "srgb" : "raw");
        const double scale = number_at(read, "scale", 1.0);
        if (has(read, "under")) {
            notes_->push_back(name_ + ": the colour under its image (" + param +
                              ") isn't carried; the image is used alone");
        }
        // MaterialX: one image node, then the channel, then the scale.
        const bool wants_channel = channel != "rgb";
        UsdShadeShader img = shader(param + "_image", wants_channel ? "ND_image_color4"
                                                                     : (colour ? "ND_image_color3"
                                                                               : "ND_image_float"));
        UsdShadeInput file_in = img.CreateInput(TfToken("file"), SdfValueTypeNames->Asset);
        file_in.Set(SdfAssetPath(file));
        // MaterialX has no "raw" colour space: Storm's shader generator
        // fails on it ("Unsupported color space transform") and the whole
        // material draws black. Data maps (metalness, roughness...) are
        // read in the working space, which leaves them as they are.
        if (space == "srgb") {
            file_in.GetAttr().SetColorSpace(TfToken("srgb_texture"));
        } else if (space == "linear") {
            file_in.GetAttr().SetColorSpace(TfToken("lin_rec709"));
        }
        connect_uv(img, read, param);
        UsdShadeOutput value = img.CreateOutput(
            TfToken("out"), wants_channel ? SdfValueTypeNames->Color4f
                                          : (colour ? SdfValueTypeNames->Color3f : SdfValueTypeNames->Float));
        if (wants_channel) {
            int index = 0;
            if (channel == "alpha") index = 3;
            else if (channel == "g") index = 1;
            else if (channel == "b") index = 2;
            else if (channel == "luma") {
                notes_->push_back(name_ + ": " + param + " reads its image's red channel "
                                  "(luminance reads aren't carried yet)");
            }
            UsdShadeShader extract = shader(param + "_channel", "ND_extract_color4");
            extract.CreateInput(TfToken("in"), SdfValueTypeNames->Color4f).ConnectToSource(value);
            extract.CreateInput(TfToken("index"), SdfValueTypeNames->Int).Set(index);
            value = extract.CreateOutput(TfToken("out"), SdfValueTypeNames->Float);
            if (colour) {
                notes_->push_back(name_ + ": " + param + " takes one channel of its image as grey "
                                  "only in Cycles; here it is left at the image's colour");
            }
        }
        if (scale != 1.0 && !colour) {
            UsdShadeShader mul = shader(param + "_scale", "ND_multiply_float");
            mul.CreateInput(TfToken("in1"), SdfValueTypeNames->Float).ConnectToSource(value);
            mul.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).Set(float(scale));
            value = mul.CreateOutput(TfToken("out"), SdfValueTypeNames->Float);
        } else if (scale != 1.0 && colour && !wants_channel) {
            UsdShadeShader mul = shader(param + "_scale", "ND_multiply_color3FA");
            mul.CreateInput(TfToken("in1"), SdfValueTypeNames->Color3f).ConnectToSource(value);
            mul.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).Set(float(scale));
            value = mul.CreateOutput(TfToken("out"), SdfValueTypeNames->Color3f);
        }
        const bool invert = flag_at(read, "invert", false);
        if (invert && !colour) {
            UsdShadeShader flip = shader(param + "_invert", "ND_invert_float");
            flip.CreateInput(TfToken("in"), SdfValueTypeNames->Float).ConnectToSource(value);
            value = flip.CreateOutput(TfToken("out"), SdfValueTypeNames->Float);
        }
        if (!(colour && wants_channel)) in.ConnectToSource(value);

        // UsdPreviewSurface: UsdUVTexture with its own scale.
        if (!prev) return;
        UsdShadeShader tex = preview_texture(param, read, space);
        const float s = float(scale * preview_scale);
        if (invert) {
            // 1 − value, on whichever channel is read (alpha too).
            tex.CreateInput(TfToken("scale"), SdfValueTypeNames->Float4).Set(GfVec4f(-s, -s, -s, -s));
            tex.CreateInput(TfToken("bias"), SdfValueTypeNames->Float4).Set(GfVec4f(1));
        } else {
            tex.CreateInput(TfToken("scale"), SdfValueTypeNames->Float4).Set(GfVec4f(s, s, s, 1));
        }
        const char* out_name = colour ? "rgb" : "r";
        if (channel == "alpha") out_name = "a";
        else if (channel == "g" && !colour) out_name = "g";
        else if (channel == "b" && !colour) out_name = "b";
        prev.ConnectToSource(tex.CreateOutput(
            TfToken(out_name), colour ? SdfValueTypeNames->Float3 : SdfValueTypeNames->Float));
    }

    UsdStageRefPtr stage_;
    SdfPath path_;
    std::vector<std::string>* notes_;
    std::string name_;
    UsdShadeMaterial material_;
    UsdShadeShader openpbr_;
    UsdShadeShader preview_;
    size_t pictures_ = 0;
    // The flat form's MaterialX shaders, which `network` replaces.
    std::vector<SdfPath> flat_mtlx_;
};

std::vector<UsdShadeMaterial> build_materials(const JsObject& json, const BuildOptions& options,
                                             BuiltScene* out) {
    std::vector<UsdShadeMaterial> materials;
    const JsArray* list = array_at(json, "materials");
    if (!list) return materials;
    const SdfPath root("/World/Looks");
    UsdGeomScope::Define(out->stage, root);
    std::vector<std::string> transmissive, approximate, textured;
    for (size_t i = 0; i < list->size(); ++i) {
        const JsObject empty;
        const JsObject& m = (*list)[i].IsObject() ? (*list)[i].GetJsObject() : empty;
        const std::string name = string_at(m, "name", "Material");
        MaterialBuilder b(out->stage, root.AppendChild(prim_name("M", i, name)), &out->notes, name);
        const JsObject* p = object_at(m, "openpbr");
        const JsObject flat = p ? *p : JsObject();
        auto value = [&](const char* key) -> const JsValue* {
            auto it = flat.find(key);
            return it == flat.end() || it->second.IsNull() ? nullptr : &it->second;
        };
        // Colours and their preview-surface twins.
        const double base_weight = value("base_weight") && !value("base_weight")->IsObject()
                                       ? number(*value("base_weight"), 1.0)
                                       : 1.0;
        static const char* const colours[] = {"base_color",     "specular_color", "transmission_color",
                                              "coat_color",     "fuzz_color",     "emission_color",
                                              "subsurface_radius_scale"};
        static const char* const floats_[] = {
            "base_weight",          "base_metalness",
            "base_diffuse_roughness", "specular_weight",
            "specular_roughness",   "specular_roughness_anisotropy",
            "specular_ior",         "transmission_weight",
            "transmission_dispersion_scale", "transmission_dispersion_abbe_number",
            "subsurface_weight",    "subsurface_radius",
            "subsurface_scatter_anisotropy", "coat_weight",
            "coat_roughness",       "coat_ior",
            "fuzz_weight",          "fuzz_roughness",
            "thin_film_ior",        "geometry_opacity"};
        for (const char* key : colours) {
            const JsValue* v = value(key);
            if (!v) continue;
            std::string preview;
            double scale = 1.0;
            if (std::string(key) == "base_color") {
                preview = "diffuseColor";
                scale = base_weight;
            }
            b.param(key, *v, true, preview, scale);
        }
        for (const char* key : floats_) {
            const JsValue* v = value(key);
            if (!v) continue;
            std::string preview;
            const std::string k = key;
            if (k == "base_metalness") preview = "metallic";
            else if (k == "specular_roughness") preview = "roughness";
            else if (k == "specular_ior") preview = "ior";
            else if (k == "coat_weight") preview = "clearcoat";
            else if (k == "coat_roughness") preview = "clearcoatRoughness";
            else if (k == "geometry_opacity") preview = "opacity";
            b.param(key, *v, false, preview);
        }
        if (const JsValue* v = value("emission_strength")) {
            // OpenPBR's emission is luminance × colour, the same product the
            // snapshot's strength × colour gives (radiance per unit colour).
            b.param("emission_luminance", *v, false, "");
            const JsValue* c = value("emission_color");
            if (!v->IsObject() && (!c || !c->IsObject())) {
                GfVec3f colour(1);
                if (c && c->IsArray() && c->GetJsArray().size() == 3) {
                    const JsArray& a = c->GetJsArray();
                    colour = GfVec3f(float(number(a[0])), float(number(a[1])), float(number(a[2])));
                }
                b.preview_colour("emissiveColor", colour * float(number(*v)));
            }
        }
        if (const JsValue* v = value("thin_film_thickness"); v && !v->IsObject()) {
            const double nm = number(*v);
            if (nm > 0) {
                b.openpbr_float("thin_film_weight", 1.0f);
                // OpenPBR's thickness is in micrometres.
                b.openpbr_float("thin_film_thickness", float(nm / 1000.0));
            }
        }
        if (const JsValue* v = value("geometry_thin_walled"); v && v->IsBool()) {
            b.openpbr_bool("geometry_thin_walled", v->GetBool());
        }
        if (const JsValue* v = value("geometry_normal"); v && v->IsObject()) {
            b.normal_map(v->GetJsObject());
        }
        if (const JsValue* v = value("transmission_weight"); v && number(*v) > 0) {
            transmissive.push_back(name);
        }
        bool whole = false;
        if (const JsObject* network = object_at(m, "network")) {
            std::string why;
            whole = b.network(*network, &why);
            if (!whole) out->notes.push_back(name + ": drawn simplified, " + why);
        }
        if (!whole && flag_at(m, "approximate", false)) approximate.push_back(name);
        if (const JsArray* left_out = array_at(m, "network_notes"); left_out && whole) {
            std::vector<std::string> parts;
            for (const JsValue& v : *left_out) {
                if (v.IsString()) parts.push_back(v.GetString());
            }
            if (!parts.empty()) {
                out->notes.push_back(name + ": not carried over: " + TfStringJoin(parts, ", "));
            }
        }
        if (b.pictures() > options.picture_limit) {
            b.prefer_preview_surface();
            textured.push_back(name);
        }
        materials.push_back(b.material());
        if (options.for_arnold) arnold_material(b.material());
        out->uv_frames.push_back(options.for_3delight ? delight_material(b.material())
                                                      : std::set<std::string>());
    }
    if (!approximate.empty()) {
        out->notes.push_back("Materials drawn simplified (they have layers with no standard "
                             "MaterialX form yet): " +
                             TfStringJoin(approximate, ", "));
    }
    if (!textured.empty()) {
        out->notes.push_back("Materials with more image maps than Storm can draw here, drawn simplified: " +
                             TfStringJoin(textured, ", "));
    }
    if (!transmissive.empty()) {
        out->notes.push_back("Storm draws transmission (glass) only roughly: " +
                             TfStringJoin(transmissive, ", "));
    }
    return materials;
}

// ---------------------------------------------------------------- meshes

// Gives triangles whose UVs collapse to a point or a line (a mesh with no
// real UVs has them all at 0, 0) a sliver of UV area, a thousandth of the
// picture. Storm works out a MaterialX surface's tangent from how the UVs
// change across a triangle; with no change it divides by zero, and the
// whole surface draws black, whatever the picture.
void open_collapsed_uvs(VtVec2fArray* uvs) {
    for (size_t t = 0; t + 2 < uvs->size(); t += 3) {
        const GfVec2f a = (*uvs)[t], b = (*uvs)[t + 1], c = (*uvs)[t + 2];
        const GfVec2d u = GfVec2d(b) - GfVec2d(a), v = GfVec2d(c) - GfVec2d(a);
        const double size = std::max({1.0, std::abs(double(a[0])), std::abs(double(a[1]))});
        const double smallest = 1e-5 * size;
        if (std::abs(u[0] * v[1] - u[1] * v[0]) > smallest * smallest) continue;
        // The sign that can't cancel what little area there is.
        const float nudge = float(u[0] + v[1] < 0 ? -1e-3 * size : 1e-3 * size);
        (*uvs)[t + 1] = b + GfVec2f(nudge, 0);
        (*uvs)[t + 2] = c + GfVec2f(0, nudge);
    }
}

bool fill_mesh(const Snapshot& s, const JsObject& m, UsdGeomMesh mesh, std::string* error) {
    std::vector<float> positions;
    std::vector<uint32_t> triangles;
    auto it = m.find("positions");
    if (it == m.end() || !floats(s, it->second, "f32x3", 3, &positions, error)) return false;
    it = m.find("triangles");
    if (it == m.end() || !uints(s, it->second, "u32x3", 3, &triangles, error)) return false;
    const size_t points = positions.size() / 3;
    for (uint32_t index : triangles) {
        if (index >= points) {
            *error = "a triangle names a point past the end of its positions";
            return false;
        }
    }
    VtVec3fArray pts(points);
    std::memcpy(pts.data(), positions.data(), positions.size() * sizeof(float));
    VtIntArray indices(triangles.begin(), triangles.end());
    VtIntArray counts(triangles.size() / 3, 3);
    mesh.CreatePointsAttr().Set(pts);
    mesh.CreateFaceVertexIndicesAttr().Set(indices);
    mesh.CreateFaceVertexCountsAttr().Set(counts);
    // Already diced: subdivision and displacement are in the triangles.
    mesh.CreateSubdivisionSchemeAttr().Set(UsdGeomTokens->none);
    mesh.CreateOrientationAttr().Set(UsdGeomTokens->rightHanded);
    // Cycles renders both sides of every polygon.
    mesh.CreateDoubleSidedAttr().Set(true);
    GfRange3f extent;
    for (const GfVec3f& p : pts) extent.UnionWith(p);
    if (!pts.empty()) mesh.CreateExtentAttr().Set(VtVec3fArray{extent.GetMin(), extent.GetMax()});
    const size_t corners = triangles.size();
    it = m.find("corner_normals");
    if (it != m.end() && !it->second.IsNull()) {
        std::vector<float> n;
        if (!floats(s, it->second, "f32x3", 3, &n, error)) return false;
        if (n.size() == corners * 3) {
            VtVec3fArray normals(corners);
            std::memcpy(normals.data(), n.data(), n.size() * sizeof(float));
            mesh.CreateNormalsAttr().Set(normals);
            mesh.SetNormalsInterpolation(UsdGeomTokens->faceVarying);
        }
    }
    if (const JsObject* uvs = object_at(m, "uvs")) {
        UsdGeomPrimvarsAPI primvars(mesh);
        for (const auto& [name, descriptor] : *uvs) {
            std::vector<float> uv;
            if (!floats(s, descriptor, "f32x2", 2, &uv, error)) return false;
            if (uv.size() != corners * 2) continue;
            VtVec2fArray values(corners);
            std::memcpy(values.data(), uv.data(), uv.size() * sizeof(float));
            open_collapsed_uvs(&values);
            UsdGeomPrimvar pv = primvars.CreatePrimvar(
                TfToken(primvar_for_uv(name)), SdfValueTypeNames->TexCoord2fArray,
                UsdGeomTokens->faceVarying);
            pv.Set(values);
        }
    }
    if (const JsObject* attributes = object_at(m, "attributes")) {
        UsdGeomPrimvarsAPI primvars(mesh);
        for (const auto& [name, descriptor] : *attributes) {
            std::vector<float> rgba;
            if (!floats(s, descriptor, "f32x4", 4, &rgba, error)) return false;
            if (rgba.size() != corners * 4) continue;
            VtVec4fArray values(corners);
            std::memcpy(values.data(), rgba.data(), rgba.size() * sizeof(float));
            primvars
                .CreatePrimvar(TfToken(primvar_for_attribute(name)), SdfValueTypeNames->Color4fArray,
                               UsdGeomTokens->faceVarying)
                .Set(values);
        }
    }
    return true;
}

bool build_meshes(const Snapshot& s, const std::vector<UsdShadeMaterial>& materials,
                  const std::set<size_t>& replaced, BuiltScene* out, std::string* error) {
    const JsArray* meshes = array_at(s.json, "meshes");
    if (!meshes) return true;
    // Meshes with copies become a prototype that every copy (and the mesh
    // itself) instances.
    std::map<size_t, std::vector<std::pair<GfMatrix4d, std::string>>> copies;
    if (const JsArray* instances = array_at(s.json, "instances")) {
        for (const JsValue& v : *instances) {
            if (!v.IsObject()) continue;
            const JsObject& inst = v.GetJsObject();
            const double proto = number_at(inst, "prototype", -1);
            if (proto < 0 || proto >= double(meshes->size())) continue;
            auto it = inst.find("transforms");
            if (it == inst.end()) continue;
            std::vector<float> m;
            if (!floats(s, it->second, "f32x12", 12, &m, error)) return false;
            std::vector<std::string> names;
            if (const JsArray* n = array_at(inst, "names")) {
                for (const JsValue& name : *n) names.push_back(name.IsString() ? name.GetString() : "");
            }
            for (size_t c = 0; c * 12 < m.size(); ++c) {
                double d[12];
                for (int k = 0; k < 12; ++k) d[k] = m[c * 12 + k];
                copies[size_t(proto)].push_back(
                    {ors_matrix(d), c < names.size() ? names[c] : std::string()});
            }
        }
    }
    const SdfPath root("/World/Geometry");
    UsdGeomScope::Define(out->stage, root);
    std::vector<std::string> hidden;
    out->mesh_paths.assign(meshes->size(), SdfPath());
    out->mesh_instanced.assign(meshes->size(), false);
    for (size_t i = 0; i < meshes->size(); ++i) {
        if (replaced.count(i) || !(*meshes)[i].IsObject()) continue;
        const JsObject& m = (*meshes)[i].GetJsObject();
        const std::string name = string_at(m, "name", "Mesh");
        const SdfPath path = root.AppendChild(prim_name("G", i, name));
        const double material = number_at(m, "material", -1);
        const UsdShadeMaterial* bound =
            material >= 0 && material < double(materials.size()) ? &materials[size_t(material)] : nullptr;
        bool camera_visible = true;
        if (const JsObject* vis = object_at(m, "visibility")) {
            camera_visible = flag_at(*vis, "camera", true);
        }
        if (!camera_visible) hidden.push_back(name);
        const GfVec3f segment = vec3_at(m, "segment_color", GfVec3f(0.0f));
        auto copies_it = copies.find(i);
        out->mesh_paths[i] = path;
        out->mesh_instanced[i] = copies_it != copies.end();
        if (copies_it == copies.end()) {
            UsdGeomMesh mesh = UsdGeomMesh::Define(out->stage, path);
            if (!fill_mesh(s, m, mesh, error)) {
                *error = name + ": " + *error;
                return false;
            }
            if (bound) add_uv_frame(mesh, out->uv_frames[size_t(material)]);
            set_transform(mesh, transform_at(m, "transform"));
            if (bound) UsdShadeMaterialBindingAPI::Apply(mesh.GetPrim()).Bind(*bound);
            if (!camera_visible) mesh.MakeInvisible();
            out->segment_colours[path] = segment;
            continue;
        }
        // A class prim isn't drawn; its instances are.
        const SdfPath proto_path = SdfPath("/Prototypes").AppendChild(TfToken("P" + std::to_string(i)));
        UsdPrim proto = out->stage->CreateClassPrim(proto_path);
        UsdGeomMesh mesh = UsdGeomMesh::Define(out->stage, proto_path.AppendChild(TfToken("geo")));
        (void)proto;
        if (!fill_mesh(s, m, mesh, error)) {
            *error = name + ": " + *error;
            return false;
        }
        if (bound) add_uv_frame(mesh, out->uv_frames[size_t(material)]);
        if (bound) UsdShadeMaterialBindingAPI::Apply(mesh.GetPrim()).Bind(*bound);
        out->segment_colours[mesh.GetPath()] = segment;
        auto instance = [&](const SdfPath& at, const GfMatrix4d& transform) {
            out->segment_colours[at] = segment;
            UsdGeomXform x = UsdGeomXform::Define(out->stage, at);
            x.GetPrim().GetReferences().AddInternalReference(proto_path);
            x.GetPrim().SetInstanceable(true);
            set_transform(x, transform);
            if (!camera_visible) x.MakeInvisible();
        };
        instance(path, transform_at(m, "transform"));
        const auto& list = copies_it->second;
        for (size_t c = 0; c < list.size(); ++c) {
            instance(path.GetParentPath().AppendChild(prim_name(
                         (path.GetName() + "_copy").c_str(), c, list[c].second)),
                     list[c].first);
        }
    }
    if (!hidden.empty()) {
        out->notes.push_back("Storm can't hide a surface from the camera only; these are hidden "
                             "altogether: " + TfStringJoin(hidden, ", "));
    }
    return true;
}

}  // namespace

bool build_stage(const Snapshot& snapshot, const BuildOptions& options, BuiltScene* out,
                 std::string* error) {
    const JsObject& json = snapshot.json;
    const JsObject* render = object_at(json, "render");
    if (!render) {
        *error = "The snapshot has no render section";
        return false;
    }
    out->width = int(number_at(*render, "width", 0));
    out->height = int(number_at(*render, "height", 0));
    if (out->width <= 0 || out->height <= 0 || out->width > 32768 || out->height > 32768) {
        *error = "The snapshot's picture size isn't usable";
        return false;
    }
    // In memory only: nothing is saved unless the stage is dumped. A live
    // session keeps its stage and authors the new scene into it.
    if (options.reuse) {
        out->stage = options.reuse;
        out->stage->GetRootLayer()->Clear();
    } else {
        out->stage = UsdStage::CreateInMemory("operandi-snapshot.usda");
    }
    UsdGeomSetStageUpAxis(out->stage, UsdGeomTokens->y);
    UsdGeomSetStageMetersPerUnit(out->stage, 1.0);
    UsdGeomXform world = UsdGeomXform::Define(out->stage, SdfPath("/World"));
    out->stage->SetDefaultPrim(world.GetPrim());
    if (const JsArray* notes = array_at(json, "notes")) {
        (void)notes;  // Operandi shows its own snapshot notes.
    }
    build_camera(json, out);
    std::set<size_t> replaced;
    build_lights(json, out, &replaced);
    build_world(json, options, out);
    out->materials = build_materials(json, options, out);
    if (!build_meshes(snapshot, out->materials, replaced, out, error)) return false;
    const JsObject* cam = object_at(json, "camera");
    (void)cam;
    return true;
}

bool live_update_mesh(const Snapshot& update, const JsObject& m, size_t slot, BuiltScene* scene,
                      std::string* error) {
    if (slot >= scene->mesh_paths.size() || scene->mesh_paths[slot].IsEmpty() ||
        scene->mesh_instanced[slot]) {
        *error = "mesh " + std::to_string(slot) + " can't be edited alone";
        return false;
    }
    UsdGeomMesh mesh(scene->stage->GetPrimAtPath(scene->mesh_paths[slot]));
    if (!mesh) {
        *error = "mesh " + std::to_string(slot) + " isn't on the stage";
        return false;
    }
    // UVs and normals another version had are cleared first, so a mesh
    // that lost them doesn't keep stale ones.
    mesh.GetNormalsAttr().Clear();
    for (const UsdGeomPrimvar& pv : UsdGeomPrimvarsAPI(mesh).GetAuthoredPrimvars()) {
        UsdGeomPrimvarsAPI(mesh).RemovePrimvar(pv.GetPrimvarName());
    }
    if (!fill_mesh(update, m, mesh, error)) return false;
    set_transform(mesh, transform_at(m, "transform"));
    const double material = number_at(m, "material", -1);
    if (material >= 0 && material < double(scene->materials.size())) {
        add_uv_frame(mesh, scene->uv_frames[size_t(material)]);
        UsdShadeMaterialBindingAPI::Apply(mesh.GetPrim()).Bind(scene->materials[size_t(material)]);
    }
    bool camera_visible = true;
    if (const JsObject* vis = object_at(m, "visibility")) camera_visible = flag_at(*vis, "camera", true);
    if (camera_visible) {
        mesh.MakeVisible();
    } else {
        mesh.MakeInvisible();
    }
    return true;
}

bool live_set_transform(size_t slot, const GfMatrix4d& transform, BuiltScene* scene,
                        std::string* error) {
    if (slot >= scene->mesh_paths.size() || scene->mesh_paths[slot].IsEmpty()) {
        *error = "no mesh " + std::to_string(slot) + " to move";
        return false;
    }
    UsdGeomXformable x(scene->stage->GetPrimAtPath(scene->mesh_paths[slot]));
    if (!x) {
        *error = "mesh " + std::to_string(slot) + " isn't on the stage";
        return false;
    }
    set_transform(x, transform);
    return true;
}

void live_rebuild_lights(const JsObject& update, BuiltScene* scene) {
    scene->stage->RemovePrim(SdfPath("/World/Lights"));
    scene->casts_shadows = false;
    scene->shadows_beyond_distant = false;
    // A light standing in for a mesh changes the meshes too: Operandi
    // sends a whole scene for that, so nothing is replaced here.
    std::set<size_t> replaced;
    build_lights(update, scene, &replaced);
}

void live_rebuild_world(const JsObject& update, const BuildOptions& options, BuiltScene* scene) {
    scene->stage->RemovePrim(SdfPath("/World/Environment"));
    build_world(update, options, scene);
}

}  // namespace operandi_hydra
