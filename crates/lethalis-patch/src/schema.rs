// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Schema v0, the skeleton patch.
//!
//! The blob is one UTF-8 JSON object:
//!
//! ```text
//! {"schema":0,"gain":<f32>}
//! ```
//!
//! `schema` is the integer [`SCHEMA_VERSION`]. `gain` is a finite `f32` in
//! `0..=1`. [`Patch::to_bytes`] writes that object with the keys in that
//! order, compact, with no trailing newline. [`Patch::from_bytes`] accepts
//! any JSON encoding of the same object: insignificant whitespace, either
//! key order, and a whole number written as `0` or `0.0`.
//!
//! A byte slice that ends inside a JSON value is [`SchemaError::Truncated`].
//! An integer `schema` other than 0 is [`SchemaError::UnknownVersion`]. The
//! other fields are not interpreted, so a later version is recognisable
//! even when it is not shaped like v0. A numeric gain outside `0..=1` is
//! [`SchemaError::GainOutOfRange`]. Anything else that is not this object
//! is [`SchemaError::Invalid`]: a non-integer `schema`, a missing or extra
//! field on version 0, a value of the wrong JSON type, or bytes after the
//! value.
//!
//! Duplicate keys keep the last value. Negative zero is stored as positive
//! zero. There is no default patch: a missing blob is the caller's problem,
//! not a gain of zero.
//!
//! # Real-time safety
//!
//! [`Patch::to_bytes`] and [`Patch::from_bytes`] allocate. They are not for
//! the audio thread. [`Patch::try_new`] and [`Patch::gain`] copy one `f32`
//! and do not allocate or lock.

use serde::Serialize;
use std::fmt;

/// Field order is the canonical key order. `serde` writes struct fields in
/// source order, so this does not depend on `serde_json`'s map order.
#[derive(Serialize)]
struct Wire {
    schema: u32,
    gain: f32,
}

/// Schema version this crate writes and the only version it accepts.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_patch::SCHEMA_VERSION, 0);
/// ```
pub const SCHEMA_VERSION: u32 = 0;

/// The skeleton patch: one normalised gain.
///
/// The gain is finite and lies in `0..=1`. Negative zero is not stored.
///
/// # Examples
///
/// ```
/// use lethalis_patch::Patch;
///
/// let patch = Patch::try_new(0.5).expect("gain in range");
/// assert_eq!(patch.to_bytes(), br#"{"schema":0,"gain":0.5}"#);
/// assert_eq!(Patch::from_bytes(&patch.to_bytes()).expect("blob").gain(), 0.5);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    gain: f32,
}

/// Sound because every stored gain is finite and negative zero is stored as
/// positive zero, so [`PartialEq`] is an equivalence relation.
impl Eq for Patch {}

impl Patch {
    /// Builds a patch when `gain` is finite and inside `0..=1`.
    ///
    /// Negative zero is stored as positive zero.
    ///
    /// # Real-time safety
    ///
    /// Copies one `f32`. Does not allocate or lock.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_patch::{Patch, SchemaError};
    ///
    /// assert_eq!(Patch::try_new(0.5).expect("in range").gain(), 0.5);
    /// assert_eq!(Patch::try_new(1.5), Err(SchemaError::GainOutOfRange));
    /// ```
    pub const fn try_new(gain: f32) -> Result<Self, SchemaError> {
        if gain.is_finite() && gain >= 0.0 && gain <= 1.0 {
            Ok(Self {
                gain: canonical_zero(gain),
            })
        } else {
            Err(SchemaError::GainOutOfRange)
        }
    }

    /// The normalised gain, in `0..=1`.
    ///
    /// # Real-time safety
    ///
    /// Copies one `f32`. Does not allocate or lock.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_patch::Patch;
    ///
    /// assert_eq!(Patch::try_new(1.0).expect("in range").gain(), 1.0);
    /// ```
    #[must_use]
    pub const fn gain(self) -> f32 {
        self.gain
    }

    /// Writes the canonical schema v0 blob.
    ///
    /// The bytes are compact UTF-8 JSON, `{"schema":0,"gain":…}`, with no
    /// trailing newline. `gain` is a decimal that reads back as the same
    /// `f32`.
    ///
    /// # Real-time safety
    ///
    /// Allocates the output buffer. Not for the audio thread.
    ///
    /// # Panics
    ///
    /// Panics if a finite gain cannot be written as JSON. [`Patch`] only
    /// stores a finite gain, so that panic is a bug in this crate.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_patch::Patch;
    ///
    /// let patch = Patch::try_new(0.0).expect("in range");
    /// assert_eq!(patch.to_bytes(), br#"{"schema":0,"gain":0.0}"#);
    /// ```
    #[must_use]
    pub fn to_bytes(self) -> Vec<u8> {
        serde_json::to_vec(&Wire {
            schema: SCHEMA_VERSION,
            gain: self.gain,
        })
        .expect("a finite gain in 0..=1 serialises as JSON")
    }

