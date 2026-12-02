# Curriculum Gating + Curriculum Content Cleanup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use beads-superpowers:subagent-driven-development (recommended) or beads-superpowers:executing-plans to implement this plan task-by-task. Each Task becomes a bead (`bd create -t task --parent <epic-id>`). Steps within tasks use checkbox (`- [ ]`) syntax for human readability.

**Goal:** Lock unstarted grammar points until their curriculum prerequisites reach Guru I (sticky), and close the four curriculum-content beads (checksum, unit reseed, study-path copy, known-incorrect data).

**Architecture:** A pure `src/gating.rs` decides unlock status from a per-request `GatingContext` loaded by one query in `src/db.rs`; it is enforced in the Learn New queue, `POST /api/lessons/start`, the stage-0 branch of `submit_review_transaction`, and dashboard counts. `user_progress.max_srs_stage` (maintained by a monotonic trigger) makes unlocks sticky. Content fixes are local to `seed_content`, a new migration, `src/srs.rs` + `content/known_incorrect.json`, and the Dashboard copy.

**Tech Stack:** Rust 2024 (axum, sqlx/Postgres, serde_json, sha2), React + TypeScript (bun), Postgres migrations under `migrations/`.

**Spec:** `.internal/specs/2026-12-02-curriculum-gating-design.md` (brainstorm bead `bunamateur-3wu`, stress-tested).

## Global Constraints

- Unlock threshold: prerequisite `max_srs_stage >= 5` (Guru I). Planned/row-less prerequisite ⇒ met. **No** placement-level bypass.
- Gating applies only to starting a point (stage 0 → 1). `srs_stage >= 1` points are never gated. Cram is never gated.
- Locked responses: HTTP **409** with body `{ "error": "<message>", "missing_prereqs": [{ "slug": "...", "title": "..." }] }`.
- Gating is a pedagogical control, not an access-control boundary: do not change placement (`complete_onboarding`) or progress import paths to respect gating.
- Reset sets `max_srs_stage = 0`; undo does not touch `max_srs_stage`.
- `known_incorrect.json` must contain exactly the current 493 pairs; grading behavior unchanged.
- VCS: use `jj`, never raw `git`. Commit only when the user has authorized commits for this session; include the bead id in the message and end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Integration tests use `TEST_DATABASE_URL` (default `postgres://ardfard@127.0.0.1:5432/bunamateur_test`) and drop/recreate the `public` schema. Each new integration test **file** must contain exactly ONE `#[tokio::test]` (tests in one binary run in parallel and would clobber the shared schema; cargo runs test binaries sequentially).
- Quality gate: `make check` (frontend tests, frontend build, `cargo clippy --all-targets -- -D warnings`, `cargo test`).

## File Structure

| File | Responsibility | Tasks |
|---|---|---|
| `src/curriculum.rs` | expose embedded curriculum bytes | 1 |
| `src/db.rs` | checksum, seeding, gating context, queue/start/submit/dashboard enforcement, reset | 1, 2, 5, 6 |
| `migrations/0012_units_n_deferrable.sql` (new) | deferrable `units.n` uniqueness | 2 |
| `migrations/0013_user_progress_max_srs_stage.sql` (new) | sticky-unlock column + trigger | 5 |
| `content/known_incorrect.json` (new) | known-wrong (wrong, correct) pairs | 3 |
| `src/srs.rs` | load/validate pairs; drop hardcoded list | 3 |
| `src/main.rs` / `src/db.rs::AppState::from_pool_with_config` | startup parse of pairs | 3 |
| `src/gating.rs` (new), `src/lib.rs` | pure unlock rule | 4 |
| `src/models.rs` | `locked`/`missing_prereqs` on summary+detail, `locked_lessons` on dashboard | 6 |
| `src/routes.rs` | 409 mapping for start + submit | 6 |
| `frontend/src/types.ts`, `frontend/src/api.ts` | new fields; 409 payload | 7 |
| `frontend/src/pages/DashboardPage.tsx` | relabel setting (8xu); ready/waiting counts | 7, 8 |
| `frontend/src/pages/GrammarPage.tsx`, `frontend/src/components/GrammarDetailModal.tsx`, `frontend/src/pages/ReviewPage.tsx`, `frontend/src/App.tsx` | lock badge, disabled start, empty state | 7 |
| `tests/curriculum_seed_integration.rs` (new) | tvo reseed tests | 2 |
| `tests/gating_integration.rs` (new) | f31 end-to-end tests | 5, 6 |
| `tests/postgres_integration.rs` | update `lessons_available` assertion | 6 |

Task order / dependencies: 1 → 2 → 3 → 8 are independent of each other; 4 → 5 → 6 → 7 are sequential. Task 6 depends on 2 (both edit `seed_content` area of `src/db.rs`; avoid parallel edits).

---

### Task 1: Hash curriculum.json in the content checksum (s4p)

**Files:**
- Modify: `src/curriculum.rs:9` (expose bytes)
- Modify: `src/db.rs:309-343` (`compute_curriculum_checksum`)
- Test: `src/db.rs` `#[cfg(test)] mod tests` (add; create module at end of file if none exists — check with `grep -n "mod tests" src/db.rs`)

**Interfaces:**
- Produces: `pub fn curriculum::curriculum_json() -> &'static str`; `pub fn db::compute_curriculum_checksum_with(curriculum_json: &str) -> (String, i32, i32)`; `compute_curriculum_checksum()` keeps its signature and delegates.

**Acceptance Criteria:**
- `compute_curriculum_checksum()` output changes when `content/curriculum.json` bytes change.
- Unit test proves two different curriculum strings yield different checksums and identical strings yield identical checksums.
- bunamateur-s4p closed noting the jlpt_level sync landed in bunamateur-b3l.

- [ ] **Step 1: Write the failing test** (in `src/db.rs` test module)

```rust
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
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test --lib checksum_changes_when_curriculum_json_changes`
Expected: compile error `cannot find function compute_curriculum_checksum_with` / `curriculum_json`.

- [ ] **Step 3: Implement**

In `src/curriculum.rs` after line 9:

```rust
/// Raw embedded `content/curriculum.json` (hashed into the content checksum).
pub fn curriculum_json() -> &'static str {
    CURRICULUM_JSON
}
```

In `src/db.rs` replace the function header and add the curriculum bytes right after the schema version:

```rust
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
    // ... existing loop body over `all`, SEED_PASSAGES, SEED_CONJUGATIONS unchanged ...
    (hex::encode(hasher.finalize()), all.len() as i32, total_sentences)
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --lib checksum_changes_when_curriculum_json_changes` → PASS. Then `cargo test` → all PASS.

- [ ] **Step 5: Close bead and commit**

```bash
bd close bunamateur-s4p --reason "jlpt_level sync landed in bunamateur-b3l; checksum now hashes content/curriculum.json (compute_curriculum_checksum_with + test)"
jj commit -m "fix(content): include curriculum.json in content checksum (bunamateur-s4p)" src/curriculum.rs src/db.rs
```

---

