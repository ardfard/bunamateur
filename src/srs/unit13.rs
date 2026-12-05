//! Unit 13 grading: volitional 〜(よ)う, 〜(よ)うと思う, 予定, contrast-intention.
//!
//! Same contract as Unit 11/12: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone — the host must match a target. All
//! string surgery goes through `strip_prefix` / `strip_suffix` / `char_indices` /
//! `chars` so multibyte input (emoji, kana, kanji) can never be sliced mid-codepoint.
//!
//! Structural Incorrect (conjugation / formation):
//! - ×行きよう / ×行こうう (godan)
//! - ×食べおう / ×食べようう (ichidan)
//! - ×しろう / ×しようう (する)
//! - ×きよう / ×来おう / ×こようう (来る only — 起きよう stays Correct)
//!
//! Near-miss AlmostRight:
//! - Register: 行きましょう ↔ 行こう (plain invitation vs polite ましょう)
//! - Prediction: 行くと思う on a 行こうと思う intention card
//! - Aspect: 思う ↔ 思っている on you-to-omou cards
//! - Odd ましょうと思う is not Correct (falls through / Incorrect)

use crate::nlp::{is_godan_verb_dict, is_ichidan_verb_dict};

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn drop_last_char(s: &str) -> &str {
    match s.char_indices().next_back() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

fn u_to_o(c: char) -> Option<char> {
    Some(match c {
        'う' => 'お',
        'く' => 'こ',
        'ぐ' => 'ご',
        'す' => 'そ',
        'つ' => 'と',
        'ぬ' => 'の',
        'ぶ' => 'ぼ',
        'む' => 'も',
        'る' => 'ろ',
        _ => return None,
    })
}

fn i_to_u(c: char) -> Option<char> {
    Some(match c {
        'い' => 'う',
        'き' => 'く',
        'ぎ' => 'ぐ',
        'し' => 'す',
        'ち' => 'つ',
        'に' => 'ぬ',
        'び' => 'ぶ',
        'み' => 'む',
        'り' => 'る',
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VolClass {
    Godan,
    Ichidan,
    Suru,
    Kuru,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VolitionalForm {
    /// Dictionary lemma (行く / 食べる / する / 来る / くる).
    dict: String,
    class: VolClass,
    /// Surface without the volitional ending (行 / 食べ / し / こ / 来 / 起き).
    stem: String,
}

/// Strip trailing か / ？ used on invitation cards.
fn strip_question_tail(s: &str) -> &str {
    s.strip_suffix('か')
        .or_else(|| s.strip_suffix('？'))
        .or_else(|| s.strip_suffix('?'))
        .unwrap_or(s)
}

/// Parse a plain volitional form (行こう / 食べよう / しよう / こよう / 来よう).
fn parse_volitional(s: &str) -> Option<VolitionalForm> {
    let s = strip_question_tail(s);
    if s.is_empty() {
        return None;
    }

    // する
    if s == "しよう" {
        return Some(VolitionalForm {
            dict: "する".into(),
            class: VolClass::Suru,
            stem: "し".into(),
        });
    }
    if let Some(prefix) = s.strip_suffix("しよう").filter(|p| !p.is_empty()) {
        // compound 勉強しよう
        return Some(VolitionalForm {
            dict: format!("{prefix}する"),
            class: VolClass::Suru,
            stem: format!("{prefix}し"),
        });
    }

    // 来る / くる
    if s == "来よう" {
        return Some(VolitionalForm {
            dict: "来る".into(),
            class: VolClass::Kuru,
            stem: "来".into(),
        });
    }
    if s == "こよう" {
        return Some(VolitionalForm {
            dict: "くる".into(),
            class: VolClass::Kuru,
            stem: "こ".into(),
        });
    }

    // Ichidan: stem + よう (食べよう / 起きよう / できよう).
    // Reject godan i-stem + よう (×行きよう): if stem's last kana maps to a godan dict, skip.
    if let Some(stem) = s.strip_suffix("よう").filter(|st| !st.is_empty() && !st.ends_with('よ'))
    {
        let dict = format!("{stem}る");
        let looks_like_godan_i_stem = last_char(stem).and_then(i_to_u).is_some_and(|u| {
            let godan = format!("{}{u}", drop_last_char(stem));
            is_godan_verb_dict(&godan)
        });
        if !looks_like_godan_i_stem
            && (is_ichidan_verb_dict(&dict)
                || matches!(
                    stem.chars().next_back(),
                    Some(
                        'え' | 'け'
                            | 'げ'
                            | 'せ'
                            | 'ぜ'
                            | 'て'
                            | 'で'
                            | 'ね'
                            | 'へ'
                            | 'べ'
                            | 'ぺ'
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
                ))
        {
            return Some(VolitionalForm {
                dict,
                class: VolClass::Ichidan,
                stem: stem.to_string(),
            });
        }
    }

    // Godan: o-stem + う (行こう / 買おう / 読もう)
    if let Some(stem_o) = s.strip_suffix('う').filter(|st| !st.is_empty()) {
        let o = last_char(stem_o)?;
        let u = match o {
            'お' => 'う',
            'こ' => 'く',
            'ご' => 'ぐ',
            'そ' => 'す',
            'と' => 'つ',
            'の' => 'ぬ',
            'ぼ' => 'ぶ',
            'も' => 'む',
            'ろ' => 'る',
            _ => return None,
        };
        let prefix = drop_last_char(stem_o);
        let dict = format!("{prefix}{u}");
        if prefix.is_empty() {
            return None;
        }
        if is_godan_verb_dict(&dict) || prefix.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
            return Some(VolitionalForm {
                dict,
                class: VolClass::Godan,
                stem: stem_o.to_string(),
            });
        }
        // Kana-only godan hosts used in seeds (いこう etc.)
        if is_godan_verb_dict(&dict) || !prefix.is_empty() {
            return Some(VolitionalForm {
                dict,
                class: VolClass::Godan,
                stem: stem_o.to_string(),
            });
        }
    }

    None
}

fn is_kuru_volitional_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    matches!(t, "こよう" | "来よう")
        || t.ends_with("こよう")
        || t.ends_with("来よう")
}

/// ×きよう / ×来おう / ×こようう etc. — only when a target is 来る volitional.
fn is_bad_kuru_volitional(norm_in: &str, targets: &[String]) -> bool {
    if !targets.iter().any(|t| is_kuru_volitional_target(t)) {
        return false;
    }
    let s = strip_question_tail(norm_in);
    const BAD: &[&str] = &[
        "きよう",
        "来おう",
        "こようう",
        "きようう",
        "来ようう",
        "くるよう",
        "来るよう",
        "きおう",
    ];
    // Exact bad 来る forms win even when きよう could also be read as 着る volitional.
    if BAD.contains(&s) {
        return true;
    }
    // 起きよう / other ichidan volitional — never treat as bad 来る.
    if parse_volitional(s).is_some_and(|v| v.class == VolClass::Ichidan) {
        return false;
    }
    // Emoji / non-JP-letter prefix + exact bad form (😀きよう).
    BAD.iter().any(|bad| {
        s.strip_suffix(bad).is_some_and(|prefix| {
            !prefix.is_empty()
                && prefix.chars().next_back().is_some_and(|c| {
                    !(('\u{3041}'..='\u{3096}').contains(&c)
                        || ('\u{30a1}'..='\u{30f6}').contains(&c)
                        || ('\u{4e00}'..='\u{9fff}').contains(&c))
                })
        })
    })
}

/// Known formation errors for a parsed volitional target.
fn volitional_surface(v: &VolitionalForm) -> String {
    match v.class {
        VolClass::Godan => format!("{}う", v.stem),
        VolClass::Ichidan | VolClass::Suru => format!("{}よう", v.stem),
        VolClass::Kuru => {
            if v.stem == "来" {
                "来よう".into()
            } else {
                "こよう".into()
            }
        }
    }
}

fn bad_volitional_variants(v: &VolitionalForm) -> Vec<String> {
    let mut out = Vec::new();
    let vol = volitional_surface(v);
    out.push(format!("{vol}う")); // ×行こうう / ×食べようう / ×こようう
    match v.class {
        VolClass::Godan => {
            // ×行きよう: i-stem + よう
            if let Some(u) = last_char(&v.dict)
                && let Some(i) = u_to_i(u)
            {
                let prefix = drop_last_char(&v.dict);
                out.push(format!("{prefix}{i}よう"));
            }
        }
        VolClass::Ichidan => {
            out.push(format!("{}おう", v.stem));
            out.push(format!("{}ろう", v.stem));
        }
        VolClass::Suru => {
            out.push("しろう".into());
            out.push("すよう".into());
            out.push("するよう".into());
            if let Some(prefix) = v.dict.strip_suffix("する").filter(|p| !p.is_empty()) {
                out.push(format!("{prefix}しろう"));
                out.push(format!("{prefix}しようう"));
            }
        }
        VolClass::Kuru => {
            out.push("きよう".into());
            out.push("来おう".into());
            out.push("きようう".into());
            out.push("来ようう".into());
            out.push("くるよう".into());
            out.push("来るよう".into());
        }
    }
    out
}

fn is_bad_volitional_formation(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    if targets.iter().any(|t| strip_question_tail(t) == s) {
        return false;
    }
    if is_bad_kuru_volitional(norm_in, targets) {
        return true;
    }
    // Valid volitional (including 来よう ↔ こよう via alts) is not structural —
    // unless it is a listed bad variant of a *different* target host below.
    let input_is_valid_vol = parse_volitional(s).is_some();
    for t in targets {
        let Some(v) = parse_volitional(strip_question_tail(t)) else {
            continue;
        };
        for bad in bad_volitional_variants(&v) {
            if s == bad {
                return true;
            }
            // emoji-prefixed exact bad form
            if let Some(prefix) = s.strip_suffix(bad.as_str())
                && !prefix.is_empty()
                && prefix.chars().next_back().is_some_and(|c| {
                    !(('\u{3041}'..='\u{3096}').contains(&c)
                        || ('\u{4e00}'..='\u{9fff}').contains(&c))
                })
            {
                return true;
            }
        }
        // Generic: godan i-stem + よう when target is that godan's volitional
        if v.class == VolClass::Godan
            && let Some(stem_you) = s.strip_suffix("よう")
            && let Some(u) = last_char(&v.dict)
            && let Some(i) = u_to_i(u)
        {
            let expected_i_stem = format!("{}{i}", drop_last_char(&v.dict));
            if stem_you == expected_i_stem {
                return true;
            }
        }
        if s == format!("{}う", volitional_surface(&v)) {
            return true;
        }
    }
    // Valid volitional that didn't match a bad variant of any target → not structural.
    if input_is_valid_vol {
        return false;
    }
    false
}

fn mashou_form_from_volitional(v: &VolitionalForm) -> Option<String> {
    match v.class {
        VolClass::Godan => {
            let u = last_char(&v.dict)?;
            let i = u_to_i(u)?;
            Some(format!("{}{i}ましょう", drop_last_char(&v.dict)))
        }
        VolClass::Ichidan => Some(format!("{}ましょう", v.stem)),
        VolClass::Suru => Some(format!("{}ましょう", v.stem)),
        VolClass::Kuru => Some("来ましょう".into()),
    }
}

fn volitional_from_mashou(s: &str) -> Option<String> {
    let s = strip_question_tail(s);
    let stem = s.strip_suffix("ましょう")?;
    if stem.is_empty() {
        return None;
    }
    if stem == "き" || stem == "来" {
        return Some("来よう".into());
    }
    if stem == "し" || stem.ends_with('し') {
        return Some(format!("{stem}よう"));
    }
    // Ichidan masu-stem == volitional stem
    let ichidan_dict = format!("{stem}る");
    if is_ichidan_verb_dict(&ichidan_dict) {
        return Some(format!("{stem}よう"));
    }
    // Godan: i-stem → o-stem + う
    let i = last_char(stem)?;
    let u = i_to_u(i)?;
    let o = u_to_o(u)?;
    let prefix = drop_last_char(stem);
    Some(format!("{prefix}{o}う"))
}

fn targets_want_plain_volitional(targets: &[String]) -> bool {
    targets.iter().any(|t| parse_volitional(strip_question_tail(t)).is_some())
}

fn targets_want_mashou(targets: &[String]) -> bool {
    targets
        .iter()
        .any(|t| strip_question_tail(t).ends_with("ましょう"))
}

/// ましょう ↔ plain volitional register near-miss.
fn try_mashou_volitional_register(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);

    // User wrote ましょう, card wants plain volitional
    if s.ends_with("ましょう") && targets_want_plain_volitional(targets) {
        let vol = volitional_from_mashou(s)?;
        let vol_n = super::normalize_jp(&vol);
        let kuru_alt = if vol == "来よう" {
            Some(super::normalize_jp("こよう"))
        } else {
            None
        };
        if targets
            .iter()
            .any(|t| t == &vol_n || kuru_alt.as_ref() == Some(t))
            || targets.iter().any(|t| {
                parse_volitional(t).is_some_and(|v| {
                    let canon = match v.class {
                        VolClass::Godan => format!("{}う", v.stem),
                        VolClass::Ichidan => format!("{}よう", v.stem),
                        VolClass::Suru => format!("{}よう", v.stem),
                        VolClass::Kuru => {
                            if v.stem == "来" {
                                "来よう".into()
                            } else {
                                "こよう".into()
                            }
                        }
                    };
                    super::normalize_jp(&canon) == vol_n
                        || (v.class == VolClass::Kuru
                            && (vol_n == super::normalize_jp("来よう")
                                || vol_n == super::normalize_jp("こよう")))
                })
            })
        {
            return Some((
                "Almost! Right grammar, wrong register — try the casual / plain form.".into(),
                "register",
            ));
        }
        // Same-verb check via parse
        if let Some(user_stem_vol) = volitional_from_mashou(s)
            && let Some(uv) = parse_volitional(&user_stem_vol)
        {
            for t in targets {
                if let Some(tv) = parse_volitional(strip_question_tail(t))
                    && same_volitional_verb(&uv, &tv)
                {
                    return Some((
                        "Almost! Right grammar, wrong register — try the casual / plain form."
                            .into(),
                        "register",
                    ));
                }
            }
        }
    }

    // User wrote plain volitional, card wants ましょう
    if targets_want_mashou(targets)
        && let Some(uv) = parse_volitional(s)
        && let Some(mashou) = mashou_form_from_volitional(&uv)
    {
        let mashou_n = super::normalize_jp(&mashou);
        let mashou_ki = super::normalize_jp("きましょう");
        if targets
            .iter()
            .any(|t| t == &mashou_n || (uv.class == VolClass::Kuru && t == &mashou_ki))
        {
            return Some((
                "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                    .into(),
                "register",
            ));
        }
        for t in targets {
            let stem = strip_question_tail(t).strip_suffix("ましょう");
            if let Some(stem) = stem
                && let Some(tv_vol) = volitional_from_mashou(&format!("{stem}ましょう"))
                && let Some(tv) = parse_volitional(&tv_vol)
                && same_volitional_verb(&uv, &tv)
            {
                return Some((
                    "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                        .into(),
                    "register",
                ));
            }
        }
    }
    None
}

fn same_volitional_verb(a: &VolitionalForm, b: &VolitionalForm) -> bool {
    if a.class != b.class {
        return false;
    }
    match a.class {
        VolClass::Kuru => true,
        VolClass::Suru => {
            a.dict.strip_suffix("する") == b.dict.strip_suffix("する")
                || super::normalize_jp(&a.dict) == super::normalize_jp(&b.dict)
        }
        _ => {
            super::normalize_jp(&a.dict) == super::normalize_jp(&b.dict)
                || a.stem == b.stem
                || {
                    // 行く / いく folded
                    let na = super::normalize_jp(&a.dict);
                    let nb = super::normalize_jp(&b.dict);
                    na == nb
                }
        }
    }
}

/// Strip と思う family → (host before と, omou_tail).
fn split_to_omou(s: &str) -> Option<(&str, &str)> {
    const TAILS: &[&str] = &[
        "と思っています",
        "と思っている",
        "と思ってます",
        "と思ってる",
        "と思いました",
        "と思った",
        "と思います",
        "と思う",
        "とおもっています",
        "とおもっている",
        "とおもいました",
        "とおもった",
        "とおもいます",
        "とおもう",
    ];
    for tail in TAILS {
        if let Some(host) = s.strip_suffix(tail).filter(|h| !h.is_empty()) {
            return Some((host, *tail));
        }
    }
    None
}

fn is_you_to_omou_target(target: &str) -> bool {
    split_to_omou(strip_question_tail(target))
        .is_some_and(|(host, _)| parse_volitional(host).is_some())
}

fn is_prediction_to_omou(norm_in: &str) -> bool {
    // Dictionary / plain nonpast host + と思う (not volitional).
    let Some((host, _)) = split_to_omou(norm_in) else {
        return false;
    };
    if parse_volitional(host).is_some() {
        return false;
    }
    // Host looks like a plain verb ending (う-row / る).
    last_char(host).is_some_and(|c| "うくぐすつぬぶむる".contains(c))
}

fn try_prediction_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets.iter().any(|t| is_you_to_omou_target(t)) {
        return None;
    }
    if !is_prediction_to_omou(norm_in) {
        return None;
    }
    let (in_host, _) = split_to_omou(norm_in)?;
    for t in targets {
        let Some((t_host, _)) = split_to_omou(strip_question_tail(t)) else {
            continue;
        };
        let Some(tv) = parse_volitional(t_host) else {
            continue;
        };
        // Same verb: 行く vs 行こう / いく vs いこう
        let dict_n = super::normalize_jp(&tv.dict);
        let in_n = super::normalize_jp(in_host);
        if in_n == dict_n
            || (tv.class == VolClass::Kuru
                && (in_n == super::normalize_jp("来る") || in_n == super::normalize_jp("くる")))
            || (tv.class == VolClass::Suru
                && (in_n == super::normalize_jp("する")
                    || in_n.ends_with("する") && dict_n.ends_with("する")))
        {
            return Some((
                "Almost! 行くと思う is a prediction ('I think I'll go / I think X goes'). Intention uses the volitional: 行こうと思う.".into(),
                "synonym",
            ));
        }
        // Also accept when input host matches dict after stripping polite
        if in_n == super::normalize_jp(&tv.dict) {
            return Some((
                "Almost! That is prediction with と思う; intention needs the volitional: 〜(よ)うと思う.".into(),
                "synonym",
            ));
        }
    }
    // Soft: any prediction と思う on an intention card
    Some((
        "Almost! 〜と思う after a dictionary verb is prediction; intention is 〜(よ)うと思う."
            .into(),
        "synonym",
    ))
}

fn omou_aspect_pair(a: &str, b: &str) -> bool {
    let map = |tail: &str| -> Option<&'static str> {
        match tail {
            "と思う" | "とおもう" | "と思います" | "とおもいます" => Some("base"),
            "と思っている"
            | "とおもっている"
            | "と思っています"
            | "とおもっています"
            | "と思ってる"
            | "と思ってます" => Some("prog"),
            "と思った" | "とおもった" | "と思いました" | "とおもいました" => Some("past"),
            _ => None,
        }
    };
    match (split_to_omou(a), split_to_omou(b)) {
        (Some((ha, ta)), Some((hb, tb))) => {
            ha == hb && map(ta).is_some() && map(tb).is_some() && map(ta) != map(tb)
        }
        _ => false,
    }
}

fn try_you_to_omou_aspect(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets.iter().any(|t| is_you_to_omou_target(t)) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    for t in targets {
        let tt = strip_question_tail(t);
        if omou_aspect_pair(s, tt) {
            // Present vs progressive
            if (s.contains("ている") || s.contains("ています") || s.contains("てる"))
                != (tt.contains("ている") || tt.contains("ています") || tt.contains("てる"))
            {
                return Some((
                    "Almost! Check 思う vs 思っている — ongoing intention uses 〜と思っています."
                        .into(),
                    "tense",
                ));
            }
            return Some((
                "Almost! Check the tense — this sentence needs a different 思う form.".into(),
                "tense",
            ));
        }
    }
    None
}

/// ましょうと思う is odd — not Correct; leave as Incorrect (no AlmostRight).
fn is_odd_mashou_to_omou(norm_in: &str, targets: &[String]) -> bool {
    if !targets.iter().any(|t| is_you_to_omou_target(t)) {
        return false;
    }
    let Some((host, _)) = split_to_omou(strip_question_tail(norm_in)) else {
        return false;
    };
    host.ends_with("ましょう")
}

fn is_yotei_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    t.contains("予定") || t.contains("よてい")
}