    /// Parses a schema v0 blob.
    ///
    /// The whole slice must be one JSON object of this version. See the
    /// [module documentation](crate::schema) for which inputs map to which
    /// error.
    ///
    /// # Real-time safety
    ///
    /// Allocates while parsing. Not for the audio thread.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_patch::{Patch, SchemaError};
    ///
    /// let patch = Patch::from_bytes(br#"{"gain":0.25,"schema":0}"#).expect("blob");
    /// assert_eq!(patch.gain(), 0.25);
    /// assert_eq!(
    ///     Patch::from_bytes(br#"{"schema":1,"gain":0.5}"#),
    ///     Err(SchemaError::UnknownVersion(1))
    /// );
    /// ```
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SchemaError> {
        let value = match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(value) => value,
            Err(error) if error.is_eof() => return Err(SchemaError::Truncated),
            Err(_) => return Err(SchemaError::Invalid),
        };
        let Some(object) = value.as_object() else {
            return Err(SchemaError::Invalid);
        };
        // A later version may not have `gain`. Recognise it before checking
        // the v0 shape, so the caller can tell "upgrade" from "corrupt".
        let Some(schema) = object.get("schema") else {
            return Err(SchemaError::Invalid);
        };
        let version = integer_version(schema)?;
        if version != i128::from(SCHEMA_VERSION) {
            return Err(SchemaError::UnknownVersion(version));
        }
        if object.len() != 2 {
            return Err(SchemaError::Invalid);
        }
        let Some(gain) = object.get("gain") else {
            return Err(SchemaError::Invalid);
        };
        Ok(Self {
            gain: unit_gain(gain)?,
        })
    }
}

const fn canonical_zero(gain: f32) -> f32 {
    if gain.to_bits() == (-0.0f32).to_bits() {
        0.0
    } else {
        gain
    }
}

fn integer_version(value: &serde_json::Value) -> Result<i128, SchemaError> {
    let Some(number) = value.as_number() else {
        return Err(SchemaError::Invalid);
    };
    // `as_i128` only sees a token with no fraction and no exponent. `0.0`
    // is the same version as `0`, so an integral float counts too.
    if let Some(version) = number.as_i128() {
        return Ok(version);
    }
    let Some(version) = number.as_f64() else {
        return Err(SchemaError::Invalid);
    };
    integral_f64(version).ok_or(SchemaError::Invalid)
}

/// An `f64` that is an integer in the range where every integer is exact.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the bounds are 2^53, which fits in i64 and is exact as f64"
)]
fn integral_f64(version: f64) -> Option<i128> {
    // 2^53. Every integer from `-MAX_EXACT` to `MAX_EXACT` is an exact `f64`.
    const MAX_EXACT: f64 = 9_007_199_254_740_992.0;
    if version.is_finite() && version.fract() == 0.0 && (-MAX_EXACT..=MAX_EXACT).contains(&version)
    {
        Some(i128::from(version as i64))
    } else {
        None
    }
}

fn unit_gain(value: &serde_json::Value) -> Result<f32, SchemaError> {
    let Some(gain) = value.as_f64() else {
        return Err(SchemaError::Invalid);
    };
    if !in_unit_f64(gain) {
        return Err(SchemaError::GainOutOfRange);
    }
    let gain = nearest_f32(gain);
    if !(0.0..=1.0).contains(&gain) {
        return Err(SchemaError::GainOutOfRange);
    }
    Ok(canonical_zero(gain))
}

fn in_unit_f64(gain: f64) -> bool {
    (0.0..=1.0).contains(&gain)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "schema v0 stores the nearest f32 to a JSON number already in 0..=1"
)]
fn nearest_f32(gain: f64) -> f32 {
    gain as f32
}

/// Why a schema v0 blob or a gain was rejected.
///
/// The parser does not expose the underlying JSON error. Callers match on
/// these variants.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaError {
    /// The slice ended before a complete JSON value.
    Truncated,
    /// `schema` was an integer other than [`SCHEMA_VERSION`].
    ///
    /// The rest of the object is not checked. A fractional `schema`, or an
    /// integral float so large that it is not an exact `f64`, is
    /// [`Self::Invalid`] instead. An integer token is exact for every
    /// `u64`, and a negative token for every `i64`.
    UnknownVersion(i128),
    /// `gain` was a number outside `0..=1`, or was not finite.
    ///
    /// The rejected number is not stored.
    GainOutOfRange,
    /// The bytes were not a schema v0 object.
    ///
    /// This covers a non-integer `schema`, a missing or extra field on
    /// version 0, a value of the wrong JSON type, and bytes that follow a
    /// complete value.
    Invalid,
}