### Task 2: Robust unit reseed — deferrable n, delete removed units, advisory lock (tvo)

**Files:**
- Create: `migrations/0012_units_n_deferrable.sql`
- Modify: `src/db.rs:349-540` (`seed_content` → split into `seed_content` + `seed_content_with_curriculum`)
- Test: `tests/curriculum_seed_integration.rs` (new, one `#[tokio::test]`)

**Interfaces:**
- Produces: `pub async fn db::seed_content_with_curriculum(pool: &PgPool, curriculum: &Curriculum) -> Result<()>` (validates via `curriculum::validate_curriculum` then seeds); `seed_content(pool)` = load embedded + call it.
- Constant: `const SEED_ADVISORY_LOCK_KEY: i64 = 0x6275_6e61_6d61_7465; // "bunamate"`.

**Acceptance Criteria:**
- Reseeding with two units' `n` swapped succeeds and persists the swapped numbers.
- Reseeding after a unit is removed from the curriculum deletes that `units` row.
- The seed transaction holds `pg_advisory_xact_lock(SEED_ADVISORY_LOCK_KEY)`.
- Migration finds the `units(n)` unique constraint via `pg_constraint` (no hardcoded name) and recreates it as `units_n_unique UNIQUE (n) DEFERRABLE INITIALLY DEFERRED`.

- [ ] **Step 1: Write the failing integration test** `tests/curriculum_seed_integration.rs`

```rust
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
    let pool = PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
    sqlx::query("DROP SCHEMA IF EXISTS public CASCADE").execute(&pool).await.unwrap();
    sqlx::query("CREATE SCHEMA public").execute(&pool).await.unwrap();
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
    let (id0, id1) = (units[0]["id"].as_str().unwrap().to_string(), units[1]["id"].as_str().unwrap().to_string());
    units[0]["n"] = n1.clone();
    units[1]["n"] = n0.clone();
    let swapped = parse_curriculum(&v.to_string()).unwrap();
    seed_content_with_curriculum(&pool, &swapped).await.expect("n swap reseed must succeed");
    let got0: i32 = sqlx::query_scalar("SELECT n FROM units WHERE id = $1").bind(&id0).fetch_one(&pool).await.unwrap();
    let got1: i32 = sqlx::query_scalar("SELECT n FROM units WHERE id = $1").bind(&id1).fetch_one(&pool).await.unwrap();
    assert_eq!(got0 as i64, n1.as_i64().unwrap());
    assert_eq!(got1 as i64, n0.as_i64().unwrap());

    // (b) a unit present in one seed and absent from the next is deleted
    let mut v = curriculum_value();
    v["units"].as_array_mut().unwrap().push(json!({
        "id": "u-test-extra", "n": 999, "level": "N5", "title": "Extra", "goal": "Extra",
        "sort_order": 999, "points": []
    }));
    let with_extra = parse_curriculum(&v.to_string()).unwrap();
    seed_content_with_curriculum(&pool, &with_extra).await.expect("seed with extra unit");
    let present: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units WHERE id = 'u-test-extra'").fetch_one(&pool).await.unwrap();
    assert_eq!(present, 1);
    seed_content(&pool).await.expect("reseed without extra unit");
    let present: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units WHERE id = 'u-test-extra'").fetch_one(&pool).await.unwrap();
    assert_eq!(present, 0, "removed unit must be deleted on reseed");
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM units").fetch_one(&pool).await.unwrap();
    assert_eq!(total as usize, curriculum_value()["units"].as_array().unwrap().len());
}
```

If `parse_curriculum` rejects the extra unit because `Unit` requires fields like `dojo`/`reading`, add them to the `json!` literal with placeholder strings matching the `Unit` struct in `src/curriculum.rs:39`.

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test --test curriculum_seed_integration`
Expected: compile error `no function seed_content_with_curriculum` (after adding it, the swap assertion fails with a unique-violation error `units_n_key`).

- [ ] **Step 3: Write migration** `migrations/0012_units_n_deferrable.sql`

```sql
-- Make units.n uniqueness deferrable so a reseed can swap unit numbers inside one transaction.
DO $$
DECLARE
    con_name TEXT;
BEGIN
    SELECT c.conname INTO con_name
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY (c.conkey)
    WHERE t.relname = 'units'
      AND c.contype = 'u'
      AND array_length(c.conkey, 1) = 1
      AND a.attname = 'n';
    IF con_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE units DROP CONSTRAINT %I', con_name);
    END IF;
END $$;

ALTER TABLE units
    ADD CONSTRAINT units_n_unique UNIQUE (n) DEFERRABLE INITIALLY DEFERRED;
```

- [ ] **Step 4: Refactor `seed_content`** in `src/db.rs`

```rust
const SEED_ADVISORY_LOCK_KEY: i64 = 0x6275_6e61_6d61_7465; // "bunamate"

pub async fn seed_content(pool: &PgPool) -> Result<()> {
    let curriculum = crate::curriculum::load_curriculum()?;
    seed_content_with_curriculum(pool, &curriculum).await
}

/// Seeds shared content using the given curriculum (validated first). Tests inject modified curricula.
pub async fn seed_content_with_curriculum(pool: &PgPool, curriculum: &Curriculum) -> Result<()> {
    let all_grammar = all_seed_grammar();
    let seeded_slugs: HashSet<&str> = all_grammar.iter().map(|g| g.slug).collect();
    if let Err(errors) = crate::curriculum::validate_curriculum(curriculum, &seeded_slugs) {
        anyhow::bail!(
            "Curriculum validation failed during seed_content ({} error(s)):\n{}",
            errors.len(),
            errors.join("\n")
        );
    }
    // ... existing body from `let (checksum, ...)` onward, with `curriculum.` instead of the local ...
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEED_ADVISORY_LOCK_KEY)
        .execute(&mut *tx)
        .await?;
    // ... grammar upserts, unit upserts, placement, unplacing, sketch level sync (unchanged) ...

    // Remove units no longer present in the curriculum (after placement/unplacing so no FK refs remain).
    let unit_ids: Vec<&str> = curriculum.units.iter().map(|u| u.id.as_str()).collect();
    sqlx::query("DELETE FROM units WHERE NOT (id = ANY($1))")
        .bind(&unit_ids)
        .execute(&mut *tx)
        .await?;
    // ... content_versions upsert + tx.commit() unchanged ...
}
```

`validate_curriculum` (`src/curriculum.rs:137`) returns `Result<(), Vec<String>>` and already includes the JLPT level check against the seed catalog — it is exactly what `load_and_validate_curriculum` runs today. Remove the now-unused `load_and_validate_curriculum` import only if nothing else uses it (clippy will tell you). Also update the comment at `src/db.rs:444` to: `// Gating: a prerequisite slug with no grammar_points row (planned) counts as met; see src/gating.rs.`

- [ ] **Step 5: Run tests**

Run: `cargo test --test curriculum_seed_integration` → PASS. Run `cargo test` → PASS (existing `postgres_integration` still seeds 25 units).

- [ ] **Step 6: Close bead and commit**

