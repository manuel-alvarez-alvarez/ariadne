CREATE TABLE pull_request_review_results (
    pull_request_id TEXT PRIMARY KEY REFERENCES pull_requests(id) ON DELETE CASCADE,
    head_sha TEXT NOT NULL,
    result TEXT NOT NULL CHECK (result IN ('no_changes_required', 'findings', 'incomplete'))
);
