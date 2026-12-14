//! Unit 18 grading (Parts 1–2): passive / causative / causative-passive /
//! させてください / imperative / なさい / voice contrasts.
//!
//! Strictly gated on `is_unit18_slug(grammar_slug)` so Units 1–17 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`
//! (never byte indexes into multibyte UTF-8).
//!
//! # Design choice: short causative
//! Colloquial short causative (`書かす` / `食べさす` / `遊ばす` / `泣かす`, and their
//! polite `〜します` forms) is **AlmostRight[`register`]**, not structural Incorrect,
//! when the host-checked target is the standard `書かせる` / `食べさせる`-type form.
//! Formation errors (`×書かられる`, `×食べらる`, `×書きさせる`, `×しさせる`, ら抜き
//! `食べれる` on passive cards, …) remain hard Incorrect.
//!
//! # Part 2 notes
//! Causative-passive cards list short and long forms as answer/alt where both exist;
//! す-verbs / する / ru-verbs accept only the long form. Casual stem+な (食べな) is
//! not taught and is not graded as なさい.

/// Unit 18 Parts 1–2 grammar slugs.
const UNIT18_SLUGS: &[&str] = &[
    "passive",
    "causative",
    "causative-passive",
    "sasete-kudasai",
    "meireikei",
    "nasai",
    "contrast-rareru",
    "contrast-voice",
];

fn is_unit18_slug(slug: &str) -> bool {
    UNIT18_SLUGS.contains(&slug)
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

fn register_msg(user_was_polite: bool) -> (String, &'static str) {
    let msg = if user_was_polite {
        "Almost! Right grammar, wrong register — try the casual / plain form."
    } else {
        "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
    };
    (msg.into(), "register")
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

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn drop_last_char(s: &str) -> &str {
    match s.char_indices().next_back() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

fn is_a_row(c: char) -> bool {
    matches!(
        c,
        'あ' | 'か'
            | 'が'
            | 'さ'
            | 'ざ'
            | 'た'
            | 'だ'
            | 'な'
            | 'は'
            | 'ば'
            | 'ぱ'
            | 'ま'
            | 'や'
            | 'ら'
            | 'わ'
    )
}

/// Conjugation tails for passive / causative stems (dict form = stem + る).
/// Longest first so ませんでした / なかった win over ません / た.
const VOICE_TAILS: &[&str] = &[
    "ませんでした",
    "ましたか",
    "ませんか",
    "ますか",
    "なかった",
    "ました",
    "ません",
    "なくて",
    "ます",
    "ない",
    "る",
    "た",
    "て",
];

fn split_voice_tail(s: &str) -> Option<(&str, &'static str)> {
    VOICE_TAILS.iter().find_map(|&tail| {
        s.strip_suffix(tail)
            .filter(|stem| !stem.is_empty())
            .map(|stem| (stem, tail))
    })
}

fn push_unique(out: &mut Vec<String>, s: String) {
    if !s.is_empty() && !out.iter().any(|x| x == &s) {
        out.push(s);
    }
}

// ---------------------------------------------------------------------------
// Passive
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PassiveKind {
    /// 食べられ / 褒められ / 取られ (stem ends in られ; includes godan-る)
    Rare,
    /// 来られ / こられ
    Kuru,
    /// され / 報告され
    Suru,
    /// 書かれ / 降られ / 言われ (a-row + れ, not られ)
    Godan,
}

struct Passive<'a> {
    kind: PassiveKind,
    stem: &'a str,
    tail: &'static str,
}

fn parse_passive(target: &str) -> Option<Passive<'_>> {
    let (stem, tail) = split_voice_tail(target)?;
    if let Some(head) = stem.strip_suffix("られ").filter(|h| !h.is_empty()) {
        let kind = if head.ends_with('来') || head.ends_with('こ') {
            PassiveKind::Kuru
        } else {
            PassiveKind::Rare
        };
        return Some(Passive { kind, stem, tail });
    }
    if stem.ends_with("され") {
        return Some(Passive {
            kind: PassiveKind::Suru,
            stem,
            tail,
        });
    }
    let c = last_char(stem)?;
    if c != 'れ' {
        return None;
    }
    let pre_re = drop_last_char(stem);
    let a = last_char(pre_re)?;
    if !is_a_row(a) {
        return None;
    }
    Some(Passive {
        kind: PassiveKind::Godan,
        stem,
        tail,
    })
}

/// Hard-wrong passive formations built from the target's own host.
fn wrong_passive_forms(p: &Passive<'_>) -> Vec<String> {
    let mut forms: Vec<String> = Vec::new();
    match p.kind {
        PassiveKind::Rare => {
            let base = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            // Missing れ: 食べらる / 褒めらました / 食べらた
            push_unique(&mut forms, format!("{base}ら{}", p.tail));
            // ら抜き (casual potential shape) — Incorrect on passive cards
            push_unique(&mut forms, format!("{base}れ{}", p.tail));
            // Extra れ doubling
            push_unique(&mut forms, format!("{base}られれ{}", p.tail));
            // れられ (食べれられた)
            push_unique(&mut forms, format!("{base}れられ{}", p.tail));
            // Voice garble れれ (褒めれれました / 食べれれた) — not a 1-typo
            push_unique(&mut forms, format!("{base}れれ{}", p.tail));
            // Missing stem mora before られ: 褒られました (from 褒められ…)
            let short = drop_last_char(base);
            if !short.is_empty() && short != base {
                push_unique(&mut forms, format!("{short}られ{}", p.tail));
            }
            // Extra ら on られ hosts (godan-る passives look like られ): 降らられて / 降ららる
            push_unique(&mut forms, format!("{base}らられ{}", p.tail));
            push_unique(&mut forms, format!("{base}らら{}", p.tail));
            // Malformed: 褒めされる / 褒めされました
            push_unique(&mut forms, format!("{base}され{}", p.tail));
            // Godan-る hosts parse as Rare (降られ…); i-row + られ → 降りられて
            push_unique(&mut forms, format!("{base}りられ{}", p.tail));
            // Voice swaps / short causative-passive on られ hosts (降らされて / 降らせて / 降るれて)
            push_unique(&mut forms, format!("{base}らされ{}", p.tail));
            push_unique(&mut forms, format!("{base}らせ{}", p.tail));
            push_unique(&mut forms, format!("{base}るれ{}", p.tail));
        }
        PassiveKind::Kuru => {
            let head = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            let pre = drop_last_char(head);
            for s in [
                "来れられ",
                "これられ",
                "きられ",
                "くられ",
                "来れれ",
                "これれ",
            ] {
                push_unique(&mut forms, format!("{pre}{s}{}", p.tail));
            }
            // ら抜き
            if head.ends_with('来') {
                push_unique(&mut forms, format!("{pre}来れ{}", p.tail));
            } else {
                push_unique(&mut forms, format!("{pre}これ{}", p.tail));
            }
        }
        PassiveKind::Suru => {
            let pre = p.stem.strip_suffix("され").unwrap_or(p.stem);
            push_unique(&mut forms, format!("{pre}しられ{}", p.tail));
            push_unique(&mut forms, format!("{pre}さられ{}", p.tail));
        }
        PassiveKind::Godan => {
            let a = last_char(drop_last_char(p.stem)).unwrap_or('\0');
            let pre = drop_last_char(drop_last_char(p.stem));
            // Extra ら: 書かられる / 降らられて
            push_unique(&mut forms, format!("{pre}{a}られ{}", p.tail));
            // Inserted ら before a-stem: 噛らまれた
            push_unique(&mut forms, format!("{pre}ら{a}れ{}", p.tail));
            // Missing れ: 盗まらる / 呼ばらます
            push_unique(&mut forms, format!("{pre}{a}ら{}", p.tail));
            // Short causative-passive shape (a-stem + され): 盗まされた / 噛まされた / 呼ばされます
            push_unique(&mut forms, format!("{pre}{a}され{}", p.tail));
            // Causative shape on passive card (a-stem + せ): 盗ませた / 噛ませた / 呼ばせます
            push_unique(&mut forms, format!("{pre}{a}せ{}", p.tail));
            // Dictionary u-row + れ + same tense tail: 盗むれた / 噛むれた
            if let Some(u) = a_row_to_u(a) {
                push_unique(&mut forms, format!("{pre}{u}れ{}", p.tail));
            }
            // Wrong a-row for う-verbs (わ → あ): 言あれる
            if a == 'わ' {
                push_unique(&mut forms, format!("{pre}あれ{}", p.tail));
            }
            // i-row + られ (降りる-shaped): 降りられて for 降られて
            if let Some(i) = a_row_to_i(a) {
                push_unique(&mut forms, format!("{pre}{i}られ{}", p.tail));
            }
        }
    }
    forms
}

/// ら抜き on a passive ichidan / 来る target (食べれる / 食べれた / 食べれます).
fn is_passive_ra_nuki(norm_in: &str, p: &Passive<'_>) -> bool {
    match p.kind {
        PassiveKind::Rare => {
            let Some(base) = p.stem.strip_suffix("られ") else {
                return false;
            };
            norm_in == format!("{base}れ{}", p.tail)
        }
        PassiveKind::Kuru => {
            let head = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            let pre = drop_last_char(head);
            if head.ends_with('来') {
                norm_in == format!("{pre}来れ{}", p.tail)
            } else {
                norm_in == format!("{pre}これ{}", p.tail)
            }
        }
        _ => false,
    }
}

fn is_passive_structural_error(s: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| {
        let Some(p) = parse_passive(t) else {
            return false;
        };
        if wrong_passive_forms(&p).iter().any(|w| w == s) {
            return true;
        }
        is_passive_ra_nuki(s, &p)
    })
}

