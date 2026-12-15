// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `VST3` and standalone projection.
//!
//! clap-wrapper 0.18.0 is fetched by tag and is not patched. The one
//! announced class id is the processor id. The edit controller id stays in
//! `identity.rs`.

use std::fs;
use std::path::PathBuf;

use lethalis_plugin::identity::{
    BUNDLE_ID_APP, BUNDLE_ID_VST3, FILE_STANDALONE, FILE_VST3, PRODUCT_NAME, VST3_CONTROLLER_UUID,
    VST3_PROCESSOR_UUID,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn the_wrapper_fetch_is_the_released_0_18_0_tag() {
    let pin = xtask::wrapper_pin();
    assert_eq!(pin.git_tag, "v0.18.0");
    assert_eq!(pin.commit, "c3a2531a5e66572b4246fc64271e2103d0de37bb");
    assert_eq!(
        pin.repository,
        "https://github.com/free-audio/clap-wrapper.git"
    );
}

#[test]
fn the_announced_class_is_the_processor_id() {
    let projection = xtask::projection();
    assert_eq!(projection.product_name, PRODUCT_NAME);
    assert_eq!(projection.vst3_file_name, FILE_VST3);
    assert_eq!(projection.standalone_file_name, FILE_STANDALONE);
    assert_eq!(projection.processor_uuid, VST3_PROCESSOR_UUID);
    assert_eq!(
        projection.processor_uuid,
        "036502a5-756f-593c-bbbd-73556a1f4a88"
    );
    assert_ne!(projection.processor_uuid, VST3_CONTROLLER_UUID);
    assert_eq!(projection.vst3_bundle_id, BUNDLE_ID_VST3);
    assert_eq!(projection.app_bundle_id, BUNDLE_ID_APP);
    assert_eq!(projection.app_bundle_id, "com.nerpson.lethalis.app");
    assert!(projection.windows_folder_vst3);
    assert!(!projection.windows_single_file);
    assert_eq!(projection.windows_folders, ["x86_64-win", "arm64-win"]);
    assert!(
        !projection
            .windows_folders
            .iter()
            .any(|folder| folder.contains("arm64ec") || *folder == "x86-win")
    );
    assert!(!projection.forwards_note_expressions);
    assert!(!projection.builds_auv2);
}

#[test]
fn the_cmake_project_fetches_that_tag_and_does_not_patch_it() {
    let path = repo_root().join("wrappers/clap-wrapper/CMakeLists.txt");
    let cmake = fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {}", path.display()));
    let pin = xtask::wrapper_pin();
    assert!(
        cmake.contains(&format!("GIT_TAG {}", pin.git_tag)),
        "the fetch must name tag {}",
        pin.git_tag
    );
    assert!(cmake.contains(pin.repository));
    assert!(
        !cmake.contains("PATCH_COMMAND"),
        "the fetched tree must not be patched"
    );
    assert!(
        cmake.contains("WINDOWS_FOLDER_VST3 TRUE"),
        "the Windows VST3 is a folder bundle"
    );
    assert!(
        cmake.contains("CLAP_WRAPPER_WINDOWS_SINGLE_FILE OFF"),
        "the released single-file switch stays off"
    );
    assert!(cmake.contains("CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS OFF"));
    assert!(!cmake.contains("CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS ON"));
    assert!(!cmake.contains("target_add_auv2_wrapper"));
    assert!(!cmake.contains("CLAP_WRAPPER_BUILD_AUV2 ON"));
    assert!(!cmake.contains("arm64ec"));
    assert!(
        !cmake.contains(VST3_CONTROLLER_UUID),
        "the edit controller id is not announced"
    );
    assert!(
        !cmake.contains(VST3_PROCESSOR_UUID),
        "the processor id is passed from identity.rs, not copied into CMake"
    );
    assert!(cmake.contains("LETHALIS_VST3_PROCESSOR_UUID"));
    assert!(cmake.contains("LETHALIS_APP_BUNDLE_ID"));
    assert!(cmake.contains("LETHALIS_PRODUCT_NAME"));
    assert!(cmake.contains("BUNDLE_IDENTIFIER"));
}
