-- Per-user IANA timezone that decides when the learner's "today" starts and ends
-- (daily goal, streak, heatmap). Existing review_logs are untouched; days are derived at read time.
--
-- timezone_set stays FALSE until the browser reports a zone or the learner picks one, so automatic
-- detection runs once and never overwrites a deliberate choice (including an explicit 'UTC').
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS timezone TEXT NOT NULL DEFAULT 'UTC',
    ADD COLUMN IF NOT EXISTS timezone_set BOOLEAN NOT NULL DEFAULT FALSE;
