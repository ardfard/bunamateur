//! Unit 16 Part 1 grading: 〜てしまう (and 〜ちゃう/〜じゃう), 自動詞・他動詞 pairs,
//! 〜てある, and contrast 開いている vs 開けてある (`contrast-te-iru-te-aru`).
//!
//! Strictly gated on `is_unit16_slug(grammar_slug)` so Units 1–15 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`.

/// Unit 16 Part 1 grammar slugs.
const UNIT16_SLUGS: &[&str] = &[
    "te-shimau",
    "jidoushi-tadoushi",
    "te-aru",
    "contrast-te-iru-te-aru",
];

fn is_unit16_slug(slug: &str) -> bool {
    UNIT16_SLUGS.contains(&slug)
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

/// Char-safe concatenation of `before + fill + after`.
fn assemble_utterance(jp_before: &str, norm_in: &str, jp_after: &str) -> String {
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let fill = strip_decorative_prefix(norm_in);
    let mut out = String::with_capacity(before.len() + fill.len() + after.len());
    out.push_str(&before);
    out.push_str(fill);
    out.push_str(&after);
    out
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

fn has_doubled_desu_or_after_conflict(s: &str, after: &str) -> bool {
    if s.ends_with("ますです")
        || s.ends_with("ましたです")
        || s.ends_with("たです")
        || s.ends_with("だです")
        || s.ends_with("うです")
        || s.ends_with("るです")
        || s.ends_with("しまわないです")
        || s.ends_with("ちゃわないです")
        || s.ends_with("じゃわないです")
        || s.ends_with("ですです")
        || s.ends_with("ありますです")
        || s.ends_with("あるです")
        || s.ends_with("いるです")
        || s.ends_with("いますです")
    {
        return true;
    }
    if after.starts_with("です")
        || after.starts_with("ます")
        || after.starts_with("ある")
        || after.starts_with("あります")
        || after.starts_with("いる")
        || after.starts_with("います")
    {
        return s.ends_with("です")
            || s.ends_with("ます")
            || s.ends_with("ました")
            || s.ends_with("ある")
            || s.ends_with("あった")
            || s.ends_with("いる")
            || s.ends_with("いた")
            || s.ends_with('た')
            || s.ends_with('う')
            || s.ends_with('る');
    }
    false
}

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit16_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit16_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

// ---------------------------------------------------------------------------
// 1. 〜てしまう / 〜ちゃう / 〜じゃう
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TeShimauForm {
    takes_de: bool,
    contracted: bool,
    polite: bool,
    past: bool,
    neg: bool,
}

fn parse_te_shimau_form(s: &str) -> Option<TeShimauForm> {
    let f = match s {
        "てしまう" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: false,
            past: false,
            neg: false,
        },
        "てしまいます" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: true,
            past: false,
            neg: false,
        },
        "てしまった" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: false,
            past: true,
            neg: false,
        },
        "てしまいました" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: true,
            past: true,
            neg: false,
        },
        "てしまわない" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: false,
            past: false,
            neg: true,
        },
        "てしまいません" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: true,
            past: false,
            neg: true,
        },
        "てしまわなかった" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: false,
            past: true,
            neg: true,
        },
        "てしまいませんでした" => TeShimauForm {
            takes_de: false,
            contracted: false,
            polite: true,
            past: true,
            neg: true,
        },
        "でしまう" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: false,
            past: false,
            neg: false,
        },
        "でしまいます" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: true,
            past: false,
            neg: false,
        },
        "でしまった" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: false,
            past: true,
            neg: false,
        },
        "でしまいました" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: true,
            past: true,
            neg: false,
        },
        "でしまわない" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: false,
            past: false,
            neg: true,
        },
        "でしまいません" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: true,
            past: false,
            neg: true,
        },
        "でしまわなかった" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: false,
            past: true,
            neg: true,
        },
        "でしまいませんでした" => TeShimauForm {
            takes_de: true,
            contracted: false,
            polite: true,
            past: true,
            neg: true,
        },
        "ちゃう" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: false,
            past: false,
            neg: false,
        },
        "ちゃいます" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: true,
            past: false,
            neg: false,
        },
        "ちゃった" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: false,
            past: true,
            neg: false,
        },
        "ちゃいました" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: true,
            past: true,
            neg: false,
        },
        "ちゃわない" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: false,
            past: false,
            neg: true,
        },
        "ちゃいません" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: true,
            past: false,
            neg: true,
        },
        "ちゃわなかった" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: false,
            past: true,
            neg: true,
        },
        "ちゃいませんでした" => TeShimauForm {
            takes_de: false,
            contracted: true,
            polite: true,
            past: true,
            neg: true,
        },
        "じゃう" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: false,
            past: false,
            neg: false,
        },
        "じゃいます" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: true,
            past: false,
            neg: false,
        },
        "じゃった" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: false,
            past: true,
            neg: false,
        },
        "じゃいました" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: true,
            past: true,
            neg: false,
        },
        "じゃわない" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: false,
            past: false,
            neg: true,
        },
        "じゃいません" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: true,
            past: false,
            neg: true,
        },
        "じゃわなかった" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: false,
            past: true,
            neg: true,
        },
        "じゃいませんでした" => TeShimauForm {
            takes_de: true,
            contracted: true,
            polite: true,
            past: true,
            neg: true,
        },
        _ => return None,
    };
    Some(f)
}

fn split_te_shimau_host_and_form(text: &str) -> Option<(&str, TeShimauForm)> {
    for (idx, _) in text.char_indices() {
        if let Some(form) = parse_te_shimau_form(&text[idx..]) {
            return Some((&text[..idx], form));
        }
    }
    None
}

fn split_te_shimau_voicing_tail(text: &str) -> Option<(&str, bool)> {
    for (idx, _) in text.char_indices() {
        let tail = &text[idx..];
        if let Some(f) = parse_te_shimau_form(tail) {
            return Some((&text[..idx], f.takes_de));
        }
        let extra = match tail {
            "てしまって"
            | "ちゃって"
            | "ちゃおう"
            | "ちゃえば"
            | "ちゃいましょう"
            | "ちゃいませんか"
            | "てしまいましょう"
            | "てしまおう"
            | "てしまえば"
            | "てしまいませんか"
            | "てしまいそう"
            | "てしまいそうだ"
            | "てしまいそうです" => Some(false),
            "でしまって"
            | "じゃって"
            | "じゃおう"
            | "じゃえば"
            | "じゃいましょう"
            | "じゃいませんか"
            | "でしまいましょう"
            | "でしまおう"
            | "でしまえば"
            | "でしまいませんか"
            | "でしまいそう"
            | "でしまいそうだ"
            | "でしまいそうです" => Some(true),
            _ => None,
        };
        if let Some(takes_de) = extra {
            return Some((&text[..idx], takes_de));
        }
    }
    None
}

