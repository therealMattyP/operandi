// Operandi's C interface to the Alembic library. GPL-3.0-or-later, Operandi.
// Alembic stores polygons wound clockwise seen from the front; Operandi
// winds them counter-clockwise, so both directions reverse each polygon.
#include "operandi_alembic.h"

#include <Alembic/AbcCoreOgawa/All.h>
#include <Alembic/AbcGeom/All.h>

#include <cmath>
#include <csignal>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

namespace {

int crash_code = 1;

extern "C" void leave_on_crash(int) { std::_Exit(crash_code); }

using namespace Alembic::AbcGeom;

void set_error(char *error, size_t len, const std::string &text) {
    if (error == nullptr || len == 0) return;
    std::strncpy(error, text.c_str(), len - 1);
    error[len - 1] = '\0';
}

struct Reader {
    void *context;
    OaNodeFn on_node;
    OaMeshFn on_mesh;
    int64_t nodes = 0;
};

// Per-corner UVs from a UV parameter, or empty when it has none usable.
std::vector<float> corner_uvs(IV2fGeomParam param, const Int32ArraySample &indices,
                              size_t points) {
    std::vector<float> out;
    if (!param.valid()) return out;
    IV2fGeomParam::Sample sample = param.getExpandedValue(ISampleSelector());
    V2fArraySamplePtr values = sample.getVals();
    if (!values) return out;
    const size_t corners = indices.size();
    GeometryScope scope = sample.getScope();
    if (scope == kFacevaryingScope && values->size() == corners) {
        out.reserve(corners * 2);
        for (size_t i = 0; i < corners; ++i) {
            out.push_back((*values)[i].x);
            out.push_back((*values)[i].y);
        }
    } else if ((scope == kVertexScope || scope == kVaryingScope) && values->size() == points) {
        out.reserve(corners * 2);
        for (size_t i = 0; i < corners; ++i) {
            const int32_t v = indices[i];
            if (v < 0 || static_cast<size_t>(v) >= points) return {};
            out.push_back((*values)[v].x);
            out.push_back((*values)[v].y);
        }
    }
    return out;
}

// An indexed N parameter may order or repeat the palette entries.
constexpr const N3f *normal_value(const N3f *values, size_t size,
                                  const uint32_t *table, size_t slot) {
    const size_t index = table ? table[slot] : slot;
    return index < size ? values + index : nullptr;
}

constexpr bool normal_lookup_rejects_missing_palette_entry() {
    constexpr N3f palette[] = {N3f(1, 0, 0)};
    constexpr uint32_t table[] = {0, 1};
    return normal_value(palette, 1, table, 0) == palette &&
           normal_value(palette, 1, table, 1) == nullptr;
}
static_assert(normal_lookup_rejects_missing_palette_entry());

// Per-corner normals from the N parameter (#540 follow-up), three floats a
// corner, in the mesh's own space (its item's transform turns them, as it
// turns the points); empty when it has none usable. Per-point,
// per-polygon and single values are spread to the corners; their length
// is kept as written (shading normalises when it reads, as for OBJ `vn`).
std::vector<float> corner_normals(IN3fGeomParam param, const Int32ArraySample &counts,
                                  const Int32ArraySample &indices, size_t points) {
    std::vector<float> out;
    if (!param.valid() || param.getArrayExtent() != 1) return out;
    const auto value_property = param.getValueProperty();
    if (value_property.getNumSamples() == 0) return out;
    const auto values = value_property.getValue();
    if (!values || values->size() == 0) return out;

    // Read the optional index table separately: getExpandedValue trusts
    // the archive's indices before the caller can check them.
    UInt32ArraySamplePtr normal_indices;
    if (param.isIndexed()) {
        const auto index_property = param.getIndexProperty();
        if (index_property.getNumSamples() == 0) return out;
        normal_indices = index_property.getValue();
    }
    const uint32_t *table =
        normal_indices && normal_indices->size() ? normal_indices->get() : nullptr;
    const size_t size = table ? normal_indices->size() : values->size();
    const size_t corners = indices.size();
    const auto scope = param.getScope();
    if (size != GeometryScopeNumValuesPointsPolygons(scope, counts.size(), points, corners))
        return out;

    out.reserve(corners * 3);
    size_t corner = 0;
    for (size_t face = 0; face < counts.size(); ++face) {
        const int32_t count = counts[face];
        if (count < 0 || static_cast<size_t>(count) > corners - corner) return {};
        for (int32_t c = 0; c < count; ++c, ++corner) {
            size_t slot = 0;
            if (scope == kVertexScope || scope == kVaryingScope) {
                const int32_t point = indices[corner];
                if (point < 0 || static_cast<size_t>(point) >= points) return {};
                slot = static_cast<size_t>(point);
            } else if (scope == kFacevaryingScope) {
                slot = corner;
            } else if (scope == kUniformScope) {
                slot = face;
            }
            const N3f *value = normal_value(values->get(), values->size(), table, slot);
            if (!value) return {};
            const V3f stored(*value);
            if (!std::isfinite(stored.x) || !std::isfinite(stored.y) ||
                !std::isfinite(stored.z)) return {};
            out.insert(out.end(), {stored.x, stored.y, stored.z});
        }
    }
    if (corner != corners) return {};
    return out;
}

// One mesh in its own space, held by transform node `node` (-1: none).
// A mirroring transform stays on the node, so every polygon reverses.
void emit(Reader &reader, const std::string &name, int64_t node, P3fArraySamplePtr positions,
          Int32ArraySamplePtr face_counts, Int32ArraySamplePtr face_indices,
          std::vector<float> uvs, std::vector<float> normals) {
    if (!positions || !face_counts || !face_indices) return;
    std::vector<double> points;
    points.reserve(positions->size() * 3);
    for (size_t i = 0; i < positions->size(); ++i) {
        const V3f &p = (*positions)[i];
        points.insert(points.end(), {p.x, p.y, p.z});
    }
    std::vector<int32_t> counts(face_counts->get(), face_counts->get() + face_counts->size());
    std::vector<int32_t> indices(face_indices->get(), face_indices->get() + face_indices->size());
    size_t at = 0;
    for (int32_t n : counts) {
        if (n < 0 || at + static_cast<size_t>(n) > indices.size()) break;
        for (int32_t a = 1, b = n - 1; a < b; ++a, --b) {
            std::swap(indices[at + a], indices[at + b]);
            if (!uvs.empty()) {
                std::swap(uvs[2 * (at + a)], uvs[2 * (at + b)]);
                std::swap(uvs[2 * (at + a) + 1], uvs[2 * (at + b) + 1]);
            }
            if (!normals.empty()) {
                for (int k = 0; k < 3; ++k)
                    std::swap(normals[3 * (at + a) + k], normals[3 * (at + b) + k]);
            }
        }
        at += static_cast<size_t>(n);
    }
    OaMesh mesh;
    mesh.name = name.c_str();
    mesh.points = points.data();
    mesh.point_count = positions->size();
    mesh.face_counts = counts.data();
    mesh.face_count = counts.size();
    mesh.indices = indices.data();
    mesh.index_count = indices.size();
    mesh.uvs = uvs.empty() ? nullptr : uvs.data();
    mesh.normals = normals.empty() ? nullptr : normals.data();
    mesh.node = node;
    reader.on_mesh(reader.context, &mesh);
}

// `node`: the nearest transform node above `object` (-1: none).
void walk(Reader &reader, const IObject &object, int64_t node) {
    int64_t holder = node;
    const MetaData &meta = object.getMetaData();
    if (IXform::matches(meta)) {
        IXform xform(object, kWrapExisting);
        XformSample sample;
        xform.getSchema().get(sample, ISampleSelector());
        const M44d matrix = sample.getMatrix();
        OaNode out;
        const std::string name = object.getName();
        out.name = name.c_str();
        out.parent = node;
        out.inherits = sample.getInheritsXforms();
        for (int r = 0; r < 4; ++r)
            for (int c = 0; c < 4; ++c) out.matrix[4 * r + c] = matrix[r][c];
        holder = reader.nodes++;
        reader.on_node(reader.context, &out);
    } else if (IPolyMesh::matches(meta)) {
        IPolyMesh poly(object, kWrapExisting);
        IPolyMeshSchema &schema = poly.getSchema();
        IPolyMeshSchema::Sample sample;
        schema.get(sample, ISampleSelector());
        std::vector<float> uvs;
        std::vector<float> normals;
        if (sample.getFaceIndices() && sample.getPositions()) {
            uvs = corner_uvs(schema.getUVsParam(), *sample.getFaceIndices(),
                             sample.getPositions()->size());
            if (sample.getFaceCounts())
                normals = corner_normals(schema.getNormalsParam(), *sample.getFaceCounts(),
                                         *sample.getFaceIndices(),
                                         sample.getPositions()->size());
        }
        emit(reader, object.getName(), node, sample.getPositions(), sample.getFaceCounts(),
             sample.getFaceIndices(), std::move(uvs), std::move(normals));
    } else if (ISubD::matches(meta)) {
        ISubD subd(object, kWrapExisting);
        ISubDSchema &schema = subd.getSchema();
        ISubDSchema::Sample sample;
        schema.get(sample, ISampleSelector());
        std::vector<float> uvs;
        if (sample.getFaceIndices() && sample.getPositions())
            uvs = corner_uvs(schema.getUVsParam(), *sample.getFaceIndices(),
                             sample.getPositions()->size());
        // Subdivision meshes carry no normals in Alembic: shading makes them.
        emit(reader, object.getName(), node, sample.getPositions(), sample.getFaceCounts(),
             sample.getFaceIndices(), std::move(uvs), {});
    }
    for (size_t i = 0; i < object.getNumChildren(); ++i)
        walk(reader, object.getChild(i), holder);
}

} // namespace

