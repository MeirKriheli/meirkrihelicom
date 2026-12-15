ALTER TABLE posts ADD COLUMN is_draft BOOLEAN NOT NULL DEFAULT TRUE;

-- Posts that exist before drafts were introduced are already live.
UPDATE posts SET is_draft = FALSE;
