# Curriculum prerequisite gating + curriculum content cleanup — Design

Date: 2026-12-02
Brainstorm bead: bunamateur-3wu
Covers beads: bunamateur-f31 (P1), bunamateur-s4p (P2), bunamateur-tvo (P3), bunamateur-8xu (P3), bunamateur-j9b (P3)

## Goals

1. Lock *new* grammar points until their curriculum prerequisites are learned (f31).
2. Make the content checksum reflect `content/curriculum.json` (s4p).
3. Make curriculum unit reseeding robust to renumbering and removal (tvo).
4. Make the "preferred study path" setting honest about what it does (8xu).
5. Move known-incorrect grading data out of `src/srs.rs` into content (j9b).

## Non-goals

- Per-point "learn anyway" overrides.
- Transitive resolution of planned prerequisites to existing ancestors.
- Per-sentence known-wrong forms or any DB schema change for grading.
- Gating Cram mode (it never changes SRS state).

---

## 1. Prerequisite gating (f31)

### Rule

A point is **unlocked** for a user iff every slug in its `grammar_points.prerequisites` is **met**.
A prerequisite is met if ANY of:

1. **Planned:** no `grammar_points` row exists for the slug (row-less / planned point).
2. **Learned:** the user's `max_srs_stage` on the prerequisite is `>= 5` (Guru I) — the highest
   stage ever reached, so unlocks are **sticky**: demoting a prerequisite below Guru does not
   re-lock unstarted dependents (stress-test branch 2). Burned (12) counts.

