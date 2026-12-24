# Issue #2893 — Windows/Linux: doctor heading says "Agent CLIs signed in on this Mac"

- Upstream: https://github.com/walidboulanouar/freefall/issues/2893
- Status: **fixed on this branch**

## Verdict

The doctor's "Agent CLIs signed in on this Mac …" heading was
hard-coded, so the same doctor on Windows or Linux claimed the
machine was a Mac.

## Fix

`src/freefall/cli.py`: the heading comes from a small helper that
names the machine it runs on:

```python
def _agent_clis_heading() -> str:
    where = "this Mac" if sys.platform == "darwin" else "this computer"
    return f"Agent CLIs signed in on {where} (their own status command only):"
```

## Test

`tests/test_doctor_local_servers.py`:
`test_agent_clis_heading_names_the_machine_it_runs_on` patches
`sys.platform` to darwin/linux/win32 and checks each wording.

## Response draft

Fixed: the doctor's Agent-CLIs heading now says "this Mac" only on
macOS and "this computer" everywhere else. Test:
`test_agent_clis_heading_names_the_machine_it_runs_on`.
