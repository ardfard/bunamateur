//! Unit 17 grading:
//! Part 1: 〜ために (`tame-ni`), 〜ように (`you-ni-purpose`), 〜ようにする (`you-ni-suru`),
//! and `contrast-tame-youni`.
//! Part 2: 〜までに (`made-ni`), 〜やすい / 〜にくい (`yasui-nikui`), 〜方 (`kata`),
//! 〜のに (`noni`), 〜のような / 〜のように (`no-you-na`), 〜ことがある (`koto-ga-aru-sometimes`),
//! and `contrast-made-madeni`.
//!
//! Strictly gated on `is_unit17_slug(grammar_slug)` so Units 1–16 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`.

/// All Unit 17 (Part 1 + Part 2) grammar slugs.
const UNIT17_SLUGS: &[&str] = &[
    "tame-ni",
    "you-ni-purpose",
    "you-ni-suru",
    "contrast-tame-youni",
    "made-ni",
    "yasui-nikui",
    "kata",
    "noni",
    "no-you-na",
    "koto-ga-aru-sometimes",
    "contrast-made-madeni",
];

fn is_unit17_slug(slug: &str) -> bool {
    UNIT17_SLUGS.contains(&slug)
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

fn tense_msg(user_was_present: bool) -> (String, &'static str) {
    let msg = if user_was_present {
        "Almost! Check the tense — this sentence needs the past form."
    } else {
        "Almost! Check the tense — this sentence needs the non-past (present/future) form."
    };
    (msg.into(), "tense")
}

fn polarity_msg(user_was_affirmative: bool) -> (String, &'static str) {
    let msg = if user_was_affirmative {
        "Almost! Check polarity — this sentence needs the negative form."
    } else {
        "Almost! Check polarity — this sentence needs the affirmative form."
    };
    (msg.into(), "polarity")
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

fn after_is_clause_or_sentence_end(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    after_is_sentence_end(trimmed) || trimmed.starts_with(['、', ','])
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

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit17_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit17_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

/// `normalize_jp` folds kanji 方 → ほう, so mixed-script answers like 書きかた never
/// equal target 書き方 (→書きほう). On `kata` cards only, treat a trailing ほう/かた
/// as the same reading before Correct comparison. Stem must still match (wrong verbs fail).
fn fold_kata_hou_kata_suffix(s: &str) -> String {
    if let Some(stem) = s.strip_suffix("ほう") {
        format!("{stem}\u{0}kata")
    } else if let Some(stem) = s.strip_suffix("かた") {
        format!("{stem}\u{0}kata")
    } else {
        s.to_string()
    }
}

/// Strip decorative prefix + the same punct/whitespace / kana fold as `normalize_jp`,
/// but do **not** fold kanji (so typed 方 stays 方; typed ほう stays ほう).
fn strip_raw_for_kata_ending_check(user_input: &str) -> String {
    strip_decorative_prefix(user_input)
        .trim()
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '。' | '、' | '！' | '？' | '.' | ',' | '!' | '?' | '〜' | '～' | '「' | '」'
                )
        })
        .map(|c| {
            let code = c as u32;
            if (0x30A1..=0x30F6).contains(&code) {
                char::from_u32(code - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect::<String>()
        .to_lowercase()
}

/// True when raw input (before 方→ほう fold) ends with the accepted 〜方 spellings.
/// Typed kana ほう is the wrong reading for this grammar and must stay Incorrect.
pub(super) fn raw_ends_with_kata_方_or_kata(user_input: &str) -> bool {
    let raw = strip_raw_for_kata_ending_check(user_input);
    raw.ends_with('方') || raw.ends_with("かた")
}

/// Typed trailing ほう on a `kata` card (wrong reading; must not typo-AlmostRight vs 方).
pub(super) fn raw_ends_with_typed_hou(user_input: &str) -> bool {
    strip_raw_for_kata_ending_check(user_input).ends_with("ほう")
}

/// Accept trailing かた ↔ 方 on `kata` cards only when the **raw** input ends with
/// `方` or `かた` (never typed `ほう`, which `normalize_jp` would otherwise equate to 方).
pub(super) fn try_unit17_kata_hou_kata_correct(
    user_input: &str,
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if grammar_slug != "kata" {
        return None;
    }
    if !raw_ends_with_kata_方_or_kata(user_input) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || strip_kata_suffix(s).is_none() {
        return None;
    }
    let folded_in = fold_kata_hou_kata_suffix(s);
    targets
        .iter()
        .find(|t| fold_kata_hou_kata_suffix(t) == folded_in)
        .cloned()
}

/// ことも / こともあります / こともあった / こともありました is Correct on dictionary
/// ことがある cards (same tense/register). も adds "there are also times when", which
/// fits this pattern — always Correct, never AlmostRight[synonym].
/// た-form hosts stay Incorrect via `is_koto_ga_aru_sometimes_structural_error`.
pub(super) fn try_unit17_koto_mo_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if grammar_slug != "koto-ga-aru-sometimes" {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let in_f = parse_koto_sometimes_form(s)?;
    targets.iter().find_map(|t| {
        let tf = parse_koto_sometimes_form(t)?;
        if tf == in_f { Some(t.clone()) } else { None }
    })
}

// ---------------------------------------------------------------------------
// 1. 〜ようにする (`you-ni-suru`) parsing & structural checks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct YouNiSuruForm {
    te_iru: bool,
    polite: bool,
    past: bool,
    neg: bool,
}

fn parse_you_ni_suru_form(s: &str) -> Option<YouNiSuruForm> {
    let f = match s {
        "ようにする" => YouNiSuruForm {
            te_iru: false,
            polite: false,
            past: false,
            neg: false,
        },
        "ようにします" => YouNiSuruForm {
            te_iru: false,
            polite: true,
            past: false,
            neg: false,
        },
        "ようにした" => YouNiSuruForm {
            te_iru: false,
            polite: false,
            past: true,
            neg: false,
        },
        "ようにしました" => YouNiSuruForm {
            te_iru: false,
            polite: true,
            past: true,
            neg: false,
        },
        "ようにしている" => YouNiSuruForm {
            te_iru: true,
            polite: false,
            past: false,
            neg: false,
        },
        "ようにしています" => YouNiSuruForm {
            te_iru: true,
            polite: true,
            past: false,
            neg: false,
        },
        "ようにしていた" => YouNiSuruForm {
            te_iru: true,
            polite: false,
            past: true,
            neg: false,
        },
        "ようにしていました" => YouNiSuruForm {
            te_iru: true,
            polite: true,
            past: true,
            neg: false,
        },
        "ようにしない" => YouNiSuruForm {
            te_iru: false,
            polite: false,
            past: false,
            neg: true,
        },
        "ようにしません" => YouNiSuruForm {
            te_iru: false,
            polite: true,
            past: false,
            neg: true,
        },
        "ようにしなかった" => YouNiSuruForm {
            te_iru: false,
            polite: false,
            past: true,
            neg: true,
        },
        "ようにしませんでした" => YouNiSuruForm {
            te_iru: false,
            polite: true,
            past: true,
            neg: true,
        },
        _ => return None,
    };
    Some(f)
}

fn is_you_ni_suru_structural_error(s: &str, before: &str, after: &str) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if s.starts_with("にする") {
        return true;
    }
    if s.contains("ようにに") || s.contains("ようのに") {
        return true;
    }
    if matches!(
        s,
        "よう"
            | "ように"
            | "ようにす"
            | "ようにし"
            | "ようにしま"
            | "ようにしてい"
            | "ようにしっ"
            | "ために"
            | "ため"
            | "ようだ"
            | "ようです"
    ) {
        return true;
    }
    // Missing に: ×ようする / ×ようします / ×ようしている / ×ようしています / ×ようした / ×ようしました...
    for missing_ni in [
        "ようする",
        "ようします",
        "ようした",
        "ようしました",
        "ようしている",
        "ようしています",
        "ようしていた",
        "ようしていました",
        "ようしない",
        "ようしません",
        "ようしなかった",
        "ようしませんでした",
        "ようして",
        "ようしてください",
        "ようして下さい",
        "ようしよう",
        "ようしましょう",
        "ようしないで",
    ] {
        if s == missing_ni || s.ends_with(missing_ni) {
            return true;
        }
    }
    // Godan しる errors: ×ようにしる / ×ようにしります / ×ようにしっています / ×ようにしった ...
    for bad_shiru in [
        "ようにしります",
        "ようにしっています",
        "ようにしっている",
        "ようにしっていた",
        "ようにしっていました",
        "ようにしる",
        "ようにしった",
        "ようにしりました",
        "ようにしらない",
        "ようにしりません",
        "ようにしらなかった",
        "ようにしりませんでした",
        "ようにしって",
        "ようにしってください",
    ] {
        if s == bad_shiru || s.ends_with(bad_shiru) {
            return true;
        }
    }
    // ます / て / た attached before ように… (e.g. ×食べますようにする / ×食べてようにする / ×食べたようにする)
    let combined = format!("{before}{s}");
    if [
        "ますように",
        "ましたように",
        "ませんように",
        "てように",
        "でように",
        "たように",
        "だように",
    ]
    .iter()
    .any(|bad| combined.contains(bad))
    {
        return true;
    }
    // Double negative on ない-host (e.g. 遅刻しない + ようにしません)
    if before.ends_with("ない") && parse_you_ni_suru_form(s).is_some_and(|f| f.neg) {
        return true;
    }
    false
}

fn try_you_ni_suru_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if is_you_ni_suru_structural_error(s, before, after) {
        return None;
    }
    if matches!(
        s,
        "ことにする"
            | "ことにします"
            | "ことにしました"
            | "ことにした"
            | "ことにしている"
            | "ことにしています"
    ) {
        return Some((
            "Almost! 〜ことにする is a one-time decision; 〜ようにする stresses conscious effort / building a habit.".into(),
            "synonym",
        ));
    }
    if matches!(
        s,
        "ようになる"
            | "ようになります"
            | "ようになった"
            | "ようになりました"
            | "ようになっている"
            | "ようになっています"
    ) {
        return Some((
            "Almost! 〜ようになる expresses natural/gradual change or ability; 〜ようにする means making a deliberate effort.".into(),
            "synonym",
        ));
    }
    let in_f = parse_you_ni_suru_form(s)?;
    let target_forms: Vec<YouNiSuruForm> = targets
        .iter()
        .filter_map(|t| parse_you_ni_suru_form(t))
        .collect();
    if target_forms.is_empty() {
        return None;
    }
    if target_forms.iter().all(|tf| tf.neg != in_f.neg) {
        return Some(polarity_msg(!in_f.neg));
    }
    if target_forms.iter().all(|tf| tf.past != in_f.past) {
        return Some(tense_msg(!in_f.past));
    }
    if target_forms.iter().all(|tf| tf.te_iru != in_f.te_iru) {
        let msg = if in_f.te_iru {
            "Almost! 〜ようにしている describes an ongoing habit you already maintain; this sentence wants the resolution / general effort form 〜ようにする."
        } else {
            "Almost! 〜ようにする is a resolution or general effort; 〜ようにしている highlights an ongoing daily habit."
        };
        return Some((msg.into(), "synonym"));
    }
    if target_forms.iter().all(|tf| tf.polite != in_f.polite) {
        return Some(register_msg(in_f.polite));
    }
    None
}

// ---------------------------------------------------------------------------
// 2. 〜ために / 〜ように (purpose) & `contrast-tame-youni`
// ---------------------------------------------------------------------------

fn godan_potential_dict_form(surface: &str) -> Option<String> {
    let mut chars: Vec<char> = surface.chars().collect();
    let last = chars.pop()?;
    if last != 'る' {
        return None;
    }
    let e_ch = chars.pop()?;
    let u_ch = match e_ch {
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
    };
    chars.push(u_ch);
    Some(chars.into_iter().collect())
}

fn clean_kana_boundary(chars: &[char], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let prev = chars[idx - 1];
    !('\u{3040}'..='\u{309f}').contains(&prev)
        || matches!(
            prev,
            'は' | 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も' | 'の'
        )
}

fn is_potential_or_non_volitional_or_negative_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if host.ends_with("ない") || host.ends_with("なかった") {
        return true;
    }
    if host.ends_with("できる") || host.ends_with("出来る") {
        return true;
    }
    let hchars: Vec<char> = host.chars().collect();
    for verb in [
        "聞こえる",
        "きこえる",
        "見える",
        "みえる",
        "冷める",
        "さめる",
        "分かる",
        "わかる",
        "治る",
        "なおる",
        "直る",
        "座れる",
        "すわれる",
        "会える",
        "あえる",
    ] {
        if let Some(head) = host.strip_suffix(verb) {
            let head_len = head.chars().count();
            if verb.chars().any(is_cjk_char)
                || clean_kana_boundary(&hchars, head_len)
                || (head_len > 0 && is_cjk_char(hchars[head_len - 1]))
            {
                return true;
            }
        }
    }
    if let Some(stem) = host.strip_suffix("られる") {
        let schars: Vec<char> = stem.chars().collect();
        for len in 1..=5.min(schars.len()) {
            let start = schars.len() - len;
            let cand: String = schars[start..].iter().collect();
            let boundary_ok = cand.chars().any(is_cjk_char) || clean_kana_boundary(&schars, start);
            if boundary_ok
                && (crate::nlp::is_ichidan_verb_dict(&format!("{cand}る"))
                    || matches!(cand.as_str(), "来" | "こ" | "見" | "み" | "食べ" | "たべ"))
            {
                return true;
            }
        }
    }
    if host.ends_with('る') {
        for len in 3..=6.min(hchars.len()) {
            let start = hchars.len() - len;
            let cand: String = hchars[start..].iter().collect();
            let boundary_ok = cand.chars().any(is_cjk_char) || clean_kana_boundary(&hchars, start);
            if !boundary_ok {
                continue;
            }
            if crate::nlp::is_ichidan_verb_dict(&cand) || crate::nlp::is_godan_verb_dict(&cand) {
                continue;
            }
            if let Some(dict) = godan_potential_dict_form(&cand)
                && crate::nlp::is_godan_verb_dict(&dict)
            {
                return true;
            }
        }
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

fn ends_with_bare_noun_without_no(host: &str) -> bool {
    if host.is_empty()
        || host.ends_with('の')
        || host.ends_with("ない")
        || host.ends_with('た')
        || host.ends_with('だ')
        || host.ends_with('て')
        || host.ends_with('で')
        || ends_with_u_row(host)
    {
        return false;
    }
    if let Some(last) = host.chars().next_back() {
        if matches!(
            last,
            'は' | 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も' | '、' | '。'
        ) {
            return false;
        }
        if is_cjk_char(last) || ('\u{30a0}'..='\u{30ff}').contains(&last) {
            return true;
        }
    }
    let hchars: Vec<char> = host.chars().collect();
    (2..=6.min(hchars.len())).any(|len| {
        let start = hchars.len() - len;
        let cand: String = hchars[start..].iter().collect();
        clean_kana_boundary(&hchars, start) && crate::nlp::is_non_i_adj_word(&cand)
    })
}

fn strip_tame_suffix(s: &str) -> Option<(&str, &str)> {
    for suf in ["ために", "ためです", "ためだ", "ための", "ため"] {
        if let Some(host) = s.strip_suffix(suf) {
            return Some((host, suf));
        }
    }
    None
}

fn verb_stem_from_target(t: &str) -> Option<&str> {
    let base = t
        .strip_suffix("ように")
        .or_else(|| t.strip_suffix("ために"))
        .or_else(|| t.strip_suffix("ため"))?;
    if base.is_empty() { None } else { Some(base) }
}

fn verb_hosts_compatible_for_near_miss(in_host: &str, target: &str, in_is_you_ni: bool) -> bool {
    let Some(t_host) = verb_stem_from_target(target) else {
        return false;
    };
    if in_host == t_host {
        return true;
    }
    if let Some(noun) = in_host.strip_suffix("する")
        && t_host == format!("{noun}できる")
    {
        return true;
    }
    in_is_you_ni
        && (target.ends_with("ために") || target.ends_with("ため"))
        && godan_potential_dict_form(in_host).is_some_and(|dict| dict == t_host)
}

fn is_purpose_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    let card_expects_verb_in_blank = !targets
        .iter()
        .any(|t| matches!(t.as_str(), "ために" | "ため" | "ように"));

    // Particle / connector stacks & misplaced modifier/predicate forms
    if matches!(
        s,
        "ためのに" | "ためにで" | "ためで" | "ためにだ" | "ためにです" | "ようにで" | "ようにだ"
    ) || s.ends_with("ためのに")
        || s.ends_with("ためにで")
        || s.ends_with("ためにだ")
        || s.ends_with("ためにです")
        || s.ends_with("ようにで")
        || s.ends_with("ようにだ")
    {
        return true;
    }
    if (s == "ための" || s.ends_with("ための"))
        && (raw_after.is_empty() || raw_after.starts_with(['、', ',', '。', '！', '？']))
    {
        return true;
    }
    if (s == "ためだ" || s == "ためです" || s.ends_with("ためだ") || s.ends_with("ためです"))
        && (!after_is_sentence_end(raw_after) || targets.iter().all(|t| t == "ために"))
    {
        return true;
    }

    // Doubled の (`健康の` + `のために`) or の inserted after a verb (`働く` + `のために` / `忘れない` + `のために`)
    if before.ends_with('の') && s.starts_with('の') {
        return true;
    }
    if s.starts_with('の')
        && !before.is_empty()
        && !before.ends_with('の')
        && (ends_with_u_row(before)
            || before.ends_with('た')
            || before.ends_with('だ')
            || before.ends_with("ない")
            || before.ends_with("なかった"))
    {
        return true;
    }
    if let Some((host, _)) = strip_tame_suffix(s)
        && let Some(verb_before_no) = host.strip_suffix('の')
        && (ends_with_u_row(verb_before_no)
            || verb_before_no.ends_with('た')
            || verb_before_no.ends_with('だ')
            || verb_before_no.ends_with("ない")
            || verb_before_no.ends_with("なかった"))
    {
        return true;
    }

    // `にするために` / `にために` / `にように` stacks after verb hosts (`忘れない` + `にするために`)
    if (s.starts_with("にする") || s.starts_with("にため") || s.starts_with("によう"))
        && !before.is_empty()
        && (before.ends_with("ない")
            || before.ends_with("なかった")
            || ends_with_u_row(before)
            || before.ends_with('た')
            || before.ends_with('だ'))
    {
        return true;
    }

    // Garbage `るように` / `ないように` / `るために` / `ないために` attached after already-conjugated host
    if !card_expects_verb_in_blank
        && (ends_with_u_row(before) || before.ends_with("ない") || before.ends_with("なかった"))
        && (s.starts_with("るよう")
            || s.starts_with("ないよう")
            || s.starts_with("るため")
            || s.starts_with("ないため"))
    {
        return true;
    }

    // Noun + の + ように ("like N", never purpose!)
    if before.ends_with('の') && (s == "ように" || s.starts_with("よう")) {
        return true;
    }
    if let Some(before_you) = s
        .strip_suffix("ように")
        .or_else(|| s.strip_suffix("ような"))
        .or_else(|| s.strip_suffix("ようだ"))
        .or_else(|| s.strip_suffix("ようです"))
        .or_else(|| s.strip_suffix("よう"))
        && before_you.ends_with('の')
    {
        return true;
    }

    // Bare connector / malformed fragment on a verb-in-blank card
    if card_expects_verb_in_blank
        && matches!(
            s,
            "ために"
                | "ため"
                | "ように"
                | "よう"
                | "ような"
                | "ようだ"
                | "ようです"
                | "ようで"
                | "ますように"
                | "てように"
                | "ますために"
                | "てために"
        )
    {
        return true;
    }

    // Wrong tail on purpose card (`よう` without `に`, `ような`, `ようだ`, `ようです`, `ようにする`, etc.)
    if s == "よう"
        || s == "ような"
        || s == "ようで"
        || s == "ようだ"
        || s == "ようです"
        || s.ends_with("よう")
        || s.ends_with("ような")
        || s.ends_with("ようで")
        || s.ends_with("ようだ")
        || s.ends_with("ようです")
        || s.ends_with("ようにする")
        || s.ends_with("ようにします")
        || s.ends_with("ようになる")
        || s.ends_with("ようになります")
    {
        return true;
    }

    // Combined context + learner fill checks
    let combined = format!("{before}{s}");

    if let Some((host, _)) = strip_tame_suffix(&combined) {
        if host.is_empty() {
            return true;
        }
        if let Some(pre) = host
            .strip_suffix("にする")
            .or_else(|| host.strip_suffix('に'))
            && (pre.ends_with("ない")
                || pre.ends_with("なかった")
                || ends_with_u_row(pre)
                || pre.ends_with('た')
                || pre.ends_with('だ'))
        {
            return true;
        }
        // Missing の after noun (`健康ために`)
        if ends_with_bare_noun_without_no(host) {
            return true;
        }
        // Potential / non-volitional / negative + ために (`聞こえるために`, `冷めないために`, `見える`+`ために`)
        if is_potential_or_non_volitional_or_negative_host(host) {
            return true;
        }
        // ます-form / て-form / truncated stem before ために
        if host.ends_with("ます")
            || host.ends_with("ました")
            || host.ends_with("ません")
            || host.ends_with("ませんでした")
            || host.ends_with('て')
            || host.ends_with('で')
        {
            return true;
        }
        if !(host.ends_with('の')
            || ends_with_u_row(host)
            || host.ends_with('た')
            || host.ends_with('だ'))
        {
            return true;
        }
        if card_expects_verb_in_blank && (host.ends_with('た') || host.ends_with('だ')) {
            return true;
        }
        if card_expects_verb_in_blank
            && let Some((in_host, _)) = strip_tame_suffix(s)
            && !targets
                .iter()
                .any(|t| verb_hosts_compatible_for_near_miss(in_host, t, false))
        {
            return true;
        }
    }

    if let Some(host) = combined.strip_suffix("ように") {
        if host.is_empty() || host.ends_with('の') {
            return true;
        }
        if let Some(pre) = host
            .strip_suffix("にする")
            .or_else(|| host.strip_suffix('に'))
            && (pre.ends_with("ない")
                || pre.ends_with("なかった")
                || ends_with_u_row(pre)
                || pre.ends_with('た')
                || pre.ends_with('だ'))
        {
            return true;
        }
        if host.ends_with("ます") && !after_is_sentence_end(raw_after) {
            return true;
        }
        if host.ends_with("ました")
            || host.ends_with("ません")
            || host.ends_with("ませんでした")
            || host.ends_with('て')
            || host.ends_with('で')
            || host.ends_with('た')
            || host.ends_with('だ')
        {
            return true;
        }
        if !(ends_with_u_row(host)
            || host.ends_with("ない")
            || (host.ends_with("ます") && after_is_sentence_end(raw_after)))
        {
            return true;
        }
        if card_expects_verb_in_blank
            && let Some(in_host) = s.strip_suffix("ように")
            && !targets
                .iter()
                .any(|t| verb_hosts_compatible_for_near_miss(in_host, t, true))
        {
            return true;
        }
    }

    false
}

fn try_purpose_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> Option<(String, &'static str)> {
    if is_purpose_structural_error(s, targets, before, after, raw_after) {
        return None;
    }

    let tame_after_ok = after_is_clause_or_sentence_end(raw_after)
        || (!after.starts_with(['に', 'の', 'で', 'だ']) && !after.starts_with("です"));

    // Bare `ため` on cards expecting `ために` (when `ため` is not already an alt)
    if s == "ため"
        && targets.iter().any(|t| t == "ために")
        && !targets.iter().any(|t| t == "ため")
        && tame_after_ok
    {
        return Some((
            "Almost! Dropping に after ため is sometimes seen in formal writing, but standard purpose/beneficiary uses ために.".into(),
            "grammar",
        ));
    }
    if let Some(host) = s.strip_suffix("ため")
        && targets.iter().any(|t| t == &format!("{host}ために"))
        && tame_after_ok
    {
        return Some((
            "Almost! Dropping に after ため is sometimes seen in formal writing, but standard purpose/beneficiary uses ために.".into(),
            "grammar",
        ));
    }

    let youni_after_ok = after_is_clause_or_sentence_end(raw_after)
        || (!after.starts_with(['に', 'で', 'だ'])
            && !after.starts_with("です")
            && !after.starts_with("する")
            && !after.starts_with("します")
            && !after.starts_with("なる")
            && !after.starts_with("なります"));

    // Bare `ように` on a volitional-verb card expecting `ために`
    if s == "ように"
        && targets.iter().any(|t| t == "ために")
        && !before.ends_with('の')
        && ends_with_u_row(before)
        && !is_potential_or_non_volitional_or_negative_host(before)
        && youni_after_ok
    {
        return Some((
            "Almost! 〜ために fits controllable actions by the same subject; 〜ように is used for potential, negative, or non-volitional outcomes.".into(),
            "synonym",
        ));
    }
    if let Some(host) = s.strip_suffix("ように")
        && youni_after_ok
    {
        if targets.iter().any(|t| t == &format!("{host}ために"))
            && !is_potential_or_non_volitional_or_negative_host(host)
        {
            return Some((
                "Almost! 〜ために fits controllable actions by the same subject; 〜ように is used for potential, negative, or non-volitional outcomes.".into(),
                "synonym",
            ));
        }
        if let Some(dict) = godan_potential_dict_form(host)
            && targets.iter().any(|t| t == &format!("{dict}ために"))
        {
            return Some((
                "Almost! 〜ために fits controllable actions by the same subject; 〜ように pairs with the potential form for enabling an ability/state.".into(),
                "synonym",
            ));
        }
        if let Some(noun) = host.strip_suffix("する")
            && !before.ends_with('が')
            && targets.iter().any(|t| t == &format!("{noun}できるように"))
        {
            return Some((
                "Almost! This card cues the potential form (〜できる) with 〜ように; using the volitional 〜する verb shifts the focus away from potential capability.".into(),
                "synonym",
            ));
        }
    }

    // Volitional `…するために` on a potential `…できるように` card (e.g. 合格するために vs 合格できるように)
    if let Some(noun) = s.strip_suffix("するために")
        && targets.iter().any(|t| t == &format!("{noun}できるように"))
    {
        return Some((
            "Almost! 〜ために fits controllable volitional actions; this card cues the potential form (〜できる) with 〜ように.".into(),
            "synonym",
        ));
    }

    None
}

// ---------------------------------------------------------------------------
// 3. Unit 17 Part 2 grading:
//    `made-ni`, `contrast-made-madeni`, `yasui-nikui`, `kata`, `noni`,
//    `no-you-na`, `koto-ga-aru-sometimes`
// ---------------------------------------------------------------------------

fn after_allows_desu(raw_after: &str) -> bool {
    after_is_clause_or_sentence_end(raw_after)
        || raw_after.starts_with("から")
        || raw_after.starts_with("けど")
        || raw_after.starts_with("けれど")
        || raw_after.starts_with("ので")
        || raw_after.starts_with('が')
        || raw_after.starts_with('よ')
        || raw_after.starts_with('ね')
}

// --- 3a. 〜までに (`made-ni`) & `contrast-made-madeni` ---

fn made_ni_verb_stem_from_target(t: &str) -> Option<&str> {
    t.strip_suffix("までに").filter(|h| !h.is_empty())
}

fn is_made_ni_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    let card_wants_madeni = targets.iter().all(|t| t.contains("までに"));
    let card_wants_made_only = targets
        .iter()
        .all(|t| t.contains("まで") && !t.contains("までに"));
    let card_expects_verb_in_blank = targets
        .iter()
        .all(|t| !t.starts_with("まで") && t.contains("までに"));

    if card_wants_madeni && s.contains("まで") && !s.contains("までに") {
        return true;
    }
    if card_wants_made_only && s.contains("までに") {
        return true;
    }
    if s.starts_with('に')
        || before.ends_with('に')
        || s.contains("までにに")
        || s.contains("までの")
        || s.contains("までのに")
        || s.contains("までにだ")
        || s.contains("までにです")
        || s.contains("までだ")
        || s.contains("までです")
    {
        return true;
    }
    if (s.ends_with("です") || s.ends_with('だ')) && !after_allows_desu(raw_after) {
        return true;
    }
    if s == "まえに" || (card_expects_verb_in_blank && matches!(s, "までに" | "まで")) {
        return true;
    }

    if let Some(host) = s
        .strip_suffix("までに")
        .or_else(|| s.strip_suffix("まで"))
        .or_else(|| s.strip_suffix("まえに"))
        .filter(|h| !h.is_empty())
    {
        if host.ends_with("ます")
            || host.ends_with("ました")
            || host.ends_with("ません")
            || host.ends_with("ませんでした")
            || host.ends_with('て')
            || host.ends_with('で')
            || host.ends_with('た')
            || host.ends_with('だ')
            || host.ends_with("ない")
            || host.ends_with("なかった")
        {
            return true;
        }
        if card_expects_verb_in_blank
            && !targets
                .iter()
                .any(|t| made_ni_verb_stem_from_target(t) == Some(host))
        {
            return true;
        }
    }

    // Future time words (`来週`, `明日`) cannot take past tense on `contrast-made-madeni` verb cards.
    (before.contains("来週") || before.contains("明日"))
        && (s.ends_with("いました")
            || s.ends_with("いた")
            || s.ends_with("しました")
            || s.ends_with("した")
            || s.ends_with("出しました")
            || s.ends_with("出した")
            || s.ends_with("だしました")
            || s.ends_with("だした")
            || s.ends_with("片付けました")
            || s.ends_with("片付けた")
            || s.ends_with("かたづけました")
            || s.ends_with("かたづけた"))
}

