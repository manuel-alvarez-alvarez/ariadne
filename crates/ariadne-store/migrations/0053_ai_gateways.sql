CREATE TABLE ai_gateways (
    name TEXT PRIMARY KEY NOT NULL,
    base_url TEXT NOT NULL,
    api_key TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
