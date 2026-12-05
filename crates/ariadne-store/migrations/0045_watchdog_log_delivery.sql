CREATE TABLE watchdog_log_delivery (
 location TEXT PRIMARY KEY,
 incident_id TEXT NOT NULL,
 pending INTEGER NOT NULL,
 blocked_until TEXT NOT NULL
);
INSERT INTO watchdog_log_delivery(location,incident_id,pending,blocked_until)
SELECT json_extract(subject,'$.id'),id,0,strftime('%Y-%m-%dT%H:%M:%fZ',MAX(told_at),'+1 hour')
FROM watchdog_incidents WHERE kind='log' AND told_at IS NOT NULL
GROUP BY json_extract(subject,'$.id');
