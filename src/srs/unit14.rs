//! Unit 14 grading: conditionals と / ば / たら / なら (part 1) plus part 2
//! ばいい / たらどう / ばよかった / といい / ても(even-if) / 場合は.
//!
//! Same contract as Unit 11/12/13: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone — the host must match a target. All
//! string surgery goes through `strip_prefix` / `strip_suffix` / `char_indices` /
//! `chars` so multibyte input (emoji, kana, kanji) can never be sliced mid-codepoint.
//!
//! Gated by grammar slug — Unit 14 part 1 + part 2 cards activate this module.
//!
//! Structural Incorrect (conjugation / formation):
//! - ×書くば / ×食べればった / ×練習するば / ×練習しますば (ば host)
//! - ×安いだったら / ×安くたら / ×着きますたら / ×開けるたら / ×帰るたら (たら host)
//! - ×学生だなら / ×静かければ (なら / な-adj host)
//! - ×安くたら-style blank fills (`るば` / `ますば` / `ますたら` / `だなら` …)
//! - と on a たら/なら request·volition card (ungrammatical main-clause type)
//! - Part 2: ×行くばいい / ×行きばいい / ×行くたらどう / ×行けばいいかった /
//!   ×行きますといい / ×行ったといい / ×行くても / ×高いでも / ×静かても /
//!   ×雨場合は / ×遅れるの場合は / ×これば / ×きれば
//!
//! Near-miss AlmostRight:
//! - Well-formed full-form cross-conditional swaps; bare blanks only when `jp_before+input` is well-formed
//! - ばいい / ばよかった on a core ば card (separate patterns — not Correct)
//! - んなら / のなら stylistic register variants (verb / い-adj hosts only — not noun/な-adj)
//! - Noun/な-adj 〜なのなら; past-host 〜だったのなら / 〜だったんなら (only when target is already past)
//! - …ましたら (polite past + たら) register on たら cards; bare ますたら / ×きますたら stay Incorrect
//! - Full …ますと on と cards → register; bare ますと stays Incorrect
//! - Part 2 contrasts: ばいい↔ばよかった; たらどう↔どうしたらいい; てもいい≠even-if;
//!   core と≠といい; たらいい on ばいい; たらよかった on ばよかった; full-form たら on 場合は
//!   (bare たら/だら on 場合は is Incorrect); 場合は↔場合に↔場合には particle nuance
//! - たらどう polite/casual/keigo register variants on tara-dou cards
//! - Register polite↔plain left to existing REGISTER_PAIRS machinery (といい / ばいい / よい…)
//!
//! Malformed conditionals (dict+たら, mid-mora, 安いければ, 帰りたら, …) are hard Incorrect —
//! never AlmostRight, never described as "grammatical".

use crate::nlp::{is_ichidan_verb_dict, is_na_adjective_dict};

/// Grammar slugs that own Unit 14 conditional near-miss / structural logic.
const UNIT14_SLUGS: &[&str] = &[
    "to-conditional",
    "tara-conditional",
    "ba-conditional",
    "nara-conditional",
    "contrast-conditionals",
    // Part 2
    "ba-ii",
    "tara-dou",
    "ba-yokatta",
    "to-ii",
    "te-mo-even-if",
    "baai-wa",
];

fn is_unit14_slug(slug: &str) -> bool {
    UNIT14_SLUGS.contains(&slug)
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

fn u_to_i(c: char) -> Option<char> {
    Some(match c {
        'う' => 'い',
        'く' => 'き',
        'ぐ' => 'ぎ',
        'す' => 'し',
        'つ' => 'ち',
        'ぬ' => 'に',
        'ぶ' => 'び',
        'む' => 'み',
        'る' => 'り',
        _ => return None,
    })
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309f}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c)
}

/// Prefix with no kana/kanji (emoji / punctuation).
fn is_decorative_prefix(pre: &str) -> bool {
    !pre.chars().any(|c| is_kana_char(c) || is_cjk_char(c))
}

/// Drop leading emoji / decorative marks so suffix fills still see the bare grammar form.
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

fn strip_question_tail(s: &str) -> &str {
    s.strip_suffix('か')
        .or_else(|| s.strip_suffix('？'))
        .or_else(|| s.strip_suffix('?'))
        .unwrap_or(s)
}

fn matches_exact_or_emoji_prefix(norm_in: &str, form: &str) -> bool {
    if norm_in == form {
        return true;
    }
    norm_in
        .strip_suffix(form)
        .is_some_and(|pre| !pre.is_empty() && is_decorative_prefix(pre))
}

// ---------------------------------------------------------------------------
// Target / answer shape helpers
// ---------------------------------------------------------------------------

fn is_bare_to(s: &str) -> bool {
    let s = strip_question_tail(s);
    s == "と" || matches_exact_or_emoji_prefix(s, "と")
}

fn is_bare_tara(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(s, "たら" | "だら") || matches_exact_or_emoji_prefix(s, "たら")
}

fn is_bare_nara(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(s, "なら" | "のなら" | "ならば")
        || matches_exact_or_emoji_prefix(s, "なら")
        || matches_exact_or_emoji_prefix(s, "のなら")
}

fn is_bare_ba_fill(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(
        s,
        "ば" | "えば"
            | "けば"
            | "げば"
            | "せば"
            | "ぜば"
            | "てば"
            | "でば"
            | "ねば"
            | "べば"
            | "めば"
            | "れば"
            | "ければ"
            | "なければ"
            | "よければ"
    )
}

/// Full or blank ば-conditional target (core form, not ばいい / ばよかった).
fn is_ba_conditional_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    if t.ends_with("ばいい")
        || t.ends_with("ばよい")
        || t.ends_with("ばよかった")
        || t.ends_with("ばよかったです")
        || t.ends_with("ばいいです")
    {
        return false;
    }
    if is_bare_ba_fill(t) {
        return true;
    }
    // Full forms: …れば / …けば / …なければ / …であれば / …ならば
    t.ends_with("ければ")
        || t.ends_with("なければ")
        || t.ends_with("であれば")
        || t.ends_with("ならば")
        || (t.ends_with('ば')
            && t.chars().count() >= 2
            && last_char(drop_last_char(t)).is_some_and(|c| {
                matches!(
                    c,
                    'え' | 'け'
                        | 'げ'
                        | 'せ'
                        | 'ぜ'
                        | 'て'
                        | 'で'
                        | 'ね'
                        | 'べ'
                        | 'め'
                        | 'れ'
                        | 'ら' // ならば already handled; あらば rare
                )
            }))
}

fn is_tara_conditional_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    if is_bare_tara(t) {
        return true;
    }
    t.ends_with("たら") || t.ends_with("だら")
}

fn is_nara_conditional_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    if is_bare_nara(t) {
        return true;
    }
    // Noun/clause + なら (not ならない obligation).
    if t.ends_with("ならない") || t.ends_with("なりません") {
        return false;
    }
    t.ends_with("なら") || t.ends_with("のなら") || t.ends_with("ならば")
}

fn is_to_conditional_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    if is_bare_to(t) {
        return true;
    }
    // Plain nonpast + と (avoid matching every …と particle indiscriminately:
    // require verb/adj-ish host ending before と, or N/な + だと).
    if let Some(host) = t.strip_suffix('と').filter(|h| !h.is_empty()) {
        if host.ends_with('だ') {
            return true;
        }
        return last_char(host).is_some_and(|c| {
            matches!(
                c,
                'う' | 'く'
                    | 'ぐ'
                    | 'す'
                    | 'つ'
                    | 'ぬ'
                    | 'ぶ'
                    | 'む'
                    | 'る'
                    | 'い' // い-adj
                    | 'ん' // ない
            )
        });
    }
    false
}

fn targets_want_ba(targets: &[String]) -> bool {
    targets.iter().any(|t| is_ba_conditional_target(t))
}
fn targets_want_tara(targets: &[String]) -> bool {
    targets.iter().any(|t| is_tara_conditional_target(t))
}
fn targets_want_nara(targets: &[String]) -> bool {
    targets.iter().any(|t| is_nara_conditional_target(t))
}
fn targets_want_to(targets: &[String]) -> bool {
    targets.iter().any(|t| is_to_conditional_target(t))
}

fn text_has_request_or_volition_cue(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    text.contains("てください")
        || text.contains("でください")
        || text.contains("ください")
        || text.contains("なさい")
        || text.contains("ませんか")
        || text.contains("ましょう")
        || text.contains("しよう")
        || text.contains("よう")
        || lower.contains("please")
}

fn hint_suggests_request_or_volition(hint: &str, jp_after: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("request")
        || h.contains("invitation")
        || h.contains("volition")
        || h.contains("if/when + request")
        || h.contains("(if/when + request)")
        || h.contains("once you arrive")
        || h.contains("after completion")
        || h.contains("after arrival")
        || text_has_request_or_volition_cue(hint)
        || text_has_request_or_volition_cue(jp_after)
}

fn hint_suggests_automatic_to(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("automatic")
        || h.contains("habitual")
        || h.contains("directions")
        || h.contains("seasonal")
        || h.contains("general truth")
        || h.contains("machine")
        || h.contains("button")
        || h.contains("whenever")
}

// ---------------------------------------------------------------------------
// Formation: generate bad variants from a correct target
// ---------------------------------------------------------------------------

