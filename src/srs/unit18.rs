//! Unit 18 grading (Parts 1–3): passive / causative / causative-passive /
//! させてください / imperative / なさい / voice contrasts / 尊敬語 / 謙譲語.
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
//!
//! # Part 3 keigo decisions
//! - `お食べになる` → AlmostRight[`register`] preferring 召し上がる (not Incorrect).
//! - `お召し上がりになる` → Correct when listed as alt_answer (accepted 二重敬語).
//! - `おっしゃられる` → Incorrect (二重敬語; prefer おっしゃる).
//! - Plain/polite non-keigo where keigo is cued → AlmostRight[`register`].
//! - Direction errors (humble with superior subject / honorific with 私が) → Incorrect.
//! - NLP: いただきます tags kenjougo; お願いする tags; お世話になる does not tag
//!   お〜になる; まいった / 申し訳 do not tag via 参る / 申す.

/// Unit 18 Parts 1–3 grammar slugs.
const UNIT18_SLUGS: &[&str] = &[
    "passive",
    "causative",
    "causative-passive",
    "sasete-kudasai",
    "meireikei",
    "nasai",
    "contrast-rareru",
    "contrast-voice",
    "sonkeigo",
    "kenjougo",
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
        push_unique(&mut forms, format!("{base}させられ{tail}"));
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
        } else {
            false
        }
    })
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
        if correct_stem.ends_with('し') {
            let noun = correct_stem.strip_suffix('し').unwrap_or("");
            let noun_core = noun.strip_suffix('を').unwrap_or(noun);
            for bad in ["す", "さ", "せ"] {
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
// Part 3: sonkeigo / kenjougo
// ---------------------------------------------------------------------------

fn jp_before_has_superior_subject(before: &str) -> bool {
    before.contains("先生が")
        || before.contains("せんせいが")
        || before.contains("社長が")
        || before.contains("しゃちょうが")
        || before.contains("お客様が")
        || before.contains("おきゃくさまが")
        || before.contains("お客さんが")
        || before.contains("おきゃくさんが")
        || before.contains("先生は")
        || before.contains("せんせいは")
        || before.contains("社長は")
        || before.contains("しゃちょうは")
        || before.contains("お客様は")
        || before.contains("おきゃくさまは")
}

fn jp_before_has_watashi_subject(before: &str) -> bool {
    before.contains("私が")
        || before.contains("わたしが")
        || before.contains("私は")
        || before.contains("わたしは")
        || before.contains("僕が")
        || before.contains("ぼくが")
        || before.contains("俺が")
        || before.contains("おれが")
}

fn looks_like_humble_fill(s: &str) -> bool {
    s.contains("参り")
        || s.contains("まいり")
        || s.contains("参る")
        || s.contains("まいる")
        || s.contains("お待ちし")
        || s.contains("おまちし")
        || s.contains("拝見")
        || s.contains("はいけん")
        || s.contains("申し")
        || s.contains("もうし")
        || s.contains("お送りし")
        || s.contains("おおくりし")
        || s.contains("お持ちし")
        || s.contains("おもちし")
        || s.contains("ご案内し")
        || s.contains("ごあんないし")
        || s.contains("いたします")
        || s.contains("いたす")
}

fn looks_like_honorific_fill(s: &str) -> bool {
    s.contains("いらっしゃ")
        || s.contains("おっしゃ")
        || s.contains("召し上が")
        || s.contains("めしあが")
        || s.contains("ご覧")
        || s.contains("ごらん")
        || s.contains("なさいます")
        || s.contains("なさる")
        || s.contains("くださいます")
        || s.contains("くださる")
        || s.contains("お読みに")
        || s.contains("およみに")
        || s.contains("お待ちに")
        || s.contains("おまちに")
        || s.contains("お帰りに")
        || s.contains("おかえりに")
        || s.contains("になります")
        || s.contains("になる")
}

const SONKEIGO_ABSOLUTE_WRONG: &[&str] = &[
    "いらっしゃります",
    "おっしゃります",
    "なさります",
    "くださります",
    "お見になる",
    "お見になります",
    "お見になりました",
    "おみになる",
    "おみになります",
    "ご覧する",
    "ご覧します",
    "ごらんする",
    "ごらんします",
    "拝見になる",
    "拝見になります",
    "はいけんになる",
    "はいけんになります",
    "お来になる",
    "お来になります",
    "おきになる",
    "おきになります",
    "お行きになる",
    "お行きになります",
    "おいきになる",
    "おいきになります",
    "おっしゃられる",
    "おっしゃられます",
    "おっしゃられました",
];

const KENJOUGO_ABSOLUTE_WRONG: &[&str] = &[
    "拝見になる",
    "拝見になります",
    "はいけんになる",
    "はいけんになります",
    "ご覧する",
    "ご覧します",
    "ごらんする",
    "ごらんします",
    "いらっしゃります",
    "おっしゃります",
];

fn host_derived_keigo_wrongs(target: &str) -> Vec<String> {
    let mut out = Vec::new();
    if target.contains("いらっしゃ") {
        push_unique(&mut out, "いらっしゃります".into());
        push_unique(&mut out, "お来になる".into());
        push_unique(&mut out, "お来になります".into());
        push_unique(&mut out, "お行きになる".into());
        push_unique(&mut out, "お行きになります".into());
        push_unique(&mut out, "おきになる".into());
        push_unique(&mut out, "おいきになる".into());
    }
    if target.contains("おっしゃ") {
        push_unique(&mut out, "おっしゃります".into());
        push_unique(&mut out, "おっしゃられる".into());
        push_unique(&mut out, "おっしゃられます".into());
        push_unique(&mut out, "おっしゃられました".into());
    }
    if target.contains("なさ") {
        push_unique(&mut out, "なさります".into());
    }
    if target.contains("くださ") {
        push_unique(&mut out, "くださります".into());
    }
    if target.contains("ご覧") || target.contains("ごらん") {
        push_unique(&mut out, "ご覧する".into());
        push_unique(&mut out, "ご覧します".into());
        push_unique(&mut out, "ごらんする".into());
        push_unique(&mut out, "ごらんします".into());
        push_unique(&mut out, "お見になる".into());
        push_unique(&mut out, "お見になります".into());
        push_unique(&mut out, "おみになる".into());
        push_unique(&mut out, "おみになります".into());
    }
    if target.contains("拝見") || target.contains("はいけん") {
        push_unique(&mut out, "拝見になる".into());
        push_unique(&mut out, "拝見になります".into());
        push_unique(&mut out, "はいけんになる".into());
        push_unique(&mut out, "はいけんになります".into());
    }
    // お〜になります ↔ お〜します swaps on matching stems
    if let Some(stem) = target
        .strip_prefix('お')
        .and_then(|r| r.strip_suffix("になります"))
    {
        push_unique(&mut out, format!("お{stem}します"));
        push_unique(&mut out, format!("お{stem}する"));
        // Wrong prefix ご〜になる; missing お; dictionary/te-ish stems
        push_unique(&mut out, format!("ご{stem}になります"));
        push_unique(&mut out, format!("ご{stem}になる"));
        push_unique(&mut out, format!("{stem}になります"));
        push_unique(&mut out, format!("{stem}になる"));
        // Non-ます stem shapes (読む / 読ん for 読み)
        if let Some(core) = stem.strip_suffix('み') {
            push_unique(&mut out, format!("お{core}むになります"));
            push_unique(&mut out, format!("お{core}んになります"));
        }
        if let Some(core) = stem.strip_suffix('り') {
            push_unique(&mut out, format!("お{core}るになります"));
            push_unique(&mut out, format!("お{core}ってになります"));
        }
        if let Some(core) = stem.strip_suffix('き') {
            push_unique(&mut out, format!("お{core}くになります"));
            push_unique(&mut out, format!("お{core}いてになります"));
        }
    }
    if let Some(stem) = target
        .strip_prefix('お')
        .and_then(|r| r.strip_suffix("します"))
        .or_else(|| {
            target
                .strip_prefix('お')
                .and_then(|r| r.strip_suffix("いたします"))
        })
    {
        push_unique(&mut out, format!("お{stem}になります"));
        push_unique(&mut out, format!("お{stem}になる"));
        push_unique(&mut out, format!("ご{stem}します"));
        push_unique(&mut out, format!("ご{stem}する"));
        push_unique(&mut out, format!("ご{stem}いたします"));
        // Non-ます stem: 送るします for 送り
        if let Some(core) = stem.strip_suffix('り') {
            push_unique(&mut out, format!("お{core}るします"));
            push_unique(&mut out, format!("お{core}るいたします"));
        }
    }
    if let Some(noun) = target
        .strip_prefix('ご')
        .and_then(|r| r.strip_suffix("になります"))
    {
        push_unique(&mut out, format!("ご{noun}します"));
        push_unique(&mut out, format!("ご{noun}する"));
    }
    if let Some(noun) = target
        .strip_prefix('ご')
        .and_then(|r| r.strip_suffix("します"))
        .or_else(|| {
            target
                .strip_prefix('ご')
                .and_then(|r| r.strip_suffix("いたします"))
        })
    {
        push_unique(&mut out, format!("ご{noun}になります"));
        push_unique(&mut out, format!("ご{noun}になる"));
        // Wrong honorific prefix お for Sino-Japanese ご〜する
        push_unique(&mut out, format!("お{noun}します"));
        push_unique(&mut out, format!("お{noun}する"));
        push_unique(&mut out, format!("お{noun}いたします"));
    }
    out
}

fn o_naru_stems(targets: &[String]) -> Vec<String> {
    let mut stems = Vec::new();
    for t in targets {
        if t.contains("召し上が") || t.contains("めしあが") {
            continue;
        }
        if let Some(stem) = t
            .strip_prefix('お')
            .and_then(|r| r.strip_suffix("になります"))
        {
            push_unique(&mut stems, stem.to_string());
        }
    }
    stems
}

fn o_suru_stems(targets: &[String]) -> Vec<String> {
    let mut stems = Vec::new();
    for t in targets {
        if t.contains("召し上が") || t.contains("めしあが") {
            continue;
        }
        if let Some(stem) = t
            .strip_prefix('お')
            .and_then(|r| r.strip_suffix("いたします"))
            .or_else(|| t.strip_prefix('お').and_then(|r| r.strip_suffix("します")))
        {
            push_unique(&mut stems, stem.to_string());
        }
    }
    stems
}

fn go_suru_nouns(targets: &[String]) -> Vec<String> {
    let mut nouns = Vec::new();
    for t in targets {
        if let Some(noun) = t
            .strip_prefix('ご')
            .and_then(|r| r.strip_suffix("いたします"))
            .or_else(|| t.strip_prefix('ご').and_then(|r| r.strip_suffix("します")))
        {
            push_unique(&mut nouns, noun.to_string());
        }
    }
    nouns
}

/// Wrong お/ご＋X＋になります／します／いたします frames (prefix or non-ます stem).
/// Scoped so お食べになります (register near-miss for 召し上がる) is not caught here.
/// Dictionary-form keigo (お読みになる / お送りする) must NOT hard-fail when it matches
/// any target's stem — including when a kana alt stem differs (読み vs よみ).
fn is_ogo_frame_formation_error(s: &str, targets: &[String]) -> bool {
    let naru_stems = o_naru_stems(targets);
    let suru_stems = o_suru_stems(targets);
    let go_nouns = go_suru_nouns(targets);

    // Missing お/ご: 読みになります / 送りします / 送りいたします
    for stem in &naru_stems {
        if s == format!("{stem}になります") || s == format!("{stem}になる") {
            return true;
        }
        if s == format!("ご{stem}になります") || s == format!("ご{stem}になる") {
            return true;
        }
    }
    for stem in &suru_stems {
        if s == format!("{stem}します")
            || s == format!("{stem}する")
            || s == format!("{stem}いたします")
            || s == format!("{stem}致します")
        {
            return true;
        }
        if s == format!("ご{stem}します")
            || s == format!("ご{stem}する")
            || s == format!("ご{stem}いたします")
        {
            return true;
        }
    }
    for noun in &go_nouns {
        if s == format!("お{noun}します")
            || s == format!("お{noun}する")
            || s == format!("お{noun}いたします")
        {
            return true;
        }
    }

    // Non-ます stem inside お〜になる / お〜する — only if inner matches NONE of the targets
    if let Some(inner) = s
        .strip_prefix('お')
        .and_then(|r| r.strip_suffix("になります"))
        .or_else(|| s.strip_prefix('お').and_then(|r| r.strip_suffix("になる")))
        && !naru_stems.is_empty()
        && !naru_stems.iter().any(|stem| stem == inner)
    {
        return true;
    }
    if let Some(inner) = s.strip_prefix('お').and_then(|r| {
        r.strip_suffix("いたします")
            .or_else(|| r.strip_suffix("致します"))
            .or_else(|| r.strip_suffix("します"))
            .or_else(|| r.strip_suffix("する"))
    }) && !suru_stems.is_empty()
        && !suru_stems.iter().any(|stem| stem == inner)
    {
        return true;
    }
    false
}

fn is_sonkeigo_structural_error(s: &str, targets: &[String], jp_before: &str) -> bool {
    if SONKEIGO_ABSOLUTE_WRONG.contains(&s) {
        return true;
    }
    if targets
        .iter()
        .any(|t| host_derived_keigo_wrongs(t).iter().any(|w| w == s))
        || is_ogo_frame_formation_error(s, targets)
    {
        return true;
    }
    // Direction: honorific on 私が…
    let before = plain_jp_context(jp_before);
    if jp_before_has_watashi_subject(&before) && looks_like_honorific_fill(s) {
        return true;
    }
    // Direction: humble fill when superior is subject (wrong direction on sonkeigo card)
    if jp_before_has_superior_subject(&before) && looks_like_humble_fill(s) {
        return true;
    }
    false
}

fn is_kenjougo_structural_error(s: &str, targets: &[String], jp_before: &str) -> bool {
    if KENJOUGO_ABSOLUTE_WRONG.contains(&s) {
        return true;
    }
    if SONKEIGO_ABSOLUTE_WRONG.contains(&s) {
        // Shared malformed keigo forms
        return true;
    }
    // 参ります card: 言います is not a typo of うかがいます — wrong special verb.
    if targets
        .iter()
        .any(|t| t.contains("参り") || t.contains("まいり") || t.contains("参る"))
        && matches!(
            s,
            "言います" | "いいます" | "言う" | "いう" | "言いました" | "いいました"
        )
    {
        return true;
    }
    if targets
        .iter()
        .any(|t| host_derived_keigo_wrongs(t).iter().any(|w| w == s))
        || is_ogo_frame_formation_error(s, targets)
    {
        return true;
    }
    let before = plain_jp_context(jp_before);
    // Direction: humble verb with superior subject
    if jp_before_has_superior_subject(&before) && looks_like_humble_fill(s) {
        return true;
    }
    // Direction: honorific on 私が
    if jp_before_has_watashi_subject(&before) && looks_like_honorific_fill(s) {
        return true;
    }
    false
}

/// Plain everyday forms that are register near-misses for keigo targets.
fn plain_register_alternates(target: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |out: &mut Vec<String>, xs: &[&str]| {
        for x in xs {
            if !out.iter().any(|e| e == *x) {
                out.push((*x).to_string());
            }
        }
    };
    if target.contains("いらっしゃ") {
        push(
            &mut out,
            &[
                "来ます",
                "きます",
                "行きます",
                "いきます",
                "います",
                "来ました",
                "行きました",
                "いました",
            ],
        );
    }
    if target.contains("おっしゃ") {
        push(
            &mut out,
            &[
                "言います",
                "いいます",
                "言いました",
                "いいました",
                "言う",
                "いう",
            ],
        );
    }
    if target.contains("召し上が") || target.contains("めしあが") {
        push(
            &mut out,
            &[
                "食べます",
                "たべます",
                "食べました",
                "たべました",
                "飲みます",
                "のみます",
                "食べる",
                "たべる",
            ],
        );
    }
    if target.contains("ご覧") || target.contains("ごらん") {
        push(
            &mut out,
            &[
                "見てください",
                "みてください",
                "見ます",
                "みます",
                "見る",
                "みる",
            ],
        );
    }
    if target.contains("なさ") {
        push(&mut out, &["します", "する", "しました"]);
    }
    if target.contains("くださ") {
        push(&mut out, &["くれます", "くれる", "くれました"]);
    }
    if target.contains("参り") || target.contains("まいり") || target.contains("参る") {
        push(
            &mut out,
            &[
                "行きます",
                "いきます",
                "来ます",
                "きます",
                "行く",
                "いく",
                "来る",
                "くる",
            ],
        );
    }
    if target.contains("申し") || target.contains("もうし") {
        push(&mut out, &["言います", "いいます", "言う", "いう"]);
    }
    if target.contains("拝見") || target.contains("はいけん") {
        push(&mut out, &["見ます", "みます", "見る", "みる"]);
    }
    if target.contains("伺") || target.contains("うかが") {
        push(
            &mut out,
            &[
                "聞きます",
                "ききます",
                "行きます",
                "いきます",
                "聞く",
                "きく",
            ],
        );
    }
    // お待ちください → 待ってください
    if target.contains("お待ちください") || target.contains("おまちください") {
        push(&mut out, &["待ってください", "まってください"]);
    }
    // Productive お/ご frames → everyday plain-polite (targets may be kana-folded).
    if let Some(stem) = target
        .strip_prefix('お')
        .and_then(|r| r.strip_suffix("になります"))
    {
        out.push(format!("{stem}ます"));
        if stem == "読み" || stem == "よみ" {
            push(&mut out, &["読みます", "よみます", "読む", "よむ"]);
        }
    }
    if let Some(stem) = target.strip_prefix('お').and_then(|r| {
        r.strip_suffix("いたします")
            .or_else(|| r.strip_suffix("します"))
    }) {
        out.push(format!("{stem}ます"));
        if stem == "送り" || stem == "おくり" {
            push(&mut out, &["送ります", "おくります", "送る", "おくる"]);
        }
    }
    if let Some(noun) = target.strip_prefix('ご').and_then(|r| {
        r.strip_suffix("いたします")
            .or_else(|| r.strip_suffix("します"))
    }) {
        out.push(format!("{noun}します"));
        out.push(format!("{noun}する"));
    }
    if target == "おります" || target.ends_with("ております") {
        push(&mut out, &["います", "いる"]);
    }
    out
}

fn keigo_register_msg() -> (String, &'static str) {
    (
        "Almost! Right meaning, but this card asks for keigo — use the honorific / humble form."
            .into(),
        "register",
    )
}

fn try_keigo_register_near_miss(s: &str, targets: &[String]) -> Option<(String, &'static str)> {
    // お食べになる when target is 召し上がる → AlmostRight preferring 召し上がる
    let meshiagaru_target = targets
        .iter()
        .any(|t| t.contains("召し上が") || t.contains("めしあが"));
    if meshiagaru_target
        && (s.contains("お食べに")
            || s.contains("おたべに")
            || s == "お食べになります"
            || s == "おたべになります"
            || s == "お食べになる"
            || s == "おたべになる")
    {
        return Some((
            "Almost! お食べになる is understood, but 召し上がる is more natural here.".into(),
            "register",
        ));
    }

    for t in targets {
        if plain_register_alternates(t).iter().any(|p| p == s) {
            // Plain / everyday polite where keigo is cued — never "try the casual form".
            return Some(keigo_register_msg());
        }
    }

    // Same お/ご frame, dictionary vs polite (お読みになる ↔ お読みになります)
    for t in targets {
        if let Some(stem) = t
            .strip_prefix('お')
            .and_then(|r| r.strip_suffix("になります"))
            && (s == format!("お{stem}になる") || s == format!("お{stem}になります"))
            && s != t.as_str()
        {
            return Some(register_msg(s.ends_with("ます")));
        }
        if let Some(stem) = t.strip_prefix('お').and_then(|r| {
            r.strip_suffix("いたします")
                .or_else(|| r.strip_suffix("致します"))
                .or_else(|| r.strip_suffix("します"))
        }) && (s == format!("お{stem}する")
            || s == format!("お{stem}します")
            || s == format!("お{stem}いたします"))
            && s != t.as_str()
        {
            return Some(register_msg(
                s.ends_with("ます") || s.ends_with("いたします"),
            ));
        }
        if let Some(noun) = t.strip_prefix('ご').and_then(|r| {
            r.strip_suffix("いたします")
                .or_else(|| r.strip_suffix("致します"))
                .or_else(|| r.strip_suffix("します"))
        }) && (s == format!("ご{noun}する")
            || s == format!("ご{noun}します")
            || s == format!("ご{noun}いたします"))
            && s != t.as_str()
        {
            return Some(register_msg(
                s.ends_with("ます") || s.ends_with("いたします"),
            ));
        }
    }

    // Same keigo stem, polite ↔ plain register (いらっしゃる ↔ いらっしゃいます)
    try_register_near_miss(s, targets)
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
    jp_before: &str,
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
        "sonkeigo" => is_sonkeigo_structural_error(s, targets, jp_before),
        "kenjougo" => is_kenjougo_structural_error(s, targets, jp_before),
        // Contrast cards: one-kana voice swaps must not fall through to typo forgiveness.
        "contrast-voice" => {
            is_passive_structural_error(s, targets)
                || is_causative_structural_error(s, targets)
                || is_causative_passive_structural_error(s, targets)
        }
        // Potential ら抜き on ichidan targets keeps its register path; Godan passives hard-fail.
        // 帰られる (Rare) is honorific/passive only — potential 帰れる must be Incorrect.
        "contrast-rareru" => targets.iter().any(|t| {
            if matches!(t.as_str(), "帰られる" | "かえられる") {
                return matches!(
                    s,
                    "帰れる"
                        | "かえれる"
                        | "帰らせる"
                        | "かえらせる"
                        | "帰らされる"
                        | "かえらされる"
                        | "帰られれる"
                        | "かえられれる"
                );
            }
            parse_passive(t).is_some_and(|p| {
                p.kind == PassiveKind::Godan
                    && is_passive_structural_error(s, std::slice::from_ref(t))
            })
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
        "causative-passive" | "sasete-kudasai" | "nasai" | "contrast-rareru" | "contrast-voice" => {
            try_register_near_miss(s, targets)
        }
        "sonkeigo" | "kenjougo" => try_keigo_register_near_miss(s, targets),
        "meireikei" => None,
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
        assert!(is_unit18_slug("sonkeigo"));
        assert!(is_unit18_slug("kenjougo"));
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
    fn unit18_part3_keigo_formation_direction_register() {
        // Formation Incorrect — bare + emoji parity
        let formation: &[(&str, &str, &str)] = &[
            ("sonkeigo", "いらっしゃいます", "いらっしゃります"),
            ("sonkeigo", "おっしゃいます", "おっしゃります"),
            ("sonkeigo", "なさいます", "なさります"),
            ("sonkeigo", "くださいます", "くださります"),
            ("sonkeigo", "ご覧ください", "お見になる"),
            ("sonkeigo", "ご覧ください", "ご覧する"),
            ("sonkeigo", "いらっしゃいます", "お来になる"),
            ("sonkeigo", "いらっしゃいます", "お行きになる"),
            ("sonkeigo", "おっしゃいます", "おっしゃられる"),
            ("kenjougo", "拝見します", "拝見になる"),
            ("kenjougo", "拝見します", "ご覧する"),
            ("sonkeigo", "お読みになります", "お読みします"),
        ];
        for &(slug, target, wrong) in formation {
            let targets = vec![n(target)];
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", slug, "。", ""),
                "{wrong} vs {target} on {slug}"
            );
            assert!(
                is_unit18_structural_error(&n(&format!("🌸{wrong}")), &targets, "", slug, "。", ""),
                "🌸 {wrong}"
            );
            assert!(
                is_unit18_structural_error(&n(&format!("😀{wrong}")), &targets, "", slug, "。", ""),
                "😀 {wrong}"
            );
        }

        // Direction Incorrect: superior + humble / 私が + honorific
        assert!(is_unit18_structural_error(
            &n("参ります"),
            &[n("いらっしゃいます")],
            "",
            "sonkeigo",
            "。",
            "先生が"
        ));
        assert!(is_unit18_structural_error(
            &n("🌸参ります"),
            &[n("いらっしゃいます")],
            "",
            "sonkeigo",
            "。",
            "社長が"
        ));
        assert!(is_unit18_structural_error(
            &n("お待ちします"),
            &[n("お待ちになります")],
            "",
            "kenjougo",
            "。",
            "お客様が"
        ));
        assert!(is_unit18_structural_error(
            &n("拝見します"),
            &[n("ご覧ください")],
            "",
            "kenjougo",
            "。",
            "お客様が"
        ));
        assert!(is_unit18_structural_error(
            &n("いらっしゃいます"),
            &[n("参ります")],
            "",
            "kenjougo",
            "。",
            "私が"
        ));
        assert!(is_unit18_structural_error(
            &n("😀いらっしゃいます"),
            &[n("参ります")],
            "",
            "sonkeigo",
            "。",
            "わたしが"
        ));

        // Register AlmostRight: plain where keigo cued — message must nudge toward keigo
        let (msg, cat) = try_unit18_near_miss(
            &n("来ます"),
            &[n("いらっしゃいます")],
            "",
            "sonkeigo",
            "。",
            "先生はもう",
        )
        .expect("register near-miss 来ます");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        assert!(!msg.contains("casual"), "{msg}");
        let (msg, cat) = try_unit18_near_miss(
            &n("食べます"),
            &[n("召し上がります")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("register near-miss 食べます");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        let (msg, cat) = try_unit18_near_miss(
            &n("言います"),
            &[n("おっしゃいます")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("register near-miss 言います");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        let (msg, cat) =
            try_unit18_near_miss(&n("🌸行きます"), &[n("参ります")], "", "kenjougo", "。", "")
                .expect("register near-miss 行きます");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        // Productive-pattern plains
        let (msg, cat) = try_unit18_near_miss(
            &n("読みます"),
            &[n("お読みになります")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("register near-miss 読みます");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        let (msg, cat) = try_unit18_near_miss(
            &n("送ります"),
            &[n("お送りいたします")],
            "",
            "kenjougo",
            "。",
            "",
        )
        .expect("register near-miss 送ります");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        let (msg, cat) = try_unit18_near_miss(
            &n("案内します"),
            &[n("ご案内します")],
            "",
            "kenjougo",
            "。",
            "",
        )
        .expect("register near-miss 案内します");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");
        let (msg, cat) =
            try_unit18_near_miss(&n("います"), &[n("おります")], "", "kenjougo", "。", "")
                .expect("register near-miss います");
        assert_eq!(cat, "register");
        assert!(msg.contains("keigo"), "{msg}");

        // Stem / prefix formation → Incorrect (not typo)
        for wrong in [
            "お読むになります",
            "お読んになります",
            "ご読みになります",
            "読みになります",
            "お送るします",
            "ご送りします",
            "お案内します",
            "送りします",
            "送りいたします",
        ] {
            let slug = if wrong.contains("案内") || wrong.contains("送") {
                "kenjougo"
            } else {
                "sonkeigo"
            };
            let targets = if wrong.contains("案内") {
                vec![n("ご案内します")]
            } else if wrong.contains("送") {
                vec![n("お送りいたします"), n("おおくりします")]
            } else {
                vec![n("お読みになります"), n("およみになります")]
            };
            assert!(
                is_unit18_structural_error(&n(wrong), &targets, "", slug, "。", ""),
                "{wrong} must be structural Incorrect"
            );
            assert!(is_unit18_structural_error(
                &n(&format!("🌸{wrong}")),
                &targets,
                "",
                slug,
                "。",
                ""
            ));
        }

        // Dictionary-form keigo must stay register AlmostRight (not Incorrect) even with kana alts
        let (msg, cat) = try_unit18_near_miss(
            &n("お読みになる"),
            &[n("お読みになります"), n("およみになります")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("お読みになる should be register, not Incorrect");
        assert_eq!(cat, "register");
        assert!(
            !is_unit18_structural_error(
                &n("お読みになる"),
                &[n("お読みになります"), n("およみになります")],
                "",
                "sonkeigo",
                "。",
                ""
            ),
            "お読みになる must not hard-fail"
        );
        let _ = msg;
        assert!(!is_unit18_structural_error(
            &n("お送りする"),
            &[n("お送りいたします"), n("おおくりします")],
            "",
            "kenjougo",
            "。",
            ""
        ));
        let (_, cat) = try_unit18_near_miss(
            &n("お送りする"),
            &[n("お送りいたします"), n("おおくりします")],
            "",
            "kenjougo",
            "。",
            "",
        )
        .expect("お送りする should be register, not Incorrect");
        assert_eq!(cat, "register");
        // 言います on 参ります is Incorrect (not typo of うかがいます)
        assert!(is_unit18_structural_error(
            &n("言います"),
            &[n("参ります"), n("うかがいます")],
            "",
            "kenjougo",
            "。",
            ""
        ));

        // お食べになる → AlmostRight preferring 召し上がる
        let (msg, cat) = try_unit18_near_miss(
            &n("お食べになります"),
            &[n("召し上がります")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("お食べになる near-miss");
        assert_eq!(cat, "register");
        assert!(msg.contains("召し上がる"), "{msg}");
        let (msg, cat) = try_unit18_near_miss(
            &n("😀おたべになります"),
            &[n("めしあがります")],
            "",
            "sonkeigo",
            "。",
            "",
        )
        .expect("おたべになる near-miss");
        assert_eq!(cat, "register");
        assert!(msg.contains("召し上がる"), "{msg}");

        // お召し上がりになる exact Correct via emoji path when in targets
        let targets = vec![
            n("召し上がります"),
            n("お召し上がりになります"),
            n("おめしあがりになります"),
        ];
        assert_eq!(
            try_unit18_emoji_exact_correct(&n("😀お召し上がりになります"), &targets, "sonkeigo"),
            Some(n("お召し上がりになります"))
        );
        assert_eq!(
            try_unit18_emoji_exact_correct(&n("🌸おめしあがりになります"), &targets, "sonkeigo"),
            Some(n("おめしあがりになります"))
        );
        // Not structural
        assert!(!is_unit18_structural_error(
            &n("お召し上がりになります"),
            &targets,
            "",
            "sonkeigo",
            "。",
            ""
        ));
    }
}
