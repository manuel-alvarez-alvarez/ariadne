-- The tasks that name no host and have none yet (037): the daemon chooses it
-- when the task can start. The row goes when the task gets its host, also with
-- the task record that a move to a far host drops.
CREATE TABLE unplaced_tasks (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE
);
