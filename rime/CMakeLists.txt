cmake_minimum_required(VERSION 3.12)

set(ALPHA_INPUT_VERSION 1.0.0)
set(ALPHA_INPUT_SOVERSION 1)

aux_source_directory(src alpha_input_src)

set(alpha_input_library rime-alpha-input)
set(alpha_input_modules "alpha_input")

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

    message(STATUS "${alpha_input_library} provides modules: ${alpha_input_modules}")
    add_library(${alpha_input_library} ${alpha_input_src})
    target_link_libraries(${alpha_input_library} ${alpha_input_deps})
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
