#!/usr/bin/env python3
"""Make a temporary Ariadne home from a read-only copy of a daemon database.

The source is opened with mode=ro and copied with the SQLite backup API. The
copy, and never the source, is then scrubbed and can be grown:

  * no forge integration and no webhook tunnel is enabled;
  * no host but `local` stays, and every gateway key goes;
  * no goal, task or session is left that the scheduler would act on.

  make_home.py --home /tmp/x/home [--tasks 1200] [--goals 205] [--kind goal]
"""
import argparse
import hashlib
import os
import pathlib
import sqlite3
import time

B32 = "0123456789abcdefghjkmnpqrstvwxyz"
# The tables of a cloned task and of a cloned goal, each with the column that
# picks its rows. A task needs its remote context first: a trigger checks it.
TASK_TABLES = {
    "remote_task_contexts": "task_id", "tasks": "id", "task_agents": "task_id",
    "task_agent_skills": "agent_id", "agent_sessions": "task_id", "session_usage": "session_id",
    "task_transitions": "task_id", "task_workflows": "task_id", "remote_task_steps": "task_id",
}
GOAL_TABLES = {"goals": "id", "goal_repositories": "goal_id", "goal_steps": "goal_id"}
# Unique columns that a clone leaves empty.
UNIQUE = ("origin_task_id", "origin_goal_id", "internal_session_id")


def backup(source, target):
    # A read-only URI connection cannot write a page of the source.
    src = sqlite3.connect(f"file:{source}?mode=ro", uri=True)
    dst = sqlite3.connect(target)
    src.backup(dst)
    src.close()
    os.chmod(target, 0o600)
    return dst


def columns(db, table):
    return [row[1] for row in db.execute(f'PRAGMA table_info("{table}")')]


def scrub(db):
    now = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())
    db.execute("UPDATE forge_integrations SET enabled = 0, webhook_id = NULL, webhook_secret = NULL,"
               " webhook_url = NULL, webhook_state = 'polling'")
    db.execute("UPDATE forge_settings SET tunnel_enabled = 0, tunnel_channel = NULL")
    db.execute("DELETE FROM hosts WHERE name != 'local'")
    db.execute("DELETE FROM default_decision_model")
    db.execute("DELETE FROM ai_permission_settings")
    db.execute("DELETE FROM ai_gateways")
    db.execute("DELETE FROM installed_agents")
    # The set that a source daemon sent: the daemon downloads what is missing.
    db.execute("DELETE FROM synced_agent_set")
    db.execute("DELETE FROM task_auto_retries")
    db.execute("UPDATE pull_requests SET review_asked = 0, babysit_asked = 0")
    db.execute("UPDATE agent_sessions SET status = 'exited', attention_reason = NULL, place = NULL,"
               " ended_at = COALESCE(ended_at, ?) WHERE status != 'exited'", (now,))
    db.execute("UPDATE tasks SET status = 'cancelled' WHERE status NOT IN ('finished', 'cancelled')")
    db.execute("UPDATE goals SET status = 'completed' WHERE status NOT IN ('completed', 'cancelled')")


def renamed(old, number):
    """`old`, a ULID, with its random part taken from `old` and `number`."""
    digest = int.from_bytes(hashlib.sha256(f"{old}{number}".encode()).digest(), "big")
    return old[:10] + "".join(B32[digest >> 5 * i & 31] for i in range(16))


def clone(db, tables, ids, number):
    """Copy every row of `tables` that names one of `ids`, under new ids."""
    for table, key in tables.items():
        names = columns(db, table)
        marks = ",".join("?" * len(ids))
        rows = db.execute(f'SELECT * FROM "{table}" WHERE "{key}" IN ({marks})', list(ids)).fetchall()
        out = []
        for row in rows:
            row = [ids.get(value, value) if isinstance(value, str) else value for value in row]
            if table == "task_transitions":
                row[names.index("id")] = renamed(row[names.index("id")], number)
            for unique in UNIQUE:
                if unique in names:
                    row[names.index(unique)] = None
            out.append(row)
        db.executemany(f'INSERT INTO "{table}" VALUES ({",".join("?" * len(names))})', out)


KINDS = {
    "mixed": "1 = 1",
    "goal": "goal_id IN (SELECT id FROM goals)",
    "goalless": "goal_id IS NULL OR id IN (SELECT task_id FROM remote_task_contexts)",
}


