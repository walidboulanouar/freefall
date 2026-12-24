"""Generate the 66 solution docs for the newest sweep batch (.work/new66)."""
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOL = ROOT / "solutions"
BODIES = ROOT / ".work" / "new66"

# ---------------------------------------------------------------- fixes
# n: (verdict, fix_markdown, test_markdown, response_draft)
FIXES = {
    2590: (
        "`cli.interpreter_line` knew only the Mac app (`brain/python` next to\n"
        "`brain/manifest.json`) and the AppImage, so the Windows MSI layout\n"
        "(`INSTALLDIR\\brain\\python` next to `freefall-brain.cmd` /\n"
        "`bin\\freefall-windows.exe`, no manifest) fell through to \"not bundled\".",
        "`src/freefall/cli.py`, `interpreter_line`: a second bundled branch for\n"
        "the MSI markers:\n\n"
        "```python\n"
        "elif p.name == \"python\" and p.parent.name == \"brain\" and (\n"
        "    (p.parent.parent / \"freefall-brain.cmd\").exists()\n"
        "    or (p.parent.parent / \"bin\" / \"freefall-windows.exe\").exists()\n"
        "):\n"
        "    origin = \"bundled in Freefall\"\n"
        "```\n\n"
        "The manifest check still identifies the Mac app, and a plain venv\n"
        "named `brain/python` without either marker still says \"not bundled\".",
        "`tests/test_doctor_local_servers.py`:\n"
        "`test_interpreter_line_names_the_windows_msi_layout` builds the MSI\n"
        "tree in `tmp_path` and checks both the bundled and the plain-Python\n"
        "lines.",
        "Fixed: `interpreter_line` now recognises the MSI layout\n"
        "(`brain/python` next to `freefall-brain.cmd` or `bin/freewindows.exe`)\n"
        "and reports \"bundled in Freefall\" instead of \"not bundled\"; a plain\n"
        "Python still reports itself as such. Covered by\n"
        "`test_interpreter_line_names_the_windows_msi_layout`.",
    ),
    2630: (
        "`Bridge.call` closed the local session on *any* successful app\n"
        "response — including an empty `freefall_tasks` list — and\n"
        "`Session.close` stops the active job, so listing tasks over MCP\n"
        "cancelled a running local dry run and its caller never saw an\n"
        "outcome (`unknown task` after disconnect).",
        "`src/freefall/mcp/__init__.py`, `Bridge.call`: the local session is\n"
        "released only when it is not busy:\n\n"
        "```python\n"
        "if \"value\" in response:\n"
        "    if self.local is None or not self.local.turn_busy():\n"
        "        await self.close()\n"
        "    return response[\"value\"]\n"
        "```\n\n"
        "A local job started over MCP (`freefall_run_task`) runs to completion\n"
        "while the app answers new calls; an idle local session is still\n"
        "released exactly as before.",
        "`tests/test_mcp_query_deadline.py`:\n"
        "`test_a_local_run_survives_an_app_answer` answers the control socket\n"
        "while a busy local session is attached and asserts it is not closed,\n"
        "and that an idle one is. The MCP suite (26 tests) passes.",
        "Fixed: listing tasks through the app no longer stops a running local\n"
        "dry run — `Bridge.call` keeps a busy local session alive (the job\n"
        "runs to completion and its outcome stays readable after the app\n"
        "disconnects) and only releases an idle one. Test:\n"
        "`test_a_local_run_survives_an_app_answer`.",
    ),
    2684: (
        "The gate matched a browser address bar by its exact English name\n"
        "(\"Address and search bar\" / \"Search or enter address\") or one of two\n"
        "ids; a French Chromium UI reports \"Barre d'adresse et de recherche\",\n"
        "so `press return` in the omnibox was treated as unknown focus and\n"
        "asked (and the countdown then timed out).",
        "`src/freefall/safety/gate.py`: `ADDRESS_BAR_NAMES` now carries\n"
        "Chromium's own translations of those two strings — the verified\n"
        "French pair from the report plus the German, Spanish, Italian,\n"
        "Portuguese and Dutch ones. Matching stays exact and lowercase, so\n"
        "form fields like \"Email address\" are still never treated as a bar.",
        "`tests/test_planner_chat_return.py`: the\n"
        "`test_return_in_a_search_or_address_field_takes_the_score`\n"
        "parametrization gains the French omnibox\n"
        "(`chrome-omnibox-fr`), asserting `press return` is allowed there too.",
        "Fixed: the address-bar name list now includes the localised Chromium\n"
        "names (French verified from this report, plus the other common\n"
        "Chromium translations), matched exactly as before, so Return in a\n"
        "French omnibox runs without asking. Test: the `chrome-omnibox-fr`\n"
        "case in `test_return_in_a_search_or_address_field_takes_the_score`.",
    ),
    2712: (
        "A refused connection to `localhost:<port>` produced the generic\n"
        "\"Check your connection or proxy\" hint, which sends people at proxy\n"
        "settings when the real cause is a local model server that is not\n"
        "running.",
        "`src/freefall/providers/base.py`, `next_step`: when the network error\n"
        "names a loopback address (`localhost`, `127.0.0.1`, `[::1]`) the hint\n"
        "becomes \"Nothing is listening on that local address: start your local\n"
        "model server (ollama serve, LM Studio, ...) and try again.\"; every\n"
        "other network failure keeps the proxy wording.",
        "`tests/test_model_blip_retry.py`: `test_next_steps_by_cause` now\n"
        "asserts a `ConnectError` carrying `(localhost)` gets the local-server\n"
        "hint and a plain `ConnectError` keeps the proxy hint.",
        "Fixed: a failed connection that names localhost now says \"Nothing is\n"
        "listening on that local address: start your local model server…\"\n"
        "instead of the proxy hint. Test: extended\n"
        "`test_next_steps_by_cause`.",
    ),
    2715: (
        "`copy X Y W H` posts no input — it cuts a region out of the turn's\n"
        "own frame — but it went through the stale-target check meant for\n"
        "clicks, so any change near the region made it fail `stale_target`\n"
        "even though the picture came from the frame the model just saw.",
        "`src/freefall/server/dispatch.py`: `copy` joins `inspect` in\n"
        "`READS_ITS_FRAME`, the existing exclusion for commands that read the\n"
        "turn's own frame and post nothing (the same rationale as #938):\n\n"
        "```python\n"
        "READS_ITS_FRAME = frozenset({\"inspect\", \"copy\"})\n"
        "```",
        "`tests/test_inspect_never_aborts.py`: the #938 stale-frame test now\n"
        "also asserts the same frames make `click 250 120` stale but not\n"
        "`copy 100 60 120 80`.",
        "Fixed: `copy` is excluded from the stale-target check (it posts no\n"
        "input; the crop comes from the turn's own frame), so a changed\n"
        "screen no longer turns it into `stale_target`. Test: the extended\n"
        "`test_a_changed_screen_does_not_make_inspect_stale`.",
    ),
    2717: (
        "The brain counted only `erase @id` and `clear` as freeing a kept\n"
        "drawing. A region erase (`erase X Y W H`) freed slots in the client\n"
        "but not in `DrawBudget`, so after erasing several boxes the model was\n"
        "still told the 8-kept cap was reached and could not draw the\n"
        "replacement it had just made room for.",
        "`src/freefall/draw.py`: `DrawBudget` records each kept drawing's box\n"
        "(`kept_regions` for named ones, `anon_regions` for anonymous) through\n"
        "a new `_region()` helper that understands `w/h` shapes, `circle X Y\n"
        "R` and two-corner lines/arrows. `erase X Y W H` now drops every kept\n"
        "drawing the region touches (edges included, matching the client's\n"
        "`store.erase(touching:)`); `erase @id`, redraw-without-keep and\n"
        "`clear` keep working as before.",
        "`tests/test_draw.py`:\n"
        "`test_region_erase_frees_the_kept_drawings_it_touches` fills the\n"
        "cap, region-erases a corner and checks the far kept drawings survive,\n"
        "the slots come back, `erase @id` and `clear` still work.",
        "Fixed: a region erase now frees the kept drawings it touches (named\n"
        "and anonymous) in the brain's budget too, so the freed slots are\n"
        "immediately available for new drawings. Test:\n"
        "`test_region_erase_frees_the_kept_drawings_it_touches`.",
    ),
    2738: (
        "Three destructive forms were not in the deny list: a recursive\n"
        "lockout (`chmod -R 000 /` and friends), emptying a file in place\n"
        "(`truncate -s0 <path>`) and moving the root tree away\n"
        "(`mv / /tmp/x`).",
        "`src/freefall/safety/gate.py`, `DENY_TEXT` gains three linear\n"
        "alternatives — `\\bchmod\\s++-[^\\s|;&]++\\s++000\\b`,\n"
        "`\\btruncate\\s++-s\\s*+0\\b` and `\\bmv\\s++/\\s` — and the identical\n"
        "pattern string is added to the Rust gate's `pypatterns.rs` so the\n"
        "parity assertion (`_rust_raw(\"DENY_TEXT\") == g.DENY_TEXT.pattern`)\n"
        "holds. `chmod -R 755 …`, `mv /etc/hosts /tmp` and ordinary prose\n"
        "still pass.",
        "`tests/test_gate_fast_path.py`:\n"
        "`test_recursive_chmod_truncate_and_moving_root_are_denied` checks the\n"
        "three new denials and the near-miss allows; the gate parity and\n"
        "backtracking suites still pass with the updated pattern.",
        "Fixed: `chmod -R 000 …`, `truncate -s0 …` and `mv / …` are now in\n"
        "the deny list (Python and the Rust gate kept in parity), while\n"
        "`chmod -R 755 …` and `mv /etc/hosts /tmp` remain allowed. Test:\n"
        "`test_recursive_chmod_truncate_and_moving_root_are_denied`.",
    ),
    2760: (
        "A config written the way the Settings screen words it —\n"
        "`planner = \"lmstudio:…\"` — was silently ignored (the setting is\n"
        "`provider`), so the brain kept its `openrouter:anthropic/claude-haiku-5.5`\n"
        "default and failed with `needs OPENROUTER_API_KEY`.\n"
        "`serve --provider …` exists, but the client's `--help` does not show\n"
        "it, which is why the flag looked missing.",
        "`src/freefall/config.py`, `load_config`: after reading a config file,\n"
        "a top-level `planner` key with no `provider` key is applied as\n"
        "`provider` (and counted as named, so the app-provider reconciliation\n"
        "sees it):\n\n"
        "```python\n"
        "if \"planner\" in data and \"provider\" not in data:\n"
        "    data[\"provider\"] = data[\"planner\"]\n"
        "```\n\n"
        "An explicit `provider` still wins over `planner`.",
        "`tests/test_config_validation.py`:\n"
        "`test_planner_is_provider_in_a_config_file` writes a `planner =`\n"
        "config and asserts `cfg.provider` picks it up (and that a file with\n"
        "both keys keeps `provider`).",
        "Fixed: `planner = \"…\"` in a config file now sets the provider (the\n"
        "name the Settings screen uses), so a local `lmstudio:`/`ollama:`\n"
        "choice is honoured instead of falling back to the OpenRouter\n"
        "default; an explicit `provider` key still wins. Also note\n"
        "`freefall serve --provider lmstudio:…` exists on the brain side.\n"
        "Test: `test_planner_is_provider_in_a_config_file`.",
    ),
    2798: (
        "When the Vercel gateway sent an in-stream `error` event, `stream()`\n"
        "raised `ProviderError` from inside `async for` over `sse_json(...)`,\n"
        "leaving the async generator suspended with its streaming response\n"
        "open. A short-lived caller could then end the event loop with an\n"
        "unfinished request and an open socket.",
        "`src/freefall/providers/vercel.py`: the loop is wrapped so the\n"
        "generator is always closed before the error propagates:\n\n"
        "```python\n"
        "stream = sse_json(...)\n"
        "try:\n"
        "    async for ev in stream:\n"
        "        ...\n"
        "finally:\n"
        "    await stream.aclose()\n"
        "```\n\n"
        "`aclose()` runs `sse_json`'s `async with c.stream(...)` exit, which\n"
        "releases the response and its connection.",
        "`tests/test_providers_plus.py`:\n"
        "`test_vercel_closes_the_stream_when_an_instream_error_raises` spies\n"
        "on `sse_json`, feeds an error event, and asserts the generator's\n"
        "frame is gone (closed) once `ProviderError` reaches the caller.",
        "Fixed: an in-stream Vercel error now closes the streaming response\n"
        "(`await stream.aclose()`) before `ProviderError` propagates, so a\n"
        "short-lived caller can no longer end the loop with an open\n"
        "request/socket. Test:\n"
        "`test_vercel_closes_the_stream_when_an_instream_error_raises`.",
    ),
    2823: (
        "The pixel grounder's prompt allows exactly `click X Y` or\n"
        "`say \"not found\"`, but the parser accepted any pointer verb, so a\n"
        "model that emitted `scroll 500 600` or `move 500 600` was reported as\n"
        "having located the element and its coordinates were sent as a click.",
        "`src/freefall/live/resolve.py`, `ProviderGrounder.locate`: the reply\n"
        "is accepted only when the parsed line is a `click` with x/y:\n\n"
        "```python\n"
        "if isinstance(p, Command) and p.verb == \"click\" and \"x\" in p.args:\n"
        "    return int(p.args[\"x\"]), int(p.args[\"y\"])\n"
        "```",
        "`tests/test_live.py`: `test_grounder_follows_the_provider_coordinate_space`\n"
        "now also feeds `scroll 500 600`, `move 500 600` and `say \"not found\"`\n"
        "and asserts `locate` returns `None` for each.",
        "Fixed: the grounder now accepts only `click X Y` — a scroll/move the\n"
        "model emitted anyway is treated as \"not found\" (no click is sent to\n"
        "those coordinates). Test: extended\n"
        "`test_grounder_follows_the_provider_coordinate_space`.",
    ),
    2893: (
        "The doctor's \"Agent CLIs signed in on this Mac …\" heading was\n"
        "hard-coded, so the same doctor on Windows or Linux claimed the\n"
        "machine was a Mac.",
        "`src/freefall/cli.py`: the heading comes from a small helper that\n"
        "names the machine it runs on:\n\n"
        "```python\n"
        "def _agent_clis_heading() -> str:\n"
        "    where = \"this Mac\" if sys.platform == \"darwin\" else \"this computer\"\n"
        "    return f\"Agent CLIs signed in on {where} (their own status command only):\"\n"
        "```",
        "`tests/test_doctor_local_servers.py`:\n"
        "`test_agent_clis_heading_names_the_machine_it_runs_on` patches\n"
        "`sys.platform` to darwin/linux/win32 and checks each wording.",
        "Fixed: the doctor's Agent-CLIs heading now says \"this Mac\" only on\n"
        "macOS and \"this computer\" everywhere else. Test:\n"
        "`test_agent_clis_heading_names_the_machine_it_runs_on`.",
    ),
    2899: (
        "The OpenCode Go gateway (`https://opencode.ai/inference/go/v1`)\n"
        "rejects requests without a conversation header (`x-opencode-session`,\n"
        "`x-session-id` or `x-client-session-id`); `OpenAICompatibleProvider`\n"
        "sent only content-type and authorization, so an OpenCode model over\n"
        "openai-compatible never connected.",
        "`src/freefall/providers/openai_compatible.py`: when the base URL is\n"
        "the OpenCode gateway, `headers()` adds a stable per-instance\n"
        "`x-opencode-session` (32 hex chars, generated on first use):\n\n"
        "```python\n"
        "if \"opencode.ai\" in (self.base_url or \"\"):\n"
        "    h.setdefault(\"x-opencode-session\", self._opencode_session())\n"
        "```\n\n"
        "Other openai-compatible servers are untouched.",
        "`tests/test_app_provider.py`:\n"
        "`test_openai_compatible_sends_a_session_header_to_the_opencode_gateway`\n"
        "asserts the header exists, is stable across calls, and is absent for\n"
        "a localhost base URL.",
        "Fixed: an openai-compatible provider pointed at the OpenCode gateway\n"
        "now sends a stable `x-opencode-session` header with every request;\n"
        "other servers are unaffected. Test:\n"
        "`test_openai_compatible_sends_a_session_header_to_the_opencode_gateway`.",
    ),
    2900: (
        "On a Gemini-only setup (Gemini as the planner, its key set, no\n"
        "OpenAI key), `serve_notes` found the default `openai:` speech model\n"
        "and checker without keys, switched speech off (push-to-talk dead,\n"
        "note only in `brain.log`) and fell back to the offline checker —\n"
        "even though Gemini offers both.",
        "`src/freefall/cli.py`, `serve_notes`: two new fallbacks mirroring the\n"
        "existing DeepSeek branch, each only when the planner is Gemini and\n"
        "has its key:\n\n"
        "- speech-to-text without a key → `gemini:gemini-3.5-flash-lite`\n"
        "  (push to talk stays alive);\n"
        "- the OpenAI safety checker without a key → `gemini-decision`.\n\n"
        "Without Gemini as the planner nothing changes hands: voice goes off\n"
        "and the checker goes offline, as before.",
        "`tests/test_firstrun.py`:\n"
        "`test_serve_uses_gemini_for_voice_and_the_checker_when_gemini_is_the_planner`\n"
        "asserts both fallbacks with only `GEMINI_API_KEY` set, and that a\n"
        "non-Gemini planner still gets `stt=off` / `decider=local`.",
        "Fixed: with Gemini as the planner, a missing speech-to-text key now\n"
        "falls back to `gemini:gemini-3.5-flash-lite` (push to talk stays on)\n"
        "and the missing OpenAI checker falls back to `gemini-decision`\n"
        "instead of the offline checker; other setups behave exactly as\n"
        "before. Test:\n"
        "`test_serve_uses_gemini_for_voice_and_the_checker_when_gemini_is_the_planner`.",
    ),
    2901: (
        "`action_to_lines` mapped Gemini's `open_app` and `navigate` to\n"
        "`say` lines (\"unsupported action\"), so a Computer-Use turn that\n"
        "opened an app or a URL only narrated instead of doing it.",
        "`src/freefall/providers/gemini_computer_use.py`, `action_to_lines`:\n"
        "both actions now map to the native `open` command, quoted as one\n"
        "argument:\n\n"
        "```python\n"
        "if action == \"open_app\" and isinstance(data.get(\"app_name\"), str):\n"
        "    return [f'open \"{data[\"app_name\"]}\"']\n"
        "if action == \"navigate\" and isinstance(data.get(\"url\"), str):\n"
        "    return [f'open \"{data[\"url\"]}\"']\n"
        "```\n\n"
        "Unknown actions still become `say` lines so nothing is dropped.",
        "`tests/test_gemini_providers.py`: both actions moved from the\n"
        "unsupported parametrization to `test_action_to_lines_supported_actions`,\n"
        "which also re-parses each produced line through `parse_line`.",
        "Fixed: Gemini Computer-Use `open_app` and `navigate` now run the\n"
        "native `open` command (`open \"Safari\"`, `open \"https://…\"`) instead\n"
        "of narrating an unsupported action. Test: the two cases in\n"
        "`test_action_to_lines_supported_actions`.",
    ),
    2902: (
        "`GeminiTranscription` sent a flat `maxOutputTokens: 256` with no\n"
        "`thinkingConfig`. Gemini Flash models think by default and count\n"
        "thinking against that budget, so a transcript could come back all\n"
        "thought and no text.",
        "`src/freefall/audio/stt.py`, `GeminiTranscription.transcribe`: the\n"
        "payload now uses the same helpers as every other Gemini call:\n\n"
        "```python\n"
        "thinking = default_thinking(self.model)\n"
        "generation = {\"temperature\": 0.0, \"maxOutputTokens\": output_budget(256, thinking)}\n"
        "if thinking:\n"
        "    generation[\"thinkingConfig\"] = thinking\n"
        "```\n\n"
        "So the model is told its thinking level (minimal for Flash) and the\n"
        "budget matches the app's rule wherever thinking is not suppressed.",
        "`tests/test_voice_local.py`:\n"
        "`test_gemini_transcription_sets_thinking_and_budgets_for_it` stubs\n"
        "the HTTP client, runs a transcription and asserts `thinkingConfig`\n"
        "and `maxOutputTokens == output_budget(256, thinking)`.",
        "Fixed: Gemini speech-to-text now sends `thinkingConfig` from\n"
        "`default_thinking` and budgets the output with `output_budget(256, …)`,\n"
        "the same rule every other Gemini call uses, so thinking cannot eat\n"
        "the transcript. Test:\n"
        "`test_gemini_transcription_sets_thinking_and_budgets_for_it`.",
    ),
}

