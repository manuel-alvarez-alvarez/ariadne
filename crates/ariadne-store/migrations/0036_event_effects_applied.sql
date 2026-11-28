-- A relay event is stored before the updates it moves are written. The flag
-- tells a replay whether the daemon stopped in between. Every event stored
-- before this column is taken as applied.
ALTER TABLE agent_events ADD COLUMN effects_applied INTEGER NOT NULL DEFAULT 1;
