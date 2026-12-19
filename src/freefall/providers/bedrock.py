"""Claude in Amazon Bedrock: the Anthropic Messages API on Bedrock's
`bedrock-mantle` endpoint, streamed (SSE) over httpx.

`bedrock:anthropic.claude-sonnet-5-5` sends the same request body as
`anthropic:claude-sonnet-5-5` to
https://bedrock-mantle.{region}.api.aws/anthropic/v1/messages, so the stream
is read by the Anthropic adapter. Model IDs carry Bedrock's `anthropic.`
prefix.

Credentials, first found (the order of AWS's own clients):

- AWS_BEARER_TOKEN_BEDROCK, an Amazon Bedrock API key, sent in the
  `x-api-key` header (as AWS's mantle examples do);
- AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY (with AWS_SESSION_TOKEN for
  temporary credentials): each request is signed with AWS Signature Version 4
  for the service `bedrock-mantle` (aws_sigv4.py, no AWS SDK). For a profile
  or SSO, export them first: `eval "$(aws configure export-credentials --format env)"`.

The region comes from AWS_REGION, else AWS_DEFAULT_REGION. There is no
default: the region decides where the screen frames go. `[base_urls] bedrock`
or FREEFALL_BEDROCK_BASE_URL replaces the endpoint, for another mantle
endpoint only (a VPC endpoint, say): signed requests still name the region
and the service `bedrock-mantle`.

Claude Fable 5.2 and Claude Mythos 5.2 are served only on Bedrock's
`bedrock-runtime` endpoint, which this adapter does not target.
"""

from __future__ import annotations

import json
import re
from typing import Any, AsyncIterator

from ._http import sse_json
from .anthropic import API_VERSION, AnthropicProvider
from .aws_sigv4 import AwsCredentials, sign
from .base import ProviderError

SERVICE = "bedrock-mantle"
# us-east-1, eu-central-2, ap-southeast-4, us-gov-west-1: checked before it
# becomes part of the endpoint's host name.
REGION = re.compile(r"[a-z]{2}(?:-[a-z]+)+-\d{1,2}")
NO_CREDENTIALS = (
    "no Amazon Bedrock credentials: set AWS_BEARER_TOKEN_BEDROCK (an Amazon Bedrock API key), "
    "or AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY (and AWS_SESSION_TOKEN for temporary credentials)"
)


def mantle_url(region: str) -> str:
    """The Messages API base URL of Claude in Amazon Bedrock for `region`."""
    return f"https://bedrock-mantle.{region}.api.aws/anthropic/v1"


class BedrockProvider(AnthropicProvider):
    label = "Amazon Bedrock"

    def __init__(
        self,
        model: str,
        *,
        bearer_token: str | None,
        credentials: AwsCredentials | None,
        region: str,
        base_url: str = "",
    ):
        self._region_ok = bool(REGION.fullmatch(region))
        self.region = region if self._region_ok else ""
        super().__init__(model, bearer_token, base_url or (mantle_url(self.region) if self.region else ""))
        self.name = f"bedrock:{model}"
        self._credentials = credentials
        self._bad_region = bool(region) and not self._region_ok

    def _require_credentials(self) -> None:
        if not self._key and self._credentials is None:
            raise ProviderError(NO_CREDENTIALS)
        if self._bad_region:
            raise ProviderError("AWS_REGION (or AWS_DEFAULT_REGION) is not an AWS region name, e.g. us-east-1")
        if not self.base_url or (not self._key and not self.region):
            # Signing needs the region even when the endpoint is set by hand.
            raise ProviderError("no AWS region for Amazon Bedrock: set AWS_REGION, e.g. us-east-1")

    def _events(self, payload: dict[str, Any]) -> AsyncIterator[dict[str, Any]]:
        url = f"{self.base_url}/messages"
        # Encoded here, not by httpx: a signed request must send exactly the
        # bytes whose hash was signed.
        body = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        headers = {"anthropic-version": API_VERSION, "content-type": "application/json"}
        if self._key:
            headers["x-api-key"] = self._key  # AWS's mantle examples: x-api-key, not Authorization: Bearer
        else:
            assert self._credentials is not None  # _require_credentials
            headers.update(
                sign("POST", url, headers, body, credentials=self._credentials, region=self.region, service=SERVICE)
            )
        return sse_json(
            url,
            headers=headers,
            payload=payload,
            content=body,
            timing=self.timing,
            base_url=self.base_url,
            model_spec=self.name,
        )


def create(model: str, config) -> BedrockProvider:
    return BedrockProvider(
        model,
        bearer_token=config.api_key("bedrock"),
        credentials=config.aws_credentials(),
        region=config.aws_region(),
        base_url=config.base_url("bedrock"),
    )
