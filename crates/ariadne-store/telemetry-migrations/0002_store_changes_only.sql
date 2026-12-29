-- A sample is stored only when the value of its series changes. A read gives
-- each export its point again, so these tables hold the export times, and
-- where a series stopped.

-- The writer of a series: the service name its exporter put on it.
ALTER TABLE metric_series ADD COLUMN writer TEXT NOT NULL DEFAULT '';
UPDATE metric_series
   SET writer = COALESCE(json_extract(labels, '$.__resource_service_name__'), '');

-- The export times of one writer, comma-separated, one row for each hour.
CREATE TABLE metric_exports (
    writer TEXT NOT NULL,
    hour   TEXT NOT NULL,
    times  TEXT NOT NULL,
    PRIMARY KEY (writer, hour)
) WITHOUT ROWID;

-- The newest export of each writer, and how far the hourly pass has read.
CREATE TABLE metric_writers (
    writer        TEXT PRIMARY KEY,
    newest_ts     TEXT NOT NULL,
    rolled_before TEXT
) WITHOUT ROWID;

-- The value of each series in the newest export of its writer.
CREATE TABLE metric_live (
    series_id TEXT PRIMARY KEY REFERENCES metric_series (id) ON DELETE CASCADE,
    writer    TEXT NOT NULL,
    value     REAL NOT NULL
) WITHOUT ROWID;

-- The value of each series where the hourly pass stopped.
CREATE TABLE metric_carry (
    series_id TEXT PRIMARY KEY REFERENCES metric_series (id) ON DELETE CASCADE,
    ts        TEXT NOT NULL,
    value     REAL NOT NULL
) WITHOUT ROWID;

-- An export that did not hold a series the export before it held.
CREATE TABLE metric_series_ends (
    series_id TEXT NOT NULL REFERENCES metric_series (id) ON DELETE CASCADE,
    ts        TEXT NOT NULL,
    PRIMARY KEY (series_id, ts)
) WITHOUT ROWID;

-- The samples stored before this change are complete: no later export
-- repeats their values.
INSERT INTO metric_series_ends (series_id, ts)
SELECT id, strftime('%Y-%m-%dT%H:%M:%fZ', 'now') FROM metric_series;

-- What the hourly pass reads and marks, in the order the samples were written.
CREATE INDEX idx_metric_samples_unrolled
    ON metric_samples (ts) WHERE rolled_up = 0;
