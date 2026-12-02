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
