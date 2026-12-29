-- Keep the selection even when its gateway is deleted.
CREATE TABLE default_decision_model (
    id      INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    gateway TEXT NOT NULL,
    model   TEXT NOT NULL
);
