-- What the session listing sorts by (http-api-event-stream-and-usage), so
-- that the store cuts a page itself.
--
-- `activity_key` is the last activity, else the creation time, as text that
-- sorts by its moment: UTC to the second, then the fraction with no zeros at
-- its end. A time that cannot be read, or that names no zone, is the empty
-- key, which sorts as the oldest.
ALTER TABLE agent_sessions ADD COLUMN activity_key TEXT GENERATED ALWAYS AS (
    COALESCE(
        strftime('%Y-%m-%dT%H:%M:%S',
                 substr(COALESCE(last_activity_at, created_at), 1, 19)
                 || NULLIF(ltrim(substr(COALESCE(last_activity_at, created_at), 20),
                                 '.0123456789'), ''))
        || rtrim(substr(COALESCE(last_activity_at, created_at), 20,
                        length(COALESCE(last_activity_at, created_at)) - 19
                        - length(ltrim(substr(COALESCE(last_activity_at, created_at), 20),
                                       '.0123456789'))),
                 '.0'),
        '')
) VIRTUAL;

-- The registry agent of the model: what stands before its first colon, or the
-- whole of it where it has none.
ALTER TABLE agent_sessions ADD COLUMN agent_key TEXT GENERATED ALWAYS AS (
    CASE instr(model, ':') WHEN 0 THEN model
                           ELSE substr(model, 1, instr(model, ':') - 1) END
) VIRTUAL;

CREATE INDEX idx_sessions_listing ON agent_sessions (activity_key DESC, agent_key, id);
CREATE INDEX idx_sessions_goal_listing
    ON agent_sessions (goal_id, activity_key DESC, agent_key, id);