// ---------------------------------------------------------------------------
// Causative
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CausKind {
    /// 食べさせ / 報告させ / させ (stem ends in させ)
    Sase,
    /// 来させ / こさせ
    Kuru,
    /// 書かせ / 遊ばせ / 泣かせ (a-row + せ, not させ)
    Godan,
}

struct Causative<'a> {
    kind: CausKind,
    stem: &'a str,
    tail: &'static str,
}

fn parse_causative(target: &str) -> Option<Causative<'_>> {
    let (stem, tail) = split_voice_tail(target)?;
    if let Some(head) = stem.strip_suffix("させ") {
        // `head` may be empty for bare させる.
        let kind = if head.ends_with('来') || head.ends_with('こ') {
            CausKind::Kuru
        } else {
            CausKind::Sase
        };
        return Some(Causative { kind, stem, tail });
    }
    let c = last_char(stem)?;
    if c != 'せ' {
        return None;
    }
    let pre_se = drop_last_char(stem);
    let a = last_char(pre_se)?;
    if !is_a_row(a) {
        return None;
    }
    Some(Causative {
        kind: CausKind::Godan,
        stem,
        tail,
    })
}

/// Hard-wrong causative formations. Short causative (`書かす`) is intentionally omitted.
fn wrong_causative_forms(p: &Causative<'_>) -> Vec<String> {
    let mut forms: Vec<String> = Vec::new();
    match p.kind {
        CausKind::Sase => {
            let base = p.stem.strip_suffix("させ").unwrap_or("");
            // ×食べらせる (ら + せる on ichidan)
            if !base.is_empty() {
                push_unique(&mut forms, format!("{base}らせ{}", p.tail));
                // Voice garble れさせ: 食べれさせた
                push_unique(&mut forms, format!("{base}れさせ{}", p.tail));
            }
            // ×しさせる / ×掃除しさせる (する → させる, never しさせる)
            push_unique(&mut forms, format!("{base}しさせ{}", p.tail));
            // ×しせる / ×掃除しせた (し + truncated せ)
            push_unique(&mut forms, format!("{base}しせ{}", p.tail));
            // Extra さ doubling on suru-noun style is covered by しさせ above;
            // also ×させさせる-like noise:
            push_unique(&mut forms, format!("{base}ささせ{}", p.tail));
            // Stem + れ (potential-shaped on causative): 報告させれる
            push_unique(&mut forms, format!("{}れ{}", p.stem, p.tail));
            // ×すさせる (dictionary す stuck before させ): 報告すさせる
            push_unique(&mut forms, format!("{base}すさせ{}", p.tail));
            // Voice confusion / truncated stems: 報告される, 食べせた, 報告せる
            push_unique(&mut forms, format!("{base}され{}", p.tail));
            push_unique(&mut forms, format!("{base}せ{}", p.tail));
        }
        CausKind::Kuru => {
            let head = p.stem.strip_suffix("させ").unwrap_or(p.stem);
            let pre = drop_last_char(head);
            for s in ["来させれ", "こさせれ", "きさせ", "くさせ", "来さ", "こさ"]
            {
                push_unique(&mut forms, format!("{pre}{s}{}", p.tail));
            }
        }
        CausKind::Godan => {
            let a = last_char(drop_last_char(p.stem)).unwrap_or('\0');
            let pre = drop_last_char(drop_last_char(p.stem));
            // masu-stem + させる: 書きさせる (i-row instead of a-row)
            if let Some(i) = a_row_to_i(a) {
                push_unique(&mut forms, format!("{pre}{i}させ{}", p.tail));
            }
            // Extra さ: 遊ばさせる / 泣かさせる
            push_unique(&mut forms, format!("{pre}{a}させ{}", p.tail));
            // Passive swap on causative card: 書かれます / 遊ばれた / 泣かれた
            push_unique(&mut forms, format!("{pre}{a}れ{}", p.tail));
            // Stem + れ after せ: 書かせれます
            push_unique(&mut forms, format!("{pre}{a}せれ{}", p.tail));
            // Wrong a-row for う-verbs (わ → あ): 言あせる
            if a == 'わ' {
                push_unique(&mut forms, format!("{pre}あせ{}", p.tail));
            }
        }
    }
    forms
}

fn a_row_to_i(c: char) -> Option<char> {
    Some(match c {
        'わ' | 'あ' => 'い',
        'か' => 'き',
        'が' => 'ぎ',
        'さ' => 'し',
        'ざ' => 'じ',
        'た' => 'ち',
        'だ' => 'ぢ',
        'な' => 'に',
        'は' => 'ひ',
        'ば' => 'び',
        'ぱ' => 'ぴ',
        'ま' => 'み',
        'ら' => 'り',
        _ => return None,
    })
}

fn a_row_to_u(c: char) -> Option<char> {
    Some(match c {
        'わ' | 'あ' => 'う',
        'か' => 'く',
        'が' => 'ぐ',
        'さ' => 'す',
        'ざ' => 'ず',
        'た' => 'つ',
        'だ' => 'づ',
        'な' => 'ぬ',
        'は' => 'ふ',
        'ば' => 'ぶ',
        'ぱ' => 'ぷ',
        'ま' => 'む',
        'ら' => 'る',
        _ => return None,
    })
}

/// Short colloquial causative corresponding to a standard causative target.
/// Returns (short_form, standard_dictish_for_msg) when `norm_in` matches the short form.
fn short_causative_match(norm_in: &str, p: &Causative<'_>) -> Option<(String, String)> {
    // Map standard stem+tail → short す-godan conjugation with the same tense/polarity/register.
    let short = match p.kind {
        CausKind::Godan => {
            // 書かせ + る → 書かす; 書かせ + ます → 書かします; 書かせ + た → 書かした
            let a_stem = drop_last_char(p.stem); // 書か
            short_su_form(a_stem, p.tail)?
        }
        CausKind::Sase => {
            // 食べさせ + る → 食べさす; 食べさせ + た → 食べさした
            let base = p.stem.strip_suffix("させ")?;
            if base.is_empty() {
                return None;
            }
            let sa_stem = format!("{base}さ");
            short_su_form(&sa_stem, p.tail)?
        }
        CausKind::Kuru => return None,
    };
    if short != norm_in {
        return None;
    }
    let standard = format!("{}る", p.stem);
    Some((short, standard))
}

/// Conjugate a short-causative す-godan stem (書か / 食べさ) with a voice-style tail.
fn short_su_form(a_stem: &str, tail: &str) -> Option<String> {
    let form = match tail {
        "る" => format!("{a_stem}す"),
        "た" => format!("{a_stem}した"),
        "て" => format!("{a_stem}して"),
        "ます" => format!("{a_stem}します"),
        "ました" => format!("{a_stem}しました"),
        "ますか" => format!("{a_stem}しますか"),
        "ません" => format!("{a_stem}しません"),
        "ませんか" => format!("{a_stem}しませんか"),
        "ましたか" => format!("{a_stem}しましたか"),
        "ませんでした" => format!("{a_stem}しませんでした"),
        "ない" => format!("{a_stem}さない"),
        "なかった" => format!("{a_stem}さなかった"),
        "なくて" => format!("{a_stem}さなくて"),
        _ => return None,
    };
    Some(form)
}

fn is_causative_structural_error(s: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| {
        let Some(p) = parse_causative(t) else {
            return false;
        };
        // Short causative is near-miss register, never structural.
        if short_causative_match(s, &p).is_some() {
            return false;
        }
        wrong_causative_forms(&p).iter().any(|w| w == s)
    })
}