/// `Some(true)` = host expects `で`/`じゃ`, `Some(false)` = host expects `て`/`ちゃ`.
fn te_shimau_host_expects_de(before: &str, targets: &[String]) -> Option<bool> {
    if before.ends_with('ん') {
        return Some(true);
    }
    if before.ends_with('っ') {
        return Some(false);
    }
    if let Some(last) = before.chars().next_back()
        && matches!(
            last,
            'え' | 'け'
                | 'げ'
                | 'せ'
                | 'ぜ'
                | 'て'
                | 'で'
                | 'ね'
                | 'へ'
                | 'べ'
                | 'め'
                | 'れ'
                | 'き'
                | 'ぎ'
                | 'し'
                | 'じ'
                | 'ち'
                | 'に'
                | 'ひ'
                | 'び'
                | 'み'
                | 'り'
        )
    {
        return Some(false);
    }
    let any_de = targets
        .iter()
        .any(|t| t.starts_with('で') || t.starts_with('じ'));
    let any_te = targets
        .iter()
        .any(|t| t.starts_with('て') || t.starts_with('ち'));
    match (any_de, any_te) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

fn is_te_shimau_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    assembled: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }

    // Doubled て/で/っ/ん before ちゃう/じゃう/しまう or malformed contractions.
    if s.starts_with("てちゃ")
        || s.starts_with("でちゃ")
        || s.starts_with("てじゃ")
        || s.starts_with("でじゃ")
        || s.starts_with("ってちゃ")
        || s.starts_with("んでじゃ")
        || s.starts_with("ってて")
        || s.starts_with("んでで")
        || s.starts_with("てて")
        || s.starts_with("でて")
    {
        return true;
    }

    // Full-form double て/で before ちゃう/じゃう (e.g. 忘れてちゃう, 読んでじゃう, 忘れってちゃう),
    // excluding genuine ichidan てる/でる verbs (捨てる/立てる/育てる/当てる/混ぜる/撫でる/茹でる).
    if !before.is_empty()
        && (s.starts_with('っ') || s.starts_with('ん'))
        && (s.contains("ちゃ")
            || s.contains("じゃ")
            || s.contains("てしま")
            || s.contains("でしま"))
    {
        return true;
    }
    for doubled_mid in ["ってちゃ", "んでじゃ", "んでちゃ", "ってじゃ"] {
        if s.contains(doubled_mid) || assembled.contains(doubled_mid) {
            return true;
        }
    }
    for bad_seq in ["てちゃ", "でじゃ", "でちゃ", "てじゃ"] {
        if let Some(idx) = assembled.find(bad_seq) {
            // Check whether the char sequence before ちゃ/じゃ is an ichidan て/で verb stem.
            let prefix_with_te = &assembled[..idx + 'て'.len_utf8()];
            let ichidan_dict = format!("{prefix_with_te}る");
            let ends_ichidan_te = [
                "捨て",
                "すて",
                "立て",
                "たて",
                "建て",
                "育て",
                "そだて",
                "当て",
                "あて",
                "混ぜ",
                "まぜ",
                "撫で",
                "なで",
                "茹で",
                "ゆで",
                "果て",
                "はて",
                "慌て",
                "あわて",
            ]
            .iter()
            .any(|v| prefix_with_te.ends_with(v))
                || crate::nlp::is_ichidan_verb_dict(&ichidan_dict);
            if !ends_ichidan_te {
                return true;
            }
        }
    }

    // Malformed しまう / ちゃう / じゃう stems.
    if s.contains("しまいた")
        || s.contains("しまいった")
        || s.contains("しまうた")
        || s.contains("しまいない")
        || s.contains("しまらない")
        || s.contains("しまわった")
        || s.contains("しまた")
        || s.contains("しまっだ")
        || s.contains("ちゃうた")
        || s.contains("ちゃいた")
        || s.contains("ちゃっだ")
        || s.contains("じゃうた")
        || s.contains("じゃいた")
        || s.contains("じゃっだ")
        || s.contains("ちゃわった")
        || s.contains("じゃわった")
        || s.contains("ちゃない")
        || s.contains("じゃない")
        || s == "てしま"
        || s == "でしま"
        || s == "ちゃう" && before.is_empty()
    {
        return true;
    }

    // Host voice mismatch (て/ちゃ vs で/じゃ) on any suffix starting with て/で/ちゃ/じゃ.
    if let Some(expects_de) = te_shimau_host_expects_de(before, targets) {
        let starts_de = s.starts_with('で') || s.starts_with("じゃ");
        let starts_te = s.starts_with('て') || s.starts_with("ちゃ");
        if expects_de && starts_te {
            return true;
        }
        if !expects_de && starts_de {
            return true;
        }
    }

    // Impossible geminate + voiced じゃ/で anywhere in input or at host+input boundary.
    if s.contains("っじゃ")
        || s.contains("っで")
        || (before.ends_with('っ') && (s.starts_with("じゃ") || s.starts_with('で')))
    {
        return true;
    }

    // Full-phrase or host+tail voicing mismatch (e.g. 読んちゃう / 読んちゃった / 忘れじゃった / 割っじゃった).
    let full_cand = if !before.is_empty()
        && !s.is_empty()
        && split_te_shimau_voicing_tail(s).is_some_and(|(h, _)| h.is_empty())
    {
        format!("{before}{s}")
    } else {
        s.to_string()
    };
    if let Some((s_host, s_takes_de)) = split_te_shimau_voicing_tail(&full_cand)
        && !s_host.is_empty()
    {
        if let Some(expects_de) = te_shimau_host_expects_de(s_host, &[])
            && expects_de != s_takes_de
        {
            return true;
        }
        let target_splits: Vec<(&str, bool)> = targets
            .iter()
            .filter_map(|t| split_te_shimau_voicing_tail(t))
            .collect();
        if !target_splits.is_empty() {
            let matching: Vec<bool> = target_splits
                .iter()
                .filter(|(th, _)| *th == s_host)
                .map(|(_, td)| *td)
                .collect();
            if !matching.is_empty() && matching.iter().all(|td| *td != s_takes_de) {
                return true;
            }
            if before.is_empty()
                && s_host.ends_with('い')
                && target_splits.iter().all(|(_, td)| *td != s_takes_de)
            {
                return true;
            }
        }
    }

    false
}

