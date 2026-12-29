// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// `operandi-hydra live <session folder>`: the live mode of helper protocol
// 2 (docs/guide/src/kits/renderers.md, "Live sessions"). The helper stays
// running for one 3D view: Operandi sends the whole scene once, then only
// what changes (the view's camera, moved items, edited meshes, lights,
// the world), one JSON object per line on stdin. The helper keeps one USD
// stage and one Hydra engine for the session, edits the stage in place
// and draws the newest state it has, so a camera that moves while a frame
// renders is caught up with on the next one and the frames in between are
// never drawn.
//
// Pictures go back through a shared file in the session folder (mapped
// into memory on both sides): two slots, each a sequence number, the
// picture's size and the colour and depth pixels, written in turn. A slot
// being written has an odd sequence number. After each frame the helper
// prints `frame: <slot> <sequence>`. On Windows the file is mapped with
// CreateFileMapping and opened so Operandi can read it and the helper can
// delete it while Operandi still has it open.
#include "arnold.h"
#include "delight.h"
#include "helper.h"
#include "stage.h"

#include <pxr/base/gf/frustum.h>
#include <pxr/base/gf/half.h>
#include <pxr/base/gf/range3d.h>
#include <pxr/base/js/json.h>
#include <pxr/imaging/cameraUtil/framing.h>
#include <pxr/imaging/glf/simpleLight.h>
#include <pxr/imaging/glf/simpleMaterial.h>
#include <pxr/imaging/hd/aov.h>
#include <pxr/imaging/hd/driver.h>
#include <pxr/imaging/hd/renderBuffer.h>
#include <pxr/imaging/hdx/tokens.h>
#include <pxr/imaging/hgi/hgi.h>
#include <pxr/imaging/hgi/tokens.h>
#include <pxr/usd/sdf/changeBlock.h>
#include <pxr/usd/usdGeom/bboxCache.h>
#include <pxr/usd/usdGeom/tokens.h>
#include <pxr/usd/usdLux/lightAPI.h>
#include <pxr/usdImaging/usdImagingGL/engine.h>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
// windows.h's old 16-bit pointer words; the view has fields of these names.
#undef near
#undef far
#else
#include <fcntl.h>
#include <sys/mman.h>
#include <unistd.h>
#endif

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cerrno>
#include <condition_variable>
#include <cstring>
#include <deque>
#include <filesystem>
#include <iostream>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <chrono>
#include <thread>

PXR_NAMESPACE_USING_DIRECTIVE

