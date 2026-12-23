//! Unit 21 part 1 grading: 〜うちに / 〜たとたん / 〜ついでに / 〜ところに・〜ところへ.
//!
//! Strictly gated on `is_unit21_slug(grammar_slug)` so Units 1–20 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `ends_with`
//! (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed answers share every
//! path: `unit21_grade_input` strips the decorative prefix once before step 0.
//!
//! # Design decisions
//! 1. **学生のうちに is not taught.** The old keep seed (学生の___) was replaced by the
//!    period noun 夏休みの___ so N+のうちに only drills period/state nouns.
//! 2. **内に** is a Correct-equivalent of うちに. `normalize_jp` already folds 内→うち, so
//!    内に / 若い内に / 🌸内に hit the exact Correct path; the warm-food card also lists
//!    内に as an alt. No extra rewrite is needed here.
//! 3. **とたんに** is Correct when listed (every ta-totan card lists both とたん and
//!    とたんに). **途端** folds to とたん in `normalize_jp`, so た途端（に） is Correct too.
//! 4. **ところを** is taught as the interruption variant used when the main verb acts on
//!    the speaker (呼び止められる, 見られる). It is Correct only where a card lists it.
//!    On other tokoro-e cards it is **AlmostRight[`synonym`]** only when `jp_after`
//!    has an acting-on-the-scene verb (見られた / 起こされた / …). Before 来る /
//!    電話がかかる it is hard **Incorrect**, because 来る does not take を.
//! 5. **途端 without a prior た** (×立つとたん / ×立ってとたん / ×とたん after a bare stem)
//!    is a formation error → hard **Incorrect**, never typo. Any input containing とたん
//!    that is not an exact target on a ta-totan card is hard Incorrect.
//! 6. **うちに vs 間に**: contrast only. On short-blank uchi-ni cards, bare 間に /
//!    あいだに is **AlmostRight[`synonym`]** naming うちに (including after ない hosts —
//!    暗くならない間に is grammatical, with a different shade). On full-host cards
//!    (若いうちに / 静かなうちに) the blank already includes the host, so bare 間に /
//!    あいだに is hard **Incorrect** (structural, before the generic confusable);
//!    host+間に (若い間に / 静かな間に) stays **AlmostRight[`synonym`]** naming the
//!    full target.
//! 7. **ところだ on a tokoro-e card** (ところだ / ところです / ところだった / ところでした)
//!    is **AlmostRight[`synonym`]** naming ところに / ところへ — it is a grammatical stage
//!    marker, but it does not connect to the interrupting clause.
//!    Bare ところ is AlmostRight only after a た host (〜たところ、"upon doing");
//!    otherwise hard Incorrect. **ところで** is the connective "by the way", not a
//!    stage marker, so it is hard Incorrect.
//! 8. **Requests / volition after たとたん**: on any Unit 21 card whose `jp_after` ends in a
//!    request, invitation, volitional, or desire form (〜てください / 〜ましょう / 〜よう /
//!    〜たい / 〜てくれない …), a とたん answer is hard **Incorrect** (structural), since
//!    たとたん needs an uncontrolled past main clause.
//!
//! # Other grading rules
//! - **Formation** errors are hard Incorrect (never typo): any うちに / とたん / ついで /
//!   ところ input on its own slug's card that is not an exact target or a listed
//!   near-miss (×のうちに, ×なうちに, ×静かのうちに, ×若いのうちに, ×ついでで,
//!   ×のついでに, ×のところに, ×ところは …). `content/known_incorrect.json` lists the
//!   common ones; the structural check covers the rest.
//! - **Cross-slug mix-ups** inside Unit 21 (うちに on a tokoro-e card, ついでに on a
//!   ta-totan card, …) are hard Incorrect.
//! - **たら / とき on ta-totan cards**: Vたら / Vたとき after the same host is
//!   **AlmostRight[`synonym`]** naming the target ("the moment (suddenly)"). On short
//!   cards (blank = たとたん after an ichidan stem), stem+ると is the same near-miss.
//! - **ながら on tsuide-ni cards** stays Incorrect: every tsuide-ni host is Vdict / Vた /
//!   N+の, so ながら (which needs a ます-stem) is ungrammatical there.