fn try_te_shimau_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_or_after_conflict(s, after) {
        return None;
    }
    let expects_de = te_shimau_host_expects_de(before, targets);

    // Grammatical ておく / でおく on te-shimau (voice-checked).
    let is_te_oku_cand = matches!(
        s,
        "ておく"
            | "ておきます"
            | "ておいた"
            | "ておきました"
            | "でおく"
            | "でおきます"
            | "でおいた"
            | "でおきました"
    );
    if is_te_oku_cand {
        let s_de = s.starts_with('で');
        if expects_de.is_none_or(|e| e == s_de) {
            return Some((
                "Almost! 〜ておく means doing something in advance; 〜てしまう expresses finishing completely or regretting an unintended outcome.".into(),
                "synonym",
            ));
        }
        return None;
    }

    let (in_form, target_forms) = if let Some(in_form) = parse_te_shimau_form(s) {
        let tf: Vec<TeShimauForm> = targets
            .iter()
            .filter_map(|t| parse_te_shimau_form(t))
            .collect();
        (in_form, tf)
    } else if before.is_empty()
        && let Some((in_host, in_form)) = split_te_shimau_host_and_form(s)
        && !in_host.is_empty()
    {
        let tf: Vec<TeShimauForm> = targets
            .iter()
            .filter_map(|t| split_te_shimau_host_and_form(t))
            .filter(|(t_host, _)| *t_host == in_host)
            .map(|(_, f)| f)
            .collect();
        (in_form, tf)
    } else {
        return None;
    };

    if expects_de.is_some_and(|e| e != in_form.takes_de) {
        return None;
    }
    if target_forms.is_empty() {
        return None;
    }

    if target_forms.iter().all(|tf| tf.neg != in_form.neg) {
        return Some(polarity_msg(!in_form.neg));
    }
    if target_forms.iter().all(|tf| tf.past != in_form.past) {
        return Some(tense_msg(!in_form.past));
    }
    if target_forms.iter().all(|tf| tf.polite != in_form.polite) {
        return Some(register_msg(in_form.polite));
    }
    if in_form.contracted && target_forms.iter().all(|tf| !tf.contracted) {
        return Some((
            "Almost! 〜ちゃう / 〜じゃう is the casual spoken contraction; this card expects the full 〜てしまう / 〜でしまう form.".into(),
            "register",
        ));
    }
    if !in_form.contracted && target_forms.iter().all(|tf| tf.contracted) {
        return Some((
            "Almost! Spoken cards expect the casual 〜ちゃう / 〜じゃう contraction rather than full 〜てしまう / 〜でしまう.".into(),
            "register",
        ));
    }
    if in_form.contracted
        && in_form.polite
        && !target_forms
            .iter()
            .any(|tf| tf.contracted && tf.polite == in_form.polite)
    {
        return Some((
            "Almost! 〜ちゃいました / 〜じゃいました is colloquial polite — this card expects the full 〜てしまいました / 〜でしまいました or plain 〜ちゃった / 〜じゃった form.".into(),
            "register",
        ));
    }
    None
}

// ---------------------------------------------------------------------------
// 2. Core Unit 16 verbs (自動詞・他動詞, 〜てある, 開いている vs 開けてある)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerbPairId {
    Open,
    Close,
    Attach,
    Extinguish,
    Begin,
    Break,
    Drop,
    Enter,
    Exit,
    Cool,
    LineUp,
    Paste,
    Write,
}

impl VerbPairId {
    fn is_core_pair(self) -> bool {
        matches!(
            self,
            Self::Open
                | Self::Close
                | Self::Attach
                | Self::Extinguish
                | Self::Begin
                | Self::Break
                | Self::Drop
                | Self::Enter
                | Self::Exit
        )
    }

