-- The id of the report that last wrote a transcript's totals. Ids grow with
-- time, so a report seen again after a newer one is told apart from it.
ALTER TABLE session_usage ADD COLUMN report_id TEXT;
