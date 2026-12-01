---
status: accepted
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Run Linux on GitLab and the other three targets on a GitHub mirror

## Context and Problem Statement

Lethalis has to be built and tested on Linux x64, Windows x64, Windows ARM64
and macOS (Apple Silicon and Intel, one universal binary). Audio Unit
validation only exists on macOS. GitLab Free, which is where the project
lives, gives 400 compute minutes a month and no hosted macOS runner. It also
has no hosted Windows ARM64 runner. A merge request that spends those minutes
on Windows startup or on waiting cannot be the design.

Where does each target run, and how does a merge request on GitLab refuse to
merge when Windows or macOS failed?

## Decision Drivers

- Stay inside 400 GitLab minutes. Linux checks are the only ones that need
  those minutes.
- Windows x64, Windows ARM64 and macOS, including AUv2 and `auval`, have to
  run on every push, not on a machine Nicolas keeps switched on.
- The public repository makes GitHub-hosted runners free. A private mirror
  would bill them.
- GitLab remains the place for code, merge requests, issues and releases.
  GitHub is a runner farm. Issues and pull requests stay off.
- The result has to show on the GitLab commit, and a merge request has to be
  able to wait for it.
- The two spike branches that still need a Windows and macOS run
  (`spike/plugin-framework`, `spike/gui-cables`) must be launchable without
  merging them.

## Considered Options

- GitLab-hosted runners for every target.
- Self-hosted runners on Nicolas's machines for the targets GitLab cannot host.
- A push mirror to a public `github.com/Nerpson/lethalis`, with GitHub Actions
  for the three non-Linux targets and the status posted back to the GitLab commit.

## Decision Outcome

Chosen option: "a push mirror to a public GitHub repository", because it is
the only option that covers Windows ARM64 and macOS inside the Free-tier
minute budget. Nicolas has no Windows ARM machine, so a self-hosted runner
cannot take that target. GitLab-hosted macOS is not on the Free plan, and
GitLab has no hosted Windows ARM64 runner.

| Target | Runner | What it does now |
| --- | --- | --- |
| Linux x64 | GitLab `saas-linux-small-amd64` | `tools/ci-linux.sh`: fmt, Clippy, tests, cargo-deny, REUSE. One job. |
| Windows x64 | GitHub `windows-2025` | `tools/ci-non-linux.sh`: Clippy and tests. |
| Windows ARM64 | GitHub `windows-11-arm` | The same script, native ARM64. |
| macOS universal | GitHub `macos-15` | Tests on `aarch64-apple-darwin` and on `x86_64-apple-darwin` (Rosetta). `MACOSX_DEPLOYMENT_TARGET=12.0`. `auval -v aumu Lths Nrpn` when `target/**/Lethalis.component` exists. |

The mirror pushes every branch and tag. Commit SHAs are unchanged, so a
status posted to that SHA appears on the GitLab commit and on the merge
request. Each GitHub job posts `ci/windows-x64`, `ci/windows-arm64` or
`ci/macos`. The `report` job then plays GitLab's `github-gate` job and passes
those three results in.

`github-gate` is a blocking manual job, and only on a merge-request pipeline,
and only when the project variable `GITHUB_MIRROR` is `ready`. A merge-request
pipeline runs on `refs/merge-requests/<id>/head`, which is not `develop` or
`main`. Playing a manual job is allowed for someone who can update that ref.
A Developer can. The same play on a pipeline whose ref is protected `develop`,
`main`, or a protected tag is not: GitLab requires permission to merge or
push to that ref, and those refs allow Maintainers only.

The token therefore stays Developer. Raising it to Maintainer would let the
copy stored on GitHub merge to the protected branches through the API. The
merge decision is the merge-request pipeline, so that is the only place the
gate is needed. Pipelines on `develop`, `main`, and tags stay the Linux job
plus the commit statuses. They do not sit blocked waiting for a play that
the token cannot make.

Until `GITHUB_MIRROR` is `ready`, every GitLab pipeline is the one Linux job
and can go green before the mirror exists. After it is set, a merge-request
pipeline stays manual until GitHub plays the gate, and "pipelines must
succeed" will not merge a failed or unfinished matrix. Playing the gate by
hand, without the three `success` values, fails the job.

A second workflow, `spike-hosts`, is `workflow_dispatch` only. It checks out
`spike/plugin-framework` and builds the clack plugin, runs its tests and the
headless probe, then builds clap-wrapper 0.18.0 (VST3, standalone, and on
macOS AUv2). `auval` uses clap-wrapper's default codes `aumu` / `gWrp` /
`clAd`, not the product codes. It also checks out `spike/gui-cables`, runs
the widget tests, opens `lethalis-gui-spike`, and uploads a screenshot from
`windows-2025`, `windows-11-arm` and `macos-15`. That is the Windows and
macOS evidence ADR-0002 and ADR-0005 are waiting on. The spikes are not merged.

The clicks that create the GitHub repository, the mirror, and the two tokens
are in [the setup guide](../dev/github-mirror.md). They cannot be done from
this repository.

### Consequences

- Good, because a Linux merge request costs one small runner, and the other
  three targets are free while both repositories stay public.
- Good, because the gate does not burn GitLab minutes waiting. GitHub waits,
  then plays the job.
- Bad, because the mirror, the GitHub secret and `GITHUB_MIRROR=ready` are
  manual, and a merge request cannot see Windows or macOS until they exist.
- Bad, because a pipeline that has already landed on `develop` or `main` is
  not held by the gate. The hold is the merge request. A Developer token
  cannot play a manual job on those protected refs, and the token is not a
  Maintainer.
- Bad, because a pipeline from a fork is not mirrored. Forks do not get the
  three runners until the commits are in this project.
- Bad, because `auval` and the product bundle are skipped on ordinary pushes
  until `lethalis-plugin` actually emits `Lethalis.component`. The spike
  workflow is what runs `auval` before that.

### Confirmation

`tools/ci-linux.sh` rejects a gate result that is not three successes, and
accepts the three-success case. `tools/ci-macos-au.sh` exits 0 when the
product bundle is absent, which is this tree today.

Not confirmed until the setup guide has been followed: a mirrored push
starting the three GitHub jobs, the three statuses on the GitLab commit, the
gate moving from manual to success or failed, `auval` on the spike AUv2, and
a screenshot from each GUI runner. `workflow_dispatch` itself is only offered
once the workflow file is on the GitHub default branch, which should be
`develop`.

## Pros and Cons of the Options

### GitLab-hosted runners for every target

- Good, because there is one CI system.
- Bad, because Free has no macOS runner and no Windows ARM64 runner, and a
  Windows x64 VM's startup is a poor use of the 400 minutes.

### Self-hosted runners

- Good, because they do not spend hosted minutes.
- Bad, because there is no Windows ARM machine to host, and a laptop runner
  is not there for every merge request.

### Public GitHub push mirror

- Good, because `windows-2025`, `windows-11-arm` and `macos-15` exist and are
  free for a public repository.
- Good, because GitLab keeps the merge requests. GitHub does not become a
  second project.
- Bad, because two tokens have to be created by hand, and the gate stays off
  until `GITHUB_MIRROR=ready`.

## More Information

Accepted on 2026-12-01 with issue
[#8](https://gitlab.com/Nerpson/lethalis/-/issues/8).
Setup: [docs/dev/github-mirror.md](../dev/github-mirror.md).
Workflows: `.github/workflows/non-linux.yml`, `.github/workflows/spike-hosts.yml`.
