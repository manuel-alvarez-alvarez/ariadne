-- A step can have two gates now, and a task can wait on its step. The saved
-- steps keep their gates as a list, in the order of the document.
ALTER TABLE goal_steps ADD COLUMN gates TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(gates));
UPDATE goal_steps SET gates = json_array(gate) WHERE gate IS NOT NULL;
ALTER TABLE goal_steps DROP COLUMN gate;
ALTER TABLE remote_task_steps ADD COLUMN gates TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(gates));
UPDATE remote_task_steps SET gates = json_array(gate) WHERE gate IS NOT NULL;
ALTER TABLE remote_task_steps DROP COLUMN gate;

-- What a task in progress waits for on its step, after the agent passed it.
DROP VIEW task_index;
ALTER TABLE tasks ADD COLUMN wait TEXT CHECK (wait IN ('approval', 'subtasks'));

-- How the completion that the wait follows passed its gate, for the second
-- check of that gate at the approval. It means something only during the wait.
CREATE TABLE task_completions (
    task_id      TEXT PRIMARY KEY REFERENCES tasks (id) ON DELETE CASCADE,
    no_change    INTEGER NOT NULL,
    merge_commit TEXT
);

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed' ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing,
 CASE WHEN dependency_failure IS NULL THEN json_extract(cache,'$.wait') END
 FROM source_task_references;
