-- The issue that a task with no parent came from. The source of a far task
-- reads it in the answer of its worker. A task from before came from none.
DROP VIEW task_index;
ALTER TABLE tasks ADD COLUMN issue_url TEXT;

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed' ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing,
 CASE WHEN dependency_failure IS NULL THEN json_extract(cache,'$.wait') END,
 NULL, NULL, NULL, json_extract(cache,'$.issue_url')
 FROM source_task_references;
