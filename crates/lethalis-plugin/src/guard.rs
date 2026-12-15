// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Panic boundary for the audio callback.
//!
//! The CLAP `process` entry must not let a panic unwind into the host.
//! [`catch_audio_panic`] runs the callback, and if it panics the output is
//! filled with silence before the function returns.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// The callback panicked. The output was filled with silence.
///
/// [`catch_audio_panic`] does not return this value: the panic is contained,
/// and the caller receives [`Ok`]. The type exists so the signature can be
/// a [`Result`] the host boundary can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPanic;

impl std::fmt::Display for AudioPanic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the audio callback panicked")
    }
}

impl std::error::Error for AudioPanic {}

/// Run `body` on `output`.
///
/// When `body` returns, `output` is whatever it wrote. When `body` panics,
/// `output` is filled with `0.0` and this function returns [`Ok`]. The panic
/// does not propagate.
///
/// # Real-time safety
///
/// The success path does not allocate or lock. A panic allocates the panic
/// payload before it is caught; that path is not the audio callback's
/// normal path. Filling the buffer does not allocate.
///
/// # Examples
///
/// ```
/// let mut block = [0.25; 2];
/// lethalis_plugin::catch_audio_panic(&mut block, |output| {
///     output.fill(0.5);
/// })
/// .expect("no panic");
/// assert_eq!(block, [0.5, 0.5]);
/// ```
pub fn catch_audio_panic(
    output: &mut [f32],
    body: impl FnOnce(&mut [f32]),
) -> Result<(), AudioPanic> {
    if catch_unwind(AssertUnwindSafe(|| body(output))).is_err() {
        output.fill(0.0);
    }
    Ok(())
}
