/* SPDX-License-Identifier: MIT
 * Operandi Kit API. Copyright (c) 2026 the Operandi contributors.
 * See LICENSE in this folder's crate and LICENSE-SDK at the repository root. */

#ifndef OPERANDI_KIT_V4_H
#define OPERANDI_KIT_V4_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define OP_API_MAJOR UINT16_C(4)
#define OP_API_MINOR UINT16_C(1)
#define OP_CAPABILITY_INTRODUCED_IN UINT16_C(0)
/* The minor that added whole-mesh evaluators (the last part of this file). */
#define OP_MESH_EVALUATE_INTRODUCED_IN UINT16_C(1)
/* Whole-mesh evaluators are EXPERIMENTAL. This number goes up each time
   their part of this file changes in a way an already built kit can't
   follow. A kit hands it over in op_kit_open (OpKitV4), and Operandi turns
   down a kit built for another number instead of calling into it. */
#define OP_MESH_EVALUATE_REVISION UINT32_C(1)
#define OP_FIELD_END(Table, field) (offsetof(Table, field) + sizeof(((Table *)0)->field))

typedef uint32_t OpStatus;
#define OP_OK UINT32_C(0)
#define OP_INCOMPATIBLE UINT32_C(1)
#define OP_UNAVAILABLE UINT32_C(2)
#define OP_INVALID_INPUT UINT32_C(3)
#define OP_BUFFER_TOO_SMALL UINT32_C(4)
/* Since 4.1. The kit can't do what was asked and has said why (OpExplain). */
#define OP_FAILED UINT32_C(5)

/* Put this in front of every function the kit exports. In C++ it also
 * gives the function its plain C name, which is the name Operandi looks up. */
#if defined(_WIN32)
#define OP_VISIBLE __declspec(dllexport)
#elif defined(__GNUC__)
#define OP_VISIBLE __attribute__((visibility("default")))
#else
#define OP_VISIBLE
#endif
#ifdef __cplusplus
#define OP_EXPORT extern "C" OP_VISIBLE
#else
#define OP_EXPORT OP_VISIBLE
#endif

typedef struct OpTableHeader {
    uint32_t byte_size;
    uint16_t api_major;
    uint16_t api_minor;
} OpTableHeader;

#define OP_ID(Name) typedef struct Op##Name { uint64_t value; } Op##Name
OP_ID(KitGeneration);
OP_ID(Document);
OP_ID(Revision);
OP_ID(Snapshot);
OP_ID(ItemId);
OP_ID(SurfaceId);
OP_ID(TopologyGeneration);
OP_ID(ToolSession);
OP_ID(ViewInstance);
OP_ID(WidgetId);
OP_ID(HandleId);
OP_ID(Subscription);
OP_ID(Sequence);
#undef OP_ID

typedef struct OpText {
    const uint8_t *data;
    uint64_t count;
} OpText;

#define OP_VALUE_BOOL UINT32_C(1)
#define OP_VALUE_INTEGER UINT32_C(2)
#define OP_VALUE_NUMBER UINT32_C(3)
#define OP_VALUE_TEXT UINT32_C(4)
#define OP_VALUE_ITEM UINT32_C(5)
/* Since 4.1: a list of scene items. */
#define OP_VALUE_ITEMS UINT32_C(6)

typedef struct OpItemSpan {
    const OpItemId *data;
    uint64_t count;
} OpItemSpan;

typedef union OpValuePayload {
    uint8_t boolean;
    int64_t integer;
    double number;
    OpText text;
    OpItemId item;
    OpItemSpan items; /* since 4.1 */
} OpValuePayload;

typedef struct OpTaggedValue {
    uint32_t tag;
    OpValuePayload payload;
} OpTaggedValue;

typedef struct OpLimit {
    OpText name;
    uint64_t value;
} OpLimit;

typedef struct OpLimitBuffer {
    OpLimit *data;
    uint64_t capacity;
} OpLimitBuffer;

typedef struct OpCapabilityInfo {
    uint32_t minor;
    uint32_t limit_count;
} OpCapabilityInfo;

/* The caller owns the array. The host owns the immutable names until close.
   UNAVAILABLE means this exact major is absent. BUFFER_TOO_SMALL fills
   info with the required count and leaves the array untouched. */
typedef OpStatus (*OpQueryCapability)(
    OpText name, uint32_t major, OpLimitBuffer limits, OpCapabilityInfo *info);

typedef struct OpByteSpan {
    const uint8_t *data;
    uint64_t count;
} OpByteSpan;

typedef struct OpByteBuffer {
    uint8_t *data;
    uint64_t capacity;
} OpByteBuffer;