// ---------------------------------------------------------------------------
// Register (plain ↔ polite) helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct VoiceForm<'a> {
    stem: &'a str,
    polite: bool,
    past: bool,
    te: bool,
    neg: bool,
}

fn parse_voice_form(s: &str) -> Option<VoiceForm<'_>> {
    let (stem, tail) = split_voice_tail(s)?;
    let (polite, past, te, neg) = match tail {
        "る" => (false, false, false, false),
        "た" => (false, true, false, false),
        "て" => (false, false, true, false),
        "ない" => (false, false, false, true),
        "なかった" => (false, true, false, true),
        "なくて" => (false, false, true, true),
        "ます" => (true, false, false, false),
        "ました" => (true, true, false, false),
        "ますか" => (true, false, false, false),
        "ません" => (true, false, false, true),
        "ませんか" => (true, false, false, true),
        "ましたか" => (true, true, false, false),
        "ませんでした" => (true, true, false, true),
        _ => return None,
    };
    Some(VoiceForm {
        stem,
        polite,
        past,
        te,
        neg,
    })
}

fn try_register_near_miss(s: &str, targets: &[String]) -> Option<(String, &'static str)> {
    let in_f = parse_voice_form(s)?;
    // te-form blanks have no polite counterpart in-card
    if in_f.te {
        return None;
    }
    let t_forms: Vec<VoiceForm<'_>> = targets.iter().filter_map(|t| parse_voice_form(t)).collect();
    if t_forms.is_empty() {
        return None;
    }
    // Same stem + same tense/polarity, only register differs.
    let same_core: Vec<&VoiceForm<'_>> = t_forms
        .iter()
        .filter(|tf| tf.stem == in_f.stem && tf.past == in_f.past && tf.neg == in_f.neg && !tf.te)
        .collect();
    if same_core.is_empty() {
        return None;
    }
    if same_core.iter().all(|tf| tf.polite != in_f.polite) {
        return Some(register_msg(in_f.polite));
    }
    None
}

fn try_short_causative_near_miss(s: &str, targets: &[String]) -> Option<(String, &'static str)> {
    for t in targets {
        let Some(p) = parse_causative(t) else {
            continue;
        };
        let Some((_short, standard)) = short_causative_match(s, &p) else {
            continue;
        };
        let msg = format!(
            "{s} is a short colloquial causative; this card wants the standard form {standard}."
        );
        return Some((msg, "register"));
    }
    None
}

// ---------------------------------------------------------------------------
// Causative-passive / させてください / meireikei / nasai
// ---------------------------------------------------------------------------

fn parse_causative_passive_stem(target: &str) -> Option<(&str, &'static str, bool)> {
    let (stem, tail) = split_voice_tail(target)?;
    // Long ru/する: …させられ… (食べさせられ / 話させられ)
    if let Some(head) = stem.strip_suffix("させられ") {
        return Some((head, tail, true));
    }
    // Long godan: a-stem + せられ… (書かせられ / 飲ませられ) — base includes a-row.
    if let Some(head) = stem.strip_suffix("せられ")
        && head.chars().next_back().is_some_and(is_a_row)
    {
        return Some((head, tail, true));
    }
    // Short godan: a-stem + され… (書かされ / 飲まされ)
    if stem.ends_with("され") {
        let head = stem.strip_suffix("され").unwrap_or(stem);
        return Some((head, tail, false));
    }
    None
}

fn wrong_causative_passive_forms(base: &str, tail: &str, long: bool) -> Vec<String> {
    let mut forms = Vec::new();
    if long {
        // Distinguish ru/する long (base=食べ) from godan long (base=書か, ends in a-row).
        if base.chars().next_back().is_some_and(is_a_row) {
            // Godan long 書かせられ…: ×書かさせられる, ×書かせれる, voice swaps
            push_unique(&mut forms, format!("{base}させられ{tail}"));
            push_unique(&mut forms, format!("{base}せれ{tail}"));
            push_unique(&mut forms, format!("{base}れ{tail}"));
            push_unique(&mut forms, format!("{base}せ{tail}"));
        } else {
            // ×食べさせれる, ×しさせられる, ×来させられれる, ×話さされる,
            // truncated ×食べれた / ×食べせた; doubled ×食べささせられた
            push_unique(&mut forms, format!("{base}させれ{tail}"));
            push_unique(&mut forms, format!("{base}しさせられ{tail}"));
            push_unique(&mut forms, format!("{base}ささせられ{tail}"));
            push_unique(&mut forms, format!("{base}させられれ{tail}"));
            push_unique(&mut forms, format!("{base}さされ{tail}"));
            push_unique(&mut forms, format!("{base}られ{tail}"));
            push_unique(&mut forms, format!("{base}させ{tail}"));
            push_unique(&mut forms, format!("{base}れ{tail}"));
            push_unique(&mut forms, format!("{base}せ{tail}"));
        }
    } else {
        // `base` already ends in a-row (飲ま / 書か): taught ×飲まさせられた, ×書かせれた, …
        // ×書かさせる (causative shape without passive) on short CP cards.
        // ×書かさされた / ×書かかされた (garbled short CP).
        push_unique(&mut forms, format!("{base}させられ{tail}"));
        push_unique(&mut forms, format!("{base}さされ{tail}"));
        push_unique(&mut forms, format!("{base}かされ{tail}"));
        push_unique(&mut forms, format!("{base}させ{tail}"));
        push_unique(&mut forms, format!("{base}せれ{tail}"));
        push_unique(&mut forms, format!("{base}れ{tail}"));
        push_unique(&mut forms, format!("{base}せ{tail}"));
    }
    // Common absolute wrongs regardless of host parsing
    push_unique(&mut forms, format!("しさせられ{tail}"));
    forms
}

fn is_causative_passive_structural_error(s: &str, targets: &[String]) -> bool {
    // Absolute formation errors called out in the lesson.
    const ABSOLUTE: &[&str] = &[
        "話さされる",
        "はなさされる",
        "食べさせれる",
        "たべさせれる",
        "書かさせられる",
        "かかさせられる",
        "来させられれる",
        "こさせられれる",
        "しさせられる",
    ];
    if ABSOLUTE.contains(&s) {
        return true;
    }
    targets.iter().any(|t| {
        let Some((base, tail, long)) = parse_causative_passive_stem(t) else {
            return false;
        };
        wrong_causative_passive_forms(base, tail, long)
            .iter()
            .any(|w| w == s)
    })
}

fn is_sasete_kudasai_structural_error(s: &str, targets: &[String]) -> bool {
    if s == "させるください"
        || s == "させてくださいます"
        || s.ends_with("せるください")
        || s.ends_with("させてくださいます")
        || s.ends_with("しさせてください")
        || s.contains("ささせて")
    {
        return true;
    }
    // Host-derived: target 行かせてください → ×行かせるください
    targets.iter().any(|t| {
        if let Some(stem) = t.strip_suffix("てください") {
            let wrong = format!("{stem}るください");
            s == wrong
                || s == format!("{stem}しさせてください")
                || (stem.ends_with('さ') && s == format!("{stem}させてください"))
        } else if let Some(stem) = t.strip_suffix("てもらえますか") {
            stem.ends_with('さ') && s == format!("{stem}させてもらえますか")
        } else if let Some(stem) = t.strip_suffix("てもらえます") {
            stem.ends_with('さ') && s == format!("{stem}させてもらえます")
        } else {
            false
        }
    })
}

/// Request helper after causative te on sasete-kudasai cards.
/// `ください` is its own family; `もらえます` / `もらえますか` share one family.
fn sasete_request_suffix(s: &str) -> Option<(&str, &'static str)> {
    for suf in ["ください", "もらえますか", "もらえます"] {
        if let Some(te) = s.strip_suffix(suf) {
            return Some((te, suf));
        }
    }
    None
}

fn sasete_request_family(suf: &str) -> Option<&'static str> {
    match suf {
        "ください" => Some("kudasai"),
        "もらえます" | "もらえますか" => Some("moraemasu"),
        _ => None,
    }
}

/// Short colloquial causative te + ください / もらえます(か) on sasete-kudasai cards
/// (行かしてください / 開けさしてもらえます) → AlmostRight[`register`].
fn try_sasete_short_causative_near_miss(
    s: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let (user_te, user_suf) = sasete_request_suffix(s)?;
    let user_family = sasete_request_family(user_suf)?;
    for t in targets {
        let Some((target_te, target_suf)) = sasete_request_suffix(t) else {
            continue;
        };
        if sasete_request_family(target_suf) != Some(user_family) {
            continue;
        }
        let Some(p) = parse_causative(target_te) else {
            continue;
        };
        let Some((_short, standard)) = short_causative_match(user_te, &p) else {
            continue;
        };
        let msg = format!(
            "{s} uses the short colloquial causative; this card wants the standard form {standard}{target_suf}."
        );
        return Some((msg, "register"));
    }
    None
}

