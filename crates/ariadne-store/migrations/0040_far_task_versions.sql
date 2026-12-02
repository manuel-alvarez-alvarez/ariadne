-- The newest host snapshot written of each legacy far task, by the host's
-- `updated_at` (041, rule 10): an older snapshot writes nothing.
CREATE TABLE far_task_versions (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
    host_updated_at TEXT NOT NULL
);