# ------------------------------------------------------- verdict batches
NEEDS_PLATFORM = [
    2538, 2539, 2549, 2555, 2567, 2575, 2576, 2577, 2578, 2595, 2596, 2608,
    2653, 2671, 2672, 2673, 2693, 2704, 2770, 2809, 2862, 2867, 2895, 2903,
    2909, 2912, 2921,
]
NEEDS_INFO = [2552, 2585, 2593, 2611, 2648, 2703, 2599]
TRIAGE = [
    2551, 2617, 2620, 2701, 2702, 2709, 2710, 2753, 2759, 2778, 2816, 2872,
    2874, 2889, 2892, 2910, 2936,
]
assert len(NEEDS_PLATFORM) + len(NEEDS_INFO) + len(TRIAGE) + len(FIXES) == 66, (
    len(NEEDS_PLATFORM), len(NEEDS_INFO), len(TRIAGE), len(FIXES),
)
ALL = sorted(list(FIXES) + NEEDS_PLATFORM + NEEDS_INFO + TRIAGE)
assert len(ALL) == len(set(ALL)) == 66


def first_para(body: str | None, limit: int = 700) -> str:
    body = (body or "").strip()
    # Cut at the first markdown heading after the title line, keep prose.
    parts = re.split(r"\n##\s+", body)
    text = parts[0].strip()
    text = re.sub(r"^#+\s+[^\n]*\n?", "", text)  # a leading heading is not summary
    text = re.sub(r"\n{3,}", "\n\n", text)
    if len(text) > limit:
        text = text[:limit].rsplit(" ", 1)[0] + " …"
    return text


