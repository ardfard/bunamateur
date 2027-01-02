use bunamateur::db::{
    GrammarMutationError, SubmitOutcome, build_review_queue, complete_onboarding,
    compute_dashboard, load_gating_context, reset_grammar_progress, run_migrations, seed_content,
    start_lesson, submit_review_transaction,
};
use bunamateur::models::{CompleteOnboardingRequest, ReviewAnswer};
use chrono::Utc;
use sqlx::{PgPool, postgres::PgPoolOptions};

const DEFAULT_TEST_DATABASE_URL: &str = "postgres://ardfard@127.0.0.1:5432/bunamateur_test";

async fn fresh_pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| DEFAULT_TEST_DATABASE_URL.to_string());
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .unwrap();
    sqlx::query("DROP SCHEMA IF EXISTS public CASCADE")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("CREATE SCHEMA public")
        .execute(&pool)
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();
    seed_content(&pool).await.unwrap();
    pool
}

async fn insert_user(pool: &PgPool, name: &str) -> i64 {
    // users: email, username, password_hash are the only NOT NULL columns without defaults (0002).
    sqlx::query_scalar(
        "INSERT INTO users (email, username, password_hash) VALUES ($1, $2, 'x') RETURNING id",
    )
    .bind(format!("{name}@example.com"))
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A placed point with exactly one existing (seeded) prerequisite: (dependent_id, prereq_slug, prereq_id).
async fn pick_gated_pair(pool: &PgPool) -> (i64, String, i64) {
    sqlx::query_as(
        "SELECT d.id, p.slug, p.id
         FROM grammar_points d
         JOIN grammar_points p ON p.slug = ANY(d.prerequisites)
         WHERE cardinality(d.prerequisites) = 1
         ORDER BY d.sort_order NULLS LAST, d.id
         LIMIT 1",
    )
    .fetch_one(pool)
    .await
    .expect("curriculum must contain a point with one seeded prerequisite")
}

async fn set_stage(pool: &PgPool, user: i64, gid: i64, stage: i32) {
    sqlx::query(
        "INSERT INTO user_progress (user_id, grammar_id, srs_stage) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, grammar_id) DO UPDATE SET srs_stage = EXCLUDED.srs_stage",
    )
    .bind(user)
    .bind(gid)
    .bind(stage)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn test_curriculum_gating_end_to_end() {
    let pool = fresh_pool().await;
    let user = insert_user(&pool, "gater").await;
    let (dep_id, _prereq_slug, prereq_id) = pick_gated_pair(&pool).await;

    // --- Task 5: context + sticky max_srs_stage ---
    let ctx = load_gating_context(&pool, user).await.unwrap();
    assert!(
        ctx.status_for(dep_id).is_locked(),
        "fresh user: dependent locked"
    );

    set_stage(&pool, user, prereq_id, 5).await;
    assert!(
        !load_gating_context(&pool, user)
            .await
            .unwrap()
            .status_for(dep_id)
            .is_locked()
    );

    set_stage(&pool, user, prereq_id, 3).await; // demotion
    let max: i32 = sqlx::query_scalar(
        "SELECT max_srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2",
    )
    .bind(user)
    .bind(prereq_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(max, 5, "max_srs_stage must not drop on demotion");
    assert!(
        !load_gating_context(&pool, user)
            .await
            .unwrap()
            .status_for(dep_id)
            .is_locked(),
        "sticky unlock"
    );

    reset_grammar_progress(&pool, user, prereq_id)
        .await
        .unwrap();
    assert!(
        load_gating_context(&pool, user)
            .await
            .unwrap()
            .status_for(dep_id)
            .is_locked(),
        "reset re-locks"
    );

    // --- Task 6: enforcement ---
    // prereq is reset (stage 0, max 0) => dependent locked.
    let queue = build_review_queue(&pool, user, "lesson", None, 10_000)
        .await
        .unwrap();
    assert!(
        queue.iter().all(|q| q.grammar_id != dep_id),
        "locked point must not be queued"
    );
    assert!(
        queue.iter().any(|q| q.grammar_id == prereq_id),
        "prereq itself is learnable"
    );

    let dash = compute_dashboard(&pool, user).await.unwrap();
    let unique_queued: std::collections::HashSet<i64> =
        queue.iter().map(|q| q.grammar_id).collect();
    assert_eq!(dash.lessons_available as usize, unique_queued.len());
    assert!(dash.locked_lessons > 0);

    let next_due = Utc::now();
    match start_lesson(&pool, user, dep_id, next_due).await {
        Err(GrammarMutationError::Locked(missing)) => assert!(!missing.is_empty()),
        other => panic!("expected Locked, got {other:?}"),
    }
    let stage: Option<i32> = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2",
    )
    .bind(user)
    .bind(dep_id)
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        stage.is_none(),
        "locked start must not create a progress row"
    );

    match submit_review_transaction(
        &pool,
        user,
        dep_id,
        "lesson",
        false,
        true,
        &ReviewAnswer::default(),
        Utc::now(),
    )
    .await
    .unwrap()
    {
        SubmitOutcome::Locked(missing) => assert!(!missing.is_empty()),
        _ => panic!("expected Locked on stage-0 submit"),
    }
    let stage: Option<i32> = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2",
    )
    .bind(user)
    .bind(dep_id)
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        stage.is_none(),
        "locked submit must not start the point (nor leave a placeholder row)"
    );

    // Started point with unmet prereq still reviews.
    set_stage(&pool, user, dep_id, 1).await;
    assert!(matches!(
        submit_review_transaction(
            &pool,
            user,
            dep_id,
            "review",
            false,
            true,
            &ReviewAnswer::default(),
            Utc::now()
        )
        .await
        .unwrap(),
        SubmitOutcome::Applied { .. }
    ));
    assert!(
        start_lesson(&pool, user, dep_id, Utc::now()).await.is_ok(),
        "start on an already-started point is not gated"
    );

    // Seeding a planned prereq: simulate by pointing another unstarted point at a seeded slug.
    let other_dep: i64 = sqlx::query_scalar(
        "SELECT id FROM grammar_points WHERE cardinality(prerequisites) = 0 AND id <> $1 AND id <> $2
         ORDER BY sort_order NULLS LAST, id LIMIT 1",
    )
    .bind(dep_id)
    .bind(prereq_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let prereq_slug: String = sqlx::query_scalar("SELECT slug FROM grammar_points WHERE id=$1")
        .bind(prereq_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE grammar_points SET prerequisites = ARRAY[$1] WHERE id = $2")
        .bind(&prereq_slug)
        .bind(other_dep)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        load_gating_context(&pool, user)
            .await
            .unwrap()
            .status_for(other_dep)
            .is_locked(),
        "a newly seeded prerequisite locks an unstarted dependent"
    );
    // Started dependent (dep_id, stage >= 1) is not in the Learn New queue and still submits
    // (asserted above).
    let queue = build_review_queue(&pool, user, "lesson", None, 10_000)
        .await
        .unwrap();
    assert!(queue.iter().all(|q| q.grammar_id != other_dep));

    // --- Placement: self-assessed known prerequisites unlock their dependents ---
    let placed = insert_user(&pool, "placed").await;
    let (p_dep, _p_slug, p_prereq) = pick_gated_pair(&pool).await;
    assert!(
        load_gating_context(&pool, placed)
            .await
            .unwrap()
            .status_for(p_dep)
            .is_locked(),
        "before placement the dependent is locked"
    );
    complete_onboarding(
        &pool,
        placed,
        &CompleteOnboardingRequest {
            study_path: "JLPT Core".to_string(),
            placement_jlpt: "N5".to_string(),
            daily_goal: Some(20),
            known_grammar_ids: vec![p_prereq],
            placement_answers: vec![],
        },
    )
    .await
    .unwrap();
    let placed_max: i32 = sqlx::query_scalar(
        "SELECT max_srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2",
    )
    .bind(placed)
    .bind(p_prereq)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(placed_max, 5, "placement marks known points at Guru I");
    assert!(
        !load_gating_context(&pool, placed)
            .await
            .unwrap()
            .status_for(p_dep)
            .is_locked(),
        "placement-known prerequisite unlocks the dependent"
    );
    let p_dep_has_sentences: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM grammar_sentences WHERE grammar_id = $1)")
            .bind(p_dep)
            .fetch_one(&pool)
            .await
            .unwrap();
    if p_dep_has_sentences {
        let queue = build_review_queue(&pool, placed, "lesson", None, 10_000)
            .await
            .unwrap();
        assert!(
            queue.iter().any(|q| q.grammar_id == p_dep),
            "unlocked dependent is offered in Learn New"
        );
    } else {
        eprintln!("placement: dependent {p_dep} has no sentences; asserted unlock only");
    }

    // --- Content check: no point is permanently locked ---
    // Simulate a learner who gurus everything Learn New offers until nothing is left.
    let learner = insert_user(&pool, "learner").await;
    let mut rounds = 0;
    loop {
        let queue = build_review_queue(&pool, learner, "lesson", None, 10_000)
            .await
            .unwrap();
        if queue.is_empty() {
            break;
        }
        rounds += 1;
        assert!(
            rounds <= 200,
            "learner simulation did not converge within 200 rounds"
        );
        let ids: std::collections::BTreeSet<i64> = queue.iter().map(|q| q.grammar_id).collect();
        for gid in ids {
            set_stage(&pool, learner, gid, 5).await;
        }
    }
    let dash = compute_dashboard(&pool, learner).await.unwrap();
    assert_eq!(
        dash.locked_lessons, 0,
        "every point must eventually unlock (no unsatisfiable prerequisite chains)"
    );
    if dash.lessons_available > 0 {
        eprintln!(
            "learner: {} unlocked stage-0 point(s) never queued (no sentences) after {rounds} rounds",
            dash.lessons_available
        );
    }

    // --- Migration 0013 backfill: max_srs_stage = GREATEST(max_srs_stage, srs_stage) ---
    let bf_user = insert_user(&pool, "backfill").await;
    set_stage(&pool, bf_user, prereq_id, 1).await;
    sqlx::query("ALTER TABLE user_progress DISABLE TRIGGER trg_user_progress_max_srs_stage")
        .execute(&pool)
        .await
        .unwrap();
    let simulate = sqlx::query(
        "UPDATE user_progress SET srs_stage = 7, max_srs_stage = 0
         WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(bf_user)
    .bind(prereq_id)
    .execute(&pool)
    .await;
    let backfill =
        sqlx::query("UPDATE user_progress SET max_srs_stage = GREATEST(max_srs_stage, srs_stage)")
            .execute(&pool)
            .await;
    // Re-enable before any assertion can fail.
    sqlx::query("ALTER TABLE user_progress ENABLE TRIGGER trg_user_progress_max_srs_stage")
        .execute(&pool)
        .await
        .unwrap();
    simulate.unwrap();
    backfill.unwrap();
    let bf_max: i32 = sqlx::query_scalar(
        "SELECT max_srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2",
    )
    .bind(bf_user)
    .bind(prereq_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bf_max, 7, "backfill raises max_srs_stage to srs_stage");

    // An older binary must still start after a rollback, when the database has a migration it
    // doesn't know.
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (9999, 'from a newer release', TRUE, ''::bytea, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    run_migrations(&pool).await.unwrap();
}
