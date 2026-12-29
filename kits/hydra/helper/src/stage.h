// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Turning a render snapshot into a USD stage in memory (never saved,
// unless asked to for debugging).
#pragma once

#include "ors.h"

#include <pxr/base/gf/vec3f.h>
#include <pxr/base/gf/vec4f.h>
#include <pxr/usd/sdf/path.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdShade/material.h>

#include <cstdint>
#include <map>
#include <set>
#include <string>
#include <vector>

namespace operandi_hydra {

// How many pictures a material may read and still be drawn by Storm through
// MaterialX; one with more is drawn through UsdPreviewSurface. OpenGL
// drivers let one shader read 32: with more it doesn't link and the object
// is black. With Metal, Storm loses pictures without a word from 64 on
// (measured on an M1 Max). Storm's own come off both.
// OPERANDI_HYDRA_MATERIALX_IMAGES=1 lifts the limit and 0 makes it none,
// to compare.
size_t storm_picture_limit();

struct BuildOptions {
    // Where baked helpers (the world's dome picture) may be written and
    // reused between renders: OPERANDI_KIT_CACHE.
    std::string cache_dir;
    // Live sessions: build into this stage (its root layer cleared first)
    // instead of a new one, so the Hydra engine drawing it keeps going.
    pxr::UsdStageRefPtr reuse;
    // Materials reading more pictures than this keep only their
    // UsdPreviewSurface network, a simplified one. Only for Storm
    // (storm_picture_limit); other delegates (3Delight) have no MaterialX
    // shader for UsdPreviewSurface's primvar reader, and take no_limit.
    static constexpr size_t no_limit = SIZE_MAX;
    size_t picture_limit = storm_picture_limit();
    // Work around 3Delight's faults (delight.h).
    bool for_3delight = false;
    // Make up for what Arnold reads differently (arnold.h).
    bool for_arnold = false;
};

struct BuiltScene {
    pxr::UsdStageRefPtr stage;
    pxr::SdfPath camera;
    int width = 0;
    int height = 0;
    // What's behind everything; alpha 0 for a transparent film.
    pxr::GfVec4f clear{0, 0, 0, 1};
    bool dome_visible = true;
    // Some light casts shadows (and one that isn't a distant light does).
    bool casts_shadows = false;
    bool shadows_beyond_distant = false;
    // Each mesh prim's Segment output colour (the snapshot's
    // segment_color), by the prim that draws it: a mesh, or a copy's
    // instance prim and the prototype's mesh.
    std::map<pxr::SdfPath, pxr::GfVec3f> segment_colours;
    // What the stage couldn't carry over, for `note:` lines.
    std::vector<std::string> notes;
    // Live sessions: per snapshot mesh, the prim drawing it (empty for one
    // a light stands in for) and whether it has copies (a prototype), and
    // the materials by snapshot index.
    std::vector<pxr::SdfPath> mesh_paths;
    std::vector<bool> mesh_instanced;
    std::vector<pxr::UsdShadeMaterial> materials;
    // Per material, the UV primvars whose directions its meshes must
    // carry (delight.h); empty for every renderer but 3Delight.
    std::vector<std::set<std::string>> uv_frames;
};

// Build the stage. False with `error` set when the snapshot can't be used
// at all (no picture size, a malformed array); anything a part of it
// can't carry is left out with a note instead.
bool build_stage(const Snapshot& snapshot, const BuildOptions& options, BuiltScene* out,
                 std::string* error);

// Live edits (live.cpp), made in place on a built stage; call inside an
// SdfChangeBlock. `update` is a snapshot holding only what changed.
//
// Re-author mesh `slot` of the scene from `mesh`, one of the update's
// meshes (its `material` indexes the scene's materials). False with
// `error` set when the slot isn't a plain mesh (copies need a whole
// scene).
bool live_update_mesh(const Snapshot& update, const pxr::JsObject& mesh, size_t slot,
                      BuiltScene* scene, std::string* error);
// Place mesh `slot` (its prim) at `transform`.
bool live_set_transform(size_t slot, const pxr::GfMatrix4d& transform, BuiltScene* scene,
                        std::string* error);
// Replace every light, or the world, with the update's.
void live_rebuild_lights(const pxr::JsObject& update, BuiltScene* scene);
void live_rebuild_world(const pxr::JsObject& update, const BuildOptions& options,
                        BuiltScene* scene);

}  // namespace operandi_hydra