/// Softer recognition variant させていただけます(か) on させてもらえます cards.
fn try_sasete_itadakemasu_near_miss(s: &str, targets: &[String]) -> Option<(String, &'static str)> {
    for t in targets {
        for (tgt_suf, user_alts) in [
            (
                "もらえますか",
                ["いただけますか", "いただけます"] as [&str; 2],
            ),
            (
                "もらえます",
                ["いただけます", "いただけますか"] as [&str; 2],
            ),
        ] {
            let Some(stem) = t.strip_suffix(tgt_suf) else {
                continue;
            };
            if !stem.ends_with("させて") {
                continue;
            }
            for alt in user_alts {
                if s == format!("{stem}{alt}") {
                    let msg = if s.contains("いただけ") {
                        "Almost! させていただけます is a polite variant; this card cues させてもらえます."
                    } else {
                        "Almost! Right request pattern, different polite helper verb."
                    };
                    return Some((msg.into(), "register"));
                }
            }
        }
    }
    None
}

/// Written-style imperative よ-form (せよ / 食べよ / 来よ) ↔ taught ろ/しろ/来い form.
///
/// Note: `しよ` on a `しろ` card is colloquial volitional, not written-style `せよ`,
/// so it must not take this register near-miss (falls through to Incorrect).
fn try_meireikei_yo_register_near_miss(
    s: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    for t in targets {
        if matches!(t.as_str(), "しろ" | "せよ") && matches!(s, "しろ" | "せよ") && s != t {
            let msg = format!("Almost! {s} is the written-style imperative; this card wants {t}.");
            return Some((msg, "register"));
        }
        if matches!(t.as_str(), "来い" | "こい") && matches!(s, "来よ" | "こよ") {
            let msg = format!("Almost! {s} is the written-style imperative; this card wants {t}.");
            return Some((msg, "register"));
        }
        // Ichidan …ろ ↔ …よ (食べろ ↔ 食べよ). Skip stem `し` (review 4918699537):
        // written する imperative is せよ; `しよ` is volitional → Incorrect.
        if let Some(stem) = t.strip_suffix('ろ')
            && !stem.is_empty()
            && stem != "し"
            && s == format!("{stem}よ")
        {
            let msg = format!("Almost! {s} is the written-style imperative; this card wants {t}.");
            return Some((msg, "register"));
        }
        if t.as_str() != "せよ"
            && let Some(stem) = t.strip_suffix('よ')
            && !stem.is_empty()
            && s == format!("{stem}ろ")
        {
            let msg = format!("Almost! {s} is the spoken imperative; this card wants {t}.");
            return Some((msg, "register"));
        }
    }
    None
}

fn is_e_row(c: char) -> bool {
    matches!(
        c,
        'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'へ' | 'べ' | 'ぺ' | 'め' | 'れ'
    )
}

fn e_row_to_o(c: char) -> Option<char> {
    Some(match c {
        'え' => 'お',
        'け' => 'こ',
        'げ' => 'ご',
        'せ' => 'そ',
        'ぜ' => 'ぞ',
        'て' => 'と',
        'で' => 'ど',
        'ね' => 'の',
        'へ' => 'ほ',
        'べ' => 'ぼ',
        'ぺ' => 'ぽ',
        'め' => 'も',
        'れ' => 'ろ',
        _ => return None,
    })
}

fn e_row_to_i(c: char) -> Option<char> {
    Some(match c {
        'え' => 'い',
        'け' => 'き',
        'げ' => 'ぎ',
        'せ' => 'し',
        'ぜ' => 'じ',
        'て' => 'ち',
        'で' => 'ぢ',
        'ね' => 'に',
        'へ' => 'ひ',
        'べ' => 'び',
        'ぺ' => 'ぴ',
        'め' => 'み',
        'れ' => 'り',
        _ => return None,
    })
}

fn e_row_to_u(c: char) -> Option<char> {
    Some(match c {
        'え' => 'う',
        'け' => 'く',
        'げ' => 'ぐ',
        'せ' => 'す',
        'ぜ' => 'ず',
        'て' => 'つ',
        'で' => 'づ',
        'ね' => 'ぬ',
        'へ' => 'ふ',
        'べ' => 'ぶ',
        'ぺ' => 'ぷ',
        'め' => 'む',
        'れ' => 'る',
        _ => return None,
    })
}

fn wrong_godan_imperative_forms(target: &str) -> Vec<String> {
    let Some(e) = last_char(target) else {
        return Vec::new();
    };
    if !is_e_row(e) {
        return Vec::new();
    }
    let x = drop_last_char(target);
    let mut forms = Vec::new();
    if let Some(o) = e_row_to_o(e) {
        // ×止まろ (れ→ろ); ×待とろ (て→と+ろ)
        push_unique(&mut forms, format!("{x}{o}"));
        if o != 'ろ' {
            push_unique(&mut forms, format!("{x}{o}ろ"));
        }
    }
    if let Some(i) = e_row_to_i(e) {
        push_unique(&mut forms, format!("{x}{i}ろ"));
    }
    if let Some(u) = e_row_to_u(e) {
        push_unique(&mut forms, format!("{x}{u}ろ"));
        // Potential-shaped: 止まれる
        push_unique(&mut forms, format!("{x}{e}る"));
        push_unique(&mut forms, format!("{x}{u}"));
    }
    forms
}

fn wrong_ru_imperative_forms(stem: &str) -> Vec<String> {
    let mut forms = Vec::new();
    // ×食べれ / ×食べり / ×食べらろ / ×食べれろ / dictionary 食べる
    push_unique(&mut forms, format!("{stem}れ"));
    push_unique(&mut forms, format!("{stem}り"));
    push_unique(&mut forms, format!("{stem}らろ"));
    push_unique(&mut forms, format!("{stem}れろ"));
    push_unique(&mut forms, format!("{stem}る"));
    forms
}

fn is_meireikei_structural_error(s: &str, targets: &[String]) -> bool {
    const ABSOLUTE: &[&str] = &[
        "食べれ",
        "たべれ",
        "たべる",
        "来ろ",
        "しれ",
        "行けな",
        "いけな",
        "止まろ",
        "とまろ",
        "止まれる",
        "とまれる",
        "とまる",
    ];
    if ABSOLUTE.contains(&s) {
        return true;
    }
    targets.iter().any(|t| {
        match t.as_str() {
            "来い" | "こい" => return s == "来ろ" || s == "こいろ",
            "しろ" => return s == "しれ",
            "行くな" | "いくな" => {
                return s == "行けな"
                    || s == "いけな"
                    || s == "行きな"
                    || s == "いきな"
                    || s == "行くなら"
                    || s == "いくなら";
            }
            _ => {}
        }
        // ru-verb / ichidan imperative …ろ (食べろ / 見ろ / 起きろ)
        if let Some(stem) = t.strip_suffix('ろ') {
            if !stem.is_empty() && wrong_ru_imperative_forms(stem).iter().any(|w| w == s) {
                return true;
            }
            return false;
        }
        // Godan e-stem imperatives (止まれ / 行け / 待て…)
        last_char(t).is_some_and(is_e_row) && wrong_godan_imperative_forms(t).iter().any(|w| w == s)
    })
}

