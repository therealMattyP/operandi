#!/bin/sh
# Build the frozen 4.0 kit independently, then load it with today's SDK.
set -eu
cd "$(dirname "$0")/.."
fixture="$PWD/fixtures/kit-api/v1"
include="$PWD/crates/operandi-kit-api/include"
output=$(mktemp -d)
trap 'rm -rf "$output"' EXIT
case "$(uname -s)" in
    Darwin) link=-dynamiclib; suffix=dylib ;;
    Linux)  link=-shared; suffix=so; loader=-ldl ;;
    MINGW*|MSYS*) link=-shared; suffix=dll ;;
    *) echo "Use the SDK guide's native compiler commands on this platform." >&2; exit 1 ;;
esac
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -fPIC "$link" "$fixture/old_kit.c" -o "$output/old_kit.$suffix"
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -I"$include" -c "$fixture/native_layout.c" -o "$output/native_layout.o"
"${CXX:-c++}" -std=c++17 -Wall -Wextra -Werror -I"$include" "$fixture/native_host.cpp" ${loader:-} -o "$output/native_host"
"$output/native_host" "$output/old_kit.$suffix"
# The example compiled kit builds as C and as C++, and exports the same names.
example="$PWD/examples/kits/native_demo/native_demo.c"
strict="-Wall -Wextra -Werror -Wpedantic -Wconversion -fPIC -fvisibility=hidden"
# shellcheck disable=SC2086
"${CC:-cc}" -std=c11 $strict "$link" -I"$include" "$example" -o "$output/demo_c.$suffix" -lm
# shellcheck disable=SC2086
"${CXX:-c++}" -std=c++17 -x c++ $strict "$link" -I"$include" "$example" -o "$output/demo_cxx.$suffix" -lm
if command -v nm >/dev/null 2>&1 && [ "$suffix" != dll ]; then
    for built in demo_c demo_cxx; do
        for name in op_kit_open op_mesh_evaluate_lift op_mesh_evaluate_poke; do
            nm -g "$output/$built.$suffix" | grep -q "[ _]$name\$" || {
                echo "$built does not export $name" >&2
                exit 1
            }
        done
    done
fi
printf '%s\n' 'Kit API 4 C/C++ layout and frozen-binary checks passed.'
