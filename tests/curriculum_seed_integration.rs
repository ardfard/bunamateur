use bunamateur::{
    curriculum::{curriculum_json, parse_curriculum},
    db::{run_migrations, seed_content, seed_content_with_curriculum},
};
use serde_json::{Value, json};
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
    pool
}

fn curriculum_value() -> Value {
    serde_json::from_str(curriculum_json()).unwrap()
}

#[tokio::test]
async fn test_unit_reseed_handles_n_swap_and_removed_units() {
    let pool = fresh_pool().await;
    seed_content(&pool).await.expect("initial seed");

    // (a) swap n between the first two units
    let mut v = curriculum_value();
    let units = v["units"].as_array_mut().unwrap();
    let (n0, n1) = (units[0]["n"].clone(), units[1]["n"].clone());
    let (id0, id1) = (
        units[0]["id"].as_str().unwrap().to_string(),
        units[1]["id"].as_str().unwrap().to_string(),
    );
    units[0]["n"] = n1.clone();
    units[1]["n"] = n0.clone();
    let swapped = parse_curriculum(&v.to_string()).unwrap();
    seed_content_with_curriculum(&pool, &swapped)
        .await
        .expect("n swap reseed must succeed");
    let got0: i32 = sqlx::query_scalar("SELECT n FROM units WHERE id = $1")
        .bind(&id0)
        .fetch_one(&pool)
        .await
        .unwrap();
    let got1: i32 = sqlx::query_scalar("SELECT n FROM units WHERE id = $1")
        .bind(&id1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(got0 as i64, n1.as_i64().unwrap());
    assert_eq!(got1 as i64, n0.as_i64().unwrap());

    // (b) a unit present in one seed and absent from the next is deleted
    let mut v = curriculum_value();
    v["units"].as_array_mut().unwrap().push(json!({
        "id": "u-test-extra", "n": 999, "level": "N5", "title": "Extra", "goal": "Extra",
        "sort_order": 999, "points": []
    }));
    let with_extra = parse_curriculum(&v.to_string()).unwrap();
    seed_content_with_curriculum(&pool, &with_extra)
        .await
        .expect("seed with extra unit");
    let present: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units WHERE id = 'u-test-extra'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(present, 1);
    seed_content(&pool)
        .await
        .expect("reseed without extra unit");
    let present: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units WHERE id = 'u-test-extra'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(present, 0, "removed unit must be deleted on reseed");
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        total as usize,
        curriculum_value()["units"].as_array().unwrap().len()
    );
}