```bash
bd close bunamateur-tvo --reason "units.n deferrable (0012), removed units deleted on reseed, seed serialized with advisory lock; tests/curriculum_seed_integration.rs"
jj commit -m "fix(seed): handle unit renumbering and removal on reseed (bunamateur-tvo)" migrations/0012_units_n_deferrable.sql src/db.rs tests/curriculum_seed_integration.rs
```

---

### Task 3: Move known-incorrect forms to content/known_incorrect.json (j9b)

**Files:**
- Create: `content/known_incorrect.json`
- Create (scratch, not committed): `$SCRATCH/extract_known_incorrect.py`
- Modify: `src/srs.rs:1955-2513` (remove `KNOWN_INCORRECT_FORMS`, rewrite `is_known_incorrect_form`), add loader + tests
- Modify: `src/db.rs:106` (`AppState::from_pool_with_config` calls `crate::srs::init_known_incorrect()?` before `seed_content`)

**Interfaces:**
- Produces: `pub fn srs::init_known_incorrect() -> anyhow::Result<()>`; private `fn known_incorrect_pairs() -> &'static [(String, String)]` (normalized). `is_known_incorrect_form(norm_in: &str, targets: &[String]) -> bool` keeps its signature.

**Acceptance Criteria:**
- `KNOWN_INCORRECT_FORMS` no longer exists in `src/srs.rs`; pairs live in `content/known_incorrect.json` grouped with their former comments as `label`/`note`.
- File parses to exactly 493 pairs; parsing rejects empty strings, duplicate pairs, and `wrong == correct` after normalization.
- Startup fails (error, not panic during a review) if the file is invalid.
- Every `correct` form matches a seed sentence answer/alt after normalization, or the orphan list is reported to the user before closing the bead.
- All pre-existing `src/srs.rs` tests pass unchanged.

