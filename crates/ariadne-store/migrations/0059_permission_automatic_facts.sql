-- The facts of a permission request now say whether the daemon answers it
-- itself (spec 040). A request stored before this migration has facts without
-- it, so its facts are cleared and the facts fill runs again, on these rows
-- alone.
UPDATE agent_events SET facts = NULL WHERE kind = 'permission_request';
DELETE FROM store_fills WHERE name = 'agent_event_facts';
