use crate::audio::{AudioConfig, AudioService};
use crate::crypto::TokenCipher;
use crate::curriculum::{PointKind, PointStatus, validate_lesson_related_order};
use crate::email::{
    DEFAULT_APP_PUBLIC_URL, DEFAULT_EMAIL_FROM, DynEmailSender, NoopLogEmailSender,
};
use crate::gating::{GatingContext, PrereqState};
use crate::lesson::{GrammarLesson, load_embedded_lessons};
use crate::models::{
    AccountProfileResponse, AccountSessionInfo, AuthUserInfo, CompleteOnboardingRequest,
    ConjugationItem, ContentVersionInfo, DailyActivityPoint, DashboardStats, DetectedGrammar,
    ForecastBucket, GrammarPointDetail, GrammarPointSummary, GrammarSentence,
    ImportProgressResponse, JlptAccuracyRow, JlptProgress, LeechGrammarItem, OnboardingState,
    PlacementAnswerSubmission, PlacementQuestion, ProgressExportPayload,
    ProgressExportRow, ReadingAnalyzeResponse, ReadingPassage, ReviewAnswer, ReviewQueueItem,
    SaveVocabBookmarkRequest, SrsSettings, SrsTierCount, StudyAnalyticsResponse, StudyEventRequest,
    UpdateSrsSettingsRequest, VocabBookmark, WaniKaniKanjiLevelGroup, WaniKaniStatus,
    WaniKaniSyncStatus,
};
use crate::nlp::{
    AnalyzedToken, NlpAnalysis, WkSubjectLookup, analyze_japanese_text,
    match_pattern_against_analysis,
};
use crate::oauth::{GoogleOAuthConfig, GoogleProfile, derive_username_base};
use crate::observability::MetricsRegistry;
use crate::reading_phrases::{
    ReadingPhrase, apply_wk_enrichment_phrases, apply_wk_enrichment_tokens,
    group_tokens_into_phrases,
};
use crate::security::{RateLimiter, SecurityConfig};
use crate::seed_data::{SEED_CONJUGATIONS, SEED_PASSAGES};
use crate::seed_data_extra::{CONTENT_SCHEMA_VERSION, all_seed_grammar, sentences_for_grammar};
use crate::sentence_select::{
    SentenceCandidate, SentenceExposure, classify_sentence_form, select_next_sentence,
};
use crate::srs::{
    GhostIntensity, GradeOutcome, SrsTransition, compute_srs_transition_with_intensity,
    grade_answer, srs_interval_hours, srs_stage_label,
};
use crate::wanikani::{
    DEFAULT_WK_API_BASE, WaniKaniClient, WaniKaniSyncCursor, WaniKaniSyncProgress,
    WaniKaniSyncResult, compute_kanji_readiness, strip_ruby_markup,
};
use anyhow::{Context, Result};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration as StdDuration;

pub const DEFAULT_DATABASE_URL: &str = "postgres://ardfard@127.0.0.1:5432/bunamateur_dev";

pub const LEECH_MIN_INCORRECT: i32 = 2;
pub const LEECH_MIN_ATTEMPTS: i32 = 3;
pub const LEECH_MIN_MISS_RATE_NUM: i64 = 35;
pub const LEECH_MIN_MISS_RATE_DEN: i64 = 100;
pub const TOP_LEECHES_LIMIT: i64 = 8;

/// Single source of truth for classifying a grammar point as a leech across
/// `list_grammar_summaries`, `compute_dashboard`, and `compute_study_analytics`.
///
/// Uses exact integer cross-multiplication to avoid `f32` vs `DOUBLE PRECISION`
/// rounding drift at exact 35% miss-rate boundaries (for example, `7/20`).
pub fn is_leech_progress(correct_count: i32, incorrect_count: i32) -> bool {
    if incorrect_count < LEECH_MIN_INCORRECT || correct_count < 0 {
        return false;
    }
    let incorrect = i64::from(incorrect_count);
    let total = i64::from(correct_count) + incorrect;
    total >= i64::from(LEECH_MIN_ATTEMPTS)
        && incorrect * LEECH_MIN_MISS_RATE_DEN >= total * LEECH_MIN_MISS_RATE_NUM
}

/// Builds a SQL predicate matching [`is_leech_progress`] from the same constants.
fn leech_sql_predicate(table_prefix: &str) -> String {
    let c = format!("{table_prefix}correct_count");
    let i = format!("{table_prefix}incorrect_count");
    format!(
        "({i} >= {LEECH_MIN_INCORRECT} AND {c} >= 0 AND ({c}::BIGINT + {i}::BIGINT) >= {LEECH_MIN_ATTEMPTS} AND ({i}::BIGINT * {LEECH_MIN_MISS_RATE_DEN}) >= (({c}::BIGINT + {i}::BIGINT) * {LEECH_MIN_MISS_RATE_NUM}))"
    )
}

pub type WkSyncInflightMap = Arc<tokio::sync::Mutex<HashMap<i64, (u64, Arc<AtomicBool>)>>>;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cipher: TokenCipher,
    pub security: SecurityConfig,
    pub rate_limiter: RateLimiter,
    pub mailer: DynEmailSender,
    pub app_public_url: String,
    pub google_oauth: GoogleOAuthConfig,
    pub wk_api_base_url: String,
    pub wk_sync_inflight: WkSyncInflightMap,
    pub wk_sync_gen: Arc<AtomicU64>,
    pub audio: AudioService,
    pub metrics: MetricsRegistry,
}

impl AppState {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let cipher = TokenCipher::from_env()?;
        let security = SecurityConfig::default();
        Self::connect_with_config(database_url, cipher, security).await
    }

    pub async fn connect_with_config(
        database_url: &str,
        cipher: TokenCipher,
        security: SecurityConfig,
    ) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(StdDuration::from_secs(10))
            .connect(database_url)
            .await
            .with_context(|| {
                format!(
                    "Failed to connect to PostgreSQL ({})",
                    sanitize_database_url(database_url)
                )
            })?;

        Self::from_pool_with_config(pool, cipher, security).await
    }

    pub async fn from_pool(pool: PgPool) -> Result<Self> {
        Self::from_pool_with_config(
            pool,
            TokenCipher::generate_ephemeral(),
            SecurityConfig::default(),
        )
        .await
    }

    pub async fn from_pool_with_config(
        pool: PgPool,
        cipher: TokenCipher,
        security: SecurityConfig,
    ) -> Result<Self> {
        crate::srs::init_known_incorrect()?;
        run_migrations(&pool).await?;
        seed_content(&pool).await?;
        if let Err(e) = reset_stale_wk_running_jobs(&pool).await {
            tracing::warn!(error = %e, "Failed to reset stale running WaniKani sync jobs on startup");
        }
        let rate_limiter = RateLimiter::new(security.rate_limits.clone(), security.trust_proxy);
        let mailer: DynEmailSender =
            Arc::new(NoopLogEmailSender::new(DEFAULT_EMAIL_FROM.to_string()));
        let wk_api_base_url = std::env::var("WANIKANI_API_BASE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_WK_API_BASE.to_string());
        Ok(Self {
            pool,
            cipher,
            security,
            rate_limiter,
            mailer,
            app_public_url: DEFAULT_APP_PUBLIC_URL.to_string(),
            google_oauth: GoogleOAuthConfig::default(),
            wk_api_base_url,
            wk_sync_inflight: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            wk_sync_gen: Arc::new(AtomicU64::new(0)),
            audio: AudioService::new(AudioConfig::from_env()),
            metrics: MetricsRegistry::new(),
        })
    }

    pub fn with_mailer(mut self, mailer: DynEmailSender, app_public_url: String) -> Self {
        self.mailer = mailer;
        self.app_public_url = app_public_url;
        self
    }

    pub fn with_google_oauth(mut self, google_oauth: GoogleOAuthConfig) -> Self {
        self.google_oauth = google_oauth;
        self
    }

    pub fn with_wk_api_base_url(mut self, url: String) -> Self {
        self.wk_api_base_url = url;
        self
    }

    pub fn with_audio(mut self, audio: AudioService) -> Self {
        self.audio = audio;
        self
    }

    pub fn with_metrics(mut self, metrics: MetricsRegistry) -> Self {
        self.metrics = metrics;
        self
    }
}

pub async fn ping_database(pool: &PgPool) -> Result<()> {
    let _: i32 = sqlx::query_scalar("SELECT 1").fetch_one(pool).await?;
    Ok(())
}

/// Redacts `password=...` and `sslpassword=...` tokens from a libpq key=value DSN string
/// (supporting both unquoted and single-quoted values).
fn sanitize_libpq_kv_dsn(dsn: &str) -> String {
    let bytes = dsn.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        // Copy leading whitespace verbatim.
        let ws_start = i;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&dsn[ws_start..i]);
        if i >= len {
            break;
        }

        // Read key up to '=' or whitespace.
        let token_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key_end = i;

        // Skip optional whitespace before '='.
        let mut eq_scan = i;
        while eq_scan < len && bytes[eq_scan].is_ascii_whitespace() {
            eq_scan += 1;
        }
        if eq_scan >= len || bytes[eq_scan] != b'=' {
            // Bare token without '='; copy verbatim.
            out.push_str(&dsn[token_start..i]);
            continue;
        }

        // Advance past '=' and optional whitespace before value.
        let key = &dsn[token_start..key_end];
        i = eq_scan + 1;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        // Parse single-quoted or unquoted value.
        if i < len && bytes[i] == b'\'' {
            i += 1; // opening quote
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'\'' {
                    i += 1;
                    if i < len && bytes[i] == b'\'' {
                        // Doubled single-quote escape
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else {
            while i < len && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }

        if key.eq_ignore_ascii_case("password") || key.eq_ignore_ascii_case("sslpassword") {
            out.push_str(key);
            out.push_str("=[REDACTED]");
        } else {
            out.push_str(&dsn[token_start..i]);
        }
    }

    out
}

/// Redacts any password embedded in a PostgreSQL connection URL (userinfo, query string
/// `password`/`sslpassword`) or libpq key=value DSN before logging.
pub fn sanitize_database_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return sanitize_libpq_kv_dsn(url);
    };

    // Split remainder on first '/' or '?' to isolate authority from path/query.
    let split_idx = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, suffix) = rest.split_at(split_idx);

    // Use the LAST '@' in authority so passwords containing '@' do not leak.
    let sanitized_authority = if let Some((userinfo, host)) = authority.rsplit_once('@') {
        let safe_user = userinfo.split(':').next().unwrap_or("");
        if safe_user.is_empty() {
            host.to_string()
        } else {
            format!("{}@{}", safe_user, host)
        }
    } else {
        authority.to_string()
    };

    // Redact any `password=...` or `sslpassword=...` query parameter (case-insensitively).
    let sanitized_suffix = if let Some(q_pos) = suffix.find('?') {
        let (path_part, query_with_q) = suffix.split_at(q_pos);
        let query = &query_with_q[1..];
        let (query_body, fragment) = match query.find('#') {
            Some(f_pos) => (&query[..f_pos], Some(&query[f_pos..])),
            None => (query, None),
        };
        let sanitized_params: Vec<String> = query_body
            .split('&')
            .map(|pair| {
                if let Some((k, _v)) = pair.split_once('=')
                    && (k.eq_ignore_ascii_case("password") || k.eq_ignore_ascii_case("sslpassword"))
                {
                    format!("{}=[REDACTED]", k)
                } else {
                    pair.to_string()
                }
            })
            .collect();
        let mut out = format!("{}?{}", path_part, sanitized_params.join("&"));
        if let Some(frag) = fragment {
            out.push_str(frag);
        }
        out
    } else {
        suffix.to_string()
    };

    format!("{}://{}{}", scheme, sanitized_authority, sanitized_suffix)
}

pub async fn run_migrations(pool: &PgPool) -> Result<()> {
    let mut migrator = sqlx::migrate!("./migrations");
    // Rolling back starts an older binary on a database that newer migrations already changed.
    // Migrations are additive, so it can run there, but by default sqlx refuses to start.
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .context("Failed to run embedded PostgreSQL migrations")?;
    Ok(())
}

/// Computes a deterministic SHA-256 checksum for the embedded curriculum catalog.
pub fn compute_curriculum_checksum() -> (String, i32, i32) {
    compute_curriculum_checksum_with(crate::curriculum::curriculum_json())
}

/// Checksum over seed content plus the given curriculum JSON bytes.
pub fn compute_curriculum_checksum_with(curriculum_json: &str) -> (String, i32, i32) {
    let mut hasher = Sha256::new();
    let all = all_seed_grammar();
    let mut total_sentences: i32 = 0;

    hasher.update(CONTENT_SCHEMA_VERSION.to_le_bytes());
    hasher.update(b"curriculum.json|");
    hasher.update(curriculum_json.as_bytes());
    for g in &all {
        hasher.update(g.slug.as_bytes());
        hasher.update(b"|");
        hasher.update(g.title.as_bytes());
        hasher.update(b"|");
        hasher.update(g.meaning.as_bytes());
        hasher.update(b"|");
        hasher.update(g.jlpt_level.as_bytes());
        hasher.update(b"|");
        hasher.update(g.study_path.as_bytes());
        for s in sentences_for_grammar(g) {
            total_sentences += 1;
            hasher.update(s.jp_before.as_bytes());
            hasher.update(s.answer.as_bytes());
            hasher.update(s.jp_after.as_bytes());
            hasher.update(s.hint.as_bytes());
        }
    }
    for p in SEED_PASSAGES {
        hasher.update(p.title.as_bytes());
        hasher.update(p.content_ruby.as_bytes());
    }
    for c in SEED_CONJUGATIONS {
        hasher.update(c.dictionary.as_bytes());
        hasher.update(c.target_form.as_bytes());
    }

    (
        hex::encode(hasher.finalize()),
        all.len() as i32,
        total_sentences,
    )
}

const SEED_ADVISORY_LOCK_KEY: i64 = 0x6275_6e61_6d61_7465; // "bunamate"

/// Idempotently upserts shared static curriculum content (grammar points, sentences,
/// reading passages, conjugation drills) with version & checksum tracking, without
/// touching any user-scoped tables.
pub async fn seed_content(pool: &PgPool) -> Result<()> {
    seed_content_with_curriculum_json(pool, crate::curriculum::curriculum_json()).await
}

