-- The last set of agents that a source sent to this host (043, rule 28). It
-- has at most one row, and a daemon that no source syncs has none.
CREATE TABLE synced_agent_set (
    id          INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    agents      TEXT NOT NULL CHECK (json_valid(agents)),  -- [{id, version, entry}]
    accepted_at TEXT NOT NULL
);
