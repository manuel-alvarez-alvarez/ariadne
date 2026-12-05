-- The dependencies a task had, unfinished, when it first started (001 rule
-- 10). A retry may replace its dependencies; these stay what it started on.
CREATE TABLE task_stacked_starts (
 task_id TEXT NOT NULL,
 depends_on_task_id TEXT NOT NULL,
 PRIMARY KEY(task_id, depends_on_task_id)
);
CREATE INDEX idx_task_stacked_starts_on ON task_stacked_starts (depends_on_task_id);
INSERT OR IGNORE INTO task_stacked_starts (task_id, depends_on_task_id)
 SELECT td.task_id, td.depends_on_task_id FROM task_dependencies td
 JOIN task_index dep ON dep.id = td.depends_on_task_id
 WHERE dep.status <> 'finished'
   AND EXISTS (SELECT 1 FROM task_transitions
                WHERE task_id = td.task_id AND from_status = 'ready'
                  AND to_status = 'in_progress');
CREATE TRIGGER delete_task_stacked_starts AFTER DELETE ON tasks BEGIN
 DELETE FROM task_stacked_starts WHERE task_id=OLD.id OR depends_on_task_id=OLD.id;
END;
