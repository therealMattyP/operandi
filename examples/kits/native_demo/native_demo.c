/* SPDX-License-Identifier: MIT
 * Example kit for Operandi: two modeling tools written in C.
 *
 * Each tool is one function. It gets the mesh from before the tool as a mesh
 * packet and writes its result as another. Operandi does the drags, the
 * handles, Tool Properties, undo, Apply and cancel
 * (docs/guide/src/kits/native-tools.md). */
#include "operandi_mesh_packet.h"
#include <math.h>
#include <stdlib.h>

OP_EXPORT OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit) {
    /* The evaluators below need the two host functions that came with 4.1,
       and a host that takes the note of which version of them this is. */
    if (!op_v4_supports(host->header, OP_MESH_EVALUATE_INTRODUCED_IN,
                        OP_FIELD_END(OpHostV4, explain)) ||
        !op_v4_supports(kit->header, OP_MESH_EVALUATE_INTRODUCED_IN,
                        OP_FIELD_END(OpKitV4, mesh_evaluate_revision))) {
        return OP_INCOMPATIBLE;
    }
    /* Say how much of the table this kit knows, and which version of the
       experimental evaluators it was built for. */
    kit->header.byte_size = sizeof(OpKitV4);
    kit->header.api_minor = OP_API_MINOR;
    kit->mesh_evaluate_revision = OP_MESH_EVALUATE_REVISION;
    return OP_OK;
}

/* The input mesh's arrays that both tools read. */
typedef struct Input {
    OpMeshView view;
    uint64_t points;
    uint64_t polygons;
    const double *positions;   /* x, y, z per point */
    const uint32_t *offsets;   /* polygons + 1 */
    const uint32_t *corners;
    const uint32_t *selected;  /* polygon numbers, or NULL: the whole mesh */
    uint64_t selected_count;
    const double *falloff;     /* a weight per point, or NULL: 1 everywhere */
} Input;

static OpStatus read_input(const OpMeshCall *call, Input *in) {
    OpStatus status = op_mesh_open(call->mesh, &in->view);
    if (status != OP_OK) {
        return status;
    }
    const OpMeshView *view = &in->view;
    const OpMeshStream *positions = op_mesh_find(view, OP_MESH_MAIN, OP_MESH_POSITIONS);
    const OpMeshStream *offsets = op_mesh_find(view, OP_MESH_MAIN, OP_MESH_FACE_OFFSETS);
    const OpMeshStream *corners = op_mesh_find(view, OP_MESH_MAIN, OP_MESH_CORNER_POINTS);
    in->positions = op_mesh_f64(view, positions, 3);
    in->offsets = op_mesh_u32(view, offsets, 1);
    in->corners = op_mesh_u32(view, corners, 1);
    if (!in->positions || !in->offsets || !in->corners || offsets->rows == 0) {
        return OP_INVALID_INPUT;
    }
    in->points = positions->rows;
    in->polygons = offsets->rows - 1;
    /* Both tools say takes = "polygons", so a selection is of polygons. */
    const OpMeshStream *selected = op_mesh_find(view, OP_MESH_MAIN, OP_MESH_SELECTED);
    in->selected = NULL;
    in->selected_count = 0;
    if (selected && selected->domain == OP_MESH_DOMAIN_POLYGON) {
        in->selected = op_mesh_u32(view, selected, 1);
        in->selected_count = selected->rows;
    }
    in->falloff = op_mesh_f64(view, op_mesh_find(view, OP_MESH_MAIN, OP_MESH_FALLOFF), 1);
    return OP_OK;
}

/* A result that leaves everything as it is, with room for `extra` more
   streams. The caller frees it. */
static OpMeshStream *keep_everything(const Input *in, uint32_t extra, uint32_t *count) {
    *count = op_mesh_keep_all(&in->view, NULL, 0);
    OpMeshStream *streams = (OpMeshStream *)malloc((*count + extra) * sizeof(OpMeshStream));
    if (streams) {
        op_mesh_keep_all(&in->view, streams, *count);
    }
    return streams;
}

/* Lift: the points of the selected polygons move up by `height`, times the
   falloff. Only the positions change, so everything else is marked keep. */