namespace operandi_hydra {

namespace {

namespace fs = std::filesystem;

void say(const char* key, const std::string& text) {
    std::cout << key << ": " << text << std::endl;
}

// ------------------------------------------------------------ frames file

constexpr char MAGIC[8] = {'O', 'P', 'H', 'Y', 'L', 'I', 'V', '1'};
constexpr size_t HEADER_BYTES = 4096;
constexpr size_t SLOT_HEADER = 32;
constexpr size_t SLOT_HEADER_BYTES = 64;
constexpr int SLOTS = 2;
// Colour (4 bytes) and depth (a 4-byte float) per pixel.
constexpr size_t BYTES_PER_PIXEL = 8;

// An atomic store into the shared file (another process reads it).
template <typename T>
void store(T* at, T value, bool release) {
#if defined(_MSC_VER) && !defined(__clang__)
    // MSVC has no __atomic builtins. An aligned store of up to 8 bytes is
    // atomic on x64, and the fence orders the writes before it.
    if (release) std::atomic_thread_fence(std::memory_order_release);
    *static_cast<volatile T*>(at) = value;
#else
    if (release) {
        __atomic_store_n(at, value, __ATOMIC_RELEASE);
    } else {
        __atomic_store_n(at, value, __ATOMIC_RELAXED);
    }
#endif
}

// The frames file mapped into memory; null with `error` set if it can't be.
struct Mapping {
#if defined(_WIN32)
    HANDLE file = INVALID_HANDLE_VALUE;
    HANDLE section = nullptr;
#else
    int fd = -1;
#endif
    uint8_t* base = nullptr;
    size_t size = 0;
};

std::string system_error() {
#if defined(_WIN32)
    return "error " + std::to_string(unsigned(GetLastError()));
#else
    return std::strerror(errno);
#endif
}

bool map_new_file(const fs::path& path, size_t size, Mapping* out, std::string* error) {
#if defined(_WIN32)
    // Shared for reading and writing, and for deleting: the helper deletes
    // an outgrown file while Operandi may still hold it open.
    HANDLE file = CreateFileW(path.c_str(), GENERIC_READ | GENERIC_WRITE,
                              FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr,
                              CREATE_ALWAYS, FILE_ATTRIBUTE_TEMPORARY, nullptr);
    if (file == INVALID_HANDLE_VALUE) {
        *error = "can't make " + path.string() + ": " + system_error();
        return false;
    }
    // The mapping makes the file `size` bytes long.
    HANDLE section = CreateFileMappingW(file, nullptr, PAGE_READWRITE, DWORD(uint64_t(size) >> 32),
                                        DWORD(size & 0xFFFFFFFFu), nullptr);
    if (!section) {
        *error = "can't size " + path.string() + ": " + system_error();
        CloseHandle(file);
        return false;
    }
    void* map = MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, size);
    if (!map) {
        *error = "can't map " + path.string() + ": " + system_error();
        CloseHandle(section);
        CloseHandle(file);
        return false;
    }
    out->file = file;
    out->section = section;
#else
    const int fd = ::open(path.c_str(), O_RDWR | O_CREAT | O_TRUNC, 0600);
    if (fd < 0) {
        *error = "can't make " + path.string() + ": " + system_error();
        return false;
    }
    if (::ftruncate(fd, off_t(size)) != 0) {
        *error = "can't size " + path.string() + ": " + system_error();
        ::close(fd);
        return false;
    }
    void* map = ::mmap(nullptr, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) {
        *error = "can't map " + path.string() + ": " + system_error();
        ::close(fd);
        return false;
    }
    out->fd = fd;
#endif
    out->base = static_cast<uint8_t*>(map);
    out->size = size;
    return true;
}

void unmap(Mapping* m) {
#if defined(_WIN32)
    if (m->base) UnmapViewOfFile(m->base);
    if (m->section) CloseHandle(m->section);
    if (m->file != INVALID_HANDLE_VALUE) CloseHandle(m->file);
    m->section = nullptr;
    m->file = INVALID_HANDLE_VALUE;
#else
    if (m->base) ::munmap(m->base, m->size);
    if (m->fd >= 0) ::close(m->fd);
    m->fd = -1;
#endif
    m->base = nullptr;
    m->size = 0;
}

class FramesFile {
public:
    explicit FramesFile(fs::path folder) : folder_(std::move(folder)) {}
    ~FramesFile() { close(); }

    // Room for a `width` x `height` picture in every slot; a new, larger
    // file (announced with `frames:`) when the current one is too small.
    bool ensure(int width, int height, std::string* error) {
        const size_t need = size_t(width) * size_t(height) * BYTES_PER_PIXEL;
        if (base_ && need <= capacity_) return true;
        // Some room to grow, so a view dragged a little wider doesn't make
        // a new file on every frame.
        const size_t capacity = std::max(need + need / 4, size_t(1) << 20);
        const fs::path path = folder_ / ("frames-" + std::to_string(++generation_) + ".bin");
        const size_t size = HEADER_BYTES + capacity * SLOTS;
        Mapping mapping;
        if (!map_new_file(path, size, &mapping, error)) return false;
        const fs::path old = path_;
        close();
        map_ = mapping;
        base_ = mapping.base;
        capacity_ = capacity;
        path_ = path;
        std::memset(base_, 0, HEADER_BYTES);
        std::memcpy(base_, MAGIC, 8);
        put32(8, 1);
        put32(12, SLOTS);
        put64(16, capacity_);
        for (int k = 0; k < SLOTS; ++k) {
            put64(slot_at(k) + 32, HEADER_BYTES + capacity_ * size_t(k));
        }
        say("frames", path_.string());
        // Operandi opens the new file when it reads that line; the old one
        // stays readable to it until it lets go (it keeps it open).
        std::error_code ignored;
        if (!old.empty()) fs::remove(old, ignored);
        return true;
    }

    // The next slot to write, and its pixels.
    int next_slot() const { return (last_slot_ + 1) % SLOTS; }
    uint8_t* colour(int slot) { return base_ + HEADER_BYTES + capacity_ * size_t(slot); }
    float* depth(int slot, int width, int height) {
        return reinterpret_cast<float*>(colour(slot) + size_t(width) * size_t(height) * 4);
    }