extern "C" int oa_read(const char *path, void *context, OaNodeFn on_node, OaMeshFn on_mesh,
                       char *error, size_t error_len) {
    try {
        IArchive archive(Alembic::AbcCoreOgawa::ReadArchive(), path, ErrorHandler::kThrowPolicy);
        if (!archive.valid()) {
            set_error(error, error_len, "not an Alembic (Ogawa) archive");
            return 1;
        }
        Reader reader{context, on_node, on_mesh};
        walk(reader, archive.getTop(), -1);
        return 0;
    } catch (const std::exception &e) {
        set_error(error, error_len, e.what());
    } catch (...) {
        set_error(error, error_len, "unknown Alembic error");
    }
    return 1;
}

extern "C" int oa_write(const char *path, const OaNode *nodes, size_t node_count,
                        const OaMesh *meshes, size_t count, char *error, size_t error_len) {
    try {
        OArchive archive(Alembic::AbcCoreOgawa::WriteArchive(), path,
                         Alembic::Abc::MetaData(), ErrorHandler::kThrowPolicy);
        OObject top = archive.getTop();
        std::vector<OXform> xforms;
        xforms.reserve(node_count);
        for (size_t n = 0; n < node_count; ++n) {
            const OaNode &node = nodes[n];
            if (node.parent >= static_cast<int64_t>(n))
                throw std::runtime_error("a transform node comes before its parent");
            OObject parent = node.parent < 0 ? top : OObject(xforms[node.parent]);
            xforms.emplace_back(parent, node.name);
            M44d matrix;
            for (int r = 0; r < 4; ++r)
                for (int c = 0; c < 4; ++c) matrix[r][c] = node.matrix[4 * r + c];
            XformSample sample;
            sample.setMatrix(matrix);
            sample.setInheritsXforms(node.inherits != 0);
            xforms.back().getSchema().set(sample);
        }
        for (size_t m = 0; m < count; ++m) {
            const OaMesh &mesh = meshes[m];
            std::vector<V3f> points(mesh.point_count);
            for (size_t i = 0; i < mesh.point_count; ++i)
                points[i] = V3f(static_cast<float>(mesh.points[3 * i]),
                                static_cast<float>(mesh.points[3 * i + 1]),
                                static_cast<float>(mesh.points[3 * i + 2]));
            std::vector<int32_t> counts(mesh.face_counts, mesh.face_counts + mesh.face_count);
            std::vector<int32_t> indices(mesh.indices, mesh.indices + mesh.index_count);
            std::vector<V2f> uvs;
            if (mesh.uvs != nullptr) {
                uvs.resize(mesh.index_count);
                for (size_t i = 0; i < mesh.index_count; ++i)
                    uvs[i] = V2f(mesh.uvs[2 * i], mesh.uvs[2 * i + 1]);
            }
            std::vector<N3f> normals;
            if (mesh.normals != nullptr) {
                normals.resize(mesh.index_count);
                for (size_t i = 0; i < mesh.index_count; ++i)
                    normals[i] = N3f(mesh.normals[3 * i], mesh.normals[3 * i + 1],
                                     mesh.normals[3 * i + 2]);
            }
            size_t at = 0;
            for (int32_t n : counts) {
                for (int32_t a = 1, b = n - 1; a < b; ++a, --b) {
                    std::swap(indices[at + a], indices[at + b]);
                    if (!uvs.empty()) std::swap(uvs[at + a], uvs[at + b]);
                    if (!normals.empty()) std::swap(normals[at + a], normals[at + b]);
                }
                at += static_cast<size_t>(n);
            }
            if (mesh.node >= static_cast<int64_t>(node_count))
                throw std::runtime_error("a mesh names a missing transform node");
            OObject parent = mesh.node < 0 ? top : OObject(xforms[mesh.node]);
            OPolyMesh poly(parent, mesh.name);
            OV2fGeomParam::Sample uv_sample;
            if (!uvs.empty())
                uv_sample = OV2fGeomParam::Sample(V2fArraySample(uvs), kFacevaryingScope);
            ON3fGeomParam::Sample normal_sample;
            if (!normals.empty())
                normal_sample = ON3fGeomParam::Sample(N3fArraySample(normals), kFacevaryingScope);
            OPolyMeshSchema::Sample sample(V3fArraySample(points), Int32ArraySample(indices),
                                           Int32ArraySample(counts), uv_sample, normal_sample);
            poly.getSchema().set(sample);
        }
        return 0;
    } catch (const std::exception &e) {
        set_error(error, error_len, e.what());
    } catch (...) {
        set_error(error, error_len, "unknown Alembic error");
    }
    return 1;
}

extern "C" void oa_exit_on_crash(int code) {
    crash_code = code;
#ifdef _WIN32
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
#endif
    for (int signal : {SIGSEGV, SIGABRT, SIGFPE, SIGILL}) std::signal(signal, leave_on_crash);
#ifdef SIGBUS
    std::signal(SIGBUS, leave_on_crash);
#endif
}
