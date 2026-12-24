# Issue #2989 — 0.3.1: the first Send of an email is treated as a repeat ("a message was already sent")

- Upstream: https://github.com/walidboulanouar/freefall/issues/2989
- Status: **fixed on this branch**

## Verdict

`Brain._sends` counted every plain Return outside a search field as a
send whenever `_chat_context()` was true — and mail apps are chat
context. In an email, Return accepts a recipient or starts a new line, so
typing a body with line breaks recorded a "sent message" before anything
was sent: the real Send click then asked as a *repeat* ("a message was
already sent in turn 1"), and saying no stopped the task. The opposite
case was missed: the gate's send combos (`Cmd+Shift+D`, `Cmd+Return`)
never reached the count, so a second real send by shortcut did not ask.

## Fix

`src/freefall/brain/loop.py`:

- `_mail_return` — a plain Return in a mail app (`MAIL_APPS`: Mail,
  Outlook, Thunderbird, Spark, Superhuman, Mimestream, Gmail, …), or in
  an email's own fields by whole name (`To recipients`, `Message Body`),
  writes a line break and sends nothing;
- the gate's `SEND_COMBOS` / `WINDOWS_SEND_COMBOS` count as a send in a
  chat or mail context, so the second one asks as a repeat.

Send controls (`Send`, `Submit`, …) and Return in chat apps or named
message fields behave exactly as before.

## Test

`tests/test_repeat_sends.py` gains four tests: the issue's own repro
(one email asks nothing, two combo sends ask on the second), line breaks
in a Mail body, and line breaks in a browser field whole-named
`Message Body`. The existing send suite still passes.

## Response draft

Fixed: in mail, a plain Return now writes a line break instead of being
counted as a sent message — so the first real Send is the first send and
nothing asks — while the gate's send combos (Cmd+Shift+D, Cmd+Return)
are counted, so the second send asks as the repeat it is. Browser email
fields are matched by their whole name (`To recipients`, `Message Body`);
chat apps and named message fields are unchanged. Tests cover both
directions of the bug.