    // Seqlock: odd while the slot's pixels are being written.
    void begin(int slot) {
        const uint64_t seq = ++sequence_;
        store(word(slot_at(slot)), seq * 2 - 1, true);
        // The odd number lands before any of the slot's pixels change.
        std::atomic_thread_fence(std::memory_order_seq_cst);
    }
    void end(int slot, int width, int height, uint64_t view_seq, uint64_t scene_seq,
             bool converged) {
        put32(slot_at(slot) + 8, uint32_t(width));
        put32(slot_at(slot) + 12, uint32_t(height));
        put64(slot_at(slot) + 16, view_seq);
        put64(slot_at(slot) + 24, scene_seq);
        put32(slot_at(slot) + 40, converged ? 1 : 0);
        store(word(slot_at(slot)), sequence_ * 2, true);
        last_slot_ = slot;
        std::cout << "frame: " << slot << " " << sequence_ * 2 << std::endl;
    }

private:
    static size_t slot_at(int k) { return SLOT_HEADER + SLOT_HEADER_BYTES * size_t(k); }
    uint64_t* word(size_t at) { return reinterpret_cast<uint64_t*>(base_ + at); }
    void put32(size_t at, uint32_t v) {
        store(reinterpret_cast<uint32_t*>(base_ + at), v, false);
    }
    void put64(size_t at, uint64_t v) { store(word(at), v, false); }
    void close() {
        unmap(&map_);
        base_ = nullptr;
    }

    fs::path folder_;
    fs::path path_;
    Mapping map_;
    uint8_t* base_ = nullptr;
    size_t capacity_ = 0;
    int generation_ = 0;
    int last_slot_ = SLOTS - 1;
    uint64_t sequence_ = 0;
};

// ------------------------------------------------------------ commands

// What Operandi has sent and the renderer hasn't taken yet. Scene edits
// are kept in order (each builds on the last); of the camera only the
// newest counts.
struct Inbox {
    std::mutex mutex;
    std::condition_variable wake;
    std::deque<JsObject> edits;
    std::optional<JsObject> view;
    // `pause` / `resume`: the newest one counts.
    std::optional<bool> paused;
    bool closed = false;
};

void read_commands(Inbox* inbox) {
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.empty()) continue;
        JsParseError parse;
        JsValue value = JsParseString(line, &parse);
        if (!value.IsObject()) {
            say("error", "a command line isn't a JSON object: " + line.substr(0, 80));
            continue;
        }
        JsObject command = value.GetJsObject();
        const std::string cmd = string_at(command, "cmd");
        std::lock_guard<std::mutex> lock(inbox->mutex);
        if (cmd == "quit") break;
        if (cmd == "view") {
            inbox->view = std::move(command);
        } else if (cmd == "scene") {
            // A whole scene makes every edit before it moot.
            inbox->edits.clear();
            inbox->edits.push_back(std::move(command));
        } else if (cmd == "update") {
            inbox->edits.push_back(std::move(command));
        } else if (cmd == "pause" || cmd == "resume") {
            // The Preview window's Pause: hold the picture (and a path
            // tracer's samples) until `resume`.
            inbox->paused = cmd == "pause";
        } else {
            say("error", "unknown command " + cmd);
            continue;
        }
        inbox->wake.notify_one();
    }
    std::lock_guard<std::mutex> lock(inbox->mutex);
    inbox->closed = true;
    inbox->wake.notify_one();
}

GfVec3d vec3(const JsObject& o, const char* key) {
    const std::vector<double> v = numbers_at(o, key);
    return v.size() == 3 ? GfVec3d(v[0], v[1], v[2]) : GfVec3d(0);
}

// The view a `view` command describes.
struct ViewState {
    uint64_t seq = 0;
    int width = 0;
    int height = 0;
    GfMatrix4d view{1.0};
    GfMatrix4d projection{1.0};
    GfVec3d eye{0};
    double near = 0.01;
    double far = 0.0;  // 0: from the stage's bounds
    bool orthographic = false;
    double half[2] = {0.5, 0.5};
};

