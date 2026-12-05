//! Unit 14 grading: conditionals と / ば / たら / なら (part 1 formation + contrast).
//!
//! Same contract as Unit 11/12/13: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone — the host must match a target. All
//! string surgery goes through `strip_prefix` / `strip_suffix` / `char_indices` /
//! `chars` so multibyte input (emoji, kana, kanji) can never be sliced mid-codepoint.
//!
//! Structural Incorrect (conjugation / formation):
//! - ×書くば / ×食べればった / ×練習するば / ×練習しますば (ば host)
//! - ×安いだったら / ×安くたら / ×着きますたら / ×開けるたら (たら host)
//! - ×学生だなら / ×静かければ (なら / な-adj host)
//! - ×安くたら-style blank fills (`るば` / `ますば` / `ますたら` / `だなら` …)
//! - と on a たら/なら request·volition card (ungrammatical main-clause type)
//!
//! Near-miss AlmostRight:
//! - Grammatical but less-fitting conditional swap (たら on a と automatic card, …)
//! - ばいい / ばよかった on a core ば card (separate patterns — not Correct)
//! - Register polite↔plain left to existing REGISTER_PAIRS machinery

use crate::nlp::is_ichidan_verb_dict;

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

fn hint_suggests_request_or_volition(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("request")
        || h.contains("invitation")
        || h.contains("volition")
        || hint.contains("てください")
        || hint.contains("ください")
        || hint.contains("ませんか")
        || hint.contains("ましょう")
        || hint.contains("しよう")
        || h.contains("if/when + request")
        || h.contains("(if/when + request)")
        || h.contains("once you arrive")
        || h.contains("after completion")
        || h.contains("after arrival")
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
            out.extend(["なれば", "ないば", "なくば"].iter().map(|s| (*s).to_string()));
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
        "のなら" => ["のだなら", "だなら"].iter().map(|s| (*s).to_string()).collect(),
        _ => Vec::new(),
    }
}

fn bad_blank_to_fills(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    if t != "と" {
        return Vec::new();
    }
    ["ますと", "ですと"].iter().map(|s| (*s).to_string()).collect()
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
        if e == 'れ' && (is_ichidan_verb_dict(&dict) || prefix.chars().next_back().is_some_and(|c| {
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
        })) {
            out.push(format!("{prefix}ますば"));
        }
    }
    out
}

