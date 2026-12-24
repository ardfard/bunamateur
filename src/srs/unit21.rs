//! Unit 21 grading: part 1 time phrases (〜うちに / 〜たとたん / 〜ついでに /
//! 〜ところに・〜ところへ) and part 2 change patterns (〜につれて / 〜一方だ /
//! 〜ば〜ほど / `contrast-change`).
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
//!
//! # Part 2 design decisions
//! 9. **につれて / につれ** are Correct-equivalents on every current seed card (both
//!    listed as answer/alt). If a future card listed only one, the other would be
//!    **AlmostRight[`register`]** (written につれ vs spoken につれて).
//! 10. **一方です / いっぽうだ / いっぽうです** stay Correct via seed alts (and 一方→
//!     いっぽう in `normalize_jp`). Past 一方だった / 一方でした likewise. A present
//!     copula on a past card (or the reverse) is left to the generic tense path.
//! 11. **一方で on a 一方だ card** is grammatical contrast ("while / on the other
//!     hand") → **AlmostRight[`synonym`]** when `jp_after` continues (、 or 。 plus
//!     more text). Truly sentence-final 一方で。 on a 一方だ card is hard Incorrect.
//!     It is never listed in `known_incorrect.json`.
//! 12. **Grammatical different meaning** among the change family (ようになった where
//!     only につれて fits, 一方だ on a につれて card when the after-clause does not
//!     continue with 、, ば〜ほど on a contrast card, …) is **AlmostRight[`synonym`]**
//!     naming the card's own target, and only when the form is grammatical after the
//!     shown host. Ungrammatical mix-ups (につれて with a sentence-final 。, 一方だ
//!     before a 、 continuation, noun host + ようになった) are hard Incorrect.
//! 13. **Formation** is hard Incorrect, never typo: ×たにつれて / ×ますにつれて /
//!     ×のにつれて / ×増えた一方だ / ×ます一方だ / ×一方だです / ×高ければ高くほど /
//!     ×読むば読むほど / ×読めば読んだほど / missing ば〜ほど repeat / ×なりました
//!     without よう. Command / request / volition after につれて is also hard Incorrect.
//! 14. **ば〜ほど** full-form cards compare both repeated halves and the ば / ければ /
//!     なら host. Try every ば so verbs that contain ば (がんばる / 伸ばす) still
//!     parse. Ichidan ければ (続ければ) falls through to the verb branch. Mixed
//!     kanji/kana (読めばよむほど) is Correct when the reading matches a target.
//!     Same-host variants (練習すれば練習するほど, 静かならば静かなほど) are
//!     **AlmostRight[`synonym`]**. **ばいい / ばよかった** in a ば〜ほど blank are
//!     ungrammatical in that context → Incorrect; they stay different patterns, not alts.
//! 15. **にしたがって** is not taught here; it is not a near-miss unless a later card
//!     lists it. **hodo** is out of this unit's slug gate (no lesson/seed in this PR).

/// Unit 21 grammar slugs (part 1 time phrases + part 2 change patterns).
const UNIT21_SLUGS: &[&str] = &[
    "uchi-ni",
    "ta-totan",
    "tsuide-ni",
    "tokoro-e",
    "ni-tsurete",
    "ippou-da",
    "ba-hodo",
    "contrast-change",
];

const UNIT21_PART2_SLUGS: &[&str] = &["ni-tsurete", "ippou-da", "ba-hodo", "contrast-change"];

fn is_unit21_slug(slug: &str) -> bool {
    UNIT21_SLUGS.contains(&slug)
}

