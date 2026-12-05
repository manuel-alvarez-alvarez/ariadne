-- A task that moved to this daemon from another host (037): the column it
-- starts on, and whether its branch starts afresh from the forge or the base.
CREATE TABLE task_moves (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
 step TEXT,
 fresh_branch INTEGER NOT NULL DEFAULT 1
);
-- The copy that a moved task left on its old worker (037). The source
-- cancels it there, when the worker answers, and never authorizes it.
CREATE TABLE revoked_task_copies (
 task_id TEXT NOT NULL,
 host TEXT NOT NULL,
 worker_id TEXT NOT NULL,
 created_at TEXT NOT NULL,
 PRIMARY KEY (task_id, host, worker_id)
);