- [ ] **Step 1: Extract the list** — write `$SCRATCH/extract_known_incorrect.py` (`$SCRATCH` = this session's scratchpad dir):

```python
import json, re, sys
src = open(sys.argv[1], encoding="utf-8").read().splitlines()
start = next(i for i, l in enumerate(src) if l.startswith("const KNOWN_INCORRECT_FORMS"))
end = next(i for i in range(start, len(src)) if src[i].startswith("];"))
groups, cur, pending_comments = [], None, []
pair_re = re.compile(r'^\s*\("((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)"\),\s*(?://\s*(.*))?$')
for line in src[start + 1:end]:
    s = line.strip()
    if not s:
        continue
    if s.startswith("//"):
        pending_comments.append(s[2:].strip())
        continue
    m = pair_re.match(line)
    if not m:
        raise SystemExit(f"unparsed line: {line!r}")
    if pending_comments or cur is None:
        label = pending_comments[0] if pending_comments else "Counter sound changes"
        note = " ".join(pending_comments[1:]) or None
        cur = {"label": label, "pairs": []}
        if note:
            cur["note"] = note
        groups.append(cur)
        pending_comments = []
    pair = {"wrong": m.group(1), "correct": m.group(2)}
    if m.group(3):
        pair["note"] = m.group(3)
    cur["pairs"].append(pair)
total = sum(len(g["pairs"]) for g in groups)
print(f"groups={len(groups)} pairs={total}", file=sys.stderr)
json.dump({"groups": groups}, sys.stdout, ensure_ascii=False, indent=2)
print()
```

Run: `python3 -I $SCRATCH/extract_known_incorrect.py src/srs.rs > content/known_incorrect.json`
Expected stderr: `pairs=493`. If any line is reported unparsed, extend the regex — do not hand-drop pairs.

- [ ] **Step 2: Write failing tests** (in `src/srs.rs` test module)

```rust
#[test]
fn known_incorrect_json_parses_with_expected_count() {
    init_known_incorrect().expect("known_incorrect.json must parse and validate");
    assert_eq!(known_incorrect_pairs().len(), 493);
}

#[test]
fn known_incorrect_rejects_bad_pairs() {
    assert!(parse_known_incorrect(r#"{"groups":[{"label":"x","pairs":[{"wrong":"","correct":"a"}]}]}"#).is_err());
    assert!(parse_known_incorrect(r#"{"groups":[{"label":"x","pairs":[{"wrong":"あ","correct":"あ"}]}]}"#).is_err());
    assert!(parse_known_incorrect(r#"{"groups":[{"label":"x","pairs":[{"wrong":"い","correct":"あ"},{"wrong":"い","correct":"あ"}]}]}"#).is_err());
}

#[test]
fn known_incorrect_correct_forms_exist_in_seed_sentences() {
    use crate::seed_data_extra::{all_seed_grammar, sentences_for_grammar};
    let mut targets = std::collections::HashSet::new();
    for g in all_seed_grammar() {
        for s in sentences_for_grammar(g) {
            targets.insert(normalize_jp(s.answer));
            for alt in s.alt_answers {
                targets.insert(normalize_jp(alt));
            }
        }
    }
    let orphans: Vec<&String> = known_incorrect_pairs()
        .iter()
        .map(|(_, c)| c)
        .filter(|c| !targets.contains(*c))
        .collect();
    assert!(orphans.is_empty(), "known_incorrect correct forms with no seed sentence: {orphans:?}");
}
```

Run: `cargo test --lib known_incorrect` → FAIL (functions not defined).

- [ ] **Step 3: Implement loader** in `src/srs.rs` (replace the const and the old fn)

```rust
const KNOWN_INCORRECT_JSON: &str = include_str!("../content/known_incorrect.json");

#[derive(serde::Deserialize)]
struct KnownIncorrectFile {
    groups: Vec<KnownIncorrectGroup>,
}
#[derive(serde::Deserialize)]
struct KnownIncorrectGroup {
    #[allow(dead_code)]
    label: String,
    #[allow(dead_code)]
    #[serde(default)]
    note: Option<String>,
    pairs: Vec<KnownIncorrectPair>,
}
#[derive(serde::Deserialize)]
struct KnownIncorrectPair {
    wrong: String,
    correct: String,
    #[allow(dead_code)]
    #[serde(default)]
    note: Option<String>,
}

/// Known wrong readings/forms that must grade Incorrect (never typo forgiveness).
/// Source of truth: `content/known_incorrect.json`. Stored pre-normalized via `normalize_jp`.
static KNOWN_INCORRECT: OnceLock<Vec<(String, String)>> = OnceLock::new();

fn parse_known_incorrect(json: &str) -> anyhow::Result<Vec<(String, String)>> {
    let file: KnownIncorrectFile =
        serde_json::from_str(json).map_err(|e| anyhow::anyhow!("known_incorrect.json: {e}"))?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for group in file.groups {
        for p in group.pairs {
            let w = normalize_jp(&p.wrong);
            let c = normalize_jp(&p.correct);
            if w.is_empty() || c.is_empty() {
                anyhow::bail!("known_incorrect.json: empty form in pair ({:?}, {:?})", p.wrong, p.correct);
            }
            if w == c {
                anyhow::bail!("known_incorrect.json: wrong == correct after normalization: {:?}", p.wrong);
            }
            if !seen.insert((w.clone(), c.clone())) {
                anyhow::bail!("known_incorrect.json: duplicate pair ({:?}, {:?})", p.wrong, p.correct);
            }
            out.push((w, c));
        }
    }
    Ok(out)
}

/// Parse + validate at startup so a bad file fails boot, not a review.
pub fn init_known_incorrect() -> anyhow::Result<()> {
    if KNOWN_INCORRECT.get().is_none() {
        let pairs = parse_known_incorrect(KNOWN_INCORRECT_JSON)?;
        let _ = KNOWN_INCORRECT.set(pairs);
    }
    Ok(())
}

fn known_incorrect_pairs() -> &'static [(String, String)] {
    KNOWN_INCORRECT.get_or_init(|| {
        parse_known_incorrect(KNOWN_INCORRECT_JSON)
            .expect("known_incorrect.json validated at startup via init_known_incorrect")
    })
}

fn is_known_incorrect_form(norm_in: &str, targets: &[String]) -> bool {
    known_incorrect_pairs()
        .iter()
        .any(|(wrong, correct)| norm_in == wrong && targets.contains(correct))
}
```

Keep the explanatory `// Note:` comments that sit outside the array (lines ~2505-2507) next to `is_known_incorrect_form`. If the duplicate check trips on a genuine duplicate in the current Rust list, remove the duplicate from the JSON and expect count 493 minus duplicates — report the number in the bead close reason. `anyhow` and `serde` are already dependencies (check `Cargo.toml`); if `serde` derive is not enabled, use the same derive import the rest of the crate uses (`grep -n "derive(.*Deserialize" src/models.rs`).

In `src/db.rs` `from_pool_with_config`, before `run_migrations`:

```rust
crate::srs::init_known_incorrect()?;
```

- [ ] **Step 4: Run tests**

Run: `cargo test --lib known_incorrect` → first two PASS. If the orphan test fails, **stop and report the orphan list to the user** (spec: never silently remove). Then `cargo test --lib` → all existing srs tests PASS unchanged.

- [ ] **Step 5: Close bead and commit**

```bash
bd close bunamateur-j9b --reason "493 pairs moved to content/known_incorrect.json, validated at startup; srs tests unchanged"
jj commit -m "refactor(srs): move known-incorrect forms into content data (bunamateur-j9b)" content/known_incorrect.json src/srs.rs src/db.rs
```

---

### Task 4: Pure gating module

**Files:**
- Create: `src/gating.rs`
- Modify: `src/lib.rs` (add `pub mod gating;`)

**Interfaces:**
- Produces:
  ```rust
  pub const UNLOCK_STAGE: i32 = 5;
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
  pub struct MissingPrereq { pub slug: String, pub title: String }
  #[derive(Debug, Clone)]
  pub struct PrereqState { pub title: String, pub max_srs_stage: i32 }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum UnlockStatus { Unlocked, Locked { missing: Vec<MissingPrereq> } }
  pub fn unlock_status(prereqs: &[String], known: &HashMap<String, PrereqState>) -> UnlockStatus;
  #[derive(Debug, Clone, Default)]
  pub struct GatingContext { pub prereqs_by_id: HashMap<i64, Vec<String>>, pub states: HashMap<String, PrereqState> }
  impl GatingContext { pub fn status_for(&self, grammar_id: i64) -> UnlockStatus; }
  impl UnlockStatus { pub fn is_locked(&self) -> bool; pub fn missing(&self) -> &[MissingPrereq]; }
  ```

**Acceptance Criteria:**
- Point whose prerequisites are all planned (absent from `known`) ⇒ `Unlocked` (f31 acceptance).
- `max_srs_stage` 4 ⇒ locked; 5 and 12 ⇒ met.
- Mixed planned + unmet ⇒ `Locked` listing only the unmet slug(s), in prerequisite order.
- Unknown grammar id in `status_for` ⇒ `Unlocked`.

- [ ] **Step 1: Write module with tests first** (`src/gating.rs` — tests at bottom; implementation bodies `todo!()` initially)

```rust
//! Curriculum prerequisite gating: which unstarted grammar points may be started.
//!
//! Rule: a prerequisite is met when it has no grammar_points row (planned) or the user's
//! `max_srs_stage` on it is >= UNLOCK_STAGE (Guru I). Gating is a pedagogical control, not
//! an access-control boundary (placement and progress import may raise stages freely).

use std::collections::HashMap;

pub const UNLOCK_STAGE: i32 = 5;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MissingPrereq {
    pub slug: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct PrereqState {
    pub title: String,
    pub max_srs_stage: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockStatus {
    Unlocked,
    Locked { missing: Vec<MissingPrereq> },
}

impl UnlockStatus {
    pub fn is_locked(&self) -> bool {
        matches!(self, Self::Locked { .. })
    }
    pub fn missing(&self) -> &[MissingPrereq] {
        match self {
            Self::Unlocked => &[],
            Self::Locked { missing } => missing,
        }
    }
}

pub fn unlock_status(prereqs: &[String], known: &HashMap<String, PrereqState>) -> UnlockStatus {
    let missing: Vec<MissingPrereq> = prereqs
        .iter()
        .filter_map(|slug| {
            let state = known.get(slug)?; // planned (row-less) ⇒ met
            (state.max_srs_stage < UNLOCK_STAGE).then(|| MissingPrereq {
                slug: slug.clone(),
                title: state.title.clone(),
            })
        })
        .collect();
    if missing.is_empty() {
        UnlockStatus::Unlocked
    } else {
        UnlockStatus::Locked { missing }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GatingContext {
    pub prereqs_by_id: HashMap<i64, Vec<String>>,
    pub states: HashMap<String, PrereqState>,
}

impl GatingContext {
    pub fn status_for(&self, grammar_id: i64) -> UnlockStatus {
        match self.prereqs_by_id.get(&grammar_id) {
            Some(prereqs) => unlock_status(prereqs, &self.states),
            None => UnlockStatus::Unlocked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(entries: &[(&str, i32)]) -> HashMap<String, PrereqState> {
        entries
            .iter()
            .map(|(s, st)| (s.to_string(), PrereqState { title: format!("T-{s}"), max_srs_stage: *st }))
            .collect()
    }
    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn all_planned_prereqs_unlock() {
        assert_eq!(unlock_status(&v(&["masu-form", "hoshii"]), &known(&[])), UnlockStatus::Unlocked);
    }
    #[test]
    fn empty_prereqs_unlock() {
        assert_eq!(unlock_status(&[], &known(&[("a", 0)])), UnlockStatus::Unlocked);
    }
    #[test]
    fn guru_threshold() {
        assert!(unlock_status(&v(&["a"]), &known(&[("a", 4)])).is_locked());
        assert_eq!(unlock_status(&v(&["a"]), &known(&[("a", 5)])), UnlockStatus::Unlocked);
        assert_eq!(unlock_status(&v(&["a"]), &known(&[("a", 12)])), UnlockStatus::Unlocked);
    }
    #[test]
    fn mixed_lists_only_unmet_in_order() {
        let s = unlock_status(&v(&["planned", "b", "a"]), &known(&[("a", 0), ("b", 1)]));
        let slugs: Vec<&str> = s.missing().iter().map(|m| m.slug.as_str()).collect();
        assert_eq!(slugs, vec!["b", "a"]);
        assert_eq!(s.missing()[0].title, "T-b");
    }
    #[test]
    fn context_unknown_id_unlocked() {
        assert_eq!(GatingContext::default().status_for(42), UnlockStatus::Unlocked);
    }
}
```

- [ ] **Step 2: Run** `cargo test --lib gating` → all 5 PASS (write tests first against `todo!()` bodies to see them fail, then fill in the bodies above).

- [ ] **Step 3: Commit**

```bash
jj commit -m "feat(gating): pure prerequisite unlock rule (bunamateur-f31)" src/gating.rs src/lib.rs
```

---

### Task 5: Sticky unlock storage + gating context loader

**Files:**
- Create: `migrations/0013_user_progress_max_srs_stage.sql`
- Modify: `src/db.rs:2307-2327` (`reset_grammar_progress`), add `load_gating_context`
- Test: `tests/gating_integration.rs` (new, ONE `#[tokio::test]`; Task 6 extends the same function)

**Interfaces:**
- Consumes: `gating::{GatingContext, PrereqState}` (Task 4).
- Produces: `pub async fn db::load_gating_context<'e, E>(executor: E, user_id: i64) -> Result<GatingContext> where E: sqlx::PgExecutor<'e>`.

**Acceptance Criteria:**
- `user_progress.max_srs_stage` exists, backfilled to `srs_stage`, and only rises on INSERT/UPDATE unless explicitly set.
- `reset_grammar_progress` sets `max_srs_stage = 0`.
- `load_gating_context` returns every grammar point's prerequisites and per-slug `{title, max_srs_stage}` for the user (0 when no progress row).

- [ ] **Step 1: Migration** `migrations/0013_user_progress_max_srs_stage.sql`

```sql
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
```

- [ ] **Step 2: Write failing integration test** `tests/gating_integration.rs`

```rust
use bunamateur::db::{load_gating_context, reset_grammar_progress, run_migrations, seed_content};
use sqlx::{PgPool, postgres::PgPoolOptions};

const DEFAULT_TEST_DATABASE_URL: &str = "postgres://ardfard@127.0.0.1:5432/bunamateur_test";

async fn fresh_pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| DEFAULT_TEST_DATABASE_URL.to_string());
    let pool = PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
    sqlx::query("DROP SCHEMA IF EXISTS public CASCADE").execute(&pool).await.unwrap();
    sqlx::query("CREATE SCHEMA public").execute(&pool).await.unwrap();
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
    .bind(user).bind(gid).bind(stage)
    .execute(pool).await.unwrap();
}

#[tokio::test]
async fn test_curriculum_gating_end_to_end() {
    let pool = fresh_pool().await;
    let user = insert_user(&pool, "gater").await;
    let (dep_id, _prereq_slug, prereq_id) = pick_gated_pair(&pool).await;

    // --- Task 5: context + sticky max_srs_stage ---
    let ctx = load_gating_context(&pool, user).await.unwrap();
    assert!(ctx.status_for(dep_id).is_locked(), "fresh user: dependent locked");

    set_stage(&pool, user, prereq_id, 5).await;
    assert!(!load_gating_context(&pool, user).await.unwrap().status_for(dep_id).is_locked());

    set_stage(&pool, user, prereq_id, 3).await; // demotion
    let max: i32 = sqlx::query_scalar("SELECT max_srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2")
        .bind(user).bind(prereq_id).fetch_one(&pool).await.unwrap();
    assert_eq!(max, 5, "max_srs_stage must not drop on demotion");
    assert!(!load_gating_context(&pool, user).await.unwrap().status_for(dep_id).is_locked(), "sticky unlock");

    reset_grammar_progress(&pool, user, prereq_id).await.unwrap();
    assert!(load_gating_context(&pool, user).await.unwrap().status_for(dep_id).is_locked(), "reset re-locks");

    // --- Task 6 appends enforcement assertions below this line ---
}
```

Run: `cargo test --test gating_integration` → FAIL (`load_gating_context` missing / column missing).

- [ ] **Step 3: Implement** in `src/db.rs`

```rust
use crate::gating::{GatingContext, PrereqState};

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
                COALESCE(p.max_srs_stage, 0) AS max_srs_stage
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
        ctx.states.insert(r.slug, PrereqState { title: r.title, max_srs_stage: r.max_srs_stage });
    }
    Ok(ctx)
}
```

In `reset_grammar_progress` add `max_srs_stage = 0,` to the `SET` list (after `srs_stage = 0,`).

- [ ] **Step 4: Run** `cargo test --test gating_integration` → PASS; `cargo test` → PASS.

- [ ] **Step 5: Commit**

```bash
jj commit -m "feat(gating): sticky max_srs_stage and gating context loader (bunamateur-f31)" migrations/0013_user_progress_max_srs_stage.sql src/db.rs tests/gating_integration.rs
```

---

### Task 6: Enforce gating in queue, start, submit, dashboard, grammar list/detail

**Files:**
- Modify: `src/db.rs` — `build_review_queue` lesson branch (~2800), `start_lesson` (2330), `submit_review_transaction` (2396), `compute_dashboard` (3941, lessons count ~3968, struct build ~4217), `list_grammar_summaries` (2022), `get_grammar_detail` (2166), `GrammarMutationError` (2259)
- Modify: `src/models.rs:54-77` (`GrammarPointSummary`), `:80` (`GrammarPointDetail`), `:297` (`DashboardStats`)
- Modify: `src/routes.rs:839-863` (`start_lesson`), `:733-746` (submit)
- Modify: `tests/postgres_integration.rs:720`
- Test: `tests/gating_integration.rs` (extend the single test)

**Interfaces:**
- Consumes: `load_gating_context`, `GatingContext::status_for`, `MissingPrereq`, `UnlockStatus`.
- Produces:
  - `GrammarMutationError::Locked(Vec<MissingPrereq>)`
  - `pub enum SubmitOutcome { NotFound, Locked(Vec<MissingPrereq>), Applied { prev_srs: i32, prev_ghost: i32, transition: SrsTransition, log_id: i64 } }`; `submit_review_transaction(...) -> Result<SubmitOutcome>`
  - JSON fields: `GrammarPointSummary.locked: bool`, `.missing_prereqs: Vec<MissingPrereq>`; same two on `GrammarPointDetail`; `DashboardStats.locked_lessons: i32`.
  - `fn locked_response(missing: Vec<MissingPrereq>) -> (StatusCode, Json<Value>)` in `routes.rs`.

**Acceptance Criteria:**
- Learn New queue never contains a locked point; it continues to the next unlocked point by `sort_order`.
- `POST /api/lessons/start` on a locked point ⇒ 409 with `missing_prereqs`; no `user_progress` row change.
- Submitting a lesson/review answer for a locked stage-0 point ⇒ 409 and `srs_stage` stays 0.
- A started point (stage ≥ 1) with unmet prereqs still reviews normally.
- `lessons_available` = unlocked stage-0 count = Learn New queue length (no JLPT filter, large limit); `locked_lessons` = locked stage-0 count.
- Grammar list/detail expose `locked` and `missing_prereqs` (stage-0 only; started ⇒ `locked: false`, `[]`).
- Seeding a previously planned prerequisite locks an unstarted dependent but not a started one.

- [ ] **Step 1: Extend the integration test** (append inside `test_curriculum_gating_end_to_end`, replacing the marker comment; add imports `build_review_queue, compute_dashboard, start_lesson, submit_review_transaction, SubmitOutcome, GrammarMutationError` from `bunamateur::db` and `chrono::Utc`)

```rust
    // --- Task 6: enforcement ---
    // prereq is reset (stage 0, max 0) ⇒ dependent locked.
    let queue = build_review_queue(&pool, user, "lesson", None, 10_000).await.unwrap();
    assert!(queue.iter().all(|q| q.grammar_id != dep_id), "locked point must not be queued");
    assert!(queue.iter().any(|q| q.grammar_id == prereq_id), "prereq itself is learnable");

    let dash = compute_dashboard(&pool, user).await.unwrap();
    let unique_queued: std::collections::HashSet<i64> = queue.iter().map(|q| q.grammar_id).collect();
    assert_eq!(dash.lessons_available as usize, unique_queued.len());
    assert!(dash.locked_lessons > 0);

    let next_due = Utc::now();
    match start_lesson(&pool, user, dep_id, next_due).await {
        Err(GrammarMutationError::Locked(missing)) => assert!(!missing.is_empty()),
        other => panic!("expected Locked, got {other:?}"),
    }
    match submit_review_transaction(&pool, user, dep_id, "lesson", false, true, Utc::now()).await.unwrap() {
        SubmitOutcome::Locked(_) => {}
        _ => panic!("expected Locked on stage-0 submit"),
    }
    let stage: Option<i32> = sqlx::query_scalar("SELECT srs_stage FROM user_progress WHERE user_id=$1 AND grammar_id=$2")
        .bind(user).bind(dep_id).fetch_optional(&pool).await.unwrap();
    assert!(stage.unwrap_or(0) == 0, "locked submit must not start the point");

    // Started point with unmet prereq still reviews.
    set_stage(&pool, user, dep_id, 1).await;
    assert!(matches!(
        submit_review_transaction(&pool, user, dep_id, "review", false, true, Utc::now()).await.unwrap(),
        SubmitOutcome::Applied { .. }
    ));

    // Seeding a planned prereq: simulate by pointing another unstarted point at a fresh seeded slug.
    let other_dep: i64 = sqlx::query_scalar(
        "SELECT id FROM grammar_points WHERE cardinality(prerequisites) = 0 AND id <> $1 AND id <> $2
         ORDER BY sort_order NULLS LAST, id LIMIT 1",
    ).bind(dep_id).bind(prereq_id).fetch_one(&pool).await.unwrap();
    let prereq_slug: String = sqlx::query_scalar("SELECT slug FROM grammar_points WHERE id=$1")
        .bind(prereq_id).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE grammar_points SET prerequisites = ARRAY[$1] WHERE id = $2")
        .bind(&prereq_slug).bind(other_dep).execute(&pool).await.unwrap();
    assert!(
        load_gating_context(&pool, user).await.unwrap().status_for(other_dep).is_locked(),
        "a newly seeded prerequisite locks an unstarted dependent"
    );
    // Started dependent (dep_id, stage >= 1) is not in the Learn New queue and still submits (asserted above).
    let queue = build_review_queue(&pool, user, "lesson", None, 10_000).await.unwrap();
    assert!(queue.iter().all(|q| q.grammar_id != other_dep));
```

(If `GrammarMutationError` lacks `Debug`, add `#[derive(Debug)]` to it.)

Run: `cargo test --test gating_integration` → compile FAIL (`SubmitOutcome`, `locked_lessons`, `Locked` missing).

- [ ] **Step 2: Models** (`src/models.rs`)

Add to `GrammarPointSummary` and `GrammarPointDetail`:

```rust
    /// True when this unstarted point's curriculum prerequisites are not yet at Guru I.
    #[serde(default)]
    pub locked: bool,
    /// Prerequisites still below Guru I (empty when unlocked or already started).
    #[serde(default)]
    pub missing_prereqs: Vec<crate::gating::MissingPrereq>,
```

Add to `DashboardStats` after `lessons_available`:

```rust
    /// Unstarted points waiting on prerequisites (not counted in `lessons_available`).
    pub locked_lessons: i32,
```

Fix every struct literal the compiler flags (including `tests/postgres_integration.rs` if it constructs these).

- [ ] **Step 3: Error type + start_lesson** (`src/db.rs`)

```rust
#[derive(Debug)]
pub enum GrammarMutationError {
    NotFound,
    InvalidInput(String),
    Locked(Vec<crate::gating::MissingPrereq>),
    Other(anyhow::Error),
}
// Display: Self::Locked(_) => write!(f, "Grammar point is locked until its prerequisites reach Guru"),
```

At the top of `start_lesson`:

```rust
    let ctx = load_gating_context(pool, user_id)
        .await
        .map_err(GrammarMutationError::Other)?;
    let current: Option<i32> = sqlx::query_scalar(
        "SELECT srs_stage FROM user_progress WHERE user_id = $1 AND grammar_id = $2",
    )
    .bind(user_id)
    .bind(grammar_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| GrammarMutationError::Other(e.into()))?;
    if current.unwrap_or(0) == 0 {
        if let crate::gating::UnlockStatus::Locked { missing } = ctx.status_for(grammar_id) {
            return Err(GrammarMutationError::Locked(missing));
        }
    }
```

- [ ] **Step 4: submit_review_transaction** (`src/db.rs`)

```rust
pub enum SubmitOutcome {
    NotFound,
    Locked(Vec<crate::gating::MissingPrereq>),
    Applied { prev_srs: i32, prev_ghost: i32, transition: SrsTransition, log_id: i64 },
}
```

Change the return type to `Result<SubmitOutcome>`; `return Ok(None)` ⇒ `return Ok(SubmitOutcome::NotFound)`; final `Ok(Some((prev_srs, prev_ghost, transition, log_id)))` ⇒ `Ok(SubmitOutcome::Applied { prev_srs, prev_ghost, transition, log_id })`. Right after the `SELECT srs_stage, ghost_level ... FOR UPDATE`:

```rust
    if prev_srs == 0 && !is_ghost && (mode == "lesson" || mode == "review") {
        let ctx = load_gating_context(&mut *tx, user_id).await?;
        if let crate::gating::UnlockStatus::Locked { missing } = ctx.status_for(grammar_id) {
            let _ = tx.rollback().await; // also discards the placeholder progress row
            return Ok(SubmitOutcome::Locked(missing));
        }
    }
```

- [ ] **Step 5: Routes** (`src/routes.rs`)

```rust
fn locked_response(missing: Vec<crate::gating::MissingPrereq>) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::CONFLICT,
        Json(json!({
            "error": "This grammar point unlocks when its prerequisites reach Guru.",
            "missing_prereqs": missing,
        })),
    )
}
```

(`err_response` at `src/routes.rs:229` returns `(StatusCode, Json<serde_json::Value>)`, so the arms unify. Import `SubmitOutcome` in the existing `use crate::db::{...}` block at `src/routes.rs:8`.)

`start_lesson` handler: add arm `Err(GrammarMutationError::Locked(missing)) => locked_response(missing),`.
Submit handler: replace the `match submit_review_transaction(...)` with

```rust
    let (prev_srs, prev_ghost, transition, log_id) = match submit_review_transaction(
        &state.pool, auth.user_id(), req.grammar_id, &req.mode, req.is_ghost, correct, now,
    )
    .await
    {
        Ok(SubmitOutcome::Applied { prev_srs, prev_ghost, transition, log_id }) => (prev_srs, prev_ghost, transition, log_id),
        Ok(SubmitOutcome::NotFound) => return err_response(StatusCode::NOT_FOUND, "Grammar point not found"),
        Ok(SubmitOutcome::Locked(missing)) => return locked_response(missing),
        Err(e) => return internal_err("submit_review.transaction", e),
    };
```

Add every other `GrammarMutationError` match in `routes.rs` a `Locked` arm (compiler will list them; map to `locked_response`).

- [ ] **Step 6: Queue** — in `build_review_queue` `"lesson"` branch, after fetching `rows`:

```rust
            let ctx = load_gating_context(pool, user_id).await?;
            let rows: Vec<QueueGrammarRow> = rows
                .into_iter()
                .filter(|r| !ctx.status_for(r.id).is_locked())
                .collect();
            accept(rows, |_| false, "lesson");
```

- [ ] **Step 7: Dashboard** — replace the `lessons_available` query in `compute_dashboard`:

```rust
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
    let locked_lessons = new_ids.iter().filter(|id| gating.status_for(**id).is_locked()).count() as i64;
    let lessons_available = new_ids.len() as i64 - locked_lessons;
```

and set `locked_lessons: locked_lessons as i32,` in the `DashboardStats` literal (~4217).

- [ ] **Step 8: Grammar list + detail** — in `list_grammar_summaries` load `let gating = load_gating_context(pool, user_id).await?;` once, and when building each item:

```rust
        let status = if row.srs_stage == 0 { gating.status_for(row.id) } else { crate::gating::UnlockStatus::Unlocked };
        // ... in the struct literal:
            locked: status.is_locked(),
            missing_prereqs: status.missing().to_vec(),
```

Same in `get_grammar_detail` using the detail's `srs_stage` and `grammar_id`.

- [ ] **Step 9: Update existing test** `tests/postgres_integration.rs:720`

```rust
    // Gating: fresh user sees only unlocked new points; locked ones are counted separately.
    assert_eq!(
        (dash_b.lessons_available + dash_b.locked_lessons) as usize,
        expected_grammar.len()
    );
    assert!(dash_b.lessons_available > 0);
```

- [ ] **Step 10: Run** `cargo test` → all PASS; `cargo clippy --all-targets -- -D warnings` → clean.

- [ ] **Step 11: Commit**

```bash
jj commit -m "feat(gating): enforce prerequisites in Learn New, start, submit, dashboard, grammar API (bunamateur-f31)" src/db.rs src/models.rs src/routes.rs tests/gating_integration.rs tests/postgres_integration.rs
```

---

### Task 7: Frontend — lock badges, disabled start, ready/waiting counts, empty state

**Files:**
- Modify: `frontend/src/types.ts:31` (`GrammarPointSummary`), `:122` (`GrammarPointDetail`), `:292` (`DashboardStats`)
- Modify: `frontend/src/api.ts:26-80` (carry 409 payload on `ApiError`)
- Modify: `frontend/src/pages/GrammarPage.tsx:~253`, `frontend/src/components/GrammarDetailModal.tsx:138-153, 500-508`, `frontend/src/pages/DashboardPage.tsx:226`, `frontend/src/pages/ReviewPage.tsx:41-49, 768-771`, `frontend/src/App.tsx:616-624`
- Test: `frontend/src/utils/gating.test.ts` + `frontend/src/utils/gating.ts` (new: formatting helper)

**Interfaces:**
- Consumes: JSON fields from Task 6.
- Produces: `export interface MissingPrereq { slug: string; title: string }`; `export function lockedMessage(missing: MissingPrereq[]): string`; `ApiError.data?: unknown`; `ReviewPage` prop `lockedLessons: number`.

**Acceptance Criteria:**
- Grammar list shows a 🔒 "Locked" badge for locked points.
- Detail modal disables "Add to Review Queue" for locked points and shows `Unlocks when you reach Guru on: X, Y`; a 409 from the server shows the same message in a toast.
- Dashboard Learn New button shows `Learn New (N)` plus `· M waiting on prerequisites` when `locked_lessons > 0`.
- Learn New empty state shows `M points are waiting on prerequisites — keep reviewing to unlock them.` when queue empty and `lockedLessons > 0` in lesson mode.
- `bun test` and `bun run build` pass.

- [ ] **Step 1: Failing helper test** `frontend/src/utils/gating.test.ts`

```ts
import { describe, expect, test } from 'bun:test'
import { lockedMessage } from './gating'

describe('lockedMessage', () => {
  test('lists missing prerequisite titles', () => {
    expect(lockedMessage([{ slug: 'a', title: 'Te-form' }, { slug: 'b', title: 'Masu-form' }])).toBe(
      'Unlocks when you reach Guru on: Te-form, Masu-form'
    )
  })
  test('generic message when list empty', () => {
    expect(lockedMessage([])).toBe('Unlocks when its prerequisites reach Guru')
  })
})
```

Run: `cd frontend && bun test src/utils/gating.test.ts` → FAIL (module not found).

- [ ] **Step 2: Helper** `frontend/src/utils/gating.ts`

```ts
import type { MissingPrereq } from '../types'

export function lockedMessage(missing: MissingPrereq[]): string {
  if (missing.length === 0) return 'Unlocks when its prerequisites reach Guru'
  return `Unlocks when you reach Guru on: ${missing.map((m) => m.title).join(', ')}`
}
```

- [ ] **Step 3: Types** (`frontend/src/types.ts`)

```ts
export interface MissingPrereq {
  slug: string
  title: string
}
// add to GrammarPointSummary and GrammarPointDetail:
  locked: boolean
  missing_prereqs: MissingPrereq[]
// add to DashboardStats after lessons_available:
  locked_lessons: number
```

- [ ] **Step 4: ApiError payload** (`frontend/src/api.ts`)

```ts
export class ApiError extends Error {
  status: number
  data?: unknown
  constructor(message: string, status: number, data?: unknown) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.data = data
  }
}
// at line ~78:
    throw new ApiError(data.error || `Request failed (${res.status})`, res.status, data)
```

(Keep whatever the constructor currently does besides these fields.)

- [ ] **Step 5: Detail modal** (`GrammarDetailModal.tsx`)

In `handleEnroll` catch:

```tsx
    } catch (err) {
      if (activeGrammarIdRef.current !== targetId) return
      if (err instanceof ApiError && err.status === 409) {
        const missing = ((err.data as { missing_prereqs?: MissingPrereq[] } | undefined)?.missing_prereqs) ?? []
        toast.error(lockedMessage(missing))
        return
      }
      toast.error('Could not add grammar point to review queue.')
    }
```

Button block at ~500:

```tsx
                  {detail.srs_stage === 0 ? (
                    <div className="flex flex-col gap-1">
                      <button
                        onClick={handleEnroll}
                        disabled={detail.locked}
                        className="btn-tactile flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer disabled:cursor-not-allowed disabled:opacity-50"
                        style={{ backgroundColor: 'var(--accent-indigo)' }}
                      >
                        {detail.locked ? <Lock className="h-3.5 w-3.5" /> : <BookOpen className="h-3.5 w-3.5" />}
                        {detail.locked ? 'Locked' : 'Add to Review Queue'}
                      </button>
                      {detail.locked && (
                        <span className="text-xs" style={{ color: 'var(--text-muted)' }}>
                          {lockedMessage(detail.missing_prereqs)}
                        </span>
                      )}
                    </div>
                  ) : (
```

Imports: add `Lock` to the existing `lucide-react` import on line 2, `ApiError` from `../api`, `lockedMessage` from `../utils/gating`, `MissingPrereq` type from `../types`.

- [ ] **Step 6: Grammar list badge** (`GrammarPage.tsx` ~253, replace the `{g.srs_label}` span content)

```tsx
                  {g.locked ? '🔒 Locked' : g.srs_label}
```

and add `title={g.locked ? lockedMessage(g.missing_prereqs) : undefined}` on that `<span>`.

- [ ] **Step 7: Dashboard count** (`DashboardPage.tsx:226`)

```tsx
            <span>
              Learn New ({stats.lessons_available})
              {stats.locked_lessons > 0 && (
                <span className="ml-1 text-xs opacity-75">· {stats.locked_lessons} waiting on prerequisites</span>
              )}
            </span>
```

- [ ] **Step 8: Review empty state** — `ReviewPageProps` add `lockedLessons: number`; destructure it; replace the empty-state paragraph text:

```tsx
              {sessionStats.total > 0
                ? `You completed ${sessionStats.total} items with ${sessionAcc}% accuracy.`
                : mode === 'lesson' && lockedLessons > 0
                  ? `${lockedLessons} points are waiting on prerequisites — keep reviewing to unlock them.`
                  : `No items currently queued in ${mode} mode.`}
```

`App.tsx` `<ReviewPage ... lockedLessons={stats?.locked_lessons ?? 0} />`. Update any test fixtures constructing `DashboardStats`/`GrammarPointSummary` objects (`grep -rn "lessons_available" frontend/src`).

- [ ] **Step 9: Run** `cd frontend && bun test && bun run build` → PASS.

- [ ] **Step 10: Close f31 and commit**

```bash
bd close bunamateur-f31 --reason "Guru-I sticky prerequisite gating implemented (src/gating.rs, max_srs_stage, queue/start/submit/dashboard/UI); planned prereqs count as met; tests/gating_integration.rs covers all-planned + enforcement"
jj commit -m "feat(ui): show prerequisite locks and waiting counts (bunamateur-f31)" frontend/src
```

---

### Task 8: Relabel study-path setting (8xu)

**Files:**
- Modify: `frontend/src/pages/DashboardPage.tsx:540-558`
- Check: `frontend/src/components/OnboardingWizard.tsx` study-path step copy

**Interfaces:** none (copy only).

**Acceptance Criteria:**
- Dashboard control labeled "Extra-topic priority" with help text: "Orders grammar outside the core curriculum units. Core units always follow the curriculum order."
- Onboarding copy does not claim the study path reorders core curriculum lessons (adjust wording if it does).
- `bun test` and `bun run build` pass.

- [ ] **Step 1: Edit label** (replace the `<span className="font-semibold">Study Path Priority</span>`)

```tsx
              <div className="flex flex-col">
                <span className="font-semibold">Extra-topic priority</span>
                <span style={{ color: 'var(--text-muted)' }}>
                  Orders grammar outside the core curriculum units. Core units always follow the curriculum order.
                </span>
              </div>
```

Also change the toast at line ~93 to `'Failed to update extra-topic priority.'`.

- [ ] **Step 2: Onboarding copy** — `grep -n -i "study path\|path" frontend/src/components/OnboardingWizard.tsx`; if the step says the path decides lesson order, change it to: "Pick a textbook path to prioritise extra topics. Core lessons follow the built-in curriculum." Update `frontend/src/utils/onboarding.test.ts` only if it asserts that copy.

- [ ] **Step 3: Run** `cd frontend && bun test && bun run build` → PASS.

- [ ] **Step 4: Close and commit**

```bash
bd close bunamateur-8xu --reason "Setting relabeled 'Extra-topic priority' with help text; onboarding copy checked"
jj commit -m "fix(ui): clarify study-path setting only orders extra topics (bunamateur-8xu)" frontend/src/pages/DashboardPage.tsx frontend/src/components/OnboardingWizard.tsx
```

---

## Final verification

- [ ] `make check` → all green (paste summary into the epic close reason).
- [ ] `bd list --status open` shows none of f31, s4p, tvo, j9b, 8xu.
- [ ] Report changed files, validation, and proposed `jj git push` / PR commands to the user (conservative profile: do not push without approval).

## Spec coverage map

| Spec requirement | Task |
|---|---|
| Rule: planned ⇒ met; `max_srs_stage >= 5`; no placement bypass | 4, 5 |
| Gating only on stage 0 → 1; cram ungated | 6 (start/submit check `prev_srs == 0`, cram branch untouched) |
| `max_srs_stage` migration, backfill, trigger; reset ⇒ 0; undo untouched | 5 |
| `load_gating_context` single query, executor-generic | 5 |
| Queue / start 409 / submit 409 | 6 |
| Grammar list + detail `locked`, `missing_prereqs` | 6, 7 |
| Dashboard `lessons_available` unlocked-only + `locked_lessons` | 6, 7 |
| Empty state message | 7 |
| Not-a-security-boundary note | 4 (module doc), Global Constraints |
| Tests: all-planned, threshold, mixed, sticky, reset, counts, enforcement, started unaffected, seeded-planned re-lock | 4, 5, 6 |
| s4p checksum | 1 |
| tvo deferrable constraint via pg_constraint, advisory lock, delete removed units, tests | 2 |
| j9b JSON, startup parse, validation, 493 count, orphan report | 3 |
| 8xu relabel + onboarding copy | 8 |
| Scale: per-request context, no cache | 5/6 (no cache introduced) |
