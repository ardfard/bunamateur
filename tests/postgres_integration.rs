use axum::http::{StatusCode, header};
use bunamateur::{
    crypto::TokenCipher,
    db::{
        AppState, TIMEZONE_ALIASES, TOP_LEECHES_LIMIT, build_review_queue, compute_dashboard,
        compute_dashboard_at, compute_study_analytics, compute_study_analytics_at,
        detect_grammar_in_text, get_grammar_detail, get_wanikani_credentials, list_conjugations,
        list_grammar_summaries, list_reading_passages, load_wanikani_status,
        load_wanikani_sync_cursor, reading_passage_cache_hits, reset_stale_wk_running_jobs,
        resolve_timezone, run_migrations, sanitize_database_url, save_wanikani_sync, seed_content,
        update_grammar_notes,
    },
    models::WaniKaniKanjiLevelGroup,
    routes,
    security::{RateLimitConfig, RateLimitRule, SecurityConfig, build_cors_layer},
    seed_data::{SEED_CONJUGATIONS, SEED_PASSAGES},
    seed_data_extra::{CONTENT_SCHEMA_VERSION, all_seed_grammar, sentences_for_grammar},
    wanikani::WaniKaniSyncResult,
};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;

const DEFAULT_TEST_DATABASE_URL: &str = "postgres://ardfard@127.0.0.1:5432/bunamateur_test";
const TEST_ENCRYPTION_KEY: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn test_database_url() -> String {
    std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| DEFAULT_TEST_DATABASE_URL.to_string())
}

/// Every test in this binary drops and recreates the shared test schema, so DB-backed tests must
/// hold this lock for their whole run (cargo runs tests within a binary in parallel).
static DB_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn reset_and_connect_test_db() -> PgPool {
    let url = test_database_url();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("Failed to connect to bunamateur_test PostgreSQL database");

    sqlx::query("DROP SCHEMA IF EXISTS public CASCADE")
        .execute(&pool)
        .await
        .expect("Failed to drop test schema");
    sqlx::query("CREATE SCHEMA public")
        .execute(&pool)
        .await
        .expect("Failed to recreate test schema");

    pool
}

fn build_test_app(state: AppState) -> axum::Router {
    let cors = build_cors_layer(&state.security).expect("valid test CORS config");
    let api = routes::api_router(&state);
    let ops = routes::ops_router();
    let metrics = state.metrics.clone();
    axum::Router::new()
        .merge(ops)
        .nest("/api", api)
        .layer(axum::middleware::from_fn(move |req, next| {
            bunamateur::observability::metrics_middleware(metrics.clone(), req, next)
        }))
        .layer(cors)
        .with_state(state)
}

#[test]
fn test_sanitize_database_url_redacts_password() {
    assert_eq!(
        sanitize_database_url("postgres://ardfard:s3cr3t@127.0.0.1:5432/bunamateur_dev"),
        "postgres://ardfard@127.0.0.1:5432/bunamateur_dev"
    );
    assert_eq!(
        sanitize_database_url("postgres://ardfard@127.0.0.1:5432/bunamateur_dev"),
        "postgres://ardfard@127.0.0.1:5432/bunamateur_dev"
    );
}

