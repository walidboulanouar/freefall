"""The release preflight accepts only the tagged commit's successful main CI."""

import importlib.util
import io
import json
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

import pytest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("release_ci", ROOT / "scripts" / "ci" / "release_ci.py")
release_ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release_ci)

SHA = "a" * 40
REPO = "example/freefall"


def run(number=1, **fields):
    return {
        "run_number": number,
        "head_sha": SHA,
        "head_branch": "main",
        "event": "push",
        "status": "completed",
        "conclusion": "success",
        **fields,
    }


def respond(monkeypatch, *runs, total_count=None):
    def get(request, *, timeout):
        url = urlsplit(request.full_url)
        assert url.netloc == "api.github.com"
        assert url.path == f"/repos/{REPO}/actions/workflows/ci.yml/runs"
        assert parse_qs(url.query) == {"branch": ["main"], "event": ["push"], "head_sha": [SHA], "per_page": ["100"]}
        assert request.get_header("Authorization") is None
        assert timeout == 15
        payload = {"total_count": len(runs) if total_count is None else total_count, "workflow_runs": runs}
        return io.BytesIO(json.dumps(payload).encode())

    monkeypatch.setattr(release_ci, "urlopen", get)


def test_accepts_the_exact_successful_main_run(monkeypatch):
    respond(monkeypatch, run(2), run(1, conclusion="failure"))
    assert release_ci.main(REPO, SHA) == 0


@pytest.mark.parametrize(
    "state",
    [
        {"status": "queued", "conclusion": None},
        {"status": "in_progress", "conclusion": None},
        {"conclusion": "failure"},
        {"conclusion": "cancelled"},
        {"conclusion": "skipped"},
    ],
)
def test_an_older_success_cannot_hide_a_newer_non_success(monkeypatch, state):
    respond(monkeypatch, run(1), run(2, **state))
    assert release_ci.main(REPO, SHA) == 1


@pytest.mark.parametrize("fields", [{"head_sha": "b" * 40}, {"head_branch": "topic"}, {"event": "pull_request"}])
def test_other_successful_runs_do_not_count(monkeypatch, fields):
    respond(monkeypatch, run(**fields))
    assert release_ci.main(REPO, SHA) == 1


def test_missing_or_incomplete_results_fail_closed(monkeypatch):
    respond(monkeypatch)
    assert release_ci.main(REPO, SHA) == 1
    respond(monkeypatch, run(), total_count=2)
    assert release_ci.main(REPO, SHA) == 1


def test_an_api_failure_cannot_pass(monkeypatch):
    def unavailable(*_args, **_kwargs):
        raise TimeoutError("API timed out")

    monkeypatch.setattr(release_ci, "urlopen", unavailable)
    assert release_ci.main(REPO, SHA) == 1


def test_release_checks_ci_before_any_packaging_job():
    workflow = (ROOT / ".github" / "workflows" / "release.yml").read_text()
    version = workflow.split("\n  version:\n", 1)[1].split("\n  dmg:\n", 1)[0]
    assert 'python3 scripts/ci/release_ci.py "$(git rev-parse HEAD)"' in version
    for name in ("dmg", "appimage", "msi"):
        job = workflow.split(f"\n  {name}:\n", 1)[1].split("\n\n", 1)[0]
        assert "\n    needs: version\n" in job
