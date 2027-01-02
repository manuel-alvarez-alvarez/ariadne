-- A subtask names its parent, the fan-out step of that parent that it belongs
-- to, and its place among the subtasks of that parent, in the order of their
-- creation. Each is null for a task with no parent.
DROP VIEW task_index;
ALTER TABLE tasks ADD COLUMN parent_id TEXT REFERENCES tasks (id);
ALTER TABLE tasks ADD COLUMN parent_step TEXT;
ALTER TABLE tasks ADD COLUMN subtask_ordinal INTEGER;
CREATE INDEX idx_tasks_parent ON tasks (parent_id);

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed' ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing,
 CASE WHEN dependency_failure IS NULL THEN json_extract(cache,'$.wait') END,
 NULL, NULL, NULL
 FROM source_task_references;

-- The saved steps of a task hold the subflow of each fan-out step too. A step
-- of a subflow names the fan-out step that holds it: the ids from the list of
-- the task down to that step, with `/` between them. A step of the list of the
-- task names none. A subtask copies the subflow of its fan-out step as its own
-- list.
CREATE TABLE remote_task_steps_new (
    task_id     TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    fan_out     TEXT NOT NULL DEFAULT '',
    ordinal     INTEGER NOT NULL,
    id          TEXT NOT NULL,
    title       TEXT NOT NULL,
    description TEXT NOT NULL,
    skills      TEXT NOT NULL CHECK (json_valid(skills)),
    ranks       TEXT NOT NULL CHECK (json_valid(ranks)),
    session     TEXT,
    gates       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(gates)),
    PRIMARY KEY (task_id, fan_out, ordinal),
    UNIQUE (task_id, fan_out, id)
);
INSERT INTO remote_task_steps_new
    (task_id, ordinal, id, title, description, skills, ranks, session, gates)
SELECT task_id, ordinal, id, title, description, skills, ranks, session, gates
  FROM remote_task_steps;
DROP TABLE remote_task_steps;
ALTER TABLE remote_task_steps_new RENAME TO remote_task_steps;

-- The failure of a subtask that the agent of its fan-out step was told, by the
-- transition that failed the subtask. One row is one message.
CREATE TABLE subtask_failure_notices (
    transition_id TEXT PRIMARY KEY REFERENCES task_transitions (id) ON DELETE CASCADE,
    told_at       TEXT NOT NULL
);

-- The task whose orchestrator could not start while the task waited for its
-- subtasks. The daemon starts that agent no more, and the task keeps its wait.
CREATE TABLE task_orchestrator_give_ups (
    task_id     TEXT PRIMARY KEY REFERENCES tasks (id) ON DELETE CASCADE,
    given_up_at TEXT NOT NULL
);