/// Unit 21 part 1 grammar slugs (time / occasion phrases).
const UNIT21_SLUGS: &[&str] = &["uchi-ni", "ta-totan", "tsuide-ni", "tokoro-e"];

fn is_unit21_slug(slug: &str) -> bool {
    UNIT21_SLUGS.contains(&slug)
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309f}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c)
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn strip_decorative_prefix(s: &str) -> &str {
    for (i, c) in s.char_indices() {
        if is_kana_char(c) || is_cjk_char(c) {
            let pre = &s[..i];
            if !pre.chars().any(|c| is_kana_char(c) || is_cjk_char(c)) {
                return &s[i..];
            }
            return s;
        }
    }
    s
}

/// Plain `jp_before` / `jp_after` matching `grade_answer`'s normalization (ruby stripped + kana fold).
fn plain_jp_context(s: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(s))
}

fn wanted_display(targets: &[String]) -> String {
    targets.first().cloned().unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeFamily {
    Uchi,
    Totan,
    Tsuide,
    Tokoro,
}

/// Family of an already-normalized form (内→うち and 途端→とたん are folded by `normalize_jp`).
fn time_family(s: &str) -> Option<TimeFamily> {
    if s.contains("とたん") {
        Some(TimeFamily::Totan)
    } else if s.contains("ついで") {
        Some(TimeFamily::Tsuide)
    } else if s.contains("ところ") {
        Some(TimeFamily::Tokoro)
    } else if s.ends_with("うちに") {
        Some(TimeFamily::Uchi)
    } else {
        None
    }
}

fn target_family(targets: &[String]) -> Option<TimeFamily> {
    targets.iter().find_map(|t| time_family(t))
}

fn is_target(s: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| t == s)
}

/// `jp_after` (normalized, punctuation stripped) ends in a request / invitation /
/// volitional / desire form — impossible after たとたん.
fn after_is_request_or_volitional(after: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "ください",
        "ましょう",
        "ましょうか",
        "なさい",
        "てくれない",
        "でくれない",
        "てくれ",
        "ませんか",
        "てほしい",
        "たい",
        "よう",
        "こう",
    ];
    ENDINGS.iter().any(|e| after.ends_with(e))
        || (after.ends_with("ろう") && !after.ends_with("だろう"))
}

/// Host part of a ta-totan target before とたん（に） (e.g. "た", "立った").
fn totan_host(target: &str) -> Option<&str> {
    target
        .strip_suffix("とたんに")
        .or_else(|| target.strip_suffix("とたん"))
        .filter(|h| h.ends_with('た') || h.ends_with('だ'))
}

/// Host part of an uchi-ni target before うちに ("" for short cards, "若い" / "静かな" for full).
fn uchi_host(target: &str) -> Option<&str> {
    target.strip_suffix("うちに")
}

fn is_aida_ni(s: &str) -> Option<&str> {
    s.strip_suffix("あいだに")
        .or_else(|| s.strip_suffix("間に"))
}

/// 間に / あいだに on an uchi-ni card.
/// - `Some(true)` → AlmostRight[`synonym`]: bare 間に on a short blank, or host+間に
///   matching a full-host target (若い間に / 静かな間に), including ない hosts.
/// - `Some(false)` → structural Incorrect: bare 間に / あいだに on a full-host card
///   (若いうちに / 静かなうちに), where the blank already includes the host.
fn aida_ni_on_uchi_card(s: &str, targets: &[String], before: &str) -> Option<bool> {
    let user_host = is_aida_ni(s)?;
    let full_host_card = targets
        .iter()
        .any(|t| uchi_host(t).is_some_and(|h| !h.is_empty()));
    // Bare 間に alone cannot fill a blank that expects 若いうちに / 静かなうちに.
    if user_host.is_empty() && full_host_card {
        return Some(false);
    }
    for t in targets {
        let Some(host) = uchi_host(t) else {
            continue;
        };
        if host == user_host {
            let effective = if host.is_empty() { before } else { host };
            if !effective.is_empty() {
                return Some(true);
            }
        }
    }
    None
}

