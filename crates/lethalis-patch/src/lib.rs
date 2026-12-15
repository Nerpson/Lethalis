// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The serialisable patch model.
//!
//! Presets, schema versions, migrations and the undo log live here. The
//! editor and the engine share this crate and nothing deeper: the editor
//! never sees engine internals, and the engine never sees widgets.
//!
//! Schema v0 ([`Patch`]) is the skeleton. It holds one gain in a versioned
//! JSON blob. Reading and writing that blob allocates and stays off the
//! audio thread. The format is documented on [`schema`].
//!
//! `unsafe` is forbidden. A patch is data, and a patch parser must not use
//! `unsafe` to be fast.

#![forbid(unsafe_code)]

pub mod schema;

#[doc(inline)]
pub use schema::{Patch, SCHEMA_VERSION, SchemaError};

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_patch::NAME, "lethalis-patch");
/// ```
pub const NAME: &str = "lethalis-patch";
