"""A failed note commit must not leak into the next write or poison _raw_notes."""

from __future__ import annotations

import sqlite3
from contextlib import closing

import pytest

from freefall.tasks import TaskStore


def test_failed_note_commit_is_not_retried_by_the_next_write(tmp_path):
    path = tmp_path / "tasks.sqlite"
    with closing(TaskStore(path)) as store:
        task = store.add("draft")
        store.db.execute("PRAGMA journal_mode=DELETE")
        store.db.execute("PRAGMA busy_timeout=0")
        # A reader in rollback-journal mode allows the insert but blocks its commit.
        with closing(TaskStore(path)) as reader:
            reader.db.execute("BEGIN")
            assert reader.notes(task.id) == []
            with pytest.raises(sqlite3.OperationalError, match="database is locked"):
                store.note_for(task.id, "failed")

        store.note("saved", task.id)

    with closing(TaskStore(path)) as reopened:
        assert reopened.notes(task.id) == ["saved"]


def test_failed_scrubbed_note_commit_does_not_poison_reused_note_id(tmp_path):
    path = tmp_path / "tasks.sqlite"
    with closing(TaskStore(path)) as store:
        task = store.add("draft")
        store.db.execute("PRAGMA journal_mode=DELETE")
        store.db.execute("PRAGMA busy_timeout=0")
        with closing(TaskStore(path)) as reader:
            reader.db.execute("BEGIN")
            assert reader.notes(task.id) == []
            with pytest.raises(sqlite3.OperationalError, match="database is locked"):
                store.note_for(task.id, 'type "failed-secret"')

        store.note("saved", task.id)
        assert store.notes(task.id) == ["saved"]

    with closing(TaskStore(path)) as reopened:
        assert reopened.notes(task.id) == ["saved"]
