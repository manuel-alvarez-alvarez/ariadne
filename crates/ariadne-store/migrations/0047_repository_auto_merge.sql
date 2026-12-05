ALTER TABLE repositories ADD COLUMN auto_merge BOOLEAN NOT NULL DEFAULT FALSE;
CREATE TABLE pull_request_auto_merge_attempts (
    pull_request_id TEXT PRIMARY KEY REFERENCES pull_requests(id) ON DELETE CASCADE
);
