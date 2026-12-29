// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Work-arounds for faults in 3Delight's MaterialX surfaces (measured with
// 2.9.223), made on a finished stage for that renderer alone.
// OPERANDI_3DELIGHT_WORKAROUNDS=0 turns them off, to see whether a newer
// 3Delight still needs them; 1 turns them on for every renderer.
#pragma once

#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdGeom/mesh.h>
#include <pxr/usd/usdShade/material.h>

#include <set>
#include <string>

namespace operandi_hydra {

// Whether the stage for `renderer` (a delegate's name) needs them.
bool delight_workarounds(const std::string& renderer);

// Rewires `material`'s MaterialX surface so 3Delight reflects what the
// surface says. Returns the UV primvars its normal maps lean along; each
// mesh wearing it needs add_uv_frame for them.
std::set<std::string> delight_material(const pxr::UsdShadeMaterial& material);

// Writes the directions of a triangle mesh's UVs as primvars, which the
// normal maps delight_material rewired read.
void add_uv_frame(const pxr::UsdGeomMesh& mesh, const std::set<std::string>& uvs);

// Both, for every material and mesh of a stage that wasn't built from a
// snapshot.
void delight_stage(const pxr::UsdStageRefPtr& stage);

}  // namespace operandi_hydra
