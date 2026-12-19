# libkunchai_jni.so: one C++ file of JNI functions over kunchai.h, linked with the Rust
# static library of crates/ffi that Gradle has cargo build for this ABI first
# (app/build.gradle.kts, cargoFfi tasks). Nothing here builds Rust or holds input logic.
cmake_minimum_required(VERSION 3.22.1)
project(kunchai_jni LANGUAGES CXX)

get_filename_component(KUNCHAI_REPO "${CMAKE_CURRENT_SOURCE_DIR}/../../../../.." ABSOLUTE)

if (ANDROID_ABI STREQUAL "arm64-v8a")
    set(KUNCHAI_RUST_TARGET aarch64-linux-android)
elseif (ANDROID_ABI STREQUAL "x86_64")
    set(KUNCHAI_RUST_TARGET x86_64-linux-android)
else ()
    message(FATAL_ERROR "kunchai: no Rust target for the ABI ${ANDROID_ABI}")
endif ()

set(KUNCHAI_FFI_ARCHIVE
    "${KUNCHAI_REPO}/target/${KUNCHAI_RUST_TARGET}/release/libkunchai_ffi.a")
add_library(kunchai-ffi STATIC IMPORTED)
set_target_properties(kunchai-ffi PROPERTIES
    IMPORTED_LOCATION "${KUNCHAI_FFI_ARCHIVE}"
    INTERFACE_INCLUDE_DIRECTORIES "${KUNCHAI_REPO}/crates/ffi/include"
    # From: cargo rustc --release -p kunchai-ffi --target <triple> --crate-type staticlib
    #       -- --print native-static-libs
    INTERFACE_LINK_LIBRARIES "dl;log;unwind;m;c")

add_library(kunchai_jni SHARED kunchai_jni.cpp)
set_target_properties(kunchai_jni PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
target_compile_options(kunchai_jni PRIVATE -Wall -Wextra -Werror -fvisibility=hidden)
target_link_libraries(kunchai_jni PRIVATE kunchai-ffi)
target_link_options(kunchai_jni PRIVATE
    # Only the JNI functions are exported; the Rust symbols stay inside.
    "LINKER:--exclude-libs,ALL"
    "LINKER:--no-undefined"
    # 16 KB pages, which Android 15 devices may use.
    "LINKER:-z,max-page-size=16384")
