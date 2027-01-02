-- Each goal becomes a task with no parent, and each task of a goal a subtask
-- of that task (goal-and-task-lifecycle, "Goal at the upgrade", "Task of a goal
-- at the upgrade"). A task from a goal keeps the id of the goal.

-- A goal in planning gives a cancelled task and a new task on `specification`.
-- The open makes the new task, which needs the parser and the seeded workflow,
-- and removes the row in the same transaction.
CREATE TABLE goal_replacements (
    goal_id TEXT PRIMARY KEY REFERENCES tasks (id) ON DELETE CASCADE,
    task_id TEXT NOT NULL,
    model   TEXT NOT NULL,
    effort  TEXT
);

-- A workflow of the user under the reserved name takes the first free name
-- after it (workflows, "Workflow of the user under the reserved name at the
-- upgrade"). The open writes the new name in its document.
CREATE TABLE reserved_workflow (name TEXT NOT NULL);
INSERT INTO reserved_workflow
WITH RECURSIVE free(n) AS (
    SELECT 2
    UNION ALL
    SELECT n + 1 FROM free WHERE EXISTS (SELECT 1 FROM workflows WHERE name = 'plan-build-' || n)
)
SELECT 'plan-build-' || MAX(n) FROM free
 WHERE EXISTS (SELECT 1 FROM workflows WHERE name = 'plan-build')
HAVING COUNT(*) > 0;

UPDATE workflows SET name = (SELECT name FROM reserved_workflow)
 WHERE name = 'plan-build' AND EXISTS (SELECT 1 FROM reserved_workflow);
UPDATE repositories SET default_workflow = (SELECT name FROM reserved_workflow)
 WHERE default_workflow = 'plan-build' AND EXISTS (SELECT 1 FROM reserved_workflow);
UPDATE goals SET workflow = (SELECT name FROM reserved_workflow)
 WHERE workflow = 'plan-build' AND EXISTS (SELECT 1 FROM reserved_workflow);
UPDATE task_workflows
   SET workflow = (SELECT name FROM reserved_workflow) || substr(workflow, length('plan-build') + 1)
 WHERE (workflow = 'plan-build' OR workflow LIKE 'plan-build/%')
   AND EXISTS (SELECT 1 FROM reserved_workflow);
UPDATE remote_task_contexts
   SET workflow = (SELECT name FROM reserved_workflow) || substr(workflow, length('plan-build') + 1)
 WHERE (workflow = 'plan-build' OR workflow LIKE 'plan-build/%')
   AND EXISTS (SELECT 1 FROM reserved_workflow);
DROP TABLE reserved_workflow;

-- The moment of the upgrade, and the time part of an id made at it: each row
-- that the upgrade writes at the end of a history sorts after that history.
CREATE TABLE upgrade_clock (at TEXT NOT NULL, ms INTEGER NOT NULL, id_time TEXT NOT NULL);
INSERT INTO upgrade_clock (at, ms, id_time)
SELECT strftime('%Y-%m-%dT%H:%M:%fZ', j), CAST(round((j - 2440587.5) * 86400000) AS INTEGER), ''
  FROM (SELECT julianday('now') AS j);
UPDATE upgrade_clock SET id_time = (
    SELECT group_concat(digit, '') FROM (
        SELECT substr('0123456789abcdefghjkmnpqrstvwxyz', ((ms >> (45 - 5 * n)) & 31) + 1, 1) AS digit
          FROM (WITH RECURSIVE place(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM place WHERE n < 9)
                SELECT n FROM place)
         ORDER BY n));

-- The goals to convert. Each one has a repository: its own, else the one of
-- its first task, else one that exists.
CREATE TABLE converted_goals (
    id          TEXT PRIMARY KEY,
    repo_id     TEXT NOT NULL,
    agent_id    TEXT NOT NULL,
    new_task_id TEXT
);
INSERT INTO converted_goals (id, repo_id, agent_id, new_task_id)
SELECT id, repo_id, substr(id, 1, 10) || lower(hex(randomblob(8))),
       CASE WHEN status = 'planning'
            THEN (SELECT id_time FROM upgrade_clock) || lower(hex(randomblob(8))) END
  FROM (SELECT g.id, g.status, COALESCE(
                   g.repository_id,
                   (SELECT t.repo_id FROM tasks t WHERE t.goal_id = g.id ORDER BY t.created_at, t.id LIMIT 1),
                   (SELECT MIN(r.id) FROM repositories r)) AS repo_id
          FROM goals g)
 WHERE repo_id IS NOT NULL;

INSERT INTO tasks (id, goal_id, repo_id, title, description, status, step, wait, branch,
                   created_at, updated_at, title_source, title_session_id, base_branch, landing,
                   issue_url)
SELECT g.id, NULL, c.repo_id, g.title,
       CASE WHEN plan.text IS NULL THEN g.description
            WHEN g.description = '' THEN plan.text
            ELSE g.description || char(10) || char(10) || plan.text END,
       CASE g.status WHEN 'active' THEN 'in_progress' WHEN 'completed' THEN 'finished' ELSE 'cancelled' END,
       'plan',
       CASE g.status WHEN 'active' THEN 'subtasks' END,
       '', g.created_at,
       CASE g.status WHEN 'planning' THEN (SELECT at FROM upgrade_clock) ELSE g.updated_at END,
       g.title_source, g.title_session_id, g.base_branch, r.landing,
       g.issue_url
  FROM converted_goals c
  JOIN goals g ON g.id = c.id
  JOIN repositories r ON r.id = c.repo_id
  LEFT JOIN plan_document_revisions plan ON plan.goal_id = g.id AND plan.revision = COALESCE(
           (SELECT a.revision FROM plan_approvals a WHERE a.goal_id = g.id),
           (SELECT MAX(p.revision) FROM plan_document_revisions p WHERE p.goal_id = g.id));

-- The one fixed step, whose subflow is the columns of the goal (workflows,
-- "Steps of a task from a goal").
INSERT INTO task_workflows (task_id, workflow) SELECT id, 'plan-build' FROM converted_goals;
INSERT INTO remote_task_steps (task_id, ordinal, id, title, description, skills, ranks)
SELECT id, 0, 'plan', 'Plan', '', '["orchestration"]', '[]' FROM converted_goals;
INSERT INTO remote_task_steps
    (task_id, fan_out, ordinal, id, title, description, skills, ranks, session, gates)
SELECT s.goal_id, 'plan', s.ordinal, s.id, s.title, s.description, s.skills, s.ranks, s.session, s.gates
  FROM goal_steps s JOIN converted_goals c ON c.id = s.goal_id;

-- The orchestrator of the goal is the agent of that step.
INSERT INTO task_agents (id, task_id, step, ordinal, model, effort)
SELECT c.agent_id, c.id, 'plan', 0, g.model, g.effort
  FROM converted_goals c JOIN goals g ON g.id = c.id
 WHERE g.orchestrated = 1;
INSERT INTO task_agent_skills (agent_id, skill_name, ordinal)
SELECT c.agent_id, 'orchestration', 0
  FROM converted_goals c JOIN goals g ON g.id = c.id
 WHERE g.orchestrated = 1;

-- What the history of each such task says of its state.
INSERT INTO task_transitions
    (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step)
SELECT k.id_time || '0' || lower(substr(hex(randomblob(8)), 2)), g.id, 'ready', 'in_progress',
       'daemon', 'The upgrade made this task from a goal.', g.created_at, NULL, 'plan'
  FROM converted_goals c JOIN goals g ON g.id = c.id CROSS JOIN upgrade_clock k;
INSERT INTO task_transitions
    (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step)
SELECT k.id_time || '1' || lower(substr(hex(randomblob(8)), 2)), g.id, 'in_progress',
       CASE g.status WHEN 'active' THEN 'in_progress' WHEN 'completed' THEN 'finished' ELSE 'cancelled' END,
       'daemon',
       CASE g.status
            WHEN 'active' THEN 'The upgrade passed this step: the plan of the goal was approved.'
            WHEN 'completed' THEN 'The goal was complete before the upgrade.'
            WHEN 'cancelled' THEN 'The goal was cancelled before the upgrade.'
            ELSE 'The upgrade ended the planning of this goal. Task ' || c.new_task_id || ' replaces it.' END,
       CASE g.status WHEN 'planning' THEN k.at WHEN 'active' THEN k.at ELSE g.updated_at END,
       'plan', 'plan'
  FROM converted_goals c JOIN goals g ON g.id = c.id CROSS JOIN upgrade_clock k;

INSERT INTO goal_replacements (goal_id, task_id, model, effort)
SELECT g.id, c.new_task_id, g.model, g.effort
  FROM converted_goals c JOIN goals g ON g.id = c.id
 WHERE g.status = 'planning';

-- Each task of a goal keeps its columns and the workflow name of its goal. The
-- copy of a task of another daemon names a goal of that daemon, and stays.
INSERT OR IGNORE INTO task_workflows (task_id, workflow)
SELECT t.id, g.workflow
  FROM tasks t JOIN converted_goals c ON c.id = t.goal_id JOIN goals g ON g.id = c.id;
INSERT INTO remote_task_steps
    (task_id, ordinal, id, title, description, skills, ranks, session, gates)
SELECT t.id, s.ordinal, s.id, s.title, s.description, s.skills, s.ranks, s.session, s.gates
  FROM tasks t
  JOIN converted_goals c ON c.id = t.goal_id
  JOIN goal_steps s ON s.goal_id = c.id
 WHERE NOT EXISTS (SELECT 1 FROM remote_task_steps r WHERE r.task_id = t.id);

-- A task that its ended goal left open ends too, as the daemon ended it on its
-- first pass over that goal. A failed task of a goal in planning ends as well
-- ("Tasks of a goal in planning at the upgrade").
CREATE TABLE ended_tasks (id TEXT PRIMARY KEY, reason TEXT NOT NULL);
INSERT INTO ended_tasks (id, reason)
SELECT t.id, CASE g.status WHEN 'planning'
                  THEN 'The upgrade ended the planning of this goal. Task ' || c.new_task_id || ' replaces it.'
                  ELSE 'goal cancelled' END
  FROM task_index t JOIN converted_goals c ON c.id = t.goal_id JOIN goals g ON g.id = c.id
 WHERE g.status = 'planning' AND t.status NOT IN ('finished', 'cancelled')
    OR g.status = 'cancelled' AND t.status IN ('pending', 'ready', 'in_progress');
INSERT INTO task_transitions
    (id, task_id, from_status, to_status, actor, reason, created_at, from_step, to_step)
SELECT k.id_time || '0' || lower(substr(hex(randomblob(8)), 2)), t.id, t.status, 'cancelled', 'daemon',
       e.reason, k.at, t.step, t.step
  FROM tasks t JOIN ended_tasks e ON e.id = t.id CROSS JOIN upgrade_clock k;
UPDATE tasks SET status = 'cancelled', wait = NULL, stalled = 0,
                 updated_at = (SELECT at FROM upgrade_clock)
 WHERE id IN (SELECT id FROM ended_tasks);
DELETE FROM task_auto_retries WHERE task_id IN (SELECT id FROM ended_tasks);
DELETE FROM unplaced_tasks WHERE task_id IN (SELECT id FROM ended_tasks);
-- The worker of a far task gets its cancel from the daemon.
UPDATE source_task_references SET cancel_requested = 1, retry_requested = 0
 WHERE id IN (SELECT id FROM ended_tasks);

-- A session of a task that ended does not run.
UPDATE agent_sessions
   SET status = 'exited', ended_at = COALESCE(ended_at, (SELECT at FROM upgrade_clock)),
       attention_reason = NULL, attention_since = NULL
 WHERE status IN ('starting', 'running', 'idle')
   AND (task_id IN (SELECT id FROM ended_tasks)
        OR task_id IS NULL AND goal_id IN (SELECT id FROM converted_goals)
           AND goal_id IN (SELECT id FROM goals WHERE status <> 'active'));
DROP TABLE ended_tasks;

-- The tree: each task of a goal under the task of that goal, in the order of
-- their creation.
CREATE TABLE goal_order (id TEXT PRIMARY KEY, parent_id TEXT NOT NULL, ordinal INTEGER NOT NULL);
INSERT INTO goal_order (id, parent_id, ordinal)
SELECT t.id, t.goal_id,
       ROW_NUMBER() OVER (PARTITION BY t.goal_id ORDER BY t.created_at, t.id) - 1
  FROM task_index t JOIN converted_goals c ON c.id = t.goal_id
 WHERE NOT EXISTS (SELECT 1 FROM remote_task_contexts r WHERE r.task_id = t.id);
UPDATE tasks
   SET goal_id = NULL, parent_id = o.parent_id, parent_step = 'plan', subtask_ordinal = o.ordinal
  FROM goal_order o WHERE o.id = tasks.id;
UPDATE source_task_references
   SET goal_id = '', parent_id = o.parent_id, parent_step = 'plan', subtask_ordinal = o.ordinal
  FROM goal_order o WHERE o.id = source_task_references.id;
DROP TABLE goal_order;

-- Each session, event and usage row of the orchestrator belongs to the task.
UPDATE agent_events SET task_id = s.goal_id
  FROM agent_sessions s
 WHERE s.id = agent_events.session_id AND agent_events.task_id IS NULL
   AND s.task_id IS NULL AND s.goal_id IN (SELECT id FROM converted_goals);
UPDATE agent_sessions
   SET task_id = goal_id,
       task_agent_id = CASE WHEN seat = 'orchestrator' THEN
           (SELECT a.id FROM task_agents a JOIN converted_goals c ON c.agent_id = a.id
             WHERE c.id = agent_sessions.goal_id) END
 WHERE task_id IS NULL AND goal_id IN (SELECT id FROM converted_goals);
UPDATE agent_sessions SET goal_id = NULL
 WHERE goal_id IN (SELECT id FROM converted_goals);

-- What the orchestrator was told, and the one that could not start.
INSERT OR IGNORE INTO subtask_failure_notices (transition_id, told_at)
SELECT json_extract(told.value, '$[1]'), g.updated_at
  FROM goals g JOIN converted_goals c ON c.id = g.id,
       json_each(CASE WHEN json_valid(g.orchestrator_answered_failed_task_ids)
                      THEN g.orchestrator_answered_failed_task_ids ELSE '[]' END) told
 WHERE g.status = 'active' AND json_type(told.value) = 'array'
   AND EXISTS (SELECT 1 FROM task_transitions t WHERE t.id = json_extract(told.value, '$[1]'));
-- A far subtask keeps what was told of it on its reference.
UPDATE source_task_references
   SET told = id || '/failed/' || COALESCE(failure_operation_id, progress_id)
 WHERE EXISTS (SELECT 1 FROM goals g JOIN converted_goals c ON c.id = g.id,
                      json_each(CASE WHEN json_valid(g.orchestrator_answered_failed_task_ids)
                                     THEN g.orchestrator_answered_failed_task_ids ELSE '[]' END) told
                WHERE g.id = parent_id AND g.status = 'active' AND json_type(told.value) = 'array'
                  AND json_extract(told.value, '$[0]') = source_task_references.id
                  AND json_extract(told.value, '$[1]') = progress_id);
INSERT OR IGNORE INTO task_orchestrator_give_ups (task_id, given_up_at)
SELECT g.id, g.orchestrator_given_up_at
  FROM goals g JOIN converted_goals c ON c.id = g.id
 WHERE g.status = 'active' AND g.orchestrator_given_up_at IS NOT NULL;

-- No goal and no plan document is left.
DELETE FROM attention_source_versions
 WHERE kind = 'goal' AND source_id IN (SELECT id FROM converted_goals);
DELETE FROM plan_approvals WHERE goal_id IN (SELECT id FROM converted_goals);
DELETE FROM plan_document_revisions WHERE goal_id IN (SELECT id FROM converted_goals);
DELETE FROM goal_steps WHERE goal_id IN (SELECT id FROM converted_goals);
DELETE FROM goals WHERE id IN (SELECT id FROM converted_goals);
DROP TABLE converted_goals;
DROP TABLE upgrade_clock;