impl fmt::Display for SchemaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => formatter.write_str("truncated schema blob"),
            Self::UnknownVersion(version) => {
                write!(formatter, "unknown schema version {version}")
            }
            Self::GainOutOfRange => formatter.write_str("gain is outside 0..=1"),
            Self::Invalid => formatter.write_str("schema blob is not valid version 0"),
        }
    }
}

impl std::error::Error for SchemaError {}

#[cfg(test)]
mod tests {
    use super::{Patch, SCHEMA_VERSION, SchemaError};

    #[test]
    fn unsafe_is_forbidden() {
        let source = include_str!("lib.rs");
        assert!(
            source.contains("#![forbid(unsafe_code)]"),
            "lethalis-patch must keep forbidding unsafe"
        );
    }

    #[test]
    fn schema_version_is_zero() {
        assert_eq!(SCHEMA_VERSION, 0);
    }

    #[test]
    fn errors_name_the_reason() {
        assert_eq!(SchemaError::Truncated.to_string(), "truncated schema blob");
        assert_eq!(
            SchemaError::UnknownVersion(1).to_string(),
            "unknown schema version 1"
        );
        assert_eq!(
            SchemaError::GainOutOfRange.to_string(),
            "gain is outside 0..=1"
        );
        assert_eq!(
            SchemaError::Invalid.to_string(),
            "schema blob is not valid version 0"
        );
    }

    #[test]
    fn round_trip_preserves_gain_bits() {
        let gains = [
            0.0,
            1.0,
            0.5,
            0.25,
            0.8,
            0.1,
            f32::MIN_POSITIVE,
            1.0f32.next_down(),
        ];
        for gain in gains {
            let patch = Patch::try_new(gain).unwrap_or_else(|_| panic!("in range: {gain}"));
            let decoded = Patch::from_bytes(&patch.to_bytes())
                .unwrap_or_else(|error| panic!("{gain}: {error}"));
            assert_eq!(decoded.gain().to_bits(), patch.gain().to_bits(), "{gain}");
        }
    }

    #[test]
    fn canonical_bytes_for_exact_gains() {
        assert_eq!(
            Patch::try_new(0.0).expect("zero").to_bytes(),
            br#"{"schema":0,"gain":0.0}"#
        );
        assert_eq!(
            Patch::try_new(0.5).expect("half").to_bytes(),
            br#"{"schema":0,"gain":0.5}"#
        );
        assert_eq!(
            Patch::try_new(1.0).expect("one").to_bytes(),
            br#"{"schema":0,"gain":1.0}"#
        );
    }

    #[test]
    fn encoding_is_stable() {
        let bytes = Patch::try_new(0.8).expect("in range").to_bytes();
        let again = Patch::from_bytes(&bytes).expect("blob").to_bytes();
        assert_eq!(again, bytes);
    }