fn bad_blank_ba_fills(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    let mut out = Vec::new();
    match t {
        "れば" => {
            out.extend(
                ["るば", "ますば", "するば", "しますば", "ればった"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
        }
        "ければ" => {
            out.extend(
                ["いば", "くば", "いければ", "なれば", "ければった"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
        }
        "なければ" => {
            out.extend(
                ["なれば", "ないば", "なくば"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
        }
        "よければ" => {
            out.extend(
                ["いければ", "いいば", "よくば", "いいければ"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
        }
        "えば" | "けば" | "げば" | "せば" | "てば" | "べば" | "めば" => {
            // Godan e-row blank: dict leftover uses u-row + ば.
            if let Some(e) = last_char(t.strip_suffix('ば').unwrap_or(""))
                && let Some(u) = e_to_u(e)
            {
                out.push(format!("{u}ば"));
            }
            out.push("ますば".into());
        }
        _ => {}
    }
    out
}

fn bad_blank_tara_fills(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    if !matches!(t, "たら" | "だら") {
        return Vec::new();
    }
    [
        "ますたら",
        "るたら",
        "くたら",
        "いだったら",
        "いだら",
        "だたら",
        "開けるたら", // common full slip typed into the blank on ichidan cards
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

fn bad_blank_nara_fills(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    match t {
        "なら" | "ならば" => ["だなら", "ば", "だば"]
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        "のなら" => ["のだなら", "だなら"]
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        _ => Vec::new(),
    }
}

fn bad_blank_to_fills(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    if t != "と" {
        return Vec::new();
    }
    // Bare blank fills only — full …ますと is register AlmostRight, not structural.
    ["ますと", "ですと"]
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// Well-formedness / malformation (gates AlmostRight + structural Incorrect)
// ---------------------------------------------------------------------------

fn plain_jp_before(jp_before: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(jp_before))
}

fn is_bare_conditional_fill(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(
        s,
        "と" | "たら"
            | "だら"
            | "なら"
            | "のなら"
            | "んなら"
            | "ば"
            | "れば"
            | "ければ"
            | "なければ"
            | "ったら"
            | "かったら"
            | "いと"
            | "いなら"
            | "いのなら"
            | "ますと"
            | "ですと"
    ) || is_bare_ba_fill(s)
        || is_bare_tara(s)
        || is_bare_nara(s)
        || is_bare_to(s)
}

/// Build the surface form the learner effectively produced.
/// Bare blank fills concatenate `jp_before + input`; full-form answers use input alone.
fn built_conditional_form(norm_in: &str, jp_before: &str) -> String {
    let s = strip_question_tail(norm_in);
    let before = plain_jp_before(jp_before);
    if !before.is_empty() && is_bare_conditional_fill(s) {
        format!("{before}{s}")
    } else {
        s.to_string()
    }
}

fn looks_like_dict_verb_host(host: &str) -> bool {
    last_char(host).is_some_and(|c| {
        matches!(
            c,
            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
        )
    })
}

/// Masu-stem i-row + たら (×帰りたら / ×行きたら / ×聞きたら), excluding valid past
/// fragments し (…したら) and い (…いたら from く-verbs).
fn looks_like_masu_stem_tara_host(host: &str) -> bool {
    matches!(
        last_char(host),
        Some('き' | 'ぎ' | 'ち' | 'に' | 'び' | 'み' | 'り')
    )
}

fn mid_mora_incomplete_host(host: &str) -> bool {
    // Leftover ば-stem mora: 時間があ+たら / 練習す+たら / 練習す+ったら / あ+なら.
    matches!(last_char(host), Some('あ' | 'す'))
}

/// True when `built` is a malformed conditional surface (never AlmostRight / never "grammatical").
fn is_malformed_conditional(built: &str) -> bool {
    let s = strip_question_tail(built);
    if s.is_empty() {
        return false;
    }

    // い-adj + ければ without dropping い: ×安いければ / ×いければ (よければ stem is よ).
    if let Some(stem) = s.strip_suffix("ければ")
        && stem.ends_with('い')
        && !stem.ends_with("ない")
    {
        return true;
    }

    // …ったら assembled onto an incomplete host (練習すったら / あ+ったら → 時間があったら from あ).
    if let Some(host) = s.strip_suffix("ったら")
        && (mid_mora_incomplete_host(host) || looks_like_dict_verb_host(host))
    {
        return true;
    }

    // Mid-mora + なら: ×あなら (not noun/verb なら).
    if let Some(host) = s
        .strip_suffix("んなら")
        .or_else(|| s.strip_suffix("のなら"))
        .or_else(|| s.strip_suffix("なら"))
        && mid_mora_incomplete_host(host)
    {
        return true;
    }

    // Dict-form / masu-stem / mid-mora + たら.
    if let Some(host) = s.strip_suffix("たら").filter(|h| !h.is_empty())
        && (looks_like_dict_verb_host(host)
            || looks_like_masu_stem_tara_host(host)
            || mid_mora_incomplete_host(host))
    {
        return true;
    }

    // Dict / masu-stem / mid-mora + たらいい / たらよかった / たらどう (part-2 advice tails).
    for suffix in [
        "たらいいですか",
        "たらいいです",
        "たらいい",
        "たらよかったです",
        "たらよかった",
        "たらどうでしょうか",
        "たらどうでしょう",
        "たらどうですか",
        "たらどうです",
        "たらどう",
        "だらよかったです",
        "だらよかった",
        "だらどうでしょうか",
        "だらどうでしょう",
        "だらどうですか",
        "だらどうです",
        "だらどう",
    ] {
        if let Some(host) = s.strip_suffix(suffix).filter(|h| !h.is_empty())
            && (looks_like_dict_verb_host(host)
                || looks_like_masu_stem_tara_host(host)
                || mid_mora_incomplete_host(host))
        {
            return true;
        }
    }
    false
}

/// た/だ-form host for たら* suffix fills (…っ / …ん / …い / …し).
/// Ichidan blanks (食べ+たら) are accepted as full-form answers, not via this stem check —
/// e-row stems like 行け also form ichidan 行ける and must not count as たら hosts.
fn looks_like_tara_compatible_host(host: &str) -> bool {
    matches!(
        last_char(strip_question_tail(host)),
        Some('っ' | 'ん' | 'い' | 'し')
    )
}

/// E-row host for ば* suffix fills (聞け+ばいい, 行け+ばよかった).
fn looks_like_ba_e_row_host(host: &str) -> bool {
    matches!(
        last_char(strip_question_tail(host)),
        Some('え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'べ' | 'め' | 'れ')
    )
}

/// て/で host for ても/でも suffix fills (blank before て is the same onbin/ichidan stem as たら).
fn looks_like_te_de_host(host: &str) -> bool {
    let h = strip_question_tail(host);
    h.ends_with('て') || h.ends_with('で') || looks_like_tara_compatible_host(h)
}

/// Bare / short part-2 suffix fills that borrow their verb host from `jp_before`.
fn is_part2_suffix_fill(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(
        s,
        "ばいい"
            | "ばいいです"
            | "ばよい"
            | "ばよいです"
            | "ればいい"
            | "ればいいです"
            | "ればよい"
            | "ればよいです"
            | "ばよかった"
            | "ばよかったです"
            | "ればよかった"
            | "ればよかったです"
            | "たらいい"
            | "たらいいです"
            | "たらいいですか"
            | "たらよい"
            | "たらよいです"
            | "たらよいですか"
            | "たらよかった"
            | "たらよかったです"
            | "たらどう"
            | "たらどうです"
            | "だらどう"
            | "だらどうです"
            | "てもいい"
            | "てもいいです"
            | "でもいい"
            | "でもいいです"
    )
}

fn part2_suffix_stem_kind(s: &str) -> Option<&'static str> {
    let s = strip_question_tail(s);
    if looks_like_tara_ii_advice(s)
        || looks_like_dou_shitara_ii(s)
        || looks_like_tara_yokatta(s)
        || s.contains("たらどう")
        || s.contains("だらどう")
        || matches!(
            s,
            "たらどう"
                | "たらどうです"
                | "だらどう"
                | "だらどうです"
                | "たらよかった"
                | "たらよかったです"
                | "たらいい"
                | "たらいいです"
                | "たらいいですか"
        )
    {
        return Some("tara");
    }
    if strip_ba_ii_tail(s).is_some()
        || strip_ba_yokatta_tail(s).is_some()
        || matches!(
            s,
            "ばいい"
                | "ばいいです"
                | "ばよい"
                | "ばよかった"
                | "ばよかったです"
                | "ればいい"
                | "ればよかった"
        )
    {
        return Some("ba");
    }
    if looks_like_permission_temo_ii(s) {
        return Some("temo");
    }
    None
}

/// Cross-form part-2 near-misses: full-form answers must not be malformed; suffix fills
/// need a compatible `jp_before` stem and a non-malformed `jp_before+input` surface.
///
/// Leading っ/ん on a tara-family fill (×ったらいい / ×ったらよかった) is stripped before
/// the stem check so 練習す+ったらいい cannot slip through as a full-form synonym.
fn part2_contrast_stem_ok(s: &str, jp_before: &str) -> bool {
    let s = strip_decorative_prefix(strip_question_tail(s));
    let s_stem = s
        .strip_prefix('っ')
        .or_else(|| s.strip_prefix('ん'))
        .unwrap_or(s);
    let Some(kind) = part2_suffix_stem_kind(s_stem) else {
        return true;
    };
    if is_malformed_conditional(s) || is_malformed_conditional(s_stem) {
        return false;
    }
    if is_part2_suffix_fill(s_stem) || is_part2_suffix_fill(s) {
        let before = plain_jp_before(jp_before);
        if before.is_empty() {
            return false;
        }
        let built = format!("{before}{s}");
        let built_stem = format!("{before}{s_stem}");
        if is_malformed_conditional(&built) || is_malformed_conditional(&built_stem) {
            return false;
        }
        return match kind {
            "tara" => looks_like_tara_compatible_host(&before),
            "ba" => looks_like_ba_e_row_host(&before),
            "temo" => {
                // ん takes で not て: 読ん+てもいい is malformed (読んでもいい).
                if s_stem.starts_with('で') || s.starts_with('で') {
                    before.ends_with('ん') || before.ends_with('で')
                } else if before.ends_with('ん') {
                    false
                } else {
                    looks_like_te_de_host(&before)
                }
            }
            _ => true,
        };
    }
    // Full-form (host already in the input): well-formed surface only.
    true
}

/// Bare ば-card swaps (ったら / かったら / いと / いなら) require a well-formed host+fill.
fn bare_ba_swap_well_formed(jp_before: &str, fill: &str) -> bool {
    let before = plain_jp_before(jp_before);
    if before.is_empty() {
        return false;
    }
    let built = format!("{before}{fill}");
    if is_malformed_conditional(&built) {
        return false;
    }
    match fill {
        // ったら needs the っ already on the host (会っ+ったら), not borrowed from the fill
        // (あ+ったら → あったら looks right but is the wrong segmentation on a ば card).
        "ったら" => before.ends_with('っ'),
        "かったら" => !before.ends_with('い'),
        "いと" | "いなら" | "いのなら" => !before.ends_with('い'),
        _ => true,
    }
}

/// Plain-past verbal / い-adj hosts (行った, 食べた, 読んだ, 安かった, 行かなかった).
/// Noun/な-adj past (学生だった) is excluded — that is not this register route.
fn looks_like_plain_past_verbal_host(host: &str) -> bool {
    let h = strip_question_tail(host);
    if h.is_empty() || h.ends_with("だった") || h.ends_with("でした") {
        return false;
    }
    // い-adj past / negative past.
    if h.ends_with("かった") || h.ends_with("なかった") {
        return true;
    }
    // Verb plain past: …た / …だ (んだ・いだ…), not bare だ.
    if h.ends_with('た') {
        return true;
    }
    h.ends_with('だ') && h != "だ"
}

/// Verb dictionary / plain clause / plain-past / い-adj hosts may take のなら・んなら.
/// Noun and な-adj hosts (寿司, 学生, 静か, きれい, 嫌い, 有名→ゆうめい, …) must not —
/// use なのなら (or past だったのなら) instead.
fn host_allows_nara_no_register(host: &str) -> bool {
    let h = strip_question_tail(host);
    if h.is_empty() {
        return false;
    }
    // な-adj lookalikes ending in い (きれい / きらい / ゆうめい) are not い-adj hosts.
    if is_na_adjective_dict(h) {
        return false;
    }
    if looks_like_dict_verb_host(h) || looks_like_plain_past_verbal_host(h) {
        return true;
    }
    // Plain negative / たい clauses behave like verbal hosts for のなら.
    if h.ends_with("ない") || h.ends_with("たい") {
        return true;
    }
    // い-adjective nonpast (excluding verb ない already handled).
    h.ends_with('い')
}

/// Noun / な-adj + んなら / のなら (without な) — ungrammatical; must not fall through to typo.
fn is_disallowed_noun_nara_form(norm_in: &str, targets: &[String], jp_before: &str) -> bool {
    let s = strip_question_tail(norm_in);
    for t in targets {
        let tt = strip_question_tail(t);
        let Some(th) = tt
            .strip_suffix("のなら")
            .or_else(|| {
                tt.strip_suffix("なら")
                    .filter(|h| !h.ends_with('の') && !h.ends_with('ん'))
            })
            .map(|h| {
                if h.is_empty() {
                    plain_jp_before(jp_before)
                } else {
                    h.to_string()
                }
            })
            .filter(|h| !h.is_empty())
        else {
            continue;
        };
        if host_allows_nara_no_register(&th) {
            continue;
        }
        // Grammatical noun/な-adj form is 〜なのなら — not blocked here.
        let nano = format!("{th}なのなら");
        if matches_exact_or_emoji_prefix(s, &nano) {
            continue;
        }
        // Past-host register: …だったのなら / …だったんなら (handled as AlmostRight, not Incorrect).
        if th.ends_with("だった") {
            let datta_nonara = format!("{th}のなら");
            let datta_nnara = format!("{th}んなら");
            if matches_exact_or_emoji_prefix(s, &datta_nonara)
                || matches_exact_or_emoji_prefix(s, &datta_nnara)
            {
                continue;
            }
        }
        let nnara = format!("{th}んなら");
        let nonara = format!("{th}のなら");
        if matches_exact_or_emoji_prefix(s, &nnara) || matches_exact_or_emoji_prefix(s, &nonara) {
            return true;
        }
    }
    // Bare のなら / んなら on a noun-host blank card.
    if matches!(s, "のなら" | "んなら")
        || matches_exact_or_emoji_prefix(s, "のなら")
        || matches_exact_or_emoji_prefix(s, "んなら")
    {
        let host = plain_jp_before(jp_before);
        if !host.is_empty() && !host_allows_nara_no_register(&host) {
            return true;
        }
    }
    false
}

fn nara_register_host<'a>(target: &'a str, jp_before: &'a str) -> String {
    let tt = strip_question_tail(target);
    if let Some(h) = tt
        .strip_suffix("んなら")
        .or_else(|| tt.strip_suffix("のなら"))
        .or_else(|| tt.strip_suffix("なら"))
        .filter(|h| !h.is_empty())
    {
        return h.to_string();
    }
    plain_jp_before(jp_before)
}

/// Parse godan/ichidan/する/くる ば-form → dictionary-ish host for bad variants.
fn bad_full_ba_variants(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    let mut out = Vec::new();
    if !t.ends_with('ば') || is_bare_ba_fill(t) {
        return out;
    }
    // ばいい / ばよかった are not formation targets here.
    if t.ends_with("ばいい") || t.ends_with("ばよかった") || t.ends_with("ばよい") {
        return out;
    }

    // い-adj: 安ければ / よければ / わからなければ
    if let Some(stem) = t.strip_suffix("ければ") {
        if stem == "よ" {
            out.extend(
                ["いければ", "いいば", "よくば", "いいければ"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
            return out;
        }
        if let Some(nai_stem) = stem.strip_suffix('な') {
            // わからなければ
            out.push(format!("{nai_stem}なれば"));
            out.push(format!("{nai_stem}ないば"));
            out.push(format!("{nai_stem}なくば"));
            return out;
        }
        // 安ければ → ×安いば / ×安くば / ×安いければ
        out.push(format!("{stem}いば"));
        out.push(format!("{stem}くば"));
        out.push(format!("{stem}いければ"));
        return out;
    }

    // Noun/な-adj: 学生であれば / 静かならば
    if let Some(stem) = t.strip_suffix("であれば") {
        out.push(format!("{stem}だば"));
        out.push(format!("{stem}ば"));
        out.push(format!("{stem}ければ")); // ×静かければ style
        out.push(format!("{stem}だなら"));
        return out;
    }
    if let Some(stem) = t.strip_suffix("ならば") {
        out.push(format!("{stem}ければ"));
        out.push(format!("{stem}だなら"));
        out.push(format!("{stem}ば"));
        out.push(format!("{stem}だば"));
        return out;
    }

    // Verb ば: …eば
    let Some(stem_e) = t.strip_suffix('ば').filter(|s| !s.is_empty()) else {
        return out;
    };
    let Some(e) = last_char(stem_e) else {
        return out;
    };
    let prefix = drop_last_char(stem_e);

    // する / くる
    if stem_e == "すれ" || stem_e.ends_with("すれ") {
        let pre = stem_e.strip_suffix("すれ").unwrap_or("");
        out.push(format!("{pre}するば"));
        out.push(format!("{pre}しますば"));
        out.push(format!("{pre}すればった"));
        out.push(format!("{t}った")); // すればった
        return out;
    }
    if stem_e == "くれ" || stem_e == "来れ" {
        out.push("くるば".into());
        // ×きれば / ×これば are wrong 来る stems before れば (correct: くれば).
        out.push("きれば".into());
        out.push("これば".into());
        out.push("来ば".into());
        out.push("きますば".into());
        out.push("来ますば".into());
        out.push(format!("{t}った"));
        return out;
    }

    if let Some(u) = e_to_u(e) {
        let dict = format!("{prefix}{u}");
        // Dictionary + ば
        out.push(format!("{dict}ば"));
        // ます + ば
        if let Some(i) = u_to_i(u) {
            out.push(format!("{prefix}{i}ますば"));
            out.push(format!("{prefix}{i}ば")); // masu-stem + ば
        }
        out.push(format!("{t}った")); // ×食べればった / ×書けばった
        // Ichidan: 食べれば → also ×食べるば already via dict; ensure 食べますば
        if e == 'れ'
            && (is_ichidan_verb_dict(&dict)
                || prefix.chars().next_back().is_some_and(|c| {
                    matches!(
                        c,
                        'え' | 'け'
                            | 'げ'
                            | 'せ'
                            | 'ぜ'
                            | 'て'
                            | 'で'
                            | 'ね'
                            | 'べ'
                            | 'め'
                            | 'れ'
                            | 'い'
                            | 'き'
                            | 'ぎ'
                            | 'じ'
                            | 'ち'
                            | 'び'
                            | 'み'
                            | 'り'
                    )
                }))
        {
            out.push(format!("{prefix}ますば"));
        }
    }
    out
}

/// Dictionary-form candidates derived from a plain past (た-form) host.
/// っ→う/つ/る, ん→む/ぶ/ぬ, い→く, いだ→ぐ, し→す, 来た→くる; else ichidan …る.
fn dict_forms_from_ta(past: &str) -> Vec<String> {
    if past == "来た" || past == "きた" {
        return vec!["くる".into(), "来る".into()];
    }
    if past == "した" {
        return vec!["する".into()];
    }
    if let Some(stem) = past.strip_suffix("した") {
        return vec![format!("{stem}す")];
    }
    if let Some(stem) = past.strip_suffix("いだ") {
        return vec![format!("{stem}ぐ")];
    }
    if let Some(stem) = past.strip_suffix("んだ") {
        return vec![
            format!("{stem}む"),
            format!("{stem}ぶ"),
            format!("{stem}ぬ"),
        ];
    }
    if let Some(stem) = past.strip_suffix("った") {
        return vec![
            format!("{stem}う"),
            format!("{stem}つ"),
            format!("{stem}る"),
        ];
    }
    if let Some(stem) = past.strip_suffix("いた") {
        return vec![format!("{stem}く")];
    }
    if let Some(stem) = past.strip_suffix('た').filter(|s| !s.is_empty()) {
        return vec![format!("{stem}る")];
    }
    Vec::new()
}

fn bad_full_tara_variants(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    let mut out = Vec::new();
    if is_bare_tara(t) || !(t.ends_with("たら") || t.ends_with("だら")) {
        return out;
    }

    if let Some(stem) = t.strip_suffix("かったら") {
        out.push(format!("{stem}いだったら"));
        out.push(format!("{stem}くたら"));
        out.push(format!("{stem}いだら"));
        out.push(format!("{stem}いたら"));
        out.push(format!("{stem}いったら"));
        return out;
    }

    if let Some(stem) = t.strip_suffix("だったら") {
        out.push(format!("{stem}だたら"));
        out.push(format!("{stem}たら"));
        out.push(format!("{stem}だとたら"));
        return out;
    }

    if let Some(stem) = t.strip_suffix("なかったら") {
        out.push(format!("{stem}ないたら"));
        out.push(format!("{stem}なくたら"));
        out.push(format!("{stem}ますなかったら"));
        return out;
    }

    if let Some(past) = t.strip_suffix('ら') {
        for dict in dict_forms_from_ta(past) {
            out.push(format!("{dict}たら"));
            // Masu-stem + たら (×帰りたら / ×話ししたら is wrong — 話す→話し is past; godan i-row):
            if let Some(u) = last_char(&dict)
                && let Some(i) = u_to_i(u)
            {
                let prefix = drop_last_char(&dict);
                out.push(format!("{prefix}{i}たら"));
            }
        }
        if past == "来た" || past == "きた" {
            out.push("くたら".into());
            out.push("こたら".into());
            out.push("きますたら".into());
            out.push("来ますたら".into());
        }
        if let Some(stem) = past.strip_suffix('た') {
            out.push(format!("{stem}ますたら"));
            if stem.ends_with('い') {
                let pre = drop_last_char(stem);
                out.push(format!("{pre}きますたら"));
                out.push(format!("{pre}くたら"));
                // ×書きたら (masu) vs 書いたら (correct) — pre+きたら
                out.push(format!("{pre}きたら"));
            }
            // 帰った → stem 帰っ; masu from dict already covers 帰りたら.
        } else if let Some(stem) = past.strip_suffix('だ') {
            out.push(format!("{stem}ますだら"));
        }
    }
    out
}

fn bad_full_nara_variants(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    let mut out = Vec::new();
    if is_bare_nara(t) {
        return out;
    }
    if let Some(stem) = t.strip_suffix("のなら") {
        out.push(format!("{stem}のだなら"));
        out.push(format!("{stem}だなら"));
        return out;
    }
    if let Some(stem) = t.strip_suffix("なら") {
        if stem.is_empty() || stem.ends_with('な') {
            return out;
        }
        // ×学生だなら / ×寿司だなら; ×静かければ for な-adj topics
        out.push(format!("{stem}だなら"));
        out.push(format!("{stem}ば"));
        out.push(format!("{stem}だば"));
        out.push(format!("{stem}ければ"));
        out.push(format!("{stem}であればば"));
        return out;
    }
    out
}

fn all_bad_variants_for_target(target: &str) -> Vec<String> {
    let mut out = Vec::new();
    out.extend(bad_blank_ba_fills(target));
    out.extend(bad_blank_tara_fills(target));
    out.extend(bad_blank_nara_fills(target));
    out.extend(bad_blank_to_fills(target));
    out.extend(bad_full_ba_variants(target));
    out.extend(bad_full_tara_variants(target));
    out.extend(bad_full_nara_variants(target));
    out
}

fn is_listed_formation_error(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    if targets.iter().any(|t| strip_question_tail(t) == s) {
        return false;
    }
    for t in targets {
        for bad in all_bad_variants_for_target(t) {
            if matches_exact_or_emoji_prefix(s, &bad) {
                return true;
            }
        }
    }
    false
}

/// Extra host-checked transforms that are awkward to generate from stem math alone.
fn is_extra_formation_pair(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    // Classic textbook slips — only when a matching correct target is present.
    const PAIRS: &[(&str, &str)] = &[
        ("書くば", "書けば"),
        ("かくば", "かけば"),
        ("食べればった", "食べれば"),
        ("たべればった", "たべれば"),
        ("安いだったら", "安かったら"),
        ("やすいだったら", "やすかったら"),
        ("安くたら", "安かったら"),
        ("やすくたら", "やすかったら"),
        ("練習するば", "練習すれば"),
        ("れんしゅうするば", "れんしゅうすれば"),
        ("練習するば", "すれば"),
        ("練習しますば", "練習すれば"),
        ("練習しますば", "すれば"),
        ("しますば", "すれば"),
        ("するば", "すれば"),
        ("学生だなら", "学生なら"),
        ("がくせいだなら", "がくせいなら"),
        ("静かければ", "静かなら"),
        ("しずかければ", "しずかなら"),
        ("静かければ", "静かであれば"),
        ("しずかければ", "しずかであれば"),
        ("静かければ", "静かならば"),
        ("着きますたら", "着いたら"),
        ("つきますたら", "ついたら"),
        ("開けるたら", "開けたら"),
        ("あけるたら", "あけたら"),
        ("安いば", "安ければ"),
        ("やすいば", "やすければ"),
        ("安くば", "安ければ"),
        ("やすくば", "やすければ"),
        ("いければ", "よければ"),
        ("安いければ", "安ければ"),
        ("やすいければ", "やすければ"),
        ("帰りたら", "帰ったら"),
        ("かえりたら", "かえったら"),
        ("行きたら", "行ったら"),
        ("いきたら", "いったら"),
        ("きれば", "くれば"),
        ("きれば", "来れば"),
        ("これば", "くれば"),
        ("これば", "来れば"),
        ("行きっても", "行っても"),
        ("いきっても", "いっても"),
        ("高いても", "高くても"),
        ("たかいても", "たかくても"),
        ("しっても", "しても"),
        ("こても", "来ても"),
        ("こても", "きても"),
        ("行きったらどうですか", "行ったらどうですか"),
        ("いきったらどうですか", "いったらどうですか"),
        ("行きったらどうです", "行ったらどうです"),
        ("行っったら", "行ったら"),
        ("いっったら", "いったら"),
        ("飲んんだら", "飲んだら"),
        ("のんんだら", "のんだら"),
        // Part 2 formation slips (行くばいい / 行くたらどう / 雨場合は / …) live in
        // is_part2_formation_error — keep only これば/きれば host pairs here.
    ];
    for &(wrong, correct) in PAIRS {
        let c = super::normalize_jp(correct);
        let w = super::normalize_jp(wrong);
        if targets
            .iter()
            .any(|t| t == &c || strip_question_tail(t) == correct)
            && matches_exact_or_emoji_prefix(s, &w)
        {
            return true;
        }
    }
    // Dictionary+ば against a godan/ichidan ば target with same prefix host.
    for t in targets {
        let tt = strip_question_tail(t);
        if let Some(stem_e) = tt
            .strip_suffix('ば')
            .filter(|st| !st.is_empty() && !is_bare_ba_fill(tt))
            && let Some(e) = last_char(stem_e)
            && let Some(u) = e_to_u(e)
        {
            let prefix = drop_last_char(stem_e);
            let dict_ba = format!("{prefix}{u}ば");
            if matches_exact_or_emoji_prefix(s, &dict_ba) {
                return true;
            }
            if let Some(i) = u_to_i(u) {
                let masu_ba = format!("{prefix}{i}ますば");
                if matches_exact_or_emoji_prefix(s, &masu_ba) {
                    return true;
                }
            }
        }
        // Dictionary + たら against …たら target (×開けるたら / ×帰るたら / ×話すたら).
        if let Some(past) = tt.strip_suffix('ら')
            && (past.ends_with('た') || past.ends_with('だ'))
        {
            for dict in dict_forms_from_ta(past) {
                let dict_tara = format!("{dict}たら");
                if matches_exact_or_emoji_prefix(s, &dict_tara) {
                    return true;
                }
                if let Some(u) = last_char(&dict)
                    && let Some(i) = u_to_i(u)
                {
                    let prefix = drop_last_char(&dict);
                    let masu_stem_tara = format!("{prefix}{i}たら");
                    if matches_exact_or_emoji_prefix(s, &masu_stem_tara) {
                        return true;
                    }
                }
            }
            if past == "来た" || past == "きた" {
                for bad in ["くたら", "こたら", "きますたら", "来ますたら"] {
                    if matches_exact_or_emoji_prefix(s, bad) {
                        return true;
                    }
                }
            }
            if let Some(stem) = past.strip_suffix('た')
                && stem.ends_with('い')
            {
                let pre = drop_last_char(stem);
                let masu_tara = format!("{pre}きますたら");
                if matches_exact_or_emoji_prefix(s, &masu_tara) {
                    return true;
                }
                let dict_ku = format!("{pre}くたら");
                if matches_exact_or_emoji_prefix(s, &dict_ku) {
                    return true;
                }
                let ki_tara = format!("{pre}きたら");
                if matches_exact_or_emoji_prefix(s, &ki_tara) {
                    return true;
                }
            }
        }
    }
    false
}

fn looks_like_to_plus_request_clause(s: &str) -> bool {
    // Ungrammatical: conditional と followed by request / volition / invitation.
    let has_to = s.contains('と');
    if !has_to {
        return false;
    }
    // Avoid false positives on という / と思う / として / ところ.
    if s.contains("という")
        || s.contains("と思う")
        || s.contains("とおも")
        || s.contains("として")
        || s.contains("ところ")
    {
        return false;
    }
    const REQUEST_TAILS: &[&str] = &[
        "てください",
        "でください",
        "ないでください",
        "ください",
        "ませんか",
        "ましょう",
        "ましょうか",
        "てくれ",
        "てくれますか",
        "てほしい",
        "たいです",
        "たい",
        "しよう",
        "しましょう",
    ];
    REQUEST_TAILS.iter().any(|tail| s.contains(tail))
}

fn is_to_on_request_card(norm_in: &str, targets: &[String], hint: &str, jp_after: &str) -> bool {
    let s = strip_question_tail(norm_in);
    let requestish = hint_suggests_request_or_volition(hint, jp_after);
    let tara_or_nara = targets_want_tara(targets) || targets_want_nara(targets);
    if !tara_or_nara {
        return false;
    }

    if requestish && is_bare_to(s) {
        return true;
    }

    if looks_like_to_plus_request_clause(s)
        && (requestish
            || targets.iter().any(|t| {
                let tt = strip_question_tail(t);
                is_bare_tara(tt)
                    || is_bare_nara(tt)
                    || tt.ends_with("たら")
                    || tt.ends_with("だら")
                    || tt.ends_with("なら")
            }))
    {
        if is_tara_conditional_target(s) || is_nara_conditional_target(s) {
            return false;
        }
        if s.contains("たら") || s.contains("だら") || s.contains("なら") {
            return false;
        }
        return true;
    }
    false
}

/// Unit 14 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit14_structural_error(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit14_slug(grammar_slug) {
        return false;
    }
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    if is_to_on_request_card(norm_in, targets, hint, jp_after) {
        return true;
    }
    if is_listed_formation_error(norm_in, targets) {
        return true;
    }
    if is_extra_formation_pair(norm_in, targets) {
        return true;
    }
    if is_part2_formation_error(norm_in, targets, jp_before) {
        return true;
    }
    // Malformed conditional surfaces (dict+たら, mid-mora, 安いければ, 帰りたら, …).
    // Checked on both the typed string and jp_before+bare-fill so they cannot fall through to typo.
    let built = built_conditional_form(norm_in, jp_before);
    // ×学生んなら / ×寿司のなら (noun/な-adj without な) — hard Incorrect, not typo.
    is_malformed_conditional(strip_question_tail(norm_in))
        || is_malformed_conditional(&built)
        || is_disallowed_noun_nara_form(norm_in, targets, jp_before)
}

// ---------------------------------------------------------------------------
// Near-miss AlmostRight
// ---------------------------------------------------------------------------

fn strip_ba_ii(s: &str) -> Option<&str> {
    let s = strip_question_tail(s);
    s.strip_suffix("ばいいです")
        .or_else(|| s.strip_suffix("ばいい"))
        .or_else(|| s.strip_suffix("ばよい"))
}

fn strip_ba_yokatta(s: &str) -> Option<&str> {
    let s = strip_question_tail(s);
    s.strip_suffix("ばよかったです")
        .or_else(|| s.strip_suffix("ばよかった"))
}

fn try_ba_extended_pattern_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets_want_ba(targets) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    let is_ext = strip_ba_ii(s).is_some()
        || strip_ba_yokatta(s).is_some()
        || matches!(
            s,
            "ばいい" | "ばよい" | "ばいいです" | "ばよかった" | "ばよかったです"
        );
    if !is_ext {
        return None;
    }
    Some((
        "Almost! ばいい and ばよかった are separate patterns — this card wants the core ば conditional."
            .into(),
        "synonym",
    ))
}

fn conditional_kind(s: &str) -> Option<&'static str> {
    let s = strip_question_tail(s);
    if is_bare_to(s) || is_to_conditional_target(s) {
        return Some("to");
    }
    if is_bare_tara(s) || is_tara_conditional_target(s) {
        return Some("tara");
    }
    if is_bare_nara(s) || is_nara_conditional_target(s) {
        return Some("nara");
    }
    if is_bare_ba_fill(s) || is_ba_conditional_target(s) {
        return Some("ba");
    }
    None
}

fn short_or_full_swap_hint(
    user_kind: &str,
    target_kind: &str,
    hint: &str,
    jp_after: &str,
) -> Option<(String, &'static str)> {
    // Hints never claim a malformed form is "grammatical".
    let requestish = hint_suggests_request_or_volition(hint, jp_after);
    match (target_kind, user_kind) {
        ("to", "tara") => Some((
            if hint_suggests_automatic_to(hint) {
                "Almost! This sentence wants the automatic / directions と.".into()
            } else {
                "Almost! たら can work as if/when, but this sentence wants automatic/habitual と."
                    .into()
            },
            "synonym",
        )),
        ("to", "ba") => Some((
            "Almost! ば is a fine hypothetical, but automatic or habitual results usually take と."
                .into(),
            "synonym",
        )),
        ("to", "nara") => Some((
            "Almost! なら picks up a plan or topic; automatic results usually take と.".into(),
            "synonym",
        )),
        ("ba", "tara") => Some((
            "Almost! たら also works as if/when, but this card practices the core ば conditional."
                .into(),
            "synonym",
        )),
        ("ba", "to") => Some((
            "Almost! と marks an automatic result; this card practices hypothetical ば.".into(),
            "synonym",
        )),
        ("ba", "nara") => Some((
            "Almost! なら picks up a contextual topic; this card practices ば.".into(),
            "synonym",
        )),
        ("tara", "ba") => {
            if requestish {
                Some((
                    "Almost! Before a request or invitation, たら is the natural choice.".into(),
                    "synonym",
                ))
            } else {
                Some((
                    "Almost! ば can mark a condition, but this card practices たら.".into(),
                    "synonym",
                ))
            }
        }
        ("tara", "to") => {
            if requestish {
                None
            } else {
                Some((
                    "Almost! と can mark discovery or habit, but this card practices たら.".into(),
                    "synonym",
                ))
            }
        }
        ("tara", "nara") => Some((
            "Almost! なら picks up a plan/topic; this card practices completion-focused たら."
                .into(),
            "synonym",
        )),
        ("nara", "tara") => Some((
            "Almost! たら focuses on after/when; なら picks up the plan or topic itself.".into(),
            "synonym",
        )),
        ("nara", "to") => {
            if requestish {
                None
            } else {
                Some((
                    "Almost! と marks automatic results; this card practices contextual なら."
                        .into(),
                    "synonym",
                ))
            }
        }
        ("nara", "ba") => Some((
            "Almost! ば sets a general condition; なら picks up the listener's plan or topic."
                .into(),
            "synonym",
        )),
        _ => None,
    }
}

/// Same-host cross-conditional: 春になったら… on a 春になると… card, etc.
fn same_host_conditional_swap(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);
    let built = built_conditional_form(s, jp_before);
    // Malformed surfaces never qualify as grammatical cross-conditional swaps.
    if is_malformed_conditional(s) || is_malformed_conditional(&built) {
        return None;
    }
    for t in targets {
        let tt = strip_question_tail(t);
        let Some(tk) = conditional_kind(tt) else {
            continue;
        };
        let Some(uk) = conditional_kind(s) else {
            continue;
        };
        if tk == uk {
            continue;
        }

        let strip_cond = |x: &str, kind: &str| -> Option<String> {
            match kind {
                "to" => x.strip_suffix('と').map(|h| h.to_string()),
                "tara" => x
                    .strip_suffix("たら")
                    .or_else(|| x.strip_suffix("だら"))
                    .map(|h| h.to_string()),
                "nara" => x
                    .strip_suffix("んなら")
                    .or_else(|| x.strip_suffix("のなら"))
                    .or_else(|| x.strip_suffix("なら"))
                    .map(|h| h.to_string()),
                "ba" => {
                    if let Some(h) = x.strip_suffix("ければ") {
                        return Some(format!("{h}い"));
                    }
                    if let Some(h) = x.strip_suffix("なければ") {
                        return Some(format!("{h}ない"));
                    }
                    if let Some(h) = x.strip_suffix("であれば") {
                        return Some(h.to_string());
                    }
                    if let Some(h) = x.strip_suffix("ならば") {
                        return Some(h.to_string());
                    }
                    let stem = x.strip_suffix('ば')?;
                    let e = last_char(stem)?;
                    let u = e_to_u(e)?;
                    Some(format!("{}{u}", drop_last_char(stem)))
                }
                _ => None,
            }
        };

        let bare_pair =
            (is_bare_to(tt) || is_bare_tara(tt) || is_bare_nara(tt) || is_bare_ba_fill(tt))
                && (is_bare_to(s)
                    || is_bare_tara(s)
                    || is_bare_nara(s)
                    || is_bare_ba_fill(s)
                    || matches!(
                        s,
                        "ば" | "れば"
                            | "ければ"
                            | "たら"
                            | "だら"
                            | "なら"
                            | "のなら"
                            | "んなら"
                            | "と"
                            | "ったら"
                            | "かったら"
                            | "いと"
                            | "いなら"
                    ));

        if bare_pair {
            continue;
        }

        let Some(th) = strip_cond(tt, tk) else {
            continue;
        };
        let Some(uh) = strip_cond(s, uk) else {
            continue;
        };

        let hosts_related = {
            let thn = super::normalize_jp(&th);
            let uhn = super::normalize_jp(&uh);
            if thn == uhn {
                true
            } else if uk == "tara" && tk == "to" {
                thn.strip_suffix('る') == uhn.strip_suffix('っ')
                    || thn.strip_suffix('る') == Some(uhn.as_str())
                    || uhn.strip_suffix('っ').is_some_and(|u| thn.starts_with(u))
                    || thn.starts_with(&uhn)
                    || uhn.starts_with(&thn)
            } else if uk == "ba" && tk == "to" {
                thn.strip_suffix('る') == uhn.strip_suffix('る')
            } else {
                thn.starts_with(&uhn)
                    || uhn.starts_with(&thn)
                    || (thn.chars().next() == uhn.chars().next()
                        && thn.chars().count().abs_diff(uhn.chars().count()) <= 2)
            }
        };

        if hosts_related {
            return short_or_full_swap_hint(uk, tk, hint, jp_after);
        }
    }
    None
}

/// Bare-blank swaps that remain well-formed from target shape alone.
fn try_bare_conditional_swap(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);
    let built = built_conditional_form(s, jp_before);
    if is_malformed_conditional(s) || is_malformed_conditional(&built) {
        return None;
    }

    let mut target_kind = None;
    for t in targets {
        let tt = strip_question_tail(t);
        if is_bare_to(tt) {
            target_kind = Some("to");
            break;
        }
        if is_bare_tara(tt) {
            target_kind = Some("tara");
            break;
        }
        if is_bare_nara(tt) {
            target_kind = Some("nara");
            break;
        }
        if is_bare_ba_fill(tt) {
            target_kind = Some("ba");
            break;
        }
    }
    if target_kind.is_none() {
        if targets.iter().any(|t| {
            let tt = strip_question_tail(t);
            is_bare_to(tt) || (is_to_conditional_target(tt) && tt.chars().count() <= 3)
        }) {
            target_kind = Some("to");
        } else if targets.iter().any(|t| is_bare_tara(strip_question_tail(t))) {
            target_kind = Some("tara");
        } else if targets
            .iter()
            .any(|t| is_bare_ba_fill(strip_question_tail(t)))
        {
            target_kind = Some("ba");
        } else if targets.iter().any(|t| is_bare_nara(strip_question_tail(t))) {
            target_kind = Some("nara");
        }
    }
    let tk = target_kind?;

    // Bare たら/だら: no cross-conditional AlmostRight.
    if tk == "tara" {
        return None;
    }

    // Target と / なら: only と ↔ なら / のなら.
    if matches!(tk, "to" | "nara") {
        let user_kind = if is_bare_to(s) || s == "と" {
            "to"
        } else if is_bare_nara(s) {
            "nara"
        } else {
            return None;
        };
        if tk == user_kind {
            return None;
        }
        return short_or_full_swap_hint(user_kind, tk, hint, jp_after);
    }

    // Target bare ば: only ったら / かったら / いと / いなら-style, and only when
    // jp_before + fill yields a well-formed conditional (練習す+ったら → Incorrect).
    if tk == "ba" {
        let (user_kind, ok) = match s {
            "ったら" | "かったら" => ("tara", true),
            "いと" => ("to", true),
            "いなら" | "いのなら" => ("nara", true),
            _ => ("", false),
        };
        if !ok || !bare_ba_swap_well_formed(jp_before, s) {
            return None;
        }
        return short_or_full_swap_hint(user_kind, "ba", hint, jp_after);
    }

    None
}

/// …ましたら (very polite past + たら) on a たら card → register AlmostRight.
/// Bare ますたら and ×…きますたら stay structural Incorrect (exact formation matches).
fn try_mashitara_register_variant(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets_want_tara(targets) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    // Real polite-past host + たら only. Bare ましたら is excluded; …ますたら / …きますたら
    // do not end in ましたら so they stay on the structural Incorrect path.
    s.strip_suffix("ましたら").filter(|h| !h.is_empty())?;
    Some((
        "Almost! …ましたら is a very polite (ます) register of たら — this card wants the plain たら form."
            .into(),
        "register",
    ))
}

/// のなら ↔ なら / ならば ↔ であれば stylistic register; んなら colloquial of のなら.
/// Verb / い-adj / plain-past hosts: のなら・んなら. Noun/な-adj: only 〜なのなら (not ×〜のなら / ×〜んなら).
fn try_nara_register_variant(
    norm_in: &str,
    targets: &[String],
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);

    if (matches!(s, "んなら") || matches_exact_or_emoji_prefix(s, "んなら"))
        && targets.iter().any(|t| {
            let tt = strip_question_tail(t);
            matches!(tt, "なら" | "のなら") || matches_exact_or_emoji_prefix(tt, "なら")
        })
    {
        // Bare んなら — host lives in jp_before (or full target stem).
        let host = targets
            .iter()
            .map(|t| nara_register_host(t, jp_before))
            .find(|h| !h.is_empty())
            .unwrap_or_else(|| plain_jp_before(jp_before));
        if !host_allows_nara_no_register(&host) {
            return None;
        }
        return Some((
            "Almost! んなら is the colloquial contraction of のなら — use なら/のなら on this card."
                .into(),
            "register",
        ));
    }

    if (matches!(s, "のなら") || matches_exact_or_emoji_prefix(s, "のなら"))
        && targets.iter().any(|t| {
            let tt = strip_question_tail(t);
            matches!(tt, "なら") || matches_exact_or_emoji_prefix(tt, "なら")
        })
    {
        let host = plain_jp_before(jp_before);
        if !host_allows_nara_no_register(&host) {
            return None;
        }
        return Some((
            "Almost! のなら is a stylistic variant of なら — same meaning, slightly more explanatory."
                .into(),
            "register",
        ));
    }

    // Bare なのなら on a noun / な-adj blank. だったのなら only when jp_before is already past.
    if targets.iter().any(|t| {
        let tt = strip_question_tail(t);
        matches!(tt, "なら") || matches_exact_or_emoji_prefix(tt, "なら")
    }) {
        let host = plain_jp_before(jp_before);
        if !host.is_empty() && !host_allows_nara_no_register(&host) {
            if matches!(s, "なのなら") || matches_exact_or_emoji_prefix(s, "なのなら") {
                return Some((
                    "Almost! Nouns and な-adjectives take なのなら (with な) — this card wants bare なら."
                        .into(),
                    "register",
                ));
            }
            // Present 寿司/学生 + だったのなら → Incorrect (not register).
            if host.ends_with("だった")
                && (matches!(s, "だったのなら" | "だったんなら")
                    || matches_exact_or_emoji_prefix(s, "だったのなら")
                    || matches_exact_or_emoji_prefix(s, "だったんなら"))
            {
                return Some((
                    "Almost! Noun/な-adj past だったのなら (or colloquial だったんなら) is a register variant — this card wants bare なら."
                        .into(),
                    "register",
                ));
            }
        }
    }

    for t in targets {
        let tt = strip_question_tail(t);

        if let Some(th) = tt
            .strip_suffix("のなら")
            .or_else(|| {
                tt.strip_suffix("なら")
                    .filter(|h| !h.ends_with('の') && !h.ends_with('ん'))
            })
            .filter(|h| !h.is_empty())
        {
            // Noun/な-adj grammatical: 寿司なのなら / 静かなのなら.
            let nano = format!("{th}なのなら");
            if matches_exact_or_emoji_prefix(s, &nano) && !host_allows_nara_no_register(th) {
                return Some((
                    "Almost! Nouns and な-adjectives take なのなら (with な) — this card wants bare なら."
                        .into(),
                    "register",
                ));
            }

            // Noun/な-adj past: register だったのなら only when the target host is already past
            // (…だったなら → …だったのなら). Present 学生なら + 学生だったのなら stays Incorrect.
            if let Some(noun) = th.strip_suffix("だった").filter(|n| !n.is_empty())
                && !host_allows_nara_no_register(noun)
            {
                let datta_nonara = format!("{th}のなら");
                let datta_nnara = format!("{th}んなら");
                if matches_exact_or_emoji_prefix(s, &datta_nonara)
                    || matches_exact_or_emoji_prefix(s, &datta_nnara)
                {
                    return Some((
                        "Almost! Noun/な-adj past だったのなら (or colloquial だったんなら) is a register variant — this card wants bare なら."
                            .into(),
                        "register",
                    ));
                }
            }

            let nnara = format!("{th}んなら");
            if matches_exact_or_emoji_prefix(s, &nnara) {
                if !host_allows_nara_no_register(th) {
                    return None;
                }
                return Some((
                    "Almost! んなら is the colloquial contraction of のなら — use なら/のなら on this card."
                        .into(),
                    "register",
                ));
            }
        }

        if let Some(th) = tt.strip_suffix("のなら") {
            let plain = if th.is_empty() {
                "なら".to_string()
            } else {
                format!("{th}なら")
            };
            if matches_exact_or_emoji_prefix(s, &plain) {
                if !th.is_empty() && !host_allows_nara_no_register(th) {
                    return None;
                }
                if th.is_empty() && !host_allows_nara_no_register(&plain_jp_before(jp_before)) {
                    return None;
                }
                return Some((
                    "Almost! のなら and なら are the same conditional — this card wants the のなら form."
                        .into(),
                    "register",
                ));
            }
        }
        if let Some(th) = tt
            .strip_suffix("なら")
            .filter(|h| !h.ends_with('の') && !h.ends_with('ん') && !tt.ends_with("のなら"))
        {
            let nonara = if th.is_empty() {
                "のなら".to_string()
            } else {
                format!("{th}のなら")
            };
            if matches_exact_or_emoji_prefix(s, &nonara) {
                let host_check = if th.is_empty() {
                    plain_jp_before(jp_before)
                } else {
                    th.to_string()
                };
                if !host_allows_nara_no_register(&host_check) {
                    return None;
                }
                return Some((
                    "Almost! のなら is a stylistic variant of なら — same meaning, slightly more explanatory."
                        .into(),
                    "register",
                ));
            }
        }

        if let Some(th) = tt.strip_suffix("ならば") {
            let deareba = format!("{th}であれば");
            if matches_exact_or_emoji_prefix(s, &deareba) {
                return Some((
                    "Almost! であれば and ならば are stylistic variants of the same conditional."
                        .into(),
                    "register",
                ));
            }
        }
        if let Some(th) = tt.strip_suffix("であれば") {
            let naraba = format!("{th}ならば");
            if matches_exact_or_emoji_prefix(s, &naraba) {
                return Some((
                    "Almost! ならば and であれば are stylistic variants of the same conditional."
                        .into(),
                    "register",
                ));
            }
        }
    }
    None
}

/// Full polite `…ますと` on a と-conditional card → register (formal announcement style).
/// Bare blank `ますと` stays structural Incorrect via `bad_blank_to_fills`.
fn try_masuto_register_variant(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets_want_to(targets) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    let host = s.strip_suffix("ますと").filter(|h| !h.is_empty())?;
    // Emoji-only prefix still counts as a bare blank fill.
    if is_decorative_prefix(host) {
        return None;
    }
    Some((
        "Almost! …ますと is a polite / formal announcement register of conditional と — this card wants the plain と form."
            .into(),
        "register",
    ))
}

// ---------------------------------------------------------------------------
// Part 2: ばいい / たらどう / ばよかった / といい / ても / 場合は
// ---------------------------------------------------------------------------

fn strip_ba_ii_tail(s: &str) -> Option<&str> {
    let s = strip_question_tail(s);
    s.strip_suffix("ばいいです")
        .or_else(|| s.strip_suffix("ばいい"))
        .or_else(|| s.strip_suffix("ばよい"))
}

fn strip_ba_yokatta_tail(s: &str) -> Option<&str> {
    let s = strip_question_tail(s);
    s.strip_suffix("ばよかったです")
        .or_else(|| s.strip_suffix("ばよかった"))
}

fn is_ba_ii_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    matches!(
        t,
        "ばいい"
            | "ばいいです"
            | "ばよい"
            | "ればいい"
            | "ればいいです"
            | "たらいい"
            | "たらいいです"
            | "たらいいですか"
            | "どうしたらいい"
            | "どうしたらいいです"
            | "どうしたらいいですか"
            | "どうすればいい"
            | "どうすればいいです"
            | "どうすればいいですか"
    ) || strip_ba_ii_tail(t).is_some_and(|h| !h.is_empty())
        || t.ends_with("たらいいです")
        || t.ends_with("たらいい")
}

fn is_ba_yokatta_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    matches!(
        t,
        "ばよかった" | "ばよかったです" | "ればよかった" | "ればよかったです"
    ) || strip_ba_yokatta_tail(t).is_some_and(|h| !h.is_empty())
}

fn is_tara_dou_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    // strip_question_tail turns ですか→です / でしょうか→でしょう; いかがです covers いかがですか.
    t.ends_with("たらどうです")
        || t.ends_with("だらどうです")
        || t.ends_with("たらどうでしょう")
        || t.ends_with("だらどうでしょう")
        || t.ends_with("たらいかがです")
        || t.ends_with("だらいかがです")
        || t.ends_with("たらどう")
        || t.ends_with("だらどう")
}

fn is_to_ii_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    matches!(
        t,
        "といい" | "といいです" | "といいですね" | "といいね" | "といいんですが"
    ) || t.ends_with("といいですね")
        || t.ends_with("といいです")
        || t.ends_with("といいね")
        || t.ends_with("といい")
}