OP_EXPORT OpStatus op_mesh_evaluate_lift(const OpHostV4 *host, const OpMeshCall *call) {
    Input in;
    OpStatus status = read_input(call, &in);
    if (status != OP_OK) {
        return status;
    }
    double height = op_value_number(call->values, "height", 0.0);
    if (height == 0.0) {
        return OP_OK; /* No result: the mesh stays as it is. */
    }
    uint32_t count;
    OpMeshStream *streams = keep_everything(&in, 0, &count);
    uint8_t *moves = (uint8_t *)calloc(in.points ? in.points : 1, 1);
    OpMeshStream *positions = streams
        ? op_mesh_entry(streams, count, OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_NONE)
        : NULL;
    OpByteBuffer out = { NULL, 0 };
    if (!streams || !moves || !positions) {
        status = OP_UNAVAILABLE;
    } else {
        *positions = op_mesh_data(OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_F64, 3,
                                  in.points);
        status = host->reserve_result(call->call, op_mesh_plan(streams, count), &out);
    }
    if (status == OP_OK) {
        status = op_mesh_begin(out, in.view.header->basis, streams, count);
    }
    if (status == OP_OK) {
        op_mesh_copy_names(&in.view, out, streams, count);
        uint64_t polygons = in.selected ? in.selected_count : in.polygons;
        for (uint64_t i = 0; i < polygons; ++i) {
            uint64_t polygon = in.selected ? in.selected[i] : i;
            for (uint32_t c = in.offsets[polygon]; c < in.offsets[polygon + 1]; ++c) {
                moves[in.corners[c]] = 1;
            }
        }
        double *to = op_mesh_out_f64(out, positions);
        for (uint64_t p = 0; p < in.points; ++p) {
            double weight = in.falloff ? in.falloff[p] : 1.0;
            to[3 * p] = in.positions[3 * p];
            to[3 * p + 1] = in.positions[3 * p + 1] + (moves[p] ? height * weight : 0.0);
            to[3 * p + 2] = in.positions[3 * p + 2];
        }
    }
    free(moves);
    free(streams);
    return status;
}

/* Whether Poke works on polygon `polygon`: a surface with a middle. */
static int pokes(const Input *in, const uint8_t *kinds, const uint8_t *chosen, uint64_t polygon) {
    uint32_t corners = in->offsets[polygon + 1] - in->offsets[polygon];
    return chosen[polygon] && corners >= 3 && (!kinds || kinds[polygon] < OP_MESH_FACE_LINE);
}

/* The middle of a polygon, moved `height` along the way it faces. */
static void middle_of(const Input *in, uint64_t polygon, double height, double *middle) {
    uint32_t start = in->offsets[polygon];
    uint32_t end = in->offsets[polygon + 1];
    double sum[3] = { 0.0, 0.0, 0.0 };
    double normal[3] = { 0.0, 0.0, 0.0 };
    double weight = 0.0;
    for (uint32_t c = start; c < end; ++c) {
        const double *a = &in->positions[3 * in->corners[c]];
        const double *b = &in->positions[3 * in->corners[c + 1 < end ? c + 1 : start]];
        for (int axis = 0; axis < 3; ++axis) {
            sum[axis] += a[axis];
        }
        /* Newell's method: right for polygons that aren't flat, too. */
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        weight += in->falloff ? in->falloff[in->corners[c]] : 1.0;
    }
    double length = sqrt(normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]);
    double out = length > 0.0 ? height * weight / (end - start) / length : 0.0;
    for (int axis = 0; axis < 3; ++axis) {
        middle[axis] = sum[axis] / (end - start) + normal[axis] * out;
    }
}

/* Poke: each selected polygon gets a point in its middle and becomes a fan
   of triangles around it. Points and polygons change, so the result says
   where each one came from; materials, parts, UVs and the other maps are
   marked keep and follow those. */
