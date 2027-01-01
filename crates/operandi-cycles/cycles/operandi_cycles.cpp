/* Operandi's bridge into Cycles: build a small Cycles scene (meshes and
 * their materials, a camera, lights and a uniform sky), render it (or a
 * region of it), report progress while it runs, and copy the pixels out.
 * See operandi_cycles.h. */

#include "operandi_cycles.h"

#include <algorithm>
#include <cctype>
#include <cfloat>
#include <cmath>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <utility>
#include <exception>
#include <map>
#include <mutex>
#include <stdexcept>
#include <string>
#include <thread>
#include <tuple>

#include "device/device.h"
#include "scene/attribute.h"
#include "scene/background.h"
#include "scene/bake.h"
#include "scene/camera.h"
#include "scene/film.h"
#include "scene/hair.h"
#include "scene/light.h"
#include "scene/mesh.h"
#include "scene/object.h"
#include "scene/pass.h"
#include "scene/scene.h"
#include "scene/shader.h"
#include "scene/shader_graph.h"
#include "scene/shader_nodes.h"
#include "session/buffers.h"
#include "session/display_driver.h"
#include "util/time.h"
#include "session/output_driver.h"
#include "session/session.h"
#include "scene/integrator.h"
#include "scene/volume.h"
#if defined(WITH_OPENVDB) && defined(WITH_NANOVDB)
#  include "scene/image_vdb.h"
#  include <openvdb/io/File.h>
#  include <openvdb/tools/Dense.h>
#endif
#include "util/colorspace.h"
#include "util/path.h"

#include <filesystem>
#include "util/set.h"
#include "util/string.h"
#include "util/transform.h"
#include "util/version.h"

using namespace ccl;

#if defined(__APPLE__)
uint64_t operandi_metal_registry_id(int device_index);
#endif

namespace {

void set_error(char *error, size_t error_len, const std::string &message)
{
  if (error == nullptr || error_len == 0) {
    return;
  }
  std::snprintf(error, error_len, "%s", message.c_str());
}

/* The colour space a picture is read in. Never Cycles' "auto": in this
 * build it reads 8-bit pictures as plain numbers, so colour maps came out
 * pale. Data maps (roughness, metal, heights, normals) stay as numbers;
 * float pictures (EXR, HDR, PFM) are already linear; every other picture
 * (JPEG, PNG, 16-bit TIFF...) is sRGB-encoded and decoded to linear. */
ustring picture_colorspace(const char *path, const uint32_t space)
{
  /* A Colorspace other than Default (RP-02) wins over the file type. */
  switch (space) {
    case OC_IMAGE_SPACE_DATA:
      return u_colorspace_data;
    case OC_IMAGE_SPACE_SRGB:
      return u_colorspace_srgb;
    case OC_IMAGE_SPACE_LINEAR:
      return u_colorspace_scene_linear;
    default:
      break;
  }
  std::string ext = path != nullptr ? path : "";
  const size_t dot = ext.find_last_of('.');
  ext = dot == std::string::npos ? std::string() : ext.substr(dot + 1);
  std::transform(ext.begin(), ext.end(), ext.begin(), [](unsigned char c) {
    return char(std::tolower(c));
  });
  if (ext == "exr" || ext == "hdr" || ext == "pfm") {
    return u_colorspace_scene_linear;
  }
  return u_colorspace_srgb;
}

float3 f3(const float v[3])
{
  return make_float3(v[0], v[1], v[2]);
}

uint32_t load_command(const OcControl *control)
{
  if (control == nullptr || control->command == nullptr) {
    return OC_RUN;
  }
#if defined(_MSC_VER)
  return *reinterpret_cast<const volatile uint32_t *>(control->command);
#else
  return __atomic_load_n(control->command, __ATOMIC_ACQUIRE);
#endif
}

/* The rendered area (the region, or the whole picture): Cycles' tiles are
 * gathered into it top-row-first, shown while rendering through
 * OcControl.on_preview, and copied into the picture when finished. */
class BufferOutputDriver : public OutputDriver {
 public:
  BufferOutputDriver(
      float *out, int full_width, int x, int y, int width, int height, const OcControl *control)
  {
    retarget(out, full_width, x, y, width, height, control);
  }

  /* Points the driver at the next render's picture (a kept session renders
   * many times through one driver). */
  void retarget(
      float *out, int full_width, int x, int y, int width, int height, const OcControl *control)
  {
    out_ = out;
    full_width_ = full_width;
    x_ = x;
    y_ = y;
    width_ = width;
    height_ = height;
    control_ = control;
    area_.assign(size_t(width) * height * 4, 0.0f);
    written = false;
    groups.clear();
    bake = OcBake{};
  }

  /* Tells Cycles which point of the baked mesh each pixel of the tile
   * shows (OcSettings.bake). */
  bool read_render_tile(const Tile &tile) override
  {
    if (bake.triangles == nullptr || bake.weights == nullptr || bake.spread == nullptr ||
        tile.offset.x < 0 || tile.offset.y < 0 || tile.offset.x + tile.size.x > width_ ||
        tile.offset.y + tile.size.y > height_)
    {
      return false;
    }
    const size_t pixels = size_t(tile.size.x) * tile.size.y;
    vector<float> primitive(pixels * 3);
    vector<float> differential(pixels * 4);
    size_t to = 0;
    for (int y = 0; y < tile.size.y; y++) {
      /* Cycles' rows run bottom first, the caller's top first. */
      const int top_row = height_ - 1 - (tile.offset.y + y);
      size_t from = size_t(top_row) * width_ + tile.offset.x;
      for (int x = 0; x < tile.size.x; x++, from++, to++) {
        primitive[to * 3] = bake.weights[from * 2];
        primitive[to * 3 + 1] = bake.weights[from * 2 + 1];
        /* The kernel reads the index's bits; -1 marks an empty pixel. */
        primitive[to * 3 + 2] = __int_as_float(bake.triangles[from]);
        std::memcpy(&differential[to * 4], bake.spread + from * 4, 4 * sizeof(float));
      }
    }
    return tile.set_pass_pixels("BakePrimitive", 3, primitive.data()) &&
           tile.set_pass_pixels("BakeDifferential", 4, differential.data());
  }

  bool update_render_tile(const Tile &tile) override
  {
    report_tile(tile);
    if (control_ == nullptr || control_->on_preview == nullptr || !gather(tile)) {
      return false;
    }
    control_->on_preview(control_->user, area_.data(), uint32_t(width_), uint32_t(height_));
    return true;
  }

  void write_render_tile(const Tile &tile) override
  {
    if (!gather(tile)) {
      return;
    }
    const size_t row = size_t(width_) * 4;
    for (int y = 0; y < height_; y++) {
      std::memcpy(out_ + (size_t(y_ + y) * full_width_ + x_) * 4,
                  area_.data() + size_t(y) * row,
                  row * sizeof(float));
    }
    /* Light-group passes, into their own pictures. */
    vector<float> group_area(area_.size());
    for (const auto &[name, out] : groups) {
      if (!gather_pass(tile, name.c_str(), group_area)) {
        continue;
      }
      for (int y = 0; y < height_; y++) {
        std::memcpy(out + (size_t(y_ + y) * full_width_ + x_) * 4,
                    group_area.data() + size_t(y) * row,
                    row * sizeof(float));
      }
    }
    if (control_ != nullptr && control_->on_preview != nullptr) {
      control_->on_preview(control_->user, area_.data(), uint32_t(width_), uint32_t(height_));
    }
    if (control_ != nullptr && control_->on_tile != nullptr) {
      control_->on_tile(control_->user, 0, 0, 0, 0);
    }
    written = true;
  }

  bool written = false;
  /* Light-group pass names and where each picture goes. */
  vector<std::pair<std::string, float *>> groups;
  /* The bake this render is; triangles NULL for an ordinary render. */
  OcBake bake = {};

 private:
  /* Tells the caller which tile is rendering, in the whole picture's
   * top-left pixels, when the rendered area is split into tiles. */
  void report_tile(const Tile &tile)
  {
    if (control_ == nullptr || control_->on_tile == nullptr) {
      return;
    }
    const bool whole = tile.size.x >= width_ && tile.size.y >= height_;
    if (whole) {
      control_->on_tile(control_->user, 0, 0, 0, 0);
      return;
    }
    const int top = height_ - (tile.offset.y + tile.size.y);
    control_->on_tile(control_->user,
                      uint32_t(x_ + tile.offset.x),
                      uint32_t(y_ + top),
                      uint32_t(tile.size.x),
                      uint32_t(tile.size.y));
  }

  bool gather(const Tile &tile)
  {
    return gather_pass(tile, "combined", area_);
  }

  /* Copies one tile's pass (rows bottom-first, offset from the area's
   * bottom-left corner) into `area`. */
  bool gather_pass(const Tile &tile, const char *pass, vector<float> &area)
  {
    if (tile.full_size.x != width_ || tile.full_size.y != height_ || tile.offset.x < 0 ||
        tile.offset.y < 0 || tile.offset.x + tile.size.x > width_ ||
        tile.offset.y + tile.size.y > height_)
    {
      return false;
    }
    vector<float> pixels(size_t(tile.size.x) * tile.size.y * 4);
    if (!tile.get_pass_pixels(pass, 4, pixels.data())) {
      return false;
    }
    const size_t tile_row = size_t(tile.size.x) * 4;
    for (int y = 0; y < tile.size.y; y++) {
      const int top_row = height_ - 1 - (tile.offset.y + y);
      std::memcpy(area.data() + (size_t(top_row) * width_ + tile.offset.x) * 4,
                  pixels.data() + size_t(y) * tile_row,
                  tile_row * sizeof(float));
    }
    return true;
  }

  float *out_ = nullptr;
  int full_width_ = 0;
  int x_ = 0;
  int y_ = 0;
  int width_ = 0;
  int height_ = 0;
  const OcControl *control_ = nullptr;
  vector<float> area_;
};

/* A rotation whose -Z axis points along dir (how Cycles aims a sun). */
Transform aim_along(const float3 dir)
{
  const float3 z = -normalize(dir);
  const float3 seed = fabsf(z.y) < 0.99f ? make_float3(0.0f, 1.0f, 0.0f) :
                                           make_float3(1.0f, 0.0f, 0.0f);
  const float3 x = normalize(cross(seed, z));
  const float3 y = cross(z, x);
  return make_transform(x.x, y.x, z.x, 0.0f, x.y, y.y, z.y, 0.0f, x.z, y.z, z.z, 0.0f);
}

/* Principled BSDF socket per OC_INPUT_* (operandi_cycles.h). */
const char *const INPUT_NAMES[OC_INPUT_COUNT] = {
    "Base Color",
    "Metallic",
    "Roughness",
    "IOR",
    "Alpha",
    "Diffuse Roughness",
    "Subsurface Weight",
    "Subsurface Radius",
    "Subsurface Scale",
    "Specular IOR Level",
    "Specular Tint",
    "Anisotropic",
    "Transmission Weight",
    "Sheen Weight",
    "Coat Weight",
    "Coat Roughness",
    "Emission Color",
    "Emission Strength",
    "Subsurface Anisotropy",
    "Coat Tint",
    "Coat IOR",
    "Sheen Tint",
    "Sheen Roughness",
    "Thin Film Thickness",
    "Thin Film IOR",
    "Transmission Dispersion Scale",
    "Transmission Dispersion Abbe Number",
};

/* Builds a shader tree surface: its nodes in order, then the principled
 * inputs they feed. Constants are set on the sockets directly. */
/* A light's visible beam (OcSurface.volume): volume scatter only. */
Shader *build_volume(Scene *scene, const OcSurface &src)
{
  unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
  GeometryNode *geometry = graph->create_node<GeometryNode>();
  VectorMathNode *offset = graph->create_node<VectorMathNode>();
  offset->set_math_type(NODE_VECTOR_MATH_SUBTRACT);
  graph->connect(geometry->output("Position"), offset->input("Vector1"));
  offset->set_vector2(f3(src.volume_origin));
  VectorMathNode *distance = graph->create_node<VectorMathNode>();
  distance->set_math_type(NODE_VECTOR_MATH_LENGTH);
  graph->connect(offset->output("Vector"), distance->input("Vector1"));
  MathNode *fade = graph->create_node<MathNode>();
  fade->set_math_type(NODE_MATH_POWER);
  fade->set_value1(1.0f - src.volume_attenuation);
  graph->connect(distance->output("Value"), fade->input("Value2"));
  MathNode *density = graph->create_node<MathNode>();
  density->set_math_type(NODE_MATH_MULTIPLY);
  density->set_value2(src.volume_density);
  graph->connect(fade->output("Value"), density->input("Value1"));
  ScatterVolumeNode *scatter = graph->create_node<ScatterVolumeNode>();
  scatter->set_color(f3(src.volume_color));
  graph->connect(density->output("Value"), scatter->input("Density"));
  graph->connect(scatter->output("Volume"), graph->output()->input("Volume"));
  Shader *shader = scene->create_node<Shader>();
  shader->set_graph(std::move(graph));
  shader->tag_update(scene);
  return shader;
}

/* Procedural patterns (OC_EXPR_PATTERN) and Bias/Gain, built from stock
 * Math and Noise Texture nodes so every device renders them. Each follows
 * operandi-core's procedural.rs step for step. */

/* A float in the graph: a node output, or a constant when `out` is null. */
struct Val {
  ShaderOutput *out = nullptr;
  float k = 0.0f;
};

struct PatternBuilder {
  ShaderGraph *graph;

  static Val c(float v)
  {
    return Val{nullptr, v};
  }
  void put(ShaderInput *in, Val v, MathNode *m, int slot)
  {
    if (v.out != nullptr) {
      graph->connect(v.out, in);
    }
    else if (slot == 0) {
      m->set_value1(v.k);
    }
    else if (slot == 1) {
      m->set_value2(v.k);
    }
    else {
      m->set_value3(v.k);
    }
  }
  Val op(NodeMathType type, Val a, Val b = c(0.0f), Val d = c(0.0f), bool clamp = false)
  {
    MathNode *m = graph->create_node<MathNode>();
    m->set_math_type(type);
    m->set_use_clamp(clamp);
    put(m->input("Value1"), a, m, 0);
    put(m->input("Value2"), b, m, 1);
    put(m->input("Value3"), d, m, 2);
    return Val{m->output("Value"), 0.0f};
  }
  Val add(Val a, Val b)
  {
    return op(NODE_MATH_ADD, a, b);
  }
  Val sub(Val a, Val b)
  {
    return op(NODE_MATH_SUBTRACT, a, b);
  }
  Val mul(Val a, Val b)
  {
    return op(NODE_MATH_MULTIPLY, a, b);
  }
  /* a * m + k */
  Val madd(Val a, float m, float k, bool clamp = false)
  {
    return op(NODE_MATH_MULTIPLY_ADD, a, c(m), c(k), clamp);
  }
  Val clamp01(Val a)
  {
    return op(NODE_MATH_ADD, a, c(0.0f), c(0.0f), true);
  }
  Val floor_(Val a)
  {
    return op(NODE_MATH_FLOOR, a);
  }
  Val fract(Val a)
  {
    return op(NODE_MATH_FRACTION, a);
  }
  Val abs_(Val a)
  {
    return op(NODE_MATH_ABSOLUTE, a);
  }
  Val min_(Val a, Val b)
  {
    return op(NODE_MATH_MINIMUM, a, b);
  }
  Val max_(Val a, Val b)
  {
    return op(NODE_MATH_MAXIMUM, a, b);
  }
  Val modulo(Val a, float b)
  {
    return op(NODE_MATH_FLOORED_MODULO, a, c(b));
  }
  Val round_(Val a)
  {
    return floor_(add(a, c(0.5f)));
  }
  Val hypot2(Val a, Val b)
  {
    return op(NODE_MATH_SQRT, add(mul(a, a), mul(b, b)));
  }
  /* 0 below e0, 1 above e1, smoothstep between; a hard step at e0 when the
   * ramp has no width (x <= e0 gives 0). */
  Val smoothstep(float e0, float e1, Val x)
  {
    if (e1 <= e0) {
      return op(NODE_MATH_GREATER_THAN, x, c(e0));
    }
    const float s = 1.0f / (e1 - e0);
    Val t = madd(x, s, -e0 * s, true);
    return mul(mul(t, t), madd(t, -2.0f, 3.0f));
  }
  /* procedural.rs soft_parity */
  Val soft_parity(Val x, float width)
  {
    Val p = mul(x, c(2.0f));
    Val fl = floor_(p);
    Val sign = madd(fract(mul(fl, c(0.5f))), -4.0f, 1.0f);
    Val f = sub(p, fl);
    Val d = min_(f, sub(c(1.0f), f));
    return mul(sign, smoothstep(0.0f, width * 0.5f, d));
  }
  Val line_dist(Val x)
  {
    return abs_(sub(fract(x), c(0.5f)));
  }
  Val line_cover(Val d, float half, float transition)
  {
    return sub(c(1.0f), smoothstep(half - transition * 0.5f, half + transition * 0.5f, d));
  }
  /* procedural.rs hex_edge_dist */
  Val hex_edge_dist(Val u, Val v)
  {
    const float r1 = sqrtf(3.0f), h0 = 0.5f, h1 = sqrtf(3.0f) * 0.5f;
    Val ax = sub(modulo(u, 1.0f), c(h0));
    Val ay = sub(modulo(v, r1), c(h1));
    Val bx = sub(modulo(sub(u, c(h0)), 1.0f), c(h0));
    Val by = sub(modulo(sub(v, c(h1)), r1), c(h1));
    Val da = add(mul(ax, ax), mul(ay, ay));
    Val db = add(mul(bx, bx), mul(by, by));
    Val pick_a = op(NODE_MATH_LESS_THAN, da, db);
    Val gx = abs_(add(bx, mul(pick_a, sub(ax, bx))));
    Val gy = abs_(add(by, mul(pick_a, sub(ay, by))));
    Val dist = max_(gx, add(mul(gx, c(0.5f)), mul(gy, c(h1))));
    return sub(c(0.5f), dist);
  }

  /* A vector's three components. */
  void xyz(ShaderOutput *vector, Val out[3])
  {
    SeparateXYZNode *sep = graph->create_node<SeparateXYZNode>();
    graph->connect(vector, sep->input("Vector"));
    out[0] = Val{sep->output("X")};
    out[1] = Val{sep->output("Y")};
    out[2] = Val{sep->output("Z")};
  }
  ShaderOutput *combine(Val x, Val y, Val z)
  {
    CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
    const char *names[3] = {"X", "Y", "Z"};
    Val v[3] = {x, y, z};
    for (int k = 0; k < 3; k++) {
      if (v[k].out != nullptr) {
        graph->connect(v[k].out, xyz->input(names[k]));
      }
      else {
        xyz->input(names[k])->set(v[k].k);
      }
    }
    return xyz->output("Vector");
  }
  /* shader_eval::wrap_coords, then ((u0, v0) + centre) * repeat. */
  ShaderOutput *wrap(ShaderOutput *vector, uint32_t mode, const float *value)
  {
    Val l[3];
    xyz(vector, l);
    const int axis = int(mode & 3), from = (axis + 1) % 3, toward = (axis + 2) % 3;
    Val u0 = mul(op(NODE_MATH_ARCTAN2, l[toward], l[from]), c(1.0f / (2.0f * float(M_PI))));
    Val v0 = (mode & 4) ? mul(op(NODE_MATH_ARCTAN2, l[axis], hypot2(l[from], l[toward])),
                              c(1.0f / float(M_PI))) :
                          l[axis];
    return combine(madd(u0, value[1], value[0] * value[1]),
                   madd(v0, value[2], value[0] * value[2]),
                   c(0.0f));
  }
  /* shader_eval::probe_coords: Light Probe (mirror ball) coordinates of locator
   * vector a, the Projection Axis (mode) the picture's up; x repeat value[0..2]. */
  ShaderOutput *probe(ShaderOutput *vector, uint32_t mode, const float *value)
  {
    Val l[3];
    xyz(vector, l);
    const int axis = int(mode & 3);
    ShaderOutput *frame = combine(l[(axis + 2) % 3], l[axis], l[(axis + 1) % 3]);
    VectorMathNode *unit = graph->create_node<VectorMathNode>();
    unit->set_math_type(NODE_VECTOR_MATH_NORMALIZE);
    graph->connect(frame, unit->input("Vector1"));
    VectorMathNode *half = graph->create_node<VectorMathNode>();
    half->set_math_type(NODE_VECTOR_MATH_ADD);
    graph->connect(unit->output("Vector"), half->input("Vector1"));
    half->set_vector2(make_float3(0.0f, 0.0f, 1.0f));
    VectorMathNode *n = graph->create_node<VectorMathNode>();
    n->set_math_type(NODE_VECTOR_MATH_NORMALIZE);
    graph->connect(half->output("Vector"), n->input("Vector1"));
    Val d[3];
    xyz(n->output("Vector"), d);
    return combine(madd(d[0], 0.5f * value[0], 0.5f * value[0]),
                   madd(d[1], 0.5f * value[1], 0.5f * value[1]),
                   c(0.0f));
  }
  /* The world normal through a 3x3 matrix, normalised. */
  ShaderOutput *normal(const float *m)
  {
    GeometryNode *geo = graph->create_node<GeometryNode>();
    Val r[3];
    for (int k = 0; k < 3; k++) {
      VectorMathNode *dot = graph->create_node<VectorMathNode>();
      dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
      graph->connect(geo->output("Normal"), dot->input("Vector1"));
      dot->set_vector2(make_float3(m[k * 3], m[k * 3 + 1], m[k * 3 + 2]));
      r[k] = Val{dot->output("Value")};
    }
    VectorMathNode *unit = graph->create_node<VectorMathNode>();
    unit->set_math_type(NODE_VECTOR_MATH_NORMALIZE);
    graph->connect(combine(r[0], r[1], r[2]), unit->input("Vector1"));
    return unit->output("Vector");
  }
  /* shader_eval::face_weight */
  ShaderOutput *face_weight(ShaderOutput *normal, uint32_t mode, float k)
  {
    Val n[3];
    xyz(normal, n);
    Val a[3] = {abs_(n[0]), abs_(n[1]), abs_(n[2])};
    const int face = int(mode & 7), kind = int(mode >> 3);
    Val w;
    if (kind == 2) {
      Val p[3];
      for (int i = 0; i < 3; i++) {
        p[i] = op(NODE_MATH_POWER, a[i], c(k));
      }
      Val total = op(NODE_MATH_MAXIMUM, add(add(p[0], p[1]), p[2]), c(1e-12f));
      w = op(NODE_MATH_DIVIDE, p[std::min(face, 2)], total);
    }
    else {
      /* X on ties with Y or Z, Y on ties with Z. */
      auto not_less = [&](Val x, Val y) { return sub(c(1.0f), op(NODE_MATH_LESS_THAN, x, y)); };
      Val dom[3] = {
          mul(not_less(a[0], a[1]), not_less(a[0], a[2])),
          mul(op(NODE_MATH_GREATER_THAN, a[1], a[0]), not_less(a[1], a[2])),
          mul(op(NODE_MATH_GREATER_THAN, a[2], a[0]), op(NODE_MATH_GREATER_THAN, a[2], a[1])),
      };
      const int axis = face % 3;
      w = dom[axis];
      if (kind == 0) {
        Val positive = sub(c(1.0f), op(NODE_MATH_LESS_THAN, n[axis], c(0.0f)));
        w = mul(w, face < 3 ? positive : sub(c(1.0f), positive));
      }
    }
    if (w.out == nullptr) {
      w = add(w, c(0.0f));
    }
    return w.out;
  }
  ShaderOutput *facing(ShaderOutput *normal, uint32_t axis)
  {
    Val n[3];
    xyz(normal, n);
    return op(NODE_MATH_GREATER_THAN, n[std::min(axis, 2u)], c(0.0f)).out;
  }
  /* shader_eval::falloff */
  ShaderOutput *falloff(ShaderOutput *vector, uint32_t kind, const float *f)
  {
    Val l[3];
    xyz(vector, l);
    Val d[3];
    for (int i = 0; i < 3; i++) {
      d[i] = abs_(mul(l[i], c(f[i])));
    }
    Val reach;
    switch (kind) {
      case 1:
        reach = op(NODE_MATH_SQRT, add(add(mul(d[0], d[0]), mul(d[1], d[1])), mul(d[2], d[2])));
        break;
      case 2:
      case 3:
      case 4:
        reach = d[kind - 2];
        break;
      default:
        reach = max_(max_(d[0], d[1]), d[2]);
        break;
    }
    return madd(reach, -1.0f, 1.0f, true).out;
  }

  /* procedural.rs ripple_hash */
  static uint32_t ripple_hash(uint32_t x)
  {
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    return x ^ (x >> 16);
  }
  /* Noise Texture, one octave, signed (-1..1). */
  Val snoise(ShaderOutput *vector, float scale)
  {
    NoiseTextureNode *n = graph->create_node<NoiseTextureNode>();
    n->set_dimensions(3);
    n->set_use_normalize(true);
    n->set_detail(0.0f);
    n->set_scale(scale);
    graph->connect(vector, n->input("Vector"));
    return madd(Val{n->output("Fac")}, 2.0f, -1.0f);
  }
  VoronoiTextureNode *voronoi(ShaderOutput *vector,
                              float scale,
                              NodeVoronoiFeature feature,
                              int dimensions = 3,
                              float randomness = 1.0f)
  {
    VoronoiTextureNode *v = graph->create_node<VoronoiTextureNode>();
    v->set_dimensions(dimensions);
    v->set_feature(feature);
    v->set_scale(scale);
    v->set_randomness(randomness);
    graph->connect(vector, v->input("Vector"));
    return v;
  }
  /* procedural.rs yarn_height, for one direction of yarn */
  Val yarn(Val across, Val along, float over, float width, float roundness)
  {
    Val cell = floor_(across);
    Val t = mul(abs_(sub(sub(across, cell), c(0.5f))),
                c(1.0f / std::max(width * 0.5f, 1e-6f)));
    Val on = op(NODE_MATH_LESS_THAN, t, c(1.0f));
    Val odd = sub(cell, mul(c(2.0f), floor_(mul(cell, c(0.5f)))));
    Val wave = mul(madd(odd, -2.0f * over, over),
                   op(NODE_MATH_SINE, mul(along, c(float(M_PI)))));
    const float inv_round = 1.0f / std::max(roundness, 1e-6f);
    Val s = max_(madd(t, inv_round, (roundness - 1.0f) * inv_round), c(0.0f));
    Val edge = sub(c(1.0f), op(NODE_MATH_SQRT, max_(sub(c(1.0f), mul(s, s)), c(0.0f))));
    Val height = add(madd(wave, 0.25f, 0.75f), mul(edge, c(-roundness * width)));
    return mul(on, height);
  }
  /* procedural.rs yarn_height */
  Val yarn_height(Val u, Val v, float width, float roundness)
  {
    Val pu = mul(u, c(2.0f)), pv = mul(v, c(2.0f));
    Val upright = yarn(pu, pv, 1.0f, width, roundness);
    Val flat = yarn(pv, pu, -1.0f, width, roundness);
    return max_(max_(upright, flat), c(0.0f));
  }
  /* procedural.rs weave_shade */
  Val weave_shade(Val u, Val v, float width, float roundness)
  {
    Val pu = mul(u, c(2.0f)), pv = mul(v, c(2.0f));
    Val fu = fract(pu), fv = fract(pv);
    Val sum = add(floor_(pu), floor_(pv));
    Val top_h = op(NODE_MATH_LESS_THAN, sub(sum, mul(c(2.0f), floor_(mul(sum, c(0.5f))))), c(0.5f));
    const float inv_half = 1.0f / std::max(width * 0.5f, 1e-6f);
    Val xh = mul(abs_(sub(fv, c(0.5f))), c(inv_half));
    Val xv = mul(abs_(sub(fu, c(0.5f))), c(inv_half));
    Val in_h = op(NODE_MATH_LESS_THAN, xh, c(1.0f));
    Val in_v = op(NODE_MATH_LESS_THAN, xv, c(1.0f));
    auto profile = [&](Val x) {
      Val tube = op(NODE_MATH_SQRT, max_(sub(c(1.0f), mul(x, x)), c(0.0f)));
      return madd(sub(tube, c(1.0f)), roundness, 1.0f);
    };
    Val not_top = sub(c(1.0f), top_h);
    Val sel_h = mul(in_h, add(top_h, mul(not_top, sub(c(1.0f), in_v))));
    Val sel_v = mul(in_v, add(not_top, mul(top_h, sub(c(1.0f), in_h))));
    return add(mul(sel_h, profile(xh)), mul(sel_v, profile(xv)));
  }
  /* Pattern::cell_random: three randoms per cell (white noise of the cell's
   * id; Cellular: the Voronoi cell colour). */
  ShaderOutput *cell_random(ShaderOutput *vector, uint32_t mode, const float *p)
  {
    if (mode == 4) {
      return voronoi(vector, 1.0f, NODE_VORONOI_F1)->output("Color");
    }
    if (mode == 9) {
      const bool solid = p[5] != 0.0f;
      return voronoi(poisson_input(vector, int(p[1]), solid), p[4], NODE_VORONOI_F1, solid ? 3 : 2, p[10])
          ->output("Color");
    }
    Val l[3];
    xyz(vector, l);
    const int sub_type = int(p[0]);
    const int axis = int(p[1]);
    const Val u = axis == 0 ? mul(l[2], c(-1.0f)) : l[0];
    const Val v = axis == 1 ? mul(l[2], c(-1.0f)) : l[1];
    Val id[3] = {c(0.0f), c(0.0f), c(0.0f)};
    if (mode == 0) { /* Checker */
      if (sub_type == 1) {
        for (int k = 0; k < 3; k++) {
          id[k] = floor_(mul(l[k], c(2.0f)));
        }
      }
      else {
        id[0] = floor_(mul(u, c(2.0f)));
        id[1] = floor_(mul(v, c(2.0f)));
      }
    }
    else if (mode == 1) { /* Grid */
      switch (sub_type) {
        case 1:
          id[0] = round_(u);
          break;
        case 2:
          id[0] = round_(u);
          id[1] = round_(v);
          id[2] = op(NODE_MATH_GREATER_THAN, fract(add(sub(u, v), c(0.5f))), c(0.5f));
          break;
        case 3: {
          /* the hexagonal cell's centre (procedural.rs hex_centre) */
          const float r1 = sqrtf(3.0f), h0 = 0.5f, h1 = sqrtf(3.0f) * 0.5f;
          Val ax = sub(modulo(u, 1.0f), c(h0));
          Val ay = sub(modulo(v, r1), c(h1));
          Val bx = sub(modulo(sub(u, c(h0)), 1.0f), c(h0));
          Val by = sub(modulo(sub(v, c(h1)), r1), c(h1));
          Val pick_a = op(NODE_MATH_LESS_THAN, add(mul(ax, ax), mul(ay, ay)),
                          add(mul(bx, bx), mul(by, by)));
          Val gx = add(bx, mul(pick_a, sub(ax, bx)));
          Val gy = add(by, mul(pick_a, sub(ay, by)));
          id[0] = round_(mul(sub(u, gx), c(2.0f)));
          id[1] = round_(mul(sub(v, gy), c(2.0f / r1)));
          break;
        }
        case 4:
          for (int k = 0; k < 3; k++) {
            id[k] = round_(l[k]);
          }
          break;
        default:
          id[0] = round_(u);
          id[1] = round_(v);
          break;
      }
    }
    else { /* Dots */
      if (sub_type == 2) {
        for (int k = 0; k < 3; k++) {
          id[k] = round_(l[k]);
        }
      }
      else if (sub_type == 1) {
        Val row = round_(v);
        Val shift = mul(c(0.5f), sub(row, mul(c(2.0f), floor_(mul(row, c(0.5f))))));
        id[0] = round_(sub(u, shift));
        id[1] = row;
      }
      else {
        id[0] = round_(u);
        id[1] = round_(v);
      }
    }
    WhiteNoiseTextureNode *noise = graph->create_node<WhiteNoiseTextureNode>();
    noise->set_dimensions(3);
    graph->connect(combine(id[0], id[1], id[2]), noise->input("Vector"));
    return noise->output("Color");
  }
  /* Poisson Cells read the in-plane coordinates (2D) or the full point. */
  ShaderOutput *poisson_input(ShaderOutput *vector, int axis, bool solid)
  {
    if (solid) {
      return vector;
    }
    Val l[3];
    xyz(vector, l);
    const Val u = axis == 0 ? mul(l[2], c(-1.0f)) : l[0];
    const Val v = axis == 1 ? mul(l[2], c(-1.0f)) : l[1];
    return combine(u, v, c(0.0f));
  }

