/* SPDX-License-Identifier: MIT
 * Operandi Kit API. Copyright (c) 2026 the Operandi contributors.
 * See LICENSE in this folder's crate and LICENSE-SDK at the repository root. */

/* EXPERIMENTAL. The byte layout below is the one Operandi 0.1.1 already
 * uses for Python kits and does not change. The C names and the helper
 * functions may change until they are declared stable (an outside review is
 * still to come), so expect to build your kit again for a newer Operandi.
 *
 * The mesh packet: one block of bytes that holds a whole mesh. A compiled
 * kit reads its input mesh from one and writes its result as another
 * (docs/guide/src/kits/native-tools.md). The Rust twin of this file is
 * crates/operandi-kit-api/src/mesh_packet.rs.
 *
 * A packet is
 *
 *     OpMeshHeader            64 bytes
 *     streams                 arrays of numbers, each at a multiple of 8
 *     table                   one OpMeshStream (64 bytes) per stream
 *
 * and the header says where the table is, so the table may also come before
 * the streams. Every number is little endian. A stream is a plain array of
 * `rows * width` numbers of one type: all point positions, all polygon
 * corners, one vertex map. Nothing is per element: you get a pointer to the
 * array and its length.
 *
 * Versions. A reader refuses a packet whose `major` it doesn't know. A later
 * `minor` only adds: stream kinds, and with them domains, number types
 * (32-bit floats, say) and flags. That is also how data that isn't a mesh,
 * such as loose points or a grid of values, can be added later: as streams
 * of new kinds on an object of their own (`OpMeshStream.mesh` is the
 * object's number). To keep that room:
 *   - a reader skips every row whose `kind` it doesn't know, whatever the
 *     row's other fields say, and ignores reserved fields and unknown flags;
 *   - a writer sets reserved fields to 0;
 *   - every row, of any version, has `mesh` below `mesh_count`, a `width` of
 *     at least 1, and an `offset` that is a multiple of 8 inside the packet.
 * `header_bytes` and `entry_bytes` are in the packet, so both can grow:
 * always step through the table by `entry_bytes`, never by sizeof. */

#ifndef OPERANDI_MESH_PACKET_H
#define OPERANDI_MESH_PACKET_H

#include "operandi_kit_v4.h"
#include <string.h>

#if defined(__BYTE_ORDER__) && defined(__ORDER_LITTLE_ENDIAN__) && \
    __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error "Mesh packets are little endian; this header reads them in place."
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define OP_MESH_MAJOR UINT32_C(1)
#define OP_MESH_MINOR UINT32_C(1)
#define OP_MESH_HEADER_BYTES UINT32_C(64)
#define OP_MESH_ENTRY_BYTES UINT32_C(64)
/* Every stream starts at a multiple of this, and so does the packet itself
   in memory, so its numbers can be read where they lie. */
#define OP_MESH_ALIGN UINT64_C(8)
/* "No name" and "no element" in a uint32_t. */
#define OP_MESH_NONE UINT32_MAX
/* OpMeshStream.mesh of the mesh a step or a tool works on, and of a result's
   one mesh. Linked items follow as 1, 2, ... */
#define OP_MESH_MAIN UINT32_C(0)

/* ---- OpMeshStream.kind: what a stream holds. Numbers are never reused. ---- */

/* Names. STRING_ENDS (u32): where each name ends in STRING_BYTES, with a 0 in
   front, so name `i` is bytes [ends[i], ends[i + 1]). STRING_BYTES (u8): the
   UTF-8 text of every name, one after the other, with no terminators.
   OpMeshStream.name and the material and part streams index these. */
#define OP_MESH_STRING_ENDS UINT32_C(1)
#define OP_MESH_STRING_BYTES UINT32_C(2)
/* Point positions in the item's own space, in metres (f64 x 3 per point). */
#define OP_MESH_POSITIONS UINT32_C(10)
/* Polygons as two flat arrays. FACE_OFFSETS (u32, polygons + 1 rows): where
   each polygon's corners start in CORNER_POINTS, and the end. CORNER_POINTS
   (u32 per corner): the corner's point. Polygon `i` has the points
   corners[offsets[i]] .. corners[offsets[i + 1] - 1]. */
