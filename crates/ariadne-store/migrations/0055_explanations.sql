-- A fresh explainer session explains the change of a task or of a pull
-- request (044). Its seat joins the CHECK of `agent_sessions`, which SQLite
-- changes only by a rebuild; the watchdog's, which no code writes since
-- 0050, leaves it. The indexes and triggers of the table are made again.
DROP TRIGGER delete_goal_execution;
CREATE TABLE agent_sessions_new (
    id                  TEXT PRIMARY KEY,       -- == ARIADNE_SESSION_ID env of the agent
    goal_id             TEXT,
    task_id             TEXT REFERENCES tasks (id) ON DELETE CASCADE,  -- NULL = orchestrator or loose session
    seat                TEXT CHECK (seat IN ('orchestrator', 'agent', 'reviewer', 'keeper', 'explainer')),
    -- Which staffed agent this session runs; NULL for an orchestrator,
    -- which is the one agent type Ariadne defines rather than one a task
    -- staffs, and for an explainer.
    task_agent_id       TEXT REFERENCES task_agents (id) ON DELETE CASCADE,
    internal_session_id TEXT,                   -- the ACP agent's own session id
    worktree_path       TEXT,
    status              TEXT NOT NULL DEFAULT 'starting'
                        CHECK (status IN ('starting', 'running', 'idle', 'exited', 'failed')),
    last_activity_at    TEXT,
    created_at          TEXT NOT NULL,
    ended_at            TEXT,
    attention_reason    TEXT
                        CHECK (attention_reason IN ('waiting_permission', 'waiting_input',
                                                    'waiting_user', 'agent_error',
                                                    'disconnected', 'stalled', 'exhausted')),
    attention_since     TEXT,
    model               TEXT NOT NULL,
    -- Copied off the pin the session's seat carries, beside its model.
    effort              TEXT,
    -- The latest context-window position an ACP agent reported. Both are
    -- NULL until it has reported one; a zero would claim an empty window.
    context_used        INTEGER,
    context_size        INTEGER,
    launched_at         TEXT,
    launch_id           TEXT,                   -- == ARIADNE_LAUNCH_ID env of that run
    switched_from       TEXT REFERENCES agent_sessions (id) ON DELETE SET NULL,
    pull_request_id     TEXT REFERENCES pull_requests (id) ON DELETE CASCADE,
    place TEXT CHECK (place IN ('none', 'tmux', 'herdr')),
    display_launch_id TEXT,
    display_state TEXT
);

INSERT INTO agent_sessions_new SELECT * FROM agent_sessions;

DROP TABLE agent_sessions;

ALTER TABLE agent_sessions_new RENAME TO agent_sessions;

CREATE INDEX idx_sessions_task ON agent_sessions (task_id);

CREATE INDEX idx_sessions_status ON agent_sessions (status);

CREATE INDEX idx_sessions_attention ON agent_sessions (attention_reason);

CREATE UNIQUE INDEX idx_sessions_switched_from ON agent_sessions (switched_from);

CREATE INDEX agent_sessions_pull_request ON agent_sessions (pull_request_id);

CREATE TRIGGER attention_session_changed AFTER UPDATE OF attention_reason ON agent_sessions
WHEN OLD.attention_reason IS NOT NEW.attention_reason
BEGIN
    INSERT INTO attention_source_versions (kind, source_id, version)
    VALUES ('session', NEW.id, 1)
    ON CONFLICT(kind, source_id) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER session_goal_reference BEFORE INSERT ON agent_sessions
WHEN NEW.goal_id IS NOT NULL
 AND NOT EXISTS (SELECT 1 FROM goals WHERE id = NEW.goal_id)
 AND NOT EXISTS (SELECT 1 FROM remote_task_contexts WHERE task_id = NEW.task_id AND source_goal_id = NEW.goal_id)
BEGIN SELECT RAISE(ABORT, 'session needs a local goal or saved remote context'); END;

CREATE TRIGGER delete_goal_execution AFTER DELETE ON goals BEGIN
    DELETE FROM agent_sessions WHERE goal_id = OLD.id AND
        (task_id IS NULL OR (task_id NOT IN (SELECT task_id FROM remote_task_contexts) AND task_id NOT IN (SELECT id FROM source_task_references)));
    DELETE FROM tasks WHERE goal_id = OLD.id AND
        id NOT IN (SELECT task_id FROM remote_task_contexts);
END;

-- One explanation of one change. It is of a task or of a pull request, and
-- goes with it.
CREATE TABLE explanations (
    id              TEXT PRIMARY KEY,
    task_id         TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    pull_request_id TEXT REFERENCES pull_requests (id) ON DELETE CASCADE,
    session_id      TEXT NOT NULL UNIQUE REFERENCES agent_sessions (id) ON DELETE CASCADE,
    -- The two commits of the change as it stood at the start: what the
    -- anchors of the steps are checked against.
    base_sha        TEXT NOT NULL,
    head_sha        TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'done', 'failed')),
    steps           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(steps)),
    error           TEXT,
    created_at      TEXT NOT NULL,
    ended_at        TEXT,
    CHECK ((task_id IS NULL) <> (pull_request_id IS NULL))
);
CREATE INDEX explanations_task ON explanations (task_id);
CREATE INDEX explanations_pull_request ON explanations (pull_request_id);
-- One explanation runs for a subject at a time.
CREATE UNIQUE INDEX explanations_running_task ON explanations (task_id) WHERE status = 'running';
CREATE UNIQUE INDEX explanations_running_pull_request ON explanations (pull_request_id) WHERE status = 'running';
