-- The cache writes and the cost in USD of each transcript (012).
--
-- `cost_usd` is NULL where no part of the usage has a price. It is fixed when
-- it is written: a later price never changes it. `cost_estimated` is 1 where
-- the cost was computed after the fact, from the counters alone.
ALTER TABLE session_usage ADD COLUMN cache_write_input_tokens INTEGER NOT NULL DEFAULT 0;
ALTER TABLE session_usage ADD COLUMN cost_usd REAL;
ALTER TABLE session_usage ADD COLUMN cost_estimated INTEGER NOT NULL DEFAULT 0;
-- The last cost the agent reported, as it reported it: the total of the whole
-- conversation, and the tokens the agent counts under it where it says so.
-- `unreported_usd` is the computed cost of what the launch spent since.
ALTER TABLE session_usage ADD COLUMN reported_usd REAL;
ALTER TABLE session_usage ADD COLUMN reported_tokens INTEGER;
ALTER TABLE session_usage ADD COLUMN unreported_usd REAL NOT NULL DEFAULT 0;
-- The part of the reported total that earlier launches spent, and NULL until
-- this launch reports. `carried_usd` is that part where the agent's own state
-- gives it. Else the columns after it say whether the total holds them:
-- a total this launch reported, and how far its tokens and its cost were above
-- what was read of the launch, both NULL where nothing was. They settle once a
-- turn ended with its usage read.
ALTER TABLE session_usage ADD COLUMN cost_base_usd REAL;
ALTER TABLE session_usage ADD COLUMN carried_usd REAL;
ALTER TABLE session_usage ADD COLUMN judged_usd REAL;
ALTER TABLE session_usage ADD COLUMN judged_excess_tokens INTEGER;
ALTER TABLE session_usage ADD COLUMN judged_excess_usd REAL;
ALTER TABLE session_usage ADD COLUMN judged_settled INTEGER NOT NULL DEFAULT 0;

-- The launches of each session in the order they were made, whatever the clock
-- said: the id of a launch sorts by the clock.
CREATE TABLE session_launches (
    position   INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES agent_sessions (id) ON DELETE CASCADE,
    launch_id  TEXT NOT NULL,
    UNIQUE (session_id, launch_id)
);
INSERT INTO session_launches (session_id, launch_id)
SELECT session_id, source FROM session_usage ORDER BY rowid;
INSERT OR IGNORE INTO session_launches (session_id, launch_id)
SELECT id, launch_id FROM agent_sessions WHERE launch_id IS NOT NULL;

-- The tokens of a transcript that already have their price, by model: a write
-- prices only what each model gained since. An empty model is the session's.
CREATE TABLE session_usage_models (
    session_id               TEXT NOT NULL,
    source                   TEXT NOT NULL,
    model                    TEXT NOT NULL,
    input_tokens             INTEGER NOT NULL,
    cached_input_tokens      INTEGER NOT NULL,
    cache_write_input_tokens INTEGER NOT NULL,
    output_tokens            INTEGER NOT NULL,
    PRIMARY KEY (session_id, source, model),
    FOREIGN KEY (session_id, source)
        REFERENCES session_usage (session_id, source) ON DELETE CASCADE
);

-- The usage written before there were costs. The daemon gives each row one
-- cost when it starts, and takes the row off this list.
CREATE TABLE usage_cost_backfill (
    session_id TEXT NOT NULL,
    source     TEXT NOT NULL,
    PRIMARY KEY (session_id, source),
    FOREIGN KEY (session_id, source)
        REFERENCES session_usage (session_id, source) ON DELETE CASCADE
);
INSERT INTO usage_cost_backfill (session_id, source)
SELECT session_id, source FROM session_usage
 WHERE input_tokens > 0 OR output_tokens > 0;

-- The cost the last launch of a session reported is in its display state. The
-- next launch of the conversation can report a total that holds it.
UPDATE session_usage
   SET reported_usd = (
        SELECT CASE WHEN json_valid(s.display_state)
                     AND json_extract(s.display_state, '$.cost.currency') = 'USD'
                    THEN json_extract(s.display_state, '$.cost.amount') END
          FROM agent_sessions s
         WHERE s.id = session_usage.session_id
           AND s.display_launch_id = session_usage.source);