/// Structural: wrong copula / が frame mismatches are left to register pairs;
/// formation noise like ×予定でです is rare — focus on volitional errors primarily.
fn is_unit13_yotei_structural(norm_in: &str, targets: &[String]) -> bool {
    if !targets.iter().any(|t| is_yotei_target(t)) {
        return false;
    }
    let s = strip_question_tail(norm_in);
    // ×ます予定 / dictionary leftover before 予定 is handled elsewhere; flag ます予定
    if s.contains("ます予定") || s.contains("ますよてい") {
        return true;
    }
    false
}

/// Unit 13 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit13_structural_error(norm_in: &str, targets: &[String], _hint: &str) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    if is_odd_mashou_to_omou(norm_in, targets) {
        return true;
    }
    is_bad_volitional_formation(norm_in, targets) || is_unit13_yotei_structural(norm_in, targets)
}

/// Unit 13 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
pub(super) fn try_unit13_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
) -> Option<(String, &'static str)> {
    if is_bad_volitional_formation(norm_in, targets) || is_odd_mashou_to_omou(norm_in, targets)
    {
        return None;
    }
    if let Some(r) = try_mashou_volitional_register(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_prediction_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_you_to_omou_aspect(norm_in, targets) {
        return Some(r);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_volitional_common_forms() {
        assert_eq!(parse_volitional("行こう").unwrap().dict, "行く");
        assert_eq!(parse_volitional("食べよう").unwrap().class, VolClass::Ichidan);
        assert_eq!(parse_volitional("しよう").unwrap().class, VolClass::Suru);
        assert_eq!(parse_volitional("こよう").unwrap().class, VolClass::Kuru);
        assert_eq!(parse_volitional("来よう").unwrap().class, VolClass::Kuru);
        assert_eq!(parse_volitional("起きよう").unwrap().class, VolClass::Ichidan);
        assert_eq!(parse_volitional("買おう").unwrap().class, VolClass::Godan);
        assert!(parse_volitional("ようだ").is_none());
        assert!(parse_volitional("ましょう").is_none());
    }

    #[test]
    fn bad_kuru_volitional_does_not_flag_okiyou() {
        let targets = vec![super::super::normalize_jp("起きよう")];
        assert!(!is_bad_kuru_volitional("起きよう", &targets));
        assert!(!is_unit13_structural_error(
            &super::super::normalize_jp("起きよう"),
            &targets,
            ""
        ));
        let kuru = vec![super::super::normalize_jp("こよう")];
        assert!(is_bad_kuru_volitional("きよう", &kuru));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("きよう"),
            &kuru,
            ""
        ));
        assert!(!is_unit13_structural_error(
            &super::super::normalize_jp("起きよう"),
            &kuru,
            ""
        ));
    }

    #[test]
    fn formation_errors_are_structural() {
        let ikou = vec![super::super::normalize_jp("行こう")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行きよう"),
            &ikou,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行こうう"),
            &ikou,
            ""
        ));
        let tabeyou = vec![super::super::normalize_jp("食べよう")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("食べおう"),
            &tabeyou,
            ""
        ));
        let shiyou = vec![super::super::normalize_jp("しよう")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("しろう"),
            &shiyou,
            ""
        ));
    }

    #[test]
    fn mashou_register_near_miss() {
        let targets = vec![super::super::normalize_jp("行こう")];
        let (h, cat) = try_unit13_near_miss(
            &super::super::normalize_jp("行きましょう"),
            &targets,
            "(invitation)",
        )
        .expect("register");
        assert_eq!(cat, "register");
        assert!(h.contains("register") || h.contains("plain") || h.contains("casual"));
    }

    #[test]
    fn prediction_near_miss_on_intention_card() {
        let targets = vec![super::super::normalize_jp("行こうと思います")];
        let (h, cat) = try_unit13_near_miss(
            &super::super::normalize_jp("行くと思います"),
            &targets,
            "intention",
        )
        .expect("prediction");
        assert_eq!(cat, "synonym");
        assert!(h.contains("prediction") || h.contains("volitional") || h.contains("行こう"));
    }

    #[test]
    fn emoji_prefixed_matchers_stay_multibyte_safe() {
        for s in [
            "😀行こう",
            "行こう😀",
            "😀きよう",
            "😀行きましょう",
            "😀行くと思う",
            "😀予定です",
        ] {
            let n = super::super::normalize_jp(s);
            let _ = parse_volitional(&n);
            let _ = split_to_omou(&n);
            let _ = try_unit13_near_miss(&n, &["行こう".into()], "");
            let _ = is_unit13_structural_error(&n, &["行こう".into()], "");
            let _ = is_unit13_structural_error(&n, &["こよう".into()], "");
        }
    }
}
