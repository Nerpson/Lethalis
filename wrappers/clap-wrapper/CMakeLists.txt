# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Project the built CLAP through clap-wrapper 0.18.0, unmodified.
# FetchContent clones the tag. The clone is not edited, and the sources are not vendored.
# The ids are cache variables from `cargo xtask wrap`, which reads identity.rs.
# This file does not copy them.

cmake_minimum_required(VERSION 3.21)
project(lethalis-wrappers LANGUAGES C CXX)

# The wrapper's own lists set this only for targets created in its
# directory. The VST3 module is created here, so the static libraries it
# links are created here too, and they have to be position-independent.
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

foreach(needed IN ITEMS
    LETHALIS_PRODUCT_NAME
    LETHALIS_VST3_PROCESSOR_UUID
    LETHALIS_VST3_BUNDLE_ID
    LETHALIS_APP_BUNDLE_ID)
  if(NOT DEFINED ${needed} OR "${${needed}}" STREQUAL "")
    message(FATAL_ERROR "lethalis-wrappers: ${needed} is required")
  endif()
endforeach()

# The released top-level project documents CLAP_WRAPPER_WINDOWS_SINGLE_FILE
# and then does not read it. The folder layout comes from the function
# argument WINDOWS_FOLDER_VST3 below, which the 0.18.0 sources do honour.
# Both stay in the "folder, not a single file" position.
set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES ON CACHE BOOL "" FORCE)
set(CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_WINDOWS_SINGLE_FILE OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_BUILD_AUV2 OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_BUILD_AUV3 OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_BUILD_AAX OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_BUILD_STANDALONE OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(CLAP_WRAPPER_COPY_AFTER_BUILD OFF CACHE BOOL "" FORCE)

include(FetchContent)
FetchContent_Declare(
    clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG v0.18.0
    GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(clap-wrapper)

add_library(lethalis_as_vst3 MODULE)
target_add_vst3_wrapper(
    TARGET lethalis_as_vst3
    OUTPUT_NAME "${LETHALIS_PRODUCT_NAME}"
    SUPPORTS_ALL_NOTE_EXPRESSIONS OFF
    SINGLE_PLUGIN_TUID "${LETHALIS_VST3_PROCESSOR_UUID}"
    BUNDLE_IDENTIFIER "${LETHALIS_VST3_BUNDLE_ID}"
    WINDOWS_FOLDER_VST3 TRUE
)

# cargo-xwin's toolchain leaves the default Windows libraries empty, so the
# module has to name the ones the unmodified wrapper and the VST3 SDK call.
if(WIN32)
    target_link_libraries(lethalis_as_vst3 PRIVATE user32 ole32 shell32 gdi32 advapi32 uuid)
    # clap-wrapper 0.18.0 looks for a CLAP only in the standard CLAP folders
    # and CLAP_PATH. It does use an exported clap_entry in this module, and
    # then it does not search. The entry below loads Lethalis.clap from the
    # same directory as the module, which is inside the folder bundle.
    if(NOT DEFINED LETHALIS_CLAP_FILE OR "${LETHALIS_CLAP_FILE}" STREQUAL "")
        message(FATAL_ERROR "lethalis-wrappers: LETHALIS_CLAP_FILE is required on Windows")
    endif()
    target_sources(lethalis_as_vst3 PRIVATE
        "${CMAKE_CURRENT_SOURCE_DIR}/windows_clap_entry.cpp")
    target_compile_definitions(lethalis_as_vst3 PRIVATE
        "LETHALIS_CLAP_FILE=\"${LETHALIS_CLAP_FILE}\"")
endif()

# The Linux job builds the standalone. The Windows x64 cross build does
# not: that artifact is the VST3 folder only.
option(LETHALIS_BUILD_STANDALONE "Also build the standalone" ON)
if(LETHALIS_BUILD_STANDALONE)
    add_executable(lethalis_as_standalone)
    target_add_standalone_wrapper(
        TARGET lethalis_as_standalone
        OUTPUT_NAME "${LETHALIS_PRODUCT_NAME}"
        BUNDLE_IDENTIFIER "${LETHALIS_APP_BUNDLE_ID}"
        HOSTED_CLAP_NAME "${LETHALIS_PRODUCT_NAME}"
        PLUGIN_INDEX 0
    )
endif()
