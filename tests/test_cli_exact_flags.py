"""The CLI takes whole flag names only (public #63 follow-up): before,
argparse read `--yes` as --yes-live and `--no-c` as --no-confirm, so a short
typed command could turn a new agent's checks off."""

from types import SimpleNamespace

import pytest

from freefall import cli
from freefall.cli import build_parser


@pytest.mark.parametrize(
    "argv",
    [
        ["run", "--text", "x", "--li"],
        ["run", "--text", "x", "--live", "--yes"],
        ["run", "--text", "x", "--no-c"],
        ["run", "--te", "x"],
        ["notes", "add", "Mail", "x", "--j"],
    ],
)
def test_a_flag_prefix_is_an_error(argv, capsys):
    with pytest.raises(SystemExit) as exc:
        build_parser().parse_args(argv)
    assert exc.value.code == 2
    assert "unrecognized arguments" in capsys.readouterr().err


def test_whole_flags_still_parse():
    args = build_parser().parse_args(["run", "--text", "x", "--live", "--yes-live", "--no-confirm"])
    assert args.live and args.yes_live and args.text == "x"


@pytest.mark.parametrize("yes_live", [False, True])
def test_windows_live_no_tap_is_allowed(monkeypatch, capsys, yes_live):
    monkeypatch.setattr(cli, "sys", SimpleNamespace(platform="win32", stderr=cli.sys.stderr))
    monkeypatch.setattr(cli, "load_config", lambda *_: cli.Config(provider="ollama:test"))
    prompts = []

    def confirm(prompt):
        prompts.append(prompt)
        return "live"

    async def run(args, cfg):
        assert args.no_tap and not cfg.dry_run
        return 0

    monkeypatch.setattr("freefall.safety.terminal.ask_line", confirm)
    monkeypatch.setattr(cli, "_run_async", run)
    argv = ["run", "--live", "--no-tap", "--text", "x"]
    assert cli.main(argv + (["--yes-live"] if yes_live else [])) == 0
    assert len(prompts) == (0 if yes_live else 1)
    captured = capsys.readouterr()
    assert "Esc x2 kill switch is disabled" in captured.err
    assert "Esc twice stops it" not in captured.out
