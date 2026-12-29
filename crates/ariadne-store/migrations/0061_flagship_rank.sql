-- The rank `flagship` joins the CHECK of `model_ranks` (011), which SQLite
-- changes only by a rebuild. Nothing references the table, and it has no
-- index or trigger of its own.
CREATE TABLE model_ranks_new (
    id         TEXT PRIMARY KEY,
    rank       TEXT NOT NULL
               CHECK (rank IN ('flagship', 'frontier', 'balanced', 'fast', 'local')),
    updated_at TEXT NOT NULL
);
INSERT INTO model_ranks_new (id, rank, updated_at)
    SELECT id, rank, updated_at FROM model_ranks;
DROP TABLE model_ranks;
ALTER TABLE model_ranks_new RENAME TO model_ranks;
