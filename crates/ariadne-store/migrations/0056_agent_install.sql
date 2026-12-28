-- The registry agents that Ariadne installed under its home (043). One row
-- for each: what a probe and a launch start, and the entry it came from.
CREATE TABLE installed_agents (
    id           TEXT PRIMARY KEY NOT NULL,
    version      TEXT NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('binary', 'npx', 'uvx')),
    entry        TEXT NOT NULL CHECK (json_valid(entry)),  -- the index entry, whole
    program      TEXT NOT NULL,                            -- relative to the version directory
    args         TEXT NOT NULL CHECK (json_valid(args)),   -- JSON array
    env          TEXT NOT NULL CHECK (json_valid(env)),    -- JSON object
    installed_at TEXT NOT NULL
);

-- The version that the process of a session runs, written by each launch.
-- NULL for a custom `[[acp_agents]]` entry.
ALTER TABLE agent_sessions ADD COLUMN agent_version TEXT;
