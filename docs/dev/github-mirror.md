<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# GitHub mirror setup

GitLab stays the repository. These steps create the public runner farm from
[ADR-0009](../adr/0009-ci-topology.md). Nothing in git can do them. Do them
in this order. The GitHub secret has to exist before the first mirror push,
because that push starts Actions, and the mirror token has to be allowed to
update `.github/workflows/` or GitHub rejects the push.

## 1. Create the GitHub repository

1. Open <https://github.com/new> while logged in as **Nerpson**.
2. Owner: **Nerpson**. Repository name: `lethalis`.
3. Visibility: **Public**.
4. Leave **Add a README**, **Add .gitignore** and **Choose a license**
   switched off. The mirror will push the GitLab history, and a generated
   README would diverge.
5. Create the repository.
6. Open <https://github.com/Nerpson/lethalis/settings>.
7. Under **Features**, clear **Wikis**, **Issues**, **Projects** and
   **Discussions**. This repository is not a second project. Pull requests
   have no checkbox; do not open any.
8. Open <https://github.com/Nerpson/lethalis/settings/actions>.
9. Under **Actions permissions**, select **Allow all actions and reusable
   workflows**. A new public repository usually already has this. If it is
   off, the first mirrored push stores the workflow files and then never
   runs them.

Do not protect the GitHub branches and do not add a ruleset. The mirror
token must be able to update every ref, including workflow files. Protection
stays on GitLab.

## 2. Create the token the mirror uses to push

1. Open <https://github.com/settings/personal-access-tokens/new>.
2. Token name: `lethalis-gitlab-mirror`. Resource owner: **Nerpson**.
3. Expiration: the maximum, one year. The form often offers 30 days. A
   30-day token makes the mirror fail next month. Note the date next to the
   GitLab token's expiry.
4. Repository access: **Only select repositories**, then `Nerpson/lethalis`.
5. Repository permissions:
   - **Contents: Read and write**. This pushes the rest of the tree.
   - **Workflows: Read and write**. This pushes `.github/workflows/*`.
     Without it GitHub rejects the whole push, and `develop` never appears.
     The files are already on GitLab `develop`, so the first **Update now**
     is the push that needs this.
   - Leave every other permission at **No access**. Do not grant
     **Actions** (that is run logs and secrets, not workflow files),
     Administration, Secrets, Pull requests, or Issues. Metadata is included
     automatically and stays read-only.
6. Generate the token and copy it. GitHub shows it once.

## 3. Create the token GitHub uses to talk back to GitLab

1. Open <https://gitlab.com/Nerpson/lethalis/-/settings/access_tokens>.
2. Token name: `github-ci-status`.
3. Expiry: one year. Project access tokens cannot be immortal. Note the date.
4. Role: **Developer**. Not Maintainer.
5. Scope: **api** only.
6. Create the token and copy the `glpat-` value. GitLab shows it once.

Developer can post the three commit statuses on any SHA, including commits
on `develop` and `main`. Developer cannot play a manual job on those
pipelines. GitLab allows that play only for a user who may merge or push to
the ref the pipeline runs for, and both branches allow Maintainers to merge
and nobody to push. The same is true of a protected `v*` tag: only
Maintainers may create it, so only they could play a manual job there.

The gate does not need that. A merge-request pipeline runs on
`refs/merge-requests/<id>/head`, not on `develop`. Developer can play
`github-gate` on that ref, and that is the pipeline "pipelines must succeed"
checks before a merge. Promoting this token to Maintainer would let the copy
stored on GitHub merge to the protected branches through the API. The role
stays Developer, and `.gitlab-ci.yml` does not put `github-gate` on
`develop`, `main`, or tags.

## 4. Store that token as a GitHub Actions secret

Do this before the mirror's first push. The push starts the workflow, and
the workflow fails the status step if `GITLAB_TOKEN` is missing.

1. Open <https://github.com/Nerpson/lethalis/settings/secrets/actions>.
2. **New repository secret**.
3. Name: `GITLAB_TOKEN`. The workflows read this exact name.
4. Value: the token from step 3.
5. Add the secret.

An empty repository can hold this secret. Do not also put the token in a
GitLab CI variable.

## 5. Push-mirror from GitLab

1. Open <https://gitlab.com/Nerpson/lethalis/-/settings/repository> and expand
   **Mirroring repositories**.
2. Git repository URL: `https://github.com/Nerpson/lethalis.git`.
3. Mirror direction: **Push**.
4. Authentication method: **Username and password**.
5. Username: `Nerpson`. Password: the token from step 2, not the GitLab token.
6. Leave **Only mirror protected branches** unchecked. Feature branches and
   `spike/*` have to reach GitHub, or merge requests and the manual spike
   workflow have nothing to build.
7. Leave **Keep divergent refs** unchecked, so GitLab is the only history.
8. Mirror the repository, then use **Update now** on the new row.

The update has to finish green. If GitHub answers that the token may not
create or update `.github/workflows/`, stop and add **Workflows: Read and
write** on the token from step 2. A rejected push does not leave a usable
`develop` behind.

Then open <https://github.com/Nerpson/lethalis/settings> and set **Default
branch** to `develop`. GitHub Actions only offers **Run workflow** from the
default branch. Pushes to `develop` already run `non-linux` from the file on
that commit, even before you change the default.

## 6. Turn the merge gate on, after one green run

1. Confirm a push has produced a green **non-linux** run at
   <https://github.com/Nerpson/lethalis/actions>, and that the GitLab commit
   shows `ci/windows-x64`, `ci/windows-arm64` and `ci/macos`.
2. Open <https://gitlab.com/Nerpson/lethalis/-/settings/ci_cd> and expand
   **Variables**.
3. Add a variable. Key: `GITHUB_MIRROR`. Value: `ready`.
4. Leave **Protect variable** off, or feature-branch pipelines cannot see it.
   Leave **Mask variable** off: `ready` is not a maskable value.
5. Leave **Expand variable reference** on.

The next merge-request pipeline then has a blocking manual job,
`github-gate`. GitHub plays it when the three jobs finish. The merge stays
unavailable until that job succeeds. Pipelines on `develop` and `main` do
not grow this job. Fork merge requests are not mirrored and do not see this
variable.

## What you can run once the default branch is `develop`

In the GitHub **Actions** tab, **spike-hosts**, **Run workflow**, from
`develop`. Leave the inputs at `spike/plugin-framework` and
`spike/gui-cables` unless you mean to point them elsewhere. It builds the
clack shell, wraps it, runs `auval` on macOS, opens the iced editor, and
uploads a screenshot from each runner. Those branches are not merged; the
workflow only checks them out.