fn is_te_mo_even_if_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    // Permission てもいい is a different pattern.
    if t.contains("てもいい") || t.contains("でもいい") || t.contains("てもよろしい")
    {
        return false;
    }
    matches!(t, "ても" | "でも") || t.ends_with("ても") || t.ends_with("でも")
}

fn is_baai_wa_target(t: &str) -> bool {
    let t = strip_question_tail(t);
    matches!(
        t,
        "場合は" | "場合に" | "場合には" | "ばあいは" | "ばあいに"
    ) || t.ends_with("場合は")
        || t.ends_with("場合に")
        || t.ends_with("場合には")
        || t.ends_with("ばあいは")
        || t.ends_with("ばあいに")
}

fn targets_want_ba_ii(targets: &[String]) -> bool {
    targets.iter().any(|t| is_ba_ii_target(t))
}
fn targets_want_ba_yokatta(targets: &[String]) -> bool {
    targets.iter().any(|t| is_ba_yokatta_target(t))
}
fn targets_want_tara_dou(targets: &[String]) -> bool {
    targets.iter().any(|t| is_tara_dou_target(t))
}
fn targets_want_to_ii(targets: &[String]) -> bool {
    targets.iter().any(|t| is_to_ii_target(t))
}
fn targets_want_te_mo_even_if(targets: &[String]) -> bool {
    targets.iter().any(|t| is_te_mo_even_if_target(t))
}
fn targets_want_baai_wa(targets: &[String]) -> bool {
    targets.iter().any(|t| is_baai_wa_target(t))
}