fn is_nasai_structural_error(s: &str, targets: &[String]) -> bool {
    if s == "しなさいます"
        || s == "すなさい"
        || s.ends_with("るなさい")
        || s.ends_with("てなさい")
        || s.ends_with("でなさい")
        || s.ends_with("すなさい")
    {
        return true;
    }
    let Some(got) = s.strip_suffix("なさい") else {
        return false;
    };
    if got.is_empty() {
        return false;
    }

    // Bare-noun exception against ALL targets first: 勉強なさい / べんきょうなさい
    // must stay typo even when the card also lists 勉強をしなさい.
    for t in targets {
        let Some(correct_stem) = t.strip_suffix("なさい") else {
            continue;
        };
        if !correct_stem.ends_with('し') {
            continue;
        }
        let noun = correct_stem.strip_suffix('し').unwrap_or("");
        let noun_core = noun.strip_suffix('を').unwrap_or(noun);
        if !noun_core.is_empty()
            && (got == noun_core || got == noun || got == format!("{noun_core}を"))
        {
            return false;
        }
    }

    targets.iter().any(|t| {
        let Some(correct_stem) = t.strip_suffix("なさい") else {
            return false;
        };
        if got == correct_stem {
            return false;
        }
        // する compounds: only す/さ/せ in place of し (not spelling slips).
        // ×しりなさい (extra り after し) is a hard formation error.
        if correct_stem.ends_with('し') {
            let noun = correct_stem.strip_suffix('し').unwrap_or("");
            let noun_core = noun.strip_suffix('を').unwrap_or(noun);
            // ×しり / ×しら (extra mora after し) and ×そ (wrong し→そ).
            if got == format!("{correct_stem}り")
                || got == format!("{correct_stem}ら")
                || got == format!("{noun_core}しり")
                || got == format!("{noun_core}しら")
                || got == format!("{noun}しり")
                || got == format!("{noun}しら")
                || got == format!("{noun_core}をしり")
                || got == format!("{noun_core}をしら")
            {
                return true;
            }
            for bad in ["す", "さ", "せ", "そ"] {
                if got == format!("{noun_core}{bad}")
                    || got == format!("{noun}{bad}")
                    || got == format!("{noun_core}を{bad}")
                {
                    return true;
                }
            }
            return false;
        }
        // Right host + ら/り/れ (食べらなさい / 寝りなさい / 答えりなさい).
        for bad in ["ら", "り", "れ"] {
            if got == format!("{correct_stem}{bad}") {
                return true;
            }
        }
        // Godan a-stem on i-stem hosts (書きなさい → ×書かなさい).
        if let Some(a_stem) = nasai_i_stem_to_a_stem(correct_stem)
            && got == a_stem
        {
            return true;
        }
        false
    })
}

/// ます-stem ending in i-row kana → a-stem (書き → 書か, 急ぎ → 急が).
fn nasai_i_stem_to_a_stem(stem: &str) -> Option<String> {
    let mut chars: Vec<char> = stem.chars().collect();
    let last = chars.pop()?;
    let a = match last {
        'き' => 'か',
        'ぎ' => 'が',
        'し' => 'さ',
        'じ' => 'ざ',
        'ち' => 'た',
        'に' => 'な',
        'ひ' => 'は',
        'び' => 'ば',
        'ぴ' => 'ぱ',
        'み' => 'ま',
        'り' => 'ら',
        'い' => 'わ',
        _ => return None,
    };
    chars.push(a);
    Some(chars.into_iter().collect())
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit18_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit18_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

/// Unit 18 hard `Incorrect` formation errors (must run before near-miss and typo).
pub(super) fn is_unit18_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    _jp_after: &str,
    _jp_before: &str,
) -> bool {
    if !is_unit18_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return false;
    }
    match grammar_slug {
        "passive" => is_passive_structural_error(s, targets),
        "causative" => is_causative_structural_error(s, targets),
        "causative-passive" => is_causative_passive_structural_error(s, targets),
        "sasete-kudasai" => is_sasete_kudasai_structural_error(s, targets),
        "meireikei" => is_meireikei_structural_error(s, targets),
        "nasai" => is_nasai_structural_error(s, targets),
        // Contrast cards: one-kana voice swaps must not fall through to typo forgiveness.
        "contrast-voice" => {
            is_passive_structural_error(s, targets)
                || is_causative_structural_error(s, targets)
                || is_causative_passive_structural_error(s, targets)
        }
        // Potential ら抜き on ichidan targets keeps its register path; Godan passives hard-fail.
        // 帰られる (Rare) is honorific/passive only — potential 帰れる must be Incorrect.
        // Missing-れ garbles (食べらる / 帰らる) are hard Incorrect without opening full Rare
        // (which would also hard-fail ら抜き 食べれる).
        "contrast-rareru" => targets.iter().any(|t| {
            if matches!(t.as_str(), "帰られる" | "かえられる") {
                return matches!(
                    s,
                    "帰れる"
                        | "かえれる"
                        | "帰らる"
                        | "かえらる"
                        | "帰らせる"
                        | "かえらせる"
                        | "帰らされる"
                        | "かえらされる"
                        | "帰られれる"
                        | "かえられれる"
                );
            }
            if let Some(p) = parse_passive(t) {
                if p.kind == PassiveKind::Godan {
                    return is_passive_structural_error(s, std::slice::from_ref(t));
                }
                if p.kind == PassiveKind::Rare {
                    let base = p.stem.strip_suffix("られ").unwrap_or(p.stem);
                    // ×食べらる / ×褒めらる (missing れ) — not ら抜き 食べれる
                    return s == format!("{base}ら{}", p.tail);
                }
            }
            false
        }),
        _ => false,
    }
}

/// Unit 18 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit18_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    _jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit18_slug(grammar_slug) {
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

    // Do NOT offer potential as AlmostRight on passive, or passive as AlmostRight on causative.
    match grammar_slug {
        "passive" => try_register_near_miss(s, targets),
        "causative" => {
            if let Some(hit) = try_short_causative_near_miss(s, targets) {
                return Some(hit);
            }
            try_register_near_miss(s, targets)
        }
        "sasete-kudasai" => {
            if let Some(hit) = try_sasete_short_causative_near_miss(s, targets) {
                return Some(hit);
            }
            if let Some(hit) = try_sasete_itadakemasu_near_miss(s, targets) {
                return Some(hit);
            }
            try_register_near_miss(s, targets)
        }
        "causative-passive" | "nasai" | "contrast-rareru" | "contrast-voice" => {
            try_register_near_miss(s, targets)
        }
        "meireikei" => try_meireikei_yo_register_near_miss(s, targets),
        _ => None,
    }
}

