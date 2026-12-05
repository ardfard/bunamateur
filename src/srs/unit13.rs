//! Unit 13 grading: volitional 〜(よ)う, 〜(よ)うと思う, 予定, contrast-intention,
//! plus part 2: ておく, かどうか, ことにする / ことになる.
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
//! - ×しおきます / missing て on ておく; ×ことする / ×ことなる (missing に)
//! - ×行きますことにする / ×行きますことになる (polite before こと)
//! - ×何時かどうか (WH + かどうか); ことにする ↔ ことになる swap; ておく ↔ てある
//!
//! Near-miss AlmostRight:
//! - Register: 行きましょう ↔ 行こう (plain invitation vs polite ましょう)
//! - Prediction: 行くと思う on a 行こうと思う intention card
//! - Aspect: 思う ↔ 思っている on you-to-omou cards
//! - Odd ましょうと思う is not Correct (falls through / Incorrect)
//! - Colloquial とく/どく on a ておく card; bare か on a かどうか card;
//!   ×行きますかどうか register on kadouka cards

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
/// Keep bare answer `か` and any `…どうか` (かどうか) intact — that か is grammar, not a
/// sentence-final question particle.
fn strip_question_tail(s: &str) -> &str {
    if s == "か" || s.ends_with("どうか") {
        return s
            .strip_suffix('？')
            .or_else(|| s.strip_suffix('?'))
            .unwrap_or(s);
    }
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

    // Godan: o-stem + う (行こう / 買おう / 読もう / 待とう).
    // Require lexicon hit or a kanji host — do not accept every お-row+う string (×ありがとう).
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
        if prefix.is_empty() {
            return None;
        }
        let dict = format!("{prefix}{u}");
        let has_kanji = prefix
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        // Explicit kana allowlist for seed alts (いこう / まとう / …).
        const KANA_GODAN_VOL: &[&str] = &[
            "いこう", "かおう", "のもう", "はなそう", "およごう", "かえろう", "よもう", "きこう",
            "まとう", "あそぼう", "たとう", "はしろう", "かこう", "うたおう", "あおう", "がんばろう",
        ];
        if is_godan_verb_dict(&dict) || has_kanji || KANA_GODAN_VOL.contains(&s) {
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
            // ×行くよう: dictionary form + よう
            out.push(format!("{}よう", v.dict));
        }
        VolClass::Ichidan => {
            out.push(format!("{}おう", v.stem));
            out.push(format!("{}ろう", v.stem));
            // ×食べるよう: dictionary form + よう (same class as ×行くよう / ×するよう)
            out.push(format!("{}よう", v.dict));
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
    // Godan i-stem first — 話す → 話し + ましょう must not be read as Suru (〜し).
    if let Some(i) = last_char(stem)
        && let Some(u) = i_to_u(i)
    {
        let godan = format!("{}{u}", drop_last_char(stem));
        if is_godan_verb_dict(&godan) {
            let o = u_to_o(u)?;
            return Some(format!("{}{o}う", drop_last_char(stem)));
        }
    }
    if stem == "し" {
        return Some("しよう".into());
    }
    // Compound する: 勉強しましょう → 勉強しよう (stem ends with し, not a godan す-verb).
    if stem.ends_with('し') {
        return Some(format!("{stem}よう"));
    }
    // Ichidan masu-stem == volitional stem
    let ichidan_dict = format!("{stem}る");
    if is_ichidan_verb_dict(&ichidan_dict) {
        return Some(format!("{stem}よう"));
    }
    // Remaining godan-shaped i-stems (unknown lexicon entries with kanji).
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
    // Dictionary / plain nonpast host + と思う (not volitional / not ます / not ×よう forms).
    let Some((host, _)) = split_to_omou(norm_in) else {
        return false;
    };
    if parse_volitional(host).is_some() {
        return false;
    }
    if host.ends_with("ます") || host.ends_with("ました") {
        return false;
    }
    // ×行きよう / ×食べるよう / ×きよう — formation errors, not predictions.
    if host.ends_with("よう") || host.ends_with("ようう") || host.ends_with("おうう") {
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
    let in_n = super::normalize_jp(in_host);
    for t in targets {
        let Some((t_host, _)) = split_to_omou(strip_question_tail(t)) else {
            continue;
        };
        let Some(tv) = parse_volitional(t_host) else {
            continue;
        };
        // Same verb only: 行くと思う on a 行こうと思う card — not any other verb/sentence.
        let dict_n = super::normalize_jp(&tv.dict);
        if in_n == dict_n
            || (tv.class == VolClass::Kuru
                && (in_n == super::normalize_jp("来る") || in_n == super::normalize_jp("くる")))
            || (tv.class == VolClass::Suru
                && (in_n == super::normalize_jp("する")
                    || (in_n.ends_with("する") && dict_n.ends_with("する") && in_n == dict_n)))
        {
            return Some((
                "Almost! 行くと思う is a prediction ('I think I'll go / I think X goes'). Intention uses the volitional: 行こうと思う.".into(),
                "synonym",
            ));
        }
    }
    None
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
    s.contains("ます予定") || s.contains("ますよてい")
}

/// You-to-omou target hosts (volitional before と) for nested formation checks.
fn you_to_omou_target_hosts(targets: &[String]) -> Vec<String> {
    targets
        .iter()
        .filter_map(|t| {
            split_to_omou(strip_question_tail(t)).and_then(|(h, _)| {
                parse_volitional(h)?;
                Some(h.to_string())
            })
        })
        .collect()
}

/// Formation / ます errors inside 〜と思う on a you-to-omou card.
fn is_bad_volitional_inside_to_omou(norm_in: &str, targets: &[String]) -> bool {
    let hosts = you_to_omou_target_hosts(targets);
    if hosts.is_empty() {
        return false;
    }
    let Some((host, _)) = split_to_omou(strip_question_tail(norm_in)) else {
        return false;
    };
    if is_bad_volitional_formation(host, &hosts) {
        return true;
    }
    // ×行きますと思います — polite leftover before と is ungrammatical here.
    host.ends_with("ます") || host.ends_with("ました")
}

fn is_te_oku_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    t.contains("ておく")
        || t.contains("でおく")
        || t.contains("ておき")
        || t.contains("でおき")
        || t.contains("ておい")
        || t.contains("でおい")
        || t.ends_with("ておく")
        || t.ends_with("でおく")
        || matches!(
            t,
            "ておく"
                | "ておきます"
                | "ておいた"
                | "ておきました"
                | "ておいて"
                | "でおく"
                | "でおきます"
                | "でおいた"
                | "でおきました"
        )
}

fn is_koto_ni_suru_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    t.contains("ことにす")
        || t.contains("ことにし")
        || matches!(
            t,
            "ことにする"
                | "ことにします"
                | "ことにした"
                | "ことにしました"
                | "ことにしている"
                | "ことにしています"
        )
}