Placement needs no special case: `complete_onboarding` already writes stage 5 for every point
the user marks known in the placement check, so those prerequisites are met by rule 2. The coarse
`placement_jlpt` level is deliberately NOT used (stress-test branch 1: it is the highest level with
any ticked point, so a level bypass would unlock prerequisites the user said they don't know).

Points with an empty prerequisite list (including all unplaced/sketch points) are always unlocked.

Gating applies **only to the stage 0 → 1 transition** (starting a point). Points with
`srs_stage >= 1` are never affected, so existing users keep every in-progress item.

### Sticky unlock storage (`max_srs_stage`)

- Migration `0013_user_progress_max_srs_stage.sql`:
  - `ALTER TABLE user_progress ADD COLUMN max_srs_stage INTEGER NOT NULL DEFAULT 0;`
  - Backfill `UPDATE user_progress SET max_srs_stage = srs_stage;`
  - `BEFORE INSERT OR UPDATE` row trigger: `NEW.max_srs_stage := GREATEST(NEW.max_srs_stage, NEW.srs_stage)`.
    On UPDATE, `NEW.max_srs_stage` carries the old value unless the statement sets it, so the max
    only rises — covering all current write sites (start lesson, submit ×2, undo, onboarding
    placement, progress import) and future ones without per-site code.
- **Reset** (`reset_grammar_progress`) explicitly sets `max_srs_stage = 0` with `srs_stage = 0`:
  starting over re-locks dependents.
- **Undo** does not touch `max_srs_stage`; an undone promotion to Guru keeps its unlock. Accepted
  residual (branch 4): the only effect is an unstarted dependent stays available.
- Progress export/import: export does not need the column; import raises it via the trigger.

### Components

- `src/gating.rs` (new, pure, no DB):
  - `pub const UNLOCK_STAGE: i32 = 5;`
  - `pub struct PrereqState { slug, title, max_srs_stage }`
  - `pub enum UnlockStatus { Unlocked, Locked { missing: Vec<MissingPrereq> } }` where
    `MissingPrereq { slug, title }`.
  - `pub fn unlock_status(prereqs: &[String], known: &HashMap<String, PrereqState>) -> UnlockStatus`
    — slug absent from `known` ⇒ planned ⇒ met. `missing` preserves prerequisite order.
  - `pub struct GatingContext { prereqs_by_id: HashMap<i64, Vec<String>>, states: HashMap<String, PrereqState> }`
    with `fn status_for(&self, grammar_id) -> UnlockStatus`.
- `src/db.rs`:
  - `load_gating_context(executor, user_id) -> GatingContext` — one query over all
    `grammar_points` LEFT JOIN `user_progress` for the user.
    Generic over executor so it can run inside a transaction.

### Nature of the control (branch 5)

Gating is a **pedagogical control, not an access-control boundary**. Users may legitimately raise
their own stages via the placement check ("mark known" → stage 5) and progress import; those paths
must NOT be "hardened" against gating. Server-side checks exist for consistency (stale tabs, racing
clients), always use the authenticated `user_id`, and the 409 body contains only public catalog
titles built server-side. No auth, session, CSRF, rate-limit or token behavior changes.

### Enforcement points

1. **Learn New queue** — `build_review_queue` mode `"lesson"`: load the context once and drop
   locked rows before `accept`, so the queue continues to the next unlocked point in
   `sort_order`.
2. **`POST /api/lessons/start`** — `db::start_lesson` checks the context first; locked ⇒ new
   `GrammarMutationError::Locked(Vec<MissingPrereq>)` ⇒ HTTP **409**
   `{ "error": "...", "missing_prereqs": [{slug,title}] }`.
3. **`submit_review_transaction`** — inside the existing transaction, when the current stage
   is 0 (or no progress row) and mode is `lesson` or `review` (non-ghost), load the context with
   the tx and reject locked points ⇒ route returns **409** with the same body. Closes the bypass
   where a client submits an answer directly for a never-started locked point.
4. **Cram** — unchanged.

### API / UI

- `GrammarPointSummary` (+ TS type) gains `locked: bool` and
  `missing_prereqs: { slug: string; title: string }[]` (empty when unlocked), computed in
  `list_grammar_summaries` for stage-0 rows only (started rows are `locked: false`).
- Grammar list: lock badge on locked points.
- `GrammarDetailModal`: content stays readable; "Start lesson" disabled with
  "Unlocks when you reach Guru on: X, Y". A 409 from the server shows the same message via toast.
- Dashboard counts (branch 3): `lessons_available` (`src/db.rs` ~3969) now counts only
  **unlocked** stage-0 points; new `locked_lessons` counts locked stage-0 points. Both come from
  the same `GatingContext` used by the queue, so they cannot disagree. Dashboard shows
  "N lessons ready · M waiting on prerequisites".
- Learn New empty state: when the queue is empty and `locked_lessons > 0`, say so
  ("M points are waiting on prerequisites — keep reviewing to unlock them").

### Tests

- Unit (`gating.rs`): all-planned prereqs ⇒ Unlocked (f31 acceptance); stage 4 ⇒ Locked,
  stage 5 and 12 ⇒ met; mixed planned + unmet ⇒ Locked listing only the unmet one; missing list
  order and contents. Integration: a point marked known via `complete_onboarding` unlocks its
  dependents.
- Integration (Postgres): lesson queue skips a locked point and serves a later unlocked one;
  `POST /lessons/start` on a locked point ⇒ 409 with missing list; submit in lesson mode on a
  locked stage-0 point ⇒ 409 and no `user_progress` row created; started point with unmet prereqs
  still reviews normally.
- Integration (sticky unlock): promote prereq to 5 then demote ⇒ dependent stays unlocked;
  reset prereq ⇒ dependent locked again; an UPDATE not touching `max_srs_stage` preserves it;
  migration backfill sets `max_srs_stage = srs_stage`.
- Integration (counts): with no JLPT filter and a large limit, `lessons_available` equals the
  Learn New queue length; `locked_lessons` equals the number of locked stage-0 points.
- Content check: no existing curriculum point is permanently locked — every prerequisite chain
  terminates in planned points or points that can themselves be started (follows from the
  curriculum validator's "prereq appears earlier" rule; assert explicitly in a test).

---

## 2. Content checksum (s4p)

The DB `jlpt_level` sync for re-leveled points already landed (bunamateur-b3l; seed now writes
`jlpt_level` from the curriculum, and `src/curriculum.rs` enforces seed/curriculum level
agreement). Remaining: `compute_curriculum_checksum()` hashes the embedded `CURRICULUM_JSON`
bytes (expose a `pub fn curriculum_json_bytes()` or `pub const` from `curriculum.rs`).
Test: checksum function over a modified curriculum string differs (factor a helper that takes
the curriculum bytes as input).

## 3. Unit reseed robustness (tvo)

- Migration `0012_units_n_deferrable.sql`: a `DO $$ … $$` block looks up the existing unique
  constraint on `units(n)` in `pg_constraint` (no assumed name), drops it, and adds
  `CONSTRAINT units_n_unique UNIQUE (n) DEFERRABLE INITIALLY DEFERRED`. Upserts keep
  `ON CONFLICT (id)` (PK, not deferrable).
- `seed_content` starts its transaction with `SELECT pg_advisory_xact_lock(<const>)` so concurrent
  startups (multi-instance / rolling deploy) serialize instead of conflicting at commit (branch 6).
- Order inside the seed: upsert units → place points → unplace stale → delete removed units.
- `seed_content`: after the placement and unplacing passes, `DELETE FROM units WHERE NOT (id = ANY($1))`
  with the JSON unit ids. All grammar rows have been reassigned or unplaced by then, so the
  `grammar_points.unit_id` FK cannot block the delete.
- Integration tests: (a) seed, swap `n` of two units, reseed ⇒ succeeds with swapped numbers;
  (b) seed, remove a unit, reseed ⇒ unit row gone, its points unplaced/reassigned. Requires
  `seed_content` to accept a curriculum source (factor `seed_content_with(pool, &Curriculum)`
  or equivalent) so tests can inject modified curricula.

## 4. Study-path setting copy (8xu)

Frontend-only: relabel the Dashboard control (`DashboardPage.tsx` ~543) to communicate that it
prioritises extra topics outside the core curriculum units, with short help text. Onboarding
wizard copy reviewed for the same claim and adjusted if it promises otherwise.

## 5. Known-incorrect forms as content (j9b)

- New `content/known_incorrect.json`: `{ "groups": [ { "label": "...", "note": "...", "pairs": [ { "wrong": "...", "correct": "...", "note"?: "..." } ] } ] }`,
  preserving the existing grouping comments as `label` / `note`.
- `src/srs.rs`: delete `KNOWN_INCORRECT_FORMS`; `is_known_incorrect_form` reads a
  `LazyLock<Vec<(String, String)>>` of pre-normalized pairs parsed from the `include_str!`-embedded
  JSON (also removes today's per-grade re-normalization of all 493×2 strings).
- Load-failure safety (branch 7): `srs::init_known_incorrect() -> Result<()>` forces the parse and
  is called at startup beside `seed_content`, so a malformed file fails boot, never a review.
  Parsing rejects empty strings, duplicate pairs, and pairs where `wrong == correct` after
  normalization. Unit test asserts the file parses with 493 pairs.
  Grading behavior must be byte-for-byte identical; all existing srs tests pass unchanged.
- Validation test: every `correct` form (normalized) equals the normalized answer or an alt of at
  least one seed sentence. If orphans exist (pairs only exercised by unit tests), the list is
  reported to the user for a decision — they are not silently removed.
- Generation: a one-off script extracts the current Rust list into JSON; the diff is verified by a
  test comparing pair count (493) and a spot check.

---

## Implementation order

s4p → tvo → j9b → 8xu → f31 (incl. `max_srs_stage` migration `0013`). Each closes its bead on green.

## Quality gate

`cargo test` (incl. Postgres integration), `cargo clippy -- -D warnings`, frontend unit tests
and build (`make check` if it covers all of these).

## Risks

- Gating confuses existing users with stage-0 points they expected to learn next → mitigated
  by lock badges, missing-prereq text and the empty-state message.
- j9b extraction error silently changing grading → mitigated by count check and unchanged tests.
- Deferrable constraint migration on production → constraint swap is O(rows) on a tiny table.
- Content releases that seed a previously planned prerequisite re-lock *unstarted* dependents for
  users who haven't learned it (branch 9). Intended: matches the rule in `src/db.rs:444`
  ("once that slug's row is seeded, it gates normally") and teaches the new prereq first. Started
  dependents are unaffected; the dashboard's "waiting on prerequisites" count explains the change.
  Integration test covers both cases.
- Scale (branch 8): gating context is computed per request (one indexed query, one row per grammar
  point). Fine to ~5k points; no cache or materialized unlock table (would reintroduce stale
  unlocks). Revisit only past that size.

## Stress Test Results: curriculum gating + content cleanup

### Resolved Decisions
- Placement bypass: dropped the level-based rule; per-point placement marks (stage 5) suffice and
  `placement_jlpt` is too coarse (branch 1, modified).
- Sticky unlock via `user_progress.max_srs_stage` so demotion doesn't re-lock (branch 2).
- Dashboard `lessons_available` counts only unlocked points; new `locked_lessons`; both from the
  same `GatingContext` (branch 3).
- `max_srs_stage` maintained by a monotonic trigger; reset clears it; undo keeps it (accepted
  residual) (branch 4).
- Gating is a pedagogical control, not a security boundary; no control weakened (branch 5).
- Seed serialization with advisory lock; constraint looked up by catalog; delete removed units
  last (branch 6).
- Known-incorrect file parsed and validated at startup (branch 7).
- Per-request gating context, no cache (branch 8).
- Seeding a planned prereq re-locks unstarted dependents by design (branch 9, reflexion).

### Changes Made
- Removed placement-level rule and `placement` parameter; added `max_srs_stage` migration +
  trigger + reset semantics; replaced `locked_new_count` with corrected `lessons_available` +
  `locked_lessons`; added "nature of the control" section; advisory lock + catalog-based
  constraint lookup for tvo; startup parse + validation for j9b; new risks and tests.

### Deferred / Parking Lot
- Per-point "learn anyway" override (out of scope; placement check already serves as one).
- Restoring `max_srs_stage` on undo (would need a snapshot column on `review_logs`).

### Confidence Assessment
- Overall: High
- Areas of concern: j9b orphan pairs (unknown count until extraction); UX reception of new
  locks for existing users with stage-0 points.
