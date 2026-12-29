# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The Operandi contributors
#
# operandi-hydra: the Hydra renderer kit's helper program. A separate
# program under Apache-2.0 (kits/hydra/LICENSE), not part of Operandi's
# GPL code: it links only OpenUSD (TOST-1.0) from Blender's library pack.
#
#   cmake -S kits/hydra/helper -B <build> -DLIBRARY_PACK=<Blender library pack folder>
#
# scripts/build-hydra-helper.sh wraps this.

cmake_minimum_required(VERSION 3.16)
project(operandi_hydra CXX)

if(NOT LIBRARY_PACK)
  message(FATAL_ERROR "Set LIBRARY_PACK to a Blender library pack folder (e.g. lib/macos_arm64)")
endif()

set(USD_ROOT ${LIBRARY_PACK}/usd)
find_library(USD_LIBRARY NAMES usd_ms PATHS ${USD_ROOT}/lib NO_DEFAULT_PATH REQUIRED)
file(GLOB PYTHON_INCLUDE_DIR LIST_DIRECTORIES true ${LIBRARY_PACK}/python/include/python3*)
if(WIN32)
  # Windows packs keep Python in python/<version>/include.
  file(GLOB PYTHON_INCLUDE_DIR LIST_DIRECTORIES true ${LIBRARY_PACK}/python/3*/include)
endif()

add_executable(operandi-hydra
  src/arnold.cpp
  src/delegates.cpp
  src/delight.cpp
  src/gpu.cpp
  src/main.cpp
  src/image_out.cpp
  src/live.cpp
  src/ors_reader.cpp
  src/ors_stage.cpp
  src/plugins.cpp
  src/protocol_out.cpp
  src/shadows.cpp
  src/storm.cpp
)
target_include_directories(operandi-hydra PRIVATE
  ${USD_ROOT}/include
  ${LIBRARY_PACK}/tbb/include
  ${LIBRARY_PACK}/materialx/include
  # Blender's OpenUSD is built with Python support, so its headers include
  # Python's. The helper never runs Python.
  ${PYTHON_INCLUDE_DIR}
)
set_target_properties(operandi-hydra PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
# OpenUSD's own headers trip these; the helper's code doesn't.
if(CMAKE_CXX_COMPILER_ID MATCHES "Clang")
  target_compile_options(operandi-hydra PRIVATE -Wno-inconsistent-missing-override -Wno-deprecated-declarations)
elseif(NOT MSVC)
  # GCC: OpenUSD's headers also include a pre-C++11 hash map header.
  target_compile_options(operandi-hydra PRIVATE -Wno-deprecated-declarations -Wno-deprecated)
endif()
target_link_libraries(operandi-hydra PRIVATE ${USD_LIBRARY})
if(APPLE)
  target_link_libraries(operandi-hydra PRIVATE "-framework Foundation" "-framework Metal")
elseif(UNIX)
  # gpu.cpp opens libEGL at run time.
  target_link_libraries(operandi-hydra PRIVATE dl)
elseif(WIN32)
  # gpu.cpp: a hidden window's WGL context.
  target_link_libraries(operandi-hydra PRIVATE opengl32 gdi32 user32)
  # gpu.cpp asks the Vulkan loader for a device (opened at run time).
  target_include_directories(operandi-hydra PRIVATE ${LIBRARY_PACK}/vulkan/include)
  # OpenUSD's headers want these (as Blender builds them), and Python's
  # and TBB's headers ask the linker for their import libraries by name.
  target_compile_definitions(operandi-hydra PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN
                             _USE_MATH_DEFINES)
  target_compile_options(operandi-hydra PRIVATE /bigobj /Zc:__cplusplus /permissive- /W1)
  file(GLOB PYTHON_LIB_DIR LIST_DIRECTORIES true ${LIBRARY_PACK}/python/3*/libs)
  target_link_directories(operandi-hydra PRIVATE ${PYTHON_LIB_DIR} ${LIBRARY_PACK}/tbb/lib)
  # The pack is built against the release C runtime.
  set_property(TARGET operandi-hydra PROPERTY MSVC_RUNTIME_LIBRARY "MultiThreadedDLL")
endif()

# Blender's OpenUSD leaves Python's symbols for the host program to
# provide, and they must exist when the library loads. Pull just those in
# from the pack's static Python; nothing calls them.
if(NOT WIN32)
  file(GLOB PYTHON_STATIC ${LIBRARY_PACK}/python/lib/libpython3*.a)
  if(PYTHON_STATIC)
    if(APPLE)
      execute_process(COMMAND nm -u ${USD_LIBRARY} OUTPUT_VARIABLE _nm_out)
    else()
      execute_process(COMMAND nm -D -u ${USD_LIBRARY} OUTPUT_VARIABLE _nm_out)
    endif()
    string(REGEX MATCHALL "[^\n]+" _nm_lines "${_nm_out}")
    set(_python_symbols "")
    foreach(line ${_nm_lines})
      string(STRIP "${line}" line)
      string(REGEX REPLACE "^U +" "" line "${line}")
      if(line MATCHES "^_?_?Py")
        if(APPLE)
          list(APPEND _python_symbols "-Wl,-u,${line}")
        else()
          list(APPEND _python_symbols "-Wl,--undefined=${line}")
        endif()
      endif()
    endforeach()
    target_link_libraries(operandi-hydra PRIVATE ${_python_symbols} ${PYTHON_STATIC})
    if(APPLE)
      target_link_libraries(operandi-hydra PRIVATE "-framework CoreFoundation" z)
    else()
      target_link_libraries(operandi-hydra PRIVATE dl util pthread m)
    endif()
  endif()
endif()

# Where libusd_ms is found at run time, in order:
#  - inside Operandi.app, the kit is Contents/Resources/kits/hydra and the
#    helper bin/macos-aarch64/operandi-hydra in it, so the app's own copy
#    in Contents/Frameworks is five folders up (one copy for app and helper);
#  - a standalone kit carries lib/ beside bin/;
#  - the build folder (tests) uses the pack directly.
# On Linux a kit always carries lib/ beside bin/ (build-hydra-helper.sh
# copies libusd_ms and what it loads there). Windows has no search path:
# the build script puts usd_ms.dll and what it loads beside the helper.
set(_pack_rpath "${USD_ROOT}/lib;${LIBRARY_PACK}/tbb/lib;${LIBRARY_PACK}/materialx/lib;${LIBRARY_PACK}/openimageio/lib;${LIBRARY_PACK}/openexr/lib;${LIBRARY_PACK}/imath/lib;${LIBRARY_PACK}/opensubdiv/lib;${LIBRARY_PACK}/openvdb/lib;${LIBRARY_PACK}/opencolorio/lib;${LIBRARY_PACK}/openjph/lib")
if(APPLE)
  set_target_properties(operandi-hydra PROPERTIES
    BUILD_RPATH "${_pack_rpath}"
    INSTALL_RPATH "@executable_path/../../../../../Frameworks;@executable_path/../../lib")
elseif(UNIX)
  set_target_properties(operandi-hydra PROPERTIES
    BUILD_RPATH "${_pack_rpath}"
    INSTALL_RPATH "$ORIGIN/../../lib")
  # Only the kit runs: libusd_ms's own search path ($ORIGIN) ignores the
  # program's, so the build folder's copy can't find what libusd_ms
  # loads in turn (OpenImageIO, MaterialX...) in the pack's other folders.
endif()

install(TARGETS operandi-hydra RUNTIME DESTINATION bin)
