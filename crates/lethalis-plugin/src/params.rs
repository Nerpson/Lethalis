// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The walking-skeleton gain parameter.
//!
//! One parameter, id [`GAIN_PARAM_ID`], name `Gain`, range `0..=1`, default
//! [`GAIN_DEFAULT`]. Macro ids `1..=16` and slot ids `0x0001_0000` through
//! `0x0001_0000 + 511` are not registered. Phase 2 replaces this list with
//! the host-slot pool in ADR-0008, before any public build.

use std::ffi::CStr;
use std::fmt::Write as _;

use clack_extensions::params::{
    ParamInfo, ParamInfoFlags, ParamInfoWriter, PluginAudioProcessorParams, PluginMainThreadParams,
};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::utils::Cookie;

use crate::audio::Processor;
use crate::shell::MainThread;

/// Parameter id of the skeleton gain.
///
/// The only id this build registers. It is not a permanent host identifier:
/// ADR-0008 replaces the list before a public build.
pub const GAIN_PARAM_ID: u32 = 0;

/// Default plain value of [`GAIN_PARAM_ID`].
///
/// This is the CLAP `f64`. The engine stores the nearest `f32`.
pub const GAIN_DEFAULT: f64 = 0.8;

impl PluginMainThreadParams for MainThread<'_> {
    fn count(&self) -> u32 {
        1
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        if param_index != 0 {
            return;
        }
        info.set(&ParamInfo {
            id: ClapId::new(GAIN_PARAM_ID),
            flags: ParamInfoFlags::IS_AUTOMATABLE,
            cookie: Cookie::empty(),
            name: b"Gain",
            module: b"",
            min_value: 0.0,
            max_value: 1.0,
            default_value: GAIN_DEFAULT,
        });
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        gain_value(self.shared(), param_id)
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut clack_extensions::params::ParamDisplayWriter,
    ) -> std::fmt::Result {
        if param_id != ClapId::new(GAIN_PARAM_ID) {
            return Err(std::fmt::Error);
        }
        write!(writer, "{value:.3}")
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        if param_id != ClapId::new(GAIN_PARAM_ID) {
            return None;
        }
        let value: f64 = text.to_str().ok()?.trim().parse().ok()?;
        (0.0..=1.0).contains(&value).then_some(value)
    }

    fn flush(&self, input: &InputEvents, _output: &mut OutputEvents) {
        if let Some(gain) = last_gain(input, u32::MAX) {
            self.shared().set_gain(gain);
        }
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, _output: &mut OutputEvents) {
        if let Some(gain) = last_gain(input, u32::MAX) {
            self.commit_gain(gain);
        }
    }
}

pub(crate) fn gain_id() -> ClapId {
    ClapId::new(GAIN_PARAM_ID)
}

/// Last in-range gain event whose time is inside `0..frame_limit`.
///
/// `frame_limit` of [`u32::MAX`] keeps every event, which is what `flush`
/// needs: that call has no block length.
pub(crate) fn last_gain(input: &InputEvents, frame_limit: u32) -> Option<lethalis_host::Gain> {
    let mut last = None;
    for event in input {
        if event.header().time() >= frame_limit {
            continue;
        }
        let Some(CoreEventSpace::ParamValue(param)) = event.as_core_event() else {
            continue;
        };
        if param.param_id() != Some(gain_id()) {
            continue;
        }
        if let Some(gain) = gain_from_plain(param.value()) {
            last = Some(gain);
        }
    }
    last
}

pub(crate) fn gain_from_plain(value: f64) -> Option<lethalis_host::Gain> {
    #[allow(clippy::cast_possible_truncation)]
    let value = (value as f32).clamp(0.0, 1.0);
    lethalis_host::Gain::new(value).ok()
}

fn gain_value(shared: &crate::shared::ShellShared, param_id: ClapId) -> Option<f64> {
    (param_id == gain_id()).then(|| shared.plain_gain())
}