const TOKORO_STAGE_FORMS: &[&str] = &["ところだ", "ところです", "ところだった", "ところでした"];

fn after_acts_on_scene(after: &str) -> bool {
    const CUES: &[&str] = &[
        "見",
        "みら",
        "みつ",
        "みか",
        "起",
        "おこ",
        "助",
        "たす",
        "呼び止",
        "よびと",
        "捕ま",
        "つかま",
        "撮",
        "すみません",
        "すいません",
        "申し訳",
        "失礼",
    ];
    CUES.iter().any(|c| after.contains(c))
}

fn is_tokoro_synonym_form(s: &str, before: &str, after: &str) -> bool {
    if s == "ところを" {
        return after_acts_on_scene(after);
    }
    TOKORO_STAGE_FORMS.contains(&s) || (s == "ところ" && before.ends_with('た'))
}

fn is_formation_structural_error(s: &str, targets: &[String], before: &str, after: &str) -> bool {
    let Some(tf) = target_family(targets) else {
        return false;
    };
    match (tf, time_family(s)) {
        (TimeFamily::Tokoro, Some(TimeFamily::Tokoro)) => !is_tokoro_synonym_form(s, before, after),
        // Same family but not exact (formation, never typo) or a cross-family mix-up.
        (_, Some(_)) => true,
        (TimeFamily::Uchi, None) => aida_ni_on_uchi_card(s, targets, before) == Some(false),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit21_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit21_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped != norm_in && !stripped.is_empty() {
        return targets.iter().find(|t| t.as_str() == stripped).cloned();
    }
    None
}

/// Unit 21 hard `Incorrect` formation / mix-up errors (before near-miss and confusable).
pub(super) fn is_unit21_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit21_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || is_target(s, targets) {
        return false;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);

    if matches!(time_family(s), Some(TimeFamily::Totan)) && after_is_request_or_volitional(&after) {
        return true;
    }
    is_formation_structural_error(s, targets, &before, &after)
}

/// Unit 21 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit21_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit21_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || is_target(s, targets) {
        return None;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let wanted = wanted_display(targets);

    match target_family(targets)? {
        TimeFamily::Uchi => {
            if aida_ni_on_uchi_card(s, targets, &before) == Some(true) {
                return Some((
                    format!(
                        "Almost! 間に just marks a time span; here the action beats a change → {wanted}"
                    ),
                    "synonym",
                ));
            }
        }
        TimeFamily::Totan => {
            for t in targets {
                let Some(host) = totan_host(t) else {
                    continue;
                };
                let when_forms = [
                    format!("{host}ら"),
                    format!("{host}とき"),
                    format!("{host}時"),
                ];
                let short_stem_ru = host == "た" && !before.ends_with('し') && s == "ると";
                if when_forms.iter().any(|f| f == s) || short_stem_ru {
                    return Some((
                        format!(
                            "Almost! That is a neutral 'when'; this card wants the very moment (suddenly) → {wanted}"
                        ),
                        "synonym",
                    ));
                }
            }
        }
        TimeFamily::Tokoro => {
            if is_tokoro_synonym_form(s, &before, &after) {
                let msg = if s == "ところを" {
                    format!(
                        "Almost! ところを fits when the main verb acts on you; this card wants → {wanted}"
                    )
                } else {
                    format!(
                        "Almost! That only names the stage; just as…, something interrupted → {wanted}"
                    )
                };
                return Some((msg, "synonym"));
            }
        }
        TimeFamily::Tsuide => {}
    }
    None
}

