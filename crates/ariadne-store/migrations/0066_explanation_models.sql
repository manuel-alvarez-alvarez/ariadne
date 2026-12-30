-- An explanation keeps the model and the effort it ran on (044), which are
-- its session's, and its place in the order the user asked in: a start that
-- finds a kept explanation asks for it again.
ALTER TABLE explanations ADD COLUMN model TEXT NOT NULL DEFAULT '';
ALTER TABLE explanations ADD COLUMN effort TEXT;
ALTER TABLE explanations ADD COLUMN asked INTEGER NOT NULL DEFAULT 0;

UPDATE explanations SET
    model = COALESCE((SELECT s.model FROM agent_sessions s WHERE s.id = explanations.session_id), ''),
    effort = (SELECT s.effort FROM agent_sessions s WHERE s.id = explanations.session_id),
    asked = (SELECT COUNT(*) FROM explanations e WHERE e.id <= explanations.id);
