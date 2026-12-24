# Issue #2590 — Windows MSI: the brain says its bundled Python is "not bundled"

- Upstream: https://github.com/walidboulanouar/freefall/issues/2590
- Status: **fixed on this branch**

## Verdict

`cli.interpreter_line` knew only the Mac app (`brain/python` next to
`brain/manifest.json`) and the AppImage, so the Windows MSI layout
(`INSTALLDIR\brain\python` next to `freefall-brain.cmd` /
`bin\freefall-windows.exe`, no manifest) fell through to "not bundled".

## Fix

`src/freefall/cli.py`, `interpreter_line`: a second bundled branch for
the MSI markers:

```python
elif p.name == "python" and p.parent.name == "brain" and (
    (p.parent.parent / "freefall-brain.cmd").exists()
    or (p.parent.parent / "bin" / "freefall-windows.exe").exists()
):
    origin = "bundled in Freefall"
```

The manifest check still identifies the Mac app, and a plain venv
named `brain/python` without either marker still says "not bundled".

## Test

`tests/test_doctor_local_servers.py`:
`test_interpreter_line_names_the_windows_msi_layout` builds the MSI
tree in `tmp_path` and checks both the bundled and the plain-Python
lines.

## Response draft

Fixed: `interpreter_line` now recognises the MSI layout
(`brain/python` next to `freefall-brain.cmd` or `bin/freewindows.exe`)
and reports "bundled in Freefall" instead of "not bundled"; a plain
Python still reports itself as such. Covered by
`test_interpreter_line_names_the_windows_msi_layout`.
