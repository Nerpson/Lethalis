---
status: accepted
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Give the host 16 macros and 512 stable automation slots

## Context and Problem Statement

A host stores a parameter list for the life of the plugin. Lethalis adds and
removes modules constantly, so the list the host automates cannot be the list
of modules. Which parameters do we publish, and can a slot change its display
name while the plugin is active without the host dropping the lane?

Issue [#7](https://gitlab.com/Nerpson/lethalis/-/issues/7). The pool is the
second layer in the engine plan: fixed core parameters, then generic slots
bound at run time, then internal MIDI learn for everything else. The shell
is clack, with clap-wrapper for VST3 and AUv2.

The evidence is the spike on
[`spike/host-slot-pool`](https://gitlab.com/Nerpson/lethalis/-/tree/spike/host-slot-pool)
at [`c936426`](https://gitlab.com/Nerpson/lethalis/-/commit/c9364260cafda27ddf9e84166dde7f9e2bd224d5).
That branch is not merged. The plugin id
`com.nerpson.lethalis.spike.host-slots` is throwaway. The shipping id is the
one in [ADR-0003](0003-plugin-ids-and-naming.md).

## Decision Drivers

- The host's parameter ids have to be the same ids after a save and after a
  module is deleted. Adding or removing parameters needs a deactivate on
  CLAP (`RESCAN_ALL`) and is a poor bet on VST3 and AU.
- A bound slot has to show the control it drives, such as
  `Osc 3 - Wavetable Pos`, while the plugin is active. The string the host
  stores is ASCII, including when the user typed the label.
- The normalised value, and a gesture the host already has open, have to
  survive that rename. The binding has to survive a state save and restore.
- A few hundred parameters have to be cheap enough that the host still lists
  them. Serum 2 and Vital already expose hundreds. The plan's candidate is
  512 slots, confirmed here against the hosts this machine can run.
- Unbound slots have to keep a lane, so unbinding (the module was deleted)
  does not delete the user's automation.

## Considered Options

- Sixteen macros and 512 slots. Stable ids. Unbound slots stay in the list
  under the name `-`. Bind and rebind with `RESCAN_INFO` and `RESCAN_TEXT`.
- The same ids, but an unbound slot is `CLAP_PARAM_IS_HIDDEN` until it is
  bound.
- No pool. Publish and withdraw a parameter as modules appear and disappear.
- A smaller fixed pool, 128 slots, in case a host refuses 512.

## Decision Outcome

Chosen option: "sixteen macros and 512 slots, visible while unbound", because
the hosts that actually loaded the plugin held 528 parameters without a
stall, and a hidden slot is a slot the host may never offer as a lane.

| | |
| --- | --- |
| Macros | 16. Ids `1..=16`. Names `Macro 1` … `Macro 16`. Module `Macros`. |
| Slots | 512. Ids `0x0001_0000 + 0..511`. Module `Slots`. |
| Range | `0..=1` normalised, default `0`, automatable. The slot maps that to the target control's own range. |
| Unbound name | `-` (hyphen-minus). The id stays. The lane stays. |
| Bound name | ASCII, for example `Osc 3 - Wavetable Pos` or `Mod 3 - Level`. The separator is space, hyphen, space. The module stays `Slots`. CLAP says the host joins module and name. |
| Rename | While active: `CLAP_PARAM_RESCAN_INFO` for the name, and `CLAP_PARAM_RESCAN_TEXT` because a bound value prints as `N %` and an unbound value prints as a plain number. |
| State | Per slot: bound or not, the original label (Unicode allowed, for our UI), the normalised value, and the target control's id so a reload reconnects the lane. The host is given the reduced ASCII name, derived from that label. The spike persisted the name it announced and the value. The target id is part of this decision; the spike has no module graph to point at. |
| After `setState` | Rescan once inside the load, and once more on the next main-thread callback. |

`RESCAN_ALL` is not used. The count does not change.

### Names the host sees

Nicolas confirmed this on 2026-12-01. Unbound slots stay visible. Every name
we send the host is ASCII. clap-wrapper is not patched.

Lethalis's own UI keeps the original string, middle dots, accents, and
anything else the user typed. The parameter name on CLAP, and therefore the
VST3 title and the AU name that clap-wrapper copies from it, is a second
string:

1. Start from the label the UI shows. An unbound slot skips the rest and
   is announced as `-`.
2. Replace a middle dot (U+00B7), an em dash (U+2014), or an en dash
   (U+2013) with ` - ` before anything is dropped. `Mod 3 · Level` in the
   editor is `Mod 3 - Level` on the lane. `Osc 3 · Wavetable Pos` is
   `Osc 3 - Wavetable Pos`.
3. Normalize to NFKD, then keep only printable ASCII (U+0020 through
   U+007E). Drop everything else. This is the same reduction for a name we
   composed and for text the user typed.
4. Collapse whitespace to a single space and trim.
5. If a bound label reduces to nothing, the host name is `Slot N`, with N
   the 1-based slot index, so the lane does not look free.

`-` is one character, which is what the em dash was doing in the spike, and
it is not the same string as the spaced separator inside a bound name.

clap-wrapper 0.18.0 (`c3a2531`) is the VST3 and AUv2 path, unchanged:

- VST3. `RESCAN_INFO` copies the CLAP name into the parameter title and calls
  `restartComponent` with `kParamTitlesChanged | kParamValuesChanged`.
  `RESCAN_TEXT` alone sets no VST3 flag. The copy is Steinberg's
  `str8ToStr16`, which stores each byte in its own UTF-16 code unit. ASCII
  survives that copy. The spike sent UTF-8 `·` and `—`, and those did not.
  We stop sending them. We do not change the wrapper.
- AUv2. `RESCAN_INFO`, `RESCAN_TEXT`, or `RESCAN_ALL` notifies
  `kAudioUnitProperty_ParameterList`, `ParameterInfo`, and `ClassInfo`.
  A values-only rescan sends one parameter-value event per id, because the
  wrapper's comment says Logic takes seconds over the three property
  notifications. The AUv2 target is inside `if (APPLE)` in the wrapper's
  CMake, so this VM produced no `.component`.

### Consequences

- Good, because a saved lane addresses an id that still exists after the
  module is gone. Unbind puts the host name back to `-`. The host keeps the
  lane. The UI can offer to point that lane at another control.
- Good, because the host string is ASCII on every format. The editor does
  not have to look like the lane. A label the user typed is reduced by the
  same steps before it is announced.
- Good, because 528 parameters were cheap on the two hosts that listed them.
  See [What this machine ran](#what-this-machine-ran).
- Good, because the value is the plugin's value. A rename does not write a
  new one, and it does not close a gesture the plugin is already tracking.
- Bad, because an already-open lane title is the host's to redraw. REAPER's
  CLAP parameter name updated immediately. The envelope that was already on
  screen kept the old title until the plugin was toggled offline, or until
  the envelope was created again from the restored state. REAPER's VST3 list
  did not follow the title within the 0.8 s the script waited. Carla's VST3
  list did. A host that ignores the rescan keeps the generic name on the
  lane. The id is still the right id.
- Bad, because a host lane cannot show the middle dot, an accent, or a
  non-Latin label. Those stay in our UI. The spike did send them: REAPER
  CLAP showed `Osc 3 · Wavetable Pos` and `—`, and the VST3 reads in REAPER
  and Carla split that punctuation. The host string is ASCII so we do not
  change the wrapper.
- Bad, because `RESCAN_INFO` also makes the wrapper send
  `kParamValuesChanged`. The host throws away its cached values and reads
  them back from the plugin. That is safe when the plugin already holds the
  automated value. It is not safe when the host is holding a value that
  never reached the plugin: with REAPER's engine stopped, a rebind pulled
  the slot back to `0`. With JACK running and the value delivered, the same
  rebind kept `0.4`.
- Bad, because some hosts ignore `kParamTitlesChanged` raised from inside
  `setState`. The second rescan exists for that. It is verified as a call
  the plugin makes. It is not verified inside Live. See
  [Not run on this machine](#not-run-on-this-machine).

### Confirmation

The spike's in-process tests, `cargo test` in `spike/host-slot` on Rust
1.100.1:

- `ids_are_stable_and_the_pool_starts_unbound` checks the count is 528, the
  macro ids and names, and that slot ids `0x0001_0000` and
  `0x0001_0000 + 511` start as `—`.
- `live_rename_keeps_the_id_value_and_gesture` delivers a gesture begin and
  the value `0.4`, binds the slot, and checks that the id is unchanged, the
  name is `Osc 3 · Wavetable Pos`, the value is still `0.4`, and the host
  recorded `RESCAN_INFO | RESCAN_TEXT`. A second bind checks the name
  `Filter 1 · Cutoff` on the same id.
- `binding_does_not_clear_a_value_or_an_open_gesture` checks the open
  gesture flag and the value across two binds, then that a save and load
  restores the name and the value.
- `state_restores_bindings_and_values` checks a full plugin state round
  trip: macro `0.25`, slot `0.4`, the bound name, and the last slot still
  `—`.
- `empty_state_is_rejected`.

The spike announced Unicode (`—`, `Osc 3 · Wavetable Pos`). The product
announces the ASCII forms instead. When `lethalis-plugin` grows this pool,
the regression set is: 528 params, those ids, a live
`RESCAN_INFO | RESCAN_TEXT` that does not move the value, a state blob that
restores the binding, and a host name that is printable ASCII. `Mod 3 · Level`
in the UI is `Mod 3 - Level` on the host. An unbound slot is `-`. A label
that reduces to nothing becomes `Slot N`.

## What this machine ran

Linux x64, 2026-12-01, no hardware audio device. JACK 1.9.21 in dummy mode,
48 kHz, 128 frames, for the runs that needed an engine. The plugin watched a
command file and called `host.request_callback`, so the rename happened on
the host's main-thread callback rather than from a click in the editor. The
editor's buttons use that same callback.

The spike's rename, the one the hosts below actually saw, used Unicode.
Slot 0 (id `0x0001_0000`) went from `—` to `Osc 3 · Wavetable Pos`, then
`Filter 1 · Cutoff`, then all 512 slots to `Mod N · Level`. The shipping
names are the ASCII forms in [Names the host sees](#names-the-host-sees).

| Host | Format | Load | Live title | Lane already on screen | Value across rebind and restore |
| --- | --- | --- | --- | --- | --- |
| REAPER 7.86 | CLAP | 0.009 s, 531 names. The plugin has 528. The last of the other three was `Delta`. | `GetParamName` showed each new name within 0.8 s. All 512 `Mod N · Level` names were visible, and walking the 531 names came back in under a millisecond. | An envelope created while the slot was `—` still read `— / Lethalis Host Slots / Slots` after the parameter name had changed. Toggling the plugin offline made it `Osc 3 · Wavetable Pos / …`. After the next rename the parameter said `Filter 1 · Cutoff` and the envelope still said `Osc 3 · Wavetable Pos`. A restored track created the envelope with `Filter 1 · Cutoff`. | With the engine running and no envelope, `0.8` and `0.4` stayed through a rebind and a track-chunk restore. An envelope created first forced the slot back to `0`, which is the envelope playing, not the rename. |
| REAPER 7.86 | VST3 via clap-wrapper 0.18.0 | 0.009 s, 531 names, vendor `Unspecified Vendor`. | The first new name was still `—` after 0.8 s. Toggling the plugin offline made `GetParamName` show the bound title. A second rename was not visible in the next 0.8 s. The chunk taken after that rename restored `Filter 1 · Cutoff`. A following rename of all 512 slots was applied by the plugin and was not shown by `GetParamName` within 1.2 s. | The envelope title updated when the plugin was toggled offline, and a restored track created the envelope with the name stored in the chunk. | Same as CLAP when the engine was running and no envelope was holding the slot at `0`. With the engine stopped, the title rescan (which also sends `kParamValuesChanged`) read `0` back from the plugin and the host's `0.4` disappeared. |
| Carla 2.5.8 | VST3, JUCE host, JACK | 0.474 s, exactly 528 parameters. Walking the names took 0.001 s. This Carla has no CLAP host. | The list showed `Osc 3 · Wavetable Pos`, then `Filter 1 · Cutoff`, then all 512 `Mod N · Level`, each within 0.8 s, with no reload. | Carla has a parameter list, not an arrange-page lane. | `0.4` was still `0.4` after both renames, after `save_plugin_state`, and after removing the plugin and loading that state into a new instance. Each rescan also logged `JUCE Assertion failure in juce_VST3PluginFormat.cpp:3636`. JUCE forum reports identify that assertion as `restartComponent` off the message thread. The names still changed. |
| Ardour 8.4.0 | VST3 scanner | The scanner printed `Found Plugin: Lethalis Host Slots` and wrote a cache entry: 2 inputs, 2 outputs, no parameter list. The package has a VST3 scanner and a VST2 scanner, and no CLAP library. | Not measured. The editor was opened on JACK. The plugin was never inserted, so a rename, a lane, and the cost of 528 parameters inside a session are unanswered. | Not measured. | Not measured. |
| Qtractor 0.9.39 | CLAP and VST3, from the binary | Not run. There is no parameter-query tool in this build, and the session was not driven. | Not measured. | Not measured. | Not measured. |
| Bitwig |  | Not installed. |  |  |  |

REAPER 7.67 (this install is 7.86) added
`CSURF_EXT_TRACKFX_PARAMINFO_CHANGED` so a control surface can hear that an
FX parameter name changed, and it notes a CLAP memory optimisation for
plugins with many parameters. The scripted names above are
`TrackFX_GetParamName` and `GetEnvelopeName`, which is the text the lane
uses. No gesture begin or end arrived from `TrackFX_SetParamNormalized` or
from Carla's `set_parameter_value`. A mouse-down that is still down when the
slot is renamed was not performed in a host. The in-process test is the
evidence that the plugin keeps the gesture flag.

## Pros and Cons of the Options

### Sixteen macros and 512 visible slots

- Good, because the host list is fixed, which is the constraint the pool
  exists to satisfy.
- Good, because an unbound slot can be armed before the user binds it, and
  it is still there after unbind.
- Good, because REAPER and Carla listed 528 parameters and renamed them
  without a stall on this machine.
- Bad, because every host shows 512 rows named `-` until they are bound.
  That is a long list. The musical controls the plan wants people to
  automate first are the 16 macros.
- Bad, because an already-open lane title is still the host's to redraw, as
  measured above. The host string itself is ASCII, so the wrapper's title
  copy is left alone.

### Hide an unbound slot

- Good, because the host's parameter menu starts at the 16 macros and grows
  only when a slot is used.
- Bad, because `IS_HIDDEN` is a flag change (`RESCAN_INFO`), and a host that
  built its automation menu at load may never add the parameter later. The
  lane also disappears on unbind, which is the case this pool is meant to
  avoid. It was not measured. Visible is the choice until a host shows that
  clearing `IS_HIDDEN` adds a lane.

### Publish and withdraw parameters with the modules

- Good, because the host list would match the patch, with no rows named `-`.
- Bad, because it needs `RESCAN_ALL` while deactivated on CLAP, and
  [baconpaul's note on CLAP discussion 471](https://github.com/free-audio/clap/discussions/471)
  (9 August 2025) is that a rename works in clap-wrapper (Shortcircuit does
  it) and that adding and removing parameters is dubious in every DAW,
  CLAP included. A removed id takes the lane's data with it.

### A pool of 128

- Good, because it is a smaller menu if a later host cannot show 512.
- Bad, because nothing measured here refused 512, and 128 is a product
  limit we would be guessing. FL Studio's parameter browser and Logic's AU
  list are the two checks the plan named, and they are still open. Shrink
  in a later ADR if one of them cannot hold 528, before a public build
  freezes the ids.

## Not run on this machine

These are documentation and other people's reports. None of them were
reproduced here. Windows and macOS CI, and a beta pass, have to confirm
them. There is no Windows or macOS job in the Linux pipeline yet.

- **VST3, the call itself.** Steinberg's portal says to call
  `restartComponent(kParamTitlesChanged)` on the UI thread. The host
  rescans `getParameterInfo`. `kParamValuesChanged` updates values only.
  Combining the two flags is allowed when titles and values both changed.
  Our title rescan sends both, because clap-wrapper 0.18.0 does.
  [Communication](https://steinbergmedia.github.io/vst3_dev_portal/pages/FAQ/Communication.html),
  [Parameters and Automation](https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/Parameters+Automation/Index.html).
- **Cubase.** On 21 June 2019 Lucijan reported that Cubase 9.5 did not
  update automation lanes after `kParamTitlesChanged`, and that Bitwig was
  the only host in that test which did
  ([thread](https://forums.steinberg.net/t/notifying-hosts-about-parameter-name-changes/201897)).
  On 24 July 2025 Yvan at Steinberg wrote that `restartComponent` during
  `setState` should work, and that some hosts redraw a lane name only after
  the automation track is closed and opened
  ([thread](https://forums.steinberg.net/t/restartcomponent-kparamtitleschanged-during-session-recall/1001494)).
  Current Cubase is unverified.
- **Ableton Live.** In that same 2025 thread, nickdowell wrote on 14 August
  2025 that Live ignores `restartComponent(kParamTitlesChanged)` from inside
  `setState`, and that calling it again after `setState` returns (a timer
  or the activation that follows) is the workaround they ship. Chris
  Santoro confirmed the same workaround. Unverified here. The spike already
  rescans inside the load and again on the following main-thread callback.
- **FL Studio.** The manual shows an automation clip created from the last
  tweaked control, or from the parameter list in the current-project
  browser
  ([Automation clips](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/playlist_automationclip.htm)).
  A 2023 report that FL Studio 21.0.1 bound automation by parameter order
  rather than by id was closed as fixed in 21.0.3
  ([forum](https://forum.image-line.com/viewtopic.php?t=299601)). That is
  about ids, which is why these ids do not move. No developer report turned
  up that says whether a live title change appears on an automation clip.
  Unverified.
- **Logic and AU.** The wrapper sends the three property notifications
  above, and its comment says Logic is slow over them. A rescan of 528
  parameters may stall the UI. Unverified. `auval` is not on Linux.
  [clap-wrapper issue 395](https://github.com/free-audio/clap-wrapper/issues/395)
  reports that Logic calls AU `GetParameterInfo` from the audio thread.
  That is a threading constraint on the name getter, unverified here.
- **Bitwig.** Not installed. The 2019 report above is the only note, and it
  is seven years old.

What a Windows or macOS pass has to come back with, for each of FL Studio,
Live, Cubase, Logic, and Bitwig, and again for REAPER and Ardour on those
platforms:

- Does the plugin instantiate with 528 parameters, and does the host's own
  parameter browser still scroll and search?
- After a bind, does the parameter name change without reloading the
  session? Does an automation lane that was already open change, or only a
  lane created afterwards?
- Does a value written by the host survive the rename, a save, and a
  reload of the session? Does a gesture that is still down survive the
  rename?
- On Logic, how long does one rescan of 528 parameters block the UI, and
  does `auval` accept the wrapped AU?
- On Live, does the lane title after a session reload match the binding,
  given the rescan inside `setState` and the one after it?

## More Information

Accepted on 2026-12-01 with issue
[#7](https://gitlab.com/Nerpson/lethalis/-/issues/7). The same day, Nicolas
confirmed two points: unbound slots stay visible, and every name sent to a
host is ASCII, with no change to clap-wrapper. The editor keeps Unicode.

Still open, and not decided by the runs above: whether FL Studio's parameter
browser and Logic's AU parameter list can hold 528 parameters. Logic may
also stall on one rescan of that many ids. If either host cannot, shrink
the pool in a new ADR before a public build, so these ids are not yet frozen
in anyone's session.
