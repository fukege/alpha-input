cmake_minimum_required(VERSION 3.10)
project(AlphaInputCxxExample CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Define where to find the Rust library
# Assuming you've built the Rust project in debug mode for this example
# Adjust to 'release' if you build with '--release'
set(RUST_BUILD_PROFILE "debug")
set(RUST_LIB_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/${RUST_BUILD_PROFILE}")
set(RUST_BUILD_DIR "${RUST_LIB_DIR}/build")

# Find the generated CXX bridge library (libalpha-input-cxx.a)
# This path contains a hash and needs to be dynamically found.
file(GLOB CXXBRIDGE_LIB "${RUST_BUILD_DIR}/alpha-input-*/out/libalpha-input-cxx.a")
if(NOT CXXBRIDGE_LIB)
    message(FATAL_ERROR "Could not find libalpha-input-cxx.a. Did you run 'cargo build'?")
endif()
list(GET CXXBRIDGE_LIB 0 CXXBRIDGE_LIB_PATH)
get_filename_component(CXXBRIDGE_OUT_DIR "${CXXBRIDGE_LIB_PATH}" DIRECTORY)

# Find the CXX implementation library (libcxxbridge1.a)
# This contains the C++ implementation of rust::cxxbridge1 types
file(GLOB CXX_IMPL_LIB "${RUST_BUILD_DIR}/cxx-*/out/libcxxbridge1.a")
if(NOT CXX_IMPL_LIB)
    message(FATAL_ERROR "Could not find libcxxbridge1.a. Did you run 'cargo build'?")
endif()
list(GET CXX_IMPL_LIB 0 CXX_IMPL_LIB_PATH)

# Find the generated CXX headers directory
set(CXXBRIDGE_INCLUDE_DIR "${CXXBRIDGE_OUT_DIR}/cxxbridge/include")
if(NOT EXISTS "${CXXBRIDGE_INCLUDE_DIR}")
    message(FATAL_ERROR "Could not find cxxbridge include directory at: ${CXXBRIDGE_INCLUDE_DIR}")
endif()

# Find cxx.h - it's in target/cxxbridge/rust/cxx.h (symlink to cargo registry)
set(CXX_H_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/cxxbridge/rust")
if(NOT EXISTS "${CXX_H_DIR}/cxx.h")
    message(FATAL_ERROR "Could not find cxx.h at: ${CXX_H_DIR}/cxx.h")
endif()

# Add include directories
# Note: cxx_bridge.rs.h is in alpha-input/src/ subdirectory
include_directories(
    ${CXXBRIDGE_INCLUDE_DIR}
    ${CXXBRIDGE_INCLUDE_DIR}/alpha-input/src
    ${CXX_H_DIR}
)

# Verify the main Rust library exists
set(RUST_MAIN_LIB "${RUST_LIB_DIR}/libalpha_input.so")
if(NOT EXISTS "${RUST_MAIN_LIB}")
    message(FATAL_ERROR "Could not find libalpha_input.so at: ${RUST_MAIN_LIB}")
endif()

# Find onnxruntime library
# libalpha_input.so depends on libonnxruntime.so.1.8.1
# First try to find version 1.8.1 (which libalpha_input.so actually needs)
file(GLOB ONNXRUNTIME_LIB "${RUST_BUILD_DIR}/*/out/onnxruntime/*1.8.1*/lib/libonnxruntime.so*")
if(NOT ONNXRUNTIME_LIB)
    # Fallback to any version in build directory
    file(GLOB ONNXRUNTIME_LIB "${RUST_BUILD_DIR}/*/out/onnxruntime/*/lib/libonnxruntime.so*")
endif()
if(NOT ONNXRUNTIME_LIB)
    # Last resort: check target/debug directory
    file(GLOB ONNXRUNTIME_LIB "${RUST_LIB_DIR}/libonnxruntime.so*")
endif()
if(ONNXRUNTIME_LIB)
    list(GET ONNXRUNTIME_LIB 0 ONNXRUNTIME_LIB_PATH)
    get_filename_component(ONNXRUNTIME_LIB_DIR "${ONNXRUNTIME_LIB_PATH}" DIRECTORY)
    message(STATUS "Found onnxruntime library: ${ONNXRUNTIME_LIB_PATH}")
    message(STATUS "onnxruntime library directory: ${ONNXRUNTIME_LIB_DIR}")
else()
    message(WARNING "Could not find libonnxruntime.so, linking may fail")
    set(ONNXRUNTIME_LIB_DIR "")
endif()

# Create executable
add_executable(alpha_input_cxx_example example.cpp)

# Link against the Rust libraries
# Note: Order matters! libcxxbridge1.a must come before libalpha-input-cxx.a
target_link_libraries(alpha_input_cxx_example
    # CXX implementation library (must be linked first)
    ${CXX_IMPL_LIB_PATH}
    # CXX generated bridge library (static)
    ${CXXBRIDGE_LIB_PATH}
    # Your main Rust library (shared)
    ${RUST_MAIN_LIB}
    # C++ standard library (usually implicitly linked, but good to be explicit for FFI)
    c++
)

# Add rpath-link for onnxruntime so linker can resolve dependencies during linking
if(ONNXRUNTIME_LIB_DIR)
    set_target_properties(alpha_input_cxx_example PROPERTIES
        LINK_FLAGS "-Wl,-rpath-link,${ONNXRUNTIME_LIB_DIR}"
    )
endif()

# Set RPATH to find dynamic libraries at runtime
# For deployment we want relative paths: place alpha_input_cxx_example,
# libalpha_input.so and libonnxruntime.so into the same directory and use $ORIGIN.
set_target_properties(alpha_input_cxx_example PROPERTIES
    SKIP_BUILD_RPATH FALSE
    BUILD_WITH_INSTALL_RPATH FALSE
    BUILD_RPATH "\$ORIGIN"
    INSTALL_RPATH "\$ORIGIN"
)
message(STATUS "Setting alpha_input_cxx_example RPATH to \$ORIGIN for deployment-friendly relative paths")

if(ONNXRUNTIME_LIB_DIR)
    # Optionally fix libalpha_input.so so it also uses $ORIGIN to locate libonnxruntime.so.
    find_program(PATCHELF patchelf)
    if(PATCHELF)
        add_custom_command(TARGET alpha_input_cxx_example POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E echo "Fixing RPATH in libalpha_input.so to \$ORIGIN"
            COMMAND ${PATCHELF} --set-rpath "\$ORIGIN" ${RUST_MAIN_LIB}
            COMMENT "Fixing RPATH in libalpha_input.so to use relative \$ORIGIN"
            VERBATIM
        )
        message(STATUS "Will fix libalpha_input.so RPATH to \$ORIGIN using patchelf (cpp_example)")
    else()
        message(WARNING "patchelf not found, libalpha_input.so RPATH will not be fixed for cpp_example")
    endif()
endif()