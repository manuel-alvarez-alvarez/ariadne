-- The completed cleanup of an ended task (009): what it took down. A task
-- with a record owes no cleanup until it moves again.
CREATE TABLE task_cleanups (
 task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
 worktrees INTEGER NOT NULL,
 branch INTEGER NOT NULL
);
CREATE TRIGGER task_cleanups_status AFTER UPDATE OF status ON tasks
WHEN OLD.status IS NOT NEW.status
BEGIN
 DELETE FROM task_cleanups WHERE task_id = NEW.id;
END;
CREATE TRIGGER task_cleanups_worktree AFTER UPDATE OF worktree_path ON tasks
WHEN NEW.worktree_path IS NOT NULL
BEGIN
 DELETE FROM task_cleanups WHERE task_id = NEW.id;
END;
-- An explainer reads an ended task and leaves nothing of it behind (044).
CREATE TRIGGER task_cleanups_session_started AFTER INSERT ON agent_sessions
WHEN NEW.seat IS NOT 'explainer'
BEGIN
 DELETE FROM task_cleanups WHERE task_id = NEW.task_id;
END;
CREATE TRIGGER task_cleanups_session_revived AFTER UPDATE OF status ON agent_sessions
WHEN NEW.seat IS NOT 'explainer'
 AND OLD.status IN ('exited', 'failed') AND NEW.status IN ('starting', 'running', 'idle')
BEGIN
 DELETE FROM task_cleanups WHERE task_id = NEW.task_id;
END;
-- The rebuild of the table in 0022 dropped this index of 0001. The dependents
-- of a task are read by it.
CREATE INDEX IF NOT EXISTS idx_task_deps_on ON task_dependencies (depends_on_task_id);
