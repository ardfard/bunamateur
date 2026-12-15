//! Unit 19 part 1 grading: 〜おかげで / 〜せいで / 〜ために (cause) /
//! `contrast-okage-sei`.
//!
//! Strictly gated on `is_unit19_slug(grammar_slug)` so Units 1–18 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`
//! (never byte indexes into multibyte UTF-8).
//!
//! # Design choices
//! - Wrong polarity (せいで on okage-de / おかげで on sei-de) is hard **Incorrect**,
//!   intercepting the generic CONFUSABLE synonym path.
//! - ために on a casual-gratitude okage-de card is **AlmostRight[`register`]**
//!   (formal cause where gratitude is cued).
//! - Formation errors (missing の/な, ×なの, ×だ, verb+の) are host-derived
//!   hard Incorrect — not generic edit distance.

/// Unit 19 part 1 grammar slugs.
const UNIT19_SLUGS: &[&str] = &["okage-de", "sei-de", "tame-ni-cause", "contrast-okage-sei"];

fn is_unit19_slug(slug: &str) -> bool {
    UNIT19_SLUGS.contains(&slug)
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309f}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c)
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn is_decorative_prefix(pre: &str) -> bool {
    !pre.chars().any(|c| is_kana_char(c) || is_cjk_char(c))
}

