// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Sixteen macros and 512 host slots. Ids never move. Names do.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

pub const MACRO_COUNT: usize = 16;
pub const SLOT_COUNT: usize = 512;
pub const PARAM_COUNT: usize = MACRO_COUNT + SLOT_COUNT;

/// Macros occupy ids 1..=16. Slots occupy `SLOT_ID_BASE + 0..512`.
pub const SLOT_ID_BASE: u32 = 0x0001_0000;
pub const UNBOUND_NAME: &str = "—";

pub const CATALOG: &[&str] = &[
    "Osc 1 · Level",
    "Osc 3 · Wavetable Pos",
    "Filter 1 · Cutoff",
    "Env 1 · Attack",
    "LFO 1 · Rate",
    "FX 1 · Mix",
];

const NONE: u32 = u32::MAX;

pub struct Pool {
    values: [AtomicU32; PARAM_COUNT],
    /// `NONE` when the slot is unbound. Macros are never bound.
    targets: [AtomicU32; SLOT_COUNT],
    names: Mutex<[String; SLOT_COUNT]>,
    gestures: [AtomicBool; PARAM_COUNT],
}

impl Pool {
    pub fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| AtomicU32::new(0)),
            targets: std::array::from_fn(|_| AtomicU32::new(NONE)),
            names: Mutex::new(std::array::from_fn(|_| UNBOUND_NAME.to_string())),
            gestures: std::array::from_fn(|_| AtomicBool::new(false)),
        }
    }

    pub fn macro_id(index: usize) -> u32 {
        u32::try_from(index).expect("macro index") + 1
    }

    pub fn slot_id(index: usize) -> u32 {
        SLOT_ID_BASE + u32::try_from(index).expect("slot index")
    }

    pub fn index_of(id: u32) -> Option<usize> {
        if (1..=MACRO_COUNT as u32).contains(&id) {
            Some((id - 1) as usize)
        } else if (SLOT_ID_BASE..SLOT_ID_BASE + SLOT_COUNT as u32).contains(&id) {
            Some(MACRO_COUNT + (id - SLOT_ID_BASE) as usize)
        } else {
            None
        }
    }

    pub fn value(&self, index: usize) -> f32 {
        f32::from_bits(self.values[index].load(Ordering::Relaxed))
    }

    pub fn set_value(&self, index: usize, value: f32) {
        let value = value.clamp(0.0, 1.0);
        self.values[index].store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn gesture(&self, index: usize) -> bool {
        self.gestures[index].load(Ordering::Relaxed)
    }

    pub fn set_gesture(&self, index: usize, open: bool) {
        self.gestures[index].store(open, Ordering::Relaxed);
    }

    pub fn name_of(&self, index: usize) -> String {
        if index < MACRO_COUNT {
            format!("Macro {}", index + 1)
        } else {
            self.names.lock().expect("names").clone()[index - MACRO_COUNT].clone()
        }
    }

    pub fn is_bound(&self, slot: usize) -> bool {
        self.targets[slot].load(Ordering::Relaxed) != NONE
    }

    /// Bind slot `slot` (0-based) to a display name. The value and any open
    /// gesture stay put: the host id does not change.
    pub fn bind(&self, slot: usize, name: &str) {
        self.targets[slot].store(slot as u32, Ordering::Relaxed);
        self.names.lock().expect("names")[slot] = name.to_string();
    }

    pub fn unbind(&self, slot: usize) {
        self.targets[slot].store(NONE, Ordering::Relaxed);
        self.names.lock().expect("names")[slot] = UNBOUND_NAME.to_string();
    }

    pub fn bind_catalog(&self, slot: usize, catalog: usize) {
        let name = CATALOG[catalog % CATALOG.len()];
        self.bind(slot, name);
    }

    pub fn bind_all_unique(&self) {
        let mut names = self.names.lock().expect("names");
        for (slot, name) in names.iter_mut().enumerate() {
            self.targets[slot].store(slot as u32, Ordering::Relaxed);
            *name = format!("Mod {} · Level", slot + 1);
        }
    }

    pub fn format_value(&self, index: usize, value: f64) -> String {
        let bound = index >= MACRO_COUNT && self.is_bound(index - MACRO_COUNT);
        if index < MACRO_COUNT || bound {
            format!("{:.0} %", value.clamp(0.0, 1.0) * 100.0)
        } else {
            format!("{value:.2}")
        }
    }

    pub fn parse_value(&self, index: usize, text: &str) -> Option<f64> {
        let bound = index >= MACRO_COUNT && self.is_bound(index - MACRO_COUNT);
        let text = text.trim().trim_end_matches('%').trim();
        let number: f64 = text.parse().ok()?;
        if index < MACRO_COUNT || bound {
            Some((number / 100.0).clamp(0.0, 1.0))
        } else {
            Some(number.clamp(0.0, 1.0))
        }
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + PARAM_COUNT * 4 + SLOT_COUNT * 24);
        out.extend_from_slice(b"POOL");
        out.extend_from_slice(&1u32.to_le_bytes());
        for index in 0..PARAM_COUNT {
            out.extend_from_slice(&self.value(index).to_le_bytes());
        }
        let names = self.names.lock().expect("names");
        for (slot, name) in names.iter().enumerate() {
            let bound = self.targets[slot].load(Ordering::Relaxed) != NONE;
            out.push(u8::from(bound));
            if bound {
                let bytes = name.as_bytes();
                let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&bytes[..len as usize]);
            }
        }
        out
    }

    pub fn load(&self, mut input: &[u8]) -> Result<(), &'static str> {
        if input.len() < 8 || &input[..4] != b"POOL" {
            return Err("bad pool state");
        }
        input = &input[4..];
        let version = read_u32(&mut input)?;
        if version != 1 {
            return Err("unknown pool version");
        }
        for index in 0..PARAM_COUNT {
            let bits = read_u32(&mut input)?;
            self.set_value(index, f32::from_bits(bits));
        }
        let mut names = self.names.lock().expect("names");
        for (slot, name) in names.iter_mut().enumerate() {
            let bound = read_u8(&mut input)?;
            if bound == 0 {
                self.targets[slot].store(NONE, Ordering::Relaxed);
                *name = UNBOUND_NAME.to_string();
            } else {
                let len = read_u16(&mut input)? as usize;
                if input.len() < len {
                    return Err("truncated name");
                }
                let text = std::str::from_utf8(&input[..len]).map_err(|_| "name utf-8")?;
                input = &input[len..];
                self.targets[slot].store(slot as u32, Ordering::Relaxed);
                *name = text.to_string();
            }
        }
        Ok(())
    }
}

fn read_u8(input: &mut &[u8]) -> Result<u8, &'static str> {
    let (byte, rest) = input.split_first().ok_or("truncated")?;
    *input = rest;
    Ok(*byte)
}

fn read_u16(input: &mut &[u8]) -> Result<u16, &'static str> {
    if input.len() < 2 {
        return Err("truncated");
    }
    let value = u16::from_le_bytes(input[..2].try_into().unwrap());
    *input = &input[2..];
    Ok(value)
}

fn read_u32(input: &mut &[u8]) -> Result<u32, &'static str> {
    if input.len() < 4 {
        return Err("truncated");
    }
    let value = u32::from_le_bytes(input[..4].try_into().unwrap());
    *input = &input[4..];
    Ok(value)
}