  /* shader_eval::hsv_vary through Cycles' Hue/Saturation/Value node. */
  ShaderOutput *hsv_vary(ShaderOutput *color, ShaderOutput *random, const float *a)
  {
    Val r[3];
    xyz(random, r);
    HSVNode *hsv = graph->create_node<HSVNode>();
    graph->connect(color, hsv->input("Color"));
    auto set = [&](const char *name, Val v) {
      if (v.out != nullptr) {
        graph->connect(v.out, hsv->input(name));
      }
      else {
        hsv->input(name)->set(v.k);
      }
    };
    set("Value", madd(r[0], -a[0], 1.0f));
    set("Hue", madd(r[1], a[1], 0.5f - 0.5f * a[1]));
    set("Saturation", madd(r[2], -a[2], 1.0f));
    hsv->set_fac(1.0f);
    return hsv->output("Color");
  }

  ShaderOutput *pattern(ShaderOutput *vector, uint32_t mode, const float *p)
  {
    SeparateXYZNode *sep = graph->create_node<SeparateXYZNode>();
    graph->connect(vector, sep->input("Vector"));
    const Val x{sep->output("X")}, y{sep->output("Y")}, z{sep->output("Z")};
    const int sub_type = int(p[0]);
    const int axis = int(p[1]);
    /* The plane perpendicular to the axis: X (-z, y), Y (x, -z), Z (x, y). */
    const Val u = axis == 0 ? mul(z, c(-1.0f)) : x;
    const Val v = axis == 1 ? mul(z, c(-1.0f)) : y;
    Val t;
    switch (mode) {
      case 0: { /* Checker */
        const float w = p[2];
        Val s = sub_type == 1 ? mul(mul(soft_parity(x, w), soft_parity(y, w)), soft_parity(z, w)) :
                                mul(soft_parity(u, w), soft_parity(v, w));
        t = madd(s, 0.5f, 0.5f);
        break;
      }
      case 1: { /* Grid */
        const float half = p[2] * 0.5f, tr = p[3];
        auto cover = [&](Val d) { return line_cover(d, half, tr); };
        Val line;
        switch (sub_type) {
          case 1:
            line = cover(line_dist(u));
            break;
          case 2: {
            Val diagonal = mul(line_dist(add(sub(u, v), c(0.5f))), c(1.0f / sqrtf(2.0f)));
            line = max_(max_(cover(line_dist(u)), cover(line_dist(v))), cover(diagonal));
            break;
          }
          case 3:
            line = cover(hex_edge_dist(u, v));
            break;
          case 4:
            line = max_(max_(cover(line_dist(x)), cover(line_dist(y))), cover(line_dist(z)));
            break;
          default:
            line = max_(cover(line_dist(u)), cover(line_dist(v)));
            break;
        }
        t = sub(c(1.0f), line);
        break;
      }
      case 2: { /* Dots */
        Val r;
        if (sub_type == 1) {
          Val row = round_(v);
          Val shift = mul(c(0.5f), sub(row, mul(c(2.0f), floor_(mul(row, c(0.5f))))));
          Val us = sub(u, shift);
          r = hypot2(sub(us, round_(us)), sub(v, row));
        }
        else if (sub_type == 2) {
          Val qx = sub(x, round_(x)), qy = sub(y, round_(y)), qz = sub(z, round_(z));
          r = op(NODE_MATH_SQRT, add(add(mul(qx, qx), mul(qy, qy)), mul(qz, qz)));
        }
        else {
          r = hypot2(sub(u, round_(u)), sub(v, round_(v)));
        }
        t = sub(c(1.0f), line_cover(r, p[2] * 0.5f, p[3]));
        break;
      }
      case 4: { /* Cellular: Voronoi F1 (and F2 for Angular) per octave */
        const bool angular = sub_type == 0;
        const int octaves = std::max(1, std::min(int(p[4]), 8));
        const float width = p[2], tr = p[3], freq_ratio = p[5], amp_ratio = p[6], smooth_tops = p[7];
        float amplitude = 1.0f, frequency = 1.0f, total = 0.0f;
        Val first, rest = c(0.0f);
        for (int i = 0; i < octaves; i++) {
          Val f1{voronoi(vector, frequency, NODE_VORONOI_F1)->output("Distance")};
          Val d;
          if (angular) {
            Val f2{voronoi(vector, frequency, NODE_VORONOI_F2)->output("Distance")};
            /* 1 - clamp(2 (F2 - F1)): 0 deep inside, 1 on the edge */
            d = madd(sub(f2, f1), -2.0f, 1.0f, true);
          }
          else {
            d = mul(f1, c(2.0f));
          }
          Val ti = sub(c(1.0f), line_cover(d, width, tr));
          if (i == 0) {
            first = ti;
          }
          else {
            rest = add(rest, mul(ti, c(amplitude)));
          }
          total += amplitude;
          amplitude *= amp_ratio;
          frequency *= freq_ratio;
        }
        if (smooth_tops != 0.0f && octaves > 1) {
          rest = mul(rest, madd(clamp01(first), -smooth_tops, 1.0f));
        }
        t = mul(add(first, rest), c(1.0f / std::max(total, 1e-12f)));
        break;
      }
      case 5: { /* Wood */
        const float ring = std::max(p[2], 1e-6f), waviness = p[3];
        const float wave = std::max(p[4], 1e-6f), grain_amount = p[5], grain = std::max(p[6], 1e-6f);
        Val r = add(hypot2(u, v), mul(snoise(vector, 1.0f / wave), c(waviness * ring)));
        Val rings = madd(op(NODE_MATH_COSINE, mul(r, c(2.0f * float(M_PI) / ring))), 0.5f, 0.5f);
        Val grains = madd(snoise(vector, 1.0f / grain), 0.5f, 0.5f);
        const float g = grain_amount * 0.5f;
        t = add(mul(rings, c(1.0f - g)), mul(grains, c(g)));
        break;
      }
      case 6: { /* Ripples: sources from ripple_hash, as procedural.rs */
        const int n = std::max(1, std::min(int(p[2]), 32));
        const float wavelength = std::max(p[3], 1e-6f), phase = p[4];
        Val sum = c(0.0f);
        for (int i = 0; i < n; i++) {
          float centre[3];
          for (int k = 0; k < 3; k++) {
            const uint32_t h = ripple_hash(uint32_t(i) * 3u + uint32_t(k));
            centre[k] = float(h >> 8) / float(1u << 24) - 0.5f;
          }
          VectorMathNode *dist = graph->create_node<VectorMathNode>();
          dist->set_math_type(NODE_VECTOR_MATH_DISTANCE);
          graph->connect(vector, dist->input("Vector1"));
          dist->set_vector2(make_float3(centre[0], centre[1], centre[2]));
          Val d{dist->output("Value")};
          Val wave = op(NODE_MATH_COSINE,
                        madd(d, 2.0f * float(M_PI) / wavelength, 2.0f * float(M_PI) * phase));
          sum = add(sum, wave);
        }
        t = madd(sum, -0.5f / float(n), 0.5f);
        break;
      }
      case 7: /* Weave */
        t = sub(c(1.0f),
                p[4] > 0.5f ? yarn_height(u, v, p[2], p[3]) : weave_shade(u, v, p[2], p[3]));
        break;
      case 8: { /* Gabor Noise: Cycles' Gabor Texture, 2D in the plane */
        GaborTextureNode *g = graph->create_node<GaborTextureNode>();
        g->set_type(NODE_GABOR_TYPE_2D);
        g->set_scale(p[6]);
        g->set_frequency(p[3]);
        g->set_anisotropy(1.0f - std::min(std::max(p[4], 0.0f), 1.0f));
        g->set_orientation_2d(p[2]);
        const float off = p[5];
        graph->connect(combine(add(u, c(off * 17.31f / p[6])), add(v, c(off * 31.71f / p[6])), c(0.0f)),
                       g->input("Vector"));
        t = sub(c(1.0f), smoothstep(p[7], p[8], abs_(Val{g->output("Value")})));
        break;
      }
      case 9: { /* Poisson Cells: low-randomness Voronoi, Level sets the scale */
        const bool angular = sub_type == 0, solid = p[5] != 0.0f, profile = p[9] != 0.0f;
        const int octaves = std::max(1, std::min(int(p[6]), 8));
        const float width = p[2], tr = p[3];
        ShaderOutput *in = poisson_input(vector, axis, solid);
        float amplitude = 1.0f, frequency = 1.0f, total = 0.0f;
        Val sum = c(0.0f);
        for (int i = 0; i < octaves; i++) {
          const float scale = p[4] * frequency;
          const int dims = solid ? 3 : 2;
          Val f1{voronoi(in, scale, NODE_VORONOI_F1, dims, p[10])->output("Distance")};
          Val d;
          if (angular) {
            Val f2{voronoi(in, scale, NODE_VORONOI_F2, dims, p[10])->output("Distance")};
            d = madd(sub(f2, f1), -2.0f, 1.0f, true);
          }
          else {
            d = mul(f1, c(2.0f));
          }
          Val ti = profile ? smoothstep(0.0f, std::max(width, 1e-6f), d) :
                             sub(c(1.0f), line_cover(d, width, tr));
          sum = add(sum, mul(ti, c(amplitude)));
          total += amplitude;
          amplitude *= p[8];
          frequency *= p[7];
        }
        t = mul(sum, c(1.0f / std::max(total, 1e-12f)));
        break;
      }
      default: { /* Noise: one Noise Texture per octave (procedural.rs noise_value) */
        const bool turbulence = sub_type == 2;
        const int octaves = std::max(1, std::min(int(p[2]), 8));
        const float freq_ratio = p[3], amp_ratio = p[4], smooth_tops = p[5];
        const bool flow = p[6] != 0.0f;
        float amplitude = 1.0f, frequency = 1.0f, total = 0.0f;
        Val first, rest = c(0.0f);
        /* Flow Noise loops every 1.0 of Flow Phase, like the viewport
         * (procedural.rs gradient rotation, PT-Q09): f = the phase's
         * fraction; each octave blends 4D noise at W = f and at W = f - 1
         * with cos/sin weights (keeps the contrast), so f -> 1 lands back
         * on W = 0. */
        const float flow_f = flow ? p[7] - std::floor(p[7]) : 0.0f;
        const float flow_a = std::cos(flow_f * 1.57079633f);
        const float flow_b = std::sin(flow_f * 1.57079633f);
        for (int i = 0; i < octaves; i++) {
          auto octave = [&](float w) {
            NoiseTextureNode *n = graph->create_node<NoiseTextureNode>();
            n->set_dimensions(flow ? 4 : 3);
            n->set_use_normalize(true);
            n->set_detail(0.0f);
            n->set_scale(frequency);
            if (flow) {
              n->set_w(w);
            }
            graph->connect(vector, n->input("Vector"));
            return madd(Val{n->output("Fac")}, 2.0f, -1.0f);
          };
          Val s = octave(flow_f);
          if (flow && flow_f > 0.0f) {
            s = add(mul(s, c(flow_a)), mul(octave(flow_f - 1.0f), c(flow_b)));
          }
          if (turbulence) {
            s = abs_(s);
          }
          if (i == 0) {
            first = s;
          }
          else {
            rest = add(rest, mul(s, c(amplitude)));
          }
          total += amplitude;
          amplitude *= amp_ratio;
          frequency *= freq_ratio;
        }
        if (smooth_tops != 0.0f && octaves > 1) {
          Val t0 = turbulence ? madd(first, 2.0f, 0.0f, true) : madd(first, 0.5f, 0.5f, true);
          rest = mul(rest, madd(t0, -smooth_tops, 1.0f));
        }
        Val sum = mul(add(first, rest), c(1.0f / std::max(total, 1e-12f)));
        t = turbulence ? madd(sum, 2.0f, 0.0f, true) : madd(sum, 0.5f, 0.5f);
        break;
      }
    }
    if (t.out == nullptr) {
      t = add(t, c(0.0f));
    }
    return t.out;
  }

