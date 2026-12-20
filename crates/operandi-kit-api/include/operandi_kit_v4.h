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
#define OP_API_MINOR UINT16_C(0)
#define OP_CAPABILITY_INTRODUCED_IN UINT16_C(0)
#define OP_FIELD_END(Table, field) (offsetof(Table, field) + sizeof(((Table *)0)->field))

typedef uint32_t OpStatus;
#define OP_OK UINT32_C(0)
#define OP_INCOMPATIBLE UINT32_C(1)
#define OP_UNAVAILABLE UINT32_C(2)
#define OP_INVALID_INPUT UINT32_C(3)
#define OP_BUFFER_TOO_SMALL UINT32_C(4)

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

typedef union OpValuePayload {
    uint8_t boolean;
    int64_t integer;
    double number;
    OpText text;
    OpItemId item;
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

typedef struct OpHostV4 {
    OpTableHeader header;
    OpQueryCapability capability;
} OpHostV4;

typedef struct OpKitV4 {
    OpTableHeader header;
} OpKitV4;

/* The header itself must be initialized and readable. Read a slot only
   after this check succeeds, and test its function pointer for NULL. */
static inline int op_v4_supports(OpTableHeader header, uint16_t introduced_in, size_t end) {
    return header.api_major == OP_API_MAJOR && header.api_minor >= introduced_in &&
        end >= sizeof(OpTableHeader) && header.byte_size >= end;
}

typedef struct OpByteSpan {
    const uint8_t *data;
    uint64_t count;
} OpByteSpan;

typedef struct OpByteBuffer {
    uint8_t *data;
    uint64_t capacity;
} OpByteBuffer;

/* Export op_mesh_positions_<callback> for each manifest callback.
   On success write the full output buffer of little-endian XYZ doubles.
   Arguments are UTF-8 JSON bytes. No pointer survives the call. */
typedef OpStatus (*OpEvaluatePositions)(OpText arguments, OpByteSpan input, OpByteBuffer output);

/* The host supplies initialized size/version and zeroes callback slots.
   Write only fields covered by the supplied prefix. */
OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit);

#ifdef __cplusplus
}
#endif
#endif