fn try_made_ni_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    raw_after: &str,
) -> Option<(String, &'static str)> {
    let card_expects_verb_in_blank = targets
        .iter()
        .all(|t| !t.starts_with("まで") && t.contains("までに"));
    if card_expects_verb_in_blank
        && let Some(host) = s.strip_suffix("まえに")
        && targets
            .iter()
            .any(|t| made_ni_verb_stem_from_target(t) == Some(host))
        && after_is_clause_or_sentence_end(raw_after)
    {
        return Some((
            "Almost! 〜前に marks general sequence ('before V happens'); 〜までに emphasizes completing an action by a deadline ('by the time V happens').".into(),
            "synonym",
        ));
    }
    // Past tense on present/future `contrast-made-madeni` verb-ending cards when context permits.
    if !before.contains("来週") && !before.contains("明日") && after_is_sentence_end(raw_after)
    {
        for (past_end, pres_end) in [
            ("出しました", "出します"),
            ("出した", "出す"),
            ("だしました", "だします"),
            ("だした", "だす"),
            ("勉強しました", "勉強します"),
            ("勉強した", "勉強する"),
            ("べんきょうしました", "べんきょうします"),
            ("べんきょうした", "べんきょうする"),
        ] {
            if let Some(pre) = s.strip_suffix(past_end)
                && targets.iter().any(|t| t == &format!("{pre}{pres_end}"))
            {
                return Some(tense_msg(false));
            }
        }
    }
    None
}