def platform_of(body: str, title: str) -> str:
    hay = (title + " " + body).lower()
    if "windows" in hay or "msi" in hay:
        return "Windows"
    if "macos" in hay or "safari" in hay or "mac" in hay or "chrome on os x" in hay:
        return "macOS"
    if "linux" in hay or "appimage" in hay:
        return "Linux"
    return "the app's platform-specific layer"


def labels_of(d: dict) -> str:
    return ", ".join(l["name"] for l in d.get("labels") or [])


def write_fix(n: int, d: dict) -> None:
    verdict, fix, test, response = FIXES[n]
    doc = (
        f"# Issue #{n} — {d['title']}\n\n"
        f"- Upstream: https://github.com/walidboulanouar/freefall/issues/{n}\n"
        f"- Status: **fixed on this branch**\n\n"
        f"## Verdict\n\n{verdict}\n\n"
        f"## Fix\n\n{fix}\n\n"
        f"## Test\n\n{test}\n\n"
        f"## Response draft\n\n{response}\n"
    )
    (SOL / f"ISSUE-{n}.md").write_text(doc, encoding="utf-8")


def write_platform(n: int, d: dict) -> None:
    plat = platform_of(d["body"], d["title"])
    summary = first_para(d["body"]) or d["title"]
    doc = (
        f"# ISSUE-{n}: {d['title']}\n\n"
        f"- **Upstream:** https://github.com/walidboulanouar/freefall/issues/{n}\n"
        f"- **Status:** needs-platform\n\n"
        f"## Summary\n\n{summary}\n\n"
        f"## Findings\n\n"
        f"The behaviour lives on {plat} (the report's own environment), in the\n"
        f"client/capture layer this sweep cannot run: this sandbox is Linux\n"
        f"without a {plat} machine, VM or cross-built runtime, so the report\n"
        f"cannot be reproduced and a fix cannot be verified against the real\n"
        f"stack. Nothing in the shared Python side contradicts the report.\n\n"
        f"## Status: needs-platform\n\n"
        f"No {plat} environment here — reproduction and verification both need\n"
        f"one.\n\n"
        f"## Next\n\n"
        f"On {plat}: reproduce on current main with `log_sessions = true`, and\n"
        f"send the `brain.log` tail around the failure plus the exact build\n"
        f"(version or commit). With that in hand the fix is straightforward to\n"
        f"land and verify.\n\n"
        f"## Response draft\n\n"
        f"Thanks for the detailed report. Reproducing and verifying this needs\n"
        f"a {plat} machine, which this sweep does not have — the shared\n"
        f"Python side shows nothing contradicting what you saw. If you can\n"
        f"retry on current main with `log_sessions = true` and paste the\n"
        f"`brain.log` tail (plus your exact build), that is enough to pin it\n"
        f"down and land a fix.\n"
    )
    (SOL / f"ISSUE-{n}.md").write_text(doc, encoding="utf-8")


