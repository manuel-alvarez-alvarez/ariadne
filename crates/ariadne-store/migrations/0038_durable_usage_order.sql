-- Allocate positions independently of event retention and the wall clock.
CREATE TABLE usage_report_order (position INTEGER NOT NULL);
INSERT INTO usage_report_order
SELECT MAX(COALESCE((SELECT MAX(rowid) FROM agent_events), 0),
           COALESCE((SELECT MAX(report_seq) FROM session_usage), 0));
ALTER TABLE agent_events ADD COLUMN report_seq INTEGER;
UPDATE agent_events SET report_seq = rowid;
CREATE TRIGGER agent_event_report_order AFTER INSERT ON agent_events
BEGIN
    UPDATE usage_report_order SET position = position + 1;
    UPDATE agent_events SET report_seq = (SELECT position FROM usage_report_order)
      WHERE rowid = NEW.rowid;
END;