    fn has_intransitive_state_pair(self) -> bool {
        !matches!(self, Self::Paste | Self::Write)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transitivity {
    Intransitive,
    Transitive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConjClass {
    Ichidan,
    GodanKu,
    GodanSu,
    GodanRu,
    GodanBu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerbAspect {
    Simple {
        polite: bool,
        past: bool,
        neg: bool,
    },
    TeIru {
        polite: bool,
        past: bool,
        neg: bool,
        contracted: bool,
    },
    TeAru {
        polite: bool,
        past: bool,
    },
    TeOku {
        polite: bool,
        past: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParsedVerb {
    pair: VerbPairId,
    trans: Transitivity,
    aspect: VerbAspect,
}

struct VerbSpec {
    pair: VerbPairId,
    trans: Transitivity,
    class: ConjClass,
    stems: &'static [&'static str],
}

const UNIT16_VERB_SPECS: &[VerbSpec] = &[
    VerbSpec {
        pair: VerbPairId::Open,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanKu,
        stems: &["開", "あ"],
    },
    VerbSpec {
        pair: VerbPairId::Open,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["開け", "あけ"],
    },
    VerbSpec {
        pair: VerbPairId::Close,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanRu,
        stems: &["閉ま", "しま"],
    },
    VerbSpec {
        pair: VerbPairId::Close,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["閉め", "しめ"],
    },
    VerbSpec {
        pair: VerbPairId::Attach,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanKu,
        stems: &["付", "つ"],
    },
    VerbSpec {
        pair: VerbPairId::Attach,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["付け", "つけ"],
    },
    VerbSpec {
        pair: VerbPairId::Extinguish,
        trans: Transitivity::Intransitive,
        class: ConjClass::Ichidan,
        stems: &["消え", "きえ"],
    },
    VerbSpec {
        pair: VerbPairId::Extinguish,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanSu,
        stems: &["消", "け"],
    },
    VerbSpec {
        pair: VerbPairId::Begin,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanRu,
        stems: &["始ま", "はじま"],
    },
    VerbSpec {
        pair: VerbPairId::Begin,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["始め", "はじめ"],
    },
    VerbSpec {
        pair: VerbPairId::Break,
        trans: Transitivity::Intransitive,
        class: ConjClass::Ichidan,
        stems: &["壊れ", "こわれ"],
    },
    VerbSpec {
        pair: VerbPairId::Break,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanSu,
        stems: &["壊", "こわ"],
    },
    VerbSpec {
        pair: VerbPairId::Drop,
        trans: Transitivity::Intransitive,
        class: ConjClass::Ichidan,
        stems: &["落ち", "おち"],
    },
    VerbSpec {
        pair: VerbPairId::Drop,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanSu,
        stems: &["落と", "おと"],
    },
    VerbSpec {
        pair: VerbPairId::Enter,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanRu,
        stems: &["入", "はい"],
    },
    VerbSpec {
        pair: VerbPairId::Enter,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["入れ", "いれ"],
    },
    VerbSpec {
        pair: VerbPairId::Exit,
        trans: Transitivity::Intransitive,
        class: ConjClass::Ichidan,
        stems: &["出", "で"],
    },
    VerbSpec {
        pair: VerbPairId::Exit,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanSu,
        stems: &["出", "だ"],
    },
    VerbSpec {
        pair: VerbPairId::Cool,
        trans: Transitivity::Intransitive,
        class: ConjClass::Ichidan,
        stems: &["冷え", "ひえ"],
    },
    VerbSpec {
        pair: VerbPairId::Cool,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanSu,
        stems: &["冷や", "ひや"],
    },
    VerbSpec {
        pair: VerbPairId::LineUp,
        trans: Transitivity::Intransitive,
        class: ConjClass::GodanBu,
        stems: &["並", "なら"],
    },
    VerbSpec {
        pair: VerbPairId::LineUp,
        trans: Transitivity::Transitive,
        class: ConjClass::Ichidan,
        stems: &["並べ", "ならべ"],
    },
    VerbSpec {
        pair: VerbPairId::Paste,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanRu,
        stems: &["貼", "は"],
    },
    VerbSpec {
        pair: VerbPairId::Write,
        trans: Transitivity::Transitive,
        class: ConjClass::GodanKu,
        stems: &["書", "か"],
    },
];

fn match_conj_ending(class: ConjClass, rest: &str) -> Option<VerbAspect> {
    let (i_row, a_row, dict_end, te_head) = match class {
        ConjClass::Ichidan => {
            return match rest {
                "る" => Some(VerbAspect::Simple {
                    polite: false,
                    past: false,
                    neg: false,
                }),
                "ます" => Some(VerbAspect::Simple {
                    polite: true,
                    past: false,
                    neg: false,
                }),
                "た" => Some(VerbAspect::Simple {
                    polite: false,
                    past: true,
                    neg: false,
                }),
                "ました" => Some(VerbAspect::Simple {
                    polite: true,
                    past: true,
                    neg: false,
                }),
                "ない" => Some(VerbAspect::Simple {
                    polite: false,
                    past: false,
                    neg: true,
                }),
                "ません" => Some(VerbAspect::Simple {
                    polite: true,
                    past: false,
                    neg: true,
                }),
                "なかった" => Some(VerbAspect::Simple {
                    polite: false,
                    past: true,
                    neg: true,
                }),
                "ませんでした" => Some(VerbAspect::Simple {
                    polite: true,
                    past: true,
                    neg: true,
                }),
                "ている" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: false,
                    neg: false,
                    contracted: false,
                }),
                "ています" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: false,
                    neg: false,
                    contracted: false,
                }),
                "ていた" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: true,
                    neg: false,
                    contracted: false,
                }),
                "ていました" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: true,
                    neg: false,
                    contracted: false,
                }),
                "ていない" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: false,
                    neg: true,
                    contracted: false,
                }),
                "ていません" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: false,
                    neg: true,
                    contracted: false,
                }),
                "ていなかった" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: true,
                    neg: true,
                    contracted: false,
                }),
                "ていませんでした" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: true,
                    neg: true,
                    contracted: false,
                }),
                "てる" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: false,
                    neg: false,
                    contracted: true,
                }),
                "てます" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: false,
                    neg: false,
                    contracted: true,
                }),
                "てた" => Some(VerbAspect::TeIru {
                    polite: false,
                    past: true,
                    neg: false,
                    contracted: true,
                }),
                "てました" => Some(VerbAspect::TeIru {
                    polite: true,
                    past: true,
                    neg: false,
                    contracted: true,
                }),
                "てある" => Some(VerbAspect::TeAru {
                    polite: false,
                    past: false,
                }),
                "てあります" => Some(VerbAspect::TeAru {
                    polite: true,
                    past: false,
                }),
                "てあった" => Some(VerbAspect::TeAru {
                    polite: false,
                    past: true,
                }),
                "てありました" => Some(VerbAspect::TeAru {
                    polite: true,
                    past: true,
                }),
                "ておく" => Some(VerbAspect::TeOku {
                    polite: false,
                    past: false,
                }),
                "ておきます" => Some(VerbAspect::TeOku {
                    polite: true,
                    past: false,
                }),
                "ておいた" => Some(VerbAspect::TeOku {
                    polite: false,
                    past: true,
                }),
                "ておきました" => Some(VerbAspect::TeOku {
                    polite: true,
                    past: true,
                }),
                _ => None,
            };
        }
        ConjClass::GodanKu => ("き", "か", "く", "いて"),
        ConjClass::GodanSu => ("し", "さ", "す", "して"),
        ConjClass::GodanRu => ("り", "ら", "る", "って"),
        ConjClass::GodanBu => ("び", "ば", "ぶ", "んで"),
    };
    if rest == dict_end {
        return Some(VerbAspect::Simple {
            polite: false,
            past: false,
            neg: false,
        });
    }
    if let Some(t) = rest.strip_prefix(i_row) {
        match t {
            "ます" => {
                return Some(VerbAspect::Simple {
                    polite: true,
                    past: false,
                    neg: false,
                });
            }
            "ました" => {
                return Some(VerbAspect::Simple {
                    polite: true,
                    past: true,
                    neg: false,
                });
            }
            "ません" => {
                return Some(VerbAspect::Simple {
                    polite: true,
                    past: false,
                    neg: true,
                });
            }
            "ませんでした" => {
                return Some(VerbAspect::Simple {
                    polite: true,
                    past: true,
                    neg: true,
                });
            }
            _ => {}
        }
    }
    if let Some(t) = rest.strip_prefix(a_row) {
        match t {
            "ない" => {
                return Some(VerbAspect::Simple {
                    polite: false,
                    past: false,
                    neg: true,
                });
            }
            "なかった" => {
                return Some(VerbAspect::Simple {
                    polite: false,
                    past: true,
                    neg: true,
                });
            }
            _ => {}
        }
    }
    let ta_head = te_head
        .strip_suffix('て')
        .map(|h| format!("{h}た"))
        .unwrap_or_else(|| format!("{}だ", te_head.strip_suffix('で').unwrap_or("")));
    if rest == ta_head {
        return Some(VerbAspect::Simple {
            polite: false,
            past: true,
            neg: false,
        });
    }
    if let Some(t) = rest.strip_prefix(te_head) {
        return match t {
            "いる" => Some(VerbAspect::TeIru {
                polite: false,
                past: false,
                neg: false,
                contracted: false,
            }),
            "います" => Some(VerbAspect::TeIru {
                polite: true,
                past: false,
                neg: false,
                contracted: false,
            }),
            "いた" => Some(VerbAspect::TeIru {
                polite: false,
                past: true,
                neg: false,
                contracted: false,
            }),
            "いました" => Some(VerbAspect::TeIru {
                polite: true,
                past: true,
                neg: false,
                contracted: false,
            }),
            "いない" => Some(VerbAspect::TeIru {
                polite: false,
                past: false,
                neg: true,
                contracted: false,
            }),
            "いません" => Some(VerbAspect::TeIru {
                polite: true,
                past: false,
                neg: true,
                contracted: false,
            }),
            "いなかった" => Some(VerbAspect::TeIru {
                polite: false,
                past: true,
                neg: true,
                contracted: false,
            }),
            "いませんでした" => Some(VerbAspect::TeIru {
                polite: true,
                past: true,
                neg: true,
                contracted: false,
            }),
            "る" => Some(VerbAspect::TeIru {
                polite: false,
                past: false,
                neg: false,
                contracted: true,
            }),
            "ます" => Some(VerbAspect::TeIru {
                polite: true,
                past: false,
                neg: false,
                contracted: true,
            }),
            "た" => Some(VerbAspect::TeIru {
                polite: false,
                past: true,
                neg: false,
                contracted: true,
            }),
            "ました" => Some(VerbAspect::TeIru {
                polite: true,
                past: true,
                neg: false,
                contracted: true,
            }),
            "ある" => Some(VerbAspect::TeAru {
                polite: false,
                past: false,
            }),
            "あります" => Some(VerbAspect::TeAru {
                polite: true,
                past: false,
            }),
            "あった" => Some(VerbAspect::TeAru {
                polite: false,
                past: true,
            }),
            "ありました" => Some(VerbAspect::TeAru {
                polite: true,
                past: true,
            }),
            "おく" => Some(VerbAspect::TeOku {
                polite: false,
                past: false,
            }),
            "おきます" => Some(VerbAspect::TeOku {
                polite: true,
                past: false,
            }),
            "おいた" => Some(VerbAspect::TeOku {
                polite: false,
                past: true,
            }),
            "おきました" => Some(VerbAspect::TeOku {
                polite: true,
                past: true,
            }),
            _ => None,
        };
    }
    None
}

fn parse_unit16_verb(s: &str) -> Option<ParsedVerb> {
    for spec in UNIT16_VERB_SPECS {
        for &stem in spec.stems {
            if let Some(rest) = s.strip_prefix(stem)
                && let Some(aspect) = match_conj_ending(spec.class, rest)
            {
                return Some(ParsedVerb {
                    pair: spec.pair,
                    trans: spec.trans,
                    aspect,
                });
            }
        }
    }
    None
}

