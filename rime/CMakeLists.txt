cmake_minimum_required(VERSION 3.12)

set(ALPHA_INPUT_VERSION 1.0.0)
set(ALPHA_INPUT_SOVERSION 1)

aux_source_directory(src alpha_input_src)

set(alpha_input_library rime-alpha-input)
set(alpha_input_modules "alpha_input")

# --- Rust/CXX bridge integration helpers ------------------------------------
# We need Rust cxx generated headers (`cxx.h`, `cxx_bridge.rs.h`) for compiling
# the plugin. Those are produced by the Rust crate at repo root.
set(ALPHA_INPUT_ROOT_DIR "${CMAKE_CURRENT_SOURCE_DIR}/..")

function(alpha_input_attach_rust_cxxbridge target)
  # Pick Cargo profile based on CMake build type (debug by default).
  set(RUST_BUILD_PROFILE "debug")
  if(CMAKE_BUILD_TYPE STREQUAL "Release" OR CMAKE_BUILD_TYPE STREQUAL "MinSizeRel" OR CMAKE_BUILD_TYPE STREQUAL "RelWithDebInfo")
    set(RUST_BUILD_PROFILE "release")
  endif()

  set(RUST_LIB_DIR "${ALPHA_INPUT_ROOT_DIR}/target/${RUST_BUILD_PROFILE}")
  set(RUST_BUILD_DIR "${RUST_LIB_DIR}/build")

  # Ensure cxxbridge headers exist by building the Rust crate (optional but recommended).
  if(NOT TARGET alpha_input_rust_build)
    find_program(CARGO cargo)
    if(CARGO)
      set(CARGO_BUILD_ARGS build)
      if(RUST_BUILD_PROFILE STREQUAL "release")
        list(APPEND CARGO_BUILD_ARGS --release)
      endif()

      set(ALPHA_INPUT_RUST_BUILD_STAMP "${CMAKE_CURRENT_BINARY_DIR}/alpha_input_rust_build.stamp")
      add_custom_command(
        OUTPUT "${ALPHA_INPUT_RUST_BUILD_STAMP}"
        COMMAND "${CARGO}" ${CARGO_BUILD_ARGS}
        WORKING_DIRECTORY "${ALPHA_INPUT_ROOT_DIR}"
        COMMAND "${CMAKE_COMMAND}" -E touch "${ALPHA_INPUT_RUST_BUILD_STAMP}"
        COMMENT "Building Rust crate (alpha-input) to generate cxxbridge headers/libs"
        VERBATIM
      )
      add_custom_target(alpha_input_rust_build DEPENDS "${ALPHA_INPUT_RUST_BUILD_STAMP}")
    endif()
  endif()
  if(TARGET alpha_input_rust_build)
    add_dependencies(${target} alpha_input_rust_build)
  endif()

  # Prefer stable header locations under target/cxxbridge; also add OUT_DIR include
  # dir (hash path) when present for compatibility.
  set(CXX_H_DIR "${ALPHA_INPUT_ROOT_DIR}/target/cxxbridge/rust")
  set(CXX_STABLE_BRIDGE_INCLUDE_DIR "${ALPHA_INPUT_ROOT_DIR}/target/cxxbridge/alpha-input/src")

  # Find the generated CXX bridge library (libalpha-input-cxx.a) - hash path.
  file(GLOB CXXBRIDGE_LIB "${RUST_BUILD_DIR}/alpha-input-*/out/libalpha-input-cxx.a")
  if(CXXBRIDGE_LIB)
    list(GET CXXBRIDGE_LIB 0 CXXBRIDGE_LIB_PATH)
    get_filename_component(CXXBRIDGE_OUT_DIR "${CXXBRIDGE_LIB_PATH}" DIRECTORY)
    set(CXXBRIDGE_INCLUDE_DIR "${CXXBRIDGE_OUT_DIR}/cxxbridge/include")
  else()
    set(CXXBRIDGE_LIB_PATH "")
    set(CXXBRIDGE_INCLUDE_DIR "")
  endif()

  # Find the CXX implementation library (libcxxbridge1.a) - hash path.
  file(GLOB CXX_IMPL_LIB "${RUST_BUILD_DIR}/cxx-*/out/libcxxbridge1.a")
  if(CXX_IMPL_LIB)
    list(GET CXX_IMPL_LIB 0 CXX_IMPL_LIB_PATH)
  else()
    set(CXX_IMPL_LIB_PATH "")
  endif()

  # Main Rust shared lib.
  set(RUST_MAIN_LIB "${RUST_LIB_DIR}/libalpha_input.so")

  # Include dirs needed for `#include "cxx.h"` and `#include "cxx_bridge.rs.h"`.
  target_include_directories(${target} PRIVATE
    ${CXX_H_DIR}
    ${CXX_STABLE_BRIDGE_INCLUDE_DIR}
  )
  if(CXXBRIDGE_INCLUDE_DIR)
    target_include_directories(${target} PRIVATE
      ${CXXBRIDGE_INCLUDE_DIR}
      ${CXXBRIDGE_INCLUDE_DIR}/alpha-input/src
    )
  endif()

  # Link libs when building a real library/executable (OBJECT libs will ignore link flags).
  get_target_property(_alpha_input_target_type ${target} TYPE)
  if(NOT _alpha_input_target_type STREQUAL "OBJECT_LIBRARY")
    if(CXX_IMPL_LIB_PATH)
      target_link_libraries(${target} PRIVATE ${CXX_IMPL_LIB_PATH})
    endif()
    if(CXXBRIDGE_LIB_PATH)
      target_link_libraries(${target} PRIVATE ${CXXBRIDGE_LIB_PATH})
    endif()
    if(EXISTS "${RUST_MAIN_LIB}")
      target_link_libraries(${target} PRIVATE ${RUST_MAIN_LIB})
    endif()
    target_link_libraries(${target} PRIVATE c++)
  endif()
