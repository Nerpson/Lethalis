<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# GitHub mirror setup

GitLab stays the repository. These steps create the public runner farm from
[ADR-0009](../adr/0009-ci-topology.md). Nothing in git can do them. Do them
in this order: the GitHub repository has to exist before a fine-grained
token can name it, and the token has to exist before the mirror can push.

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
8. After the first successful mirror (step 3), come back to **Settings >
   General > Default branch** and set it to `develop`. GitHub Actions only
   offers `workflow_dispatch` from the default branch, and the spike workflow
   has to be runnable.

Do not protect the GitHub branches. The mirror token must be able to update
every ref. Protection stays on GitLab.

## 2. Create the token the mirror uses to push

1. Open <https://github.com/settings/personal-access-tokens/new>.
2. Token name: `lethalis-gitlab-mirror`. Resource owner: **Nerpson**.
3. Repository access: **Only select repositories**, then `Nerpson/lethalis`.
4. Repository permissions: **Contents: Read and write**. Leave every other
   permission at **No access**. Metadata is included automatically.
5. Generate the token and copy it. GitHub shows it once.

A fine-grained token is enough. Do not grant Administration, Actions,
Secrets, Pull requests, or Issues. The mirror only pushes git objects.

## 3. Push-mirror from GitLab

1. Open <https://gitlab.com/Nerpson/lethalis/-/settings/repository> and expand
   **Mirroring repositories**.
2. Git repository URL: `https://github.com/Nerpson/lethalis.git`.
3. Mirror direction: **Push**.
4. Authentication method: **Username and password**.
5. Username: `Nerpson`. Password: the token from step 2.
6. Leave **Only mirror protected branches** unchecked. Feature branches and
   `spike/*` have to reach GitHub, or merge requests and the manual spike
   workflow have nothing to build.
7. Leave **Keep divergent refs** unchecked, so GitLab is the only history.
8. Mirror the repository, then use **Update now** on the new row.

The first update pushes `develop`, `main`, the feature branches and the spike
branches. Commit SHAs stay the same.

## 4. Create the token GitHub uses to talk back to GitLab

1. Open <https://gitlab.com/Nerpson/lethalis/-/settings/access_tokens>.
2. Token name: `github-ci-status`.
3. Expiry: one year. Project access tokens cannot be immortal; put the date
   somewhere you will see it, and rotate before it.
4. Role: **Developer**. That is enough to post commit statuses and to play
   `github-gate`. Do not use Maintainer.
5. Scope: **api** only. There is no narrower scope that can both set a commit
   status and play a job.
6. Create the token and copy the `glpat-` value. GitLab shows it once.

## 5. Store that token as a GitHub Actions secret

1. Open <https://github.com/Nerpson/lethalis/settings/secrets/actions>.
2. **New repository secret**.
3. Name: `GITLAB_TOKEN`. The workflows read this exact name.
4. Value: the token from step 4.
5. Add the secret.

Do not put this token in a GitLab CI variable. It lives only on GitHub.

## 6. Turn the merge gate on, after one green run

Ordinary GitLab pipelines do not wait, and they do not include `github-gate`,
until you opt in. That is why the scaffold merge request can be green before
any of the steps above.

1. Confirm a push has produced a green **non-linux** run at
   <https://github.com/Nerpson/lethalis/actions>, and that the GitLab commit
   shows `ci/windows-x64`, `ci/windows-arm64` and `ci/macos`.
2. Open <https://gitlab.com/Nerpson/lethalis/-/settings/ci_cd> and expand
   **Variables**.
3. Add a variable. Key: `GITHUB_MIRROR`. Value: `ready`.
4. Leave **Protect variable** off, or feature-branch pipelines cannot see it.
   Leave **Mask variable** off: `ready` is not a maskable value.
5. Leave **Expand variable reference** on.

The next pipeline then has a blocking manual job, `github-gate`. GitHub plays
it when the three jobs finish. The merge stays unavailable until that job
succeeds. Fork merge requests are not mirrored and do not see this variable.

## What you can run once the default branch is `develop`

In the GitHub **Actions** tab, run **spike-hosts**. Leave the inputs at
`spike/plugin-framework` and `spike/gui-cables` unless you mean to point them
elsewhere. It builds the clack shell, wraps it, runs `auval` on macOS, opens
the iced editor, and uploads a screenshot from each runner. Those branches
are not merged; the workflow only checks them out.
