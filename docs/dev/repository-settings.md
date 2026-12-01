<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# Repository settings

These are GitLab project settings. They are not in git, and a project access
token cannot change them. Set them in the UI as the owner, before anyone else
pushes to `main` or `develop`.

The project is <https://gitlab.com/Nerpson/lethalis>. The default branch is
already `develop`.

## 1. Protected branches

<https://gitlab.com/Nerpson/lethalis/-/settings/repository>

Open **Protected branches**. On current GitLab the same controls are under
**Branch rules**.

Add `main`, then add `develop`, each with:

- Allowed to merge: **Maintainers**
- Allowed to push and merge: **No one**
- Allowed to force push: off

Do not enable **Require approval from code owners** unless the project is on
Premium. On Free that control is not there. [`CODEOWNERS`](../../CODEOWNERS)
already names `@Nerpson`, so the rule is waiting for the day the control exists.

Nobody, including the owner, pushes commits straight onto `main` or `develop`.
Changes arrive as a merge request.

When merging, follow the branch rules GitLab Free cannot enforce for you:

- `main` accepts only `release/*` and `hotfix/*`.
- `develop` accepts `feature/*`, and the merge back from `release/*` and `hotfix/*`.
- A `spike/*` branch is never merged. Its result is an ADR.

## 2. Protected tags

On the same page, **Protected tags**:

- Tag: `v*`
- Allowed to create: **Maintainers**

Release tags are cut from `main`. Do not require signed commits. The
contribution check is the `Signed-off-by` trailer, and a signature requirement
would block a contributor who signs off and does not sign. Sign the release
tags yourself.

## 3. Default branch

**Settings > Repository**, default branch:

- `develop`

Leave it there. `main` is released code only.

## 4. Merge method

<https://gitlab.com/Nerpson/lethalis/-/settings/merge_requests>

A project has one merge method. Feature work should squash into `develop`.
A release or hotfix merge into `main` has to stay a merge commit, because
that branch also merges back.

- Merge method: **Merge commit**
- Squash commits when merging: **Encourage**
- **Enable "Delete source branch" option by default**: on

Encourage pre-selects squash and still lets a release merge turn it off.
Do not choose **Require** (a release could not keep its merge commit) and do
not choose **Fast-forward** (there would be no merge commit at all).

The merge request template is
[`.gitlab/merge_request_templates/Default.md`](../../.gitlab/merge_request_templates/Default.md).
The name `Default` is what GitLab offers as the default template. If a new
merge request opens with an empty description, pick **Default** in the
template list. If this page has a default-template field, set it to `Default`.

Issue templates in `.gitlab/issue_templates/` appear in the issue template
list (Bug, Feature, ADR, Host compatibility). No setting is required for them.

## 5. Pipelines must succeed

On the same merge-request page, **Merge checks**:

- **Pipelines must succeed**: on
- **Skipped pipelines are considered successful**: off
- **All threads must be resolved**: on

The pipeline is the single `check` job in [`.gitlab-ci.yml`](../../.gitlab-ci.yml):
formatting, Clippy, tests, cargo-deny and REUSE, plus the commit-message and
DCO check on a merge request. "Pipelines must succeed" means that job is
green. A skipped pipeline must not count as green, or a merge request with no
real run could be merged.

GitLab Free cannot require an approving reviewer. The template checklist is
the review. Require an approval when a second maintainer joins and the
project's plan can express it.

## 6. Cancel redundant pipelines

<https://gitlab.com/Nerpson/lethalis/-/settings/ci_cd>

**General pipelines**:

- **Auto-cancel redundant pipelines**: on

The job is `interruptible`, which is the flag this setting cancels. A newer
push on an open merge request then stops the older run. The project has 400
compute minutes a month; a cancelled run spends only the minutes it already
used.

## 7. Pipelines from forks

Leave the default. A pipeline for a merge request from a fork does not start
until a maintainer presses **Run pipeline** on it. Code from a fork should
not run on its own.

## 8. Not in this scaffold

- No signing secrets. When signing starts, those variables are masked,
  protected, and limited to a protected `release` environment. Do not add
  them to ordinary pipelines.
- The GitHub mirror is not created by these settings. The clicks and the
  token scopes are in [github-mirror.md](github-mirror.md). The
  `GITHUB_MIRROR=ready` gate is a merge-request job only. Pipelines on
  protected `develop` and `main` stay the Linux job, because a Developer
  token cannot play a manual job there.
- Labels (`type::*`, `area::*`, `priority::*`, `phase::*`) and phase
  milestones are optional. Nothing in the pipeline reads them yet.

## After the settings are saved

A push to `feature/*` does not move `develop`. Opening a merge request runs
one Linux pipeline. The merge stays blocked until that pipeline is green and
the discussions are resolved. Squash is pre-selected. Merging deletes the
source branch.