fn is_unit21_part2_slug(slug: &str) -> bool {
    UNIT21_PART2_SLUGS.contains(&slug)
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
// Unit 21 part 2: につれて / 一方だ / ば〜ほど / contrast-change
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeFamily {
    Tsurete,
    IppouDa,
    IppouDe,
    YouNiNaru,
    BaHodo,
}

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn drop_last_char(s: &str) -> &str {
    match s.char_indices().next_back() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

fn e_to_u(c: char) -> Option<char> {
    Some(match c {
        'え' => 'う',
        'け' => 'く',
        'げ' => 'ぐ',
        'せ' => 'す',
        'て' => 'つ',
        'ね' => 'ぬ',
        'べ' => 'ぶ',
        'め' => 'む',
        'れ' => 'る',
        _ => return None,
    })
}

/// `jp_after` starts a second clause with 、 / ， / ,, so につれて can fit.
fn after_starts_with_comma(jp_after: &str) -> bool {
    let t = crate::nlp::strip_ruby_text(jp_after);
    let t = t.trim_start();
    t.starts_with('、') || t.starts_with('，') || t.starts_with(',')
}

/// `jp_after` still continues the discourse, so a clause-linker can fit.
///
/// Continuations: 、 / ， / , or a period (。 / ． / .) followed by more text
/// (…一方で。[休]む時間もない。). A bare sentence-final period is not a continuation.
/// につれて uses only the comma check: a following sentence does not complete it.
fn after_continues_clause(jp_after: &str) -> bool {
    if after_starts_with_comma(jp_after) {
        return true;
    }
    let t = crate::nlp::strip_ruby_text(jp_after);
    let t = t.trim_start();
    for end in ['。', '．', '.'] {
        if let Some(rest) = t.strip_prefix(end)
            && !rest.trim_start().is_empty()
        {
            return true;
        }
    }
    false
}

fn host_looks_like_dict_verb(host: &str) -> bool {
    matches!(
        last_char(host),
        Some('る' | 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む')
    )
}

fn host_looks_like_i_adj(host: &str) -> bool {
    last_char(host) == Some('い') && host.chars().count() >= 2
}

fn ippou_copula_ending(s: &str) -> Option<&'static str> {
    const ENDINGS: &[&str] = &[
        "いっぽうでした",
        "いっぽうだった",
        "いっぽうです",
        "いっぽうだ",
        "いっぽうで",
    ];
    ENDINGS.iter().copied().find(|e| s.ends_with(e))
}

fn you_ni_naru_ending(s: &str) -> Option<&'static str> {
    const ENDINGS: &[&str] = &[
        "ようになりました",
        "ようになります",
        "ようになった",
        "ようになる",
    ];
    ENDINGS.iter().copied().find(|e| s.ends_with(e))
}

fn fold_kana_reading(s: &str) -> String {
    s.chars()
        .map(|c| {
            let code = c as u32;
            if (0x30A1..=0x30F6).contains(&code) {
                char::from_u32(code - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// Hiragana reading of a short ば〜ほど half, so 読む and よむ compare equal.
fn jp_reading(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    // Halves are short; do not tokenize a huge paste.
    if s.chars().count() > 64 {
        return fold_kana_reading(s);
    }
    let wk = crate::nlp::WkSubjectLookup::default();
    let analysis = crate::nlp::analyze_japanese_text(s, &wk);
    let mut out = String::new();
    for tok in analysis.tokens {
        if tok.reading.is_empty() {
            out.push_str(&fold_kana_reading(&tok.surface));
        } else {
            out.push_str(&fold_kana_reading(&tok.reading));
        }
    }
    if out.is_empty() {
        fold_kana_reading(s)
    } else {
        out
    }
}

fn same_jp_word(a: &str, b: &str) -> bool {
    a == b || (!a.is_empty() && !b.is_empty() && jp_reading(a) == jp_reading(b))
}

fn dict_from_ba_stem(stem: &str) -> Option<String> {
    if stem.is_empty() {
        return None;
    }
    if stem == "すれ" || stem.ends_with("すれ") {
        let head = stem.strip_suffix("すれ").unwrap_or("");
        return Some(format!("{head}する"));
    }
    if stem == "くれ" {
        return Some("くる".into());
    }
    if stem == "これ" {
        return Some("くる".into());
    }
    let last = last_char(stem)?;
    // Ichidan: たべれ → たべる (stem already includes れ).
    if last == 'れ' && stem.chars().count() >= 2 {
        return Some(format!("{}る", drop_last_char(stem)));
    }
    let u = e_to_u(last)?;
    Some(format!("{}{u}", drop_last_char(stem)))
}

/// Nをする and Nする are the same する-verb host (練習をする / 練習する).
fn canon_ba_hodo_key(key: String) -> String {
    if let Some(head) = key.strip_suffix("をする")
        && !head.is_empty()
    {
        format!("{head}する")
    } else {
        key
    }
}

/// Repeated host of a well-formed ば〜ほど, as a hiragana reading.
fn ba_hodo_host_key(s: &str) -> Option<String> {
    // Cloze answers are short; a huge paste is not a ば〜ほど fill.
    if s.chars().count() > 64 {
        return None;
    }
    let body = s.strip_suffix("ほど")?;
    if body.is_empty() {
        return None;
    }
    // い-adj: 高ければ高いほど / よければよいほど / 頭がよければ頭がいいほど.
    // A failed ければ match falls through so ichidan 続ければ続けるほど is still a verb.
    if let Some(idx) = body.rfind("ければ") {
        let left = &body[..idx];
        let right = &body[idx + "ければ".len()..];
        if !left.is_empty() && !right.is_empty() {
            let adj = format!("{left}い");
            // いい-compounds: …よければ + …いいほど. かわいい / 可愛い / こわいい
            // keep ければ, so ×かわよければかわいいほど is rejected.
            let yo_ok = left.ends_with('よ') && {
                let base: String = left.chars().take(left.chars().count() - 1).collect();
                let ii = format!("{base}いい");
                let yoi = format!("{base}よい");
                let yoi_kanji = format!("{base}良い");
                !crate::nlp::unit21_ii_ke_exception(&ii)
                    && !crate::nlp::unit21_ii_ke_exception(right)
                    && (same_jp_word(right, &ii)
                        || same_jp_word(right, &yoi)
                        || same_jp_word(right, &yoi_kanji)
                        || same_jp_word(right, &adj))
            };
            if same_jp_word(right, &adj) || yo_ok {
                return Some(canon_ba_hodo_key(jp_reading(right)));
            }
        }
    }
    if let Some(idx) = body.rfind("であれば") {
        let left = &body[..idx];
        let right = &body[idx + "であれば".len()..];
        if !left.is_empty()
            && (same_jp_word(right, &format!("{left}な"))
                || same_jp_word(right, &format!("{left}である"))
                || same_jp_word(right, "ある"))
        {
            return Some(canon_ba_hodo_key(jp_reading(left)));
        }
    }
    // ならば before なら, so 静かならば静かなほど is not split as なら + ば….
    for marker in ["ならば", "なら"] {
        if let Some(idx) = body.rfind(marker) {
            let left = &body[..idx];
            let right = &body[idx + marker.len()..];
            if !left.is_empty() && same_jp_word(right, &format!("{left}な")) {
                return Some(canon_ba_hodo_key(jp_reading(left)));
            }
        }
    }
    // Verb: try every ば from the right so がんばればがんばるほど splits at the
    // conditional ば, not the ば inside がんば.
    for (i, c) in body.char_indices().rev() {
        if c != 'ば' {
            continue;
        }
        let left = &body[..i];
        let right = &body[i + c.len_utf8()..];
        if left.is_empty() || right.is_empty() {
            continue;
        }
        let Some(dict) = dict_from_ba_stem(left) else {
            continue;
        };
        // 練習をする / 練習する / short する are the same host.
        let dict_key = canon_ba_hodo_key(jp_reading(&dict));
        let right_key = canon_ba_hodo_key(jp_reading(right));
        let short_suru = right_key == "する" && dict_key.ends_with("する");
        if dict_key == right_key || short_suru || same_jp_word(&dict, right) {
            return Some(dict_key);
        }
    }
    None
}

/// Well-formed ば〜ほど (both halves + host).
fn well_formed_ba_hodo(s: &str) -> bool {
    ba_hodo_host_key(s).is_some()
}

fn ba_hodo_same_pattern(a: &str, b: &str) -> bool {
    match (ba_hodo_host_key(a), ba_hodo_host_key(b)) {
        (Some(ka), Some(kb)) => ka == kb,
        _ => false,
    }
}

fn ba_hodo_reading_equivalent_target(s: &str, targets: &[String]) -> Option<String> {
    if !well_formed_ba_hodo(s) {
        return None;
    }
    targets
        .iter()
        .find(|t| well_formed_ba_hodo(t) && same_jp_word(s, t))
        .cloned()
}

fn looks_like_ba_hodo_attempt(s: &str) -> bool {
    s.ends_with("ほど")
        && (s.contains('ば')
            || s.contains("ければ")
            || s.contains("なら")
            || s.contains("であれば"))
}

fn looks_like_ba_advice(s: &str) -> bool {
    s.ends_with("ばいい")
        || s.ends_with("ばいいです")
        || s.ends_with("ばよかった")
        || s.ends_with("ばよかったです")
        || s.contains("ばいい")
        || s.contains("ばよかった")
}

fn change_family(s: &str) -> Option<ChangeFamily> {
    if you_ni_naru_ending(s).is_some() {
        return Some(ChangeFamily::YouNiNaru);
    }
    if let Some(end) = ippou_copula_ending(s) {
        return if end.ends_with('で') {
            Some(ChangeFamily::IppouDe)
        } else {
            Some(ChangeFamily::IppouDa)
        };
    }
    if s.contains("につれ") {
        return Some(ChangeFamily::Tsurete);
    }
    if well_formed_ba_hodo(s) || looks_like_ba_hodo_attempt(s) {
        return Some(ChangeFamily::BaHodo);
    }
    None
}

fn change_target_family(targets: &[String]) -> Option<ChangeFamily> {
    targets.iter().find_map(|t| match change_family(t) {
        Some(ChangeFamily::IppouDe) => Some(ChangeFamily::IppouDa),
        other => other,
    })
}

fn is_bare_tsurete(s: &str) -> bool {
    s == "につれて" || s == "につれ"
}

fn host_ends_with_particle(host: &str) -> bool {
    matches!(
        last_char(host),
        Some('は' | 'が' | 'を' | 'に' | 'の' | 'と' | 'も' | 'へ' | 'で' | 'や')
    )
}

fn tsurete_host_ok(before: &str) -> bool {
    !before.is_empty() && (host_looks_like_dict_verb(before) || !host_ends_with_particle(before))
}

fn tsurete_grammatical(before: &str, jp_after: &str) -> bool {
    if !tsurete_host_ok(before) || !after_starts_with_comma(jp_after) {
        return false;
    }
    let after = plain_jp_context(jp_after);
    !after_is_request_or_volitional(&after)
}

fn ippou_da_grammatical(before: &str, jp_after: &str) -> bool {
    // 一方だ is sentence-final. A following sentence after 。 is fine; only a
    // comma continuation makes it ungrammatical.
    if after_starts_with_comma(jp_after) {
        return false;
    }
    host_looks_like_dict_verb(before) && !host_looks_like_i_adj(before)
}

fn ippou_de_grammatical(before: &str) -> bool {
    host_looks_like_dict_verb(before)
}

fn you_ni_grammatical(before: &str) -> bool {
    host_looks_like_dict_verb(before)
}

fn is_well_formed_change_form(s: &str) -> bool {
    match change_family(s) {
        Some(ChangeFamily::Tsurete) => {
            if is_bare_tsurete(s) {
                true
            } else if let Some(host) = s
                .strip_suffix("につれて")
                .or_else(|| s.strip_suffix("につれ"))
            {
                !host.is_empty()
                    && !host.ends_with('た')
                    && !host.ends_with('だ')
                    && !host.ends_with("ます")
                    && !host.ends_with('て')
                    && !host.ends_with('で')
                    && !host.ends_with('の')
                    && (host_looks_like_dict_verb(host) || !host_ends_with_particle(host))
            } else {
                false
            }
        }
        Some(ChangeFamily::IppouDa) | Some(ChangeFamily::IppouDe) => {
            let Some(end) = ippou_copula_ending(s) else {
                return false;
            };
            let host = s.strip_suffix(end).unwrap_or("");
            if host.is_empty() {
                return true;
            }
            host_looks_like_dict_verb(host) && !host.ends_with('た') && !host.ends_with("ます")
        }
        Some(ChangeFamily::YouNiNaru) => {
            let Some(end) = you_ni_naru_ending(s) else {
                return false;
            };
            let host = s.strip_suffix(end).unwrap_or("");
            host.is_empty() || host_looks_like_dict_verb(host)
        }
        Some(ChangeFamily::BaHodo) => well_formed_ba_hodo(s),
        None => false,
    }
}

fn grammatical_after_host(s: &str, before: &str, jp_after: &str) -> bool {
    if !is_well_formed_change_form(s) {
        return false;
    }
    match change_family(s) {
        Some(ChangeFamily::Tsurete) => tsurete_grammatical(before, jp_after),
        Some(ChangeFamily::IppouDa) => ippou_da_grammatical(before, jp_after),
        Some(ChangeFamily::IppouDe) => ippou_de_grammatical(before),
        Some(ChangeFamily::YouNiNaru) => you_ni_grammatical(before),
        // Full-form ば〜ほど only fills a blank that expects that pattern.
        Some(ChangeFamily::BaHodo) => well_formed_ba_hodo(s),
        None => false,
    }
}

fn is_ippou_tense_or_register_variant(s: &str, targets: &[String]) -> bool {
    let Some(user_end) = ippou_copula_ending(s) else {
        return false;
    };
    if user_end.ends_with('で') {
        return false;
    }
    let user_host = s.strip_suffix(user_end).unwrap_or("");
    targets.iter().any(|t| {
        ippou_copula_ending(t)
            .is_some_and(|te| !te.ends_with('で') && t.strip_suffix(te).unwrap_or("") == user_host)
    })
}

fn is_ippou_conditional(s: &str) -> bool {
    s.ends_with("だったら") || s.ends_with("でしたら")
}

fn is_ni_tsukete(s: &str) -> bool {
    s == "につけて" || s == "につけ" || s.ends_with("につけて") || s.ends_with("につけ")
}

fn hint_kanji_target(wanted: &str) -> String {
    wanted.replace("いっぽう", "一方")
}

fn is_tsurete_register_variant(s: &str, targets: &[String]) -> bool {
    if !is_bare_tsurete(s) {
        return false;
    }
    targets.iter().any(|t| is_bare_tsurete(t) && t != s)
}

fn is_part2_structural_error(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_after: &str,
    before: &str,
) -> bool {
    if !is_unit21_part2_slug(grammar_slug) {
        return false;
    }
    let after = plain_jp_context(jp_after);
    if matches!(change_family(s), Some(ChangeFamily::Tsurete))
        && after_is_request_or_volitional(&after)
    {
        return true;
    }
    if change_family(s) == Some(ChangeFamily::IppouDe)
        && change_target_family(targets) == Some(ChangeFamily::IppouDa)
        && !after_continues_clause(jp_after)
    {
        // Sentence-final …一方で。 on a 一方だ card is not the contrast use.
        return true;
    }
    if is_ippou_conditional(s)
        && (grammar_slug == "ippou-da"
            || change_target_family(targets) == Some(ChangeFamily::IppouDa))
    {
        return true;
    }
    if is_ni_tsukete(s)
        && (grammar_slug == "ni-tsurete"
            || change_target_family(targets) == Some(ChangeFamily::Tsurete))
    {
        return true;
    }
    if grammar_slug == "ba-hodo" || change_target_family(targets) == Some(ChangeFamily::BaHodo) {
        if looks_like_ba_advice(s) && !is_target(s, targets) {
            return true;
        }
        if looks_like_ba_hodo_attempt(s) && !well_formed_ba_hodo(s) {
            return true;
        }
    }
    if is_ippou_tense_or_register_variant(s, targets) || is_tsurete_register_variant(s, targets) {
        return false;
    }
    if change_family(s).is_some() && !is_well_formed_change_form(s) {
        return true;
    }
    // ようになる formation: ×なりました / ×になる after a verb host.
    if (s == "なりました" || s == "なる" || s == "になります" || s == "になった")
        && change_target_family(targets) == Some(ChangeFamily::YouNiNaru)
    {
        return true;
    }
    match change_family(s) {
        Some(ChangeFamily::BaHodo) if well_formed_ba_hodo(s) && !is_target(s, targets) => {
            if change_target_family(targets) == Some(ChangeFamily::BaHodo)
                && targets.iter().any(|t| ba_hodo_same_pattern(s, t))
            {
                // Same repeated host in another valid form (ならば / long する).
                false
            } else if grammar_slug == "contrast-change" {
                // Design note 12: grammatical ば〜ほど on a contrast card is a synonym near-miss.
                false
            } else {
                // Wrong repeated word, or a full ば〜ほど stuffed into a short blank.
                true
            }
        }
        Some(_) if grammatical_after_host(s, before, jp_after) => false,
        Some(_) => true,
        None => false,
    }
}

fn part2_near_miss(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_after: &str,
    before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit21_part2_slug(grammar_slug) {
        return None;
    }
    let wanted = hint_kanji_target(&wanted_display(targets));
    if is_tsurete_register_variant(s, targets) {
        return Some((
            format!("Almost! Same pattern, different written/spoken form → {wanted}"),
            "register",
        ));
    }
    if !grammatical_after_host(s, before, jp_after) {
        return None;
    }
    let user_fam = change_family(s)?;
    let target_fam = change_target_family(targets)?;
    if user_fam == target_fam {
        if user_fam == ChangeFamily::BaHodo
            && well_formed_ba_hodo(s)
            && targets.iter().any(|t| ba_hodo_same_pattern(s, t))
        {
            return Some((
                format!(
                    "Almost! That is a valid ば〜ほど form of the same word; this card wants → {wanted}"
                ),
                "synonym",
            ));
        }
        return None;
    }
    let msg = match user_fam {
        ChangeFamily::IppouDe => format!(
            "Almost! 一方で links two sides (while / on the other hand); this card wants → {wanted}"
        ),
        ChangeFamily::IppouDa => {
            format!("Almost! 一方だ is a one-way continuing trend; this card wants → {wanted}")
        }
        ChangeFamily::Tsurete => format!(
            "Almost! につれて is as A changes, B changes with it; this card wants → {wanted}"
        ),
        ChangeFamily::YouNiNaru => format!(
            "Almost! ようになる reports a reached ability or habit; this card wants → {wanted}"
        ),
        ChangeFamily::BaHodo => {
            format!("Almost! ば〜ほど is the more…, the more… scale; this card wants → {wanted}")
        }
    };
    Some((msg, "synonym"))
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
    if stripped != norm_in
        && !stripped.is_empty()
        && let Some(hit) = targets.iter().find(|t| t.as_str() == stripped)
    {
        return Some(hit.clone());
    }
    let candidate = if stripped.is_empty() {
        norm_in
    } else {
        stripped
    };
    ba_hodo_reading_equivalent_target(candidate, targets)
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
    if is_unit21_part2_slug(grammar_slug) {
        return is_part2_structural_error(s, targets, grammar_slug, jp_after, &before);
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

    if let Some(hit) = part2_near_miss(s, targets, grammar_slug, jp_after, &before) {
        return Some(hit);
    }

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
    let mut s = if stripped.is_empty() || stripped == norm_in.as_str() {
        norm_in
    } else {
        stripped.to_string()
    };
    if matches!(grammar_slug, "ni-tsurete" | "contrast-change") {
        s = s
            .replace("に連れて", "につれて")
            .replace("に連れ", "につれ");
    }
    if matches!(grammar_slug, "ba-hodo" | "contrast-change")
        && let Some(head) = s.strip_suffix('程')
    {
        s = format!("{head}ほど");
    }
    s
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
                let kanji = wanted.replace("いっぽう", "一方");
                assert!(
                    hint.contains(wanted) || hint.contains(&kanji),
                    "{ctx}: hint must name {wanted} or {kanji}: {hint}"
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
            "hodo",
            "you-ni-naru",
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

    fn assert_register_naming(o: GradeOutcome, wanted: &str, ctx: &str) {
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register", "{ctx}: {hint}");
                assert!(
                    hint.contains(wanted),
                    "{ctx}: hint must name {wanted}: {hint}"
                );
            }
            other => panic!("{ctx}: expected AlmostRight[register], got {other:?}"),
        }
    }

    #[test]
    fn unit21_part2_every_seed_answer_and_alt_correct_bare_and_emoji() {
        for slug in UNIT21_PART2_SLUGS {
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
    fn unit21_tsurete_formation_incorrect_bare_and_emoji() {
        let age = card("ni-tsurete", "につれて", "取");
        let climb = card("ni-tsurete", "につれて", "登");
        let noun = card("ni-tsurete", "につれて", "変化");
        let written = card("ni-tsurete", "につれ", "進歩");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (age, "たにつれて"),
            (age, "ますにつれて"),
            (age, "ってにつれて"),
            (age, "のにつれて"),
            (age, "取ったにつれて"),
            (age, "食べたにつれて"),
            (climb, "登ったにつれて"),
            (climb, "登ってにつれて"),
            (noun, "のにつれて"),
            (noun, "変化のにつれて"),
            (written, "たにつれ"),
            (written, "ますにつれ"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let slug = "ni-tsurete";
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on(slug, s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
            for ok in ["につれて", "につれ"] {
                let input = format!("{prefix}{ok}");
                assert!(
                    matches!(
                        grade_on("ni-tsurete", age, &input),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn unit21_tsurete_command_after_is_incorrect() {
        assert!(is_unit21_structural_error(
            &n("につれて"),
            &[n("一方だ")],
            "",
            "ippou-da",
            "、電話してください。",
            "駅に着く"
        ));
        // Exact listed targets still hit the Correct path first; a request after
        // につれて on a card whose target is not につれて is hard Incorrect.
        assert!(is_unit21_structural_error(
            &n("😀につれ"),
            &[n("一方だ")],
            "",
            "contrast-change",
            "、電話してください。",
            "駅に着く"
        ));
    }

    #[test]
    fn unit21_ippou_formation_incorrect_and_ippou_de_is_synonym() {
        let rise = card("ippou-da", "一方だ", "今年");
        let past = card("ippou-da", "一方だった", "去年");
        let polite = card("ippou-da", "一方です", "人口");
        let busy = card("ippou-da", "一方だ", "仕事");
        assert!(
            after_continues_clause(busy.jp_after),
            "ippou-da#3 continues after 。: {}",
            busy.jp_after
        );
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (rise, "た一方だ"),
            (rise, "ます一方だ"),
            (rise, "って一方だ"),
            (rise, "一方だです"),
            (rise, "上がった一方だ"),
            (rise, "増えた一方だ"),
            (past, "一方だだった"),
            (past, "上がった一方だった"),
            (polite, "ます一方だ"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("ippou-da", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
            for (s, near) in [(rise, "一方で"), (past, "一方で"), (polite, "いっぽうで")]
            {
                let input = format!("{prefix}{near}");
                // These cards end right after the blank, so …一方で。 is not the contrast use.
                assert_eq!(
                    grade_on("ippou-da", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on sentence-final {}",
                    s.answer
                );
            }
            // ippou-da#3: 。 + more text is a continuation, so 一方で is contrast AlmostRight.
            for near in ["一方で", "いっぽうで"] {
                let input = format!("{prefix}{near}");
                assert_synonym_naming(grade_on("ippou-da", busy, &input), &n(busy.answer), &input);
            }
            // につれて still needs a 、 continuation. A following sentence after 。
            // does not make 忙しくなるにつれて。 a free retry.
            for form in ["につれて", "につれ"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_on("ippou-da", busy, &input),
                    GradeOutcome::Incorrect,
                    "{input} on work-keeps-getting-busier card"
                );
            }
            for bad in ["一方だったら", "一方でしたら", "いっぽうだったら"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("ippou-da", past, &input),
                    GradeOutcome::Incorrect,
                    "{input} is a conditional, not 一方だった"
                );
                assert_eq!(
                    grade_on("ippou-da", rise, &input),
                    GradeOutcome::Incorrect,
                    "{input} on present card"
                );
            }
        }
    }

    #[test]
    fn unit21_ba_hodo_formation_incorrect_never_typo() {
        let read = card("ba-hodo", "読めば読むほど", "本");
        let practice = card("ba-hodo", "練習すればするほど", "毎日");
        let high = card("ba-hodo", "高ければ高いほど", "山");
        let quiet = card("ba-hodo", "静かなら静かなほど", "図書館");
        let speak = card("ba-hodo", "話せば話すほど", "日本語");
        let cheap = card("ba-hodo", "安ければ安いほど", "パン");
        let cases: &[(&crate::seed_data::SeedSentence, &str)] = &[
            (read, "読むば読むほど"),
            (read, "読めば読んだほど"),
            (read, "読めばほど"),
            (read, "読むなら読むほど"),
            (read, "読めばいい"),
            (read, "読めばよかった"),
            (practice, "練習するばするほど"),
            (practice, "練習したらするほど"),
            (practice, "練習すればほど"),
            (high, "高ければ高くほど"),
            (high, "高いば高いほど"),
            (high, "高ければほど"),
            (quiet, "静かば静かなほど"),
            (quiet, "静かなら静かほど"),
            (speak, "話すば話すほど"),
            (speak, "話せば話したほど"),
            (cheap, "安ければ安くほど"),
            (cheap, "安いば安いほど"),
        ];
        for prefix in PREFIXES {
            for &(s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on("ba-hodo", s, &input),
                    GradeOutcome::Incorrect,
                    "{input} on {}",
                    s.answer
                );
            }
        }
    }

    #[test]
    fn unit21_ba_hodo_parser_accepts_ba_in_stem_ichidan_and_mixed_script() {
        let read = card("ba-hodo", "読めば読むほど", "本");
        let practice = card("ba-hodo", "練習すればするほど", "毎日");
        let high = card("ba-hodo", "高ければ高いほど", "山");
        let quiet = card("ba-hodo", "静かなら静かなほど", "図書館");
        for prefix in PREFIXES {
            for form in [
                "がんばればがんばるほど",
                "頑張れば頑張るほど",
                "伸ばせば伸ばすほど",
                "続ければ続けるほど",
                "受ければ受けるほど",
                "書ければ書けるほど",
                "読めばよむほど",
                "高ければたかいほど",
                "静かならば静かなほど",
                "練習すれば練習するほど",
                "かわいければかわいいほど",
                "かっこよければかっこいいほど",
                "頭がよければ頭がいいほど",
                "都合がよければ都合がいいほど",
                "気持ちよければ気持ちいいほど",
                "仲よければ仲いいほど",
                "頭が良ければ頭が良いほど",
            ] {
                assert!(
                    well_formed_ba_hodo(&n(form)),
                    "{form} must parse as well-formed ば〜ほど"
                );
                let input = format!("{prefix}{form}");
                let alts: Vec<String> = Vec::new();
                assert!(
                    matches!(
                        grade_answer(&input, form, &alts, "the more…", "ba-hodo", "。", ""),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input} must grade Correct against itself"
                );
            }
            assert!(
                !well_formed_ba_hodo(&n("かわよければかわいいほど")),
                "かわいい keeps ければ, not よければ"
            );
            let mixed = format!("{prefix}読めばよむほど");
            assert!(
                matches!(
                    grade_on("ba-hodo", read, &mixed),
                    GradeOutcome::Correct { .. }
                ),
                "{mixed}"
            );
            let mixed_adj = format!("{prefix}高ければたかいほど");
            assert!(
                matches!(
                    grade_on("ba-hodo", high, &mixed_adj),
                    GradeOutcome::Correct { .. }
                ),
                "{mixed_adj}"
            );
            for near in [
                "練習すれば練習するほど",
                "練習をすればするほど",
                "練習をすれば練習するほど",
                "練習をすれば練習をするほど",
                "静かならば静かなほど",
            ] {
                let card = if near.starts_with("練習") {
                    practice
                } else {
                    quiet
                };
                let input = format!("{prefix}{near}");
                assert_synonym_naming(grade_on("ba-hodo", card, &input), &n(card.answer), &input);
            }
        }
        assert!(!well_formed_ba_hodo(&n("読むば読むほど")));
        assert!(!well_formed_ba_hodo(&n("高ければ高くほど")));
        assert!(!well_formed_ba_hodo(&n("読めば読んだほど")));
    }

    #[test]
    fn unit21_part2_grammatical_mixups_are_synonym_naming_target() {
        let age = card("ni-tsurete", "につれて", "取");
        let rise = card("ippou-da", "一方だ", "今年");
        let contrast_age = card("contrast-change", "につれて", "取");
        let contrast_rise = card("contrast-change", "一方です", "物価");
        let contrast_able = card("contrast-change", "ようになりました", "話");
        for prefix in PREFIXES {
            for (slug, s, near) in [
                ("ni-tsurete", age, "ようになった"),
                ("ni-tsurete", age, "一方で"),
                ("ippou-da", rise, "ようになった"),
                ("contrast-change", contrast_age, "ようになった"),
                ("contrast-change", contrast_rise, "ようになった"),
                ("contrast-change", contrast_able, "一方で"),
                ("contrast-change", contrast_age, "練習すればするほど"),
            ] {
                let input = format!("{prefix}{near}");
                assert_synonym_naming(grade_on(slug, s, &input), &n(s.answer), &input);
            }
        }
        // Ungrammatical after the shown host / after-clause.
        let noun = card("ni-tsurete", "につれて", "変化");
        for prefix in PREFIXES {
            let input = format!("{prefix}ようになった");
            assert_eq!(
                grade_on("ni-tsurete", noun, &input),
                GradeOutcome::Incorrect,
                "{input} after noun host"
            );
            let input = format!("{prefix}一方だ");
            assert_eq!(
                grade_on("ni-tsurete", age, &input),
                GradeOutcome::Incorrect,
                "{input} before a 、 continuation"
            );
            let input = format!("{prefix}につれて");
            assert_eq!(
                grade_on("ippou-da", rise, &input),
                GradeOutcome::Incorrect,
                "{input} with sentence-final 一方だ card"
            );
            let busy = card("ippou-da", "一方だ", "仕事");
            let input = format!("{prefix}につれて");
            assert_eq!(
                grade_on("ippou-da", busy, &input),
                GradeOutcome::Incorrect,
                "{input} on 一方だ card whose 。 is followed by another sentence"
            );
            let input = format!("{prefix}一方で");
            assert_eq!(
                grade_on("contrast-change", contrast_rise, &input),
                GradeOutcome::Incorrect,
                "{input} on sentence-final 一方です card"
            );
            for (slug, form) in [
                ("ni-tsurete", "につけて"),
                ("ni-tsurete", "につけ"),
                ("ni-tsurete", "に連れて"),
                ("ni-tsurete", "に連れ"),
            ] {
                let input = format!("{prefix}{form}");
                let o = grade_on(slug, age, &input);
                if form.starts_with("に連") {
                    assert!(
                        matches!(o, GradeOutcome::Correct { .. }),
                        "{input} kanji spelling must be Correct, got {o:?}"
                    );
                } else {
                    assert_eq!(o, GradeOutcome::Incorrect, "{input} is a different pattern");
                }
            }
            let read = card("ba-hodo", "読めば読むほど", "本");
            let input = format!("{prefix}読めば読む程");
            assert!(
                matches!(
                    grade_on("ba-hodo", read, &input),
                    GradeOutcome::Correct { .. }
                ),
                "{input} kanji 程 must be Correct"
            );
        }
    }

    #[test]
    fn unit21_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let mut cards = Vec::new();
        for slug in UNIT21_PART2_SLUGS {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((*slug, s));
            }
        }
        let pairs = super::super::known_incorrect_pairs();
        assert_eq!(pairs.len(), 1275);
        for (wrong, correct) in &pairs[1190..1245] {
            let matching: Vec<_> = cards
                .iter()
                .filter(|(_, s)| {
                    n(s.answer) == *correct || s.alt_answers.iter().any(|a| n(a) == *correct)
                })
                .collect();
            assert!(
                !matching.is_empty(),
                "no Unit 21 part 2 seed card matches correct={correct:?} (wrong={wrong:?})"
            );
            for (slug, s) in matching {
                for prefix in PREFIXES {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_on(slug, s, &input),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct} on {}: {input} must grade Incorrect",
                        s.jp_before
                    );
                }
            }
        }
    }

    #[test]
    fn unit21_part2_emoji_grade_input_parity() {
        assert_eq!(
            unit21_grade_input("🌸につれて".into(), "ni-tsurete"),
            "につれて"
        );
        assert_eq!(unit21_grade_input("😀一方で".into(), "ippou-da"), "一方で");
        assert_eq!(
            unit21_grade_input("🌸読めば読むほど".into(), "ba-hodo"),
            "読めば読むほど"
        );
        assert_eq!(
            unit21_grade_input("読めば読む程".into(), "ba-hodo"),
            "読めば読むほど"
        );
        assert_eq!(
            unit21_grade_input("に連れて".into(), "ni-tsurete"),
            "につれて"
        );
        assert_eq!(
            unit21_grade_input("😀ようになった".into(), "contrast-change"),
            "ようになった"
        );
        assert_eq!(
            unit21_grade_input("🌸につれて".into(), "hodo"),
            "🌸につれて"
        );
        let targets = vec![n("につれて"), n("につれ")];
        assert_eq!(
            try_unit21_emoji_exact_correct(&n("🌸につれ"), &targets, "ni-tsurete"),
            Some(n("につれ"))
        );
    }

    #[test]
    fn unit21_tsurete_register_when_only_one_form_listed() {
        // Current seeds list both; this synthetic target set drills the fallback.
        let hit = try_unit21_near_miss(
            &n("につれ"),
            &[n("につれて")],
            "casual",
            "ni-tsurete",
            "、物忘れが増えてきた。",
            "年を取る",
        );
        let (hint, cat) = hit.expect("register near-miss");
        assert_register_naming(
            GradeOutcome::AlmostRight {
                hint,
                category: cat,
            },
            &n("につれて"),
            "につれ vs につれて",
        );
    }
}