// --- 3b. 〜やすい / 〜にくい (`yasui-nikui`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum YasuiNikuiRoot {
    Yasui,
    Nikui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct YasuiNikuiForm {
    root: YasuiNikuiRoot,
    past: bool,
    neg: bool,
    polite: bool,
}

fn parse_yasui_nikui_form(s: &str) -> Option<YasuiNikuiForm> {
    let (root, tail) = if let Some(t) = s.strip_prefix("やす") {
        (YasuiNikuiRoot::Yasui, t)
    } else {
        let t = s.strip_prefix("にく")?;
        (YasuiNikuiRoot::Nikui, t)
    };
    let (past, neg, polite) = match tail {
        "い" => (false, false, false),
        "いです" => (false, false, true),
        "かった" => (true, false, false),
        "かったです" => (true, false, true),
        "くない" => (false, true, false),
        "くないです" | "くありません" => (false, true, true),
        "くなかった" => (true, true, false),
        "くなかったです" | "くありませんでした" => (true, true, true),
        _ => return None,
    };
    Some(YasuiNikuiForm {
        root,
        past,
        neg,
        polite,
    })
}

fn is_yasui_nikui_structural_error(
    s: &str,
    targets: &[String],
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if s.contains('安') {
        return true;
    }
    let target_yasui = targets.iter().any(|t| t.contains("やす"));
    let target_nikui = targets.iter().any(|t| t.contains("にく"));
    if (s.contains("やす") && target_nikui && !target_yasui)
        || (s.contains("にく") && target_yasui && !target_nikui)
    {
        return true;
    }
    if let Some(in_f) = parse_yasui_nikui_form(s) {
        if in_f.polite && !after_allows_desu(raw_after) {
            return true;
        }
        return false;
    }
    // Any malformed verb prefix (読むやすい, 読んでやすい, 読みますやすい) or bad adj conjugation
    // (やすいかった, にくいでした, やすいだ, やすいない, やすいありません, やすいません, …).
    true
}