/// For Unit 18 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path (structural, boundary, typo). Other units unchanged.
pub(super) fn unit18_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit18_slug(grammar_slug) {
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
    use super::*;

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    #[test]
    fn unit18_slug_gate_blocks_other_units() {
        assert!(is_unit18_slug("passive"));
        assert!(is_unit18_slug("causative"));
        assert!(is_unit18_slug("causative-passive"));
        assert!(is_unit18_slug("sasete-kudasai"));
        assert!(is_unit18_slug("meireikei"));
        assert!(is_unit18_slug("nasai"));
        assert!(is_unit18_slug("contrast-rareru"));
        assert!(is_unit18_slug("contrast-voice"));
        assert!(!is_unit18_slug("potential"));
        assert!(!is_unit18_slug("te-form"));
        assert!(!is_unit18_structural_error(
            "食べらる",
            &["食べられる".into()],
            "",
            "potential",
            "。",
            ""
        ));
        assert!(
            try_unit18_emoji_exact_correct("😀食べられた", &["食べられた".into()], "potential")
                .is_none()
        );
        assert!(
            try_unit18_near_miss("書かす", &["書かせる".into()], "", "potential", "。", "")
                .is_none()
        );
    }

    #[test]
    fn unit18_emoji_exact_correct_parity() {
        let targets = vec![n("褒められました")];
        assert_eq!(
            try_unit18_emoji_exact_correct(&n("😀褒められました"), &targets, "passive"),
            Some(n("褒められました"))
        );
        assert_eq!(
            try_unit18_emoji_exact_correct(&n("🌸褒められました"), &targets, "passive"),
            Some(n("褒められました"))
        );
        // Bare exact is handled by the main Correct path, not this helper.
        assert!(
            try_unit18_emoji_exact_correct(&n("褒められました"), &targets, "passive").is_none()
        );
        assert!(
            try_unit18_emoji_exact_correct(&n("😀褒められました"), &targets, "te-form").is_none()
        );
    }

    #[test]
    fn unit18_passive_formation_wrongs_are_structural() {
        let cases: &[(&str, &str)] = &[
            ("書かれる", "書かられる"),
            ("食べられる", "食べらる"),
            ("褒められる", "褒めらる"),
            ("される", "しられる"),
            ("来られる", "来れられる"),
            ("こられる", "これられる"),
            ("言われる", "言あれる"),
            ("食べられた", "食べらた"),
            ("食べられた", "食べれられた"),
            ("褒められました", "褒めらました"),
            ("盗まれた", "盗まらた"),
            ("盗まれた", "盗まされた"),
            ("盗まれた", "盗むれた"),
            ("ぬすまれた", "ぬすまされた"),
            ("噛まれた", "噛まされた"),
            ("かまれた", "かまされた"),
            ("噛まれた", "噛むれた"),
            ("呼ばれます", "呼ばらます"),
            ("呼ばれます", "呼ばされます"),
            ("よばれます", "よばされます"),
            ("降られて", "降らられて"),
            ("降られて", "降りられて"),
            ("褒められました", "褒めされました"),
            ("食べられた", "食べされた"),
            // Voice garbles that were distance-1 typo bare / Incorrect with emoji
            ("褒められました", "褒られました"),
            ("褒められました", "褒めれれました"),
            ("食べられた", "食べれれた"),
            ("噛まれた", "噛らまれた"),
            ("降られて", "降らされて"),
            ("降られて", "降らせて"),
            ("降られて", "降るれて"),
            ("盗まれた", "盗ませた"),
            ("噛まれた", "噛ませた"),
            ("呼ばれます", "呼ばせます"),
        ];
        for &(target, wrong) in cases {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "passive", "。", ""),
                "{wrong} vs {target} should be structural"
            );
            // emoji parity
            assert!(
                is_unit18_structural_error(
                    &n(&format!("😀{wrong}")),
                    &targets,
                    "",
                    "passive",
                    "。",
                    ""
                ),
                "emoji {wrong} should be structural"
            );
        }
    }

    #[test]
    fn unit18_passive_ra_nuki_is_structural_not_near_miss() {
        for &(target, ra_nuki) in &[
            ("食べられた", "食べれた"),
            ("食べられる", "食べれる"),
            ("食べられます", "食べれます"),
            ("褒められた", "褒めれた"),
        ] {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(ra_nuki), &targets, "", "passive", "。", ""),
                "{ra_nuki} must be structural Incorrect on passive"
            );
            assert!(
                try_unit18_near_miss(&n(ra_nuki), &targets, "", "passive", "。", "").is_none(),
                "{ra_nuki} must not be AlmostRight on passive"
            );
        }
    }

    #[test]
    fn unit18_causative_formation_wrongs_are_structural() {
        let cases: &[(&str, &str)] = &[
            ("食べさせる", "食べらせる"),
            ("書かせる", "書きさせる"),
            ("来させる", "来させれる"),
            ("こさせる", "こさせれる"),
            ("させる", "しさせる"),
            ("掃除させる", "掃除しさせる"),
            ("言わせる", "言あせる"),
            ("遊ばせる", "遊ばさせる"),
            ("泣かせる", "泣かさせる"),
            ("食べさせた", "食べらせた"),
            ("書かせます", "書きさせます"),
            ("遊ばせた", "遊ばさせた"),
            ("泣かせた", "泣かさせた"),
            ("掃除させた", "掃除しさせた"),
            ("報告させる", "報告しさせる"),
            ("報告させる", "報告される"),
            ("報告させる", "報告せる"),
            ("報告させる", "報告させれる"),
            ("報告させる", "報告すさせる"),
            ("報告させる", "報告しせる"),
            ("ほうこくさせる", "ほうこくされる"),
            ("ほうこくさせる", "ほうこくさせれる"),
            ("食べさせた", "食べせた"),
            ("掃除させた", "掃除された"),
            ("掃除させた", "掃除しせた"),
            ("食べさせた", "食べれさせた"),
            ("書かせます", "書かれます"),
            ("書かせます", "書かせれます"),
            ("遊ばせた", "遊ばれた"),
            ("泣かせた", "泣かれた"),
        ];
        for &(target, wrong) in cases {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "causative", "。", ""),
                "{wrong} vs {target} should be structural"
            );
            assert!(
                is_unit18_structural_error(
                    &n(&format!("🌸{wrong}")),
                    &targets,
                    "",
                    "causative",
                    "。",
                    ""
                ),
                "emoji {wrong} should be structural"
            );
        }
    }

    #[test]
    fn unit18_short_causative_is_near_miss_register_not_structural() {
        let cases: &[(&str, &str)] = &[
            ("書かせる", "書かす"),
            ("書かせます", "書かします"),
            ("食べさせる", "食べさす"),
            ("遊ばせる", "遊ばす"),
            ("泣かせる", "泣かす"),
            ("食べさせた", "食べさした"),
        ];
        for &(target, short) in cases {
            let targets = vec![n(target)];
            assert!(
                !is_unit18_structural_error(&n(short), &targets, "", "causative", "。", ""),
                "{short} must NOT be structural"
            );
            let hit = try_unit18_near_miss(&n(short), &targets, "", "causative", "。", "");
            let (msg, cat) = hit.expect("short causative should near-miss");
            assert_eq!(cat, "register");
            assert!(
                msg.contains("short colloquial causative"),
                "unexpected msg: {msg}"
            );
        }
    }

    #[test]
    fn unit18_register_plain_polite_near_miss() {
        // Passive
        let targets = vec![n("褒められました")];
        let (msg, cat) =
            try_unit18_near_miss(&n("褒められた"), &targets, "", "passive", "。", "").unwrap();
        assert_eq!(cat, "register");
        assert!(msg.contains("polite") || msg.contains("register"));

        let targets = vec![n("食べられた")];
        let (_, cat) =
            try_unit18_near_miss(&n("食べられました"), &targets, "", "passive", "。", "").unwrap();
        assert_eq!(cat, "register");

        // Causative
        let targets = vec![n("食べさせた")];
        let (_, cat) =
            try_unit18_near_miss(&n("食べさせました"), &targets, "", "causative", "。", "")
                .unwrap();
        assert_eq!(cat, "register");

        let targets = vec![n("書かせます")];
        let (_, cat) =
            try_unit18_near_miss(&n("書かせる"), &targets, "", "causative", "。", "").unwrap();
        assert_eq!(cat, "register");
    }

    #[test]
    fn unit18_multibyte_safety_smoke() {
        // Decorative emoji + CJK must never panic on char boundaries.
        let targets = vec![n("噛まれた")];
        let _ = try_unit18_emoji_exact_correct(&n("🌸噛まれた"), &targets, "passive");
        let _ = is_unit18_structural_error(&n("😀噛まらた"), &targets, "", "passive", "。", "犬に");
        let _ = try_unit18_near_miss(&n("🌸噛まれました"), &targets, "", "passive", "。", "犬に");
        // Input that is only emoji / empty after strip
        assert!(!is_unit18_structural_error(
            "😀", &targets, "", "passive", "。", ""
        ));
        assert!(try_unit18_near_miss("🌸", &targets, "", "passive", "。", "").is_none());
    }

    #[test]
    fn unit18_no_potential_almost_right_on_passive() {
        // 食べれる is structural Incorrect; never synonym/register AlmostRight.
        let targets = vec![n("食べられた")];
        assert!(is_unit18_structural_error(
            &n("食べれた"),
            &targets,
            "past · had cake eaten",
            "passive",
            "。",
            "弟にケーキを"
        ));
        assert!(
            try_unit18_near_miss(
                &n("食べれた"),
                &targets,
                "past · had cake eaten",
                "passive",
                "。",
                "弟にケーキを"
            )
            .is_none()
        );
    }

    #[test]
    fn unit18_part2_formation_wrongs_are_structural() {
        let cases: &[(&str, &str, &str)] = &[
            ("causative-passive", "食べさせられた", "食べさせれる"),
            ("causative-passive", "話させられた", "話さされる"),
            ("causative-passive", "書かされた", "書かさせられる"),
            ("causative-passive", "来させられた", "来させられれる"),
            ("causative-passive", "させられた", "しさせられる"),
            ("sasete-kudasai", "行かせてください", "行かせるください"),
            ("sasete-kudasai", "休ませてください", "させるください"),
            ("sasete-kudasai", "説明させてください", "させてくださいます"),
            ("meireikei", "食べろ", "食べれ"),
            ("meireikei", "来い", "来ろ"),
            ("meireikei", "しろ", "しれ"),
            ("meireikei", "行くな", "行けな"),
            ("nasai", "食べなさい", "食べるなさい"),
            ("nasai", "食べなさい", "食べてなさい"),
            ("nasai", "しなさい", "しなさいます"),
        ];
        for &(slug, target, wrong) in cases {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", slug, "。", ""),
                "{wrong} vs {target} on {slug}"
            );
            assert!(
                is_unit18_structural_error(&n(&format!("🌸{wrong}")), &targets, "", slug, "。", ""),
                "emoji {wrong} on {slug}"
            );
        }
    }

    #[test]
    fn unit18_part2_emoji_exact_and_register_parity() {
        let targets = vec![n("食べなさい")];
        assert_eq!(
            try_unit18_emoji_exact_correct(&n("😀食べなさい"), &targets, "nasai"),
            Some(n("食べなさい"))
        );
        let targets = vec![n("飲まされた")];
        let (_, cat) = try_unit18_near_miss(
            &n("飲まされました"),
            &targets,
            "",
            "causative-passive",
            "。",
            "",
        )
        .expect("register near-miss");
        assert_eq!(cat, "register");
    }

    #[test]
    fn unit18_ardin_review_grading_structural_cases() {
        // r4916574315 contrast-voice / contrast-rareru voice swaps → Incorrect
        let cv: &[(&str, &str)] = &[
            ("書かせる", "書かれる"),
            ("書かせる", "書かさせる"),
            ("書かされる", "書かれる"),
            ("書かされる", "書かさせられる"),
            ("書かされる", "書かせれる"),
            ("書かされる", "書かさせる"),
            ("食べさせられる", "食べさせれる"),
            ("食べさせる", "食べらせる"),
            ("食べさせる", "食べせる"),
            ("呼ばれた", "呼ばされた"),
            ("呼ばれた", "呼ばられた"),
        ];
        for &(target, wrong) in cv {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "contrast-voice", "。", ""),
                "contrast-voice {wrong} vs {target}"
            );
            assert!(
                is_unit18_structural_error(
                    &n(&format!("🌸{wrong}")),
                    &targets,
                    "",
                    "contrast-voice",
                    "。",
                    ""
                ),
                "🌸 contrast-voice {wrong}"
            );
            assert!(
                is_unit18_structural_error(
                    &n(&format!("😀{wrong}")),
                    &targets,
                    "",
                    "contrast-voice",
                    "。",
                    ""
                ),
                "😀 contrast-voice {wrong}"
            );
        }
        let targets = vec![n("噛まれた")];
        for wrong in ["噛まされた", "噛まられた"] {
            assert!(is_unit18_structural_error(
                &n(wrong),
                &targets,
                "",
                "contrast-rareru",
                "。",
                ""
            ));
            assert!(is_unit18_structural_error(
                &n(&format!("🌸{wrong}")),
                &targets,
                "",
                "contrast-rareru",
                "。",
                ""
            ));
        }

        // r4916574358 short CP hosts + voice swaps
        let cp: &[(&str, &str)] = &[
            ("飲まされた", "飲まさせられた"),
            ("飲まされた", "飲ませれた"),
            ("書かされた", "書かせれた"),
            ("待たされた", "待たさせられた"),
            ("歌わされた", "歌わさせられた"),
            ("飲まされた", "飲まれた"),
            ("飲まされた", "飲ませた"),
            ("食べさせられた", "食べれた"),
            ("食べさせられた", "食べせた"),
        ];
        for &(target, wrong) in cp {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "causative-passive", "。", ""),
                "CP {wrong} vs {target}"
            );
            assert!(is_unit18_structural_error(
                &n(&format!("😀{wrong}")),
                &targets,
                "",
                "causative-passive",
                "。",
                ""
            ));
        }

        // r4916574370 opposite / unconjugated / しさせて
        let mei: &[(&str, &str)] = &[
            ("行くな", "行きな"),
            ("行くな", "いきな"),
            ("食べろ", "食べる"),
            ("食べろ", "たべる"),
            ("止まれ", "止まる"),
            ("止まれ", "とまる"),
        ];
        for &(target, wrong) in mei {
            let targets = vec![n(target)];
            assert!(is_unit18_structural_error(
                &n(wrong),
                &targets,
                "",
                "meireikei",
                "。",
                ""
            ));
            assert!(is_unit18_structural_error(
                &n(&format!("🌸{wrong}")),
                &targets,
                "",
                "meireikei",
                "。",
                ""
            ));
        }
        let targets = vec![n("説明させてください")];
        assert!(is_unit18_structural_error(
            &n("説明しさせてください"),
            &targets,
            "",
            "sasete-kudasai",
            "。",
            ""
        ));
        assert!(is_unit18_structural_error(
            &n("🌸説明しさせてください"),
            &targets,
            "",
            "sasete-kudasai",
            "。",
            ""
        ));

        // Teacher re-review: nasai wrong stems
        let nasai: &[(&str, &str)] = &[
            ("食べなさい", "食べらなさい"),
            ("食べなさい", "食べれなさい"),
            ("食べなさい", "食べりなさい"),
            ("寝なさい", "寝りなさい"),
            ("答えなさい", "答えりなさい"),
            ("勉強しなさい", "勉強すなさい"),
            ("しなさい", "すなさい"),
        ];
        for &(target, wrong) in nasai {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "nasai", "。", ""),
                "nasai {wrong} vs {target}"
            );
            assert!(is_unit18_structural_error(
                &n(&format!("🌸{wrong}")),
                &targets,
                "",
                "nasai",
                "。",
                ""
            ));
            assert!(is_unit18_structural_error(
                &n(&format!("😀{wrong}")),
                &targets,
                "",
                "nasai",
                "。",
                ""
            ));
        }
        // Nなさい may stay non-structural (typo path), including multi-target cards
        let benkyou_targets = [
            n("勉強しなさい"),
            n("べんきょうしなさい"),
            n("勉強をしなさい"),
            n("べんきょうをしなさい"),
        ];
        assert!(!is_unit18_structural_error(
            &n("勉強なさい"),
            &benkyou_targets,
            "",
            "nasai",
            "。",
            ""
        ));
        assert!(!is_unit18_structural_error(
            &n("べんきょうなさい"),
            &benkyou_targets,
            "",
            "nasai",
            "。",
            ""
        ));
        assert!(!is_unit18_structural_error(
            &n("掃除なさい"),
            &[n("掃除しなさい"), n("そうじしなさい")],
            "",
            "nasai",
            "。",
            ""
        ));
        // Spelling slips on the right host stay typo (not structural)
        assert!(!is_unit18_structural_error(
            &n("べんきょしなさい"),
            &benkyou_targets,
            "",
            "nasai",
            "。",
            ""
        ));
        assert!(!is_unit18_structural_error(
            &n("そじしなさい"),
            &[n("掃除しなさい"), n("そうじしなさい")],
            "",
            "nasai",
            "。",
            ""
        ));
        assert!(!is_unit18_structural_error(
            &n("こたええなさい"),
            &[n("答えなさい"), n("こたえなさい")],
            "",
            "nasai",
            "。",
            ""
        ));

        // r4917770757: 帰れる on 帰られる honorific card → Incorrect
        let kaeru_targets = vec![n("帰られる"), n("かえられる")];
        for wrong in [
            "帰れる",
            "かえれる",
            "帰らせる",
            "帰らされる",
            "帰られれる",
            "かえられれる",
        ] {
            assert!(
                is_unit18_structural_error(
                    &n(wrong),
                    &kaeru_targets,
                    "",
                    "contrast-rareru",
                    "。",
                    ""
                ),
                "contrast-rareru {wrong}"
            );
            assert!(is_unit18_structural_error(
                &n(&format!("🌸{wrong}")),
                &kaeru_targets,
                "",
                "contrast-rareru",
                "。",
                ""
            ));
            assert!(is_unit18_structural_error(
                &n(&format!("😀{wrong}")),
                &kaeru_targets,
                "",
                "contrast-rareru",
                "。",
                ""
            ));
        }
        // ら抜き on ichidan potential card must NOT become structural via Rare arm
        assert!(!is_unit18_structural_error(
            &n("食べれる"),
            &[n("食べられる")],
            "",
            "contrast-rareru",
            "。",
            ""
        ));

        // Teacher re-review: meireikei host-derived wrongs
        let mei2: &[(&str, &str)] = &[
            ("止まれ", "止まろ"),
            ("止まれ", "とまろ"),
            ("止まれ", "止まれる"),
            ("食べろ", "食べり"),
            ("食べろ", "食べらろ"),
            ("食べろ", "食べれろ"),
            ("行くな", "行くなら"),
        ];
        for &(target, wrong) in mei2 {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", "meireikei", "。", ""),
                "meirei {wrong} vs {target}"
            );
            assert!(is_unit18_structural_error(
                &n(&format!("😀{wrong}")),
                &targets,
                "",
                "meireikei",
                "。",
                ""
            ));
        }

        // ×食べささせられた / ×開けささせてもらえます
        assert!(is_unit18_structural_error(
            &n("食べささせられた"),
            &[n("食べさせられた")],
            "",
            "causative-passive",
            "。",
            ""
        ));
        assert!(is_unit18_structural_error(
            &n("🌸食べささせられた"),
            &[n("食べさせられた")],
            "",
            "causative-passive",
            "。",
            ""
        ));
        assert!(is_unit18_structural_error(
            &n("開けささせてもらえますか"),
            &[n("開けさせてもらえますか")],
            "",
            "sasete-kudasai",
            "。",
            ""
        ));
        assert!(is_unit18_structural_error(
            &n("😀開けささせてもらえますか"),
            &[n("開けさせてもらえますか")],
            "",
            "sasete-kudasai",
            "。",
            ""
        ));
    }

    #[test]
    fn unit18_part2_followup_p3_grading_nits() {
        // 1) CP garbles → hard Incorrect
        let cp: &[(&str, &str)] = &[
            ("書かされた", "書かさされた"),
            ("書かされた", "書かかされた"),
            ("かかされた", "かかさされた"),
            ("かかされた", "かかかされた"),
        ];
        for &(target, wrong) in cp {
            let targets = vec![n(target)];
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    is_unit18_structural_error(
                        &n(&format!("{prefix}{wrong}")),
                        &targets,
                        "",
                        "causative-passive",
                        "。",
                        ""
                    ),
                    "CP {prefix}{wrong} vs {target}"
                );
            }
        }

        // 2) contrast-rareru missing-れ garbles
        let rareru: &[(&str, &str)] = &[
            ("食べられる", "食べらる"),
            ("たべられる", "たべらる"),
            ("帰られる", "帰らる"),
            ("かえられる", "かえらる"),
        ];
        for &(target, wrong) in rareru {
            let targets = vec![n(target)];
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    is_unit18_structural_error(
                        &n(&format!("{prefix}{wrong}")),
                        &targets,
                        "",
                        "contrast-rareru",
                        "。",
                        ""
                    ),
                    "rareru {prefix}{wrong} vs {target}"
                );
            }
        }
        // ら抜き on ichidan potential card still not structural
        assert!(!is_unit18_structural_error(
            &n("食べれる"),
            &[n("食べられる")],
            "",
            "contrast-rareru",
            "。",
            ""
        ));

        // 3) ×しりなさい hard Incorrect; kana slip inside なさい stays typo
        for prefix in ["", "🌸", "😀"] {
            assert!(is_unit18_structural_error(
                &n(&format!("{prefix}しりなさい")),
                &[n("しなさい")],
                "",
                "nasai",
                "。",
                ""
            ));
            assert!(!is_unit18_structural_error(
                &n(&format!("{prefix}しなさあい")),
                &[n("しなさい")],
                "",
                "nasai",
                "。",
                ""
            ));
        }

        // 4) sasete short causative + いただけます → AlmostRight[register]
        let short_cases: &[(&str, &str)] = &[
            ("行かせてください", "行かしてください"),
            ("いかせてください", "いかしてください"),
            ("説明させてください", "説明さしてください"),
            ("せつめいさせてください", "せつめいさしてください"),
        ];
        for &(target, short) in short_cases {
            let targets = vec![n(target)];
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    !is_unit18_structural_error(
                        &n(&format!("{prefix}{short}")),
                        &targets,
                        "",
                        "sasete-kudasai",
                        "。",
                        ""
                    ),
                    "{prefix}{short} must not be structural"
                );
                let (_, cat) = try_unit18_near_miss(
                    &n(&format!("{prefix}{short}")),
                    &targets,
                    "",
                    "sasete-kudasai",
                    "。",
                    "",
                )
                .unwrap_or_else(|| panic!("register near-miss for {prefix}{short}"));
                assert_eq!(cat, "register", "{prefix}{short}");
            }
        }
        let itadaku_targets = vec![n("開けさせてもらえます"), n("あけさせてもらえます")];
        for input in [
            "開けさせていただけます",
            "開けさせていただけますか",
            "あけさせていただけます",
        ] {
            for prefix in ["", "🌸", "😀"] {
                let (_, cat) = try_unit18_near_miss(
                    &n(&format!("{prefix}{input}")),
                    &itadaku_targets,
                    "",
                    "sasete-kudasai",
                    "か。",
                    "",
                )
                .unwrap_or_else(|| panic!("いただける near-miss for {prefix}{input}"));
                assert_eq!(cat, "register", "{prefix}{input}");
            }
        }

        // 5) written よ-form: せよ / 食べよ → AlmostRight[register]
        let yo_cases: &[(&str, &str)] =
            &[("しろ", "せよ"), ("食べろ", "食べよ"), ("たべろ", "たべよ")];
        for &(target, yo) in yo_cases {
            let targets = vec![n(target)];
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    !is_unit18_structural_error(
                        &n(&format!("{prefix}{yo}")),
                        &targets,
                        "",
                        "meireikei",
                        "。",
                        ""
                    ),
                    "{prefix}{yo} must not be structural"
                );
                let (_, cat) = try_unit18_near_miss(
                    &n(&format!("{prefix}{yo}")),
                    &targets,
                    "",
                    "meireikei",
                    "。",
                    "",
                )
                .unwrap_or_else(|| panic!("yo-form register for {prefix}{yo}"));
                assert_eq!(cat, "register", "{prefix}{yo}");
            }
        }

        // 6) review 4918699537: しよ on しろ → Incorrect (not written-style register)
        let shiro_targets = vec![n("しろ")];
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}しよ");
            assert!(
                !is_unit18_structural_error(&n(&input), &shiro_targets, "", "meireikei", "。", ""),
                "{input} must not be structural"
            );
            assert!(
                try_unit18_near_miss(&n(&input), &shiro_targets, "", "meireikei", "。", "")
                    .is_none(),
                "{input} must be Incorrect (no written-style register)"
            );
        }
        // せよ on しろ still AlmostRight[register]
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}せよ");
            let (_, cat) =
                try_unit18_near_miss(&n(&input), &shiro_targets, "", "meireikei", "。", "")
                    .unwrap_or_else(|| panic!("せよ register for {input}"));
            assert_eq!(cat, "register", "{input}");
        }

        // 7) short causative + もらえます(か) → AlmostRight[register]
        let moraemasu_targets = vec![n("開けさせてもらえます"), n("あけさせてもらえます")];
        for input in [
            "開けさしてもらえます",
            "開けさしてもらえますか",
            "あけさしてもらえます",
            "あけさしてもらえますか",
        ] {
            for prefix in ["", "🌸", "😀"] {
                let (_, cat) = try_unit18_near_miss(
                    &n(&format!("{prefix}{input}")),
                    &moraemasu_targets,
                    "",
                    "sasete-kudasai",
                    "か。",
                    "",
                )
                .unwrap_or_else(|| panic!("short causative moraemasu for {prefix}{input}"));
                assert_eq!(cat, "register", "{prefix}{input}");
            }
        }

        // 8) 来よ / こよ on 来い → AlmostRight[register]
        let koi_targets = vec![n("来い"), n("こい")];
        for input in ["来よ", "こよ"] {
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    !is_unit18_structural_error(
                        &n(&format!("{prefix}{input}")),
                        &koi_targets,
                        "",
                        "meireikei",
                        "。",
                        ""
                    ),
                    "{prefix}{input} must not be structural"
                );
                let (_, cat) = try_unit18_near_miss(
                    &n(&format!("{prefix}{input}")),
                    &koi_targets,
                    "",
                    "meireikei",
                    "。",
                    "",
                )
                .unwrap_or_else(|| panic!("kuru yo-form register for {prefix}{input}"));
                assert_eq!(cat, "register", "{prefix}{input}");
            }
        }

        // 9) review 4918699554: しらなさい / そなさい → Incorrect; typos stay non-structural
        let shinasai = vec![n("しなさい")];
        for input in ["しらなさい", "そなさい"] {
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    is_unit18_structural_error(
                        &n(&format!("{prefix}{input}")),
                        &shinasai,
                        "",
                        "nasai",
                        "。",
                        ""
                    ),
                    "{prefix}{input} must be structural Incorrect"
                );
            }
        }
        for input in ["しなさあい"] {
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    !is_unit18_structural_error(
                        &n(&format!("{prefix}{input}")),
                        &shinasai,
                        "",
                        "nasai",
                        "。",
                        ""
                    ),
                    "{prefix}{input} must stay typo (non-structural)"
                );
            }
        }
        let benkyou = vec![n("勉強しなさい"), n("べんきょうしなさい")];
        for input in [
            "勉強しらなさい",
            "勉強そなさい",
            "べんきょうしらなさい",
            "べんきょうそなさい",
            "勉強をしらなさい",
            "勉強をそなさい",
            "べんきょうをしらなさい",
            "べんきょうをそなさい",
        ] {
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    is_unit18_structural_error(
                        &n(&format!("{prefix}{input}")),
                        &benkyou,
                        "",
                        "nasai",
                        "。",
                        ""
                    ),
                    "{prefix}{input} must be structural Incorrect"
                );
            }
        }
        for input in ["勉強なさい", "べんきょしなさい"] {
            for prefix in ["", "🌸", "😀"] {
                assert!(
                    !is_unit18_structural_error(
                        &n(&format!("{prefix}{input}")),
                        &benkyou,
                        "",
                        "nasai",
                        "。",
                        ""
                    ),
                    "{prefix}{input} must stay typo (non-structural)"
                );
            }
        }
    }
}
