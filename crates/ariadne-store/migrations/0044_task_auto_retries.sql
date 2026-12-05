-- The automatic retries of a task that failed for a rate limit or a quiet agent (009 rule 50).
-- `attempts` counts the retries scheduled; `due_at` is set while one waits and survives a restart.
CREATE TABLE task_auto_retries (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
 attempts INTEGER NOT NULL,
 due_at TEXT
);
-- What the orchestrator is owed about a retry until it is told, so a restart keeps it.
-- `claimed` is set as the prompt goes out and cleared where it never did.
CREATE TABLE task_auto_retry_notices (
 id TEXT PRIMARY KEY,
 task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
 attempt INTEGER NOT NULL,
 kind TEXT NOT NULL,
 of_total INTEGER NOT NULL,
 due_at TEXT,
 reason TEXT NOT NULL,
 claimed INTEGER NOT NULL DEFAULT 0
);
