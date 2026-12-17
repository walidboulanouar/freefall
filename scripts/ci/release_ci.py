"""Require a successful public CI run for the commit a release will build."""

from __future__ import annotations

import json
import os
import sys
from urllib.parse import urlencode
from urllib.request import Request, urlopen


def verify(repo: str, sha: str) -> None:
    query = urlencode({"branch": "main", "event": "push", "head_sha": sha, "per_page": 100})
    request = Request(
        f"https://api.github.com/repos/{repo}/actions/workflows/ci.yml/runs?{query}",
        headers={"Accept": "application/vnd.github+json"},
    )
    # This is public workflow metadata. The release job needs no Actions token permission.
    with urlopen(request, timeout=15) as response:
        data = json.load(response)
    runs = data["workflow_runs"]
    if data["total_count"] != len(runs):
        raise ValueError("GitHub returned an incomplete list of CI runs")
    matching = (run for run in runs if (run["head_sha"], run["head_branch"], run["event"]) == (sha, "main", "push"))
    latest = max(matching, key=lambda run: run["run_number"], default=None)
    if latest is None:
        raise ValueError("No CI push run on main for the tagged commit")
    if latest["status"] != "completed" or latest["conclusion"] != "success":
        state = latest["conclusion"] if latest["status"] == "completed" else latest["status"]
        raise ValueError(f"CI run #{latest['run_number']} for the tagged commit is {state}")


def main(repo: str, sha: str) -> int:
    try:
        verify(repo, sha)
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Release CI check failed for {sha}: {error}", file=sys.stderr)
        return 1
    print(f"CI passed on main for {sha}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(os.environ["GITHUB_REPOSITORY"], sys.argv[1]))
