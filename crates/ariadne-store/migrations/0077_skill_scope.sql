-- What a skill of the user's own is for. A shipped skill has its scope in the
-- catalog and none here, and a skill from before this has none.
ALTER TABLE skills ADD COLUMN scope TEXT
    CHECK (scope IN ('orchestrate', 'produce', 'review', 'explain', 'operate', 'specification'));
