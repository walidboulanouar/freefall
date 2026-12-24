#!/usr/bin/env python3
"""Post the staged solution replies to walidboulanouar/freefall's issues.

Usage:
    .venv/bin/python scripts/post_upstream.py            # every staged target
    .venv/bin/python scripts/post_upstream.py 2630 2684  # just these issues

Bodies live in `.work/posted_bodies/<n>.md` (one per issue, extracted from
`solutions/ISSUE-<n>.md`'s Response draft, with a Verdict/Summary fallback).
The script is idempotent: an issue that already has an avinashzz comment is
skipped, every post is confirmed through the API (never the log alone), and a
write failure (403) stops the run so a broken token does not half-post.
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import time

REPO = "walidboulanouar/freefall"
AUTHOR = "avinashzz"
ROOT = pathlib.Path(__file__).resolve().parents[1]
BODIES = ROOT / ".work" / "posted_bodies"
TARGETS = ROOT / ".work" / "post_targets.json"


def api(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["gh", "api", *args], capture_output=True, text=True)


def posted(n: int) -> bool:
    """True when the API already shows an avinashzz comment on the issue."""
    r = api(f"repos/{REPO}/issues/{n}/comments", "--jq", f'[.[] | select(.user.login=="{AUTHOR}")] | length')
    return r.returncode == 0 and r.stdout.strip().isdigit() and int(r.stdout.strip()) > 0


def post(n: int, body_file: pathlib.Path) -> str:
    """Post once, retry once on failure. Returns 'posted', 'blocked' or an error."""
    for attempt in (1, 2):
        r = api(f"repos/{REPO}/issues/{n}/comments", "-F", f"body=@{body_file}")
        if r.returncode == 0:
            # Confirm through the API, not the log.
            time.sleep(0.4)
            return "posted" if posted(n) else "unverified"
        err = (r.stderr or r.stdout).strip()
        if "not accessible" in err or "403" in err:
            if attempt == 1:
                time.sleep(2)
                continue
            return f"blocked: {err.splitlines()[0][:120]}"
        if attempt == 1:
            time.sleep(1)
            continue
        return f"error: {err.splitlines()[0][:120]}" if err else "error"
    return "error"


def main(argv: list[str]) -> int:
    if argv:
        targets = [int(a) for a in argv]
    else:
        targets = json.loads(TARGETS.read_text(encoding="utf-8"))
    done = skipped = failed = 0
    for n in targets:
        body = BODIES / f"{n}.md"
        if not body.is_file():
            print(f"#{n}: no staged body", flush=True)
            failed += 1
            continue
        if posted(n):
            skipped += 1
            continue
        result = post(n, body)
        if result == "posted":
            done += 1
            print(f"#{n}: posted", flush=True)
        elif result.startswith("blocked"):
            print(f"#{n}: {result}", flush=True)
            print("STOP: the token cannot write upstream - reconnect GitHub and rerun.", flush=True)
            return 2
        else:
            failed += 1
            print(f"#{n}: {result}", flush=True)
    print(f"done={done} skipped={skipped} failed={failed} of {len(targets)}", flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