/* Since 4.1. Names one call of a kit's function to the host functions
   below. It means nothing once that function has returned. Not only for
   mesh evaluators: a later kind of call uses OpCall, OpReserveResult,
   OpExplain and OP_FAILED as they are. */
typedef struct OpCall { uint64_t value; } OpCall;

/* Since 4.1. Gives the memory for the call's result: `bytes` zeroed bytes
   at an address that is a multiple of 8. The host owns it; the kit writes
   its result there before it returns and must not free it or keep the
   pointer. Asking again in the same call discards the earlier buffer.
   OP_INVALID_INPUT: an unknown call, 0 bytes or a null `buffer`.
   OP_UNAVAILABLE: the host can't give that much memory. */
typedef OpStatus (*OpReserveResult)(OpCall call, uint64_t bytes, OpByteBuffer *buffer);

/* Since 4.1. Says in a sentence for the person why the call fails ("Select
   at least one polygon"). The host copies the UTF-8 text before it returns.
   Call it, then return OP_FAILED. */
typedef OpStatus (*OpExplain)(OpCall call, OpText message);

typedef struct OpHostV4 {
    OpTableHeader header;
    OpQueryCapability capability;
    /* Since 4.1. A host that calls an evaluator has both. */
    OpReserveResult reserve_result;
    OpExplain explain;
} OpHostV4;

typedef struct OpKitV4 {
    OpTableHeader header;
    /* Since 4.1. A kit that exports whole-mesh evaluators writes
       OP_MESH_EVALUATE_REVISION here; the host gives it as 0. */
    uint32_t mesh_evaluate_revision;
    uint32_t reserved; /* 0 */
} OpKitV4;

/* The header itself must be initialized and readable. Read a slot only
   after this check succeeds, and test its function pointer for NULL. */
static inline int op_v4_supports(OpTableHeader header, uint16_t introduced_in, size_t end) {
    return header.api_major == OP_API_MAJOR && header.api_minor >= introduced_in &&
        end >= sizeof(OpTableHeader) && header.byte_size >= end;
}

/* Export op_mesh_positions_<callback> for each manifest callback.
   On success write the full output buffer of little-endian XYZ doubles.
   Arguments are UTF-8 JSON bytes. No pointer survives the call. */
typedef OpStatus (*OpEvaluatePositions)(OpText arguments, OpByteSpan input, OpByteBuffer output);

/* The host supplies initialized size/version and zeroes callback slots.
   Write only fields covered by the supplied prefix. */
OP_EXPORT OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit);

/* ======================================================================
 * Since 4.1: whole-mesh evaluators.
 *
 * EXPERIMENTAL. Everything from here to the end of the file, and the
 * mesh_evaluate_revision field of OpKitV4, may change until it is declared
 * stable; an outside review of it is still to come. Expect to build your
 * kit again for a newer Operandi: each such change raises
 * OP_MESH_EVALUATE_REVISION, and Operandi turns down a kit built for
 * another revision with a message that says so. Nothing else above this
 * line changes.
 *
 * An evaluator is one function of a compiled kit that turns a mesh and some
 * values into a mesh. It is what `evaluate` names in a [[tool]] table and
 * `callback` in a [[meshop]] table with effect = "mesh": the same function
 * a Python kit writes as evaluate(mesh, values, context)
 * (docs/guide/src/kits/native-tools.md).
 *
 * For each such name the library exports
 *
 *     OP_EXPORT OpStatus op_mesh_evaluate_<name>(
 *         const OpHostV4 *host, const OpMeshCall *call);
 *
 * Operandi calls it on one thread, one call at a time, in the kit's own
 * process. The function is pure: the same mesh, values and context give the
 * same result, and it keeps nothing the host gave it after it returns.
 *
 * Input: `call->mesh` is a mesh packet (operandi_mesh_packet.h), read-only,
 * at an address that is a multiple of 8, alive until the function returns.
 * It carries the mesh from before the tool or step, what is selected, the
 * falloff weights, the mirror partners and the linked items.
 *
 * Result: either
 *   - return OP_OK without asking for memory: the mesh stays as it is; or
 *   - ask host->reserve_result for the bytes of a result packet, write the
 *     packet there, and return OP_OK. Operandi checks the whole packet
 *     before it uses any of it, and refuses one that doesn't add up; or
 *   - call host->explain with a sentence and return OP_FAILED. Any other
 *     status is shown as a number.
 *
 * Other kinds of work. Only OpMeshCall and the name op_mesh_evaluate_ are
 * about meshes. A later minor adds another kind of function (a solver that
 * takes and gives points and grids, say) the same way this one was added:
 * its own exported name and its own versioned call table, with the host
 * functions above unchanged.
 * ====================================================================== */