fn is_koto_ni_naru_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    t.contains("ことにな")
        || matches!(
            t,
            "ことになる"
                | "ことになります"
                | "ことになった"
                | "ことになりました"
                | "ことになっている"
                | "ことになっています"
        )
}

fn is_kadouka_target(target: &str) -> bool {
    let t = strip_question_tail(target);
    t.contains("かどうか") || t == "か"
}

fn has_te_oku_form(s: &str) -> bool {
    s.contains("ておく")
        || s.contains("でおく")
        || s.contains("ておき")
        || s.contains("でおき")
        || s.contains("ておい")
        || s.contains("でおい")
}

fn has_te_aru_form(s: &str) -> bool {
    s.contains("てある")
        || s.contains("でてある")
        || s.contains("てあります")
        || s.contains("であります")
        || s.ends_with("てある")
        || s.ends_with("てあります")
}

fn has_koto_ni_suru_form(s: &str) -> bool {
    s.contains("ことにする")
        || s.contains("ことにします")
        || s.contains("ことにした")
        || s.contains("ことにしました")
        || s.contains("ことにしている")
        || s.contains("ことにしています")
}

fn has_koto_ni_naru_form(s: &str) -> bool {
    s.contains("ことになる")
        || s.contains("ことになります")
        || s.contains("ことになった")
        || s.contains("ことになりました")
        || s.contains("ことになっている")
        || s.contains("ことになっています")
}