fn looks_like_permission_temo_ii(s: &str) -> bool {
    let s = strip_question_tail(s);
    s.contains("てもいい") || s.contains("でもいい") || s.contains("てもよろしい")
}

fn looks_like_dou_shitara_ii(s: &str) -> bool {
    let s = strip_question_tail(s);
    s.contains("どうしたらいい")
}

fn looks_like_dou_sureba_ii(s: &str) -> bool {
    let s = strip_question_tail(s);
    s.contains("どうすればいい")
}

fn looks_like_te_ite_mo(s: &str) -> bool {
    let s = strip_question_tail(s);
    s == "ていても" || s == "でいても" || s.ends_with("ていても") || s.ends_with("でいても")
}

fn looks_like_tara_yokatta(s: &str) -> bool {
    let s = strip_question_tail(s);
    s.ends_with("たらよかったです")
        || s.ends_with("だらよかったです")
        || s.ends_with("たらよかった")
        || s.ends_with("だらよかった")
}

fn looks_like_tara_ii_advice(s: &str) -> bool {
    let s = strip_question_tail(s);
    if s.contains("どうしたら") || s.contains("たらどう") {
        return false;
    }
    // strip_question_tail: たらいいですか → たらいいです
    s.ends_with("たらいいです") || s.ends_with("たらいい")
}

