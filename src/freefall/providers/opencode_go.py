"""OpenCode Go: one key, many labs' models, through an OpenAI-compatible API.

Spec `opencode-go:<model>`, e.g. `opencode-go:deepseek-v4.1-flash`.
OpenCode Go serves Chat Completions at
https://opencode.ai/inference/go/openai/v1 and requires the
`x-opencode-session` routing header on every request. The key comes from
OPENCODE_API_KEY (or a `[keys]` override).
"""

from __future__ import annotations

import uuid
from typing import Sequence

from ..commands import NORM1000
from .base import Frame, Message, ProviderError
from .openai_compatible import OpenAICompatibleProvider

BASE_URL = "https://opencode.ai/inference/go/openai/v1"
KEY_ENV = "OPENCODE_API_KEY"
SESSION_HEADER = "x-opencode-session"


class OpenCodeGoProvider(OpenAICompatibleProvider):
    vendor = "opencode-go"

    def __init__(self, model: str, api_key: str | None, base_url: str):
        super().__init__(model, api_key, base_url)
        # DeepSeek Flash lands vertically on the 0-1000 grid more reliably
        # than on raw pixels (same convention as the direct DeepSeek provider).
        if "deepseek" in model.lower():
            self.coordinate_space = NORM1000
        # OpenCode Go requires a per-conversation routing id. A provider is one
        # planning conversation, so keep the id stable for its requests.
        self._session_id = uuid.uuid4().hex

    def headers(self) -> dict[str, str]:
        if not self._key:
            raise ProviderError(f"no OpenCode Go API key (set {KEY_ENV})")
        h = super().headers()
        h[SESSION_HEADER] = self._session_id
        return h

    def payload(self, messages: list[Message], images: Sequence[Frame], max_tokens: int) -> dict:
        p = super().payload(messages, images, max_tokens)
        if "deepseek" in self.model.lower():
            # DeepSeek thinking delays the first command and can consume
            # max_tokens before any command line is written.
            p["thinking"] = {"type": "disabled"}
        return p


def create(model: str, config) -> OpenCodeGoProvider:
    return OpenCodeGoProvider(model, config.api_key("opencode-go"), config.base_url("opencode-go"))