fn strip_decorative_prefix(s: &str) -> &str {
    for (i, c) in s.char_indices() {
        if is_kana_char(c) || is_cjk_char(c) {
            let pre = &s[..i];
            if pre.is_empty() || is_decorative_prefix(pre) {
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

/// Ruby-stripped `jp_after` preserving punctuation (`、`, `。`, `！`, `？`).
fn raw_jp_after_context(s: &str) -> String {
    crate::nlp::strip_ruby_text(s).trim().to_string()
}

fn register_msg(user_was_polite: bool) -> (String, &'static str) {
    let msg = if user_was_polite {
        "Almost! Right grammar, wrong register — try the casual / plain form."
    } else {
        "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
    };
    (msg.into(), "register")
}

fn after_is_sentence_end(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    trimmed.is_empty()
        || trimmed.chars().next().is_some_and(|c| {
            matches!(
                c,
                '。' | '！' | '？' | '!' | '?' | '」' | '』' | '）' | ')' | '…'
            )
        })
}

fn has_doubled_desu_or_after_conflict(s: &str, after: &str) -> bool {
    if s.ends_with("ますです")
        || s.ends_with("ましたです")
        || s.ends_with("たです")
        || s.ends_with("だです")
        || s.ends_with("だったです")
        || s.ends_with("ですだ")
        || s.ends_with("でしただ")
        || s.ends_with("うです")
        || s.ends_with("るです")
        || s.ends_with("ですです")
        || s.ends_with("いますです")
        || s.ends_with("いるです")
    {
        return true;
    }
    if after.starts_with("です")
        || after.starts_with("ます")
        || after.starts_with("する")
        || after.starts_with("します")
    {
        return s.ends_with("です")
            || s.ends_with("ます")
            || s.ends_with("ました")
            || s.ends_with("する")
            || s.ends_with("します")
            || s.ends_with("した")
            || s.ends_with("しました")
            || s.ends_with("いる")
            || s.ends_with("います")
            || s.ends_with('だ')
            || s.ends_with('た');
    }
    false
}

fn ends_with_u_row(s: &str) -> bool {
    s.chars().next_back().is_some_and(|c| {
        matches!(
            c,
            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
        )
    })
}

fn host_looks_like_verb(host: &str) -> bool {
    !host.is_empty()
        && (ends_with_u_row(host)
            || host.ends_with('た')
            || host.ends_with("んだ")
            || host.ends_with("いだ")
            || host.ends_with('だ')
            || host.ends_with("ない")
            || host.ends_with("なかった")
            || host.ends_with("ている")
            || host.ends_with("ていた")
            || host.ends_with("できる")
            || host.ends_with("出来る"))
}

fn host_looks_like_na_adj_stem(host: &str) -> bool {
    if host.is_empty() || host.ends_with('な') || host.ends_with('の') || host.ends_with('だ') {
        return false;
    }
    // Common N3 な-adjectives that appear in formation drills / known_incorrect.
    const NA_STEMS: &[&str] = &[
        "静か",
        "しずか",
        "便利",
        "べんり",
        "元気",
        "げんき",
        "大切",
        "たいせつ",
        "有名",
        "ゆうめい",
        "嫌い",
        "きらい",
        "好き",
        "すき",
        "下手",
        "へた",
        "上手",
        "じょうず",
        "必要",
        "ひつよう",
        "大変",
        "たいへん",
        "暇",
        "ひま",
        "簡単",
        "かんたん",
        "安全",
        "あんぜん",
        "危険",
        "きけん",
        "親切",
        "しんせつ",
    ];
    NA_STEMS.iter().any(|stem| host.ends_with(stem))
}

fn push_unique(out: &mut Vec<String>, s: String) {
    if !s.is_empty() && !out.iter().any(|x| x == &s) {
        out.push(s);
    }
}

/// Cause-marker family for a normalized target / input fragment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CauseFamily {
    Okage,
    Sei,
    Tame,
}

fn cause_family(s: &str) -> Option<CauseFamily> {
    if s == "おかげで"
        || s == "おかげだ"
        || s == "おかげです"
        || s.ends_with("おかげで")
        || s.ends_with("おかげだ")
        || s.ends_with("おかげです")
    {
        return Some(CauseFamily::Okage);
    }
    if s == "せいで"
        || s == "せいだ"
        || s == "せいです"
        || s == "せい"
        || s.ends_with("せいで")
        || s.ends_with("せいだ")
        || s.ends_with("せいです")
    {
        return Some(CauseFamily::Sei);
    }
    if s == "ために"
        || s == "ため"
        || s == "ためだ"
        || s == "ためです"
        || s.ends_with("ために")
        || s.ends_with("ためだ")
        || s.ends_with("ためです")
        || (s.ends_with("ため") && !s.ends_with("ために"))
    {
        return Some(CauseFamily::Tame);
    }
    None
}

fn strip_cause_suffix(s: &str) -> Option<(&str, &str, CauseFamily)> {
    for (suf, fam) in [
        ("おかげです", CauseFamily::Okage),
        ("おかげだ", CauseFamily::Okage),
        ("おかげで", CauseFamily::Okage),
        ("せいです", CauseFamily::Sei),
        ("せいだ", CauseFamily::Sei),
        ("せいで", CauseFamily::Sei),
        ("ためです", CauseFamily::Tame),
        ("ためだ", CauseFamily::Tame),
        ("ために", CauseFamily::Tame),
        ("ため", CauseFamily::Tame),
        ("せい", CauseFamily::Sei),
    ] {
        if let Some(host) = s.strip_suffix(suf) {
            return Some((host, suf, fam));
        }
    }
    None
}

fn target_family(targets: &[String]) -> Option<CauseFamily> {
    targets.iter().find_map(|t| cause_family(t))
}

/// Hard-wrong formations built from a target (and optional host noun/verb stem).
fn wrong_forms_for_target(target: &str, before: &str) -> Vec<String> {
    let mut forms = Vec::new();
    let Some(fam) = cause_family(target) else {
        return forms;
    };

    // Bare connector malformations relative to the short blank.
    match fam {
        CauseFamily::Okage => {
            for bad in [
                "なのおかげで",
                "だおかげで",
                "のおかげで", // doubled の when jp_before already ends with の
                "なおかげで", // な without adj host in blank-only (host may already have な)
            ] {
                if bad != target {
                    push_unique(&mut forms, bad.to_string());
                }
            }
            // Mid-clause sentence-final forms
            if target == "おかげで" {
                push_unique(&mut forms, "おかげだ".into());
                push_unique(&mut forms, "おかげです".into());
            }
        }
        CauseFamily::Sei => {
            for bad in ["なのせいで", "だせいで", "のせいで"] {
                if bad != target {
                    push_unique(&mut forms, bad.to_string());
                }
            }
            if target == "せいで" {
                push_unique(&mut forms, "せいだ".into());
                push_unique(&mut forms, "せいです".into());
            }
        }
        CauseFamily::Tame => {
            for bad in ["のために", "だために", "なために", "ためので"] {
                if bad != target {
                    push_unique(&mut forms, bad.to_string());
                }
            }
        }
    }

    // Full-phrase host + marker: derive missing の / missing な / ×だ / verb+の.
    if let Some((prefix, _suf, _)) = strip_cause_suffix(target) {
        let stem = if prefix.ends_with('の') || prefix.ends_with('な') {
            prefix
                .strip_suffix('の')
                .or_else(|| prefix.strip_suffix('な'))
                .unwrap_or(prefix)
        } else if !prefix.is_empty() {
            prefix
        } else {
            // Short blank: borrow a trailing noun/verb chunk from jp_before when useful.
            let b = before.trim_end_matches('の').trim_end_matches('な');
            if b.is_empty() {
                ""
            } else {
                // Use last 2–4 chars as a demo host only when before clearly ends with noun+の.
                b
            }
        };

        if !stem.is_empty() && stem != prefix {
            // Already had の/な in target prefix — generate missing-particle forms.
            match fam {
                CauseFamily::Okage => {
                    push_unique(&mut forms, format!("{stem}おかげで"));
                    push_unique(&mut forms, format!("{stem}だおかげで"));
                    push_unique(&mut forms, format!("{stem}なのおかげで"));
                    if host_looks_like_na_adj_stem(stem) {
                        push_unique(&mut forms, format!("{stem}のおかげで"));
                    }
                }
                CauseFamily::Sei => {
                    push_unique(&mut forms, format!("{stem}せいで"));
                    push_unique(&mut forms, format!("{stem}だせいで"));
                    push_unique(&mut forms, format!("{stem}なのせいで"));
                    if host_looks_like_na_adj_stem(stem) {
                        push_unique(&mut forms, format!("{stem}のせいで"));
                    }
                }
                CauseFamily::Tame => {
                    push_unique(&mut forms, format!("{stem}ために"));
                    push_unique(&mut forms, format!("{stem}だために"));
                }
            }
        } else if !stem.is_empty() {
            match fam {
                CauseFamily::Okage => {
                    // Noun missing の: 先生おかげで
                    push_unique(&mut forms, format!("{stem}おかげで"));
                    push_unique(&mut forms, format!("{stem}だおかげで"));
                    push_unique(&mut forms, format!("{stem}なのおかげで"));
                    if host_looks_like_na_adj_stem(stem) {
                        push_unique(&mut forms, format!("{stem}おかげで"));
                        push_unique(&mut forms, format!("{stem}のおかげで"));
                    }
                    // Verb must not take の: 行くのおかげで
                    if host_looks_like_verb(stem) {
                        push_unique(&mut forms, format!("{stem}のおかげで"));
                    }
                }
                CauseFamily::Sei => {
                    push_unique(&mut forms, format!("{stem}せいで"));
                    push_unique(&mut forms, format!("{stem}だせいで"));
                    push_unique(&mut forms, format!("{stem}なのせいで"));
                    if host_looks_like_na_adj_stem(stem) {
                        push_unique(&mut forms, format!("{stem}のせいで"));
                    }
                    if host_looks_like_verb(stem) {
                        push_unique(&mut forms, format!("{stem}のせいで"));
                    }
                }
                CauseFamily::Tame => {
                    push_unique(&mut forms, format!("{stem}ために"));
                    if host_looks_like_verb(stem) {
                        push_unique(&mut forms, format!("{stem}のために"));
                    }
                    if host_looks_like_na_adj_stem(stem) {
                        push_unique(&mut forms, format!("{stem}のために"));
                        push_unique(&mut forms, format!("{stem}だために"));
                    }
                }
            }
        }
    }

    // Host-aware blank answers: jp_before ends with noun/な-adj/verb and blank is the marker.
    let before_core = before.trim_end_matches('の').trim_end_matches('な');
    if matches!(target, "おかげで" | "せいで" | "ために") {
        if host_looks_like_verb(before_core) {
            push_unique(&mut forms, format!("の{target}"));
        }
        if host_looks_like_na_adj_stem(before_core) && before.ends_with('な') {
            push_unique(&mut forms, format!("の{target}"));
            push_unique(&mut forms, format!("だ{target}"));
            push_unique(&mut forms, format!("なの{target}"));
        }
    }

    // Classic known formation surfaces (also listed in known_incorrect.json).
    for (wrong, _) in UNIT19_KNOWN_FORMATION_PAIRS {
        let wrong_tail_ok = match fam {
            CauseFamily::Okage => wrong.contains("おかげ"),
            CauseFamily::Sei => wrong.contains("せい"),
            CauseFamily::Tame => wrong.contains("ため"),
        };
        if wrong_tail_ok {
            push_unique(&mut forms, (*wrong).to_string());
        }
    }

    forms
}

/// Exact wrong→correct formation pairs taught in Unit 19 part 1 (also seeded in known_incorrect).
const UNIT19_KNOWN_FORMATION_PAIRS: &[(&str, &str)] = &[
    ("先生おかげで", "先生のおかげで"),
    ("せんせいおかげで", "せんせいのおかげで"),
    ("雨せいで", "雨のせいで"),
    ("あめせいで", "あめのせいで"),
    ("静かおかげで", "静かなおかげで"),
    ("しずかおかげで", "しずかなおかげで"),
    ("静かのおかげで", "静かなおかげで"),
    ("しずかのおかげで", "しずかなおかげで"),
    ("便利なのおかげで", "便利なおかげで"),
    ("べんりなのおかげで", "べんりなおかげで"),
    ("行くのせいで", "行くせいで"),
    ("いくのせいで", "いくせいで"),
    ("元気だおかげで", "元気なおかげで"),
    ("げんきだおかげで", "げんきなおかげで"),
    ("雨おかげで", "雨のおかげで"),
    ("あめおかげで", "あめのおかげで"),
    ("先生せいで", "先生のせいで"),
    ("せんせいせいで", "せんせいのせいで"),
    ("事故ために", "事故のために"),
    ("じこために", "じこのために"),
    ("台風ために", "台風のために"),
    ("たいふうために", "たいふうのために"),
    ("便利だおかげで", "便利なおかげで"),
    ("べんりだおかげで", "べんりなおかげで"),
    ("遅れたのせいで", "遅れたせいで"),
    ("おくれたのせいで", "おくれたせいで"),
];

fn is_known_unit19_formation_wrong(s: &str) -> bool {
    UNIT19_KNOWN_FORMATION_PAIRS
        .iter()
        .any(|&(wrong, _)| wrong == s)
}

fn is_polarity_swap(s: &str, targets: &[String], grammar_slug: &str) -> bool {
    let Some(tf) = target_family(targets) else {
        return false;
    };
    let Some(uf) = cause_family(s) else {
        return false;
    };
    // Bare marker swap or full-phrase with opposite marker.
    let swapped = matches!(
        (tf, uf),
        (CauseFamily::Okage, CauseFamily::Sei) | (CauseFamily::Sei, CauseFamily::Okage)
    );
    if !swapped {
        return false;
    }
    matches!(
        grammar_slug,
        "okage-de" | "sei-de" | "contrast-okage-sei" | "tame-ni-cause"
    )
}

fn is_cause_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if is_known_unit19_formation_wrong(s) {
        return true;
    }
    // たまに is a different real word ("occasionally"), not a misspelling of ため(に).
    if matches!(s, "たまに" | "偶に")
        && targets
            .iter()
            .any(|t| t.contains("ため") || t.contains("為"))
    {
        return true;
    }

    // Doubled の: jp_before ends with の and blank starts with の〜
    if before.ends_with('の')
        && (s.starts_with('の')
            || s.starts_with("なおかげ")
            || s.starts_with("なせい")
            || s.starts_with("なため"))
    {
        return true;
    }

    // Verb host + の + marker in the blank
    if host_looks_like_verb(before)
        && (s.starts_with("のおかげ")
            || s.starts_with("のせい")
            || s.starts_with("のため")
            || s == "のせいで"
            || s == "のおかげで"
            || s == "のために")
    {
        return true;
    }

    // な-adj host already has な in jp_before; blank must not re-add な/だ/なの
    if before.ends_with('な')
        && (s.starts_with('な')
            || s.starts_with('だ')
            || s.starts_with("のおかげ")
            || s.starts_with("のせい")
            || s.starts_with("のため"))
    {
        return true;
    }

    // Sentence-final …です/だ mid-clause when the target is the same family's connective form.
    // Cross-family ためです on a せいで card is register near-miss, not this structural path.
    let mid_clause_final = [
        ("おかげで", &["おかげです", "おかげだ"][..]),
        ("せいで", &["せいです", "せいだ"][..]),
        ("ために", &["ためです", "ためだ"][..]),
    ];
    for (connective, finals) in mid_clause_final {
        if targets.iter().any(|t| t == connective)
            && finals.contains(&s)
            && !after_is_sentence_end(raw_after)
        {
            return true;
        }
    }

    for t in targets {
        if wrong_forms_for_target(t, before).iter().any(|w| w == s) {
            return true;
        }
    }
    false
}

fn bare_tame_blank(s: &str) -> bool {
    matches!(s, "ために" | "ため" | "ためだ" | "ためです" | "為に" | "為")
}

fn formal_cause_on_gratitude_card(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
    hint: &str,
) -> bool {
    if grammar_slug != "okage-de" && grammar_slug != "contrast-okage-sei" {
        return false;
    }
    let wants_okage = targets
        .iter()
        .any(|t| cause_family(t) == Some(CauseFamily::Okage));
    if !wants_okage {
        return false;
    }
    // Exact blanks only — ×飲んだのために must not become register AlmostRight.
    if !bare_tame_blank(s) {
        return false;
    }
    // Contrast cards: only treat as register when the card cues gratitude / thanks.
    if grammar_slug == "contrast-okage-sei" {
        let h = hint.to_lowercase();
        return h.contains("thank")
            || h.contains("grat")
            || h.contains("おかげ")
            || h.contains("grateful")
            || h.contains("good result");
    }
    true
}

fn formal_cause_on_blame_card(s: &str, targets: &[String], grammar_slug: &str, hint: &str) -> bool {
    if grammar_slug != "sei-de" && grammar_slug != "contrast-okage-sei" {
        return false;
    }
    let wants_sei = targets
        .iter()
        .any(|t| cause_family(t) == Some(CauseFamily::Sei));
    if !wants_sei || !bare_tame_blank(s) {
        return false;
    }
    if grammar_slug == "contrast-okage-sei" {
        let h = hint.to_lowercase();
        return h.contains("blame")
            || h.contains("せい")
            || h.contains("bad result")
            || h.contains("because of");
    }
    true
}

fn try_cause_register_near_miss(
    s: &str,
    targets: &[String],
    after: &str,
) -> Option<(String, &'static str)> {
    // おかげだ ↔ おかげです (and sei / tame equivalents) when blank allows sentence-final.
    let pairs = [
        ("おかげだ", "おかげです"),
        ("せいだ", "せいです"),
        ("ためだ", "ためです"),
    ];
    for &(plain, polite) in &pairs {
        let target_plain = targets.iter().any(|t| t == plain || t.ends_with(plain));
        let target_polite = targets.iter().any(|t| t == polite || t.ends_with(polite));
        if target_polite && (s == plain || s.ends_with(plain)) && after_is_sentence_end(after) {
            return Some(register_msg(false));
        }
        if target_plain && (s == polite || s.ends_with(polite)) && after_is_sentence_end(after) {
            return Some(register_msg(true));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit19_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit19_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

/// Unit 19 hard `Incorrect` formation / polarity errors (before near-miss and confusable).
pub(super) fn is_unit19_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit19_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return false;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let raw_after = raw_jp_after_context(jp_after);

    if is_polarity_swap(s, targets, grammar_slug) {
        return true;
    }
    is_cause_structural_error(s, targets, &before, &after, &raw_after)
}

/// Unit 19 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit19_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    _jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit19_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    let after = plain_jp_context(jp_after);
    if has_doubled_desu_or_after_conflict(s, &after) {
        return None;
    }

    // ために on gratitude okage-de → AlmostRight[register]
    if formal_cause_on_gratitude_card(s, targets, grammar_slug, hint) {
        let wanted = targets.first().map(String::as_str).unwrap_or("おかげで");
        return Some((
            format!(
                "Almost! ために can mark formal cause, but this card wants grateful {wanted} (thanks to)."
            ),
            "register",
        ));
    }
    // ために on blame sei-de → AlmostRight[register]
    if formal_cause_on_blame_card(s, targets, grammar_slug, hint) {
        let wanted = targets.first().map(String::as_str).unwrap_or("せいで");
        return Some((
            format!(
                "Almost! ために states the cause neutrally — this card wants blaming {wanted} (because of)."
            ),
            "register",
        ));
    }

    if let Some(hit) = try_cause_register_near_miss(s, targets, &after) {
        return Some(hit);
    }

    None
}

/// For Unit 19 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path (structural, boundary, typo). Other units unchanged.
pub(super) fn unit19_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit19_slug(grammar_slug) {
        return norm_in;
    }
    let stripped = strip_decorative_prefix(&norm_in);
    if stripped.is_empty() || stripped == norm_in {
        norm_in
    } else {
        stripped.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    #[test]
    fn unit19_slug_gate_blocks_other_units() {
        assert!(is_unit19_slug("okage-de"));
        assert!(is_unit19_slug("sei-de"));
        assert!(is_unit19_slug("tame-ni-cause"));
        assert!(is_unit19_slug("contrast-okage-sei"));
        assert!(!is_unit19_slug("tame-ni"));
        assert!(!is_unit19_slug("passive"));
        assert!(!is_unit19_structural_error(
            "せいで",
            &["おかげで".into()],
            "",
            "tame-ni",
            "。",
            ""
        ));
        assert!(
            try_unit19_emoji_exact_correct("😀おかげで", &["おかげで".into()], "tame-ni").is_none()
        );
        assert!(
            try_unit19_near_miss("ために", &["おかげで".into()], "", "tame-ni", "。", "").is_none()
        );
    }

    #[test]
    fn unit19_emoji_exact_correct_parity() {
        let targets = vec![n("おかげで")];
        assert_eq!(
            try_unit19_emoji_exact_correct(&n("😀おかげで"), &targets, "okage-de"),
            Some(n("おかげで"))
        );
        assert_eq!(
            try_unit19_emoji_exact_correct(&n("🌸おかげで"), &targets, "okage-de"),
            Some(n("おかげで"))
        );
        assert_eq!(
            try_unit19_emoji_exact_correct(&n("おかげで"), &targets, "okage-de"),
            None
        );
    }

    #[test]
    fn unit19_polarity_swap_hard_incorrect_bare_and_emoji() {
        for prefix in ["", "😀", "🌸"] {
            let sei = format!("{prefix}せいで");
            assert_eq!(
                grade_answer(
                    &sei,
                    "おかげで",
                    &[],
                    "thanks to (grateful)",
                    "okage-de",
                    "、合格できました。",
                    "[先生|せんせい]の"
                ),
                GradeOutcome::Incorrect,
                "{sei} on okage-de must be Incorrect"
            );
            let okage = format!("{prefix}おかげで");
            assert_eq!(
                grade_answer(
                    &okage,
                    "せいで",
                    &[],
                    "because of (blame)",
                    "sei-de",
                    "、遅れました。",
                    "[雨|あめ]の"
                ),
                GradeOutcome::Incorrect,
                "{okage} on sei-de must be Incorrect"
            );
        }
    }

    #[test]
    fn unit19_tame_ni_on_okage_is_register_near_miss() {
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}ために");
            match grade_answer(
                &input,
                "おかげで",
                &[],
                "thanks to (grateful)",
                "okage-de",
                "、合格できました。",
                "[先生|せんせい]の",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected AlmostRight[register] for {input}, got {other:?}"),
            }
        }
    }

    #[test]
    fn unit19_tame_ni_on_sei_is_register_near_miss() {
        for form in ["ために", "ため", "ためです", "ためだ"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                match grade_answer(
                    &input,
                    "せいで",
                    &[],
                    "because of (blame)",
                    "sei-de",
                    "、遅れました。",
                    "[雨|あめ]の",
                ) {
                    GradeOutcome::AlmostRight { category, hint } => {
                        assert_eq!(category, "register");
                        assert!(
                            hint.contains("blaming せいで"),
                            "hint should mention blaming せいで: {hint}"
                        );
                    }
                    other => panic!("expected AlmostRight[register] for {input}, got {other:?}"),
                }
            }
        }
        // Hint must name the card's own answer (せい / せいです), not hardcoded せいで.
        match grade_answer(
            "ため",
            "せい",
            &[],
            "uncertain cause",
            "sei-de",
            "か、最近疲れやすい。",
            "[運動不足|うんどうぶそく]の",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("blaming せい") && !hint.contains("blaming せいで"),
                    "hint must name せい: {hint}"
                );
            }
            other => panic!("expected AlmostRight[register] for せい card, got {other:?}"),
        }
        match grade_answer(
            "ためです",
            "せいです",
            &[],
            "sentence-final blame",
            "sei-de",
            "。",
            "電車が遅れた",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("blaming せいです"),
                    "hint must name せいです: {hint}"
                );
            }
            other => panic!("expected AlmostRight[register] for せいです card, got {other:?}"),
        }
        match grade_answer(
            "ために",
            "おかげです",
            &[],
            "thanks to (grateful) • end of sentence · polite",
            "okage-de",
            "。",
            "[薬|くすり]の",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("grateful おかげです"),
                    "hint must name おかげです: {hint}"
                );
            }
            other => panic!("expected AlmostRight[register] for おかげです card, got {other:?}"),
        }
        // Host+の / な / だ attachments stay Incorrect.
        for input in ["のために", "なために", "だために"] {
            assert_eq!(
                grade_answer(
                    input,
                    "せいで",
                    &[],
                    "because of (blame)",
                    "sei-de",
                    "、遅れました。",
                    "[雨|あめ]の"
                ),
                GradeOutcome::Incorrect,
                "{input} must stay Incorrect"
            );
        }
    }

    #[test]
    fn unit19_malformed_tame_attachments_are_incorrect_not_register() {
        // Ardin Low: ×のために / ×なために / ×だために must not get register AlmostRight.
        for input in ["のために", "なために", "だために"] {
            for prefix in ["", "😀", "🌸"] {
                let full = format!("{prefix}{input}");
                assert_eq!(
                    grade_answer(
                        &full,
                        "おかげで",
                        &[],
                        "thanks to (grateful)",
                        "okage-de",
                        "、熱が下がりました。",
                        "[薬|くすり]を[飲|の]んだ"
                    ),
                    GradeOutcome::Incorrect,
                    "{full} after verb host must be Incorrect"
                );
            }
        }
        // Bare ために remains AlmostRight[register] on gratitude cards.
        match grade_answer(
            "ために",
            "おかげで",
            &[],
            "thanks to (grateful)",
            "okage-de",
            "、熱が下がりました。",
            "[薬|くすり]を[飲|の]んだ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected AlmostRight[register], got {other:?}"),
        }
    }

    #[test]
    fn unit19_formation_errors_hard_incorrect_parity() {
        let cases = [
            ("先生おかげで", "先生のおかげで", "okage-de"),
            ("雨せいで", "雨のせいで", "sei-de"),
            ("静かおかげで", "静かなおかげで", "okage-de"),
            ("便利なのおかげで", "便利なおかげで", "okage-de"),
            ("行くのせいで", "行くせいで", "sei-de"),
            ("元気だおかげで", "元気なおかげで", "okage-de"),
            ("事故ために", "事故のために", "tame-ni-cause"),
        ];
        for (wrong, correct, slug) in cases {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{wrong}");
                assert_eq!(
                    grade_answer(&input, correct, &[], "", slug, "。", ""),
                    GradeOutcome::Incorrect,
                    "{input} → {correct} on {slug}"
                );
                // Structural helper agrees
                assert!(
                    is_unit19_structural_error(&n(&input), &[n(correct)], "", slug, "。", ""),
                    "structural helper missed {input}"
                );
            }
        }
    }

    #[test]
    fn unit19_verb_host_no_particle_in_blank() {
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}のせいで");
            assert_eq!(
                grade_answer(
                    &input,
                    "せいで",
                    &[],
                    "because of (blame)",
                    "sei-de",
                    "、頭が痛い。",
                    "[昨日|きのう]よく[寝|ね]られなかった"
                ),
                GradeOutcome::Incorrect
            );
        }
    }

    #[test]
    fn unit19_okage_desu_accepted_on_sentence_final_blank() {
        assert!(matches!(
            grade_answer(
                "おかげです",
                "おかげです",
                &["おかげだ".into()],
                "thanks to (grateful)",
                "okage-de",
                "。",
                "[元気|げんき]になったのは[薬|くすり]の"
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "🌸お陰で",
                "おかげで",
                &["お陰で".into()],
                "thanks to (grateful)",
                "okage-de",
                "、合格できました。",
                "[先生|せんせい]の"
            ),
            GradeOutcome::Correct { .. }
        ));
        // お蔭で folds like お陰で
        for input in ["お蔭で", "🌸お蔭で", "😀お蔭で"] {
            assert!(
                matches!(
                    grade_answer(
                        input,
                        "おかげで",
                        &["お陰で".into(), "お蔭で".into()],
                        "thanks to (grateful)",
                        "okage-de",
                        "、合格できました。",
                        "[先生|せんせい]の"
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "{input}"
            );
        }
        // お蔭様で must fold to おかげさまで — same as kana おかげさまで (Incorrect on
        // cause blank), not a 1-edit typo of おかげで via leftover 様.
        for input in [
            "おかげさまで",
            "お蔭様で",
            "お陰様で",
            "おかげ様で",
            "🌸お蔭様で",
            "😀お蔭様で",
        ] {
            assert!(
                matches!(
                    grade_answer(
                        input,
                        "おかげで",
                        &["お陰で".into(), "お蔭で".into()],
                        "thanks to (grateful)",
                        "okage-de",
                        "、合格できました。",
                        "[先生|せんせい]の"
                    ),
                    GradeOutcome::Incorrect
                ),
                "{input} must match おかげさまで (Incorrect), not typo"
            );
        }
    }

    #[test]
    fn unit19_tamani_hard_incorrect_on_cause_tame_cards() {
        for input in ["たまに", "🌸たまに", "😀たまに"] {
            assert!(
                is_unit19_structural_error(
                    &n(input),
                    &[n("ために"), n("ため")],
                    "",
                    "tame-ni-cause",
                    "、休校になった。",
                    "[大雪|おおゆき]の"
                ),
                "{input}"
            );
            assert!(
                matches!(
                    grade_answer(
                        input,
                        "ために",
                        &["ため".into()],
                        "due to (formal notice)",
                        "tame-ni-cause",
                        "、休校になった。",
                        "[大雪|おおゆき]の"
                    ),
                    GradeOutcome::Incorrect
                ),
                "{input}"
            );
        }
    }

    #[test]
    fn unit19_grade_input_strips_only_owned_slugs() {
        assert_eq!(
            unit19_grade_input("😀おかげで".into(), "okage-de"),
            "おかげで"
        );
        assert_eq!(
            unit19_grade_input("😀おかげで".into(), "passive"),
            "😀おかげで"
        );
    }
}
