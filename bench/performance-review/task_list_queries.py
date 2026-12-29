#!/usr/bin/env python3
"""Time each query that GET /v1/tasks runs for one task, over every task.

  task_list_queries.py HOME_DIR/ariadne.db

It opens the database read-only, on one connection with the page cache of the
daemon, and prints the total time, the bytes read, and the plan of each query.
The queries are those of crates/ariadne-daemon/src/http/convert.rs:289.
"""
import sqlite3
import sys
import time

SUMS = "COALESCE(SUM(u.input_tokens),0), COALESCE(SUM(u.cached_input_tokens),0), COALESCE(SUM(u.output_tokens),0)"
PER_TASK = {
    "task_unplaced": "SELECT EXISTS(SELECT 1 FROM unplaced_tasks WHERE task_id = ?)",
    "source_task_reference": "SELECT * FROM source_task_references WHERE id = ?",
    "list_task_agents": "SELECT * FROM task_agents WHERE task_id = ? ORDER BY ordinal",
    "list_sessions": "SELECT * FROM agent_sessions WHERE task_id = ? ORDER BY id",
    "list_task_dependencies": "SELECT depends_on_task_id FROM task_dependencies WHERE task_id = ? ORDER BY 1",
    "task_stacked_on": "SELECT dep.id FROM task_stacked_starts s JOIN task_index dep ON dep.id = s.depends_on_task_id"
                       " WHERE s.task_id = ? AND dep.status <> 'finished' ORDER BY dep.id",
    "task_usage": f"SELECT s.task_agent_id, {SUMS} FROM agent_sessions s LEFT JOIN session_usage u ON u.session_id = s.id"
                  " WHERE s.task_id = ? AND s.task_agent_id IS NOT NULL GROUP BY s.task_agent_id ORDER BY 1",
    "task_pull_request": "SELECT * FROM task_pull_requests WHERE task_id = ?",
    "remote_task_context": "SELECT * FROM remote_task_contexts WHERE task_id = ?",
    "task_workflow": "SELECT workflow FROM task_workflows WHERE task_id = ?",
}
PER_AGENT = {
    "agent_skills": "SELECT s.* FROM task_agent_skills a JOIN skills s ON s.name = a.skill_name"
                    " WHERE a.agent_id = ? ORDER BY a.ordinal",
}


def size(rows):
    return sum(len(v) if isinstance(v, (str, bytes)) else 8 for row in rows for v in row)


db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
db.execute("PRAGMA cache_size = -65536")
tasks = [row[0] for row in db.execute("SELECT id FROM tasks ORDER BY id")]
agents = [row[0] for row in db.execute("SELECT id FROM task_agents ORDER BY task_id, ordinal")]
print(f"{len(tasks)} tasks, {len(agents)} agents")
if not tasks or not agents:
    raise SystemExit("the database has no task or no task agent to read")
total = 0
for queries, ids in ((PER_TASK, tasks), (PER_AGENT, agents)):
    for name, sql in queries.items():
        db.execute(sql, (ids[0],)).fetchall()
        read, began = 0, time.perf_counter()
        for one in ids:
            read += size(db.execute(sql, (one,)).fetchall())
        took = time.perf_counter() - began
        total += took
        plan = "; ".join(row[3] for row in db.execute("EXPLAIN QUERY PLAN " + sql, (ids[0],)))
        print(f"{name:24} {len(ids):5} calls {1000 * took:8.1f} ms {read / 1e6:7.2f} MB  {plan[:150]}")
print(f"total in SQLite: {1000 * total:.0f} ms")
