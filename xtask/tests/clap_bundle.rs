// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The macOS bundle id is the one ADR-0003 froze.

#[test]
fn the_plist_bundle_id_is_com_nerpson_lethalis_clap() {
    let plist = xtask::macos_info_plist();
    assert!(
        plist.contains("com.nerpson.lethalis.clap"),
        "where the platform has a bundle id, it is com.nerpson.lethalis.clap"
    );
    assert!(plist.contains("<key>CFBundleIdentifier</key>"));
}
