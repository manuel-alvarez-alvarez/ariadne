-- The last good read of the model prices of models.dev (045): one row, which
-- each good fetch replaces. It holds only the fields that a price needs.
CREATE TABLE model_prices (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    document   TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);
