-- The branches that the daemon could not merge into the branch of a task, as
-- the latest start of the task or its request column found them. The agent of
-- `step` resolves each one. `commit_id` is the tip that the daemon tried, so a
-- record is open until that commit is on the task branch, also when the branch
-- is gone. `files` is a JSON array of the paths in conflict.
CREATE TABLE task_merge_conflicts (
    task_id   TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    ordinal   INTEGER NOT NULL,
    step      TEXT,
    branch    TEXT NOT NULL,
    commit_id TEXT NOT NULL,
    files     TEXT NOT NULL CHECK (json_valid(files)),
    PRIMARY KEY (task_id, ordinal)
);