#define OP_MESH_FACE_OFFSETS UINT32_C(11)
#define OP_MESH_CORNER_POINTS UINT32_C(12)
/* Each polygon's material and part (u32 per polygon, a name's index; a part
   may be OP_MESH_NONE). */
#define OP_MESH_FACE_MATERIAL UINT32_C(13)
#define OP_MESH_FACE_PART UINT32_C(14)
/* Each polygon's kind (u8 per polygon, OP_MESH_FACE_...). */
#define OP_MESH_FACE_KIND UINT32_C(15)
/* Each polygon's switches (u8 per polygon, OP_MESH_FACE_FLAG_... bits). */
#define OP_MESH_FACE_FLAGS UINT32_C(16)
/* Vertex maps; OpMeshStream.name is the map's name and .domain says whether
   it has a row per point or per corner. UV: f64 x 2. Weight: f64 x 1. Color:
   f64 x 4 (r, g, b, a). Morph: f64 x 3, an offset, or a position when the
   stream has OP_MESH_ABSOLUTE. Rows may lack a value (op_mesh_present). */
#define OP_MESH_MAP_UV UINT32_C(20)
#define OP_MESH_MAP_WEIGHT UINT32_C(21)
#define OP_MESH_MAP_COLOR UINT32_C(22)
#define OP_MESH_MAP_MORPH UINT32_C(23)
/* What a Replicator reads from a point cloud, per point: a rotation in
   radians (f64 x 3), a scale (f64 x 3) and which variant a copy shows
   (f64 x 1). Rows may lack a value. */
#define OP_MESH_ROTATIONS UINT32_C(30)
#define OP_MESH_SCALES UINT32_C(31)
#define OP_MESH_MEMBERS UINT32_C(32)
/* Edge weights: the edges as point pairs (u32 x 2) and their weights
   (f64 x 1), row for row. */
#define OP_MESH_CREASE_EDGES UINT32_C(40)
#define OP_MESH_CREASE_WEIGHTS UINT32_C(41)
/* Input: what to work on, as element numbers (u32; x 2 point pairs for
   edges); .domain says which elements. No such stream: nothing is selected,
   which means the whole mesh. Result of a tool: what is selected afterwards. */
#define OP_MESH_SELECTED UINT32_C(50)
/* Input: the falloff, a weight from 0 to 1 per point (f64 x 1). No such
   stream: every point has weight 1. The kit applies it. */
#define OP_MESH_FALLOFF UINT32_C(51)
/* Input, for a tool while Symmetry is on: each point's partner on the other
   side (u32 per point, OP_MESH_NONE for a point with none). Since 1.1. */
#define OP_MESH_MIRROR_POINTS UINT32_C(52)
/* Result: which input point or polygon each one came from (u32 per point or
   polygon, OP_MESH_NONE for a new one). Maps and selection sets follow these. */
#define OP_MESH_SOURCE_POINTS UINT32_C(60)
#define OP_MESH_SOURCE_POLYGONS UINT32_C(61)
/* Input, on a linked item's mesh (mesh 1, 2, ...): the item's id (u64 x 1,
   one row; the stream's name is the item's) and its world matrix by columns
   (f64 x 16, one row). */
#define OP_MESH_ITEM_ID UINT32_C(70)
#define OP_MESH_ITEM_WORLD UINT32_C(71)

/* ---- OpMeshStream.domain: what a stream has a row for. ---- */
#define OP_MESH_DOMAIN_NONE UINT32_C(0)
#define OP_MESH_DOMAIN_POINT UINT32_C(1)
#define OP_MESH_DOMAIN_POLYGON UINT32_C(2)
#define OP_MESH_DOMAIN_CORNER UINT32_C(3)
#define OP_MESH_DOMAIN_EDGE UINT32_C(4)