bool parse_view(const JsObject& o, ViewState* v, std::string* error) {
    v->seq = uint64_t(number_at(o, "seq", 0));
    v->width = int(number_at(o, "width", 0));
    v->height = int(number_at(o, "height", 0));
    if (v->width <= 0 || v->height <= 0 || v->width > 16384 || v->height > 16384) {
        *error = "a view's size must be 1..16384 pixels";
        return false;
    }
    v->eye = vec3(o, "eye");
    const GfVec3d forward = vec3(o, "forward"), up = vec3(o, "up");
    if (forward.GetLength() < 1e-12 || up.GetLength() < 1e-12) {
        *error = "a view needs forward and up directions";
        return false;
    }
    v->view = GfMatrix4d().SetLookAt(v->eye, v->eye + forward, up);
    v->orthographic = flag_at(o, "orthographic", false);
    const std::vector<double> half = numbers_at(o, "half");
    if (half.size() != 2 || !(half[0] > 0) || !(half[1] > 0)) {
        *error = "a view needs its half width and height";
        return false;
    }
    v->half[0] = half[0];
    v->half[1] = half[1];
    v->near = std::max(number_at(o, "near", 0.01), 1e-6);
    v->far = number_at(o, "far", 0.0);
    return true;
}

// The far plane that just holds the stage (bounds: centre and radius).
void set_projection(ViewState* v, const GfVec3d& centre, double radius) {
    double far = v->far;
    if (!(far > v->near)) {
        far = std::max((centre - v->eye).GetLength() + radius, v->near * 2.0) * 1.05;
    }
    GfFrustum frustum;
    if (v->orthographic) {
        frustum.SetOrthographic(-v->half[0], v->half[0], -v->half[1], v->half[1], v->near, far);
    } else {
        frustum.SetWindow(GfRange2d(GfVec2d(-v->half[0], -v->half[1]),
                                    GfVec2d(v->half[0], v->half[1])));
        frustum.SetNearFar(GfRange1d(v->near, far));
        // A perspective frustum's window lies at distance 1.
        frustum.SetProjectionType(GfFrustum::Perspective);
    }
    v->projection = frustum.ComputeProjectionMatrix();
}

// ------------------------------------------------------------ the session

// Linear 0..1 to 8-bit sRGB.
struct SrgbTable {
    uint8_t value[4097];
    SrgbTable() {
        for (int i = 0; i <= 4096; ++i) {
            const double c = i / 4096.0;
            const double s = c <= 0.0031308 ? 12.92 * c : 1.055 * std::pow(c, 1.0 / 2.4) - 0.055;
            value[i] = uint8_t(std::lround(std::clamp(s, 0.0, 1.0) * 255.0));
        }
    }
    uint8_t operator()(float linear) const {
        if (!(linear > 0.0f)) return 0;
        if (linear >= 1.0f) return 255;
        return value[int(linear * 4096.0f + 0.5f)];
    }
};

// Run `rows(begin, end)` over 0..count on a few threads (pixel
// conversion of a whole picture; the helper doesn't link TBB itself).
template <typename F>
void parallel_rows(size_t count, F rows) {
    const size_t threads =
        std::clamp<size_t>(std::thread::hardware_concurrency(), 1, 8);
    if (threads == 1 || count < 64) {
        rows(0, count);
        return;
    }
    std::vector<std::thread> pool;
    const size_t step = (count + threads - 1) / threads;
    for (size_t begin = 0; begin < count; begin += step) {
        pool.emplace_back(rows, begin, std::min(count, begin + step));
    }
    for (std::thread& t : pool) t.join();
}

float value_at(const uint8_t* data, HdFormat component, size_t i) {
    switch (component) {
        case HdFormatFloat32: return reinterpret_cast<const float*>(data)[i];
        case HdFormatFloat16: return float(reinterpret_cast<const GfHalf*>(data)[i]);
        case HdFormatUNorm8: return data[i] / 255.0f;
        default: return 0.0f;
    }
}

class Session {
public:
    Session(fs::path folder, Delegate delegate)
        : folder_(std::move(folder)), delegate_(std::move(delegate)), frames_(folder_) {
        if (const char* cache = std::getenv("OPERANDI_KIT_CACHE")) options_.cache_dir = cache;
        options_.picture_limit =
            delegate_.name == "storm" ? storm_picture_limit() : BuildOptions::no_limit;
        options_.for_3delight = delight_workarounds(delegate_.name);
        options_.for_arnold = arnold_workarounds(delegate_.name);
    }

