// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Editor shell for the GUI spike.
//!
//! The shell talks to the plugin framework through [`EditorHost`]. nice-plug
//! implements that trait in `lethalis-plugin`; this crate does not depend on it,
//! so a different host adapter (ADR-0002) can sit in front of the same view.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod editor;

pub use editor::{Editor, EditorHost, Message};