fn try_yasui_nikui_near_miss(
    s: &str,
    targets: &[String],
    raw_after: &str,
) -> Option<(String, &'static str)> {
    let in_f = parse_yasui_nikui_form(s)?;
    let t_forms: Vec<YasuiNikuiForm> = targets
        .iter()
        .filter_map(|t| parse_yasui_nikui_form(t))
        .collect();
    if t_forms.is_empty() {
        return None;
    }
    if t_forms.iter().all(|tf| tf.root != in_f.root) {
        return None;
    }
    if t_forms.iter().all(|tf| tf.neg != in_f.neg) {
        return Some(polarity_msg(!in_f.neg));
    }
    if t_forms.iter().all(|tf| tf.past != in_f.past) {
        return Some(tense_msg(!in_f.past));
    }
    if t_forms.iter().all(|tf| tf.polite != in_f.polite) && after_allows_desu(raw_after) {
        return Some(register_msg(in_f.polite));
    }
    None
}

// --- 3c. 〜方 (`kata`) ---

const KATA_ICHIDAN_TE_DE_STEMS: &[&str] = &[
    "捨て",
    "すて",
    "建て",
    "たて",
    "立て",
    "育て",
    "そだて",
    "当て",
    "あて",
    "混ぜ",
    "まぜ",
    "乗せ",
    "のせ",
];