/// Part 2 hard-Incorrect formation (dict/masu leftovers, wrong の, adj host slips).
fn is_part2_formation_error(norm_in: &str, targets: &[String], jp_before: &str) -> bool {
    // ×たらどうです / ×たらいかがです (dropped か) — lesson formation, not register (P1-G).
    if targets_want_tara_dou(targets) {
        let raw = strip_decorative_prefix(norm_in);
        if is_incomplete_polite_tara_dou(raw) {
            return true;
        }
        let before = plain_jp_before(jp_before);
        if !before.is_empty() && is_incomplete_polite_tara_dou(&format!("{before}{raw}")) {
            return true;
        }
        // Wrong た/だ voicing against the card (×休んたらどうですか / ×行っだらどうですか) — P1-F.
        if tara_dou_voicing_mismatch(raw, targets, &before) {
            return true;
        }
    }

    let s = strip_decorative_prefix(strip_question_tail(norm_in));
    let before_host = plain_jp_before(jp_before);
    // Doubled onbin blank fills on tara hosts: 行っ+ったら / 飲ん+んだら.
    // (ba-card 会っ+ったら cross-swaps stay allowed via bare_ba_swap_well_formed.)
    if targets_want_tara(targets) || targets_want_tara_dou(targets) {
        if before_host.ends_with('っ') && (s == "ったら" || s.starts_with("ったら")) {
            return true;
        }
        if before_host.ends_with('ん') && (s == "んだら" || s.starts_with("んだら")) {
            return true;
        }
        if s.contains("っったら") || s.contains("んんだら") {
            return true;
        }
    }
    // っ/ん-prefixed たらいい / たらよかった on ば-stem cards (×練習すったらいい / ×聞けったらいい).
    if (targets_want_ba_ii(targets) || targets_want_ba_yokatta(targets))
        && let Some(rest) = s.strip_prefix('っ').or_else(|| s.strip_prefix('ん'))
        && (looks_like_tara_ii_advice(rest) || looks_like_tara_yokatta(rest))
    {
        if before_host.is_empty() || !looks_like_tara_compatible_host(&before_host) {
            return true;
        }
        let built = format!("{before_host}{s}");
        if is_malformed_conditional(&built) {
            return true;
        }
    }
    let built = {
        let before = plain_jp_before(jp_before);
        if !before.is_empty()
            && (is_bare_conditional_fill(s)
                || matches!(
                    s,
                    "ばいい"
                        | "ばいいです"
                        | "ればいい"
                        | "ればいいです"
                        | "ばよかった"
                        | "ばよかったです"
                        | "たらどう"
                        | "たらどうです"
                        | "だらどう"
                        | "だらどうです"
                        | "といい"
                        | "といいです"
                        | "といいですね"
                        | "ても"
                        | "でも"
                        | "場合は"
                        | "場合に"
                ))
        {
            format!("{before}{s}")
        } else {
            s.to_string()
        }
    };
    let surf = strip_question_tail(&built);

    // ×…ばいいかった (いい does not past as いいかった).
    if surf.contains("ばいいかった") {
        return targets_want_ba_ii(targets)
            || targets_want_ba_yokatta(targets)
            || targets.iter().any(|t| is_ba_conditional_target(t));
    }

    // ばいい / ばよかった: dictionary or masu-stem + ば… (×行くばいい / ×行きばいい).
    if let Some(rest) = surf
        .strip_suffix("ばいいです")
        .or_else(|| surf.strip_suffix("ばいい"))
        .or_else(|| surf.strip_suffix("ばよかったです"))
        .or_else(|| surf.strip_suffix("ばよかった"))
        .filter(|h| !h.is_empty())
        && (targets_want_ba_ii(targets) || targets_want_ba_yokatta(targets))
        && (looks_like_dict_verb_host(rest) || looks_like_masu_stem_tara_host(rest))
    {
        return true;
    }

    // たらどう: dictionary / masu-stem + たらどう (×行くたらどう / ×行きったらどう).
    if let Some(host) = surf
        .strip_suffix("たらどうです")
        .or_else(|| surf.strip_suffix("たらどう"))
        .filter(|h| !h.is_empty())
        && targets_want_tara_dou(targets)
        && (looks_like_dict_verb_host(host)
            || looks_like_masu_stem_tara_host(host)
            || (host.ends_with('っ')
                && looks_like_masu_stem_tara_host(host.trim_end_matches('っ'))))
    {
        return true;
    }

    // といい: ます / past before といい (×行きますといい / ×行ったといい).
    if let Some(host) = surf
        .strip_suffix("といいですね")
        .or_else(|| surf.strip_suffix("といいです"))
        .or_else(|| surf.strip_suffix("といいね"))
        .or_else(|| surf.strip_suffix("といい"))
        .filter(|h| !h.is_empty())
        && targets_want_to_ii(targets)
        && (host.ends_with("ます")
            || host.ends_with('た')
            || host.ends_with('だ')
            || host.ends_with("ました"))
    {
        return true;
    }

    // ても even-if: dictionary + ても; い-adj + でも; な-adj + ても;
    // masu-stem / geminate / wrong kuru (×行きっても / ×高いても / ×しっても / ×こても).
    if targets_want_te_mo_even_if(targets) {
        if let Some(host) = surf.strip_suffix("ても").filter(|h| !h.is_empty()) {
            if looks_like_dict_verb_host(host) || is_na_adjective_dict(host) {
                return true;
            }
            // ×高いても (bare い-adj). Keep てい/でい progressive hosts (疲れていても).
            if host.ends_with('い')
                && !host.ends_with("ない")
                && !host.ends_with("てい")
                && !host.ends_with("でい")
                && !is_na_adjective_dict(host)
            {
                return true;
            }
            if host == "こ" {
                return true;
            }
            if let Some(before_tsu) = host.strip_suffix('っ')
                && (looks_like_masu_stem_tara_host(before_tsu)
                    || before_tsu == "し"
                    || before_tsu.ends_with('し'))
            {
                return true;
            }
            if looks_like_masu_stem_tara_host(host) {
                return true;
            }
        }
        if let Some(host) = surf.strip_suffix("でも").filter(|h| !h.is_empty())
            && host.ends_with('い')
            && !is_na_adjective_dict(host)
            && !host.ends_with("ない")
        {
            // ×高いでも (い-adj needs くても).
            return true;
        }
    }

    // 場合は: noun missing の (×雨場合は); verb clause with stray の (×遅れるの場合は).
    if targets_want_baai_wa(targets)
        && let Some(host) = surf
            .strip_suffix("場合は")
            .or_else(|| surf.strip_suffix("場合に"))
            .or_else(|| surf.strip_suffix("場合には"))
            .filter(|h| !h.is_empty())
    {
        let verbish = looks_like_dict_verb_host(host)
            || host.ends_with("ない")
            || host.ends_with('た')
            || host.ends_with('だ');
        if !verbish
            && host.strip_suffix('の').filter(|n| !n.is_empty()).is_none()
            && !host.ends_with('な')
        {
            // Bare noun without の: ×雨場合は.
            return true;
        }
        if let Some(before_no) = host.strip_suffix('の').filter(|h| !h.is_empty())
            && (looks_like_dict_verb_host(before_no)
                || before_no.ends_with("ない")
                || before_no.ends_with('た')
                || before_no.ends_with('だ'))
        {
            return true;
        }
    }

    false
}

