// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// operandi-hydra: Operandi's Hydra renderer kit helper.
//
//   operandi-hydra usd <file.usd> <out.exr|out.png> [--width W] [--height H] [--camera /Path]
//       Render a USD file with Storm, or the delegate OPERANDI_KIT_RENDERER
//       names (a camera in the file, else one that frames the whole stage).
//   operandi-hydra stats <image.exr|png>
//       Print a picture's size, how much of it is covered (alpha > 0.5),
//       its mean colour and its centre pixel: the smoke tests read this.
//
//   operandi-hydra render <snapshot folder> <output folder>
//       Renderer-kit helper protocol 2 (docs/guide/src/kits/renderers.md):
//       read the render snapshot, build a USD stage from it in memory,
//       render it with the Hydra delegate OPERANDI_KIT_RENDERER names
//       (Storm by default) and write combined.exr and the other outputs
//       asked for that the delegate makes.
//   operandi-hydra live <session folder>
//       A live session for one 3D view (renderers.md, "Live sessions"):
//       the scene and then its changes on stdin, pictures back through a
//       shared file in the session folder.
//   operandi-hydra list
//       The installed Hydra delegates as JSON: one Renderer entry each,
//       with their settings and outputs ("Listing renderers" there).
//
// docs/guide/src/kits/hydra.md describes the kit.
#include "arnold.h"
#include "delight.h"
#include "helper.h"
#include "stage.h"

#include <pxr/base/js/value.h>
#include <pxr/imaging/hio/image.h>
#include <pxr/usd/usdGeom/camera.h>

#include <algorithm>
#include <cstdio>
#include <filesystem>
#include <pxr/usd/sdf/layer.h>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <sstream>

#if defined(_WIN32)
#include <fcntl.h>
#include <io.h>
#endif

PXR_NAMESPACE_USING_DIRECTIVE
using namespace operandi_hydra;

