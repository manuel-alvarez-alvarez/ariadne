-- What the session listing sorts by (http-api-event-stream-and-usage), so
-- that the store cuts a page itself.

-- The last activity, else the creation time, as it was written.
ALTER TABLE agent_sessions ADD COLUMN activity_at TEXT
    GENERATED ALWAYS AS (COALESCE(last_activity_at, created_at)) VIRTUAL;

-- What stands after the seconds and their fraction: the zone. RFC 3339 readers
-- take the minus sign (U+2212) for a hyphen.
ALTER TABLE agent_sessions ADD COLUMN activity_zone TEXT
    GENERATED ALWAYS AS (
        replace(ltrim(substr(activity_at, 20), '.0123456789'), char(8722), '-')
    ) VIRTUAL;

-- What stands between the seconds and the zone: the fraction.
ALTER TABLE agent_sessions ADD COLUMN activity_fraction TEXT
    GENERATED ALWAYS AS (
        substr(activity_at, 20, length(activity_at) - 19 - length(activity_zone))
    ) VIRTUAL;

-- The activity as text that sorts by its moment, the same text for each form
-- of one moment: the UTC minutes from a base that keeps each year positive,
-- the seconds, and the fraction to the nanosecond with no zeros at its end.
-- The seconds stand apart because a leap second is 60. A text that is no
-- RFC 3339 time is the empty key, which sorts as the oldest. The functions here
-- read a text up to its first NUL, so a text that holds one is refused first.
-- The daemon writes the same key for a bound and a cursor
-- (`session_page::activity_key`).
ALTER TABLE agent_sessions ADD COLUMN activity_key TEXT NOT NULL
    GENERATED ALWAYS AS (
        CASE WHEN instr(activity_at, char(0)) = 0
              AND activity_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9][Tt ][0-9][0-9]:[0-9][0-9]:[0-9][0-9]*'
              AND COALESCE(date(substr(activity_at, 1, 10), '+0 days'), '')
                  = substr(activity_at, 1, 10)
              AND substr(activity_at, 12, 2) <= '23'
              AND substr(activity_at, 15, 2) <= '59'
              AND substr(activity_at, 18, 2) <= '60'
              AND (activity_fraction = ''
                   OR (activity_fraction GLOB '.[0-9]*'
                       AND instr(substr(activity_fraction, 2), '.') = 0))
              AND (activity_zone IN ('Z', 'z')
                   OR (activity_zone GLOB '[+-][0-9][0-9]:[0-5][0-9]'
                       AND substr(activity_zone, 2, 2) <= '23'))
        THEN printf('%010d:%s%s',
                    2000000000
                    + unixepoch(substr(activity_at, 1, 10)) / 60
                    + substr(activity_at, 12, 2) * 60 + substr(activity_at, 15, 2)
                    - CASE substr(activity_zone, 1, 1) WHEN '+' THEN 1 WHEN '-' THEN -1 ELSE 0 END
                      * (substr(activity_zone, 2, 2) * 60 + substr(activity_zone, 5, 2)),
                    substr(activity_at, 18, 2),
                    rtrim(substr(activity_fraction, 1, 10), '.0'))
        ELSE '' END
    ) VIRTUAL;

-- The registry agent of the model: what stands before its first colon, or the
-- whole of it where it has none. Cut as bytes, which a NUL does not end.
ALTER TABLE agent_sessions ADD COLUMN agent_key TEXT NOT NULL
    GENERATED ALWAYS AS (
        CASE instr(model, ':') WHEN 0 THEN model
                               ELSE CAST(substr(CAST(model AS BLOB), 1,
                                                instr(CAST(model AS BLOB), x'3a') - 1)
                                         AS TEXT) END
    ) VIRTUAL;

-- The order of the listing: of every session, of the live ones (the default
-- page), of one status and of one goal. The live index holds the status, so
-- that the count of the live sessions reads the index alone.
CREATE INDEX idx_sessions_listing ON agent_sessions (activity_key DESC, agent_key, id);
CREATE INDEX idx_sessions_live_listing
    ON agent_sessions (activity_key DESC, agent_key, id, status)
    WHERE status IN ('starting', 'running', 'idle');
CREATE INDEX idx_sessions_status_listing
    ON agent_sessions (status, activity_key DESC, agent_key, id);
CREATE INDEX idx_sessions_goal_listing
    ON agent_sessions (goal_id, activity_key DESC, agent_key, id);
