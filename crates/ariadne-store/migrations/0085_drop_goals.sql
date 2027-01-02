-- No goal and no plan document is left (goal-and-task-lifecycle, "No goal").
-- Migration 0084 made each goal a task with subtasks, so what these tables and
-- columns still hold has no reader.

-- The copy of a task of another daemon named a goal of that daemon. The goal
-- is a task with the same id there after its own upgrade, so the copy names it
-- as its parent. Its steps name their workflow, as those of each other task.
UPDATE remote_task_contexts
   SET parent = json_object('id', source_goal_id, 'title', source_title, 'step', 'plan')
 WHERE source_goal_id <> '' AND parent IS NULL;
INSERT OR IGNORE INTO task_workflows (task_id, workflow)
SELECT task_id, workflow FROM remote_task_contexts WHERE workflow <> '';

-- Whether the orchestrator started and then stopped answering, and not that it
-- never started (needs-attention, "Wedged flag of a give-up mark").
ALTER TABLE task_orchestrator_give_ups ADD COLUMN wedged INTEGER NOT NULL DEFAULT 0;

DROP TRIGGER dependency_reference;
DROP VIEW task_index;
DROP TRIGGER attention_goal_changed;
DROP TRIGGER task_goal_reference;
DROP TRIGGER goals_fleet_created;
DROP TRIGGER goals_fleet_moved;
DROP TRIGGER session_goal_reference;
DROP TRIGGER delete_goal_execution;
DROP INDEX source_tasks_goal;
DROP INDEX idx_tasks_goal;
DROP INDEX idx_sessions_goal_listing;
DROP INDEX idx_goals_repository;

DROP TABLE plan_approvals;
DROP TABLE plan_document_revisions;
DROP TABLE goal_steps;
DROP TABLE goals;

ALTER TABLE tasks DROP COLUMN goal_id;
ALTER TABLE tasks DROP COLUMN far_goal_id;
ALTER TABLE agent_sessions DROP COLUMN goal_id;
ALTER TABLE source_task_references DROP COLUMN goal_id;
ALTER TABLE remote_task_contexts DROP COLUMN source_goal_id;
ALTER TABLE remote_task_contexts DROP COLUMN source_title;
ALTER TABLE remote_task_contexts DROP COLUMN source_description;
DELETE FROM attention_source_versions WHERE kind = 'goal';

CREATE VIEW task_index AS SELECT * FROM tasks UNION ALL SELECT
 id, repo_id, json_extract(cache,'$.title'), json_extract(cache,'$.description'),
 CASE WHEN dependency_failure IS NOT NULL THEN 'failed'
      WHEN landing_hold IS NOT NULL AND cancel_requested <> 0 THEN 'cancelled'
      WHEN landing_hold IS NOT NULL THEN 'in_progress'
      ELSE json_extract(cache,'$.status') END, json_extract(cache,'$.branch'),
 NULL, COALESCE(json_extract(cache,'$.stalled'),0),
 json_extract(cache,'$.merge_commit'), json_extract(cache,'$.pr_url'),
 created_at, updated_at, json_extract(cache,'$.step'), host, id, stale, NULL,
 json_extract(cache,'$.title_source'), json_extract(cache,'$.title_session_id'), base_branch, landing,
 CASE WHEN dependency_failure IS NULL THEN json_extract(cache,'$.wait') END,
 parent_id, parent_step, subtask_ordinal, json_extract(cache,'$.issue_url')
 FROM source_task_references;
CREATE TRIGGER dependency_reference BEFORE INSERT ON task_dependencies
 WHEN NOT EXISTS(SELECT 1 FROM task_index WHERE id=NEW.task_id)
 OR NOT EXISTS(SELECT 1 FROM task_index WHERE id=NEW.depends_on_task_id)
 BEGIN SELECT RAISE(ABORT,'dependency needs an existing task'); END;