  /* TwoZone::bias then TwoZone::gain. */
  ShaderOutput *bias_gain(ShaderOutput *in, float bias, float gain)
  {
    auto exponent = [](float b) {
      b = std::min(std::max(b, 1e-6f), 1.0f - 1e-6f);
      return logf(b) / logf(0.5f);
    };
    Val t = clamp01(Val{in});
    if (bias != 0.5f) {
      t = op(NODE_MATH_POWER, t, c(exponent(bias)));
    }
    if (gain != 0.5f) {
      const float k = exponent(1.0f - std::min(std::max(gain, 0.0f), 1.0f));
      Val lo = mul(op(NODE_MATH_POWER, mul(t, c(2.0f)), c(k)), c(0.5f));
      Val hi = sub(c(1.0f), mul(op(NODE_MATH_POWER, madd(t, -2.0f, 2.0f), c(k)), c(0.5f)));
      Val low_half = op(NODE_MATH_LESS_THAN, t, c(0.5f));
      t = add(hi, mul(low_half, sub(lo, hi)));
    }
    return t.out;
  }
};

/* Shader fog (OcSurface.fog_*): the blend factor toward the fog colour,
 * 0 for every ray but camera rays. */
ShaderOutput *fog_factor(ShaderGraph *graph, const OcSurface &src)
{
  CameraNode *camera = graph->create_node<CameraNode>();
  ShaderOutput *d = camera->output("View Distance");
  ShaderOutput *f = nullptr;
  if (src.fog_type == OC_FOG_LINEAR) {
    MapRangeNode *range = graph->create_node<MapRangeNode>();
    range->set_range_type(NODE_MAP_RANGE_LINEAR);
    range->set_clamp(true);
    range->set_from_min(src.fog_start);
    range->set_from_max(src.fog_end > src.fog_start ? src.fog_end : src.fog_start + 1e-6f);
    range->set_to_min(0.0f);
    range->set_to_max(1.0f);
    graph->connect(d, range->input("Value"));
    f = range->output("Result");
  }
  else {
    /* density * d, the density falling off with height for layered fog. */
    MathNode *kd = graph->create_node<MathNode>();
    kd->set_math_type(NODE_MATH_MULTIPLY);
    graph->connect(d, kd->input("Value1"));
    if (src.fog_type == OC_FOG_LAYERED) {
      GeometryNode *geometry = graph->create_node<GeometryNode>();
      SeparateXYZNode *xyz = graph->create_node<SeparateXYZNode>();
      graph->connect(geometry->output("Position"), xyz->input("Vector"));
      MathNode *above = graph->create_node<MathNode>();
      above->set_math_type(NODE_MATH_MAXIMUM);
      above->set_value2(0.0f);
      graph->connect(xyz->output("Y"), above->input("Value1"));
      MathNode *neg = graph->create_node<MathNode>();
      neg->set_math_type(NODE_MATH_MULTIPLY);
      neg->set_value2(-1.0f);
      graph->connect(above->output("Value"), neg->input("Value1"));
      MathNode *thin = graph->create_node<MathNode>();
      thin->set_math_type(NODE_MATH_EXPONENT);
      graph->connect(neg->output("Value"), thin->input("Value1"));
      MathNode *density = graph->create_node<MathNode>();
      density->set_math_type(NODE_MATH_MULTIPLY);
      density->set_value2(src.fog_density);
      graph->connect(thin->output("Value"), density->input("Value1"));
      graph->connect(density->output("Value"), kd->input("Value2"));
    }
    else {
      kd->set_value2(src.fog_density);
    }
    /* 1 - exp(-k d) */
    MathNode *neg = graph->create_node<MathNode>();
    neg->set_math_type(NODE_MATH_MULTIPLY);
    neg->set_value2(-1.0f);
    graph->connect(kd->output("Value"), neg->input("Value1"));
    MathNode *e = graph->create_node<MathNode>();
    e->set_math_type(NODE_MATH_EXPONENT);
    graph->connect(neg->output("Value"), e->input("Value1"));
    MathNode *one_minus = graph->create_node<MathNode>();
    one_minus->set_math_type(NODE_MATH_SUBTRACT);
    one_minus->set_value1(1.0f);
    graph->connect(e->output("Value"), one_minus->input("Value2"));
    f = one_minus->output("Value");
  }
  LightPathNode *path = graph->create_node<LightPathNode>();
  MathNode *camera_only = graph->create_node<MathNode>();
  camera_only->set_math_type(NODE_MATH_MULTIPLY);
  graph->connect(f, camera_only->input("Value1"));
  graph->connect(path->output("Is Camera Ray"), camera_only->input("Value2"));
  return camera_only->output("Value");
}

/* Whether the render asks for Render Output pass `which`. */
bool wants_pass(const OcSettings &s, uint32_t which)
{
  for (uint32_t k = 0; s.passes != nullptr && k < s.pass_count; k++) {
    if (s.passes[k] == which && s.pass_out != nullptr && s.pass_out[k] != nullptr) {
      return true;
    }
  }
  return false;
}

/* Material values (OC_VALUE_*): their AOV names, Rust's
 * MaterialValue::aov_name. */
const char *const OC_VALUE_NAMES[OC_VALUE_COUNT] = {
    "operandi_value_diffuse_amount",
    "operandi_value_diffuse_coefficient",
    "operandi_value_diffuse_energy_conservation",
    "operandi_value_diffuse_roughness",
    "operandi_value_specular_coefficient",
    "operandi_value_reflection_coefficient",
    "operandi_value_roughness",
    "operandi_value_subsurface_amount",
    "operandi_value_subsurface_color",
    "operandi_value_transparent_amount",
    "operandi_value_transparent_color",
    "operandi_value_dpdu",
    "operandi_value_dpdv",
    "operandi_value_driver_a",
    "operandi_value_driver_b",
    "operandi_value_driver_c",
    "operandi_value_driver_d",
};

/* Whether the render asks for material value `which` (OC_VALUE_*). */
bool wants_value(const OcSettings &s, uint32_t which)
{
  for (uint32_t k = 0; s.value_passes != nullptr && k < s.value_count; k++) {
    if (s.value_passes[k] == which && s.value_out != nullptr && s.value_out[k] != nullptr) {
      return true;
    }
  }
  return false;
}

/* AOVs every surface writes for the Shading Incidence and Object
 * Coordinates outputs, and the dPdu / dPdv material values. */
void add_output_aovs(ShaderGraph *graph, const OcSettings &s, const uint32_t groups = 0)
{
  /* dPdu: the world-space unit tangent along the first UV map's U
   * (mikktspace, orthogonal to the normal); dPdv: cross(normal, dPdu).
   * Raw -1..1 directions; a mesh without UVs writes 0 (MV-Q06). */
  const bool dpdu = wants_value(s, OC_VALUE_DPDU), dpdv = wants_value(s, OC_VALUE_DPDV);
  if (dpdu || dpdv) {
    TangentNode *tangent = graph->create_node<TangentNode>();
    tangent->set_direction_type(NODE_TANGENT_UVMAP);
    if (dpdu) {
      OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
      aov->set_name(ustring(OC_VALUE_NAMES[OC_VALUE_DPDU]));
      graph->connect(tangent->output("Tangent"), aov->input("Color"));
    }
    if (dpdv) {
      GeometryNode *geometry = graph->create_node<GeometryNode>();
      VectorMathNode *cross = graph->create_node<VectorMathNode>();
      cross->set_math_type(NODE_VECTOR_MATH_CROSS_PRODUCT);
      graph->connect(geometry->output("Normal"), cross->input("Vector1"));
      graph->connect(tangent->output("Tangent"), cross->input("Vector2"));
      OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
      aov->set_name(ustring(OC_VALUE_NAMES[OC_VALUE_DPDV]));
      graph->connect(cross->output("Vector"), aov->input("Color"));
    }
  }
  for (uint32_t k = 0; k < 8; k++) {
    if (wants_pass(s, OC_PASS_GROUP_0 + k)) {
      OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
      aov->set_name(ustring("operandi_group_" + std::to_string(k)));
      aov->set_value(((groups >> k) & 1u) != 0 ? 1.0f : 0.0f);
    }
  }
  if (wants_pass(s, OC_PASS_INCIDENCE)) {
    GeometryNode *geometry = graph->create_node<GeometryNode>();
    VectorMathNode *dot = graph->create_node<VectorMathNode>();
    dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
    graph->connect(geometry->output("Normal"), dot->input("Vector1"));
    graph->connect(geometry->output("Incoming"), dot->input("Vector2"));
    MathNode *lo = graph->create_node<MathNode>();
    lo->set_math_type(NODE_MATH_MINIMUM);
    lo->set_value2(1.0f);
    graph->connect(dot->output("Value"), lo->input("Value1"));
    MathNode *angle = graph->create_node<MathNode>();
    angle->set_math_type(NODE_MATH_ARCCOSINE);
    graph->connect(lo->output("Value"), angle->input("Value1"));
    MathNode *frac = graph->create_node<MathNode>();
    frac->set_math_type(NODE_MATH_MULTIPLY);
    frac->set_value2(2.0f / M_PI_F);
    graph->connect(angle->output("Value"), frac->input("Value1"));
    OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
    aov->set_name(ustring("operandi_incidence"));
    graph->connect(frac->output("Value"), aov->input("Value"));
  }
  if (wants_pass(s, OC_PASS_OBJECT_COORDINATES)) {
    TextureCoordinateNode *coords = graph->create_node<TextureCoordinateNode>();
    OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
    aov->set_name(ustring("operandi_object"));
    graph->connect(coords->output("Object"), aov->input("Color"));
  }
  if (wants_pass(s, OC_PASS_UV)) {
    /* The mesh's UVs; Cycles gives 0 where a mesh has none. */
    TextureCoordinateNode *coords = graph->create_node<TextureCoordinateNode>();
    OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
    aov->set_name(ustring("operandi_uv"));
    graph->connect(coords->output("UV"), aov->input("Color"));
  }
  if (wants_pass(s, OC_PASS_SEGMENT)) {
    /* The object colour carries OcMesh.segment_color, so surfaces shared
     * between meshes still give each mesh its own segment. */
    ObjectInfoNode *info = graph->create_node<ObjectInfoNode>();
    OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
    aov->set_name(ustring("operandi_segment"));
    graph->connect(info->output("Color"), aov->input("Color"));
  }
}

/* The Cryptomatte types asked for (CRYPT_* bits) and Cycles' depth: the
 * number of passes of two levels each, the deepest asked for. */
std::pair<int, int> cryptomatte_wanted(const OcSettings &s)
{
  int types = CRYPT_NONE, depth = 0;
  static const uint32_t firsts[3] = {
      OC_PASS_CRYPTO_OBJECT_0, OC_PASS_CRYPTO_MATERIAL_0, OC_PASS_CRYPTO_ASSET_0};
  static const int bits[3] = {CRYPT_OBJECT, CRYPT_MATERIAL, CRYPT_ASSET};
  for (int t = 0; t < 3; t++) {
    for (uint32_t k = 0; k < 8; k++) {
      if (wants_pass(s, firsts[t] + k)) {
        types |= bits[t];
        depth = std::max(depth, int(k) + 1);
      }
    }
  }
  return {types, depth};
}

/* A cryptomatte pass's standard name, "CryptoObject00" etc. */
std::string cryptomatte_pass_name(uint32_t which)
{
  const char *kind = which >= OC_PASS_CRYPTO_ASSET_0    ? "CryptoAsset" :
                     which >= OC_PASS_CRYPTO_MATERIAL_0 ? "CryptoMaterial" :
                                                          "CryptoObject";
  const uint32_t k = (which - OC_PASS_CRYPTO_OBJECT_0) % 8;
  char buffer[32];
  std::snprintf(buffer, sizeof(buffer), "%s%02u", kind, k);
  return buffer;
}

/* One socket value of a general graph node (OC_NODE_VALUE_*), converted
 * to the socket's own type. Values of the wrong kind are skipped. */
/* A node type's input socket by its UI name ("Base Color"), which is what
 * graphs and ShaderNode::input use; NodeType::find_input takes the
 * internal name ("base_color"), tried second.
 *
 * Every texture node starts with Cycles' own texture mapping sockets
 * (`tex_mapping.scale` and so on). They share UI names with the node's
 * real inputs ("Scale", "Type", "Projection") and a graph never means them. */
const SocketType *find_socket(const NodeType *type, const ustring name)
{
  for (const SocketType &socket : type->inputs) {
    if (socket.ui_name == name && !string_startswith(socket.name, "tex_mapping.")) {
      return &socket;
    }
  }
  return type->find_input(name);
}

void set_node_value(ShaderNode *node, const OcNodeValue &v)
{
  if (v.socket == nullptr) {
    return;
  }
  const SocketType *st = find_socket(node->type, ustring(v.socket));
  if (st == nullptr) {
    return;
  }
  const float3 v3 = make_float3(v.value[0], v.value[1], v.value[2]);
  switch (v.kind) {
    case OC_NODE_VALUE_FLOAT:
    case OC_NODE_VALUE_INT:
    case OC_NODE_VALUE_BOOL:
    case OC_NODE_VALUE_VEC3:
      switch (st->type) {
        case SocketType::FLOAT:
          node->set(*st, v.value[0]);
          break;
        case SocketType::INT:
          node->set(*st, int(std::lround(v.value[0])));
          break;
        case SocketType::BOOLEAN:
          node->set(*st, v.value[0] != 0.0f);
          break;
        case SocketType::COLOR:
        case SocketType::VECTOR:
        case SocketType::POINT:
        case SocketType::NORMAL:
          node->set(*st, v.kind == OC_NODE_VALUE_VEC3 ? v3 : make_float3(v.value[0]));
          break;
        case SocketType::ENUM: {
          /* An enum given as a number (noise dimensions "3D" = 3). */
          const int value = int(std::lround(v.value[0]));
          if (st->enum_values != nullptr && st->enum_values->exists(value)) {
            node->set(*st, value);
          }
          break;
        }
        default:
          break;
      }
      break;
    case OC_NODE_VALUE_TEXT: {
      const ustring text(v.text ? v.text : "");
      if (st->type == SocketType::STRING) {
        if (ustring(v.socket) == ustring("Colorspace")) {
          /* The bridge's colour space names (node_graph::cycles_colorspace). */
          node->set(*st, text == ustring("data")         ? u_colorspace_data :
                         text == ustring("scene_linear") ? u_colorspace_scene_linear :
                                                           u_colorspace_srgb);
        }
        else {
          node->set(*st, text);
        }
      }
      else if (st->type == SocketType::ENUM && st->enum_values != nullptr &&
               st->enum_values->exists(text))
      {
        node->set(*st, text);
      }
      break;
    }
    case OC_NODE_VALUE_RAMP: {
      if (v.array == nullptr || st->type != SocketType::COLOR_ARRAY) {
        break;
      }
      array<packed_float3> colors;
      array<float> alphas;
      colors.resize(v.array_count);
      alphas.resize(v.array_count);
      for (uint32_t k = 0; k < v.array_count; k++) {
        colors[k] = make_float3(v.array[k * 4], v.array[k * 4 + 1], v.array[k * 4 + 2]);
        alphas[k] = v.array[k * 4 + 3];
      }
      node->set(*st, colors);
      const SocketType *alpha = find_socket(node->type,
                                            ustring(std::string(v.socket) + " Alpha"));
      if (alpha != nullptr && alpha->type == SocketType::FLOAT_ARRAY) {
        node->set(*alpha, alphas);
      }
      break;
    }
    default:
      break;
  }
}

Shader *build_surface(Scene *scene, const OcSurface &src, const OcSettings &s)
{
  if (src.volume != 0) {
    return build_volume(scene, src);
  }
  unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
  const uint32_t n = src.expr_count;
  vector<ShaderOutput *> outs(n, nullptr);
  std::map<uint64_t, RGBRampNode *> ramps;
  std::map<int32_t, AttributeNode *> attributes;
  /* One image node per image, shared by its colour and alpha. */
  vector<ImageTextureNode *> images(src.image_count, nullptr);
  auto feed = [&](ShaderInput *in, int32_t index) {
    if (in == nullptr || index < 0 || uint32_t(index) >= n) {
      return;
    }
    const OcExpr &e = src.exprs[index];
    if (e.op == OC_EXPR_CONST) {
      if (in->type() == SocketType::FLOAT) {
        in->set(e.value[0]);
      }
      else {
        in->set(f3(e.value));
      }
    }
    else if (outs[index] != nullptr) {
      graph->connect(outs[index], in);
    }
  };
  /* The general node list (NM-30): made first, so ops can read their
   * outputs (OC_EXPR_NODE); their links and op-fed values come after the
   * ops. */
  vector<ShaderNode *> built(src.nodes != nullptr ? src.node_count : 0, nullptr);
  uint32_t output = src.node_count;
  for (uint32_t i = 0; i < built.size(); i++) {
    const OcNode &on = src.nodes[i];
    const ustring type(on.type ? on.type : "");
    if (type == ustring("output")) {
      output = i;
      continue;
    }
    const NodeType *t = NodeType::find(type);
    if (t == nullptr || t->type != NodeType::SHADER || t->create == nullptr) {
      continue;
    }
    ShaderNode *node = graph->create_node(t);
    built[i] = node;
    for (uint32_t k = 0; k < on.value_count; k++) {
      const OcNodeValue &v = on.values[k];
      if (v.kind != OC_NODE_VALUE_EXPR) {
        set_node_value(node, v);
      }
    }
  }
  for (uint32_t i = 0; i < n; i++) {
    const OcExpr &e = src.exprs[i];
    switch (e.op) {
      case OC_EXPR_NODE: {
        if (e.a >= 0 && uint32_t(e.a) < built.size() && built[e.a] != nullptr &&
            e.image >= 0 && uint32_t(e.image) < src.expr_socket_count &&
            src.expr_sockets != nullptr && src.expr_sockets[e.image] != nullptr)
        {
          outs[i] = built[e.a]->output(src.expr_sockets[e.image]);
        }
        break;
      }
      case OC_EXPR_IMAGE_COLOR:
      case OC_EXPR_IMAGE_ALPHA: {
        if (e.image < 0 || uint32_t(e.image) >= src.image_count) {
          break;
        }
        ImageTextureNode *&tex = images[e.image];
        if (tex == nullptr) {
          tex = graph->create_node<ImageTextureNode>();
          tex->set_filename(ustring(src.images[e.image] ? src.images[e.image] : ""));
          const uint32_t filter = src.image_filters ? src.image_filters[e.image] :
                                                      OC_FILTER_BILINEAR;
          tex->set_interpolation(filter == OC_FILTER_NEAREST ? INTERPOLATION_CLOSEST :
                                 filter == OC_FILTER_BICUBIC ? INTERPOLATION_CUBIC :
                                                               INTERPOLATION_LINEAR);
          tex->set_colorspace(picture_colorspace(
              src.images[e.image],
              src.image_raw != nullptr ? src.image_raw[e.image] : OC_IMAGE_SPACE_COLOUR));
          if (src.image_extensions != nullptr && src.image_extensions[e.image] <= OC_TILE_MIRROR) {
            tex->set_extension(ExtensionType(src.image_extensions[e.image]));
          }
          /* Its vector is an earlier node (Texture Locators). */
          if (src.image_vectors != nullptr && src.image_vectors[e.image] >= 0 &&
              uint32_t(src.image_vectors[e.image]) < i)
          {
            feed(tex->input("Vector"), src.image_vectors[e.image]);
          }
        }
        outs[i] = tex->output(e.op == OC_EXPR_IMAGE_COLOR ? "Color" : "Alpha");
        break;
      }
      case OC_EXPR_LUMA: {
        RGBToBWNode *bw = graph->create_node<RGBToBWNode>();
        feed(bw->input("Color"), e.a);
        outs[i] = bw->output("Val");
        break;
      }
      case OC_EXPR_CHANNEL: {
        SeparateColorNode *sep = graph->create_node<SeparateColorNode>();
        feed(sep->input("Color"), e.a);
        static const char *const names[3] = {"Red", "Green", "Blue"};
        outs[i] = sep->output(names[e.mode < 3 ? e.mode : 0]);
        break;
      }
      case OC_EXPR_GAMMA: {
        GammaNode *gamma = graph->create_node<GammaNode>();
        feed(gamma->input("Color"), e.a);
        gamma->set_gamma(e.value[0]);
        outs[i] = gamma->output("Color");
        break;
      }
      case OC_EXPR_LOCATOR: {
        /* Each locator axis is a dot product of the world position with a
         * row of the matrix, plus its translation. */
        GeometryNode *geo = graph->create_node<GeometryNode>();
        CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
        static const char *const axes[3] = {"X", "Y", "Z"};
        for (int r = 0; r < 3; r++) {
          VectorMathNode *dot = graph->create_node<VectorMathNode>();
          dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
          graph->connect(geo->output("Position"), dot->input("Vector1"));
          dot->set_vector2(make_float3(e.xform[r * 4], e.xform[r * 4 + 1], e.xform[r * 4 + 2]));
          MathNode *add = graph->create_node<MathNode>();
          add->set_math_type(NODE_MATH_ADD);
          graph->connect(dot->output("Value"), add->input("Value1"));
          add->set_value2(e.xform[r * 4 + 3]);
          graph->connect(add->output("Value"), xyz->input(axes[r]));
        }
        outs[i] = xyz->output("Vector");
        break;
      }
      case OC_EXPR_PLANAR: {
        SeparateXYZNode *sep = graph->create_node<SeparateXYZNode>();
        feed(sep->input("Vector"), e.a);
        /* (sign * c + centre) * repeat = c * (sign * repeat) + centre * repeat */
        auto coord = [&](const char *axis, float sign, float repeat) {
          MathNode *m = graph->create_node<MathNode>();
          m->set_math_type(NODE_MATH_MULTIPLY_ADD);
          graph->connect(sep->output(axis), m->input("Value1"));
          m->set_value2(sign * repeat);
          m->set_value3(e.value[0] * repeat);
          return m->output("Value");
        };
        const uint32_t axis = e.mode & 3;
        const float su = (e.mode & 4) ? -1.0f : 1.0f; /* mirror u */
        const float sv = (e.mode & 8) ? -1.0f : 1.0f; /* mirror v */
        ShaderOutput *u = axis == 0 ? coord("Z", -su, e.value[1]) : coord("X", su, e.value[1]);
        ShaderOutput *v = axis == 1 ? coord("Z", -sv, e.value[2]) : coord("Y", sv, e.value[2]);
        CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
        graph->connect(u, xyz->input("X"));
        graph->connect(v, xyz->input("Y"));
        outs[i] = xyz->output("Vector");
        break;
      }
      case OC_EXPR_UV: {
        TextureCoordinateNode *coords = graph->create_node<TextureCoordinateNode>();
        VectorMathNode *scale = graph->create_node<VectorMathNode>();
        scale->set_math_type(NODE_VECTOR_MATH_MULTIPLY);
        graph->connect(coords->output("UV"), scale->input("Vector1"));
        scale->set_vector2(make_float3(e.value[0], e.value[1], 1.0f));
        outs[i] = scale->output("Vector");
        if (e.value[2] != 0.0f) {
          VectorRotateNode *turn = graph->create_node<VectorRotateNode>();
          turn->set_rotate_type(NODE_VECTOR_ROTATE_TYPE_AXIS_Z);
          graph->connect(outs[i], turn->input("Vector"));
          turn->set_center(zero_float3());
          turn->set_angle(e.value[2]);
          outs[i] = turn->output("Vector");
        }
        break;
      }
      case OC_EXPR_TILE: {
        SeparateXYZNode *sep = graph->create_node<SeparateXYZNode>();
        feed(sep->input("Vector"), e.a);
        auto tile = [&](const char *axis, uint32_t mode) -> ShaderOutput * {
          MathNode *m = graph->create_node<MathNode>();
          graph->connect(sep->output(axis), m->input("Value1"));
          switch (mode) {
            case OC_TILE_REPEAT:
              m->set_math_type(NODE_MATH_FRACTION);
              break;
            case OC_TILE_MIRROR:
              m->set_math_type(NODE_MATH_PINGPONG);
              m->set_value2(1.0f);
              break;
            case OC_TILE_EDGE:
              m->set_math_type(NODE_MATH_ADD);
              m->set_value2(0.0f);
              m->set_use_clamp(true);
              break;
            default: /* Reset: left as it is; the image clips. */
              return sep->output(axis);
          }
          return m->output("Value");
        };
        CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
        graph->connect(tile("X", e.mode & 3), xyz->input("X"));
        graph->connect(tile("Y", (e.mode >> 2) & 3), xyz->input("Y"));
        graph->connect(sep->output("Z"), xyz->input("Z"));
        outs[i] = xyz->output("Vector");
        break;
      }
      case OC_EXPR_INSIDE: {
        SeparateXYZNode *sep = graph->create_node<SeparateXYZNode>();
        feed(sep->input("Vector"), e.a);
        ShaderOutput *inside = nullptr;
        static const char *const axes[2] = {"X", "Y"};
        for (int k = 0; k < 2; k++) {
          if ((e.mode & (1u << k)) == 0) {
            continue;
          }
          /* 1 - (c < 0) - (c > 1) */
          MathNode *below = graph->create_node<MathNode>();
          below->set_math_type(NODE_MATH_LESS_THAN);
          graph->connect(sep->output(axes[k]), below->input("Value1"));
          below->set_value2(0.0f);
          MathNode *above = graph->create_node<MathNode>();
          above->set_math_type(NODE_MATH_GREATER_THAN);
          graph->connect(sep->output(axes[k]), above->input("Value1"));
          above->set_value2(1.0f);
          MathNode *in = graph->create_node<MathNode>();
          in->set_math_type(NODE_MATH_SUBTRACT);
          in->set_value1(1.0f);
          graph->connect(below->output("Value"), in->input("Value2"));
          MathNode *in2 = graph->create_node<MathNode>();
          in2->set_math_type(NODE_MATH_SUBTRACT);
          graph->connect(in->output("Value"), in2->input("Value1"));
          graph->connect(above->output("Value"), in2->input("Value2"));
          if (inside == nullptr) {
            inside = in2->output("Value");
          }
          else {
            MathNode *both = graph->create_node<MathNode>();
            both->set_math_type(NODE_MATH_MULTIPLY);
            graph->connect(inside, both->input("Value1"));
            graph->connect(in2->output("Value"), both->input("Value2"));
            inside = both->output("Value");
          }
        }
        if (inside == nullptr) {
          MathNode *one = graph->create_node<MathNode>();
          one->set_math_type(NODE_MATH_ADD);
          one->set_value1(1.0f);
          one->set_value2(0.0f);
          inside = one->output("Value");
        }
        outs[i] = inside;
        break;
      }
      case OC_EXPR_NORMAL: {
        PatternBuilder b{graph.get()};
        outs[i] = b.normal(e.xform);
        break;
      }
      case OC_EXPR_PROBE: {
        if (e.a >= 0 && uint32_t(e.a) < i && outs[e.a] != nullptr) {
          PatternBuilder b{graph.get()};
          outs[i] = b.probe(outs[e.a], e.mode, e.value);
        }
        break;
      }
      case OC_EXPR_WRAP:
      case OC_EXPR_FACE_WEIGHT:
      case OC_EXPR_FACING:
      case OC_EXPR_FALLOFF: {
        if (e.a >= 0 && uint32_t(e.a) < i && outs[e.a] != nullptr) {
          PatternBuilder b{graph.get()};
          outs[i] = e.op == OC_EXPR_WRAP        ? b.wrap(outs[e.a], e.mode, e.value) :
                    e.op == OC_EXPR_FACE_WEIGHT ? b.face_weight(outs[e.a], e.mode, e.value[0]) :
                    e.op == OC_EXPR_FACING      ? b.facing(outs[e.a], e.mode) :
                                                  b.falloff(outs[e.a], e.mode, e.value);
        }
        break;
      }
      case OC_EXPR_PATTERN: {
        if (e.a >= 0 && uint32_t(e.a) < i && outs[e.a] != nullptr) {
          PatternBuilder b{graph.get()};
          outs[i] = b.pattern(outs[e.a], e.mode, e.xform);
        }
        break;
      }
      case OC_EXPR_CELL_RANDOM: {
        if (e.a >= 0 && uint32_t(e.a) < i && outs[e.a] != nullptr) {
          PatternBuilder b{graph.get()};
          outs[i] = b.cell_random(outs[e.a], e.mode, e.xform);
        }
        break;
      }
      case OC_EXPR_HSV_VARY: {
        if (e.a >= 0 && uint32_t(e.a) < i && e.b >= 0 && uint32_t(e.b) < i && outs[e.b] != nullptr) {
          PatternBuilder b{graph.get()};
          ShaderOutput *color = outs[e.a];
          if (color == nullptr) {
            /* a constant colour: feed it through a node so HSV can read it */
            CombineXYZNode *k = graph->create_node<CombineXYZNode>();
            k->set_x(src.exprs[e.a].value[0]);
            k->set_y(src.exprs[e.a].value[1]);
            k->set_z(src.exprs[e.a].value[2]);
            color = k->output("Vector");
          }
          outs[i] = b.hsv_vary(color, outs[e.b], e.value);
        }
        break;
      }
      case OC_EXPR_BIAS_GAIN: {
        if (e.a >= 0 && uint32_t(e.a) < i && outs[e.a] != nullptr) {
          PatternBuilder b{graph.get()};
          outs[i] = b.bias_gain(outs[e.a], e.value[0], e.value[1]);
        }
        break;
      }
      case OC_EXPR_MIX: {
        MixColorNode *mix = graph->create_node<MixColorNode>();
        mix->set_blend_type(NodeMix(e.mode));
        mix->set_use_clamp(true);
        mix->set_use_clamp_result(false);
        feed(mix->input("Factor"), e.fac);
        feed(mix->input("A"), e.a);
        feed(mix->input("B"), e.b);
        outs[i] = mix->output("Result");
        break;
      }
      case OC_EXPR_HSV: {
        SeparateColorNode *sep = graph->create_node<SeparateColorNode>();
        sep->set_color_type(NODE_COMBSEP_COLOR_HSV);
        feed(sep->input("Color"), e.a);
        MathNode *hue = graph->create_node<MathNode>();
        hue->set_math_type(NODE_MATH_MULTIPLY_ADD);
        graph->connect(sep->output("Red"), hue->input("Value1"));
        hue->set_value2(e.value[0]);
        hue->set_value3(e.value[1] / 360.0f);
        MathNode *wrap = graph->create_node<MathNode>();
        wrap->set_math_type(NODE_MATH_FRACTION);
        graph->connect(hue->output("Value"), wrap->input("Value1"));
        MathNode *sat = graph->create_node<MathNode>();
        sat->set_math_type(NODE_MATH_MULTIPLY);
        sat->set_use_clamp(true);
        graph->connect(sep->output("Green"), sat->input("Value1"));
        sat->set_value2(e.value[2]);
        CombineColorNode *comb = graph->create_node<CombineColorNode>();
        comb->set_color_type(NODE_COMBSEP_COLOR_HSV);
        graph->connect(wrap->output("Value"), comb->input("Red"));
        graph->connect(sat->output("Value"), comb->input("Green"));
        graph->connect(sep->output("Blue"), comb->input("Blue"));
        outs[i] = comb->output("Color");
        break;
      }
      case OC_EXPR_OCCLUSION: {
        AmbientOcclusionNode *ao = graph->create_node<AmbientOcclusionNode>();
        ao->set_samples(e.image > 0 ? e.image : 16);
        ao->set_distance(e.value[0]);
        ao->set_only_local((e.mode & 1u) != 0);
        ao->set_inside((e.mode & 2u) != 0);
        const uint32_t toward = (e.mode >> 2) & 3u;
        if (toward != 0) {
          /* World-space hemisphere direction (shader_eval::AoToward). */
          ShaderOutput *dir = nullptr;
          if (toward == 1) {
            /* Meshes keep Operandi's +Y up (as the Slope input reads). */
            CombineXYZNode *up = graph->create_node<CombineXYZNode>();
            up->set_x(0.0f);
            up->set_y(1.0f);
            up->set_z(0.0f);
            dir = up->output("Vector");
          }
          else {
            GeometryNode *geo = graph->create_node<GeometryNode>();
            VectorMathNode *sum = graph->create_node<VectorMathNode>();
            if (toward == 2) {
              /* Halfway between the normal and straight down. */
              sum->set_math_type(NODE_VECTOR_MATH_ADD);
              graph->connect(geo->output("Normal"), sum->input("Vector1"));
              sum->set_vector2(make_float3(0.0f, -1.0f, 0.0f));
            }
            else {
              /* The mirror direction: reflect(-Incoming, Normal). */
              VectorMathNode *back = graph->create_node<VectorMathNode>();
              back->set_math_type(NODE_VECTOR_MATH_SCALE);
              back->set_scale(-1.0f);
              graph->connect(geo->output("Incoming"), back->input("Vector1"));
              sum->set_math_type(NODE_VECTOR_MATH_REFLECT);
              graph->connect(back->output("Vector"), sum->input("Vector1"));
              graph->connect(geo->output("Normal"), sum->input("Vector2"));
            }
            VectorMathNode *unit = graph->create_node<VectorMathNode>();
            unit->set_math_type(NODE_VECTOR_MATH_NORMALIZE);
            graph->connect(sum->output("Vector"), unit->input("Vector1"));
            dir = unit->output("Vector");
          }
          graph->connect(dir, ao->input("Normal"));
        }
        outs[i] = ao->output("AO");
        break;
      }
      case OC_EXPR_ATTRIBUTE_COLOR:
      case OC_EXPR_ATTRIBUTE_ALPHA: {
        if (src.attributes == nullptr || e.image < 0 || uint32_t(e.image) >= src.attribute_count)
        {
          break;
        }
        AttributeNode *&node = attributes[e.image];
        if (node == nullptr) {
          node = graph->create_node<AttributeNode>();
          node->set_attribute(ustring(src.attributes[e.image] ? src.attributes[e.image] : ""));
        }
        outs[i] = node->output(e.op == OC_EXPR_ATTRIBUTE_COLOR ? "Color" : "Alpha");
        break;
      }
      case OC_EXPR_GEOMETRY: {
        /* Degrees from a cosine: acos(clamp(c, -1, 1)) * 180 / pi. */
        auto degrees = [&](ShaderOutput *cosine) {
          MathNode *lo = graph->create_node<MathNode>();
          lo->set_math_type(NODE_MATH_MAXIMUM);
          lo->set_value2(-1.0f);
          graph->connect(cosine, lo->input("Value1"));
          MathNode *hi = graph->create_node<MathNode>();
          hi->set_math_type(NODE_MATH_MINIMUM);
          hi->set_value2(1.0f);
          graph->connect(lo->output("Value"), hi->input("Value1"));
          MathNode *angle = graph->create_node<MathNode>();
          angle->set_math_type(NODE_MATH_ARCCOSINE);
          graph->connect(hi->output("Value"), angle->input("Value1"));
          MathNode *deg = graph->create_node<MathNode>();
          deg->set_math_type(NODE_MATH_MULTIPLY);
          deg->set_value2(180.0f / M_PI_F);
          graph->connect(angle->output("Value"), deg->input("Value1"));
          return deg->output("Value");
        };
        GeometryNode *geometry = graph->create_node<GeometryNode>();
        if (e.mode == OC_GEOMETRY_INCIDENCE) {
          VectorMathNode *dot = graph->create_node<VectorMathNode>();
          dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
          graph->connect(geometry->output("Normal"), dot->input("Vector1"));
          graph->connect(geometry->output("Incoming"), dot->input("Vector2"));
          outs[i] = degrees(dot->output("Value"));
        }
        else if (e.mode == OC_GEOMETRY_SLOPE) {
          SeparateXYZNode *xyz = graph->create_node<SeparateXYZNode>();
          graph->connect(geometry->output("Normal"), xyz->input("Vector"));
          outs[i] = degrees(xyz->output("Y"));
        }
        else if (e.mode == OC_GEOMETRY_CAMERA_DISTANCE) {
          CameraNode *camera = graph->create_node<CameraNode>();
          outs[i] = camera->output("View Distance");
        }
        else if (e.mode == OC_GEOMETRY_SCREEN_X || e.mode == OC_GEOMETRY_SCREEN_Y) {
          /* Window coordinates run 0..1 across the whole frame (a region
           * render included), left to right and bottom to top. */
          TextureCoordinateNode *coords = graph->create_node<TextureCoordinateNode>();
          SeparateXYZNode *xyz = graph->create_node<SeparateXYZNode>();
          graph->connect(coords->output("Window"), xyz->input("Vector"));
          outs[i] = xyz->output(e.mode == OC_GEOMETRY_SCREEN_X ? "X" : "Y");
        }
        else if (e.mode == OC_GEOMETRY_OBJECT_RANDOM) {
          ObjectInfoNode *info = graph->create_node<ObjectInfoNode>();
          outs[i] = info->output("Random");
        }
        else if (e.mode == OC_GEOMETRY_SCREEN_R) {
          /* Pixels from the centre over half the diagonal: with aspect
           * a = width / height, |((2x - 1) a, 2y - 1)| / sqrt(a^2 + 1). */
          const float a = s.height > 0 ? float(s.width) / float(s.height) : 1.0f;
          const float k = 1.0f / sqrtf(a * a + 1.0f);
          TextureCoordinateNode *coords = graph->create_node<TextureCoordinateNode>();
          VectorMathNode *centred = graph->create_node<VectorMathNode>();
          centred->set_math_type(NODE_VECTOR_MATH_SUBTRACT);
          graph->connect(coords->output("Window"), centred->input("Vector1"));
          centred->set_vector2(make_float3(0.5f, 0.5f, 0.0f));
          VectorMathNode *scaled = graph->create_node<VectorMathNode>();
          scaled->set_math_type(NODE_VECTOR_MATH_MULTIPLY);
          graph->connect(centred->output("Vector"), scaled->input("Vector1"));
          scaled->set_vector2(make_float3(2.0f * a * k, 2.0f * k, 0.0f));
          VectorMathNode *length = graph->create_node<VectorMathNode>();
          length->set_math_type(NODE_VECTOR_MATH_LENGTH);
          graph->connect(scaled->output("Vector"), length->input("Vector1"));
          outs[i] = length->output("Value");
        }
        else {
          outs[i] = geometry->output("Backfacing");
        }
        break;
      }
      case OC_EXPR_LOCATOR_INCIDENCE: {
        GeometryNode *geometry = graph->create_node<GeometryNode>();
        VectorMathNode *to = graph->create_node<VectorMathNode>();
        to->set_math_type(NODE_VECTOR_MATH_SUBTRACT);
        to->set_vector1(f3(e.value));
        graph->connect(geometry->output("Position"), to->input("Vector2"));
        VectorMathNode *unit = graph->create_node<VectorMathNode>();
        unit->set_math_type(NODE_VECTOR_MATH_NORMALIZE);
        graph->connect(to->output("Vector"), unit->input("Vector1"));
        VectorMathNode *dot = graph->create_node<VectorMathNode>();
        dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
        graph->connect(geometry->output("Normal"), dot->input("Vector1"));
        graph->connect(unit->output("Vector"), dot->input("Vector2"));
        MathNode *angle = graph->create_node<MathNode>();
        angle->set_math_type(NODE_MATH_ARCCOSINE);
        graph->connect(dot->output("Value"), angle->input("Value1"));
        MathNode *deg = graph->create_node<MathNode>();
        deg->set_math_type(NODE_MATH_MULTIPLY);
        deg->set_value2(180.0f / M_PI_F);
        graph->connect(angle->output("Value"), deg->input("Value1"));
        outs[i] = deg->output("Value");
        break;
      }
      case OC_EXPR_DISTANCE: {
        GeometryNode *geometry = graph->create_node<GeometryNode>();
        VectorMathNode *d = graph->create_node<VectorMathNode>();
        d->set_math_type(NODE_VECTOR_MATH_DISTANCE);
        graph->connect(geometry->output("Position"), d->input("Vector1"));
        d->set_vector2(f3(e.value));
        outs[i] = d->output("Value");
        break;
      }
      case OC_EXPR_RAMP_COLOR:
      case OC_EXPR_RAMP_ALPHA: {
        if (src.ramps == nullptr || e.mode < 2 || e.image < 0 ||
            uint32_t(e.image) + e.mode > src.ramp_count)
        {
          break;
        }
        /* One ramp node per table and input, shared by colour and alpha. */
        const uint64_t key = (uint64_t(uint32_t(e.image)) << 32) | uint32_t(e.a);
        RGBRampNode *&ramp = ramps[key];
        if (ramp == nullptr) {
          MapRangeNode *range = graph->create_node<MapRangeNode>();
          range->set_range_type(NODE_MAP_RANGE_LINEAR);
          range->set_clamp(true);
          range->set_from_min(e.value[0]);
          range->set_from_max(e.value[1]);
          range->set_to_min(0.0f);
          range->set_to_max(1.0f);
          feed(range->input("Value"), e.a);
          ramp = graph->create_node<RGBRampNode>();
          array<packed_float3> colors;
          array<float> alphas;
          for (uint32_t k = 0; k < e.mode; k++) {
            const float *stop = src.ramps + (size_t(e.image) + k) * 4;
            colors.push_back_slow(make_float3(stop[0], stop[1], stop[2]));
            alphas.push_back_slow(stop[3]);
          }
          ramp->set_ramp(colors);
          ramp->set_ramp_alpha(alphas);
          ramp->set_interpolate(true);
          graph->connect(range->output("Result"), ramp->input("Fac"));
        }
        outs[i] = ramp->output(e.op == OC_EXPR_RAMP_COLOR ? "Color" : "Alpha");
        break;
      }
      default:
        break; /* constants are set where they are used */
    }
  }
  PrincipledBsdfNode *bsdf = graph->create_node<PrincipledBsdfNode>();
  const bool see_through = src.transparency_mode == OC_TRANSPARENCY_TRANSPARENT ||
                           src.transparency_mode == OC_TRANSPARENCY_GLASS;
  for (int k = 0; k < OC_INPUT_COUNT; k++) {
    /* With a see-through part, alpha wraps the whole mix instead. */
    if (see_through && k == OC_INPUT_ALPHA) {
      continue;
    }
    feed(bsdf->input(INPUT_NAMES[k]), src.inputs[k]);
  }
  if (src.thin_wall != 0) {
    bsdf->set_thin_wall(1);
  }
  const bool fogged = src.fog_type >= OC_FOG_LINEAR && src.fog_type <= OC_FOG_UNDERWATER;
  ShaderOutput *fog = fogged ? fog_factor(graph.get(), src) : nullptr;
  if (fog != nullptr && src.fog_type == OC_FOG_UNDERWATER) {
    /* Underwater (SH-5): the base colour also loses saturation by f. */
    ShaderInput *base = bsdf->input("Base Color");
    MixColorNode *grey = graph->create_node<MixColorNode>();
    grey->set_blend_type(NODE_MIX_BLEND);
    grey->set_use_clamp(true);
    RGBToBWNode *bw = graph->create_node<RGBToBWNode>();
    const int32_t b = src.inputs[OC_INPUT_BASE_COLOR];
    if (b >= 0 && uint32_t(b) < n && src.exprs[b].op != OC_EXPR_CONST && outs[b] != nullptr) {
      graph->connect(outs[b], grey->input("A"));
      graph->connect(outs[b], bw->input("Color"));
    }
    else {
      const float3 c = (b >= 0 && uint32_t(b) < n) ? f3(src.exprs[b].value) :
                                                     make_float3(0.8f, 0.8f, 0.8f);
      grey->set_a(c);
      bw->set_color(c);
    }
    graph->connect(bw->output("Val"), grey->input("B"));
    graph->connect(fog, grey->input("Factor"));
    graph->disconnect(base);
    graph->connect(grey->output("Result"), base);
  }
  ShaderOutput *surface_normal = nullptr;
  /* Relief (G-07): normal map -> Bump's Normal, Bump -> the shading
   * normal. `strength` < 1 builds a weaker copy for the clear coat. */
  const bool has_normal = src.normal_map >= 0 && uint32_t(src.normal_map) < n;
  const bool has_bump = src.bump >= 0 && uint32_t(src.bump) < n;
  /* Rounded Edge (material extras): a Bevel normal under the relief. */
  ShaderOutput *rounded = nullptr;
  if (src.rounded_edge > 0.0f) {
    BevelNode *bevel = graph->create_node<BevelNode>();
    bevel->set_radius(src.rounded_edge);
    bevel->set_samples(8);
    rounded = bevel->output("Normal");
  }
  auto relief = [&](float strength) -> ShaderOutput * {
    ShaderOutput *normal = rounded;
    if (has_normal) {
      NormalMapNode *map = graph->create_node<NormalMapNode>();
      map->set_space(NODE_NORMAL_MAP_TANGENT);
      map->set_strength(strength);
      feed(map->input("Color"), src.normal_map);
      normal = map->output("Normal");
    }
    if (has_bump) {
      BumpNode *bump = graph->create_node<BumpNode>();
      bump->set_distance(1.0f);
      bump->set_strength(strength);
      feed(bump->input("Height"), src.bump);
      if (normal != nullptr) {
        graph->connect(normal, bump->input("Normal"));
      }
      normal = bump->output("Normal");
    }
    return normal;
  };
  /* A normal map replaces the rounded normal; a bump still adds to it. */
  if (ShaderOutput *normal = relief(1.0f)) {
    surface_normal = normal;
    graph->connect(normal, bsdf->input("Normal"));
    if (src.coat_bump >= 0.999f) {
      graph->connect(normal, bsdf->input("Coat Normal"));
    }
    else if (src.coat_bump > 0.0f) {
      graph->connect(relief(src.coat_bump), bsdf->input("Coat Normal"));
    }
  }
  bool displaced = src.displacement >= 0 && uint32_t(src.displacement) < n;
  /* A Node Material's graph (NM-30): built before the layered surface's
   * displacement so its own displacement, when it has one, wins. */
  ShaderOutput *node_surface = nullptr;
  ShaderOutput *node_displacement = nullptr;
  if (!built.empty()) {
    for (uint32_t i = 0; i < built.size(); i++) {
      if (built[i] == nullptr) {
        continue;
      }
      const OcNode &on = src.nodes[i];
      for (uint32_t k = 0; k < on.value_count; k++) {
        const OcNodeValue &v = on.values[k];
        if (v.kind == OC_NODE_VALUE_EXPR) {
          feed(built[i]->input(v.socket ? v.socket : ""), v.expr);
        }
      }
    }
    for (uint32_t k = 0; k < src.node_link_count; k++) {
      const OcNodeLink &l = src.node_links[k];
      if (l.from >= src.node_count || built[l.from] == nullptr || l.from_socket == nullptr ||
          l.to_socket == nullptr)
      {
        continue;
      }
      ShaderOutput *from = built[l.from]->output(l.from_socket);
      if (from == nullptr) {
        continue;
      }
      if (l.to == output) {
        if (ustring(l.to_socket) == ustring("Surface")) {
          node_surface = from;
        }
        else if (ustring(l.to_socket) == ustring("Displacement")) {
          node_displacement = from;
        }
        continue;
      }
      if (l.to >= src.node_count || built[l.to] == nullptr) {
        continue;
      }
      ShaderInput *to = built[l.to]->input(l.to_socket);
      if (to != nullptr && to->link == nullptr) {
        graph->connect(from, to);
      }
    }
  }
  if (node_displacement != nullptr) {
    graph->connect(node_displacement, graph->output()->input("Displacement"));
    displaced = true;
  }
  else if (displaced) {
    DisplacementNode *disp = graph->create_node<DisplacementNode>();
    disp->set_space(NODE_NORMAL_MAP_OBJECT);
    disp->set_midlevel(0.0f);
    disp->set_scale(1.0f);
    feed(disp->input("Height"), src.displacement);
    graph->connect(disp->output("Displacement"), graph->output()->input("Displacement"));
  }
  ShaderOutput *surface = bsdf->output("BSDF");
  if (src.hair != 0) {
    /* Strands (ABI 53): Cycles' hair BSDF shades along the curve and
     * round it, which a principled surface on a curve can't. Unset
     * inputs keep the principled defaults (grey, roughness 0.5). */
    PrincipledHairBsdfNode *hair = graph->create_node<PrincipledHairBsdfNode>();
    hair->set_model(NODE_PRINCIPLED_HAIR_CHIANG);
    hair->set_parametrization(NODE_PRINCIPLED_HAIR_REFLECTANCE);
    hair->set_color(make_float3(0.8f, 0.8f, 0.8f));
    hair->set_roughness(0.5f);
    hair->set_radial_roughness(0.5f);
    feed(hair->input("Color"), src.inputs[OC_INPUT_BASE_COLOR]);
    feed(hair->input("Roughness"), src.inputs[OC_INPUT_ROUGHNESS]);
    feed(hair->input("Radial Roughness"), src.inputs[OC_INPUT_ROUGHNESS]);
    feed(hair->input("IOR"), src.inputs[OC_INPUT_IOR]);
    surface = hair->output("BSDF");
  }
  if (see_through) {
    /* Transparency (translation map v0.1, fix 3): a Mix Shader between
     * the principled surface and a Transparent or Glass BSDF coloured by
     * Transparent Color, so Diffuse Color never tints what shows through. */
    ShaderOutput *clear = nullptr;
    if (src.transparency_mode == OC_TRANSPARENCY_GLASS && src.glass_principled != 0) {
      /* OpenPBR dispersion or thin wall: a principled transmission. */
      PrincipledBsdfNode *glass = graph->create_node<PrincipledBsdfNode>();
      glass->set_transmission_weight(1.0f);
      feed(glass->input("Base Color"), src.transparency_color);
      feed(glass->input("IOR"), src.refraction_ior);
      feed(glass->input("Roughness"), src.refraction_roughness);
      for (const int k : {OC_INPUT_THIN_FILM_THICKNESS,
                          OC_INPUT_THIN_FILM_IOR,
                          OC_INPUT_DISPERSION_SCALE,
                          OC_INPUT_DISPERSION_ABBE})
      {
        feed(glass->input(INPUT_NAMES[k]), src.inputs[k]);
      }
      if (src.thin_wall != 0) {
        glass->set_thin_wall(1);
      }
      if (surface_normal != nullptr) {
        graph->connect(surface_normal, glass->input("Normal"));
      }
      clear = glass->output("BSDF");
    }
    else if (src.transparency_mode == OC_TRANSPARENCY_GLASS) {
      GlassBsdfNode *glass = graph->create_node<GlassBsdfNode>();
      feed(glass->input("Color"), src.transparency_color);
      feed(glass->input("IOR"), src.refraction_ior);
      feed(glass->input("Roughness"), src.refraction_roughness);
      /* OpenPBR thin film on the see-through part too. */
      feed(glass->input("Thin Film Thickness"), src.inputs[OC_INPUT_THIN_FILM_THICKNESS]);
      feed(glass->input("Thin Film IOR"), src.inputs[OC_INPUT_THIN_FILM_IOR]);
      if (surface_normal != nullptr) {
        graph->connect(surface_normal, glass->input("Normal"));
      }
      clear = glass->output("BSDF");
    }
    if (clear != nullptr && s.direct_caustics == 0) {
      /* Render fix F7 (Jason, 2026-11-13): with Direct Caustics off, glass
       * casts an even, see-through shadow with no focusing. Shadow rays
       * pass through it as through a Transparent BSDF of the Transparent
       * Color (Cycles' usual Light Path "Is Shadow Ray" setup); the inside's
       * absorption still applies along the way. Rays that have already
       * bounced off a diffuse surface pass straight through too, or the
       * refraction caustics a new scene traces (F5) would still focus the
       * light under the glass on top of the even shadow. Camera, reflection
       * and refraction rays still see the glass. */
      TransparentBsdfNode *shadow = graph->create_node<TransparentBsdfNode>();
      feed(shadow->input("Color"), src.transparency_color);
      LightPathNode *path = graph->create_node<LightPathNode>();
      MathNode *bounced = graph->create_node<MathNode>();
      bounced->set_math_type(NODE_MATH_GREATER_THAN);
      bounced->set_value2(0.5f);
      graph->connect(path->output("Diffuse Depth"), bounced->input("Value1"));
      MathNode *either = graph->create_node<MathNode>();
      either->set_math_type(NODE_MATH_MAXIMUM);
      graph->connect(path->output("Is Shadow Ray"), either->input("Value1"));
      graph->connect(bounced->output("Value"), either->input("Value2"));
      MixClosureNode *pick = graph->create_node<MixClosureNode>();
      graph->connect(either->output("Value"), pick->input("Fac"));
      graph->connect(clear, pick->input("Closure1"));
      graph->connect(shadow->output("BSDF"), pick->input("Closure2"));
      clear = pick->output("Closure");
    }
    if (clear == nullptr) {
      TransparentBsdfNode *transparent = graph->create_node<TransparentBsdfNode>();
      feed(transparent->input("Color"), src.transparency_color);
      clear = transparent->output("BSDF");
    }
    /* The see-through part goes first (Closure1, weighted by Transparent
     * Amount through 1 - Fac), the principled surface second: the same mix
     * as surface-then-clear by Transparent Amount. The order matters for
     * Direct Caustics. Cycles' MNEE evaluates a caster's shader with only
     * CAUSTICS_MAX_CLOSURE (4) closures (surface_shader_eval with
     * use_caustics_storage) and then looks for a refractive or glass one;
     * closures are kept in the order the graph emits them, so a principled
     * surface below 100 % Transparent Amount filled the slots first, the
     * glass was dropped and the caster gave a solid shadow. */
    MathNode *inverse = graph->create_node<MathNode>();
    inverse->set_math_type(NODE_MATH_SUBTRACT);
    inverse->set_use_clamp(true);
    inverse->set_value1(1.0f);
    feed(inverse->input("Value2"), src.transparency_amount);
    MixClosureNode *mix = graph->create_node<MixClosureNode>();
    graph->connect(inverse->output("Value"), mix->input("Fac"));
    graph->connect(clear, mix->input("Closure1"));
    graph->connect(surface, mix->input("Closure2"));
    surface = mix->output("Closure");
    /* Dissolve / alpha over the whole surface: a white Transparent BSDF
     * at alpha 0, the surface at 1. Skipped when the alpha is a plain 1. */
    const int32_t alpha = src.inputs[OC_INPUT_ALPHA];
    const bool opaque = alpha < 0 || uint32_t(alpha) >= n ||
                        (src.exprs[alpha].op == OC_EXPR_CONST &&
                         src.exprs[alpha].value[0] >= 1.0f);
    if (!opaque) {
      TransparentBsdfNode *hole = graph->create_node<TransparentBsdfNode>();
      hole->set_color(make_float3(1.0f, 1.0f, 1.0f));
      MixClosureNode *outer = graph->create_node<MixClosureNode>();
      feed(outer->input("Fac"), alpha);
      graph->connect(hole->output("BSDF"), outer->input("Closure1"));
      graph->connect(surface, outer->input("Closure2"));
      surface = outer->output("Closure");
    }
  }
  if (node_surface != nullptr) {
    /* NM-31: the graph's surface over the layered one by the layer's
     * coverage; at full coverage it replaces it. */
    if (src.node_mix < 0 || uint32_t(src.node_mix) >= n) {
      surface = node_surface;
    }
    else {
      MixClosureNode *mix = graph->create_node<MixClosureNode>();
      feed(mix->input("Fac"), src.node_mix);
      graph->connect(surface, mix->input("Closure1"));
      graph->connect(node_surface, mix->input("Closure2"));
      surface = mix->output("Closure");
    }
  }
  if (fog != nullptr) {
    /* Fog over the finished surface: an emission of the fog colour. */
    EmissionNode *glow = graph->create_node<EmissionNode>();
    glow->set_color(src.fog_use_environment != 0 ? f3(s.environment_fog_color) :
                                                   f3(src.fog_color));
    glow->set_strength(1.0f);
    MixClosureNode *mix = graph->create_node<MixClosureNode>();
    graph->connect(fog, mix->input("Fac"));
    graph->connect(surface, mix->input("Closure1"));
    graph->connect(glow->output("Emission"), mix->input("Closure2"));
    surface = mix->output("Closure");
  }
  if (src.holdout > 0.0f) {
    /* Alpha Type Constant: the picture's alpha is Alpha Value here. */
    HoldoutNode *holdout = graph->create_node<HoldoutNode>();
    MixClosureNode *mix = graph->create_node<MixClosureNode>();
    mix->set_fac(src.holdout < 1.0f ? src.holdout : 1.0f);
    graph->connect(surface, mix->input("Closure1"));
    graph->connect(holdout->output("Holdout"), mix->input("Closure2"));
    surface = mix->output("Closure");
  }
  graph->connect(surface, graph->output()->input("Surface"));
  add_output_aovs(graph.get(), s, src.output_groups);
  /* Material values (material-value Render Outputs): each wanted one's
   * expression into its colour AOV; grey values fill all three. */
  for (uint32_t v = 0; v < OC_VALUE_COUNT; v++) {
    if (v == OC_VALUE_DPDU || v == OC_VALUE_DPDV || !wants_value(s, v)) {
      continue;
    }
    OutputAOVNode *aov = graph->create_node<OutputAOVNode>();
    aov->set_name(ustring(OC_VALUE_NAMES[v]));
    feed(aov->input("Color"), src.values[v]);
  }
  ShaderOutput *volume = nullptr;
  if (src.absorption_density > 0.0f) {
    AbsorptionVolumeNode *absorb = graph->create_node<AbsorptionVolumeNode>();
    absorb->set_color(f3(src.absorption_color));
    absorb->set_density(src.absorption_density);
    volume = absorb->output("Volume");
  }
  if (src.scatter_density > 0.0f) {
    /* OpenPBR transmission_scatter (OPM-03). */
    ScatterVolumeNode *scatter = graph->create_node<ScatterVolumeNode>();
    scatter->set_color(f3(src.scatter_color));
    scatter->set_density(src.scatter_density);
    scatter->set_anisotropy(src.scatter_anisotropy);
    if (volume != nullptr) {
      AddClosureNode *both = graph->create_node<AddClosureNode>();
      graph->connect(volume, both->input("Closure1"));
      graph->connect(scatter->output("Volume"), both->input("Closure2"));
      volume = both->output("Closure");
    }
    else {
      volume = scatter->output("Volume");
    }
  }
  if (volume != nullptr) {
    graph->connect(volume, graph->output()->input("Volume"));
  }
  Shader *shader = scene->create_node<Shader>();
  if (displaced) {
    shader->set_displacement_method(DISPLACE_TRUE);
  }
  shader->set_graph(std::move(graph));
  shader->tag_update(scene);
  return shader;
}

/* The shader tree's Shader layer: ray visibility and shadow catcher. */
void set_visibility(Object *object, const OcMesh &src, bool direct_caustics, bool lamps_only)
{
  /* Direct Caustics: glass casts, everything else receives (DC-Q04: a
   * see-through surface receives none). */
  const bool caster = direct_caustics && src.surface != nullptr &&
                      src.surface->transparency_mode == OC_TRANSPARENCY_GLASS &&
                      src.surface->visible_to_transmission != 0;
  object->set_is_caustics_caster(caster);
  object->set_is_caustics_receiver(direct_caustics && !caster);
  /* Light Linking: which lights this object receives and blocks. */
  object->set_receiver_light_set(src.light_set);
  object->set_blocker_shadow_set(src.light_set);
  /* Lamps only (OcSettings.lamps_only): a glowing surface belongs to no
   * light set, so it lights nothing. */
  object->set_light_set_membership(lamps_only ? 0 : src.light_membership);
  object->set_shadow_set_membership(src.light_membership);
  /* A kept object may have been another mesh's last time: start over. */
  object->set_visibility(PATH_RAY_VISIBILITY_ALL);
  object->set_is_shadow_catcher(false);
  object->set_lightgroup(ustring());
  if (src.surface == nullptr) {
    return;
  }
  const OcSurface &sf = *src.surface;
  uint visibility = PATH_RAY_VISIBILITY_ALL;
  const auto drop = [&](uint32_t keep, uint flag) {
    if (keep == 0) {
      visibility &= ~flag;
    }
  };
  drop(sf.visible_to_camera, PATH_RAY_VISIBILITY_CAMERA);
  drop(sf.visible_to_diffuse, PATH_RAY_VISIBILITY_DIFFUSE);
  drop(sf.visible_to_glossy, PATH_RAY_VISIBILITY_GLOSSY);
  drop(sf.visible_to_transmission, PATH_RAY_VISIBILITY_TRANSMIT);
  drop(sf.cast_shadows, PATH_RAY_VISIBILITY_SHADOW);
  object->set_visibility(visibility);
  object->set_is_shadow_catcher(sf.shadow_catcher != 0);
  /* The light group (LPE Label, LP-22) this glowing surface counts toward. */
  if (sf.lightgroup != nullptr) {
    object->set_lightgroup(ustring(sf.lightgroup));
  }
}

/* Generated texture coordinates for node graphs, as Blender gives them:
 * 0..1 across the mesh's bounding box per axis (a flat axis spans 2 m
 * around its centre, like Blender's texture space). */
void add_generated(AttributeSet &attrs, const OcMesh &src)
{
  if (src.surface == nullptr || src.surface->node_count == 0 || src.vertex_count == 0) {
    return;
  }
  float3 lo = make_float3(FLT_MAX), hi = make_float3(-FLT_MAX);
  for (uint32_t i = 0; i < src.vertex_count; i++) {
    const float3 p = make_float3(
        src.positions[i * 3], src.positions[i * 3 + 1], src.positions[i * 3 + 2]);
    lo = min(lo, p);
    hi = max(hi, p);
  }
  const float3 centre = (lo + hi) * 0.5f;
  float3 half = (hi - lo) * 0.5f;
  for (int k = 0; k < 3; k++) {
    float &h = k == 0 ? half.x : k == 1 ? half.y : half.z;
    if (h == 0.0f) {
      h = 1.0f;
    }
    else if (h < 1e-5f) {
      h = 1e-5f;
    }
  }
  Attribute *attr = attrs.add(ATTR_STD_GENERATED);
  attr->resize(src.vertex_count);
  packed_float3 *g = attr->data_for_write<packed_float3>();
  for (uint32_t i = 0; i < src.vertex_count; i++) {
    const float3 p = make_float3(
        src.positions[i * 3], src.positions[i * 3 + 1], src.positions[i * 3 + 2]);
    g[i] = (p - centre) / (half * 2.0f) + make_float3(0.5f);
  }
}

/* A displaced mesh: its triangles become linear subdivision faces, which
 * Cycles dices to about `dicing_rate` pixels as the camera sees them and
 * moves along the surface normal (true displacement). Linear, so the
 * shape is Operandi's own (subdivision already applied); only the
 * displacement adds detail. */
void build_displaced(Mesh *mesh, const OcMesh &src, const OcSettings &s, const Transform &tfm)
{
  const int verts = int(src.vertex_count), faces = int(src.triangle_count);
  mesh->set_subdivision_type(Mesh::SUBDIVISION_LINEAR);
  mesh->resize_mesh(verts, 0);
  mesh->resize_subd_faces(faces, faces * 3);
  Attribute *attr_p = mesh->subd_attributes.add(ATTR_STD_POSITION);
  attr_p->resize(verts);
  packed_float3 *p = attr_p->data_for_write<packed_float3>();
  for (int i = 0; i < verts; i++) {
    p[i] = make_float3(src.positions[i * 3], src.positions[i * 3 + 1], src.positions[i * 3 + 2]);
  }
  int *corners = mesh->get_subd_face_corners().data();
  int *start = mesh->get_subd_start_corner().data();
  int *count = mesh->get_subd_num_corners().data();
  int *ptex = mesh->get_subd_ptex_offset().data();
  for (int f = 0; f < faces; f++) {
    for (int k = 0; k < 3; k++) {
      corners[f * 3 + k] = int(src.triangles[f * 3 + k]);
    }
    start[f] = f * 3;
    count[f] = 3;
    ptex[f] = f * 3; /* a triangle is three ptex quads */
  }
  std::fill(mesh->get_subd_shader().begin(), mesh->get_subd_shader().end(), 0);
  array<bool> &smooth = mesh->get_subd_smooth();
  for (int f = 0; f < faces; f++) {
    smooth[f] = src.smooth != nullptr && src.smooth[f] != 0;
  }
  if (src.uvs != nullptr) {
    Attribute *attr = mesh->subd_attributes.add(ATTR_STD_UV, ustring("UVMap"));
    float2 *uv = attr->data_for_write<float2>();
    for (int i = 0; i < faces * 3; i++) {
      uv[i] = make_float2(src.uvs[i * 2], src.uvs[i * 2 + 1]);
    }
  }
  add_generated(mesh->subd_attributes, src);
  mesh->tag_subd_face_corners_modified();
  mesh->tag_subd_start_corner_modified();
  mesh->tag_subd_num_corners_modified();
  mesh->tag_subd_shader_modified();
  mesh->tag_subd_smooth_modified();
  mesh->tag_subd_ptex_offset_modified();
  mesh->set_subd_adaptive_space(Mesh::SUBDIVISION_ADAPTIVE_SPACE_PIXEL);
  mesh->set_subd_dicing_rate(s.dicing_rate > 0.0f ? s.dicing_rate : 1.0f);
  /* CP-07: each level halves a piece; 12 (the Cycles add-on's default)
   * when unset. */
  mesh->set_subd_max_level(s.dicing.max_level <= 16 ? int(s.dicing.max_level) : 12);
  mesh->set_subd_objecttoworld(tfm);
}

/* Math node helpers for the environment graph. */
MathNode *math(ShaderGraph *graph, NodeMathType type, ShaderOutput *a, float b)
{
  MathNode *m = graph->create_node<MathNode>();
  m->set_math_type(type);
  graph->connect(a, m->input("Value1"));
  m->set_value2(b);
  return m;
}

MixColorNode *mix_color(ShaderGraph *graph, float3 a, float3 b, ShaderOutput *fac)
{
  MixColorNode *mix = graph->create_node<MixColorNode>();
  mix->set_blend_type(NODE_MIX_BLEND);
  mix->set_use_clamp(true);
  mix->set_a(a);
  mix->set_b(b);
  graph->connect(fac, mix->input("Factor"));
  return mix;
}

/* The colour an environment shows along a background ray (spec
 * environments-2026-11-09 §4), before Intensity. s is the ray direction's
 * component along env.up (the item's +Y): sin(elevation).
 *   Constant:  zenith.
 *   2 Color:   lerp(nadir, zenith, (1 + s) / 2).
 *   4 Color:   s >= 0: lerp(zenith, sky, (1 - s)^sky_exponent);
 *              s < 0:  lerp(nadir, ground, (1 - |s|)^ground_exponent).
 *   Overcast:  s >= 0: zenith (1 + 2s) / 3; s < 0: nadir.
 * EnvironmentMaterial::color_at_height in operandi-core is the same maths;
 * change both together. nullptr for Constant: the caller sets the colour. */
ShaderOutput *environment_color(ShaderGraph *graph, const OcEnvironment &env)
{
  const float3 zenith = f3(env.zenith), sky = f3(env.sky), ground = f3(env.ground),
               nadir = f3(env.nadir);
  if (env.physical != 0) {
    /* Physically-based Daylight (spec §4): Cycles' Sky Texture, read along
     * the ray in the sky's Z-up frame. */
    GeometryNode *geo = graph->create_node<GeometryNode>();
    CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
    const char *axes[3] = {"X", "Y", "Z"};
    for (int r = 0; r < 3; r++) {
      VectorMathNode *dot = graph->create_node<VectorMathNode>();
      dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
      graph->connect(geo->output("Position"), dot->input("Vector1"));
      dot->set_vector2(make_float3(env.to_sky[r * 3], env.to_sky[r * 3 + 1], env.to_sky[r * 3 + 2]));
      graph->connect(dot->output("Value"), xyz->input(axes[r]));
    }
    SkyTextureNode *sky = graph->create_node<SkyTextureNode>();
    sky->set_sky_type(NODE_SKY_SINGLE_SCATTERING);
    sky->set_sun_elevation(env.sun_elevation);
    sky->set_sun_rotation(env.sun_rotation);
    sky->set_sun_disc(env.sun_size > 0.0f);
    sky->set_sun_size(env.sun_size > 0.0f ? env.sun_size : 0.0005f);
    sky->set_sun_intensity(1.0f);
    sky->set_ground_albedo(env.ground_albedo);
    sky->set_altitude(0.0f);
    sky->set_air_density(1.0f);
    sky->set_aerosol_density(env.aerosol);
    sky->set_ozone_density(1.0f);
    graph->connect(xyz->output("Vector"), sky->input("Vector"));
    return sky->output("Color");
  }
  if (env.kind == OC_ENV_CONSTANT) {
    return nullptr;
  }
  /* For background shading Cycles sets P to the ray direction (unit). */
  GeometryNode *geometry = graph->create_node<GeometryNode>();
  VectorMathNode *dot = graph->create_node<VectorMathNode>();
  dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
  graph->connect(geometry->output("Position"), dot->input("Vector1"));
  dot->set_vector2(f3(env.up));
  ShaderOutput *s = dot->output("Value");

  if (env.kind == OC_ENV_TWO_COLOR) {
    MathNode *fac = math(graph, NODE_MATH_MULTIPLY_ADD, s, 0.5f);
    fac->set_value3(0.5f);
    return mix_color(graph, nadir, zenith, fac->output("Value"))->output("Result");
  }
  /* Below the horizon (s < 0): 1, else 0. Sky above, ground below, with a
   * hard edge at the horizon. */
  ShaderOutput *below = math(graph, NODE_MATH_LESS_THAN, s, 0.0f)->output("Value");
  ShaderOutput *upper = nullptr;
  ShaderOutput *lower = nullptr;
  if (env.kind == OC_ENV_OVERCAST) {
    MathNode *f = math(graph, NODE_MATH_MULTIPLY_ADD, s, 2.0f / 3.0f);
    f->set_value3(1.0f / 3.0f);
    upper = mix_color(graph, make_float3(0.0f, 0.0f, 0.0f), zenith, f->output("Value"))
                ->output("Result");
    /* lower stays nullptr: a flat nadir below. */
  }
  else {
    ShaderOutput *magnitude = math(graph, NODE_MATH_ABSOLUTE, s, 0.0f)->output("Value");
    /* 1 - |s| (Subtract is Value1 - Value2). */
    MathNode *sub = graph->create_node<MathNode>();
    sub->set_math_type(NODE_MATH_SUBTRACT);
    sub->set_value1(1.0f);
    graph->connect(magnitude, sub->input("Value2"));
    ShaderOutput *t = sub->output("Value");
    ShaderOutput *up_t = math(graph, NODE_MATH_POWER, t, env.sky_exponent)->output("Value");
    ShaderOutput *down_t =
        math(graph, NODE_MATH_POWER, t, env.ground_exponent)->output("Value");
    upper = mix_color(graph, zenith, sky, up_t)->output("Result");
    lower = mix_color(graph, nadir, ground, down_t)->output("Result");
  }
  MixColorNode *pick = graph->create_node<MixColorNode>();
  pick->set_blend_type(NODE_MIX_BLEND);
  graph->connect(upper, pick->input("A"));
  if (lower != nullptr) {
    graph->connect(lower, pick->input("B"));
  }
  else {
    pick->set_b(nadir);
  }
  graph->connect(below, pick->input("Factor"));
  return pick->output("Result");
}

/* Direction `dir` on an angular map, as the direction Cycles' mirror ball
 * reads the same pixel for (mirror-ball frame: -Y in the middle). There is
 * no angular map in Cycles, and an Environment Texture node is what tells
 * it how finely to sample the sky's light. The disc's radius is the angle t
 * from the middle over pi; a mirror ball's is sin(angle / 2), so the angle
 * to ask for is 2 asin(t / pi) (`angular_to_mirror_ball` in src/lib.rs is
 * the same sum, tested there). */
ShaderOutput *angular_to_mirror_ball(ShaderGraph *graph, ShaderOutput *dir)
{
  SeparateXYZNode *part = graph->create_node<SeparateXYZNode>();
  graph->connect(dir, part->input("Vector"));
  CombineXYZNode *flat = graph->create_node<CombineXYZNode>();
  graph->connect(part->output("X"), flat->input("X"));
  graph->connect(part->output("Z"), flat->input("Z"));
  VectorMathNode *aside = graph->create_node<VectorMathNode>();
  aside->set_math_type(NODE_VECTOR_MATH_LENGTH);
  graph->connect(flat->output("Vector"), aside->input("Vector1"));

  ShaderOutput *ahead = math(graph, NODE_MATH_MULTIPLY, part->output("Y"), -1.0f)
                            ->output("Value");
  MathNode *angle = graph->create_node<MathNode>();
  angle->set_math_type(NODE_MATH_ARCTAN2);
  graph->connect(aside->output("Value"), angle->input("Value1"));
  graph->connect(ahead, angle->input("Value2"));
  ShaderOutput *radius = math(graph, NODE_MATH_MULTIPLY, angle->output("Value"), M_1_PI_F)
                             ->output("Value");
  ShaderOutput *half = math(graph, NODE_MATH_ARCSINE, radius, 0.0f)->output("Value");
  ShaderOutput *ask = math(graph, NODE_MATH_MULTIPLY, half, 2.0f)->output("Value");

  /* Divide gives 0 for the middle itself, where `aside` is 0. */
  MathNode *stretch = graph->create_node<MathNode>();
  stretch->set_math_type(NODE_MATH_DIVIDE);
  graph->connect(math(graph, NODE_MATH_SINE, ask, 0.0f)->output("Value"),
                 stretch->input("Value1"));
  graph->connect(aside->output("Value"), stretch->input("Value2"));
  ShaderOutput *cosine = math(graph, NODE_MATH_COSINE, ask, 0.0f)->output("Value");
  CombineXYZNode *out = graph->create_node<CombineXYZNode>();
  for (const char *axis : {"X", "Z"}) {
    MathNode *scaled = graph->create_node<MathNode>();
    scaled->set_math_type(NODE_MATH_MULTIPLY);
    graph->connect(part->output(axis), scaled->input("Value1"));
    graph->connect(stretch->output("Value"), scaled->input("Value2"));
    graph->connect(scaled->output("Value"), out->input(axis));
  }
  graph->connect(math(graph, NODE_MATH_MULTIPLY, cosine, -1.0f)->output("Value"),
                 out->input("Y"));
  return out->output("Vector");
}

/* An environment's whole colour (spec §5): the Environment Material over
 * black at its opacity (inverted if asked), then each texture layer mixed
 * over it, bottom first, with its Mix Color mode at its opacity. A
 * constant layer is one colour; an image layer is an Environment Texture
 * (equirectangular, mirror ball or angular map) read along the ray
 * direction taken into its frame by
 * to_image. nullptr for a plain Constant material with no layers (the
 * caller sets env.zenith). */
ShaderOutput *environment_stack(ShaderGraph *graph, const OcEnvironment &env)
{
  ShaderOutput *color = environment_color(graph, env);
  const uint32_t layers = env.layers != nullptr ? env.layer_count : 0;
  if (env.material_invert == 0 && env.material_opacity >= 1.0f && layers == 0) {
    return color;
  }
  /* The colour so far: an output, or (while still constant) a value. */
  float3 flat = f3(env.zenith);
  auto feed = [&](MixColorNode *mix, const char *socket) {
    if (color != nullptr) {
      graph->connect(color, mix->input(socket));
    }
    else if (strcmp(socket, "A") == 0) {
      mix->set_a(flat);
    }
    else {
      mix->set_b(flat);
    }
  };
  if (env.material_invert != 0) {
    InvertNode *inv = graph->create_node<InvertNode>();
    inv->set_fac(1.0f);
    if (color != nullptr) {
      graph->connect(color, inv->input("Color"));
    }
    else {
      inv->set_color(flat);
    }
    color = inv->output("Color");
  }
  if (env.material_opacity < 1.0f) {
    MixColorNode *over = graph->create_node<MixColorNode>();
    over->set_blend_type(NODE_MIX_BLEND);
    over->set_a(make_float3(0.0f, 0.0f, 0.0f));
    feed(over, "B");
    over->set_fac(env.material_opacity);
    color = over->output("Result");
  }
  GeometryNode *geometry = nullptr;
  for (uint32_t k = 0; k < layers; k++) {
    const OcEnvLayer &l = env.layers[k];
    MixColorNode *mix = graph->create_node<MixColorNode>();
    mix->set_blend_type(NodeMix(l.mix));
    mix->set_fac(l.opacity);
    feed(mix, "A");
    ShaderOutput *layer = nullptr;
    if (l.kind >= 1 && l.kind <= 3) {
      if (geometry == nullptr) {
        geometry = graph->create_node<GeometryNode>();
      }
      CombineXYZNode *xyz = graph->create_node<CombineXYZNode>();
      const char *axes[3] = {"X", "Y", "Z"};
      for (int r = 0; r < 3; r++) {
        VectorMathNode *dot = graph->create_node<VectorMathNode>();
        dot->set_math_type(NODE_VECTOR_MATH_DOT_PRODUCT);
        graph->connect(geometry->output("Position"), dot->input("Vector1"));
        dot->set_vector2(make_float3(l.to_image[r * 3], l.to_image[r * 3 + 1], l.to_image[r * 3 + 2]));
        graph->connect(dot->output("Value"), xyz->input(axes[r]));
      }
      EnvironmentTextureNode *tex = graph->create_node<EnvironmentTextureNode>();
      tex->set_filename(ustring(l.image != nullptr ? l.image : ""));
      tex->set_colorspace(picture_colorspace(l.image, OC_IMAGE_SPACE_COLOUR));
      tex->set_projection(l.kind == 1 ? NODE_ENVIRONMENT_EQUIRECTANGULAR :
                                        NODE_ENVIRONMENT_MIRROR_BALL);
      ShaderOutput *along = xyz->output("Vector");
      graph->connect(l.kind == 3 ? angular_to_mirror_ball(graph, along) : along,
                     tex->input("Vector"));
      layer = tex->output("Color");
    }
    if (l.invert != 0) {
      InvertNode *inv = graph->create_node<InvertNode>();
      inv->set_fac(1.0f);
      if (layer != nullptr) {
        graph->connect(layer, inv->input("Color"));
      }
      else {
        inv->set_color(f3(l.color));
      }
      layer = inv->output("Color");
    }
    if (layer != nullptr) {
      graph->connect(layer, mix->input("B"));
    }
    else {
      mix->set_b(f3(l.color));
    }
    color = mix->output("Result");
  }
  if (color == nullptr) {
    /* Only reachable with nothing to do; keep the flat colour. */
    MixColorNode *k = graph->create_node<MixColorNode>();
    k->set_a(flat);
    k->set_fac(0.0f);
    color = k->output("Result");
  }
  return color;
}

/* What a kept session built last time, for reuse. This follows the
 * pattern of Blender's Cycles sync (intern/cycles/blender/id_map.h, sync.cpp):
 * look each piece up by a key, build it only when missing, and delete
 * whatever the new scene no longer uses. Objects are kept by position, so
 * when nothing moved their setters change nothing and Cycles does no work. */
/* Scene::delete_nodes tags its manager even for an empty set (objects:
 * OBJECT_REMOVED, which makes Cycles rebuild every mesh's BVH and
 * attributes). Delete only when there is something to delete, so a kept
 * session whose scene didn't change does no geometry work. */
template<typename T> void delete_any(Scene *scene, const set<T *> &nodes)
{
  if (!nodes.empty()) {
    scene->delete_nodes(nodes);
  }
}

struct Kept {
  /* Surfaces by full key (shader_key), meshes by geometry key and surface. */
  std::map<uint64_t, Shader *> shaders;
  std::map<std::pair<uint64_t, Shader *>, Geometry *> meshes;
  /* One object per drawn mesh, in OcMesh order. */
  vector<Object *> objects;
  /* Built without a key: replaced on every render. */
  set<Shader *> loose_shaders;
  set<Geometry *> loose_geometry;
  bool default_built = false;
  std::string default_signature;
  bool world_built = false;
  uint64_t world_key = 0;
  bool lights_built = false;
  uint64_t lights_key = 0;
  uint64_t lights_rig_key = 0;
  /* The studio sun (no scene lights), turned in place while only its
   * direction changes (lights_rig_key). */
  Object *view_sun = nullptr;
  bool default_light_built = false;
  set<Object *> light_objects;
  set<Geometry *> light_geometry;
  set<Shader *> light_shaders;
  std::string pass_signature;
  set<Pass *> passes;
  /* Smoke and fire (OcVolume), rebuilt on every render. */
  set<Object *> volume_objects;
  set<Geometry *> volume_geometry;
  set<Shader *> volume_shaders;
};

/* The Render Output passes asked for (with somewhere to go), as text. */
std::string pass_signature(const OcSettings &s)
{
  std::string out;
  for (uint32_t k = 0; s.passes != nullptr && k < s.pass_count; k++) {
    if (s.passes[k] < OC_PASS_COUNT && s.pass_out != nullptr && s.pass_out[k] != nullptr) {
      out += std::to_string(s.passes[k]) + ",";
    }
  }
  out += "|";
  for (uint32_t k = 0; s.value_passes != nullptr && k < s.value_count; k++) {
    if (s.value_passes[k] < OC_VALUE_COUNT && s.value_out != nullptr && s.value_out[k] != nullptr) {
      out += "v" + std::to_string(s.value_passes[k]) + ",";
    }
  }
  out += "|";
  for (uint32_t g = 0; s.light_groups != nullptr && g < s.light_group_count; g++) {
    if (s.light_groups[g] != nullptr && s.light_group_out != nullptr &&
        s.light_group_out[g] != nullptr)
    {
      out += std::string(s.light_groups[g]) + '\0';
    }
  }
  return out;
}

/* A surface's key with what build_surface also reads from the settings:
 * the output AOVs, the picture's aspect (screen coordinates) and the fog
 * colour taken from the environment. 0 = no key. */
uint64_t shader_key(const OcSurface &src, uint64_t surface_key, const OcSettings &s)
{
  if (surface_key == 0) {
    return 0;
  }
  std::string text = std::to_string(surface_key) + "|" + pass_signature(s);
  bool screen = false;
  for (uint32_t i = 0; src.exprs != nullptr && i < src.expr_count; i++) {
    const OcExpr &e = src.exprs[i];
    screen = screen || (e.op == OC_EXPR_GEOMETRY && e.mode >= OC_GEOMETRY_SCREEN_X &&
                        e.mode <= OC_GEOMETRY_SCREEN_R);
  }
  char buffer[96];
  if (screen) {
    std::snprintf(buffer, sizeof(buffer), "|aspect %u %u", s.width, s.height);
    text += buffer;
  }
  if (src.transparency_mode == OC_TRANSPARENCY_GLASS && s.direct_caustics == 0) {
    /* F7: glass shadows change with Direct Caustics. */
    text += "|glass shadow";
  }
  if (src.fog_type != OC_FOG_NONE && src.fog_use_environment != 0) {
    std::snprintf(buffer,
                  sizeof(buffer),
                  "|fog %a %a %a",
                  s.environment_fog_color[0],
                  s.environment_fog_color[1],
                  s.environment_fog_color[2]);
    text += buffer;
  }
  const uint64_t key = uint64_t(std::hash<std::string>{}(text));
  return key == 0 ? 1 : key;
}

/* OcMesh.transform (row-major 3x4) as a Cycles transform. */
Transform mesh_transform(const OcMesh &src)
{
  const float *m = src.transform;
  return make_transform(
      m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
}

/* A camera's matrix from its right, up and forward axes and eye position.
 * Cycles' camera looks down its local +Z with +Y up, so the columns are
 * simply right, up, forward and the eye. Its panoramas look down camera
 * +X with +Z up, and the picture runs toward camera -Y left to right:
 * columns forward, -right, up. */
Transform camera_frame(
    const float right[3], const float up[3], const float forward[3], const float eye[3], bool panorama)
{
  if (panorama) {
    return make_transform(forward[0], -right[0], up[0], eye[0],
                          forward[1], -right[1], up[1], eye[1],
                          forward[2], -right[2], up[2], eye[2]);
  }
  return make_transform(right[0], up[0], forward[0], eye[0],
                        right[1], up[1], forward[1], eye[1],
                        right[2], up[2], forward[2], eye[2]);
}

/* Motion blur's shutter (CP-21..CP-25): set every render so a kept session
 * forgets an earlier render's. The camera's own motion places it at each
 * sample, its matrix at the shutter's middle. */
void sync_camera_motion(Camera *cam, const OcSettings &s, bool panorama)
{
  const bool blur = s.motion_blur != 0;
  cam->set_shuttertime(blur && s.shutter_time > 0.0f ? s.shutter_time : 1.0f);
  cam->set_motion_position(blur && s.motion_position <= MOTION_POSITION_END ?
                               MotionPosition(s.motion_position) :
                               MOTION_POSITION_CENTER);
  cam->set_rolling_shutter_type(blur && s.rolling_shutter != 0 ? Camera::ROLLING_SHUTTER_TOP :
                                                                 Camera::ROLLING_SHUTTER_NONE);
  cam->set_rolling_shutter_duration(blur ? s.rolling_shutter_duration : 0.1f);
  array<Transform> motion;
  if (blur && s.camera_motion != nullptr && s.camera_motion_steps > 1) {
    motion.resize(s.camera_motion_steps);
    for (uint32_t k = 0; k < s.camera_motion_steps; k++) {
      const float *c = s.camera_motion + size_t(k) * 12;
      motion[k] = camera_frame(c, c + 3, c + 6, c + 9, panorama);
    }
    cam->set_matrix(motion[s.camera_motion_steps / 2]);
  }
  cam->set_motion(motion);
}

/* The render camera's fields of OcSettings as an OcView. */
OcView render_view(const OcSettings &s)
{
  OcView v;
  std::copy(s.camera_right, s.camera_right + 3, v.right);
  std::copy(s.camera_up, s.camera_up + 3, v.up);
  std::copy(s.camera_forward, s.camera_forward + 3, v.forward);
  std::copy(s.camera_position, s.camera_position + 3, v.position);
  v.fov = s.fov;
  v.orthographic = s.camera_orthographic;
  v.ortho_half_short = s.ortho_half_short;
  std::copy(s.shift, s.shift + 2, v.shift);
  v.clip_near = s.clip_near;
  v.clip_far = s.clip_far;
  v.panorama = s.panorama;
  std::copy(s.panorama_range, s.panorama_range + 4, v.panorama_range);
  return v;
}

/* Places `cam` as `v` sees, for a picture of the render's size. */
void set_camera_view(Camera *cam, const OcView &v, const OcSettings &s)
{
  cam->set_full_width(int(s.width));
  cam->set_full_height(int(s.height));
  const bool panorama = v.panorama == 1 || v.panorama == 2;
  cam->set_camera_type(panorama       ? CAMERA_PANORAMA :
                       v.orthographic ? CAMERA_ORTHOGRAPHIC :
                                        CAMERA_PERSPECTIVE);
  cam->set_fov(v.fov);
  cam->set_nearclip(v.clip_near > 0.0f ? v.clip_near : 0.01f);
  cam->set_farclip(v.clip_far > v.clip_near ? v.clip_far : 1.0e5f);
  cam->set_matrix(camera_frame(v.right, v.up, v.forward, v.position, panorama));
  if (panorama) {
    if (v.panorama == 1) {
      cam->set_panorama_type(PANORAMA_EQUIRECTANGULAR);
      cam->set_longitude_min(v.panorama_range[0]);
      cam->set_longitude_max(v.panorama_range[1]);
      cam->set_latitude_min(v.panorama_range[2]);
      cam->set_latitude_max(v.panorama_range[3]);
    }
    else {
      cam->set_panorama_type(PANORAMA_CENTRAL_CYLINDRICAL);
      cam->set_central_cylindrical_range_u_min(v.panorama_range[0]);
      cam->set_central_cylindrical_range_u_max(v.panorama_range[1]);
      cam->set_central_cylindrical_range_v_min(v.panorama_range[2]);
      cam->set_central_cylindrical_range_v_max(v.panorama_range[3]);
    }
  }
}

/* The auto view plane spans -1..1 across the shorter side. An
 * orthographic camera measures it in metres; a film offset moves it. */
void set_view_plane(Camera *cam, const OcView &v)
{
  cam->compute_auto_viewplane();
  if (v.panorama == 1 || v.panorama == 2) {
    return;
  }
  float left = cam->get_viewplane_left(), right = cam->get_viewplane_right();
  float bottom = cam->get_viewplane_bottom(), top = cam->get_viewplane_top();
  if (v.orthographic) {
    left *= v.ortho_half_short;
    right *= v.ortho_half_short;
    bottom *= v.ortho_half_short;
    top *= v.ortho_half_short;
  }
  const float dx = v.shift[0] * 0.5f * (right - left);
  const float dy = v.shift[1] * 0.5f * (top - bottom);
  cam->set_viewplane_left(left + dx);
  cam->set_viewplane_right(right + dx);
  cam->set_viewplane_bottom(bottom + dy);
  cam->set_viewplane_top(top + dy);
}

void sync_camera(Scene *scene, const OcSettings &s)
{
  /* Camera (camera_frame). Displaced meshes are diced as seen through the
   * render camera, or the Dicing Camera row's (CP-08). Motion blur and
   * depth of field are the render camera's (CP-21, CP-Q6). */
  scene->integrator->set_motion_blur(s.motion_blur != 0);
  const OcView view = render_view(s);
  const bool own_dicing = s.dicing.use_view != 0;
  for (Camera *cam : {scene->camera, scene->dicing_camera}) {
    const bool dicing_only = own_dicing && cam == scene->dicing_camera;
    const OcView &v = dicing_only ? s.dicing.view : view;
    set_camera_view(cam, v, s);
    if (dicing_only) {
      array<Transform> still;
      cam->set_motion(still);
      cam->set_aperturesize(0.0f);
    }
    else {
      sync_camera_motion(cam, s, v.panorama == 1 || v.panorama == 2);
      cam->set_aperturesize(s.aperture_size > 0.0f ? s.aperture_size : 0.0f);
      cam->set_focaldistance(s.focal_distance > 0.0f ? s.focal_distance : 10.0f);
      cam->set_blades(s.blades >= 3 ? s.blades : 0);
      cam->set_bladesrotation(s.blades_rotation);
    }
    /* CP-06: Cycles reads it off the dicing camera (Camera socket default
     * 1, no coarsening); set on both so they agree. */
    cam->set_offscreen_dicing_scale(s.dicing.offscreen_scale >= 1.0f ? s.dicing.offscreen_scale :
                                                                       1.0f);
    set_view_plane(cam, v);
    if (cam->is_modified()) {
      cam->need_flags_update = true;
    }
  }
}

/* Global Illumination ▸ Fast GI and ▸ Light Paths (CP-11..CP-15), set
 * every render so a kept session forgets an earlier one's. Fast GI
 * replaces later bounces with ambient occlusion (the Cycles add-on's
 * Replace method); Cycles has one AO distance, so with Fast GI on the
 * Ambient Occlusion output measures Fast GI's. */
void sync_gi_rows(Integrator *integrator, const OcGi &g)
{
  const bool fast = g.fast_gi != 0;
  integrator->set_ao_bounces(fast ? int(g.ao_bounces) : 0);
  integrator->set_ao_factor(fast ? g.ao_factor : 0.0f);
  integrator->set_ao_additive_factor(0.0f);
  if (fast) {
    integrator->set_ao_distance(g.ao_distance > 0.0f ? g.ao_distance : 1e10f);
  }
  integrator->set_use_direct_light(g.light_paths[0] != 0);
  integrator->set_use_indirect_light(g.light_paths[1] != 0);
  integrator->set_use_diffuse(g.light_paths[2] != 0);
  integrator->set_use_glossy(g.light_paths[3] != 0);
  integrator->set_use_transmission(g.light_paths[4] != 0);
  integrator->set_use_emission(g.light_paths[5] != 0);
}

/* Default material: a plain principled surface. */
void sync_default_surface(Kept &kept, Scene *scene, const OcSettings &s)
{
  char buffer[128];
  std::snprintf(buffer,
                sizeof(buffer),
                "%a %a %a %a|",
                s.base_color[0],
                s.base_color[1],
                s.base_color[2],
                s.roughness);
  const std::string signature = buffer + pass_signature(s);
  if (kept.default_built && signature == kept.default_signature) {
    return;
  }
  kept.default_built = true;
  kept.default_signature = signature;
  unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
  PrincipledBsdfNode *bsdf = graph->create_node<PrincipledBsdfNode>();
  bsdf->set_base_color(f3(s.base_color));
  bsdf->set_roughness(s.roughness);
  graph->connect(bsdf->output("BSDF"), graph->output()->input("Surface"));
  add_output_aovs(graph.get(), s);
  Shader *surface = scene->default_surface;
  /* Its Cryptomatte Material name (the default material's tag). */
  surface->name = ustring("Default");
  surface->set_graph(std::move(graph));
  surface->tag_update(scene);
}

void sync_world(Kept &kept, Scene *scene, const OcSettings &s)
{
  scene->background->set_transparent(s.transparent_film != 0);
  /* CP-16, CP-17: Transparent Glass and its Roughness Threshold. */
  scene->background->set_transparent_glass(s.transparent_glass != 0);
  scene->background->set_transparent_roughness_threshold(
      s.transparent_roughness > 0.0f ? s.transparent_roughness : 0.0f);
  scene->background->set_visibility(s.world_hidden_from_diffuse != 0 ?
                                        PATH_RAY_VISIBILITY_ALL & ~PATH_RAY_VISIBILITY_DIFFUSE :
                                        PATH_RAY_VISIBILITY_ALL);
  /* Light Path Expressions (group D): the world's light group. */
  scene->background->set_lightgroup(
      ustring(s.world_lightgroup != nullptr ? s.world_lightgroup : ""));
  if (kept.world_built && s.world_key != 0 && s.world_key == kept.world_key) {
    return;
  }
  kept.world_built = true;
  kept.world_key = s.world_key;
  /* World (spec environments-2026-11-09 §6, §10): each ray kind sees the
   * newest environment visible to it; they are not added together. Camera,
   * glossy (reflection) and transmission (refraction) rays are told apart
   * with Light Path outputs; every other ray is indirect (diffuse). Dome
   * lights add to every ray but camera rays. */
  {
    unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
    LightPathNode *path = nullptr;
    auto light_path = [&]() {
      if (path == nullptr) {
        path = graph->create_node<LightPathNode>();
      }
      return path;
    };
    /* One Background closure per environment, built when first used. */
    std::map<uint32_t, ShaderOutput *> closures;
    auto closure = [&](uint32_t i) -> ShaderOutput * {
      auto found = closures.find(i);
      if (found != closures.end()) {
        return found->second;
      }
      const OcEnvironment &env = s.environments[i];
      BackgroundNode *bg = graph->create_node<BackgroundNode>();
      bg->set_strength(env.intensity);
      ShaderOutput *color = environment_stack(graph.get(), env);
      if (color != nullptr) {
        graph->connect(color, bg->input("Color"));
      }
      else {
        bg->set_color(f3(env.zenith));
      }
      closures[i] = bg->output("Background");
      return bg->output("Background");
    };
    /* The environment each ray kind sees (camera, diffuse, glossy,
     * transmission), or -1 for none. */
    int seen[4] = {-1, -1, -1, -1};
    for (int k = 0; k < 4; k++) {
      for (uint32_t i = 0; s.environments != nullptr && i < s.environment_count; i++) {
        if (s.environments[i].visible[k] != 0) {
          seen[k] = int(i);
          break;
        }
      }
    }
    auto of = [&](int k) -> ShaderOutput * {
      return seen[k] < 0 ? nullptr : closure(uint32_t(seen[k]));
    };
    /* fac ? b : a, where a missing closure is black. */
    auto choose = [&](const char *ray, ShaderOutput *a, ShaderOutput *b) -> ShaderOutput * {
      if (a == b) {
        return a;
      }
      MixClosureNode *mix = graph->create_node<MixClosureNode>();
      graph->connect(light_path()->output(ray), mix->input("Fac"));
      if (a != nullptr) {
        graph->connect(a, mix->input("Closure1"));
      }
      if (b != nullptr) {
        graph->connect(b, mix->input("Closure2"));
      }
      return mix->output("Closure");
    };
    /* Indirect rays are everything that isn't one of the other three. */
    ShaderOutput *bounce = choose("Is Glossy Ray", of(1), of(2));
    bounce = choose("Is Transmission Ray", bounce, of(3));
    const float3 dome = f3(s.dome);
    if (dome.x > 0.0f || dome.y > 0.0f || dome.z > 0.0f) {
      /* Dome lights: added to the world for every ray but camera rays,
       * so they light the scene without showing in the background. */
      BackgroundNode *dome_bg = graph->create_node<BackgroundNode>();
      dome_bg->set_color(dome);
      dome_bg->set_strength(1.0f);
      if (bounce == nullptr) {
        bounce = dome_bg->output("Background");
      }
      else {
        AddClosureNode *both = graph->create_node<AddClosureNode>();
        graph->connect(bounce, both->input("Closure1"));
        graph->connect(dome_bg->output("Background"), both->input("Closure2"));
        bounce = both->output("Closure");
      }
    }
    ShaderOutput *world = choose("Is Camera Ray", bounce, of(0));
    if (world != nullptr) {
      graph->connect(world, graph->output()->input("Surface"));
    }
    Shader *background = scene->default_background;
    background->set_graph(std::move(graph));
    background->tag_update(scene);
  }

}

void sync_lights(Kept &kept, Scene *scene, const OcSettings &s)
{
  if (kept.lights_built && s.lights_key != 0 && s.lights_key == kept.lights_key) {
    return;
  }
  if (kept.lights_built && kept.view_sun != nullptr && s.lights_rig_key != 0 &&
      s.lights_rig_key == kept.lights_rig_key)
  {
    /* Only the studio sun turned (it follows the camera): turn it rather
     * than replace it, which would add and remove objects. */
    kept.lights_key = s.lights_key;
    kept.view_sun->set_tfm(aim_along(f3(s.sun_direction)));
    if (kept.view_sun->is_modified()) {
      kept.view_sun->tag_update(scene);
    }
    return;
  }
  kept.lights_built = true;
  kept.lights_key = s.lights_key;
  kept.lights_rig_key = s.lights_rig_key;
  kept.view_sun = nullptr;
  /* Out with the old lights, then note every node the new ones add. */
  delete_any(scene, kept.light_objects);
  delete_any(scene, kept.light_geometry);
  delete_any(scene, kept.light_shaders);
  kept.light_objects.clear();
  kept.light_geometry.clear();
  kept.light_shaders.clear();
  const size_t objects_before = scene->objects.size();
  const size_t geometry_before = scene->geometry.size();
  const size_t shaders_before = scene->shaders.size();
  /* Sun(s). Light colour comes from the default light shader (emission 1)
   * times each sun's strength. */
  const bool any_light = s.use_scene_lights ? (s.lights != nullptr && s.light_count > 0) :
                                              s.sun_strength > 0.0f;
  if (any_light && !kept.default_light_built) {
    kept.default_light_built = true;
    unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
    EmissionNode *emission = graph->create_node<EmissionNode>();
    emission->set_color(make_float3(1.0f, 1.0f, 1.0f));
    emission->set_strength(1.0f);
    graph->connect(emission->output("Emission"), graph->output()->input("Surface"));
    scene->default_light->set_graph(std::move(graph));
    scene->default_light->tag_update(scene);
  }
  /* Stage 5 (HDRI): a world with an environment picture is importance
   * sampled, so its bright parts (a sun in the picture) light the scene
   * with little noise, as Blender does for every world. */
  bool world_image = false;
  for (uint32_t e = 0; s.environments != nullptr && e < s.environment_count; e++) {
    const OcEnvironment &env = s.environments[e];
    for (uint32_t k = 0; env.layers != nullptr && k < env.layer_count; k++) {
      if (env.layers[k].kind == 1 && env.layers[k].image != nullptr && env.layers[k].image[0] != 0) {
        world_image = true;
      }
    }
  }
  bool any_portal = false;
  if (s.use_scene_lights) {
    for (uint32_t i = 0; s.lights != nullptr && i < s.light_count; i++) {
      const OcLight &l = s.lights[i];
      Light *light = nullptr;
      if (l.kind == 4) {
        /* Portal: an area light flagged as a portal. Cycles samples the
         * world through it and never adds light of its own. */
        AreaLight *area = scene->create_node<AreaLight>();
        area->set_sizeu(l.size[0]);
        area->set_sizev(l.size[1]);
        area->set_ellipse(l.ellipse != 0);
        area->set_is_portal(true);
        any_portal = true;
        light = area;
      }
      else if (l.kind == 1 || l.kind == 2) {
        PointLight *point = l.kind == 2 ? scene->create_node<SpotLight>() :
                                          scene->create_node<PointLight>();
        point->set_radius(l.radius);
        if (l.kind == 2) {
          SpotLight *spot = static_cast<SpotLight *>(point);
          spot->set_angle(l.spot_size);
          spot->set_smooth(l.spot_blend);
        }
        light = point;
      }
      else if (l.kind == 3) {
        AreaLight *area = scene->create_node<AreaLight>();
        area->set_sizeu(l.size[0]);
        area->set_sizev(l.size[1]);
        area->set_ellipse(l.ellipse != 0);
        light = area;
      }
      else {
        SunLight *sun = scene->create_node<SunLight>();
        sun->set_angle(l.angle);
        light = sun;
      }
      light->set_strength(f3(l.strength));
      light->set_cast_shadow(l.cast_shadow != 0 && s.no_shadows == 0);
      /* Bounced rays only hit a light with MIS on (Cycles' light
       * intersection), so this is how reflections/refractions see it. */
      light->set_use_mis(l.visible_to_reflection != 0 || l.visible_to_refraction != 0);
      light->set_use_caustics(s.direct_caustics != 0 && l.caustics != 0);
      light->set_caustics_only(s.direct_caustics != 0 && l.caustics == 2);
      array<Node *> light_shaders;
      const bool layered = l.layer_count > 0 && l.gobo_tan_half > 0.0f && l.layer_images != nullptr;
      if (l.ies != nullptr || layered) {
        /* Photometric: emission strength from the IES profile (watts,
         * Cycles converts candela itself), white, times the light's
         * strength. */
        unique_ptr<ShaderGraph> ies_graph = make_unique<ShaderGraph>();
        EmissionNode *ies_emission = ies_graph->create_node<EmissionNode>();
        ies_emission->set_color(make_float3(1.0f, 1.0f, 1.0f));
        ies_emission->set_strength(1.0f);
        if (l.ies != nullptr) {
          IESLightNode *ies_node = ies_graph->create_node<IESLightNode>();
          ies_node->set_ies(ustring(l.ies));
          ies_graph->connect(ies_node->output("Fac"), ies_emission->input("Strength"));
        }
        if (layered) {
          /* Gobo: the light-space direction (texture coordinate Normal)
           * projected through the cone, u, v = 0.5 + 0.5 * (x, y) /
           * (-z * tan(half cone)), each layer mixed over white. */
          TextureCoordinateNode *coords = ies_graph->create_node<TextureCoordinateNode>();
          SeparateXYZNode *xyz = ies_graph->create_node<SeparateXYZNode>();
          ies_graph->connect(coords->output("Normal"), xyz->input("Vector"));
          MathNode *depth = ies_graph->create_node<MathNode>();
          depth->set_math_type(NODE_MATH_MULTIPLY);
          depth->set_value2(-l.gobo_tan_half * 2.0f);
          ies_graph->connect(xyz->output("Z"), depth->input("Value1"));
          auto axis = [&](const char *name) {
            MathNode *div = ies_graph->create_node<MathNode>();
            div->set_math_type(NODE_MATH_DIVIDE);
            ies_graph->connect(xyz->output(name), div->input("Value1"));
            ies_graph->connect(depth->output("Value"), div->input("Value2"));
            MathNode *add = ies_graph->create_node<MathNode>();
            add->set_math_type(NODE_MATH_ADD);
            add->set_value2(0.5f);
            ies_graph->connect(div->output("Value"), add->input("Value1"));
            return add->output("Value");
          };
          CombineXYZNode *uv = ies_graph->create_node<CombineXYZNode>();
          ies_graph->connect(axis("X"), uv->input("X"));
          ies_graph->connect(axis("Y"), uv->input("Y"));
          ShaderOutput *color = nullptr;
          for (uint32_t k = 0; k < l.layer_count; k++) {
            ImageTextureNode *tex = ies_graph->create_node<ImageTextureNode>();
            tex->set_filename(ustring(l.layer_images[k] ? l.layer_images[k] : ""));
            tex->set_colorspace(picture_colorspace(l.layer_images[k], OC_IMAGE_SPACE_COLOUR));
            tex->set_extension(EXTENSION_CLIP);
            ies_graph->connect(uv->output("Vector"), tex->input("Vector"));
            MixColorNode *mix = ies_graph->create_node<MixColorNode>();
            mix->set_blend_type(NodeMix(l.layer_blend ? l.layer_blend[k] : 0));
            mix->set_use_clamp(true);
            mix->set_fac(l.layer_opacity ? l.layer_opacity[k] : 1.0f);
            if (color != nullptr) {
              ies_graph->connect(color, mix->input("A"));
            }
            else {
              mix->set_a(make_float3(1.0f, 1.0f, 1.0f));
            }
            ies_graph->connect(tex->output("Color"), mix->input("B"));
            color = mix->output("Result");
          }
          if (color != nullptr) {
            ies_graph->connect(color, ies_emission->input("Color"));
          }
        }
        ies_graph->connect(ies_emission->output("Emission"),
                           ies_graph->output()->input("Surface"));
        Shader *ies_shader = scene->create_node<Shader>();
        ies_shader->name = "photometric";
        ies_shader->set_graph(std::move(ies_graph));
        ies_shader->tag_update(scene);
        light_shaders.push_back_slow(ies_shader);
      }
      else {
        light_shaders.push_back_slow(scene->default_light);
      }
      light->set_used_shaders(light_shaders);
      Object *sun_object = scene->create_node<Object>();
      sun_object->set_geometry(light);
      if (l.lightgroup != nullptr) {
        sun_object->set_lightgroup(ustring(l.lightgroup));
      }
      sun_object->set_light_set_membership(l.light_membership);
      sun_object->set_shadow_set_membership(l.shadow_membership);
      /* Columns: right, up, back (+Z; the light travels along -Z), position. */
      const float3 x = f3(l.right), y = f3(l.up), z = -f3(l.direction), p = f3(l.position);
      sun_object->set_tfm(
          make_transform(x.x, y.x, z.x, p.x, x.y, y.y, z.y, p.y, x.z, y.z, z.z, p.z));
      uint visibility = PATH_RAY_VISIBILITY_ALL;
      if (!l.visible_to_camera) {
        visibility &= ~PATH_RAY_VISIBILITY_CAMERA;
      }
      if (!l.affects_diffuse) {
        visibility &= ~PATH_RAY_VISIBILITY_DIFFUSE;
      }
      if (!l.affects_specular) {
        visibility &= ~PATH_RAY_VISIBILITY_GLOSSY;
      }
      sun_object->set_visibility(visibility);
    }
  }
  else if (s.sun_strength > 0.0f) {
    SunLight *sun = scene->create_node<SunLight>();
    sun->set_strength(make_float3(s.sun_strength, s.sun_strength, s.sun_strength));
    sun->set_angle(0.05f);
    sun->set_cast_shadow(s.no_shadows == 0);
    array<Node *> light_shaders;
    light_shaders.push_back_slow(scene->default_light);
    sun->set_used_shaders(light_shaders);
    Object *sun_object = scene->create_node<Object>();
    sun_object->set_geometry(sun);
    sun_object->set_tfm(aim_along(f3(s.sun_direction)));
    sun_object->set_visibility(PATH_RAY_VISIBILITY_ALL & ~PATH_RAY_VISIBILITY_CAMERA);
    kept.view_sun = sun_object;
  }

  if (any_portal || world_image) {
    /* Portals and importance sampling work through the world's background
     * light, which Cycles only creates when asked (Blender adds it for
     * every world). Cycles picks its map resolution itself (auto). */
    BackgroundLight *background_light = scene->create_node<BackgroundLight>();
    background_light->set_strength(make_float3(1.0f, 1.0f, 1.0f));
    array<Node *> background_shaders;
    background_shaders.push_back_slow(scene->default_background);
    background_light->set_used_shaders(background_shaders);
    Object *background_object = scene->create_node<Object>();
    background_object->set_geometry(background_light);
  }

  kept.light_objects.insert(scene->objects.begin() + objects_before, scene->objects.end());
  kept.light_geometry.insert(scene->geometry.begin() + geometry_before, scene->geometry.end());
  kept.light_shaders.insert(scene->shaders.begin() + shaders_before, scene->shaders.end());
}

/* Fills a (new) mesh from its OcMesh: points, triangles, smooth flags,
 * UVs, corner normals and attributes. */
void fill_mesh(Mesh *mesh, const OcMesh &src)
{
  mesh->resize_mesh(int(src.vertex_count), int(src.triangle_count));
  packed_float3 *p = mesh->get_position_for_write();
  for (uint32_t i = 0; i < src.vertex_count; i++) {
    p[i] = make_float3(src.positions[i * 3], src.positions[i * 3 + 1], src.positions[i * 3 + 2]);
  }
  int *tris = mesh->get_triangles().data();
  for (uint32_t i = 0; i < src.triangle_count * 3; i++) {
    tris[i] = int(src.triangles[i]);
  }
  array<bool> &smooth = mesh->get_smooth();
  for (uint32_t i = 0; i < src.triangle_count; i++) {
    smooth[i] = src.smooth != nullptr && src.smooth[i] != 0;
  }
  std::fill(mesh->get_shader().begin(), mesh->get_shader().end(), 0);
  if (src.uvs != nullptr) {
    Attribute *attr = mesh->attributes.add(ATTR_STD_UV, ustring("UVMap"));
    float2 *uv = attr->data_for_write<float2>();
    for (uint32_t i = 0; i < src.triangle_count * 3; i++) {
      uv[i] = make_float2(src.uvs[i * 2], src.uvs[i * 2 + 1]);
    }
  }
  /* Exact shading normals per triangle corner, as Blender's sync passes
   * its corner normals (blender/mesh.cpp): smooth triangles shade with
   * these instead of Cycles' average around each point. */
  if (src.normals != nullptr) {
    Attribute *attr = mesh->attributes.add(ATTR_STD_CORNER_NORMAL);
    packed_normal *n = attr->data_for_write<packed_normal>();
    for (uint32_t i = 0; i < src.triangle_count * 3; i++) {
      n[i] = packed_normal(
          make_float3(src.normals[i * 3], src.normals[i * 3 + 1], src.normals[i * 3 + 2]));
    }
  }
  /* Vertex maps and variation numbers: RGBA per corner. */
  if (src.attribute_values != nullptr && src.surface != nullptr &&
      src.surface->attributes != nullptr)
  {
    const uint32_t count = src.surface->attribute_count;
    for (uint32_t k = 0; k < count; k++) {
      const char *name = src.surface->attributes[k];
      Attribute *attr = mesh->attributes.add(
          ustring(name ? name : ""), TypeRGBA, ATTR_ELEMENT_CORNER);
      float4 *d = attr->data_for_write<float4>();
      for (uint32_t c = 0; c < src.triangle_count * 3; c++) {
        const float *v = src.attribute_values + (size_t(c) * count + k) * 4;
        d[c] = make_float4(v[0], v[1], v[2], v[3]);
      }
    }
  }
  add_generated(mesh->attributes, src);
  mesh->tag_triangles_modified();
  mesh->tag_smooth_modified();
  mesh->tag_shader_modified();
}

/* Motion blur (CP-27, CP-28), of meshes and strands: the object's place at each shutter sample
 * (its matrix at the shutter's middle), and, for points of this render's
 * own (key 0, not displaced), the points at each sample. Set every render
 * so a kept object forgets an earlier render's motion. Cycles drops
 * corner normals that don't move with the points and shades the moving
 * mesh with its own averaged normals (Mesh::add_vertex_normals). */
void sync_mesh_motion(Object *object, Geometry *mesh, const OcMesh &src, bool own_points)
{
  const uint32_t n = src.motion_steps;
  array<Transform> motion;
  if (n > 1 && n <= Object::MAX_MOTION_STEPS && src.motion_transforms != nullptr) {
    motion.resize(n);
    for (uint32_t k = 0; k < n; k++) {
      const float *m = src.motion_transforms + size_t(k) * 12;
      motion[k] = make_transform(
          m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
    }
    object->set_tfm(motion[n / 2]);
  }
  object->set_motion(motion);
  if (!own_points || n < 2 || n > Geometry::MAX_MOTION_STEPS ||
      src.motion_positions == nullptr)
  {
    return;
  }
  mesh->set_motion_steps(n);
  mesh->set_use_motion_blur(true);
  Attribute *attr_P = mesh->attributes.find(ATTR_STD_POSITION);
  attr_P->add_motion(mesh);
  const uint32_t points = src.curve_count != 0 ? src.curve_key_count : src.vertex_count;
  for (uint32_t k = 0; k < n; k++) {
    packed_float3 *p = attr_P->data_for_write<packed_float3>(
        attr_P->time_step_to_attr_step(int(k), int(n)));
    const float *q = src.motion_positions + size_t(k) * points * 3;
    for (uint32_t i = 0; i < points; i++) {
      p[i] = make_float3(q[i * 3], q[i * 3 + 1], q[i * 3 + 2]);
    }
  }
}

/* Strands as Cycles hair (ABI 53): round curves through the keys, each
 * as wide as its radius, all with `surface`. */
void fill_hair(Hair *hair, const OcMesh &src, Shader *surface)
{
  array<Node *> used_shaders;
  used_shaders.push_back_slow(surface);
  hair->set_used_shaders(used_shaders);
  hair->curve_shape = CURVE_THICK;
  const uint32_t keys = src.curve_key_count;
  hair->resize_curves(int(src.curve_count), int(keys));
  packed_float3 *position = hair->get_position_for_write();
  float *radius = hair->get_radius_for_write();
  for (uint32_t k = 0; k < keys; k++) {
    const float *key = src.curve_keys + size_t(k) * 4;
    position[k] = make_float3(key[0], key[1], key[2]);
    radius[k] = std::max(key[3], 0.0f);
  }
  int *first_key = hair->get_curve_first_key().data();
  for (uint32_t c = 0; c < src.curve_count; c++) {
    first_key[c] = int(std::min(src.curve_firsts[c], keys));
  }
  std::fill_n(hair->get_curve_shader().data(), src.curve_count, 0);
  hair->tag_curve_first_key_modified();
  hair->tag_curve_shader_modified();
}

/* The meshes: each surface built once (by key) and shared by every mesh
 * that uses it, each mesh's points sent once (by key) and placed by its
 * object's transform, so equal meshes are instances of one. */
void sync_meshes(Kept &kept, Scene *scene, const OcMesh *meshes, uint32_t mesh_count, const OcSettings &s)
{
  std::map<uint64_t, Shader *> shaders;
  std::map<std::pair<uint64_t, Shader *>, Geometry *> kept_meshes;
  set<Shader *> loose_shaders;
  set<Geometry *> loose_geometry;
  auto build_material = [&](const OcMesh &src) {
    /* A mesh with its own material gets its own principled surface, with
     * the default material's roughness. */
    unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
    PrincipledBsdfNode *bsdf = graph->create_node<PrincipledBsdfNode>();
    bsdf->set_base_color(f3(src.base_color));
    bsdf->set_roughness(s.roughness);
    bsdf->set_ior(src.ior);
    graph->connect(bsdf->output("BSDF"), graph->output()->input("Surface"));
    add_output_aovs(graph.get(), s);
    Shader *surface = scene->create_node<Shader>();
    surface->set_graph(std::move(graph));
    surface->tag_update(scene);
    return surface;
  };
  /* Strands in clay or a plain material colour: a hair BSDF of that
   * colour with the clay's roughness, one per colour and material name
   * (Cryptomatte Material names surfaces), kept like any other keyed
   * surface. */
  auto hair_plain = [&](const float3 color, const char *material) {
    char buffer[96];
    std::snprintf(
        buffer, sizeof(buffer), "hair %a %a %a %a|", color.x, color.y, color.z, s.roughness);
    const uint64_t key = std::hash<std::string>()(
                             buffer + pass_signature(s) + (material ? material : "")) |
                         1u;
    if (auto found = shaders.find(key); found != shaders.end()) {
      return found->second;
    }
    Shader *surface = nullptr;
    if (auto old = kept.shaders.find(key); old != kept.shaders.end()) {
      surface = old->second;
    }
    else {
      unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
      PrincipledHairBsdfNode *hair = graph->create_node<PrincipledHairBsdfNode>();
      hair->set_model(NODE_PRINCIPLED_HAIR_CHIANG);
      hair->set_parametrization(NODE_PRINCIPLED_HAIR_REFLECTANCE);
      hair->set_color(color);
      hair->set_roughness(s.roughness);
      hair->set_radial_roughness(s.roughness);
      graph->connect(hair->output("BSDF"), graph->output()->input("Surface"));
      add_output_aovs(graph.get(), s);
      surface = scene->create_node<Shader>();
      surface->set_graph(std::move(graph));
      surface->tag_update(scene);
    }
    shaders[key] = surface;
    return surface;
  };
  size_t slot = 0;
  for (uint32_t m = 0; m < mesh_count; m++) {
    const OcMesh &src = meshes[m];
    const bool strands = src.curve_count != 0 && src.curve_keys != nullptr &&
                         src.curve_firsts != nullptr;
    if (!strands && (src.vertex_count == 0 || src.triangle_count == 0)) {
      continue;
    }
    Shader *surface = scene->default_surface;
    /* Cryptomatte Material names surfaces, but clay meshes share the
     * default surface: with a Material cryptomatte asked for, a clay mesh
     * of another material gets a clay surface of its own by that name. */
    const bool named_clay = !strands && src.surface == nullptr && src.has_material == 0 &&
                            (cryptomatte_wanted(s).first & CRYPT_MATERIAL) != 0 &&
                            src.material_name != nullptr && src.material_name[0] != '\0' &&
                            std::strcmp(src.material_name, "Default") != 0;
    if (named_clay) {
      char buffer[96];
      std::snprintf(buffer,
                    sizeof(buffer),
                    "clay %a %a %a %a|",
                    s.base_color[0],
                    s.base_color[1],
                    s.base_color[2],
                    s.roughness);
      const uint64_t key =
          std::hash<std::string>()(buffer + pass_signature(s) + src.material_name) | 1u;
      if (auto found = shaders.find(key); found != shaders.end()) {
        surface = found->second;
      }
      else if (auto old = kept.shaders.find(key); old != kept.shaders.end()) {
        surface = old->second;
        shaders[key] = surface;
      }
      else {
        unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
        PrincipledBsdfNode *bsdf = graph->create_node<PrincipledBsdfNode>();
        bsdf->set_base_color(f3(s.base_color));
        bsdf->set_roughness(s.roughness);
        graph->connect(bsdf->output("BSDF"), graph->output()->input("Surface"));
        add_output_aovs(graph.get(), s);
        surface = scene->create_node<Shader>();
        surface->set_graph(std::move(graph));
        surface->tag_update(scene);
        shaders[key] = surface;
      }
    }
    if (src.surface != nullptr) {
      const uint64_t key = shader_key(*src.surface, src.surface_key, s);
      if (key == 0) {
        surface = build_surface(scene, *src.surface, s);
        loose_shaders.insert(surface);
      }
      else if (auto found = shaders.find(key); found != shaders.end()) {
        surface = found->second;
      }
      else {
        auto old = kept.shaders.find(key);
        surface = old != kept.shaders.end() ? old->second : build_surface(scene, *src.surface, s);
        shaders[key] = surface;
      }
    }
    else if (strands) {
      /* Clay or a plain material on strands: the hair BSDF in its colour. */
      surface = hair_plain(src.has_material != 0 ? f3(src.base_color) : f3(s.base_color),
                           src.material_name);
    }
    else if (src.has_material != 0) {
      surface = build_material(src);
      loose_shaders.insert(surface);
    }
    const Transform tfm = mesh_transform(src);
    /* Cycles displaces meshes only. */
    const bool displaced = !strands && src.surface != nullptr && src.surface->displacement >= 0;
    const bool baked = s.bake.triangles != nullptr && m == s.bake.mesh;
    Geometry *geometry = nullptr;
    const std::pair<uint64_t, Shader *> mesh_key(src.geometry_key, surface);
    if (!displaced && src.geometry_key != 0) {
      if (auto found = kept_meshes.find(mesh_key); found != kept_meshes.end()) {
        geometry = found->second;
      }
      else if (auto old = kept.meshes.find(mesh_key); old != kept.meshes.end()) {
        geometry = old->second;
        kept_meshes[mesh_key] = geometry;
      }
      else {
        /* The same points with another surface (a material change): keep
         * the points, swap the surface, if that mesh isn't claimed yet. */
        for (auto it = kept.meshes.lower_bound({src.geometry_key, nullptr});
             it != kept.meshes.end() && it->first.first == src.geometry_key;
             ++it)
        {
          Geometry *candidate = it->second;
          const bool claimed = std::any_of(kept_meshes.begin(),
                                           kept_meshes.end(),
                                           [&](const auto &e) { return e.second == candidate; });
          if (claimed || kept.meshes.count(mesh_key) != 0) {
            continue;
          }
          array<Node *> used_shaders;
          used_shaders.push_back_slow(surface);
          candidate->set_used_shaders(used_shaders);
          geometry = candidate;
          kept_meshes[mesh_key] = geometry;
          break;
        }
      }
    }
    if (geometry == nullptr) {
      if (strands) {
        Hair *hair = scene->create_node<Hair>();
        fill_hair(hair, src, surface);
        geometry = hair;
      }
      else {
        Mesh *mesh = scene->create_node<Mesh>();
        array<Node *> used_shaders;
        used_shaders.push_back_slow(surface);
        mesh->set_used_shaders(used_shaders);
        if (displaced && !baked) {
          /* Diced as the camera sees it, so never reused. */
          build_displaced(mesh, src, s, tfm);
        }
        else {
          fill_mesh(mesh, src);
        }
        geometry = mesh;
      }
      if (!displaced && src.geometry_key != 0) {
        kept_meshes[mesh_key] = geometry;
      }
      else {
        loose_geometry.insert(geometry);
      }
    }
    Object *object = nullptr;
    if (slot < kept.objects.size()) {
      object = kept.objects[slot];
    }
    else {
      object = scene->create_node<Object>();
      kept.objects.push_back(object);
    }
    slot++;
    object->set_geometry(geometry);
    object->set_tfm(tfm);
    sync_mesh_motion(object, geometry, src, !displaced && src.geometry_key == 0);
    set_visibility(object, src, s.direct_caustics != 0, s.lamps_only != 0);
    /* Cryptomatte names and the Segment ID colour. Cycles rehashes the
     * object name only when the asset name changes, so a kept object
     * that takes another mesh's name is tagged. */
    const ustring name(src.name != nullptr ? src.name : "");
    if (object->name != name) {
      object->name = name;
      object->tag_asset_name_modified();
    }
    object->set_asset_name(ustring(src.asset_name != nullptr ? src.asset_name : ""));
    object->set_color(f3(src.segment_color));
    /* Always set: a kept object may have had another mesh's id. */
    object->set_random_id(src.random_id);
    object->set_is_bake_target(baked);
    if (surface != scene->default_surface && src.material_name != nullptr) {
      surface->name = ustring(src.material_name);
    }
    /* Tell Cycles what changed, as its Hydra delegate does: setters only
     * mark sockets, and an untagged change (a moved item) would keep the
     * old BVH. Nothing changed, nothing tagged, no geometry work. */
    if (geometry->is_modified()) {
      geometry->tag_update(scene, true);
    }
    if (object->is_modified()) {
      object->tag_update(scene);
    }
  }
  /* Drop what the new scene doesn't use: spare objects first, then the
   * geometry and surfaces nothing points at any more. */
  if (slot < kept.objects.size()) {
    set<Object *> spare(kept.objects.begin() + slot, kept.objects.end());
    delete_any(scene, spare);
    kept.objects.resize(slot);
  }
  set<Geometry *> unused_geometry = kept.loose_geometry;
  set<Geometry *> still_used;
  for (const auto &[key, mesh] : kept_meshes) {
    still_used.insert(mesh);
  }
  for (const auto &[key, mesh] : kept.meshes) {
    if (still_used.count(mesh) == 0) {
      unused_geometry.insert(mesh);
    }
  }
  delete_any(scene, unused_geometry);
  set<Shader *> unused_shaders = kept.loose_shaders;
  for (const auto &[key, shader] : kept.shaders) {
    if (shaders.find(key) == shaders.end()) {
      unused_shaders.insert(shader);
    }
  }
  delete_any(scene, unused_shaders);
  kept.shaders = std::move(shaders);
  kept.meshes = std::move(kept_meshes);
  kept.loose_shaders = std::move(loose_shaders);
  kept.loose_geometry = std::move(loose_geometry);
}

#if defined(WITH_OPENVDB) && defined(WITH_NANOVDB)
/* A float grid from an OcVolume's dense voxels (x fastest), voxel centres
 * placed in the volume's own space. */
openvdb::FloatGrid::Ptr dense_grid(const OcVolume &src, const float *values, const char *name)
{
  openvdb::FloatGrid::Ptr grid = openvdb::FloatGrid::create(0.0f);
  const int nx = int(src.dims[0]), ny = int(src.dims[1]), nz = int(src.dims[2]);
  if (nx > 0 && ny > 0 && nz > 0) {
    /* OcVolume keeps x fastest: OpenVDB's LayoutXYZ (its LayoutZYX, the
     * default, keeps z fastest). */
    const openvdb::CoordBBox box(0, 0, 0, nx - 1, ny - 1, nz - 1);
    const openvdb::tools::Dense<const float, openvdb::tools::LayoutXYZ> dense(box, values);
    openvdb::tools::copyFromDense(dense, *grid, std::max(src.cutoff, 0.0f));
  }
  const double dx = src.voxel_size > 0.0f ? double(src.voxel_size) : 1.0;
  openvdb::math::Transform::Ptr xform = openvdb::math::Transform::createLinearTransform(dx);
  xform->postTranslate(openvdb::Vec3d(double(src.origin[0]) + 0.5 * dx,
                                      double(src.origin[1]) + 0.5 * dx,
                                      double(src.origin[2]) + 0.5 * dx));
  grid->setTransform(xform);
  grid->setName(name);
  return grid;
}

/* `name` from `file` as a float grid, or nullptr (no such grid, not a
 * float grid, or the file can't be read). */
openvdb::GridBase::ConstPtr file_grid(const char *file, const char *name)
{
  if (file == nullptr || name == nullptr || name[0] == '\0') {
    return nullptr;
  }
  try {
    /* Registers the grid types reading needs; safe to call again. */
    openvdb::initialize();
    openvdb::io::File vdb(file);
    vdb.open(false);
    if (!vdb.hasGrid(name)) {
      return nullptr;
    }
    openvdb::GridBase::Ptr grid = vdb.readGrid(name);
    vdb.close();
    return grid->isType<openvdb::FloatGrid>() ? grid : nullptr;
  }
  catch (const std::exception &) {
    return nullptr;
  }
}

/* One grid of `src` as the volume attribute `std`, or nothing when it has
 * no such grid. */
bool add_volume_grid(Scene *scene,
                     Volume *volume,
                     const OcVolume &src,
                     const float *values,
                     const char *file_name,
                     AttributeStandard std,
                     const char *name)
{
  openvdb::GridBase::ConstPtr grid;
  if (src.file != nullptr && src.file[0] != '\0') {
    grid = file_grid(src.file, file_name);
  }
  else if (values != nullptr) {
    grid = dense_grid(src, values, name);
  }
  if (grid == nullptr) {
    return false;
  }
  unique_ptr<ImageLoader> loader = make_unique<VDBImageLoader>(
      grid, name, std::max(src.cutoff, 0.0f));
  ImageParams params;
  params.frame = 0.0f;
  Attribute *attr = volume->attributes.add(std);
  attr->data_voxel_for_write() = scene->image_manager->add_image(std::move(loader), params, false);
  return true;
}

/* The viewport's fire on `pv`: emission from the temperature grid mapped
 * through fire_low .. fire_high (OcVolume.fire_*). */
void volume_fire(ShaderGraph *graph, PrincipledVolumeNode *pv, const OcVolume &src)
{
  AttributeNode *temperature = graph->create_node<AttributeNode>();
  temperature->set_attribute(ustring("temperature"));
  MapRangeNode *heat = graph->create_node<MapRangeNode>();
  heat->set_range_type(NODE_MAP_RANGE_LINEAR);
  heat->set_clamp(true);
  heat->set_from_min(src.fire_low);
  heat->set_from_max(src.fire_high > src.fire_low ? src.fire_high : src.fire_low + 1e-5f);
  heat->set_to_min(0.0f);
  heat->set_to_max(1.0f);
  graph->connect(temperature->output("Fac"), heat->input("Value"));
  MathNode *square = graph->create_node<MathNode>();
  square->set_math_type(NODE_MATH_POWER);
  square->set_value2(2.0f);
  graph->connect(heat->output("Result"), square->input("Value1"));
  MathNode *strength = graph->create_node<MathNode>();
  strength->set_math_type(NODE_MATH_MULTIPLY);
  strength->set_value2(src.fire_strength);
  graph->connect(square->output("Value"), strength->input("Value1"));
  graph->connect(strength->output("Value"), pv->input("Emission Strength"));
  MapRangeNode *kelvin = graph->create_node<MapRangeNode>();
  kelvin->set_range_type(NODE_MAP_RANGE_LINEAR);
  kelvin->set_from_min(0.0f);
  kelvin->set_from_max(1.0f);
  kelvin->set_to_min(800.0f);
  kelvin->set_to_max(6500.0f);
  graph->connect(heat->output("Result"), kelvin->input("Value"));
  BlackbodyNode *blackbody = graph->create_node<BlackbodyNode>();
  graph->connect(kelvin->output("Result"), blackbody->input("Temperature"));
  /* MixColorNode, not the legacy MixNode: Cycles' volume optimiser asks
   * the legacy node for a "Factor" input it doesn't have and crashes
   * whenever the blend isn't folded away (0 < fire_blackbody < 1). */
  MixColorNode *mix = graph->create_node<MixColorNode>();
  mix->set_blend_type(NODE_MIX_BLEND);
  mix->set_fac(std::clamp(src.fire_blackbody, 0.0f, 1.0f));
  mix->set_a(f3(src.fire_color));
  graph->connect(blackbody->output("Color"), mix->input("B"));
  if (src.fire_core <= 0.0f) {
    graph->connect(mix->output("Result"), pv->input("Emission Color"));
    return;
  }
  /* Flame Core: the hottest fire turns fire_core_color, as the viewport's
   * smoothstep(fire_core_low, fire_core_high, temperature). */
  MapRangeNode *core = graph->create_node<MapRangeNode>();
  core->set_range_type(NODE_MAP_RANGE_SMOOTHSTEP);
  core->set_clamp(true);
  core->set_from_min(src.fire_core_low);
  core->set_from_max(src.fire_core_high > src.fire_core_low ? src.fire_core_high :
                                                              src.fire_core_low + 1e-5f);
  core->set_to_min(0.0f);
  core->set_to_max(1.0f);
  graph->connect(temperature->output("Fac"), core->input("Value"));
  MixColorNode *tint = graph->create_node<MixColorNode>();
  tint->set_blend_type(NODE_MIX_BLEND);
  tint->set_b(f3(src.fire_core_color));
  graph->connect(core->output("Result"), tint->input("Factor"));
  graph->connect(mix->output("Result"), tint->input("A"));
  graph->connect(tint->output("Result"), pv->input("Emission Color"));
}

/* The Principled Volume an OcVolume renders with. */
Shader *volume_shader(Scene *scene, const OcVolume &src, bool has_temperature, bool has_flame)
{
  unique_ptr<ShaderGraph> graph = make_unique<ShaderGraph>();
  PrincipledVolumeNode *pv = graph->create_node<PrincipledVolumeNode>();
  pv->set_color(f3(src.color));
  pv->set_density(src.density_scale);
  pv->set_density_attribute(ustring("density"));
  pv->set_color_attribute(ustring());
  pv->set_absorption_color(f3(src.absorption_color));
  pv->set_anisotropy(src.anisotropy);
  /* Temperature: the grid plus the offset, linked, so the attribute isn't
   * multiplied in as Principled Volume's own Temperature Attribute is. */
  pv->set_temperature_attribute(ustring());
  pv->set_blackbody_intensity(has_temperature ? src.blackbody_intensity : 0.0f);
  pv->set_blackbody_tint(f3(src.blackbody_tint));
  if (has_temperature && src.blackbody_intensity > 0.0f) {
    AttributeNode *temperature = graph->create_node<AttributeNode>();
    temperature->set_attribute(ustring("temperature"));
    MathNode *add = graph->create_node<MathNode>();
    add->set_math_type(NODE_MATH_ADD);
    add->set_value2(src.temperature_offset);
    graph->connect(temperature->output("Fac"), add->input("Value1"));
    graph->connect(add->output("Value"), pv->input("Temperature"));
  }
  pv->set_emission_color(f3(src.flame_color));
  pv->set_emission_strength(0.0f);
  if (has_flame && src.flame_strength > 0.0f) {
    AttributeNode *flame = graph->create_node<AttributeNode>();
    flame->set_attribute(ustring("flame"));
    MathNode *scale = graph->create_node<MathNode>();
    scale->set_math_type(NODE_MATH_MULTIPLY);
    scale->set_value2(src.flame_strength);
    graph->connect(flame->output("Fac"), scale->input("Value1"));
    graph->connect(scale->output("Value"), pv->input("Emission Strength"));
  }
  if (has_temperature && src.fire_strength > 0.0f && (!has_flame || src.flame_strength <= 0.0f)) {
    volume_fire(graph.get(), pv, src);
  }
  graph->connect(pv->output("Volume"), graph->output()->input("Volume"));
  Shader *shader = scene->create_node<Shader>();
  shader->set_volume_interpolation_method(src.smooth ? VOLUME_INTERPOLATION_CUBIC :
                                                       VOLUME_INTERPOLATION_LINEAR);
  shader->set_graph(std::move(graph));
  shader->tag_update(scene);
  return shader;
}
#endif

/* Smoke and fire: one Cycles Volume per OcVolume, built anew each render. */
void sync_volumes(Kept &kept, Scene *scene, const OcSettings &s)
{
  delete_any(scene, kept.volume_objects);
  delete_any(scene, kept.volume_geometry);
  delete_any(scene, kept.volume_shaders);
  kept.volume_objects.clear();
  kept.volume_geometry.clear();
  kept.volume_shaders.clear();
#if defined(WITH_OPENVDB) && defined(WITH_NANOVDB)
  for (uint32_t k = 0; s.volumes != nullptr && k < s.volume_count; k++) {
    const OcVolume &src = s.volumes[k];
    Volume *volume = scene->create_node<Volume>();
    const bool has_density = add_volume_grid(
        scene, volume, src, src.density, src.density_grid, ATTR_STD_VOLUME_DENSITY, "density");
    const bool has_temperature = add_volume_grid(scene,
                                                 volume,
                                                 src,
                                                 src.temperature,
                                                 src.temperature_grid,
                                                 ATTR_STD_VOLUME_TEMPERATURE,
                                                 "temperature");
    const bool has_flame = add_volume_grid(
        scene, volume, src, src.flame, src.flame_grid, ATTR_STD_VOLUME_FLAME, "flame");
    if (!has_density && !has_temperature && !has_flame) {
      scene->delete_node(volume);
      continue;
    }
    volume->merge_grids(scene);
    volume->set_object_space(true);
    if (src.step_scale > 0.0f && src.voxel_size > 0.0f) {
      volume->set_step_size(src.step_scale * src.voxel_size);
    }
    Shader *shader = volume_shader(scene, src, has_temperature, has_flame);
    array<Node *> used_shaders;
    used_shaders.push_back_slow(shader);
    volume->set_used_shaders(used_shaders);
    Object *object = scene->create_node<Object>();
    object->set_geometry(volume);
    const float *m = src.transform;
    object->set_tfm(
        make_transform(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]));
    object->name = ustring(src.name != nullptr ? src.name : "");
    volume->tag_update(scene, true);
    object->tag_update(scene);
    kept.volume_objects.insert(object);
    kept.volume_geometry.insert(volume);
    kept.volume_shaders.insert(shader);
  }
#else
  (void)scene;
  (void)s;
#endif
}

void sync_scene(Kept &kept, Scene *scene, const OcMesh *meshes, uint32_t mesh_count, const OcSettings &s)
{
  sync_camera(scene, s);
  sync_default_surface(kept, scene, s);
  sync_world(kept, scene, s);
  sync_lights(kept, scene, s);
  sync_meshes(kept, scene, meshes, mesh_count, s);
  sync_volumes(kept, scene, s);
}

/* Set once a GPU render fails (no kernel for this card, a driver or HIP
 * runtime too old, out of graphics memory...): the rest of this run renders
 * on the CPU instead of failing every time. */
std::atomic<bool> gpu_failed{false};

/* What ranks one graphics card above another. Cycles' DeviceInfo has no
 * size or "built in" flag, so these come from the driver's own attribute
 * list (Device::device_capabilities). */
struct GpuTraits {
  /* NVIDIA streaming multiprocessors / AMD compute units: the card's size. */
  int compute_units = 0;
  /* Built into the processor (an AMD APU, say), so often slower than it. */
  bool integrated = false;
};

/* Driver ("CUDA" or "HIP") and device number -> its traits. */
using GpuTraitsMap = std::map<std::pair<std::string, int>, GpuTraits>;

/* Reads Device::device_capabilities' text. Each driver has a section
 * ("CUDA device capabilities:"), each device in it a "\t<name>" line in
 * device-number order, then "\t\t<attribute>\t\t\t<value>" lines. Anything
 * it doesn't recognise is skipped, so a changed layout only loses the
 * ranking (Auto then falls back to the drivers' own order). */
GpuTraitsMap parse_gpu_traits(const std::string &text)
{
  GpuTraitsMap traits;
  std::string driver;
  int num = -1;
  size_t start = 0;
  while (start <= text.size()) {
    size_t end = text.find('\n', start);
    if (end == std::string::npos) {
      end = text.size();
    }
    const std::string line = text.substr(start, end - start);
    start = end + 1;
    if (line.rfind("CUDA device capabilities", 0) == 0) {
      driver = "CUDA";
      num = -1;
    }
    else if (line.rfind("HIP device capabilities", 0) == 0) {
      driver = "HIP";
      num = -1;
    }
    else if (!driver.empty() && line.size() > 1 && line[0] == '\t' && line[1] != '\t') {
      num++;
    }
    else if (!driver.empty() && num >= 0 && line.rfind("\t\t", 0) == 0) {
      const size_t tab = line.find('\t', 2);
      if (tab == std::string::npos) {
        continue;
      }
      const std::string attribute = line.substr(2, tab - 2);
      const int value = std::atoi(line.c_str() + line.find_last_of('\t') + 1);
      GpuTraits &t = traits[{driver, num}];
      if (attribute == "CU_DEVICE_ATTRIBUTE_INTEGRATED" ||
          attribute == "hipDeviceAttributeIntegrated")
      {
        t.integrated = value != 0;
      }
      else if (attribute == "CU_DEVICE_ATTRIBUTE_MULTIPROCESSOR_COUNT" ||
               attribute == "hipDeviceAttributeMultiprocessorCount")
      {
        t.compute_units = value;
      }
    }
  }
  return traits;
}

/* The traits of every CUDA and HIP card, read once per run (the cards
 * don't change while Operandi runs). Metal lists one GPU, so it needs none. */
const GpuTraitsMap &gpu_traits()
{
  static const GpuTraitsMap traits = parse_gpu_traits(
      Device::device_capabilities(DEVICE_MASK_CUDA | DEVICE_MASK_HIP));
  return traits;
}

GpuTraits traits_of(const DeviceInfo &gpu)
{
  /* OptiX runs on a CUDA card and keeps its CUDA device number. */
  const char *driver = gpu.type == DEVICE_HIP ? "HIP" : "CUDA";
  const auto found = gpu_traits().find({driver, gpu.num});
  return found == gpu_traits().end() ? GpuTraits() : found->second;
}

/* True when `a` should render rather than `b`: a card of its own before a
 * built-in one, then OptiX (an NVIDIA RTX card's ray tracing cores), then
 * the bigger card, then one that isn't also driving a display. Ties keep
 * the drivers' order (CUDA lists the fastest first). */
bool better_gpu(const DeviceInfo &a, const DeviceInfo &b)
{
  const GpuTraits ta = traits_of(a), tb = traits_of(b);
  const auto rank = [](const DeviceInfo &d, const GpuTraits &t) {
    return std::make_tuple(!t.integrated, d.type == DEVICE_OPTIX, t.compute_units, !d.display_device);
  };
  return rank(a, ta) > rank(b, tb);
}

/* The graphics cards s.use_gpu allows: working driver, not failed this run,
 * and under Auto not built into the processor. */
vector<DeviceInfo> allowed_gpus(const OcSettings &s)
{
  vector<DeviceInfo> allowed;
  if (s.use_gpu == OC_DEVICE_CPU || gpu_failed) {
    return allowed;
  }
  const vector<DeviceInfo> gpus = Device::available_devices(DEVICE_MASK_METAL | DEVICE_MASK_CUDA |
                                                            DEVICE_MASK_OPTIX | DEVICE_MASK_HIP |
                                                            DEVICE_MASK_ONEAPI);
  for (const DeviceInfo &gpu : gpus) {
    /* Cycles also enumerates devices with an incompatible driver for its device list. */
    if (!gpu.meets_driver_requirement) {
      continue;
    }
    /* Auto leaves built-in cards to the CPU; Graphics Card takes them. */
    if (s.use_gpu == OC_DEVICE_AUTO && traits_of(gpu).integrated) {
      continue;
    }
    allowed.push_back(gpu);
  }
  return allowed;
}

/* What the render window shows for several cards: "2 x NVIDIA GeForce RTX
 * 4090 (OptiX)" when they match, otherwise their names joined with " + ". */
std::string cards_description(const vector<DeviceInfo> &cards)
{
  bool same = true;
  for (const DeviceInfo &card : cards) {
    same &= card.description == cards.front().description;
  }
  if (same) {
    return std::to_string(cards.size()) + " x " + cards.front().description;
  }
  std::string joined;
  for (const DeviceInfo &card : cards) {
    joined += (joined.empty() ? "" : " + ") + card.description;
  }
  return joined;
}

/* Tells Cycles where its files are. Cycles keeps the folder in one plain
 * string for the whole program, and path_init() writes it without a lock.
 * Renders that started together all wrote it at once, which damaged memory
 * another thread then crashed on. One writer at a time, and only when the
 * folder changes, so later renders can read it safely. */
void set_resource_path(const char *path)
{
  static std::mutex mutex;
  static std::string current;
  const std::lock_guard<std::mutex> lock(mutex);
  if (current != path) {
    path_init(path);
    current = path;
  }
}

/* The device s.use_gpu asks for (OC_DEVICE_*): the best graphics card that
 * is present, allowed and hasn't failed this run, otherwise the CPU. Unless
 * s.single_gpu, every other allowed card of the best card's kind (OptiX,
 * CUDA, HIP...) joins it and Cycles splits each picture between them. Only
 * one kind at a time, as Blender does: the same NVIDIA card is listed once
 * for CUDA and once for OptiX, and a card without OptiX would hold the
 * others back to CUDA. The CPU never joins: it slows a graphics card down
 * more often than it helps. */
DeviceInfo pick_device(const OcSettings &s)
{
  /* Cycles must know where its GPU kernels (shipped precompiled, or
   * compiled from its sources on first use) are BEFORE its first device
   * scan: that scan checks each GPU back end for kernels once and keeps the
   * answer for the whole run. Set later, a scan that looked next to the
   * program found none and every render stayed on the CPU (Windows test
   * build, 2026-12-06). */
  if (s.resource_path != nullptr && s.resource_path[0] != '\0') {
    set_resource_path(s.resource_path);
  }
  const vector<DeviceInfo> gpus = allowed_gpus(s);
  const DeviceInfo *best = nullptr;
  for (const DeviceInfo &gpu : gpus) {
    if (best == nullptr || better_gpu(gpu, *best)) {
      best = &gpu;
    }
  }
  if (best != nullptr) {
    vector<DeviceInfo> cards = {*best};
    for (const DeviceInfo &gpu : gpus) {
      if (!s.single_gpu && &gpu != best && gpu.type == best->type) {
        cards.push_back(gpu);
      }
    }
    if (cards.size() == 1) {
      return *best;
    }
    DeviceInfo multi = Device::get_multi_device(cards, int(s.threads), true);
    /* Every card keeps its own full copy of the scene. When the driver says
     * two cards can read each other's memory, Cycles would otherwise store
     * each texture and buffer on only one of them and have the other read
     * it across the PCIe slot: slower, and on two GeForce cards without a
     * bridge it crashed bigger (tiled) renders (tester, 2x RTX 5080,
     * Windows, 2026-12-13). Blender also keeps this off unless the user
     * asks for it ("Distribute memory across devices"). */
    multi.has_peer_memory = false;
    multi.description = cards_description(cards);
    return multi;
  }
  const vector<DeviceInfo> cpus = Device::available_devices(DEVICE_MASK_CPU);
  return cpus.empty() ? DeviceInfo() : cpus.front();
}

/* The device ids on_device reports: the card's own, or for several cards
 * each card's id joined with "|" (Cycles' own combined id runs them
 * together with nothing between). */
std::string reported_device_ids(const DeviceInfo &device)
{
  if (device.multi_devices.empty()) {
    return device.id;
  }
  std::string ids;
  for (const DeviceInfo &card : device.multi_devices) {
    ids += (ids.empty() ? "" : "|") + card.id;
  }
  return ids;
}

/* Where and with which denoiser a picture is cleaned up (CP-42, CP-43).
 * Denoise on Graphics Card off, or a CPU render: Open Image Denoise on the
 * CPU. Otherwise OptiX when the render's card has it (Automatic or OptiX),
 * or another OptiX card when OptiX was asked for by name; else Open Image
 * Denoise on the render's card when its back end is there (OIDN loads those
 * at run time), and on the CPU when not, so a GPU without one still gets a
 * denoised picture. */
struct DenoisePick {
  DeviceInfo device;
  DenoiserType type;
};

DenoisePick pick_denoiser(const DeviceInfo &device, const OcSettings &s)
{
  const vector<DeviceInfo> cpus = Device::available_devices(DEVICE_MASK_CPU);
  const DeviceInfo cpu = cpus.empty() ? device : cpus.front();
  if (s.denoise_on_gpu == 0 || device.type == DEVICE_CPU) {
    return {cpu, DENOISER_OPENIMAGEDENOISE};
  }
  if (s.denoiser != OC_DENOISER_OIDN && (device.denoisers & DENOISER_OPTIX)) {
    return {device, DENOISER_OPTIX};
  }
  if (s.denoiser == OC_DENOISER_OPTIX) {
    for (const DeviceInfo &optix : Device::available_devices(DEVICE_MASK_OPTIX)) {
      if (optix.denoisers & DENOISER_OPTIX) {
        return {optix, DENOISER_OPTIX};
      }
    }
  }
  if (device.denoisers & DENOISER_OPENIMAGEDENOISE) {
    return {device, DENOISER_OPENIMAGEDENOISE};
  }
  return {cpu, DENOISER_OPENIMAGEDENOISE};
}

}  // namespace

/* A kept renderer (operandi_cycles.h). */
struct OcSession {
  unique_ptr<Session> session;
  SessionParams params;
  /* Owned by `session`. */
  BufferOutputDriver *driver = nullptr;
  Kept kept;
};

namespace {

/* A working-set estimate from the actual render snapshot. Count resident
 * triangle data and BVH build scratch, plus float film and denoising passes.
 * Image maps and backend-specific allocations are covered by live readings. */
uint64_t estimated_card_peak(const OcMesh *meshes, uint32_t count, const OcSettings &s,
                             uint32_t width, uint32_t height)
{
  constexpr uint64_t rgba = 4 * sizeof(float);
  constexpr uint64_t bvh_and_scratch = 2 * (6 * sizeof(float) + 2 * sizeof(uint32_t));
  constexpr uint64_t denoise_passes = 3;  /* albedo, normal, output */
  uint64_t passes = 1ull + s.pass_count + s.value_count + s.light_group_count;
  uint64_t bytes = uint64_t(width) * height * rgba * (passes + (s.denoise ? denoise_passes : 0));
  set<std::pair<uint64_t, uint64_t>> seen;
  for (uint32_t i = 0; i < count; ++i) {
    const OcMesh &mesh = meshes[i];
    // Displaced placements each get their own mesh in sync_meshes.
    const bool displaced = mesh.surface && mesh.surface->displacement >= 0;
    if (!displaced && mesh.geometry_key && !seen.insert({mesh.geometry_key, mesh.surface_key}).second) {
      continue;
    }
    const uint64_t corners = 3ull * mesh.triangle_count;
    bytes += uint64_t(mesh.vertex_count) * rgba + mesh.triangle_count * bvh_and_scratch;
    bytes += corners * (sizeof(uint32_t) + (mesh.uvs ? 2 * sizeof(float) : 0) +
                        (mesh.normals ? 3 * sizeof(float) : 0));
    bytes += uint64_t(mesh.curve_key_count) * (rgba + bvh_and_scratch);
    if (mesh.attribute_values && mesh.surface) {
      bytes += corners * rgba * mesh.surface->attribute_count;
    }
  }
  return bytes;
}

/* The rendered area, in pixels from the picture's top-left corner: the
 * region, or the whole picture. */
struct Area {
  uint32_t x = 0, y = 0, width = 0, height = 0;
};

/* Checks the picture size and region; false (with `error` set) when either
 * is out of range. */
bool rendered_area(const OcSettings &s, Area &area, char *error, size_t error_len)
{
  if (s.width == 0 || s.height == 0 || s.width > 16384 || s.height > 16384) {
    set_error(error, error_len, "Image size must be between 1 and 16384 pixels");
    return false;
  }
  const bool has_region = s.region[2] != 0 && s.region[3] != 0;
  area.x = has_region ? s.region[0] : 0;
  area.y = has_region ? s.region[1] : 0;
  area.width = has_region ? s.region[2] : s.width;
  area.height = has_region ? s.region[3] : s.height;
  if (area.x >= s.width || area.y >= s.height || area.width > s.width - area.x ||
      area.height > s.height - area.y)
  {
    set_error(error, error_len, "The render region must lie inside the picture");
    return false;
  }
  return true;
}

/* How Cycles renders `s` on `device`, denoising on `denoiser`: an offline
 * (background) render; the live viewport changes what it needs. */
SessionParams session_params_for(const OcSettings &s,
                                 const DeviceInfo &device,
                                 const DeviceInfo &denoiser)
{
  SessionParams session_params;
  session_params.device = device;
  session_params.denoise_device = denoiser;
  session_params.background = true;
  /* Not headless, so Cycles hands over the picture while it renders. */
  session_params.headless = false;
  session_params.samples = int(s.samples == 0 ? 1 : s.samples);
  session_params.threads = int(s.threads); /* 0 = all cores */
  /* A picture bigger than one tile (over 2048 x 2048 pixels) renders tile
   * by tile into a file; keep that file in the system's temporary folder,
   * not whatever folder Operandi was started from. */
  {
    std::error_code ec;
    const std::filesystem::path temp = std::filesystem::temp_directory_path(ec);
    if (!ec) {
      session_params.temp_dir = temp.string();
    }
  }
  session_params.time_limit = s.time_limit > 0.0f ? double(s.time_limit) : 0.0;
  /* RS-C54: the Render item's Performance tab. */
  session_params.use_auto_tile = s.use_tiling != 0;
  if (s.tile_size > 0) {
    session_params.tile_size = int(s.tile_size);
  }
  return session_params;
}

SceneParams scene_params_for(const OcSettings &s)
{
  SceneParams scene_params;
  scene_params.shadingsystem = SHADINGSYSTEM_SVM;
  scene_params.texture_limit = int(std::min(s.texture_size_limit, uint32_t(INT32_MAX)));
  scene_params.use_bvh_spatial_split = s.bvh_spatial_splits != 0;
  scene_params.use_bvh_compact_structure = s.bvh_compact != 0;
  return scene_params;
}

/* True when a kept session can't serve `session_params` and `scene_params`:
 * a new device or denoise device, a texture cap change (which must also
 * drop the uploaded images) or a BVH switch change (the scene's parameters
 * are fixed when it is made). */
bool session_outdated(const Session *session,
                      const SessionParams &kept,
                      const SessionParams &session_params,
                      const SceneParams &scene_params)
{
  return session == nullptr || kept.modified(session_params) ||
         !(kept.denoise_device == session_params.denoise_device) ||
         session->scene->params.modified(scene_params);
}

/* The bounce limits. -1 keeps Cycles' default (the integrator socket's
 * default value), set again so a kept session forgets an earlier render's
 * limit. */
void set_bounce_limits(Integrator *integrator, const OcSettings &s)
{
  auto limit = [&](int32_t wanted, const char *socket) {
    if (wanted >= 0) {
      return int(wanted);
    }
    const SocketType *type = integrator->type->find_input(ustring(socket));
    return type != nullptr ? *static_cast<const int *>(type->default_value) : 7;
  };
  integrator->set_max_diffuse_bounce(limit(s.max_diffuse_bounces, "max_diffuse_bounce"));
  integrator->set_max_glossy_bounce(limit(s.max_glossy_bounces, "max_glossy_bounce"));
  integrator->set_max_transmission_bounce(
      limit(s.max_transmission_bounces, "max_transmission_bounce"));
  integrator->set_max_bounce(limit(s.max_bounces, "max_bounce"));
  integrator->set_transparent_max_bounce(
      limit(s.max_transparent_bounces, "transparent_max_bounce"));
  integrator->set_max_volume_bounce(limit(s.max_volume_bounces, "max_volume_bounce"));
}

/* The Render item's Cycles-only rows (RS-C list, CP-01..CP-10), the pixel
 * filter and adaptive sampling. Set every render so a kept session forgets
 * an earlier render's values. */
void set_sampling_rows(Scene *scene, const OcSettings &s)
{
  Integrator *integrator = scene->integrator;
  integrator->set_adaptive_min_samples(int(s.min_samples));
  integrator->set_seed(int(s.seed));
  integrator->set_sample_clamp_direct(s.sample_clamp_direct > 0.0f ? s.sample_clamp_direct :
                                                                     0.0f);
  integrator->set_use_light_tree(s.light_tree != 0);
  integrator->set_light_sampling_threshold(s.light_threshold > 0.0f ? s.light_threshold : 0.0f);
  integrator->set_filter_glossy(s.filter_glossy > 0.0f ? s.filter_glossy : 0.0f);
  integrator->set_use_guiding(s.path_guiding != 0);
  integrator->set_use_surface_guiding(s.surface_guiding != 0);
  integrator->set_use_volume_guiding(s.volume_guiding != 0);
  integrator->set_guiding_training_samples(
      s.guiding_training_samples > 0 ? int(s.guiding_training_samples) : 128);
  integrator->set_volume_step_rate(s.volume_step_rate > 0.0f ? s.volume_step_rate : 1.0f);
  integrator->set_volume_max_steps(s.volume_max_steps > 0 ? int(s.volume_max_steps) : 1024);
  integrator->set_sample_clamp_indirect(s.sample_clamp_indirect > 0.0f ? s.sample_clamp_indirect :
                                                                         0.0f);
  integrator->set_sampling_pattern(
      s.sampling_pattern >= 1 && s.sampling_pattern <= 3 ? SamplingPattern(s.sampling_pattern) :
                                                           SAMPLING_PATTERN_BLUE_NOISE_PURE);
  integrator->set_scrambling_distance(
      s.scrambling_distance > 0.0f && s.scrambling_distance < 1.0f ? s.scrambling_distance : 1.0f);
  integrator->set_min_bounce(int(s.min_bounces));
  integrator->set_transparent_min_bounce(int(s.min_transparent_bounces));
  integrator->set_volume_ray_marching(s.volume_biased != 0);
  integrator->set_direct_light_sampling_type(
      s.direct_light_sampling < DIRECT_LIGHT_SAMPLING_NUM ?
          DirectLightSamplingType(s.direct_light_sampling) :
          DIRECT_LIGHT_SAMPLING_MIS);
  integrator->set_caustics_reflective(s.caustics_reflective != 0);
  integrator->set_caustics_refractive(s.caustics_refractive != 0);
  {
    /* RS-S05: the Render item's Antialiasing Filter (OC_FILTER_*). */
    static const FilterType filters[] = {FILTER_BOX, FILTER_GAUSSIAN, FILTER_BLACKMAN_HARRIS};
    const uint32_t kind = s.pixel_filter < 3 ? s.pixel_filter : uint32_t(OC_FILTER_GAUSSIAN);
    scene->film->set_filter_type(filters[kind]);
    scene->film->set_filter_width(s.filter_width > 0.0f ? s.filter_width : 1.5f);
    /* CP-37a..c: the Environment's Mist rows (Cycles' film defaults
     * when unset: start 0, depth 100, falloff 1). */
    scene->film->set_mist_start(s.mist_start >= 0.0f ? s.mist_start : 0.0f);
    scene->film->set_mist_depth(s.mist_depth > 0.0f ? s.mist_depth : 100.0f);
    scene->film->set_mist_falloff(s.mist_falloff > 0.0f ? s.mist_falloff : 1.0f);
  }
  integrator->set_use_adaptive_sampling(s.adaptive_threshold > 0.0f);
  if (s.adaptive_threshold > 0.0f) {
    integrator->set_adaptive_threshold(s.adaptive_threshold);
  }
}

/* Denoising on or off, and how (CP-32..CP-34: Final Color's rows; the
 * Preview sends Cycles' defaults). Out-of-range codes fall back to those
 * defaults. */
void set_denoise_rows(Integrator *integrator,
                      const OcSettings &s,
                      bool denoise,
                      const DenoisePick &pick)
{
  integrator->set_use_denoise(denoise);
  if (!denoise) {
    return;
  }
  integrator->set_denoiser_type(pick.type);
  integrator->set_denoise_use_gpu(pick.device.type != DEVICE_CPU);
  integrator->set_denoiser_quality(
      s.denoise_quality >= DENOISER_QUALITY_HIGH && s.denoise_quality < DENOISER_QUALITY_NUM ?
          DenoiserQuality(s.denoise_quality) :
          DENOISER_QUALITY_HIGH);
  integrator->set_denoiser_passes(
      int(s.denoise_passes & (DENOISER_PASS_ALBEDO | DENOISER_PASS_NORMAL)));
  integrator->set_denoiser_prefilter(s.denoise_prefilter >= DENOISER_PREFILTER_NONE &&
                                             s.denoise_prefilter < DENOISER_PREFILTER_NUM ?
                                         DenoiserPrefilter(s.denoise_prefilter) :
                                         DENOISER_PREFILTER_ACCURATE);
}

/* Cycles' pass type for each Render Output pass (OC_PASS_*). */
PassType output_pass_type(uint32_t which)
{
  static const PassType types[OC_PASS_COUNT] = {
      PASS_DEPTH,
      PASS_NORMAL,
      PASS_DIFFUSE_DIRECT,
      PASS_DIFFUSE_INDIRECT,
      PASS_DIFFUSE_COLOR,
      PASS_GLOSSY_DIRECT,
      PASS_GLOSSY_INDIRECT,
      PASS_GLOSSY_COLOR,
      PASS_TRANSMISSION_DIRECT,
      PASS_TRANSMISSION_INDIRECT,
      PASS_TRANSMISSION_COLOR,
      PASS_EMISSION,
      PASS_AO,
      PASS_AOV_VALUE,
      PASS_AOV_COLOR,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_VALUE,
      PASS_AOV_COLOR, /* UV */
      PASS_AOV_COLOR, /* Segment */
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE, PASS_CRYPTOMATTE,
      PASS_SAMPLE_COUNT,
      PASS_VOLUME_DIRECT,
      PASS_VOLUME_INDIRECT,
      PASS_BACKGROUND,
      PASS_MIST,
      PASS_POSITION,
      PASS_DENOISING_ALBEDO,
      PASS_DENOISING_NORMAL,
  };
  return types[which];
}

/* The name Cycles' pass for a Render Output pass (OC_PASS_*) gets. */
std::string output_pass_name(uint32_t which)
{
  return which == OC_PASS_INCIDENCE ? "operandi_incidence" :
         which == OC_PASS_OBJECT_COORDINATES ? "operandi_object" :
         which == OC_PASS_UV ? "operandi_uv" :
         which == OC_PASS_SEGMENT ? "operandi_segment" :
         which >= OC_PASS_SAMPLE_COUNT ? "operandi_pass_" + std::to_string(which) :
         which >= OC_PASS_CRYPTO_OBJECT_0 ? cryptomatte_pass_name(which) :
         which >= OC_PASS_GROUP_0 ? "operandi_group_" + std::to_string(which - OC_PASS_GROUP_0) :
                                    "operandi_pass_" + std::to_string(which);
}

/* The live viewport's distance pass (LiveDistances). */
constexpr const char *LIVE_DISTANCE_PASS = "operandi_live_distance";

/* The passes `s` asks for, made in the scene, and where each one's picture
 * goes (added to `outputs`, the output driver's list). `live` adds the
 * live viewport's distance pass (a session is always live or never).
 * Passes stay while
 * the same ones are asked for; only where their pictures go changes. */
void sync_passes(Kept &kept,
                 Scene *scene,
                 const OcSettings &s,
                 vector<std::pair<std::string, float *>> &outputs,
                 const bool live = false)
{
  const std::string passes_wanted = pass_signature(s);
  const bool new_passes = kept.passes.empty() || passes_wanted != kept.pass_signature;
  if (new_passes) {
    delete_any(scene, kept.passes);
    kept.passes.clear();
    kept.pass_signature = passes_wanted;
    Pass *pass = scene->create_node<Pass>();
    pass->set_name(ustring("combined"));
    pass->set_type(PASS_COMBINED);
    kept.passes.insert(pass);
    if (live) {
      Pass *distance = scene->create_node<Pass>();
      distance->set_name(ustring(LIVE_DISTANCE_PASS));
      distance->set_type(PASS_DEPTH);
      kept.passes.insert(distance);
    }
  }
  auto add_pass = [&](const std::string &name, PassType type, const char *lightgroup, float *out) {
    if (new_passes) {
      Pass *p = scene->create_node<Pass>();
      p->set_name(ustring(name));
      p->set_type(type);
      /* The denoiser's guides are only kept noisy (Cycles' Blender
       * add-on reads them so too). */
      if (type == PASS_DENOISING_ALBEDO || type == PASS_DENOISING_NORMAL) {
        p->set_mode(PassMode::NOISY);
      }
      if (lightgroup != nullptr) {
        p->set_lightgroup(ustring(lightgroup));
      }
      kept.passes.insert(p);
    }
    outputs.emplace_back(name, out);
  };
  for (uint32_t g = 0; s.light_groups != nullptr && g < s.light_group_count; g++) {
    if (s.light_groups[g] == nullptr || s.light_group_out == nullptr ||
        s.light_group_out[g] == nullptr)
    {
      continue;
    }
    add_pass(s.light_groups[g], PASS_COMBINED, s.light_groups[g], s.light_group_out[g]);
  }
  /* Cycles writes every enabled cryptomatte type at one depth, object
   * first, then material, then asset, into consecutive passes; the
   * passes come in that order (OC_PASS_* order, sorted by the caller). */
  const auto [crypto_types, crypto_depth] = cryptomatte_wanted(s);
  scene->film->set_cryptomatte_passes(CryptomatteType(crypto_types));
  scene->film->set_cryptomatte_depth(crypto_depth);
  for (uint32_t k = 0; s.passes != nullptr && k < s.pass_count; k++) {
    const uint32_t which = s.passes[k];
    if (which >= OC_PASS_COUNT || s.pass_out == nullptr || s.pass_out[k] == nullptr) {
      continue;
    }
    add_pass(output_pass_name(which), output_pass_type(which), nullptr, s.pass_out[k]);
  }
  /* Material values: one colour AOV each, read back like the passes. */
  for (uint32_t k = 0; s.value_passes != nullptr && k < s.value_count; k++) {
    const uint32_t which = s.value_passes[k];
    if (which >= OC_VALUE_COUNT || s.value_out == nullptr || s.value_out[k] == nullptr) {
      continue;
    }
    add_pass(OC_VALUE_NAMES[which], PASS_AOV_COLOR, nullptr, s.value_out[k]);
  }
  scene->integrator->set_ao_distance(
      wants_pass(s, OC_PASS_AO) && s.ao_distance > 0.0f ? s.ao_distance : 1e10f);
}

/* The buffer for `area` of the picture. A region is a smaller buffer placed
 * inside the full picture; Cycles counts full_y from the bottom. */
BufferParams buffer_params_for(const OcSettings &s, const Area &area)
{
  BufferParams buffer_params;
  buffer_params.width = int(area.width);
  buffer_params.height = int(area.height);
  buffer_params.window_width = int(area.width);
  buffer_params.window_height = int(area.height);
  buffer_params.full_x = int(area.x);
  buffer_params.full_y = int(s.height - area.y - area.height);
  buffer_params.full_width = int(s.width);
  buffer_params.full_height = int(s.height);
  return buffer_params;
}

/* Baking on or off (OcSettings.bake), set every render so a kept session
 * forgets an earlier one's. False when the mesh to bake isn't there. */
bool sync_bake(Kept &kept, Scene *scene, const OcSettings &s, BufferOutputDriver &driver)
{
  const bool baking = s.bake.triangles != nullptr;
  scene->bake_manager->set_baking(scene, baking);
  driver.bake = s.bake;
  if (!baking) {
    return true;
  }
  /* Another mesh, or the same one at another place in Cycles' lists. */
  scene->bake_manager->tag_update();
  return std::any_of(kept.objects.begin(), kept.objects.end(), [](const Object *object) {
    return object->get_is_bake_target();
  });
}

/* Cycles' manifests of the names it hashed (RO-Q16). */
void send_cryptomatte_manifests(Scene *scene, const OcSettings &s)
{
  if (s.on_cryptomatte_manifest == nullptr) {
    return;
  }
  const int crypto_types = cryptomatte_wanted(s).first;
  const thread_scoped_lock scene_lock(scene->mutex);
  if (crypto_types & CRYPT_OBJECT) {
    s.on_cryptomatte_manifest(
        s.manifest_user, 0, scene->object_manager->get_cryptomatte_objects(scene).c_str());
  }
  if (crypto_types & CRYPT_MATERIAL) {
    s.on_cryptomatte_manifest(
        s.manifest_user, 1, scene->shader_manager->get_cryptomatte_materials(scene).c_str());
  }
  if (crypto_types & CRYPT_ASSET) {
    s.on_cryptomatte_manifest(
        s.manifest_user, 2, scene->object_manager->get_cryptomatte_assets(scene).c_str());
  }
}

/* The kept session, made afresh when it can't serve these parameters, with
 * its output driver pointed at this render's picture. */
Session &kept_session(OcSession &state,
                      const SessionParams &session_params,
                      const SceneParams &scene_params,
                      const OcSettings &s,
                      const Area &area,
                      float *rgba_out,
                      OcControl *control)
{
  if (session_outdated(state.session.get(), state.params, session_params, scene_params)) {
    state.session.reset();
    state.kept = Kept();
    state.session = make_unique<Session>(session_params, scene_params);
    /* A tiled render's tiles go to a file; once it's full, read it back
     * through the output driver (the whole picture arrives as one tile)
     * and delete it, as Cycles' own apps do. Without this a picture over
     * 2048 x 2048 pixels never arrives. */
    Session *tiled = state.session.get();
    state.session->full_buffer_written_cb = [tiled](string_view filename) {
      tiled->process_full_buffer_from_disk(filename);
      path_remove(string(filename));
    };
    auto driver = make_unique<BufferOutputDriver>(rgba_out,
                                                  int(s.width),
                                                  int(area.x),
                                                  int(area.y),
                                                  int(area.width),
                                                  int(area.height),
                                                  control);
    state.driver = driver.get();
    state.session->set_output_driver(std::move(driver));
  }
  state.params = session_params;
  state.driver->retarget(rgba_out,
                         int(s.width),
                         int(area.x),
                         int(area.y),
                         int(area.width),
                         int(area.height),
                         control);
  return *state.session;
}

/* Throws once when a test asked for it (OC_TEST_THROW_*). `thrown` belongs
 * to the render; several of Cycles' threads can be here at once. */
void throw_if_testing(const OcControl *control,
                      const Progress &progress,
                      std::atomic<bool> &thrown)
{
  const uint32_t command = load_command(control);
  const bool wanted = command == OC_TEST_THROW_PREPARING ||
                      (command == OC_TEST_THROW_SAMPLING && progress.get_current_sample() > 0);
  if (wanted && !thrown.exchange(true)) {
    throw std::runtime_error("a test asked for this error");
  }
}

int render(OcSession &state,
           const OcMesh *meshes,
           uint32_t mesh_count,
           const OcSettings &s,
           float *rgba_out,
           OcControl *control,
           OcReport *report,
           char *error,
           size_t error_len)
{
  Area area;
  if (!rendered_area(s, area, error, error_len)) {
    return 1;
  }
  const DeviceInfo device = pick_device(s);
  if (device.type == DEVICE_NONE) {
    set_error(error, error_len, "Cycles found no render device");
    return 1;
  }
  const bool on_gpu = device.type != DEVICE_CPU;
  if (!on_gpu && control && control->on_device) {
    control->on_device(control->user, nullptr, device.id.c_str(), 0, 0);
  }
  const DenoisePick denoise_pick = pick_denoiser(device, s);
  const bool denoise = s.denoise && denoise_pick.device.denoisers != 0;
  const SessionParams session_params = session_params_for(s, device, denoise_pick.device);
  Session &session = kept_session(
      state, session_params, scene_params_for(s), s, area, rgba_out, control);
  BufferOutputDriver *driver_ptr = state.driver;
  /* A failed or cancelled render leaves Cycles in an unknown state: start
   * afresh next time. */
  struct DropOnFailure {
    OcSession &state;
    bool ok = false;
    ~DropOnFailure()
    {
      if (!ok) {
        state.session.reset();
        state.driver = nullptr;
        state.kept = Kept();
      }
    }
  } drop_on_failure{state};

  /* A failed device constructor sets the session error. Check it before resetting
   * progress or making a reservation on an adapter the CPU retry won't use. */
  if (session.progress.get_error()) {
    set_error(error, error_len, "Cycles: " + session.progress.get_error_message());
    return 1;
  }
  session.progress.reset();
  Scene *scene = session.scene.get();
  {
    const thread_scoped_lock scene_lock(scene->mutex);
    sync_scene(state.kept, scene, meshes, mesh_count, s);
    set_bounce_limits(scene->integrator, s);
    set_sampling_rows(scene, s);
    set_denoise_rows(scene->integrator, s, denoise, denoise_pick);
    sync_passes(state.kept, scene, s, driver_ptr->groups);
    /* After sync_passes: Fast GI's distance overrides the AO pass's. */
    sync_gi_rows(scene->integrator, s.gi);
    if (!sync_bake(state.kept, scene, s, *driver_ptr)) {
      set_error(error, error_len, "The mesh to bake has no polygons");
      return 1;
    }
  }
  const BufferParams buffer_params = buffer_params_for(s, area);

  /* Steering. Cycles' offline renders have no pause of their own, so a
   * pause holds the render thread in the progress callback, which Cycles
   * calls between sample batches (and while it prepares the scene). Finish
   * lowers the sample count to what is done, so Cycles wraps up normally:
   * last pass, denoise, picture. Cancel stops without a picture. */
  const uint32_t total_samples = uint32_t(session_params.samples);
  const std::thread::id caller = std::this_thread::get_id();
  bool finishing = false;
  std::atomic<bool> cancelled{false};
  std::atomic<bool> test_thrown{false};
  /* Called from any thread (Cycles polls it while it works). */
  auto cancel_if_asked = [&]() {
    if (std::this_thread::get_id() != caller) {
      throw_if_testing(control, session.progress, test_thrown);
    }
    if (load_command(control) == OC_CANCEL && !cancelled.exchange(true)) {
      session.progress.set_cancel("Cancelled");
    }
  };
  /* The callbacks borrow these locals: drop them before the locals go. */
  struct DropCallbacks {
    Progress &progress;
    Scene &scene;
    ~DropCallbacks()
    {
      scene.before_scene_upload = nullptr;
      progress.set_update_callback(nullptr);
      progress.set_cancel_callback(nullptr);
    }
  } drop_callbacks{session.progress, *scene};
  if (on_gpu && control && control->on_device) {
    scene->before_scene_upload = [&]() {
      uint64_t registry_id = 0;
#if defined(__APPLE__)
      if (device.type == DEVICE_METAL && device.multi_devices.empty()) {
        registry_id = operandi_metal_registry_id(device.num);
      }
#endif
      control->on_device(control->user, device.description.c_str(),
                         reported_device_ids(device).c_str(), registry_id,
                         estimated_card_peak(meshes, mesh_count, s, area.width, area.height));
    };
  }
  if (control != nullptr) {
    session.progress.set_cancel_callback(cancel_if_asked);
    session.progress.set_update_callback([&]() {
      if (std::this_thread::get_id() == caller) {
        return;
      }
      auto report_progress = [&](uint32_t paused) {
        if (control->on_progress != nullptr) {
          const int done = session.progress.get_current_sample();
          control->on_progress(control->user, uint32_t(done > 0 ? done : 0), total_samples, paused);
        }
      };
      report_progress(0);
      if (control->on_status != nullptr && session.progress.get_current_sample() <= 0) {
        string status, substatus;
        session.progress.get_status(status, substatus);
        control->on_status(control->user, status.c_str());
      }
      if (load_command(control) == OC_PAUSE) {
        report_progress(1);
        while (load_command(control) == OC_PAUSE) {
          std::this_thread::sleep_for(std::chrono::milliseconds(30));
        }
        report_progress(0);
      }
      if (load_command(control) == OC_FINISH && !finishing) {
        finishing = true;
        const int done = session.progress.get_current_sample();
        session.set_samples(done > 1 ? done : 1);
      }
      cancel_if_asked();
    });
  }

  session.reset(session_params, buffer_params);
  session.start();
  session.wait();

  if (cancelled) {
    /* A Preview restart cancels the render it replaces. Keep the session
     * when Cycles had finished taking in the scene (the cancel only cut
     * the sampling short); otherwise its state is unknown, so drop it. */
    {
      const thread_scoped_lock scene_lock(scene->mutex);
      drop_on_failure.ok = !session.progress.get_error() && !scene->need_reset(false);
    }
    set_error(error, error_len, "Cancelled");
    return 1;
  }

  if (session.progress.get_error()) {
    set_error(error, error_len, "Cycles: " + session.progress.get_error_message());
    return 1;
  }
  if (!driver_ptr->written) {
    set_error(error, error_len, "Cycles finished without producing an image");
    return 1;
  }
  drop_on_failure.ok = true;
  send_cryptomatte_manifests(scene, s);
  if (report != nullptr) {
    std::snprintf(report->device, sizeof(report->device), "%s", device.description.c_str());
    report->used_gpu = on_gpu;
    report->denoised = denoise;
    const int done = session.progress.get_current_sample();
    report->samples = uint32_t(done > 0 ? done : 0);
  }
  return 0;
}

}  // namespace

extern "C" OcSession *oc_session_new(void)
{
  try {
    return new OcSession();
  }
  catch (...) {
    return nullptr;
  }
}

extern "C" void oc_session_free(OcSession *session)
{
  try {
    delete session;
  }
  catch (...) {
  }
}

namespace {

/* True when `error` came from Cycles itself (a device, kernel or render
 * failure), not from Operandi's input checks or a cancel; only those are
 * worth retrying on the CPU. */
bool failed_in_cycles(const char *error)
{
  if (error == nullptr) {
    return false;
  }
  const std::string message(error);
  return message.rfind("Cycles", 0) == 0 && message != "Cycles found no render device";
}

}  // namespace

extern "C" int oc_session_render(OcSession *session,
                                 const OcMesh *meshes,
                                 uint32_t mesh_count,
                                 const OcSettings *settings,
                                 float *rgba_out,
                                 OcControl *control,
                                 OcReport *report,
                                 char *error,
                                 size_t error_len)
{
  if (session == nullptr || settings == nullptr || rgba_out == nullptr ||
      (meshes == nullptr && mesh_count != 0))
  {
    set_error(error, error_len, "Missing render input");
    return 1;
  }
  /* Exceptions must not cross into Rust. */
  try {
    const bool on_gpu = pick_device(*settings).type != DEVICE_CPU;
    const int result = render(
        *session, meshes, mesh_count, *settings, rgba_out, control, report, error, error_len);
    if (result == 0 || !on_gpu || !failed_in_cycles(error)) {
      return result;
    }
    /* The GPU couldn't render it: say why on the console, then render this
     * and every later picture on the CPU (pick_device). */
    std::fprintf(stderr, "Operandi: GPU render failed (%s); using the CPU from now on\n", error);
    gpu_failed = true;
    return render(*session, meshes, mesh_count, *settings, rgba_out, control, report, error, error_len);
  }
  catch (const std::exception &e) {
    set_error(error, error_len, std::string("Cycles failed: ") + e.what());
  }
  catch (...) {
    set_error(error, error_len, "Cycles failed with an unknown error");
  }
  session->session.reset();
  session->driver = nullptr;
  session->kept = Kept();
  return 1;
}

/* One render with a session of its own, freed straight after. */
extern "C" int oc_render(const OcMesh *meshes,
                         uint32_t mesh_count,
                         const OcSettings *settings,
                         float *rgba_out,
                         OcControl *control,
                         OcReport *report,
                         char *error,
                         size_t error_len)
{
  OcSession session;
  return oc_session_render(
      &session, meshes, mesh_count, settings, rgba_out, control, report, error, error_len);
}

extern "C" const char *oc_cycles_version(void)
{
  return CYCLES_VERSION_STRING;
}

extern "C" uint32_t oc_volumes_supported(void)
{
#if defined(WITH_OPENVDB) && defined(WITH_NANOVDB)
  return 1;
#else
  return 0;
#endif
}

extern "C" uint32_t oc_has_optix(void)
{
  for (const DeviceInfo &info : Device::available_devices(DEVICE_MASK_OPTIX)) {
    if (info.denoisers & DENOISER_OPTIX) {
      return 1;
    }
  }
  return 0;
}

/* Structs without pointers have the same size everywhere; pin them so an
 * edit that changes one fails here first, as a reminder to bump
 * OC_ABI_VERSION. (Rust compares every struct's size at run time.) */
static_assert(sizeof(OcExpr) == 84, "OcExpr changed: bump OC_ABI_VERSION");
/* OcLight holds pointers since light properties Tier 2, so its size is
 * pinned for 64-bit builds (every supported target); Rust also checks every
 * struct's size at run time. */
static_assert(sizeof(void *) != 8 || sizeof(OcLight) == 192,
              "OcLight changed: bump OC_ABI_VERSION");
static_assert(sizeof(void *) != 8 || sizeof(OcEnvironment) == 176,
              "OcEnvironment changed: bump OC_ABI_VERSION");
static_assert(sizeof(void *) != 8 || sizeof(OcEnvLayer) == 80,
              "OcEnvLayer changed: bump OC_ABI_VERSION");
static_assert(sizeof(void *) != 8 || sizeof(OcMesh) == 256, "OcMesh changed: bump OC_ABI_VERSION");
static_assert(sizeof(OcReport) == 140, "OcReport changed: bump OC_ABI_VERSION");
static_assert(OC_INPUT_COUNT == 27, "Principled inputs changed: bump OC_ABI_VERSION");

extern "C" uint32_t oc_abi_version(void)
{
  return OC_ABI_VERSION;
}

extern "C" size_t oc_struct_size(uint32_t which)
{
  switch (which) {
    case OC_STRUCT_EXPR:
      return sizeof(OcExpr);
    case OC_STRUCT_SURFACE:
      return sizeof(OcSurface);
    case OC_STRUCT_MESH:
      return sizeof(OcMesh);
    case OC_STRUCT_LIGHT:
      return sizeof(OcLight);
    case OC_STRUCT_SETTINGS:
      return sizeof(OcSettings);
    case OC_STRUCT_REPORT:
      return sizeof(OcReport);
    case OC_STRUCT_CONTROL:
      return sizeof(OcControl);
    case OC_STRUCT_ENVIRONMENT:
      return sizeof(OcEnvironment);
    case OC_STRUCT_ENV_LAYER:
      return sizeof(OcEnvLayer);
    case OC_STRUCT_NODE:
      return sizeof(OcNode);
    case OC_STRUCT_NODE_VALUE:
      return sizeof(OcNodeValue);
    case OC_STRUCT_NODE_LINK:
      return sizeof(OcNodeLink);
    case OC_STRUCT_VOLUME:
      return sizeof(OcVolume);
    default:
      return 0;
  }
}

/* ---- The live viewport (oc_live_*) ----
 *
 * One Cycles session that keeps running, as in Blender's viewport: an
 * interactive (not background) session whose render thread waits for work
 * once its picture converges. Each oc_live_update syncs the scene and calls
 * Session::reset, which restarts sampling without a new thread, a new
 * device or a rebuild of the kept geometry. Pictures come through the
 * display driver below, the hook Blender draws through: Cycles picks the
 * resolution while the camera moves (its own start resolution) and sends
 * the denoised picture once there is one. */

namespace {

/* Which oc_live_update the live session's work belongs to. Session::reset
 * only asks for a reset; the render thread applies it at its next step,
 * and until then it may still report the old work (a last picture, or
 * "Rendering Done" as it wakes). Applying a reset restarts the session's
 * progress clock (Progress::set_start_time, interactive sessions only),
 * so work reported while the clock started before the update's own time
 * still belongs to the previous generation. */
class LiveGenerations {
 public:
  /* Called with the scene locked, right before Session::reset. */
  void begin(const uint64_t generation)
  {
    const thread_scoped_lock lock(mutex_);
    previous_ = current_locked();
    pending_ = generation;
    requested_at_ = time_dt();
    applied_ = false;
  }

