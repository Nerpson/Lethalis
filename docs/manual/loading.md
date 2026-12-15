<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# Loading Lethalis

Lethalis is a CLAP instrument by Nerpson. A host that scans CLAP lists it
as Lethalis. Its id is `com.nerpson.lethalis`.

This build plays a sine. One gain control goes from silence to full level,
and it starts at 80 percent. A host can automate that gain, including a
change part-way through a block. Saving a project stores the gain. Opening
the project again restores it. There is no editor yet: the gain is the
host's own control, not a knob inside Lethalis.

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