    #[test]
    fn reader_accepts_the_documented_object() {
        let patch = Patch::from_bytes(br#"{"schema":0,"gain":0.5}"#).expect("blob");
        assert_eq!(patch.gain(), 0.5);
        assert_eq!(patch.to_bytes(), br#"{"schema":0,"gain":0.5}"#);
    }

    #[test]
    fn reader_accepts_equivalent_json() {
        let equivalents: &[&[u8]] = &[
            br#"{"gain":0.25,"schema":0}"#,
            br#"{ "schema" : 0, "gain" : 0.25 }"#,
            b"{\n  \"schema\": 0,\n  \"gain\": 0.25\n}\n",
            br#"{"schema":0.0,"gain":0.250}"#,
            br#"{"schema":0,"gain":0.25} "#,
        ];
        for bytes in equivalents {
            let patch =
                Patch::from_bytes(bytes).unwrap_or_else(|error| panic!("{error}: {bytes:?}"));
            assert_eq!(patch.gain(), 0.25, "{bytes:?}");
            assert_eq!(patch.to_bytes(), br#"{"schema":0,"gain":0.25}"#);
        }
    }

    #[test]
    fn whole_number_gains_are_accepted() {
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":0}"#)
                .expect("zero")
                .gain(),
            0.0
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":1}"#)
                .expect("one")
                .gain(),
            1.0
        );
    }

    #[test]
    fn negative_zero_is_stored_as_positive_zero() {
        let constructed = Patch::try_new(-0.0).expect("negative zero is in range");
        assert_eq!(constructed.gain().to_bits(), 0.0f32.to_bits());
        let parsed = Patch::from_bytes(br#"{"schema":0,"gain":-0.0}"#).expect("blob");
        assert_eq!(parsed.gain().to_bits(), 0.0f32.to_bits());
        assert_eq!(parsed.to_bytes(), br#"{"schema":0,"gain":0.0}"#);
    }

    #[test]
    fn gain_outside_the_unit_interval_is_rejected() {
        assert_eq!(Patch::try_new(-0.01), Err(SchemaError::GainOutOfRange));
        assert_eq!(Patch::try_new(1.01), Err(SchemaError::GainOutOfRange));
        assert_eq!(Patch::try_new(f32::NAN), Err(SchemaError::GainOutOfRange));
        assert_eq!(
            Patch::try_new(f32::INFINITY),
            Err(SchemaError::GainOutOfRange)
        );
        assert_eq!(
            Patch::try_new(f32::NEG_INFINITY),
            Err(SchemaError::GainOutOfRange)
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":1.1}"#),
            Err(SchemaError::GainOutOfRange)
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":-0.1}"#),
            Err(SchemaError::GainOutOfRange)
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":2}"#),
            Err(SchemaError::GainOutOfRange)
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":1.0000001}"#),
            Err(SchemaError::GainOutOfRange)
        );
    }

    #[test]
    fn endpoints_are_accepted() {
        assert_eq!(Patch::try_new(0.0).expect("zero").gain(), 0.0);
        assert_eq!(Patch::try_new(1.0).expect("one").gain(), 1.0);
    }

    #[test]
    fn unknown_schema_version_is_rejected() {
        assert_eq!(
            Patch::from_bytes(br#"{"schema":1,"gain":0.5}"#),
            Err(SchemaError::UnknownVersion(1))
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":2,"gain":0.0}"#),
            Err(SchemaError::UnknownVersion(2))
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":-1,"gain":0.0}"#),
            Err(SchemaError::UnknownVersion(-1))
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":1.0,"gain":0.5}"#),
            Err(SchemaError::UnknownVersion(1))
        );
        // The version is checked before the gain and before the v0 shape.
        assert_eq!(
            Patch::from_bytes(br#"{"schema":1,"gain":9}"#),
            Err(SchemaError::UnknownVersion(1))
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":1}"#),
            Err(SchemaError::UnknownVersion(1))
        );
        assert_eq!(
            Patch::from_bytes(br#"{"schema":1,"pan":0.5,"gain":0.5}"#),
            Err(SchemaError::UnknownVersion(1))
        );
    }

    #[test]
    fn truncated_bytes_are_rejected() {
        let truncated: &[&[u8]] = &[
            b"",
            b" ",
            b"{",
            b"{\"schema\":0",
            b"{\"schema\":0,",
            b"{\"schema\":0,\"gain\":",
            b"{\"schema\":0,\"gain\":0.5",
            b"[",
        ];
        for bytes in truncated {
            assert_eq!(
                Patch::from_bytes(bytes),
                Err(SchemaError::Truncated),
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn malformed_blobs_are_rejected() {
        let invalid: &[&[u8]] = &[
            b"null",
            b"0.5",
            b"[0, 0.5]",
            br#"{"schema":0}"#,
            br#"{"gain":0.5}"#,
            br#"{"schema":0,"gain":0.5,"pan":0}"#,
            br#"{"schema":0,"gain":"half"}"#,
            br#"{"schema":"0","gain":0.5}"#,
            br#"{"schema":0.5,"gain":0.5}"#,
            br#"{"schema":true,"gain":0.5}"#,
            br#"{"schema":0,"gain":true}"#,
            br#"{"schema":0,"gain":}"#,
            br#"{"schema":0,"gain":0.5}{}"#,
            &[0xff],
        ];
        for bytes in invalid {
            assert_eq!(
                Patch::from_bytes(bytes),
                Err(SchemaError::Invalid),
                "{bytes:?}"
            );
        }
    }

    #[test]
    fn duplicate_keys_keep_the_last_value() {
        let patch = Patch::from_bytes(br#"{"schema":1,"gain":2,"schema":0,"gain":0.25}"#)
            .expect("last keys are version 0");
        assert_eq!(patch.gain(), 0.25);
        assert_eq!(
            Patch::from_bytes(br#"{"schema":0,"gain":0.25,"gain":1.5}"#),
            Err(SchemaError::GainOutOfRange)
        );
    }
}