  /* The generation `progress` reports work for now. */
  uint64_t current(Progress &progress)
  {
    double total = 0.0, render = 0.0;
    progress.get_time(total, render);
    const double started = time_dt() - total;
    const thread_scoped_lock lock(mutex_);
    if (started >= requested_at_) {
      applied_ = true;
    }
    return current_locked();
  }

 private:
  uint64_t current_locked() const
  {
    return applied_ ? pending_ : previous_;
  }

  thread_mutex mutex_;
  uint64_t previous_ = 0;
  uint64_t pending_ = 0;
  double requested_at_ = 0.0;
  bool applied_ = true;
};

/* Each pixel's distance along the view axis, read through Cycles' output
 * driver, which runs right before the display driver's update on the same
 * thread. A pose's distances come from its first sample and never change
 * after it, so they are read once per generation (again while Cycles works
 * at its coarse start resolution): reading copies the render buffers back
 * from a graphics card. */
class LiveDistances {
 public:
  void read(const OutputDriver::Tile &tile, const uint64_t generation)
  {
    fresh_ = false;
    if (generation == generation_ && whole_) {
      return;
    }
    pixels_.resize(size_t(tile.size.x) * tile.size.y);
    fresh_ = tile.get_pass_pixels(LIVE_DISTANCE_PASS, 1, pixels_.data());
    full_ = tile.size;
    generation_ = generation;
    whole_ = false;
  }

