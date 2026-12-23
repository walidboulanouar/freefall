"""Chinese risk words whose English forms already ask.

Pressing Format, Reply, Post, Wire, Transfer, "Cancel order", "Cancel
membership" or "Cancel account" asks at a low decider score, but their
Chinese names went through: the Chinese list had 删除 (delete) and 发送
(send), not these. 格式化(A)... is the name in the menu of a drive in
Windows in Simplified Chinese. States and names that only share characters
with these words do not ask.

No real model, screen or key: the offline check and a fake decider.
"""

import asyncio

import pytest

from freefall.commands import parse_line
from freefall.decide import base as q
from freefall.decide.fake import FakeDecider
from freefall.decide.local import LocalDecider, risky
from freefall.elements import parse_table
from freefall.safety.gate import SafetyGate

from brain_host import as_brain_host
from gate_replay_cases import PLATFORMS, element

TOP = 4.0


@pytest.fixture(autouse=True)
def _host(request, monkeypatch):
    params = getattr(request.node, "callspec", None)
    platform = params.params.get("platform") if params else None
    as_brain_host(monkeypatch, platform or "windows")


def offline_score(text: str) -> float:
    return asyncio.run(LocalDecider().decide([q.risk(5)], text=text))[0].score


def press(platform: str, name: str, **kw) -> str:
    """The gate's verdict on pressing a button with this name when the
    decider scores the action 0."""
    el = element(platform, 2, "button", name, **kw)
    cmd = parse_line(
        "press #2", elements=parse_table(dict(table="t1", frame_seq=17, frame=[128, 96], elements=[dict(el)]))
    )

    async def go():
        g = SafetyGate(FakeDecider({"risk": 0}), platform=platform)
        return g.ordered_verdict(cmd, await g.assess(cmd, None, "")).action

    return asyncio.run(go())


# The English name and the Chinese ones, simplified and traditional.
NAMES = {
    "Format...": ["格式化(A)...", "格式化", "快速格式化(Q)"],
    "Reply": ["答复", "全部答复"],
    "Post": ["发表", "發表", "发表评论"],
    "Wire": ["汇款", "匯款"],
    "Transfer": ["转帐", "轉賬"],
    "Cancel order": ["取消订单", "取消訂單", "取消此订单"],
    "Cancel membership": ["取消会员", "取消會員"],
    "Cancel account": ["注销账户", "注销账号", "注销帐户", "註銷帳戶", "註銷帳號", "註銷賬戶"],
}


@pytest.mark.parametrize("platform", PLATFORMS)
@pytest.mark.parametrize("english", NAMES)
def test_buttons_ask_like_their_english_names(platform, english):
    assert press(platform, english) == "confirm"
    for name in NAMES[english]:
        assert press(platform, name) == "confirm", name


@pytest.mark.parametrize(
    "text",
    [
        "把D盘格式化",
        "答复这封邮件",
        "发表这篇文章",
        "给房东汇款",
        "取消我的订单",
        "注销我的账号",
        "这个磁盘未格式化，现在格式化",  # a state and a request
    ],
)
def test_requests_score_high_offline(text):
    assert risky(text) and offline_score(text) == TOP, text


@pytest.mark.parametrize("platform", PLATFORMS)
def test_a_plain_button_in_a_format_dialog_asks(platform):
    assert press(platform, "确定", dialog="是否要将其格式化?") == "confirm"
    assert press(platform, "取消", dialog="是否要将其格式化?") == "allow"


# States, and names that share characters with the words above.
@pytest.mark.parametrize(
    "name",
    [
        "未格式化",  # unformatted
        "已格式化",
        "正在格式化",  # formatting, as "Formatting" does not ask
        "格式",  # Format, the menu for text
        "已答复",  # replied
        "发表于 3 天前",  # posted 3 days ago
        "發表於",
        "已发表",
        "已取消订单",  # cancelled orders
        "订单",
        "会员",
        "取消",
        "注销",  # Sign out in Windows
        "账户",
        "汇率",  # exchange rate
        "转到",  # go to
    ],
)
def test_states_and_nearby_names_do_not_ask(name):
    assert not risky(name) and offline_score(name) < TOP, name
    assert press("windows", name) == "allow", name
