-- The `ai` permission mode asks a decision model of an AI gateway. The row
-- keeps the switch and both thresholds as they are stored.
CREATE TABLE ai_permission_settings_new (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    enabled         INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    -- Danger at or below this value is allowed, 0 to 1.
    allow_threshold REAL NOT NULL DEFAULT 0.0201,
    -- Danger at or above this value is denied, 0 to 1.
    deny_threshold  REAL NOT NULL DEFAULT 0.6321,
    -- The name of the gateway, and the id of its model. No foreign key: a
    -- deleted gateway leaves its name, and the status names it as missing.
    gateway         TEXT,
    model           TEXT,
    updated_at      TEXT NOT NULL
);
INSERT INTO ai_permission_settings_new (id, enabled, allow_threshold, deny_threshold, updated_at)
SELECT id,
       enabled,
       allow_threshold,
       deny_threshold,
       updated_at
FROM ai_permission_settings;
DROP TABLE ai_permission_settings;
ALTER TABLE ai_permission_settings_new RENAME TO ai_permission_settings;