/* ---- OpMeshStream.flags bits. ---- */
/* In a result: this stream has no rows and means "as the input has it". */
#define OP_MESH_KEEP UINT32_C(1)
/* A color map whose alpha is a value of its own. */
#define OP_MESH_RGBA UINT32_C(2)
/* A morph map that holds positions instead of offsets. */
#define OP_MESH_ABSOLUTE UINT32_C(4)
/* The selected UV map. Told to the kit; a result never sets it. */
#define OP_MESH_CURRENT UINT32_C(8)

/* ---- OpMeshStream.element: a stream's number type. ---- */
#define OP_MESH_U8 UINT32_C(1)
#define OP_MESH_U32 UINT32_C(2)
#define OP_MESH_U64 UINT32_C(3)
#define OP_MESH_F64 UINT32_C(4)

/* ---- OP_MESH_FACE_KIND values. ---- */
#define OP_MESH_FACE UINT8_C(0)
#define OP_MESH_FACE_SUBDIVISION UINT8_C(1)
#define OP_MESH_FACE_CATMULL_CLARK UINT8_C(2)
#define OP_MESH_FACE_PATCH UINT8_C(3)
#define OP_MESH_FACE_LINE UINT8_C(4)
#define OP_MESH_FACE_CLOSED_LINE UINT8_C(5)
#define OP_MESH_FACE_CURVE UINT8_C(6)
#define OP_MESH_FACE_CLOSED_CURVE UINT8_C(7)
#define OP_MESH_FACE_BSPLINE UINT8_C(8)
#define OP_MESH_FACE_CLOSED_BSPLINE UINT8_C(9)
#define OP_MESH_FACE_BEZIER UINT8_C(10)
#define OP_MESH_FACE_CLOSED_BEZIER UINT8_C(11)
/* In a result, for one polygon of FACE_KIND or FACE_FLAGS: it stays what
   its source polygon was, or gets a new polygon's. */
#define OP_MESH_FACE_UNSAID UINT8_C(255)

/* ---- OP_MESH_FACE_FLAGS bits. ---- */
#define OP_MESH_FACE_FLAG_SMOOTH UINT8_C(1)
/* A curve's first and last points only shape its ends. */
#define OP_MESH_FACE_FLAG_START_CONTROL UINT8_C(2)
#define OP_MESH_FACE_FLAG_END_CONTROL UINT8_C(4)
/* In a result that only says SMOOTH: a curve's ends stay as they were. */
#define OP_MESH_FACE_FLAG_SAME_ENDS UINT8_C(8)

/* The first 64 bytes of a packet. */
typedef struct OpMeshHeader {
    uint8_t magic[8];      /* "OPDIMESH" */
    uint32_t major;        /* OP_MESH_MAJOR */
    uint32_t minor;
    uint32_t header_bytes; /* at least OP_MESH_HEADER_BYTES */
    uint32_t entry_bytes;  /* the size of one table row, at least OP_MESH_ENTRY_BYTES */
    uint64_t total_bytes;  /* the whole packet */
    /* Names the state of the mesh the packet was read from. A result that
       keeps any stream of its input carries the input's basis. */
    uint64_t basis;
    uint64_t table_offset; /* where the table starts, a multiple of 8 */
    uint32_t stream_count; /* rows in the table */
    uint32_t mesh_count;   /* 1 plus the number of linked items; 1 in a result */
    uint32_t reserved[2];  /* 0 */
} OpMeshHeader;

