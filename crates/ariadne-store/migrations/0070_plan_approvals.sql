-- The revision of a plan document that the user approved (046), one for a
-- goal. `tasks` is what the approval created, a JSON array of {key, id} in
-- the order of the document. `notice` is the news of it to the orchestrator:
-- 'due', 'claimed' while its prompt is out, 'told' once that turn ended.
CREATE TABLE plan_approvals (
    goal_id     TEXT PRIMARY KEY REFERENCES goals (id) ON DELETE CASCADE,
    revision    INTEGER NOT NULL,
    tasks       TEXT NOT NULL CHECK (json_valid(tasks)),
    notice      TEXT NOT NULL DEFAULT 'due' CHECK (notice IN ('due', 'claimed', 'told')),
    approved_at TEXT NOT NULL,
    FOREIGN KEY (goal_id, revision) REFERENCES plan_document_revisions (goal_id, revision)
        ON DELETE CASCADE
);
