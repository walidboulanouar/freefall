"""`models` on a redirected CP1252 stream must not lose the catalog (public
#3106): callers that supply their own stream and invoke `main(argv)` hit a
UnicodeEncodeError on the first unencodable model id and the rest of the
listing is gone. Same backslashreplace escape the update path already uses
(#931), and a UTF-8 stream keeps the original id intact.
"""

import io
from contextlib import redirect_stdout
from unittest.mock import patch

import pytest

from freefall import catalog
from freefall.cli import main


def listing_on(encoding):
    rows = [catalog.Model("org/模型", "模型", True, True), catalog.Model("org/next", "next", True, True)]
    cached = catalog.Catalog("openrouter", rows, 1700000000, "cache")
    buf = io.BytesIO()
    stream = io.TextIOWrapper(buf, encoding=encoding, write_through=True)
    with patch.object(catalog, "load", return_value=cached), redirect_stdout(stream):
        assert main(["models", "--provider", "openrouter"]) == 0
    return buf.getvalue().decode(encoding)


@pytest.mark.parametrize(
    ("encoding", "shown"),
    [("cp1252", "org/\\u6a21\\u578b"), ("utf-8", "org/模型")],
)
def test_models_listing_survives_a_redirected_stream(encoding, shown):
    out = listing_on(encoding)
    assert shown in out
    assert "org/next" in out
