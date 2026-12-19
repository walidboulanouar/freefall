"""AWS Signature Version 4 for one HTTPS request, standard library only.

Amazon Bedrock accepts either a bearer token (an Amazon Bedrock API key) or
a request signed with AWS credentials. Signing needs no vendor SDK: it is
HMAC-SHA256 over a canonical form of the request (AWS docs, "Create a signed
AWS API request"). The body is signed byte for byte, so the caller must send
exactly the bytes it signed.

Only what the Bedrock adapter needs: a POST or GET with a body in memory,
credentials from the caller (never read here), no presigned URLs, no
chunked uploads. Paths are encoded twice in the canonical request, as every
AWS service but S3 expects.
"""

from __future__ import annotations

import hashlib
import hmac
import posixpath
from dataclasses import dataclass, field
from datetime import datetime, timezone
from urllib.parse import parse_qsl, quote, urlsplit

ALGORITHM = "AWS4-HMAC-SHA256"
# Headers a proxy or the HTTP client may add or change after signing.
_UNSIGNED = frozenset({"authorization", "user-agent", "expect", "x-amzn-trace-id", "connection", "content-length"})


@dataclass(frozen=True)
class AwsCredentials:
    """Credentials to sign with. repr shows neither the secret nor the token."""

    access_key_id: str
    secret_access_key: str = field(repr=False)
    session_token: str | None = field(default=None, repr=False)


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _hmac(key: bytes, msg: str) -> bytes:
    return hmac.new(key, msg.encode("utf-8"), hashlib.sha256).digest()


def _canonical_path(path: str) -> str:
    """Dot segments removed, then the (already encoded) path encoded again."""
    if not path:
        return "/"
    normalized = posixpath.normpath(path)
    if path.endswith("/") and normalized != "/":
        normalized += "/"
    if normalized.startswith("//"):  # normpath keeps a leading "//"
        normalized = "/" + normalized.lstrip("/")
    return quote(normalized, safe="/~")


def _canonical_query(query: str) -> str:
    pairs = parse_qsl(query, keep_blank_values=True)
    encoded = sorted((quote(k, safe="-_.~"), quote(v, safe="-_.~")) for k, v in pairs)
    return "&".join(f"{k}={v}" for k, v in encoded)


def _host(url: str) -> str:
    parts = urlsplit(url)
    host = parts.hostname or ""
    if ":" in host:  # IPv6 literal
        host = f"[{host}]"
    default = {"https": 443, "http": 80}.get(parts.scheme)
    return host if parts.port in (None, default) else f"{host}:{parts.port}"


def signing_key(secret_access_key: str, date: str, region: str, service: str) -> bytes:
    key = _hmac(("AWS4" + secret_access_key).encode("utf-8"), date)
    key = _hmac(key, region)
    key = _hmac(key, service)
    return _hmac(key, "aws4_request")


def sign(
    method: str,
    url: str,
    headers: dict[str, str],
    body: bytes,
    *,
    credentials: AwsCredentials,
    region: str,
    service: str,
    now: datetime | None = None,
) -> dict[str, str]:
    """The headers to add to the request: x-amz-date, x-amz-security-token
    (temporary credentials only) and Authorization. Like botocore for every
    service but S3, the body's hash is signed but not sent as a header.

    `headers` are the request's own headers (content-type and the like);
    every one of them is signed, so send them unchanged."""
    when = (now or datetime.now(timezone.utc)).astimezone(timezone.utc)
    amz_date = when.strftime("%Y%m%dT%H%M%SZ")
    date = amz_date[:8]
    payload_hash = _sha256(body)
    added = {"x-amz-date": amz_date}
    if credentials.session_token:
        added["x-amz-security-token"] = credentials.session_token

    to_sign: dict[str, str] = {"host": _host(url)}
    for name, value in {**headers, **added}.items():
        lower = name.lower()
        if lower not in _UNSIGNED:
            to_sign[lower] = " ".join(str(value).split())  # trim and fold inner whitespace
    names = sorted(to_sign)
    canonical_headers = "".join(f"{n}:{to_sign[n]}\n" for n in names)
    signed_headers = ";".join(names)

    parts = urlsplit(url)
    canonical_request = "\n".join(
        [
            method.upper(),
            _canonical_path(parts.path),
            _canonical_query(parts.query),
            canonical_headers,
            signed_headers,
            payload_hash,
        ]
    )
    scope = f"{date}/{region}/{service}/aws4_request"
    string_to_sign = "\n".join([ALGORITHM, amz_date, scope, _sha256(canonical_request.encode("utf-8"))])
    key = signing_key(credentials.secret_access_key, date, region, service)
    signature = hmac.new(key, string_to_sign.encode("utf-8"), hashlib.sha256).hexdigest()
    added["authorization"] = (
        f"{ALGORITHM} Credential={credentials.access_key_id}/{scope}, "
        f"SignedHeaders={signed_headers}, Signature={signature}"
    )
    return added
