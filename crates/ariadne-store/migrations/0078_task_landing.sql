-- How a task lands, which is fixed at its creation. A task from before takes
-- the landing that its repository has now. The source of a far task keeps it
-- too, because a worker of an older release answers none.
DROP VIEW task_index;
ALTER TABLE tasks ADD COLUMN landing TEXT NOT NULL DEFAULT 'merge'
    CHECK (landing IN ('merge', 'pr'));
ALTER TABLE source_task_references ADD COLUMN landing TEXT NOT NULL DEFAULT 'merge'
    CHECK (landing IN ('merge', 'pr'));
UPDATE tasks SET landing = 'pr'
 WHERE repo_id IN (SELECT id FROM repositories WHERE landing = 'pr');
UPDATE source_task_references SET landing = 'pr'
 WHERE repo_id IN (SELECT id FROM repositories WHERE landing = 'pr');

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, NULLIF(goal_id, ''), repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed' ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, NULLIF(goal_id, ''), id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing
 FROM source_task_references;
