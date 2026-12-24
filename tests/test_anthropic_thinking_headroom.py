"""Claude 5+ gets thinking headroom in the payload (#2971).

Claude 5 models think unless the request turns it off, and Anthropic counts
thinking against max_tokens: without headroom a 600-token planner turn can
spend the whole budget on thinking and return no commands ("the planner
returned no text"). Gemini and OpenRouter already add the same room;
Claude 3.x only thinks when asked and stays as it is.
"""

from freefall.providers.anthropic import THINKING_HEADROOM, build_payload


def test_claude5_payload_carries_the_headroom():
    assert build_payload("claude-haiku-5-5", [], [], 600)["max_tokens"] == 600 + THINKING_HEADROOM
    assert build_payload("claude-opus-5-5", [], [], 800)["max_tokens"] == 800 + THINKING_HEADROOM
    assert build_payload("claude-sonnet-5-6", [], [], 20)["max_tokens"] == 20 + THINKING_HEADROOM


def test_older_claudes_keep_their_budget():
    for model in ("claude-3-5-sonnet", "claude-3-7-sonnet-latest", "claude-sonnet-4-6", "claude-opus-4-1"):
        assert build_payload(model, [], [], 600)["max_tokens"] == 600, model