namespace {

namespace fs = std::filesystem;

// 3Delight's quality from Operandi's Samples and Denoise, unless the
// Render item sets 3Delight's own rows (it stores only changed values).
// 3Delight spreads its shading samples over a pixel's camera samples, so
// shading samples are its samples per pixel, as Cycles' Samples are:
// measured 2026-12-01 (3Delight 2.9.220, 400x400 plane under an area
// light), noise fell as 1/sqrt(shading samples) and render time didn't
// change with pixel samples (1 to 8). Pixel samples only add edge
// anti-aliasing (and motion blur), so they follow Samples up to
// HydraNSI's own default.
constexpr int kDelightMaxPixelSamples = 8;

void delight_quality(const JsObject& render, std::map<std::string, VtValue>* settings) {
    const int samples = std::max(1, int(number_at(render, "samples", 64)));
    settings->emplace("nsi:global:shadingsamples", VtValue(samples));
    settings->emplace("nsi:global:pixelsamples", VtValue(std::min(samples, kDelightMaxPixelSamples)));
    // HydraNSI denoises by default; follow the Final Color output's
    // Denoising row as Cycles does.
    settings->emplace("nsi:global:denoiseipr", VtValue(flag_at(render, "denoise", false)));
}

int usage() {
    std::cerr << "usage: operandi-hydra render <snapshot folder> <output folder>\n"
                 "       operandi-hydra live <session folder>\n"
                 "       operandi-hydra list\n"
                 "       operandi-hydra usd <file.usd> <out.exr|out.png> [--width W] [--height H] "
                 "[--camera /Path] [--set key=value ...]\n"
                 "       operandi-hydra stats <image>\n";
    return 2;
}

// The type a `--set` value means: bool, int, double or string.
VtValue setting_value(const std::string& text) {
    if (text == "true") return VtValue(true);
    if (text == "false") return VtValue(false);
    char* end = nullptr;
    const long whole = std::strtol(text.c_str(), &end, 10);
    if (!text.empty() && *end == '\0') return VtValue(int(whole));
    const double real = std::strtod(text.c_str(), &end);
    if (!text.empty() && *end == '\0') return VtValue(real);
    return VtValue(text);
}

int render_usd_file(int argc, char** argv) {
    if (argc < 4) return usage();
    const std::string input = argv[2];
    const std::string output = argv[3];
    RenderRequest request;
    std::string camera;
    for (int i = 4; i < argc; ++i) {
        const std::string flag = argv[i];
        if (i + 1 >= argc) return usage();
        const char* value = argv[++i];
        if (flag == "--width") request.width = std::atoi(value);
        else if (flag == "--height") request.height = std::atoi(value);
        else if (flag == "--camera") camera = value;
        else if (flag == "--set") {
            // A render delegate setting, for trying one out by hand:
            // "true"/"false", a whole number, a decimal or else a string.
            const std::string pair = value;
            const size_t eq = pair.find('=');
            if (eq == std::string::npos || eq == 0) return usage();
            request.settings[pair.substr(0, eq)] = setting_value(pair.substr(eq + 1));
        } else return usage();
    }
    if (request.width <= 0 || request.height <= 0 || request.width > 16384 ||
        request.height > 16384) {
        std::cerr << "Width and height must be 1..16384\n";
        return 2;
    }
    request.stage = UsdStage::Open(input);
    if (!request.stage) {
        std::cerr << "Couldn't open " << input << "\n";
        return 1;
    }
    // A file is drawn as it is, unless the work-arounds are asked for.
    if (delight_workarounds("")) delight_stage(request.stage);
    if (arnold_workarounds("")) {
        for (const UsdPrim& prim : request.stage->Traverse()) {
            if (UsdShadeMaterial material{prim}) arnold_material(material);
        }
        arnold_settings("", &request.own_settings);
    }
    if (!camera.empty()) {
        request.camera = SdfPath(camera);
        if (!request.camera.IsAbsolutePath() ||
            !UsdGeomCamera(request.stage->GetPrimAtPath(request.camera))) {
            std::cerr << "No camera " << camera << " in " << input << "\n";
            return 1;
        }
    } else {
        for (const UsdPrim& prim : request.stage->Traverse()) {
            if (prim.IsA<UsdGeomCamera>()) {
                request.camera = prim.GetPath();
                break;
            }
        }
    }
    request.camera_light_if_unlit = true;
    // OPERANDI_KIT_RENDERER picks another installed delegate (Storm when unset).
    if (const char* wanted = std::getenv("OPERANDI_KIT_RENDERER"); wanted && *wanted) {
        Delegate delegate;
        if (!delegate_named(wanted, &delegate)) {
            std::cerr << "Hydra: no render delegate called " << wanted
                      << " is installed beside the helper\n";
            return 1;
        }
        request.plugin = delegate.plugin;
    }
    RenderResult result;
    std::string error;
    if (!render_with_hydra(request, &result, &error) ||
        !write_picture(result.combined, output, &error)) {
        std::cerr << error << "\n";
        return 1;
    }
    std::cout << "Rendered " << input << " to " << output << " (" << result.combined.width << "x"
              << result.combined.height << ")\n";
    return 0;
}

// Protocol lines go to stdout, one per line, flushed at once so Operandi
// sees them while the frame renders.
void say(const char* key, const std::string& text) {
    std::cout << key << ": " << text << std::endl;
}

bool env_is(const char* name, const char* value) {
    const char* v = std::getenv(name);
    return v && std::strcmp(v, value) == 0;
}

int render_snapshot(int argc, char** argv) {
    if (argc != 4) return usage();
    const fs::path snapshot_dir = argv[2];
    const fs::path output = argv[3];
    const fs::path cancel = output / ".cancel";
    auto cancelled = [&] { return fs::exists(cancel); };
    std::error_code ec;
    fs::create_directories(output, ec);

    say("status", "Reading the snapshot");
    Snapshot snapshot;
    std::string error;
    if (!read_snapshot(snapshot_dir.string(), &snapshot, &error)) {
        std::cerr << "Hydra: " << error << "\n";
        return 1;
    }
    say("status", "Building the USD stage");
    BuildOptions options;
    if (const char* cache = std::getenv("OPERANDI_KIT_CACHE")) options.cache_dir = cache;
    // Only Storm has a picture limit (BuildOptions); "" picks Storm
    // (delegate_named).
    if (const char* renderer = std::getenv("OPERANDI_KIT_RENDERER"); renderer && *renderer) {
        options.picture_limit =
            std::strcmp(renderer, "storm") == 0 ? storm_picture_limit() : BuildOptions::no_limit;
    }
    const char* chosen = std::getenv("OPERANDI_KIT_RENDERER");
    options.for_3delight = delight_workarounds(chosen ? chosen : "");
    options.for_arnold = arnold_workarounds(chosen ? chosen : "");
    BuiltScene scene;
    if (!build_stage(snapshot, options, &scene, &error)) {
        std::cerr << "Hydra: the snapshot couldn't be read: " << error << "\n";
        return 1;
    }
    say("progress", "0.1");
    for (const std::string& note : scene.notes) say("note", note);
    if (env_is("OPERANDI_HYDRA_DUMP_USDA", "1")) {
        // For opening in usdview: the exact stage Storm gets.
        const fs::path dump = output / "scene.usda";
        if (scene.stage->GetRootLayer()->Export(dump.string())) {
            std::string where = dump.string();
            // The output folder goes when the render ends, unless Operandi
            // keeps it; then the copy in the kit cache is the one to open.
            if (!env_is("OPERANDI_KEEP_RENDER_SNAPSHOT", "1") && !options.cache_dir.empty()) {
                const fs::path kept = fs::path(options.cache_dir) / "last-scene.usda";
                fs::create_directories(options.cache_dir, ec);
                fs::copy_file(dump, kept, fs::copy_options::overwrite_existing, ec);
                if (!ec) where = kept.string();
            }
            say("note", "USD stage written to " + where);
        } else {
            say("note", "The USD stage couldn't be written to " + dump.string());
        }
    }
    if (cancelled()) {
        std::cerr << "Cancelled before rendering\n";
        return 0;
    }

    Delegate delegate;
    const char* wanted = std::getenv("OPERANDI_KIT_RENDERER");
    if (!delegate_named(wanted ? wanted : "", &delegate)) {
        std::cerr << "Hydra: no render delegate called " << wanted
                  << " is installed beside the helper\n";
        return 1;
    }
    say("status", "Rendering with " + delegate.label);
    RenderRequest request;
    request.plugin = delegate.plugin;
    request.segment_colours = scene.segment_colours;
    if (const JsObject* render = object_at(snapshot.json, "render")) {
        if (const JsArray* outputs = array_at(*render, "outputs")) {
            for (const JsValue& o : *outputs) {
                if (o.IsString() && o.GetString() != "combined") request.outputs.push_back(o.GetString());
            }
        }
        if (const JsObject* settings = object_at(*render, "renderer_settings")) {
            for (const auto& [key, v] : *settings) {
                if (v.IsBool()) request.settings[key] = VtValue(v.GetBool());
                else if (v.IsInt()) request.settings[key] = VtValue(int(v.GetInt()));
                else if (v.IsReal()) request.settings[key] = VtValue(v.GetReal());
                else if (v.IsString()) request.settings[key] = VtValue(v.GetString());
            }
        }
        if (delegate.name == "nsi") delight_quality(*render, &request.settings);
        if (options.for_arnold) arnold_settings(options.cache_dir, &request.own_settings);
    }
    request.stage = scene.stage;
    request.camera = scene.camera;
    request.width = scene.width;
    request.height = scene.height;
    request.clear = scene.clear;
    request.dome_visible = scene.dome_visible;
    request.shadows = scene.casts_shadows;
    request.shadows_beyond_distant = scene.shadows_beyond_distant;
    request.cancelled = cancelled;
    request.progress = [](float p) {
        std::ostringstream text;
        text << 0.1f + 0.8f * p;
        say("progress", text.str());
    };
    // In-progress pictures (helper protocol 2's `partial:` line): two files
    // in turn, each written under another name and renamed, so Operandi
    // never reads one half written or while it's being replaced.
    int partial_count = 0;
    request.partial = [&](const Picture& picture) {
        const std::string name = "partial-" + std::to_string(partial_count++ % 2) + ".exr";
        const fs::path temporary = output / ("writing-" + name);
        std::string why;
        if (!write_picture(picture, temporary.string(), &why)) return;
        std::error_code renamed;
        fs::rename(temporary, output / name, renamed);
        if (!renamed) say("partial", name);
    };
    RenderResult result;
    if (!render_with_hydra(request, &result, &error)) {
        std::cerr << delegate.label << ": " << error << "\n";
        return 1;
    }
    for (const std::string& note : result.notes) say("note", note);
    say("status", "Writing the pictures");
    // Each written under another name, then renamed: Operandi never sees
    // half a file. combined goes last; the others first.
    auto save = [&](const std::string& name, const Picture& picture) {
        const fs::path partial = output / (name + ".partial.exr");
        if (!write_picture(picture, partial.string(), &error)) return false;
        fs::rename(partial, output / (name + ".exr"), ec);
        if (ec) {
            error = "couldn't save " + name + ".exr: " + ec.message();
            return false;
        }
        say("picture", name);
        return true;
    };
    for (const auto& [name, picture] : result.outputs) {
        if (!save(name, picture)) {
            std::cerr << delegate.label << ": " << error << "\n";
            return 1;
        }
    }
    if (!save("combined", result.combined)) {
        std::cerr << delegate.label << ": " << error << "\n";
        return 1;
    }
    say("progress", "1");
    return 0;
}

int image_stats(int argc, char** argv) {
    if (argc != 3) return usage();
    HioImageSharedPtr image = HioImage::OpenForReading(argv[2]);
    if (!image) {
        std::cerr << "Couldn't read " << argv[2] << "\n";
        return 1;
    }
    const int width = image->GetWidth(), height = image->GetHeight();
    const HioFormat format = image->GetFormat();
    const bool is_float = format == HioFormatFloat32Vec4;
    const bool is_byte = format == HioFormatUNorm8Vec4 || format == HioFormatUNorm8Vec4srgb;
    if (!is_float && !is_byte) {
        std::cerr << "stats reads RGBA float or 8-bit pictures only\n";
        return 1;
    }
    std::vector<uint8_t> bytes(size_t(width) * height * (is_float ? 16 : 4));
    HioImage::StorageSpec spec;
    spec.width = width;
    spec.height = height;
    spec.format = format;
    spec.data = bytes.data();
    if (!image->Read(spec)) {
        std::cerr << "Couldn't read " << argv[2] << "\n";
        return 1;
    }
    auto value = [&](size_t i) {
        return is_float ? reinterpret_cast<const float*>(bytes.data())[i] : bytes[i] / 255.0f;
    };
    double sum[3] = {0, 0, 0};
    size_t covered = 0;
    const size_t pixels = size_t(width) * height;
    for (size_t p = 0; p < pixels; ++p) {
        for (int c = 0; c < 3; ++c) sum[c] += value(p * 4 + c);
        if (value(p * 4 + 3) > 0.5f) ++covered;
    }
    const size_t centre = (size_t(height / 2) * width + width / 2) * 4;
    char line[256];
    std::snprintf(line, sizeof line,
                  "size %d %d covered %.4f mean %.5f %.5f %.5f centre %.5f %.5f %.5f %.5f", width,
                  height, double(covered) / pixels, sum[0] / pixels, sum[1] / pixels,
                  sum[2] / pixels, value(centre), value(centre + 1), value(centre + 2),
                  value(centre + 3));
    std::cout << line << std::endl;
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc < 2) return usage();
    // Render delegates may print to stdout (Arnold's log does); only the
    // helper's own lines may reach Operandi there.
    protect_protocol_stdout();
    setup_plugins(argv[0]);
    const std::string mode = argv[1];
    if (mode == "render") return render_snapshot(argc, argv);
    if (mode == "usd") return render_usd_file(argc, argv);
    if (mode == "stats") return image_stats(argc, argv);
    if (mode == "list" && argc == 2) return list_delegates();
    if (mode == "live" && argc == 3) return run_live(argv[2]);
    return usage();
}