fn bad_full_tara_variants(target: &str) -> Vec<String> {
    let t = strip_question_tail(target);
    let mut out = Vec::new();
    if is_bare_tara(t) || !(t.ends_with("たら") || t.ends_with("だら")) {
        return out;
    }

    // い-adj: 安かったら
    if let Some(stem) = t.strip_suffix("かったら") {
        out.push(format!("{stem}いだったら"));
        out.push(format!("{stem}くたら"));
        out.push(format!("{stem}いだら"));
        out.push(format!("{stem}いたら"));
        out.push(format!("{stem}いったら"));
        return out;
    }

    // Noun/な-adj: 雨だったら / 暇だったら
    if let Some(stem) = t.strip_suffix("だったら") {
        out.push(format!("{stem}だたら"));
        out.push(format!("{stem}たら"));
        out.push(format!("{stem}だとたら"));
        return out;
    }

    // Negative past: 飲まなかったら
    if let Some(stem) = t.strip_suffix("なかったら") {
        out.push(format!("{stem}ないたら"));
        out.push(format!("{stem}なくたら"));
        out.push(format!("{stem}ますなかったら"));
        return out;
    }

    // Verb た/だら + ら already in surface: 着いたら / 開けたら / 読んだら
    if let Some(past) = t.strip_suffix('ら') {
        // past is 着いた / 開けた / 読んだ / …
        // Polite leftover: reconstruct masu guess from past is hard; use common slips:
        // ×着きますたら / ×開けるたら (dict+たら) / ×着くたら
        if let Some(stem) = past.strip_suffix('た') {
            // Ichidan / き-group: 開けた / 着い
            out.push(format!("{stem}るたら")); // ×開けるたら when stem=開け
            out.push(format!("{stem}ますたら"));
            // 着い → 着きますたら / 着くたら
            if stem.ends_with('い') {
                let pre = drop_last_char(stem);
                out.push(format!("{pre}きますたら"));
                out.push(format!("{pre}くたら"));
                out.push(format!("{pre}くたら"));
            }
        } else if let Some(stem) = past.strip_suffix('だ') {
            // 読んだ / 遊んだ
            out.push(format!("{stem}むたら"));
            out.push(format!("{stem}ぶたら"));
            out.push(format!("{stem}ぬたら"));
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
        ("なりますと", "なると"),
        ("なりますと", "と"),
    ];
    for &(wrong, correct) in PAIRS {
        let c = super::normalize_jp(correct);
        let w = super::normalize_jp(wrong);
        if targets.iter().any(|t| t == &c || strip_question_tail(t) == correct)
            && matches_exact_or_emoji_prefix(s, &w)
        {
            return true;
        }
    }
    // Dictionary+ば against a godan/ichidan ば target with same prefix host.
    for t in targets {
        let tt = strip_question_tail(t);
        if let Some(stem_e) = tt.strip_suffix('ば').filter(|st| !st.is_empty() && !is_bare_ba_fill(tt))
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
        // Dictionary + たら against …たら target (×開けるたら / ×書くたら).
        if let Some(past_ra) = tt.strip_suffix('ら')
            && (past_ra.ends_with('た') || past_ra.ends_with('だ'))
        {
            if let Some(stem) = past_ra.strip_suffix('た') {
                let dict_tara = format!("{stem}るたら");
                if matches_exact_or_emoji_prefix(s, &dict_tara) {
                    // Only when stem+る looks like ichidan dict, or kanji host.
                    let dict = format!("{stem}る");
                    if is_ichidan_verb_dict(&dict)
                        || stem.chars().any(is_cjk_char)
                        || stem.chars().next_back().is_some_and(|c| {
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
                        })
                    {
                        return true;
                    }
                }
                // ×着きますたら: 着い → 着 + きますたら
                if stem.ends_with('い') {
                    let pre = drop_last_char(stem);
                    let masu_tara = format!("{pre}きますたら");
                    if matches_exact_or_emoji_prefix(s, &masu_tara) {
                        return true;
                    }
                    let dict_ku = format!("{pre}くたら");
                    if matches_exact_or_emoji_prefix(s, &dict_ku) {
                        return true;
                    }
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

fn is_to_on_request_card(norm_in: &str, targets: &[String], hint: &str) -> bool {
    let s = strip_question_tail(norm_in);
    let requestish = hint_suggests_request_or_volition(hint);
    let tara_or_nara = targets_want_tara(targets) || targets_want_nara(targets);
    if !tara_or_nara {
        // Full ungrammatical string even without a conditional target shape:
        // only when input itself is clearly と + request and a target embeds たら/なら.
        return false;
    }

    // Bare と (or emoji+と) on a request/volition たら/なら card → Incorrect.
    if requestish && is_bare_to(s) {
        return true;
    }

    // Full answer is ungrammatical と + request/volition, and card wants たら/なら.
    if looks_like_to_plus_request_clause(s) {
        // Prefer when the target is たら/なら-shaped (blank or full).
        if requestish || targets.iter().any(|t| {
            let tt = strip_question_tail(t);
            is_bare_tara(tt)
                || is_bare_nara(tt)
                || tt.ends_with("たら")
                || tt.ends_with("だら")
                || tt.ends_with("なら")
        }) {
            // If input is itself a well-formed たら/なら answer, do not flag.
            if is_tara_conditional_target(s) || is_nara_conditional_target(s) {
                return false;
            }
            // Must look like …と… rather than …たら…
            if s.contains("たら") || s.contains("だら") || s.contains("なら") {
                return false;
            }
            return true;
        }
    }
    false
}

/// Unit 14 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit14_structural_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    if is_to_on_request_card(norm_in, targets, hint) {
        return true;
    }
    if is_listed_formation_error(norm_in, targets) {
        return true;
    }
    if is_extra_formation_pair(norm_in, targets) {
        return true;
    }
    false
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
    let is_ext = strip_ba_ii(s).is_some() || strip_ba_yokatta(s).is_some() || matches!(
        s,
        "ばいい"
            | "ばよい"
            | "ばいいです"
            | "ばよかった"
            | "ばよかったです"
    );
    if !is_ext {
        return None;
    }
    // Do not treat as Correct; point at the core ば form.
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
) -> Option<(String, &'static str)> {
    // Only grammatical swaps — と + request is handled as structural Incorrect.
    match (target_kind, user_kind) {
        ("to", "tara") => Some((
            if hint_suggests_automatic_to(hint) {
                "Almost! For an automatic seasonal result, と is the usual choice.".into()
            } else {
                "Almost! たら is grammatical, but this sentence wants automatic/habitual と."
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
            "Almost! たら also works as if/when, but this card practices the ば conditional."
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
            if hint_suggests_request_or_volition(hint) {
                Some((
                    "Almost! Before a request or invitation, たら is the natural choice.".into(),
                    "synonym",
                ))
            } else {
                Some((
                    "Almost! ば is grammatical here, but this card practices たら.".into(),
                    "synonym",
                ))
            }
        }
        ("tara", "to") => {
            // Request cards: structural Incorrect (not AlmostRight).
            if hint_suggests_request_or_volition(hint) {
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
            if hint_suggests_request_or_volition(hint) {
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
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);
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

        // Strip conditional endings to compare hosts.
        let strip_cond = |x: &str, kind: &str| -> Option<String> {
            match kind {
                "to" => x.strip_suffix('と').map(|h| h.to_string()),
                "tara" => x
                    .strip_suffix("たら")
                    .or_else(|| x.strip_suffix("だら"))
                    .map(|h| h.to_string()),
                "nara" => x
                    .strip_suffix("のなら")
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

        // Bare blanks: host is empty on both sides — allow swap via kinds alone.
        let bare_pair = (is_bare_to(tt)
            || is_bare_tara(tt)
            || is_bare_nara(tt)
            || is_bare_ba_fill(tt))
            && (is_bare_to(s)
                || is_bare_tara(s)
                || is_bare_nara(s)
                || is_bare_ba_fill(s)
                || matches!(s, "ば" | "れば" | "ければ" | "たら" | "だら" | "なら" | "のなら" | "と"));

        if bare_pair {
            continue; // handled by try_bare_conditional_swap
        }

        let th = strip_cond(tt, tk)?;
        let uh = match uk {
            "tara" => {
                // なったら vs なると → compare なっ vs なる (past vs nonpast).
                let raw = strip_cond(s, "tara")?;
                // Soft match: prefix equality or past/nonpast pair.
                raw
            }
            _ => strip_cond(s, uk)?,
        };

        let hosts_related = {
            let thn = super::normalize_jp(&th);
            let uhn = super::normalize_jp(&uh);
            if thn == uhn {
                true
            } else if uk == "tara" && tk == "to" {
                // なると ↔ なったら: tara host なっ + た-ish vs なる
                thn.strip_suffix('る') == uhn.strip_suffix('っ')
                    || thn.strip_suffix('る') == Some(uhn.as_str())
                    || uhn.strip_suffix('っ').is_some_and(|u| thn.starts_with(u))
                    || thn.starts_with(&uhn)
                    || uhn.starts_with(&thn)
            } else if uk == "ba" && tk == "to" {
                // なれば ↔ なると
                thn == format!("{uhn}")
                    || thn.strip_suffix('る') == uhn.strip_suffix('る')
                    || thn == uhn
            } else {
                thn.starts_with(&uhn)
                    || uhn.starts_with(&thn)
                    || (thn.chars().next() == uhn.chars().next()
                        && thn.chars().count().abs_diff(uhn.chars().count()) <= 2)
            }
        };

        if hosts_related {
            return short_or_full_swap_hint(uk, tk, "");
        }
    }
    None
}

fn try_bare_conditional_swap(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);
    // Normalize ba fills: れば/ければ/えば… all count as ba.
    let user_kind = if is_bare_to(s) || s == "と" {
        "to"
    } else if is_bare_tara(s) || matches!(s, "たら" | "だら") {
        "tara"
    } else if is_bare_nara(s) {
        "nara"
    } else if is_bare_ba_fill(s) || s == "ば" {
        "ba"
    } else {
        return None;
    };

    let mut target_kind = None;
    for t in targets {
        let tt = strip_question_tail(t);
        if is_bare_to(tt) || is_to_conditional_target(tt) && tt.chars().count() <= 3 {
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
    // Also: full-form-only targets still allow bare opposite as near-miss when card
    // family is clear from targets.
    if target_kind.is_none() {
        if targets_want_to(targets) && !targets_want_tara(targets) && !targets_want_ba(targets) {
            target_kind = Some("to");
        } else if targets_want_tara(targets)
            && !targets_want_to(targets)
            && !targets_want_ba(targets)
            && !targets_want_nara(targets)
        {
            target_kind = Some("tara");
        } else if targets_want_ba(targets)
            && !targets_want_to(targets)
            && !targets_want_tara(targets)
        {
            target_kind = Some("ba");
        } else if targets_want_nara(targets)
            && !targets_want_to(targets)
            && !targets_want_tara(targets)
        {
            target_kind = Some("nara");
        }
    }
    let tk = target_kind?;
    if tk == user_kind {
        return None;
    }
    short_or_full_swap_hint(user_kind, tk, hint)
}

/// Unit 14 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
pub(super) fn try_unit14_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<(String, &'static str)> {
    if is_unit14_structural_error(norm_in, targets, hint) {
        return None;
    }
    if let Some(r) = try_ba_extended_pattern_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_bare_conditional_swap(norm_in, targets, hint) {
        return Some(r);
    }
    if let Some(r) = same_host_conditional_swap(norm_in, targets) {
        // Re-check request+と (should already be structural).
        if is_to_on_request_card(norm_in, targets, hint) {
            return None;
        }
        // Refresh hint with card hint text when target is と automatic.
        if targets_want_to(targets)
            && conditional_kind(strip_question_tail(norm_in)) == Some("tara")
        {
            return short_or_full_swap_hint("tara", "to", hint).or(Some(r));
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
        assert!(is_unit14_structural_error(&n("書くば"), &kakeba, ""));
        assert!(is_unit14_structural_error(&n("書きますば"), &kakeba, ""));
        assert!(try_unit14_near_miss(&n("書くば"), &kakeba, "").is_none());

        let tabereba = vec![n("食べれば")];
        assert!(is_unit14_structural_error(&n("食べればった"), &tabereba, ""));
        assert!(is_unit14_structural_error(&n("食べるば"), &tabereba, ""));

        let sureba = vec![n("すれば")];
        assert!(is_unit14_structural_error(&n("するば"), &sureba, ""));
        assert!(is_unit14_structural_error(&n("しますば"), &sureba, ""));
        assert!(is_unit14_structural_error(&n("練習するば"), &sureba, ""));
        assert!(is_unit14_structural_error(&n("練習しますば"), &sureba, ""));

        let renshuu = vec![n("練習すれば")];
        assert!(is_unit14_structural_error(&n("練習するば"), &renshuu, ""));
        assert!(is_unit14_structural_error(&n("練習しますば"), &renshuu, ""));

        let yasukereba = vec![n("安ければ")];
        assert!(is_unit14_structural_error(&n("安いば"), &yasukereba, ""));
        assert!(is_unit14_structural_error(&n("安くば"), &yasukereba, ""));

        let yokereba = vec![n("よければ")];
        assert!(is_unit14_structural_error(&n("いければ"), &yokereba, ""));
    }

    #[test]
    fn formation_tara_nara_errors_are_structural() {
        let yasukattara = vec![n("安かったら")];
        assert!(is_unit14_structural_error(
            &n("安いだったら"),
            &yasukattara,
            ""
        ));
        assert!(is_unit14_structural_error(&n("安くたら"), &yasukattara, ""));

        let tsuitara = vec![n("着いたら")];
        assert!(is_unit14_structural_error(
            &n("着きますたら"),
            &tsuitara,
            ""
        ));

        let aketara = vec![n("開けたら")];
        assert!(is_unit14_structural_error(&n("開けるたら"), &aketara, ""));

        let gakusei = vec![n("学生なら")];
        assert!(is_unit14_structural_error(&n("学生だなら"), &gakusei, ""));

        let shizuka = vec![n("静かなら")];
        assert!(is_unit14_structural_error(&n("静かければ"), &shizuka, ""));
        let shizuka2 = vec![n("静かであれば")];
        assert!(is_unit14_structural_error(
            &n("静かければ"),
            &shizuka2,
            ""
        ));
    }

    #[test]
    fn blank_fill_formation_errors() {
        let reba = vec![n("れば")];
        assert!(is_unit14_structural_error(&n("るば"), &reba, ""));
        assert!(is_unit14_structural_error(&n("ますば"), &reba, ""));
        assert!(is_unit14_structural_error(&n("するば"), &reba, ""));

        let kereba = vec![n("ければ")];
        assert!(is_unit14_structural_error(&n("いば"), &kereba, ""));
        assert!(is_unit14_structural_error(&n("くば"), &kereba, ""));

        let tara = vec![n("たら")];
        assert!(is_unit14_structural_error(&n("ますたら"), &tara, ""));
        assert!(is_unit14_structural_error(&n("るたら"), &tara, ""));

        let nara = vec![n("なら")];
        assert!(is_unit14_structural_error(&n("だなら"), &nara, ""));
    }

    #[test]
    fn to_plus_request_is_incorrect_not_almost_right() {
        let tara = vec![n("たら")];
        let hint = "request after completion • once you arrive";
        assert!(is_unit14_structural_error(&n("と"), &tara, hint));
        assert!(try_unit14_near_miss(&n("と"), &tara, hint).is_none());

        let full = n("行くと早く行ってください");
        let nara = vec![n("なら")];
        let hint2 = "(if that's the plan) • if you're going, go early";
        assert!(is_unit14_structural_error(&full, &nara, hint2));
        assert!(try_unit14_near_miss(&full, &nara, hint2).is_none());

        // Discovery たら card: bare と can be AlmostRight (shared discovery), not structural.
        let discovery = "past discovery • when I opened";
        assert!(!is_unit14_structural_error(&n("と"), &tara, discovery));
    }

    #[test]
    fn grammatical_cross_conditional_almost_right() {
        let to = vec![n("と")];
        let (h, cat) = try_unit14_near_miss(
            &n("たら"),
            &to,
            "automatic result • when spring comes",
        )
        .expect("たら on と card");
        assert_eq!(cat, "synonym");
        assert!(
            h.contains('と') || h.contains("automatic") || h.contains("seasonal"),
            "hint={h}"
        );

        // Full: 春になったら on 春になると
        let haru_to = vec![n("春になると")];
        let (h2, cat2) =
            try_unit14_near_miss(&n("春になったら"), &haru_to, "automatic seasonal result")
                .expect("full tara on to");
        assert_eq!(cat2, "synonym");
        assert!(h2.contains('と') || h2.contains("automatic") || h2.contains("たら"));

        // ば card + たら
        let reba = vec![n("れば")];
        let (_, cat3) = try_unit14_near_miss(&n("たら"), &reba, "general result")
            .expect("tara on ba");
        assert_eq!(cat3, "synonym");
    }

    #[test]
    fn ba_yokatta_and_ba_ii_not_correct_on_ba_cards() {
        let reba = vec![n("れば")];
        let (h, cat) =
            try_unit14_near_miss(&n("ばよかった"), &reba, "general result").expect("ba yokatta");
        assert_eq!(cat, "synonym");
        assert!(h.contains("ばいい") || h.contains("ばよかった") || h.contains("core"));
        assert!(!is_unit14_structural_error(&n("ばよかった"), &reba, ""));

        let kakeba = vec![n("書けば")];
        let (h2, _) =
            try_unit14_near_miss(&n("書けばよかった"), &kakeba, "").expect("full ba yokatta");
        assert!(h2.contains("ばよかった") || h2.contains("core") || h2.contains("ばいい"));

        let (h3, _) = try_unit14_near_miss(&n("ばいい"), &reba, "").expect("ba ii");
        assert!(h3.contains("ばいい") || h3.contains("core"));
    }

    #[test]
    fn ending_alone_does_not_false_positive_unrelated_targets() {
        // Bare ば against an unrelated volitional target must not fire Unit 14.
        let ikou = vec![n("行こう")];
        assert!(!is_unit14_structural_error(&n("ば"), &ikou, ""));
        assert!(!is_unit14_structural_error(&n("書くば"), &ikou, ""));
        assert!(try_unit14_near_miss(&n("たら"), &ikou, "").is_none());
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
            let _ = is_unit14_structural_error(&nrm, &[n("書けば")], "");
            let _ = is_unit14_structural_error(&nrm, &[n("食べれば")], "");
            let _ = is_unit14_structural_error(&nrm, &[n("安かったら")], "");
            let _ = is_unit14_structural_error(
                &nrm,
                &[n("たら")],
                "request after completion",
            );
            let _ = try_unit14_near_miss(&nrm, &[n("と")], "automatic result");
            let _ = try_unit14_near_miss(&nrm, &[n("れば")], "");
        }
        assert!(is_unit14_structural_error(
            &n("😀書くば"),
            &[n("書けば")],
            ""
        ));
        assert!(is_unit14_structural_error(
            &n("😀と"),
            &[n("たら")],
            "request after completion • once you arrive"
        ));
        let (h, cat) =
            try_unit14_near_miss(&n("😀たら"), &[n("と")], "automatic result").expect("emoji tara");
        assert_eq!(cat, "synonym");
        assert!(!h.is_empty());
    }

    #[test]
    fn correct_forms_are_not_structural() {
        for (ans, targets) in [
            ("書けば", vec![n("書けば")]),
            ("食べれば", vec![n("食べれば")]),
            ("すれば", vec![n("すれば")]),
            ("安ければ", vec![n("安ければ")]),
            ("よければ", vec![n("よければ")]),
            ("安かったら", vec![n("安かったら")]),
            ("着いたら", vec![n("着いたら")]),
            ("開けたら", vec![n("開けたら")]),
            ("学生なら", vec![n("学生なら")]),
            ("と", vec![n("と")]),
            ("たら", vec![n("たら")]),
            ("れば", vec![n("れば")]),
            ("なら", vec![n("なら")]),
        ] {
            assert!(
                !is_unit14_structural_error(&n(ans), &targets, ""),
                "{ans} must not be structural"
            );
        }
    }
}
