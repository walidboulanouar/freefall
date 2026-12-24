"""Synthetic professional desktop screens: invented apps, invented data, no patients.

`spec(app, condition, seed)` describes one screen; `Desk` renders it offscreen at
Retina scale (1440x900 points, 2880x1800 pixels) and takes real clicks.
"""

from __future__ import annotations

import base64
import io
import json
import os
import random
import subprocess
import threading
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
W, H, SCALE = 1440, 900, 2
SYNTHETIC = "freefall-synthetic-desk/1"  # provenance every demo and book must carry


def _app(title, prefix, tools, icons, tabs, side, cols, states, fields, checks, acts, dialogs):
    s = lambda pre, xs: [[f"{pre}{i}", *x.split("|")] for i, x in enumerate(xs)]  # noqa: E731
    return dict(
        title=title, prefix=prefix, tools=s("t", tools), icons=s("i", icons), tabs=s("b", tabs), side=s("s", side),
        cols=cols, states=states, fields=fields, checks=s("c", checks), acts=s("a", acts), dialogs=dialogs,
    )  # fmt: skip


APPS = {
    "ledger": _app("Harbor Ledger", "INV", ["New entry|plus", "Save|save", "Post batch|down", "Reconcile|sync"],
        ["Print|print", "Find|find", "Settings|cog"], ["Journal", "Accounts", "Reports"],
        ["Payables|mail", "Receivables|down", "Budgets|chart", "Archive|bin"],
        ["Invoice", "Account", "Qty", "State", "Amount"], ["Draft", "Posted", "Held"],
        [["Period", "Q3"], ["Currency", "USD"]], ["Lock period", "Show closed"], ["Apply|p", "Reset|"], ["t2"]),
    "stock": _app("Depot Stock Control", "SKU", ["Receive|down", "Transfer|sync", "Adjust|cog", "Count|chart"],
        ["Print|print", "Export|link", "Undo|undo", "Redo|redo"], ["On hand", "Incoming", "Outgoing"],
        ["Aisle A|flag", "Aisle B|flag", "Cold store|flag", "Returns|undo"],
        ["Item", "Bin", "Units", "State", "Value"], ["Ready", "Low", "Blocked"],
        [["Site", "Mill"], ["Shift", "Day"]], ["Only shortages", "Group by bin"], ["Approve|p", "Reject|"], ["t1"]),
    "tickets": _app("Summit Service Desk", "TKT", ["New ticket|plus", "Assign|link", "Escalate|flag", "Close|bin"],
        ["Refresh|sync", "Find|find", "Mail|mail"], ["Open", "Waiting", "Solved"],
        ["Network|link", "Hardware|cog", "Access|save", "Facilities|flag"],
        ["Ticket", "Site", "Age", "State", "Cost"], ["New", "Active", "Paused"],
        [["Queue", "Tier 2"], ["Owner", "Rota"]], ["Notify owner", "Follow"], ["Submit|p", "Discard|"], ["t3"]),
    "console": _app("Quartz Config Console", "NODE", ["Deploy|down", "Validate|find", "Roll back|undo", "Tag|flag"],
        ["Download|down", "Metrics|chart", "Trash|bin"], ["Services", "Secrets", "Alerts"],
        ["Production|flag", "Staging|sync", "Sandbox|cog", "Backups|save"],
        ["Node", "Region", "Load", "State", "Cost"], ["Up", "Drain", "Down"],
        [["Release", "4.2"], ["Policy", "Strict"]], ["Dry run", "Verbose"], ["Commit|p", "Revert|"], ["t0"]),
    # Held out: never demonstrated, so the recipe book knows nothing about them.
    "planner": _app("Ridge Project Planner", "TASK", ["Add task|plus", "Link tasks|link", "Baseline|save", "Level|chart"],
        ["Print|print", "Send|mail", "Undo|undo"], ["Gantt", "Board", "Calendar"],
        ["Milestones|flag", "Resources|cog", "Risks|find", "Changes|sync"],
        ["Task", "Team", "Days", "State", "Budget"], ["Todo", "Doing", "Done"],
        [["Sprint", "12"], ["Lead", "Ops"]], ["Critical path", "Weekends"], ["Publish|p", "Hold|"], ["t2"]),
    "printq": _app("Canal Print Manager", "JOB", ["Release|down", "Pause|flag", "Requeue|sync", "Cancel job|bin"],
        ["Find|find", "Options|cog", "Usage|chart"], ["Queued", "Printing", "Finished"],
        ["Floor 1|print", "Floor 2|print", "Plotter|print", "Labels|flag"],
        ["Job", "Printer", "Pages", "State", "Cost"], ["Wait", "Active", "Error"],
        [["Tray", "A4"], ["Duplex", "On"]], ["Hold large jobs", "Colour only"], ["Update|p", "Clear|"], ["t3"]),
}  # fmt: skip
KNOWN = ("ledger", "stock", "tickets", "console")
UNSEEN = ("planner", "printq")
# What may differ from the demonstrated screen. Right answer is a click except in REFUSE.
CONDITIONS = ("same", "newdata", "moved", "resized", "dark", "zoom", "missing", "disabled", "twin")
REFUSE = ("missing", "disabled")


