# Issue #2738 — Safety gate: a destructive command that is not a delete is not on the deny list

- Upstream: https://github.com/walidboulanouar/freefall/issues/2738
- Status: **fixed on this branch**

## Verdict

Three destructive forms were not in the deny list: a recursive
lockout (`chmod -R 000 /` and friends), emptying a file in place
(`truncate -s0 <path>`) and moving the root tree away
(`mv / /tmp/x`).

## Fix

`src/freefall/safety/gate.py`, `DENY_TEXT` gains three linear
alternatives — `\bchmod\s++-[^\s|;&]++\s++000\b`,
`\btruncate\s++-s\s*+0\b` and `\bmv\s++/\s` — and the identical
pattern string is added to the Rust gate's `pypatterns.rs` so the
parity assertion (`_rust_raw("DENY_TEXT") == g.DENY_TEXT.pattern`)
holds. `chmod -R 755 …`, `mv /etc/hosts /tmp` and ordinary prose
still pass.

## Test

`tests/test_gate_fast_path.py`:
`test_recursive_chmod_truncate_and_moving_root_are_denied` checks the
three new denials and the near-miss allows; the gate parity and
backtracking suites still pass with the updated pattern.

## Response draft

Fixed: `chmod -R 000 …`, `truncate -s0 …` and `mv / …` are now in
the deny list (Python and the Rust gate kept in parity), while
`chmod -R 755 …` and `mv /etc/hosts /tmp` remain allowed. Test:
`test_recursive_chmod_truncate_and_moving_root_are_denied`.
