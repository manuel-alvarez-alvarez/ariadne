-- The position in `agent_events` of the report that last wrote a transcript's
-- totals. It is stored, so it orders reports across daemon restarts.
ALTER TABLE session_usage ADD COLUMN report_seq INTEGER;
