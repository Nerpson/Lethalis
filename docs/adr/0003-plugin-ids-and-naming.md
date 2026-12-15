---
status: accepted
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Name the instrument Lethalis and freeze its host identifiers

## Context and Problem Statement

A host stores the CLAP id, the VST3 class ids and the Audio Unit codes in the
user's session. Changing any of them after a public build orphans those
sessions. The same strings become bundle ids and on-disk folders, which are
almost as sticky.

The product cannot be called Lethal. [Lethal Audio](https://www.lethalaudio.com/)
already sells a synthesizer plugin under that name (VST3, Audio Unit and AAX).
A second instrument with the same name would be confused with it, and the
identifiers would be frozen to a name we would then have to abandon.

Which name, and which identifiers, do we freeze?

## Decision Drivers

- The name in a host list must not be the name of the existing commercial synth.
- The identifiers must be chosen once and then left alone.
- An Audio Unit manufacturer code is four characters and must contain an
  uppercase letter, because an all-lowercase code is Apple's.
- A VST3 class id is 16 bytes. Two machines must not derive two different
  values from the same sentence, and a later toolchain must not be able to
  reprint the bytes.
- Install and user-data folders have to be findable under the vendor.

## Considered Options

- Keep the name Lethal, with ids under `com.nerpson.lethal`.
- Ship it as "Nerpson Lethal", so the vendor qualifies the colliding name.
- Rename to Lethalis and derive the ids from that name.
- For the VST3 bytes: a random UUIDv4 stored in the repo, a UUIDv5 of the
  CLAP id stored in the repo, or a hash recomputed at build time.

## Decision Outcome

Chosen option: "Rename to Lethalis", because it keeps the sound of the
original name without using the name Lethal Audio already uses. "Nerpson
Lethal" would still be the same word in search results and in conversation.

The VST3 bytes are UUIDv5, generated once on 2026-12-01 and stored. UUIDv5
of a documented name is reproducible, and storing the bytes means the
identifier does not depend on whoever next runs the hash.

| | |
| --- | --- |
| Product | `Lethalis` |
| Vendor | `Nerpson` |
| CLAP id | `com.nerpson.lethalis` |
| CLAP features | `instrument`, `synthesizer`, `stereo` |
| Bundle ids | `com.nerpson.lethalis.clap`, `.vst3`, `.component`, `.app` |
| Bundle file names | `Lethalis.clap`, `Lethalis.vst3`, `Lethalis.component`, `Lethalis.app` |
| Audio Unit type | `aumu` (instrument) |
| Audio Unit manufacturer | `Nrpn` |
| Audio Unit subtype | `Lths` |
| Windows install | `%PROGRAMFILES%\Nerpson\Lethalis` |
| Windows data | `%APPDATA%\Nerpson\Lethalis` |
| macOS data | `~/Library/Application Support/Nerpson/Lethalis` |
| Linux data | `$XDG_DATA_HOME/nerpson/lethalis` |

The VST3 subcategory string is `Instrument|Synth`.

Linux is lowercase because that is the XDG convention. When `XDG_DATA_HOME`
is unset or empty, the directory is `$HOME/.local/share/nerpson/lethalis`.
Windows and macOS use the display capitalisation.

### VST3 class ids

Namespace: the RFC 4122 DNS namespace
`6ba7b810-9dad-11d1-80b4-00c04fd430c8`. The names are reverse-DNS, so the DNS
namespace is the one the RFC defines for them. Version 5 means SHA-1. That
is the identifier algorithm, not a security hash, and it is not to be
replaced with another hash.

| Class | Name | Canonical UUID |
| --- | --- | --- |
| Processor | `com.nerpson.lethalis.vst3` | `036502a5-756f-593c-bbbd-73556a1f4a88` |
| Edit controller | `com.nerpson.lethalis.vst3.controller` | `89b1984d-121d-5df7-b935-ba433439f14e` |

VST3 gives the processor and the edit controller separate classes, so they
get separate ids even when one binary implements both.

clap-wrapper 0.18.0 does not register those two classes. `ClapAsVst3`
derives from `Steinberg::Vst::SingleComponentEffect`, and the factory
registers one class per CLAP plugin, category `kVstAudioEffectClass`, with
one `TUID`. The build sets that id with `CLAP_VST3_TUID_STRING`. When that
string is absent, the id is `componentId` from the factory extension
`clap.plugin-factory-info-as-vst3`. The class Lethalis announces is the
processor id `036502a5-756f-593c-bbbd-73556a1f4a88`. The edit controller id
`89b1984d-121d-5df7-b935-ba433439f14e` stays reserved in `identity.rs` and
is not registered. On the VST3 SDK the wrapper fetches (`v3.8.0_build_66`),
`SingleComponentEffect::getControllerClassId` returns `kNotImplemented` and
writes no second id. Neither stored value changes. Checked against
clap-wrapper tag `v0.18.0`.

The in-memory `TUID` is the UUID in Windows GUID byte order: the first three
fields little-endian, the last eight bytes unchanged. Stored next to the
canonical UUID in `crates/lethalis-plugin/src/identity.rs`.

### Consequences

- Good, because a host list shows Lethalis by Nerpson, not a second Lethal.
- Good, because the bytes are in the repo and a test recomputes them.
- Good, because the host is given one class id, the processor id, which is
  the one id clap-wrapper 0.18.0 can announce. The edit controller id stays
  reserved beside it.
- Bad, because a trademark search could still reject the name. That has to
  happen before the first public build. After that build, these ids do not
  change. A rejection before then is a new ADR that supersedes this one.
- Bad, because the Audio Unit codes have not been checked against a Mac's
  Audio Unit cache. A collision found before the first public build is also
  a superseding ADR. The codes are otherwise final: type `aumu`,
  manufacturer `Nrpn`, subtype `Lths`. The subtype `Lthl` belonged to the
  retired name and is not used.

Crate names follow the product: `lethalis-*`. The repository is
`gitlab.com/Nerpson/lethalis`. Those are not host identifiers. Renaming a
crate before a release does not orphan a session. Renaming a host id does.

### Confirmation

`crates/lethalis-plugin/src/identity.rs` is the only copy of the values.
`identity::tests::vst3_class_ids_match_uuid_v5` rebuilds both UUIDs and both
`TUID`s and compares them to the stored constants. The other tests in that
module lock the CLAP id, the Audio Unit codes and the directories to the
literals in this ADR.

## Pros and Cons of the Options

### Keep the name Lethal

- Good, because the original plan already used it.
- Bad, because Lethal Audio has sold a synth under that name for years.
  Freezing `com.nerpson.lethal` would weld the project to the collision.

### Call it Nerpson Lethal

- Good, because the vendor is already unique.
- Bad, because the product name in the list is still Lethal, which is the
  word people search for and the word the other product owns in this category.

### Rename to Lethalis

- Good, because the spoken name stays close and the written name does not
  match the existing product.
- Good, because `Lths` is a legal Audio Unit subtype and `com.nerpson.lethalis`
  is a legal CLAP id.
- Bad, because the name is new and has to be learned. That is cheaper than
  a rename after the ids have shipped.

### Random UUIDv4, stored

- Good, because it cannot collide with a derived id from another project.
- Bad, because nothing in the decision explains the bytes. A lost note
  cannot be reconstructed.

### UUIDv5, generated once and stored

- Good, because the inputs are written down and the output is checked in.
- Good, because the test fails if either the stored bytes or the inputs move.
- Bad, because SHA-1 looks like a security choice. It is not. It is the
  algorithm RFC 4122 requires for version 5.

### Recompute the id at build time

- Good, because there is no constant to keep in sync.
- Bad, because a one-character edit of the input, or a different UUID
  library, silently ships a new class id and breaks existing sessions.

## More Information

Accepted on 2026-12-01 with the repository scaffold, issue
[#1](https://gitlab.com/Nerpson/lethalis/-/issues/1).

The ids are final for implementation from this commit. They may be
superseded only by a later ADR, and only before the first public build.
After that build they stay.

On 2026-12-15 the VST3 section notes that clap-wrapper 0.18.0 announces
only the processor id. Issue
[#25](https://gitlab.com/Nerpson/lethalis/-/issues/25). The ids are
unchanged.
