#include "operandi_kit_v4.hpp"
#include <cassert>
#include <cstring>
#include <type_traits>
#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif

static_assert(!std::is_same<OpSnapshot, OpItemId>::value, "typed IDs");

struct FutureHost {
    OpHostV4 previous;
    uint64_t appended;
};

struct FutureKit {
    OpKitV4 previous;
    uint64_t appended;
};

extern "C" OpStatus query(OpText name, uint32_t major, OpLimitBuffer, OpCapabilityInfo *info) {
    const char fixture[] = "fixture.echo";
    if (major != 1 || name.count != sizeof(fixture) - 1 ||
        std::memcmp(name.data, fixture, name.count) != 0) {
        return OP_UNAVAILABLE;
    }
    *info = {0, 0};
    return OP_OK;
}

int main(int argc, char **argv) {
    assert(argc == 2);
#ifdef _WIN32
    const auto library = LoadLibraryA(argv[1]);
    assert(library);
    const auto symbol = GetProcAddress(library, "op_kit_open");
    decltype(&op_kit_open) open = nullptr;
    static_assert(sizeof(open) == sizeof(symbol), "function address size");
    std::memcpy(&open, &symbol, sizeof(open));
#else
    const auto library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    assert(library);
    const auto open = reinterpret_cast<decltype(&op_kit_open)>(dlsym(library, "op_kit_open"));
#endif
    assert(open);
    FutureHost host = { {{sizeof(FutureHost), OP_API_MAJOR, 1}, query, nullptr, nullptr}, 0 };
    FutureKit kit = { {{sizeof(FutureKit), OP_API_MAJOR, 1}, 0, 0}, 0 };
    assert(open(&host.previous, &kit.previous) == OP_OK);
    // The 4.0 kit says how much of the table it knows: the header.
    assert(kit.previous.header.byte_size == sizeof(OpTableHeader));
    assert(kit.previous.header.api_minor == 0 && kit.appended == 0);
    // It leaves what 4.1 appended alone, so it names no evaluator revision.
    assert(kit.previous.mesh_evaluate_revision == 0 && kit.previous.reserved == 0);
    assert(!op_v4_supports(kit.previous.header, 1, OP_FIELD_END(FutureKit, appended)));

    constexpr uint64_t canary = UINT64_C(0xa55a5aa5a55a5aa5);
    kit.appended = canary;
    assert(open(&host.previous, &kit.previous) == OP_OK);
    assert(kit.appended == canary);

    kit.previous.header = { sizeof(FutureKit), OP_API_MAJOR, 1 };
    host.previous.header.byte_size = sizeof(OpTableHeader);
    assert(!operandi::capability_query(host.previous));
    assert(open(&host.previous, &kit.previous) == OP_INCOMPATIBLE);
    host.previous.header.byte_size = sizeof(host);
    host.previous.capability = nullptr;
    assert(!operandi::capability_query(host.previous));
    assert(open(&host.previous, &kit.previous) == OP_INCOMPATIBLE);
    host.previous.capability = query;
    host.previous.header.api_major++;
    assert(open(&host.previous, &kit.previous) == OP_INCOMPATIBLE);
    host.previous.header.api_major = OP_API_MAJOR;
    kit.previous.header.byte_size = 0;
    assert(open(&host.previous, &kit.previous) == OP_INCOMPATIBLE);
#ifdef _WIN32
    FreeLibrary(library);
#else
    dlclose(library);
#endif
}