/// ×しおきます / ×予約しおく — おく present without て/で (or colloquial と/ど) before it.
fn is_missing_te_before_oku(norm_in: &str, targets: &[String]) -> bool {
    if !targets.iter().any(|t| is_te_oku_target(t)) {
        return false;
    }
    let s = strip_question_tail(norm_in);
    if has_te_oku_form(s) {
        return false;
    }
    // Colloquial contraction handled as AlmostRight, not structural.
    if has_toku_doku_contraction(s) {
        return false;
    }
    for suf in [
        "おきました",
        "おきます",
        "おいた",
        "おいて",
        "おく",
    ] {
        if let Some(pre) = s.strip_suffix(suf) {
            let last = pre.chars().next_back();
            if matches!(last, Some('て') | Some('で') | Some('と') | Some('ど')) {
                return false;
            }
            // Input looks like an おく attempt on a ておく card.
            return true;
        }
        if s.contains(suf) {
            // Full-sentence: …しおきます…
            if let Some(idx) = s.find(suf) {
                let pre = &s[..idx];
                let last = pre.chars().next_back();
                if !matches!(last, Some('て') | Some('で') | Some('と') | Some('ど')) {
                    return true;
                }
            }
        }
    }
    false
}

/// Stem kana that can sit before colloquial とく (godan + ichidan て-stems).
fn is_toku_contraction_stem_char(c: char) -> bool {
    matches!(
        c,
        // Godan / common: しとく・書いとく・買っとく・見とく・借りとく…
        'し' | 'い' | 'っ' | 'み' | 'り' | 'き' | 'ぎ' | 'ち' | 'に' | 'ひ' | 'び' | 'ぴ' | 'じ'
        // Ichidan e-row (and て/で-final stems like 捨てとく): 食べとく・開けとく・調べとく…
            | 'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'べ' | 'め' | 'れ'
    )
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309f}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c)
}

/// Prefix with no kana/kanji (emoji / punctuation) — treat like a bare ending on real cards.
fn is_decorative_prefix(pre: &str) -> bool {
    !pre.chars().any(|c| is_kana_char(c) || is_cjk_char(c))
}

const TOKU_CONTRACTION_TAILS: &[&str] = &["ときました", "ときます", "といた", "といて", "とく"];
const DOKU_CONTRACTION_TAILS: &[&str] = &["どきました", "どきます", "どいた", "どいて", "どく"];

fn target_uses_te_oku(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        let t = strip_question_tail(t);
        t.contains("ておく") || t.contains("ておき") || t.contains("ておい")
    })
}

fn target_uses_de_oku(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        let t = strip_question_tail(t);
        t.contains("でおく") || t.contains("でおき") || t.contains("でおい")
    })
}

/// Bare とく/どく (or emoji-only prefix) agreeing with the card's て/で.
fn is_bare_toku_doku_for_targets(s: &str, targets: &[String]) -> bool {
    for suf in TOKU_CONTRACTION_TAILS {
        if let Some(pre) = s.strip_suffix(suf)
            && (pre.is_empty() || is_decorative_prefix(pre))
        {
            return target_uses_te_oku(targets);
        }
    }
    for suf in DOKU_CONTRACTION_TAILS {
        if let Some(pre) = s.strip_suffix(suf)
            && (pre.is_empty() || is_decorative_prefix(pre))
        {
            return target_uses_de_oku(targets);
        }
    }
    false
}

