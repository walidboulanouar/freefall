"""Planner prompt lines for tasks with parts: end after open, a typed
address is not a loaded page, typing adds to a field, every part on screen
before done, and a Now line so "tomorrow" names a day."""

from datetime import datetime, timezone

from freefall.brain.prompt import now_line, system_prompt


def test_the_planner_prompt_carries_the_combined_lines():
    for kw in ({}, {"app_client": True}, {"elements": True, "platform": "windows"}):
        p = system_prompt(**kw)
        assert "After an open line, end your reply" in p
        assert "An address typed in the address bar is not a loaded page" in p
        assert "Typing adds to the text a field already holds; it never replaces it." in p
        assert "Before done, list every part of the task and confirm each on screen." in p
    assert "type #N adds to what field #N already holds" in system_prompt(elements=True)


def test_the_now_line_names_the_day_and_tomorrow():
    now = datetime(2026, 12, 27, 16, 5, tzinfo=timezone.utc)
    assert now_line(now) == (
        "Now: Sunday 27 December 2026, 16:05 UTC (tomorrow is Monday 28 December, the day after is Tuesday 29 December)."
    )
    assert now_line(datetime(2026, 12, 31, 23, 0, tzinfo=timezone.utc)).endswith(
        "(tomorrow is Friday 01 January, the day after is Saturday 02 January)."
    )


def test_the_now_line_names_the_day_after_tomorrow_across_a_month_end():
    # "the day after tomorrow" on 28 December is Wednesday 30 December, not
    # tomorrow's date (a run typed Dentist on the 29th and called it right).
    line = now_line(datetime(2026, 12, 28, 3, 39, tzinfo=timezone.utc))
    assert "tomorrow is Tuesday 29 December" in line
    assert "the day after is Wednesday 30 December" in line
    assert "the day after is Friday 01 January" in now_line(datetime(2026, 12, 30, 9, 0, tzinfo=timezone.utc))


def _frame():
    from freefall.types import Frame

    return Frame(jpeg=b"", width=100, height=100, t=0.0)


def _context(task, tasks_summary):
    from freefall.brain.prompt import build_context

    return build_context(
        task=task, frame=_frame(), turn=1, max_turns=5, held="", confirmed=[], feedback=[], tasks_summary=tasks_summary
    )


def test_an_inactive_pasted_task_body_stays_out_of_the_tasks_block():
    from freefall.tasks import TaskStore

    resume = "Tailor my resume\nJane Doe, 12 Privet Drive\n" + "Experience line. " * 40
    store = TaskStore()
    mine = store.add(resume)  # active, with its body pasted
    other = store.add("Book a table\nprivate pasted body")  # queued

    # The other task is active: the Tasks: block shows the paste's first line only.
    store.activate(other.id)
    ctx = _context(other.title, store.summary())
    assert f"#{mine.id} [queued] Tailor my resume" in ctx
    assert "Jane Doe" not in ctx and "Privet Drive" not in ctx

    # The active task's own body is kept whole in the Task: block.
    store.activate(mine.id)
    ctx = _context(store.active().title, store.summary())
    assert ctx.startswith(f"Task: {resume}")
    assert "Jane Doe, 12 Privet Drive" in ctx
    assert f"#{other.id} [queued] Book a table" in ctx and "private pasted body" not in ctx