  /* The distances just read, for a picture of this size (rows bottom
   * first, packed at the picture's own width), or NULL. */
  const float *take(const int width, const int height)
  {
    whole_ = whole_ || (fresh_ && width == full_.x && height == full_.y);
    return std::exchange(fresh_, false) && width <= full_.x && height <= full_.y ?
               pixels_.data() :
               nullptr;
  }

 private:
  vector<float> pixels_;
  int2 full_ = make_int2(0, 0);
  uint64_t generation_ = 0;
  bool fresh_ = false;
  /* This generation's full-size distances were handed over. */
  bool whole_ = false;
};

/* Cycles' display picture, kept in memory and handed to OcControl.on_live
 * with the generation it belongs to. */
class LiveDisplayDriver : public DisplayDriver {
 public:
  std::atomic<const OcControl *> control{nullptr};
  LiveGenerations generations;
  /* The session's progress (set once the session exists). */
  Progress *progress = nullptr;
  LiveDistances distances;

  void next_tile_begin() override {}

  bool update_begin(const Params & /*params*/, const int width, const int height) override
  {
    width_ = width;
    height_ = height;
    texture_.resize(size_t(width) * height);
    return true;
  }

  half4 *map_texture_buffer() override
  {
    return texture_.data();
  }

  void unmap_texture_buffer() override {}