/* One of the tool's or step's values: the `key` of its [[tool.field]] or
   [[meshop.field]] and the value. By the field's kind:
     distance, angle (radians), percent (a fraction), number -> OP_VALUE_NUMBER
     count, choice (the place in `choices`)                 -> OP_VALUE_INTEGER
     check                                                   -> OP_VALUE_BOOL
     text                                                    -> OP_VALUE_TEXT
     item                                                    -> OP_VALUE_ITEM
     items                                                   -> OP_VALUE_ITEMS
   The values come in the order the kit.toml declares the fields. A value
   that isn't set (an item field with nothing picked) is left out. */
typedef struct OpNamedValue {
    OpText key;
    OpTaggedValue value;
} OpNamedValue;

typedef struct OpNamedValueSpan {
    const OpNamedValue *data;
    uint64_t count;
} OpNamedValueSpan;

/* A place and three unit axes, in the space of the call's mesh. */
typedef struct OpFrame {
    double position[3];
    double axes[3][3]; /* axes[0] is X, axes[1] is Y, axes[2] is Z */
} OpFrame;

/* The points p with normal . p == offset, in the space of the call's mesh. */
typedef struct OpPlane {
    double normal[3];
    double offset;
} OpPlane;

/* OpMeshCall.flags bits: which of the fields after it are set. */
#define OP_CALL_TIME UINT32_C(1)          /* seconds */
#define OP_CALL_ACTION_CENTER UINT32_C(2) /* action_center */
#define OP_CALL_SYMMETRY UINT32_C(4)      /* symmetry */
/* The call is for a tool (a preview or Apply), not a Mesh Stack step. */
#define OP_CALL_TOOL UINT32_C(8)

/* What an evaluator is called with. Like the other tables it starts with
   its size and version, and later minors only append fields: read a field
   that a later minor added only after
   op_v4_supports(call->header, <that minor>, OP_FIELD_END(OpMeshCall, <field>)). */
typedef struct OpMeshCall {
    OpTableHeader header;
    OpCall call;             /* for host->reserve_result and host->explain */
    OpByteSpan mesh;         /* the input mesh packet */
    OpNamedValueSpan values;
    uint32_t flags;          /* OP_CALL_... */
    uint32_t reserved;       /* 0 */
    /* The scene time in seconds, for a tool or step with `time = true`. */
    double seconds;
    /* A tool's Action Center, with the "action_center" layer. */
    OpFrame action_center;
    /* The mirror plane, for a tool with the "symmetry" layer while Symmetry
       is on. Operandi does not mirror the result. */
    OpPlane symmetry;
} OpMeshCall;

typedef OpStatus (*OpEvaluateMesh)(const OpHostV4 *host, const OpMeshCall *call);

/* The value called `key`, or NULL. */
static inline const OpTaggedValue *op_value(OpNamedValueSpan values, const char *key) {
    size_t length = 0;
    while (key[length]) {
        ++length;
    }
    for (uint64_t i = 0; i < values.count; ++i) {
        const OpNamedValue *value = &values.data[i];
        if (value->key.count != length) {
            continue;
        }
        size_t same = 0;
        while (same < length && value->key.data[same] == (uint8_t)key[same]) {
            ++same;
        }
        if (same == length) {
            return &value->value;
        }
    }
    return NULL;
}

/* The number called `key`; `fallback` when there is none or it isn't a
   number. An integer value is given as a number too. */
static inline double op_value_number(OpNamedValueSpan values, const char *key, double fallback) {
    const OpTaggedValue *value = op_value(values, key);
    if (value && value->tag == OP_VALUE_NUMBER) {
        return value->payload.number;
    }
    if (value && value->tag == OP_VALUE_INTEGER) {
        return (double)value->payload.integer;
    }
    return fallback;
}

/* The whole number or choice called `key`, or `fallback`. */
static inline int64_t op_value_integer(OpNamedValueSpan values, const char *key, int64_t fallback) {
    const OpTaggedValue *value = op_value(values, key);
    return value && value->tag == OP_VALUE_INTEGER ? value->payload.integer : fallback;
}

/* The check called `key` as 0 or 1, or `fallback`. */
static inline int op_value_bool(OpNamedValueSpan values, const char *key, int fallback) {
    const OpTaggedValue *value = op_value(values, key);
    return value && value->tag == OP_VALUE_BOOL ? value->payload.boolean != 0 : fallback;
}

/* Calls host->explain with a C string and gives OP_FAILED to return. */
static inline OpStatus op_fail(const OpHostV4 *host, OpCall call, const char *message) {
    OpText text = { (const uint8_t *)message, 0 };
    while (message[text.count]) {
        ++text.count;
    }
    host->explain(call, text);
    return OP_FAILED;
}

#ifdef __cplusplus
}
#endif
#endif