def grow(db, tasks, goals, kind):
    number = 1000
    base = [row[0] for row in db.execute(f"SELECT id FROM tasks WHERE {KINDS[kind]} ORDER BY id")]
    have = db.execute("SELECT COUNT(*) FROM tasks").fetchone()[0]
    if have < tasks and not base:
        raise SystemExit(f"the source has no {kind} task to clone; use another --kind or another --source")
    while have < tasks:
        for old in base:
            if have >= tasks:
                break
            number += 1
            ids = {old: renamed(old, number)}
            for (agent,) in db.execute("SELECT id FROM task_agents WHERE task_id = ?", (old,)):
                ids[agent] = renamed(agent, number)
            for (session,) in db.execute("SELECT id FROM agent_sessions WHERE task_id = ?", (old,)):
                ids[session] = renamed(session, number)
            clone(db, TASK_TABLES, ids, number)
            have += 1
    base = [row[0] for row in db.execute("SELECT id FROM goals ORDER BY id")]
    have = len(base)
    if have < goals and not base:
        raise SystemExit("the source has no goal to clone; use another --source")
    while have < goals:
        for old in base:
            if have >= goals:
                break
            number += 1
            clone(db, GOAL_TABLES, {old: renamed(old, number)}, number)
            have += 1


def fail_one_task(db):
    changed = db.execute("UPDATE tasks SET status = 'failed' WHERE id = (SELECT id FROM tasks WHERE goal_id IS NOT NULL"
                         " AND id NOT IN (SELECT task_id FROM remote_task_contexts) ORDER BY id DESC LIMIT 1)").rowcount
    if changed != 1:
        raise SystemExit("--failed-task needs a task with a goal of this daemon, and the source has none")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", default=os.path.expanduser("~/.ariadne"))
    parser.add_argument("--home", required=True)
    parser.add_argument("--tasks", type=int, default=0)
    parser.add_argument("--goals", type=int, default=0)
    parser.add_argument("--kind", choices=KINDS, default="mixed",
                        help="the tasks to clone: with a goal of this daemon, without one, or both")
    parser.add_argument("--failed-task", action="store_true",
                        help="leave one failed task, which `browser_bench.mjs app` edits")
    parser.add_argument("--telemetry", action="store_true", help="copy telemetry.db too")
    args = parser.parse_args()
    home = pathlib.Path(args.home).resolve()
    if home.exists() and any(home.iterdir()):
        raise SystemExit(f"{home} is not empty")
    home.mkdir(parents=True, exist_ok=True)
    home.chmod(0o700)

    try:
        build(args, home)
    except BaseException:
        # A copy that is not ready must not stay: it can still hold work.
        for name in ("ariadne.db", "ariadne.db-wal", "ariadne.db-shm"):
            (home / name).unlink(missing_ok=True)
        raise


def build(args, home):
    db = backup(pathlib.Path(args.source, "ariadne.db"), home / "ariadne.db")
    db.execute("PRAGMA foreign_keys = OFF")
    scrub(db)
    grow(db, args.tasks, args.goals, args.kind)
    if args.failed_task:
        fail_one_task(db)
    db.commit()
    bad = db.execute("PRAGMA foreign_key_check").fetchall()
    if bad:
        raise SystemExit(f"the grown copy has {len(bad)} broken references: {bad[:3]}")
    counts = {t: db.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
              for t in ("goals", "tasks", "agent_sessions", "agent_events", "relay_outputs")}
    left = {
        "enabled integrations": "SELECT COUNT(*) FROM forge_integrations WHERE enabled = 1",
        "enabled tunnel": "SELECT COUNT(*) FROM forge_settings WHERE tunnel_enabled = 1",
        "named hosts": "SELECT COUNT(*) FROM hosts WHERE name != 'local'",
        "open goals": "SELECT COUNT(*) FROM goals WHERE status IN ('planning', 'active')",
        "open tasks": "SELECT COUNT(*) FROM tasks WHERE status IN ('pending', 'ready', 'in_progress')",
        "live sessions": "SELECT COUNT(*) FROM agent_sessions WHERE status != 'exited'",
    }
    left = {name: db.execute(sql).fetchone()[0] for name, sql in left.items()}
    db.close()
    if any(left.values()):
        raise SystemExit(f"the copy still holds work: {left}")
    if args.telemetry:
        backup(pathlib.Path(args.source, "telemetry.db"), home / "telemetry.db").close()
    # The other scripts work only on a home with this file.
    (home / ".performance-review").touch()
    (home / "config.toml").write_text(
        'tcp_listen = "127.0.0.1:17676"\n'
        'gh_bin = "/sandbox/bin/gh"\n'
        'webhook_public_url = "http://127.0.0.1:9"\n'
        'acp_registry_url = "http://127.0.0.1:9/registry.json"\n'
        'prevent_sleep = false\n'
        'session_place = "none"\n'
    )
    print("rows:", counts)
    print("work left for the scheduler and the forge:", left)


if __name__ == "__main__":
    main()
