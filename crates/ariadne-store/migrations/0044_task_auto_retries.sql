-- The automatic retries of a task that failed for a rate limit or a quiet agent (009).
-- `attempts` counts the retries scheduled; `due_at` is set while one waits and survives a restart.
CREATE TABLE task_auto_retries (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
 attempts INTEGER NOT NULL,
 due_at TEXT
);
