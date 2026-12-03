-- Record the pre-review SRS state on each review log so undo restores server-known values
-- instead of trusting client-supplied stages. NULL for logs written before this migration.
ALTER TABLE review_logs
    ADD COLUMN IF NOT EXISTS previous_srs_stage INTEGER,
    ADD COLUMN IF NOT EXISTS previous_ghost_level INTEGER;
