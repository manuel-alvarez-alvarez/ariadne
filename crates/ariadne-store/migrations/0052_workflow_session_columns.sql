-- A column that runs in the session of an earlier column names it (030).
ALTER TABLE goal_steps ADD COLUMN session TEXT;
ALTER TABLE remote_task_steps ADD COLUMN session TEXT;