fn strip_kata_suffix(s: &str) -> Option<&str> {
    // Note: `normalize_jp` folds kanji `方` -> `ほう`.
    s.strip_suffix("かた").or_else(|| s.strip_suffix("ほう"))
}

fn is_kata_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if before.ends_with('の') && s.starts_with('の') {
        return true;
    }
    if s.starts_with('を') || before.ends_with('を') {
        return true;
    }
    if (s.ends_with("です") || s.ends_with('だ')) && !after_is_sentence_end(raw_after) {
        return true;
    }
    if matches!(
        s,
        "かた"
            | "ほう"
            | "のかた"
            | "のほう"
            | "ほうが"
            | "方がいい"
            | "ほうがいい"
            | "たほう"
            | "ないほう"
    ) {
        return true;
    }
    if targets.iter().all(|t| t.starts_with('の'))
        && !before.ends_with('の')
        && !s.starts_with('の')
    {
        return true;
    }
    let Some(host) = strip_kata_suffix(s) else {
        return s.contains("ほう") || s.contains("かた");
    };
    let stem = host
        .strip_prefix('の')
        .or_else(|| host.strip_prefix('を'))
        .unwrap_or(host);
    if stem.is_empty() {
        return true;
    }
    if stem.ends_with("ます")
        || stem.ends_with("ました")
        || stem.ends_with("ません")
        || stem.ends_with("ませんでした")
        || stem.ends_with('た')
        || stem.ends_with('だ')
        || stem.ends_with("ない")
        || stem.ends_with("なかった")
        || ends_with_u_row(stem)
    {
        return true;
    }
    if (stem.ends_with('て') || stem.ends_with('で'))
        && !KATA_ICHIDAN_TE_DE_STEMS.iter().any(|ok| stem.ends_with(ok))
    {
        return true;
    }
    let target_stems_match = targets.iter().any(|t| {
        strip_kata_suffix(t)
            .map(|h| h.strip_prefix('の').unwrap_or(h))
            .is_some_and(|ts| ts == stem)
    });
    !target_stems_match
}

// --- 3d. 〜のに (`noni`) ---

fn is_noni_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    raw_after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if s.contains("だのに")
        || s.contains("でのに")
        || s.contains("ますのに")
        || s.contains("ましたのに")
        || s.contains("ませんのに")
        || s.contains("ませんでしたのに")
        || s.contains("ですのに")
        || s.contains("でしたのに")
        || s.contains("てのに")
        || s.contains("のにのに")
        || s.starts_with("のにだ")
        || s.starts_with("のにです")
        || s.starts_with("のにだった")
        || s.starts_with("のにでした")
        || s.ends_with("のにだ")
        || s.ends_with("のにです")
        || s.ends_with("のにだった")
        || s.ends_with("のにでした")
    {
        return true;
    }
    if (s.ends_with("です") || s.ends_with('だ')) && !after_is_sentence_end(raw_after) {
        return true;
    }
    if s.contains("ください")
        || s.contains("下さい")
        || s.contains("ましょう")
        || s.contains("なさい")
    {
        return true;
    }
    if targets.iter().all(|t| t == "なのに") && !before.ends_with('な') && s == "のに" {
        return true;
    }
    if targets.iter().all(|t| t == "のに") && (s == "なのに" || s.ends_with("なのに")) {
        return true;
    }
    if let Some(pre) = s.strip_suffix("のに")
        && !pre.is_empty()
    {
        if let Some(before_na) = pre.strip_suffix('な') {
            if before_na.is_empty()
                || before_na.ends_with('な')
                || before_na.ends_with('だ')
                || ends_with_u_row(before_na)
                || (before_na.ends_with('い')
                    && crate::nlp::is_i_adjective_dict_form(before_na)
                    && !crate::nlp::is_na_adjective_dict(before_na))
            {
                return true;
            }
        } else {
            let godan_da_past = pre.ends_with("んだ") || pre.ends_with("いだ");
            if (pre.ends_with('だ') && !godan_da_past)
                || pre.ends_with("です")
                || pre.ends_with("ます")
                || pre.ends_with('て')
                || pre.ends_with('で')
                || ends_with_bare_noun_without_no(pre)
            {
                return true;
            }
        }
    }
    // Block ungrammatical CONFUSABLE_GRAMMAR attachments on `noni` cards:
    // - `ても` never attaches to plain dictionary/past/noun/な-adj hosts
    // - `でも` only works after bare noun/na-adj (not な / verb / た / だ)
    // - `けど`/`けれど`/`けれども`/`ものの`/`が` fail on bare noun (`日曜日けど`) or trailing `な` (`日曜日なけど`)
    // - `にもかかわらず` fails on trailing `な` (`日曜日なにもかかわらず`)
    if s == "ても" {
        return true;
    }
    if s == "でも"
        && (before.ends_with('な')
            || ends_with_u_row(before)
            || before.ends_with('た')
            || before.ends_with('だ'))
    {
        return true;
    }
    if matches!(s, "けど" | "けれど" | "けれども" | "ものの" | "が")
        && (before.ends_with('な') || targets.iter().all(|t| t == "なのに"))
    {
        return true;
    }
    if s == "にもかかわらず" && before.ends_with('な') {
        return true;
    }
    false
}

fn try_noni_near_miss(s: &str, targets: &[String], before: &str) -> Option<(String, &'static str)> {
    if before.ends_with('な') {
        return None;
    }
    if targets.iter().all(|t| t == "のに") {
        if matches!(s, "けど" | "けれど" | "けれども" | "が") {
            return Some((
                "Almost! Close contrast family: けど / が is a softer 'but', while のに stresses stronger surprise or frustration.".into(),
                "synonym",
            ));
        }
        if s == "にもかかわらず" {
            return Some((
                "Almost! 〜にもかかわらず is the formal/written counterpart of 〜のに.".into(),
                "synonym",
            ));
        }
        if s == "ものの" {
            return Some((
                "Almost! 〜ものの is a calm, written concession, while 〜のに carries stronger surprise or regret.".into(),
                "synonym",
            ));
        }
    }
    if targets.iter().all(|t| t == "なのに") {
        if matches!(
            s,
            "だけど"
                | "だけれど"
                | "だけれども"
                | "ですが"
                | "ですけど"
                | "ですけれど"
                | "ですけれども"
                | "だが"
        ) {
            return Some((
                "Almost! Close contrast family: だけど / ですが is a softer 'but', while なのに stresses stronger surprise or frustration.".into(),
                "synonym",
            ));
        }
        if s == "にもかかわらず" {
            return Some((
                "Almost! 〜にもかかわらず is the formal/written counterpart of 〜なのに.".into(),
                "synonym",
            ));
        }
        if s == "でも" {
            return Some((
                "Almost! 〜でも means 'even (on Sunday)', while 〜なのに highlights a surprising/frustrating actual contrast.".into(),
                "synonym",
            ));
        }
    }
    None
}

// --- 3e. 〜のような / 〜のように (`no-you-na`) ---

fn is_no_you_na_structural_error(s: &str, targets: &[String], before: &str, after: &str) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if s.contains("のみたい") || (before.ends_with('の') && s.contains("みたい")) {
        return true;
    }
    if s.contains("だよう")
        || s.contains("なよう")
        || s.contains("によう")
        || s.contains("ですよう")
        || s.contains("ののよう")
    {
        return true;
    }
    if targets.iter().all(|t| t.starts_with('の'))
        && !before.ends_with('の')
        && s.contains("よう")
        && !s.starts_with('の')
    {
        return true;
    }
    if (s.contains("ような") || s.contains("ように"))
        && !s.contains("のよう")
        && !(before.ends_with('の') && (s.starts_with("ような") || s.starts_with("ように")))
    {
        return true;
    }
    if s == "よう"
        || s.ends_with("よう")
        || s.ends_with("ようだ")
        || s.ends_with("ようです")
        || s.ends_with("ようだった")
        || s.ends_with("ようでした")
        || s.ends_with("ようで")
        || s.ends_with("ようなだ")
        || s.ends_with("ようなです")
        || s.ends_with("ようにだ")
        || s.ends_with("ようにです")
    {
        return true;
    }
    if s.ends_with("ような") && targets.iter().all(|t| t.ends_with("ように")) {
        return true;
    }
    if s.ends_with("ように") && targets.iter().all(|t| t.ends_with("ような")) {
        return true;
    }
    if s.ends_with("みたいな") && targets.iter().all(|t| t.ends_with("ように")) {
        return true;
    }
    if s.ends_with("みたいに") && targets.iter().all(|t| t.ends_with("ような")) {
        return true;
    }
    false
}

