// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// Arnold 7.5.4.2, measured against Cycles and Storm:
//  - OpenPBR's `emission_luminance` is in nits, a thousand of them to 1.
//    The MaterialX graph other renderers follow takes it as it is.
//  - A picture read with its alpha has its colours multiplied by it
//    already, so blending it by that alpha darkens it twice.
//  - A picture's colours are converted to ACEScg and stay in it in the
//    finished picture; written-out colours aren't. They are taken back to
//    linear Rec.709, which the snapshot's colours are in.
//  - It keeps a converted copy of a picture, a .tx file, beside it.
#include "arnold.h"

#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usdShade/shader.h>

#include <cstdlib>
#include <filesystem>
#include <vector>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

constexpr float kNitsPerUnit = 1000.0f;
constexpr int kAlpha = 3;

// ACEScg to linear Rec.709, a row for each of red, green and blue.
const GfVec3f kRec709FromAcescg[3] = {
    {1.70505f, -0.62179f, -0.08326f},
    {-0.13026f, 1.14080f, -0.01055f},
    {-0.02400f, -0.12897f, 1.15297f},
};

const TfToken kOut("out"), kIn("in");

TfToken id_of(const UsdShadeShader& shader) {
    TfToken id;
    shader.GetIdAttr().Get(&id);
    return id;
}

// A node beside `shader`, called after it.
UsdShadeShader beside(const UsdShadeShader& shader, const std::string& what, const char* id) {
    UsdShadeShader made = UsdShadeShader::Define(
        shader.GetPrim().GetStage(),
        shader.GetPath().GetParentPath().AppendChild(
            TfToken(shader.GetPrim().GetName().GetString() + "_" + what)));
    made.CreateIdAttr().Set(TfToken(id));
    return made;
}

void glow_in_nits(const UsdShadeShader& surface) {
    UsdShadeInput input = surface.GetInput(TfToken("emission_luminance"));
    if (!input) return;
    const auto sources = input.GetConnectedSources();
    if (sources.empty()) {
        float strength = 0;
        if (input.Get(&strength)) input.Set(strength * kNitsPerUnit);
        return;
    }
    UsdShadeShader nits = beside(surface, "nits", "ND_multiply_float");
    nits.CreateInput(TfToken("in1"), SdfValueTypeNames->Float).ConnectToSource(sources[0]);
    nits.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).Set(kNitsPerUnit);
    input.ConnectToSource(nits.CreateOutput(kOut, SdfValueTypeNames->Float));
}

// Whether `shader` reads a colour with alpha for its colour alone.
bool drops_alpha(const UsdShadeShader& shader) {
    const TfToken id = id_of(shader);
    if (id == "ND_convert_color4_color3") return true;
    int index = kAlpha;
    const UsdShadeInput input = shader.GetInput(TfToken("index"));
    return id == "ND_extract_color4" && input && input.Get(&index) && index != kAlpha;
}

UsdShadeOutput alpha_of(const UsdShadeShader& picture) {
    UsdShadeShader alpha = beside(picture, "alpha", "ND_extract_color4");
    alpha.CreateInput(kIn, SdfValueTypeNames->Color4f).ConnectToSource(picture.GetOutput(kOut));
    alpha.CreateInput(TfToken("index"), SdfValueTypeNames->Int).Set(kAlpha);
    return alpha.CreateOutput(kOut, SdfValueTypeNames->Float);
}

// The colours of `picture`, a colour with alpha, with that divided out. An
// alpha of 0 divides by 1: there is no colour there, or Arnold dropped an
// alpha that was full everywhere. (ND_unpremult_color4 makes both black.)
UsdShadeOutput straight(const UsdShadeShader& picture, const UsdShadeOutput& alpha) {
    UsdShadeShader by = beside(picture, "by", "ND_ifequal_float");
    by.CreateInput(TfToken("value1"), SdfValueTypeNames->Float).ConnectToSource(alpha);
    by.CreateInput(TfToken("value2"), SdfValueTypeNames->Float).Set(0.0f);
    by.CreateInput(TfToken("in1"), SdfValueTypeNames->Float).Set(1.0f);
    by.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).ConnectToSource(alpha);
    UsdShadeShader colours = beside(picture, "colours", "ND_convert_color4_color3");
    colours.CreateInput(kIn, SdfValueTypeNames->Color4f).ConnectToSource(picture.GetOutput(kOut));
    UsdShadeShader divided = beside(picture, "straight", "ND_divide_color3FA");
    divided.CreateInput(TfToken("in1"), SdfValueTypeNames->Color3f)
        .ConnectToSource(colours.CreateOutput(kOut, SdfValueTypeNames->Color3f));
    divided.CreateInput(TfToken("in2"), SdfValueTypeNames->Float)
        .ConnectToSource(by.CreateOutput(kOut, SdfValueTypeNames->Float));
    return divided.CreateOutput(kOut, SdfValueTypeNames->Color3f);
}

