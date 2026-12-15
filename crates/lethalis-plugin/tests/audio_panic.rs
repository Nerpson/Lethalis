// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The audio-thread boundary catches a panic and returns silence.
//!
//! Written before the wrapper. A closure that panics must not escape, and
//! the buffer it was writing comes back as exact silence.

#[test]
fn a_panic_in_the_callback_stays_inside_and_the_buffer_is_silent() {
    let mut buffer = [0.25_f32; 8];
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lethalis_plugin::catch_audio_panic(&mut buffer, |output| {
            output[0] = 1.0;
            panic!("callback");
        })
        .expect("the panic must not escape the wrapper");
    }));
    assert!(result.is_ok(), "the panic crossed the wrapper");
    assert!(
        buffer.iter().all(|sample| *sample == 0.0),
        "a panicked callback must leave silence, got {buffer:?}"
    );
}
