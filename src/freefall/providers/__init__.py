"""Provider registry: "vendor:model" -> Provider instance (lazy imports)."""

from __future__ import annotations

import importlib
import inspect
import re
from typing import Any

from ..config import Config, ConfigError, split_spec
from .base import Frame, Message, Provider, ProviderError, StreamTiming, ToolSpec

__all__ = ["get_provider", "VENDORS", "Provider", "Message", "Frame", "ToolSpec", "StreamTiming", "ProviderError"]

# A custom OpenAI-compatible vendor name ("my-gateway", "groq", "custom") as it
# appears before the colon in a provider spec. It must not look like a path or
# carry whitespace: it becomes part of env var names and error messages.
CUSTOM_VENDOR = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")

# vendor alias -> module name inside freefall.providers
VENDORS: dict[str, str] = {
    "openai": "openai_responses",
    "openai-responses": "openai_responses",
    "openai-realtime": "openai_realtime",
    "realtime": "openai_realtime",
    "anthropic": "anthropic",
    "claude": "anthropic",
    "gemini": "gemini",
    "google": "gemini",
    "gemini-live": "gemini_live",
    "gemini-computer-use": "gemini_computer_use",
    "openrouter": "openrouter",
    "deepseek": "deepseek",
    "vercel": "vercel",
    "openai-compatible": "openai_compatible",
    "ollama": "openai_compatible",
    "lmstudio": "openai_compatible",
    "vllm": "openai_compatible",
    "chatgpt": "chatgpt",
    "codex": "chatgpt",
    "fake": "fake",
}


def instantiate(module: Any, suffix: str, rest: str, config: Config, **extra: Any) -> Any:
    """Call module.create(rest, config) or fall back to a `*<suffix>` class."""
    create = getattr(module, "create", None)
    if callable(create):
        return create(rest, config, **extra) if extra else create(rest, config)
    for _, cls in inspect.getmembers(module, inspect.isclass):
        if cls.__module__ == module.__name__ and cls.__name__.endswith(suffix):
            params = inspect.signature(cls).parameters
            kwargs: dict[str, Any] = {}
            if "model" in params:
                kwargs["model"] = rest
            if "config" in params:
                kwargs["config"] = config
            kwargs.update({k: v for k, v in extra.items() if k in params})
            return cls(**kwargs)
    raise ValueError(f"{module.__name__} has no create() or *{suffix} class")


def spec_problem(spec: str, config: Config | None = None) -> str | None:
    """Why a provider spec can never make a provider (an unknown vendor, a
    vendor without a model), or None. Builds nothing and needs no key. With
    `config`, a custom vendor with a configured base URL is accepted."""
    vendor, model = split_spec(spec)
    if VENDORS.get(vendor) is None:
        custom_ok = (
            config is not None and CUSTOM_VENDOR.match(vendor) is not None and config.base_url_unchecked(vendor)
        )
        if not custom_ok:
            if config is not None and CUSTOM_VENDOR.match(vendor):
                return (
                    f"unknown provider vendor {vendor!r}; known: {', '.join(sorted(VENDORS))}, or a custom "
                    "OpenAI-compatible vendor with a base URL set (FREEFALL_<VENDOR>_BASE_URL or [base_urls])"
                )
            return f"unknown provider vendor {vendor!r}; known: {', '.join(sorted(VENDORS))}"
    if not model and vendor not in ("fake", "chatgpt", "codex"):  # chatgpt: = Codex's default model
        return f"provider spec {spec!r} needs a model, e.g. {vendor}:<model>"
    return None


def get_provider(spec: str, config: Config | None = None) -> Provider:
    config = config or Config()
    if why := spec_problem(spec, config):
        raise ConfigError(why)
    vendor, model = split_spec(spec)
    mod_name = VENDORS.get(vendor)
    custom = False
    if mod_name is None:
        # spec_problem accepted a custom vendor: a base URL is configured.
        mod_name, custom = "openai_compatible", True
    try:
        module = importlib.import_module(f"{__name__}.{mod_name}")
    except ModuleNotFoundError as exc:
        raise ConfigError(f"provider {vendor!r} is not available in this build ({exc.name})") from exc
    extra: dict[str, Any] = {"vendor": vendor} if mod_name == "openai_compatible" else {}
    if custom:
        extra["custom"] = True
    return instantiate(module, "Provider", model, config, **extra)
