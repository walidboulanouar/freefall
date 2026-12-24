# Issue #2798 — A Vercel error inside a stream can leave its HTTP response open at loop shutdown

- Upstream: https://github.com/walidboulanouar/freefall/issues/2798
- Status: **fixed on this branch**

## Verdict

When the Vercel gateway sent an in-stream `error` event, `stream()`
raised `ProviderError` from inside `async for` over `sse_json(...)`,
leaving the async generator suspended with its streaming response
open. A short-lived caller could then end the event loop with an
unfinished request and an open socket.

## Fix

`src/freefall/providers/vercel.py`: the loop is wrapped so the
generator is always closed before the error propagates:

```python
stream = sse_json(...)
try:
    async for ev in stream:
        ...
finally:
    await stream.aclose()
```

`aclose()` runs `sse_json`'s `async with c.stream(...)` exit, which
releases the response and its connection.

## Test

`tests/test_providers_plus.py`:
`test_vercel_closes_the_stream_when_an_instream_error_raises` spies
on `sse_json`, feeds an error event, and asserts the generator's
frame is gone (closed) once `ProviderError` reaches the caller.

## Response draft

Fixed: an in-stream Vercel error now closes the streaming response
(`await stream.aclose()`) before `ProviderError` propagates, so a
short-lived caller can no longer end the loop with an open
request/socket. Test:
`test_vercel_closes_the_stream_when_an_instream_error_raises`.