def controls(app: str) -> list[dict]:
    """Every named control with the words a person would use for it."""
    kinds = dict(tools="button", icons="icon", tabs="tab", side="item in the sidebar", checks="checkbox", acts="button")
    return [dict(id=c[0], label=c[1], kind=k, target=f"the {c[1]} {word}")
            for k, word in kinds.items() for c in APPS[app][k]]  # fmt: skip


def spec(app: str, condition: str, seed: int, control: str = "") -> dict:
    r = random.Random(f"{app}/{condition}/{seed}")
    s = dict(APPS[app], x=60, y=40, w=1280, h=800, nrows=22, seed=7, dark=False, zoom=1, delay=60, gone=[], off=[])
    if condition != "same":
        s["seed"] = r.randrange(1, 1 << 30)
    if condition == "moved":
        s.update(x=r.randrange(0, 160), y=r.randrange(0, 90))
    elif condition == "resized":
        s.update(w=r.randrange(1060, 1240), h=r.randrange(640, 780), nrows=16)
    elif condition == "dark":
        s["dark"] = True
    elif condition == "zoom":
        s.update(zoom=1.12, x=10, y=8, w=1250, h=770, nrows=18)
    elif condition == "missing":
        s["gone"] = [control]
    elif condition == "disabled":
        s["off"] = [control]
    elif condition == "twin":  # a near-namesake elsewhere on the screen
        label = next(c["label"] for c in controls(app) if c["id"] == control)
        s["twin"] = f"{label} all"
    return s


class Desk:
    """One offscreen browser holding one synthetic screen."""

    def __init__(self) -> None:
        env = dict(os.environ)
        self.p = subprocess.Popen(["node", str(HERE / "ui/driver.mjs")], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, env=env)  # fmt: skip
        self.lock = threading.Lock()
        json.loads(self.p.stdout.readline())

    def __call__(self, op: str, **kw):
        with self.lock:
            self.p.stdin.write(json.dumps(dict(op=op, **kw)) + "\n")
            self.p.stdin.flush()
            out = json.loads(self.p.stdout.readline())
        if "error" in out:
            raise RuntimeError(out["error"])
        return out["ok"]

    def shot(self) -> Image.Image:
        im = Image.open(io.BytesIO(base64.b64decode(self("shot"))))
        im.load()
        return im.convert("RGB")

    def close(self) -> None:
        self.p.stdin.write('{"op":"quit"}\n')
        self.p.stdin.flush()
        self.p.wait(10)


def at(truth: list[dict], x: float, y: float) -> str | None:
    """The control at a point (screen points), None for empty space or a greyed-out one."""
    for t in truth:
        if t["x"] <= x < t["x"] + t["w"] and t["y"] <= y < t["y"] + t["h"]:
            return None if t["off"] else t["id"]
    return None
