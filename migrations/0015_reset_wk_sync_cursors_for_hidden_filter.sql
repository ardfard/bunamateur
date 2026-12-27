-- Reset stored WaniKani incremental sync cursors once so already-connected accounts
-- perform a full resync on their next Sync Now or auto-sync and purge any previously
-- stored hidden kanji/vocabulary subjects.
UPDATE wk_profile
SET assignments_updated_after = NULL,
    assignments_etag = NULL,
    subjects_updated_after = NULL,
    subjects_etag = NULL
WHERE api_token IS NOT NULL;