fn is_bad_te_aru_wrong_stem(s: &str) -> bool {
    const WRONG_STEM_PREFIXES: &[&str] = &[
        "書ってあ",
        "貼いてあ",
        "冷やてあ",
        "ひやてあ",
        "並てあ",
        "ならてあ",
        "開てあ",
        "あてあ",
        "閉てあ",
        "しめててあ",
        "開けててあ",
        "書いててあ",
        "貼っててあ",
        "つけててあ",
        "並べててあ",
        "冷やしててあ",
        "貼るあ",
        "貼るてあ",
        "書くあ",
        "書くてあ",
        "開けるあ",
        "開けるてあ",
        "閉めるあ",
        "閉めるてあ",
        "並べるあ",
        "並べるてあ",
        "冷やすあ",
        "冷やすてあ",
        "つけるあ",
        "つけるてあ",
        "付けるあ",
        "付けるてあ",
        "頼んてあ",
        "たのんてあ",
        "呼んてあ",
        "よんてあ",
        "積んてあ",
        "組んてあ",
        "運んてあ",
        "結んてあ",
        "並んてあ",
        "ならんてあ",
        "かいててあ",
        "はっててあ",
        "あけててあ",
        "つけててあ",
        "ならべててあ",
        "ひやしててあ",
        "開けであ",
        "書いであ",
        "貼っであ",
        "つけであ",
        "付けであ",
        "並べであ",
        "冷やしであ",
    ];
    if matches!(
        s,
        "しある"
            | "しあります"
            | "しあった"
            | "しありました"
            | "いある"
            | "いあります"
            | "いあった"
            | "いありました"
            | "てある"
            | "てあります"
            | "てあった"
            | "てありました"
            | "である"
            | "であります"
            | "であった"
            | "でありました"
    ) {
        return true;
    }
    WRONG_STEM_PREFIXES.iter().any(|p| s.starts_with(p))
}

fn is_intransitive_te_aru_or_te_oku_form(s: &str) -> bool {
    if let Some(p) = parse_unit16_verb(s)
        && p.trans == Transitivity::Intransitive
        && matches!(
            p.aspect,
            VerbAspect::TeAru { .. } | VerbAspect::TeOku { .. }
        )
    {
        return true;
    }
    false
}

fn is_jidoushi_tadoushi_wrong_conjugation(s: &str) -> bool {
    for spec in UNIT16_VERB_SPECS {
        if !spec.pair.is_core_pair() {
            continue;
        }
        for &stem in spec.stems {
            if let Some(rest) = s.strip_prefix(stem) {
                let bad = match spec.class {
                    ConjClass::Ichidan => matches!(
                        rest,
                        "るた"
                            | "るます"
                            | "るました"
                            | "るない"
                            | "るません"
                            | "りた"
                            | "ります"
                            | "った"
                    ),
                    ConjClass::GodanKu => matches!(
                        rest,
                        "くた"
                            | "くます"
                            | "くました"
                            | "くない"
                            | "くません"
                            | "きた"
                            | "っだ"
                            | "った"
                    ),
                    ConjClass::GodanSu => {
                        matches!(rest, "すた" | "すます" | "すました" | "すない" | "すません")
                    }
                    ConjClass::GodanRu => matches!(
                        rest,
                        "るた" | "るます" | "るました" | "るない" | "るません" | "りた"
                    ),
                    ConjClass::GodanBu => matches!(
                        rest,
                        "ぶた" | "ぶます" | "ぶました" | "ぶない" | "ぶません" | "びた"
                    ),
                };
                if bad {
                    return true;
                }
            }
        }
    }
    false
}

fn expected_transitivity_from_context(before: &str, targets: &[String]) -> Option<Transitivity> {
    if before.ends_with('が') {
        return Some(Transitivity::Intransitive);
    }
    if before.ends_with('を') {
        return Some(Transitivity::Transitive);
    }
    let parsed: Vec<ParsedVerb> = targets
        .iter()
        .filter_map(|t| parse_unit16_verb(t))
        .collect();
    if parsed.is_empty() {
        return None;
    }
    if parsed.iter().all(|p| p.trans == Transitivity::Intransitive) {
        return Some(Transitivity::Intransitive);
    }
    if parsed.iter().all(|p| p.trans == Transitivity::Transitive) {
        return Some(Transitivity::Transitive);
    }
    None
}

fn is_jidoushi_tadoushi_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after) {
        return true;
    }
    if is_intransitive_te_aru_or_te_oku_form(s)
        || is_bad_te_aru_wrong_stem(s)
        || is_jidoushi_tadoushi_wrong_conjugation(s)
    {
        return true;
    }
    if let Some(expected_trans) = expected_transitivity_from_context(before, targets)
        && let Some(p) = parse_unit16_verb(s)
        && p.pair.is_core_pair()
        && p.trans != expected_trans
    {
        return true;
    }
    false
}

fn try_jidoushi_tadoushi_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_or_after_conflict(s, after) {
        return None;
    }
    let expected_trans = expected_transitivity_from_context(before, targets);
    let in_v = parse_unit16_verb(s)?;
    if !in_v.pair.is_core_pair() {
        return None;
    }
    if expected_trans.is_some_and(|e| e != in_v.trans) {
        return None;
    }
    let VerbAspect::Simple {
        polite: in_polite,
        past: in_past,
        neg: in_neg,
    } = in_v.aspect
    else {
        return None;
    };

    let same_target_aspects: Vec<(bool, bool, bool)> = targets
        .iter()
        .filter_map(|t| parse_unit16_verb(t))
        .filter(|tv| tv.pair == in_v.pair && tv.trans == in_v.trans)
        .filter_map(|tv| match tv.aspect {
            VerbAspect::Simple { polite, past, neg } => Some((polite, past, neg)),
            _ => None,
        })
        .collect();
    if same_target_aspects.is_empty() {
        return None;
    }

    if same_target_aspects
        .iter()
        .all(|&(_, _, t_neg)| t_neg != in_neg)
    {
        return Some(polarity_msg(!in_neg));
    }
    if same_target_aspects
        .iter()
        .all(|&(_, t_past, _)| t_past != in_past)
    {
        return Some(tense_msg(!in_past));
    }
    if same_target_aspects
        .iter()
        .all(|&(t_polite, _, _)| t_polite != in_polite)
    {
        return Some(register_msg(in_polite));
    }
    None
}

fn is_te_aru_structural_error(s: &str, after: &str) -> bool {
    has_doubled_desu_or_after_conflict(s, after)
        || is_intransitive_te_aru_or_te_oku_form(s)
        || is_bad_te_aru_wrong_stem(s)
}

/// Fallback parser for other transitive `V-てある / ておく` verbs (e.g. `頼んである`).
fn parse_generic_te_aru_or_oku_tail(s: &str) -> Option<(&str, bool, bool, bool)> {
    // Returns (stem_including_te_or_de, is_te_oku, polite, past)
    for (tail, is_oku, polite, past) in [
        ("てあります", false, true, false),
        ("てありました", false, true, true),
        ("てある", false, false, false),
        ("てあった", false, false, true),
        ("であります", false, true, false),
        ("でありました", false, true, true),
        ("である", false, false, false),
        ("であった", false, false, true),
        ("ておきます", true, true, false),
        ("ておきました", true, true, true),
        ("ておく", true, false, false),
        ("ておいた", true, false, true),
        ("でおきます", true, true, false),
        ("でおきました", true, true, true),
        ("でおく", true, false, false),
        ("でおいた", true, false, true),
    ] {
        if let Some(stem) = s.strip_suffix(tail)
            && !stem.is_empty()
        {
            let voiced = tail.starts_with('で');
            let valid_boundary = if voiced {
                stem.ends_with('ん')
            } else {
                !stem.ends_with('ん')
            };
            if valid_boundary {
                return Some((stem, is_oku, polite, past));
            }
        }
    }
    None
}

