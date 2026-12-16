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
the project again restores it. That gain is the host's own control.

When a host opens the editor, Lethalis embeds an iced window in the host.
The window is the skeleton editor's size. It is not opened unless the
machine has a display, and it does not yet move the host gain. The knob,
the meter, and the cable are still drawn by the headless checks without a
display. The window itself shows the product name, the gain, and the voice
count as text. Opening it must leave the host able to repaint. While the
editor is idle it does not poll the host's UI thread at frame rate.

The plugin is not installed into a host folder for you. From the
repository, build it and then run:

```sh
cargo xtask bundle
```

That writes `Lethalis.clap` next to the built library. The file includes
the editor. Give the host that file, or a folder that contains it. On
Linux `Lethalis.clap` is the library itself under the name the host
expects. On macOS it is a bundle whose id is `com.nerpson.lethalis.clap`.

To project that CLAP, run:

```sh
cargo xtask wrap
```

On Linux that writes `Lethalis.vst3` and a standalone named `Lethalis`.
The standalone's macOS bundle id is `com.nerpson.lethalis.app`. The VST3
announces one class id, the processor id. A start with no audio device
is a successful start.

The Linux CI job also publishes a Windows x64 folder bundle,
`Lethalis.vst3/Contents/x86_64-win/Lethalis.vst3`, and the Windows
`Lethalis.clap` next to it. Copy the bundle into the common VST3 folder
and the `.clap` into the common CLAP folder. The wrapper loads
`Lethalis.clap` from the CLAP search path. That package is unsigned.
Native Windows and ARM64 builds are a separate job.

What has been checked is an in-process load on Linux: the id and the
feature list, a stereo output, the sine, the gain round-trip, and the
editor extension. The editor window itself is not opened unless a display
is present. A DAW has not scanned this build, and Windows and macOS have
not run it.

The developer note for the shell is
[docs/dev/clap-shell.md](../dev/clap-shell.md).
