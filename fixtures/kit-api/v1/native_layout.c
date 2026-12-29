#include "operandi_kit_v4.h"

#define CHECK_ID(Name) _Static_assert(sizeof(Op##Name) == sizeof(uint64_t), #Name)
CHECK_ID(Document);
CHECK_ID(ItemId);
CHECK_ID(Snapshot);
CHECK_ID(WidgetId);
_Static_assert(sizeof(OpTableHeader) == 8, "header size");
_Static_assert(offsetof(OpTableHeader, api_major) == 4, "major offset");
_Static_assert(offsetof(OpTableHeader, api_minor) == 6, "minor offset");
_Static_assert(offsetof(OpHostV4, capability) == 8, "query offset");
/* 4.1 appended two slots; what 4.0 had stays where it was. */
_Static_assert(offsetof(OpHostV4, reserve_result) == OP_FIELD_END(OpHostV4, capability),
               "reserve offset");
_Static_assert(sizeof(OpHostV4) == OP_FIELD_END(OpHostV4, explain), "host size");
_Static_assert(sizeof(OpCall) == sizeof(uint64_t), "call size");
/* 4.1 appended the evaluators' revision; a 4.0 kit knows the header only. */
_Static_assert(offsetof(OpKitV4, mesh_evaluate_revision) == sizeof(OpTableHeader),
               "kit revision offset");
_Static_assert(sizeof(OpKitV4) == sizeof(OpTableHeader) + 8, "kit size");
_Static_assert(sizeof(OpStatus) == 4, "status size");
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(OpText) == 16, "text size");
_Static_assert(sizeof(OpLimit) == 24, "limit size");
_Static_assert(sizeof(OpLimitBuffer) == 16, "limit buffer size");
_Static_assert(sizeof(OpCapabilityInfo) == 8, "capability info size");
_Static_assert(offsetof(OpTaggedValue, payload) == 8, "value payload offset");
_Static_assert(sizeof(OpTaggedValue) == 24, "tagged value size");
_Static_assert(sizeof(OpNamedValue) == 40, "named value size");
_Static_assert(offsetof(OpMeshCall, mesh) == 16, "call mesh offset");
_Static_assert(offsetof(OpMeshCall, values) == 32, "call values offset");
_Static_assert(offsetof(OpMeshCall, flags) == 48, "call flags offset");
_Static_assert(offsetof(OpMeshCall, seconds) == 56, "call seconds offset");
_Static_assert(offsetof(OpMeshCall, action_center) == 64, "call action center offset");
_Static_assert(offsetof(OpMeshCall, symmetry) == 160, "call symmetry offset");
_Static_assert(sizeof(OpMeshCall) == 192, "call size");
#endif

#include "operandi_mesh_packet.h"
_Static_assert(sizeof(OpMeshHeader) == OP_MESH_HEADER_BYTES, "mesh header size");
_Static_assert(sizeof(OpMeshStream) == OP_MESH_ENTRY_BYTES, "mesh entry size");
_Static_assert(offsetof(OpMeshHeader, total_bytes) == 24, "mesh total offset");
_Static_assert(offsetof(OpMeshHeader, basis) == 32, "mesh basis offset");
_Static_assert(offsetof(OpMeshHeader, table_offset) == 40, "mesh table offset");
_Static_assert(offsetof(OpMeshHeader, stream_count) == 48, "mesh stream count offset");
_Static_assert(offsetof(OpMeshHeader, mesh_count) == 52, "mesh count offset");
_Static_assert(offsetof(OpMeshStream, name) == 16, "entry name offset");
_Static_assert(offsetof(OpMeshStream, flags) == 24, "entry flags offset");
_Static_assert(offsetof(OpMeshStream, offset) == 32, "entry offset offset");
_Static_assert(offsetof(OpMeshStream, rows) == 40, "entry rows offset");
_Static_assert(offsetof(OpMeshStream, presence) == 48, "entry presence offset");
