-- The revision and the content of the last fleet state this daemon pushed
-- to its hosts (041). The revision grows by one with each new content.
ALTER TABLE daemon_identity ADD COLUMN fleet_revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE daemon_identity ADD COLUMN fleet_content TEXT NOT NULL DEFAULT '';
