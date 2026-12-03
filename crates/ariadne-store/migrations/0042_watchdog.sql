DROP TRIGGER delete_goal_execution;
CREATE TABLE agent_sessions_new (
    id                  TEXT PRIMARY KEY,       -- == ARIADNE_SESSION_ID env of the agent
    goal_id             TEXT,
    task_id             TEXT REFERENCES tasks (id) ON DELETE CASCADE,  -- NULL = orchestrator or loose session
    seat                TEXT CHECK (seat IN ('orchestrator', 'agent', 'reviewer', 'keeper', 'watchdog')),
    -- Which staffed agent this session runs; NULL for an orchestrator,
    -- which is the one agent type Ariadne defines rather than one a task
    -- staffs.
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
    -- A loose session's own title: the first prompt of the conversation it
    -- resumed, or the first one typed into it. NULL on a task's or a goal's
    -- session, which goes by its work's title.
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

CREATE TABLE watchdog_settings (
 id INTEGER PRIMARY KEY CHECK (id = 1),
 enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
 model TEXT,
 effort TEXT
);
INSERT INTO watchdog_settings(id) VALUES(1);
CREATE TABLE watchdog_notes (
 id INTEGER PRIMARY KEY CHECK (id = 1),
 body TEXT NOT NULL DEFAULT '' CHECK(length(CAST(body AS BLOB)) <= 32768),
 updated_at TEXT NOT NULL,
 updated_by TEXT NOT NULL CHECK(updated_by IN ('user','watchdog'))
);
INSERT INTO watchdog_notes VALUES(1,'',strftime('%Y-%m-%dT%H:%M:%fZ','now'),'user');
CREATE TABLE watchdog_incidents (
 id TEXT PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('forge_fetch_failed','session_quiet','session_exhausted','task_failed','launch_failed','session_error','session_disconnected','question','permission','host_down','host_sync_failed','far_host_unreachable','forge_rate_limited','webhook_refused','hook_reconcile_error','tunnel_down','api_internal_error','background_loop_failed','relay_failed','log')),
 subject TEXT NOT NULL CHECK(json_valid(subject)),
 fold_key TEXT NOT NULL,
 count INTEGER NOT NULL DEFAULT 1 CHECK(count > 0),
 first_seen_at TEXT NOT NULL,
 last_seen_at TEXT NOT NULL,
 evidence TEXT NOT NULL CHECK(json_valid(evidence)),
 state TEXT NOT NULL DEFAULT 'open' CHECK(state IN ('open','told','with_user','closed')),
 disposition TEXT CHECK(disposition IN ('handled','dismissed','raised','answered','backstop')),
 deadline_at TEXT NOT NULL,
 told_at TEXT,
 with_user_at TEXT,
 closed_at TEXT,
 close_reason TEXT CHECK(close_reason IN ('cause_ended','answered','switched_off','muted')),
 answered_by TEXT CHECK(answered_by IN ('user','watchdog','orchestrator','agent')),
 summary TEXT,
 required_action TEXT
);
CREATE UNIQUE INDEX watchdog_open_fold ON watchdog_incidents(fold_key) WHERE state != 'closed';
CREATE INDEX watchdog_deadlines ON watchdog_incidents(state, deadline_at);
CREATE TABLE watchdog_actions (
 id TEXT PRIMARY KEY,
 incident_id TEXT REFERENCES watchdog_incidents(id) ON DELETE CASCADE,
 action TEXT NOT NULL,
 subject TEXT NOT NULL CHECK(json_valid(subject)),
 arguments TEXT NOT NULL CHECK(json_valid(arguments)),
 outcome TEXT NOT NULL CHECK(outcome IN ('done','refused')),
 reason TEXT,
 at TEXT NOT NULL
);
CREATE INDEX watchdog_actions_incident ON watchdog_actions(incident_id, at);
CREATE TABLE watchdog_mutes (
 id TEXT PRIMARY KEY,
 location TEXT NOT NULL UNIQUE,
 reason TEXT NOT NULL,
 created_at TEXT NOT NULL
);
CREATE TRIGGER delete_goal_execution AFTER DELETE ON goals BEGIN
    DELETE FROM agent_sessions WHERE goal_id = OLD.id AND
        (task_id IS NULL OR (task_id NOT IN (SELECT task_id FROM remote_task_contexts) AND task_id NOT IN (SELECT id FROM source_task_references)));
    DELETE FROM tasks WHERE goal_id = OLD.id AND
        id NOT IN (SELECT task_id FROM remote_task_contexts);
END;

CREATE TABLE task_transitions_new (
    id              TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    from_status     TEXT NOT NULL,
    to_status       TEXT NOT NULL,
    actor           TEXT NOT NULL
                    CHECK (actor IN ('orchestrator', 'agent', 'daemon', 'user', 'watchdog')),
    reason          TEXT,
    created_at      TEXT NOT NULL,
    from_step       TEXT,
    to_step         TEXT,
    step_briefed_at TEXT
);
INSERT INTO task_transitions_new SELECT * FROM task_transitions;
DROP TABLE task_transitions;
ALTER TABLE task_transitions_new RENAME TO task_transitions;
CREATE INDEX idx_transitions_task ON task_transitions (task_id, id);
