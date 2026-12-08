//! Unit 17 Part 1 grading:
//! 〜ために (`tame-ni`), 〜ように (`you-ni-purpose`), 〜ようにする (`you-ni-suru`),
//! and `contrast-tame-youni`.
//!
//! Strictly gated on `is_unit17_slug(grammar_slug)` so Units 1–16 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`.

/// All Unit 17 Part 1 grammar slugs.
const UNIT17_PART1_SLUGS: &[&str] = &[
    "tame-ni",
    "you-ni-purpose",
    "you-ni-suru",
    "contrast-tame-youni",
];

fn is_unit17_slug(slug: &str) -> bool {
    UNIT17_PART1_SLUGS.contains(&slug)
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
        if !host.ends_with('の')
            && !ends_with_u_row(host)
            && !(host.ends_with('た') || host.ends_with('だ'))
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
        if !ends_with_u_row(host)
            && !host.ends_with("ない")
            && !(host.ends_with("ます") && after_is_sentence_end(raw_after))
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
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Unit 17 Part 1 hard `Incorrect` formation errors (must run before near-miss and typo).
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
    if grammar_slug == "you-ni-suru" {
        return is_you_ni_suru_structural_error(s, &before, &after);
    }
    let raw_after = raw_jp_after_context(jp_after);
    is_purpose_structural_error(s, targets, &before, &after, &raw_after)
}

/// Unit 17 Part 1 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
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
    if grammar_slug == "you-ni-suru" {
        return try_you_ni_suru_near_miss(s, targets, &before, &after);
    }
    let raw_after = raw_jp_after_context(jp_after);
    try_purpose_near_miss(s, targets, &before, &after, &raw_after)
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
}
