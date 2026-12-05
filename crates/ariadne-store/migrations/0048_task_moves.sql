-- A task that moved to this daemon from another host (037): the column it
-- starts on, and whether its branch starts afresh from the forge or the base.
CREATE TABLE task_moves (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
 step TEXT,
 fresh_branch INTEGER NOT NULL DEFAULT 1
);
-- A copy of a task that the source no longer owns (037): the copy a move
-- left on its old worker, or the draft of a move that did not finish. The
-- source cancels it on its worker when the worker answers, by the move
-- that made the copy (`move_id`, '' for a copy that no move made), so the
-- cancel never reaches a later copy of the same task. `deciding` is 1
-- while the move that sent a draft runs: the draft is not cancelled then.
CREATE TABLE revoked_task_copies (
 task_id TEXT NOT NULL,
 host TEXT NOT NULL,
 worker_id TEXT NOT NULL,
 move_id TEXT NOT NULL DEFAULT '',
 created_at TEXT NOT NULL,
 deciding INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY (task_id, host, worker_id, move_id)
);
-- The move that made a worker copy, '' where no move made it.
ALTER TABLE remote_task_contexts ADD COLUMN move_id TEXT NOT NULL DEFAULT '';
-- On a source reference: the move that made its worker copy, the column a
-- moved copy starts on until it starts, and the move under way, which no
-- worker answer and no authorization may cross.
ALTER TABLE source_task_references ADD COLUMN move_id TEXT NOT NULL DEFAULT '';
ALTER TABLE source_task_references ADD COLUMN start_step TEXT;
ALTER TABLE source_task_references ADD COLUMN moving TEXT;
