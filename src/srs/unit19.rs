//! Unit 19 grading: part 1 〜おかげで / 〜せいで / 〜ために (cause) /
//! `contrast-okage-sei`, plus part 2 〜わけだ / 〜わけではない / 〜わけがない /
//! 〜からこそ.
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
//! - Part 2: wake-family meaning swaps (わけではない ↔ わけがない, wrong wake on
//!   wake-da) are hard **Incorrect** (same bool path as cause polarity).
//! - はずがない on wake-ga-nai is **AlmostRight** (names the card's own wake target).
//! - Plain から / ので / だから / なので on kara-koso is **AlmostRight** only when
//!   the form is grammatical with the card host; otherwise hard Incorrect.
//! - わけにはいかない on wake-dewa-nai is hard **Incorrect** (not confusable synonym).
//! - いいわけ / 申し訳 are lexicalized different words → hard Incorrect.
//! - からこそ + request/advice in `jp_after` is **not** a structural error.

/// Unit 19 grammar slugs (part 1 cause + part 2 wake / からこそ).
const UNIT19_SLUGS: &[&str] = &[
    "okage-de",
    "sei-de",
    "tame-ni-cause",
    "contrast-okage-sei",
    "wake-da",
    "wake-dewa-nai",
    "wake-ga-nai",
    "kara-koso",
];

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

/// Exact wrong→correct formation pairs taught in Unit 19 (also seeded in known_incorrect).
const UNIT19_KNOWN_FORMATION_PAIRS: &[(&str, &str)] = &[
    // Part 1 cause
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
    // Part 2 wake / からこそ (host-level; blank-level also in known_incorrect.json)
    ("学生わけだ", "学生のわけだ"),
    ("静かわけだ", "静かなわけだ"),
    ("静かだわけだ", "静かなわけだ"),
    ("学生わけです", "学生のわけです"),
    ("静かわけです", "静かなわけです"),
    ("静かだわけです", "静かなわけです"),
    ("学生わけではない", "学生のわけではない"),
    ("静かわけではない", "静かなわけではない"),
    ("静かだわけではない", "静かなわけではない"),
    ("学生わけではありません", "学生のわけではありません"),
    ("静かわけではありません", "静かなわけではありません"),
    ("静かだわけではありません", "静かなわけではありません"),
    ("学生わけがない", "学生のわけがない"),
    ("静かわけがない", "静かなわけがない"),
    ("静かだわけがない", "静かなわけがない"),
    ("学生わけがありません", "学生のわけがありません"),
    ("静かわけがありません", "静かなわけがありません"),
    ("静かだわけがありません", "静かなわけがありません"),
    ("学生からこそ", "学生だからこそ"),
    ("静かからこそ", "静かだからこそ"),
    ("のでこそ", "からこそ"),
    ("なのでこそ", "からこそ"),
];

fn is_known_cause_formation_wrong(s: &str) -> bool {
    UNIT19_KNOWN_FORMATION_PAIRS.iter().any(|&(wrong, _)| {
        wrong == s && (wrong.contains("おかげ") || wrong.contains("せい") || wrong.contains("ため"))
    })
}