    int run() {
        Inbox inbox;
        std::thread reader(read_commands, &inbox);
        reader.detach();
        std::string gpu_error;
        hgi_ = make_hgi(&gpu_error);
        if (!hgi_) {
            std::cerr << gpu_error << "\n";
            return 1;
        }
        say("status", "Starting " + delegate_.label);
        bool converged = true;
        bool drawn = false;
        const bool storm = delegate_.plugin == TfToken("HdStormRendererPlugin");
        // How long a path tracer keeps being drawn after a change, and the
        // pause between its pictures (about 30 a second at most).
        constexpr auto kSettle = std::chrono::milliseconds(750);
        constexpr auto kPathTracerPause = std::chrono::milliseconds(30);
        auto settle_until = std::chrono::steady_clock::now();
        for (;;) {
            std::deque<JsObject> edits;
            std::optional<JsObject> view;
            {
                std::unique_lock<std::mutex> lock(inbox.mutex);
                // Idle until something changes, unless the last frame
                // wasn't finished (textures still loading).
                inbox.wake.wait(lock, [&] {
                    return inbox.closed || !inbox.edits.empty() || inbox.view ||
                           inbox.paused || (!converged && !paused_ && stage_ready_ && view_ready_);
                });
                if (inbox.closed) return 0;
                edits.swap(inbox.edits);
                view.swap(inbox.view);
                if (inbox.paused) set_paused(*inbox.paused);
                inbox.paused.reset();
            }
            std::string error;
            for (const JsObject& edit : edits) {
                if (!apply(edit, &error)) {
                    say("error", error);
                    error.clear();
                }
                // Its snapshot folder has been read: Operandi may delete it.
                std::cout << "applied: " << uint64_t(number_at(edit, "seq", 0)) << std::endl;
            }
            if (view) {
                if (parse_view(*view, &view_, &error)) {
                    view_ready_ = true;
                } else {
                    say("error", error);
                }
            }
            if (!stage_ready_ || !view_ready_ || paused_) continue;
            // Path tracers (Arnold...) restart in the background after a
            // change and can say "converged" before their first pass of
            // the new scene or view lands: keep drawing for a moment after
            // each change, and don't spin while they work.
            const auto now = std::chrono::steady_clock::now();
            if (!edits.empty() || view) settle_until = now + kSettle;
            if (!draw(&converged, &error)) {
                std::cerr << delegate_.label << ": " << error << "\n";
                return 1;
            }
            if (!storm) {
                if (now < settle_until) converged = false;
                if (!converged) std::this_thread::sleep_for(kPathTracerPause);
            }
            if (!drawn) {
                drawn = true;
                say("status", "");
            }
        }
    }

private:
    // Pause or resume drawing. A renderer that can pause itself (Arnold
    // and other path tracers) keeps its samples; Storm just stops drawing.
    void set_paused(bool paused) {
        if (paused == paused_) return;
        paused_ = paused;
        if (engine_ && engine_->IsPauseRendererSupported()) {
            if (paused) {
                engine_->PauseRenderer();
            } else {
                engine_->ResumeRenderer();
            }
        }
    }

