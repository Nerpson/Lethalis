<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# Loading Lethalis

Lethalis is a CLAP instrument by Nerpson. A host that scans CLAP lists it
as Lethalis. Its id is `com.nerpson.lethalis`.

This build loads and stays silent. Playing a note does not make a sound.
There is no editor, and moving a control is not possible yet. The tone
comes in a later build.

The plugin is not installed for you. Build the library, copy it to a file
named `Lethalis.clap`, and give the host that file, or a folder that
contains it. On Linux the library produced by the build is
`liblethalis_plugin.so`; the name the host expects on disk is
`Lethalis.clap`. The same copy is not produced for Windows or macOS here.

What has been checked is an in-process load on Linux: the id and the
feature list, a stereo output, and a block of silence. A DAW has not
scanned this build, and Windows and macOS have not run it.

The developer note for the shell is
[docs/dev/clap-shell.md](../dev/clap-shell.md).
