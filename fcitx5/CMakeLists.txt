# The kunchai fcitx5 addon: one C++ file over the Rust static library of crates/ffi.
#
#   cmake -S fcitx5 -B fcitx5/build && cmake --build fcitx5/build && ctest --test-dir fcitx5/build
#
# Installing is ops/install.sh's job; this file only builds and tests.
cmake_minimum_required(VERSION 3.21)
project(kunchai VERSION 0.1.0 LANGUAGES CXX)

# FCITX_ADDON_FACTORY_V2 needs 5.1.12.
find_package(Fcitx5Core 5.1.12 REQUIRED)
# C++20, -Wall -Wextra, hidden visibility, -Wl,--no-undefined.
include("${FCITX_INSTALL_CMAKECONFIG_DIR}/Fcitx5Utils/Fcitx5CompilerSettings.cmake")
# libxkbcommon, which fcitx5 itself links: the addon compiles the Thai layouts it
# reads by position.
find_package(PkgConfig REQUIRED)
pkg_check_modules(XKBCommon REQUIRED IMPORTED_TARGET xkbcommon)

option(ENABLE_TEST "Build and register the in-process fcitx5 tests" ON)

get_filename_component(KUNCHAI_REPO "${CMAKE_CURRENT_SOURCE_DIR}/.." ABSOLUTE)
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")

# ---- The Rust static library ------------------------------------------------------------
# cargo runs from the repository root, so rust-toolchain.toml picks the toolchain, and it
# tracks its own sources: the target is always run and cargo decides what to rebuild.
find_program(CARGO_EXECUTABLE cargo REQUIRED)
# Where cargo builds. The default is the repository's own target/; ops/install.sh
# --build-dir puts it outside, so a read-only checkout can be built.
set(KUNCHAI_CARGO_TARGET_DIR "${KUNCHAI_REPO}/target" CACHE PATH
    "cargo's target directory for the Rust static library")
set(KUNCHAI_FFI_ARCHIVE "${KUNCHAI_CARGO_TARGET_DIR}/release/libkunchai_ffi.a")
add_custom_target(kunchai-ffi-cargo
    COMMAND ${CARGO_EXECUTABLE} build --release --locked -p kunchai-ffi
            --target-dir "${KUNCHAI_CARGO_TARGET_DIR}"
    BYPRODUCTS "${KUNCHAI_FFI_ARCHIVE}"
    WORKING_DIRECTORY "${KUNCHAI_REPO}"
    COMMENT "cargo build --release -p kunchai-ffi"
    USES_TERMINAL
    VERBATIM)
add_library(kunchai-ffi STATIC IMPORTED GLOBAL)
add_dependencies(kunchai-ffi kunchai-ffi-cargo)
set_target_properties(kunchai-ffi PROPERTIES
    IMPORTED_LOCATION "${KUNCHAI_FFI_ARCHIVE}"
    INTERFACE_INCLUDE_DIRECTORIES "${KUNCHAI_REPO}/crates/ffi/include"
    # From: cargo rustc --release -p kunchai-ffi --crate-type staticlib -- --print native-static-libs
    INTERFACE_LINK_LIBRARIES "gcc_s;util;rt;pthread;m;dl;c")

# ---- The addon ----------------------------------------------------------------------------
add_fcitx5_addon(kunchai kunchai.cpp)
target_link_libraries(kunchai PRIVATE Fcitx5::Core PkgConfig::XKBCommon kunchai-ffi)
# Only fcitx_addon_factory_instance_kunchai is exported; the Rust symbols stay inside.
target_link_options(kunchai PRIVATE "LINKER:--exclude-libs,ALL")

# ---- Tests ----------------------------------------------------------------------------------
if (ENABLE_TEST)
    enable_testing()
    find_package(Fcitx5Module REQUIRED COMPONENTS TestFrontend)
    # The test's own fcitx data dir: <build>/test/{addon,inputmethod}. The library is found
    # by name in <build>/bin, which the test adds to fcitx's addon dirs.
    set(KUNCHAI_VERSION "${PROJECT_VERSION}")
    set(KUNCHAI_LIBRARY "libkunchai")
    configure_file(addon/kunchai.conf.in test/addon/kunchai.conf @ONLY)
    configure_file(inputmethod/kunchai.conf test/inputmethod/kunchai.conf COPYONLY)
    configure_file(test/XCompose test/XCompose COPYONLY)
    add_executable(testkunchai test/testkunchai.cpp)
    target_compile_definitions(testkunchai PRIVATE
        TESTING_BINARY_DIR="${CMAKE_BINARY_DIR}")
    target_link_libraries(testkunchai PRIVATE Fcitx5::Core Fcitx5::Module::TestFrontend)
    add_dependencies(testkunchai kunchai)
    add_test(NAME testkunchai COMMAND testkunchai)
    add_test(NAME testkunchai-no-layouts COMMAND testkunchai --no-layouts)
endif()