/// For Unit 21 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path. Other units unchanged.
pub(super) fn unit21_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit21_slug(grammar_slug) {
        return norm_in;
    }
    let stripped = strip_decorative_prefix(&norm_in);
    if stripped.is_empty() || stripped == norm_in.as_str() {
        norm_in
    } else {
        stripped.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    const PREFIXES: [&str; 3] = ["", "🌸", "😀"];

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    /// Seed card for `slug` whose primary answer is `answer` and whose `jp_before`
    /// contains `needle`.
    fn card(slug: &str, answer: &str, needle: &str) -> &'static crate::seed_data::SeedSentence {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
        crate::seed_data_extra::sentences_for_grammar(g)
            .into_iter()
            .find(|s| s.answer == answer && s.jp_before.contains(needle))
            .unwrap_or_else(|| panic!("no {slug} card {answer} / {needle}"))
    }

    fn grade_on(slug: &str, s: &crate::seed_data::SeedSentence, input: &str) -> GradeOutcome {
        let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
        grade_answer(
            input,
            s.answer,
            &alts,
            s.hint,
            slug,
            s.jp_after,
            s.jp_before,
        )
    }

    fn assert_synonym_naming(o: GradeOutcome, wanted: &str, ctx: &str) {
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym", "{ctx}: {hint}");
                assert!(
                    hint.contains(wanted),
                    "{ctx}: hint must name {wanted}: {hint}"
                );
            }
            other => panic!("{ctx}: expected AlmostRight[synonym], got {other:?}"),
        }
    }

    #[test]
    fn unit21_slug_gate_blocks_other_units() {
        for slug in UNIT21_SLUGS {
            assert!(is_unit21_slug(slug));
        }
        for slug in [
            "tokoro-da",
            "ni-yotte",
            "aida-ni",
            "tara-conditional",
            "nagara",
        ] {
            assert!(!is_unit21_slug(slug));
        }
        assert!(!is_unit21_structural_error(
            "のうちに",
            &[n("うちに")],
            "",
            "tokoro-da",
            "。",
            "熱い"
        ));
        assert!(try_unit21_emoji_exact_correct("🌸うちに", &[n("うちに")], "ni-yotte").is_none());
        assert!(
            try_unit21_near_miss("ところだ", &[n("ところに")], "", "tokoro-da", "。", "").is_none()
        );
        assert_eq!(unit21_grade_input("🌸うちに".into(), "passive"), "🌸うちに");
        assert_eq!(unit21_grade_input("🌸うちに".into(), "uchi-ni"), "うちに");
        assert_eq!(
            unit21_grade_input("😀ところへ".into(), "tokoro-e"),
            "ところへ"
        );
    }

    #[test]
    fn unit21_every_seed_answer_and_alt_correct_bare_and_emoji() {
        for slug in UNIT21_SLUGS {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            let sents = crate::seed_data_extra::sentences_for_grammar(g);
            assert!(sents.len() >= 6, "{slug} needs 6+ cards");
            for s in sents {
                for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                    for prefix in PREFIXES {
                        let input = format!("{prefix}{form}");
                        assert!(
                            matches!(grade_on(slug, s, &input), GradeOutcome::Correct { .. }),
                            "{slug}: {input} must be Correct on {}",
                            s.jp_before
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn unit21_uchi_ni_keep_fix_replaces_gakusei_with_natsuyasumi() {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == "uchi-ni")
            .expect("uchi-ni");
        let sents = crate::seed_data_extra::sentences_for_grammar(g);
        assert!(
            sents
                .iter()
                .all(|s| !s.jp_before.contains("[学生|がくせい]の"))
        );
        assert!(
            sents
                .iter()
                .any(|s| s.jp_before == "[夏休|なつやす]みの" && s.answer == "うちに")
        );
        assert_eq!(g.match_patterns, &["〈uchi-ni〉"]);
    }

    #[test]
    fn unit21_uchi_kanji_spelling_is_correct_equivalent() {
        let warm = card("uchi-ni", "うちに", "温");
        assert!(warm.alt_answers.contains(&"内に"));
        let hot = card("uchi-ni", "うちに", "熱");
        let young = card("uchi-ni", "若いうちに", "");
        for prefix in PREFIXES {
            for (s, input) in [(warm, "内に"), (hot, "内に"), (young, "若い内に")] {
                let input = format!("{prefix}{input}");
                assert!(
                    matches!(grade_on("uchi-ni", s, &input), GradeOutcome::Correct { .. }),
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn unit21_uchi_formation_incorrect_bare_and_emoji() {
        let hot = card("uchi-ni", "うちに", "熱");
        let summer = card("uchi-ni", "うちに", "夏休");
        let young = card("uchi-ni", "若いうちに", "");
        let quiet = card("uchi-ni", "静かなうちに", "周");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (hot, "のうちに"),
            (hot, "なうちに"),
            (hot, "だうちに"),
            (hot, "ないうちに"),
            (hot, "そのうちに"),
            (summer, "のうちに"),
            (young, "若いのうちに"),
            (young, "若いなうちに"),
            (young, "わかいのうちに"),
            (quiet, "静かのうちに"),
            (quiet, "静かうちに"),
            (quiet, "しずかのうちに"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("uchi-ni", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
        }
        // Structural check alone (independent of known_incorrect) for unlisted forms.
        assert!(is_unit21_structural_error(
            &n("😀しずかのうちに"),
            &[n("静かなうちに"), n("しずかなうちに")],
            "",
            "uchi-ni",
            "勉強しておこう。",
            "朝、周りが"
        ));
    }

    #[test]
    fn unit21_uchi_aida_ni_synonym_including_after_nai() {
        let hot = card("uchi-ni", "うちに", "熱");
        let listening = card("uchi-ni", "うちに", "聞");
        let quiet = card("uchi-ni", "静かなうちに", "周");
        let young = card("uchi-ni", "若いうちに", "");
        for prefix in PREFIXES {
            for (s, input) in [
                (hot, "間に"),
                (hot, "あいだに"),
                (listening, "間に"),
                (quiet, "静かな間に"),
                (young, "若い間に"),
            ] {
                let input = format!("{prefix}{input}");
                assert_synonym_naming(grade_on("uchi-ni", s, &input), &n(s.answer), &input);
            }
        }
        let dark = card("uchi-ni", "うちに", "暗");
        let forget = card("uchi-ni", "うちに", "忘");
        for prefix in PREFIXES {
            for s in [dark, forget] {
                for near in ["間に", "あいだに"] {
                    let input = format!("{prefix}{near}");
                    assert_synonym_naming(grade_on("uchi-ni", s, &input), &n(s.answer), &input);
                }
            }
        }
    }

    #[test]
    fn unit21_uchi_bare_aida_ni_incorrect_on_full_host_cards() {
        let young = card("uchi-ni", "若いうちに", "");
        let quiet = card("uchi-ni", "静かなうちに", "周");
        for prefix in PREFIXES {
            for (s, bad) in [
                (young, "間に"),
                (young, "あいだに"),
                (quiet, "間に"),
                (quiet, "あいだに"),
            ] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("uchi-ni", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
        }
        // Structural check alone (before generic CONFUSABLE うちに↔間に).
        assert!(is_unit21_structural_error(
            &n("間に"),
            &[n("若いうちに"), n("わかいうちに")],
            "",
            "uchi-ni",
            "、いろいろな国へ行ってみたい。",
            ""
        ));
        assert!(is_unit21_structural_error(
            &n("😀あいだに"),
            &[n("静かなうちに"), n("しずかなうちに")],
            "",
            "uchi-ni",
            "、勉強しておこう。",
            "朝、周りが"
        ));
    }

    #[test]
    fn unit21_totan_kanji_and_ni_variants_correct() {
        let left = card("ta-totan", "たとたん", "家");
        let stood = card("ta-totan", "立ったとたん", "椅子");
        for prefix in PREFIXES {
            for (s, input) in [
                (left, "た途端"),
                (left, "た途端に"),
                (left, "たとたんに"),
                (stood, "立った途端"),
                (stood, "立った途端に"),
                (stood, "たったとたんに"),
            ] {
                let input = format!("{prefix}{input}");
                assert!(
                    matches!(
                        grade_on("ta-totan", s, &input),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn unit21_totan_formation_incorrect_never_typo() {
        let left = card("ta-totan", "たとたん", "家");
        let stood = card("ta-totan", "立ったとたん", "椅子");
        let arrived = card("ta-totan", "着いたとたん", "駅");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (left, "とたん"),
            (left, "とたんに"),
            (left, "るとたん"),
            (left, "てとたん"),
            (left, "だとたん"),
            (left, "たとたんを"),
            (left, "たとたんで"),
            (left, "たのとたん"),
            (left, "途端"),
            (left, "たとたんには"),
            (stood, "立つとたん"),
            (stood, "立ってとたん"),
            (stood, "立ちとたん"),
            (stood, "立つ途端に"),
            (stood, "たつとたん"),
            (stood, "立てたとたん"),
            (arrived, "着くとたん"),
            (arrived, "着いてとたん"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("ta-totan", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
        }
    }

    #[test]
    fn unit21_totan_tara_toki_are_synonym_near_misses() {
        let left = card("ta-totan", "たとたん", "家");
        let saw = card("ta-totan", "たとたんに", "顔");
        let stood = card("ta-totan", "立ったとたん", "椅子");
        for prefix in PREFIXES {
            for (s, input) in [
                (left, "たら"),
                (left, "たとき"),
                (left, "ると"),
                (saw, "たら"),
                (stood, "立ったら"),
                (stood, "立ったとき"),
                (stood, "立った時"),
            ] {
                let input = format!("{prefix}{input}");
                assert_synonym_naming(grade_on("ta-totan", s, &input), &n(s.answer), &input);
            }
        }
    }

    #[test]
    fn unit21_totan_before_request_or_volition_is_incorrect() {
        // Decision 8: たとたん cannot head a request / volitional main clause.
        let warm = card("uchi-ni", "うちに", "温");
        let quiet = card("uchi-ni", "静かなうちに", "周");
        let errand = card("tsuide-ni", "ついでに", "コンビニ");
        for prefix in PREFIXES {
            for (slug, s) in [("uchi-ni", warm), ("uchi-ni", quiet), ("tsuide-ni", errand)] {
                for bad in ["たとたん", "とたんに", "た途端"] {
                    let input = format!("{prefix}{bad}");
                    assert!(
                        is_unit21_structural_error(
                            &n(&input),
                            &[n(s.answer)],
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        "{input} before {}",
                        s.jp_after
                    );
                    assert_eq!(
                        grade_on(slug, s, &input),
                        GradeOutcome::Incorrect,
                        "{input}"
                    );
                }
            }
        }
        assert!(after_is_request_or_volitional(&n("、食べてください。")));
        assert!(after_is_request_or_volitional(&n("勉強しておこう。")));
        assert!(after_is_request_or_volitional(&n(
            "、手紙を出してくれない？"
        )));
        assert!(!after_is_request_or_volitional(&n("、雨が降ってきた。")));
        assert!(!after_is_request_or_volitional(&n("、雨が降るだろう。")));
    }

    #[test]
    fn unit21_tsuide_formation_incorrect_bare_and_emoji() {
        let shopping = card("tsuide-ni", "ついでに", "買");
        let errand = card("tsuide-ni", "ついでに", "コンビニ");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (shopping, "ついでで"),
            (shopping, "のついでに"),
            (shopping, "ついで"),
            (shopping, "ついでの"),
            (shopping, "ついでは"),
            (errand, "のついでに"),
            (errand, "だついでに"),
            (errand, "ながら"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("tsuide-ni", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.jp_before
                );
            }
        }
    }

    #[test]
    fn unit21_tokoro_formation_incorrect_bare_and_emoji() {
        let visit = card("tokoro-e", "ところに", "かけよう");
        let meal = card("tokoro-e", "ところへ", "食事");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (visit, "のところに"),
            (visit, "だところに"),
            (visit, "ところにへ"),
            (visit, "ところは"),
            (visit, "ところが"),
            (meal, "のところへ"),
            (meal, "ところへに"),
            (meal, "ところ"),
            (meal, "ところから"),
            (visit, "ところで"),
            (meal, "ところで"),
            (visit, "ところを"),
            (meal, "ところを"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("tokoro-e", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.jp_before
                );
            }
        }
    }

    #[test]
    fn unit21_tokoro_da_and_variants_are_synonym_naming_target() {
        // Decision 7: ところだ (stage) on a tokoro-e card → AlmostRight[synonym].
        let visit = card("tokoro-e", "ところに", "かけよう");
        let meal = card("tokoro-e", "ところへ", "食事");
        let home = card("tokoro-e", "ところに", "帰");
        for prefix in PREFIXES {
            for (s, input) in [
                (visit, "ところだ"),
                (visit, "ところです"),
                (visit, "ところでした"),
                (meal, "ところだった"),
                (home, "ところ"),
            ] {
                let input = format!("{prefix}{input}");
                assert_synonym_naming(grade_on("tokoro-e", s, &input), &n(s.answer), &input);
            }
        }
        // Decision 4: ところを is Correct where the card lists it.
        let stopped = card("tokoro-e", "ところに", "会社");
        for prefix in PREFIXES {
            let input = format!("{prefix}ところを");
            assert!(
                matches!(
                    grade_on("tokoro-e", stopped, &input),
                    GradeOutcome::Correct { .. }
                ),
                "{input}"
            );
        }
    }

    #[test]
    fn unit21_cross_slug_mixups_are_incorrect() {
        let visit = card("tokoro-e", "ところに", "かけよう");
        let left = card("ta-totan", "たとたん", "家");
        let shopping = card("tsuide-ni", "ついでに", "買");
        let hot = card("uchi-ni", "うちに", "熱");
        let cases: &[(&str, &crate::seed_data::SeedSentence, &str)] = &[
            ("tokoro-e", visit, "うちに"),
            ("tokoro-e", visit, "ついでに"),
            ("tokoro-e", visit, "とたんに"),
            ("ta-totan", left, "ところに"),
            ("ta-totan", left, "ついでに"),
            ("tsuide-ni", shopping, "うちに"),
            ("tsuide-ni", shopping, "ところに"),
            ("uchi-ni", hot, "ところに"),
            ("uchi-ni", hot, "ついでに"),
        ];
        for prefix in PREFIXES {
            for &(slug, s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert!(
                    is_unit21_structural_error(
                        &n(&input),
                        &[n(s.answer)],
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    "{slug}: {input}"
                );
                assert_eq!(
                    grade_on(slug, s, &input),
                    GradeOutcome::Incorrect,
                    "{slug}: {input}"
                );
            }
        }
    }

    #[test]
    fn unit21_emoji_exact_helper_parity() {
        let targets = vec![n("ところに"), n("ところへ")];
        assert_eq!(
            try_unit21_emoji_exact_correct(&n("🌸ところへ"), &targets, "tokoro-e"),
            Some(n("ところへ"))
        );
        assert_eq!(
            try_unit21_emoji_exact_correct(&n("😀ところに"), &targets, "tokoro-e"),
            Some(n("ところに"))
        );
        assert_eq!(
            try_unit21_emoji_exact_correct(&n("ところに"), &targets, "tokoro-e"),
            None
        );
    }
}
