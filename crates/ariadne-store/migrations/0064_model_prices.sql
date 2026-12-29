-- The fetches of the model prices of models.dev (045), in one row. It holds
-- the time of the last attempt, and the last good read with its time. The
-- document holds only the fields that a price needs.
CREATE TABLE model_prices (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    attempted_at TEXT NOT NULL,
    document     TEXT,
    fetched_at   TEXT
);