fn try_no_you_na_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
) -> Option<(String, &'static str)> {
    if targets.iter().all(|t| t.ends_with("ような"))
        && let Some(in_host) = s.strip_suffix("みたいな")
        && !(in_host.is_empty() && before.ends_with('の'))
        && targets
            .iter()
            .any(|t| t.strip_suffix("のような") == Some(in_host))
    {
        return Some((
            "Almost! 〜みたいな is the casual spoken equivalent of 〜のような; this card wants 〜のような.".into(),
            "register",
        ));
    }
    if targets.iter().all(|t| t.ends_with("ように"))
        && let Some(in_host) = s.strip_suffix("みたいに")
        && !(in_host.is_empty() && before.ends_with('の'))
        && targets
            .iter()
            .any(|t| t.strip_suffix("のように") == Some(in_host))
    {
        return Some((
            "Almost! 〜みたいに is the casual spoken equivalent of 〜のように; this card wants 〜のように.".into(),
            "register",
        ));
    }
    None
}

// --- 3f. 〜ことがある (`koto-ga-aru-sometimes`) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KotoSometimesForm {
    past: bool,
    polite: bool,
}

fn parse_koto_sometimes_form(s: &str) -> Option<KotoSometimesForm> {
    match s {
        "ことがある" | "こともある" => Some(KotoSometimesForm {
            past: false,
            polite: false,
        }),
        "ことがあります" | "こともあります" => Some(KotoSometimesForm {
            past: false,
            polite: true,
        }),
        "ことがあった" | "こともあった" => Some(KotoSometimesForm {
            past: true,
            polite: false,
        }),
        "ことがありました" | "こともありました" => Some(KotoSometimesForm {
            past: true,
            polite: true,
        }),
        _ => None,
    }
}

fn strip_ta_koto_ga_aru(s: &str) -> Option<&str> {
    s.strip_suffix("ことがあります")
        .or_else(|| s.strip_suffix("ことがある"))
}

fn is_koto_ga_aru_sometimes_structural_error(s: &str, _before: &str, after: &str) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    for bad_tail in [
        "ことがあるです",
        "ことがあったです",
        "ことあるです",
        "ことがあるだ",
        "ことがあっただ",
        "ことをある",
        "ことをあります",
        "ことをあった",
        "ことをありました",
        "ことにある",
        "ことにあります",
        "ことにあった",
        "ことにありました",
        "ことがいる",
        "ことがいます",
        "ことがいた",
        "ことがいました",
        "ますことがある",
        "ますことがあります",
        "ませんことがある",
        "ましたことがある",
        "てことがある",
        "でことがある",
        "のことがある",
        "のことがあります",
        "ことのある",
        "たことがあった",
        "たことがありました",
        "だことがあった",
        "だことがありました",
    ] {
        if s == bad_tail || s.ends_with(bad_tail) {
            return true;
        }
    }
    if matches!(s, "こと" | "ことが" | "ある" | "あります" | "あった" | "が") {
        return true;
    }
    // These cards already end `jp_before` with a dictionary / ない-form verb, so any
    // pasted た-form host (bare たことがある or 食べたことがある) is ungrammatical.
    if let Some(host) = strip_ta_koto_ga_aru(s)
        && !host.is_empty()
    {
        return true;
    }
    false
}

fn try_koto_ga_aru_sometimes_near_miss(
    s: &str,
    targets: &[String],
    _before: &str,
) -> Option<(String, &'static str)> {
    let in_f = parse_koto_sometimes_form(s)?;
    let t_forms: Vec<KotoSometimesForm> = targets
        .iter()
        .filter_map(|t| parse_koto_sometimes_form(t))
        .collect();
    if t_forms.is_empty() {
        return None;
    }
    if t_forms.iter().all(|tf| tf.past != in_f.past) {
        return Some(tense_msg(!in_f.past));
    }
    if t_forms.iter().all(|tf| tf.polite != in_f.polite) {
        return Some(register_msg(in_f.polite));
    }
    None
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Unit 17 hard `Incorrect` formation errors (must run before near-miss and typo).
pub(super) fn is_unit17_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit17_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return false;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let raw_after = raw_jp_after_context(jp_after);
    match grammar_slug {
        "you-ni-suru" => is_you_ni_suru_structural_error(s, &before, &after),
        "tame-ni" | "you-ni-purpose" | "contrast-tame-youni" => {
            is_purpose_structural_error(s, targets, &before, &after, &raw_after)
        }
        "made-ni" | "contrast-made-madeni" => {
            is_made_ni_structural_error(s, targets, &before, &after, &raw_after)
        }
        "yasui-nikui" => is_yasui_nikui_structural_error(s, targets, &after, &raw_after),
        "kata" => is_kata_structural_error(s, targets, &before, &after, &raw_after),
        "noni" => is_noni_structural_error(s, targets, &before, &after, &raw_after),
        "no-you-na" => is_no_you_na_structural_error(s, targets, &before, &after),
        "koto-ga-aru-sometimes" => is_koto_ga_aru_sometimes_structural_error(s, &before, &after),
        _ => false,
    }
}