endfunction()

# Standalone mode: build as an external plugin project.
if(CMAKE_SOURCE_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
  project(rime-alpha-input)
  include(GNUInstallDirs)

  find_package(Rime CONFIG REQUIRED)
  include("${Rime_DIR}/RimePlugin.cmake")

  # Build a shared library loaded by Rime external plugins loader.
  rime_add_plugin(NAME ${alpha_input_library} SOURCES ${alpha_input_src})

  set_target_properties(${alpha_input_library}
    PROPERTIES
    VERSION ${ALPHA_INPUT_VERSION}
    SOVERSION ${ALPHA_INPUT_SOVERSION})

  # Make sure Rust/CXX bridge headers & libs are available in standalone build.
  alpha_input_attach_rust_cxxbridge(${alpha_input_library})

  option(BUILD_TEST "Build tests" OFF)
  if(BUILD_TEST)
    enable_testing()
    add_subdirectory(test)
  endif()
else()
  # In-tree mode: behave as a Rime built-in plugin (merged or standalone via parent logic).
  set(alpha_input_deps ${rime_library})

  if(BUILD_PLUGIN)
    # to build the sample plugin, console app and tests, set BUILD_PLUGIN=ON
    set(LIBRARY_OUTPUT_PATH ${PROJECT_BINARY_DIR}/lib)

    # Rust build output dirs (keep these for rpath/onnxruntime probing below).
    set(RUST_BUILD_PROFILE "debug")
    if(CMAKE_BUILD_TYPE STREQUAL "Release" OR CMAKE_BUILD_TYPE STREQUAL "MinSizeRel" OR CMAKE_BUILD_TYPE STREQUAL "RelWithDebInfo")
      set(RUST_BUILD_PROFILE "release")
    endif()
    set(RUST_LIB_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/${RUST_BUILD_PROFILE}")
    set(RUST_BUILD_DIR "${RUST_LIB_DIR}/build")
    set(RUST_MAIN_LIB "${RUST_LIB_DIR}/libalpha_input.so")
    if(NOT EXISTS "${RUST_MAIN_LIB}")
      message(WARNING "Could not find libalpha_input.so at: ${RUST_MAIN_LIB}. You may need to run 'cargo build' in repo root.")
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

    message(STATUS "${alpha_input_library} provides modules: ${alpha_input_modules}")
    add_library(${alpha_input_library} ${alpha_input_src})

    # Add Rust/CXX bridge include dirs & link libs.
    alpha_input_attach_rust_cxxbridge(${alpha_input_library})
    # Keep existing Rime deps.
    target_link_libraries(${alpha_input_library} PRIVATE ${alpha_input_deps})

    # Add rpath-link for onnxruntime so linker can resolve dependencies during linking
    if(ONNXRUNTIME_LIB_DIR)
      set_target_properties(${alpha_input_library} PROPERTIES
        LINK_FLAGS "-Wl,-rpath-link,${ONNXRUNTIME_LIB_DIR}"
      )
    endif()

    # Set RPATH to find dynamic libraries at runtime
    # This ensures the executable can find libalpha_input.so and libonnxruntime.so
    # Note: libalpha_input.so depends on libonnxruntime.so.1.8.1, so we need both paths
    if(ONNXRUNTIME_LIB_DIR)
      # Use absolute paths in RPATH to ensure libraries can be found
      # BUILD_RPATH is used when running from build directory
      # INSTALL_RPATH is used after installation
      set_target_properties(${alpha_input_library} PROPERTIES
        SKIP_BUILD_RPATH FALSE
        BUILD_WITH_INSTALL_RPATH FALSE
        BUILD_RPATH "${RUST_LIB_DIR};${ONNXRUNTIME_LIB_DIR}"
        INSTALL_RPATH "${RUST_LIB_DIR};${ONNXRUNTIME_LIB_DIR}"
      )
      message(STATUS "Setting RPATH:")
      message(STATUS "  RUST_LIB_DIR: ${RUST_LIB_DIR}")
      message(STATUS "  ONNXRUNTIME_LIB_DIR: ${ONNXRUNTIME_LIB_DIR}")
      
      # Fix libalpha_input.so RPATH to include onnxruntime path
      # This is necessary because when libalpha_input.so is loaded, the dynamic linker
      # checks its own RPATH first, not the executable's RPATH
      find_program(PATCHELF patchelf)
      if(PATCHELF)
        # Get current RPATH and append onnxruntime path if not already present
        add_custom_command(TARGET ${alpha_input_library} POST_BUILD
          COMMAND ${CMAKE_COMMAND} -E echo "Fixing RPATH in libalpha_input.so..."
          COMMAND ${PATCHELF} --set-rpath "${ONNXRUNTIME_LIB_DIR}:${RUST_LIB_DIR}" ${RUST_MAIN_LIB}
          COMMENT "Fixing RPATH in libalpha_input.so to include onnxruntime path"
          VERBATIM
        )
        message(STATUS "Will fix libalpha_input.so RPATH using patchelf")
      else()
        message(WARNING "patchelf not found, libalpha_input.so RPATH will not be fixed")
        message(WARNING "You may need to set LD_LIBRARY_PATH=${ONNXRUNTIME_LIB_DIR} at runtime")
      endif()
    else()
      # Even if we didn't find onnxruntime, set rpath for libalpha_input.so
      set_target_properties(${alpha_input_library} PROPERTIES
        SKIP_BUILD_RPATH FALSE
        BUILD_WITH_INSTALL_RPATH FALSE
        BUILD_RPATH "${RUST_LIB_DIR}"
        INSTALL_RPATH "${RUST_LIB_DIR}"
      )
      message(STATUS "Setting RPATH (onnxruntime not found):")
      message(STATUS "  RUST_LIB_DIR: ${RUST_LIB_DIR}")
    endif()
    set_target_properties(${alpha_input_library}
      PROPERTIES
      VERSION ${ALPHA_INPUT_VERSION}
      SOVERSION ${ALPHA_INPUT_SOVERSION})
    if(XCODE_VERSION)
      set_target_properties(${alpha_input_library}
        PROPERTIES
        INSTALL_NAME_DIR "@rpath")
    endif(XCODE_VERSION)
    install(TARGETS ${alpha_input_library} DESTINATION ${CMAKE_INSTALL_FULL_LIBDIR})

    add_subdirectory(tools)
    if(BUILD_TEST)
      add_subdirectory(test)
    endif()
  else()
    # to build as a standard Rime plugin, link or copy the directory to plugins/
    add_library(rime-alpha-input-objs OBJECT ${alpha_input_src})
    target_link_libraries(rime-alpha-input-objs PRIVATE rime-build-env)
    # Still need Rust/CXX bridge headers to compile the object files.
    alpha_input_attach_rust_cxxbridge(rime-alpha-input-objs)
    if(BUILD_SHARED_LIBS)
      set_target_properties(rime-alpha-input-objs
        PROPERTIES
        POSITION_INDEPENDENT_CODE ON)
    endif()

    set(plugin_name ${alpha_input_library} PARENT_SCOPE)
    set(plugin_objs $<TARGET_OBJECTS:rime-alpha-input-objs> PARENT_SCOPE)
    set(plugin_deps ${alpha_input_deps} PARENT_SCOPE)
    set(plugin_modules ${alpha_input_modules} PARENT_SCOPE)
  endif()
endif()
