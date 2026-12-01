#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Post one commit status to the GitLab project. GitHub Actions is the caller.
# The commit SHA is the same on both forges because the mirror pushes the
# GitLab objects unchanged.
#
# Usage: gitlab-status.sh <state> <name> <description>
#   state: pending, running, success, failed, or canceled
# Environment:
#   GITLAB_TOKEN    project access token (api scope)
#   GITLAB_SHA      commit to decorate (defaults to GITHUB_SHA)
#   GITLAB_PROJECT  URL-encoded path, default Nerpson%2Flethalis
#   GITHUB_RUN_URL  link shown on the status, optional

set -euo pipefail

state="${1:?state}"
name="${2:?name}"
description="${3:?description}"
sha="${GITLAB_SHA:-${GITHUB_SHA:-}}"
project="${GITLAB_PROJECT:-Nerpson%2Flethalis}"
target="${GITHUB_RUN_URL:-}"

if [[ -z "${GITLAB_TOKEN:-}" ]]; then
  echo "GITLAB_TOKEN is unset; not posting ${name}" >&2
  exit 1
fi
if [[ -z "$sha" ]]; then
  echo "GITLAB_SHA is unset; not posting ${name}" >&2
  exit 1
fi

curl --fail-with-body --silent --show-error --request POST \
  --header "PRIVATE-TOKEN: ${GITLAB_TOKEN}" \
  --form "state=${state}" \
  --form "name=${name}" \
  --form "description=${description}" \
  --form "target_url=${target}" \
  "https://gitlab.com/api/v4/projects/${project}/statuses/${sha}" \
  >/dev/null

echo "posted ${name}=${state} on ${sha}"