/// Seeds shared content from the given curriculum JSON (parsed and validated first). The recorded
/// checksum covers these exact bytes, so injected curricula (tests) get their own checksum.
pub async fn seed_content_with_curriculum_json(pool: &PgPool, curriculum_json: &str) -> Result<()> {
    let curriculum = &crate::curriculum::parse_curriculum(curriculum_json)?;
    let all_grammar = all_seed_grammar();
    let seeded_slugs: HashSet<&str> = all_grammar.iter().map(|g| g.slug).collect();
    if let Err(errors) = crate::curriculum::validate_curriculum(curriculum, &seeded_slugs) {
        anyhow::bail!(
            "Curriculum validation failed during seed_content ({} error(s)):\n{}",
            errors.len(),
            errors.join("\n")
        );
    }
    let (checksum, item_count, sentence_count) = compute_curriculum_checksum_with(curriculum_json);
    let lessons = load_embedded_lessons().context("Failed to load embedded grammar lessons")?;
    if let Err(errors) = validate_lesson_related_order(curriculum, &lessons) {
        anyhow::bail!(
            "Lesson related-order validation failed ({} error(s)):\n{}",
            errors.len(),
            errors.join("\n")
        );
    }

    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEED_ADVISORY_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    for g in &all_grammar {
        let patterns: Vec<String> = g.match_patterns.iter().map(|s| (*s).to_string()).collect();
        let lesson_json = lessons.get(g.slug).cloned().map(sqlx::types::Json);

        let grammar_id: i64 = sqlx::query_scalar(
            "INSERT INTO grammar_points
                 (slug, title, reading, meaning, jlpt_level, study_path, structure, nuance, caution, confusable_with, pitch_note, match_patterns, content_version, lesson)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
             ON CONFLICT (slug) DO UPDATE SET
                 title = EXCLUDED.title,
                 reading = EXCLUDED.reading,
                 meaning = EXCLUDED.meaning,
                 jlpt_level = EXCLUDED.jlpt_level,
                 study_path = EXCLUDED.study_path,
                 structure = EXCLUDED.structure,
                 nuance = EXCLUDED.nuance,
                 caution = EXCLUDED.caution,
                 confusable_with = EXCLUDED.confusable_with,
                 pitch_note = EXCLUDED.pitch_note,
                 match_patterns = EXCLUDED.match_patterns,
                 content_version = EXCLUDED.content_version,
                 lesson = EXCLUDED.lesson
             RETURNING id",
        )
        .bind(g.slug)
        .bind(g.title)
        .bind(g.reading)
        .bind(g.meaning)
        .bind(g.jlpt_level)
        .bind(g.study_path)
        .bind(g.structure)
        .bind(g.nuance)
        .bind(g.caution)
        .bind(g.confusable_with)
        .bind(g.pitch_note)
        .bind(&patterns)
        .bind(CONTENT_SCHEMA_VERSION)
        .bind(lesson_json)
        .fetch_one(&mut *tx)
        .await?;

        let sentences = sentences_for_grammar(g);
        for (pos, s) in sentences.iter().enumerate() {
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            sqlx::query(
                "INSERT INTO grammar_sentences
                     (grammar_id, position, jp_before, jp_after, answer, alt_answers, hint, english, nuance_note, content_version)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                 ON CONFLICT (grammar_id, position) DO UPDATE SET
                     jp_before = EXCLUDED.jp_before,
                     jp_after = EXCLUDED.jp_after,
                     answer = EXCLUDED.answer,
                     alt_answers = EXCLUDED.alt_answers,
                     hint = EXCLUDED.hint,
                     english = EXCLUDED.english,
                     nuance_note = EXCLUDED.nuance_note,
                     content_version = EXCLUDED.content_version",
            )
            .bind(grammar_id)
            .bind(pos as i32)
            .bind(s.jp_before)
            .bind(s.jp_after)
            .bind(s.answer)
            .bind(&alts)
            .bind(s.hint)
            .bind(s.english)
            .bind(s.nuance_note)
            .bind(CONTENT_SCHEMA_VERSION)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Second pass: upsert curriculum units and attach metadata to existing grammar rows.
    //
    // Gating: a prerequisite slug with no grammar_points row (planned) counts as met; see src/gating.rs.
    for unit in &curriculum.units {
        sqlx::query(
            "INSERT INTO units (id, n, level, title, goal, sort_order)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
                 n = EXCLUDED.n,
                 level = EXCLUDED.level,
                 title = EXCLUDED.title,
                 goal = EXCLUDED.goal,
                 sort_order = EXCLUDED.sort_order",
        )
        .bind(&unit.id)
        .bind(unit.n)
        .bind(&unit.level)
        .bind(&unit.title)
        .bind(&unit.goal)
        .bind(unit.sort_order)
        .execute(&mut *tx)
        .await?;

        for point in &unit.points {
            if point.status != PointStatus::Existing {
                // Planned / contrast-without-row: do not create grammar_points rows.
                continue;
            }
            let kind = match point.kind {
                PointKind::Point => "point",
                PointKind::Contrast => "contrast",
            };
            let updated = sqlx::query(
                "UPDATE grammar_points
                 SET unit_id = $1, sort_order = $2, prerequisites = $3, kind = $4, jlpt_level = $5
                 WHERE slug = $6",
            )
            .bind(&unit.id)
            .bind(point.sort_order)
            .bind(&point.prerequisites)
            .bind(kind)
            .bind(&point.level)
            .bind(&point.slug)
            .execute(&mut *tx)
            .await?;
            if updated.rows_affected() == 0 {
                anyhow::bail!(
                    "Curriculum existing slug '{}' has no grammar_points row to update",
                    point.slug
                );
            }
        }
    }

    // Clear stale placement for seeded rows that are not among curriculum.existing_points()
    // (sketch.existing today; also any future move out of a unit). Re-seeding must leave
    // those rows unplaced so unit_id / sort_order / prerequisites / kind do not linger.
    let placed_existing: HashSet<&str> = curriculum
        .existing_points()
        .into_iter()
        .map(|p| p.slug.as_str())
        .collect();
    let unplaced_seeded: Vec<&str> = seeded_slugs
        .iter()
        .copied()
        .filter(|slug| !placed_existing.contains(slug))
        .collect();
    if !unplaced_seeded.is_empty() {
        sqlx::query(
            "UPDATE grammar_points
             SET unit_id = NULL, sort_order = NULL, prerequisites = '{}', kind = 'point'
             WHERE slug = ANY($1)",
        )
        .bind(&unplaced_seeded)
        .execute(&mut *tx)
        .await?;
    }

    // Remove units no longer present in the curriculum. First unplace any remaining row that still
    // points at a removed unit (e.g. a retired grammar point no longer in the seed set), so the
    // DELETE cannot hit the grammar_points.unit_id foreign key.
    let unit_ids: Vec<&str> = curriculum.units.iter().map(|u| u.id.as_str()).collect();
    sqlx::query(
        "UPDATE grammar_points
         SET unit_id = NULL, sort_order = NULL, prerequisites = '{}', kind = 'point'
         WHERE unit_id IS NOT NULL AND NOT (unit_id = ANY($1))",
    )
    .bind(&unit_ids)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM units WHERE NOT (id = ANY($1))")
        .bind(&unit_ids)
        .execute(&mut *tx)
        .await?;

    // Also sync `jlpt_level` for sketch.existing points so every grammar_points row stays aligned
    // with `content/curriculum.json` even before full units exist for N2/N1.
    for sketch_level in &curriculum.sketch {
        for point in &sketch_level.existing {
            sqlx::query(
                "UPDATE grammar_points
                 SET jlpt_level = $1
                 WHERE slug = $2",
            )
            .bind(&sketch_level.level)
            .bind(&point.slug)
            .execute(&mut *tx)
            .await?;
        }
    }

    for p in SEED_PASSAGES {
        sqlx::query(
            "INSERT INTO reading_passages (title, jlpt_level, topic, content_ruby, english)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (title) DO UPDATE SET
                 jlpt_level = EXCLUDED.jlpt_level,
                 topic = EXCLUDED.topic,
                 content_ruby = EXCLUDED.content_ruby,
                 english = EXCLUDED.english",
        )
        .bind(p.title)
        .bind(p.jlpt_level)
        .bind(p.topic)
        .bind(p.content_ruby)
        .bind(p.english)
        .execute(&mut *tx)
        .await?;
    }

    for c in SEED_CONJUGATIONS {
        sqlx::query(
            "INSERT INTO conjugation_items
                 (dictionary, reading, meaning, word_type, target_form, target_label, answer_kana, answer_kanji, rule_explanation, example_jp, example_en)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (dictionary, target_form) DO UPDATE SET
                 reading = EXCLUDED.reading,
                 meaning = EXCLUDED.meaning,
                 word_type = EXCLUDED.word_type,
                 target_label = EXCLUDED.target_label,
                 answer_kana = EXCLUDED.answer_kana,
                 answer_kanji = EXCLUDED.answer_kanji,
                 rule_explanation = EXCLUDED.rule_explanation,
                 example_jp = EXCLUDED.example_jp,
                 example_en = EXCLUDED.example_en",
        )
        .bind(c.dictionary)
        .bind(c.reading)
        .bind(c.meaning)
        .bind(c.word_type)
        .bind(c.target_form)
        .bind(c.target_label)
        .bind(c.answer_kana)
        .bind(c.answer_kanji)
        .bind(c.rule_explanation)
        .bind(c.example_jp)
        .bind(c.example_en)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "INSERT INTO content_versions (content_key, version, checksum, item_count, sentence_count, applied_at)
         VALUES ('curriculum', $1, $2, $3, $4, NOW())
         ON CONFLICT (content_key) DO UPDATE SET
             version = EXCLUDED.version,
             checksum = EXCLUDED.checksum,
             item_count = EXCLUDED.item_count,
             sentence_count = EXCLUDED.sentence_count,
             applied_at = NOW()",
    )
    .bind(CONTENT_SCHEMA_VERSION)
    .bind(&checksum)
    .bind(item_count)
    .bind(sentence_count)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

#[derive(FromRow)]
struct ContentVersionRow {
    content_key: String,
    version: i32,
    checksum: String,
    item_count: i32,
    sentence_count: i32,
    applied_at: DateTime<Utc>,
}

pub async fn get_content_version(pool: &PgPool) -> Result<Option<ContentVersionInfo>> {
    let row: Option<ContentVersionRow> = sqlx::query_as(
        "SELECT content_key, version, checksum, item_count, sentence_count, applied_at
         FROM content_versions
         WHERE content_key = 'curriculum'",
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| ContentVersionInfo {
        content_key: r.content_key,
        version: r.version,
        checksum: r.checksum,
        item_count: r.item_count,
        sentence_count: r.sentence_count,
        applied_at: r.applied_at.to_rfc3339(),
    }))
}

// ---------------------------------------------------------------------------
// Users & Sessions
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum CreateUserError {
    EmailTaken,
    UsernameTaken,
    Other(anyhow::Error),
}

#[derive(FromRow)]
struct UserRow {
    id: i64,
    email: String,
    username: String,
    avatar_url: Option<String>,
    email_verified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<UserRow> for AuthUserInfo {
    fn from(r: UserRow) -> Self {
        Self {
            id: r.id,
            email: r.email,
            username: r.username,
            avatar_url: r.avatar_url,
            email_verified: r.email_verified_at.is_some(),
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

pub async fn create_user(
    pool: &PgPool,
    email: &str,
    username: &str,
    password_hash: &str,
) -> std::result::Result<AuthUserInfo, CreateUserError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| CreateUserError::Other(e.into()))?;

    let row: UserRow = match sqlx::query_as(
        "INSERT INTO users (email, username, password_hash)
         VALUES ($1, $2, $3)
         RETURNING id, email, username, avatar_url, email_verified_at, created_at",
    )
    .bind(email)
    .bind(username)
    .bind(password_hash)
    .fetch_one(&mut *tx)
    .await
    {
        Ok(r) => r,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            let constraint = db_err.constraint().unwrap_or("");
            if constraint.contains("username") {
                return Err(CreateUserError::UsernameTaken);
            }
            return Err(CreateUserError::EmailTaken);
        }
        Err(e) => return Err(CreateUserError::Other(e.into())),
    };

    sqlx::query(
        "INSERT INTO wk_profile (user_id, smart_furigana, highlight_known_kanji)
         VALUES ($1, TRUE, TRUE)
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(row.id)
    .execute(&mut *tx)
    .await
    .map_err(|e| CreateUserError::Other(e.into()))?;

    tx.commit()
        .await
        .map_err(|e| CreateUserError::Other(e.into()))?;

    Ok(row.into())
}

#[derive(FromRow)]
struct UserWithPasswordRow {
    id: i64,
    email: String,
    username: String,
    avatar_url: Option<String>,
    email_verified_at: Option<DateTime<Utc>>,
    password_hash: String,
    created_at: DateTime<Utc>,
}

pub async fn find_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<(AuthUserInfo, String)>> {
    let row: Option<UserWithPasswordRow> = sqlx::query_as(
        "SELECT id, email, username, avatar_url, email_verified_at, password_hash, created_at
         FROM users
         WHERE LOWER(email) = LOWER($1)",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| {
        (
            AuthUserInfo {
                id: r.id,
                email: r.email,
                username: r.username,
                avatar_url: r.avatar_url,
                email_verified: r.email_verified_at.is_some(),
                created_at: r.created_at.to_rfc3339(),
            },
            r.password_hash,
        )
    }))
}

#[derive(Debug)]
pub enum GoogleUpsertError {
    IdentityConflict,
    Other(anyhow::Error),
}

impl std::fmt::Display for GoogleUpsertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IdentityConflict => {
                write!(
                    f,
                    "This email is already linked to a different Google account"
                )
            }
            Self::Other(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for GoogleUpsertError {}

/// Finds, links, or creates a user from a verified Google OIDC profile.
/// Returns `(user, is_new_user)`.
pub async fn upsert_google_user(
    pool: &PgPool,
    profile: &GoogleProfile,
) -> std::result::Result<(AuthUserInfo, bool), GoogleUpsertError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    // 1. Existing linked Google identity
    let existing_linked: Option<UserRow> = sqlx::query_as(
        "SELECT u.id, u.email, u.username, u.avatar_url, u.email_verified_at, u.created_at
         FROM oauth_identities o
         JOIN users u ON u.id = o.user_id
         WHERE o.provider = 'google' AND o.provider_user_id = $1",
    )
    .bind(&profile.sub)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    if let Some(user) = existing_linked {
        // Lock `users` before `oauth_identities`. Concurrent callbacks that miss the
        // identity lookup take `SELECT ... FOR UPDATE` on the email user, then refresh
        // the identity; updating the identity first here inverts that order and can deadlock.
        sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE")
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?;

        sqlx::query(
            "UPDATE oauth_identities
             SET email = $2, avatar_url = $3, updated_at = NOW()
             WHERE provider = 'google' AND provider_user_id = $1",
        )
        .bind(&profile.sub)
        .bind(&profile.email)
        .bind(profile.picture.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;

        let updated: UserRow = sqlx::query_as(
            "UPDATE users
             SET avatar_url = COALESCE(avatar_url, $2),
                 email_verified_at = COALESCE(email_verified_at, NOW()),
                 updated_at = NOW()
             WHERE id = $1
             RETURNING id, email, username, avatar_url, email_verified_at, created_at",
        )
        .bind(user.id)
        .bind(profile.picture.as_deref())
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;

        tx.commit()
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?;
        return Ok((updated.into(), false));
    }

    // 2. Existing user with matching email (locked FOR UPDATE to prevent linking races)
    let existing_by_email: Option<UserRow> = sqlx::query_as(
        "SELECT id, email, username, avatar_url, email_verified_at, created_at
         FROM users
         WHERE LOWER(email) = LOWER($1)
         FOR UPDATE",
    )
    .bind(&profile.email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    if let Some(user) = existing_by_email {
        // Refuse to overwrite an existing linked Google identity with a different `sub`.
        let existing_google_sub: Option<String> = sqlx::query_scalar(
            "SELECT provider_user_id
             FROM oauth_identities
             WHERE user_id = $1 AND provider = 'google'",
        )
        .bind(user.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;

        match existing_google_sub.as_deref() {
            Some(linked_sub) if linked_sub != profile.sub => {
                let _ = tx.rollback().await;
                return Err(GoogleUpsertError::IdentityConflict);
            }
            Some(_) => {
                // Already linked to this same Google account: a concurrent callback committed the
                // link while we waited on the row lock. Refresh it like step 1 and stop, skipping
                // the link/neutralize path (which would otherwise fail or drop fresh sessions).
                sqlx::query(
                    "UPDATE oauth_identities
                     SET email = $2, avatar_url = $3, updated_at = NOW()
                     WHERE provider = 'google' AND provider_user_id = $1",
                )
                .bind(&profile.sub)
                .bind(&profile.email)
                .bind(profile.picture.as_deref())
                .execute(&mut *tx)
                .await
                .map_err(|e| GoogleUpsertError::Other(e.into()))?;
                tx.commit()
                    .await
                    .map_err(|e| GoogleUpsertError::Other(e.into()))?;
                return Ok((user.into(), false));
            }
            None => {}
        }

        // Pre-account takeover defense: if the existing local account's email was never verified,
        // neutralize any attacker-controlled credentials, active sessions, and pending tokens
        // atomically before treating Google's verified email as authoritative.
        let updated: UserRow = if user.email_verified_at.is_none() {
            sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                .bind(user.id)
                .execute(&mut *tx)
                .await
                .map_err(|e| GoogleUpsertError::Other(e.into()))?;

            sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1")
                .bind(user.id)
                .execute(&mut *tx)
                .await
                .map_err(|e| GoogleUpsertError::Other(e.into()))?;

            sqlx::query("DELETE FROM email_verification_tokens WHERE user_id = $1")
                .bind(user.id)
                .execute(&mut *tx)
                .await
                .map_err(|e| GoogleUpsertError::Other(e.into()))?;

            // Clear any attacker-planted WaniKani credentials/subjects on the unverified account.
            sqlx::query(
                "UPDATE wk_profile
                 SET api_token = NULL,
                     is_demo = FALSE,
                     username = NULL,
                     level = 0,
                     lessons_available = 0,
                     reviews_available = 0,
                     last_synced_at = NULL,
                     sync_status = 'idle',
                     sync_progress_pages = 0,
                     sync_progress_items = 0,
                     sync_message = '',
                     sync_error = NULL,
                     sync_started_at = NULL,
                     user_etag = NULL,
                     summary_etag = NULL,
                     assignments_updated_after = NULL,
                     assignments_etag = NULL,
                     subjects_updated_after = NULL,
                     subjects_etag = NULL
                 WHERE user_id = $1",
            )
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?;

            sqlx::query("DELETE FROM wk_subjects WHERE user_id = $1")
                .bind(user.id)
                .execute(&mut *tx)
                .await
                .map_err(|e| GoogleUpsertError::Other(e.into()))?;

            sqlx::query_as(
                "UPDATE users
                 SET password_hash = '!oauth-google',
                     avatar_url = COALESCE(avatar_url, $2),
                     email_verified_at = NOW(),
                     updated_at = NOW()
                 WHERE id = $1
                 RETURNING id, email, username, avatar_url, email_verified_at, created_at",
            )
            .bind(user.id)
            .bind(profile.picture.as_deref())
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?
        } else {
            sqlx::query_as(
                "UPDATE users
                 SET avatar_url = COALESCE(avatar_url, $2),
                     updated_at = NOW()
                 WHERE id = $1
                 RETURNING id, email, username, avatar_url, email_verified_at, created_at",
            )
            .bind(user.id)
            .bind(profile.picture.as_deref())
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?
        };

        // Insert without ON CONFLICT DO UPDATE so a linked Google sub can never be overwritten.
        let insert_res = sqlx::query(
            "INSERT INTO oauth_identities (user_id, provider, provider_user_id, email, avatar_url)
             VALUES ($1, 'google', $2, $3, $4)",
        )
        .bind(user.id)
        .bind(&profile.sub)
        .bind(&profile.email)
        .bind(profile.picture.as_deref())
        .execute(&mut *tx)
        .await;

        if let Err(err) = insert_res {
            if let Some(db_err) = err.as_database_error()
                && db_err.code().as_deref() == Some("23505")
            {
                let _ = tx.rollback().await;
                return Err(GoogleUpsertError::IdentityConflict);
            }
            return Err(GoogleUpsertError::Other(err.into()));
        }

        tx.commit()
            .await
            .map_err(|e| GoogleUpsertError::Other(e.into()))?;
        return Ok((updated.into(), false));
    }

    // 3. Brand-new Google user: pick a unique sanitized username
    let base_username = derive_username_base(profile.name.as_deref(), &profile.email);
    let mut chosen_username = base_username.clone();
    for attempt in 0..10u32 {
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(username) = LOWER($1))",
        )
        .bind(&chosen_username)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;
        if !taken {
            break;
        }
        let mut suffix_bytes = [0u8; 3];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut suffix_bytes);
        let suffix = hex::encode(suffix_bytes);
        chosen_username = format!(
            "{}_{}",
            base_username,
            &suffix[..4 + (attempt > 3) as usize]
        );
    }

    let created: UserRow = sqlx::query_as(
        "INSERT INTO users (email, username, password_hash, avatar_url, email_verified_at)
         VALUES ($1, $2, '!oauth-google', $3, NOW())
         RETURNING id, email, username, avatar_url, email_verified_at, created_at",
    )
    .bind(&profile.email)
    .bind(&chosen_username)
    .bind(profile.picture.as_deref())
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    sqlx::query(
        "INSERT INTO wk_profile (user_id, smart_furigana, highlight_known_kanji)
         VALUES ($1, TRUE, TRUE)
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(created.id)
    .execute(&mut *tx)
    .await
    .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    sqlx::query(
        "INSERT INTO oauth_identities (user_id, provider, provider_user_id, email, avatar_url)
         VALUES ($1, 'google', $2, $3, $4)",
    )
    .bind(created.id)
    .bind(&profile.sub)
    .bind(&profile.email)
    .bind(profile.picture.as_deref())
    .execute(&mut *tx)
    .await
    .map_err(|e| GoogleUpsertError::Other(e.into()))?;

    tx.commit()
        .await
        .map_err(|e| GoogleUpsertError::Other(e.into()))?;
    Ok((created.into(), true))
}

pub async fn create_session(
    pool: &PgPool,
    session_id_hash: &str,
    user_id: i64,
    csrf_token: &str,
    expires_at: DateTime<Utc>,
    user_agent: Option<&str>,
    ip_address: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sessions (id, user_id, csrf_token, expires_at, user_agent, ip_address)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(session_id_hash)
    .bind(user_id)
    .bind(csrf_token)
    .bind(expires_at)
    .bind(user_agent)
    .bind(ip_address)
    .execute(pool)
    .await?;

    // Best-effort cleanup of expired sessions for this user
    let _ = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND expires_at <= NOW()")
        .bind(user_id)
        .execute(pool)
        .await;

    Ok(())
}

#[derive(FromRow)]
struct SessionUserRow {
    id: i64,
    email: String,
    username: String,
    avatar_url: Option<String>,
    email_verified_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    csrf_token: String,
    last_seen_at: DateTime<Utc>,
}

pub async fn get_session_user(
    pool: &PgPool,
    session_id_hash: &str,
) -> Result<Option<(AuthUserInfo, String)>> {
    let row: Option<SessionUserRow> = sqlx::query_as(
        "SELECT u.id, u.email, u.username, u.avatar_url, u.email_verified_at, u.created_at, s.csrf_token, s.last_seen_at
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.id = $1 AND s.expires_at > NOW()",
    )
    .bind(session_id_hash)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    if Utc::now() - row.last_seen_at > Duration::minutes(5) {
        let _ = sqlx::query("UPDATE sessions SET last_seen_at = NOW() WHERE id = $1")
            .bind(session_id_hash)
            .execute(pool)
            .await;
    }

    Ok(Some((
        AuthUserInfo {
            id: row.id,
            email: row.email,
            username: row.username,
            avatar_url: row.avatar_url,
            email_verified: row.email_verified_at.is_some(),
            created_at: row.created_at.to_rfc3339(),
        },
        row.csrf_token,
    )))
}

pub async fn delete_session(pool: &PgPool, session_id_hash: &str) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(session_id_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn prune_expired_sessions(pool: &PgPool) -> Result<u64> {
    let res = sqlx::query("DELETE FROM sessions WHERE expires_at <= NOW()")
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

// ---------------------------------------------------------------------------
// WaniKani (scoped by user_id, api_token encrypted at rest)
// ---------------------------------------------------------------------------

pub async fn load_known_kanji(pool: &PgPool, user_id: i64) -> Result<HashSet<char>> {
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT characters FROM wk_subjects WHERE user_id = $1 AND subject_type = 'kanji'",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut set = HashSet::new();
    for chars in rows {
        for c in chars.chars() {
            set.insert(c);
        }
    }
    Ok(set)
}

#[derive(FromRow)]
struct WkProfileRow {
    api_token: Option<String>,
    username: Option<String>,
    level: i32,
    lessons_available: i32,
    reviews_available: i32,
    smart_furigana: bool,
    highlight_known_kanji: bool,
    last_synced_at: Option<DateTime<Utc>>,
    sync_status: String,
    sync_progress_pages: i32,
    sync_progress_items: i32,
    sync_message: String,
    sync_error: Option<String>,
    auto_sync_enabled: bool,
    auto_sync_interval_mins: i32,
}

pub async fn load_wanikani_status(pool: &PgPool, user_id: i64) -> Result<WaniKaniStatus> {
    let profile: Option<WkProfileRow> = sqlx::query_as(
        "SELECT api_token, username, level, lessons_available, reviews_available,
                smart_furigana, highlight_known_kanji, last_synced_at,
                sync_status, sync_progress_pages, sync_progress_items, sync_message, sync_error,
                auto_sync_enabled, auto_sync_interval_mins
         FROM wk_profile
         WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(profile) = profile else {
        return Ok(WaniKaniStatus {
            connected: false,
            username: None,
            level: 0,
            kanji_known: 0,
            vocab_known: 0,
            wk_lessons_available: 0,
            wk_reviews_available: 0,
            smart_furigana: true,
            highlight_known_kanji: true,
            last_synced_at: None,
            known_kanji_list: Vec::new(),
            known_kanji_by_level: Vec::new(),
            sync_status: "idle".to_string(),
            sync_progress_pages: 0,
            sync_progress_items: 0,
            sync_message: String::new(),
            sync_error: None,
            auto_sync_enabled: true,
            auto_sync_interval_mins: 60,
        });
    };

    let vocab_known: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM wk_subjects WHERE user_id = $1 AND subject_type = 'vocabulary'",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let known_kanji_rows: Vec<(String, i32)> = sqlx::query_as(
        "SELECT characters, level
         FROM wk_subjects
         WHERE user_id = $1 AND subject_type = 'kanji'
         ORDER BY level, subject_id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut known_kanji_list = Vec::with_capacity(known_kanji_rows.len());
    let mut known_kanji_by_level: Vec<WaniKaniKanjiLevelGroup> = Vec::new();
    for (characters, level) in known_kanji_rows {
        known_kanji_list.push(characters.clone());
        match known_kanji_by_level.last_mut() {
            Some(group) if group.level == level => group.kanji.push(characters),
            _ => known_kanji_by_level.push(WaniKaniKanjiLevelGroup {
                level,
                kanji: vec![characters],
            }),
        }
    }
    let kanji_known = known_kanji_list.len();

    let connected = profile.api_token.is_some();

    Ok(WaniKaniStatus {
        connected,
        username: profile.username,
        level: profile.level,
        kanji_known,
        vocab_known: vocab_known as usize,
        wk_lessons_available: profile.lessons_available,
        wk_reviews_available: profile.reviews_available,
        smart_furigana: profile.smart_furigana,
        highlight_known_kanji: profile.highlight_known_kanji,
        last_synced_at: profile.last_synced_at.map(|dt| dt.to_rfc3339()),
        known_kanji_list,
        known_kanji_by_level,
        sync_status: profile.sync_status,
        sync_progress_pages: profile.sync_progress_pages,
        sync_progress_items: profile.sync_progress_items,
        sync_message: profile.sync_message,
        sync_error: profile.sync_error,
        auto_sync_enabled: profile.auto_sync_enabled,
        auto_sync_interval_mins: profile.auto_sync_interval_mins,
    })
}

pub async fn load_wanikani_sync_status(pool: &PgPool, user_id: i64) -> Result<WaniKaniSyncStatus> {
    let status = load_wanikani_status(pool, user_id).await?;
    Ok(WaniKaniSyncStatus {
        sync_status: status.sync_status,
        sync_progress_pages: status.sync_progress_pages,
        sync_progress_items: status.sync_progress_items,
        sync_message: status.sync_message,
        sync_error: status.sync_error,
        last_synced_at: status.last_synced_at,
        kanji_known: status.kanji_known,
        vocab_known: status.vocab_known,
    })
}

#[derive(FromRow)]
struct WkCursorRow {
    user_etag: Option<String>,
    summary_etag: Option<String>,
    assignments_updated_after: Option<DateTime<Utc>>,
    assignments_etag: Option<String>,
    subjects_updated_after: Option<DateTime<Utc>>,
    subjects_etag: Option<String>,
    username: Option<String>,
    level: i32,
    lessons_available: i32,
    reviews_available: i32,
}

pub async fn load_wanikani_sync_cursor(pool: &PgPool, user_id: i64) -> Result<WaniKaniSyncCursor> {
    let row: Option<WkCursorRow> = sqlx::query_as(
        "SELECT user_etag, summary_etag, assignments_updated_after, assignments_etag,
                subjects_updated_after, subjects_etag, username, level,
                lessons_available, reviews_available
         FROM wk_profile
         WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(match row {
        Some(r) => WaniKaniSyncCursor {
            user_etag: r.user_etag,
            summary_etag: r.summary_etag,
            assignments_updated_after: r.assignments_updated_after,
            assignments_etag: r.assignments_etag,
            subjects_updated_after: r.subjects_updated_after,
            subjects_etag: r.subjects_etag,
            cached_username: r.username,
            cached_level: r.level,
            cached_lessons: r.lessons_available,
            cached_reviews: r.reviews_available,
        },
        None => WaniKaniSyncCursor::default(),
    })
}

pub async fn save_wanikani_token_and_start_sync(
    pool: &PgPool,
    cipher: &TokenCipher,
    user_id: i64,
    api_token: &str,
    username: &str,
    level: i32,
    user_etag: Option<&str>,
) -> Result<WaniKaniStatus> {
    let encrypted = cipher.encrypt_for_user(user_id, api_token)?;
    sqlx::query(
        "INSERT INTO wk_profile
             (user_id, api_token, is_demo, username, level, user_etag,
              sync_status, sync_progress_pages, sync_progress_items, sync_message, sync_error, sync_started_at,
              assignments_updated_after, assignments_etag, subjects_updated_after, subjects_etag)
         VALUES ($1, $2, FALSE, $3, $4, $5, 'running', 1, 0, 'Queued full WaniKani sync...', NULL, NOW(), NULL, NULL, NULL, NULL)
         ON CONFLICT (user_id) DO UPDATE SET
             api_token = EXCLUDED.api_token,
             is_demo = FALSE,
             username = EXCLUDED.username,
             level = EXCLUDED.level,
             user_etag = EXCLUDED.user_etag,
             sync_status = 'running',
             sync_progress_pages = 1,
             sync_progress_items = 0,
             sync_message = 'Queued full WaniKani sync...',
             sync_error = NULL,
             sync_started_at = NOW(),
             assignments_updated_after = NULL,
             assignments_etag = NULL,
             subjects_updated_after = NULL,
             subjects_etag = NULL",
    )
    .bind(user_id)
    .bind(&encrypted)
    .bind(username)
    .bind(level)
    .bind(user_etag)
    .execute(pool)
    .await?;

    load_wanikani_status(pool, user_id).await
}

/// Resets all `'running'` WaniKani sync rows back to `'idle'`.
/// Called on startup because `wk_sync_inflight` is process-local, so any row still marked
/// `'running'` at process startup has no active worker owning it.
pub async fn reset_stale_wk_running_jobs(pool: &PgPool) -> Result<u64> {
    let res = sqlx::query(
        "UPDATE wk_profile
         SET sync_status = 'idle',
             sync_message = '',
             sync_started_at = NULL
         WHERE sync_status = 'running'",
    )
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

/// Cancels any active background WaniKani sync job for `user_id` so it cannot write stale progress
/// or resurrect a disconnected/replaced token.
pub async fn cancel_wanikani_sync_job(state: &AppState, user_id: i64) {
    let mut inflight = state.wk_sync_inflight.lock().await;
    if let Some((_, cancelled)) = inflight.remove(&user_id) {
        cancelled.store(true, Ordering::SeqCst);
    }
}

async fn is_wk_sync_active(
    state: &AppState,
    user_id: i64,
    gen_id: u64,
    cancelled: &AtomicBool,
) -> bool {
    if cancelled.load(Ordering::SeqCst) {
        return false;
    }
    let inflight = state.wk_sync_inflight.lock().await;
    matches!(
        inflight.get(&user_id),
        Some((active_gen, flag)) if *active_gen == gen_id && !flag.load(Ordering::SeqCst)
    )
}

/// Unguarded sync status write, for request-path failure handlers that do not own a background
/// run (e.g. credential save failed). Background runs must use
/// [`mark_wanikani_sync_run_progress`] so a cancelled run cannot overwrite a newer run's row.
/// Spawn-start failures that may race a newer run must use [`mark_wanikani_sync_start_failed`].
pub async fn mark_wanikani_sync_progress(
    pool: &PgPool,
    user_id: i64,
    status: &str,
    pages: i32,
    items: i32,
    message: &str,
    error: Option<&str>,
) -> Result<()> {
    write_wanikani_sync_progress(pool, user_id, None, status, pages, items, message, error)
        .await
        .map(|_| ())
}

/// Records `'failed'` for a sync that never obtained its own run stamp, but only while
/// `sync_started_at` is still `expected_started_at` (the value observed before the failed
/// start attempt). If a newer run has already stamped the row, this is a no-op so that run
/// keeps its stamp and can finish saving results.
pub async fn mark_wanikani_sync_start_failed(
    pool: &PgPool,
    user_id: i64,
    expected_started_at: Option<DateTime<Utc>>,
    message: &str,
    error: Option<&str>,
) -> Result<bool> {
    let res = sqlx::query(
        "UPDATE wk_profile
         SET sync_status = 'failed',
             sync_progress_pages = 0,
             sync_progress_items = 0,
             sync_message = $2,
             sync_error = $3,
             sync_started_at = NULL
         WHERE user_id = $1 AND api_token IS NOT NULL
           AND sync_started_at IS NOT DISTINCT FROM $4",
    )
    .bind(user_id)
    .bind(message)
    .bind(error)
    .bind(expected_started_at)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

async fn current_wanikani_sync_started_at(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<DateTime<Utc>>> {
    let stamp: Option<Option<DateTime<Utc>>> =
        sqlx::query_scalar("SELECT sync_started_at FROM wk_profile WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    Ok(stamp.flatten())
}

/// Generation-guarded sync status write for a background run. The write only lands while
/// `wk_profile.sync_started_at` still equals `run_started_at`, the stamp this run wrote when it
/// started (see [`begin_wanikani_sync_run`]). Any newer run (or token replacement) re-stamps the
/// row, and terminal writes clear it, so a stale run's in-flight write becomes a no-op even if
/// it races past the in-process generation check. Returns whether the row was updated.
#[allow(clippy::too_many_arguments)]
pub async fn mark_wanikani_sync_run_progress(
    pool: &PgPool,
    user_id: i64,
    run_started_at: DateTime<Utc>,
    status: &str,
    pages: i32,
    items: i32,
    message: &str,
    error: Option<&str>,
) -> Result<bool> {
    write_wanikani_sync_progress(
        pool,
        user_id,
        Some(run_started_at),
        status,
        pages,
        items,
        message,
        error,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn write_wanikani_sync_progress(
    pool: &PgPool,
    user_id: i64,
    run_started_at: Option<DateTime<Utc>>,
    status: &str,
    pages: i32,
    items: i32,
    message: &str,
    error: Option<&str>,
) -> Result<bool> {
    let res = sqlx::query(
        "UPDATE wk_profile
         SET sync_status = $2,
             sync_progress_pages = $3,
             sync_progress_items = $4,
             sync_message = $5,
             sync_error = $6,
             sync_started_at = CASE
                 WHEN $2 = 'running' THEN COALESCE(sync_started_at, NOW())
                 ELSE NULL
             END
         WHERE user_id = $1 AND api_token IS NOT NULL
           AND ($7::timestamptz IS NULL OR sync_started_at = $7)",
    )
    .bind(user_id)
    .bind(status)
    .bind(pages)
    .bind(items)
    .bind(message)
    .bind(error)
    .bind(run_started_at)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Stamps the start of a new background sync run (the run's DB generation) and returns the
/// stamped `sync_started_at`, or `None` when the user has no connected token. The returned value
/// must be passed to every later write of this run ([`mark_wanikani_sync_run_progress`] and the
/// final results save) so writes from an older, cancelled run cannot land after this stamp.
///
/// `sync_started_at` is a microsecond-precision TIMESTAMPTZ written once per run start by a
/// sequential statement, so two runs cannot share a stamp in practice; it is the column every
/// run-invalidating event (new run, token replacement, disconnect, terminal state) already
/// rewrites, which is why a separate generation column is unnecessary.
pub async fn begin_wanikani_sync_run(
    pool: &PgPool,
    user_id: i64,
    message: &str,
) -> Result<Option<DateTime<Utc>>> {
    let stamp: Option<DateTime<Utc>> = sqlx::query_scalar(
        "UPDATE wk_profile
         SET sync_status = 'running',
             sync_progress_pages = 0,
             sync_progress_items = 0,
             sync_message = $2,
             sync_error = NULL,
             sync_started_at = NOW()
         WHERE user_id = $1 AND api_token IS NOT NULL
         RETURNING sync_started_at",
    )
    .bind(user_id)
    .bind(message)
    .fetch_optional(pool)
    .await?;
    Ok(stamp)
}

pub async fn list_users_due_for_wk_auto_sync(pool: &PgPool) -> Result<Vec<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT user_id
         FROM wk_profile
         WHERE api_token IS NOT NULL
           AND is_demo = FALSE
           AND auto_sync_enabled = TRUE
           AND (
               sync_status <> 'running'
               OR sync_started_at IS NULL
               OR sync_started_at < NOW() - INTERVAL '30 minutes'
           )
           AND (
               last_synced_at IS NULL
               OR last_synced_at <= NOW() - make_interval(mins => GREATEST(auto_sync_interval_mins, 15))
           )
         ORDER BY last_synced_at ASC NULLS FIRST
         LIMIT 20",
    )
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

/// Spawns an asynchronous background WaniKani sync task for `user_id` with per-user deduplication.
pub async fn spawn_wanikani_sync_job(
    state: AppState,
    user_id: i64,
    force_full: bool,
) -> Result<bool> {
    spawn_wanikani_sync_job_inner(state, user_id, force_full, false).await
}

/// Cancels any in-flight WaniKani sync for `user_id` and spawns a fresh sync job with a new
/// generation ID (used when connecting a new API token).
pub async fn spawn_wanikani_sync_job_replacing(
    state: AppState,
    user_id: i64,
    force_full: bool,
) -> Result<bool> {
    spawn_wanikani_sync_job_inner(state, user_id, force_full, true).await
}

async fn spawn_wanikani_sync_job_inner(
    state: AppState,
    user_id: i64,
    force_full: bool,
    replace_existing: bool,
) -> Result<bool> {
    // Snapshot `sync_started_at` while holding the in-flight lock after taking the slot. Reading
    // it only after releasing the lock can observe a newer replacing run's stamp; a later
    // start-failed write guarded on that value would clear the newer run's ownership.
    let (gen_id, cancelled, prior_started_at) = {
        let mut inflight = state.wk_sync_inflight.lock().await;
        if replace_existing {
            if let Some((_, prev_cancelled)) = inflight.remove(&user_id) {
                prev_cancelled.store(true, Ordering::SeqCst);
            }
        } else if inflight.contains_key(&user_id) {
            return Ok(false);
        }
        let gen_id = state.wk_sync_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        inflight.insert(user_id, (gen_id, cancelled.clone()));
        let prior_started_at = current_wanikani_sync_started_at(&state.pool, user_id).await;
        (gen_id, cancelled, prior_started_at)
    };

    let release_slot = |state: &AppState, user_id: i64, gen_id: u64| {
        let inflight_arc = state.wk_sync_inflight.clone();
        async move {
            let mut inflight = inflight_arc.lock().await;
            if matches!(inflight.get(&user_id), Some((active_gen, _)) if *active_gen == gen_id) {
                inflight.remove(&user_id);
            }
        }
    };

    // Record start failure only while this gen still owns the slot, and only while the row's
    // stamp still matches the pre-start snapshot. A replacing run that already took over must
    // keep its stamp; if the prior-stamp read failed, skip the mark rather than writing unguarded.
    let mark_start_failed_if_owner = |state: AppState, user_id: i64, gen_id: u64| {
        let prior_started_at = prior_started_at;
        async move {
            let still_owns = {
                let mut inflight = state.wk_sync_inflight.lock().await;
                if matches!(inflight.get(&user_id), Some((active_gen, _)) if *active_gen == gen_id)
                {
                    inflight.remove(&user_id);
                    true
                } else {
                    false
                }
            };
            if !still_owns {
                return;
            }
            let Ok(expected_started_at) = prior_started_at else {
                return;
            };
            let _ = mark_wanikani_sync_start_failed(
                &state.pool,
                user_id,
                expected_started_at,
                "Failed to start WaniKani sync",
                Some("Background WaniKani sync could not be started"),
            )
            .await;
        }
    };

    let token_opt = match get_wanikani_credentials(&state.pool, &state.cipher, user_id).await {
        Ok(v) => v,
        Err(e) => {
            mark_start_failed_if_owner(state.clone(), user_id, gen_id).await;
            return Err(e);
        }
    };

    let Some(api_token) = token_opt else {
        release_slot(&state, user_id, gen_id).await;
        return Ok(false);
    };

    if !is_wk_sync_active(&state, user_id, gen_id, &cancelled).await {
        release_slot(&state, user_id, gen_id).await;
        return Ok(false);
    }

    // Stamp sync_started_at for this new sync generation; every later write of this run is
    // guarded on this exact stamp so a cancelled run's in-flight writes become no-ops.
    let start_message = if force_full {
        "Starting full WaniKani sync..."
    } else {
        "Starting incremental WaniKani sync..."
    };
    let run_started_at = match begin_wanikani_sync_run(&state.pool, user_id, start_message).await {
        Ok(Some(stamp)) => stamp,
        Ok(None) => {
            // Token disconnected since the credential read: nothing to sync.
            release_slot(&state, user_id, gen_id).await;
            return Ok(false);
        }
        Err(e) => {
            mark_start_failed_if_owner(state.clone(), user_id, gen_id).await;
            return Err(e);
        }
    };

    tokio::spawn(async move {
        // Releases the in-flight slot even if this task panics, and marks such a run failed, so a
        // panic cannot block all future syncs for the user or leave the UI polling forever.
        let mut slot_guard = WkSyncSlotGuard {
            inflight: state.wk_sync_inflight.clone(),
            pool: state.pool.clone(),
            user_id,
            gen_id,
            run_started_at,
            finished: false,
        };
        let result: Result<()> = async {
            let cursor = load_wanikani_sync_cursor(&state.pool, user_id).await?;
            let client = WaniKaniClient::new(state.wk_api_base_url.clone(), 500)?;

            // Consume progress updates sequentially over a bounded channel and await completion
            // before writing final results, so late progress writes can never clobber terminal states.
            let (prog_tx, mut prog_rx) = tokio::sync::mpsc::channel::<WaniKaniSyncProgress>(32);
            let prog_state = state.clone();
            let prog_cancelled = cancelled.clone();
            let progress_task = tokio::spawn(async move {
                while let Some(prog) = prog_rx.recv().await {
                    if !is_wk_sync_active(&prog_state, user_id, gen_id, &prog_cancelled).await {
                        break;
                    }
                    let _ = mark_wanikani_sync_run_progress(
                        &prog_state.pool,
                        user_id,
                        run_started_at,
                        "running",
                        prog.pages_fetched,
                        prog.items_fetched,
                        &prog.message,
                        None,
                    )
                    .await;
                }
            });

            let cb_cancelled = Arc::clone(&cancelled);
            let sync_outcome = client
                .sync_with_progress_cancellable(
                    &api_token,
                    &cursor,
                    force_full,
                    Arc::clone(&cancelled),
                    move |prog| {
                        if !cb_cancelled.load(Ordering::SeqCst) {
                            let _ = prog_tx.try_send(prog);
                        }
                    },
                )
                .await;

            // `prog_tx` was dropped when `sync_with_progress_cancellable` returned; wait for all
            // queued progress writes to finish before recording completion or failure.
            let _ = progress_task.await;

            if !is_wk_sync_active(&state, user_id, gen_id, &cancelled).await {
                tracing::info!(
                    user_id,
                    gen_id,
                    "Exiting cancelled WaniKani background sync cleanly"
                );
                return Ok(());
            }

            let sync_result = sync_outcome?;

            save_wanikani_background_sync(
                &state,
                user_id,
                gen_id,
                run_started_at,
                &cancelled,
                &sync_result,
            )
            .await?;
            Ok(())
        }
        .await;

        if let Err(err) = result {
            if is_wk_sync_active(&state, user_id, gen_id, &cancelled).await {
                tracing::warn!(user_id, error = %err, "Background WaniKani sync failed");
                let _ = mark_wanikani_sync_run_progress(
                    &state.pool,
                    user_id,
                    run_started_at,
                    "failed",
                    0,
                    0,
                    "WaniKani sync failed",
                    Some(&err.to_string()),
                )
                .await;
            } else {
                tracing::info!(
                    user_id,
                    gen_id,
                    error = %err,
                    "Ignoring error from cancelled WaniKani background sync"
                );
            }
        }

        let mut inflight = state.wk_sync_inflight.lock().await;
        if matches!(inflight.get(&user_id), Some((active_gen, _)) if *active_gen == gen_id) {
            inflight.remove(&user_id);
        }
        slot_guard.finished = true;
    });

    Ok(true)
}

/// Drop guard for a background WaniKani sync task. On normal completion (`finished`) it does
/// nothing. If the task unwinds before finishing, it frees the user's in-flight slot (only if it
/// still belongs to this generation) and records the run as failed.
struct WkSyncSlotGuard {
    inflight: WkSyncInflightMap,
    pool: PgPool,
    user_id: i64,
    gen_id: u64,
    /// This run's DB generation stamp; the abort write is guarded on it.
    run_started_at: DateTime<Utc>,
    finished: bool,
}

impl Drop for WkSyncSlotGuard {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let inflight = self.inflight.clone();
        let pool = self.pool.clone();
        let (user_id, gen_id, run_started_at) = (self.user_id, self.gen_id, self.run_started_at);
        tokio::spawn(async move {
            let owned = {
                let mut map = inflight.lock().await;
                if matches!(map.get(&user_id), Some((active_gen, _)) if *active_gen == gen_id) {
                    map.remove(&user_id);
                    true
                } else {
                    false
                }
            };
            if owned {
                tracing::error!(user_id, gen_id, "WaniKani background sync task aborted");
                let _ = mark_wanikani_sync_run_progress(
                    &pool,
                    user_id,
                    run_started_at,
                    "failed",
                    0,
                    0,
                    "WaniKani sync failed",
                    Some("The sync stopped unexpectedly. Please try again."),
                )
                .await;
            }
        });
    }
}

/// Spawns the periodic background worker that auto-syncs connected WaniKani users.
pub fn spawn_wanikani_auto_sync_worker(state: AppState) {
    let poll_secs: u64 = std::env::var("WK_AUTO_SYNC_POLL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(|s: u64| s.clamp(30, 3600))
        .unwrap_or(300);

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(StdDuration::from_secs(poll_secs));
        interval.tick().await; // skip immediate tick at boot
        loop {
            interval.tick().await;
            match list_users_due_for_wk_auto_sync(&state.pool).await {
                Ok(user_ids) => {
                    for uid in user_ids {
                        if let Err(e) = spawn_wanikani_sync_job(state.clone(), uid, false).await {
                            tracing::warn!(user_id = uid, error = %e, "Auto-sync dispatch failed");
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed to query users due for WaniKani auto-sync");
                }
            }
        }
    });
}

pub async fn get_wanikani_credentials(
    pool: &PgPool,
    cipher: &TokenCipher,
    user_id: i64,
) -> Result<Option<String>> {
    let row: Option<Option<String>> =
        sqlx::query_scalar("SELECT api_token FROM wk_profile WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;

    let Some(Some(enc)) = row else {
        return Ok(None);
    };

    Ok(Some(cipher.decrypt_for_user(user_id, &enc)?))
}

async fn apply_wk_subjects_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    sync: &WaniKaniSyncResult,
) -> Result<()> {
    if !sync.is_incremental {
        sqlx::query("DELETE FROM wk_subjects WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut **tx)
            .await?;
    } else if !sync.removed_subject_ids.is_empty() {
        sqlx::query("DELETE FROM wk_subjects WHERE user_id = $1 AND subject_id = ANY($2)")
            .bind(user_id)
            .bind(&sync.removed_subject_ids)
            .execute(&mut **tx)
            .await?;
    }

    if !sync.subjects.is_empty() {
        let mut ids = Vec::with_capacity(sync.subjects.len());
        let mut types = Vec::with_capacity(sync.subjects.len());
        let mut chars = Vec::with_capacity(sync.subjects.len());
        let mut levels = Vec::with_capacity(sync.subjects.len());
        let mut stages = Vec::with_capacity(sync.subjects.len());

        for (sid, stype, ch, lvl, srs) in &sync.subjects {
            ids.push(*sid);
            types.push(stype.as_str());
            chars.push(ch.as_str());
            levels.push(*lvl);
            stages.push(*srs);
        }

        sqlx::query(
            "INSERT INTO wk_subjects (user_id, subject_id, subject_type, characters, level, srs_stage)
             SELECT $1, u.subject_id, u.subject_type, u.characters, u.level, u.srs_stage
             FROM UNNEST($2::BIGINT[], $3::TEXT[], $4::TEXT[], $5::INTEGER[], $6::INTEGER[])
                 AS u(subject_id, subject_type, characters, level, srs_stage)
             ON CONFLICT (user_id, subject_id) DO UPDATE SET
                 subject_type = EXCLUDED.subject_type,
                 characters = EXCLUDED.characters,
                 level = EXCLUDED.level,
                 srs_stage = EXCLUDED.srs_stage",
        )
        .bind(user_id)
        .bind(&ids)
        .bind(&types)
        .bind(&chars)
        .bind(&levels)
        .bind(&stages)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn wk_sync_summary_message(sync: &WaniKaniSyncResult) -> String {
    if sync.is_incremental {
        format!(
            "Incremental sync complete ({} updated, {} removed)",
            sync.subjects.len(),
            sync.removed_subject_ids.len()
        )
    } else {
        format!("Full sync complete ({} subjects)", sync.subjects.len())
    }
}

/// Persists background WaniKani sync results only if the job's generation is still active
/// and `wk_profile.api_token` is still connected (never resurrects a disconnected or replaced token).
/// The UPDATE is also guarded on this run's `sync_started_at` stamp, so if a newer run (or a token
/// replacement) re-stamped the row, the save is a no-op and the transaction is rolled back.
async fn save_wanikani_background_sync(
    state: &AppState,
    user_id: i64,
    gen_id: u64,
    run_started_at: DateTime<Utc>,
    cancelled: &AtomicBool,
    sync: &WaniKaniSyncResult,
) -> Result<()> {
    let now = Utc::now();
    let summary_msg = wk_sync_summary_message(sync);
    let mut tx = state.pool.begin().await?;

    let updated = sqlx::query(
        "UPDATE wk_profile
         SET is_demo = FALSE,
             username = $2,
             level = $3,
             lessons_available = $4,
             reviews_available = $5,
             last_synced_at = $6,
             sync_status = 'completed',
             sync_progress_items = $7,
             sync_message = $8,
             sync_error = NULL,
             sync_started_at = NULL,
             user_etag = COALESCE($9, user_etag),
             summary_etag = COALESCE($10, summary_etag),
             assignments_updated_after = COALESCE($11, assignments_updated_after),
             assignments_etag = COALESCE($12, assignments_etag),
             subjects_updated_after = COALESCE($13, subjects_updated_after),
             subjects_etag = COALESCE($14, subjects_etag)
         WHERE user_id = $1 AND api_token IS NOT NULL AND sync_started_at = $15",
    )
    .bind(user_id)
    .bind(&sync.username)
    .bind(sync.level)
    .bind(sync.lessons_available)
    .bind(sync.reviews_available)
    .bind(now)
    .bind(sync.subjects.len() as i32)
    .bind(&summary_msg)
    .bind(sync.user_etag.as_deref())
    .bind(sync.summary_etag.as_deref())
    .bind(sync.assignments_updated_after)
    .bind(sync.assignments_etag.as_deref())
    .bind(sync.subjects_updated_after)
    .bind(sync.subjects_etag.as_deref())
    .bind(run_started_at)
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 || !is_wk_sync_active(state, user_id, gen_id, cancelled).await {
        let _ = tx.rollback().await;
        return Ok(());
    }

    apply_wk_subjects_tx(&mut tx, user_id, sync).await?;

    if !is_wk_sync_active(state, user_id, gen_id, cancelled).await {
        let _ = tx.rollback().await;
        return Ok(());
    }

    tx.commit().await?;
    Ok(())
}

pub async fn save_wanikani_sync(
    pool: &PgPool,
    cipher: &TokenCipher,
    user_id: i64,
    api_token: Option<&str>,
    sync: &WaniKaniSyncResult,
) -> Result<WaniKaniStatus> {
    let now = Utc::now();
    let summary_msg = wk_sync_summary_message(sync);
    let mut tx = pool.begin().await?;

    if let Some(tok) = api_token {
        let encrypted_token = cipher.encrypt_for_user(user_id, tok)?;
        sqlx::query(
            "INSERT INTO wk_profile
                 (user_id, api_token, is_demo, username, level, lessons_available, reviews_available,
                  smart_furigana, highlight_known_kanji, last_synced_at,
                  sync_status, sync_progress_items, sync_message, sync_error, sync_started_at,
                  user_etag, summary_etag, assignments_updated_after, assignments_etag,
                  subjects_updated_after, subjects_etag)
             VALUES ($1, $2, FALSE, $3, $4, $5, $6, TRUE, TRUE, $7,
                     'completed', $8, $9, NULL, NULL, $10, $11, $12, $13, $14, $15)
             ON CONFLICT (user_id) DO UPDATE SET
                 api_token = EXCLUDED.api_token,
                 is_demo = FALSE,
                 username = EXCLUDED.username,
                 level = EXCLUDED.level,
                 lessons_available = EXCLUDED.lessons_available,
                 reviews_available = EXCLUDED.reviews_available,
                 last_synced_at = EXCLUDED.last_synced_at,
                 sync_status = 'completed',
                 sync_progress_items = EXCLUDED.sync_progress_items,
                 sync_message = EXCLUDED.sync_message,
                 sync_error = NULL,
                 sync_started_at = NULL,
                 user_etag = COALESCE(EXCLUDED.user_etag, wk_profile.user_etag),
                 summary_etag = COALESCE(EXCLUDED.summary_etag, wk_profile.summary_etag),
                 assignments_updated_after = COALESCE(EXCLUDED.assignments_updated_after, wk_profile.assignments_updated_after),
                 assignments_etag = COALESCE(EXCLUDED.assignments_etag, wk_profile.assignments_etag),
                 subjects_updated_after = COALESCE(EXCLUDED.subjects_updated_after, wk_profile.subjects_updated_after),
                 subjects_etag = COALESCE(EXCLUDED.subjects_etag, wk_profile.subjects_etag)",
        )
        .bind(user_id)
        .bind(&encrypted_token)
        .bind(&sync.username)
        .bind(sync.level)
        .bind(sync.lessons_available)
        .bind(sync.reviews_available)
        .bind(now)
        .bind(sync.subjects.len() as i32)
        .bind(&summary_msg)
        .bind(sync.user_etag.as_deref())
        .bind(sync.summary_etag.as_deref())
        .bind(sync.assignments_updated_after)
        .bind(sync.assignments_etag.as_deref())
        .bind(sync.subjects_updated_after)
        .bind(sync.subjects_etag.as_deref())
        .execute(&mut *tx)
        .await?;
    } else {
        let updated = sqlx::query(
            "UPDATE wk_profile
             SET is_demo = FALSE,
                 username = $2,
                 level = $3,
                 lessons_available = $4,
                 reviews_available = $5,
                 last_synced_at = $6,
                 sync_status = 'completed',
                 sync_progress_items = $7,
                 sync_message = $8,
                 sync_error = NULL,
                 sync_started_at = NULL,
                 user_etag = COALESCE($9, user_etag),
                 summary_etag = COALESCE($10, summary_etag),
                 assignments_updated_after = COALESCE($11, assignments_updated_after),
                 assignments_etag = COALESCE($12, assignments_etag),
                 subjects_updated_after = COALESCE($13, subjects_updated_after),
                 subjects_etag = COALESCE($14, subjects_etag)
             WHERE user_id = $1 AND api_token IS NOT NULL",
        )
        .bind(user_id)
        .bind(&sync.username)
        .bind(sync.level)
        .bind(sync.lessons_available)
        .bind(sync.reviews_available)
        .bind(now)
        .bind(sync.subjects.len() as i32)
        .bind(&summary_msg)
        .bind(sync.user_etag.as_deref())
        .bind(sync.summary_etag.as_deref())
        .bind(sync.assignments_updated_after)
        .bind(sync.assignments_etag.as_deref())
        .bind(sync.subjects_updated_after)
        .bind(sync.subjects_etag.as_deref())
        .execute(&mut *tx)
        .await?;

        if updated.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return load_wanikani_status(pool, user_id).await;
        }
    }

    apply_wk_subjects_tx(&mut tx, user_id, sync).await?;

    tx.commit().await?;
    load_wanikani_status(pool, user_id).await
}

pub async fn disconnect_wanikani(pool: &PgPool, user_id: i64) -> Result<WaniKaniStatus> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO wk_profile (user_id, api_token, is_demo, username, level, lessons_available, reviews_available, smart_furigana, highlight_known_kanji, last_synced_at)
         VALUES ($1, NULL, FALSE, NULL, 0, 0, 0, TRUE, TRUE, NULL)
         ON CONFLICT (user_id) DO UPDATE SET
             api_token = NULL,
             is_demo = FALSE,
             username = NULL,
             level = 0,
             lessons_available = 0,
             reviews_available = 0,
             last_synced_at = NULL,
             sync_status = 'idle',
             sync_progress_pages = 0,
             sync_progress_items = 0,
             sync_message = '',
             sync_error = NULL,
             sync_started_at = NULL,
             user_etag = NULL,
             summary_etag = NULL,
             assignments_updated_after = NULL,
             assignments_etag = NULL,
             subjects_updated_after = NULL,
             subjects_etag = NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM wk_subjects WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    load_wanikani_status(pool, user_id).await
}

pub async fn update_wanikani_settings(
    pool: &PgPool,
    user_id: i64,
    smart_furigana: bool,
    highlight_known_kanji: bool,
    auto_sync_enabled: Option<bool>,
    auto_sync_interval_mins: Option<i32>,
) -> Result<WaniKaniStatus> {
    let clamped_interval = auto_sync_interval_mins.map(|m| m.clamp(15, 1440));
    sqlx::query(
        "INSERT INTO wk_profile (user_id, smart_furigana, highlight_known_kanji, auto_sync_enabled, auto_sync_interval_mins)
         VALUES ($1, $2, $3, COALESCE($4, TRUE), COALESCE($5, 60))
         ON CONFLICT (user_id) DO UPDATE SET
             smart_furigana = EXCLUDED.smart_furigana,
             highlight_known_kanji = EXCLUDED.highlight_known_kanji,
             auto_sync_enabled = COALESCE($4, wk_profile.auto_sync_enabled),
             auto_sync_interval_mins = COALESCE($5, wk_profile.auto_sync_interval_mins)",
    )
    .bind(user_id)
    .bind(smart_furigana)
    .bind(highlight_known_kanji)
    .bind(auto_sync_enabled)
    .bind(clamped_interval)
    .execute(pool)
    .await?;

    load_wanikani_status(pool, user_id).await
}

// ---------------------------------------------------------------------------
// Grammar, Progress & Reviews (scoped by user_id)
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct GrammarSummaryRow {
    id: i64,
    slug: String,
    title: String,
    reading: String,
    meaning: String,
    jlpt_level: String,
    study_path: String,
    structure: String,
    srs_stage: i32,
    next_review_at: Option<DateTime<Utc>>,
    ghost_level: i32,
    correct_count: i32,
    incorrect_count: i32,
    combined_sentences: String,
    unit_id: Option<String>,
    unit_title: Option<String>,
    sort_order: Option<i32>,
}

pub async fn list_grammar_summaries(
    pool: &PgPool,
    user_id: i64,
    jlpt_filter: Option<&str>,
    query: Option<&str>,
    status_filter: Option<&str>,
    study_path_filter: Option<&str>,
) -> Result<Vec<GrammarPointSummary>> {
    let known_kanji = load_known_kanji(pool, user_id).await?;
    let gating = load_gating_context(pool, user_id).await?;

    let rows: Vec<GrammarSummaryRow> = sqlx::query_as(
        "SELECT g.id, g.slug, g.title, g.reading, g.meaning, g.jlpt_level, g.study_path, g.structure,
                COALESCE(p.srs_stage, 0) AS srs_stage,
                p.next_review_at,
                COALESCE(p.ghost_level, 0) AS ghost_level,
                COALESCE(p.correct_count, 0) AS correct_count,
                COALESCE(p.incorrect_count, 0) AS incorrect_count,
                COALESCE(STRING_AGG(s.jp_before || s.answer || s.jp_after, ' ' ORDER BY s.position, s.id), '') AS combined_sentences,
                g.unit_id,
                u.title AS unit_title,
                g.sort_order
         FROM grammar_points g
         LEFT JOIN units u ON u.id = g.unit_id
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         LEFT JOIN grammar_sentences s ON s.grammar_id = g.id
         GROUP BY g.id, p.srs_stage, p.next_review_at, p.ghost_level, p.correct_count, p.incorrect_count, u.title
         ORDER BY g.sort_order ASC NULLS LAST,
                  CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 ELSE 5 END,
                  g.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let q_lower = query.unwrap_or("").trim().to_lowercase();
    let jlpt = jlpt_filter.unwrap_or("ALL").to_uppercase();
    let status = status_filter.unwrap_or("all").to_lowercase();
    let path_filter = study_path_filter.unwrap_or("ALL").trim().to_lowercase();

    let mut items = Vec::new();
    for row in rows {
        if jlpt != "ALL" && row.jlpt_level != jlpt {
            continue;
        }
        if path_filter != "all"
            && path_filter != "jlpt core"
            && !path_filter.is_empty()
            && row.study_path.to_lowercase() != path_filter
        {
            continue;
        }

        let is_leech = is_leech_progress(row.correct_count, row.incorrect_count);

        match status.as_str() {
            "learned" if row.srs_stage == 0 => continue,
            "new" if row.srs_stage > 0 => continue,
            "ghost" if row.ghost_level == 0 => continue,
            "leech" if !is_leech => continue,
            _ => {}
        }

        if !q_lower.is_empty() {
            let hay = format!(
                "{} {} {} {} {}",
                row.title, row.reading, row.meaning, row.slug, row.study_path
            )
            .to_lowercase();
            if !hay.contains(&q_lower) {
                continue;
            }
        }

        let (wk_known, wk_total, wk_pct, _) =
            compute_kanji_readiness(&row.combined_sentences, &known_kanji);
        let gate = if row.srs_stage == 0 {
            gating.status_for(row.id)
        } else {
            crate::gating::UnlockStatus::Unlocked
        };

        items.push(GrammarPointSummary {
            id: row.id,
            slug: row.slug,
            title: row.title,
            reading: row.reading,
            meaning: row.meaning,
            jlpt_level: row.jlpt_level,
            study_path: row.study_path,
            structure: row.structure,
            srs_stage: row.srs_stage,
            srs_label: srs_stage_label(row.srs_stage),
            next_review_at: row.next_review_at.map(|dt| dt.to_rfc3339()),
            ghost_level: row.ghost_level,
            is_leech,
            wk_readiness_pct: wk_pct,
            wk_known_kanji: wk_known,
            wk_total_kanji: wk_total,
            unit_id: row.unit_id,
            unit_title: row.unit_title,
            sort_order: row.sort_order,
            locked: gate.is_locked(),
            missing_prereqs: gate.missing().to_vec(),
        });
    }

    Ok(items)
}

#[derive(FromRow)]
struct GrammarDetailRow {
    id: i64,
    slug: String,
    title: String,
    reading: String,
    meaning: String,
    jlpt_level: String,
    study_path: String,
    structure: String,
    nuance: String,
    caution: String,
    confusable_with: String,
    pitch_note: String,
    user_notes: String,
    srs_stage: i32,
    correct_count: i32,
    incorrect_count: i32,
    streak: i32,
    ghost_level: i32,
    next_review_at: Option<DateTime<Utc>>,
    lesson: Option<sqlx::types::Json<GrammarLesson>>,
}

#[derive(FromRow, Clone)]
struct GrammarSentenceRow {
    id: i64,
    grammar_id: i64,
    jp_before: String,
    jp_after: String,
    answer: String,
    alt_answers: Vec<String>,
    hint: String,
    english: String,
    nuance_note: String,
}

pub async fn get_grammar_detail(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
) -> Result<Option<GrammarPointDetail>> {
    let known_kanji = load_known_kanji(pool, user_id).await?;

    let row: Option<GrammarDetailRow> = sqlx::query_as(
        "SELECT g.id, g.slug, g.title, g.reading, g.meaning, g.jlpt_level, g.study_path,
                g.structure, g.nuance, g.caution, g.confusable_with, g.pitch_note,
                COALESCE(p.user_notes, '') AS user_notes,
                COALESCE(p.srs_stage, 0) AS srs_stage,
                COALESCE(p.correct_count, 0) AS correct_count,
                COALESCE(p.incorrect_count, 0) AS incorrect_count,
                COALESCE(p.streak, 0) AS streak,
                COALESCE(p.ghost_level, 0) AS ghost_level,
                p.next_review_at,
                g.lesson
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         WHERE g.id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let sentence_rows: Vec<GrammarSentenceRow> = sqlx::query_as(
        "SELECT id, grammar_id, jp_before, jp_after, answer, alt_answers, hint, english, nuance_note
         FROM grammar_sentences
         WHERE grammar_id = $1
         ORDER BY position, id",
    )
    .bind(row.id)
    .fetch_all(pool)
    .await?;

    let sentences: Vec<GrammarSentence> = sentence_rows
        .into_iter()
        .map(|s| GrammarSentence {
            id: s.id,
            grammar_id: s.grammar_id,
            jp_before: s.jp_before,
            jp_after: s.jp_after,
            answer: s.answer,
            alt_answers: s.alt_answers,
            hint: s.hint,
            english: s.english,
            nuance_note: s.nuance_note,
        })
        .collect();

    let combined: String = sentences
        .iter()
        .map(|s| format!("{}{}{}", s.jp_before, s.answer, s.jp_after))
        .collect::<Vec<_>>()
        .join(" ");
    let (wk_known, wk_total, wk_pct, _) = compute_kanji_readiness(&combined, &known_kanji);
    let gate = if row.srs_stage == 0 {
        load_gating_context(pool, user_id).await?.status_for(row.id)
    } else {
        crate::gating::UnlockStatus::Unlocked
    };

    Ok(Some(GrammarPointDetail {
        id: row.id,
        slug: row.slug,
        title: row.title,
        reading: row.reading,
        meaning: row.meaning,
        jlpt_level: row.jlpt_level,
        study_path: row.study_path,
        structure: row.structure,
        nuance: row.nuance,
        caution: row.caution,
        confusable_with: row.confusable_with,
        pitch_note: row.pitch_note,
        user_notes: row.user_notes,
        srs_stage: row.srs_stage,
        srs_label: srs_stage_label(row.srs_stage),
        correct_count: row.correct_count,
        incorrect_count: row.incorrect_count,
        streak: row.streak,
        ghost_level: row.ghost_level,
        next_review_at: row.next_review_at.map(|dt| dt.to_rfc3339()),
        sentences,
        wk_readiness_pct: wk_pct,
        wk_known_kanji: wk_known,
        wk_total_kanji: wk_total,
        lesson: row.lesson.map(|j| j.0),
        locked: gate.is_locked(),
        missing_prereqs: gate.missing().to_vec(),
    }))
}

#[derive(Debug)]
pub enum GrammarMutationError {
    NotFound,
    InvalidInput(String),
    /// Unstarted point whose curriculum prerequisites are not yet at Guru I.
    Locked(Vec<crate::gating::MissingPrereq>),
    Other(anyhow::Error),
}

impl std::fmt::Display for GrammarMutationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "Grammar point not found"),
            Self::InvalidInput(msg) => write!(f, "{msg}"),
            Self::Locked(_) => {
                write!(
                    f,
                    "Grammar point is locked until its prerequisites reach Guru"
                )
            }
            Self::Other(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for GrammarMutationError {}

fn is_pg_fk_violation(err: &sqlx::Error) -> bool {
    matches!(
        err.as_database_error().and_then(|db_err| db_err.code()),
        Some(code) if code == "23503"
    )
}

pub async fn update_grammar_notes(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    notes: &str,
) -> std::result::Result<(), GrammarMutationError> {
    let res = sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, user_notes)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, grammar_id) DO UPDATE SET
             user_notes = EXCLUDED.user_notes",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(notes)
    .execute(pool)
    .await;

    match res {
        Ok(_) => Ok(()),
        Err(e) if is_pg_fk_violation(&e) => Err(GrammarMutationError::NotFound),
        Err(e) => Err(GrammarMutationError::Other(e.into())),
    }
}

pub async fn reset_grammar_progress(pool: &PgPool, user_id: i64, grammar_id: i64) -> Result<()> {
    sqlx::query(
        "UPDATE user_progress
         SET srs_stage = 0,
             max_srs_stage = 0,
             next_review_at = NULL,
             ghost_level = 0,
             ghost_due_at = NULL,
             streak = 0
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(FromRow)]
struct GatingRow {
    id: i64,
    slug: String,
    title: String,
    prerequisites: Vec<String>,
    max_srs_stage: i32,
}

/// Loads every grammar point's prerequisites plus the user's highest-ever stage per slug.
pub async fn load_gating_context<'e, E>(executor: E, user_id: i64) -> Result<GatingContext>
where
    E: sqlx::PgExecutor<'e>,
{
    let rows: Vec<GatingRow> = sqlx::query_as(
        "SELECT g.id, g.slug, g.title, g.prerequisites,
                CASE
                    WHEN (CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END)
                         < COALESCE((SELECT CASE u.placement_jlpt WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 1 END
                                     FROM users u WHERE u.id = $1), 1)
                    THEN GREATEST(COALESCE(p.max_srs_stage, 0), 5)
                    ELSE COALESCE(p.max_srs_stage, 0)
                END AS max_srs_stage
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(executor)
    .await?;
    let mut ctx = GatingContext::default();
    for r in rows {
        if !r.prerequisites.is_empty() {
            ctx.prereqs_by_id.insert(r.id, r.prerequisites);
        }
        ctx.states.insert(
            r.slug,
            PrereqState {
                title: r.title,
                max_srs_stage: r.max_srs_stage,
            },
        );
    }
    Ok(ctx)
}

pub async fn start_lesson(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    next_due: DateTime<Utc>,
) -> std::result::Result<(), GrammarMutationError> {
    let other = |e: sqlx::Error| GrammarMutationError::Other(e.into());
    // One transaction with the progress row locked, so a concurrent reset cannot slip between the
    // stage check, the gating check, and the write.
    let mut tx = pool.begin().await.map_err(other)?;

    let grammar_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM grammar_points WHERE id = $1)")
            .bind(grammar_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(other)?;
    if !grammar_exists {
        let _ = tx.rollback().await;
        return Err(GrammarMutationError::NotFound);
    }

    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id)
         VALUES ($1, $2)
         ON CONFLICT (user_id, grammar_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(grammar_id)
    .execute(&mut *tx)
    .await
    .map_err(other)?;

    let current: i32 = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress
         WHERE user_id = $1 AND grammar_id = $2
         FOR UPDATE",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(other)?;

    // Gating applies only to starting an unstarted (stage 0) point.
    if current == 0 {
        let ctx = load_gating_context(&mut *tx, user_id)
            .await
            .map_err(GrammarMutationError::Other)?;
        if let crate::gating::UnlockStatus::Locked { missing } = ctx.status_for(grammar_id) {
            // Rolling back also discards the placeholder progress row inserted above.
            let _ = tx.rollback().await;
            return Err(GrammarMutationError::Locked(missing));
        }
    }

    sqlx::query(
        "UPDATE user_progress SET
             srs_stage = CASE WHEN srs_stage = 0 THEN 1 ELSE srs_stage END,
             next_review_at = COALESCE(next_review_at, $3)
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(next_due)
    .execute(&mut *tx)
    .await
    .map_err(other)?;

    tx.commit().await.map_err(other)?;
    Ok(())
}

/// Returns `(answer, alt_answers, hint, jp_after, grammar_slug, jp_before)`.
pub async fn get_sentence_answers(
    pool: &PgPool,
    sentence_id: i64,
    grammar_id: i64,
) -> Result<Option<(String, Vec<String>, String, String, String, String)>> {
    let row: Option<(String, Vec<String>, String, String, String, String)> = sqlx::query_as(
        "SELECT s.answer, s.alt_answers, s.hint, s.jp_after, g.slug, s.jp_before
         FROM grammar_sentences s
         JOIN grammar_points g ON g.id = s.grammar_id
         WHERE s.id = $1 AND s.grammar_id = $2",
    )
    .bind(sentence_id)
    .bind(grammar_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn get_user_progress_stages(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
) -> Result<Option<(i32, i32)>> {
    let row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT COALESCE(p.srs_stage, 0), COALESCE(p.ghost_level, 0)
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         WHERE g.id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Whether a review submission at `prev_srs` in `mode` must pass the curriculum prerequisite gate.
/// A lesson/review answer on an unstarted (stage 0) point would start it, regardless of
/// `is_ghost`; cram never writes SRS state so it is not gated.
pub fn submit_is_gated(prev_srs: i32, mode: &str) -> bool {
    prev_srs == 0 && (mode == "lesson" || mode == "review")
}

/// Read-only prerequisite check mirroring the gate in [`submit_review_transaction`], for paths
/// that answer before the transaction runs (the near-miss free retry). Returns the missing
/// prerequisites when the submission would be locked. The transaction still re-checks under a
/// row lock, so this is advisory ordering, not the enforcement point.
pub async fn check_submit_gate(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    mode: &str,
    prev_srs: i32,
) -> Result<Option<Vec<crate::gating::MissingPrereq>>> {
    if !submit_is_gated(prev_srs, mode) {
        return Ok(None);
    }
    let ctx = load_gating_context(pool, user_id).await?;
    Ok(match ctx.status_for(grammar_id) {
        crate::gating::UnlockStatus::Locked { missing } => Some(missing),
        crate::gating::UnlockStatus::Unlocked => None,
    })
}

/// Result of [`submit_review_transaction`].
pub enum SubmitOutcome {
    /// The grammar point does not exist.
    NotFound,
    /// An unstarted point whose prerequisites are not yet at Guru I; nothing was written.
    Locked(Vec<crate::gating::MissingPrereq>),
    Applied {
        prev_srs: i32,
        prev_ghost: i32,
        transition: SrsTransition,
        log_id: i64,
    },
}

/// Serializes concurrent updates on `(user_id, grammar_id)` via `SELECT ... FOR UPDATE` inside a
/// single SQL transaction so overlapping review submissions cannot cause lost SRS updates.
/// Note: this prevents concurrent lost updates rather than providing idempotency against
/// duplicate client POST retries.
#[allow(clippy::too_many_arguments)]
pub async fn submit_review_transaction(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    mode: &str,
    is_ghost: bool,
    correct: bool,
    answer: &ReviewAnswer,
    now: DateTime<Utc>,
) -> Result<SubmitOutcome> {
    let mut tx = pool.begin().await?;

    let grammar_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM grammar_points WHERE id = $1)")
            .bind(grammar_id)
            .fetch_one(&mut *tx)
            .await?;
    if !grammar_exists {
        let _ = tx.rollback().await;
        return Ok(SubmitOutcome::NotFound);
    }

    // Ensure the row exists before locking so concurrent first-time submits serialize cleanly.
    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id)
         VALUES ($1, $2)
         ON CONFLICT (user_id, grammar_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(grammar_id)
    .execute(&mut *tx)
    .await?;

    let (prev_srs, prev_ghost): (i32, i32) = sqlx::query_as(
        "SELECT srs_stage, ghost_level
         FROM user_progress
         WHERE user_id = $1 AND grammar_id = $2
         FOR UPDATE",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&mut *tx)
    .await?;

    // Gating: a lesson/review answer on an unstarted point would start it (stage 0 -> 1).
    // Ghost submissions are gated too: an unstarted point has no legitimate ghost review.
    if submit_is_gated(prev_srs, mode) {
        let ctx = load_gating_context(&mut *tx, user_id).await?;
        if let crate::gating::UnlockStatus::Locked { missing } = ctx.status_for(grammar_id) {
            // Rolling back also discards the placeholder progress row inserted above.
            let _ = tx.rollback().await;
            return Ok(SubmitOutcome::Locked(missing));
        }
    }

    let raw_intensity: Option<String> =
        sqlx::query_scalar("SELECT ghost_intensity FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
    let ghost_intensity = raw_intensity
        .as_deref()
        .map(GhostIntensity::parse)
        .unwrap_or(GhostIntensity::Standard);

    let transition = compute_srs_transition_with_intensity(
        prev_srs,
        prev_ghost,
        is_ghost,
        correct,
        ghost_intensity,
        now,
    );

    let correct_delta: i32 = if correct { 1 } else { 0 };
    let incorrect_delta: i32 = if correct { 0 } else { 1 };

    if is_ghost {
        sqlx::query(
            "UPDATE user_progress
             SET ghost_level = $3,
                 ghost_due_at = $4,
                 correct_count = correct_count + $5,
                 incorrect_count = incorrect_count + $6
             WHERE user_id = $1 AND grammar_id = $2",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(transition.new_ghost_level)
        .bind(transition.ghost_due_at)
        .bind(correct_delta)
        .bind(incorrect_delta)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE user_progress
             SET srs_stage = $3,
                 next_review_at = $4,
                 ghost_level = $5,
                 ghost_due_at = COALESCE($6, ghost_due_at),
                 correct_count = correct_count + $7,
                 incorrect_count = incorrect_count + $8,
                 streak = CASE WHEN $9 THEN streak + 1 ELSE 0 END
             WHERE user_id = $1 AND grammar_id = $2",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(transition.new_stage)
        .bind(transition.next_review_at)
        .bind(transition.new_ghost_level)
        .bind(transition.ghost_due_at)
        .bind(correct_delta)
        .bind(incorrect_delta)
        .bind(correct)
        .execute(&mut *tx)
        .await?;
    }

    let log_id: i64 = sqlx::query_scalar(
        "INSERT INTO review_logs
             (user_id, grammar_id, correct, mode, is_ghost, reviewed_at, previous_srs_stage, previous_ghost_level,
              sentence_id, user_input, error_category, latency_ms, attempt_no)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING id",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(correct)
    .bind(mode)
    .bind(is_ghost)
    .bind(now)
    .bind(prev_srs)
    .bind(prev_ghost)
    .bind(answer.sentence_id)
    .bind(&answer.user_input)
    .bind(&answer.error_category)
    .bind(answer.latency_ms)
    .bind(answer.attempt_no)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(SubmitOutcome::Applied {
        prev_srs,
        prev_ghost,
        transition,
        log_id,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn record_review_submission(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    mode: &str,
    is_ghost: bool,
    correct: bool,
    transition: &SrsTransition,
    now: DateTime<Utc>,
) -> Result<i64> {
    let mut tx = pool.begin().await?;

    let correct_delta: i32 = if correct { 1 } else { 0 };
    let incorrect_delta: i32 = if correct { 0 } else { 1 };
    let initial_streak: i32 = if correct { 1 } else { 0 };

    if is_ghost {
        sqlx::query(
            "INSERT INTO user_progress
                 (user_id, grammar_id, ghost_level, ghost_due_at, correct_count, incorrect_count)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                 ghost_level = EXCLUDED.ghost_level,
                 ghost_due_at = EXCLUDED.ghost_due_at,
                 correct_count = user_progress.correct_count + EXCLUDED.correct_count,
                 incorrect_count = user_progress.incorrect_count + EXCLUDED.incorrect_count",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(transition.new_ghost_level)
        .bind(transition.ghost_due_at)
        .bind(correct_delta)
        .bind(incorrect_delta)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO user_progress
                 (user_id, grammar_id, srs_stage, next_review_at, ghost_level, ghost_due_at, correct_count, incorrect_count, streak)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                 srs_stage = EXCLUDED.srs_stage,
                 next_review_at = EXCLUDED.next_review_at,
                 ghost_level = EXCLUDED.ghost_level,
                 ghost_due_at = COALESCE(EXCLUDED.ghost_due_at, user_progress.ghost_due_at),
                 correct_count = user_progress.correct_count + EXCLUDED.correct_count,
                 incorrect_count = user_progress.incorrect_count + EXCLUDED.incorrect_count,
                 streak = CASE WHEN $10 THEN user_progress.streak + 1 ELSE 0 END",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(transition.new_stage)
        .bind(transition.next_review_at)
        .bind(transition.new_ghost_level)
        .bind(transition.ghost_due_at)
        .bind(correct_delta)
        .bind(incorrect_delta)
        .bind(initial_streak)
        .bind(correct)
        .execute(&mut *tx)
        .await?;
    }

    let log_id: i64 = sqlx::query_scalar(
        "INSERT INTO review_logs (user_id, grammar_id, correct, mode, is_ghost, reviewed_at)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(correct)
    .bind(mode)
    .bind(is_ghost)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(log_id)
}

/// Records an in-session retry answer in `review_logs` without modifying `user_progress`.
///
/// Retry logs keep `previous_srs_stage` and `previous_ghost_level` NULL so they count toward
/// sentence exposure rotation while remaining excluded from undo and aggregate review stats.
pub async fn record_retry_review_log(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    correct: bool,
    answer: &ReviewAnswer,
    now: DateTime<Utc>,
) -> Result<i64> {
    let log_id: i64 = sqlx::query_scalar(
        "INSERT INTO review_logs
             (user_id, grammar_id, correct, mode, is_ghost, reviewed_at, previous_srs_stage, previous_ghost_level,
              sentence_id, user_input, error_category, latency_ms, attempt_no)
         VALUES ($1, $2, $3, 'retry', FALSE, $4, NULL, NULL, $5, $6, $7, $8, $9)
         RETURNING id",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(correct)
    .bind(now)
    .bind(answer.sentence_id)
    .bind(&answer.user_input)
    .bind(&answer.error_category)
    .bind(answer.latency_ms)
    .bind(answer.attempt_no)
    .fetch_one(pool)
    .await?;
    Ok(log_id)
}

pub async fn record_study_event(
    pool: &PgPool,
    user_id: i64,
    event: &StudyEventRequest,
    now: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO study_events (user_id, kind, ref_id, correct, detail, occurred_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id)
    .bind(&event.kind)
    .bind(event.ref_id)
    .bind(event.correct)
    .bind(sqlx::types::Json(&event.detail))
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

/// Undo one SRS-affecting review. The review log is single-use and must belong to the user and
/// grammar point. The restored stages come from the log row, which the server wrote at review time.
/// Client-supplied stages are only range-checked, so a client cannot write an arbitrary stage.
pub async fn undo_review(
    pool: &PgPool,
    user_id: i64,
    grammar_id: i64,
    previous_srs_stage: i32,
    previous_ghost_level: i32,
    review_log_id: Option<i64>,
    now: DateTime<Utc>,
) -> std::result::Result<(), GrammarMutationError> {
    if !(0..=12).contains(&previous_srs_stage) {
        return Err(GrammarMutationError::InvalidInput(
            "previous_srs_stage must be between 0 and 12".to_string(),
        ));
    }
    if !(0..=4).contains(&previous_ghost_level) {
        return Err(GrammarMutationError::InvalidInput(
            "previous_ghost_level must be between 0 and 4".to_string(),
        ));
    }
    let Some(lid) = review_log_id else {
        return Err(GrammarMutationError::InvalidInput(
            "review_log_id is required".to_string(),
        ));
    };

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| GrammarMutationError::Other(e.into()))?;

    let row: Option<(bool, bool, Option<i32>, Option<i32>)> = sqlx::query_as(
        "DELETE FROM review_logs
         WHERE id = $1 AND user_id = $2 AND grammar_id = $3 AND mode <> 'retry'
         RETURNING correct, is_ghost, previous_srs_stage, previous_ghost_level",
    )
    .bind(lid)
    .bind(user_id)
    .bind(grammar_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| GrammarMutationError::Other(e.into()))?;

    // Refuse to mutate user_progress when the log matched 0 rows (nonexistent, belongs to another
    // user/grammar, or already undone).
    let Some((was_correct_log, was_ghost_log, stored_srs, stored_ghost)) = row else {
        let _ = tx.rollback().await;
        return Err(GrammarMutationError::NotFound);
    };
    // Logs written before previous state was recorded cannot be undone safely.
    let (Some(previous_srs_stage), Some(previous_ghost_level)) = (stored_srs, stored_ghost) else {
        let _ = tx.rollback().await;
        return Err(GrammarMutationError::InvalidInput(
            "This review can no longer be undone".to_string(),
        ));
    };
    let deleted_log = Some((was_correct_log, was_ghost_log));

    let restore_due = if (1..=11).contains(&previous_srs_stage) {
        Some(now - Duration::minutes(1))
    } else {
        None
    };
    let restore_ghost_due = if previous_ghost_level > 0 {
        Some(now - Duration::minutes(1))
    } else {
        None
    };

    let upsert_res = match deleted_log {
        Some((was_correct, true)) => {
            // Ghost review undo: preserve srs_stage, next_review_at, and streak; only restore
            // ghost state and reverse correct/incorrect counters.
            let correct_dec: i32 = if was_correct { 1 } else { 0 };
            let incorrect_dec: i32 = if was_correct { 0 } else { 1 };
            sqlx::query(
                "INSERT INTO user_progress (user_id, grammar_id, ghost_level, ghost_due_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                     ghost_level = EXCLUDED.ghost_level,
                     ghost_due_at = EXCLUDED.ghost_due_at,
                     correct_count = GREATEST(user_progress.correct_count - $5, 0),
                     incorrect_count = GREATEST(user_progress.incorrect_count - $6, 0)",
            )
            .bind(user_id)
            .bind(grammar_id)
            .bind(previous_ghost_level)
            .bind(restore_ghost_due)
            .bind(correct_dec)
            .bind(incorrect_dec)
            .execute(&mut *tx)
            .await
        }
        other => {
            let was_correct = matches!(other, Some((true, false)));
            let was_incorrect = matches!(other, Some((false, false)));
            let correct_dec: i32 = if was_correct { 1 } else { 0 };
            let incorrect_dec: i32 = if was_incorrect { 1 } else { 0 };
            let streak_dec: i32 = if was_correct { 1 } else { 0 };
            sqlx::query(
                "INSERT INTO user_progress (user_id, grammar_id, srs_stage, next_review_at, ghost_level, ghost_due_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                     srs_stage = EXCLUDED.srs_stage,
                     next_review_at = EXCLUDED.next_review_at,
                     ghost_level = EXCLUDED.ghost_level,
                     ghost_due_at = EXCLUDED.ghost_due_at,
                     correct_count = GREATEST(user_progress.correct_count - $7, 0),
                     incorrect_count = GREATEST(user_progress.incorrect_count - $8, 0),
                     streak = GREATEST(user_progress.streak - $9, 0)",
            )
            .bind(user_id)
            .bind(grammar_id)
            .bind(previous_srs_stage)
            .bind(restore_due)
            .bind(previous_ghost_level)
            .bind(restore_ghost_due)
            .bind(correct_dec)
            .bind(incorrect_dec)
            .bind(streak_dec)
            .execute(&mut *tx)
            .await
        }
    };

    if let Err(e) = upsert_res {
        let _ = tx.rollback().await;
        if is_pg_fk_violation(&e) {
            return Err(GrammarMutationError::NotFound);
        }
        return Err(GrammarMutationError::Other(e.into()));
    }

    tx.commit()
        .await
        .map_err(|e| GrammarMutationError::Other(e.into()))?;
    Ok(())
}

#[derive(FromRow)]
struct QueueGrammarRow {
    id: i64,
    title: String,
    reading: String,
    meaning: String,
    jlpt_level: String,
    structure: String,
    nuance: String,
    caution: String,
    confusable_with: String,
    srs_stage: i32,
    ghost_level: i32,
    lesson: Option<sqlx::types::Json<GrammarLesson>>,
}

pub async fn build_review_queue(
    pool: &PgPool,
    user_id: i64,
    mode: &str,
    jlpt_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<ReviewQueueItem>> {
    let now = Utc::now();
    let jlpt = jlpt_filter.unwrap_or("ALL").to_uppercase();
    let prefs = load_user_prefs(pool, user_id).await?;
    let placement_rank = jlpt_rank(&prefs.placement_jlpt).min(5);

    // Vacation mode pauses due reviews & ghost reviews (Cram & Lessons stay available)
    if prefs.vacation_mode && (mode == "review" || mode == "ghost") {
        return Ok(Vec::new());
    }

    let mut candidates: Vec<(QueueGrammarRow, bool, &'static str)> = Vec::new();
    let mut seen_grammar: HashSet<i64> = HashSet::new();

    let mut accept = |rows: Vec<QueueGrammarRow>,
                      is_ghost_fn: fn(i32) -> bool,
                      item_mode: &'static str|
     -> bool {
        for row in rows {
            if candidates.len() >= limit {
                break;
            }
            if jlpt != "ALL" && row.jlpt_level != jlpt {
                continue;
            }
            if !seen_grammar.insert(row.id) {
                continue;
            }
            let is_ghost = is_ghost_fn(row.ghost_level);
            candidates.push((row, is_ghost, item_mode));
        }
        candidates.len() < limit
    };

    match mode {
        "ghost" => {
            let rows: Vec<QueueGrammarRow> = sqlx::query_as(
                "SELECT g.id, g.title, g.reading, g.meaning, g.jlpt_level, g.structure, g.nuance, g.caution, g.confusable_with, g.lesson,
                        p.srs_stage, p.ghost_level
                 FROM grammar_points g
                 JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
                 WHERE p.ghost_level > 0
                 ORDER BY p.ghost_due_at ASC NULLS LAST, g.id",
            )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
            accept(rows, |_| true, "review");
        }
        "lesson" => {
            let rows: Vec<QueueGrammarRow> = sqlx::query_as(
                "SELECT g.id, g.title, g.reading, g.meaning, g.jlpt_level, g.structure, g.nuance, g.caution, g.confusable_with, g.lesson,
                        COALESCE(p.srs_stage, 0) AS srs_stage,
                        COALESCE(p.ghost_level, 0) AS ghost_level
                 FROM grammar_points g
                 LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
                 WHERE COALESCE(p.srs_stage, 0) = 0
                 ORDER BY
                     CASE WHEN (CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END) >= $3 THEN 0 ELSE 1 END,
                     CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END,
                     g.sort_order ASC NULLS LAST,
                     CASE WHEN $2 <> 'JLPT Core' AND g.study_path = $2 THEN 0 ELSE 1 END,
                     g.id",
            )
            .bind(user_id)
            .bind(&prefs.preferred_study_path)
            .bind(placement_rank)
            .fetch_all(pool)
            .await?;
            let ctx = load_gating_context(pool, user_id).await?;
            let rows: Vec<QueueGrammarRow> = rows
                .into_iter()
                .filter(|r| !ctx.status_for(r.id).is_locked())
                .collect();
            accept(rows, |_| false, "lesson");
        }
        "cram" => {
            let rows: Vec<QueueGrammarRow> = sqlx::query_as(
                "SELECT g.id, g.title, g.reading, g.meaning, g.jlpt_level, g.structure, g.nuance, g.caution, g.confusable_with, g.lesson,
                        COALESCE(p.srs_stage, 0) AS srs_stage,
                        COALESCE(p.ghost_level, 0) AS ghost_level
                 FROM grammar_points g
                 LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
                 ORDER BY COALESCE(p.ghost_level, 0) DESC, COALESCE(p.incorrect_count, 0) DESC, COALESCE(p.srs_stage, 0) DESC, g.id",
            )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
            accept(rows, |gl| gl > 0, "cram");
        }
        _ => {
            // Due Ghost Reviews first, then due regular SRS reviews
            let ghost_rows: Vec<QueueGrammarRow> = sqlx::query_as(
                "SELECT g.id, g.title, g.reading, g.meaning, g.jlpt_level, g.structure, g.nuance, g.caution, g.confusable_with, g.lesson,
                        p.srs_stage, p.ghost_level
                 FROM grammar_points g
                 JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
                 WHERE p.ghost_level > 0 AND p.ghost_due_at IS NOT NULL AND p.ghost_due_at <= $2
                 ORDER BY p.ghost_due_at ASC, g.id",
            )
            .bind(user_id)
            .bind(now)
            .fetch_all(pool)
            .await?;
            if accept(ghost_rows, |_| true, "review") {
                let regular_rows: Vec<QueueGrammarRow> = sqlx::query_as(
                    "SELECT g.id, g.title, g.reading, g.meaning, g.jlpt_level, g.structure, g.nuance, g.caution, g.confusable_with, g.lesson,
                            p.srs_stage, p.ghost_level
                     FROM grammar_points g
                     JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
                     WHERE p.srs_stage > 0 AND p.srs_stage < 12 AND p.next_review_at IS NOT NULL AND p.next_review_at <= $2
                     ORDER BY p.next_review_at ASC, g.id",
                )
                .bind(user_id)
                .bind(now)
                .fetch_all(pool)
                .await?;
                accept(regular_rows, |_| false, "review");
            }
        }
    }

    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    let grammar_ids: Vec<i64> = candidates.iter().map(|(g, _, _)| g.id).collect();
    let sentence_rows: Vec<GrammarSentenceRow> = sqlx::query_as(
        "SELECT id, grammar_id, jp_before, jp_after, answer, alt_answers, hint, english, nuance_note
         FROM grammar_sentences
         WHERE grammar_id = ANY($1)
         ORDER BY grammar_id, position, id",
    )
    .bind(&grammar_ids)
    .fetch_all(pool)
    .await?;

    let mut sentences_by_grammar: HashMap<i64, Vec<GrammarSentenceRow>> = HashMap::new();
    for s in sentence_rows {
        sentences_by_grammar
            .entry(s.grammar_id)
            .or_default()
            .push(s);
    }

    #[derive(FromRow)]
    struct SentenceExposureRow {
        grammar_id: i64,
        sentence_id: i64,
        shown_count: i64,
        last_shown_at: Option<DateTime<Utc>>,
        last_log_id: Option<i64>,
    }

    let exposure_rows: Vec<SentenceExposureRow> = sqlx::query_as(
        "SELECT grammar_id,
                sentence_id,
                COUNT(*) AS shown_count,
                MAX(reviewed_at) AS last_shown_at,
                MAX(id) AS last_log_id
         FROM review_logs
         WHERE user_id = $1
           AND grammar_id = ANY($2)
           AND sentence_id IS NOT NULL
         GROUP BY grammar_id, sentence_id",
    )
    .bind(user_id)
    .bind(&grammar_ids)
    .fetch_all(pool)
    .await?;

    let mut exposure_by_grammar: HashMap<i64, HashMap<i64, SentenceExposure>> = HashMap::new();
    for row in exposure_rows {
        exposure_by_grammar
            .entry(row.grammar_id)
            .or_default()
            .insert(
                row.sentence_id,
                SentenceExposure {
                    shown_count: row.shown_count,
                    last_shown_at: row.last_shown_at,
                    last_log_id: row.last_log_id.unwrap_or(0),
                },
            );
    }

    let empty_history: HashMap<i64, SentenceExposure> = HashMap::new();
    let mut items = Vec::with_capacity(candidates.len());
    for (g, is_ghost, item_mode) in candidates {
        let Some(sentences) = sentences_by_grammar.get(&g.id) else {
            continue;
        };
        if sentences.is_empty() {
            continue;
        }
        let history = exposure_by_grammar.get(&g.id).unwrap_or(&empty_history);
        let sentence_candidates: Vec<SentenceCandidate> = sentences
            .iter()
            .map(|s| SentenceCandidate {
                id: s.id,
                form: classify_sentence_form(&s.answer, &s.jp_after, &s.hint),
            })
            .collect();
        let idx = select_next_sentence(&sentence_candidates, history, None).unwrap_or(0);
        let s = &sentences[idx];
        let retry_sentence =
            select_next_sentence(&sentence_candidates, history, Some(s.id)).map(|r_idx| {
                let rs = &sentences[r_idx];
                GrammarSentence {
                    id: rs.id,
                    grammar_id: rs.grammar_id,
                    jp_before: rs.jp_before.clone(),
                    jp_after: rs.jp_after.clone(),
                    answer: rs.answer.clone(),
                    alt_answers: rs.alt_answers.clone(),
                    hint: rs.hint.clone(),
                    english: rs.english.clone(),
                    nuance_note: rs.nuance_note.clone(),
                }
            });

        let lesson = g.lesson.map(|j| j.0);
        let mistakes = lesson
            .as_ref()
            .map(|l| l.mistakes.clone())
            .unwrap_or_default();
        items.push(ReviewQueueItem {
            grammar_id: g.id,
            sentence_id: s.id,
            title: g.title,
            reading: g.reading,
            meaning: g.meaning,
            jlpt_level: g.jlpt_level,
            structure: g.structure,
            nuance: g.nuance,
            caution: g.caution,
            confusable_with: g.confusable_with,
            jp_before: s.jp_before.clone(),
            jp_after: s.jp_after.clone(),
            answer: s.answer.clone(),
            alt_answers: s.alt_answers.clone(),
            hint: s.hint.clone(),
            english: s.english.clone(),
            nuance_note: s.nuance_note.clone(),
            srs_stage: g.srs_stage,
            srs_label: srs_stage_label(g.srs_stage),
            is_ghost,
            ghost_level: g.ghost_level,
            mode: item_mode.to_string(),
            lesson,
            mistakes,
            retry_sentence,
        });
    }

    Ok(items)
}

#[derive(FromRow)]
struct GrammarMatchRow {
    id: i64,
    title: String,
    meaning: String,
    jlpt_level: String,
    match_patterns: Vec<String>,
    srs_stage: i32,
}

async fn load_grammar_match_rows(pool: &PgPool, user_id: i64) -> Result<Vec<GrammarMatchRow>> {
    let rows: Vec<GrammarMatchRow> = sqlx::query_as(
        "SELECT g.id, g.title, g.meaning, g.jlpt_level, g.match_patterns,
                COALESCE(p.srs_stage, 0) AS srs_stage
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         ORDER BY g.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(FromRow)]
struct WkSubjectLookupRow {
    subject_type: String,
    characters: String,
    level: i32,
}

pub async fn load_wk_subject_lookup(pool: &PgPool, user_id: i64) -> Result<WkSubjectLookup> {
    let rows: Vec<WkSubjectLookupRow> = sqlx::query_as(
        "SELECT subject_type, characters, level
         FROM wk_subjects
         WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut lookup = WkSubjectLookup::default();
    for row in rows {
        if row.subject_type == "kanji" {
            lookup.known_kanji.insert(row.characters.clone());
            lookup.kanji_levels.insert(row.characters, row.level);
        } else if row.subject_type == "vocabulary" {
            lookup.vocab_levels.insert(row.characters, row.level);
        }
    }
    Ok(lookup)
}

struct CachedPassageAnalysis {
    plain: String,
    tokens: Vec<AnalyzedToken>,
    phrases: Vec<ReadingPhrase>,
    matched_grammar: Vec<(i64, String)>,
}

const READING_PASSAGE_CACHE_MAX_ENTRIES: usize = 256;

type ReadingPassageCacheMap = HashMap<(i64, u64, u64), Arc<CachedPassageAnalysis>>;

static READING_PASSAGE_CACHE: OnceLock<RwLock<ReadingPassageCacheMap>> = OnceLock::new();
static READING_PASSAGE_CACHE_HITS: AtomicUsize = AtomicUsize::new(0);

pub fn reading_passage_cache_hits() -> usize {
    READING_PASSAGE_CACHE_HITS.load(Ordering::Relaxed)
}

fn reading_passage_cache() -> &'static RwLock<ReadingPassageCacheMap> {
    READING_PASSAGE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn hash_content_ruby(content_ruby: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    content_ruby.hash(&mut hasher);
    hasher.finish()
}

fn hash_grammar_patterns(rows: &[GrammarMatchRow]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for row in rows {
        row.id.hash(&mut hasher);
        row.match_patterns.hash(&mut hasher);
    }
    hasher.finish()
}

fn get_or_compute_passage_analysis(
    passage_id: i64,
    content_ruby: &str,
    grammar_hash: u64,
    grammar_rows: &[GrammarMatchRow],
) -> Arc<CachedPassageAnalysis> {
    let key = (passage_id, hash_content_ruby(content_ruby), grammar_hash);
    let cache = reading_passage_cache();

    if let Ok(guard) = cache.read()
        && let Some(hit) = guard.get(&key)
    {
        READING_PASSAGE_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
        return Arc::clone(hit);
    }

    let neutral_wk = WkSubjectLookup::default();
    let plain = strip_ruby_markup(content_ruby);
    let analysis = analyze_japanese_text(&plain, &neutral_wk);
    let phrases = group_tokens_into_phrases(&analysis.tokens, &neutral_wk);
    let matched_grammar = grammar_rows
        .iter()
        .filter_map(|row| {
            row.match_patterns
                .iter()
                .filter(|pat| !pat.is_empty())
                .find_map(|pat| match_pattern_against_analysis(pat.as_str(), &plain, &analysis))
                .map(|matched| (row.id, matched))
        })
        .collect();

    let entry = Arc::new(CachedPassageAnalysis {
        plain,
        tokens: analysis.tokens,
        phrases,
        matched_grammar,
    });

    if let Ok(mut guard) = cache.write() {
        if let Some(hit) = guard.get(&key) {
            READING_PASSAGE_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
            return Arc::clone(hit);
        }
        if guard.len() >= READING_PASSAGE_CACHE_MAX_ENTRIES {
            guard.clear();
        }
        guard.insert(key, Arc::clone(&entry));
    }

    entry
}

fn match_grammar_patterns(
    rows: &[GrammarMatchRow],
    plain: &str,
    analysis: &NlpAnalysis,
) -> Vec<DetectedGrammar> {
    let mut found = Vec::new();
    for row in rows {
        if let Some(matched) = row
            .match_patterns
            .iter()
            .filter(|pat| !pat.is_empty())
            .find_map(|pat| match_pattern_against_analysis(pat.as_str(), plain, analysis))
        {
            found.push(DetectedGrammar {
                grammar_id: row.id,
                title: row.title.clone(),
                meaning: row.meaning.clone(),
                jlpt_level: row.jlpt_level.clone(),
                srs_stage: row.srs_stage,
                srs_label: srs_stage_label(row.srs_stage),
                matched_token: matched,
                studied_recently: false,
            });
        }
    }
    found
}

pub async fn detect_grammar_in_text(
    pool: &PgPool,
    user_id: i64,
    text: &str,
) -> Result<Vec<DetectedGrammar>> {
    let rows = load_grammar_match_rows(pool, user_id).await?;
    let wk = load_wk_subject_lookup(pool, user_id).await?;
    let plain = strip_ruby_markup(text);
    let analysis = analyze_japanese_text(&plain, &wk);
    Ok(match_grammar_patterns(&rows, &plain, &analysis))
}

fn known_kanji_chars(set: &HashSet<String>) -> HashSet<char> {
    set.iter().filter_map(|s| s.chars().next()).collect()
}

pub async fn analyze_reading_text(
    pool: &PgPool,
    user_id: i64,
    text: &str,
) -> Result<ReadingAnalyzeResponse> {
    let wk = load_wk_subject_lookup(pool, user_id).await?;
    let known_chars = known_kanji_chars(&wk.known_kanji);
    let grammar_rows = load_grammar_match_rows(pool, user_id).await?;
    let plain = strip_ruby_markup(text);
    let (known_cnt, total_cnt, pct, unknown) = compute_kanji_readiness(&plain, &known_chars);
    let analysis = analyze_japanese_text(&plain, &wk);
    let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
    let detected = match_grammar_patterns(&grammar_rows, &plain, &analysis);

    Ok(ReadingAnalyzeResponse {
        total_kanji: total_cnt,
        known_kanji: known_cnt,
        unknown_kanji: unknown,
        wk_readiness_pct: pct,
        detected_grammar: detected,
        tokens: analysis.tokens,
        phrases,
        annotated_ruby: analysis.annotated_ruby,
        analyzer_engine: analysis.analyzer_engine,
    })
}

pub async fn get_sentence_audio_info(
    pool: &PgPool,
    sentence_id: i64,
) -> Result<Option<(String, String)>> {
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT COALESCE(audio_url, ''), jp_before, answer, jp_after
         FROM grammar_sentences
         WHERE id = $1",
    )
    .bind(sentence_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(audio_url, before, answer, after)| {
        let full = format!("{}{}{}", before, answer, after);
        (audio_url, strip_ruby_markup(&full))
    }))
}

#[derive(FromRow)]
struct ReadingPassageRow {
    id: i64,
    title: String,
    jlpt_level: String,
    topic: String,
    content_ruby: String,
    english: String,
}

pub async fn list_reading_passages(pool: &PgPool, user_id: i64) -> Result<Vec<ReadingPassage>> {
    let wk = load_wk_subject_lookup(pool, user_id).await?;
    let known_chars = known_kanji_chars(&wk.known_kanji);
    let grammar_rows = load_grammar_match_rows(pool, user_id).await?;
    let grammar_by_id: HashMap<i64, &GrammarMatchRow> =
        grammar_rows.iter().map(|r| (r.id, r)).collect();
    let grammar_hash = hash_grammar_patterns(&grammar_rows);

    let rows: Vec<ReadingPassageRow> = sqlx::query_as(
        "SELECT id, title, jlpt_level, topic, content_ruby, english
         FROM reading_passages
         ORDER BY id",
    )
    .fetch_all(pool)
    .await?;

    let now = Utc::now();
    let recent_cutoff = now - Duration::days(14);
    let recent_grammar_ids: HashSet<i64> = sqlx::query_scalar::<_, i64>(
        "SELECT DISTINCT grammar_id FROM review_logs
         WHERE user_id = $1 AND mode <> 'retry' AND reviewed_at >= $2",
    )
    .bind(user_id)
    .bind(recent_cutoff)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();

    let timezone = load_user_prefs(pool, user_id).await?.timezone;
    let today = local_date(pool, now, &timezone).await?;
    let read_today: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT ref_id FROM study_events
         WHERE user_id = $1 AND kind = 'reading_done' AND ref_id IS NOT NULL
           AND occurred_at >= ($2::date::timestamp AT TIME ZONE $3)",
    )
    .bind(user_id)
    .bind(today)
    .bind(&timezone)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let cached =
            get_or_compute_passage_analysis(row.id, &row.content_ruby, grammar_hash, &grammar_rows);
        let (_, _, wk_pct, _) = compute_kanji_readiness(&cached.plain, &known_chars);

        let mut tokens = cached.tokens.clone();
        let mut phrases = cached.phrases.clone();
        apply_wk_enrichment_tokens(&mut tokens, &wk);
        apply_wk_enrichment_phrases(&mut phrases, &wk);

        let detected = cached
            .matched_grammar
            .iter()
            .filter_map(|(gid, matched)| {
                let g = grammar_by_id.get(gid)?;
                Some(DetectedGrammar {
                    grammar_id: g.id,
                    title: g.title.clone(),
                    meaning: g.meaning.clone(),
                    jlpt_level: g.jlpt_level.clone(),
                    srs_stage: g.srs_stage,
                    srs_label: srs_stage_label(g.srs_stage),
                    matched_token: matched.clone(),
                    studied_recently: recent_grammar_ids.contains(gid),
                })
            })
            .collect();

        out.push(ReadingPassage {
            id: row.id,
            title: row.title,
            jlpt_level: row.jlpt_level,
            topic: row.topic,
            content_ruby: row.content_ruby,
            english: row.english,
            wk_readiness_pct: wk_pct,
            detected_grammar: detected,
            tokens,
            phrases,
            read_today: read_today.contains(&row.id),
        });
    }
    Ok(out)
}

#[derive(FromRow)]
struct ConjugationRow {
    id: i64,
    dictionary: String,
    reading: String,
    meaning: String,
    word_type: String,
    target_form: String,
    target_label: String,
    answer_kana: String,
    answer_kanji: String,
    rule_explanation: String,
    example_jp: String,
    example_en: String,
}

pub async fn list_conjugations(pool: &PgPool, form: Option<&str>) -> Result<Vec<ConjugationItem>> {
    let form_filter = form.unwrap_or("all").to_lowercase();

    let rows: Vec<ConjugationRow> = if form_filter == "all" {
        sqlx::query_as(
            "SELECT id, dictionary, reading, meaning, word_type, target_form, target_label,
                    answer_kana, answer_kanji, rule_explanation, example_jp, example_en
             FROM conjugation_items
             ORDER BY id",
        )
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as(
            "SELECT id, dictionary, reading, meaning, word_type, target_form, target_label,
                    answer_kana, answer_kanji, rule_explanation, example_jp, example_en
             FROM conjugation_items
             WHERE target_form = $1
             ORDER BY id",
        )
        .bind(&form_filter)
        .fetch_all(pool)
        .await?
    };

    Ok(rows
        .into_iter()
        .map(|r| ConjugationItem {
            id: r.id,
            dictionary: r.dictionary,
            reading: r.reading,
            meaning: r.meaning,
            word_type: r.word_type,
            target_form: r.target_form,
            target_label: r.target_label,
            answer_kana: r.answer_kana,
            answer_kanji: r.answer_kanji,
            rule_explanation: r.rule_explanation,
            example_jp: r.example_jp,
            example_en: r.example_en,
        })
        .collect())
}

#[derive(FromRow)]
struct UserPrefsRow {
    onboarding_completed: bool,
    preferred_study_path: String,
    placement_jlpt: String,
    daily_goal: i32,
    vacation_mode: bool,
    vacation_started_at: Option<DateTime<Utc>>,
    ghost_intensity: String,
    timezone: String,
    timezone_set: bool,
}

async fn load_user_prefs(pool: &PgPool, user_id: i64) -> Result<UserPrefsRow> {
    let row: UserPrefsRow = sqlx::query_as(
        "SELECT onboarding_completed, preferred_study_path, placement_jlpt, daily_goal,
                vacation_mode, vacation_started_at, ghost_intensity,
                timezone, timezone_set
         FROM users
         WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

fn normalize_study_path(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "genki i" | "genki 1" => "Genki I",
        "genki ii" | "genki 2" => "Genki II",
        "tobira" => "Tobira",
        "quartet" => "Quartet",
        _ => "JLPT Core",
    }
}

pub fn jlpt_rank(level: &str) -> i32 {
    match level.trim().to_ascii_uppercase().as_str() {
        "N5" => 1,
        "N4" => 2,
        "N3" => 3,
        "N2" => 4,
        "N1" => 5,
        _ => 6,
    }
}

pub fn infer_placement_from_passed(
    placement_questions: &[PlacementQuestion],
    passed_grammar_ids: &HashSet<i64>,
    extra_passed_levels: &[String],
) -> &'static str {
    if passed_grammar_ids.is_empty() {
        return "N5";
    }
    let levels = ["N1", "N2", "N3", "N4", "N5"];
    let highest = levels.into_iter().find(|&lvl| {
        placement_questions
            .iter()
            .any(|q| q.jlpt_level == lvl && passed_grammar_ids.contains(&q.grammar_id))
            || extra_passed_levels
                .iter()
                .any(|extra| extra.eq_ignore_ascii_case(lvl))
    });
    let Some(highest) = highest else {
        return "N5";
    };
    let total_at_highest = placement_questions
        .iter()
        .filter(|q| q.jlpt_level == highest)
        .count();
    let passed_at_highest = placement_questions
        .iter()
        .filter(|q| q.jlpt_level == highest && passed_grammar_ids.contains(&q.grammar_id))
        .count();
    if total_at_highest > 0 && passed_at_highest >= total_at_highest && highest != "N1" {
        match highest {
            "N5" => "N4",
            "N4" => "N3",
            "N3" => "N2",
            "N2" => "N1",
            _ => highest,
        }
    } else {
        highest
    }
}

fn normalize_jlpt(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "N4" => "N4",
        "N3" => "N3",
        "N2" => "N2",
        "N1" => "N1",
        _ => "N5",
    }
}

#[derive(FromRow)]
struct PlacementRow {
    grammar_id: i64,
    slug: String,
    title: String,
    meaning: String,
    jlpt_level: String,
    study_path: String,
    sentence_id: i64,
    jp_before: String,
    answer: String,
    jp_after: String,
    english: String,
    hint: String,
}

/// Returns a curated 12-question diagnostic placement check spanning N5 to N1:
/// 3 N5, 3 N4, 3 N3, 2 N2, and 1 N1 (`ni-taeru`, the sole seeded N1 point in
/// `content/curriculum.json`).
pub async fn get_placement_questions(pool: &PgPool) -> Result<Vec<PlacementQuestion>> {
    let slugs = [
        "te-iru",
        "nakereba-naranai",
        "ta-koto-ga-aru",
        "noni",
        "te-oku",
        "tame-ni",
        "okage-de",
        "wake-dewa-nai",
        "ni-mo-kakawarazu",
        "wake-niwa-ikanai",
        "zaru-o-enai",
        "ni-taeru",
    ];

    let rows: Vec<PlacementRow> = sqlx::query_as(
        "SELECT g.id AS grammar_id, g.slug, g.title, g.meaning, g.jlpt_level, g.study_path,
                s.id AS sentence_id, s.jp_before, s.answer, s.jp_after, s.english, s.hint
         FROM grammar_points g
         JOIN grammar_sentences s ON s.grammar_id = g.id AND s.position = 0
         WHERE g.slug = ANY($1)
         ORDER BY CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END, g.id",
    )
    .bind(&slugs[..])
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let sample_jp = strip_ruby_markup(&format!("{}{}{}", r.jp_before, r.answer, r.jp_after));
            PlacementQuestion {
                grammar_id: r.grammar_id,
                slug: r.slug,
                title: r.title,
                meaning: r.meaning,
                jlpt_level: r.jlpt_level,
                study_path: r.study_path,
                sample_jp,
                sample_en: r.english,
                sentence_id: r.sentence_id,
                jp_before: r.jp_before,
                jp_after: r.jp_after,
                hint: r.hint,
            }
        })
        .collect())
}

pub async fn reset_onboarding(pool: &PgPool, user_id: i64) -> Result<OnboardingState> {
    sqlx::query(
        "UPDATE users
         SET onboarding_completed = FALSE,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .execute(pool)
    .await?;

    let prefs = load_user_prefs(pool, user_id).await?;
    Ok(OnboardingState {
        completed: false,
        preferred_study_path: prefs.preferred_study_path,
        placement_jlpt: prefs.placement_jlpt,
        daily_goal: prefs.daily_goal,
        content_version: CONTENT_SCHEMA_VERSION,
    })
}

pub async fn complete_onboarding(
    pool: &PgPool,
    user_id: i64,
    req: &CompleteOnboardingRequest,
) -> Result<OnboardingState> {
    let study_path = normalize_study_path(&req.study_path);
    let daily_goal = req.daily_goal.unwrap_or(20).clamp(5, 200);
    let now = Utc::now();
    let next_due = now + Duration::hours(srs_interval_hours(5).unwrap_or(96));

    // Deduplicate tested placement answers by grammar_id (keep last entry, max 100)
    let mut dedup_rev: Vec<&PlacementAnswerSubmission> = Vec::new();
    let mut seen_tested = HashSet::new();
    for ans in req.placement_answers.iter().rev() {
        if seen_tested.insert(ans.grammar_id) {
            dedup_rev.push(ans);
        }
    }
    dedup_rev.truncate(100);
    dedup_rev.reverse();

    let mut graded_updates: Vec<(i64, i32)> = Vec::new();
    let mut passed_ids: HashSet<i64> = HashSet::new();
    let mut tested_grammar_ids: HashSet<i64> = HashSet::new();

    for ans in dedup_rev {
        tested_grammar_ids.insert(ans.grammar_id);
        if ans.user_input.trim().is_empty() {
            continue;
        }
        let Some((primary, alts, sentence_hint, jp_after, grammar_slug, jp_before)) =
            get_sentence_answers(pool, ans.sentence_id, ans.grammar_id).await?
        else {
            continue;
        };
        let outcome = grade_answer(
            &ans.user_input,
            &primary,
            &alts,
            &sentence_hint,
            &grammar_slug,
            &jp_after,
            &jp_before,
        );
        let target_stage = match outcome {
            GradeOutcome::Correct { .. } => {
                passed_ids.insert(ans.grammar_id);
                if ans.attempts <= 1 { 5 } else { 4 }
            }
            GradeOutcome::AlmostRight { .. } => 2,
            GradeOutcome::Incorrect => 1,
        };
        graded_updates.push((ans.grammar_id, target_stage));
    }

    let placement_jlpt = if !req.placement_answers.is_empty() && req.known_grammar_ids.is_empty() {
        let placement_questions = get_placement_questions(pool).await?;
        let curated_ids: HashSet<i64> =
            placement_questions.iter().map(|q| q.grammar_id).collect();
        let extra_ids: Vec<i64> = passed_ids
            .iter()
            .copied()
            .filter(|id| !curated_ids.contains(id))
            .collect();
        let extra_passed_levels: Vec<String> = if extra_ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query_scalar("SELECT jlpt_level FROM grammar_points WHERE id = ANY($1)")
                .bind(&extra_ids)
                .fetch_all(pool)
                .await?
        };
        infer_placement_from_passed(&placement_questions, &passed_ids, &extra_passed_levels)
    } else {
        normalize_jlpt(&req.placement_jlpt)
    };

    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE users
         SET onboarding_completed = TRUE,
             preferred_study_path = $2,
             placement_jlpt = $3,
             daily_goal = $4,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(study_path)
    .bind(placement_jlpt)
    .bind(daily_goal)
    .execute(&mut *tx)
    .await?;

    // Apply performance-based initial SRS stages from server-graded placement answers
    for (grammar_id, target_stage) in graded_updates {
        let item_due = now + Duration::hours(srs_interval_hours(target_stage).unwrap_or(4));
        sqlx::query(
            "INSERT INTO user_progress (user_id, grammar_id, srs_stage, next_review_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                 srs_stage = CASE WHEN user_progress.srs_stage = 0 THEN EXCLUDED.srs_stage ELSE user_progress.srs_stage END,
                 next_review_at = COALESCE(user_progress.next_review_at, EXCLUDED.next_review_at)",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(target_stage)
        .bind(item_due)
        .execute(&mut *tx)
        .await?;
    }

    // Mark legacy self-assessed placement items at Guru I (stage 5) without fabricating review logs
    let mut seen_known = HashSet::new();
    let known_ids: Vec<i64> = req
        .known_grammar_ids
        .iter()
        .copied()
        .filter(|id| !tested_grammar_ids.contains(id) && seen_known.insert(*id))
        .take(500)
        .collect();

    if !known_ids.is_empty() {
        sqlx::query(
            "INSERT INTO user_progress (user_id, grammar_id, srs_stage, next_review_at)
             SELECT $1, g.id, 5, $3
             FROM grammar_points g
             WHERE g.id = ANY($2)
             ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                 srs_stage = CASE WHEN user_progress.srs_stage = 0 THEN EXCLUDED.srs_stage ELSE user_progress.srs_stage END,
                 next_review_at = COALESCE(user_progress.next_review_at, EXCLUDED.next_review_at)",
        )
        .bind(user_id)
        .bind(&known_ids)
        .bind(next_due)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(OnboardingState {
        completed: true,
        preferred_study_path: study_path.to_string(),
        placement_jlpt: placement_jlpt.to_string(),
        daily_goal,
        content_version: CONTENT_SCHEMA_VERSION,
    })
}

pub async fn get_user_srs_settings(pool: &PgPool, user_id: i64) -> Result<SrsSettings> {
    let prefs = load_user_prefs(pool, user_id).await?;
    Ok(SrsSettings {
        vacation_mode: prefs.vacation_mode,
        vacation_started_at: prefs.vacation_started_at.map(|d| d.to_rfc3339()),
        ghost_intensity: GhostIntensity::parse(&prefs.ghost_intensity)
            .as_str()
            .to_string(),
        daily_goal: prefs.daily_goal,
        preferred_study_path: prefs.preferred_study_path,
        timezone: prefs.timezone,
        timezone_set: prefs.timezone_set,
    })
}

/// Old and current names of zones that browsers may report under a name missing from the server's
/// tz database. These are all the names in Chromium's `Intl.supportedValuesOf('timeZone')` that
/// Debian/Ubuntu ship only in the optional `tzdata-legacy` package.
pub const TIMEZONE_ALIASES: [(&str, &str); 18] = [
    ("Africa/Asmera", "Africa/Asmara"),
    ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
    ("America/Catamarca", "America/Argentina/Catamarca"),
    ("America/Cordoba", "America/Argentina/Cordoba"),
    ("America/Godthab", "America/Nuuk"),
    ("America/Indianapolis", "America/Indiana/Indianapolis"),
    ("America/Jujuy", "America/Argentina/Jujuy"),
    ("America/Louisville", "America/Kentucky/Louisville"),
    ("America/Mendoza", "America/Argentina/Mendoza"),
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Rangoon", "Asia/Yangon"),
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Atlantic/Faeroe", "Atlantic/Faroe"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("Pacific/Enderbury", "Pacific/Kanton"),
    ("Pacific/Ponape", "Pacific/Pohnpei"),
    ("Pacific/Truk", "Pacific/Chuuk"),
];

/// Resolves a requested timezone to a name PostgreSQL accepts in `AT TIME ZONE`, or `None` if it
/// is unknown. Only stored after passing this check, so day queries can rely on it.
pub async fn resolve_timezone(pool: &PgPool, raw: &str) -> Result<Option<String>> {
    let name = raw.trim();
    let mut candidates = vec![name];
    for (old, new) in TIMEZONE_ALIASES {
        if name == old {
            candidates.push(new);
        } else if name == new {
            candidates.push(old);
        }
    }
    for candidate in candidates {
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
                .bind(candidate)
                .fetch_one(pool)
                .await?;
        if known {
            return Ok(Some(candidate.to_string()));
        }
    }
    Ok(None)
}

/// Calendar date of `at` in the given (already validated) timezone.
async fn local_date(pool: &PgPool, at: DateTime<Utc>, timezone: &str) -> Result<NaiveDate> {
    Ok(
        sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::date")
            .bind(at)
            .bind(timezone)
            .fetch_one(pool)
            .await?,
    )
}

/// Timezones in `req` must already be resolved with [`resolve_timezone`].
pub async fn update_srs_settings(
    pool: &PgPool,
    user_id: i64,
    req: &UpdateSrsSettingsRequest,
) -> Result<SrsSettings> {
    let mut tx = pool.begin().await?;
    let current: UserPrefsRow = sqlx::query_as(
        "SELECT onboarding_completed, preferred_study_path, placement_jlpt, daily_goal,
                vacation_mode, vacation_started_at, ghost_intensity,
                timezone, timezone_set
         FROM users
         WHERE id = $1
         FOR UPDATE",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    let now = Utc::now();
    let new_vacation = req.vacation_mode.unwrap_or(current.vacation_mode);
    let new_vacation_started_at = match (current.vacation_mode, new_vacation) {
        (false, true) => Some(now),
        (true, false) => {
            if let Some(started) = current.vacation_started_at {
                let paused_secs = (now - started).num_seconds().max(0);
                if paused_secs > 0 {
                    sqlx::query(
                        "UPDATE user_progress
                         SET next_review_at = CASE
                                 WHEN next_review_at IS NOT NULL THEN next_review_at + make_interval(secs => $2)
                                 ELSE NULL
                             END,
                             ghost_due_at = CASE
                                 WHEN ghost_due_at IS NOT NULL THEN ghost_due_at + make_interval(secs => $2)
                                 ELSE NULL
                             END
                         WHERE user_id = $1",
                    )
                    .bind(user_id)
                    .bind(paused_secs as f64)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            None
        }
        (true, true) => current.vacation_started_at.or(Some(now)),
        (false, false) => None,
    };

    let new_intensity = req
        .ghost_intensity
        .as_deref()
        .map(|s| GhostIntensity::parse(s).as_str().to_string())
        .unwrap_or_else(|| {
            GhostIntensity::parse(&current.ghost_intensity)
                .as_str()
                .to_string()
        });
    let new_goal = req.daily_goal.unwrap_or(current.daily_goal).clamp(5, 200);
    let new_path = req
        .preferred_study_path
        .as_deref()
        .map(|s| normalize_study_path(s).to_string())
        .unwrap_or(current.preferred_study_path);
    let requested_timezone = req.timezone.as_ref().or(if current.timezone_set {
        None
    } else {
        req.detected_timezone.as_ref()
    });
    let new_timezone_set = current.timezone_set || requested_timezone.is_some();
    let new_timezone = requested_timezone.cloned().unwrap_or(current.timezone);

    sqlx::query(
        "UPDATE users
         SET vacation_mode = $2,
             vacation_started_at = $3,
             ghost_intensity = $4,
             daily_goal = $5,
             preferred_study_path = $6,
             timezone = $7,
             timezone_set = $8,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(new_vacation)
    .bind(new_vacation_started_at)
    .bind(&new_intensity)
    .bind(new_goal)
    .bind(&new_path)
    .bind(&new_timezone)
    .bind(new_timezone_set)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(SrsSettings {
        vacation_mode: new_vacation,
        vacation_started_at: new_vacation_started_at.map(|d| d.to_rfc3339()),
        ghost_intensity: new_intensity,
        daily_goal: new_goal,
        preferred_study_path: new_path,
        timezone: new_timezone,
        timezone_set: new_timezone_set,
    })
}

#[derive(FromRow)]
struct ExportDbRow {
    slug: String,
    title: String,
    jlpt_level: String,
    srs_stage: i32,
    ghost_level: i32,
    correct_count: i32,
    incorrect_count: i32,
    streak: i32,
    next_review_at: Option<DateTime<Utc>>,
    ghost_due_at: Option<DateTime<Utc>>,
    user_notes: String,
}

pub async fn export_user_progress(pool: &PgPool, user_id: i64) -> Result<ProgressExportPayload> {
    let settings = get_user_srs_settings(pool, user_id).await?;
    let rows: Vec<ExportDbRow> = sqlx::query_as(
        "SELECT g.slug, g.title, g.jlpt_level,
                p.srs_stage, p.ghost_level, p.correct_count, p.incorrect_count, p.streak,
                p.next_review_at, p.ghost_due_at, p.user_notes
         FROM user_progress p
         JOIN grammar_points g ON g.id = p.grammar_id
         WHERE p.user_id = $1
         ORDER BY CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 ELSE 5 END, g.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let items = rows
        .into_iter()
        .map(|r| ProgressExportRow {
            slug: r.slug,
            title: r.title,
            jlpt_level: r.jlpt_level,
            srs_stage: r.srs_stage,
            ghost_level: r.ghost_level,
            correct_count: r.correct_count,
            incorrect_count: r.incorrect_count,
            streak: r.streak,
            next_review_at: r.next_review_at.map(|d| d.to_rfc3339()),
            ghost_due_at: r.ghost_due_at.map(|d| d.to_rfc3339()),
            user_notes: r.user_notes,
        })
        .collect();

    Ok(ProgressExportPayload {
        exported_at: Utc::now().to_rfc3339(),
        version: CONTENT_SCHEMA_VERSION,
        settings,
        items,
    })
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

pub fn progress_export_to_csv(payload: &ProgressExportPayload) -> String {
    let mut out = String::from(
        "slug,title,jlpt_level,srs_stage,ghost_level,correct_count,incorrect_count,streak,next_review_at,ghost_due_at,user_notes\n",
    );
    for row in &payload.items {
        let fields = [
            csv_escape(&row.slug),
            csv_escape(&row.title),
            csv_escape(&row.jlpt_level),
            row.srs_stage.to_string(),
            row.ghost_level.to_string(),
            row.correct_count.to_string(),
            row.incorrect_count.to_string(),
            row.streak.to_string(),
            csv_escape(row.next_review_at.as_deref().unwrap_or("")),
            csv_escape(row.ghost_due_at.as_deref().unwrap_or("")),
            csv_escape(&row.user_notes),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

/// RFC 4180 quote-aware CSV parser supporting `\r\n`, `\n`, doubled `""` quotes,
/// and embedded newlines inside quoted fields.
fn parse_csv_records(data: &str) -> Result<Vec<Vec<String>>> {
    let input = data.strip_prefix('\u{feff}').unwrap_or(data);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;
    let mut at_field_start = true;

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else if c == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                field.push('\n');
            } else {
                field.push(c);
            }
        } else if c == '"' && at_field_start {
            in_quotes = true;
            at_field_start = false;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
            at_field_start = true;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if !(row.len() == 1 && row[0].trim().is_empty()) {
                records.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
            at_field_start = true;
        } else {
            field.push(c);
            at_field_start = false;
        }
    }

    if in_quotes {
        anyhow::bail!("Malformed CSV: unclosed quoted field");
    }

    if !row.is_empty() || !field.is_empty() {
        row.push(field);
        if !(row.len() == 1 && row[0].trim().is_empty()) {
            records.push(row);
        }
    }

    Ok(records)
}

#[derive(serde::Deserialize)]
struct ImportRowInput {
    slug: String,
    #[serde(default)]
    srs_stage: i32,
    #[serde(default)]
    ghost_level: i32,
    #[serde(default)]
    correct_count: i32,
    #[serde(default)]
    incorrect_count: i32,
    #[serde(default)]
    streak: i32,
    #[serde(default)]
    next_review_at: Option<String>,
    #[serde(default)]
    ghost_due_at: Option<String>,
    #[serde(default)]
    user_notes: String,
}

#[derive(serde::Deserialize)]
struct ImportJsonEnvelope {
    items: Vec<ImportRowInput>,
}

const MAX_IMPORT_PROGRESS_ROWS: usize = 2000;

#[derive(Debug)]
pub enum ImportProgressError {
    Validation(String),
    Internal(anyhow::Error),
}

impl std::fmt::Display for ImportProgressError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(msg) => write!(f, "{msg}"),
            Self::Internal(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for ImportProgressError {}

pub async fn import_user_progress(
    pool: &PgPool,
    user_id: i64,
    format: &str,
    data: &str,
) -> std::result::Result<ImportProgressResponse, ImportProgressError> {
    let mut rows_to_import: Vec<ImportRowInput> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    match format.trim().to_ascii_lowercase().as_str() {
        "json" => {
            if let Ok(env) = serde_json::from_str::<ImportJsonEnvelope>(data) {
                rows_to_import = env.items;
            } else if let Ok(list) = serde_json::from_str::<Vec<ImportRowInput>>(data) {
                rows_to_import = list;
            } else {
                return Err(ImportProgressError::Validation(
                    "Invalid JSON progress payload (expected { items: [...] } or array)"
                        .to_string(),
                ));
            }
        }
        "csv" => {
            let records = parse_csv_records(data)
                .map_err(|e| ImportProgressError::Validation(e.to_string()))?;
            let mut records_iter = records.into_iter();
            let Some(header_row) = records_iter.next() else {
                return Ok(ImportProgressResponse {
                    imported: 0,
                    skipped: 0,
                    errors: vec!["Empty CSV file".to_string()],
                });
            };
            let headers: Vec<String> = header_row
                .into_iter()
                .map(|h| h.trim().to_ascii_lowercase())
                .collect();
            let col = |name: &str| headers.iter().position(|h| h == name);
            let Some(slug_idx) = col("slug") else {
                return Err(ImportProgressError::Validation(
                    "CSV header must include a 'slug' column".to_string(),
                ));
            };
            for (idx, cols) in records_iter.enumerate() {
                let get = |name: &str| -> String {
                    col(name)
                        .and_then(|i| cols.get(i))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default()
                };
                let get_raw = |name: &str| -> String {
                    col(name)
                        .and_then(|i| cols.get(i))
                        .cloned()
                        .unwrap_or_default()
                };
                let slug = cols
                    .get(slug_idx)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if slug.is_empty() {
                    if errors.len() < 20 {
                        errors.push(format!("Row {}: missing slug", idx + 2));
                    }
                    continue;
                }
                rows_to_import.push(ImportRowInput {
                    slug,
                    srs_stage: get("srs_stage").parse().unwrap_or(0),
                    ghost_level: get("ghost_level").parse().unwrap_or(0),
                    correct_count: get("correct_count").parse().unwrap_or(0),
                    incorrect_count: get("incorrect_count").parse().unwrap_or(0),
                    streak: get("streak").parse().unwrap_or(0),
                    next_review_at: {
                        let s = get("next_review_at");
                        if s.is_empty() { None } else { Some(s) }
                    },
                    ghost_due_at: {
                        let s = get("ghost_due_at");
                        if s.is_empty() { None } else { Some(s) }
                    },
                    user_notes: get_raw("user_notes"),
                });
            }
        }
        other => {
            return Err(ImportProgressError::Validation(format!(
                "Unsupported import format '{}'. Use 'json' or 'csv'.",
                other
            )));
        }
    }

    let mut skipped = 0usize;
    if rows_to_import.len() > MAX_IMPORT_PROGRESS_ROWS {
        let excess = rows_to_import.len() - MAX_IMPORT_PROGRESS_ROWS;
        rows_to_import.truncate(MAX_IMPORT_PROGRESS_ROWS);
        skipped += excess;
        if errors.len() < 20 {
            errors.push(format!(
                "Import capped at {} rows ({} excess rows skipped)",
                MAX_IMPORT_PROGRESS_ROWS, excess
            ));
        }
    }

    let slug_rows: Vec<(String, i64)> = sqlx::query_as("SELECT slug, id FROM grammar_points")
        .fetch_all(pool)
        .await
        .map_err(|e| ImportProgressError::Internal(e.into()))?;
    let slug_map: HashMap<String, i64> = slug_rows.into_iter().collect();

    struct NormalizedImportRow {
        grammar_id: i64,
        srs_stage: i32,
        next_review_at: Option<DateTime<Utc>>,
        ghost_level: i32,
        ghost_due_at: Option<DateTime<Utc>>,
        correct_count: i32,
        incorrect_count: i32,
        streak: i32,
        user_notes: String,
    }

    let now = Utc::now();
    // Deduplicate by grammar_id (last row wins) so bulk UNNEST ON CONFLICT never collides.
    let mut dedup_index: HashMap<i64, usize> = HashMap::new();
    let mut normalized: Vec<NormalizedImportRow> = Vec::with_capacity(rows_to_import.len());

    for row in rows_to_import {
        let Some(&grammar_id) = slug_map.get(row.slug.trim()) else {
            skipped += 1;
            if errors.len() < 20 {
                errors.push(format!("Unknown grammar slug '{}'", row.slug));
            }
            continue;
        };

        let srs_stage = row.srs_stage.clamp(0, 12);
        let ghost_level = row.ghost_level.clamp(0, 4);
        let correct_count = row.correct_count.max(0);
        let incorrect_count = row.incorrect_count.max(0);
        let streak = row.streak.max(0);

        let next_review_at = if srs_stage == 0 || srs_stage == 12 {
            None
        } else {
            row.next_review_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .or_else(|| srs_interval_hours(srs_stage).map(|h| now + Duration::hours(h)))
        };

        let ghost_due_at = if ghost_level == 0 {
            None
        } else {
            row.ghost_due_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .or_else(|| Some(now + Duration::hours(4)))
        };

        let entry = NormalizedImportRow {
            grammar_id,
            srs_stage,
            next_review_at,
            ghost_level,
            ghost_due_at,
            correct_count,
            incorrect_count,
            streak,
            user_notes: row.user_notes,
        };

        if let Some(&pos) = dedup_index.get(&grammar_id) {
            normalized[pos] = entry;
        } else {
            let pos = normalized.len();
            dedup_index.insert(grammar_id, pos);
            normalized.push(entry);
        }
    }

    let imported = normalized.len();
    if !normalized.is_empty() {
        let mut grammar_ids = Vec::with_capacity(imported);
        let mut srs_stages = Vec::with_capacity(imported);
        let mut next_reviews = Vec::with_capacity(imported);
        let mut ghost_levels = Vec::with_capacity(imported);
        let mut ghost_dues = Vec::with_capacity(imported);
        let mut correct_counts = Vec::with_capacity(imported);
        let mut incorrect_counts = Vec::with_capacity(imported);
        let mut streaks = Vec::with_capacity(imported);
        let mut user_notes = Vec::with_capacity(imported);

        for item in normalized {
            grammar_ids.push(item.grammar_id);
            srs_stages.push(item.srs_stage);
            next_reviews.push(item.next_review_at);
            ghost_levels.push(item.ghost_level);
            ghost_dues.push(item.ghost_due_at);
            correct_counts.push(item.correct_count);
            incorrect_counts.push(item.incorrect_count);
            streaks.push(item.streak);
            user_notes.push(item.user_notes);
        }

        let mut tx = pool
            .begin()
            .await
            .map_err(|e| ImportProgressError::Internal(e.into()))?;
        sqlx::query(
            "INSERT INTO user_progress
                 (user_id, grammar_id, srs_stage, next_review_at, ghost_level, ghost_due_at,
                  correct_count, incorrect_count, streak, user_notes)
             SELECT $1, u.grammar_id, u.srs_stage, u.next_review_at, u.ghost_level, u.ghost_due_at,
                    u.correct_count, u.incorrect_count, u.streak, u.user_notes
             FROM UNNEST(
                 $2::BIGINT[],
                 $3::INTEGER[],
                 $4::TIMESTAMPTZ[],
                 $5::INTEGER[],
                 $6::TIMESTAMPTZ[],
                 $7::INTEGER[],
                 $8::INTEGER[],
                 $9::INTEGER[],
                 $10::TEXT[]
             ) AS u(grammar_id, srs_stage, next_review_at, ghost_level, ghost_due_at,
                    correct_count, incorrect_count, streak, user_notes)
             ON CONFLICT (user_id, grammar_id) DO UPDATE SET
                 srs_stage = EXCLUDED.srs_stage,
                 next_review_at = EXCLUDED.next_review_at,
                 ghost_level = EXCLUDED.ghost_level,
                 ghost_due_at = EXCLUDED.ghost_due_at,
                 correct_count = EXCLUDED.correct_count,
                 incorrect_count = EXCLUDED.incorrect_count,
                 streak = EXCLUDED.streak,
                 user_notes = EXCLUDED.user_notes",
        )
        .bind(user_id)
        .bind(&grammar_ids)
        .bind(&srs_stages)
        .bind(&next_reviews)
        .bind(&ghost_levels)
        .bind(&ghost_dues)
        .bind(&correct_counts)
        .bind(&incorrect_counts)
        .bind(&streaks)
        .bind(&user_notes)
        .execute(&mut *tx)
        .await
        .map_err(|e| ImportProgressError::Internal(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| ImportProgressError::Internal(e.into()))?;
    }

    Ok(ImportProgressResponse {
        imported,
        skipped,
        errors,
    })
}

pub async fn compute_dashboard(pool: &PgPool, user_id: i64) -> Result<DashboardStats> {
    compute_dashboard_at(pool, user_id, Utc::now()).await
}

/// Regular and ghost reviews due at `now`; both 0 in Vacation Mode, which pauses them.
pub async fn count_due_reviews(
    pool: &PgPool,
    user_id: i64,
    now: DateTime<Utc>,
) -> Result<(i64, i64)> {
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE p.srs_stage > 0 AND p.srs_stage < 12 AND p.next_review_at <= $2),
                COUNT(*) FILTER (WHERE p.ghost_level > 0 AND p.ghost_due_at <= $2)
         FROM user_progress p
         JOIN users u ON u.id = p.user_id
         WHERE p.user_id = $1 AND NOT u.vacation_mode",
    )
    .bind(user_id)
    .bind(now)
    .fetch_one(pool)
    .await?;
    Ok(counts)
}

/// [`compute_dashboard`] as of a given instant.
pub async fn compute_dashboard_at(
    pool: &PgPool,
    user_id: i64,
    now: DateTime<Utc>,
) -> Result<DashboardStats> {
    let prefs = load_user_prefs(pool, user_id).await?;

    let (regular_due, ghost_due) = count_due_reviews(pool, user_id, now).await?;

    let new_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT g.id
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         WHERE COALESCE(p.srs_stage, 0) = 0",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let gating = load_gating_context(pool, user_id).await?;
    let locked_lessons = new_ids
        .iter()
        .filter(|id| gating.status_for(**id).is_locked())
        .count() as i64;
    let lessons_available = new_ids.len() as i64 - locked_lessons;

    let total_learned: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM user_progress WHERE user_id = $1 AND srs_stage > 0",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let total_grammar: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM grammar_points")
        .fetch_one(pool)
        .await?;

    let leech_sql = format!(
        "SELECT COUNT(*) FROM user_progress p
         WHERE p.user_id = $1
           AND {}",
        leech_sql_predicate("p.")
    );
    let leech_count: i64 = sqlx::query_scalar(&leech_sql)
        .bind(user_id)
        .fetch_one(pool)
        .await?;

    // 7-day accuracy & today count
    let week_ago = now - Duration::days(7);
    let (reviews_7d, correct_7d): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN correct THEN 1 ELSE 0 END), 0)::BIGINT
         FROM review_logs
         WHERE user_id = $1 AND reviewed_at >= $2 AND mode <> 'retry'",
    )
    .bind(user_id)
    .bind(week_ago)
    .fetch_one(pool)
    .await?;

    let accuracy_7d = if reviews_7d > 0 {
        ((correct_7d as f64 / reviews_7d as f64) * 100.0).round() as u8
    } else {
        100
    };

    // "Today" and streak days follow the learner's own timezone.
    let today = local_date(pool, now, &prefs.timezone).await?;
    let today_reviews: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM review_logs
         WHERE user_id = $1
           AND reviewed_at >= ($2::date::timestamp AT TIME ZONE $3)
           AND mode <> 'retry'",
    )
    .bind(user_id)
    .bind(today)
    .bind(&prefs.timezone)
    .fetch_one(pool)
    .await?;

    // Consecutive daily study streak (anchored at vacation_started_at while Vacation Mode is active)
    let streak_anchor = if prefs.vacation_mode {
        prefs.vacation_started_at.unwrap_or(now)
    } else {
        now
    };
    let anchor_date = local_date(pool, streak_anchor, &prefs.timezone).await?;
    let streak_window_start = anchor_date - Duration::days(365);
    let review_days: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT (reviewed_at AT TIME ZONE $3)::date AS review_day
         FROM review_logs
         WHERE user_id = $1
           AND reviewed_at >= ($2::date::timestamp AT TIME ZONE $3)
           AND mode <> 'retry'",
    )
    .bind(user_id)
    .bind(streak_window_start)
    .bind(&prefs.timezone)
    .fetch_all(pool)
    .await?;
    let review_day_set: HashSet<NaiveDate> = review_days.into_iter().collect();

    let mut streak_days = 0;
    for d in 0..365 {
        let day = anchor_date - Duration::days(d);
        if review_day_set.contains(&day) {
            streak_days += 1;
        } else if d > 0 {
            break;
        }
    }

    // JLPT progress
    let jlpt_rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT g.jlpt_level,
                COUNT(*),
                COALESCE(SUM(CASE WHEN COALESCE(p.srs_stage, 0) > 0 THEN 1 ELSE 0 END), 0)::BIGINT,
                COALESCE(SUM(CASE WHEN COALESCE(p.srs_stage, 0) >= 7 THEN 1 ELSE 0 END), 0)::BIGINT
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         GROUP BY g.jlpt_level",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let jlpt_map: HashMap<String, (i64, i64, i64)> = jlpt_rows
        .into_iter()
        .map(|(lvl, total, learned, mastered)| (lvl, (total, learned, mastered)))
        .collect();

    let mut jlpt_progress = Vec::with_capacity(5);
    for lvl in ["N5", "N4", "N3", "N2", "N1"] {
        let (total, learned, mastered) = jlpt_map.get(lvl).copied().unwrap_or((0, 0, 0));
        let percent = if total > 0 {
            ((learned as f64 / total as f64) * 100.0).round() as u8
        } else {
            0
        };
        jlpt_progress.push(JlptProgress {
            level: lvl.to_string(),
            learned: learned as i32,
            total: total as i32,
            mastered: mastered as i32,
            percent,
        });
    }

    // 24h forecast buckets
    #[derive(FromRow)]
    struct DueTimesRow {
        srs_stage: i32,
        ghost_level: i32,
        next_review_at: Option<DateTime<Utc>>,
        ghost_due_at: Option<DateTime<Utc>>,
    }

    let due_rows: Vec<DueTimesRow> = if prefs.vacation_mode {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT srs_stage, ghost_level, next_review_at, ghost_due_at
             FROM user_progress
             WHERE user_id = $1 AND ((srs_stage > 0 AND srs_stage < 12) OR ghost_level > 0)",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?
    };

    let mut due_times: Vec<DateTime<Utc>> = Vec::new();
    for row in due_rows {
        if row.srs_stage > 0
            && row.srs_stage < 12
            && let Some(dt) = row.next_review_at
        {
            due_times.push(dt);
        }
        if row.ghost_level > 0
            && let Some(dt) = row.ghost_due_at
        {
            due_times.push(dt);
        }
    }

    let bucket_specs: [(&str, i64, i64); 8] = [
        ("Now", -99999, 0),
        ("+3h", 0, 3),
        ("+6h", 3, 6),
        ("+9h", 6, 9),
        ("+12h", 9, 12),
        ("+16h", 12, 16),
        ("+20h", 16, 20),
        ("+24h", 20, 24),
    ];
    let mut forecast_24h = Vec::with_capacity(bucket_specs.len());
    for (label, lo, hi) in bucket_specs {
        let count = due_times
            .iter()
            .filter(|dt| {
                let diff_h = (**dt - now).num_minutes() as f64 / 60.0;
                if lo == -99999 {
                    diff_h <= 0.0
                } else {
                    diff_h > lo as f64 && diff_h <= hi as f64
                }
            })
            .count() as i32;
        forecast_24h.push(ForecastBucket {
            label: label.to_string(),
            count,
        });
    }

    // SRS Breakdown
    let stage_rows: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT srs_stage, COUNT(*)
         FROM user_progress
         WHERE user_id = $1 AND srs_stage >= 1
         GROUP BY srs_stage",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let tiers: [(&str, &str, i32, i32); 5] = [
        ("Apprentice", "1–4", 1, 4),
        ("Guru", "5–6", 5, 6),
        ("Master", "7–8", 7, 8),
        ("Enlightened", "9–10", 9, 10),
        ("Burned", "11–12", 11, 12),
    ];
    let mut srs_breakdown = Vec::with_capacity(tiers.len());
    for (tier, range, lo, hi) in tiers {
        let count: i64 = stage_rows
            .iter()
            .filter(|(stage, _)| *stage >= lo && *stage <= hi)
            .map(|(_, c)| *c)
            .sum();
        srs_breakdown.push(SrsTierCount {
            tier: tier.to_string(),
            range: range.to_string(),
            count: count as i32,
        });
    }

    let wanikani = load_wanikani_status(pool, user_id).await?;
    let onboarding = OnboardingState {
        completed: prefs.onboarding_completed,
        preferred_study_path: prefs.preferred_study_path.clone(),
        placement_jlpt: prefs.placement_jlpt,
        daily_goal: prefs.daily_goal,
        content_version: CONTENT_SCHEMA_VERSION,
    };
    let srs_settings = SrsSettings {
        vacation_mode: prefs.vacation_mode,
        vacation_started_at: prefs.vacation_started_at.map(|d| d.to_rfc3339()),
        ghost_intensity: GhostIntensity::parse(&prefs.ghost_intensity)
            .as_str()
            .to_string(),
        daily_goal: prefs.daily_goal,
        preferred_study_path: prefs.preferred_study_path,
        timezone: prefs.timezone,
        timezone_set: prefs.timezone_set,
    };

    Ok(DashboardStats {
        reviews_due: (regular_due + ghost_due) as i32,
        ghost_reviews_due: ghost_due as i32,
        lessons_available: lessons_available as i32,
        locked_lessons: locked_lessons as i32,
        total_learned: total_learned as i32,
        total_grammar: total_grammar as i32,
        accuracy_7d,
        reviews_7d: reviews_7d as i32,
        streak_days,
        daily_goal: prefs.daily_goal,
        today_reviews: today_reviews as i32,
        leech_count: leech_count as i32,
        jlpt_progress,
        forecast_24h,
        srs_breakdown,
        wanikani,
        onboarding,
        srs_settings,
    })
}

// ---------------------------------------------------------------------------
// v0.2 Password Reset, Account Security & Active Sessions
// ---------------------------------------------------------------------------

pub async fn create_password_reset_token(
    pool: &PgPool,
    user_id: i64,
    token_hash: &str,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    let mut tx = pool.begin().await?;

    // Invalidate any prior unused or expired reset tokens for this user before issuing a new one.
    sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO password_reset_tokens (token_hash, user_id, expires_at)
         VALUES ($1, $2, $3)",
    )
    .bind(token_hash)
    .bind(user_id)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Validates and consumes a single-use password reset token, updates the user's password hash,
/// invalidates all unused reset tokens for that user, and invalidates all existing sessions.
pub async fn consume_password_reset_token(
    pool: &PgPool,
    token_hash: &str,
    new_password_hash: &str,
) -> Result<Option<i64>> {
    let mut tx = pool.begin().await?;
    let user_id: Option<i64> = sqlx::query_scalar(
        "SELECT user_id
         FROM password_reset_tokens
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > NOW()
         FOR UPDATE",
    )
    .bind(token_hash)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(uid) = user_id else {
        tx.rollback().await?;
        return Ok(None);
    };

    sqlx::query(
        "UPDATE password_reset_tokens
         SET used_at = NOW()
         WHERE user_id = $1 AND used_at IS NULL",
    )
    .bind(uid)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_password_hash)
        .bind(uid)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(uid)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(Some(uid))
}

pub async fn create_email_verification_token(
    pool: &PgPool,
    user_id: i64,
    token_hash: &str,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "DELETE FROM email_verification_tokens
         WHERE user_id = $1 AND (used_at IS NOT NULL OR expires_at < NOW())",
    )
    .bind(user_id)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO email_verification_tokens (token_hash, user_id, expires_at)
         VALUES ($1, $2, $3)",
    )
    .bind(token_hash)
    .bind(user_id)
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Validates and consumes a single-use email verification token and marks the user's email verified.
pub async fn consume_email_verification_token(
    pool: &PgPool,
    token_hash: &str,
) -> Result<Option<i64>> {
    let mut tx = pool.begin().await?;
    let user_id: Option<i64> = sqlx::query_scalar(
        "SELECT user_id
         FROM email_verification_tokens
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > NOW()
         FOR UPDATE",
    )
    .bind(token_hash)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(uid) = user_id else {
        tx.rollback().await?;
        return Ok(None);
    };

    sqlx::query("UPDATE email_verification_tokens SET used_at = NOW() WHERE token_hash = $1")
        .bind(token_hash)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE users
         SET email_verified_at = COALESCE(email_verified_at, NOW()),
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(uid)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(uid))
}

#[derive(FromRow)]
struct AccountUserRow {
    id: i64,
    email: String,
    username: String,
    avatar_url: Option<String>,
    email_verified_at: Option<DateTime<Utc>>,
    password_hash: String,
    created_at: DateTime<Utc>,
}

pub async fn get_account_profile(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<AccountProfileResponse>> {
    let row: Option<AccountUserRow> = sqlx::query_as(
        "SELECT id, email, username, avatar_url, email_verified_at, password_hash, created_at
         FROM users
         WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(u) = row else {
        return Ok(None);
    };

    let google_linked: bool = sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1 FROM oauth_identities
             WHERE user_id = $1 AND provider = 'google'
         )",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let active_sessions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sessions WHERE user_id = $1 AND expires_at > NOW()",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let has_password = !u.password_hash.starts_with('!');
    Ok(Some(AccountProfileResponse {
        user: AuthUserInfo {
            id: u.id,
            email: u.email,
            username: u.username,
            avatar_url: u.avatar_url,
            email_verified: u.email_verified_at.is_some(),
            created_at: u.created_at.to_rfc3339(),
        },
        has_password,
        google_linked,
        active_sessions: active_sessions.max(0) as usize,
    }))
}

pub async fn update_user_username(
    pool: &PgPool,
    user_id: i64,
    new_username: &str,
) -> std::result::Result<AccountProfileResponse, CreateUserError> {
    let res = sqlx::query(
        "UPDATE users
         SET username = $1, updated_at = NOW()
         WHERE id = $2",
    )
    .bind(new_username)
    .bind(user_id)
    .execute(pool)
    .await;

    if let Err(err) = res {
        if let Some(db_err) = err.as_database_error()
            && db_err.code().as_deref() == Some("23505")
        {
            return Err(CreateUserError::UsernameTaken);
        }
        return Err(CreateUserError::Other(err.into()));
    }

    match get_account_profile(pool, user_id).await {
        Ok(Some(profile)) => Ok(profile),
        Ok(None) => Err(CreateUserError::Other(anyhow::anyhow!("User not found"))),
        Err(e) => Err(CreateUserError::Other(e)),
    }
}

pub async fn get_user_password_hash(pool: &PgPool, user_id: i64) -> Result<Option<String>> {
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    Ok(hash)
}

pub async fn update_user_password_hash(
    pool: &PgPool,
    user_id: i64,
    new_hash: &str,
    keep_session_id: Option<&str>,
) -> Result<()> {
    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    if let Some(current_sid) = keep_session_id {
        sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2")
            .bind(user_id)
            .bind(current_sid)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        "UPDATE password_reset_tokens
         SET used_at = NOW()
         WHERE user_id = $1 AND used_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

#[derive(FromRow)]
struct SessionRow {
    id: String,
    user_agent: Option<String>,
    ip_address: Option<String>,
    created_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

pub async fn list_user_sessions(
    pool: &PgPool,
    user_id: i64,
    current_session_id: &str,
) -> Result<Vec<AccountSessionInfo>> {
    let rows: Vec<SessionRow> = sqlx::query_as(
        "SELECT id, user_agent, ip_address, created_at, last_seen_at, expires_at
         FROM sessions
         WHERE user_id = $1 AND expires_at > NOW()
         ORDER BY last_seen_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| AccountSessionInfo {
            is_current: r.id == current_session_id,
            id: r.id,
            user_agent: r.user_agent,
            ip_address: r.ip_address,
            created_at: r.created_at.to_rfc3339(),
            last_seen_at: r.last_seen_at.to_rfc3339(),
            expires_at: r.expires_at.to_rfc3339(),
        })
        .collect())
}

pub async fn revoke_user_session(pool: &PgPool, user_id: i64, session_id: &str) -> Result<bool> {
    let res = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id = $2")
        .bind(user_id)
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn revoke_other_user_sessions(
    pool: &PgPool,
    user_id: i64,
    current_session_id: &str,
) -> Result<u64> {
    let res = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2")
        .bind(user_id)
        .bind(current_session_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

// ---------------------------------------------------------------------------
// v0.2 Study Analytics & Retention Intelligence
// ---------------------------------------------------------------------------

pub fn review_intensity_bucket(count: i32) -> u8 {
    match count {
        i32::MIN..=0 => 0,
        1..=4 => 1,
        5..=14 => 2,
        15..=29 => 3,
        _ => 4,
    }
}

pub fn compute_longest_streak(sorted_unique_dates: &[NaiveDate]) -> i32 {
    if sorted_unique_dates.is_empty() {
        return 0;
    }
    let mut best = 1;
    let mut cur = 1;
    for pair in sorted_unique_dates.windows(2) {
        if pair[1] == pair[0] + Duration::days(1) {
            cur += 1;
            if cur > best {
                best = cur;
            }
        } else if pair[1] > pair[0] {
            cur = 1;
        }
    }
    best
}

pub async fn compute_study_analytics(
    pool: &PgPool,
    user_id: i64,
    days: i32,
) -> Result<StudyAnalyticsResponse> {
    compute_study_analytics_at(pool, user_id, days, Utc::now()).await
}

/// [`compute_study_analytics`] as of a given instant.
pub async fn compute_study_analytics_at(
    pool: &PgPool,
    user_id: i64,
    days: i32,
    now: DateTime<Utc>,
) -> Result<StudyAnalyticsResponse> {
    let window_days = days.clamp(14, 365);
    let timezone = load_user_prefs(pool, user_id).await?.timezone;
    let today = local_date(pool, now, &timezone).await?;
    let start_date = today - Duration::days((window_days - 1) as i64);

    // 1. Daily heatmap aggregation within window
    let daily_rows: Vec<(NaiveDate, i64, i64)> = sqlx::query_as(
        "SELECT (reviewed_at AT TIME ZONE $3)::date AS day,
                COUNT(*) AS total,
                COALESCE(SUM(CASE WHEN correct THEN 1 ELSE 0 END), 0) AS correct
         FROM review_logs
         WHERE user_id = $1
           AND reviewed_at >= ($2::date::timestamp AT TIME ZONE $3)
           AND mode <> 'retry'
         GROUP BY day
         ORDER BY day ASC",
    )
    .bind(user_id)
    .bind(start_date)
    .bind(&timezone)
    .fetch_all(pool)
    .await?;

    let mut daily_map: HashMap<NaiveDate, (i32, i32)> = HashMap::new();
    for (day, total, correct) in daily_rows {
        daily_map.insert(day, (total as i32, correct as i32));
    }

    let mut heatmap = Vec::with_capacity(window_days as usize);
    let mut active_days_in_window = 0i32;
    for offset in 0..window_days {
        let d = start_date + Duration::days(offset as i64);
        let (total, correct) = daily_map.get(&d).copied().unwrap_or((0, 0));
        if total > 0 {
            active_days_in_window += 1;
        }
        let accuracy_pct = if total > 0 {
            ((correct as f64 / total as f64) * 100.0).round() as u8
        } else {
            0
        };
        heatmap.push(DailyActivityPoint {
            date: d.format("%Y-%m-%d").to_string(),
            total_reviews: total,
            correct_reviews: correct,
            accuracy_pct,
            intensity: review_intensity_bucket(total),
        });
    }

    // 2. All-time totals + longest streak
    let (all_time_total, all_time_correct): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN correct THEN 1 ELSE 0 END), 0)
         FROM review_logs
         WHERE user_id = $1 AND mode <> 'retry'",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let overall_accuracy_pct = if all_time_total > 0 {
        ((all_time_correct as f64 / all_time_total as f64) * 100.0).round() as u8
    } else {
        100
    };

    let all_dates: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT (reviewed_at AT TIME ZONE $2)::date AS day
         FROM review_logs
         WHERE user_id = $1 AND mode <> 'retry'
         ORDER BY day ASC",
    )
    .bind(user_id)
    .bind(&timezone)
    .fetch_all(pool)
    .await?;
    let longest_streak_days = compute_longest_streak(&all_dates);

    // 3. Accuracy by JLPT level
    let jlpt_rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT g.jlpt_level,
                COUNT(r.id) AS total,
                COALESCE(SUM(CASE WHEN r.correct THEN 1 ELSE 0 END), 0) AS correct
         FROM review_logs r
         JOIN grammar_points g ON g.id = r.grammar_id
         WHERE r.user_id = $1 AND r.mode <> 'retry'
         GROUP BY g.jlpt_level",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut jlpt_map: HashMap<String, (i32, i32)> = HashMap::new();
    for (lvl, total, correct) in jlpt_rows {
        jlpt_map.insert(lvl, (total as i32, correct as i32));
    }

    let mut accuracy_by_jlpt = Vec::with_capacity(5);
    for lvl in ["N5", "N4", "N3", "N2", "N1"] {
        let (reviews, correct) = jlpt_map.get(lvl).copied().unwrap_or((0, 0));
        let accuracy_pct = if reviews > 0 {
            ((correct as f64 / reviews as f64) * 100.0).round() as u8
        } else {
            0
        };
        accuracy_by_jlpt.push(JlptAccuracyRow {
            jlpt_level: lvl.to_string(),
            reviews,
            correct,
            accuracy_pct,
        });
    }

    // 4. Top Leeches (frequently missed grammar items)
    #[derive(FromRow)]
    struct LeechRow {
        grammar_id: i64,
        slug: String,
        title: String,
        meaning: String,
        jlpt_level: String,
        incorrect_count: i32,
        correct_count: i32,
        ghost_level: i32,
    }

    let leech_sql = format!(
        "SELECT g.id AS grammar_id, g.slug, g.title, g.meaning, g.jlpt_level,
                p.incorrect_count, p.correct_count, p.ghost_level
         FROM user_progress p
         JOIN grammar_points g ON g.id = p.grammar_id
         WHERE p.user_id = $1
           AND {}
         ORDER BY (p.incorrect_count::double precision / GREATEST(1::BIGINT, p.correct_count::BIGINT + p.incorrect_count::BIGINT)) DESC,
                  p.incorrect_count DESC,
                  p.ghost_level DESC,
                  g.id ASC
         LIMIT $2",
        leech_sql_predicate("p.")
    );
    let leech_rows: Vec<LeechRow> = sqlx::query_as(&leech_sql)
        .bind(user_id)
        .bind(TOP_LEECHES_LIMIT)
        .fetch_all(pool)
        .await?;

    let top_leeches = leech_rows
        .into_iter()
        .map(|r| {
            let total = i64::from(r.correct_count) + i64::from(r.incorrect_count);
            let accuracy_pct = if total > 0 {
                ((r.correct_count as f64 / total as f64) * 100.0).round() as u8
            } else {
                0
            };
            LeechGrammarItem {
                grammar_id: r.grammar_id,
                slug: r.slug,
                title: r.title,
                meaning: r.meaning,
                jlpt_level: r.jlpt_level,
                incorrect_count: r.incorrect_count,
                correct_count: r.correct_count,
                accuracy_pct,
                ghost_level: r.ghost_level,
            }
        })
        .collect();

    Ok(StudyAnalyticsResponse {
        days: window_days,
        total_reviews_all_time: all_time_total as i32,
        overall_accuracy_pct,
        longest_streak_days,
        active_days_in_window,
        heatmap,
        accuracy_by_jlpt,
        top_leeches,
    })
}

// ---------------------------------------------------------------------------
// v0.2 Reading Lab Personal Vocabulary Deck & Anki TSV Export
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct VocabBookmarkRow {
    id: i64,
    surface: String,
    lemma: String,
    reading: String,
    pos: String,
    glosses_json: serde_json::Value,
    jlpt: Option<String>,
    wk_level: Option<i32>,
    context_sentence: String,
    created_at: DateTime<Utc>,
}

impl From<VocabBookmarkRow> for VocabBookmark {
    fn from(r: VocabBookmarkRow) -> Self {
        let glosses: Vec<String> = serde_json::from_value(r.glosses_json).unwrap_or_default();
        Self {
            id: r.id,
            surface: r.surface,
            lemma: r.lemma,
            reading: r.reading,
            pos: r.pos,
            glosses,
            jlpt: r.jlpt,
            wk_level: r.wk_level,
            context_sentence: r.context_sentence,
            created_at: r.created_at.to_rfc3339(),
        }
    }
}

pub async fn list_vocab_bookmarks(pool: &PgPool, user_id: i64) -> Result<Vec<VocabBookmark>> {
    let rows: Vec<VocabBookmarkRow> = sqlx::query_as(
        "SELECT id, surface, lemma, reading, pos, glosses_json, jlpt, wk_level, context_sentence, created_at
         FROM user_vocab_bookmarks
         WHERE user_id = $1
         ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(VocabBookmark::from).collect())
}

pub async fn upsert_vocab_bookmark(
    pool: &PgPool,
    user_id: i64,
    req: &SaveVocabBookmarkRequest,
) -> Result<VocabBookmark> {
    let surface = req.surface.trim();
    let lemma = if req.lemma.trim().is_empty() {
        surface
    } else {
        req.lemma.trim()
    };
    if surface.is_empty() || lemma.is_empty() {
        anyhow::bail!("Vocabulary word surface and lemma cannot be empty");
    }

    let glosses_json = serde_json::to_value(&req.glosses)?;
    let context: String = req
        .context_sentence
        .as_deref()
        .unwrap_or("")
        .trim()
        .chars()
        .take(300)
        .collect();

    let row: VocabBookmarkRow = sqlx::query_as(
        "INSERT INTO user_vocab_bookmarks
            (user_id, surface, lemma, reading, pos, glosses_json, jlpt, wk_level, context_sentence)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (user_id, lemma) DO UPDATE SET
            surface = EXCLUDED.surface,
            reading = EXCLUDED.reading,
            pos = EXCLUDED.pos,
            glosses_json = EXCLUDED.glosses_json,
            jlpt = COALESCE(EXCLUDED.jlpt, user_vocab_bookmarks.jlpt),
            wk_level = COALESCE(EXCLUDED.wk_level, user_vocab_bookmarks.wk_level),
            context_sentence = CASE
                WHEN EXCLUDED.context_sentence <> '' THEN EXCLUDED.context_sentence
                ELSE user_vocab_bookmarks.context_sentence
            END,
            created_at = NOW()
         RETURNING id, surface, lemma, reading, pos, glosses_json, jlpt, wk_level, context_sentence, created_at",
    )
    .bind(user_id)
    .bind(surface)
    .bind(lemma)
    .bind(req.reading.trim())
    .bind(req.pos.trim())
    .bind(glosses_json)
    .bind(req.jlpt.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(req.wk_level)
    .bind(&context)
    .fetch_one(pool)
    .await?;

    Ok(VocabBookmark::from(row))
}

pub async fn delete_vocab_bookmark(pool: &PgPool, user_id: i64, bookmark_id: i64) -> Result<bool> {
    let res = sqlx::query("DELETE FROM user_vocab_bookmarks WHERE user_id = $1 AND id = $2")
        .bind(user_id)
        .bind(bookmark_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

fn sanitize_tsv_cell(raw: &str) -> String {
    raw.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

/// Formats saved Reading Lab vocabulary bookmarks as an Anki-ready UTF-8 TSV deck.
pub fn vocab_bookmarks_to_anki_tsv(items: &[VocabBookmark]) -> String {
    let mut out = String::from(
        "#separator:tab\n#html:false\n#columns:Word\tReading\tMeaning\tPOS\tJLPT\tWaniKani\tContext\n",
    );
    for item in items {
        let word = sanitize_tsv_cell(&item.lemma);
        let reading = sanitize_tsv_cell(&item.reading);
        let meaning = sanitize_tsv_cell(&item.glosses.join("; "));
        let pos = sanitize_tsv_cell(&item.pos);
        let jlpt = item
            .jlpt
            .as_deref()
            .map(sanitize_tsv_cell)
            .unwrap_or_default();
        let wk = item
            .wk_level
            .map(|l| format!("WK Lv.{}", l))
            .unwrap_or_default();
        let ctx = sanitize_tsv_cell(&item.context_sentence);
        out.push_str(&format!(
            "{word}\t{reading}\t{meaning}\t{pos}\t{jlpt}\t{wk}\t{ctx}\n"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_database_url_handles_at_colon_and_query_password() {
        // Basic password redaction
        assert_eq!(
            sanitize_database_url("postgres://ardfard:s3cr3t@127.0.0.1:5432/bunamateur_dev"),
            "postgres://ardfard@127.0.0.1:5432/bunamateur_dev"
        );
        // Password containing '@' and ':'
        assert_eq!(
            sanitize_database_url("postgres://alice:p@ss:w@rd!@db.internal:5432/prod"),
            "postgres://alice@db.internal:5432/prod"
        );
        // Query-string password redaction (case-insensitive)
        assert_eq!(
            sanitize_database_url(
                "postgres://alice@db.internal:5432/prod?sslmode=require&password=topsecret&connect_timeout=5"
            ),
            "postgres://alice@db.internal:5432/prod?sslmode=require&password=[REDACTED]&connect_timeout=5"
        );
        assert_eq!(
            sanitize_database_url(
                "postgres://alice:p@ss@db.internal:5432/prod?PASSWORD=supersecret&application_name=foo@bar"
            ),
            "postgres://alice@db.internal:5432/prod?PASSWORD=[REDACTED]&application_name=foo@bar"
        );
        // Query string directly after host (no database path)
        assert_eq!(
            sanitize_database_url("postgres://alice@127.0.0.1:5432?password=hidden"),
            "postgres://alice@127.0.0.1:5432?password=[REDACTED]"
        );
        // URL without password or without userinfo
        assert_eq!(
            sanitize_database_url("postgres://ardfard@127.0.0.1:5432/bunamateur_dev"),
            "postgres://ardfard@127.0.0.1:5432/bunamateur_dev"
        );
        assert_eq!(
            sanitize_database_url("postgres://127.0.0.1:5432/bunamateur_dev?sslmode=disable"),
            "postgres://127.0.0.1:5432/bunamateur_dev?sslmode=disable"
        );
        // sslpassword query parameter (case-insensitive)
        assert_eq!(
            sanitize_database_url(
                "postgres://alice@db.internal:5432/prod?sslmode=verify-full&sslpassword=keysecret&SSLPassword=other"
            ),
            "postgres://alice@db.internal:5432/prod?sslmode=verify-full&sslpassword=[REDACTED]&SSLPassword=[REDACTED]"
        );
        // libpq key=value DSN with unquoted and single-quoted password / sslpassword
        assert_eq!(
            sanitize_database_url(
                "host=127.0.0.1 port=5432 user=alice password=s3cr3t dbname=prod sslpassword=keypass"
            ),
            "host=127.0.0.1 port=5432 user=alice password=[REDACTED] dbname=prod sslpassword=[REDACTED]"
        );
        assert_eq!(
            sanitize_database_url(
                "host=db.internal user=alice password='my \\'quoted\\' secret pass' dbname=prod SSLPASSWORD='ssl secret'"
            ),
            "host=db.internal user=alice password=[REDACTED] dbname=prod SSLPASSWORD=[REDACTED]"
        );
        assert_eq!(
            sanitize_database_url("host=127.0.0.1 user=alice dbname=prod"),
            "host=127.0.0.1 user=alice dbname=prod"
        );
    }

    #[test]
    fn csv_export_and_rfc4180_parser_round_trip_multiline_quotes_and_commas() {
        let payload = ProgressExportPayload {
            exported_at: "2026-12-01T00:00:00Z".to_string(),
            version: CONTENT_SCHEMA_VERSION,
            settings: SrsSettings {
                vacation_mode: false,
                vacation_started_at: None,
                ghost_intensity: "standard".to_string(),
                daily_goal: 20,
                preferred_study_path: "JLPT Core".to_string(),
                timezone: "UTC".to_string(),
                timezone_set: false,
            },
            items: vec![
                ProgressExportRow {
                    slug: "te-iru".to_string(),
                    title: "〜ている".to_string(),
                    jlpt_level: "N5".to_string(),
                    srs_stage: 4,
                    ghost_level: 1,
                    correct_count: 10,
                    incorrect_count: 2,
                    streak: 3,
                    next_review_at: Some("2026-12-02T12:00:00Z".to_string()),
                    ghost_due_at: Some("2026-12-01T16:00:00Z".to_string()),
                    user_notes: "Line 1: ongoing action, state\nLine 2: remember \"て-form\" + いる\nLine 3: 食べて, 飲んで".to_string(),
                },
                ProgressExportRow {
                    slug: "noni".to_string(),
                    title: "〜のに".to_string(),
                    jlpt_level: "N4".to_string(),
                    srs_stage: 12,
                    ghost_level: 0,
                    correct_count: 25,
                    incorrect_count: 0,
                    streak: 12,
                    next_review_at: None,
                    ghost_due_at: None,
                    user_notes: "Simple note".to_string(),
                },
            ],
        };

        let csv = progress_export_to_csv(&payload);
        let records = parse_csv_records(&csv).expect("exported CSV should parse cleanly");
        assert_eq!(records.len(), 3, "header + 2 data rows");
        assert_eq!(records[0][0], "slug");
        assert_eq!(records[0][10], "user_notes");

        assert_eq!(records[1][0], "te-iru");
        assert_eq!(records[1][3], "4");
        assert_eq!(records[1][10], payload.items[0].user_notes);

        assert_eq!(records[2][0], "noni");
        assert_eq!(records[2][3], "12");
        assert_eq!(records[2][10], "Simple note");

        // Also verify CRLF line endings + UTF-8 BOM + quoted CRLF normalization
        let crlf_csv = format!("\u{feff}{}", csv.replace('\n', "\r\n"));
        let crlf_records = parse_csv_records(&crlf_csv).expect("CRLF + BOM CSV should parse");
        assert_eq!(crlf_records.len(), 3);
        assert_eq!(crlf_records[1][0], "te-iru");
        assert_eq!(crlf_records[1][10], payload.items[0].user_notes);
        assert_eq!(crlf_records[2][0], "noni");

        // Unclosed quote returns an error
        assert!(parse_csv_records("slug,user_notes\nte-iru,\"unclosed\n").is_err());
    }

    #[test]
    fn checksum_changes_when_curriculum_json_changes() {
        let base = crate::curriculum::curriculum_json();
        let (a, _, _) = compute_curriculum_checksum_with(base);
        let (b, _, _) = compute_curriculum_checksum_with(base);
        assert_eq!(a, b, "checksum must be deterministic");
        let modified = format!("{base} ");
        let (c, _, _) = compute_curriculum_checksum_with(&modified);
        assert_ne!(a, c, "curriculum.json changes must change the checksum");
        assert_eq!(compute_curriculum_checksum().0, a);
    }

    #[test]
    fn is_leech_progress_handles_thresholds_and_exact_boundary() {
        let cases = [
            (0, 0, false),
            (0, 1, false),
            (1, 1, false),
            (0, 2, false),
            (1, 2, true),
            (2, 2, true),
            (3, 2, true),
            (4, 2, false),
            (13, 7, true),  // exact 35% boundary: 7/20
            (14, 7, false), // 33.3%: 7/21
            (10, 2, false), // 16.7%: 2/12
            (-1, 2, false),
            (i32::MAX, 2, false),
            (i32::MAX, i32::MAX, true),
        ];
        for (correct, incorrect, expected) in cases {
            assert_eq!(
                is_leech_progress(correct, incorrect),
                expected,
                "is_leech_progress({correct}, {incorrect}) should be {expected}"
            );
        }
    }

    #[test]
    fn infer_placement_from_passed_rules() {
        let mk = |id: i64, lvl: &str| PlacementQuestion {
            grammar_id: id,
            slug: format!("g-{id}"),
            title: String::new(),
            meaning: String::new(),
            jlpt_level: lvl.to_string(),
            study_path: "JLPT Core".to_string(),
            sample_jp: String::new(),
            sample_en: String::new(),
            sentence_id: id * 10,
            jp_before: String::new(),
            jp_after: String::new(),
            hint: String::new(),
        };
        let curated = vec![
            mk(1, "N5"),
            mk(2, "N5"),
            mk(3, "N5"),
            mk(4, "N4"),
            mk(5, "N4"),
            mk(6, "N4"),
            mk(7, "N3"),
            mk(8, "N3"),
            mk(9, "N3"),
            mk(10, "N2"),
            mk(11, "N2"),
            mk(12, "N1"),
        ];
        let set = |ids: &[i64]| ids.iter().copied().collect::<HashSet<i64>>();

        assert_eq!(infer_placement_from_passed(&curated, &set(&[]), &[]), "N5");
        assert_eq!(infer_placement_from_passed(&curated, &set(&[1]), &[]), "N5");
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[1, 2, 3]), &[]),
            "N4"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[1, 2, 3, 4, 5]), &[]),
            "N4"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[4, 5, 6]), &[]),
            "N3"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[7]), &[]),
            "N3"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[7, 8, 9]), &[]),
            "N2"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[10, 11]), &[]),
            "N1"
        );
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[12]), &[]),
            "N1"
        );
        // Failed N3 (not in passed_ids) with partial N4 passed -> stays N4
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[4, 5]), &[]),
            "N4"
        );
        // Non-curated N3 item passed via extra_passed_levels
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[999]), &["N3".to_string()]),
            "N3"
        );
        // Unknown-only passed id with empty extra levels falls back to N5
        assert_eq!(
            infer_placement_from_passed(&curated, &set(&[999]), &[]),
            "N5"
        );
    }
}
