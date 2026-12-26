"""Spanish button names that send, delete, pay or subscribe.

"Confirmar transferencia", "Mover a la papelera", "Vaciar papelera",
"Reenviar", "Responder" and "Contratar" ask like their English versions
("Confirm transfer", "Move to Trash", "Empty Trash", "Forward", "Reply",
"Subscribe"). Names that only open a place ("Papelera", "Transferencias")
do not ask.

No real model, screen or key: the offline check and a fake decider.
"""

import asyncio

import pytest

from freefall.commands import parse_line
from freefall.decide.fake import FakeDecider
from freefall.decide.local import risky
from freefall.elements import parse_table
from freefall.safety.gate import SafetyGate

from brain_host import as_brain_host
from gate_replay_cases import PLATFORMS, element

ASKS = [
    "Confirmar transferencia",
    "Confirmar la transferencia",
    "Realizar transferencia",
    "Hacer una transferencia",
    "Mover a la papelera",
    "Vaciar papelera",
    "Vaciar la papelera",
    "Reenviar",
    "Responder",
    "Contratar",
    "Contratar plan",
]
PLACES = ["Papelera", "Transferencias", "Historial de transferencias", "Contratos", "Respuestas"]


def press(platform, name, decider):
    """The gate's verdict on a press of the button, before anyone is asked."""
    row = dict(element(platform, 7, "button", name))
    els = parse_table(dict(table="t1", frame_seq=17, frame=[128, 96], elements=[row]))
    cmd = parse_line("press #7", elements=els)

    async def go():
        g = SafetyGate(decider, platform=platform)
        return g.ordered_verdict(cmd, await g.assess(cmd, None, "")).action

    return asyncio.run(go())


@pytest.mark.parametrize("platform", PLATFORMS)
@pytest.mark.parametrize("low_model", [False, True], ids=["offline", "model says low risk"])
def test_spanish_buttons_that_act_ask(monkeypatch, platform, low_model):
    as_brain_host(monkeypatch, platform)
    for name in ASKS:
        decider = FakeDecider({"risk": 0}) if low_model else None
        assert press(platform, name, decider) == "confirm", name


@pytest.mark.parametrize("platform", PLATFORMS)
def test_spanish_names_of_places_do_not_ask(monkeypatch, platform):
    as_brain_host(monkeypatch, platform)
    for name in PLACES:
        assert press(platform, name, None) == "allow", name


def test_the_words_match_in_a_request_and_not_inside_other_words():
    assert risky("confirmar transferencia por $450.000")
    assert risky("RESPONDER")
    assert not risky("abre el historial de transferencias")
    assert not risky("abre la papelera")
