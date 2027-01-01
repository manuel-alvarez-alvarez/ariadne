ALTER TABLE goals ADD COLUMN repository_id TEXT REFERENCES repositories (id);

UPDATE goals SET repository_id = (
    SELECT r.id
      FROM goal_repositories gr
      JOIN repositories r ON r.id = gr.repository_id
     WHERE gr.goal_id = goals.id
     ORDER BY r.path, r.base_branch
     LIMIT 1
);

DROP TABLE goal_repositories;

CREATE INDEX idx_goals_repository ON goals (repository_id);
