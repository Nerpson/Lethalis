// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows x64 `VST3` folder bundle, checked on Linux.
//!
//! The module is a PE x64 DLL that exports `GetPluginFactory` and
//! `clap_entry`. It carries the processor id and not the edit controller
//! id. Its imports are DLLs that ship with Windows 10. The folder is
//! `x86_64-win` only, and the CLAP sits beside the module inside that
//! folder.

use lethalis_plugin::identity::{FILE_CLAP, FILE_VST3, VST3_CONTROLLER_UUID, VST3_PROCESSOR_UUID};

#[test]
fn the_bundle_folder_is_x86_64_win() {
    let layout = xtask::windows_x64_vst3_layout();
    assert_eq!(layout.arch_folder, "x86_64-win");
    assert_eq!(layout.module_file, FILE_VST3);
    assert_eq!(layout.clap_file, FILE_CLAP);
    let bundled = xtask::bundled_clap_relative();
    assert_eq!(
        bundled,
        std::path::Path::new(FILE_VST3)
            .join("Contents")
            .join("x86_64-win")
            .join(FILE_CLAP)
    );
    assert_ne!(layout.arch_folder, "arm64-win");
    assert!(!layout.arch_folder.contains("arm64ec"));
    assert_ne!(layout.arch_folder, "x86-win");
}

#[test]
fn a_pe_x64_dll_exports_the_vst3_factory() {
    let bytes = pe_x64_dll_exporting(b"GetPluginFactory");
    let module = xtask::inspect_pe(&bytes).expect("pe");
    assert!(module.is_x64_dll());
    assert!(module.exports_name("GetPluginFactory"));
}

#[test]
fn an_i386_image_is_not_the_x64_module() {
    let mut bytes = pe_x64_dll_exporting(b"GetPluginFactory");
    // COFF machine sits 4 bytes after the PE signature.
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    bytes[pe + 4] = 0x4c;
    bytes[pe + 5] = 0x01;
    let module = xtask::inspect_pe(&bytes).expect("pe");
    assert!(!module.is_x64_dll());
}

#[test]
fn a_factory_export_without_clap_entry_is_refused() {
    // clap-wrapper 0.18.0 uses an exported `clap_entry` in this module.
    // Without it, GetPluginFactory searches the CLAP folders and returns
    // null when the plug-in the host already loaded lives somewhere else.
    let mut bytes = pe_x64_dll_exporting(b"GetPluginFactory");
    bytes.extend(VST3_PROCESSOR_UUID.as_bytes());
    let error = xtask::require_windows_vst3_module(&bytes).expect_err("missing clap_entry");
    assert!(
        error.contains("clap_entry"),
        "missing clap_entry must be reported: {error}"
    );
}

#[test]
fn the_announced_id_is_the_processor_only() {
    let mut bytes = self_contained_module();
    bytes.extend(VST3_PROCESSOR_UUID.as_bytes());
    xtask::require_windows_vst3_module(&bytes).expect("processor id");

    bytes.extend(VST3_CONTROLLER_UUID.as_bytes());
    let error = xtask::require_windows_vst3_module(&bytes).expect_err("controller");
    assert!(error.contains("controller"));
}

#[test]
fn a_vulkan_import_is_refused() {
    let mut bytes = pe_x64_dll(FACTORY_EXPORTS, Some(b"vulkan-1.dll"));
    bytes.extend(VST3_PROCESSOR_UUID.as_bytes());
    let error = xtask::require_windows_vst3_module(&bytes).expect_err("vulkan");
    assert!(
        error.contains("vulkan-1.dll"),
        "vulkan must be named: {error}"
    );
}

#[test]
fn a_dynamic_crt_import_is_refused() {
    for dll in [
        "vcruntime140.dll",
        "vcruntime140d.dll",
        "ucrtbased.dll",
        "msvcp140d.dll",
    ] {
        let mut bytes = pe_x64_dll(FACTORY_EXPORTS, Some(dll.as_bytes()));
        bytes.extend(VST3_PROCESSOR_UUID.as_bytes());
        let error = xtask::require_windows_vst3_module(&bytes).expect_err(dll);
        assert!(error.contains(dll), "{dll} must be named: {error}");
    }
}

const FACTORY_EXPORTS: &[&[u8]] = &[b"ExitDll", b"GetPluginFactory", b"InitDll", b"clap_entry"];

/// Exports the factory symbols and imports only `KERNEL32.dll`.
fn self_contained_module() -> Vec<u8> {
    pe_x64_dll(FACTORY_EXPORTS, Some(b"KERNEL32.dll"))
}

/// A PE32+ DLL with one export name, enough for the inspector.
fn pe_x64_dll_exporting(export_name: &[u8]) -> Vec<u8> {
    pe_x64_dll(&[export_name], None)
}