fn is_known_wake_or_kara_formation_wrong(s: &str) -> bool {
    UNIT19_KNOWN_FORMATION_PAIRS.iter().any(|&(wrong, _)| {
        wrong == s
            && (wrong.contains("わけ") || wrong.contains("からこそ") || wrong.contains("のでこそ"))
    })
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
    // Cause-only known pairs — wake/kara formation is handled in part 2 paths so
    // part 1 slug behavior stays unchanged aside from UNIT19_SLUGS expansion.
    if is_known_cause_formation_wrong(s) {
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
// Part 2: わけだ / わけではない / わけがない / からこそ
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WakeFamily {
    Da,
    DewaNai,
    GaNai,
}

fn is_part2_slug(slug: &str) -> bool {
    matches!(
        slug,
        "wake-da" | "wake-dewa-nai" | "wake-ga-nai" | "kara-koso"
    )
}

/// Lexicalized わけ words that are not the taught grammar points.
fn is_lexicalized_wake_word(s: &str) -> bool {
    matches!(
        s,
        "いいわけ" | "言い訳" | "もうしわけ" | "申しわけ" | "申し訳" | "うちわけ" | "内訳"
    ) || s.ends_with("いいわけ")
        || s.ends_with("もうしわけ")
        || s.ends_with("申しわけ")
}

/// Longest-match wake-family suffix (after `normalize_jp`, 訳 already folded to わけ).
fn wake_family(s: &str) -> Option<WakeFamily> {
    // Longest first so わけではない wins over わけだ / わけない tails.
    const DEWA: &[&str] = &[
        "わけではありません",
        "わけではない",
        "わけじゃない",
        "わけでもない",
    ];
    for suf in DEWA {
        if s == *suf || s.ends_with(suf) {
            return Some(WakeFamily::DewaNai);
        }
    }
    const GA_NAI: &[&str] = &[
        "わけがありません",
        "わけはありません",
        "わけがないです",
        "わけがない",
        "わけはない",
        "わけないです",
        "わけない",
    ];
    for suf in GA_NAI {
        if s == *suf || s.ends_with(suf) {
            // わけない is wake-ga-nai casual; do not steal わけではない tails (already matched).
            return Some(WakeFamily::GaNai);
        }
    }
    const DA: &[&str] = &[
        "わけです",
        "わけだ",
        "わけか",
        "というわけです",
        "というわけだ",
    ];
    for suf in DA {
        if s == *suf || s.ends_with(suf) {
            return Some(WakeFamily::Da);
        }
    }
    None
}

fn strip_wake_suffix(s: &str) -> Option<(&str, &str, WakeFamily)> {
    for (suf, fam) in [
        ("わけではありません", WakeFamily::DewaNai),
        ("わけではない", WakeFamily::DewaNai),
        ("わけじゃない", WakeFamily::DewaNai),
        ("わけでもない", WakeFamily::DewaNai),
        ("わけがありません", WakeFamily::GaNai),
        ("わけはありません", WakeFamily::GaNai),
        ("わけがないです", WakeFamily::GaNai),
        ("わけがない", WakeFamily::GaNai),
        ("わけはない", WakeFamily::GaNai),
        ("わけないです", WakeFamily::GaNai),
        ("わけない", WakeFamily::GaNai),
        ("というわけです", WakeFamily::Da),
        ("というわけだ", WakeFamily::Da),
        ("わけです", WakeFamily::Da),
        ("わけだ", WakeFamily::Da),
        ("わけか", WakeFamily::Da),
    ] {
        if let Some(host) = s.strip_suffix(suf) {
            return Some((host, suf, fam));
        }
    }
    None
}

fn target_wake_family(targets: &[String]) -> Option<WakeFamily> {
    targets.iter().find_map(|t| wake_family(t))
}

fn is_hazu_ga_nai_form(s: &str) -> bool {
    // Exact blanks only — ×合格できるのはずがない must not become synonym AlmostRight.
    matches!(
        s,
        "はずがない"
            | "はずがありません"
            | "はずない"
            | "はずないです"
            | "はずはない"
            | "はずはありません"
    )
}

fn is_kara_koso_form(s: &str) -> bool {
    s == "からこそ" || s == "だからこそ" || s.ends_with("からこそ")
}

fn is_plain_reason_near_miss_on_kara_koso(s: &str) -> bool {
    matches!(s, "から" | "ので" | "だから" | "なので")
}

fn is_kara_koso_formation_wrong(s: &str) -> bool {
    s == "のでこそ"
        || s == "なのでこそ"
        || s.ends_with("のでこそ")
        || s.ends_with("なのでこそ")
        || is_known_wake_or_kara_formation_wrong(s)
}

/// Missing だ before からこそ on noun / な-adj hosts (full-phrase or blank-stuffed).
fn wrong_kara_koso_forms_for_target(target: &str, before: &str) -> Vec<String> {
    let mut forms = Vec::new();
    if !is_kara_koso_form(target) {
        return forms;
    }
    push_unique(&mut forms, "のでこそ".into());
    push_unique(&mut forms, "なのでこそ".into());

    if let Some(host) = target.strip_suffix("からこそ") {
        let stem = host.strip_suffix('だ').unwrap_or(host);
        if !stem.is_empty() {
            // ×学生からこそ / ×静かからこそ (missing だ)
            push_unique(&mut forms, format!("{stem}からこそ"));
            if host_looks_like_na_adj_stem(stem) {
                push_unique(&mut forms, format!("{stem}なからこそ"));
            }
        }
    }

    // Blank-level when jp_before already has noun/な-adj + だ and blank is the marker.
    if matches!(target, "からこそ" | "だからこそ") {
        push_unique(&mut forms, "のでこそ".into());
        push_unique(&mut forms, "なのでこそ".into());
        let before_core = before.trim_end_matches('だ');
        if host_looks_like_na_adj_stem(before_core)
            || (!before_core.is_empty() && !host_looks_like_verb(before_core))
        {
            // Stuffed host without だ into the blank.
            if !before_core.is_empty() {
                push_unique(&mut forms, format!("{before_core}からこそ"));
            }
        }
    }

    for (wrong, _) in UNIT19_KNOWN_FORMATION_PAIRS {
        if wrong.contains("からこそ") || wrong.contains("のでこそ") {
            push_unique(&mut forms, (*wrong).to_string());
        }
    }
    forms
}

fn wrong_wake_forms_for_target(target: &str, before: &str) -> Vec<String> {
    let mut forms = Vec::new();
    let Some((_, suf, fam)) = strip_wake_suffix(target) else {
        // Short blank targets like わけだ
        let Some(fam) = wake_family(target) else {
            return forms;
        };
        let suf = target;
        // Bare blank malformations
        push_unique(&mut forms, format!("だ{suf}"));
        push_unique(&mut forms, format!("な{suf}"));
        if before.ends_with('の') || before.ends_with('な') {
            push_unique(&mut forms, format!("の{suf}"));
            push_unique(&mut forms, format!("だ{suf}"));
        }
        // Classic hosts stuffed into the blank
        for host in ["学生", "静か", "静かだ"] {
            push_unique(&mut forms, format!("{host}{suf}"));
        }
        for (wrong, _) in UNIT19_KNOWN_FORMATION_PAIRS {
            let ok = match fam {
                WakeFamily::Da => wrong.contains("わけだ") || wrong.contains("わけです"),
                WakeFamily::DewaNai => {
                    wrong.contains("わけではない") || wrong.contains("わけではありません")
                }
                WakeFamily::GaNai => {
                    wrong.contains("わけがない") || wrong.contains("わけがありません")
                }
            };
            if ok {
                push_unique(&mut forms, (*wrong).to_string());
            }
        }
        return forms;
    };

    let host = target.strip_suffix(suf).unwrap_or("");
    let stem = if host.ends_with('の') || host.ends_with('な') {
        host.strip_suffix('の')
            .or_else(|| host.strip_suffix('な'))
            .unwrap_or(host)
    } else if host.ends_with("である") {
        host.strip_suffix("である").unwrap_or(host)
    } else {
        host
    };

    if !stem.is_empty() {
        // Missing の / な; ×だ before wake
        push_unique(&mut forms, format!("{stem}{suf}"));
        push_unique(&mut forms, format!("{stem}だ{suf}"));
        if host_looks_like_na_adj_stem(stem) {
            push_unique(&mut forms, format!("{stem}の{suf}"));
        }
    }

    push_unique(&mut forms, format!("だ{suf}"));
    // Blank-stuffed hosts when jp_before already supplies の/な.
    if before.ends_with('の') || before.ends_with('な') {
        push_unique(&mut forms, format!("の{suf}"));
        push_unique(&mut forms, format!("だ{suf}"));
        push_unique(&mut forms, format!("な{suf}"));
    }
    for (wrong, _) in UNIT19_KNOWN_FORMATION_PAIRS {
        let ok = match fam {
            WakeFamily::Da => wrong.contains("わけだ") || wrong.contains("わけです"),
            WakeFamily::DewaNai => {
                wrong.contains("わけではない") || wrong.contains("わけではありません")
            }
            WakeFamily::GaNai => wrong.contains("わけがない") || wrong.contains("わけがありません"),
        };
        if ok {
            push_unique(&mut forms, (*wrong).to_string());
        }
    }
    forms
}

fn is_wake_niwa_ikanai_form(s: &str) -> bool {
    matches!(
        s,
        "わけにはいかない"
            | "わけにはいきません"
            | "訳にはいかない"
            | "訳にはいきません"
            | "わけにもいかない"
            | "わけにもいきません"
    ) || s.ends_with("わけにはいかない")
        || s.ends_with("わけにはいきません")
        || s.ends_with("訳にはいかない")
        || s.ends_with("訳にはいきません")
}

/// Wake-family meaning polarity / wrong-card swaps → hard Incorrect (like okage↔sei).
fn is_wake_meaning_swap(s: &str, targets: &[String], grammar_slug: &str) -> bool {
    // Unit 23 わけにはいかない on wake-dewa-nai must be hard Incorrect (not confusable AlmostRight).
    if grammar_slug == "wake-dewa-nai"
        && is_wake_niwa_ikanai_form(s)
        && target_wake_family(targets) == Some(WakeFamily::DewaNai)
    {
        return true;
    }
    let Some(uf) = wake_family(s) else {
        return false;
    };
    match grammar_slug {
        "wake-da" => matches!(uf, WakeFamily::DewaNai | WakeFamily::GaNai),
        "wake-dewa-nai" => {
            // Opposite strength わけがない / わけない, and conclusion わけだ.
            matches!(uf, WakeFamily::GaNai | WakeFamily::Da)
                && target_wake_family(targets) == Some(WakeFamily::DewaNai)
        }
        "wake-ga-nai" => {
            // Opposite strength わけではない; conclusion わけだ also wrong here.
            matches!(uf, WakeFamily::DewaNai | WakeFamily::Da)
                && target_wake_family(targets) == Some(WakeFamily::GaNai)
        }
        _ => false,
    }
}

fn is_wake_structural_error(s: &str, targets: &[String], before: &str, after: &str) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if is_lexicalized_wake_word(s) {
        return true;
    }
    if is_known_wake_or_kara_formation_wrong(s) && wake_family(s).is_some() {
        return true;
    }
    // ×だわけだ when before already ends with な/の
    if (before.ends_with('な') || before.ends_with('の'))
        && (s.starts_with('だ') || s.starts_with('な') || s.starts_with('の'))
        && wake_family(s).is_some()
    {
        return true;
    }
    for t in targets {
        if wrong_wake_forms_for_target(t, before)
            .iter()
            .any(|w| w == s)
        {
            return true;
        }
    }
    false
}

fn is_kara_koso_structural_error(s: &str, targets: &[String], before: &str, after: &str) -> bool {
    let _ = after; // Request/advice after からこそ is fine — do not inspect jp_after for errors.
    if is_kara_koso_formation_wrong(s) {
        return true;
    }
    if is_lexicalized_wake_word(s) {
        return false; // not a kara-koso formation issue
    }
    for t in targets {
        if wrong_kara_koso_forms_for_target(t, before)
            .iter()
            .any(|w| w == s)
        {
            return true;
        }
    }
    // Missing だ: blank is からこそ, before is bare noun / な-adj stem (no だ).
    // Only when the learner stuffed the host into the blank (学生からこそ), already covered.
    // Bare からこそ with before=学生 (missing だ in context) is a sentence authoring issue,
    // not an answer-form error — the blank answer からこそ itself is well-formed.
    false
}

fn try_wake_ga_nai_hazu_near_miss(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<(String, &'static str)> {
    if grammar_slug != "wake-ga-nai" {
        return None;
    }
    if !is_hazu_ga_nai_form(s) {
        return None;
    }
    let wanted = targets.iter().find_map(|t| {
        wake_family(t).filter(|f| *f == WakeFamily::GaNai)?;
        Some(t.as_str())
    })?;
    Some((
        format!(
            "Almost! はずがない marks logical impossibility — this card wants stronger emotional {wanted} (there's no way)."
        ),
        "synonym",
    ))
}

/// Copula だ (N/な-adj + だ), excluding verb pasts like 読んだ / 泳いだ.
fn host_ends_with_copula_da(host: &str) -> bool {
    host.ends_with('だ') && !host.ends_with("んだ") && !host.ends_with("いだ")
}

fn host_looks_like_i_adj(host: &str) -> bool {
    !host.is_empty() && host.ends_with('い') && !host_ends_with_copula_da(host)
}

fn host_looks_like_verb_or_iadj_for_reason(host: &str) -> bool {
    if host.is_empty() || host_ends_with_copula_da(host) {
        return false;
    }
    // Reuse verb heuristic but exclude bare copula だ (handled above).
    host_looks_like_verb(host) || host_looks_like_i_adj(host)
}

/// Plain-reason form is grammatical with this card's host (teacher P1).
fn plain_reason_clause_well_formed(before: &str, s: &str) -> bool {
    match s {
        // Verb / い-adj + から/ので; N/な-adj + だ + から only.
        "から" => {
            if before.is_empty() {
                false
            } else if host_ends_with_copula_da(before) {
                true
            } else {
                host_looks_like_verb_or_iadj_for_reason(before)
            }
        }
        "ので" => {
            !before.is_empty()
                && !host_ends_with_copula_da(before)
                && host_looks_like_verb_or_iadj_for_reason(before)
        }
        // Sentence-initial, or bare noun / な-adj stem (no だ yet).
        "だから" | "なので" => {
            if before.is_empty() {
                true
            } else if host_ends_with_copula_da(before)
                || host_looks_like_verb_or_iadj_for_reason(before)
            {
                false
            } else {
                // Noun / な-adj stem before the blank.
                !before.is_empty()
            }
        }
        _ => false,
    }
}

fn try_kara_koso_reason_near_miss(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
    before: &str,
) -> Option<(String, &'static str)> {
    if grammar_slug != "kara-koso" {
        return None;
    }
    if !is_plain_reason_near_miss_on_kara_koso(s) {
        return None;
    }
    let wanted = targets.iter().find(|t| is_kara_koso_form(t))?;
    // Sentence-initial だからこそ cards may show an antecedent in jp_before for the
    // prompt; reason well-formedness still uses the empty-host (sentence-initial) rule.
    let host = if targets.iter().any(|t| t == "だからこそ") {
        ""
    } else {
        before
    };
    if !plain_reason_clause_well_formed(host, s) {
        return None;
    }
    Some((
        format!(
            "Almost! Right reason, but this card wants the emphatic 'precisely because' ({wanted})."
        ),
        "synonym",
    ))
}

fn try_wake_register_near_miss(
    s: &str,
    targets: &[String],
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_or_after_conflict(s, after) {
        return None;
    }
    // Exact blanks only — ×簡単だわけがない / ×のわけではない must not become register.
    let pairs = [
        ("わけだ", "わけです"),
        ("わけがない", "わけがありません"),
        ("わけではない", "わけではありません"),
        ("わけじゃない", "わけではありません"),
    ];
    for &(plain, polite) in &pairs {
        let target_plain = targets.iter().any(|t| t == plain || t.ends_with(plain));
        let target_polite = targets.iter().any(|t| t == polite || t.ends_with(polite));
        if target_polite && s == plain && after_is_sentence_end(after) {
            return Some(register_msg(false));
        }
        if target_plain && s == polite && after_is_sentence_end(after) {
            return Some(register_msg(true));
        }
    }
    // わけがないです on plain cards → register (polite form of わけがない).
    // Polite cards list わけがないです as a Correct alt — do not AlmostRight there.
    // Allow よ after the blank (わけがないですよ is natural; e.g. 嘘をつく＿よ).
    let desu_ok_after = after_is_sentence_end(after)
        || after
            .trim_start_matches(char::is_whitespace)
            .starts_with('よ');
    if s == "わけがないです" && desu_ok_after {
        let primary = targets.first().map(String::as_str).unwrap_or("");
        // Skip when the card itself is already polite わけがありません (alt handles Correct).
        if primary == "わけがありません" || primary.ends_with("わけがありません") {
            return None;
        }
        if primary == "わけがない"
            || primary.ends_with("わけがない")
            || primary == "わけない"
            || primary.ends_with("わけない")
        {
            return Some((
                "Almost! わけがないです is the polite form of わけがない — this card wants plain わけがない."
                    .into(),
                "register",
            ));
        }
    }
    // Casual drop が: わけない on a わけがない card → register (when not already an alt).
    let (in_host, in_tail, in_fam) = strip_wake_suffix(s)?;
    if in_fam == WakeFamily::GaNai && matches!(in_tail, "わけない" | "わけないです") {
        for t in targets {
            if let Some((t_host, t_tail, WakeFamily::GaNai)) = strip_wake_suffix(t)
                && in_host == t_host
                && matches!(t_tail, "わけがない" | "わけがありません")
            {
                return Some((
                    "Casual speech sometimes drops が (わけない), though わけがない is standard."
                        .into(),
                    "register",
                ));
            }
        }
    }
    None
}

/// わけか on sentence-final wake-da blanks → AlmostRight naming the card's own わけだ/わけです.
/// Stays Correct when listed as an alt (どうりで card).
fn try_wake_ka_near_miss(
    s: &str,
    targets: &[String],
    grammar_slug: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if grammar_slug != "wake-da" || s != "わけか" {
        return None;
    }
    if !after_is_sentence_end(after) {
        return None;
    }
    // Prefer the card's primary statement form (わけだ / わけです).
    let wanted = targets.iter().find_map(|t| {
        let bare = t.as_str();
        if bare == "わけです" || bare.ends_with("わけです") {
            Some("わけです")
        } else if bare == "わけだ" || bare.ends_with("わけだ") {
            Some("わけだ")
        } else {
            None
        }
    })?;
    Some((
        format!(
            "Almost! わけか is a self-directed \"so that's why\"; this card wants the statement {wanted}."
        ),
        "synonym",
    ))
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

    // Part 1 cause polarity / formation
    if is_polarity_swap(s, targets, grammar_slug) {
        return true;
    }
    if is_cause_structural_error(s, targets, &before, &after, &raw_after) {
        return true;
    }

    // Part 2 wake / からこそ
    if !is_part2_slug(grammar_slug) {
        return false;
    }
    if is_wake_meaning_swap(s, targets, grammar_slug) {
        return true;
    }
    match grammar_slug {
        "wake-da" | "wake-dewa-nai" | "wake-ga-nai" => {
            is_wake_structural_error(s, targets, &before, &after)
        }
        "kara-koso" => is_kara_koso_structural_error(s, targets, &before, &after),
        _ => false,
    }
}

/// Unit 19 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit19_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit19_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    let after = plain_jp_context(jp_after);
    let before = plain_jp_context(jp_before);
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

    // Part 2 near-misses
    if let Some(hit) = try_wake_ga_nai_hazu_near_miss(s, targets, grammar_slug) {
        return Some(hit);
    }
    if let Some(hit) = try_kara_koso_reason_near_miss(s, targets, grammar_slug, &before) {
        return Some(hit);
    }
    if let Some(hit) = try_wake_ka_near_miss(s, targets, grammar_slug, &after) {
        return Some(hit);
    }
    if is_part2_slug(grammar_slug)
        && let Some(hit) = try_wake_register_near_miss(s, targets, &after)
    {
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
        assert!(is_unit19_slug("wake-da"));
        assert!(is_unit19_slug("wake-dewa-nai"));
        assert!(is_unit19_slug("wake-ga-nai"));
        assert!(is_unit19_slug("kara-koso"));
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
        assert_eq!(unit19_grade_input("😀わけだ".into(), "wake-da"), "わけだ");
        assert_eq!(
            unit19_grade_input("🌸からこそ".into(), "kara-koso"),
            "からこそ"
        );
        assert_eq!(
            unit19_grade_input("😀おかげで".into(), "passive"),
            "😀おかげで"
        );
        assert_eq!(
            unit19_grade_input("😀わけだ".into(), "hazu-ga-nai"),
            "😀わけだ"
        );
    }

    // -----------------------------------------------------------------------
    // Part 2: わけだ / わけではない / わけがない / からこそ
    // -----------------------------------------------------------------------

    #[test]
    fn unit19_part2_formation_errors_hard_incorrect_parity() {
        let cases = [
            ("学生わけだ", "わけだ", "wake-da"),
            ("静かわけだ", "わけだ", "wake-da"),
            ("静かだわけだ", "わけだ", "wake-da"),
            ("だわけだ", "わけだ", "wake-da"),
            ("学生わけではない", "わけではない", "wake-dewa-nai"),
            ("静かわけではない", "わけではない", "wake-dewa-nai"),
            ("だわけではない", "わけではない", "wake-dewa-nai"),
            ("学生わけがない", "わけがない", "wake-ga-nai"),
            ("静かわけがない", "わけがない", "wake-ga-nai"),
            ("だわけがない", "わけがない", "wake-ga-nai"),
            ("学生からこそ", "からこそ", "kara-koso"),
            ("静かからこそ", "からこそ", "kara-koso"),
            ("のでこそ", "からこそ", "kara-koso"),
            ("なのでこそ", "からこそ", "kara-koso"),
        ];
        for (wrong, correct, slug) in cases {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{wrong}");
                assert_eq!(
                    grade_answer(&input, correct, &[], "", slug, "。", ""),
                    GradeOutcome::Incorrect,
                    "{input} → {correct} on {slug}"
                );
                assert!(
                    is_unit19_structural_error(&n(&input), &[n(correct)], "", slug, "。", ""),
                    "structural helper missed {input}"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_hazu_on_wake_ga_nai_is_almost_right() {
        for form in ["はずがない", "はずがありません", "はずない"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                match grade_answer(
                    &input,
                    "わけがない",
                    &["わけない".into(), "訳がない".into()],
                    "there's no way…",
                    "wake-ga-nai",
                    "。",
                    "一日で合格できる",
                ) {
                    GradeOutcome::AlmostRight { category, hint } => {
                        assert_eq!(category, "synonym", "{input}");
                        assert!(
                            hint.contains("わけがない"),
                            "hint must name わけがない: {hint}"
                        );
                        assert!(
                            !hint.to_lowercase().contains("typo"),
                            "must not be typo path: {hint}"
                        );
                    }
                    other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn unit19_part2_hazu_host_stuff_on_wake_ga_nai_is_incorrect() {
        // Ardin 4922638950: ends_with must not catch host-stuffed はずがない.
        for form in [
            "合格できるのはずがない",
            "なはずがない",
            "簡単なのはずがない",
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけがない",
                        &["わけない".into(), "訳がない".into()],
                        "there's no way…",
                        "wake-ga-nai",
                        "。",
                        "一日で合格できる"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} must be Incorrect (not hazu synonym AlmostRight)"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_wake_ga_nai_on_dewa_nai_is_incorrect() {
        for form in ["わけがない", "わけない", "訳がない"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけではない",
                        &["わけじゃない".into()],
                        "it's not that…",
                        "wake-dewa-nai",
                        "。",
                        "別に嫌いな"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} on wake-dewa-nai must be Incorrect (opposite strength)"
                );
                assert!(is_unit19_structural_error(
                    &n(&input),
                    &[n("わけではない")],
                    "",
                    "wake-dewa-nai",
                    "。",
                    "別に嫌いな"
                ));
            }
        }
    }

    #[test]
    fn unit19_part2_wake_dewa_nai_on_ga_nai_is_incorrect() {
        for form in ["わけではない", "わけじゃない", "訳ではない"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけがない",
                        &["わけない".into()],
                        "there's no way…",
                        "wake-ga-nai",
                        "。",
                        "一日で合格できる"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} on wake-ga-nai must be Incorrect (opposite strength)"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_kara_node_on_kara_koso_is_almost_right() {
        for form in ["から", "ので"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                match grade_answer(
                    &input,
                    "からこそ",
                    &[],
                    "precisely because…",
                    "kara-koso",
                    "、次はもっと頑張れる。",
                    "失敗した",
                ) {
                    GradeOutcome::AlmostRight { category, hint } => {
                        assert_eq!(category, "synonym", "{input}");
                        assert!(
                            hint.contains("precisely because") || hint.contains("からこそ"),
                            "hint should mention emphatic reason: {hint}"
                        );
                    }
                    other => panic!("expected AlmostRight for {input}, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn unit19_part2_node_koso_is_incorrect() {
        for form in ["のでこそ", "なのでこそ"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "からこそ",
                        &[],
                        "precisely because…",
                        "kara-koso",
                        "、挑戦してください。",
                        "若い"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} must be Incorrect"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_kara_koso_with_request_after_is_not_structural() {
        // 若いからこそ、いろいろ挑戦してください — request after is fine.
        assert!(!is_unit19_structural_error(
            &n("からこそ"),
            &[n("からこそ")],
            "precisely because…",
            "kara-koso",
            "、いろいろ挑戦してください。",
            "若い"
        ));
        assert!(matches!(
            grade_answer(
                "からこそ",
                "からこそ",
                &[],
                "precisely because…",
                "kara-koso",
                "、いろいろ挑戦してください。",
                "若い"
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "🌸からこそ",
                "からこそ",
                &[],
                "precisely because…",
                "kara-koso",
                "、いろいろ挑戦してください。",
                "若い"
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn unit19_part2_iiwake_moushiwake_are_incorrect_not_typo() {
        for form in ["いいわけ", "申し訳", "申しわけ", "もうしわけ"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけだ",
                        &["わけです".into(), "訳だ".into()],
                        "so that means…",
                        "wake-da",
                        "。",
                        "寒い"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} is a different word, not a typo"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_yaku_and_emoji_exact_correct() {
        // 訳 folds to わけ under normalize; emoji strip on owned slugs.
        for input in ["訳だ", "🌸訳だ", "😀訳です", "訳がない", "🌸訳がない"] {
            let (primary, slug, alts): (&str, &str, &[&str]) = if input.contains("ない") {
                (
                    "わけがない",
                    "wake-ga-nai",
                    &["わけない", "訳がない", "訳ない"],
                )
            } else if input.contains("です") {
                ("わけです", "wake-da", &["わけだ", "訳です", "訳だ"])
            } else {
                ("わけだ", "wake-da", &["わけです", "訳だ", "訳です"])
            };
            let alt_owned: Vec<String> = alts.iter().map(|a| (*a).to_string()).collect();
            assert!(
                matches!(
                    grade_answer(input, primary, &alt_owned, "", slug, "。", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should be Correct on {slug}"
            );
        }
        assert_eq!(
            try_unit19_emoji_exact_correct(&n("🌸わけだ"), &[n("わけだ")], "wake-da"),
            Some(n("わけだ"))
        );
        assert_eq!(
            try_unit19_emoji_exact_correct(&n("🌸わけだ"), &[n("わけだ")], "passive"),
            None
        );
    }

    #[test]
    fn unit19_part2_wrong_wake_family_on_wake_da_is_incorrect() {
        for form in ["わけではない", "わけがない", "わけない"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけだ",
                        &["わけです".into()],
                        "so that means…",
                        "wake-da",
                        "。",
                        "寒い"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} on wake-da must be Incorrect"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_host_stuffed_wake_is_incorrect_not_register() {
        // Comment 4922048372: ×簡単だわけがない / ×のわけではない must not get
        // register AlmostRight via ends_with(plain) — structural Incorrect.
        for prefix in ["", "😀", "🌸"] {
            let kantan = format!("{prefix}簡単だわけがない");
            assert_eq!(
                grade_answer(
                    &kantan,
                    "わけがない",
                    &["わけない".into(), "わけがありません".into()],
                    "there's no way…",
                    "wake-ga-nai",
                    "。",
                    "このテストが[簡単|かんたん]な"
                ),
                GradeOutcome::Incorrect,
                "{kantan} must be Incorrect, not register"
            );
            let no_wake = format!("{prefix}のわけではない");
            assert_eq!(
                grade_answer(
                    &no_wake,
                    "わけではない",
                    &["わけじゃない".into(), "わけではありません".into()],
                    "it's not that…",
                    "wake-dewa-nai",
                    "。",
                    "[甘|あま]いものが[嫌|きら]いな"
                ),
                GradeOutcome::Incorrect,
                "{no_wake} must be Incorrect, not register"
            );
        }
    }

    #[test]
    fn unit19_part2_dakara_koso_hint_names_card_target() {
        // Comment 4922048378: hint names だからこそ on that card; だから is AlmostRight.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}だから");
            match grade_answer(
                &input,
                "だからこそ",
                &[],
                "precisely because… • sentence-initial だからこそ",
                "kara-koso",
                "、今の自分がいる。",
                "",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(
                        hint.contains("だからこそ"),
                        "hint must name card target だからこそ: {hint}"
                    );
                    assert!(
                        !hint.contains("(からこそ)"),
                        "hint must not hardcode bare からこそ: {hint}"
                    );
                }
                other => panic!("expected AlmostRight for {input}, got {other:?}"),
            }
        }
        // からこそ is Correct when it is the card target (target/hint agree).
        assert!(matches!(
            grade_answer(
                "からこそ",
                "からこそ",
                &[],
                "precisely because…",
                "kara-koso",
                "、次はもっと頑張れる。",
                "失敗した"
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn unit19_part2_kara_koso_host_gated_reason_near_miss() {
        // Teacher P1: AlmostRight only when plain-reason is grammatical with the host.
        let cases_incorrect: &[(&str, &str, &str)] = &[
            ("だから", "[家族|かぞく]だ", "、正直に話したい。"), // ×家族だだから
            ("ので", "[家族|かぞく]だ", "、正直に話したい。"),   // ×家族だので
            ("なので", "[家族|かぞく]だ", "、正直に話したい。"), // ×家族だなので
            ("だから", "[若|わか]い", "、挑戦してください。"),   // ×若いだから
            ("なので", "[若|わか]い", "、挑戦してください。"),   // ×若いなので
            ("だから", "失敗した", "、次は頑張れる。"),          // ×失敗しただから
            ("なので", "失敗した", "、次は頑張れる。"),          // ×失敗したなので
            ("から", "", "、今の自分がいる。"),                  // bare から on だからこそ
            ("ので", "", "、今の自分がいる。"),                  // bare ので on だからこそ
        ];
        for &(form, before, after) in cases_incorrect {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                let target = if before.is_empty() {
                    "だからこそ"
                } else {
                    "からこそ"
                };
                assert_eq!(
                    grade_answer(
                        &input,
                        target,
                        &[],
                        "precisely because…",
                        "kara-koso",
                        after,
                        before
                    ),
                    GradeOutcome::Incorrect,
                    "{input} after `{before}` must be Incorrect"
                );
            }
        }
        // Grammatical near-misses stay AlmostRight and name the card target.
        let cases_almost: &[(&str, &str, &str, &str)] = &[
            ("から", "失敗した", "、次は頑張れる。", "からこそ"),
            ("ので", "失敗した", "、次は頑張れる。", "からこそ"),
            ("から", "[若|わか]い", "、挑戦してください。", "からこそ"),
            ("ので", "[若|わか]い", "、挑戦してください。", "からこそ"),
            ("から", "[家族|かぞく]だ", "、正直に話したい。", "からこそ"),
            ("だから", "", "、今の自分がいる。", "だからこそ"),
            ("なので", "", "、今の自分がいる。", "だからこそ"),
            // Antecedent in jp_before still uses sentence-initial rules for だからこそ.
            (
                "だから",
                "[色々|いろいろ][失敗|しっぱい]もしてきた。",
                "、今の自分がいる。",
                "だからこそ",
            ),
            (
                "なので",
                "[色々|いろいろ][失敗|しっぱい]もしてきた。",
                "、今の自分がいる。",
                "だからこそ",
            ),
        ];
        for &(form, before, after, target) in cases_almost {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                match grade_answer(
                    &input,
                    target,
                    &[],
                    "precisely because…",
                    "kara-koso",
                    after,
                    before,
                ) {
                    GradeOutcome::AlmostRight { category, hint } => {
                        assert_eq!(category, "synonym", "{input}");
                        assert!(hint.contains(target), "hint must name {target}: {hint}");
                    }
                    other => {
                        panic!("expected AlmostRight for {input} after `{before}`, got {other:?}")
                    }
                }
            }
        }
        // Bare から/ので stay Incorrect on だからこそ even with an antecedent prompt.
        for form in ["から", "ので"] {
            assert_eq!(
                grade_answer(
                    form,
                    "だからこそ",
                    &[],
                    "precisely because…",
                    "kara-koso",
                    "、今の自分がいる。",
                    "[色々|いろいろ][失敗|しっぱい]もしてきた。"
                ),
                GradeOutcome::Incorrect,
                "{form} on だからこそ with antecedent must be Incorrect"
            );
        }
    }

    #[test]
    fn unit19_part2_wake_niwa_ikanai_on_dewa_is_incorrect() {
        for form in ["わけにはいかない", "わけにはいきません"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "わけではない",
                        &["わけじゃない".into(), "わけではありません".into()],
                        "it's not that…",
                        "wake-dewa-nai",
                        "。",
                        "甘いものが嫌いな"
                    ),
                    GradeOutcome::Incorrect,
                    "{input} on wake-dewa-nai must be Incorrect, not confusable AlmostRight"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_hazu_hint_names_card_target() {
        match grade_answer(
            "はずがない",
            "わけがありません",
            &["わけがない".into()],
            "there's no way… • polite",
            "wake-ga-nai",
            "。",
            "今から間に合う",
        ) {
            GradeOutcome::AlmostRight { hint, .. } => {
                assert!(
                    hint.contains("わけがありません"),
                    "hint must name card target わけがありません: {hint}"
                );
            }
            other => panic!("expected AlmostRight, got {other:?}"),
        }
    }

    #[test]
    fn unit19_part2_wake_wa_nai_correct_on_ga_nai() {
        let alts = [
            "わけない".to_string(),
            "わけがありません".to_string(),
            "わけはない".to_string(),
            "わけはありません".to_string(),
        ];
        for form in ["わけはない", "わけはありません"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert!(
                    matches!(
                        grade_answer(
                            &input,
                            "わけがない",
                            &alts,
                            "there's no way…",
                            "wake-ga-nai",
                            "。",
                            "一日で合格できる"
                        ),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input} should be Correct via wake-ga-nai alts"
                );
            }
        }
        assert_eq!(wake_family("わけはない"), Some(WakeFamily::GaNai));
        assert_eq!(wake_family("わけはありません"), Some(WakeFamily::GaNai));
    }

    #[test]
    fn unit19_part2_wake_ga_nai_desu_is_register() {
        // Plain card: hint says わけがないです is the polite form of わけがない.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}わけがないです");
            match grade_answer(
                &input,
                "わけがない",
                &["わけない".into(), "わけがありません".into()],
                "there's no way…",
                "wake-ga-nai",
                "。",
                "一日で合格できる",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register", "{input}");
                    assert!(
                        hint.contains("polite form of わけがない"),
                        "plain-card hint must mention polite form of わけがない: {hint}"
                    );
                    assert!(
                        !hint.contains("try the casual / plain form"),
                        "plain-card hint must not ask for casual form: {hint}"
                    );
                }
                other => panic!("expected AlmostRight[register] for {input}, got {other:?}"),
            }
        }
        // Polite card (今から間に合う＿): わけがないです is an accepted polite alt → Correct.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}わけがないです");
            assert!(
                matches!(
                    grade_answer(
                        &input,
                        "わけがありません",
                        &[
                            "わけがない".into(),
                            "わけない".into(),
                            "わけがないです".into(),
                            "訳がない".into(),
                            "訳がありません".into(),
                            "訳ない".into(),
                            "訳がないです".into(),
                        ],
                        "there's no way… • polite · make it in time",
                        "wake-ga-nai",
                        "。",
                        "[今|いま]から[間|ま]に[合|あ]う",
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "{input} on polite wake-ga-nai must be Correct via alt"
            );
        }
        // 彼が嘘をつく＿よ: わけがないですよ is natural → same plain-card register hint.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}わけがないです");
            match grade_answer(
                &input,
                "わけがない",
                &[
                    "わけない".into(),
                    "訳がない".into(),
                    "訳ない".into(),
                    "わけがありません".into(),
                ],
                "there's no way… • he would lie",
                "wake-ga-nai",
                "よ。",
                "[彼|かれ]が[嘘|うそ]をつく",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register", "{input}");
                    assert!(
                        hint.contains("polite form of わけがない"),
                        "よ-after plain card must use polite-form hint: {hint}"
                    );
                }
                other => {
                    panic!("expected AlmostRight[register] for {input} before よ。, got {other:?}")
                }
            }
        }
    }

    #[test]
    fn unit19_part2_polite_dewa_alts_are_correct() {
        // Ardin 4922638961: わけじゃありません / ではないです / じゃないです on polite cards.
        let alts = [
            "わけではない".into(),
            "わけじゃない".into(),
            "わけじゃありません".into(),
            "わけではないです".into(),
            "わけじゃないです".into(),
            "訳ではない".into(),
            "訳ではありません".into(),
            "訳じゃありません".into(),
        ];
        for form in [
            "わけじゃありません",
            "わけではないです",
            "わけじゃないです",
            "訳じゃありません",
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{form}");
                assert!(
                    matches!(
                        grade_answer(
                            &input,
                            "わけではありません",
                            &alts,
                            "it's not that… • polite · dislike sweets",
                            "wake-dewa-nai",
                            "。",
                            "[甘|あま]いものが[嫌|きら]いな",
                        ),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input} on polite wake-dewa-nai must be Correct via alt"
                );
            }
        }
    }

    #[test]
    fn unit19_part2_douride_hazu_and_wake_ka_correct() {
        let alts = [
            "わけです".to_string(),
            "訳だ".to_string(),
            "訳です".to_string(),
            "はずだ".to_string(),
            "はずです".to_string(),
            "わけか".to_string(),
        ];
        for form in ["はずだ", "はずです", "わけか"] {
            assert!(
                matches!(
                    grade_answer(
                        form,
                        "わけだ",
                        &alts,
                        "no wonder / so that's why",
                        "wake-da",
                        "。窓が開いている。",
                        "[道理|どうり]で[寒|さむ]い"
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "{form} should be Correct on どうりで card"
            );
        }
    }

    #[test]
    fn unit19_part2_wake_ka_almost_right_on_statement_cards() {
        // Ardin 4922048387: わけか is Correct only on どうりで; elsewhere AlmostRight
        // naming the card's own わけだ / わけです.
        let cases: &[(&str, &[&str], &str, &str)] = &[
            (
                "わけだ",
                &["わけです", "訳だ", "訳です"],
                "[毎日|まいにち][練習|れんしゅう]しているから、[上手|じょうず]な",
                "わけだ",
            ),
            (
                "わけです",
                &["わけだ", "訳です", "訳だ"],
                "[薬|くすり]を[飲|の]んだから、[熱|ねつ]が[下|さ]がった",
                "わけです",
            ),
            (
                "わけだ",
                &["わけです", "訳だ", "訳です"],
                "[雨|あめ]が[降|ふ]っているから、[試合|しあい]が[中止|ちゅうし]になる",
                "わけだ",
            ),
            (
                "わけだ",
                &["わけです", "訳だ", "訳です"],
                "[父|ちち]の[兄|あに]だから、[私|わたし]のおじという",
                "わけだ",
            ),
        ];
        for &(primary, alts, before, wanted) in cases {
            let alt_vec: Vec<String> = alts.iter().map(|a| (*a).to_string()).collect();
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}わけか");
                match grade_answer(
                    &input,
                    primary,
                    &alt_vec,
                    "so that's why / no wonder",
                    "wake-da",
                    "。",
                    before,
                ) {
                    GradeOutcome::AlmostRight { category, hint } => {
                        assert_eq!(category, "synonym", "{input} after `{before}`");
                        assert!(
                            hint.contains(wanted),
                            "hint must name card answer {wanted}: {hint}"
                        );
                        assert!(
                            hint.contains("わけか"),
                            "hint should explain わけか: {hint}"
                        );
                    }
                    other => {
                        panic!("expected AlmostRight for {input} on `{before}`, got {other:?}")
                    }
                }
            }
        }
    }
}
