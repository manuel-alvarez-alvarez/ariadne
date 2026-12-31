-- Every saved revision of the plan document of a goal (046). `problems` is
-- what the check of that save found, a JSON array of {line, message}.
CREATE TABLE plan_document_revisions (
    goal_id    TEXT NOT NULL REFERENCES goals (id) ON DELETE CASCADE,
    revision   INTEGER NOT NULL CHECK (revision > 0),
    author     TEXT NOT NULL CHECK (author IN ('user', 'orchestrator')),
    text       TEXT NOT NULL,
    problems   TEXT NOT NULL CHECK (json_valid(problems)),
    created_at TEXT NOT NULL,
    PRIMARY KEY (goal_id, revision)
);