/* One row of the table: what a stream is and where its numbers lie. */
typedef struct OpMeshStream {
    uint32_t mesh;      /* OP_MESH_MAIN, or a linked item's mesh */
    uint32_t kind;      /* OP_MESH_POSITIONS, ... */
    uint32_t element;   /* OP_MESH_F64, ...; another value is a later version's type */
    uint32_t width;     /* numbers per row */
    uint32_t name;      /* a name's index, or OP_MESH_NONE */
    uint32_t domain;    /* OP_MESH_DOMAIN_... */
    uint32_t flags;     /* OP_MESH_KEEP, ... */
    uint32_t reserved0; /* 0 */
    uint64_t offset;    /* from the packet's first byte, a multiple of 8 */
    uint64_t rows;
    /* Where one byte per row says whether the row has a value (1) or not
       (0), from the packet's first byte; 0 when every row has one. A row
       without a value still has its numbers in the stream: ignore them. */
    uint64_t presence;
    uint64_t reserved1; /* 0 */
} OpMeshStream;

/* ======================================================================
 * Reading. Everything below is `static inline` convenience over the layout
 * above: a kit may use it or read the bytes itself.
 * ====================================================================== */

/* A packet that op_mesh_open has checked. It borrows the packet's bytes. */
typedef struct OpMeshView {
    const uint8_t *data;
    uint64_t count;
    const OpMeshHeader *header;
    const uint8_t *table;
    /* Names: `string_count` of them; see OP_MESH_STRING_ENDS. */
    const uint32_t *string_ends;
    const uint8_t *string_bytes;
    uint64_t string_count;
} OpMeshView;

static inline uint64_t op_mesh_element_bytes(uint32_t element) {
    switch (element) {
    case OP_MESH_U8: return 1;
    case OP_MESH_U32: return 4;
    case OP_MESH_U64:
    case OP_MESH_F64: return 8;
    default: return 0;
    }
}

/* Row `index` of the table, or NULL past its end. */
static inline const OpMeshStream *op_mesh_stream(const OpMeshView *view, uint32_t index) {
    if (index >= view->header->stream_count) {
        return NULL;
    }
    return (const OpMeshStream *)(const void *)(view->table +
        (uint64_t)index * view->header->entry_bytes);
}

/* The first stream of `kind` on `mesh`, or NULL. For a vertex map use
   op_mesh_find_map, since a mesh has many of one kind. */
static inline const OpMeshStream *op_mesh_find(
    const OpMeshView *view, uint32_t mesh, uint32_t kind) {
    for (uint32_t i = 0; i < view->header->stream_count; ++i) {
        const OpMeshStream *stream = op_mesh_stream(view, i);
        if (stream->mesh == mesh && stream->kind == kind) {
            return stream;
        }
    }
    return NULL;
}

/* Name `index`, as counted UTF-8 without a terminator. An empty text for
   OP_MESH_NONE or an index the packet doesn't have. */
static inline OpText op_mesh_name(const OpMeshView *view, uint32_t index) {
    OpText text = { NULL, 0 };
    if ((uint64_t)index < view->string_count) {
        text.data = view->string_bytes + view->string_ends[index];
        text.count = view->string_ends[index + 1] - view->string_ends[index];
    }
    return text;
}

/* The map of `kind` and `domain` called `name` on `mesh`, or NULL. */
static inline const OpMeshStream *op_mesh_find_map(
    const OpMeshView *view, uint32_t mesh, uint32_t kind, uint32_t domain, OpText name) {
    for (uint32_t i = 0; i < view->header->stream_count; ++i) {
        const OpMeshStream *stream = op_mesh_stream(view, i);
        if (stream->mesh != mesh || stream->kind != kind || stream->domain != domain) {
            continue;
        }
        OpText own = op_mesh_name(view, stream->name);
        if (own.count == name.count && (name.count == 0 ||
            memcmp(own.data, name.data, (size_t)name.count) == 0)) {
            return stream;
        }
    }
    return NULL;
}

/* A stream's numbers, `stream->rows * width` of them, or NULL when `stream`
   is NULL, is marked keep, or doesn't hold rows of `width` numbers of this
   type. The pointer lies inside the packet. */