fn has_toku_doku_contraction(s: &str) -> bool {
    for suf in TOKU_CONTRACTION_TAILS
        .iter()
        .chain(DOKU_CONTRACTION_TAILS.iter())
    {
        if let Some(pre) = s.strip_suffix(suf)
            && let Some(c) = pre.chars().next_back()
            && !is_decorative_prefix(pre)
        {
            let doku = suf.starts_with('ど');
            if doku {
                return c == 'ん';
            }
            return is_toku_contraction_stem_char(c);
        }
        // Also mid-string (emoji / longer answers).
        if s.contains(suf) && s.chars().count() > suf.chars().count() {
            let chars: Vec<char> = s.chars().collect();
            let suf_chars: Vec<char> = suf.chars().collect();
            if chars.len() < suf_chars.len() + 1 {
                continue;
            }
            for i in 0..=chars.len() - suf_chars.len() {
                if chars[i..i + suf_chars.len()] != suf_chars[..] {
                    continue;
                }
                if i == 0 {
                    continue;
                }
                let c = chars[i - 1];
                // Decorative run before a trailing contraction is handled as bare elsewhere.
                if i == chars.len() - suf_chars.len() {
                    let pre: String = chars[..i].iter().collect();
                    if is_decorative_prefix(&pre) {
                        continue;
                    }
                }
                let doku = suf.starts_with('ど');
                if doku && c == 'ん' {
                    return true;
                }
                if !doku && is_toku_contraction_stem_char(c) {
                    return true;
                }
            }
        }
    }
    false
}

fn is_missing_ni_before_koto_verb(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    let suru_card = targets.iter().any(|t| is_koto_ni_suru_target(t));
    let naru_card = targets.iter().any(|t| is_koto_ni_naru_target(t));
    if !suru_card && !naru_card {
        return false;
    }
    if has_koto_ni_suru_form(s) || has_koto_ni_naru_form(s) {
        return false;
    }
    // ×ことする / ×ことなる (dropped に)
    (suru_card
        && (s.contains("ことする")
            || s.contains("ことします")
            || s.contains("ことした")
            || s.contains("ことしました")
            || s.contains("ことしている")
            || s.contains("ことしています")))
        || (naru_card
            && (s.contains("ことなる")
                || s.contains("ことなります")
                || s.contains("ことなった")
                || s.contains("ことなりました")
                || s.contains("ことなっている")
                || s.contains("ことなっています")))
}

fn is_masu_before_koto_ni(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    let cares = targets
        .iter()
        .any(|t| is_koto_ni_suru_target(t) || is_koto_ni_naru_target(t));
    if !cares {
        return false;
    }
    s.contains("ますことにする")
        || s.contains("ますことにします")
        || s.contains("ますことにした")
        || s.contains("ますことにしました")
        || s.contains("ますことになる")
        || s.contains("ますことになります")
        || s.contains("ますことになった")
        || s.contains("ますことになりました")
        || s.contains("ますことにしている")
        || s.contains("ますことになっている")
}

fn is_suru_naru_swap(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    let t_suru = targets.iter().any(|t| is_koto_ni_suru_target(t));
    let t_naru = targets.iter().any(|t| is_koto_ni_naru_target(t));
    // Contrast cards may list both — do not hard-fail a swap there.
    if t_suru && t_naru {
        return false;
    }
    if t_suru && has_koto_ni_naru_form(s) && !has_koto_ni_suru_form(s) {
        return true;
    }
    if t_naru && has_koto_ni_suru_form(s) && !has_koto_ni_naru_form(s) {
        return true;
    }
    false
}

fn is_te_oku_te_aru_swap(norm_in: &str, targets: &[String]) -> bool {
    if !targets.iter().any(|t| is_te_oku_target(t)) {
        return false;
    }
    let s = strip_question_tail(norm_in);
    has_te_aru_form(s) && !has_te_oku_form(s)
}

