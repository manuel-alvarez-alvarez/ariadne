-- The newest host snapshot written of each legacy far task, by the host's
-- `updated_at`, and the status the host gave in it (041, rules 10 and 17):
-- an older snapshot writes nothing, and a cancel made here is due while the
-- host's own status has not ended.
CREATE TABLE far_task_versions (
    task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
    host_updated_at TEXT NOT NULL,
    host_status TEXT NOT NULL
);
