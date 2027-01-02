-- A far task can be a subtask. The source keeps its parent, its fan-out step
-- and its place on the reference, as `tasks` does for a local subtask. The
-- parent is a task of this daemon or a far task, so no foreign key names it.
DROP VIEW task_index;
ALTER TABLE source_task_references ADD COLUMN parent_id TEXT;
ALTER TABLE source_task_references ADD COLUMN parent_step TEXT;
ALTER TABLE source_task_references ADD COLUMN subtask_ordinal INTEGER;
CREATE INDEX source_tasks_parent ON source_task_references (parent_id);

-- The squash of a finished far subtask that the worktree of its parent does
-- not have yet. Null where there is none to take. Else it is the reason of the
-- last merge that did not go through, empty before the first one.
ALTER TABLE source_task_references ADD COLUMN landing_hold TEXT;
-- What the agent of the fan-out step was told last of this far subtask: the
-- key of a failure or of a blocked merge. A far subtask has no transitions.
ALTER TABLE source_task_references ADD COLUMN told TEXT;

-- The parent of a worker copy, as JSON: the id, the title and the step on the
-- source. The worker has no task for it.
ALTER TABLE remote_task_contexts ADD COLUMN parent TEXT CHECK (parent IS NULL OR json_valid(parent));

-- A far subtask with a squash to take is in progress at the source, or
-- cancelled where the source cancelled it meanwhile.
CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed'
      WHEN landing_hold IS NOT NULL AND cancel_requested <> 0 THEN 'cancelled'
      WHEN landing_hold IS NOT NULL THEN 'in_progress'
      ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing,
 CASE WHEN dependency_failure IS NULL THEN json_extract(cache,'$.wait') END,
 parent_id, parent_step, subtask_ordinal, json_extract(cache,'$.issue_url')
 FROM source_task_references;