fn is_wh_kadouka_error(norm_in: &str, targets: &[String]) -> bool {
    let s = strip_question_tail(norm_in);
    if !s.contains("かどうか") {
        return false;
    }
    // WH embed cards teach bare か (not かどうか).
    let bare_ka = targets.iter().any(|t| strip_question_tail(t) == "か");
    let kadouka = targets
        .iter()
        .any(|t| strip_question_tail(t).contains("かどうか"));
    if bare_ka && !kadouka {
        return true;
    }
    // Full-sentence ×何時かどうか / ×誰かどうか … (char-safe).
    if !targets.iter().any(|t| is_kadouka_target(t)) {
        return false;
    }
    let chars: Vec<char> = s.chars().collect();
    for wh in ["何時", "なんじ", "誰", "だれ", "どこ", "いつ", "何", "なに", "どうして"] {
        let whc: Vec<char> = wh.chars().collect();
        if chars.len() < whc.len() {
            continue;
        }
        for i in 0..=chars.len() - whc.len() {
            if chars[i..i + whc.len()] != whc[..] {
                continue;
            }
            let after: String = chars[i + whc.len()..].iter().collect();
            if after.starts_with("かどうか") {
                return true;
            }
        }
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
    if is_bad_volitional_formation(norm_in, targets) {
        return true;
    }
    if is_bad_volitional_inside_to_omou(norm_in, targets) {
        return true;
    }
    if is_unit13_yotei_structural(norm_in, targets) {
        return true;
    }
    if is_missing_te_before_oku(norm_in, targets)
        || is_missing_ni_before_koto_verb(norm_in, targets)
        || is_masu_before_koto_ni(norm_in, targets)
        || is_suru_naru_swap(norm_in, targets)
        || is_te_oku_te_aru_swap(norm_in, targets)
        || is_wh_kadouka_error(norm_in, targets)
    {
        return true;
    }
    false
}

fn try_yotei_no_yotei_frame_synonym(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets.iter().any(|t| is_yotei_target(t)) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    // Only Nの予定です ↔ Nの予定があります (both natural on noun frames).
    // Do NOT swap bare 予定です ↔ 予定があります on verb cards
    // (×電車は三時に着く予定があります is unnatural).
    let pairs = [
        ("の予定です", "の予定があります"),
        ("のよていです", "のよていがあります"),
        ("の予定だ", "の予定がある"),
        ("のよていだ", "のよていがある"),
    ];
    for t in targets {
        let tt = strip_question_tail(t);
        for &(a, b) in &pairs {
            if (s == a && tt == b) || (s == b && tt == a) {
                return Some((
                    "Almost! Also natural; this card practices Nの予定です.".into(),
                    "synonym",
                ));
            }
            if (s.ends_with(a) && tt.ends_with(b)) || (s.ends_with(b) && tt.ends_with(a)) {
                let s_pre = if s.ends_with(a) {
                    s.strip_suffix(a).unwrap_or("")
                } else {
                    s.strip_suffix(b).unwrap_or("")
                };
                let t_pre = if tt.ends_with(a) {
                    tt.strip_suffix(a).unwrap_or("")
                } else {
                    tt.strip_suffix(b).unwrap_or("")
                };
                if s_pre == t_pre {
                    return Some((
                        "Almost! Also natural; this card practices Nの予定です.".into(),
                        "synonym",
                    ));
                }
            }
        }
    }
    None
}

fn try_toku_doku_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets.iter().any(|t| is_te_oku_target(t)) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    if has_te_oku_form(s) {
        return None;
    }
    if !has_toku_doku_contraction(s) && !is_bare_toku_doku_for_targets(s, targets) {
        return None;
    }
    Some((
        "Almost! とく/どく is the colloquial contraction of ておく/でおく — use the full form on this card.".into(),
        "register",
    ))
}