    bool apply(const JsObject& edit, std::string* error) {
        const std::string cmd = string_at(edit, "cmd");
        const uint64_t seq = uint64_t(number_at(edit, "seq", 0));
        Snapshot snapshot;
        const std::string folder = string_at(edit, "snapshot");
        if (!folder.empty() && !read_snapshot(folder, &snapshot, error)) return false;
        if (cmd == "scene") {
            if (folder.empty()) {
                *error = "a scene command needs a snapshot";
                return false;
            }
            BuiltScene built;
            BuildOptions options = options_;
            options.reuse = scene_.stage;
            // No SdfChangeBlock here: prims can't be defined inside one.
            if (!build_stage(snapshot, options, &built, error)) {
                // The stage may be half built: wait for the next scene.
                stage_ready_ = false;
                return false;
            }
            scene_ = std::move(built);
            scene_seq_ = seq;
            stage_ready_ = true;
            if (!engine_) make_engine();
            apply_settings(snapshot);
            lighting_dirty_ = true;
            std::cout << "scene: " << seq << std::endl;
            for (const std::string& note : scene_.notes) say("note", note);
            if (scene_.casts_shadows && hgi_->GetAPIName() == HgiTokens->Metal) {
                say("note", "Storm can't draw shadows on macOS yet (an OpenUSD limit); use "
                            "Cycles for shadows");
            }
            bounds_dirty_ = true;
            return true;
        }
        if (!stage_ready_) {
            *error = "an update came before the scene";
            return false;
        }
        // cmd == "update": the meshes and transforms change in one block
        // (only attributes); lights and the world are made anew after it.
        {
        SdfChangeBlock block;
        if (const JsArray* slots = array_at(edit, "meshes"); slots && !slots->empty()) {
            const JsArray* meshes = array_at(snapshot.json, "meshes");
            if (!meshes || meshes->size() != slots->size()) {
                *error = "an update's meshes don't match its snapshot";
                return false;
            }
            for (size_t k = 0; k < slots->size(); ++k) {
                if (!(*meshes)[k].IsObject() ||
                    !live_update_mesh(snapshot, (*meshes)[k].GetJsObject(),
                                      size_t(number((*slots)[k], -1)), &scene_, error)) {
                    return false;
                }
            }
        }
        if (const JsArray* moves = array_at(edit, "transforms")) {
            for (const JsValue& m : *moves) {
                if (!m.IsArray() || m.GetJsArray().size() != 13) {
                    *error = "a transform needs a mesh number and 12 numbers";
                    return false;
                }
                const JsArray& a = m.GetJsArray();
                double rows[12];
                for (int k = 0; k < 12; ++k) rows[k] = number(a[size_t(k) + 1]);
                if (!live_set_transform(size_t(number(a[0], -1)), ors_matrix(rows), &scene_,
                                        error)) {
                    return false;
                }
            }
        }
        }
        if (flag_at(edit, "lights", false)) {
            live_rebuild_lights(snapshot.json, &scene_);
            lighting_dirty_ = true;
        }
        if (flag_at(edit, "world", false)) {
            live_rebuild_world(snapshot.json, options_, &scene_);
            lighting_dirty_ = true;
        }
        scene_seq_ = seq;
        bounds_dirty_ = true;
        return true;
    }

    void make_engine() {
        UsdImagingGLEngine::Parameters params;
        params.driver = HdDriver{HgiTokens->renderDriver, VtValue(hgi_.get())};
        params.rendererPluginId = delegate_.plugin;
        params.gpuEnabled = true;
        engine_ = std::make_unique<UsdImagingGLEngine>(params);
        engine_->SetEnablePresentation(false);
        engine_->SetRendererAovs({HdAovTokens->color, HdAovTokens->depth});
        GlfSimpleLightVector none;
        GlfSimpleMaterial material;
        // The scene's own lights only, as a final render (F9) has them.
        engine_->SetLightingState(none, material, GfVec4f(0, 0, 0, 1));
    }

    // The scene's own lights, as a final render (F9) has them. A view of a
    // scene with no lights and no world would be black: it gets a light
    // at the camera instead (a modelling convenience, said in a note; a
    // render stays black), as `operandi-hydra usd` previews do.
    void set_lighting() {
        lighting_dirty_ = false;
        bool lights = false;
        for (const UsdPrim& prim : scene_.stage->Traverse()) {
            if (prim.HasAPI<UsdLuxLightAPI>() && prim.IsActive()) {
                lights = true;
                break;
            }
        }
        const UsdPrim world = scene_.stage->GetPrimAtPath(SdfPath("/World/Environment"));
        const bool has_world = world && world.IsActive();
        clear_ = scene_.clear;
        if (!has_world) clear_[3] = 0.0f;
        GlfSimpleLightVector extra;
        GfVec4f ambient(0, 0, 0, 1);
        if (!lights) {
            GlfSimpleLight light;
            light.SetIsCameraSpaceLight(true);
            light.SetPosition(GfVec4f(0, 0, 0, 1));
            extra.push_back(light);
            ambient = GfVec4f(0.05f, 0.05f, 0.05f, 1.0f);
            say("note", "The scene has no lights: the view is lit from the camera (a render "
                        "would be black)");
        }
        GlfSimpleMaterial material;
        engine_->SetLightingState(extra, material, ambient);
    }

