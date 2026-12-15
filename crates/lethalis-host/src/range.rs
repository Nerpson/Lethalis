// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The closed unit interval used by gain and velocity.

/// A normalised value was not inside `0..=1`.
///
/// NaN and infinities are rejected as well as numbers below 0 or above 1.
/// Negative zero is inside the range.
///
/// # Examples
///
/// ```
/// use lethalis_host::{Gain, UnitIntervalError};
///
/// let error = Gain::new(1.5).expect_err("too high");
/// assert_eq!(error, UnitIntervalError);
/// assert_eq!(
///     error.to_string(),
///     "value is outside the normalised range 0..=1"
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the rejected value is discarded"]
pub struct UnitIntervalError;

impl std::fmt::Display for UnitIntervalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("value is outside the normalised range 0..=1")
    }
}

impl std::error::Error for UnitIntervalError {}

pub(crate) const fn unit_interval(value: f32) -> Result<f32, UnitIntervalError> {
    if value.is_nan() || value < 0.0 || value > 1.0 {
        Err(UnitIntervalError)
    } else {
        Ok(value)
    }
}