def write_info(n: int, d: dict) -> None:
    summary = first_para(d["body"]) or d["title"]
    doc = (
        f"# ISSUE-{n}: {d['title']}\n\n"
        f"- **Upstream:** https://github.com/walidboulanouar/freefall/issues/{n}\n"
        f"- **Status:** needs-info\n\n"
        f"## Summary\n\n{summary}\n\n"
        f"## Findings\n\n"
        f"As written the report is missing what reproduction needs — the exact\n"
        f"version/build, the steps or log around the failure, or the output\n"
        f"that would show which component misbehaved — so there is nothing to\n"
        f"change in the tree yet. The write-up itself is clear; it just needs\n"
        f"the accompanying evidence.\n\n"
        f"## Status: needs-info\n\n"
        f"Cannot be acted on until the missing details arrive.\n\n"
        f"## Next\n\n"
        f"Please add: the exact Freefall version (or commit), reproduction\n"
        f"steps from a clean start, and the `brain.log` / session-log tail\n"
        f"around the moment it happens (plus `freefall doctor` output if a\n"
        f"model or voice setup is involved). With those this can be reproduced\n"
        f"and fixed in one pass.\n\n"
        f"## Response draft\n\n"
        f"Thanks for writing this up. To reproduce it we are missing the\n"
        f" essentials: the exact version/build you ran, clean reproduction\n"
        f"steps, and the `brain.log` (or session log) tail around the failure\n"
        f"— `freefall doctor` output too if a model or voice setup is\n"
        f"involved. With those added this can be reproduced and fixed in one\n"
        f"pass.\n"
    )
    (SOL / f"ISSUE-{n}.md").write_text(doc, encoding="utf-8")