static inline const uint8_t *op_mesh_numbers(
    const OpMeshView *view, const OpMeshStream *stream, uint32_t element, uint32_t width) {
    if (!stream || (stream->flags & OP_MESH_KEEP) || stream->element != element ||
        stream->width != width) {
        return NULL;
    }
    return view->data + stream->offset;
}

static inline const double *op_mesh_f64(
    const OpMeshView *view, const OpMeshStream *stream, uint32_t width) {
    return (const double *)(const void *)op_mesh_numbers(view, stream, OP_MESH_F64, width);
}

static inline const uint32_t *op_mesh_u32(
    const OpMeshView *view, const OpMeshStream *stream, uint32_t width) {
    return (const uint32_t *)(const void *)op_mesh_numbers(view, stream, OP_MESH_U32, width);
}

static inline const uint64_t *op_mesh_u64(
    const OpMeshView *view, const OpMeshStream *stream, uint32_t width) {
    return (const uint64_t *)(const void *)op_mesh_numbers(view, stream, OP_MESH_U64, width);
}

static inline const uint8_t *op_mesh_u8(
    const OpMeshView *view, const OpMeshStream *stream, uint32_t width) {
    return op_mesh_numbers(view, stream, OP_MESH_U8, width);
}

/* One byte per row, 1 where the row has a value; NULL when every row has
   one (or `stream` is NULL). */
static inline const uint8_t *op_mesh_present(const OpMeshView *view, const OpMeshStream *stream) {
    return stream && stream->presence ? view->data + stream->presence : NULL;
}

/* 1 when [offset, offset + count * size) lies inside `total` and starts at a
   multiple of 8. */
static inline int op_mesh_inside(uint64_t offset, uint64_t count, uint64_t size, uint64_t total) {
    if (offset % OP_MESH_ALIGN != 0 || offset > total) {
        return 0;
    }
    return size == 0 || count <= (total - offset) / size;
}

/* Checks a packet and fills `view`. After OP_OK every stream the table names
   lies inside the packet, so the pointers the functions above give are safe
   to read for their whole length. OP_INCOMPATIBLE: another major version.
   OP_INVALID_INPUT: not a packet, damaged, or not at a multiple of 8 in
   memory. Operandi always hands a kit a sound packet. */
static inline OpStatus op_mesh_open(OpByteSpan packet, OpMeshView *view) {
    static const uint8_t magic[8] = { 'O', 'P', 'D', 'I', 'M', 'E', 'S', 'H' };
    memset(view, 0, sizeof(*view));
    if (!packet.data || packet.count < OP_MESH_HEADER_BYTES ||
        (uintptr_t)packet.data % OP_MESH_ALIGN != 0) {
        return OP_INVALID_INPUT;
    }
    const OpMeshHeader *header = (const OpMeshHeader *)(const void *)packet.data;
    if (memcmp(header->magic, magic, sizeof(magic)) != 0) {
        return OP_INVALID_INPUT;
    }
    if (header->major != OP_MESH_MAJOR) {
        return OP_INCOMPATIBLE;
    }
    if (header->header_bytes < OP_MESH_HEADER_BYTES ||
        header->entry_bytes < OP_MESH_ENTRY_BYTES || header->total_bytes != packet.count ||
        !op_mesh_inside(header->table_offset, header->stream_count, header->entry_bytes,
                        packet.count)) {
        return OP_INVALID_INPUT;
    }
    view->data = packet.data;
    view->count = packet.count;
    view->header = header;
    view->table = packet.data + header->table_offset;
    const OpMeshStream *ends = NULL;
    const OpMeshStream *bytes = NULL;
    uint32_t meshes = header->mesh_count ? header->mesh_count : 1;
    for (uint32_t i = 0; i < header->stream_count; ++i) {
        const OpMeshStream *stream = op_mesh_stream(view, i);
        uint64_t size = op_mesh_element_bytes(stream->element);
        if (stream->mesh >= meshes || stream->width == 0 ||
            ((stream->flags & OP_MESH_KEEP) && stream->rows != 0) ||
            (size != 0 && stream->rows > UINT64_MAX / stream->width) ||
            !op_mesh_inside(stream->offset, stream->rows * stream->width, size, packet.count) ||
            !op_mesh_inside(stream->presence, stream->rows, 1, packet.count)) {
            return OP_INVALID_INPUT;
        }
        if (stream->kind == OP_MESH_STRING_ENDS && !ends) {
            ends = stream;
        } else if (stream->kind == OP_MESH_STRING_BYTES && !bytes) {
            bytes = stream;
        }
    }
    if (ends && bytes) {
        const uint32_t *end = op_mesh_u32(view, ends, 1);
        const uint8_t *text = op_mesh_u8(view, bytes, 1);
        if (!end || !text || ends->rows == 0 || end[0] != 0) {
            return OP_INVALID_INPUT;
        }
        for (uint64_t i = 1; i < ends->rows; ++i) {
            if (end[i] < end[i - 1] || end[i] > bytes->rows) {
                return OP_INVALID_INPUT;
            }
        }
        view->string_ends = end;
        view->string_bytes = text;
        view->string_count = ends->rows - 1;
    }
    return OP_OK;
}