// `colours`, read by `picture`, back in linear Rec.709.
UsdShadeOutput in_rec709(const UsdShadeShader& picture, const UsdShadeOutput& colours) {
    UsdShadeShader vector = beside(picture, "acescg", "ND_convert_color3_vector3");
    vector.CreateInput(kIn, SdfValueTypeNames->Color3f).ConnectToSource(colours);
    const UsdShadeOutput acescg = vector.CreateOutput(kOut, SdfValueTypeNames->Float3);
    UsdShadeShader joined = beside(picture, "rec709", "ND_combine3_color3");
    const char* names[3] = {"red", "green", "blue"};
    for (int c = 0; c < 3; ++c) {
        UsdShadeShader dot = beside(picture, names[c], "ND_dotproduct_vector3");
        dot.CreateInput(TfToken("in1"), SdfValueTypeNames->Float3).ConnectToSource(acescg);
        dot.CreateInput(TfToken("in2"), SdfValueTypeNames->Float3).Set(kRec709FromAcescg[c]);
        joined.CreateInput(TfToken("in" + std::to_string(c + 1)), SdfValueTypeNames->Float)
            .ConnectToSource(dot.CreateOutput(kOut, SdfValueTypeNames->Float));
    }
    return joined.CreateOutput(kOut, SdfValueTypeNames->Color3f);
}

// Arnold converts only the colours of a picture whose colour space is named.
bool is_converted(const UsdShadeShader& picture) {
    const UsdShadeInput file = picture.GetInput(TfToken("file"));
    return file && file.GetAttr().HasColorSpace();
}

// Points everything among `readers` that reads `from` at `to`.
void read_instead(const std::vector<UsdPrim>& readers, const UsdShadeOutput& from,
                  const UsdShadeOutput& to) {
    const SdfPath old = from.GetAttr().GetPath();
    for (const UsdPrim& prim : readers) {
        for (const UsdAttribute& attr : prim.GetAuthoredAttributes()) {
            SdfPathVector sources;
            if (attr.GetConnections(&sources) && sources == SdfPathVector{old}) {
                attr.SetConnections({to.GetAttr().GetPath()});
            }
        }
    }
}

void straight_colours(const UsdShadeShader& picture, const std::vector<UsdPrim>& prims) {
    std::vector<UsdPrim> readers;
    for (const UsdPrim& prim : prims) {
        const UsdShadeShader shader{prim};
        if (shader && drops_alpha(shader)) readers.push_back(prim);
    }
    const UsdShadeOutput alpha = alpha_of(picture);
    UsdShadeOutput colours = straight(picture, alpha);
    if (is_converted(picture)) colours = in_rec709(picture, colours);
    UsdShadeShader whole = beside(picture, "whole", "ND_combine2_color4CF");
    whole.CreateInput(TfToken("in1"), SdfValueTypeNames->Color3f).ConnectToSource(colours);
    whole.CreateInput(TfToken("in2"), SdfValueTypeNames->Float).ConnectToSource(alpha);
    read_instead(readers, picture.GetOutput(kOut),
                 whole.CreateOutput(kOut, SdfValueTypeNames->Color4f));
}

}  // namespace

bool arnold_workarounds(const std::string& renderer) {
    const char* wanted = std::getenv("OPERANDI_ARNOLD_WORKAROUNDS");
    if (wanted && *wanted) return std::string(wanted) != "0";
    return renderer == "arnold";
}

void arnold_material(const UsdShadeMaterial& material) {
    // Listed first: rewiring adds prims.
    std::vector<UsdPrim> prims;
    for (const UsdPrim& prim : UsdPrimRange(material.GetPrim())) prims.push_back(prim);
    for (const UsdPrim& prim : prims) {
        const UsdShadeShader shader{prim};
        if (!shader) continue;
        const TfToken id = id_of(shader);
        if (id == "ND_open_pbr_surface_surfaceshader") {
            glow_in_nits(shader);
        } else if (id == "ND_image_color4") {
            straight_colours(shader, prims);
        } else if (id == "ND_image_color3" && is_converted(shader)) {
            const UsdShadeOutput read = shader.GetOutput(kOut);
            read_instead(prims, read, in_rec709(shader, read));
        }
    }
}

void arnold_settings(const std::string& cache_dir, std::map<std::string, VtValue>* settings) {
    namespace fs = std::filesystem;
    std::error_code ec;
    const fs::path pictures =
        (cache_dir.empty() ? fs::temp_directory_path(ec) / "operandi-hydra" : fs::path(cache_dir)) /
        "arnold-pictures";
    fs::create_directories(pictures, ec);
    (*settings)["arnold:global:texture_auto_tx_path"] = VtValue(pictures.string());
}

}  // namespace operandi_hydra
