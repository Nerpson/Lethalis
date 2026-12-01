// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Permanent plugin identity.
//!
//! Hosts store these values in session files. Changing any of them after a
//! public build orphans saved projects, so they are constants, not config.
//! ADR-0003 records the decision. The tests in this module recompute the
//! VST3 class ids as `UUIDv5` and compare them to the stored bytes.
//!
//! # Real-time safety
//!
//! Every value here is immutable data. Reading one is real-time safe.

/// Product name shown in host lists and on disk.
pub const PRODUCT_NAME: &str = "Lethalis";

/// Vendor and manufacturer name.
pub const VENDOR_NAME: &str = "Nerpson";

/// CLAP plugin id.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_plugin::identity::CLAP_ID, "com.nerpson.lethalis");
/// ```
pub const CLAP_ID: &str = "com.nerpson.lethalis";

/// CLAP features, in the order they are announced to the host.
pub const CLAP_FEATURES: &[&str] = &["instrument", "synthesizer", "stereo"];

/// macOS bundle id of the CLAP plugin.
pub const BUNDLE_ID_CLAP: &str = "com.nerpson.lethalis.clap";

/// macOS bundle id of the VST3 plugin.
pub const BUNDLE_ID_VST3: &str = "com.nerpson.lethalis.vst3";

/// macOS bundle id of the Audio Unit.
pub const BUNDLE_ID_AU: &str = "com.nerpson.lethalis.component";

/// macOS bundle id of the standalone app.
pub const BUNDLE_ID_APP: &str = "com.nerpson.lethalis.app";

/// File name of the CLAP bundle.
pub const FILE_CLAP: &str = "Lethalis.clap";

/// File name of the VST3 bundle.
pub const FILE_VST3: &str = "Lethalis.vst3";

/// File name of the Audio Unit bundle.
pub const FILE_AU: &str = "Lethalis.component";

/// File name of the standalone app bundle.
pub const FILE_STANDALONE: &str = "Lethalis.app";

/// Audio Unit type code. `aumu` is a music device, an instrument.
pub const AU_TYPE_CODE: &str = "aumu";

/// Audio Unit type as a big-endian four-character code.
pub const AU_TYPE: u32 = fourcc(AU_TYPE_CODE);

/// Audio Unit manufacturer code.
///
/// Apple requires at least one uppercase letter. `Nrpn` is Nerpson.
pub const AU_MANUFACTURER_CODE: &str = "Nrpn";

/// Audio Unit manufacturer as a big-endian four-character code.
pub const AU_MANUFACTURER: u32 = fourcc(AU_MANUFACTURER_CODE);

/// Audio Unit subtype code.
///
/// `Lths` is Lethalis. The retired spelling `Lthl` must not come back.
pub const AU_SUBTYPE_CODE: &str = "Lths";

/// Audio Unit subtype as a big-endian four-character code.
pub const AU_SUBTYPE: u32 = fourcc(AU_SUBTYPE_CODE);

/// VST3 subcategory string.
pub const VST3_SUBCATEGORIES: &str = "Instrument|Synth";

/// RFC 4122 DNS namespace.
///
/// The class-id names are reverse-DNS strings, so the namespace is the one
/// RFC 4122 assigns to DNS. `UUIDv5` is SHA-1 because that is what version 5
/// means; it is an identifier, not a security hash, and it must not be
/// "upgraded" to another algorithm.
pub const VST3_UUID_NAMESPACE: &str = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";

/// Name hashed into the processor class id.
pub const VST3_PROCESSOR_NAME: &str = "com.nerpson.lethalis.vst3";

/// Canonical UUID of the VST3 processor class.
///
/// Generated once, on 2026-12-01, as `UUIDv5` of [`VST3_PROCESSOR_NAME`] in
/// [`VST3_UUID_NAMESPACE`]. Stored so a later toolchain cannot reprint it.
pub const VST3_PROCESSOR_UUID: &str = "036502a5-756f-593c-bbbd-73556a1f4a88";

