-- What a counter did in a quarter of an hour whose raw samples expired. Each
-- time zone offset is a whole number of quarters, so a query can still put
-- each rise in the local hour or day it belongs to. Only a quarter with a
-- stored sample has a row. `quarter` is its start, `first` and `last` its
-- first and last stored value, and `rise` what the counter rose between them.
CREATE TABLE metric_quarters (
    series_id TEXT NOT NULL REFERENCES metric_series (id) ON DELETE CASCADE,
    quarter   TEXT NOT NULL,
    first     REAL NOT NULL,
    last      REAL NOT NULL,
    rise      REAL NOT NULL,
    PRIMARY KEY (series_id, quarter)
);
