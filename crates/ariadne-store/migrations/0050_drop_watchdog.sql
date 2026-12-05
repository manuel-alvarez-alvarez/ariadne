-- The watchdog is gone. Its tables and triggers go with it, and so do the
-- rows that name it: its session, and the actor of its task transitions,
-- which becomes the daemon that carried the move out. The CHECK lists that
-- still allow 'watchdog' stay: rebuilding those tables gains nothing, and no
-- code writes the value any more.
DROP TRIGGER IF EXISTS watchdog_task_progress;
DROP TRIGGER IF EXISTS watchdog_incident_progress;
DROP TABLE IF EXISTS watchdog_log_delivery;
DROP TABLE IF EXISTS watchdog_action_slots;
DROP TABLE IF EXISTS watchdog_progress;
DROP TABLE IF EXISTS watchdog_mutes;
DROP TABLE IF EXISTS watchdog_actions;
DROP TABLE IF EXISTS watchdog_incidents;
DROP TABLE IF EXISTS watchdog_notes;
DROP TABLE IF EXISTS watchdog_settings;
UPDATE task_transitions SET actor = 'daemon' WHERE actor = 'watchdog';
-- Foreign keys are off while migrations run, so no cascade clears the rows
-- that hang off the watchdog's session: delete them first.
DELETE FROM session_usage WHERE session_id IN (SELECT id FROM agent_sessions WHERE seat = 'watchdog');
DELETE FROM agent_events WHERE session_id IN (SELECT id FROM agent_sessions WHERE seat = 'watchdog');
DELETE FROM relay_inputs WHERE session_id IN (SELECT id FROM agent_sessions WHERE seat = 'watchdog');
DELETE FROM relay_outputs WHERE session_id IN (SELECT id FROM agent_sessions WHERE seat = 'watchdog');
UPDATE agent_sessions SET switched_from = NULL
 WHERE switched_from IN (SELECT id FROM agent_sessions WHERE seat = 'watchdog');
DELETE FROM agent_sessions WHERE seat = 'watchdog';