fn try_bare_ka_on_kadouka_card(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let s = strip_question_tail(norm_in);
    let wants_kadouka = targets
        .iter()
        .any(|t| strip_question_tail(t).contains("かどうか"));
    if !wants_kadouka {
        return None;
    }
    // Bare か (yes/no embed without どう) → AlmostRight, not Correct.
    if s == "か" {
        return Some((
            "Almost! Yes/no embedded questions want かどうか — bare か is less explicit.".into(),
            "synonym",
        ));
    }
    None
}

fn is_i_row_masu_stem_char(c: char) -> bool {
    matches!(
        c,
        'い' | 'き' | 'し' | 'ち' | 'に' | 'ひ' | 'み' | 'り' | 'ぎ' | 'じ' | 'び' | 'ぴ'
    )
}

fn is_dict_form_ending_before_masu(c: char) -> bool {
    matches!(c, 'る' | 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む')
}

fn try_masu_kadouka_register(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !targets.iter().any(|t| is_kadouka_target(t)) {
        return None;
    }
    let s = strip_question_tail(norm_in);
    let marker = "ますかどうか";
    let Some(idx) = s.find(marker) else {
        return None;
    };
    let pre = &s[..idx];
    // Exactly ますかどうか (or decorative/emoji prefix only).
    let last_jp = pre
        .chars()
        .rev()
        .find(|c| is_kana_char(*c) || is_cjk_char(*c));
    match last_jp {
        None => {}
        // ×るますかどうか / dict-form + ます — not a polite-clause near-miss.
        Some(c) if is_dict_form_ending_before_masu(c) => return None,
        Some(c) if is_i_row_masu_stem_char(c) || is_cjk_char(c) => {}
        Some(_) => return None,
    }
    Some((
        "Almost! Keep the clause before か / かどうか in plain form (not ます).".into(),
        "register",
    ))
}

/// Unit 13 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
pub(super) fn try_unit13_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
) -> Option<(String, &'static str)> {
    if is_bad_volitional_formation(norm_in, targets)
        || is_bad_volitional_inside_to_omou(norm_in, targets)
        || is_odd_mashou_to_omou(norm_in, targets)
        || is_missing_te_before_oku(norm_in, targets)
        || is_missing_ni_before_koto_verb(norm_in, targets)
        || is_masu_before_koto_ni(norm_in, targets)
        || is_suru_naru_swap(norm_in, targets)
        || is_te_oku_te_aru_swap(norm_in, targets)
        || is_wh_kadouka_error(norm_in, targets)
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
    if let Some(r) = try_yotei_no_yotei_frame_synonym(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_toku_doku_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_bare_ka_on_kadouka_card(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_masu_kadouka_register(norm_in, targets) {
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
        assert_eq!(parse_volitional("待とう").unwrap().dict, "待つ");
        assert!(parse_volitional("ようだ").is_none());
        assert!(parse_volitional("ましょう").is_none());
        // Over-broad godan parse must not accept ありがとう as ありがつ.
        assert!(parse_volitional("ありがとう").is_none());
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
        // できよう is not a taught card, but must never be ×きよう.
        assert!(!is_bad_kuru_volitional(
            "できよう",
            &[super::super::normalize_jp("こよう")]
        ));
        assert!(!is_unit13_structural_error(
            &super::super::normalize_jp("できよう"),
            &[super::super::normalize_jp("こよう")],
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
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("食べるよう"),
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
    fn formation_errors_inside_to_omou_are_structural() {
        let kuru = vec![super::super::normalize_jp("来ようと思います")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("きようと思います"),
            &kuru,
            ""
        ));
        let ikou = vec![super::super::normalize_jp("行こうと思います")];
        for bad in [
            "行きようと思います",
            "行こううと思います",
            "行きますと思います",
        ] {
            assert!(
                is_unit13_structural_error(&super::super::normalize_jp(bad), &ikou, ""),
                "{bad} must be hard Incorrect"
            );
            assert!(
                try_unit13_near_miss(&super::super::normalize_jp(bad), &ikou, "").is_none(),
                "{bad} must not be AlmostRight"
            );
        }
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

        // す-row godan 話す must not be misread as Suru 〜し.
        let hanasou = vec![super::super::normalize_jp("話そう")];
        let (h2, cat2) = try_unit13_near_miss(
            &super::super::normalize_jp("話しましょう"),
            &hanasou,
            "(invitation)",
        )
        .expect("hanasu register");
        assert_eq!(cat2, "register");
        assert!(h2.contains("plain") || h2.contains("casual") || h2.contains("register"));
        let mashou = vec![super::super::normalize_jp("話しましょう")];
        let (_, cat3) = try_unit13_near_miss(
            &super::super::normalize_jp("話そう"),
            &mashou,
            "(invitation)",
        )
        .expect("reverse register");
        assert_eq!(cat3, "register");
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

        // Other verbs / sentences must not get the prediction hint.
        let tabeyou = vec![super::super::normalize_jp("食べようと思う")];
        assert!(try_unit13_near_miss(
            &super::super::normalize_jp("行くと思う"),
            &tabeyou,
            ""
        )
        .is_none());
        assert!(try_unit13_near_miss(
            &super::super::normalize_jp("雨が降ると思います"),
            &targets,
            ""
        )
        .is_none());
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
            "😀ておきます",
            "😀しとく",
            "😀とく",
            "😀ときます",
            "😀ことにしました",
            "😀ことになる",
            "😀かどうか",
            "😀行きますかどうか",
            "😀ますかどうか",
        ] {
            let n = super::super::normalize_jp(s);
            let _ = parse_volitional(&n);
            let _ = split_to_omou(&n);
            let _ = try_unit13_near_miss(&n, &["行こう".into()], "");
            let _ = is_unit13_structural_error(&n, &["行こう".into()], "");
            let _ = is_unit13_structural_error(&n, &["こよう".into()], "");
            let _ = is_unit13_structural_error(&n, &["ておきます".into()], "");
            let _ = try_unit13_near_miss(&n, &["ておきます".into()], "");
            let _ = is_unit13_structural_error(&n, &["ことにしました".into()], "");
            let _ = is_unit13_structural_error(&n, &["かどうか".into()], "");
            let _ = try_unit13_near_miss(&n, &["かどうか".into()], "");
        }
        // Bare contraction / masu-kadouka with emoji prefix still grade as near-miss.
        let teoku = vec![super::super::normalize_jp("ておきます")];
        assert_eq!(
            try_unit13_near_miss(&super::super::normalize_jp("😀とく"), &teoku, "")
                .map(|(_, c)| c),
            Some("register")
        );
        let kadouka = vec![super::super::normalize_jp("かどうか")];
        assert_eq!(
            try_unit13_near_miss(
                &super::super::normalize_jp("😀行きますかどうか"),
                &kadouka,
                ""
            )
            .map(|(_, c)| c),
            Some("register")
        );
    }

    #[test]
    fn part2_te_oku_structural_and_toku_near_miss() {
        let teoku = vec![super::super::normalize_jp("ておきます")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("しおきます"),
            &teoku,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("予約しおきます"),
            &teoku,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("開けてある"),
            &teoku,
            ""
        ));
        assert!(try_unit13_near_miss(
            &super::super::normalize_jp("しおきます"),
            &teoku,
            ""
        )
        .is_none());
        let (h, cat) = try_unit13_near_miss(
            &super::super::normalize_jp("しとく"),
            &teoku,
            "",
        )
        .expect("toku near-miss");
        assert_eq!(cat, "register");
        assert!(h.contains("とく") || h.contains("colloquial") || h.contains("ておく"));

        // Real card shape: jp_before holds the stem; learner types only the ending.
        for bare in ["とく", "ときます"] {
            let (h, cat) = try_unit13_near_miss(
                &super::super::normalize_jp(bare),
                &teoku,
                "",
            )
            .unwrap_or_else(|| panic!("bare {bare} near-miss"));
            assert_eq!(cat, "register", "{bare}");
            assert!(h.contains("とく") || h.contains("colloquial") || h.contains("ておく"));
        }
        let teoku_past = vec![super::super::normalize_jp("ておいた")];
        let (h, cat) = try_unit13_near_miss(
            &super::super::normalize_jp("といた"),
            &teoku_past,
            "",
        )
        .expect("bare といた on past te-oku");
        assert_eq!(cat, "register");
        assert!(h.contains("とく") || h.contains("colloquial") || h.contains("ておく"));

        // Whole-word ichidan contractions (stem + とく).
        for whole in ["調べとく", "食べとく", "開けとく"] {
            let (h, cat) = try_unit13_near_miss(
                &super::super::normalize_jp(whole),
                &teoku,
                "",
            )
            .unwrap_or_else(|| panic!("{whole} near-miss"));
            assert_eq!(cat, "register", "{whole}");
            assert!(h.contains("とく") || h.contains("colloquial") || h.contains("ておく"));
        }

        // Wrong voicing on a て card stays Incorrect (not AlmostRight).
        assert!(
            try_unit13_near_miss(&super::super::normalize_jp("どく"), &teoku, "").is_none(),
            "bare どく must not match ておく card"
        );
    }

    #[test]
    fn part2_koto_ni_structural_and_swap() {
        let suru = vec![super::super::normalize_jp("ことにしました")];
        let naru = vec![super::super::normalize_jp("ことになりました")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("ことしました"),
            &suru,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行くことする"),
            &suru,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行くことなる"),
            &naru,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行きますことにする"),
            &suru,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("行きますことになる"),
            &naru,
            ""
        ));
        // Swap is Incorrect, not AlmostRight.
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("ことになりました"),
            &suru,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("ことにしました"),
            &naru,
            ""
        ));
        assert!(try_unit13_near_miss(
            &super::super::normalize_jp("ことになりました"),
            &suru,
            ""
        )
        .is_none());
    }

    #[test]
    fn part2_kadouka_structural_and_near_miss() {
        let kadouka = vec![super::super::normalize_jp("かどうか")];
        let wh_ka = vec![super::super::normalize_jp("か")];
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("かどうか"),
            &wh_ka,
            ""
        ));
        assert!(is_unit13_structural_error(
            &super::super::normalize_jp("何時かどうか"),
            &wh_ka,
            ""
        ));
        let (h, cat) = try_unit13_near_miss(
            &super::super::normalize_jp("か"),
            &kadouka,
            "",
        )
        .expect("bare ka");
        assert_eq!(cat, "synonym");
        assert!(h.contains("かどうか") || h.contains("か"));
        let (h2, cat2) = try_unit13_near_miss(
            &super::super::normalize_jp("行きますかどうか"),
            &kadouka,
            "",
        )
        .expect("masu kadouka");
        assert_eq!(cat2, "register");
        assert!(h2.contains("plain") || h2.contains("ます"));

        // Malformed dict-form + ます must not get the polite-clause register hint.
        assert!(
            try_unit13_near_miss(
                &super::super::normalize_jp("るますかどうか"),
                &kadouka,
                ""
            )
            .is_none(),
            "るますかどうか must not be AlmostRight"
        );
        // Exact polite marker alone is still a register near-miss.
        let (h3, cat3) = try_unit13_near_miss(
            &super::super::normalize_jp("ますかどうか"),
            &kadouka,
            "",
        )
        .expect("exact ますかどうか");
        assert_eq!(cat3, "register");
        assert!(h3.contains("plain") || h3.contains("ます"));
    }
}
