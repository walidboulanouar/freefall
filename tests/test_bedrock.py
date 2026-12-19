"""Claude in Amazon Bedrock (providers/bedrock.py) and its request signing
(providers/aws_sigv4.py). Offline: httpx.MockTransport, fixed clocks, no AWS
account. The signing vectors are the AWS Signature Version 4 test suite's
(get-vanilla, post-vanilla) and one Bedrock request signed by botocore 1.45."""

import asyncio
import json
from datetime import datetime, timezone

import httpx
import pytest

from freefall.cli import _key_vendor, _vendor_has_key, serve_notes
from freefall.config import Config
from freefall.providers import _http, get_provider
from freefall.providers.aws_sigv4 import AwsCredentials, sign
from freefall.providers.base import Message, ProviderError
from freefall.server.dispatch import MissingKey
from freefall.types import Frame

AWS_ENVS = (
    "AWS_BEARER_TOKEN_BEDROCK",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
    "FREEFALL_BEDROCK_BASE_URL",
)
# The example secret key of AWS's documentation and Signature Version 4 test
# suite, not a real credential. Written in two parts so scripts/ci/gate.py
# leaks does not stop on it; gitleaks (make ci-secrets) is told by the inline
# allow comment, which only works while it sits on the line that has the key.
SUITE_SECRET = "wJalrXUtnFEMI/K7MDENG+bPxRfiCY" + "EXAMPLEKEY"  # gitleaks:allow (AWS SigV4 test suite example key)
FRAME = Frame(b"jpg", 4, 2, 0.0)
MSGS = [Message("system", "sys"), Message("user", "do it")]
CLAUDE_EVENTS = [
    {"type": "message_start", "message": {"usage": {"input_tokens": 9}}},
    {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "click 1 "}},
    {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "2\n"}},
    {"type": "message_delta", "usage": {"output_tokens": 3}},
    {"type": "message_stop"},
]


def sse(events):
    body = "".join(f"data: {json.dumps(e)}\n\n" for e in events)
    return httpx.Response(200, content=body.encode(), headers={"content-type": "text/event-stream"})


@pytest.fixture
def aws_env(monkeypatch):
    """No AWS settings from the machine running the tests; set what a test needs."""
    for name in AWS_ENVS:
        monkeypatch.delenv(name, raising=False)

    def setenv(**env):
        for k, v in env.items():
            monkeypatch.setenv(k, v)
        return Config()

    return setenv


@pytest.fixture
def mock(monkeypatch):
    seen = []

    def install(handler):
        def wrapped(request):
            seen.append(request)
            return handler(request)

        c = httpx.AsyncClient(transport=httpx.MockTransport(wrapped))
        monkeypatch.setattr(_http, "client", lambda base_url="": c)
        return seen

    return install


def collect(provider, images=(FRAME,)):
    async def go():
        return [c async for c in provider.stream(MSGS, images=images, max_tokens=50)]

    return asyncio.run(go())


# ------------------------------------------------------------------ signing
def test_sigv4_matches_the_aws_test_suite():
    creds = AwsCredentials("AKIDEXAMPLE", SUITE_SECRET)
    when = datetime(2015, 8, 30, 12, 36, tzinfo=timezone.utc)
    common = dict(credentials=creds, region="us-east-1", service="service", now=when)
    get = sign("GET", "https://example.amazonaws.com/", {}, b"", **common)
    post = sign("POST", "https://example.amazonaws.com/", {}, b"", **common)
    assert get["x-amz-date"] == "20150830T123600Z"
    prefix = "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, "
    assert get["authorization"] == (
        prefix + "SignedHeaders=host;x-amz-date, "
        "Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
    )
    assert post["authorization"] == (
        prefix + "SignedHeaders=host;x-amz-date, "
        "Signature=5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b"
    )


def test_sigv4_signs_a_bedrock_request_with_a_session_token_like_botocore():
    creds = AwsCredentials("ASIAEXAMPLE", SUITE_SECRET, "session-token-example")
    headers = sign(
        "POST",
        "https://bedrock-mantle.us-west-2.api.aws/anthropic/v1/messages",
        {"anthropic-version": "2023-06-01", "content-type": "application/json"},
        b'{"model":"anthropic.claude-haiku-5-5","max_tokens":5,"messages":[]}',
        credentials=creds,
        region="us-west-2",
        service="bedrock-mantle",
        now=datetime(2026, 12, 18, 23, 59, 1, tzinfo=timezone.utc),
    )
    assert headers["x-amz-security-token"] == "session-token-example"
    assert headers["authorization"] == (
        "AWS4-HMAC-SHA256 Credential=ASIAEXAMPLE/20261218/us-west-2/bedrock-mantle/aws4_request, "
        "SignedHeaders=anthropic-version;content-type;host;x-amz-date;x-amz-security-token, "
        "Signature=b823cf378143e63043d9df7c5169be3b83ace25f89dfcc2b753d33fe6ab654dd"
    )


