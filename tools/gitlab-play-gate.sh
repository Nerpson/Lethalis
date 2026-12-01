#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Play the blocking `github-gate` job on the GitLab pipeline for this commit,
# handing it the three non-Linux results. The job exists only on a
# merge-request pipeline, and only when GITHUB_MIRROR is `ready`. A missing
# job is not an error: develop, main, and tags have no gate, and the commit
# statuses are still posted.
#
# Environment: GITLAB_TOKEN, GITLAB_SHA (or GITHUB_SHA), GITLAB_PROJECT,
#   GITHUB_WINDOWS_X64, GITHUB_WINDOWS_ARM64, GITHUB_MACOS, GITHUB_RUN_URL.

set -euo pipefail

sha="${GITLAB_SHA:-${GITHUB_SHA:-}}"
project="${GITLAB_PROJECT:-Nerpson%2Flethalis}"
token="${GITLAB_TOKEN:-}"

if [[ -z "$token" || -z "$sha" ]]; then
  echo "GITLAB_TOKEN or the commit SHA is unset; not playing github-gate" >&2
  exit 1
fi

export GITLAB_TOKEN="$token"
export GITLAB_PROJECT="$project"

api() {
  curl --fail-with-body --silent --show-error \
    --header "PRIVATE-TOKEN: ${token}" \
    "$@"
}

find_manual_gate() {
  PIPELINES="$1" python3 - <<'PY'
import json
import os
import urllib.request

token = os.environ["GITLAB_TOKEN"]
project = os.environ.get("GITLAB_PROJECT", "Nerpson%2Flethalis")
pipelines = json.loads(os.environ["PIPELINES"])
if not isinstance(pipelines, list):
    raise SystemExit(0)
for pipeline in pipelines:
    url = (
        "https://gitlab.com/api/v4/projects/"
        f"{project}/pipelines/{pipeline['id']}/jobs?per_page=100"
    )
    request = urllib.request.Request(url, headers={"PRIVATE-TOKEN": token})
    with urllib.request.urlopen(request) as response:
        jobs = json.load(response)
    for job in jobs:
        if job.get("name") == "github-gate" and job.get("status") == "manual":
            print(job["id"])
            raise SystemExit(0)
PY
}

play_body=$(python3 - <<'PY'
import json
import os

keys = ("GITHUB_WINDOWS_X64", "GITHUB_WINDOWS_ARM64", "GITHUB_MACOS", "GITHUB_RUN_URL")
print(json.dumps({
    "job_variables_attributes": [
        {"key": key, "value": os.environ.get(key, "")} for key in keys
    ]
}))
PY
)

for _ in $(seq 1 40); do
  pipelines=$(api "https://gitlab.com/api/v4/projects/${project}/pipelines?sha=${sha}&per_page=20&order_by=id&sort=desc")
  job_id=$(find_manual_gate "$pipelines")
  if [[ -n "$job_id" ]]; then
    api --request POST \
      --header "Content-Type: application/json" \
      --data "$play_body" \
      "https://gitlab.com/api/v4/projects/${project}/jobs/${job_id}/play" \
      >/dev/null
    echo "played github-gate job ${job_id}"
    exit 0
  fi
  echo "github-gate is not waiting yet; retrying"
  sleep 15
done

echo "no manual github-gate job for ${sha} (GITHUB_MIRROR is probably not ready)"
exit 0
