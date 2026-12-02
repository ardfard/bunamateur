-- Sticky prerequisite unlocks: highest SRS stage ever reached per user/point.
ALTER TABLE user_progress
    ADD COLUMN IF NOT EXISTS max_srs_stage INTEGER NOT NULL DEFAULT 0;

UPDATE user_progress SET max_srs_stage = GREATEST(max_srs_stage, srs_stage);

CREATE OR REPLACE FUNCTION user_progress_raise_max_srs_stage() RETURNS trigger AS $$
BEGIN
    -- On UPDATE, NEW.max_srs_stage carries the old value unless the statement sets it,
    -- so the max only rises; an explicit reset (max = 0, stage = 0) stays 0.
    NEW.max_srs_stage := GREATEST(COALESCE(NEW.max_srs_stage, 0), NEW.srs_stage);
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_user_progress_max_srs_stage ON user_progress;
CREATE TRIGGER trg_user_progress_max_srs_stage
    BEFORE INSERT OR UPDATE ON user_progress
    FOR EACH ROW EXECUTE FUNCTION user_progress_raise_max_srs_stage();