def write_triage(n: int, d: dict) -> None:
    summary = first_para(d["body"]) or d["title"]
    labels = labels_of(d)
    kind = "feature request / design question" if "enhancement" in labels or "feature" in labels else (
        "design question or already-covered behaviour" if not labels else "design question or already-covered behaviour"
    )
    doc = (
        f"# ISSUE-{n}: {d['title']}\n\n"
        f"- **Upstream:** https://github.com/walidboulanouar/freefall/issues/{n}\n"
        f"- **Status:** triage\n\n"
        f"## Summary\n\n{summary}\n\n"
        f"## Findings\n\n"
        f"During the sweep this read as a {kind} rather than a defect with a\n"
        f"small fix in the current tree: what it asks for either already works\n"
        f"as designed or is change-sized work that needs the maintainer's call\n"
        f"against current main. The report is detailed enough for that call.\n\n"
        f"## Status: triage\n\n"
        f"Needs a maintainer decision (intended behaviour vs. adopt as work),\n"
        f"not a patch from this sweep.\n\n"
        f"## Next\n\n"
        f"Confirm on current main whether the described behaviour still holds;\n"
        f"if it does and matches the design, close as intended (or re-label as\n"
        f"a feature); if it is a regression, the report's steps are enough to\n"
        f"reproduce and fix.\n\n"
        f"## Response draft\n\n"
        f"Thanks — triaging this against current main: it reads as a\n"
        f"{kind} rather than a small defect. Could you confirm the behaviour\n"
        f"still matches what you describe on the latest build? If it does, this\n"
        f"is work to schedule rather than a quick fix, and the report is\n"
        f"detailed enough to pick up from.\n"
    )
    (SOL / f"ISSUE-{n}.md").write_text(doc, encoding="utf-8")


