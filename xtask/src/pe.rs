// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Read a Portable Executable image far enough to see its machine and exports.
//!
//! This is what Linux can check on a Windows module. It does not load the
//! image.
//!
//! # Real-time safety
//!
//! None of this runs on the audio thread.

/// `IMAGE_FILE_MACHINE_AMD64`.
const MACHINE_AMD64: u16 = 0x8664;

/// `IMAGE_FILE_DLL`.
const FILE_DLL: u16 = 0x2000;

/// What the export table and the COFF header say.
pub struct PeModule {
    /// COFF machine field.
    pub machine: u16,
    /// The characteristics include `IMAGE_FILE_DLL`.
    pub is_dll: bool,
    /// Export names, in table order.
    pub exports: Vec<String>,
}

impl PeModule {
    /// An x64 DLL, the shape of the Windows module.
    #[must_use]
    pub fn is_x64_dll(&self) -> bool {
        self.machine == MACHINE_AMD64 && self.is_dll
    }

    /// Whether `name` is an export.
    #[must_use]
    pub fn exports_name(&self, name: &str) -> bool {
        self.exports.iter().any(|export| export == name)
    }
}

/// Read the machine, the DLL flag, and the export names.
///
/// # Errors
///
/// Returns an error when `bytes` is not a PE32+ image or the export table
/// points outside the file.
pub fn inspect_pe(bytes: &[u8]) -> Result<PeModule, String> {
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err("not a PE image (missing MZ)".to_owned());
    }
    let pe = u32_at(bytes, 0x3c)? as usize;
    if bytes.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err("not a PE image (missing PE signature)".to_owned());
    }
    let coff = pe + 4;
    let machine = u16_at(bytes, coff)?;
    let sections = u16_at(bytes, coff + 2)? as usize;
    let optional_size = u16_at(bytes, coff + 16)? as usize;
    let characteristics = u16_at(bytes, coff + 18)?;
    let optional = coff + 20;
    if u16_at(bytes, optional)? != 0x20b {
        return Err("the image is not PE32+".to_owned());
    }
    if optional_size < 120 {
        return Err("the optional header has no export directory".to_owned());
    }
    let export_rva = u32_at(bytes, optional + 112)?;
    let export_size = u32_at(bytes, optional + 116)?;
    let section_off = optional + optional_size;
    let sections = read_sections(bytes, section_off, sections)?;
    let exports = if export_rva == 0 || export_size == 0 {
        Vec::new()
    } else {
        read_exports(bytes, &sections, export_rva)?
    };
    Ok(PeModule {
        machine,
        is_dll: characteristics & FILE_DLL != 0,
        exports,
    })
}

struct Section {
    virtual_address: u32,
    virtual_size: u32,
    raw_pointer: u32,
    raw_size: u32,
}

fn read_sections(bytes: &[u8], at: usize, count: usize) -> Result<Vec<Section>, String> {
    let mut sections = Vec::with_capacity(count);
    for index in 0..count {
        let off = at + index * 40;
        sections.push(Section {
            virtual_size: u32_at(bytes, off + 8)?,
            virtual_address: u32_at(bytes, off + 12)?,
            raw_size: u32_at(bytes, off + 16)?,
            raw_pointer: u32_at(bytes, off + 20)?,
        });
    }
    Ok(sections)
}

fn read_exports(bytes: &[u8], sections: &[Section], rva: u32) -> Result<Vec<String>, String> {
    let dir = rva_to_offset(sections, rva)?;
    let count = u32_at(bytes, dir + 24)? as usize;
    let names_rva = u32_at(bytes, dir + 32)?;
    let names = rva_to_offset(sections, names_rva)?;
    let mut exports = Vec::with_capacity(count);
    for index in 0..count {
        let export_name_rva = u32_at(bytes, names + index * 4)?;
        let name_at = rva_to_offset(sections, export_name_rva)?;
        let end = bytes[name_at..]
            .iter()
            .position(|byte| *byte == 0)
            .ok_or_else(|| "an export name is not terminated".to_owned())?;
        let name = String::from_utf8(bytes[name_at..name_at + end].to_vec())
            .map_err(|_| "an export name is not utf-8".to_owned())?;
        exports.push(name);
    }
    Ok(exports)
}

fn rva_to_offset(sections: &[Section], rva: u32) -> Result<usize, String> {
    for section in sections {
        let span = section.virtual_size.max(section.raw_size);
        if rva >= section.virtual_address && rva < section.virtual_address.saturating_add(span) {
            let delta = rva - section.virtual_address;
            if delta >= section.raw_size {
                return Err(format!("RVA {rva:#x} is past the section raw data"));
            }
            return Ok((section.raw_pointer + delta) as usize);
        }
    }
    Err(format!("RVA {rva:#x} is not in a section"))
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, String> {
    let slice = bytes
        .get(at..at + 2)
        .ok_or_else(|| format!("PE read past the end at {at}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    let slice = bytes
        .get(at..at + 4)
        .ok_or_else(|| format!("PE read past the end at {at}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
