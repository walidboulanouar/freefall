# Issue #2712 — Local model server not running shows "Check your connection or proxy"

- Upstream: https://github.com/walidboulanouar/freefall/issues/2712
- Status: **fixed on this branch**

## Verdict

A refused connection to `localhost:<port>` produced the generic
"Check your connection or proxy" hint, which sends people at proxy
settings when the real cause is a local model server that is not
running.

## Fix

`src/freefall/providers/base.py`, `next_step`: when the network error
names a loopback address (`localhost`, `127.0.0.1`, `[::1]`) the hint
becomes "Nothing is listening on that local address: start your local
model server (ollama serve, LM Studio, ...) and try again."; every
other network failure keeps the proxy wording.

## Test

`tests/test_model_blip_retry.py`: `test_next_steps_by_cause` now
asserts a `ConnectError` carrying `(localhost)` gets the local-server
hint and a plain `ConnectError` keeps the proxy hint.

## Response draft

Fixed: a failed connection that names localhost now says "Nothing is
listening on that local address: start your local model server…"
instead of the proxy hint. Test: extended
`test_next_steps_by_cause`.