#[tokio::test]
async fn test_multi_user_auth_csrf_encryption_cors_limits_and_isolation() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;

    // 1. Run embedded migrations and idempotent curriculum seeding
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool)
        .await
        .expect("initial seed should succeed");

    let expected_grammar = all_seed_grammar();
    let expected_sentences: usize = expected_grammar
        .iter()
        .map(|g| sentences_for_grammar(g).len())
        .sum();
    let grammar_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM grammar_points")
        .fetch_one(&pool)
        .await
        .unwrap();
    let sentence_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM grammar_sentences")
        .fetch_one(&pool)
        .await
        .unwrap();
    let passage_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reading_passages")
        .fetch_one(&pool)
        .await
        .unwrap();
    let conj_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conjugation_items")
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(grammar_count as usize, expected_grammar.len());
    assert!(
        grammar_count >= 50,
        "expanded curriculum must have 50+ grammar points"
    );
    assert_eq!(sentence_count as usize, expected_sentences);
    assert!(
        sentence_count >= 300,
        "expanded curriculum must have 6+ sentences per point"
    );
    assert_eq!(passage_count as usize, SEED_PASSAGES.len());
    assert_eq!(conj_count as usize, SEED_CONJUGATIONS.len());

    // Curriculum units + placement contract (171 placed existing, 6 sketch unplaced).
    let units_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(units_count, 25);
    let placed_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM grammar_points WHERE unit_id IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(placed_count, 215);
    let unplaced_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM grammar_points WHERE unit_id IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unplaced_count, 6);

    // Re-seed must clear stale placement when a point moves to sketch / unplaced.
    let sketch_slug: String = sqlx::query_scalar(
        "SELECT slug FROM grammar_points WHERE unit_id IS NULL ORDER BY slug LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let placed_unit_id: String = sqlx::query_scalar(
        "SELECT unit_id FROM grammar_points WHERE unit_id IS NOT NULL ORDER BY sort_order LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE grammar_points
         SET unit_id = $1, sort_order = 9999, prerequisites = ARRAY['stale'], kind = 'contrast'
         WHERE slug = $2",
    )
    .bind(&placed_unit_id)
    .bind(&sketch_slug)
    .execute(&pool)
    .await
    .unwrap();
    seed_content(&pool)
        .await
        .expect("re-seed should clear stale sketch placement");
    let cleared: (Option<String>, Option<i32>, Vec<String>, String) = sqlx::query_as(
        "SELECT unit_id, sort_order, prerequisites, kind FROM grammar_points WHERE slug = $1",
    )
    .bind(&sketch_slug)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        cleared.0, None,
        "re-seed must clear unit_id for sketch slug"
    );
    assert_eq!(
        cleared.1, None,
        "re-seed must clear sort_order for sketch slug"
    );
    assert!(
        cleared.2.is_empty(),
        "re-seed must clear prerequisites for sketch slug"
    );
    assert_eq!(cleared.3, "point");

    // Rich lessons seeded for sample + N5 batch-1/2 slugs; others remain NULL (short-field fallback).
    let lesson_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM grammar_points WHERE lesson IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(lesson_count, 215);
    let te_iru_gist: Option<String> =
        sqlx::query_scalar("SELECT lesson->>'gist' FROM grammar_points WHERE slug = 'te-iru'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        te_iru_gist.as_deref().unwrap_or("").contains("て-form"),
        "te-iru lesson gist should be seeded: {te_iru_gist:?}"
    );
    let koto_mistakes: Option<i32> = sqlx::query_scalar(
        "SELECT jsonb_array_length(lesson->'mistakes') FROM grammar_points WHERE slug = 'koto-ni-suru'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        koto_mistakes.unwrap_or(0) >= 2,
        "koto-ni-suru lesson should include common mistakes"
    );

    // Points without a lesson file stay on the short-field fallback.
    let null_lesson: Option<bool> =
        sqlx::query_scalar("SELECT lesson IS NULL FROM grammar_points WHERE slug = 'zaru-o-enai'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(null_lesson, Some(true));

    // 2. Start HTTP server with strict CORS, body limits, and deterministic rate limits
    let cipher = TokenCipher::from_key_str(TEST_ENCRYPTION_KEY).unwrap();
    let security = SecurityConfig {
        allowed_origins: vec!["https://app.bunamateur.test".to_string()],
        cookie_secure: false, // plain HTTP localhost test server
        session_ttl_days: 7,
        trust_proxy: false,
        rate_limits: RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 6,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 10,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 200,
                window: Duration::from_secs(60),
            },
        },
    };
    let state = AppState::from_pool_with_config(pool.clone(), cipher.clone(), security)
        .await
        .unwrap();
    let app = build_test_app(state);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let base = format!("http://{}/api", addr);
    let anon = reqwest::Client::new();

    // Unauthenticated requests must be rejected with 401
    let unauth_dash = anon
        .get(format!("{}/dashboard", base))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth_dash.status(), StatusCode::UNAUTHORIZED);

    // CORS hardening: allowed origin receives ACAO + ACAC; disallowed origin does not
    let allowed_preflight = anon
        .request(reqwest::Method::OPTIONS, format!("{}/dashboard", base))
        .header(header::ORIGIN, "https://app.bunamateur.test")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .send()
        .await
        .unwrap();
    assert_eq!(
        allowed_preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("https://app.bunamateur.test")
    );
    assert_eq!(
        allowed_preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .and_then(|v| v.to_str().ok()),
        Some("true")
    );

    let blocked_preflight = anon
        .request(reqwest::Method::OPTIONS, format!("{}/dashboard", base))
        .header(header::ORIGIN, "https://evil.example")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .send()
        .await
        .unwrap();
    assert!(
        blocked_preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none(),
        "disallowed origin must not receive Access-Control-Allow-Origin"
    );

    // 3. Register User A & inspect cookie flags
    let client_a = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let reg_a_raw = client_a
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "alice@example.com",
            "username": "alice_jp",
            "password": "super-secret-password-1"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(reg_a_raw.status(), StatusCode::CREATED);
    let set_cookies: Vec<String> = reg_a_raw
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok().map(|s| s.to_string()))
        .collect();
    assert!(
        set_cookies
            .iter()
            .any(|c| c.starts_with("bunamateur_session=")
                && c.contains("HttpOnly")
                && c.contains("SameSite=Lax")),
        "session cookie must set HttpOnly and SameSite=Lax: {:?}",
        set_cookies
    );
    let reg_a: Value = reg_a_raw.json().await.unwrap();
    let user_a_id = reg_a["user"]["id"].as_i64().unwrap();
    let csrf_a = reg_a["csrf_token"].as_str().unwrap().to_string();
    assert_eq!(reg_a["user"]["email_verified"], Value::Bool(false));

    // Duplicate email rejected with 409
    let dup = anon
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "ALICE@example.com",
            "username": "other_name",
            "password": "super-secret-password-2"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Register User B
    let client_b = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let reg_b: Value = client_b
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "bob@example.com",
            "username": "bob_jp",
            "password": "super-secret-password-2"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let user_b_id = reg_b["user"]["id"].as_i64().unwrap();
    let csrf_b = reg_b["csrf_token"].as_str().unwrap().to_string();
    assert_ne!(user_a_id, user_b_id);
    assert_eq!(reg_b["user"]["email_verified"], Value::Bool(false));

    // 4. Verify CSRF protection on mutating endpoints & removal of demo endpoint
    let missing_csrf = client_a
        .put(format!("{}/wanikani/settings", base))
        .json(&json!({
            "smart_furigana": true,
            "highlight_known_kanji": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(missing_csrf.status(), StatusCode::FORBIDDEN);

    let wrong_csrf = client_a
        .put(format!("{}/wanikani/settings", base))
        .header("X-CSRF-Token", "not-the-real-token")
        .json(&json!({
            "smart_furigana": true,
            "highlight_known_kanji": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_csrf.status(), StatusCode::FORBIDDEN);

    let valid_settings = client_a
        .put(format!("{}/wanikani/settings", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "smart_furigana": true,
            "highlight_known_kanji": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(valid_settings.status(), StatusCode::OK);
    let wk_settings_json: Value = valid_settings.json().await.unwrap();
    assert_eq!(wk_settings_json["smart_furigana"], Value::Bool(true));
    assert_eq!(
        wk_settings_json["highlight_known_kanji"],
        Value::Bool(false)
    );

    let removed_demo = client_a
        .post(format!("{}/wanikani/demo", base))
        .header("X-CSRF-Token", &csrf_a)
        .send()
        .await
        .unwrap();
    assert_eq!(removed_demo.status(), StatusCode::NOT_FOUND);

    // 5. Verify WaniKani api_token is encrypted at rest with AES-256-GCM + user_id AAD
    //    and multi-user isolation holds
    let sample_sync = WaniKaniSyncResult {
        username: "alice_wk".to_string(),
        level: 10,
        lessons_available: 4,
        reviews_available: 12,
        subjects: vec![
            (1001, "kanji".to_string(), "日".to_string(), 2, 8),
            (1002, "kanji".to_string(), "本".to_string(), 2, 8),
            (1003, "kanji".to_string(), "語".to_string(), 10, 6),
            (1004, "kanji".to_string(), "学".to_string(), 5, 7),
            (1005, "kanji".to_string(), "生".to_string(), 3, 8),
        ],
        removed_subject_ids: Vec::new(),
        is_incremental: false,
        user_etag: None,
        summary_etag: None,
        assignments_updated_after: None,
        assignments_etag: None,
        subjects_updated_after: None,
        subjects_etag: None,
    };
    let secret_wk_token = "wk-v2-live-secret-token-xyz987";
    let wk_a = save_wanikani_sync(
        &pool,
        &cipher,
        user_a_id,
        Some(secret_wk_token),
        &sample_sync,
    )
    .await
    .unwrap();
    assert!(wk_a.connected);
    assert_eq!(wk_a.kanji_known, 5);
    assert_eq!(wk_a.known_kanji_list, vec!["日", "本", "生", "学", "語"]);
    assert_eq!(
        wk_a.known_kanji_by_level,
        vec![
            WaniKaniKanjiLevelGroup {
                level: 2,
                kanji: vec!["日".to_string(), "本".to_string()],
            },
            WaniKaniKanjiLevelGroup {
                level: 3,
                kanji: vec!["生".to_string()],
            },
            WaniKaniKanjiLevelGroup {
                level: 5,
                kanji: vec!["学".to_string()],
            },
            WaniKaniKanjiLevelGroup {
                level: 10,
                kanji: vec!["語".to_string()],
            },
        ]
    );

    // User B must remain disconnected and have 0 synced kanji (multi-user isolation!)
    let wk_b = load_wanikani_status(&pool, user_b_id).await.unwrap();
    assert!(!wk_b.connected);
    assert_eq!(wk_b.kanji_known, 0);
    assert!(wk_b.known_kanji_by_level.is_empty());

    let raw_stored: String =
        sqlx::query_scalar("SELECT api_token FROM wk_profile WHERE user_id = $1")
            .bind(user_a_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(raw_stored.starts_with("enc:v1:"));
    assert!(
        !raw_stored.contains(secret_wk_token),
        "plaintext WaniKani token must never be stored in DB"
    );

    let decrypted = get_wanikani_credentials(&pool, &cipher, user_a_id)
        .await
        .unwrap();
    assert_eq!(decrypted.as_deref(), Some(secret_wk_token));
    assert!(
        cipher.decrypt_for_user(user_b_id, &raw_stored).is_err(),
        "encrypted token must be bound to owning user_id via AAD"
    );

    // Startup WK recovery resets even freshly started 'running' rows immediately (no 30-min wait)
    sqlx::query(
        "UPDATE wk_profile
         SET sync_status = 'running', sync_started_at = NOW(), sync_message = 'In progress'
         WHERE user_id = $1",
    )
    .bind(user_a_id)
    .execute(&pool)
    .await
    .unwrap();
    let reset_rows = reset_stale_wk_running_jobs(&pool).await.unwrap();
    assert_eq!(
        reset_rows, 1,
        "startup reset must immediately clear running WK sync rows"
    );
    let wk_after_reset = load_wanikani_status(&pool, user_a_id).await.unwrap();
    assert_eq!(wk_after_reset.sync_status, "idle");

    // 6. Verify multi-user progress, notes, review submission & undo isolation
    let first_gid: i64 = sqlx::query_scalar("SELECT id FROM grammar_points WHERE slug = 'te-iru'")
        .fetch_one(&pool)
        .await
        .unwrap();

    // User A updates notes & starts lesson
    client_a
        .put(format!("{}/grammar/{}/notes", base, first_gid))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "notes": "Alice private note" }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    // Gating over HTTP: before its prerequisites reach Guru, te-iru is locked. Start returns 409
    // with the missing prerequisites, the list and detail endpoints report it locked, and the
    // point stays at stage 0.
    let locked_start = client_a
        .post(format!("{}/lessons/start", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "grammar_id": first_gid }))
        .send()
        .await
        .unwrap();
    assert_eq!(locked_start.status(), StatusCode::CONFLICT);
    let locked_body: Value = locked_start.json().await.unwrap();
    assert!(locked_body["error"].is_string());
    let missing = locked_body["missing_prereqs"]
        .as_array()
        .expect("missing_prereqs array");
    assert!(!missing.is_empty());
    assert!(
        missing
            .iter()
            .all(|m| m["slug"].is_string() && m["title"].is_string())
    );
    let locked_detail: Value = client_a
        .get(format!("{}/grammar/{}", base, first_gid))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(locked_detail["locked"], Value::Bool(true));
    assert_eq!(
        locked_detail["missing_prereqs"].as_array().map(|a| a.len()),
        Some(missing.len())
    );
    let locked_list: Value = client_a
        .get(format!("{}/grammar", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let list_items = locked_list
        .as_array()
        .or_else(|| locked_list["items"].as_array())
        .expect("grammar list array");
    let te_iru_summary = list_items
        .iter()
        .find(|g| g["id"].as_i64() == Some(first_gid))
        .expect("te-iru in grammar list");
    assert_eq!(te_iru_summary["locked"], Value::Bool(true));
    let leftover_stage: Option<i32> = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .fetch_optional(&pool)
    .await
    .unwrap();
    // The row may exist (notes were saved above) but the locked start must not advance it.
    assert_eq!(
        leftover_stage.unwrap_or(0),
        0,
        "a locked start must not start the point"
    );

    // A stale "Learn New"/review card for the locked point: a near-miss answer (wrong tense on
    // te-iru sentence[0]) must get the 409 lock response, not a 200 almost_right free retry.
    let locked_sentence_id = get_grammar_detail(&pool, user_a_id, first_gid)
        .await
        .unwrap()
        .expect("te-iru detail")
        .sentences[0]
        .id;
    for mode in ["review", "lesson"] {
        for is_ghost in [false, true] {
            let near_miss_locked = client_a
                .post(format!("{}/reviews/submit", base))
                .header("X-CSRF-Token", &csrf_a)
                .json(&json!({
                    "grammar_id": first_gid,
                    "sentence_id": locked_sentence_id,
                    "user_input": "ていました",
                    "mode": mode,
                    "is_ghost": is_ghost
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(
                near_miss_locked.status(),
                StatusCode::CONFLICT,
                "near-miss on a locked point ({mode}, ghost={is_ghost}) must be 409, not almost_right"
            );
            let body: Value = near_miss_locked.json().await.unwrap();
            assert!(body["almost_right"].is_null());
            assert_eq!(
                body["missing_prereqs"].as_array().map(|a| a.len()),
                Some(missing.len())
            );
        }
    }
    // Cram is not gated: the same near-miss still gets the free almost_right retry.
    let cram_near_miss: Value = client_a
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "sentence_id": locked_sentence_id,
            "user_input": "ていました",
            "mode": "cram",
            "is_ghost": false
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cram_near_miss["almost_right"], Value::Bool(true));
    let stage_after_near_miss: Option<i32> = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(stage_after_near_miss.unwrap_or(0), 0);

    // Gating: te-iru has curriculum prerequisites. Mark them as having reached Guru for user A
    // (sticky max_srs_stage only, so srs_stage / total_learned stay untouched).
    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, srs_stage, max_srs_stage)
         SELECT $1, p.id, 0, 5
         FROM grammar_points g
         JOIN grammar_points p ON p.slug = ANY(g.prerequisites)
         WHERE g.id = $2
         ON CONFLICT (user_id, grammar_id) DO UPDATE SET max_srs_stage = 5",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .execute(&pool)
    .await
    .unwrap();

    client_a
        .post(format!("{}/lessons/start", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "grammar_id": first_gid }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    // Re-running seed_content must preserve User A's notes & progress while keeping curriculum fresh
    sqlx::query("UPDATE grammar_points SET meaning = 'STALE' WHERE id = $1")
        .bind(first_gid)
        .execute(&pool)
        .await
        .unwrap();
    seed_content(&pool).await.unwrap();

    let detail_a = get_grammar_detail(&pool, user_a_id, first_gid)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail_a.meaning, "Ongoing action or resulting state");
    assert_eq!(detail_a.user_notes, "Alice private note");
    assert_eq!(detail_a.srs_stage, 1);

    let detail_b = get_grammar_detail(&pool, user_b_id, first_gid)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail_b.user_notes, "");
    assert_eq!(detail_b.srs_stage, 0);

    // User A submits a wrong review -> spawns ghost; User B cannot undo User A's review log
    let sentence_id = detail_a.sentences[0].id;
    let submit_a: Value = client_a
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "sentence_id": sentence_id,
            "user_input": "まちがい",
            "mode": "review",
            "is_ghost": false
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(submit_a["correct"], Value::Bool(false));
    assert_eq!(submit_a["new_ghost_level"].as_i64(), Some(3));
    let log_a_id = submit_a["review_log_id"].as_i64().unwrap();

    // User B tries to undo using User A's review_log_id -> rejected with 404 & must NOT delete User A's log
    let cross_user_undo = client_b
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": 0,
            "previous_ghost_level": 0,
            "review_log_id": log_a_id
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(cross_user_undo.status(), StatusCode::NOT_FOUND);

    let log_still_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM review_logs WHERE id = $1 AND user_id = $2")
            .bind(log_a_id)
            .bind(user_a_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        log_still_exists, 1,
        "User B must not delete User A's review log"
    );

    // Undo without a review_log_id is rejected and changes nothing.
    let no_log_undo = client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": 12,
            "previous_ghost_level": 0
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(no_log_undo.status(), StatusCode::BAD_REQUEST);

    // User A undoes own review -> log deleted & stage/counters restored from the server-side log.
    // The client-sent stage (12) is forged and must be ignored.
    assert_eq!(submit_a["previous_srs_stage"].as_i64(), Some(1));
    client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": 12,
            "previous_ghost_level": submit_a["previous_ghost_level"],
            "review_log_id": log_a_id
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let after_undo_a = get_grammar_detail(&pool, user_a_id, first_gid)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_undo_a.srs_stage, 1);
    assert_eq!(after_undo_a.ghost_level, 0);
    assert_eq!(after_undo_a.incorrect_count, 0);

    // Repeating undo on an already-deleted review_log_id returns 404
    let repeat_undo = client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": 1,
            "previous_ghost_level": 0,
            "review_log_id": log_a_id
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(repeat_undo.status(), StatusCode::NOT_FOUND);

    // Undo on an unknown grammar_id returns 404 (no matching review log)
    let unknown_grammar_undo = client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": 999_999_999_i64,
            "previous_srs_stage": 1,
            "previous_ghost_level": 0,
            "review_log_id": log_a_id
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown_grammar_undo.status(), StatusCode::NOT_FOUND);

    // Ghost review undo preserves streak, srs_stage, and next_review_at while reversing ghost & counts
    sqlx::query(
        "UPDATE user_progress
         SET streak = 2, ghost_level = 2, ghost_due_at = NOW() - INTERVAL '1 minute'
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .execute(&pool)
    .await
    .unwrap();
    let before_ghost = get_grammar_detail(&pool, user_a_id, first_gid)
        .await
        .unwrap()
        .unwrap();
    let ghost_submit: Value = client_a
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "sentence_id": sentence_id,
            "user_input": detail_a.sentences[0].answer,
            "mode": "review",
            "is_ghost": true
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ghost_submit["correct"], Value::Bool(true));
    assert_eq!(ghost_submit["new_ghost_level"].as_i64(), Some(1));
    let ghost_log_id = ghost_submit["review_log_id"].as_i64().unwrap();

    client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": 9,
            "previous_ghost_level": 2,
            "review_log_id": ghost_log_id
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let after_ghost_undo = get_grammar_detail(&pool, user_a_id, first_gid)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        after_ghost_undo.srs_stage, before_ghost.srs_stage,
        "ghost undo must preserve srs_stage"
    );
    assert_eq!(
        after_ghost_undo.next_review_at, before_ghost.next_review_at,
        "ghost undo must preserve next_review_at"
    );
    assert_eq!(
        after_ghost_undo.streak, 2,
        "ghost undo must preserve streak"
    );
    assert_eq!(
        after_ghost_undo.ghost_level, 2,
        "ghost undo must restore previous ghost_level"
    );
    assert_eq!(
        after_ghost_undo.correct_count, before_ghost.correct_count,
        "ghost undo must decrement correct_count"
    );

    // A ghost that isn't due yet can be answered early in a ghost session. It was never in the due
    // count, so clearing it must not lower the count; undo makes it due, which raises it by one.
    sqlx::query(
        "UPDATE user_progress SET ghost_due_at = NOW() + INTERVAL '1 day'
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .execute(&pool)
    .await
    .unwrap();
    let due_before = compute_dashboard(&pool, user_a_id)
        .await
        .unwrap()
        .reviews_due;
    let early_ghost: Value = client_a
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "sentence_id": sentence_id,
            "user_input": detail_a.sentences[0].answer,
            "mode": "review",
            "is_ghost": true
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(early_ghost["reviews_due"], json!(due_before));
    let early_undo: Value = client_a
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "previous_srs_stage": early_ghost["previous_srs_stage"],
            "previous_ghost_level": early_ghost["previous_ghost_level"],
            "review_log_id": early_ghost["review_log_id"]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(early_undo["reviews_due"], json!(due_before + 1));
    assert_eq!(
        compute_dashboard(&pool, user_a_id)
            .await
            .unwrap()
            .reviews_due,
        due_before + 1
    );

    // Reset temporary ghost/streak test state back to clean baseline for subsequent checks
    sqlx::query(
        "UPDATE user_progress
         SET streak = 0, ghost_level = 0, ghost_due_at = NULL
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_a_id)
    .bind(first_gid)
    .execute(&pool)
    .await
    .unwrap();

    // 7. Exercise direct DB queries scoped per user
    let dash_a = compute_dashboard(&pool, user_a_id).await.unwrap();
    let dash_b = compute_dashboard(&pool, user_b_id).await.unwrap();
    assert_eq!(dash_a.total_learned, 1);
    assert_eq!(dash_b.total_learned, 0);
    // Gating: fresh user sees only unlocked new points; locked ones are counted separately.
    assert_eq!(
        (dash_b.lessons_available + dash_b.locked_lessons) as usize,
        expected_grammar.len()
    );
    assert!(dash_b.lessons_available > 0);
    assert!(!dash_b.onboarding.completed);

    let n4_grammar = list_grammar_summaries(&pool, user_a_id, Some("N4"), None, None, None)
        .await
        .unwrap();
    assert!(!n4_grammar.is_empty());
    assert!(
        n4_grammar
            .iter()
            .any(|g| g.unit_id.is_some() && g.unit_title.is_some() && g.sort_order.is_some()),
        "at least one N4 grammar summary should expose unit placement fields"
    );

    // 7b. Verify content version, zero-state onboarding, contextual nuance grading,
    //     Vacation Mode, Ghost Intensity, and JSON/CSV progress export + import
    let content_ver: Value = client_a
        .get(format!("{}/content/version", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        content_ver["version"].as_i64(),
        Some(CONTENT_SCHEMA_VERSION as i64)
    );
    assert_eq!(
        content_ver["item_count"].as_i64(),
        Some(expected_grammar.len() as i64)
    );

    let placement: Value = client_b
        .get(format!("{}/onboarding/placement", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let placement_items = placement.as_array().unwrap();
    assert_eq!(placement_items.len(), 12);
    let placement_levels: Vec<&str> = placement_items
        .iter()
        .map(|item| item["jlpt_level"].as_str().unwrap())
        .collect();
    for (required_level, expected_count) in [("N5", 3), ("N4", 3), ("N3", 3), ("N2", 2), ("N1", 1)]
    {
        let actual_count = placement_levels
            .iter()
            .filter(|&&lvl| lvl == required_level)
            .count();
        assert_eq!(
            actual_count, expected_count,
            "placement questions must have {expected_count} {required_level} items: {placement_levels:?}"
        );
    }

    let onboarding_done: Value = client_b
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({
            "study_path": "Tobira",
            "placement_jlpt": "N3",
            "daily_goal": 30,
            "known_grammar_ids": [first_gid]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(onboarding_done["completed"], Value::Bool(true));
    assert_eq!(onboarding_done["preferred_study_path"], "Tobira");
    assert_eq!(
        get_grammar_detail(&pool, user_b_id, first_gid)
            .await
            .unwrap()
            .unwrap()
            .srs_stage,
        5
    );

    // Reset onboarding with valid CSRF -> completed becomes false while preserving prefs
    let onboarding_reset_missing_csrf = client_b
        .post(format!("{}/onboarding/reset", base))
        .send()
        .await
        .unwrap();
    assert_eq!(
        onboarding_reset_missing_csrf.status(),
        StatusCode::FORBIDDEN
    );

    let onboarding_reset: Value = client_b
        .post(format!("{}/onboarding/reset", base))
        .header("X-CSRF-Token", &csrf_b)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(onboarding_reset["completed"], Value::Bool(false));
    assert_eq!(onboarding_reset["preferred_study_path"], "Tobira");
    assert_eq!(onboarding_reset["placement_jlpt"], "N3");
    assert_eq!(onboarding_reset["daily_goal"], 30);

    // Re-completing onboarding restores completed: true
    let onboarding_recompleted: Value = client_b
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({
            "study_path": "Tobira",
            "placement_jlpt": "N3",
            "daily_goal": 30,
            "known_grammar_ids": [first_gid]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(onboarding_recompleted["completed"], Value::Bool(true));
    assert_eq!(onboarding_recompleted["preferred_study_path"], "Tobira");

    // Contextual nuance grading: wrong tense on te-iru sentence[0] (present expected, past typed) -> almost_right, no SRS penalty
    let almost_resp: Value = client_a
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({
            "grammar_id": first_gid,
            "sentence_id": sentence_id,
            "user_input": "ていました",
            "mode": "review",
            "is_ghost": false
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(almost_resp["almost_right"], Value::Bool(true));
    assert_eq!(almost_resp["nuance_category"], "tense");
    assert!(almost_resp["review_log_id"].is_null());
    assert_eq!(
        get_grammar_detail(&pool, user_a_id, first_gid)
            .await
            .unwrap()
            .unwrap()
            .ghost_level,
        0,
        "almost_right must not spawn a ghost or penalize SRS"
    );

    // Vacation Mode & Ghost Intensity settings
    let vac_on: Value = client_a
        .put(format!("{}/settings/srs", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "vacation_mode": true, "ghost_intensity": "minimal" }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(vac_on["vacation_mode"], Value::Bool(true));
    assert_eq!(vac_on["ghost_intensity"], "minimal");
    assert!(vac_on["vacation_started_at"].is_string());

    let vac_dash = compute_dashboard(&pool, user_a_id).await.unwrap();
    assert_eq!(vac_dash.reviews_due, 0);

    let vac_off: Value = client_a
        .put(format!("{}/settings/srs", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "vacation_mode": false }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(vac_off["vacation_mode"], Value::Bool(false));
    assert_eq!(vac_off["timezone"], "UTC");
    assert_eq!(vac_off["timezone_set"], Value::Bool(false));

    // Timezone: detection applies once, an explicit choice always wins, unknown zones are rejected
    for (payload, expected) in [
        (
            json!({ "detected_timezone": "Asia/Jakarta" }),
            "Asia/Jakarta",
        ),
        (
            json!({ "detected_timezone": "Europe/Paris" }),
            "Asia/Jakarta",
        ),
        (json!({ "timezone": "UTC" }), "UTC"),
        (json!({ "detected_timezone": "Asia/Jakarta" }), "UTC"),
        (json!({ "daily_goal": 30 }), "UTC"),
    ] {
        let saved: Value = client_a
            .put(format!("{}/settings/srs", base))
            .header("X-CSRF-Token", &csrf_a)
            .json(&payload)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(saved["timezone"], expected, "after {payload}");
        assert_eq!(saved["timezone_set"], Value::Bool(true));
    }
    let bad_tz = client_a
        .put(format!("{}/settings/srs", base))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "timezone": "Mars/Olympus_Mons" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_tz.status(), StatusCode::BAD_REQUEST);

    // Export JSON + CSV from User A and import CSV into User B
    let exported_json = client_a
        .get(format!("{}/export/progress?format=json", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(exported_json.contains("te-iru"));

    let exported_csv = client_a
        .get(format!("{}/export/progress?format=csv", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(exported_csv.contains("slug,title,jlpt_level"));
    assert!(exported_csv.contains("te-iru"));

    let import_res: Value = client_b
        .post(format!("{}/import/progress", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({ "format": "csv", "data": exported_csv }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(import_res["imported"].as_u64().unwrap() >= 1);
    assert_eq!(
        get_grammar_detail(&pool, user_b_id, first_gid)
            .await
            .unwrap()
            .unwrap()
            .user_notes,
        "Alice private note"
    );

    // Multiline CSV user_notes (with quotes & commas) round-trips cleanly via POST /api/import/progress
    let multiline_note = "Line 1: ongoing action, state\nLine 2: \"て-form\" + いる";
    let multiline_csv = "slug,srs_stage,ghost_level,correct_count,incorrect_count,streak,user_notes\n\
        te-iru,1,0,2,0,2,\"Line 1: ongoing action, state\nLine 2: \"\"て-form\"\" + いる\"\n";
    let ml_import: Value = client_b
        .post(format!("{}/import/progress", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({ "format": "csv", "data": multiline_csv }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ml_import["imported"].as_u64(), Some(1));
    assert_eq!(
        get_grammar_detail(&pool, user_b_id, first_gid)
            .await
            .unwrap()
            .unwrap()
            .user_notes,
        multiline_note
    );
    let lesson_q = build_review_queue(&pool, user_b_id, "lesson", None, 20)
        .await
        .unwrap();
    assert!(!lesson_q.is_empty());
    // user_b_id completed onboarding at placement_jlpt = "N3", so build_review_queue orders N3+ lessons first.
    let unlearned_lesson_gid: i64 = sqlx::query_scalar(
        "SELECT g.id
         FROM grammar_points g
         LEFT JOIN user_progress p ON p.grammar_id = g.id AND p.user_id = $1
         WHERE COALESCE(p.srs_stage, 0) = 0 AND g.lesson IS NOT NULL
         ORDER BY
             CASE WHEN (CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END) >= 3 THEN 0 ELSE 1 END,
             CASE g.jlpt_level WHEN 'N5' THEN 1 WHEN 'N4' THEN 2 WHEN 'N3' THEN 3 WHEN 'N2' THEN 4 WHEN 'N1' THEN 5 ELSE 6 END,
             g.sort_order ASC NULLS LAST,
             g.id
         LIMIT 1",
    )
    .bind(user_b_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let lesson_card = lesson_q
        .iter()
        .find(|item| item.grammar_id == unlearned_lesson_gid)
        .expect("Learn New queue must include the first unlearned grammar point with an embedded lesson");
    assert_eq!(lesson_card.srs_stage, 0);
    assert!(
        lesson_card.lesson.is_some(),
        "Learn New queue should include embedded lesson payload"
    );
    assert!(
        !lesson_card.mistakes.is_empty(),
        "Learn New queue card should surface lesson mistakes for post-miss UI"
    );
    let te_detail = get_grammar_detail(&pool, user_b_id, first_gid)
        .await
        .unwrap()
        .expect("te-iru detail");
    assert!(te_detail.lesson.is_some());
    let http_detail: Value = client_b
        .get(format!("{}/grammar/{}", base, first_gid))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(http_detail.get("lesson").is_some());
    assert!(
        http_detail["lesson"]["examples"]
            .as_array()
            .map(|a| a.len() >= 8)
            .unwrap_or(false)
    );
    let passages = list_reading_passages(&pool, user_a_id).await.unwrap();
    assert_eq!(passages.len(), SEED_PASSAGES.len());
    let detected = detect_grammar_in_text(
        &pool,
        user_a_id,
        "雨が降っているのに、彼はピクニックに行った。",
    )
    .await
    .unwrap();
    assert!(detected.iter().any(|d| d.title == "〜のに"));
    let te_conjs = list_conjugations(&pool, Some("te")).await.unwrap();
    assert!(!te_conjs.is_empty());
    update_grammar_notes(&pool, user_b_id, first_gid, "Bob note")
        .await
        .unwrap();
    assert_eq!(
        get_grammar_detail(&pool, user_a_id, first_gid)
            .await
            .unwrap()
            .unwrap()
            .user_notes,
        "Alice private note"
    );

    // 8. Request body limit enforcement (413 Payload Too Large)
    let huge_notes = "あ".repeat(80 * 1024); // > 64 KiB default limit
    let oversized = client_a
        .put(format!("{}/grammar/{}/notes", base, first_gid))
        .header("X-CSRF-Token", &csrf_a)
        .json(&json!({ "notes": huge_notes }))
        .send()
        .await
        .unwrap();
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 9. Logout invalidates session cookie
    client_a
        .post(format!("{}/auth/logout", base))
        .header("X-CSRF-Token", &csrf_a)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let after_logout = client_a
        .get(format!("{}/auth/me", base))
        .send()
        .await
        .unwrap();
    assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);

    // 10. Per-route Auth rate limiting (max_requests = 6; we already made 3 auth calls above)
    let mut got_429 = false;
    for _ in 0..6 {
        let r = anon
            .post(format!("{}/auth/login", base))
            .json(&json!({ "email": "alice@example.com", "password": "wrong-password" }))
            .send()
            .await
            .unwrap();
        if r.status() == StatusCode::TOO_MANY_REQUESTS {
            assert!(r.headers().get(header::RETRY_AFTER).is_some());
            got_429 = true;
            break;
        }
    }
    assert!(
        got_429,
        "auth route must enforce rate limit with 429 Too Many Requests"
    );

    // General tier remains available even after Auth tier is exhausted
    let still_ok = client_b
        .get(format!("{}/auth/me", base))
        .send()
        .await
        .unwrap();
    assert_eq!(still_ok.status(), StatusCode::OK);

    // 11. Google OAuth 2.0 + PKCE S256 login & account linking end-to-end against mock Google server
    use axum::{
        Form, Json, Router,
        routing::{get, post},
    };
    use bunamateur::oauth::GoogleOAuthConfig;
    use std::collections::HashMap;

    let mock_google = Router::new()
        .route(
            "/token",
            post(|Form(params): Form<HashMap<String, String>>| async move {
                assert_eq!(
                    params.get("grant_type").map(String::as_str),
                    Some("authorization_code")
                );
                assert!(
                    params
                        .get("code_verifier")
                        .map(|v| v.len() >= 43)
                        .unwrap_or(false)
                );
                let tok = match params.get("code").map(String::as_str) {
                    Some("code-new-user") => "access-new-user",
                    Some("code-existing-bob") => "access-bob",
                    Some("code-bob-conflict") => "access-bob-conflict",
                    Some("code-unverified-victim") => "access-victim",
                    _ => "access-invalid",
                };
                (StatusCode::OK, Json(json!({ "access_token": tok })))
            }),
        )
        .route(
            "/userinfo",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth == "Bearer access-bob" {
                    return Json(json!({
                        "sub": "google-sub-bob-99",
                        "email": "bob@example.com",
                        "email_verified": true,
                        "name": "Bob Learner",
                        "picture": "https://lh3.googleusercontent.com/bob.png"
                    }));
                }
                if auth == "Bearer access-bob-conflict" {
                    return Json(json!({
                        "sub": "google-sub-bob-other-999",
                        "email": "bob@example.com",
                        "email_verified": true,
                        "name": "Different Google Account",
                        "picture": "https://lh3.googleusercontent.com/other.png"
                    }));
                }
                if auth == "Bearer access-victim" {
                    return Json(json!({
                        "sub": "google-sub-victim-88",
                        "email": "victim@example.com",
                        "email_verified": true,
                        "name": "Real Victim",
                        "picture": "https://lh3.googleusercontent.com/victim.png"
                    }));
                }
                Json(json!({
                    "sub": "google-sub-hanako-77",
                    "email": "hanako@gmail.com",
                    "email_verified": true,
                    "name": "Hanako Yamada",
                    "picture": "https://lh3.googleusercontent.com/hanako.png"
                }))
            }),
        );

    let g_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let g_addr = g_listener.local_addr().unwrap();
    let g_server = tokio::spawn(async move {
        axum::serve(g_listener, mock_google).await.unwrap();
    });

    let oauth_security = SecurityConfig {
        allowed_origins: vec!["https://app.bunamateur.test".to_string()],
        cookie_secure: false,
        session_ttl_days: 7,
        trust_proxy: false,
        rate_limits: RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 30,
                window: Duration::from_secs(60),
            },
            ..RateLimitConfig::default()
        },
    };
    let oauth_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let oauth_addr = oauth_listener.local_addr().unwrap();
    let google_cfg = GoogleOAuthConfig {
        client_id: Some("mock-google-client-id".to_string()),
        client_secret: Some("mock-google-secret".to_string()),
        redirect_uri: format!("http://{}/api/auth/google/callback", oauth_addr),
        auth_url: format!("http://{}/authorize", g_addr),
        token_url: format!("http://{}/token", g_addr),
        userinfo_url: format!("http://{}/userinfo", g_addr),
    };
    let oauth_state = AppState::from_pool_with_config(pool.clone(), cipher.clone(), oauth_security)
        .await
        .unwrap()
        .with_google_oauth(google_cfg);
    let oauth_app = build_test_app(oauth_state);
    let oauth_server = tokio::spawn(async move {
        axum::serve(
            oauth_listener,
            oauth_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let oauth_base = format!("http://{}/api", oauth_addr);
    let no_redirect_client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();

    // Providers endpoint reports google: true
    let providers: Value = no_redirect_client
        .get(format!("{}/auth/providers", oauth_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(providers["google"], Value::Bool(true));

    // Start Google OAuth -> 307 redirect to Google with state + PKCE S256 + state cookie
    let start_resp = no_redirect_client
        .get(format!("{}/auth/google/start", oauth_base))
        .send()
        .await
        .unwrap();
    assert!(start_resp.status().is_redirection());
    let location = start_resp
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(location.contains("code_challenge_method=S256"));
    let parsed_url = reqwest::Url::parse(&location).unwrap();
    let state_param = parsed_url
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.to_string())
        .unwrap();

    // Callback with wrong state is rejected
    let bad_cb = no_redirect_client
        .get(format!(
            "{}/auth/google/callback?code=code-new-user&state=tampered",
            oauth_base
        ))
        .send()
        .await
        .unwrap();
    assert!(bad_cb.status().is_redirection());
    assert_eq!(
        bad_cb
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/?auth_error=invalid_state"
    );

    // Re-start to get fresh state cookie, then complete valid callback for brand-new Google user
    let start_resp2 = no_redirect_client
        .get(format!("{}/auth/google/start", oauth_base))
        .send()
        .await
        .unwrap();
    let loc2 = start_resp2
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap();
    let state_param2 = reqwest::Url::parse(loc2)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.to_string())
        .unwrap();
    assert_ne!(state_param, state_param2);

    let ok_cb = no_redirect_client
        .get(format!(
            "{}/auth/google/callback?code=code-new-user&state={}",
            oauth_base, state_param2
        ))
        .send()
        .await
        .unwrap();
    assert!(ok_cb.status().is_redirection());
    assert_eq!(
        ok_cb
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/"
    );

    // Session cookie issued by Google callback works immediately on /api/auth/me
    let me_google: Value = no_redirect_client
        .get(format!("{}/auth/me", oauth_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(me_google["user"]["email"], "hanako@gmail.com");
    assert_eq!(me_google["user"]["username"], "hanako_yamada");
    assert_eq!(me_google["user"]["email_verified"], Value::Bool(true));
    assert_eq!(
        me_google["user"]["avatar_url"],
        "https://lh3.googleusercontent.com/hanako.png"
    );

    // Account linking: verify Bob's local email first so linking preserves his password & sessions
    sqlx::query("UPDATE users SET email_verified_at = NOW() WHERE id = $1")
        .bind(user_b_id)
        .execute(&pool)
        .await
        .unwrap();

    // Google login with Bob's verified email links to existing User B id!
    let bob_oauth_client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let bob_start = bob_oauth_client
        .get(format!("{}/auth/google/start", oauth_base))
        .send()
        .await
        .unwrap();
    let bob_state = reqwest::Url::parse(
        bob_start
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
    )
    .unwrap()
    .query_pairs()
    .find(|(k, _)| k == "state")
    .map(|(_, v)| v.to_string())
    .unwrap();
    let bob_cb = bob_oauth_client
        .get(format!(
            "{}/auth/google/callback?code=code-existing-bob&state={}",
            oauth_base, bob_state
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(
        bob_cb
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/"
    );
    let bob_me: Value = bob_oauth_client
        .get(format!("{}/auth/me", oauth_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        bob_me["user"]["id"].as_i64(),
        Some(user_b_id),
        "verified Google email must link to existing user account"
    );
    assert_eq!(
        bob_me["user"]["email_verified"],
        Value::Bool(true),
        "linking a verified Google account must mark user email verified"
    );

    // Identity overwrite protection: a different Google `sub` with Bob's email must be rejected
    let conflict_client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let conflict_start = conflict_client
        .get(format!("{}/auth/google/start", oauth_base))
        .send()
        .await
        .unwrap();
    let conflict_state = reqwest::Url::parse(
        conflict_start
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
    )
    .unwrap()
    .query_pairs()
    .find(|(k, _)| k == "state")
    .map(|(_, v)| v.to_string())
    .unwrap();
    let conflict_cb = conflict_client
        .get(format!(
            "{}/auth/google/callback?code=code-bob-conflict&state={}",
            oauth_base, conflict_state
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(
        conflict_cb
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/?auth_error=google_account_conflict"
    );

    // Pre-account takeover defense: an unverified pre-registered account is neutralized on Google login
    let attacker_client = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let attacker_reg = attacker_client
        .post(format!("{}/auth/register", oauth_base))
        .json(&json!({
            "email": "victim@example.com",
            "username": "prehijack_victim",
            "password": "attacker-password-123"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(attacker_reg.status(), StatusCode::CREATED);

    let victim_oauth_client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let victim_start = victim_oauth_client
        .get(format!("{}/auth/google/start", oauth_base))
        .send()
        .await
        .unwrap();
    let victim_state = reqwest::Url::parse(
        victim_start
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
    )
    .unwrap()
    .query_pairs()
    .find(|(k, _)| k == "state")
    .map(|(_, v)| v.to_string())
    .unwrap();
    let victim_cb = victim_oauth_client
        .get(format!(
            "{}/auth/google/callback?code=code-unverified-victim&state={}",
            oauth_base, victim_state
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(
        victim_cb
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/"
    );
    // Attacker's pre-existing session must be invalidated and attacker's password must no longer work
    let attacker_after = attacker_client
        .get(format!("{}/auth/me", oauth_base))
        .send()
        .await
        .unwrap();
    assert_eq!(attacker_after.status(), StatusCode::UNAUTHORIZED);
    let attacker_login_retry = anon
        .post(format!("{}/auth/login", oauth_base))
        .json(&json!({
            "email": "victim@example.com",
            "password": "attacker-password-123"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(attacker_login_retry.status(), StatusCode::UNAUTHORIZED);

    // 13. P2 Observability (/healthz, /readyz, /metrics), Pure-Rust NLP, and Audio endpoints
    let root_base = format!("http://{}", addr);
    let health_resp: Value = client_b
        .get(format!("{}/healthz", root_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health_resp["status"], "ok");

    let ready_resp: Value = client_b
        .get(format!("{}/readyz", root_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready_resp["status"], "ready");
    assert_eq!(ready_resp["database"], "ok");

    // NLP reading analysis returns tokens, auto-furigana ruby, and lemmatized grammar hits
    let nlp_resp: Value = client_b
        .post(format!("{}/reading/analyze", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({
            "text": "毎日日本語を勉強しているおかげで、少しずつ日本の新聞が読めるようになりました。"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        !nlp_resp["tokens"].as_array().unwrap().is_empty(),
        "NLP analysis must return interactive tokens"
    );
    assert!(
        nlp_resp["annotated_ruby"]
            .as_str()
            .unwrap()
            .contains("[毎日|まいにち]")
    );
    assert!(!nlp_resp["detected_grammar"].as_array().unwrap().is_empty());

    // Sentence audio returns 204 when no cached/generated asset is present (triggering client fallback)
    let first_sentence_id: i64 =
        sqlx::query_scalar("SELECT id FROM grammar_sentences ORDER BY id LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let audio_miss = client_b
        .get(format!("{}/audio/sentence/{}", base, first_sentence_id))
        .send()
        .await
        .unwrap();
    assert_eq!(audio_miss.status(), StatusCode::NO_CONTENT);
    assert_eq!(audio_miss.headers()[header::CACHE_CONTROL], "no-store");
    let unknown_sentence = client_b
        .get(format!("{}/audio/sentence/999999999", base))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown_sentence.status(), StatusCode::NOT_FOUND);

    // /metrics exposes Prometheus counters including recorded HTTP requests & NLP analyses
    let metrics_text = client_b
        .get(format!("{}/metrics", root_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(metrics_text.contains("http_requests_total"));
    assert!(metrics_text.contains("bunamateur_nlp_analyses_total"));
    assert!(metrics_text.contains("bunamateur_audio_requests_total"));

    // 14. v0.2 Account Security, Study Analytics & Reading Lab Personal Vocab Deck
    // Account profile + username update
    let profile: Value = client_b
        .get(format!("{}/account/profile", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(profile["has_password"], true);
    assert!(profile["active_sessions"].as_u64().unwrap() >= 1);

    let updated_profile: Value = client_b
        .put(format!("{}/account/profile", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({ "username": "bob_renamed" }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated_profile["user"]["username"], "bob_renamed");

    // Active sessions list + revoke others
    let sessions: Vec<Value> = client_b
        .get(format!("{}/account/sessions", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(sessions.iter().any(|s| s["is_current"] == true));

    let revoke_others: Value = client_b
        .post(format!("{}/account/sessions/revoke-others", base))
        .header("X-CSRF-Token", &csrf_b)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(revoke_others["ok"], true);

    // Forgot-password never enumerates emails (returns 200 for unknown email; uses oauth_base whose auth bucket wasn't exhausted in step 6)
    let forgot_unknown: Value = client_b
        .post(format!("{}/auth/forgot-password", oauth_base))
        .json(&json!({ "email": "nonexistent@example.com" }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(forgot_unknown["ok"], true);

    // Password reset token consumption updates password and invalidates old sessions
    let raw_reset_token = bunamateur::auth::generate_random_token();
    let reset_hash = bunamateur::auth::hash_session_token(&raw_reset_token);
    bunamateur::db::create_password_reset_token(
        &pool,
        user_a_id,
        &reset_hash,
        chrono::Utc::now() + chrono::Duration::minutes(30),
    )
    .await
    .unwrap();
    let reset_ok: Value = client_a
        .post(format!("{}/auth/reset-password", oauth_base))
        .json(&json!({
            "token": raw_reset_token,
            "new_password": "new-super-secret-pass-99"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(reset_ok["ok"], true);

    // Reusing the same reset token must fail with 400
    let reset_reuse = client_a
        .post(format!("{}/auth/reset-password", oauth_base))
        .json(&json!({
            "token": raw_reset_token,
            "new_password": "another-secret-pass-99"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(reset_reuse.status(), StatusCode::BAD_REQUEST);

    // 14b. Soft Email Verification end-to-end flow for User A (unverified after registration)
    let login_a2: Value = client_a
        .post(format!("{}/auth/login", oauth_base))
        .json(&json!({
            "email": "alice@example.com",
            "password": "new-super-secret-pass-99"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(login_a2["user"]["email_verified"], Value::Bool(false));
    let csrf_a2 = login_a2["csrf_token"].as_str().unwrap().to_string();

    // Changing password via /api/account/change-password invalidates any pending password reset tokens
    let pending_reset_raw = bunamateur::auth::generate_random_token();
    let pending_reset_hash = bunamateur::auth::hash_session_token(&pending_reset_raw);
    bunamateur::db::create_password_reset_token(
        &pool,
        user_a_id,
        &pending_reset_hash,
        chrono::Utc::now() + chrono::Duration::minutes(30),
    )
    .await
    .unwrap();
    let change_pw_ok: Value = client_a
        .post(format!("{}/account/change-password", oauth_base))
        .header("X-CSRF-Token", &csrf_a2)
        .json(&json!({
            "current_password": "new-super-secret-pass-99",
            "new_password": "changed-super-secret-pass-100",
            "revoke_other_sessions": true
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(change_pw_ok["ok"], Value::Bool(true));
    let invalidated_reset = anon
        .post(format!("{}/auth/reset-password", oauth_base))
        .json(&json!({
            "token": pending_reset_raw,
            "new_password": "hijacked-password-999"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        invalidated_reset.status(),
        StatusCode::BAD_REQUEST,
        "change-password must invalidate pending password reset tokens"
    );

    // Resend verification returns 200 and creates a fresh verification token
    let resend_resp: Value = client_a
        .post(format!("{}/auth/resend-verification", oauth_base))
        .header("X-CSRF-Token", &csrf_a2)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(resend_resp["ok"], Value::Bool(true));
    assert_eq!(resend_resp["already_verified"], Value::Bool(false));

    // Create a known verification token, consume via POST /api/auth/verify-email
    let raw_verify_token = bunamateur::auth::generate_random_token();
    let verify_hash = bunamateur::auth::hash_session_token(&raw_verify_token);
    bunamateur::db::create_email_verification_token(
        &pool,
        user_a_id,
        &verify_hash,
        chrono::Utc::now() + chrono::Duration::hours(24),
    )
    .await
    .unwrap();

    let verify_ok: Value = anon
        .post(format!("{}/auth/verify-email", oauth_base))
        .json(&json!({ "token": raw_verify_token }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(verify_ok["ok"], Value::Bool(true));

    // /api/auth/me now reports email_verified == true
    let me_a_verified: Value = client_a
        .get(format!("{}/auth/me", oauth_base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(me_a_verified["user"]["email_verified"], Value::Bool(true));

    // Resending after verification reports already_verified == true
    let resend_already: Value = client_a
        .post(format!("{}/auth/resend-verification", oauth_base))
        .header("X-CSRF-Token", &csrf_a2)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(resend_already["ok"], Value::Bool(true));
    assert_eq!(resend_already["already_verified"], Value::Bool(true));

    // Reusing the same verification token must fail with 400
    let verify_reuse = anon
        .post(format!("{}/auth/verify-email", oauth_base))
        .json(&json!({ "token": raw_verify_token }))
        .send()
        .await
        .unwrap();
    assert_eq!(verify_reuse.status(), StatusCode::BAD_REQUEST);

    // Study analytics returns 91-day heatmap and JLPT N5-N1 rows
    let analytics: Value = client_b
        .get(format!("{}/analytics/study?days=91", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(analytics["days"], 91);
    assert_eq!(analytics["heatmap"].as_array().unwrap().len(), 91);
    assert_eq!(analytics["accuracy_by_jlpt"].as_array().unwrap().len(), 5);

    // Reading Lab personal vocabulary deck: save, list, Anki TSV export, delete
    let saved_vocab: Value = client_b
        .post(format!("{}/vocab/bookmarks", base))
        .header("X-CSRF-Token", &csrf_b)
        .json(&json!({
            "surface": "読める",
            "lemma": "読む",
            "reading": "よむ",
            "pos": "verb",
            "glosses": ["to read"],
            "jlpt": "N5",
            "wk_level": 10,
            "context_sentence": "新聞が読めるようになりました。"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let bookmark_id = saved_vocab["id"].as_i64().unwrap();
    assert_eq!(saved_vocab["lemma"], "読む");

    let anki_tsv = client_b
        .get(format!("{}/vocab/bookmarks/export?format=anki", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(anki_tsv.contains("#separator:tab"));
    assert!(anki_tsv.contains("読む\tよむ\tto read"));

    let del_vocab: Value = client_b
        .delete(format!("{}/vocab/bookmarks/{}", base, bookmark_id))
        .header("X-CSRF-Token", &csrf_b)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(del_vocab["ok"], true);

    // Review logs keep what was typed and how; near misses are only logged once they count
    type LoggedAnswer = (
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<i32>,
        Option<i32>,
    );
    let long_input = "あ\0".repeat(300);
    for (input, mode, near_miss_attempts, latency_ms, expected) in [
        (
            "ていました",
            "review",
            2,
            json!(4200),
            Some(("ていました".to_string(), Some("tense"), Some(4200), 3)),
        ),
        (
            long_input.as_str(),
            "review",
            0,
            json!(99_999_999_999_i64),
            Some(("あ".repeat(200), None, None, 1)),
        ),
        (
            "まちがい",
            "review",
            0,
            Value::Null,
            Some(("まちがい".to_string(), None, None, 1)),
        ),
        ("まちがい", "cram", 0, json!(10), None),
    ] {
        let resp: Value = client_b
            .post(format!("{}/reviews/submit", base))
            .header("X-CSRF-Token", &csrf_b)
            .json(&json!({
                "grammar_id": first_gid,
                "sentence_id": sentence_id,
                "user_input": input,
                "mode": mode,
                "is_ghost": false,
                "near_miss_attempts": near_miss_attempts,
                "latency_ms": latency_ms
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(resp["correct"], Value::Bool(false));
        let Some((input, category, latency, attempt)) = expected else {
            assert!(
                resp["review_log_id"].is_null(),
                "cram answers are not logged"
            );
            continue;
        };
        let logged: LoggedAnswer = sqlx::query_as(
            "SELECT sentence_id, user_input, error_category, latency_ms, attempt_no
             FROM review_logs WHERE id = $1",
        )
        .bind(resp["review_log_id"].as_i64().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            logged,
            (
                Some(sentence_id),
                Some(input),
                category.map(str::to_string),
                latency,
                Some(attempt)
            )
        );
    }

    // Learning events: CSRF-protected, validated, and stored for the signed-in user
    let event_url = format!("{}/events", base);
    let dojo_event = json!({
        "kind": "dojo_answer", "ref_id": 1, "correct": false, "detail": { "form": "te" }
    });
    let no_csrf = client_b
        .post(&event_url)
        .json(&dojo_event)
        .send()
        .await
        .unwrap();
    assert_eq!(no_csrf.status(), StatusCode::FORBIDDEN);
    for (event, status) in [
        (dojo_event, StatusCode::OK),
        (
            json!({ "kind": "reading_done", "ref_id": 1 }),
            StatusCode::OK,
        ),
        (
            json!({ "kind": "nonsense", "ref_id": 1 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "kind": "reading_done", "ref_id": 1, "detail": { "x": "\0" } }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let resp = client_b
            .post(&event_url)
            .header("X-CSRF-Token", &csrf_b)
            .json(&event)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), status, "{event}");
    }
    type StoredEvent = (i64, String, Option<i64>, Option<bool>, Value);
    let events: Vec<StoredEvent> = sqlx::query_as(
        "SELECT user_id, kind, ref_id, correct, detail FROM study_events ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        vec![
            (
                user_b_id,
                "dojo_answer".to_string(),
                Some(1),
                Some(false),
                json!({ "form": "te" })
            ),
            (
                user_b_id,
                "reading_done".to_string(),
                Some(1),
                None,
                json!({})
            ),
        ]
    );

    // Finishing a passage counts for the learner's current day, and only for them
    let read_today = |list: Vec<bunamateur::models::ReadingPassage>| -> Vec<i64> {
        list.iter().filter(|p| p.read_today).map(|p| p.id).collect()
    };
    let passages_b = list_reading_passages(&pool, user_b_id).await.unwrap();
    assert_eq!(read_today(passages_b), vec![1]);
    let passages_a = list_reading_passages(&pool, user_a_id).await.unwrap();
    assert!(read_today(passages_a).is_empty());
    sqlx::query("UPDATE study_events SET occurred_at = occurred_at - INTERVAL '2 days'")
        .execute(&pool)
        .await
        .unwrap();
    let passages_b = list_reading_passages(&pool, user_b_id).await.unwrap();
    assert!(read_today(passages_b).is_empty());

    // An older binary must still start after a rollback: its migrations lack the newest one
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (9999, 'from a newer release', TRUE, ''::bytea, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    run_migrations(&pool).await.unwrap();

    oauth_server.abort();
    g_server.abort();
    server.abort();
}

async fn insert_plain_user(pool: &PgPool, name: &str, verified: bool) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO users (email, username, password_hash, email_verified_at)
         VALUES ($1, $2, 'x', CASE WHEN $3 THEN NOW() ELSE NULL END)
         RETURNING id",
    )
    .bind(format!("{name}@example.com"))
    .bind(name)
    .bind(verified)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[derive(Debug, sqlx::FromRow, PartialEq)]
struct WkSyncRow {
    sync_status: String,
    sync_progress_pages: i32,
    sync_message: String,
    sync_error: Option<String>,
    sync_started_at: Option<chrono::DateTime<chrono::Utc>>,
}

async fn load_wk_sync_row(pool: &PgPool, user_id: i64) -> WkSyncRow {
    sqlx::query_as(
        "SELECT sync_status, sync_progress_pages, sync_message, sync_error, sync_started_at
         FROM wk_profile WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A cancelled WaniKani run's in-flight writes are guarded on its own `sync_started_at` stamp at
/// the DB level, so once a replacement run has stamped the row they become no-ops instead of
/// clobbering the newer run's progress or terminal state.
#[tokio::test]
async fn test_wanikani_stale_run_writes_cannot_overwrite_newer_run() {
    use bunamateur::db::{
        begin_wanikani_sync_run, mark_wanikani_sync_progress, mark_wanikani_sync_run_progress,
    };

    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool).await.unwrap();

    let user_id = insert_plain_user(&pool, "wk_gen_guard", true).await;
    sqlx::query("INSERT INTO wk_profile (user_id, api_token) VALUES ($1, 'enc:v1:test-token')")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

    // Run A starts and reports progress normally.
    let run_a = begin_wanikani_sync_run(&pool, user_id, "Run A starting")
        .await
        .unwrap()
        .expect("connected user gets a run stamp");
    assert!(
        mark_wanikani_sync_run_progress(&pool, user_id, run_a, "running", 1, 10, "A page 1", None)
            .await
            .unwrap()
    );
    assert_eq!(
        load_wk_sync_row(&pool, user_id).await.sync_message,
        "A page 1"
    );

    // Run A is cancelled and a fast replacement run B stamps the row.
    tokio::time::sleep(Duration::from_millis(2)).await;
    let run_b = begin_wanikani_sync_run(&pool, user_id, "Run B starting")
        .await
        .unwrap()
        .expect("connected user gets a run stamp");
    assert_ne!(
        run_a, run_b,
        "each run must get a distinct generation stamp"
    );
    let after_b_start = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(after_b_start.sync_started_at, Some(run_b));

    // A's late progress, failure and completion-style writes all become no-ops.
    for (status, msg, err) in [
        ("running", "A stale page 9", None),
        ("failed", "WaniKani sync failed", Some("A stale error")),
        ("completed", "A stale completion", None),
    ] {
        let applied =
            mark_wanikani_sync_run_progress(&pool, user_id, run_a, status, 9, 99, msg, err)
                .await
                .unwrap();
        assert!(!applied, "stale run A write ({status}) must not apply");
        assert_eq!(
            load_wk_sync_row(&pool, user_id).await,
            after_b_start,
            "stale run A write ({status}) must not overwrite run B's row"
        );
    }

    // B's own writes still land, including its terminal state.
    assert!(
        mark_wanikani_sync_run_progress(&pool, user_id, run_b, "running", 2, 20, "B page 2", None)
            .await
            .unwrap()
    );
    let b_progress = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(b_progress.sync_message, "B page 2");
    assert_eq!(b_progress.sync_progress_pages, 2);
    assert_eq!(b_progress.sync_started_at, Some(run_b));
    assert!(
        mark_wanikani_sync_run_progress(
            &pool,
            user_id,
            run_b,
            "failed",
            0,
            0,
            "B failed",
            Some("boom")
        )
        .await
        .unwrap()
    );
    let b_failed = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(b_failed.sync_status, "failed");
    assert_eq!(b_failed.sync_error.as_deref(), Some("boom"));
    assert_eq!(b_failed.sync_started_at, None);

    // After B's terminal write, neither stale run can resurrect a 'running' row.
    for stale in [run_a, run_b] {
        assert!(
            !mark_wanikani_sync_run_progress(
                &pool, user_id, stale, "running", 5, 5, "zombie", None
            )
            .await
            .unwrap()
        );
    }
    assert_eq!(load_wk_sync_row(&pool, user_id).await, b_failed);

    // The unguarded request-path writer still works (no run ownership required).
    mark_wanikani_sync_progress(&pool, user_id, "failed", 0, 0, "Failed to start", Some("x"))
        .await
        .unwrap();
    assert_eq!(
        load_wk_sync_row(&pool, user_id).await.sync_message,
        "Failed to start"
    );

    // A disconnected user gets no run stamp.
    sqlx::query("UPDATE wk_profile SET api_token = NULL WHERE user_id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        begin_wanikani_sync_run(&pool, user_id, "no token")
            .await
            .unwrap()
            .is_none()
    );
}

/// Reproduces the connect/resync interleaving where a failed start must not clear a newer
/// replacing run's `sync_started_at` (which would make that run's guarded progress/final save
/// match 0 rows). Also checks that a failed start with no newer owner still records `'failed'`.
#[tokio::test]
async fn test_wanikani_start_failed_cannot_poison_newer_run_stamp() {
    use bunamateur::db::{
        begin_wanikani_sync_run, mark_wanikani_sync_run_progress, mark_wanikani_sync_start_failed,
    };

    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool).await.unwrap();

    let user_id = insert_plain_user(&pool, "wk_start_fail_guard", true).await;
    sqlx::query("INSERT INTO wk_profile (user_id, api_token) VALUES ($1, 'enc:v1:test-token')")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

    // Run A starts; its pre-begin snapshot would be this stamp (or NULL before A).
    let run_a = begin_wanikani_sync_run(&pool, user_id, "Run A starting")
        .await
        .unwrap()
        .expect("connected user gets a run stamp");
    let prior_started_at = Some(run_a);

    // Request B replaces and stamps T_B before A's begin fails.
    tokio::time::sleep(Duration::from_millis(2)).await;
    let run_b = begin_wanikani_sync_run(&pool, user_id, "Run B starting")
        .await
        .unwrap()
        .expect("connected user gets a run stamp");
    assert_ne!(run_a, run_b);
    let after_b_start = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(after_b_start.sync_started_at, Some(run_b));

    // A's late start-failure (guarded on the pre-B stamp) must not clear B's ownership.
    assert!(
        !mark_wanikani_sync_start_failed(
            &pool,
            user_id,
            prior_started_at,
            "Failed to start WaniKani sync",
            Some("Background WaniKani sync could not be started"),
        )
        .await
        .unwrap(),
        "start-failed with pre-B stamp must be a no-op once B owns the row"
    );
    assert_eq!(
        load_wk_sync_row(&pool, user_id).await,
        after_b_start,
        "guarded start-failed write must leave B's row (including sync_started_at) unchanged"
    );

    // B can still report guarded progress with its stamp intact.
    assert!(
        mark_wanikani_sync_run_progress(&pool, user_id, run_b, "running", 3, 30, "B page 3", None)
            .await
            .unwrap()
    );
    let b_progress = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(b_progress.sync_message, "B page 3");
    assert_eq!(b_progress.sync_started_at, Some(run_b));

    // And B's terminal write still lands.
    assert!(
        mark_wanikani_sync_run_progress(&pool, user_id, run_b, "completed", 3, 30, "B done", None)
            .await
            .unwrap()
    );
    let b_done = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(b_done.sync_status, "completed");
    assert_eq!(b_done.sync_message, "B done");
    assert_eq!(b_done.sync_started_at, None);

    // With no newer owner, start-failed against the current (cleared) stamp does record failure.
    assert!(
        mark_wanikani_sync_start_failed(
            &pool,
            user_id,
            None,
            "Failed to start WaniKani sync",
            Some("Background WaniKani sync could not be started"),
        )
        .await
        .unwrap(),
        "start-failed with matching NULL stamp must apply when no newer run owns the row"
    );
    let failed = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(failed.sync_status, "failed");
    assert_eq!(failed.sync_message, "Failed to start WaniKani sync");
    assert_eq!(
        failed.sync_error.as_deref(),
        Some("Background WaniKani sync could not be started")
    );
    assert_eq!(failed.sync_started_at, None);

    // Failed start while the row is still `'running'` with a matching stamp must clear it so the
    // UI does not hang after a spawn error with no replacing owner.
    let lone = begin_wanikani_sync_run(&pool, user_id, "Lone run starting")
        .await
        .unwrap()
        .expect("connected user gets a run stamp");
    assert!(
        mark_wanikani_sync_start_failed(
            &pool,
            user_id,
            Some(lone),
            "Failed to start WaniKani sync",
            Some("Background WaniKani sync could not be started"),
        )
        .await
        .unwrap()
    );
    let lone_failed = load_wk_sync_row(&pool, user_id).await;
    assert_eq!(lone_failed.sync_status, "failed");
    assert_eq!(lone_failed.sync_started_at, None);
}

/// Concurrent Google callbacks for the same `sub` (e.g. a double-submitted redirect) that race to
/// link an existing local account must all succeed and resolve to the same single user: the
/// losers wait on the user row lock, then see the winner's link and refresh it instead of failing
/// with an identity conflict.
#[tokio::test]
async fn test_concurrent_same_sub_google_callbacks_resolve_to_one_user() {
    use bunamateur::db::upsert_google_user;
    use bunamateur::oauth::GoogleProfile;

    let _db_guard = DB_TEST_LOCK.lock().await;
    let setup_pool = reset_and_connect_test_db().await;
    run_migrations(&setup_pool).await.unwrap();
    setup_pool.close().await;

    const CALLBACKS: usize = 8;
    // Enough connections that every callback holds its own transaction at once.
    let pool = PgPoolOptions::new()
        .max_connections(CALLBACKS as u32 + 2)
        .connect(&test_database_url())
        .await
        .expect("connect test DB");

    for (name, verified) in [("racer_verified", true), ("racer_unverified", false)] {
        let user_id = insert_plain_user(&pool, name, verified).await;
        let profile = GoogleProfile {
            sub: format!("google-sub-{name}"),
            email: format!("{name}@example.com"),
            email_verified: true,
            name: Some(name.to_string()),
            picture: Some(format!("https://lh3.googleusercontent.com/{name}.png")),
        };

        let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(CALLBACKS));
        let mut handles = Vec::with_capacity(CALLBACKS);
        for _ in 0..CALLBACKS {
            let pool = pool.clone();
            let profile = profile.clone();
            let barrier = barrier.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                upsert_google_user(&pool, &profile).await
            }));
        }

        for handle in handles {
            let (user, is_new) = handle
                .await
                .expect("callback task panicked")
                .unwrap_or_else(|e| panic!("concurrent same-sub callback failed ({name}): {e}"));
            assert_eq!(
                user.id, user_id,
                "{name}: every callback resolves to the same user"
            );
            assert!(
                !is_new,
                "{name}: an existing account is linked, never duplicated"
            );
        }

        let identities: Vec<(i64, String)> = sqlx::query_as(
            "SELECT user_id, provider_user_id FROM oauth_identities WHERE provider = 'google'
               AND (provider_user_id = $1 OR user_id = $2)",
        )
        .bind(&profile.sub)
        .bind(user_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            identities,
            vec![(user_id, profile.sub.clone())],
            "{name}: exactly one link"
        );
        let users_with_email: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE LOWER(email) = LOWER($1)")
                .bind(&profile.email)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(users_with_email, 1, "{name}: no duplicate user created");
    }
}

#[tokio::test]
async fn test_leech_definition_is_consistent_across_dashboard_analytics_and_grammar_list() {
    use std::collections::BTreeSet;

    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool).await.expect("seed should succeed");
    let user_id = insert_plain_user(&pool, "leech_consistency", true).await;

    let grammar_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM grammar_points ORDER BY id ASC LIMIT 16")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(grammar_ids.len(), 16);

    async fn seed_progress(
        pool: &PgPool,
        user_id: i64,
        grammar_id: i64,
        correct_count: i32,
        incorrect_count: i32,
        ghost_level: i32,
    ) {
        sqlx::query(
            "INSERT INTO user_progress (user_id, grammar_id, srs_stage, correct_count, incorrect_count, ghost_level)
             VALUES ($1, $2, 1, $3, $4, $5)",
        )
        .bind(user_id)
        .bind(grammar_id)
        .bind(correct_count)
        .bind(incorrect_count)
        .bind(ghost_level)
        .execute(pool)
        .await
        .unwrap();
    }

    // Phase 1: only non-leeches, including active ghosts and large correct_count near i32::MAX.
    for (idx, (correct, incorrect, ghost)) in [
        (0, 1, 3),
        (0, 2, 3),
        (10, 2, 3),
        (14, 7, 0),
        (i32::MAX, 2, 0),
    ]
    .into_iter()
    .enumerate()
    {
        seed_progress(&pool, user_id, grammar_ids[idx], correct, incorrect, ghost).await;
    }

    let dash_1 = compute_dashboard(&pool, user_id).await.unwrap();
    let analytics_1 = compute_study_analytics(&pool, user_id, 30).await.unwrap();
    let all_1 = list_grammar_summaries(&pool, user_id, None, None, None, None)
        .await
        .unwrap();
    let filtered_1 = list_grammar_summaries(&pool, user_id, None, None, Some("leech"), None)
        .await
        .unwrap();
    assert_eq!(dash_1.leech_count, 0);
    assert!(analytics_1.top_leeches.is_empty());
    assert_eq!(all_1.iter().filter(|g| g.is_leech).count(), 0);
    assert!(filtered_1.is_empty());

    // Phase 2: add 4 true leeches, including exact 35% boundary (7/20) and (i32::MAX, i32::MAX).
    for (offset, (correct, incorrect, ghost)) in
        [(1, 2, 3), (13, 7, 0), (2, 3, 2), (i32::MAX, i32::MAX, 0)]
            .into_iter()
            .enumerate()
    {
        seed_progress(
            &pool,
            user_id,
            grammar_ids[5 + offset],
            correct,
            incorrect,
            ghost,
        )
        .await;
    }

    let dash_2 = compute_dashboard(&pool, user_id).await.unwrap();
    let analytics_2 = compute_study_analytics(&pool, user_id, 30).await.unwrap();
    let all_2 = list_grammar_summaries(&pool, user_id, None, None, None, None)
        .await
        .unwrap();
    let filtered_2 = list_grammar_summaries(&pool, user_id, None, None, Some("leech"), None)
        .await
        .unwrap();
    assert_eq!(dash_2.leech_count, 4);
    assert_eq!(analytics_2.top_leeches.len(), 4);
    assert_eq!(all_2.iter().filter(|g| g.is_leech).count(), 4);
    let filtered_ids_2: BTreeSet<i64> = filtered_2.iter().map(|g| g.id).collect();
    let analytics_ids_2: BTreeSet<i64> = analytics_2
        .top_leeches
        .iter()
        .map(|g| g.grammar_id)
        .collect();
    assert_eq!(filtered_ids_2, analytics_ids_2);
    let max_leech = analytics_2
        .top_leeches
        .iter()
        .find(|g| g.grammar_id == grammar_ids[8])
        .expect("(i32::MAX, i32::MAX) leech must appear in top_leeches");
    assert_eq!(max_leech.accuracy_pct, 50);

    // Phase 3: add 7 more true leeches (11 total); analytics stays capped at TOP_LEECHES_LIMIT.
    for (offset, (correct, incorrect, ghost)) in [
        (1, 3, 0),
        (2, 2, 0),
        (3, 2, 0),
        (1, 4, 1),
        (0, 3, 0),
        (4, 3, 0),
        (2, 4, 1),
    ]
    .into_iter()
    .enumerate()
    {
        seed_progress(
            &pool,
            user_id,
            grammar_ids[9 + offset],
            correct,
            incorrect,
            ghost,
        )
        .await;
    }

    let dash_3 = compute_dashboard(&pool, user_id).await.unwrap();
    let analytics_3 = compute_study_analytics(&pool, user_id, 30).await.unwrap();
    let all_3 = list_grammar_summaries(&pool, user_id, None, None, None, None)
        .await
        .unwrap();
    let all_leech_ids_3: BTreeSet<i64> =
        all_3.iter().filter(|g| g.is_leech).map(|g| g.id).collect();
    assert_eq!(dash_3.leech_count, 11);
    assert_eq!(all_leech_ids_3.len(), 11);
    assert_eq!(analytics_3.top_leeches.len(), TOP_LEECHES_LIMIT as usize);
    for item in &analytics_3.top_leeches {
        assert!(
            all_leech_ids_3.contains(&item.grammar_id),
            "analytics leech {} must have is_leech == true in list_grammar_summaries",
            item.grammar_id
        );
    }
}

#[tokio::test]
async fn test_wanikani_incremental_hidden_subject_removal_and_cursor_reset_migration() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    let user_id = insert_plain_user(&pool, "wk_hidden_reset", true).await;
    let cipher = TokenCipher::from_key_str(TEST_ENCRYPTION_KEY).unwrap();

    let ts_full = chrono::DateTime::parse_from_rfc3339("2026-11-25T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let ts_inc = chrono::DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    // 1. Save full sync with subjects 10 ("日", level 3) and 50 ("月", level 2) and non-null cursors.
    let full_sync = WaniKaniSyncResult {
        username: "wk_hidden_user".to_string(),
        level: 5,
        lessons_available: 2,
        reviews_available: 3,
        subjects: vec![
            (10, "kanji".to_string(), "日".to_string(), 3, 5),
            (50, "kanji".to_string(), "月".to_string(), 2, 5),
        ],
        removed_subject_ids: Vec::new(),
        is_incremental: false,
        user_etag: Some("\"u-1\"".to_string()),
        summary_etag: Some("\"s-1\"".to_string()),
        assignments_updated_after: Some(ts_full),
        assignments_etag: Some("\"assign-1\"".to_string()),
        subjects_updated_after: Some(ts_full),
        subjects_etag: Some("\"subj-1\"".to_string()),
    };
    let full_status = save_wanikani_sync(
        &pool,
        &cipher,
        user_id,
        Some("wk-token-hidden-reset"),
        &full_sync,
    )
    .await
    .unwrap();
    assert!(full_status.connected);
    assert_eq!(full_status.kanji_known, 2);
    assert_eq!(
        full_status.known_kanji_by_level,
        vec![
            WaniKaniKanjiLevelGroup {
                level: 2,
                kanji: vec!["月".to_string()],
            },
            WaniKaniKanjiLevelGroup {
                level: 3,
                kanji: vec!["日".to_string()],
            },
        ]
    );

    // 2. Apply incremental sync removing assignment-hidden 10 and subject-hidden_at 50, adding 70 ("明", level 5).
    let inc_sync = WaniKaniSyncResult {
        username: "wk_hidden_user".to_string(),
        level: 5,
        lessons_available: 1,
        reviews_available: 2,
        subjects: vec![(70, "kanji".to_string(), "明".to_string(), 5, 5)],
        removed_subject_ids: vec![10, 50],
        is_incremental: true,
        user_etag: Some("\"u-2\"".to_string()),
        summary_etag: Some("\"s-2\"".to_string()),
        assignments_updated_after: Some(ts_inc),
        assignments_etag: Some("\"assign-2\"".to_string()),
        subjects_updated_after: Some(ts_inc),
        subjects_etag: Some("\"subj-2\"".to_string()),
    };
    save_wanikani_sync(&pool, &cipher, user_id, None, &inc_sync)
        .await
        .unwrap();

    let inc_status = load_wanikani_status(&pool, user_id).await.unwrap();
    assert_eq!(inc_status.kanji_known, 1);
    assert_eq!(inc_status.known_kanji_list, vec!["明"]);
    assert_eq!(
        inc_status.known_kanji_by_level,
        vec![WaniKaniKanjiLevelGroup {
            level: 5,
            kanji: vec!["明".into()],
        }]
    );

    // 3. Verify all 4 sync cursor fields are populated before running migration 0015.
    let cursor_before = load_wanikani_sync_cursor(&pool, user_id).await.unwrap();
    assert!(cursor_before.assignments_updated_after.is_some());
    assert!(cursor_before.assignments_etag.is_some());
    assert!(cursor_before.subjects_updated_after.is_some());
    assert!(cursor_before.subjects_etag.is_some());

    // 4. Execute migration 0015 and verify cursors are cleared while credentials & subjects remain.
    sqlx::query(include_str!(
        "../migrations/0015_reset_wk_sync_cursors_for_hidden_filter.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let cursor_after = load_wanikani_sync_cursor(&pool, user_id).await.unwrap();
    assert!(cursor_after.assignments_updated_after.is_none());
    assert!(cursor_after.assignments_etag.is_none());
    assert!(cursor_after.subjects_updated_after.is_none());
    assert!(cursor_after.subjects_etag.is_none());

    let status_after = load_wanikani_status(&pool, user_id).await.unwrap();
    assert!(status_after.connected);
    assert_eq!(status_after.kanji_known, 1);
}

#[tokio::test]
async fn test_today_streak_and_heatmap_follow_learner_timezone() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool).await.expect("seed should succeed");
    let grammar_id: i64 = sqlx::query_scalar("SELECT id FROM grammar_points ORDER BY id LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let at = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let learner = async |name: &str, tz: &str, logs: &[&str]| -> i64 {
        let id = insert_plain_user(&pool, name, true).await;
        sqlx::query("UPDATE users SET timezone = $2, timezone_set = TRUE WHERE id = $1")
            .bind(id)
            .bind(tz)
            .execute(&pool)
            .await
            .unwrap();
        for log in logs {
            sqlx::query(
                "INSERT INTO review_logs (user_id, grammar_id, correct, mode, reviewed_at)
                 VALUES ($1, $2, TRUE, 'review', $3)",
            )
            .bind(id)
            .bind(grammar_id)
            .bind(at(log))
            .execute(&pool)
            .await
            .unwrap();
        }
        id
    };
    let active_days = async |id: i64, now: &str| -> Vec<(String, i32)> {
        compute_study_analytics_at(&pool, id, 14, at(now))
            .await
            .unwrap()
            .heatmap
            .into_iter()
            .filter(|p| p.total_reviews > 0)
            .map(|p| (p.date, p.total_reviews))
            .collect()
    };

    // 23:30 and 06:30 the next morning in Jakarta: one UTC day, two local days.
    let night = ["2026-12-10T23:30:00+07:00", "2026-12-11T06:30:00+07:00"];
    let now = "2026-12-11T06:45:00+07:00";
    let jakarta = learner("tz_night", "Asia/Jakarta", &night).await;
    let dash = compute_dashboard_at(&pool, jakarta, at(now)).await.unwrap();
    assert_eq!((dash.today_reviews, dash.streak_days), (1, 2));
    assert_eq!(
        active_days(jakarta, now).await,
        [("2026-12-10".to_string(), 1), ("2026-12-11".to_string(), 1)]
    );
    let analytics = compute_study_analytics_at(&pool, jakarta, 14, at(now))
        .await
        .unwrap();
    assert_eq!(analytics.longest_streak_days, 2);
    assert_eq!(analytics.heatmap.last().unwrap().date, "2026-12-11");

    let utc = learner("tz_night_utc", "UTC", &night).await;
    let dash = compute_dashboard_at(&pool, utc, at(now)).await.unwrap();
    assert_eq!((dash.today_reviews, dash.streak_days), (2, 1));

    // 06:30 and 22:00 in Jakarta: two UTC days, one local day (as are 08:00 and 22:00).
    let same_day = learner(
        "tz_day",
        "Asia/Jakarta",
        &[
            "2026-12-10T06:30:00+07:00",
            "2026-12-10T08:00:00+07:00",
            "2026-12-10T22:00:00+07:00",
        ],
    )
    .await;
    let now = "2026-12-10T22:30:00+07:00";
    let dash = compute_dashboard_at(&pool, same_day, at(now))
        .await
        .unwrap();
    assert_eq!((dash.today_reviews, dash.streak_days), (3, 1));
    assert_eq!(
        active_days(same_day, now).await,
        [("2026-12-10".to_string(), 3)]
    );
    // The goal rolls over at local midnight, and yesterday still carries the streak.
    let dash = compute_dashboard_at(&pool, same_day, at("2026-12-11T00:01:00+07:00"))
        .await
        .unwrap();
    assert_eq!((dash.today_reviews, dash.streak_days), (0, 1));

    // Vacation Mode anchors the streak to the local day it began: 06:45 on the 11th in Jakarta is
    // still the 10th in UTC, and the streak must hold weeks later.
    sqlx::query("UPDATE users SET vacation_mode = TRUE, vacation_started_at = $2 WHERE id = $1")
        .bind(jakarta)
        .bind(at("2026-12-11T06:45:00+07:00"))
        .execute(&pool)
        .await
        .unwrap();
    let dash = compute_dashboard_at(&pool, jakarta, at("2026-12-28T12:00:00+07:00"))
        .await
        .unwrap();
    assert_eq!((dash.today_reviews, dash.streak_days), (0, 2));

    assert_eq!(
        resolve_timezone(&pool, " Asia/Jakarta ").await.unwrap(),
        Some("Asia/Jakarta".to_string())
    );
    for (old, new) in TIMEZONE_ALIASES {
        // The current name must exist everywhere, since it is what the old one falls back to.
        assert_eq!(
            resolve_timezone(&pool, new).await.unwrap().as_deref(),
            Some(new)
        );
        assert!(resolve_timezone(&pool, old).await.unwrap().is_some());
    }
    assert_eq!(resolve_timezone(&pool, "").await.unwrap(), None);
}

#[tokio::test]
async fn test_smart_sentence_selection_ghost_differs_retry_preserves_srs_and_undo_works() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool).await.expect("seed should succeed");

    let cipher = TokenCipher::from_key_str(TEST_ENCRYPTION_KEY).unwrap();
    let security = SecurityConfig {
        allowed_origins: vec!["https://app.bunamateur.test".to_string()],
        cookie_secure: false,
        session_ttl_days: 7,
        trust_proxy: false,
        rate_limits: RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 20,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 20,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 200,
                window: Duration::from_secs(60),
            },
        },
    };
    let state = AppState::from_pool_with_config(pool.clone(), cipher, security)
        .await
        .unwrap();
    let app = build_test_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let base = format!("http://{}/api", addr);
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let reg_resp: Value = client
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "smart_select@example.com",
            "username": "smart_select_jp",
            "password": "super-secret-password-1"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let user_id = reg_resp["user"]["id"].as_i64().unwrap();
    let csrf = reg_resp["csrf_token"].as_str().unwrap().to_string();

    // 1. Seed progress for 'te-iru' at srs_stage = 2, ghost_level = 0, due now.
    let grammar_id: i64 = sqlx::query_scalar("SELECT id FROM grammar_points WHERE slug = 'te-iru'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let sentence_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM grammar_sentences WHERE grammar_id = $1")
            .bind(grammar_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(sentence_count >= 2, "te-iru must have at least 2 sentences");

    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, srs_stage, next_review_at, ghost_level)
         VALUES ($1, $2, 2, NOW() - INTERVAL '1 minute', 0)",
    )
    .bind(user_id)
    .bind(grammar_id)
    .execute(&pool)
    .await
    .unwrap();

    // 2. Fetch initial review queue and capture primary + retry sentences.
    let initial_queue = build_review_queue(&pool, user_id, "review", None, 20)
        .await
        .unwrap();
    assert_eq!(initial_queue.len(), 1);
    let first_item = &initial_queue[0];
    assert_eq!(first_item.grammar_id, grammar_id);
    assert!(!first_item.is_ghost);
    let first_sentence_id = first_item.sentence_id;
    let retry_sentence = first_item
        .retry_sentence
        .clone()
        .expect("multi-sentence item must include retry_sentence");
    assert_ne!(retry_sentence.id, first_sentence_id);

    // 3. Submit a miss in regular review mode.
    let miss_resp: Value = client
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf)
        .json(&json!({
            "grammar_id": grammar_id,
            "sentence_id": first_sentence_id,
            "user_input": "まちがい",
            "mode": "review",
            "is_ghost": false,
            "near_miss_attempts": 0
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(miss_resp["correct"], Value::Bool(false));
    let miss_log_id = miss_resp["review_log_id"]
        .as_i64()
        .expect("miss must return review_log_id");

    type ProgressSnapshot = (
        i32,
        Option<chrono::DateTime<chrono::Utc>>,
        i32,
        Option<chrono::DateTime<chrono::Utc>>,
        i32,
        i32,
        i32,
    );
    let snapshot: ProgressSnapshot = sqlx::query_as(
        "SELECT srs_stage, next_review_at, ghost_level, ghost_due_at,
                correct_count, incorrect_count, streak
         FROM user_progress
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(snapshot.2 > 0, "miss should spawn a ghost review");

    // 4. Make the ghost review due immediately and verify it selects a different sentence.
    sqlx::query(
        "UPDATE user_progress
         SET ghost_due_at = NOW() - INTERVAL '1 minute'
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .execute(&pool)
    .await
    .unwrap();
    let ghost_queue = build_review_queue(&pool, user_id, "review", None, 20)
        .await
        .unwrap();
    assert_eq!(ghost_queue.len(), 1);
    let ghost_item = &ghost_queue[0];
    assert!(ghost_item.is_ghost);
    assert_ne!(
        ghost_item.sentence_id, first_sentence_id,
        "ghost review must not repeat the just-missed sentence"
    );

    // Restore exact snapshot ghost_due_at before checking retry invariance.
    sqlx::query(
        "UPDATE user_progress
         SET ghost_due_at = $3
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .bind(snapshot.3)
    .execute(&pool)
    .await
    .unwrap();

    // 5. Submit an in-session retry with the correct answer for retry_sentence.
    let retry_input = bunamateur::wanikani::strip_ruby_markup(&retry_sentence.answer);
    let retry_resp: Value = client
        .post(format!("{}/reviews/submit", base))
        .header("X-CSRF-Token", &csrf)
        .json(&json!({
            "grammar_id": grammar_id,
            "sentence_id": retry_sentence.id,
            "user_input": retry_input,
            "mode": "retry",
            "is_ghost": false,
            "near_miss_attempts": 0
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(retry_resp["correct"], Value::Bool(true));
    assert!(retry_resp["review_log_id"].is_null());
    assert!(retry_resp["reviews_due"].is_null());

    let after_retry: ProgressSnapshot = sqlx::query_as(
        "SELECT srs_stage, next_review_at, ghost_level, ghost_due_at,
                correct_count, incorrect_count, streak
         FROM user_progress
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        after_retry, snapshot,
        "in-session retry must not alter user_progress"
    );

    let (retry_log_id, logged_sentence_id, logged_prev_srs, logged_prev_ghost): (
        i64,
        Option<i64>,
        Option<i32>,
        Option<i32>,
    ) = sqlx::query_as(
        "SELECT id, sentence_id, previous_srs_stage, previous_ghost_level
         FROM review_logs
         WHERE user_id = $1 AND grammar_id = $2 AND mode = 'retry'",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(logged_sentence_id, Some(retry_sentence.id));
    assert_eq!(logged_prev_srs, None);
    assert_eq!(logged_prev_ghost, None);

    let dash = compute_dashboard(&pool, user_id).await.unwrap();
    assert_eq!(
        dash.today_reviews, 1,
        "retry log must not double-count today_reviews"
    );
    let analytics = compute_study_analytics(&pool, user_id, 14).await.unwrap();
    assert_eq!(
        analytics.total_reviews_all_time, 1,
        "retry log must not count toward study analytics totals"
    );

    // 6a. Attempting to undo the retry log row must fail and leave it intact.
    let undo_retry = client
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf)
        .json(&json!({
            "grammar_id": grammar_id,
            "previous_srs_stage": 2,
            "previous_ghost_level": 0,
            "review_log_id": retry_log_id
        }))
        .send()
        .await
        .unwrap();
    assert!(
        undo_retry.status() == StatusCode::BAD_REQUEST
            || undo_retry.status() == StatusCode::NOT_FOUND,
        "undo on retry log must return 400/404, got {}",
        undo_retry.status()
    );
    let retry_still_there: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM review_logs WHERE id = $1 AND mode = 'retry'")
            .bind(retry_log_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(retry_still_there, 1);

    // 6b. Undoing the original miss restores pre-miss srs_stage = 2, ghost_level = 0.
    let undo_miss = client
        .post(format!("{}/reviews/undo", base))
        .header("X-CSRF-Token", &csrf)
        .json(&json!({
            "grammar_id": grammar_id,
            "previous_srs_stage": 2,
            "previous_ghost_level": 0,
            "review_log_id": miss_log_id
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(undo_miss.status(), StatusCode::OK);
    let restored: (i32, i32) = sqlx::query_as(
        "SELECT srs_stage, ghost_level FROM user_progress WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(restored, (2, 0));

    server.abort();
}

#[tokio::test]
async fn test_reading_passages_phrases_caching_and_recent_grammar() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool).await.expect("seed should succeed");

    let user_a = insert_plain_user(&pool, "reading_a", true).await;
    let user_b = insert_plain_user(&pool, "reading_b", true).await;

    let te_iru_id: i64 = sqlx::query_scalar("SELECT id FROM grammar_points WHERE slug = 'te-iru'")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Give User A known WaniKani kanji covering 勉強 and a few other passage 1 kanji, plus a
    // bare-noun vocab level on 勉強 (distinct from kanji 勉=12 and 強=7) so we can verify
    // per-user wk_readiness_pct, bare-noun suru fallback, and wk_known.
    for (idx, (ch, level)) in [("勉", 12), ("強", 7), ("毎", 5), ("日", 2)]
        .into_iter()
        .enumerate()
    {
        sqlx::query(
            "INSERT INTO wk_subjects (user_id, subject_id, subject_type, characters, level, srs_stage)
             VALUES ($1, $2, 'kanji', $3, $4, 5)",
        )
        .bind(user_a)
        .bind(1000 + idx as i64)
        .bind(ch)
        .bind(level)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO wk_subjects (user_id, subject_id, subject_type, characters, level, srs_stage)
         VALUES ($1, 2000, 'vocabulary', '勉強', 15, 5)",
    )
    .bind(user_a)
    .execute(&pool)
    .await
    .unwrap();

    // Give User A SRS progress and a recent non-retry review on te-iru.
    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, srs_stage, ghost_level, correct_count, incorrect_count, streak)
         VALUES ($1, $2, 3, 0, 2, 0, 2)",
    )
    .bind(user_a)
    .bind(te_iru_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO review_logs (user_id, grammar_id, correct, mode, reviewed_at)
         VALUES ($1, $2, TRUE, 'review', NOW() - INTERVAL '2 days')",
    )
    .bind(user_a)
    .bind(te_iru_id)
    .execute(&pool)
    .await
    .unwrap();

    let hits_before_a = reading_passage_cache_hits();
    let passages_a = list_reading_passages(&pool, user_a).await.unwrap();
    assert!(!passages_a.is_empty());

    let hits_before_b = reading_passage_cache_hits();
    let passages_b = list_reading_passages(&pool, user_b).await.unwrap();
    let hits_after_b = reading_passage_cache_hits();

    assert!(
        hits_after_b >= hits_before_b + passages_b.len(),
        "expected cache hits for every passage on User B call (before_a={hits_before_a}, before_b={hits_before_b}, after_b={hits_after_b}, count={})",
        passages_b.len()
    );

    let p1_a = &passages_a[0];
    let p1_b = &passages_b[0];

    // User-specific WK readiness must not leak across cached entries.
    assert!(p1_a.wk_readiness_pct > 0);
    assert_eq!(p1_b.wk_readiness_pct, 0);

    // Passage 1 phrases include a single 勉強している phrase with lemma 勉強する and a ている note.
    let benkyo_a = p1_a
        .phrases
        .iter()
        .find(|p| p.surface == "勉強している")
        .expect("User A passage 1 should contain 勉強している phrase");
    assert_eq!(benkyo_a.lemma, "勉強する");
    assert_eq!(benkyo_a.lemma_reading, "べんきょうする");
    assert!(benkyo_a.wk_known);
    assert_eq!(benkyo_a.wk_level, Some(15));
    assert!(
        benkyo_a.grammar_notes.iter().any(|n| n.contains("ている")),
        "expected ている grammar note on 勉強している, got {:?}",
        benkyo_a.grammar_notes
    );

    let benkyo_b = p1_b
        .phrases
        .iter()
        .find(|p| p.surface == "勉強している")
        .expect("User B passage 1 should contain 勉強している phrase");
    assert_eq!(benkyo_b.lemma, "勉強する");
    assert!(!benkyo_b.wk_known, "User B wk_known must not leak from User A");
    assert_eq!(benkyo_b.wk_level, None, "User B wk_level must not leak from User A");

    // detected_grammar marks te-iru as studied_recently and srs_stage = 3 only for User A.
    let te_iru_a = p1_a
        .detected_grammar
        .iter()
        .find(|g| g.grammar_id == te_iru_id)
        .expect("passage 1 should detect te-iru for User A");
    assert!(te_iru_a.studied_recently);
    assert_eq!(te_iru_a.srs_stage, 3);

    let te_iru_b = p1_b
        .detected_grammar
        .iter()
        .find(|g| g.grammar_id == te_iru_id)
        .expect("passage 1 should detect te-iru for User B");
    assert!(
        !te_iru_b.studied_recently,
        "User B studied_recently must not leak from User A"
    );
    assert_eq!(
        te_iru_b.srs_stage, 0,
        "User B srs_stage must not leak from User A"
    );

    // Retry-only or stale (>14d) review logs must not mark studied_recently = true.
    let user_c = insert_plain_user(&pool, "reading_c", true).await;
    sqlx::query(
        "INSERT INTO review_logs (user_id, grammar_id, correct, mode, reviewed_at)
         VALUES ($1, $2, TRUE, 'retry', NOW() - INTERVAL '1 day'),
                ($1, $2, TRUE, 'review', NOW() - INTERVAL '15 days')",
    )
    .bind(user_c)
    .bind(te_iru_id)
    .execute(&pool)
    .await
    .unwrap();
    let passages_c = list_reading_passages(&pool, user_c).await.unwrap();
    let te_iru_c = passages_c[0]
        .detected_grammar
        .iter()
        .find(|g| g.grammar_id == te_iru_id)
        .expect("passage 1 should detect te-iru for User C");
    assert!(
        !te_iru_c.studied_recently,
        "retry or >14d reviews must not set studied_recently"
    );
}

#[tokio::test]
async fn test_onboarding_tested_placement_ordering_and_rerun_preservation() {
    let _db_guard = DB_TEST_LOCK.lock().await;
    let pool = reset_and_connect_test_db().await;
    run_migrations(&pool)
        .await
        .expect("migrations should succeed");
    seed_content(&pool).await.expect("seed should succeed");

    let cipher = TokenCipher::from_key_str(TEST_ENCRYPTION_KEY).unwrap();
    let security = SecurityConfig {
        allowed_origins: vec!["https://app.bunamateur.test".to_string()],
        cookie_secure: false,
        session_ttl_days: 7,
        trust_proxy: false,
        rate_limits: RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 20,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 20,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 200,
                window: Duration::from_secs(60),
            },
        },
    };
    let state = AppState::from_pool_with_config(pool.clone(), cipher, security)
        .await
        .unwrap();
    let app = build_test_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let base = format!("http://{}/api", addr);

    // Register User N3
    let client_n3 = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let reg_n3: Value = client_n3
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "placement_n3@example.com",
            "username": "placement_n3",
            "password": "super-secret-password-1"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let user_n3 = reg_n3["user"]["id"].as_i64().unwrap();
    let csrf_n3 = reg_n3["csrf_token"].as_str().unwrap().to_string();

    // 1. GET /api/onboarding/placement returns cloze metadata for all 12 items
    let placement: Vec<Value> = client_n3
        .get(format!("{}/onboarding/placement", base))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(placement.len(), 12);
    let by_slug = |slug: &str| -> &Value {
        placement
            .iter()
            .find(|item| item["slug"].as_str() == Some(slug))
            .unwrap_or_else(|| panic!("missing placement item for {slug}"))
    };
    for item in &placement {
        assert!(
            item["sentence_id"].as_i64().unwrap_or(0) > 0,
            "sentence_id must be > 0 for {item}"
        );
        let jp_before = item["jp_before"].as_str().unwrap_or("");
        let jp_after = item["jp_after"].as_str().unwrap_or("");
        assert!(
            !jp_before.is_empty() || !jp_after.is_empty(),
            "at least one of jp_before/jp_after must be non-empty for {item}"
        );
        assert!(
            item.get("hint").and_then(|v| v.as_str()).is_some(),
            "hint string must be present for {item}"
        );
    }

    let te_iru = by_slug("te-iru");
    let te_oku = by_slug("te-oku");
    let tame_ni = by_slug("tame-ni");
    let okage_de = by_slug("okage-de");
    let wake_dewa_nai = by_slug("wake-dewa-nai");
    let noni = by_slug("noni");

    let gid = |v: &Value| v["grammar_id"].as_i64().unwrap();
    let sid = |v: &Value| v["sentence_id"].as_i64().unwrap();

    // 2. POST /api/onboarding/placement/check grading checks
    let missing_csrf = client_n3
        .post(format!("{}/onboarding/placement/check", base))
        .json(&json!({
            "grammar_id": gid(okage_de),
            "sentence_id": sid(okage_de),
            "user_input": "おかげで"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(missing_csrf.status(), StatusCode::FORBIDDEN);

    let too_long = client_n3
        .post(format!("{}/onboarding/placement/check", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "grammar_id": gid(okage_de),
            "sentence_id": sid(okage_de),
            "user_input": "あ".repeat(201)
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(too_long.status(), StatusCode::BAD_REQUEST);

    let check_correct: Value = client_n3
        .post(format!("{}/onboarding/placement/check", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "grammar_id": gid(okage_de),
            "sentence_id": sid(okage_de),
            "user_input": "おかげで"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(check_correct["outcome"], "correct");
    assert_eq!(check_correct["expected_answer"], "おかげで");

    let check_almost: Value = client_n3
        .post(format!("{}/onboarding/placement/check", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "grammar_id": gid(te_iru),
            "sentence_id": sid(te_iru),
            "user_input": "ていました"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(check_almost["outcome"], "almost");
    assert!(
        check_almost["expected_answer"].is_null(),
        "almost outcome must not spoil expected_answer: {check_almost}"
    );

    let check_incorrect: Value = client_n3
        .post(format!("{}/onboarding/placement/check", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "grammar_id": gid(wake_dewa_nai),
            "sentence_id": sid(wake_dewa_nai),
            "user_input": "ちがう"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(check_incorrect["outcome"], "incorrect");
    assert!(
        check_incorrect["expected_answer"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "incorrect outcome must include expected_answer: {check_incorrect}"
    );

    // 3. Complete onboarding for User N3 with tested placement_answers
    let done_n3: Value = client_n3
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "study_path": "JLPT Core",
            "placement_jlpt": "N5",
            "daily_goal": 20,
            "known_grammar_ids": [],
            "placement_answers": [
                {
                    "grammar_id": gid(okage_de),
                    "sentence_id": sid(okage_de),
                    "user_input": "おかげで",
                    "attempts": 1
                },
                {
                    "grammar_id": gid(te_oku),
                    "sentence_id": sid(te_oku),
                    "user_input": "ておきます",
                    "attempts": 2
                },
                {
                    "grammar_id": gid(te_iru),
                    "sentence_id": sid(te_iru),
                    "user_input": "ていました",
                    "attempts": 2
                },
                {
                    "grammar_id": gid(wake_dewa_nai),
                    "sentence_id": sid(wake_dewa_nai),
                    "user_input": "ちがう",
                    "attempts": 1
                },
                {
                    "grammar_id": gid(tame_ni),
                    "sentence_id": sid(tame_ni),
                    "user_input": "   ",
                    "attempts": 1
                }
            ]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(done_n3["placement_jlpt"], "N3");

    let stage_of = |uid: i64, grammar_id: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i32>(
                "SELECT srs_stage FROM user_progress WHERE user_id = $1 AND grammar_id = $2",
            )
            .bind(uid)
            .bind(grammar_id)
            .fetch_optional(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(stage_of(user_n3, gid(okage_de)).await, Some(5));
    assert_eq!(stage_of(user_n3, gid(te_oku)).await, Some(4));
    assert_eq!(stage_of(user_n3, gid(te_iru)).await, Some(2));
    assert_eq!(stage_of(user_n3, gid(wake_dewa_nai)).await, Some(1));
    assert_eq!(stage_of(user_n3, gid(tame_ni)).await, None);

    let queue_n3 = build_review_queue(&pool, user_n3, "lesson", None, 10)
        .await
        .unwrap();
    assert!(!queue_n3.is_empty());
    assert_eq!(
        queue_n3[0].jlpt_level, "N3",
        "placed N3 learner lesson queue must start with N3"
    );
    assert!(
        queue_n3.iter().all(|q| q.grammar_id != gid(okage_de)),
        "stage-5 okage-de must not appear in lesson queue"
    );

    // 4. Register User N5 (all answers wrong on N3 items)
    let client_n5 = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let reg_n5: Value = client_n5
        .post(format!("{}/auth/register", base))
        .json(&json!({
            "email": "placement_n5@example.com",
            "username": "placement_n5",
            "password": "super-secret-password-1"
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let user_n5 = reg_n5["user"]["id"].as_i64().unwrap();
    let csrf_n5 = reg_n5["csrf_token"].as_str().unwrap().to_string();

    let n3_items: Vec<&Value> = placement
        .iter()
        .filter(|item| item["jlpt_level"].as_str() == Some("N3"))
        .collect();
    assert_eq!(n3_items.len(), 3);
    let wrong_n3_answers: Vec<Value> = n3_items
        .iter()
        .map(|item| {
            json!({
                "grammar_id": gid(item),
                "sentence_id": sid(item),
                "user_input": "ちがう",
                "attempts": 1
            })
        })
        .collect();

    let done_n5: Value = client_n5
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_n5)
        .json(&json!({
            "study_path": "JLPT Core",
            "placement_jlpt": "N3",
            "daily_goal": 20,
            "known_grammar_ids": [],
            "placement_answers": wrong_n3_answers
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(done_n5["placement_jlpt"], "N5");
    for item in n3_items {
        assert_eq!(
            stage_of(user_n5, gid(item)).await,
            Some(1),
            "failed N3 placement item must be stage 1, never Guru I"
        );
    }

    let queue_n5 = build_review_queue(&pool, user_n5, "lesson", None, 10)
        .await
        .unwrap();
    assert!(!queue_n5.is_empty());
    assert_eq!(
        queue_n5[0].jlpt_level, "N5",
        "N5 learner lesson queue must start with N5"
    );

    // 5. Re-running onboarding preserves existing progress > 0
    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, srs_stage, next_review_at)
         VALUES ($1, $2, 7, NOW() + INTERVAL '14 days')
         ON CONFLICT (user_id, grammar_id) DO UPDATE SET srs_stage = 7",
    )
    .bind(user_n3)
    .bind(gid(noni))
    .execute(&pool)
    .await
    .unwrap();

    client_n3
        .post(format!("{}/onboarding/reset", base))
        .header("X-CSRF-Token", &csrf_n3)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let rerun_n3_wrong: Value = client_n3
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "study_path": "JLPT Core",
            "placement_jlpt": "N5",
            "daily_goal": 20,
            "known_grammar_ids": [],
            "placement_answers": [
                {
                    "grammar_id": gid(okage_de),
                    "sentence_id": sid(okage_de),
                    "user_input": "ちがう",
                    "attempts": 1
                },
                {
                    "grammar_id": gid(noni),
                    "sentence_id": sid(noni),
                    "user_input": "ちがう",
                    "attempts": 1
                }
            ]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rerun_n3_wrong["placement_jlpt"], "N5");
    assert_eq!(
        stage_of(user_n3, gid(okage_de)).await,
        Some(5),
        "re-running onboarding must not lower stage-5 progress"
    );
    assert_eq!(
        stage_of(user_n3, gid(noni)).await,
        Some(7),
        "re-running onboarding must not lower stage-7 progress"
    );

    // Also rerun with fresh empty answers
    client_n3
        .post(format!("{}/onboarding/reset", base))
        .header("X-CSRF-Token", &csrf_n3)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    client_n3
        .post(format!("{}/onboarding/complete", base))
        .header("X-CSRF-Token", &csrf_n3)
        .json(&json!({
            "study_path": "JLPT Core",
            "placement_jlpt": "N5",
            "daily_goal": 20,
            "known_grammar_ids": [],
            "placement_answers": []
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(stage_of(user_n3, gid(okage_de)).await, Some(5));
    assert_eq!(stage_of(user_n3, gid(noni)).await, Some(7));

    server.abort();
}