/// Processor class id in Steinberg `TUID` byte order.
///
/// A `TUID` is the UUID in Windows GUID layout. Number the RFC 4122 bytes
/// `b[0]` to `b[15]`. The stored order is `b[3], b[2], b[1], b[0]`, then
/// `b[5], b[4]`, then `b[7], b[6]`, then `b[8]` through `b[15]` unchanged.
pub const VST3_PROCESSOR_TUID: [u8; 16] = [
    0xa5, 0x02, 0x65, 0x03, 0x6f, 0x75, 0x3c, 0x59, 0xbb, 0xbd, 0x73, 0x55, 0x6a, 0x1f, 0x4a, 0x88,
];

/// Name hashed into the edit-controller class id.
pub const VST3_CONTROLLER_NAME: &str = "com.nerpson.lethalis.vst3.controller";

/// Canonical UUID of the VST3 edit controller.
///
/// VST3 splits the audio processor and the edit controller into two classes,
/// so they need two ids even when one binary implements both.
pub const VST3_CONTROLLER_UUID: &str = "89b1984d-121d-5df7-b935-ba433439f14e";

/// Edit-controller class id in Steinberg `TUID` byte order.
///
/// The byte layout is the same as [`VST3_PROCESSOR_TUID`].
pub const VST3_CONTROLLER_TUID: [u8; 16] = [
    0x4d, 0x98, 0xb1, 0x89, 0x1d, 0x12, 0xf7, 0x5d, 0xb9, 0x35, 0xba, 0x43, 0x34, 0x39, 0xf1, 0x4e,
];

/// Windows install directory of the standalone app.
pub const WINDOWS_INSTALL_DIR: &str = r"%PROGRAMFILES%\Nerpson\Lethalis";

/// Windows per-user data directory.
pub const WINDOWS_DATA_DIR: &str = r"%APPDATA%\Nerpson\Lethalis";

/// macOS per-user data directory.
pub const MACOS_DATA_DIR: &str = "~/Library/Application Support/Nerpson/Lethalis";

/// Linux data directory, relative to the XDG data home.
///
/// The path is lowercase because that is the XDG convention. When
/// `XDG_DATA_HOME` is unset or empty, the directory is
/// `$HOME/.local/share/nerpson/lethalis`.
pub const LINUX_DATA_DIR: &str = "$XDG_DATA_HOME/nerpson/lethalis";