/// Strip a tara-dou family ending, keeping た vs だ. Returns `(host, is_da)`.
/// Includes たらどうです stems so targets remain comparable after `strip_question_tail`
/// turns ですか→です. Callers must reject raw incomplete polite inputs separately (P1-G).
fn strip_tara_dou_family(s: &str) -> Option<(&str, bool)> {
    let s = strip_question_tail(s);
    // Longer suffixes first.
    for (suf, is_da) in [
        ("だらどうでしょうか", true),
        ("たらどうでしょうか", false),
        ("だらどうでしょう", true),
        ("たらどうでしょう", false),
        ("だらいかがですか", true),
        ("たらいかがですか", false),
        ("だらいかがです", true),
        ("たらいかがです", false),
        ("だらどうですか", true),
        ("たらどうですか", false),
        ("だらどうです", true),
        ("たらどうです", false),
        ("だらどうかな", true),
        ("たらどうかな", false),
        ("だらどう", true),
        ("たらどう", false),
    ] {
        if let Some(h) = s.strip_suffix(suf) {
            return Some((h, is_da));
        }
    }
    None
}

/// ×たらどうです / ×たらいかがです (polite ask missing か) — not Correct, not register.
fn is_incomplete_polite_tara_dou(s: &str) -> bool {
    s.ends_with("たらどうです")
        || s.ends_with("だらどうです")
        || s.ends_with("たらいかがです")
        || s.ends_with("だらいかがです")
}

/// Correct-grade endings only (P1-C / P1-G). Keeps trailing か on ですか / いかがですか.
/// Allows でしょう without か (Ardin). Rejects ×たらどうです / ×たらいかがです.
/// Returns `(host, is_da)`. Does **not** call `strip_question_tail`.
fn strip_tara_dou_correct_ending(s: &str) -> Option<(&str, bool)> {
    for (suf, is_da) in [
        ("だらどうでしょうか", true),
        ("たらどうでしょうか", false),
        ("だらどうでしょう", true),
        ("たらどうでしょう", false),
        ("だらいかがですか", true),
        ("たらいかがですか", false),
        ("だらどうですか", true),
        ("たらどうですか", false),
    ] {
        if let Some(h) = s.strip_suffix(suf) {
            return Some((h, is_da));
        }
    }
    None
}

/// ×休んたらどうですか / ×行っだらどうですか — た/だ voicing must match the card (P1-F).
fn tara_dou_voicing_mismatch(raw: &str, targets: &[String], before: &str) -> bool {
    let mut forms = vec![raw.to_string()];
    if !before.is_empty() {
        forms.push(format!("{before}{raw}"));
    }
    for form in &forms {
        let Some((uh, in_da)) = strip_tara_dou_correct_ending(form)
            .or_else(|| strip_tara_dou_family(strip_question_tail(form)))
        else {
            continue;
        };
        for t in targets {
            let Some((th, t_da)) =
                strip_tara_dou_correct_ending(t).or_else(|| strip_tara_dou_family(t))
            else {
                continue;
            };
            if in_da == t_da {
                continue;
            }
            // Hosts align (short blank both empty; full form same stem; short fill + jp_before).
            if uh == th
                || (th.is_empty() && (uh.is_empty() || (!before.is_empty() && uh == before)))
            {
                return true;
            }
        }
    }
    false
}

/// Full-form 行ったらいかがですか / 行ったらどうでしょうか match the same host + た/だ
/// as 行ったらどうですか → Correct (same rule as short-blank seed alts).
/// Decorative emoji prefixes stay out of Correct (multibyte junk contract).
pub(super) fn tara_dou_correct_ending_variant(norm_in: &str, targets: &[String]) -> Option<String> {
    let s = norm_in;
    // Reject emoji/punct-prefixed junk — do not strip_decorative_prefix here.
    if s.chars()
        .next()
        .is_some_and(|c| !is_kana_char(c) && !is_cjk_char(c))
    {
        return None;
    }
    let (uh, in_da) = strip_tara_dou_correct_ending(s)?;
    for t in targets {
        if !is_tara_dou_target(t) && !is_tara_dou_target(strip_question_tail(t)) {
            continue;
        }
        let Some((th, t_da)) = strip_tara_dou_correct_ending(t) else {
            continue;
        };
        if uh == th && in_da == t_da {
            return Some(t.clone());
        }
    }
    None
}

fn is_tara_dou_register_variant(s: &str, targets: &[String]) -> bool {
    // Strip decorative prefix for suffix fills; catch ×たらどうです before か-stripping (P1-G).
    let raw_in = strip_decorative_prefix(s);
    if is_incomplete_polite_tara_dou(raw_in) {
        return false;
    }
    let s = strip_question_tail(raw_in);
    // Accepted primary/alt forms (incl. たらいかがですか seed alts) are Correct, not register.
    if targets.iter().any(|t| {
        strip_question_tail(t) == s || matches_exact_or_emoji_prefix(raw_in, strip_question_tail(t))
    }) {
        return false;
    }
    // Correct-grade endings with matching host+voicing are Correct upstream.
    if let Some((uh, in_da)) = strip_tara_dou_correct_ending(raw_in) {
        for t in targets {
            if let Some((th, t_da)) = strip_tara_dou_correct_ending(t)
                && uh == th
                && in_da == t_da
            {
                return false;
            }
        }
    }
    // Casual / かな — require matching た/だ against the card (P1-F).
    if matches!(s, "たらどう" | "だらどう" | "たらどうかな" | "だらどうかな") {
        let in_da = s.starts_with('だ');
        return targets
            .iter()
            .any(|t| strip_tara_dou_family(t).is_some_and(|(_, t_da)| t_da == in_da));
    }
    let Some((uh, in_da)) = strip_tara_dou_family(s) else {
        return false;
    };
    for t in targets {
        if let Some((th, t_da)) = strip_tara_dou_family(t)
            && uh == th
            && in_da == t_da
        {
            return true;
        }
    }
    false
}