  /* Cycles clears the display texture before the first picture of a
   * render; the caller keeps showing what it has until one arrives. */
  void zero() override
  {
    std::fill(texture_.begin(), texture_.end(), half4{});
  }

  /* The caller draws: pictures leave through on_live in update_end. */
  void draw(const Params & /*params*/) override {}

  void update_end() override
  {
    const OcControl *c = control.load();
    if (c == nullptr || c->on_live == nullptr || progress == nullptr || width_ <= 0 ||
        height_ <= 0)
    {
      return;
    }
    /* The texture's rows run bottom-first; on_live's run top-first. */
    rgba_.resize(texture_.size() * 4);
    for (int y = 0; y < height_; y++) {
      const half4 *row = texture_.data() + size_t(height_ - 1 - y) * width_;
      float *out = rgba_.data() + size_t(y) * width_ * 4;
      for (int x = 0; x < width_; x++) {
        out[x * 4 + 0] = half_to_float(row[x].x);
        out[x * 4 + 1] = half_to_float(row[x].y);
        out[x * 4 + 2] = half_to_float(row[x].z);
        out[x * 4 + 3] = half_to_float(row[x].w);
      }
    }
    const float *distance = distances.take(width_, height_);
    if (distance != nullptr) {
      distance_.resize(texture_.size());
      for (int y = 0; y < height_; y++) {
        std::memcpy(distance_.data() + size_t(y) * width_,
                    distance + size_t(height_ - 1 - y) * width_,
                    size_t(width_) * sizeof(float));
      }
    }
    /* The first picture at a size holds one sample; the progress still
     * counts the coarser ones before it. */
    const int done = distance != nullptr ? 1 : progress->get_current_sample();
    c->on_live(c->user,
               generations.current(*progress),
               rgba_.data(),
               distance != nullptr ? distance_.data() : nullptr,
               uint32_t(width_),
               uint32_t(height_),
               uint32_t(done > 0 ? done : 0),
               0,
               OC_LIVE_PICTURE,
               nullptr);
  }