fn try_te_aru_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_or_after_conflict(s, after) {
        return None;
    }

    if let Some(in_v) = parse_unit16_verb(s) {
        let target_verbs: Vec<ParsedVerb> = targets
            .iter()
            .filter_map(|t| parse_unit16_verb(t))
            .collect();
        if target_verbs.is_empty() || !target_verbs.iter().any(|tv| tv.pair == in_v.pair) {
            return None;
        }
        match in_v.aspect {
            VerbAspect::TeOku { .. } if in_v.trans == Transitivity::Transitive => {
                return Some((
                    "〜ておく focuses on doing something in advance; 〜てある describes the resulting state left on purpose.".into(),
                    "synonym",
                ));
            }
            VerbAspect::TeIru { .. } => {
                if !in_v.pair.has_intransitive_state_pair() {
                    return Some((
                        "〜ている is an ongoing action; 〜てある is a resulting state left behind."
                            .into(),
                        "synonym",
                    ));
                }
                if in_v.trans == Transitivity::Transitive {
                    return Some((
                        "Transitive + ている means currently in the middle of the action; use 〜てある for a resulting state left on purpose.".into(),
                        "synonym",
                    ));
                }
                // Intransitive + ている is grammatical only when before does not end with を.
                if !before.ends_with('を') {
                    return Some((
                        "〜ている describes a plain state; this card cues a state left deliberately by someone (〜てある).".into(),
                        "synonym",
                    ));
                }
                return None;
            }
            VerbAspect::TeAru {
                polite: in_polite,
                past: in_past,
            } if in_v.trans == Transitivity::Transitive => {
                let matching: Vec<(bool, bool)> = target_verbs
                    .iter()
                    .filter(|tv| tv.pair == in_v.pair && tv.trans == Transitivity::Transitive)
                    .filter_map(|tv| match tv.aspect {
                        VerbAspect::TeAru { polite, past } => Some((polite, past)),
                        _ => None,
                    })
                    .collect();
                if matching.is_empty() {
                    return None;
                }
                if matching.iter().all(|&(_, t_past)| t_past != in_past) {
                    return Some(tense_msg(!in_past));
                }
                if matching.iter().all(|&(t_polite, _)| t_polite != in_polite) {
                    return Some(register_msg(in_polite));
                }
                return None;
            }
            _ => return None,
        }
    }

    // Fallback for generic transitive verbs not in UNIT16_VERB_SPECS (e.g. 頼んである).
    if let Some((in_stem, in_is_oku, in_polite, in_past)) = parse_generic_te_aru_or_oku_tail(s) {
        let target_parts: Vec<(&str, bool, bool, bool)> = targets
            .iter()
            .filter_map(|t| parse_generic_te_aru_or_oku_tail(t))
            .filter(|(t_stem, t_oku, _, _)| *t_stem == in_stem && !*t_oku)
            .collect();
        if target_parts.is_empty() {
            return None;
        }
        if in_is_oku {
            return Some((
                "〜ておく focuses on doing something in advance; 〜てある describes the resulting state left on purpose.".into(),
                "synonym",
            ));
        }
        if target_parts
            .iter()
            .all(|&(_, _, _, t_past)| t_past != in_past)
        {
            return Some(tense_msg(!in_past));
        }
        if target_parts
            .iter()
            .all(|&(_, _, t_polite, _)| t_polite != in_polite)
        {
            return Some(register_msg(in_polite));
        }
    }
    None
}

fn is_contrast_te_iru_te_aru_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> bool {
    if has_doubled_desu_or_after_conflict(s, after)
        || is_intransitive_te_aru_or_te_oku_form(s)
        || is_bad_te_aru_wrong_stem(s)
        || is_jidoushi_tadoushi_wrong_conjugation(s)
    {
        return true;
    }
    // Wrong verb pair or bare non-aspect verb with wrong transitivity.
    if let Some(in_v) = parse_unit16_verb(s) {
        let target_verbs: Vec<ParsedVerb> = targets
            .iter()
            .filter_map(|t| parse_unit16_verb(t))
            .collect();
        if !target_verbs.is_empty() && !target_verbs.iter().any(|tv| tv.pair == in_v.pair) {
            return true;
        }
        if matches!(in_v.aspect, VerbAspect::Simple { .. })
            && before.ends_with('が')
            && in_v.trans == Transitivity::Transitive
        {
            return true;
        }
    }
    false
}