    void apply_settings(const Snapshot& snapshot) {
        engine_->SetRendererSetting(TfToken("domeLightCameraVisibility"),
                                    VtValue(scene_.dome_visible));
        if (options_.for_arnold) {
            std::map<std::string, VtValue> own;
            arnold_settings(options_.cache_dir, &own);
            for (const auto& [key, v] : own) engine_->SetRendererSetting(TfToken(key), v);
        }
        const JsObject* render = object_at(snapshot.json, "render");
        const JsObject* settings = render ? object_at(*render, "renderer_settings") : nullptr;
        if (!settings) return;
        const UsdImagingGLRendererSettingsList declared = engine_->GetRendererSettingsList();
        for (const auto& [key, v] : *settings) {
            auto it = std::find_if(declared.begin(), declared.end(),
                                   [&](const UsdImagingGLRendererSetting& s) {
                                       return s.key.GetString() == key;
                                   });
            if (it == declared.end()) continue;
            VtValue typed;
            switch (it->type) {
                case UsdImagingGLRendererSetting::TYPE_FLAG: typed = VtValue(number(v) != 0.0 || (v.IsBool() && v.GetBool())); break;
                case UsdImagingGLRendererSetting::TYPE_INT: typed = VtValue(int(std::lround(number(v)))); break;
                case UsdImagingGLRendererSetting::TYPE_FLOAT: typed = VtValue(float(number(v))); break;
                case UsdImagingGLRendererSetting::TYPE_STRING:
                    if (v.IsString()) typed = VtValue(v.GetString());
                    break;
            }
            if (!typed.IsEmpty()) engine_->SetRendererSetting(it->key, typed);
        }
    }

    bool draw(bool* converged, std::string* error) {
        if (bounds_dirty_) {
            UsdGeomBBoxCache cache(UsdTimeCode::Default(),
                                   {UsdGeomTokens->default_, UsdGeomTokens->render});
            GfRange3d box =
                cache.ComputeWorldBound(scene_.stage->GetPseudoRoot()).ComputeAlignedRange();
            if (box.IsEmpty()) box = GfRange3d(GfVec3d(-1), GfVec3d(1));
            centre_ = box.GetMidpoint();
            radius_ = std::max(box.GetSize().GetLength() * 0.5, 1e-3);
            bounds_dirty_ = false;
        }
        set_projection(&view_, centre_, radius_);
        const int w = view_.width, h = view_.height;
        if (!frames_.ensure(w, h, error)) return false;
        if (w != size_[0] || h != size_[1]) {
            engine_->SetRenderBufferSize(GfVec2i(w, h));
            engine_->SetFraming(CameraUtilFraming(GfRect2i(GfVec2i(0, 0), w, h)));
            size_[0] = w;
            size_[1] = h;
        }
        if (lighting_dirty_) set_lighting();
        engine_->SetCameraState(view_.view, view_.projection);
        UsdImagingGLRenderParams render;
        render.enableLighting = true;
        render.enableSceneLights = true;
        render.enableSceneMaterials = true;
        render.clearColor = clear_;
        render.colorCorrectionMode = HdxColorCorrectionTokens->disabled;
        render.cullStyle = UsdImagingGLCullStyle::CULL_STYLE_NOTHING;
        engine_->Render(scene_.stage->GetPseudoRoot(), render);
        *converged = engine_->IsConverged();
        const int slot = frames_.next_slot();
        frames_.begin(slot);
        if (!read_colour(slot, w, h) || !read_depth(slot, w, h)) {
            *error = delegate_.label + " drew no picture";
            return false;
        }
        frames_.end(slot, w, h, view_.seq, scene_seq_, *converged);
        return true;
    }

