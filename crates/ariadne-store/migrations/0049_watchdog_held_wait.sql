-- The time a task may wait on a held host before the watchdog hears of it,
-- and its incident kind `task_held_wait` (042). The rebuild keeps every row;
-- foreign keys are off while migrations run, so no action row goes.
ALTER TABLE watchdog_settings ADD COLUMN held_wait_secs INTEGER NOT NULL DEFAULT 600;

CREATE TABLE watchdog_incidents_new (
 id TEXT PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('forge_fetch_failed','session_quiet','session_exhausted','task_failed','launch_failed','session_error','session_disconnected','question','permission','host_down','host_sync_failed','far_host_unreachable','forge_rate_limited','webhook_refused','hook_reconcile_error','tunnel_down','api_internal_error','background_loop_failed','relay_failed','task_held_wait','log')),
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
INSERT INTO watchdog_incidents_new SELECT * FROM watchdog_incidents;
DROP TABLE watchdog_incidents;
ALTER TABLE watchdog_incidents_new RENAME TO watchdog_incidents;
CREATE UNIQUE INDEX watchdog_open_fold ON watchdog_incidents(fold_key) WHERE state != 'closed';
CREATE INDEX watchdog_deadlines ON watchdog_incidents(state, deadline_at);
CREATE TRIGGER watchdog_incident_progress AFTER UPDATE OF state ON watchdog_incidents
WHEN NEW.state='closed' AND OLD.state!='closed' AND json_extract(NEW.subject,'$.type') NOT IN ('session','task')
BEGIN
 INSERT INTO watchdog_progress VALUES (json_extract(NEW.subject,'$.type') || ':' || json_extract(NEW.subject,'$.id'), 1)
 ON CONFLICT(subject) DO UPDATE SET version=version+1;
END;