/* ======================================================================
 * Writing a result. Three steps, so that every array is written once, in
 * place, into memory Operandi gives you:
 *
 *   1. Describe the result's streams in an array of OpMeshStream: for each
 *      one its kind, domain, element, width, rows and name (op_mesh_data),
 *      or that it stays as the input has it (op_mesh_keep).
 *      op_mesh_keep_all starts you off with "everything as it was".
 *   2. op_mesh_plan gives every stream its place and tells you the size of
 *      the packet. Ask Operandi for that many bytes
 *      (OpHostV4.reserve_result).
 *   3. op_mesh_begin writes the header and the table. Then fill each stream
 *      through op_mesh_out_f64 and its siblings.
 *
 * The rule for a result is the one Python kits have: a stream marked keep
 * stays as the input has it, a stream with rows replaces it, and a map or
 * edge weight the result doesn't mention is removed. A result always has
 * positions and both polygon streams, as data or as keep.
 * ====================================================================== */

/* A stream of `rows` rows of `width` numbers, on the main mesh. Set `.name`
   for a map, and `.presence = 1` when some rows will have no value. */
static inline OpMeshStream op_mesh_data(
    uint32_t kind, uint32_t domain, uint32_t element, uint32_t width, uint64_t rows) {
    OpMeshStream stream;
    memset(&stream, 0, sizeof(stream));
    stream.kind = kind;
    stream.domain = domain;
    stream.element = element;
    stream.width = width;
    stream.rows = rows;
    stream.name = OP_MESH_NONE;
    return stream;
}

/* "This stream stays as the input has it." `name` is the map's name in the
   result's own names, or OP_MESH_NONE. */
static inline OpMeshStream op_mesh_keep(uint32_t kind, uint32_t domain, uint32_t name) {
    OpMeshStream stream = op_mesh_data(kind, domain, OP_MESH_U8, 1, 0);
    stream.flags = OP_MESH_KEEP;
    stream.name = name;
    return stream;
}

/* Whether a result may say "keep" for a stream of this kind: the mesh's own
   data, not what Operandi only tells the kit (selection, falloff, links). */
static inline int op_mesh_is_kept_kind(uint32_t kind) {
    return (kind >= OP_MESH_POSITIONS && kind <= OP_MESH_FACE_FLAGS) ||
        (kind >= OP_MESH_MAP_UV && kind <= OP_MESH_MAP_MORPH) ||
        (kind >= OP_MESH_ROTATIONS && kind <= OP_MESH_MEMBERS) ||
        kind == OP_MESH_CREASE_EDGES || kind == OP_MESH_CREASE_WEIGHTS;
}