fn try_contrast_te_iru_te_aru_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_or_after_conflict(s, after) {
        return None;
    }
    let in_v = parse_unit16_verb(s)?;
    let target_verbs: Vec<ParsedVerb> = targets
        .iter()
        .filter_map(|t| parse_unit16_verb(t))
        .collect();
    if target_verbs.is_empty() || !target_verbs.iter().any(|tv| tv.pair == in_v.pair) {
        return None;
    }

    let targets_want_te_aru = target_verbs
        .iter()
        .any(|tv| matches!(tv.aspect, VerbAspect::TeAru { .. }));
    let targets_want_te_iru = target_verbs
        .iter()
        .any(|tv| matches!(tv.aspect, VerbAspect::TeIru { .. }));

    match in_v.aspect {
        // Transitive + ている (開けている / 閉めている / つけている) is ongoing action, not state.
        VerbAspect::TeIru { .. } if in_v.trans == Transitivity::Transitive => Some((
            "Transitive + ている means currently in the middle of the action; use intransitive + ている for a plain state, or transitive + てある for a state left on purpose.".into(),
            "synonym",
        )),
        VerbAspect::TeOku { .. } if in_v.trans == Transitivity::Transitive && targets_want_te_aru => Some((
            "〜ておく focuses on doing something in advance; 〜てある describes the resulting state left on purpose.".into(),
            "synonym",
        )),
        // Switching between the two contrasted forms (matching host grammar).
        VerbAspect::TeIru { .. } if in_v.trans == Transitivity::Intransitive && targets_want_te_aru => {
            if before.ends_with('を') {
                return None;
            }
            Some((
                "Close — check the English cue: intransitive + ている is a plain state; transitive + てある is a deliberate state left by someone.".into(),
                "synonym",
            ))
        }
        VerbAspect::TeAru { .. } if in_v.trans == Transitivity::Transitive && targets_want_te_iru => Some((
            "Close — check the English cue: intransitive + ている is a plain state; transitive + てある is a deliberate state left by someone.".into(),
            "synonym",
        )),
        // Same-side register / tense / polarity / contraction checks.
        VerbAspect::TeIru {
            polite: in_polite,
            past: in_past,
            neg: in_neg,
            contracted: in_contracted,
        } if in_v.trans == Transitivity::Intransitive && targets_want_te_iru => {
            let matching: Vec<(bool, bool, bool, bool)> = target_verbs
                .iter()
                .filter(|tv| tv.pair == in_v.pair && tv.trans == Transitivity::Intransitive)
                .filter_map(|tv| match tv.aspect {
                    VerbAspect::TeIru { polite, past, neg, contracted } => Some((polite, past, neg, contracted)),
                    _ => None,
                })
                .collect();
            if matching.is_empty() {
                return None;
            }
            if matching.iter().all(|&(_, _, t_neg, _)| t_neg != in_neg) {
                return Some(polarity_msg(!in_neg));
            }
            if matching.iter().all(|&(_, t_past, _, _)| t_past != in_past) {
                return Some(tense_msg(!in_past));
            }
            if in_contracted && matching.iter().all(|&(_, _, _, t_c)| !t_c) {
                return Some((
                    "Almost! 〜てる drops い in casual speech — write out 〜ている / 〜ています.".into(),
                    "register",
                ));
            }
            if matching
                .iter()
                .all(|&(t_polite, _, _, _)| t_polite != in_polite)
            {
                return Some(register_msg(in_polite));
            }
            None
        }
        VerbAspect::TeAru {
            polite: in_polite,
            past: in_past,
        } if in_v.trans == Transitivity::Transitive && targets_want_te_aru => {
            let matching: Vec<(bool, bool)> = target_verbs
                .iter()
                .filter(|tv| tv.pair == in_v.pair && tv.trans == Transitivity::Transitive)
                .filter_map(|tv| match tv.aspect {
                    VerbAspect::TeAru { polite, past } => Some((polite, past)),
                    _ => None,
                })
                .collect();
            if matching.is_empty() {
                return None;
            }
            if matching.iter().all(|&(_, t_past)| t_past != in_past) {
                return Some(tense_msg(!in_past));
            }
            if matching.iter().all(|&(t_polite, _)| t_polite != in_polite) {
                return Some(register_msg(in_polite));
            }
            None
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Public hooks wired into src/srs.rs
// ---------------------------------------------------------------------------

/// Unit 16 hard-`Incorrect` structural checks (runs before near-miss / typo).
pub(super) fn is_unit16_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit16_slug(grammar_slug) {
        return false;
    }
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s != norm_in && targets.iter().any(|t| t == s) {
        return false;
    }
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let assembled = assemble_utterance(jp_before, norm_in, jp_after);

    match grammar_slug {
        "te-shimau" => is_te_shimau_structural_error(s, targets, &before, &after, &assembled),
        "jidoushi-tadoushi" => is_jidoushi_tadoushi_structural_error(s, targets, &before, &after),
        "te-aru" => is_te_aru_structural_error(s, &after),
        "contrast-te-iru-te-aru" => {
            is_contrast_te_iru_te_aru_structural_error(s, targets, &before, &after)
        }
        _ => false,
    }
}

/// Unit 16 near-miss `AlmostRight` checks (slug-gated).
pub(super) fn try_unit16_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit16_slug(grammar_slug) {
        return None;
    }
    if is_unit16_structural_error(norm_in, targets, _hint, grammar_slug, jp_after, jp_before) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);

    match grammar_slug {
        "te-shimau" => try_te_shimau_near_miss(s, targets, &before, &after),
        "jidoushi-tadoushi" => try_jidoushi_tadoushi_near_miss(s, targets, &before, &after),
        "te-aru" => try_te_aru_near_miss(s, targets, &before, &after),
        "contrast-te-iru-te-aru" => {
            try_contrast_te_iru_te_aru_near_miss(s, targets, &before, &after)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::srs::{GradeOutcome, grade_answer};

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    #[test]
    fn unit16_emoji_exact_and_slug_gate() {
        let targets = vec![n("てしまいました"), n("ちゃった")];
        assert_eq!(
            try_unit16_emoji_exact_correct(&n("🌸ちゃった"), &targets, "te-shimau"),
            Some("ちゃった".to_string())
        );
        assert!(try_unit16_emoji_exact_correct(&n("ちゃった"), &targets, "te-shimau").is_none());
        assert!(try_unit16_emoji_exact_correct(&n("🌸ちゃった"), &targets, "te-form").is_none());
        assert!(!is_unit16_structural_error(
            &n("てちゃう"),
            &[n("ちゃう")],
            "",
            "te-form",
            "。",
            "食べ"
        ));
        assert!(
            try_unit16_near_miss(
                &n("てしまいます"),
                &[n("ちゃう")],
                "",
                "te-form",
                "。",
                "食べ"
            )
            .is_none()
        );
    }

    #[test]
    fn unit16_te_shimau_structural_and_near_miss() {
        // Host voice mismatches
        assert!(is_unit16_structural_error(
            &n("でしまった"),
            &[n("てしまいました")],
            "",
            "te-shimau",
            "。",
            "[忘|わす]れ"
        ));
        assert!(is_unit16_structural_error(
            &n("じゃった"),
            &[n("てしまいました")],
            "",
            "te-shimau",
            "。",
            "[忘|わす]れ"
        ));
        assert!(is_unit16_structural_error(
            &n("じゃった"),
            &[n("てしまいました")],
            "",
            "te-shimau",
            "。",
            "[割|わ]っ"
        ));
        assert!(is_unit16_structural_error(
            &n("てしまった"),
            &[n("でしまった")],
            "",
            "te-shimau",
            "。",
            "[読|よ]ん"
        ));
        assert!(is_unit16_structural_error(
            &n("ちゃった"),
            &[n("でしまった")],
            "",
            "te-shimau",
            "。",
            "[読|よ]ん"
        ));
        assert!(is_unit16_structural_error(
            &n("🌸てちゃう"),
            &[n("ちゃう")],
            "",
            "te-shimau",
            "。",
            "[食|た]べ"
        ));
        assert!(is_unit16_structural_error(
            &n("ってちゃう"),
            &[n("ちゃった")],
            "",
            "te-shimau",
            "。",
            "[忘|わす]れ"
        ));

        let t_eat = vec![n("ちゃう"), n("てしまう")];
        let (_, cat_reg) = try_unit16_near_miss(
            &n("てしまいます"),
            &t_eat,
            "",
            "te-shimau",
            "。",
            "[食|た]べ",
        )
        .expect("register");
        assert_eq!(cat_reg, "register");
        let (_, cat_reg2) =
            try_unit16_near_miss(&n("ちゃいます"), &t_eat, "", "te-shimau", "。", "[食|た]べ")
                .expect("register");
        assert_eq!(cat_reg2, "register");
        let (_, cat_tense) =
            try_unit16_near_miss(&n("ちゃった"), &t_eat, "", "te-shimau", "。", "[食|た]べ")
                .expect("tense");
        assert_eq!(cat_tense, "tense");
        let (_, cat_tense2) =
            try_unit16_near_miss(&n("てしまった"), &t_eat, "", "te-shimau", "。", "[食|た]べ")
                .expect("tense");
        assert_eq!(cat_tense2, "tense");

        // P2-1: synthetic full-form voicing errors must grade hard Incorrect (bare, 😀, 🌸)
        for (target, bad) in [
            ("読んじゃう", "読んちゃう"),
            ("読んじゃった", "読んちゃった"),
            ("忘れちゃった", "忘れじゃった"),
            ("割っちゃった", "割っじゃった"),
            ("書いちゃった", "書いじゃった"),
            ("泳いじゃった", "泳いちゃった"),
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert!(
                    is_unit16_structural_error(&n(&input), &[n(target)], "", "te-shimau", "", ""),
                    "expected structural error for {input} on {target}"
                );
                assert_eq!(
                    grade_answer(&input, target, &[], "", "te-shimau", "", ""),
                    GradeOutcome::Incorrect,
                    "expected Incorrect for {input} on {target}"
                );
            }
        }
        // Genuine full-form near-misses still return AlmostRight (bare, 😀, 🌸)
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}忘れちゃった");
            match grade_answer(&input, "忘れちゃう", &[], "", "te-shimau", "", "") {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "tense");
                }
                other => panic!("expected AlmostRight[tense] for {input}, got {other:?}"),
            }
        }

        // P2-2: colloquial polite じゃいました / ちゃいました bare vs 😀 vs 🌸 parity
        let yomu_without_jaimashita = ["じゃった".to_string(), "でしまいました".to_string()];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}じゃいました");
            let (_, cat) = try_unit16_near_miss(
                &n(&input),
                &[n("でしまった"), n("じゃった"), n("でしまいました")],
                "",
                "te-shimau",
                "。",
                "[読|よ]ん",
            )
            .expect("colloquial polite near-miss");
            assert_eq!(cat, "register");
            match grade_answer(
                &input,
                "でしまった",
                &yomu_without_jaimashita,
                "",
                "te-shimau",
                "。",
                "[読|よ]ん",
            ) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "register");
                }
                other => panic!("expected AlmostRight[register] for {input}, got {other:?}"),
            }
        }

        let yomu_with_jaimashita = [
            "じゃった".to_string(),
            "でしまいました".to_string(),
            "じゃいました".to_string(),
        ];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}じゃいました");
            assert!(
                try_unit16_near_miss(
                    &n(&input),
                    &[
                        n("でしまった"),
                        n("じゃった"),
                        n("でしまいました"),
                        n("じゃいました"),
                    ],
                    "",
                    "te-shimau",
                    "。",
                    "[読|よ]ん",
                )
                .is_none()
            );
            assert!(matches!(
                grade_answer(
                    &input,
                    "でしまった",
                    &yomu_with_jaimashita,
                    "",
                    "te-shimau",
                    "。",
                    "[読|よ]ん",
                ),
                GradeOutcome::Correct { .. }
            ));
        }

        // 割っ targets: ちゃいました -> AlmostRight[register] identically for bare, 😀, 🌸
        for alts in [
            vec!["てしまった".to_string()],
            vec!["てしまった".to_string(), "ちゃった".to_string()],
        ] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}ちゃいました");
                match grade_answer(
                    &input,
                    "てしまいました",
                    &alts,
                    "",
                    "te-shimau",
                    "。",
                    "[大切|たいせつ]な[皿|さら]を[割|わ]っ",
                ) {
                    GradeOutcome::AlmostRight { category, .. } => {
                        assert_eq!(category, "register");
                    }
                    other => {
                        panic!("expected AlmostRight[register] for 割っ+{input}, got {other:?}")
                    }
                }
            }
        }

        // P2-2 (Round 2): symmetric register check — spoken contracted-only targets + full 〜てしまう / 〜でしまう -> AlmostRight[register]
        for prefix in ["", "😀", "🌸"] {
            let full_phrase_in = format!("{prefix}読んでしまった");
            let (_, cat_full) = try_unit16_near_miss(
                &n(&full_phrase_in),
                &[n("読んじゃった")],
                "",
                "te-shimau",
                "",
                "",
            )
            .expect("full-phrase contracted-only near-miss");
            assert_eq!(cat_full, "register");
            match grade_answer(
                &full_phrase_in,
                "読んじゃった",
                &[],
                "",
                "te-shimau",
                "",
                "",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register");
                    assert!(hint.contains("ちゃう"));
                }
                other => panic!(
                    "expected AlmostRight[register] for {full_phrase_in} on 読んじゃった, got {other:?}"
                ),
            }

            let suffix_in = format!("{prefix}てしまった");
            match grade_answer(
                &suffix_in,
                "ちゃった",
                &[],
                "",
                "te-shimau",
                "。",
                "[電車|でんしゃ]に[傘|かさ]を[忘|わす]れ",
            ) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "register");
                }
                other => panic!(
                    "expected AlmostRight[register] for {suffix_in} on ちゃった, got {other:?}"
                ),
            }

            // Card with both ちゃう and てしまう alt still accepts てしまう as Correct.
            let eat_in = format!("{prefix}てしまう");
            assert!(matches!(
                grade_answer(
                    &eat_in,
                    "ちゃう",
                    &["てしまう".to_string()],
                    "",
                    "te-shimau",
                    "。",
                    "ケーキが[好|す]きだから、いつも[全部|ぜんぶ][食|た]べ",
                ),
                GradeOutcome::Correct { .. }
            ));
        }
    }

    #[test]
    fn unit16_jidoushi_tadoushi_and_te_aru_unit_checks() {
        assert!(is_unit16_structural_error(
            &n("開けた"),
            &[n("開いた")],
            "",
            "jidoushi-tadoushi",
            "。",
            "ドアが"
        ));
        assert!(is_unit16_structural_error(
            &n("閉まった"),
            &[n("閉めました")],
            "",
            "jidoushi-tadoushi",
            "。",
            "[窓|まど]を"
        ));
        let (_, cat_r) = try_unit16_near_miss(
            &n("始まる"),
            &[n("始まります")],
            "",
            "jidoushi-tadoushi",
            "。",
            "[授業|じゅぎょう]が",
        )
        .expect("register");
        assert_eq!(cat_r, "register");
        let (_, cat_t) = try_unit16_near_miss(
            &n("閉める"),
            &[n("閉めました")],
            "",
            "jidoushi-tadoushi",
            "。",
            "[窓|まど]を",
        )
        .expect("tense");
        assert_eq!(cat_t, "tense");

        // te-aru structural & near-misses
        assert!(is_unit16_structural_error(
            &n("開いてある"),
            &[n("開けてあります")],
            "",
            "te-aru",
            "。",
            "[窓|まど]が"
        ));
        assert!(is_unit16_structural_error(
            &n("書ってある"),
            &[n("書いてあります")],
            "",
            "te-aru",
            "。",
            "[名前|なまえ]が"
        ));
        let (h_oku, c_oku) = try_unit16_near_miss(
            &n("開けておきます"),
            &[n("開けてあります")],
            "",
            "te-aru",
            "。",
            "[窓|まど]が",
        )
        .expect("te-oku synonym");
        assert_eq!(c_oku, "synonym");
        assert!(h_oku.contains("advance"));

        let (h_write, c_write) = try_unit16_near_miss(
            &n("書いています"),
            &[n("書いてあります")],
            "",
            "te-aru",
            "。",
            "[名前|なまえ]が",
        )
        .expect("ongoing action");
        assert_eq!(c_write, "synonym");
        assert!(h_write.contains("ongoing action"));

        let (h_state, c_state) = try_unit16_near_miss(
            &n("開いている"),
            &[n("開けてあります")],
            "",
            "te-aru",
            "。",
            "[窓|まど]が",
        )
        .expect("plain state");
        assert_eq!(c_state, "synonym");
        assert!(h_state.contains("plain state"));
    }
}