/// Audio Unit four-character code, as a big-endian `u32`.
const fn fourcc(code: &str) -> u32 {
    let bytes = code.as_bytes();
    assert!(bytes.len() == 4, "an Audio Unit code is four bytes");
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::{
        AU_MANUFACTURER, AU_MANUFACTURER_CODE, AU_SUBTYPE, AU_SUBTYPE_CODE, AU_TYPE, AU_TYPE_CODE,
        BUNDLE_ID_APP, BUNDLE_ID_AU, BUNDLE_ID_CLAP, BUNDLE_ID_VST3, CLAP_FEATURES, CLAP_ID,
        FILE_AU, FILE_CLAP, FILE_STANDALONE, FILE_VST3, LINUX_DATA_DIR, MACOS_DATA_DIR,
        PRODUCT_NAME, VENDOR_NAME, VST3_CONTROLLER_NAME, VST3_CONTROLLER_TUID,
        VST3_CONTROLLER_UUID, VST3_PROCESSOR_NAME, VST3_PROCESSOR_TUID, VST3_PROCESSOR_UUID,
        VST3_SUBCATEGORIES, VST3_UUID_NAMESPACE, WINDOWS_DATA_DIR, WINDOWS_INSTALL_DIR,
    };

    #[test]
    fn names_are_lethalis_by_nerpson() {
        assert_eq!(PRODUCT_NAME, "Lethalis");
        assert_eq!(VENDOR_NAME, "Nerpson");
        assert_eq!(CLAP_ID, "com.nerpson.lethalis");
        assert_ne!(CLAP_ID, "com.nerpson.lethal");
    }

    #[test]
    fn clap_features_and_bundle_ids() {
        assert_eq!(CLAP_FEATURES, ["instrument", "synthesizer", "stereo"]);
        assert_eq!(BUNDLE_ID_CLAP, "com.nerpson.lethalis.clap");
        assert_eq!(BUNDLE_ID_VST3, "com.nerpson.lethalis.vst3");
        assert_eq!(BUNDLE_ID_AU, "com.nerpson.lethalis.component");
        assert_eq!(BUNDLE_ID_APP, "com.nerpson.lethalis.app");
        assert_eq!(FILE_CLAP, "Lethalis.clap");
        assert_eq!(FILE_VST3, "Lethalis.vst3");
        assert_eq!(FILE_AU, "Lethalis.component");
        assert_eq!(FILE_STANDALONE, "Lethalis.app");
        assert_eq!(VST3_SUBCATEGORIES, "Instrument|Synth");
    }

    #[test]
    fn audio_unit_codes() {
        assert_eq!(AU_TYPE_CODE, "aumu");
        assert_eq!(AU_MANUFACTURER_CODE, "Nrpn");
        assert_eq!(AU_SUBTYPE_CODE, "Lths");
        assert_ne!(AU_SUBTYPE_CODE, "Lthl");
        assert_eq!(AU_TYPE, u32::from_be_bytes(*b"aumu"));
        assert_eq!(AU_MANUFACTURER, u32::from_be_bytes(*b"Nrpn"));
        assert_eq!(AU_SUBTYPE, u32::from_be_bytes(*b"Lths"));
        assert!(
            AU_MANUFACTURER_CODE
                .chars()
                .any(|character| character.is_ascii_uppercase()),
            "Apple rejects an all-lowercase manufacturer code"
        );
    }

    #[test]
    fn vst3_class_ids_match_uuid_v5() {
        assert_eq!(VST3_UUID_NAMESPACE, "6ba7b810-9dad-11d1-80b4-00c04fd430c8");
        assert_eq!(VST3_PROCESSOR_NAME, "com.nerpson.lethalis.vst3");
        assert_eq!(VST3_CONTROLLER_NAME, "com.nerpson.lethalis.vst3.controller");
        assert_frozen_uuid(
            VST3_PROCESSOR_NAME,
            "036502a5-756f-593c-bbbd-73556a1f4a88",
            VST3_PROCESSOR_UUID,
            &VST3_PROCESSOR_TUID,
        );
        assert_frozen_uuid(
            VST3_CONTROLLER_NAME,
            "89b1984d-121d-5df7-b935-ba433439f14e",
            VST3_CONTROLLER_UUID,
            &VST3_CONTROLLER_TUID,
        );
        assert_ne!(VST3_PROCESSOR_UUID, VST3_CONTROLLER_UUID);
    }

    #[test]
    fn data_directories_are_under_nerpson() {
        assert_eq!(WINDOWS_INSTALL_DIR, r"%PROGRAMFILES%\Nerpson\Lethalis");
        assert_eq!(WINDOWS_DATA_DIR, r"%APPDATA%\Nerpson\Lethalis");
        assert_eq!(
            MACOS_DATA_DIR,
            "~/Library/Application Support/Nerpson/Lethalis"
        );
        assert_eq!(LINUX_DATA_DIR, "$XDG_DATA_HOME/nerpson/lethalis");
    }

    fn assert_frozen_uuid(name: &str, expected: &str, stored: &str, tuid: &[u8; 16]) {
        assert_eq!(stored, expected);
        let namespace = Uuid::parse_str(VST3_UUID_NAMESPACE).expect("DNS namespace");
        let id = Uuid::new_v5(&namespace, name.as_bytes());
        assert_eq!(id.to_string(), stored);
        assert_eq!(tuid_from_rfc(id.as_bytes()), *tuid);
    }

    /// Steinberg `TUID` layout: little-endian for the first three UUID fields.
    fn tuid_from_rfc(rfc: &[u8; 16]) -> [u8; 16] {
        [
            rfc[3], rfc[2], rfc[1], rfc[0], rfc[5], rfc[4], rfc[7], rfc[6], rfc[8], rfc[9],
            rfc[10], rfc[11], rfc[12], rfc[13], rfc[14], rfc[15],
        ]
    }
}
