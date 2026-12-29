// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Where Arnold reads a material's MaterialX differently from other
// renderers (measured with 7.5.4.2), made up for on a finished stage for it
// alone. OPERANDI_ARNOLD_WORKAROUNDS=0 turns them off, to compare; 1 turns
// them on for every renderer.
#pragma once

#include <pxr/base/vt/value.h>
#include <pxr/usd/usdShade/material.h>

#include <map>
#include <string>

namespace operandi_hydra {

// Whether the stage for `renderer` (a delegate's name) needs them.
bool arnold_workarounds(const std::string& renderer);

// Rewires `material` so Arnold's glow and pictures come out as the material
// says.
void arnold_material(const pxr::UsdShadeMaterial& material);

// Keeps Arnold's converted copies of pictures in `cache_dir`, not beside the
// pictures.
void arnold_settings(const std::string& cache_dir, std::map<std::string, pxr::VtValue>* settings);

}  // namespace operandi_hydra
