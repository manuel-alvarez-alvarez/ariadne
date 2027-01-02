-- The saved steps of a task hold the members of each parallel step too. A
-- member names the parallel step that holds it, in the same list of steps, and
-- each other step names none.
CREATE TABLE remote_task_steps_new (
    task_id     TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    fan_out     TEXT NOT NULL DEFAULT '',
    parallel    TEXT NOT NULL DEFAULT '',
    ordinal     INTEGER NOT NULL,
    id          TEXT NOT NULL,
    title       TEXT NOT NULL,
    description TEXT NOT NULL,
    skills      TEXT NOT NULL CHECK (json_valid(skills)),
    ranks       TEXT NOT NULL CHECK (json_valid(ranks)),
    session     TEXT,
    gates       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(gates)),
    PRIMARY KEY (task_id, fan_out, parallel, ordinal),
    UNIQUE (task_id, fan_out, id)
);
INSERT INTO remote_task_steps_new
    (task_id, fan_out, ordinal, id, title, description, skills, ranks, session, gates)
SELECT task_id, fan_out, ordinal, id, title, description, skills, ranks, session, gates
  FROM remote_task_steps;
DROP TABLE remote_task_steps;
ALTER TABLE remote_task_steps_new RENAME TO remote_task_steps;

-- The state of each member of a parallel step, for the last entry of the task
-- into that step. Each entry writes the rows again. `briefed_at` is the
-- delivery mark of the briefing of the member, which the one mark of the entry
-- transition cannot hold for two agents.
CREATE TABLE task_members (
    task_id    TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    step       TEXT NOT NULL,
    member     TEXT NOT NULL,
    ordinal    INTEGER NOT NULL,
    status     TEXT NOT NULL DEFAULT 'running'
               CHECK (status IN ('running', 'completed', 'failed')),
    report     TEXT,
    briefed_at TEXT,
    PRIMARY KEY (task_id, member)
);
