-- The revision and the content of the last fleet state this daemon pushed
-- to its hosts (041). The revision grows by one with each new content.
ALTER TABLE daemon_identity ADD COLUMN fleet_revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE daemon_identity ADD COLUMN fleet_content TEXT NOT NULL DEFAULT '';

-- When a goal was created or last moved to another status: what the fleet
-- state picks the latest goals by. An edit of another field, such as the
-- model, leaves it.
ALTER TABLE goals ADD COLUMN fleet_changed_at TEXT;
UPDATE goals SET fleet_changed_at = updated_at;
CREATE TRIGGER goals_fleet_created AFTER INSERT ON goals
BEGIN
    UPDATE goals SET fleet_changed_at = NEW.created_at WHERE id = NEW.id;
END;
CREATE TRIGGER goals_fleet_moved AFTER UPDATE OF status ON goals
WHEN OLD.status <> NEW.status
BEGIN
    UPDATE goals SET fleet_changed_at = NEW.updated_at WHERE id = NEW.id;
END;

-- The same for a mirror of a far task: when it was created or last moved to
-- another status as `task_index` shows it, a dependency failure included.
ALTER TABLE source_task_references ADD COLUMN fleet_changed_at TEXT;
UPDATE source_task_references SET fleet_changed_at = COALESCE(progress_at, created_at);
CREATE TRIGGER source_tasks_fleet_created AFTER INSERT ON source_task_references
BEGIN
    UPDATE source_task_references SET fleet_changed_at = NEW.created_at WHERE id = NEW.id;
END;
CREATE TRIGGER source_tasks_fleet_moved
AFTER UPDATE OF cache, dependency_failure ON source_task_references
WHEN (CASE WHEN OLD.dependency_failure IS NOT NULL THEN 'failed'
           ELSE json_extract(OLD.cache, '$.status') END)
  IS NOT (CASE WHEN NEW.dependency_failure IS NOT NULL THEN 'failed'
               ELSE json_extract(NEW.cache, '$.status') END)
BEGIN
    UPDATE source_task_references
    SET fleet_changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = NEW.id;
END;
