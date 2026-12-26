"""`models` into a plain `io.StringIO` (encoding `None`) must not crash
(public #3118 follow-up): callers that capture output with `StringIO` and
invoke `main(argv)` hit `TypeError: encode() argument 'encoding' must be
str, not None` when the escape path assumes an encodable stream. Same
try/plain-first shape as the `replay` emitter, which only escapes on a
real `UnicodeEncodeError`.
"""

import io
from contextlib import redirect_stdout
from unittest.mock import patch

from freefall import catalog
from freefall.cli import main


def test_models_listing_survives_a_stringio_capture():
    rows = [catalog.Model("org/模型", "模型", True, True), catalog.Model("org/next", "next", True, True)]
    cached = catalog.Catalog("openrouter", rows, 1700000000, "cache")
    buf = io.StringIO()
    with patch.object(catalog, "load", return_value=cached), redirect_stdout(buf):
        assert main(["models", "--provider", "openrouter"]) == 0
    assert "org/模型" in buf.getvalue()
    assert "org/next" in buf.getvalue()