/// Collapse といい / ばいい / たらいい / ればいい register tails to one core form.
/// よい→いい; drop です / ね / な / よ / んですが / の after the いい tail.
fn normalize_part2_ii_register_core(s: &str) -> Option<String> {
    let mut s = strip_decorative_prefix(strip_question_tail(s)).replace("よい", "いい");
    loop {
        let before = s.clone();
        if let Some(r) = s.strip_suffix("んですが") {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("ですね") {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("ですよ") {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("でしょう") {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("です") {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("の")
            && r.ends_with("いい")
        {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix('よ')
            && (r.ends_with("いい") || r.ends_with("です"))
        {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix('ね')
            && (r.ends_with("いい") || r.ends_with("です"))
        {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix("なあ")
            && r.ends_with("いい")
        {
            s = r.to_string();
            continue;
        }
        if let Some(r) = s.strip_suffix('な')
            && r.ends_with("いい")
        {
            s = r.to_string();
            continue;
        }
        if before == s {
            break;
        }
    }
    // Hope / advice cores only — not regret ばよかった. ればいい ends with ばいい.
    if s.ends_with("といい") || s.ends_with("ばいい") || s.ends_with("たらいい") {
        return Some(s);
    }
    None
}

fn try_part2_ii_register_normalize(s: &str, targets: &[String]) -> Option<(String, &'static str)> {
    let in_core = normalize_part2_ii_register_core(s)?;
    for t in targets {
        let tt = strip_question_tail(t);
        let Some(t_core) = normalize_part2_ii_register_core(tt) else {
            continue;
        };
        if in_core == t_core && s != tt {
            return Some((
                "Almost! Right grammar, wrong register — soft particles / です / よい↔いい are register variants."
                    .into(),
                "register",
            ));
        }
    }
    None
}

fn strip_baai_particle(s: &str) -> Option<&str> {
    let s = strip_question_tail(s);
    s.strip_suffix("場合には")
        .or_else(|| s.strip_suffix("ばあいには"))
        .or_else(|| s.strip_suffix("場合は"))
        .or_else(|| s.strip_suffix("ばあいは"))
        .or_else(|| s.strip_suffix("場合に"))
        .or_else(|| s.strip_suffix("ばあいに"))
}

fn is_baai_particle_form(s: &str) -> bool {
    let s = strip_question_tail(s);
    matches!(
        s,
        "場合は" | "場合に" | "場合には" | "ばあいは" | "ばあいに" | "ばあいには"
    ) || strip_baai_particle(s).is_some()
}

fn try_part2_contrast_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(strip_question_tail(norm_in));

    // たらどう polite / casual register (lesson teaches casual たらどう？).
    // Pass raw norm_in so P1-G can tell たらどうですか from ×たらどうです before か-strip.
    if (targets_want_tara_dou(targets) || grammar_slug == "tara-dou")
        && is_tara_dou_register_variant(norm_in, targets)
    {
        return Some((
            "Almost! Right suggestion — casual たらどう / かな are register variants of たらどうですか."
                .into(),
            "register",
        ));
    }

    // といい / ばいい / たらいい tail normalize (です/ね/な/よ/よい) → register on every card.
    if (targets_want_to_ii(targets)
        || targets_want_ba_ii(targets)
        || grammar_slug == "to-ii"
        || grammar_slug == "ba-ii")
        && let Some(r) = try_part2_ii_register_normalize(s, targets)
    {
        return Some(r);
    }

    // ばいいですよ soft particle register on ばいいです.
    if (targets_want_ba_ii(targets) || grammar_slug == "ba-ii")
        && (s.ends_with("ばいいですよ") || s == "ばいいですよ" || s == "ればいいですよ")
    {
        let base = s.strip_suffix('よ').unwrap_or(s);
        if targets.iter().any(|t| {
            let tt = strip_question_tail(t);
            tt == base || tt == "ばいいです" || tt == "ればいいです" || tt.ends_with("ばいいです")
        }) {
            return Some((
                "Almost! Right grammar, wrong register — trailing よ softens advice; this card cues ばいいです."
                    .into(),
                "register",
            ));
        }
    }

    // どうすればいい ↔ どうしたらいい (both ask-forms).
    if targets_want_ba_ii(targets) || grammar_slug == "ba-ii" {
        if looks_like_dou_sureba_ii(s)
            && targets
                .iter()
                .any(|t| looks_like_dou_shitara_ii(strip_question_tail(t)))
        {
            return Some((
                "Almost! どうすればいいですか and どうしたらいいですか both ask what to do — this card cues one route."
                    .into(),
                "synonym",
            ));
        }
        if looks_like_dou_shitara_ii(s)
            && targets
                .iter()
                .any(|t| looks_like_dou_sureba_ii(strip_question_tail(t)))
        {
            return Some((
                "Almost! どうしたらいいですか and どうすればいいですか both ask what to do — this card cues one route."
                    .into(),
                "synonym",
            ));
        }
    }

    // 疲れていても progressive concession on even-if ても.
    if (targets_want_te_mo_even_if(targets) || grammar_slug == "te-mo-even-if")
        && looks_like_te_ite_mo(s)
        && part2_contrast_stem_ok(s, jp_before)
    {
        return Some((
            "Almost! ていても is progressive concession; this card wants plain even-if ても."
                .into(),
            "synonym",
        ));
    }

    // ばいい ↔ ばよかった (and たらいい / たらよかった near-misses).
    if targets_want_ba_ii(targets) || grammar_slug == "ba-ii" {
        if (strip_ba_yokatta_tail(s).is_some()
            || matches!(s, "ばよかった" | "ばよかったです" | "ればよかった"))
            && part2_contrast_stem_ok(s, jp_before)
        {
            return Some((
                "Almost! ばよかった is regret (\"I should have\"); this card wants advice ばいい."
                    .into(),
                "synonym",
            ));
        }
        if (looks_like_tara_ii_advice(s) || looks_like_dou_shitara_ii(s))
            && part2_contrast_stem_ok(s, jp_before)
            && !targets.iter().any(|t| {
                let tt = strip_question_tail(t);
                tt.contains("たらいい") || tt.contains("どうしたら")
            })
        {
            return Some((
                "Almost! たらいい also asks/gives advice; this card practices ばいい.".into(),
                "synonym",
            ));
        }
    }
    if targets_want_ba_yokatta(targets) || grammar_slug == "ba-yokatta" {
        if (strip_ba_ii_tail(s).is_some()
            || matches!(s, "ばいい" | "ばいいです" | "ればいい" | "ればいいです"))
            && part2_contrast_stem_ok(s, jp_before)
        {
            return Some((
                "Almost! ばいい is soft advice now; this card wants regret ばよかった.".into(),
                "synonym",
            ));
        }
        if looks_like_tara_yokatta(s) && part2_contrast_stem_ok(s, jp_before) {
            return Some((
                "Almost! たらよかった is also regret; this card practices ばよかった.".into(),
                "synonym",
            ));
        }
    }

    // たらどう ↔ どうしたらいい
    if (targets_want_tara_dou(targets) || grammar_slug == "tara-dou")
        && looks_like_dou_shitara_ii(s)
        && part2_contrast_stem_ok(s, jp_before)
    {
        return Some((
            "Almost! どうしたらいいですか asks what to do; this card wants suggestion たらどうですか."
                .into(),
            "synonym",
        ));
    }
    if (targets_want_ba_ii(targets) || grammar_slug == "ba-ii")
        && (s.contains("たらどう") || s.contains("だらどう"))
        && part2_contrast_stem_ok(s, jp_before)
    {
        return Some((
            "Almost! たらどうですか is a soft suggestion; this card wants advice ばいい / たらいい."
                .into(),
            "synonym",
        ));
    }

    // てもいい (permission) ≠ even-if ても — not a synonym of concessive ても.
    if (targets_want_te_mo_even_if(targets) || grammar_slug == "te-mo-even-if")
        && looks_like_permission_temo_ii(s)
        && part2_contrast_stem_ok(s, jp_before)
    {
        return Some((
            "てもいい is permission — this card wants even-if ても.".into(),
            "nuance",
        ));
    }

    // core と ≠ といい
    if (targets_want_to_ii(targets) || grammar_slug == "to-ii")
        && (is_bare_to(s) || (is_to_conditional_target(s) && !is_to_ii_target(s)))
    {
        return Some((
            "Almost! Core conditional と marks an automatic result; this card wants hope といい."
                .into(),
            "synonym",
        ));
    }

    // 場合は ↔ 場合に ↔ 場合には particle nuance.
    if targets_want_baai_wa(targets) || grammar_slug == "baai-wa" {
        if is_baai_particle_form(s) {
            let uh = strip_baai_particle(s).unwrap_or("");
            let particle_swap = targets.iter().any(|t| {
                let tt = strip_question_tail(t);
                if !is_baai_wa_target(tt) {
                    return false;
                }
                let th = strip_baai_particle(tt).unwrap_or("");
                // Bare fills (場合に on 場合は) or same host, different particle.
                (uh.is_empty() && th.is_empty() && tt != s) || (uh == th && tt != s)
            });
            if particle_swap {
                return Some((
                    "Almost! 場合は / 場合に / 場合には are close particle variants — this card wants a specific one."
                        .into(),
                    "synonym",
                ));
            }
        }

        // Full-form grammatical たら on 場合は → AlmostRight; bare たら/だら stay Incorrect.
        if is_tara_conditional_target(s) && !is_bare_tara(s) && !s.contains("場合") {
            let built = built_conditional_form(s, jp_before);
            if !is_malformed_conditional(s) && !is_malformed_conditional(&built) {
                return Some((
                    "Almost! たら also works as if/when; this card practices formal 場合は / 場合に."
                        .into(),
                    "synonym",
                ));
            }
        }
    }

    None
}

/// Unit 14 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
pub(super) fn try_unit14_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit14_slug(grammar_slug) {
        return None;
    }
    if is_unit14_structural_error(norm_in, targets, hint, grammar_slug, jp_after, jp_before) {
        return None;
    }
    if let Some(r) = try_mashitara_register_variant(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_masuto_register_variant(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_nara_register_variant(norm_in, targets, jp_before) {
        return Some(r);
    }
    if let Some(r) = try_part2_contrast_near_miss(norm_in, targets, grammar_slug, jp_before) {
        return Some(r);
    }
    if let Some(r) = try_ba_extended_pattern_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_bare_conditional_swap(norm_in, targets, hint, jp_after, jp_before) {
        return Some(r);
    }
    if let Some(r) = same_host_conditional_swap(norm_in, targets, hint, jp_after, jp_before) {
        if targets_want_to(targets)
            && conditional_kind(strip_question_tail(norm_in)) == Some("tara")
        {
            return short_or_full_swap_hint("tara", "to", hint, jp_after).or(Some(r));
        }
        return Some(r);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    #[test]
    fn formation_ba_errors_are_structural() {
        let kakeba = vec![n("書けば")];
        assert!(is_unit14_structural_error(
            &n("書くば"),
            &kakeba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("書きますば"),
            &kakeba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(
            try_unit14_near_miss(&n("書くば"), &kakeba, "", "ba-conditional", "", "").is_none()
        );

        let tabereba = vec![n("食べれば")];
        assert!(is_unit14_structural_error(
            &n("食べればった"),
            &tabereba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("食べるば"),
            &tabereba,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let sureba = vec![n("すれば")];
        for bad in ["するば", "しますば", "練習するば", "練習しますば"] {
            assert!(is_unit14_structural_error(
                &n(bad),
                &sureba,
                "",
                "ba-conditional",
                "",
                ""
            ));
        }

        let renshuu = vec![n("練習すれば")];
        assert!(is_unit14_structural_error(
            &n("練習するば"),
            &renshuu,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("練習しますば"),
            &renshuu,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let yasukereba = vec![n("安ければ")];
        assert!(is_unit14_structural_error(
            &n("安いば"),
            &yasukereba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("安くば"),
            &yasukereba,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let yokereba = vec![n("よければ")];
        assert!(is_unit14_structural_error(
            &n("いければ"),
            &yokereba,
            "",
            "ba-conditional",
            "",
            ""
        ));
    }

    #[test]
    fn formation_tara_nara_errors_are_structural() {
        let yasukattara = vec![n("安かったら")];
        assert!(is_unit14_structural_error(
            &n("安いだったら"),
            &yasukattara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("安くたら"),
            &yasukattara,
            "",
            "tara-conditional",
            "",
            ""
        ));

        let tsuitara = vec![n("着いたら")];
        assert!(is_unit14_structural_error(
            &n("着きますたら"),
            &tsuitara,
            "",
            "tara-conditional",
            "",
            ""
        ));

        let aketara = vec![n("開けたら")];
        assert!(is_unit14_structural_error(
            &n("開けるたら"),
            &aketara,
            "",
            "tara-conditional",
            "",
            ""
        ));

        let kaettara = vec![n("帰ったら")];
        assert!(is_unit14_structural_error(
            &n("帰るたら"),
            &kaettara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        let hanashitara = vec![n("話したら")];
        assert!(is_unit14_structural_error(
            &n("話すたら"),
            &hanashitara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        let kitara = vec![n("来たら")];
        assert!(is_unit14_structural_error(
            &n("くたら"),
            &kitara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("こたら"),
            &kitara,
            "",
            "tara-conditional",
            "",
            ""
        ));

        let gakusei = vec![n("学生なら")];
        assert!(is_unit14_structural_error(
            &n("学生だなら"),
            &gakusei,
            "",
            "nara-conditional",
            "",
            ""
        ));

        let shizuka = vec![n("静かなら")];
        assert!(is_unit14_structural_error(
            &n("静かければ"),
            &shizuka,
            "",
            "nara-conditional",
            "",
            ""
        ));
        let shizuka2 = vec![n("静かであれば")];
        assert!(is_unit14_structural_error(
            &n("静かければ"),
            &shizuka2,
            "",
            "nara-conditional",
            "",
            ""
        ));
    }

    #[test]
    fn blank_fill_formation_errors() {
        let reba = vec![n("れば")];
        assert!(is_unit14_structural_error(
            &n("るば"),
            &reba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("ますば"),
            &reba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("するば"),
            &reba,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let kereba = vec![n("ければ")];
        assert!(is_unit14_structural_error(
            &n("いば"),
            &kereba,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("くば"),
            &kereba,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let tara = vec![n("たら")];
        assert!(is_unit14_structural_error(
            &n("ますたら"),
            &tara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("るたら"),
            &tara,
            "",
            "tara-conditional",
            "",
            ""
        ));

        let nara = vec![n("なら")];
        assert!(is_unit14_structural_error(
            &n("だなら"),
            &nara,
            "",
            "nara-conditional",
            "",
            ""
        ));
    }

    #[test]
    fn to_plus_request_is_incorrect_not_almost_right() {
        let tara = vec![n("たら")];
        let hint = "request after completion • once you arrive";
        assert!(is_unit14_structural_error(
            &n("と"),
            &tara,
            hint,
            "tara-conditional",
            "",
            ""
        ));
        assert!(try_unit14_near_miss(&n("と"), &tara, hint, "tara-conditional", "", "").is_none());

        let full = n("行くと早く行ってください");
        let nara = vec![n("なら")];
        let hint2 = "(if that's the plan) • if you're going, go early";
        assert!(is_unit14_structural_error(
            &full,
            &nara,
            hint2,
            "contrast-conditionals",
            "",
            ""
        ));

        // jp_after carries てください even when the hint does not say "request".
        assert!(is_unit14_structural_error(
            &n("と"),
            &nara,
            hint2,
            "contrast-conditionals",
            "、早く行ってください。",
            ""
        ));

        let discovery = "past discovery • when I opened";
        assert!(!is_unit14_structural_error(
            &n("と"),
            &tara,
            discovery,
            "tara-conditional",
            "",
            ""
        ));
        assert!(
            try_unit14_near_miss(&n("と"), &tara, discovery, "tara-conditional", "", "").is_none()
        );
    }

    #[test]
    fn grammatical_cross_conditional_almost_right() {
        let to = vec![n("と")];
        assert!(
            try_unit14_near_miss(
                &n("たら"),
                &to,
                "automatic result • when spring comes",
                "to-conditional",
                "",
                ""
            )
            .is_none()
        );

        let (h_nara, cat_nara) = try_unit14_near_miss(
            &n("なら"),
            &to,
            "automatic result • when spring comes",
            "to-conditional",
            "",
            "",
        )
        .expect("なら on と card");
        assert_eq!(cat_nara, "synonym");
        assert!(h_nara.contains('と') || h_nara.contains("automatic") || h_nara.contains("なら"));

        let haru_to = vec![n("春になると")];
        let (h2, cat2) = try_unit14_near_miss(
            &n("春になったら"),
            &haru_to,
            "automatic seasonal result",
            "to-conditional",
            "",
            "",
        )
        .expect("full tara on to");
        assert_eq!(cat2, "synonym");
        assert!(
            h2.contains("This sentence wants the automatic / directions と"),
            "hint={h2}"
        );
        assert!(!h2.contains("automatic seasonal result"));

        let reba = vec![n("れば")];
        assert!(
            try_unit14_near_miss(
                &n("たら"),
                &reba,
                "general result",
                "ba-conditional",
                "",
                ""
            )
            .is_none()
        );
        // 練習す+ったら is malformed → not AlmostRight.
        assert!(
            try_unit14_near_miss(
                &n("ったら"),
                &reba,
                "general result",
                "ba-conditional",
                "",
                "練習す",
            )
            .is_none(),
            "練習す+ったら must not be AlmostRight"
        );
        // Well-formed っ-host (会っ+ったら) on a ba card stays synonym near-miss.
        let (_, cat3) = try_unit14_near_miss(
            &n("ったら"),
            &reba,
            "general result",
            "ba-conditional",
            "",
            "会っ",
        )
        .expect("会っ+ったら on ba");
        assert_eq!(cat3, "synonym");
    }

    #[test]
    fn mashitara_is_almost_right_register_not_structural() {
        let ittara = vec![n("行ったら")];
        assert!(!is_unit14_structural_error(
            &n("行きましたら"),
            &ittara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        let (h, cat) = try_unit14_near_miss(
            &n("行きましたら"),
            &ittara,
            "after completion",
            "tara-conditional",
            "",
            "",
        )
        .expect("行きましたら");
        assert_eq!(cat, "register");
        assert!(h.contains("ましたら") || h.contains("polite") || h.contains("register"));

        let bare = vec![n("たら")];
        let (h2, cat2) =
            try_unit14_near_miss(&n("行きましたら"), &bare, "", "tara-conditional", "", "")
                .expect("行きましたら on bare たら");
        assert_eq!(cat2, "register");
        assert!(h2.contains("ましたら") || h2.contains("polite"));

        // Bare ますたら and ×着きますたら stay structural Incorrect.
        assert!(is_unit14_structural_error(
            &n("ますたら"),
            &bare,
            "",
            "tara-conditional",
            "",
            ""
        ));
        assert!(
            try_unit14_near_miss(&n("ますたら"), &bare, "", "tara-conditional", "", "").is_none()
        );
        let tsuitara = vec![n("着いたら")];
        assert!(is_unit14_structural_error(
            &n("着きますたら"),
            &tsuitara,
            "",
            "tara-conditional",
            "",
            ""
        ));
        assert!(
            try_unit14_near_miss(
                &n("着きますたら"),
                &tsuitara,
                "",
                "tara-conditional",
                "",
                ""
            )
            .is_none()
        );
    }

    #[test]
    fn nnara_is_almost_right_register_not_correct() {
        let nara = vec![n("なら")];
        let (h, cat) = try_unit14_near_miss(
            &n("んなら"),
            &nara,
            "advice on a plan",
            "nara-conditional",
            "",
            "行く",
        )
        .expect("んなら");
        assert_eq!(cat, "register");
        assert!(h.contains("んなら") || h.contains("のなら") || h.contains("colloquial"));

        let full = vec![n("行くなら")];
        let (h2, cat2) = try_unit14_near_miss(
            &n("行くんなら"),
            &full,
            "advice on a plan",
            "nara-conditional",
            "",
            "",
        )
        .expect("行くんなら");
        assert_eq!(cat2, "register");
        assert!(h2.contains("んなら") || h2.contains("のなら"));

        assert!(
            try_unit14_near_miss(
                &n("のなら"),
                &nara,
                "casual noun topic",
                "nara-conditional",
                "",
                "寿司",
            )
            .is_none()
        );
        assert!(
            try_unit14_near_miss(
                &n("んなら"),
                &nara,
                "casual noun topic",
                "nara-conditional",
                "",
                "学生",
            )
            .is_none()
        );
        assert!(
            try_unit14_near_miss(
                &n("寿司のなら"),
                &[n("寿司なら")],
                "casual noun topic",
                "nara-conditional",
                "",
                "寿司",
            )
            .is_none()
        );
    }

    #[test]
    fn non_unit14_slug_gates_off() {
        let to = vec![n("と")];
        assert!(!is_unit14_structural_error(
            &n("と"),
            &to,
            "request after completion",
            "to-and",
            "、ください。",
            ""
        ));
        assert!(try_unit14_near_miss(&n("なら"), &to, "automatic", "to-and", "", "").is_none());
        assert!(try_unit14_near_miss(&n("たら"), &to, "automatic", "", "", "").is_none());
    }

    #[test]
    fn ba_yokatta_and_ba_ii_not_correct_on_ba_cards() {
        let reba = vec![n("れば")];
        let (h, cat) = try_unit14_near_miss(
            &n("ばよかった"),
            &reba,
            "general result",
            "ba-conditional",
            "",
            "",
        )
        .expect("ba yokatta");
        assert_eq!(cat, "synonym");
        assert!(h.contains("ばいい") || h.contains("ばよかった") || h.contains("core"));
        assert!(!is_unit14_structural_error(
            &n("ばよかった"),
            &reba,
            "",
            "ba-conditional",
            "",
            ""
        ));

        let kakeba = vec![n("書けば")];
        let (h2, _) =
            try_unit14_near_miss(&n("書けばよかった"), &kakeba, "", "ba-conditional", "", "")
                .expect("full ba yokatta");
        assert!(h2.contains("ばよかった") || h2.contains("core") || h2.contains("ばいい"));

        let (h3, _) =
            try_unit14_near_miss(&n("ばいい"), &reba, "", "ba-conditional", "", "").expect("ba ii");
        assert!(h3.contains("ばいい") || h3.contains("core"));
    }

    #[test]
    fn ending_alone_does_not_false_positive_unrelated_targets() {
        let ikou = vec![n("行こう")];
        assert!(!is_unit14_structural_error(
            &n("ば"),
            &ikou,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(!is_unit14_structural_error(
            &n("書くば"),
            &ikou,
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(try_unit14_near_miss(&n("たら"), &ikou, "", "ba-conditional", "", "").is_none());
    }

    #[test]
    fn emoji_prefixed_matchers_stay_multibyte_safe() {
        for s in [
            "😀書くば",
            "😀食べればった",
            "😀安いだったら",
            "😀と",
            "😀たら",
            "😀ばよかった",
            "😀春になったら",
            "😀ますば",
            "😀だなら",
        ] {
            let nrm = n(s);
            let _ = is_unit14_structural_error(&nrm, &[n("書けば")], "", "ba-conditional", "", "");
            let _ =
                is_unit14_structural_error(&nrm, &[n("食べれば")], "", "ba-conditional", "", "");
            let _ = is_unit14_structural_error(
                &nrm,
                &[n("安かったら")],
                "",
                "tara-conditional",
                "",
                "",
            );
            let _ = is_unit14_structural_error(
                &nrm,
                &[n("たら")],
                "request after completion",
                "tara-conditional",
                "",
                "",
            );
            let _ = try_unit14_near_miss(
                &nrm,
                &[n("と")],
                "automatic result",
                "to-conditional",
                "",
                "",
            );
            let _ = try_unit14_near_miss(&nrm, &[n("れば")], "", "ba-conditional", "", "");
        }
        assert!(is_unit14_structural_error(
            &n("😀書くば"),
            &[n("書けば")],
            "",
            "ba-conditional",
            "",
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("😀と"),
            &[n("たら")],
            "request after completion • once you arrive",
            "tara-conditional",
            "",
            ""
        ));
        let (h, cat) = try_unit14_near_miss(
            &n("😀なら"),
            &[n("と")],
            "automatic result",
            "to-conditional",
            "",
            "",
        )
        .expect("emoji nara");
        assert_eq!(cat, "synonym");
        assert!(!h.is_empty());
    }

    #[test]
    fn correct_forms_are_not_structural() {
        for (ans, targets, slug) in [
            ("書けば", vec![n("書けば")], "ba-conditional"),
            ("食べれば", vec![n("食べれば")], "ba-conditional"),
            ("すれば", vec![n("すれば")], "ba-conditional"),
            ("安ければ", vec![n("安ければ")], "ba-conditional"),
            ("よければ", vec![n("よければ")], "ba-conditional"),
            ("安かったら", vec![n("安かったら")], "tara-conditional"),
            ("着いたら", vec![n("着いたら")], "tara-conditional"),
            ("開けたら", vec![n("開けたら")], "tara-conditional"),
            ("学生なら", vec![n("学生なら")], "nara-conditional"),
            ("と", vec![n("と")], "to-conditional"),
            ("たら", vec![n("たら")], "tara-conditional"),
            ("れば", vec![n("れば")], "ba-conditional"),
            ("なら", vec![n("なら")], "nara-conditional"),
        ] {
            assert!(
                !is_unit14_structural_error(&n(ans), &targets, "", slug, "", ""),
                "{ans} must not be structural"
            );
        }
    }

    #[test]
    fn malformed_swaps_are_structural_not_almost_right() {
        for built in [
            "練習すたら",
            "練習すったら",
            "あたら",
            "あなら",
            "行くたら",
            "なるたら",
            "安いければ",
            "春になるたら",
            "帰りたら",
        ] {
            assert!(is_malformed_conditional(built), "{built}");
        }

        assert!(is_unit14_structural_error(
            &n("ったら"),
            &[n("れば")],
            "",
            "ba-conditional",
            "",
            "練習す",
        ));
        assert!(
            try_unit14_near_miss(
                &n("ったら"),
                &[n("れば")],
                "",
                "ba-conditional",
                "",
                "練習す",
            )
            .is_none()
        );

        assert!(is_unit14_structural_error(
            &n("たら"),
            &[n("れば")],
            "",
            "ba-conditional",
            "",
            "時間があ",
        ));
        assert!(is_unit14_structural_error(
            &n("なら"),
            &[n("れば")],
            "",
            "ba-conditional",
            "",
            "時間があ",
        ));

        assert!(is_unit14_structural_error(
            &n("行くたら"),
            &[n("なら")],
            "",
            "nara-conditional",
            "",
            "行く",
        ));
        assert!(
            try_unit14_near_miss(
                &n("行くたら"),
                &[n("なら")],
                "",
                "nara-conditional",
                "",
                "行く",
            )
            .is_none()
        );

        assert!(is_unit14_structural_error(
            &n("安いければ"),
            &[n("安かったら")],
            "",
            "tara-conditional",
            "",
            "",
        ));
        assert!(
            try_unit14_near_miss(
                &n("安いければ"),
                &[n("安かったら")],
                "",
                "tara-conditional",
                "",
                "",
            )
            .is_none()
        );

        assert!(is_unit14_structural_error(
            &n("春になるたら"),
            &[n("春になると")],
            "",
            "to-conditional",
            "",
            "",
        ));
        assert!(
            try_unit14_near_miss(
                &n("春になるたら"),
                &[n("春になると")],
                "automatic",
                "to-conditional",
                "",
                "",
            )
            .is_none()
        );
        assert!(is_unit14_structural_error(
            &n("行くたら"),
            &[n("行くと")],
            "",
            "to-conditional",
            "",
            "",
        ));

        assert!(is_unit14_structural_error(
            &n("帰りたら"),
            &[n("帰ったら")],
            "",
            "tara-conditional",
            "",
            "",
        ));
        assert!(
            try_unit14_near_miss(
                &n("帰りたら"),
                &[n("帰ったら")],
                "",
                "tara-conditional",
                "",
                "",
            )
            .is_none()
        );
    }

    #[test]
    fn masuto_full_form_is_register_on_to_cards() {
        let to = vec![n("と")];
        let (h, cat) = try_unit14_near_miss(
            &n("行きますと"),
            &to,
            "automatic result",
            "to-conditional",
            "",
            "行く",
        )
        .expect("行きますと");
        assert_eq!(cat, "register");
        assert!(h.contains("ますと") || h.contains("polite") || h.contains("register"));

        let naru = vec![n("なると")];
        let (h2, cat2) = try_unit14_near_miss(
            &n("なりますと"),
            &naru,
            "automatic",
            "to-conditional",
            "",
            "",
        )
        .expect("なりますと");
        assert_eq!(cat2, "register");
        assert!(h2.contains("ますと") || h2.contains("register") || h2.contains("polite"));

        assert!(is_unit14_structural_error(
            &n("ますと"),
            &to,
            "",
            "to-conditional",
            "",
            "",
        ));
        assert!(try_unit14_near_miss(&n("ますと"), &to, "", "to-conditional", "", "").is_none());
    }

    #[test]
    fn past_host_nara_no_register_almost_right() {
        // P1-F: plain-past + (の)なら is grammatical register, not Incorrect/typo.
        for (input, target) in [
            ("行ったのなら", "行ったなら"),
            ("行ったんなら", "行ったなら"),
            ("食べたのなら", "食べたなら"),
            ("安かったのなら", "安かったなら"),
            ("😀行ったのなら", "行ったなら"),
        ] {
            let (h, cat) =
                try_unit14_near_miss(&n(input), &[n(target)], "", "nara-conditional", "", "")
                    .unwrap_or_else(|| panic!("{input} on {target} must be AlmostRight register"));
            assert_eq!(cat, "register", "{input}");
            assert!(
                h.contains("のなら") || h.contains("んなら") || h.contains("register"),
                "{input}: {h}"
            );
            assert!(!is_unit14_structural_error(
                &n(input),
                &[n(target)],
                "",
                "nara-conditional",
                "",
                "",
            ));
        }
        // Present noun target: 学生だったのなら is Incorrect (not register).
        assert!(
            try_unit14_near_miss(
                &n("学生だったのなら"),
                &[n("学生なら")],
                "",
                "nara-conditional",
                "",
                "",
            )
            .is_none(),
            "学生だったのなら on present 学生なら must not register"
        );
        // Past noun target: 学生だったのなら on 学生だったなら → register.
        let (_, cat) = try_unit14_near_miss(
            &n("学生だったのなら"),
            &[n("学生だったなら")],
            "",
            "nara-conditional",
            "",
            "",
        )
        .expect("学生だったのなら on past target must be register AlmostRight");
        assert_eq!(cat, "register");
        let (_, cat2) = try_unit14_near_miss(
            &n("学生だったんなら"),
            &[n("学生だったなら")],
            "",
            "nara-conditional",
            "",
            "",
        )
        .expect("学生だったんなら on past target must be register AlmostRight");
        assert_eq!(cat2, "register");
    }

    #[test]
    fn noun_nnara_full_form_is_structural_incorrect() {
        // P1-B remainder: ×学生んなら / ×寿司んなら / ×静かんなら → Incorrect (not typo).
        for (input, target) in [
            ("学生んなら", "学生なら"),
            ("寿司んなら", "寿司なら"),
            ("静かんなら", "静かなら"),
            ("😀学生んなら", "学生なら"),
        ] {
            assert!(
                is_unit14_structural_error(&n(input), &[n(target)], "", "nara-conditional", "", "",),
                "{input}"
            );
            assert!(
                try_unit14_near_miss(&n(input), &[n(target)], "", "nara-conditional", "", "",)
                    .is_none(),
                "{input} must not be AlmostRight"
            );
        }
    }

    #[test]
    fn noun_nano_nara_is_register_almost_right() {
        // P2-1: 寿司なのなら / 学生なのなら / 静かなのなら → register; ×寿司のなら stays Incorrect.
        for (input, target) in [
            ("寿司なのなら", "寿司なら"),
            ("学生なのなら", "学生なら"),
            ("静かなのなら", "静かなら"),
            ("😀寿司なのなら", "寿司なら"),
        ] {
            let (_, cat) =
                try_unit14_near_miss(&n(input), &[n(target)], "", "nara-conditional", "", "")
                    .unwrap_or_else(|| panic!("{input} must be register AlmostRight"));
            assert_eq!(cat, "register", "{input}");
        }
        assert!(is_unit14_structural_error(
            &n("寿司のなら"),
            &[n("寿司なら")],
            "",
            "nara-conditional",
            "",
            "",
        ));
    }

    #[test]
    fn kureba_kana_correct_and_kireba_structural() {
        // P2-2 / P2-3 exercised via grade_answer in srs tests; structural for きれば here.
        assert!(is_unit14_structural_error(
            &n("きれば"),
            &[n("くれば")],
            "",
            "ba-conditional",
            "",
            "",
        ));
        assert!(is_unit14_structural_error(
            &n("きれば"),
            &[n("来れば")],
            "",
            "ba-conditional",
            "",
            "",
        ));
        assert!(is_unit14_structural_error(
            &n("😀きれば"),
            &[n("来れば")],
            "",
            "ba-conditional",
            "",
            "",
        ));
    }
}