 private:
  int width_ = 0;
  int height_ = 0;
  vector<half4> texture_;
  vector<float> rgba_;
  vector<float> distance_;
};

/* Hands the live session's distances to its display driver, which sends
 * them with the picture. */
class LiveOutputDriver : public OutputDriver {
 public:
  /* Owned by the same session. */
  explicit LiveOutputDriver(LiveDisplayDriver &display) : display_(display) {}

  void write_render_tile(const Tile & /*tile*/) override {}

  bool update_render_tile(const Tile &tile) override
  {
    if (display_.progress == nullptr) {
      return false;
    }
    display_.distances.read(tile, display_.generations.current(*display_.progress));
    return true;
  }

 private:
  LiveDisplayDriver &display_;
};

}  // namespace

/* A live viewport renderer (operandi_cycles.h). */
struct OcLive {
  unique_ptr<Session> session;
  SessionParams params;
  /* Owned by `session`. */
  LiveDisplayDriver *display = nullptr;
  Kept kept;
  std::atomic<uint32_t> samples{1};
  std::atomic<bool> test_thrown{false};
};

namespace {

/* Drops the live session (its thread stops first) and everything it
 * built; the next update starts afresh. */
void drop_live_session(OcLive &live)
{
  if (live.session != nullptr) {
    live.display->control.store(nullptr);
    live.session->progress.set_update_callback(nullptr);
  }
  live.session.reset();
  live.display = nullptr;
  live.kept = Kept();
}

/* Tells on_live how far the live render is: samples so far, and whether it
 * has stopped (converged, or failed). Runs on Cycles' threads. */
void report_live_progress(OcLive &live)
{
  const OcControl *c = live.display->control.load();
  if (c == nullptr || c->on_live == nullptr) {
    return;
  }
  Session &session = *live.session;
  throw_if_testing(c, session.progress, live.test_thrown);
  string status, substatus;
  session.progress.get_status(status, substatus);
  uint32_t state = OC_LIVE_RENDERING;
  std::string message;
  if (session.progress.get_error()) {
    state = OC_LIVE_FAILED;
    message = "Cycles: " + session.progress.get_error_message();
  }
  else if (status == "Rendering Done") {
    state = OC_LIVE_DONE;
  }
  const int done = session.progress.get_current_sample();
  if (state == OC_LIVE_RENDERING && done <= 0) {
    message = status;
  }
  c->on_live(c->user,
             live.display->generations.current(session.progress),
             nullptr,
             nullptr,
             0,
             0,
             uint32_t(done > 0 ? done : 0),
             live.samples.load(),
             state,
             message.empty() ? nullptr : message.c_str());
}

/* CP-46: the sample the live view starts denoising at. 0 keeps the
 * integrator socket's default (set again so a kept session forgets an
 * earlier value). */
void set_denoise_start(Integrator *integrator, const OcSettings &s)
{
  int start = int(s.denoise_start_sample);
  if (start == 0) {
    const SocketType *type = integrator->type->find_input(ustring("denoise_start_sample"));
    start = type != nullptr ? *static_cast<const int *>(type->default_value) : 1;
  }
  integrator->set_denoise_start_sample(start);
}

/* How the live session renders `s`: interactive, Cycles' own start
 * resolution while the camera moves (unless the caller asked for a fixed
 * navigation size, OcSettings.live_fixed_resolution), whole picture. */
SessionParams live_session_params(const OcSettings &s,
                                  const DeviceInfo &device,
                                  const DeviceInfo &denoiser)
{
  SessionParams params = session_params_for(s, device, denoiser);
  params.background = false;
  params.headless = false;
  params.use_auto_tile = false;
  params.pixel_size = 1;
  params.use_resolution_divider = s.live_fixed_resolution == 0;
  return params;
}

/* The live session, made (and started) afresh when it can't serve these
 * parameters. */
Session &live_session(OcLive &live,
                      const SessionParams &params,
                      const SceneParams &scene_params,
                      const OcControl *control)
{
  if (session_outdated(live.session.get(), live.params, params, scene_params)) {
    drop_live_session(live);
    live.session = make_unique<Session>(params, scene_params);
    auto display = make_unique<LiveDisplayDriver>();
    live.display = display.get();
    live.display->progress = &live.session->progress;
    live.session->set_display_driver(std::move(display));
    live.session->set_output_driver(make_unique<LiveOutputDriver>(*live.display));
    OcLive *owner = &live;
    live.session->progress.set_update_callback([owner]() { report_live_progress(*owner); });
  }
  live.params = params;
  live.display->control.store(control);
  return *live.session;
}

int live_update(OcLive &live,
                uint64_t generation,
                const OcMesh *meshes,
                uint32_t mesh_count,
                const OcSettings &s,
                OcControl *control,
                OcReport *report,
                char *error,
                size_t error_len)
{
  Area area;
  if (!rendered_area(s, area, error, error_len)) {
    return 1;
  }
  const DeviceInfo device = pick_device(s);
  if (device.type == DEVICE_NONE) {
    set_error(error, error_len, "Cycles found no render device");
    return 1;
  }
  const DenoisePick denoise_pick = pick_denoiser(device, s);
  const bool denoise = s.denoise && denoise_pick.device.denoisers != 0;
  const SessionParams params = live_session_params(s, device, denoise_pick.device);
  const bool fresh = live.session == nullptr ||
                     session_outdated(live.session.get(), live.params, params, scene_params_for(s));
  Session &session = live_session(live, params, scene_params_for(s), control);
  if (session.progress.get_error()) {
    const std::string message = "Cycles: " + session.progress.get_error_message();
    drop_live_session(live);
    set_error(error, error_len, message);
    return 1;
  }
  live.samples.store(uint32_t(params.samples));
  Scene *scene = session.scene.get();
  {
    /* Session::reset under the scene lock, as Blender does: the render
     * thread takes the reset in only after this sync is complete. */
    const thread_scoped_lock scene_lock(scene->mutex);
    sync_scene(live.kept, scene, meshes, mesh_count, s);
    set_bounce_limits(scene->integrator, s);
    set_sampling_rows(scene, s);
    set_denoise_rows(scene->integrator, s, denoise, denoise_pick);
    set_denoise_start(scene->integrator, s);
    vector<std::pair<std::string, float *>> no_outputs;
    sync_passes(live.kept, scene, s, no_outputs, true);
    sync_gi_rows(scene->integrator, s.gi);
    live.display->generations.begin(generation);
    session.reset(params, buffer_params_for(s, area));
  }
  if (fresh) {
    session.start();
  }
  if (report != nullptr) {
    std::snprintf(report->device, sizeof(report->device), "%s", device.description.c_str());
    report->used_gpu = device.type != DEVICE_CPU;
    report->denoised = denoise;
    report->samples = 0;
  }
  return 0;
}

}  // namespace

extern "C" OcLive *oc_live_new(void)
{
  try {
    return new OcLive();
  }
  catch (...) {
    return nullptr;
  }
}

extern "C" int oc_live_update(OcLive *live,
                              uint64_t generation,
                              const OcMesh *meshes,
                              uint32_t mesh_count,
                              const OcSettings *settings,
                              OcControl *control,
                              OcReport *report,
                              char *error,
                              size_t error_len)
{
  if (live == nullptr || settings == nullptr || (mesh_count > 0 && meshes == nullptr)) {
    set_error(error, error_len, "Invalid live render arguments");
    return 1;
  }
  try {
    return live_update(
        *live, generation, meshes, mesh_count, *settings, control, report, error, error_len);
  }
  catch (const std::exception &e) {
    set_error(error, error_len, std::string("Cycles: ") + e.what());
  }
  catch (...) {
    set_error(error, error_len, "Cycles: unknown error");
  }
  /* Its state is unknown after a throw: start afresh next time. */
  drop_live_session(*live);
  return 1;
}

extern "C" void oc_live_free(OcLive *live)
{
  try {
    if (live != nullptr) {
      drop_live_session(*live);
    }
    delete live;
  }
  catch (...) {
  }
}