/// Unit 17 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit17_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit17_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let raw_after = raw_jp_after_context(jp_after);
    match grammar_slug {
        "you-ni-suru" => try_you_ni_suru_near_miss(s, targets, &before, &after),
        "tame-ni" | "you-ni-purpose" | "contrast-tame-youni" => {
            try_purpose_near_miss(s, targets, &before, &after, &raw_after)
        }
        "made-ni" | "contrast-made-madeni" => {
            try_made_ni_near_miss(s, targets, &before, &raw_after)
        }
        "yasui-nikui" => try_yasui_nikui_near_miss(s, targets, &raw_after),
        "kata" => None,
        "noni" => try_noni_near_miss(s, targets, &before),
        "no-you-na" => try_no_you_na_near_miss(s, targets, &before),
        "koto-ga-aru-sometimes" => try_koto_ga_aru_sometimes_near_miss(s, targets, &before),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    #[test]
    fn unit17_slug_gate_blocks_other_units() {
        assert!(!is_unit17_slug("you-ni-naru"));
        assert!(!is_unit17_slug("koto-ni-suru"));
        assert!(!is_unit17_slug("te-oku"));
        assert!(!is_unit17_structural_error(
            "ようする",
            &["ようになる".into()],
            "",
            "you-ni-naru",
            "。",
            "話せる"
        ));
        assert!(
            try_unit17_near_miss(
                "ようにする",
                &["ことにする".into()],
                "",
                "koto-ni-suru",
                "。",
                "食べる"
            )
            .is_none()
        );
    }

    #[test]
    fn unit17_emoji_parity_for_correct_errors_and_near_misses() {
        // Exact match with emoji prefix
        assert!(matches!(
            grade_answer(
                "🌸ために",
                "ために",
                &[],
                "",
                "tame-ni",
                "、毎日勉強しています。",
                "[日本|にほん]で[働|はたら]く"
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "😀ようにしています",
                "ようにしています",
                &[],
                "",
                "you-ni-suru",
                "。",
                "[毎日|まいにち][野菜|やさい]を[食|た]べる"
            ),
            GradeOutcome::Correct { .. }
        ));

        // Potential / non-volitional / negative + ために MUST be hard Incorrect across bare/😀/🌸
        for (before, target, bad) in [
            (
                "[後|うし]ろの[人|ひと]にも",
                "聞こえるように",
                "聞こえるために",
            ),
            (
                "N4の[試験|しけん]に",
                "合格できるように",
                "合格できるために",
            ),
            ("[子|こ]どもでも", "読めるように", "読めるために"),
            ("[日本語|にほんご]がもっと", "話せるように", "話せるために"),
            ("スープが", "冷めないように", "冷めないために"),
            ("[黒板|こくばん]の[字|じ]が[見|み]える", "ように", "ために"),
            ("[忘|わす]れない", "ように", "ために"),
            ("いつでも[使|つか]える", "ように", "ために"),
            ("[遅刻|ちこく]しない", "ように", "ために"),
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_answer(
                        &input,
                        target,
                        &[],
                        "",
                        if target == "ように" && !before.contains("忘れない") {
                            "contrast-tame-youni"
                        } else {
                            "you-ni-purpose"
                        },
                        "、がんばります。",
                        before
                    ),
                    GradeOutcome::Incorrect,
                    "{before} + {input} must grade hard Incorrect"
                );
            }
        }

        // Volitional verb + ように on tame-ni -> AlmostRight[synonym] across bare/😀/🌸
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}ように");
            match grade_answer(
                &input,
                "ために",
                &[],
                "",
                "tame-ni",
                "、お金を貯めている。",
                "[日本|にほん]へ[行|い]く",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }

        // Noun + の + ように on tame-ni / contrast-tame-youni -> hard Incorrect across bare/😀/🌸
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}ように");
            assert_eq!(
                grade_answer(
                    &input,
                    "ために",
                    &[],
                    "",
                    "contrast-tame-youni",
                    "、おいしいご飯を作ります。",
                    "[家族|かぞく]の",
                ),
                GradeOutcome::Incorrect
            );
        }

        // you-ni-suru structural errors & near-misses across bare/😀/🌸
        for bad in [
            "ようする",
            "ようします",
            "ようしている",
            "ようしています",
            "ようした",
            "ようしました",
            "ようにしります",
            "ようにしっています",
            "ようにしる",
            "食べますようにする",
            "食べてようにする",
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "ようにしています",
                        &[],
                        "",
                        "you-ni-suru",
                        "。",
                        "[毎日|まいにち][野菜|やさい]を[食|た]べる"
                    ),
                    GradeOutcome::Incorrect,
                    "you-ni-suru {input} must be hard Incorrect"
                );
            }
        }

        for (input, expected_cat) in [
            ("ようにします", "synonym"),
            ("🌸ようにします", "synonym"),
            ("ようにした", "tense"),
            ("🌸ようにした", "tense"),
            ("ことにする", "synonym"),
            ("🌸ことにしています", "synonym"),
            ("ようになる", "synonym"),
            ("🌸ようになりました", "synonym"),
        ] {
            match grade_answer(
                input,
                "ようにしています",
                &["ようにしている".into()],
                "",
                "you-ni-suru",
                "。",
                "[毎日|まいにち][野菜|やさい]を[食|た]べる",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, expected_cat),
                other => panic!("you-ni-suru {input} expected AlmostRight, got {other:?}"),
            }
        }
    }

    #[test]
    fn unit17_round1_fixes_p2_3_p3_5_p3_6_and_known_incorrect() {
        // P2-3: のために after ない-host + にするために / にために / にように stacks -> hard Incorrect
        for (slug, before, target, alts, bad_list) in [
            (
                "you-ni-purpose",
                "[忘|わす]れない",
                "ように",
                vec![],
                vec![
                    "のために",
                    "のため",
                    "ないのために",
                    "にするために",
                    "にために",
                    "にように",
                ],
            ),
            (
                "contrast-tame-youni",
                "[遅刻|ちこく]しない",
                "ように",
                vec![],
                vec![
                    "のために",
                    "のため",
                    "ないのために",
                    "にするために",
                    "にために",
                    "にように",
                ],
            ),
            (
                "you-ni-purpose",
                "N4の[試験|しけん]に",
                "合格できるように",
                vec!["ごうかくできるように"],
                vec!["ないのために", "合格するにするために"],
            ),
            (
                "contrast-tame-youni",
                "[自分|じぶん]の[店|みせ]を",
                "開くために",
                vec!["ひらくために"],
                vec![
                    "ないのために",
                    "開くにするために",
                    "開くにために",
                    "開くにように",
                ],
            ),
            (
                "tame-ni",
                "[日本|にほん]へ[行|い]く",
                "ために",
                vec![],
                vec!["のために", "にするために", "にために", "にように"],
            ),
            (
                "you-ni-suru",
                "[次|つぎ]からは[遅刻|ちこく]しない",
                "ようにします",
                vec!["ようにする"],
                vec!["にするために", "にする"],
            ),
        ] {
            let alt_vec: Vec<String> = alts.iter().map(|s| (*s).to_string()).collect();
            for bad in bad_list {
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{bad}");
                    assert_eq!(
                        grade_answer(
                            &input,
                            target,
                            &alt_vec,
                            "",
                            slug,
                            "、がんばります。",
                            before
                        ),
                        GradeOutcome::Incorrect,
                        "P2-3: {slug} {before} + {input} must grade hard Incorrect"
                    );
                }
            }
        }

        // P3-5: !card_expects_verb_in_blank + conjugated before + るよう/ないよう/るため/ないため -> hard Incorrect
        for (slug, before, target, bad) in [
            ("tame-ni", "[日本|にほん]へ[行|い]く", "ために", "るように"),
            (
                "tame-ni",
                "[日本|にほん]へ[行|い]く",
                "ために",
                "ないように",
            ),
            ("tame-ni", "[日本|にほん]へ[行|い]く", "ために", "るために"),
            (
                "tame-ni",
                "[日本|にほん]へ[行|い]く",
                "ために",
                "ないために",
            ),
            ("you-ni-purpose", "[忘|わす]れない", "ように", "るように"),
            ("you-ni-purpose", "[忘|わす]れない", "ように", "ないように"),
            ("you-ni-purpose", "[忘|わす]れない", "ように", "るために"),
            ("you-ni-purpose", "[忘|わす]れない", "ように", "ないために"),
            (
                "contrast-tame-youni",
                "[黒板|こくばん]の[字|じ]が[見|み]える",
                "ように",
                "るように",
            ),
            (
                "contrast-tame-youni",
                "[黒板|こくばん]の[字|じ]が[見|み]える",
                "ように",
                "ないように",
            ),
            (
                "contrast-tame-youni",
                "いつでも[使|つか]える",
                "ように",
                "るように",
            ),
            (
                "contrast-tame-youni",
                "いつでも[使|つか]える",
                "ように",
                "ないように",
            ),
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_answer(&input, target, &[], "", slug, "、メモします。", before),
                    GradeOutcome::Incorrect,
                    "P3-5: {slug} {before} + {input} must grade hard Incorrect"
                );
            }
        }

        // P3-4 non-volitional additions: 座れるために / 会えるために -> hard Incorrect
        for (before, bad) in [
            ("[前|まえ]の[席|せき]に", "座れるために"),
            ("[前|まえ]の[席|せき]に", "すわれるために"),
            ("[友達|ともだち]に", "会えるために"),
            ("[友達|ともだち]に", "あえるために"),
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "座れるように",
                        &[],
                        "",
                        "you-ni-purpose",
                        "、早く来ました。",
                        before
                    ),
                    GradeOutcome::Incorrect,
                    "non-volitional {before} + {input} must be Incorrect"
                );
            }
        }

        // P3-6: 開けるように / ひらけるように on 開くために, and 合格するように on 合格できるように -> AlmostRight[synonym]
        for (slug, before, after, target, alts, cand) in [
            (
                "contrast-tame-youni",
                "[自分|じぶん]の[店|みせ]を",
                "、お[金|かね]を[貯|た]めています。",
                "開くために",
                vec!["ひらくために"],
                "開けるように",
            ),
            (
                "contrast-tame-youni",
                "[自分|じぶん]の[店|みせ]を",
                "、お[金|かね]を[貯|た]めています。",
                "開くために",
                vec!["ひらくために"],
                "ひらけるように",
            ),
            (
                "you-ni-purpose",
                "N4の[試験|しけん]に",
                "、[毎日|まいにち][勉強|べんきょう]しています。",
                "合格できるように",
                vec!["ごうかくできるように"],
                "合格するように",
            ),
            (
                "you-ni-purpose",
                "N4の[試験|しけん]に",
                "、[毎日|まいにち][勉強|べんきょう]しています。",
                "合格できるように",
                vec!["ごうかくできるように"],
                "ごうかくするように",
            ),
        ] {
            let alt_vec: Vec<String> = alts.iter().map(|s| (*s).to_string()).collect();
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{cand}");
                match grade_answer(&input, target, &alt_vec, "", slug, after, before) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                    other => {
                        panic!("P3-6: expected AlmostRight[synonym] for {input}, got {other:?}")
                    }
                }
            }
        }

        // P3-6 negative guards: 開けるために / ひらけるために on 開くために, and ungrammatical context stay Incorrect
        for prefix in ["", "😀", "🌸"] {
            for bad in ["開けるために", "ひらけるために"] {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_answer(
                        &input,
                        "開くために",
                        &["ひらくために".into()],
                        "",
                        "contrast-tame-youni",
                        "、お金を貯めています。",
                        "[自分|じぶん]の[店|みせ]を"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            let bad_ga = format!("{prefix}合格するように");
            assert_eq!(
                grade_answer(
                    &bad_ga,
                    "合格できるように",
                    &["ごうかくできるように".into()],
                    "",
                    "you-ni-purpose",
                    "、毎日勉強しています。",
                    "N4の[試験|しけん]が"
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_answer(
                    &format!("{prefix}合格するように"),
                    "合格できるように",
                    &["ごうかくできるように".into()],
                    "",
                    "you-ni-purpose",
                    "になります。",
                    "N4の[試験|しけん]に"
                ),
                GradeOutcome::Incorrect
            );
        }
    }

    #[test]
    fn unit17_part2_slug_gate_and_traps() {
        // Earlier units remain untouched by Unit 17 Part 2 gate.
        for slug in [
            "kara-made",
            "ta-koto-ga-aru",
            "you-da",
            "mitai",
            "te-mo-even-if",
        ] {
            assert!(!is_unit17_slug(slug));
            assert!(!is_unit17_structural_error(
                "までに",
                &["まで".into()],
                "",
                slug,
                "待ちます。",
                "5時"
            ));
            assert!(
                try_unit17_near_miss(
                    "食べたことがある",
                    &["たことがある".into()],
                    "",
                    slug,
                    "。",
                    "寿司を"
                )
                .is_none()
            );
        }

        // Bare / 😀 / 🌸 parity across all 7 Unit 17 Part 2 slugs.
        for prefix in ["", "😀", "🌸"] {
            // 1. made-ni & contrast-made-madeni
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}までに"),
                    "までに",
                    &[],
                    "",
                    "made-ni",
                    "[返|かえ]してください。",
                    "この[本|ほん]は[金曜日|きんようび]"
                ),
                GradeOutcome::Correct { .. }
            ));
            for bad in ["まで", "にまでに", "までにに", "までです", "前に"] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "までに",
                        &[],
                        "",
                        "made-ni",
                        "[返|かえ]してください。",
                        "この[本|ほん]は[金曜日|きんようび]"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in [
                "始まったまでに",
                "始まりますまでに",
                "始まってまでに",
                "始まるまで",
                "までに",
            ] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "始まるまでに",
                        &["はじまるまでに".into()],
                        "",
                        "made-ni",
                        "、[料理|りょうり]を[作|つく]っておきましょう。",
                        "パーティーが"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            assert_eq!(
                grade_answer(
                    &format!("{prefix}までに片付けました"),
                    "までに片付けます",
                    &[],
                    "",
                    "contrast-made-madeni",
                    "。",
                    "[部屋|へや]は[明日|あした]"
                ),
                GradeOutcome::Incorrect
            );

            // 2. yasui-nikui
            for bad in [
                "にくい",
                "やすいかった",
                "やすいだ",
                "読むやすい",
                "読んでやすい",
                "読みますやすい",
                "安い",
            ] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "やすいです",
                        &["やすい".into()],
                        "",
                        "yasui-nikui",
                        "。",
                        "この[辞書|じしょ]はとても[使|つか]い"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            match grade_answer(
                &format!("{prefix}やすかった"),
                "やすいです",
                &["やすい".into()],
                "",
                "yasui-nikui",
                "。",
                "この[辞書|じしょ]はとても[使|つか]い",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
                other => panic!("expected tense on yasui-nikui, got {other:?}"),
            }
            match grade_answer(
                &format!("{prefix}やすいです"),
                "やすかった",
                &["やすかったです".into()],
                "",
                "yasui-nikui",
                "。",
                "[先生|せんせい]の[説明|せつめい]は[分|わ]かり",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
                other => panic!("expected tense on yasui-nikui past card, got {other:?}"),
            }

            // 3. kata
            for bad in [
                "を書き方",
                "をかきかた",
                "を書く方",
                "の書く方",
                "のかくかた",
                "の書いて方",
                "の書きます方",
                "書き方",
                "の書方",
                "方",
                "ほうが",
                // Typed kana ほう is the wrong 〜方 reading (normalize_jp folds 方→ほう).
                "のかきほう",
                "の書きほう",
            ] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "の書き方",
                        &["のかきかた".into()],
                        "",
                        "kata",
                        "を[教|おし]えてください。",
                        "この[漢字|かんじ]"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for (ans, alts, bad) in [
                (
                    "作り方",
                    vec!["つくりかた".into()],
                    ["つくりほう", "作りほう"],
                ),
                ("食べ方", vec!["たべかた".into()], ["たべほう", "食べほう"]),
                ("行き方", vec!["いきかた".into()], ["いきほう", "行きほう"]),
            ] {
                for b in bad {
                    assert_eq!(
                        grade_answer(&format!("{prefix}{b}"), ans, &alts, "", "kata", "。", ""),
                        GradeOutcome::Incorrect,
                        "typed ほう must be Incorrect for {b}"
                    );
                }
            }
            assert_eq!(
                grade_answer(
                    &format!("{prefix}の作り方"),
                    "作り方",
                    &["つくりかた".into()],
                    "",
                    "kata",
                    "を[知|し]っていますか。",
                    "おいしいケーキの"
                ),
                GradeOutcome::Incorrect
            );

            // 4. noni
            for bad in [
                "だのに",
                "でのに",
                "のにだ",
                "のにです",
                "のに",
                "ても",
                "けど",
            ] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "なのに",
                        &[],
                        "",
                        "noni",
                        "、[仕事|しごと]をしなければなりません。",
                        "[日曜日|にちようび]"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in ["なのに", "けど", "ても", "にもかかわらず"] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "のに",
                        &[],
                        "",
                        "noni",
                        "、[会社|かいしゃ]で[働|はたら]かなければなりません。",
                        "[日曜日|にちようび]な"
                    ),
                    GradeOutcome::Incorrect
                );
            }

            // 5. no-you-na
            for bad in [
                "ような",
                "ように",
                "だような",
                "なような",
                "にような",
                "ようだ",
                "ようです",
            ] {
                assert_eq!(
                    grade_answer(
                        &format!("{prefix}{bad}"),
                        "のような",
                        &[],
                        "",
                        "no-you-na",
                        "[場所|ばしょ]に[行|い]ってみたいです。",
                        "[映画|えいが]"
                    ),
                    GradeOutcome::Incorrect
                );
            }
            match grade_answer(
                &format!("{prefix}みたいに"),
                "のように",
                &[],
                "",
                "no-you-na",
                "[冷|つめ]たいです。",
                "[今日|きょう]は[手|て]が[氷|こおり]",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected register for みたいに, got {other:?}"),
            }

            // 6. koto-ga-aru-sometimes
            match grade_answer(
                &format!("{prefix}ことがある"),
                "ことがあった",
                &["ことがありました".into()],
                "",
                "koto-ga-aru-sometimes",
                "。",
                "[昔|むかし]はよく[迷子|まいご]になる",
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
                other => panic!("expected tense on koto-ga-aru-sometimes past card, got {other:?}"),
            }
            assert_eq!(
                grade_answer(
                    &format!("{prefix}食べたことがある"),
                    "ことがあります",
                    &["ことがある".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[忙|いそが]しいときは、[昼|ひる]ごはんを[食|た]べない",
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_answer(
                    &format!("{prefix}たことがある"),
                    "ことがあります",
                    &["ことがある".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[忙|いそが]しいときは、[昼|ひる]ごはんを[食|た]べない",
                ),
                GradeOutcome::Incorrect
            );
            // こともある / こともあります is Correct (も = "also times when"; never AlmostRight[synonym]).
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}こともあります"),
                    "ことがあります",
                    &["ことがある".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[忙|いそが]しいときは、[昼|ひる]ごはんを[食|た]べない",
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}こともある"),
                    "ことがある",
                    &["ことがあります".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[たまに|たまに][終電|しゅうでん]を[逃|のが]す",
                ),
                GradeOutcome::Correct { .. }
            ));
            // Past こともあった / こともありました against past cards.
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}こともあった"),
                    "ことがあった",
                    &["ことがありました".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[昔|むかし]はよく[迷子|まいご]になる",
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}こともありました"),
                    "ことがあった",
                    &["ことがありました".into()],
                    "",
                    "koto-ga-aru-sometimes",
                    "。",
                    "[昔|むかし]はよく[迷子|まいご]になる",
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}の書きかた"),
                    "の書き方",
                    &["のかきかた".into()],
                    "",
                    "kata",
                    "を[教|おし]えてください。",
                    "この[漢字|かんじ]",
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}のかきかた"),
                    "の書き方",
                    &["のかきかた".into()],
                    "",
                    "kata",
                    "を[教|おし]えてください。",
                    "この[漢字|かんじ]",
                ),
                GradeOutcome::Correct { .. }
            ));
        }
    }
}