    // The colour AOV as premultiplied 8-bit sRGB, top row first.
    bool read_colour(int slot, int w, int h) {
        HdRenderBuffer* buffer = engine_->GetAovRenderBuffer(HdAovTokens->color);
        if (!buffer) return false;
        buffer->Resolve();
        const HdFormat format = buffer->GetFormat();
        const HdFormat component = HdGetComponentFormat(format);
        const size_t n = HdGetComponentCount(format);
        if (int(buffer->GetWidth()) != w || int(buffer->GetHeight()) != h || n < 3) return false;
        const auto* data = static_cast<const uint8_t*>(buffer->Map());
        if (!data) return false;
        uint8_t* out = frames_.colour(slot);
        // Rows in parallel; Hydra's rows start at the bottom.
        parallel_rows(size_t(h), [&](size_t begin, size_t end) {
            for (size_t y = begin; y < end; ++y) {
                const size_t src = (size_t(h) - 1 - y) * size_t(w);
                uint8_t* row = out + y * size_t(w) * 4;
                for (int x = 0; x < w; ++x) {
                    const size_t i = (src + size_t(x)) * n;
                    const float a =
                        n > 3 ? std::clamp(value_at(data, component, i + 3), 0.0f, 1.0f) : 1.0f;
                    if (a >= 0.999f) {
                        for (int c = 0; c < 3; ++c) {
                            row[x * 4 + c] = srgb_(value_at(data, component, i + size_t(c)));
                        }
                        row[x * 4 + 3] = 255;
                        continue;
                    }
                    const float inv = a > 1e-6f ? 1.0f / a : 0.0f;
                    for (int c = 0; c < 3; ++c) {
                        // Hydra's colour is premultiplied; sRGB encodes the
                        // colour itself, then it is premultiplied again.
                        row[x * 4 + c] = uint8_t(
                            srgb_(value_at(data, component, i + size_t(c)) * inv) * a + 0.5f);
                    }
                    row[x * 4 + 3] = uint8_t(a * 255.0f + 0.5f);
                }
            }
        });
        buffer->Unmap();
        return true;
    }

    // The depth AOV as distance along the view axis in metres; nothing
    // drawn is FLT_MAX.
    bool read_depth(int slot, int w, int h) {
        HdRenderBuffer* buffer = engine_->GetAovRenderBuffer(HdAovTokens->depth);
        if (!buffer) return false;
        buffer->Resolve();
        const HdFormat component = HdGetComponentFormat(buffer->GetFormat());
        const size_t n = HdGetComponentCount(buffer->GetFormat());
        if (int(buffer->GetWidth()) != w || int(buffer->GetHeight()) != h || n < 1) return false;
        const auto* data = static_cast<const uint8_t*>(buffer->Map());
        if (!data) return false;
        // Window depth d (0..1, OpenGL-style clip z = 2d - 1) back to the
        // eye's z through the inverse projection: only its third and
        // fourth columns matter for a point on the view axis.
        const GfMatrix4d inv = view_.projection.GetInverse();
        float* out = frames_.depth(slot, w, h);
        parallel_rows(size_t(h), [&](size_t begin, size_t end) {
            for (size_t y = begin; y < end; ++y) {
                const size_t src = (size_t(h) - 1 - y) * size_t(w);
                float* row = out + y * size_t(w);
                for (int x = 0; x < w; ++x) {
                    const float d = value_at(data, component, (src + size_t(x)) * n);
                    if (!(d < 1.0f)) {
                        row[x] = std::numeric_limits<float>::max();
                        continue;
                    }
                    const double z = 2.0 * d - 1.0;
                    const double ez = z * inv[2][2] + inv[3][2];
                    const double ew = z * inv[2][3] + inv[3][3];
                    row[x] = float(-ez / ew);
                }
            }
        });
        buffer->Unmap();
        return true;
    }

    fs::path folder_;
    Delegate delegate_;
    FramesFile frames_;
    BuildOptions options_;
    HgiUniquePtr hgi_;
    std::unique_ptr<UsdImagingGLEngine> engine_;
    bool paused_ = false;
    BuiltScene scene_;
    bool stage_ready_ = false;
    bool view_ready_ = false;
    uint64_t scene_seq_ = 0;
    ViewState view_;
    int size_[2] = {0, 0};
    bool bounds_dirty_ = true;
    bool lighting_dirty_ = true;
    // What's behind everything: the scene's clear, see-through where the
    // scene has no world, so the view's own background shows.
    GfVec4f clear_{0, 0, 0, 0};
    GfVec3d centre_{0};
    double radius_ = 1.0;
    SrgbTable srgb_;
};

}  // namespace

int run_live(const std::string& folder) {
    std::error_code ec;
    fs::create_directories(folder, ec);
    if (!fs::is_directory(folder)) {
        std::cerr << "Hydra: can't use the session folder " << folder << "\n";
        return 1;
    }
    Delegate delegate;
    const char* wanted = std::getenv("OPERANDI_KIT_RENDERER");
    if (!delegate_named(wanted ? wanted : "", &delegate)) {
        std::cerr << "Hydra: no render delegate called " << (wanted ? wanted : "")
                  << " is installed beside the helper\n";
        return 1;
    }
    Session session(folder, delegate);
    return session.run();
}

}  // namespace operandi_hydra
