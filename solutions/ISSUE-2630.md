# Issue #2630 — MCP: listing tasks can stop an active local dry run when the app connects

- Upstream: https://github.com/walidboulanouar/freefall/issues/2630
- Status: **fixed on this branch**

## Verdict

`Bridge.call` closed the local session on *any* successful app
response — including an empty `freefall_tasks` list — and
`Session.close` stops the active job, so listing tasks over MCP
cancelled a running local dry run and its caller never saw an
outcome (`unknown task` after disconnect).

## Fix

`src/freefall/mcp/__init__.py`, `Bridge.call`: the local session is
released only when it is not busy:

```python
if "value" in response:
    if self.local is None or not self.local.turn_busy():
        await self.close()
    return response["value"]
```

A local job started over MCP (`freefall_run_task`) runs to completion
while the app answers new calls; an idle local session is still
released exactly as before.

## Test

`tests/test_mcp_query_deadline.py`:
`test_a_local_run_survives_an_app_answer` answers the control socket
while a busy local session is attached and asserts it is not closed,
and that an idle one is. The MCP suite (26 tests) passes.

## Response draft

Fixed: listing tasks through the app no longer stops a running local
dry run — `Bridge.call` keeps a busy local session alive (the job
runs to completion and its outcome stays readable after the app
disconnects) and only releases an idle one. Test:
`test_a_local_run_survives_an_app_answer`.
