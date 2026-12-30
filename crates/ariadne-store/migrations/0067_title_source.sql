-- NULL marks titles supplied by the user or an issue, including existing work.
DROP VIEW task_index;
ALTER TABLE goals ADD COLUMN title_source TEXT CHECK (title_source IN ('daemon', 'agent'));
ALTER TABLE goals ADD COLUMN title_session_id TEXT;
ALTER TABLE tasks ADD COLUMN title_source TEXT CHECK (title_source IN ('daemon', 'agent'));
-- A move can discard sessions. Keep the original naming session across copies.
ALTER TABLE tasks ADD COLUMN title_session_id TEXT;

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed' ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id')
 FROM source_task_references;