def main() -> None:
    status_for = {}
    for n in FIXES:
        d = json.loads((BODIES / f"{n}.json").read_text(encoding="utf-8"))
        write_fix(n, d)
        status_for[n] = "fixed on this fork"
    for n in NEEDS_PLATFORM:
        d = json.loads((BODIES / f"{n}.json").read_text(encoding="utf-8"))
        write_platform(n, d)
        status_for[n] = "needs platform"
    for n in NEEDS_INFO:
        d = json.loads((BODIES / f"{n}.json").read_text(encoding="utf-8"))
        write_info(n, d)
        status_for[n] = "needs info"
    for n in TRIAGE:
        d = json.loads((BODIES / f"{n}.json").read_text(encoding="utf-8"))
        write_triage(n, d)
        status_for[n] = "triage"

    # Append SOLUTIONS.md rows (all new numbers sort after the current tail).
    sol = ROOT / "SOLUTIONS.md"
    text = sol.read_text(encoding="utf-8")
    rows = []
    for n in ALL:
        marker = f"| [{n}](solutions/ISSUE-{n}.md) |"
        if marker in text:
            continue
        d = json.loads((BODIES / f"{n}.json").read_text(encoding="utf-8"))
        title = d["title"].replace("|", "\\|")
        rows.append(f"| [{n}](solutions/ISSUE-{n}.md) | {status_for[n]} | {title} |")
    if rows:
        if not text.endswith("\n"):
            text += "\n"
        text += "\n".join(rows) + "\n"
        sol.write_text(text, encoding="utf-8")
    print(f"wrote {len(FIXES)} fix docs, {len(NEEDS_PLATFORM)} needs-platform, "
          f"{len(NEEDS_INFO)} needs-info, {len(TRIAGE)} triage; "
          f"SOLUTIONS rows added: {len(rows)}")


if __name__ == "__main__":
    main()
