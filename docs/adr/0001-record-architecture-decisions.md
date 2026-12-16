---
status: accepted
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Record architecture decisions in MADR files

## Context and Problem Statement

Lethalis will make decisions that are expensive to reverse: the plugin
identifiers, the format framework, how a patch is swapped onto the audio
thread. A merge request shows the code. It does not, six months later, show
why that code was chosen, or what was rejected. Where do those decisions live?

## Decision Drivers

- A decision has to be readable next to the code it constrains.
- The reason has to survive the conversation that produced it.
- The format should be one other people already know.
- Several decisions will be written at the same time, so the numbering has
  to be agreed before the files exist.

## Considered Options

- MADR files in `docs/adr/`.
- A wiki page per decision.
- No record beyond the merge request.

## Decision Outcome

Chosen option: "MADR files in `docs/adr/`", because the decision is versioned
with the code, the format is [MADR 4.0](https://adr.github.io/madr/), and a
wiki is a second place for the same fact to go stale.

One decision per file, named `NNNN-short-title.md`. Copy
[template.md](template.md). Status is `proposed`, `accepted`, `deprecated`,
or `superseded by ADR-NNNN`. The merge request that accepts a decision links
the file and sets the status to `accepted`.

An accepted ADR is not edited to say something else. A later decision
supersedes it and says so in its own file. Spelling and broken links may be
fixed in place.

These numbers are reserved so parallel work does not collide. This ADR does
not accept the other decisions. On `develop` are 0001, 0003,
[0005](0005-gui.md), [0006](0006-thread-messaging.md),
[0007](0007-simd.md), [0008](0008-host-slot-pool.md) and
[0009](0009-ci-topology.md). 0002 and 0004 are not in the tree yet.

| ADR | Topic | In the tree |
| --- | --- | --- |
| 0001 | Record architecture decisions. | this file |
| 0002 | Plugin framework. | not yet |
| 0003 | Plugin identifiers and the product name. | [0003-plugin-ids-and-naming.md](0003-plugin-ids-and-naming.md) |
| 0004 | Windows ARM64 packaging. | not yet |
| 0005 | Editor toolkit and embedding. | [0005-gui.md](0005-gui.md), on `develop` |
| 0006 | Messaging between the audio thread, the control thread and the editor. | [0006-thread-messaging.md](0006-thread-messaging.md), on `develop` |
| 0007 | SIMD library. | [0007-simd.md](0007-simd.md), on `develop` |
| 0008 | Host parameter slots. | [0008-host-slot-pool.md](0008-host-slot-pool.md) |
| 0009 | CI topology. | [0009-ci-topology.md](0009-ci-topology.md) |
| 0010 | Embedded editor and the host UI thread. | [0010-editor-host-pump.md](0010-editor-host-pump.md) |

The next decision after those takes 0011.

### Consequences

- Good, because the reason sits in the same review as the code.
- Good, because a spike branch can be thrown away and the ADR is what remains.
- Bad, because an ADR that nobody supersedes becomes a lie. The status line
  is the reminder, and review has to check it.

### Confirmation

`docs/adr/` contains this file, `template.md`, and the ADRs listed above.
A new decision uses the template and does not add an SPDX header.
`REUSE.toml` covers `docs/adr/*.md`, which is what `reuse lint` checks.

## Pros and Cons of the Options

### MADR files in `docs/adr/`

- Good, because git history is the history of the decision.
- Good, because MADR is a known outline: context, options, outcome.
- Bad, because a careless edit can make an old file describe a new decision.
  Superseding, instead of rewriting, is the rule that prevents it.

### A wiki page per decision

- Good, because it is easy to comment on.
- Bad, because the wiki and the code diverge, and a wiki is not what a
  fresh clone contains.

### No record beyond the merge request

- Good, because there is nothing to maintain.
- Bad, because the merge request explains the patch, not the constraint on
  the next ten patches.

## More Information

Accepted on 2026-12-01 with the repository scaffold, issue
[#1](https://gitlab.com/Nerpson/lethalis/-/issues/1).
