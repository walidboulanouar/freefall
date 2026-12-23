import asyncio
from unittest.mock import AsyncMock

import pytest

from freefall.config import Config
from freefall.decide.base import addressed_to_agent
from freefall.decide.local import LocalDecider, risk_level
from freefall.instant import match, spoken_app_name
from freefall.server.session import Session


@pytest.mark.parametrize(
    "spoken, expected",
    [
        ("Открой в браузере гитап десктоп.", "Открой в браузере GitHub Desktop."),
        ("Открой GitHub десктоп", "Открой GitHub Desktop"),
        ("Запустите приложение Гугл Хром!", "Запустите приложение Google Chrome!"),
        ("Пожалуйста, открой сафари.", "Пожалуйста, открой Safari."),
        ("Найди ви эс код", "Найди VS Code"),
        ("Открой гитхаб дисктоп.", "Открой GitHub Desktop."),
        ("Открой Гуглохром.", "Открой Google Chrome."),
        ("Запусти Телеграмм.", "Запусти Telegram."),
        ("Запусти Фаерфокс.", "Запусти Firefox."),
        ("Открой Фигму.", "Открой Figma."),
        ("Открой Спотифой.", "Открой Spotify."),
    ],
)
def test_complete_spoken_app_names_are_normalized(spoken, expected):
    assert spoken_app_name(spoken) == expected


@pytest.mark.parametrize(
    "spoken",
    [
        "Напиши «открой гитхаб десктоп».",
        "Введи телеграм",
        "Не открывай сафари.",
        "Открой телеграм и напиши Анне.",
        "Открой неизвестное",
        "Открой папку гитхаб",
        "Открой сафари?",
        "Мы обсуждали сафари.",
    ],
)
def test_aliases_do_not_rewrite_dictation_or_ambiguous_requests(spoken):
    assert spoken_app_name(spoken) == spoken


@pytest.mark.parametrize(
    "spoken, kind, value",
    [
        ("Следующая вкладка.", "press", ("control", "tab")),
        ("Предыдущая вкладка!", "press", ("control", "shift", "tab")),
        ("Прокрути вверх", "scroll", -360),
        ("Прокрути вниз.", "scroll", 360),
        ("Увеличь масштаб", "press", ("control", "=")),
        ("Уменьши масштаб", "press", ("control", "-")),
        ("Открой Гитхаб Десктоп", "open", "GitHub Desktop"),
        ("Запусти гугл хром", "open", "Google Chrome"),
        ("Открой Telegram", "open", "Telegram"),
    ],
)
def test_russian_phrases_match_instant_commands(spoken, kind, value):
    intent = match(spoken)
    assert intent.kind == kind
    if kind == "press":
        assert intent.keys == value
    elif kind == "scroll":
        assert intent.dy == value
    else:
        assert intent.text == value


@pytest.mark.parametrize(
    "spoken",
    [
        "Прокрути вниз и нажми Купить",
        "Не прокрути вниз",
        "Следующая вкладка?",
        "Открой телеграм и напиши Анне.",
        "Она сказала: открой телеграм",
    ],
)
def test_non_atomic_russian_requests_are_not_instant(spoken):
    assert match(spoken) is None


def test_dictated_russian_text_is_typed_without_alias_rewriting():
    intent = match('type "Следующая вкладка"')
    assert intent.kind == "type"
    assert intent.text == "Следующая вкладка"


@pytest.mark.parametrize(
    "spoken, expected",
    [
        ("Открой календарь и покажи встречи на завтра.", True),
        ("Пожалуйста, найдите GitHub Desktop.", True),
        ("Следующая вкладка.", True),
        ("Не открывай календарь.", False),
        ("Она сказала: открой календарь.", False),
        ("Встретимся завтра.", False),
    ],
)
def test_local_decider_recognizes_russian_requests(spoken, expected):
    (answer,) = asyncio.run(LocalDecider().decide([addressed_to_agent()], text=spoken))
    assert (answer.probability >= 0.5) is expected


@pytest.mark.parametrize("spoken", ["Отправь письмо", "Удалить", "Оплатите заказ", "Введи пароль"])
def test_russian_sensitive_actions_remain_high_risk(spoken):
    assert risk_level(spoken) == 4


def test_session_normalizes_final_spoken_app_name_before_dispatch():
    async def run():
        session = Session(Config())
        session.start = AsyncMock()
        await session.listen(b"", transcript="Открой в браузере гитап десктоп.")
        session.start.assert_awaited_once_with("Открой в браузере GitHub Desktop.", user=True)

    asyncio.run(run())
