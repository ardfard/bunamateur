use bunamateur::db::{
    GrammarMutationError, SubmitOutcome, build_review_queue, compute_dashboard,
    load_gating_context, reset_grammar_progress, run_migrations, seed_content, start_lesson,
    submit_review_transaction,
};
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

    match submit_review_transaction(&pool, user, dep_id, "lesson", false, true, Utc::now())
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
        submit_review_transaction(&pool, user, dep_id, "review", false, true, Utc::now())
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
}
