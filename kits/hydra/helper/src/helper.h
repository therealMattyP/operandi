// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// operandi-hydra: shared declarations. The helper renders USD stages with
// Hydra's Storm renderer, headless, and writes the picture to a file.
#pragma once

#include <pxr/base/gf/vec3d.h>
#include <pxr/base/gf/vec4f.h>
#include <pxr/pxr.h>
#include <pxr/usd/sdf/path.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usd/timeCode.h>

#include <pxr/base/gf/vec3f.h>
#include <pxr/base/tf/token.h>
#include <pxr/base/vt/value.h>
#include <pxr/imaging/hgi/hgi.h>

#include <functional>
#include <map>
#include <string>
#include <vector>

namespace operandi_hydra {

// A float RGBA picture, top row first, linear.
struct Picture {
    int width = 0;
    int height = 0;
    std::vector<float> rgba;
};

// plugins.cpp: point OpenUSD at its plugin descriptions (Storm, the image
// readers and writers, MaterialX's standard library). Call before anything
// else touches OpenUSD. `exe` is argv[0].
void setup_plugins(const std::string& exe);

// protocol_out.cpp: keep stdout for the protocol lines (std::cout) and
// send everything else a library prints there to stderr. Call first.
void protect_protocol_stdout();

// The folder the helper's kit is in (OPERANDI_KIT_DIR, else worked out
// from the helper's own path: <kit>/bin/<platform>/operandi-hydra).
std::string kit_dir(const std::string& exe);

// gpu.cpp: the platform's Hgi (Metal on the Mac; OpenGL elsewhere, with
// a headless context made current first). Null with `error` set when the
// graphics card or driver can't run Hydra.
pxr::HgiUniquePtr make_hgi(std::string* error);

// shadows.cpp: shadow maps for Storm's distant lights (OpenGL and Vulkan
// only; see storm.cpp).
struct ShadowOptions {
    bool enabled = false;
    // The sphere every shadow map covers (the stage's bounds).
    pxr::GfVec3d centre{0, 0, 0};
    double radius = 1.0;
    // Shadow map size in pixels, depth bias and edge blur.
    int resolution = 2048;
    double bias = -0.001;
    double blur = 0.0;
};
// Register Storm's shadow scene index (once; before the first engine).
void register_shadow_scene_index();
// What the next render's distant lights cast.
void set_shadow_options(const ShadowOptions& options);

struct RenderRequest {
    pxr::UsdStageRefPtr stage;
    // The camera prim to look through; empty frames the whole stage.
    pxr::SdfPath camera;
    int width = 640;
    int height = 480;
    pxr::UsdTimeCode time = pxr::UsdTimeCode::Default();
    // Behind everything (alpha 0 keeps the film transparent).
    pxr::GfVec4f clear{0, 0, 0, 0};
    // A light at the camera when the stage has none (for `usd` previews
    // only; a snapshot renders with exactly its own lights).
    bool camera_light_if_unlit = false;
    // The world dome seen directly by the camera.
    bool dome_visible = true;
    // Some light casts shadows; `shadows_beyond_distant` when one that
    // isn't a distant light does (Storm's shadow maps only take distant
    // lights).
    bool shadows = false;
    bool shadows_beyond_distant = false;
    int shadow_resolution = 2048;
    // The Hydra render delegate (renderer plugin id); Storm by default.
    pxr::TfToken plugin;
    // Render settings by key (the snapshot's render.renderer_settings),
    // converted to each setting's own type before they're set.
    std::map<std::string, pxr::VtValue> settings;
    // Settings of the helper's own, set even when the delegate doesn't
    // declare them.
    std::map<std::string, pxr::VtValue> own_settings;
    // Outputs besides `combined` (ORS output names: depth, normal, uv,
    // segment); those the delegate can't make are left out with a note.
    std::vector<std::string> outputs;
    // The Segment output's colour of each drawn prim (and its ancestors'
    // paths for instances), from the snapshot's meshes.
    std::map<pxr::SdfPath, pxr::GfVec3f> segment_colours;
    // Polled between passes; true stops with what is there.
    std::function<bool()> cancelled;
    // 0..1 as passes are drawn.
    std::function<void(float)> progress;
    // The colour picture so far, about every kPartialSeconds while a
    // progressive renderer (Arnold) refines; never for one that finishes
    // in a pass (Storm).
    std::function<void(const Picture&)> partial;
};

// Seconds between in-progress pictures (`partial:` lines).
constexpr double kPartialSeconds = 0.5;

// What a render made: `combined` and the other outputs asked for, by ORS
// output name.
struct RenderResult {
    Picture combined;
    std::map<std::string, Picture> outputs;
    std::vector<std::string> notes;
};

// storm.cpp: render `request` with its Hydra render delegate (Storm
// unless it names another). Returns false with `error` set when the
// delegate can't start or draws nothing.
bool render_with_hydra(const RenderRequest& request, RenderResult* out, std::string* error);

// delegates.cpp: the installed Hydra render delegates.
struct Delegate {
    pxr::TfToken plugin;      // HdStormRendererPlugin
    std::string name;         // storm: the renderer's name in the kit
    std::string label;        // Storm (Hydra)
};
std::vector<Delegate> installed_delegates();
// The delegate a renderer name stands for; Storm for "" (and for "storm").
// False when no installed delegate has that name.
bool delegate_named(const std::string& name, Delegate* out);
// `operandi-hydra list`: print the delegates, their settings and outputs
// as JSON (docs/guide/src/kits/renderers.md, "Listing renderers").
int list_delegates();

// live.cpp: `operandi-hydra live <session folder>`, a live session for one
// 3D view (docs/guide/src/kits/renderers.md, "Live sessions").
int run_live(const std::string& folder);

// image_out.cpp: write a picture. `.exr` keeps linear floats; `.png` is
// 8-bit sRGB.
bool write_picture(const Picture& picture, const std::string& path, std::string* error);

}  // namespace operandi_hydra