/* Describes a result that leaves the input's main mesh exactly as it is:
   every stream of it marked keep, and the input's names as two data streams
   with the same indices, so a name's index means the same in both packets.
   Returns how many entries that takes. It writes them only when `capacity`
   is at least that many; call it with capacity 0 to learn the number. Then
   change the entries for what your kit changes (op_mesh_entry), add your
   own, plan, begin, and call op_mesh_copy_names. */
static inline uint32_t op_mesh_keep_all(
    const OpMeshView *input, OpMeshStream *streams, uint32_t capacity) {
    uint32_t count = 0;
    for (int pass = 0; pass < 2; ++pass) {
        count = 0;
        for (uint32_t i = 0; i < input->header->stream_count; ++i) {
            const OpMeshStream *stream = op_mesh_stream(input, i);
            if (stream->mesh != OP_MESH_MAIN) {
                continue;
            }
            int names = stream->kind == OP_MESH_STRING_ENDS ||
                stream->kind == OP_MESH_STRING_BYTES;
            if (!names && !op_mesh_is_kept_kind(stream->kind)) {
                continue;
            }
            if (pass == 1) {
                streams[count] = names
                    ? op_mesh_data(stream->kind, stream->domain, stream->element,
                                   stream->width, stream->rows)
                    : op_mesh_keep(stream->kind, stream->domain, stream->name);
            }
            ++count;
        }
        if (count > capacity) {
            break;
        }
    }
    return count;
}

/* The entry of `kind`, `domain` and `name` among `streams`, or NULL: the
   one to change after op_mesh_keep_all. Pass OP_MESH_NONE for a stream
   without a name. */
static inline OpMeshStream *op_mesh_entry(
    OpMeshStream *streams, uint32_t count, uint32_t kind, uint32_t domain, uint32_t name) {
    for (uint32_t i = 0; i < count; ++i) {
        if (streams[i].kind == kind && streams[i].domain == domain && streams[i].name == name) {
            return &streams[i];
        }
    }
    return NULL;
}

/* Gives every stream its place after the header and the table, and returns
   the packet's size in bytes: what to ask of reserve_result. 0 when a stream
   has an unknown number type, no width, or the sizes overflow. Call it again
   after changing any entry. */
static inline uint64_t op_mesh_plan(OpMeshStream *streams, uint32_t count) {
    uint64_t at = OP_MESH_HEADER_BYTES + (uint64_t)count * OP_MESH_ENTRY_BYTES;
    for (uint32_t i = 0; i < count; ++i) {
        OpMeshStream *stream = &streams[i];
        uint64_t size = op_mesh_element_bytes(stream->element);
        if (size == 0 || stream->width == 0 || at > UINT64_MAX / 4) {
            return 0;
        }
        if (stream->flags & OP_MESH_KEEP) {
            stream->rows = 0;
            stream->offset = 0;
            stream->presence = 0;
            continue;
        }
        if (stream->rows > (UINT64_MAX / 4 - at) / (size * stream->width)) {
            return 0;
        }
        stream->offset = at;
        at += stream->rows * stream->width * size;
        at = (at + OP_MESH_ALIGN - 1) / OP_MESH_ALIGN * OP_MESH_ALIGN;
        if (stream->presence) {
            stream->presence = at;
            at += stream->rows;
            at = (at + OP_MESH_ALIGN - 1) / OP_MESH_ALIGN * OP_MESH_ALIGN;
        }
    }
    return at;
}

/* Writes the header and the table of a planned result into `out`, which
   must be exactly the size op_mesh_plan gave and zeroed (reserve_result
   gives zeroed bytes). `basis` is the input's (OpMeshView.header->basis)
   whenever any stream is marked keep. OP_INVALID_INPUT: `out` is not that
   size, or not at a multiple of 8. */