OP_EXPORT OpStatus op_mesh_evaluate_poke(const OpHostV4 *host, const OpMeshCall *call) {
    Input in;
    OpStatus status = read_input(call, &in);
    if (status != OP_OK) {
        return status;
    }
    const uint8_t *kinds =
        op_mesh_u8(&in.view, op_mesh_find(&in.view, OP_MESH_MAIN, OP_MESH_FACE_KIND), 1);
    double height = op_value_number(call->values, "height", 0.0);
    uint8_t *chosen = (uint8_t *)calloc(in.polygons ? in.polygons : 1, 1);
    if (!chosen) {
        return OP_UNAVAILABLE;
    }
    for (uint64_t i = 0; i < (in.selected ? in.selected_count : in.polygons); ++i) {
        chosen[in.selected ? in.selected[i] : i] = 1;
    }
    /* Count first: every array's size is known before any is written. */
    uint64_t new_points = 0, polygons = 0, corners = 0;
    for (uint64_t p = 0; p < in.polygons; ++p) {
        uint32_t own = in.offsets[p + 1] - in.offsets[p];
        int poke = pokes(&in, kinds, chosen, p);
        new_points += poke ? 1 : 0;
        polygons += poke ? own : 1;
        corners += poke ? 3 * (uint64_t)own : own;
    }
    if (new_points == 0) {
        free(chosen);
        return op_fail(host, call->call, "Poke needs a polygon with three or more points");
    }
    enum { ADDED = 2 }; /* the two source streams */
    uint32_t count;
    OpMeshStream *streams = keep_everything(&in, ADDED, &count);
    if (!streams) {
        free(chosen);
        return OP_UNAVAILABLE;
    }
    uint64_t points = in.points + new_points;
    *op_mesh_entry(streams, count, OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_NONE) =
        op_mesh_data(OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_F64, 3, points);
    *op_mesh_entry(streams, count, OP_MESH_FACE_OFFSETS, OP_MESH_DOMAIN_POLYGON, OP_MESH_NONE) =
        op_mesh_data(OP_MESH_FACE_OFFSETS, OP_MESH_DOMAIN_POLYGON, OP_MESH_U32, 1, polygons + 1);
    *op_mesh_entry(streams, count, OP_MESH_CORNER_POINTS, OP_MESH_DOMAIN_CORNER, OP_MESH_NONE) =
        op_mesh_data(OP_MESH_CORNER_POINTS, OP_MESH_DOMAIN_CORNER, OP_MESH_U32, 1, corners);
    streams[count++] =
        op_mesh_data(OP_MESH_SOURCE_POINTS, OP_MESH_DOMAIN_POINT, OP_MESH_U32, 1, points);
    streams[count++] =
        op_mesh_data(OP_MESH_SOURCE_POLYGONS, OP_MESH_DOMAIN_POLYGON, OP_MESH_U32, 1, polygons);
    OpByteBuffer out = { NULL, 0 };
    status = host->reserve_result(call->call, op_mesh_plan(streams, count), &out);
    if (status == OP_OK) {
        status = op_mesh_begin(out, in.view.header->basis, streams, count);
    }
    if (status == OP_OK) {
        op_mesh_copy_names(&in.view, out, streams, count);
        double *to = op_mesh_out_f64(out, op_mesh_entry(
            streams, count, OP_MESH_POSITIONS, OP_MESH_DOMAIN_POINT, OP_MESH_NONE));
        uint32_t *offsets = op_mesh_out_u32(out, op_mesh_entry(
            streams, count, OP_MESH_FACE_OFFSETS, OP_MESH_DOMAIN_POLYGON, OP_MESH_NONE));
        uint32_t *loops = op_mesh_out_u32(out, op_mesh_entry(
            streams, count, OP_MESH_CORNER_POINTS, OP_MESH_DOMAIN_CORNER, OP_MESH_NONE));
        uint32_t *point_source = op_mesh_out_u32(out, &streams[count - 2]);
        uint32_t *polygon_source = op_mesh_out_u32(out, &streams[count - 1]);
        memcpy(to, in.positions, (size_t)in.points * 3 * sizeof(double));
        for (uint64_t p = 0; p < in.points; ++p) {
            point_source[p] = (uint32_t)p;
        }
        uint64_t point = in.points, polygon = 0, corner = 0;
        for (uint64_t p = 0; p < in.polygons; ++p) {
            uint32_t start = in.offsets[p], end = in.offsets[p + 1];
            if (!pokes(&in, kinds, chosen, p)) {
                offsets[polygon] = (uint32_t)corner;
                polygon_source[polygon++] = (uint32_t)p;
                for (uint32_t c = start; c < end; ++c) {
                    loops[corner++] = in.corners[c];
                }
                continue;
            }
            middle_of(&in, p, height, &to[3 * point]);
            point_source[point] = OP_MESH_NONE;
            for (uint32_t c = start; c < end; ++c) {
                offsets[polygon] = (uint32_t)corner;
                polygon_source[polygon++] = (uint32_t)p;
                loops[corner++] = in.corners[c];
                loops[corner++] = in.corners[c + 1 < end ? c + 1 : start];
                loops[corner++] = (uint32_t)point;
            }
            ++point;
        }
        offsets[polygon] = (uint32_t)corner;
    }
    free(streams);
    free(chosen);
    return status;
}