/// A PE32+ DLL with the given export names and one optional imported DLL.
fn pe_x64_dll(export_names: &[&[u8]], import_dll: Option<&[u8]>) -> Vec<u8> {
    let pe = 0x80usize;
    let optional_size = 0xF0u16;
    let section_off = pe + 24 + optional_size as usize;
    let raw = 0x400usize;
    let va = 0x1000u32;
    let count = u32::try_from(export_names.len()).expect("count");
    let name_bytes: usize = export_names.iter().map(|name| name.len() + 1).sum();
    let export_span = 40 + export_names.len() * (4 + 4 + 2) + name_bytes;
    let import_span = import_dll.map_or(0, |dll| 40 + dll.len() + 1);
    let mut bytes = vec![0u8; raw + export_span + import_span];
    bytes[0] = b'M';
    bytes[1] = b'Z';
    bytes[0x3c..0x40].copy_from_slice(&u32::try_from(pe).expect("offset").to_le_bytes());
    bytes[pe..pe + 4].copy_from_slice(b"PE\0\0");
    let coff = pe + 4;
    bytes[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes());
    bytes[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
    bytes[coff + 16..coff + 18].copy_from_slice(&optional_size.to_le_bytes());
    bytes[coff + 18..coff + 20].copy_from_slice(&0x2002u16.to_le_bytes());
    let optional = coff + 20;
    bytes[optional..optional + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    let export_rva = va;
    let export_size = u32::try_from(export_span).expect("span");
    bytes[optional + 112..optional + 116].copy_from_slice(&export_rva.to_le_bytes());
    bytes[optional + 116..optional + 120].copy_from_slice(&export_size.to_le_bytes());
    let section_span = u32::try_from(export_span + import_span).expect("section");
    // VirtualSize, VirtualAddress, SizeOfRawData, PointerToRawData.
    bytes[section_off + 8..section_off + 12].copy_from_slice(&section_span.to_le_bytes());
    bytes[section_off + 12..section_off + 16].copy_from_slice(&va.to_le_bytes());
    bytes[section_off + 16..section_off + 20].copy_from_slice(&section_span.to_le_bytes());
    bytes[section_off + 20..section_off + 24]
        .copy_from_slice(&u32::try_from(raw).expect("raw").to_le_bytes());

    let dir = raw;
    bytes[dir + 16..dir + 20].copy_from_slice(&1u32.to_le_bytes());
    bytes[dir + 20..dir + 24].copy_from_slice(&count.to_le_bytes());
    bytes[dir + 24..dir + 28].copy_from_slice(&count.to_le_bytes());
    let functions = va + 40;
    let names = functions + count * 4;
    let ordinals = names + count * 4;
    bytes[dir + 28..dir + 32].copy_from_slice(&functions.to_le_bytes());
    bytes[dir + 32..dir + 36].copy_from_slice(&names.to_le_bytes());
    bytes[dir + 36..dir + 40].copy_from_slice(&ordinals.to_le_bytes());
    let functions_off = raw + 40;
    let names_off = functions_off + export_names.len() * 4;
    let ordinals_off = names_off + export_names.len() * 4;
    let mut cursor = ordinals_off + export_names.len() * 2;
    let mut name_rva = ordinals + count * 2;
    for (index, export_name) in export_names.iter().enumerate() {
        let slot = functions_off + index * 4;
        bytes[slot..slot + 4].copy_from_slice(&0x2000u32.to_le_bytes());
        let name_slot = names_off + index * 4;
        bytes[name_slot..name_slot + 4].copy_from_slice(&name_rva.to_le_bytes());
        let ordinal = u16::try_from(index).expect("ordinal");
        let ordinal_slot = ordinals_off + index * 2;
        bytes[ordinal_slot..ordinal_slot + 2].copy_from_slice(&ordinal.to_le_bytes());
        bytes[cursor..cursor + export_name.len()].copy_from_slice(export_name);
        let step = u32::try_from(export_name.len() + 1).expect("name");
        cursor += export_name.len() + 1;
        name_rva += step;
    }

    if let Some(dll) = import_dll {
        let import_rva = va + export_size;
        let import_size = u32::try_from(import_span).expect("import");
        bytes[optional + 120..optional + 124].copy_from_slice(&import_rva.to_le_bytes());
        bytes[optional + 124..optional + 128].copy_from_slice(&import_size.to_le_bytes());
        let import_off = raw + export_span;
        let dll_rva = import_rva + 40;
        bytes[import_off + 12..import_off + 16].copy_from_slice(&dll_rva.to_le_bytes());
        let dll_off = import_off + 40;
        bytes[dll_off..dll_off + dll.len()].copy_from_slice(dll);
    }
    bytes
}