static inline OpStatus op_mesh_begin(
    OpByteBuffer out, uint64_t basis, const OpMeshStream *streams, uint32_t count) {
    static const uint8_t magic[8] = { 'O', 'P', 'D', 'I', 'M', 'E', 'S', 'H' };
    uint64_t table = OP_MESH_HEADER_BYTES;
    uint64_t end = table + (uint64_t)count * OP_MESH_ENTRY_BYTES;
    for (uint32_t i = 0; i < count; ++i) {
        uint64_t last = streams[i].presence
            ? streams[i].presence + streams[i].rows
            : streams[i].offset + streams[i].rows * streams[i].width *
                op_mesh_element_bytes(streams[i].element);
        last = (last + OP_MESH_ALIGN - 1) / OP_MESH_ALIGN * OP_MESH_ALIGN;
        if (last > end) {
            end = last;
        }
    }
    if (!out.data || out.capacity != end || (uintptr_t)out.data % OP_MESH_ALIGN != 0) {
        return OP_INVALID_INPUT;
    }
    OpMeshHeader header;
    memset(&header, 0, sizeof(header));
    memcpy(header.magic, magic, sizeof(magic));
    header.major = OP_MESH_MAJOR;
    header.minor = OP_MESH_MINOR;
    header.header_bytes = OP_MESH_HEADER_BYTES;
    header.entry_bytes = OP_MESH_ENTRY_BYTES;
    header.total_bytes = end;
    header.basis = basis;
    header.table_offset = table;
    header.stream_count = count;
    header.mesh_count = 1;
    memcpy(out.data, &header, sizeof(header));
    if (count) {
        memcpy(out.data + table, streams, (size_t)count * sizeof(OpMeshStream));
    }
    return OP_OK;
}

/* Where to write a planned stream's numbers in `out`: `rows * width` of
   them. NULL for a stream marked keep or of another number type. */
static inline uint8_t *op_mesh_out_numbers(
    OpByteBuffer out, const OpMeshStream *stream, uint32_t element) {
    if (!stream || (stream->flags & OP_MESH_KEEP) || stream->element != element ||
        stream->offset == 0) {
        return NULL;
    }
    return out.data + stream->offset;
}

static inline double *op_mesh_out_f64(OpByteBuffer out, const OpMeshStream *stream) {
    return (double *)(void *)op_mesh_out_numbers(out, stream, OP_MESH_F64);
}

static inline uint32_t *op_mesh_out_u32(OpByteBuffer out, const OpMeshStream *stream) {
    return (uint32_t *)(void *)op_mesh_out_numbers(out, stream, OP_MESH_U32);
}

static inline uint64_t *op_mesh_out_u64(OpByteBuffer out, const OpMeshStream *stream) {
    return (uint64_t *)(void *)op_mesh_out_numbers(out, stream, OP_MESH_U64);
}

static inline uint8_t *op_mesh_out_u8(OpByteBuffer out, const OpMeshStream *stream) {
    return op_mesh_out_numbers(out, stream, OP_MESH_U8);
}

/* Where to write one byte per row, 1 for a row with a value, for a stream
   planned with `.presence = 1`. NULL otherwise. */
static inline uint8_t *op_mesh_out_present(OpByteBuffer out, const OpMeshStream *stream) {
    return stream && stream->presence ? out.data + stream->presence : NULL;
}

/* After op_mesh_begin on a result described with op_mesh_keep_all: copies
   the input's names into the result's two name streams. */
static inline void op_mesh_copy_names(
    const OpMeshView *input, OpByteBuffer out, const OpMeshStream *streams, uint32_t count) {
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t kind = streams[i].kind;
        if (kind != OP_MESH_STRING_ENDS && kind != OP_MESH_STRING_BYTES) {
            continue;
        }
        const OpMeshStream *source = op_mesh_find(input, OP_MESH_MAIN, kind);
        uint8_t *to = op_mesh_out_numbers(out, &streams[i], streams[i].element);
        if (source && to && source->rows == streams[i].rows) {
            memcpy(to, input->data + source->offset,
                   (size_t)(source->rows * op_mesh_element_bytes(source->element)));
        }
    }
}

#ifdef __cplusplus
}
#endif
#endif