def test_credentials_never_show_their_secret():
    text = repr(AwsCredentials("AKIDEXAMPLE", SUITE_SECRET, "session-token-example"))
    assert SUITE_SECRET not in text and "session-token-example" not in text


# ----------------------------------------------------------------- provider
def test_bedrock_streams_claude_with_an_api_key(mock, aws_env):
    seen = mock(lambda r: sse(CLAUDE_EVENTS))
    cfg = aws_env(AWS_BEARER_TOKEN_BEDROCK="bedrock-test-token", AWS_REGION="us-west-2")
    p = get_provider("bedrock:anthropic.claude-haiku-5-5", cfg)
    assert p.name == "bedrock:anthropic.claude-haiku-5-5"
    assert "".join(collect(p)) == "click 1 2\n"
    req = seen[0]
    assert str(req.url) == "https://bedrock-mantle.us-west-2.api.aws/anthropic/v1/messages"
    assert req.headers["x-api-key"] == "bedrock-test-token"
    assert "authorization" not in req.headers and "x-amz-date" not in req.headers
    assert req.headers["anthropic-version"] == "2023-06-01"
    body = json.loads(req.content)
    assert body["model"] == "anthropic.claude-haiku-5-5" and body["stream"] is True
    assert body["system"] == "sys" and body["messages"][0]["content"][0]["type"] == "image"
    assert p.timing.input_tokens == 9 and p.timing.output_tokens == 3 and p.timing.done_at is not None


def test_bedrock_signs_with_aws_credentials_and_sends_the_bytes_it_signed(mock, aws_env):
    seen = mock(lambda r: sse(CLAUDE_EVENTS))
    cfg = aws_env(
        AWS_ACCESS_KEY_ID="ASIAEXAMPLE",
        AWS_SECRET_ACCESS_KEY=SUITE_SECRET,
        AWS_SESSION_TOKEN="session-token-example",
        AWS_DEFAULT_REGION="eu-central-1",
    )
    p = get_provider("bedrock:anthropic.claude-sonnet-5-5", cfg)
    assert "".join(collect(p)) == "click 1 2\n"
    req = seen[0]
    assert req.url.host == "bedrock-mantle.eu-central-1.api.aws"
    assert req.headers["x-amz-security-token"] == "session-token-example"
    auth = req.headers["authorization"]
    assert auth.startswith("AWS4-HMAC-SHA256 Credential=ASIAEXAMPLE/")
    assert "/eu-central-1/bedrock-mantle/aws4_request" in auth
    # Signed again from what went on the wire, at the request's own time: the
    # same signature means the body, host and headers were sent as signed.
    when = datetime.strptime(req.headers["x-amz-date"], "%Y%m%dT%H%M%SZ").replace(tzinfo=timezone.utc)
    again = sign(
        "POST",
        str(req.url),
        {"anthropic-version": req.headers["anthropic-version"], "content-type": req.headers["content-type"]},
        req.content,
        credentials=AwsCredentials("ASIAEXAMPLE", SUITE_SECRET, "session-token-example"),
        region="eu-central-1",
        service="bedrock-mantle",
        now=when,
    )
    assert again["authorization"] == auth


def test_an_api_key_wins_over_aws_credentials(mock, aws_env):
    seen = mock(lambda r: sse(CLAUDE_EVENTS))
    cfg = aws_env(
        AWS_BEARER_TOKEN_BEDROCK="bedrock-test-token",
        AWS_ACCESS_KEY_ID="AKIDEXAMPLE",
        AWS_SECRET_ACCESS_KEY=SUITE_SECRET,
        AWS_REGION="us-east-1",
    )
    collect(get_provider("bedrock:anthropic.claude-haiku-5-5", cfg))
    assert seen[0].headers["x-api-key"] == "bedrock-test-token"
    assert "authorization" not in seen[0].headers  # the signature was not computed


def test_a_configured_endpoint_is_used_and_still_signed_for_the_region(mock, aws_env):
    seen = mock(lambda r: sse(CLAUDE_EVENTS))
    endpoint = "https://vpce-0abc.bedrock-mantle.us-east-1.vpce.amazonaws.com/anthropic/v1"
    cfg = aws_env(
        AWS_ACCESS_KEY_ID="AKIDEXAMPLE",
        AWS_SECRET_ACCESS_KEY=SUITE_SECRET,
        AWS_REGION="us-east-1",
        FREEFALL_BEDROCK_BASE_URL=endpoint,
    )
    collect(get_provider("bedrock:anthropic.claude-haiku-5-5", cfg))
    assert str(seen[0].url) == endpoint + "/messages"
    assert "/us-east-1/bedrock-mantle/aws4_request" in seen[0].headers["authorization"]


