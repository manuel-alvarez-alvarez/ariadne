-- The two options of a repository: where finished work goes, and the tool of
-- its specifications. The landing is set here, while the default workflow
-- still says how the repository lands.
ALTER TABLE repositories ADD COLUMN landing TEXT NOT NULL DEFAULT 'merge'
    CHECK (landing IN ('merge', 'pr'));
ALTER TABLE repositories ADD COLUMN specification TEXT NOT NULL DEFAULT 'openspec';
UPDATE repositories SET landing = 'pr' WHERE default_workflow = 'develop-review-pr';
