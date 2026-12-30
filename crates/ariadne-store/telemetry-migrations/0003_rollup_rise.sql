-- What a counter rose within the hour, each value after a reset included.
-- `first` and `last` alone lose the rise before a reset. NULL on the rows
-- from before this column, which keep that loss.
ALTER TABLE metric_rollups_1h ADD COLUMN rise REAL;
