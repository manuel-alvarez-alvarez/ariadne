-- A reservation survives a daemon restart. An interrupted action keeps its slot.
CREATE TABLE watchdog_action_slots (
 action_id TEXT PRIMARY KEY REFERENCES watchdog_actions(id) ON DELETE CASCADE,
 action TEXT NOT NULL,
 subject TEXT NOT NULL,
 progress INTEGER NOT NULL,
 pending INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX watchdog_action_budget ON watchdog_action_slots(action, subject, progress);
CREATE TABLE watchdog_progress (
 subject TEXT PRIMARY KEY,
 version INTEGER NOT NULL DEFAULT 0
);
CREATE TRIGGER watchdog_task_progress AFTER INSERT ON task_transitions
WHEN NEW.actor != 'watchdog' AND
 (NEW.from_status != NEW.to_status OR NEW.from_step IS NOT NEW.to_step)
BEGIN
 INSERT INTO watchdog_progress VALUES ('task:' || NEW.task_id, 1)
 ON CONFLICT(subject) DO UPDATE SET version=version+1;
END;
CREATE TRIGGER watchdog_incident_progress AFTER UPDATE OF state ON watchdog_incidents
WHEN NEW.state='closed' AND OLD.state!='closed' AND json_extract(NEW.subject,'$.type') NOT IN ('session','task')
BEGIN
 INSERT INTO watchdog_progress VALUES (json_extract(NEW.subject,'$.type') || ':' || json_extract(NEW.subject,'$.id'), 1)
 ON CONFLICT(subject) DO UPDATE SET version=version+1;
END;