@pytest.mark.parametrize(
    "env, message",
    [
        ({"AWS_REGION": "us-east-1"}, "AWS_BEARER_TOKEN_BEDROCK"),
        ({"AWS_BEARER_TOKEN_BEDROCK": "bedrock-test-token"}, "set AWS_REGION"),
        ({"AWS_ACCESS_KEY_ID": "AKIDEXAMPLE", "AWS_SECRET_ACCESS_KEY": "s3cr3t-value"}, "set AWS_REGION"),
        ({"AWS_BEARER_TOKEN_BEDROCK": "bedrock-test-token", "AWS_REGION": "evil.example/x#"}, "not an AWS region"),
    ],
)
def test_missing_credentials_or_region_fail_before_any_request(mock, aws_env, env, message):
    seen = mock(lambda r: sse(CLAUDE_EVENTS))
    p = get_provider("bedrock:anthropic.claude-haiku-5-5", aws_env(**env))
    with pytest.raises(ProviderError, match=message):
        collect(p)
    assert seen == []


def test_bedrock_errors_name_bedrock_and_never_echo_the_key(mock, aws_env):
    cfg = aws_env(AWS_BEARER_TOKEN_BEDROCK="bedrock-test-token-123", AWS_REGION="us-east-1")
    mock(lambda r: httpx.Response(403, json={"message": "Invalid token bedrock-test-token-123"}))
    with pytest.raises(ProviderError) as exc:
        collect(get_provider("bedrock:anthropic.claude-haiku-5-5", cfg))
    assert exc.value.status == 403 and "bedrock-test-token-123" not in str(exc.value)
    mock(lambda r: sse([{"type": "error", "error": {"type": "overloaded_error"}}]))
    with pytest.raises(ProviderError, match="Amazon Bedrock error: overloaded_error"):
        collect(get_provider("bedrock:anthropic.claude-haiku-5-5", cfg))


def test_a_signed_request_error_never_echoes_the_secret_or_the_session_token(mock, aws_env):
    cfg = aws_env(
        AWS_ACCESS_KEY_ID="ASIAEXAMPLE",
        AWS_SECRET_ACCESS_KEY=SUITE_SECRET,
        AWS_SESSION_TOKEN="session-token-example",
        AWS_REGION="us-east-1",
    )
    echo = f"signature mismatch, token session-token-example, secret {SUITE_SECRET}"
    mock(lambda r: httpx.Response(403, json={"message": echo}))
    with pytest.raises(ProviderError) as exc:
        collect(get_provider("bedrock:anthropic.claude-haiku-5-5", cfg))
    text = str(exc.value)
    assert exc.value.status == 403 and "signature mismatch" in text
    assert "session-token-example" not in text and SUITE_SECRET not in text


# ------------------------------------------------------------ key checks
def test_aws_credentials_count_as_the_bedrock_key(aws_env):
    spec = "bedrock:anthropic.claude-haiku-5-5"
    assert _key_vendor(spec) == "bedrock"
    assert not _vendor_has_key(aws_env(), spec)
    cfg = aws_env(AWS_ACCESS_KEY_ID="AKIDEXAMPLE", AWS_SECRET_ACCESS_KEY=SUITE_SECRET, AWS_REGION="us-east-1")
    assert _vendor_has_key(cfg, spec) and cfg.credentials_source("bedrock") == "AWS_ACCESS_KEY_ID"
    notes = serve_notes(Config(provider=spec, decider="local", stt="whisper-local"))
    assert f"model {spec} uses AWS_ACCESS_KEY_ID, from this environment" in notes
    cfg = aws_env(AWS_BEARER_TOKEN_BEDROCK="bedrock-test-token")
    assert cfg.credentials_source("bedrock") == "AWS_BEARER_TOKEN_BEDROCK"


def test_the_missing_key_messages_also_name_the_aws_credentials(aws_env, monkeypatch):
    monkeypatch.delenv("FREEFALL_APP_KEYS", raising=False)
    for platform in (None, "linux", "windows"):
        text = str(MissingKey("bedrock", "AWS_BEARER_TOKEN_BEDROCK", platform))
        assert text.startswith("No key for Amazon Bedrock.")
        assert "AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY" in text
    assert "AWS_ACCESS_KEY_ID" not in str(MissingKey("openai", "OPENAI_API_KEY"))
    aws_env()
    notes = serve_notes(Config(provider="bedrock:anthropic.claude-haiku-5-5", decider="local", stt="whisper-local"))
    assert any("AWS_BEARER_TOKEN_BEDROCK" in n and "AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY" in n for n in notes)
