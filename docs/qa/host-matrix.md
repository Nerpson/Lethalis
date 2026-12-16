<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# Phase 1 host matrix

This file is the template for the Phase 1 exit checklist. Do not write
results in it. For a smoke run, copy it to
`docs/qa/runs/YYYY-MM-DD-windows-x64.md`, using the date of the run, and
fill that copy. The Windows x64 smoke
([#30](https://gitlab.com/Nerpson/lethalis/-/work_items/30)) is the first
one. Run it yourself, on a Windows x64 machine, in each host below. A
manual run on a Mac, or on a Windows on ARM PC, is a different job.

The plug-in is Lethalis by Nerpson. The CLAP id is `com.nerpson.lethalis`.
The bundles are `Lethalis.clap` and `Lethalis.vst3`. The Audio Unit codes,
for the macOS validator only, are `aumu` / `Lths` / `Nrpn`. Those names are
fixed in [ADR-0003](../adr/0003-plugin-ids-and-naming.md).

Use the unsigned Windows x64 build. Add the folder that contains the
bundle to the host's scan path, or copy the bundle into the default
folder, then rescan. The default CLAP folder is
`C:\Program Files\Common Files\CLAP`. The default VST3 folder is
`C:\Program Files\Common Files\VST3`. The Windows VST3 bundle already
contains `Lethalis.clap` beside the module, so copying the `.vst3`
folder is enough for a VST3 host.

Load CLAP in FL Studio, Bitwig, and REAPER. Those hosts load CLAP, and
CLAP is the plug-in. Load VST3 in Ableton Live and Cubase. Those hosts
have no CLAP, so they load the VST3 wrapper.

An unsigned-binary warning from Windows or from the host is not the load
result. The load result is whether Lethalis then appears and the editor
opens.

When you fill a cell in the copy, write the host version from the About
window, the format you loaded, and pass or fail. The table below stays
blank, so the next run starts from the same rows.

## Windows x64

| Host | Load | Play a note | Move the gain | Save the session | Reopen it | Resize the editor | 200% scale |
| --- | --- | --- | --- | --- | --- | --- | --- |
| FL Studio | | | | | | | |
| Ableton Live | | | | | | | |
| Bitwig | | | | | | | |
| REAPER | | | | | | | |
| Cubase | | | | | | | |

### What each check is

Do them in this order, one project per host.

1. **Load.** Lethalis is in the plug-in list and the editor opens. The host
   does not report a load error.
2. **Play a note.** Play one note and release it. You hear the sine while
   the note is held, and the sound ends when you release it.
3. **Move the gain.** Hold a note and drag the gain knob in the editor. The
   level follows the knob.
4. **Save the session.** Leave the gain away from where it started. Save
   the project.
5. **Reopen it.** Quit the host. Start it again and open the same project.
   The gain is where you left it, and a note still plays.
6. **Resize the editor.** Drag a corner until the editor is clearly a
   different size, then drag it back. The knob still moves, and a note
   still plays. The editor's scale behaviour is the one in
   [ADR-0005](../adr/0005-gui.md).
7. **200% scale.** Set Windows display scale to 200% (Settings, System,
   Display, Scale). If it is already 200%, leave it. Then apply the host's
   own switch, below, so the host does not bitmap-stretch the editor. Close
   the editor and open it again. The knob and the text stay sharp. A blurry
   stretched picture does not pass.

None of these hosts has a third-party plug-in zoom labelled 200%. FL
Studio's wrapper scaling factor, from 100% to 400%, scales FL Studio's own
plug-ins. Leave that control alone. The 200% check is Windows display scale
at 200%, with that host's bitmap stretch left off.

### FL Studio

Format: CLAP.

1. Options, Manage plugins. Add the folder that contains `Lethalis.clap`,
   or copy the bundle to `C:\Program Files\Common Files\CLAP`. Start the
   scan.
2. In the channel rack, add Lethalis. If the picker lists a format, choose
   CLAP. Open the editor.
3. Play a note from a controller, or from the typing keyboard.
4. Drag the gain knob. File, Save. Quit FL Studio, start it, and open the
   same `.flp`.
5. Drag a corner of the plug-in window.
6. Set Windows display scale to 200%. Leave Options, General settings, Main
   GUI scaling on System, so FL Studio follows Windows. Open the wrapper
   settings. If Settings shows DPI aware, turn it on. Restart FL Studio and
   open the editor.

### Ableton Live

Format: VST3.

1. Preferences, Plug-Ins. If `Lethalis.vst3` is not in
   `C:\Program Files\Common Files\VST3`, turn on the VST3 custom folder and
   point it at the bundle's folder. Rescan.
2. Browser, Plug-Ins, VST3. Drag Lethalis onto a MIDI track. Open the
   editor with the wrench on the device title bar.
3. Arm the track. Turn on the computer MIDI keyboard and play a key, or
   use a controller.
4. Drag the gain knob. File, Save Live Set. Quit Live, start it, and open
   that Live Set.
5. Drag a corner of the floating plug-in window.
6. Set Windows display scale to 200%. Right-click Lethalis in the browser
   and turn Auto-Scale Plugin Window off. Delete the device, drop it on the
   track again, and open the editor.

### Bitwig

Format: CLAP.

1. In Settings, add the folder that contains `Lethalis.clap` to the CLAP
   locations, then rescan plug-ins.
2. Insert Lethalis on an instrument track. If the browser lists CLAP and
   VST3, take CLAP. Open the plug-in window from the device.
3. Select the instrument track. Play from the computer keyboard or a
   controller.
4. Drag the gain knob. File, Save. Quit Bitwig, start it, and open the
   project.
5. Drag a corner of the plug-in window.
6. Set Windows display scale to 200%. In Settings, Plug-ins, turn Plug-in
   interface scaling off. If the browser's right-click menu has Stretch
   Plug-in Window to Match DPI, turn it off. Remove the device, restart
   Bitwig, insert Lethalis again, and open the editor.

### REAPER

Format: CLAP.

1. Options, Preferences, Plug-ins, LV2/CLAP. Add the folder that contains
   `Lethalis.clap`. Re-scan.
2. Track, Insert virtual instrument on new track. Choose the CLAP Lethalis.
   Open the editor. Float the FX window if the chain will not let you drag
   it.
3. Record-arm the track and turn input monitoring on. Open View, Virtual
   MIDI keyboard, and click a key. A controller works too.
4. Drag the gain knob. File, Save project. Quit REAPER, start it, and open
   the project.
5. Drag a corner of the floating FX window.
6. Set Windows display scale to 200%. In the plug-in window, open the +
   menu beside Param. Under Compatibility settings, leave HiDPI
   compatibility mode when floating windows off. In Options, Preferences,
   General, Advanced UI/system tweaks, set HiDPI mode to Multimonitor aware
   v2. Restart REAPER and open the editor.

### Cubase

Format: VST3.

1. Studio, VST Plug-in Manager. Add the folder that contains
   `Lethalis.vst3` if it is not under
   `C:\Program Files\Common Files\VST3`. Rescan.
2. Add an instrument track and select Lethalis. The editor opens with the
   track.
3. With the track selected, play a controller, or open the on-screen
   keyboard and click a key.
4. Drag the gain knob. File, Save. Quit Cubase, start it, and open the
   project.
5. Drag an edge of the plug-in window. If the edge will not move, turn on
   Allow window to be resized in the plug-in toolbar and drag.
6. Set Windows display scale to 200%. Open Preferences, General, HiDPI, and
   leave application scaling on the Windows setting. Restart Cubase if you
   had to change it, then open the editor.

## macOS and Windows on ARM

These rows are not a manual pass. The evidence is the CI run from
[ADR-0009](../adr/0009-ci-topology.md).

| Target | Evidence |
| --- | --- |
| macOS | CI validators: clap-validator, pluginval at strictness 10, and `auval -v aumu Lths Nrpn`. |
| Windows ARM64 | CI validators: clap-validator and pluginval at strictness 10, and the native ARM64 load check. |

Logic is a Phase 3 beta test. It has no row in this checklist.

The Windows on ARM package is native ARM64 plus x64. ARM64EC is not a row.

The native ARM64 load check is the Windows ARM64 job loading the ARM64
plug-in in a native ARM64 process and checking COFF machine `0xAA64`.
