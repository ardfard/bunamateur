//! Unit 11 grading: potential, ようになる, そう (appearance), てみる, し-listing,
//! and Unit 11 part 2 limits (だけ / しか / 一〜も / counters).
//!
//! Same contract as Unit 10: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone; the host must match a target. All
//! string surgery goes through `strip_suffix` / `find` / `char_indices` so
//! multibyte input (emoji, kana, kanji) can never be sliced mid-codepoint.

use super::{
    i_row_to_u, is_ichidan_ru_verb, is_plausible_ichidan_stem, is_te_form_boundary_error,
    register_hint_user_polite, u_row_to_i,
};
use crate::nlp::{
    is_godan_verb_dict, is_i_adjective_dict_form, is_ichidan_verb_dict, is_na_adjective_dict,
    is_non_i_adj_word,
};

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn drop_last_char(s: &str) -> &str {
    match s.char_indices().next_back() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

fn u_to_a(c: char) -> Option<char> {
    Some(match c {
        'う' => 'わ',
        'く' => 'か',
        'ぐ' => 'が',
        'す' => 'さ',
        'つ' => 'た',
        'ぬ' => 'な',
        'ぶ' => 'ば',
        'む' => 'ま',
        'る' => 'ら',
        _ => return None,
    })
}

fn u_to_e(c: char) -> Option<char> {
    Some(match c {
        'う' => 'え',
        'く' => 'け',
        'ぐ' => 'げ',
        'す' => 'せ',
        'つ' => 'て',
        'ぬ' => 'ね',
        'ぶ' => 'べ',
        'む' => 'め',
        'る' => 'れ',
        _ => return None,
    })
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

const PLAIN_VERB_ENDINGS: &[char] = &['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る'];

// ---------------------------------------------------------------------------
// Potential
// ---------------------------------------------------------------------------

/// Conjugation tails that attach to a potential stem (potential dict form = stem + る).
/// Longest first so ませんでした / なかった win over ません / た.
const POT_TAILS: &[&str] = &[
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

/// Potential-of-godan tails mapped onto a (wrong) godan-る stem like 読まる.
fn godan_ru_tail(tail: &str) -> Option<&'static str> {
    Some(match tail {
        "る" => "る",
        "ます" => "ります",
        "ません" => "りません",
        "ますか" => "りますか",
        "ませんか" => "りませんか",
        "ました" => "りました",
        "ましたか" => "りましたか",
        "ませんでした" => "りませんでした",
        "ない" => "らない",
        "なかった" => "らなかった",
        "なくて" => "らなくて",
        "た" => "った",
        "て" => "って",
        _ => return None,
    })
}

fn split_pot_tail(s: &str) -> Option<(&str, &'static str)> {
    POT_TAILS.iter().find_map(|&tail| {
        s.strip_suffix(tail)
            .filter(|stem| !stem.is_empty())
            .map(|stem| (stem, tail))
    })
}

/// Lexical e-stem verbs: 見える / 聞こえる look like godan potentials but are their own verbs.
const LEXICAL_E_STEMS: &[&str] = &["見え", "みえ", "聞こえ", "きこえ"];

/// (appearance-by-itself stem, able-to stem, hint). Same tail, same polarity.
const LEXICAL_POTENTIAL_PAIRS: &[(&str, &str, &str)] = &[
    (
        "見え",
        "見られ",
        "見える = visible on its own; 見られる = able to watch.",
    ),
    (
        "みえ",
        "みられ",
        "みえる = visible on its own; みられる = able to watch.",
    ),
    (
        "聞こえ",
        "聞け",
        "聞こえる = audible on its own; 聞ける = able to hear / listen.",
    ),
    (
        "きこえ",
        "きけ",
        "きこえる = audible on its own; きける = able to hear / listen.",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PotKind {
    /// 食べられ / 見られ (stem ends in られ, not 来)
    Ichidan,
    /// 来られ / こられ
    Kuru,
    /// できる (標準 potential of する)
    Dekiru,
    /// 見え / 聞こえ
    Lexical,
    /// 読め / 書け / 帰れ (e-row godan potential)
    Godan,
}

struct Pot<'a> {
    kind: PotKind,
    /// Everything before the conjugation tail; `stem + る` is the potential dictionary form.
    stem: &'a str,
    tail: &'static str,
}

fn parse_potential(target: &str) -> Option<Pot<'_>> {
    let (stem, tail) = split_pot_tail(target)?;
    if stem.ends_with("ことができ") {
        return None;
    }
    let kind = if let Some(head) = stem.strip_suffix("られ").filter(|h| !h.is_empty()) {
        if head.ends_with('来') || head.ends_with('こ') {
            PotKind::Kuru
        } else {
            PotKind::Ichidan
        }
    } else if stem.ends_with("でき") {
        PotKind::Dekiru
    } else if LEXICAL_E_STEMS.iter().any(|s| stem.ends_with(s)) {
        PotKind::Lexical
    } else {
        let c = last_char(stem).and_then(e_to_u)?;
        let base = format!("{}{c}", drop_last_char(stem));
        // 食べ+ませんか is an invitation (ichidan 食べる), not the potential 食べめる.
        if is_ichidan_verb_dict(&format!("{stem}る")) && !is_godan_verb_dict(&base) {
            return None;
        }
        PotKind::Godan
    };
    Some(Pot { kind, stem, tail })
}

/// Only grade as a potential card when the card's cue speaks of ability.
/// (`られ` / `え`-stem shapes also occur on non-potential cards.)
fn potential_hint(hint: &str) -> bool {
    hint.split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
        matches!(
            w.to_ascii_lowercase().as_str(),
            "can" | "cannot" | "able" | "unable"
        )
    })
}

/// Hard-wrong forms built from the target's own host: wrong-group (passive-shaped,
/// stem+れる), double potential, and 来る / する / 見える mis-formations.
fn wrong_potential_forms(p: &Pot<'_>) -> Vec<String> {
    let mut stems: Vec<String> = Vec::new();
    let mut forms: Vec<String> = Vec::new();
    match p.kind {
        PotKind::Ichidan => {
            let base = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            stems.push(format!("{base}られれ"));
            stems.push(format!("{base}れれ"));
        }
        PotKind::Kuru => {
            let head = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            let pre = drop_last_char(head);
            for s in [
                "きられ",
                "くられ",
                "こられれ",
                "来られれ",
                "これれ",
                "来れれ",
                "くれ",
            ] {
                stems.push(format!("{pre}{s}"));
            }
        }
        PotKind::Dekiru => {
            let pre = p.stem.strip_suffix("でき").unwrap_or(p.stem);
            for s in ["しれ", "すれ", "され", "できれ", "しられ", "できられ"] {
                stems.push(format!("{pre}{s}"));
            }
        }
        PotKind::Lexical => {
            stems.push(format!("{}られ", p.stem));
            stems.push(format!("{}れ", p.stem));
        }
        PotKind::Godan => {
            let Some(c) = last_char(p.stem).and_then(e_to_u) else {
                return forms;
            };
            let pre = drop_last_char(p.stem);
            let (Some(a), Some(e), Some(i)) = (u_to_a(c), u_to_e(c), u_row_to_i(c)) else {
                return forms;
            };
            stems.push(format!("{pre}{a}れ"));
            stems.push(format!("{pre}{e}れ"));
            stems.push(format!("{pre}{i}れ"));
            if let Some(ru) = godan_ru_tail(p.tail) {
                forms.push(format!("{pre}{a}{ru}"));
            }
        }
    }
    forms.extend(stems.into_iter().map(|s| format!("{s}{}", p.tail)));
    forms
}

pub(super) fn is_unit11_potential_form_error(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> bool {
    if !potential_hint(hint) {
        return false;
    }
    targets.iter().any(|t| {
        parse_potential(t).is_some_and(|p| wrong_potential_forms(&p).iter().any(|w| w == norm_in))
            || embedded_potential_wrong_forms(t)
                .iter()
                .any(|w| w == norm_in && !targets.contains(w))
    })
}

/// Plain-negative hosts of the verb behind a potential (読め → 読ま / 読み; 食べられ → 食べ).
/// Dropping the ability reading before なくなる changes the meaning, so these are wrong.
fn plain_negative_hosts(p: &Pot<'_>) -> Vec<String> {
    match p.kind {
        PotKind::Ichidan => p
            .stem
            .strip_suffix("られ")
            .map(|b| vec![b.to_string()])
            .unwrap_or_default(),
        PotKind::Kuru => p
            .stem
            .strip_suffix("られ")
            .map(|h| vec![h.to_string()])
            .unwrap_or_default(),
        PotKind::Dekiru => p
            .stem
            .strip_suffix("でき")
            .map(|pre| vec![format!("{pre}し")])
            .unwrap_or_default(),
        PotKind::Lexical => Vec::new(),
        PotKind::Godan => {
            let Some(c) = last_char(p.stem).and_then(e_to_u) else {
                return Vec::new();
            };
            let pre = drop_last_char(p.stem);
            [u_to_a(c), u_row_to_i(c)]
                .into_iter()
                .flatten()
                .map(|k| format!("{pre}{k}"))
                .collect()
        }
    }
}

/// Wrong inputs for a potential host embedded in a ようになる / なくなる target. The host
/// before ようにな is a potential dictionary form (書ける); before なくな it is the
/// potential-negative stem (読め + ない), so its wrong forms swap ない for なく.
fn embedded_potential_wrong_forms(target: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(idx) = target.find("ようにな") {
        let (host, rest) = target.split_at(idx);
        if let Some(p) = parse_potential(host) {
            out.extend(
                wrong_potential_forms(&p)
                    .into_iter()
                    .map(|w| format!("{w}{rest}")),
            );
        }
    }
    if let Some(idx) = target.find("なくな") {
        let (host, rest) = target.split_at(idx);
        if !host.is_empty()
            && let Some(p) = parse_potential(&format!("{host}ない"))
            && p.tail == "ない"
        {
            out.extend(
                wrong_potential_forms(&p)
                    .into_iter()
                    .filter_map(|w| w.strip_suffix("ない").map(|stem| format!("{stem}{rest}"))),
            );
            out.extend(
                plain_negative_hosts(&p)
                    .into_iter()
                    .map(|h| format!("{h}{rest}")),
            );
        }
    }
    out
}

/// ら抜き: 見れる for 見られる, これる for こられる. Ichidan / 来る potentials only.
fn ra_nuki_hint(norm_in: &str, targets: &[String]) -> Option<String> {
    targets.iter().find_map(|t| {
        let p = parse_potential(t)?;
        if !matches!(p.kind, PotKind::Ichidan | PotKind::Kuru) {
            return None;
        }
        let base = p.stem.strip_suffix("られ")?;
        let candidate = format!("{base}れ{}", p.tail);
        (candidate == norm_in).then(|| {
            format!(
                "{base}れる is common in casual speech (ら抜き), but the standard form is {base}られる."
            )
        })
    })
}

/// Dictionary forms of the verb behind a potential target (読める → 読む).
fn potential_base_dicts(p: &Pot<'_>) -> Vec<String> {
    match p.kind {
        PotKind::Ichidan => p
            .stem
            .strip_suffix("られ")
            .map(|b| vec![format!("{b}る")])
            .unwrap_or_default(),
        PotKind::Kuru => {
            let head = p.stem.strip_suffix("られ").unwrap_or(p.stem);
            let pre = drop_last_char(head);
            if head.ends_with('来') {
                vec![format!("{pre}来る")]
            } else {
                vec![format!("{pre}くる"), format!("{pre}来る")]
            }
        }
        PotKind::Dekiru => match p.stem.strip_suffix("でき") {
            Some(pre) if !pre.is_empty() => vec![format!("{pre}する")],
            _ => Vec::new(),
        },
        PotKind::Lexical => Vec::new(),
        PotKind::Godan => {
            let Some(c) = last_char(p.stem).and_then(e_to_u) else {
                return Vec::new();
            };
            vec![format!("{}{c}", drop_last_char(p.stem))]
        }
    }
}

fn base_is_ichidan(dict: &str) -> bool {
    if is_godan_verb_dict(dict) && !is_ichidan_verb_dict(dict) {
        return false;
    }
    is_ichidan_verb_dict(dict) || is_ichidan_ru_verb(dict)
}

/// Potential stems (`stem + tail` is a conjugated potential) of a dictionary-form verb.
fn potential_stems_of_dict(dict: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(pre) = dict.strip_suffix("来る") {
        out.push(format!("{pre}来られ"));
        out.push(format!("{pre}こられ"));
    } else if let Some(pre) = dict.strip_suffix("くる") {
        out.push(format!("{pre}こられ"));
    } else if let Some(pre) = dict.strip_suffix("する") {
        out.push(format!("{pre}でき"));
    } else if let Some(pre) = dict.strip_suffix('る') {
        if pre.is_empty() {
            return out;
        }
        if !is_godan_verb_dict(dict) && !is_ichidan_verb_dict(dict) {
            // Unlisted verb (にぎる): could be either group, so accept both stems.
            out.push(format!("{pre}られ"));
            out.push(format!("{pre}れ"));
        } else if base_is_ichidan(dict) {
            out.push(format!("{pre}られ"));
        } else {
            out.push(format!("{pre}れ"));
        }
    } else if let Some(e) = last_char(dict).and_then(u_to_e) {
        out.push(format!("{}{e}", drop_last_char(dict)));
    }
    out
}

fn koto_ga_dekiru_base(target: &str) -> Option<(&str, &'static str)> {
    let (stem, tail) = split_pot_tail(target)?;
    let base = stem.strip_suffix("ことができ").filter(|b| !b.is_empty())?;
    Some((base, tail))
}

/// 読む + ことができます ↔ 読めます (same verb, same polarity / tense / politeness).
fn koto_potential_hint(norm_in: &str, targets: &[String], hint: &str) -> Option<String> {
    let primary = targets.first()?;
    if potential_hint(hint) {
        for t in targets {
            let Some(p) = parse_potential(t) else {
                continue;
            };
            for dict in potential_base_dicts(&p) {
                if norm_in == format!("{dict}ことができ{}", p.tail) {
                    return Some(format!(
                        "Same meaning; this card wants the potential form ({primary})."
                    ));
                }
            }
        }
    }
    for t in targets {
        let Some((base, tail)) = koto_ga_dekiru_base(t) else {
            continue;
        };
        if potential_stems_of_dict(base)
            .iter()
            .any(|stem| norm_in == format!("{stem}{tail}"))
        {
            return Some(format!(
                "Same meaning; this card wants the ことができる form ({primary})."
            ));
        }
    }
    None
}

/// 見える ↔ 見られる, 聞こえる ↔ 聞ける: different meanings, same shape.
fn lexical_potential_hint(norm_in: &str, targets: &[String], hint: &str) -> Option<String> {
    if !potential_hint(hint) {
        return None;
    }
    targets.iter().find_map(|t| {
        let (stem, tail) = split_pot_tail(t)?;
        LEXICAL_POTENTIAL_PAIRS.iter().find_map(|&(a, b, hint)| {
            let partner = if let Some(head) = stem.strip_suffix(a) {
                format!("{head}{b}{tail}")
            } else {
                let head = stem.strip_suffix(b)?;
                format!("{head}{a}{tail}")
            };
            (partner == norm_in).then(|| hint.to_string())
        })
    })
}

// ---------------------------------------------------------------------------
// ようになる
// ---------------------------------------------------------------------------

fn you_ni_naru_host_is_invalid(host: &str) -> bool {
    if host.ends_with("ます") || host.ends_with("ません") || host.ends_with("ました") {
        return true;
    }
    if host.ends_with("ない") {
        return false;
    }
    !last_char(host).is_some_and(|c| PLAIN_VERB_ENDINGS.contains(&c))
}

pub(super) fn is_unit11_you_ni_naru_error(norm_in: &str, targets: &[String]) -> bool {
    let youni_targets: Vec<&String> = targets.iter().filter(|t| t.contains("ようにな")).collect();
    if youni_targets.is_empty() {
        return false;
    }
    for t in &youni_targets {
        // ×ようなる (missing に) / ×になる (missing よう)
        let missing_ni = t.replacen("ようにな", "ような", 1);
        let missing_you = t.replacen("ようにな", "にな", 1);
        if norm_in == missing_ni || norm_in == missing_you {
            return true;
        }
    }
    // ×書けますようになる / ×上手ようになる: host before ようになる must be a plain verb.
    if let Some(idx) = norm_in.find("ようにな") {
        let host = &norm_in[..idx];
        if !host.is_empty() && you_ni_naru_host_is_invalid(host) {
            return true;
        }
    }
    false
}

/// 読めない+ようになりました ↔ 読めなくなりました (same host): synonym, not wrong.
fn you_ni_naru_nakunaru_hint(norm_in: &str, targets: &[String]) -> Option<String> {
    targets.iter().find_map(|t| {
        let idx = t.find("なくな")?;
        let host = &t[..idx];
        let rest = &t[idx + "なくな".len()..];
        if host.is_empty() || rest.is_empty() {
            return None;
        }
        (norm_in == format!("{host}ないようにな{rest}"))
            .then(|| format!("なくな{rest} is the usual way to say this."))
    })
}

// ---------------------------------------------------------------------------
// そう (appearance ↔ hearsay)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum SouTail {
    Bare,
    Attributive,
    Adverbial,
    Predicate,
}

fn classify_sou_tail(tail: &str) -> SouTail {
    match tail {
        "" => SouTail::Bare,
        "な" => SouTail::Attributive,
        "に" => SouTail::Adverbial,
        _ => SouTail::Predicate,
    }
}

fn is_connector(c: SouTail) -> bool {
    matches!(c, SouTail::Attributive | SouTail::Adverbial)
}

fn split_sou(s: &str) -> Option<(&str, &str)> {
    let idx = s.find("そう")?;
    Some((&s[..idx], &s[idx + "そう".len()..]))
}

fn norm_predicate_tail(tail: &str) -> String {
    match tail.strip_prefix("です") {
        Some(rest) => format!("だ{rest}"),
        None => tail.to_string(),
    }
}

fn sou_tails_compatible(a: &str, b: &str) -> bool {
    a.is_empty() || b.is_empty() || norm_predicate_tail(a) == norm_predicate_tail(b)
}

/// A host that already looks like a plain (hearsay-attachable) form. On an appearance
/// card a bare stem (さむ, ふる, しんせつ) only counts when it is a verb; a hearsay card
/// has already committed to the plain reading, so any verb-ending host counts.
fn is_plain_form_host(h: &str, hearsay_card: bool) -> bool {
    h == "いい"
        || h == "よい"
        || h.ends_with("ない")
        || h.ends_with('だ')
        || (last_char(h).is_some_and(|c| PLAIN_VERB_ENDINGS.contains(&c))
            && (hearsay_card
                || ((is_godan_verb_dict(h) || is_ichidan_verb_dict(h))
                    && !is_i_adjective_dict_form(&format!("{h}い"))
                    && !is_na_adjective_dict(h))))
        || is_i_adjective_dict_form(h)
}

/// Plain forms a stem-host (おいし / 降り / よさ) would take before hearsay そうだ.
fn hearsay_hosts(stem_host: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(p) = stem_host.strip_suffix("よさ") {
        push(format!("{p}いい"));
        push(format!("{p}よい"));
        return out;
    }
    if let Some(p) = stem_host.strip_suffix("なさ") {
        push(format!("{p}ない"));
        return out;
    }
    let adj = format!("{stem_host}い");
    if is_i_adjective_dict_form(&adj) {
        push(adj);
    }
    if let Some(last) = last_char(stem_host) {
        let pre = drop_last_char(stem_host);
        if let Some(u) = i_row_to_u(last) {
            let godan = format!("{pre}{u}");
            let ichidan = format!("{stem_host}る");
            if last == 'し' && !is_godan_verb_dict(&godan) {
                push(format!("{pre}する"));
            } else if is_godan_verb_dict(&godan) {
                push(godan);
            } else if is_ichidan_verb_dict(&ichidan) || is_plausible_ichidan_stem(stem_host) {
                push(ichidan);
            } else {
                push(godan);
            }
        } else if e_to_u(last).is_some() {
            push(format!("{stem_host}る"));
        } else {
            let ichidan = format!("{stem_host}る");
            if is_ichidan_verb_dict(&ichidan) {
                push(ichidan);
            }
        }
    }
    if is_non_i_adj_word(stem_host) {
        push(format!("{stem_host}だ"));
    }
    out
}

/// Stem-hosts (おいし / 降り / よさ) that a plain-form host (おいしい / 降る / いい) yields.
fn appearance_hosts(plain_host: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(stem) = plain_host.strip_suffix('だ') {
        // な-adj only: 静かだ → 静か. Nouns (学生だ) have no 'looks like' reading.
        if is_na_adjective_dict(stem) {
            push(stem.to_string());
        }
        return out;
    }
    if let Some(p) = plain_host
        .strip_suffix("いい")
        .or_else(|| plain_host.strip_suffix("よい"))
    {
        push(format!("{p}よさ"));
        return out;
    }
    if let Some(p) = plain_host.strip_suffix("ない") {
        push(format!("{p}なさ"));
        return out;
    }
    if plain_host.ends_with('い') && is_i_adjective_dict_form(plain_host) {
        push(drop_last_char(plain_host).to_string());
        return out;
    }
    if let Some(pre) = plain_host.strip_suffix("来る") {
        push(format!("{pre}来"));
    } else if let Some(pre) = plain_host.strip_suffix("くる") {
        push(format!("{pre}き"));
    } else if let Some(pre) = plain_host.strip_suffix("する") {
        push(format!("{pre}し"));
    } else if let Some(pre) = plain_host.strip_suffix('る') {
        if !pre.is_empty() {
            if base_is_ichidan(plain_host) {
                push(pre.to_string());
            } else if let Some(i) = u_row_to_i('る') {
                push(format!("{pre}{i}"));
            }
        }
    } else if let Some(last) = last_char(plain_host)
        && let Some(i) = u_row_to_i(last)
    {
        push(format!("{}{i}", drop_last_char(plain_host)));
    }
    out
}

fn hearsay_hint(input_host: &str, stem_host: &str) -> String {
    let lead = format!("{input_host}そう means 'I hear that…'.");
    if stem_host.ends_with("よさ") || stem_host.ends_with("なさ") {
        format!("{lead} For 'looks …', use {stem_host}そう ({input_host}→{stem_host}そう).")
    } else if input_host.ends_with('い') && is_i_adjective_dict_form(input_host) {
        format!("{lead} For 'looks …', drop い: {stem_host}そう.")
    } else if input_host.ends_with('だ') && is_na_adjective_dict(stem_host) {
        format!("{lead} For 'looks …', drop だ: {stem_host}そう.")
    } else {
        format!("{lead} For 'looks about to …', use the stem: {stem_host}そう.")
    }
}

fn appearance_hint(input_host: &str, plain_host: &str) -> String {
    format!(
        "{input_host}そう means 'looks like …'. For 'I hear that…', keep the plain form: {plain_host}そう."
    )
}

enum SouVerdict {
    Neutral,
    /// Host matches no known shape for this target. Says nothing alone, but does not
    /// veto another target's `Incorrect` (alt readings: 降り / ふり).
    Unlisted,
    Incorrect,
    Synonym(String),
}

/// `None` = this target is not a そう form (or input isn't), so it says nothing.
fn sou_verdict(norm_in: &str, target: &str, hearsay_card: bool) -> Option<SouVerdict> {
    let (ih, it) = split_sou(norm_in)?;
    let (th, tt) = split_sou(target)?;
    let ic = classify_sou_tail(it);
    let tc = classify_sou_tail(tt);

    if ih == th {
        // Connector must fit jp_after: そうな ↔ そうに ↔ そうだ are never typos of each other.
        if ic != tc && (is_connector(ic) || is_connector(tc)) {
            return Some(SouVerdict::Incorrect);
        }
        return Some(SouVerdict::Neutral);
    }
    if th.is_empty() {
        // Host outside the blank. A retyped plain い-adj い (×高いそうな) before a connector.
        if ih == "い" && (is_connector(ic) || is_connector(tc)) {
            return Some(SouVerdict::Incorrect);
        }
        // ×なそうです / ×さそうです / ×くそうです: nothing but い can follow an い-adj stem here.
        if matches!(ih, "な" | "さ" | "く") {
            return Some(SouVerdict::Incorrect);
        }
        // 優し|いそうです: keeping the い turns 'looks kind' into hearsay. Only on a card
        // that cues appearance; on a hearsay card a stray い is just a typo.
        if ih == "い" && !hearsay_card {
            if !sou_tails_compatible(it, tt) {
                return Some(SouVerdict::Incorrect);
            }
            return Some(SouVerdict::Synonym(
                "Keeping い makes it hearsay ('I hear that…'). For 'looks …', drop い: …そう."
                    .to_string(),
            ));
        }
        return Some(SouVerdict::Neutral);
    }
    if ih.is_empty() {
        return Some(SouVerdict::Neutral);
    }

    if is_plain_form_host(th, hearsay_card) {
        // Hearsay card; appearance reading of the same host is a synonym near-miss.
        if appearance_hosts(th).iter().any(|a| a == ih)
            && !is_connector(ic)
            && !is_connector(tc)
            && sou_tails_compatible(it, tt)
        {
            return Some(SouVerdict::Synonym(appearance_hint(ih, th)));
        }
        return Some(SouVerdict::Neutral);
    }

    // Appearance card: stem-host.
    if hearsay_hosts(th).iter().any(|h| h == ih) {
        if is_connector(ic) || is_connector(tc) {
            // ×おいしいそうな / ×高いそうに: plain form never takes an appearance connector.
            return Some(SouVerdict::Incorrect);
        }
        if sou_tails_compatible(it, tt) {
            return Some(SouVerdict::Synonym(hearsay_hint(ih, th)));
        }
        return Some(SouVerdict::Neutral);
    }
    // ×よそう / ×いさそう / ×なそう / ×おいしさそう / ×降りるそう / ×静かなそう
    if bad_hearsay_hosts(th).iter().any(|b| b == ih) {
        return Some(SouVerdict::Incorrect);
    }
    Some(SouVerdict::Unlisted)
}

/// Mis-built hosts for a stem-host target. Anything not listed here may be a typo or a
/// kanji/kana variant, so only these hard-fail.
fn bad_hearsay_hosts(th: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(p) = th.strip_suffix("よさ") {
        for s in ["よ", "良", "いさ", "いいさ", "よいさ", "良いさ"] {
            push(format!("{p}{s}"));
        }
    }
    if let Some(p) = th.strip_suffix("なさ") {
        for s in ["な", "ないさ"] {
            push(format!("{p}{s}"));
        }
    }
    if is_i_adjective_dict_form(&format!("{th}い")) {
        push(format!("{th}さ"));
        push(format!("{th}く"));
    }
    if is_na_adjective_dict(th) {
        push(format!("{th}な"));
    }
    if last_char(th).and_then(i_row_to_u).is_some() {
        if !hearsay_hosts(th).contains(&format!("{th}る")) {
            push(format!("{th}る"));
        }
        push(format!("{th}さ"));
    }
    out
}

enum SouCombined {
    None,
    Incorrect,
    Synonym(String),
}

fn sou_combined(norm_in: &str, targets: &[String], hearsay_card: bool) -> SouCombined {
    let mut incorrect = false;
    let mut neutral = false;
    let mut synonym: Option<String> = None;
    for t in targets {
        match sou_verdict(norm_in, t, hearsay_card) {
            Some(SouVerdict::Synonym(h)) => {
                synonym.get_or_insert(h);
            }
            Some(SouVerdict::Incorrect) => incorrect = true,
            Some(SouVerdict::Neutral) => neutral = true,
            Some(SouVerdict::Unlisted) | None => {}
        }
    }
    if let Some(h) = synonym {
        SouCombined::Synonym(h)
    } else if neutral || !incorrect {
        SouCombined::None
    } else {
        SouCombined::Incorrect
    }
}

/// Hearsay cards cue 'hear' / 'heard' / 'hearsay'; appearance cards cue 'looks'.
fn hearsay_cue(hint: &str) -> bool {
    hint.to_ascii_lowercase().contains("hear")
}

pub(super) fn is_unit11_sou_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    matches!(
        sou_combined(norm_in, targets, hearsay_cue(hint)),
        SouCombined::Incorrect
    )
}

// ---------------------------------------------------------------------------
// てみる
// ---------------------------------------------------------------------------

/// ×行きてみます / ×読んてみます / ×書くてみます: the て-form before みる must be well formed.
/// Reuses the て-form boundary guard on `host + て`, so the tail after て must match the card.
pub(super) fn is_unit11_te_miru_error(norm_in: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| {
        let Some(idx) = t.find("てみ").or_else(|| t.find("でみ")) else {
            return false;
        };
        let te_end = idx + "て".len();
        let (t_te, tail) = t.split_at(te_end);
        norm_in
            .strip_suffix(tail)
            .is_some_and(|in_te| is_te_form_boundary_error(in_te, t_te))
    })
}

/// 食べて見ます for 食べてみます: helper みる is hiragana.
fn te_miru_kanji_hint(norm_in: &str, targets: &[String]) -> Option<String> {
    targets.iter().find_map(|t| {
        let swapped = if t.contains("てみ") {
            t.replacen("てみ", "て見", 1)
        } else if t.contains("でみ") {
            t.replacen("でみ", "で見", 1)
        } else {
            return None;
        };
        (swapped == norm_in).then(|| "As a helper verb, みる is written in hiragana.".to_string())
    })
}

// ---------------------------------------------------------------------------
// し (listing)
// ---------------------------------------------------------------------------

pub(super) fn is_unit11_shi_listing_error(norm_in: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| {
        if let Some(host) = t.strip_suffix("だし") {
            // ×静かし / ×静かなし after a noun / な-adj host.
            return norm_in == format!("{host}し") || norm_in == format!("{host}なし");
        }
        if let Some(host) = t.strip_suffix("ですし") {
            return norm_in == format!("{host}し") || norm_in == format!("{host}なし");
        }
        if let Some(host) = t
            .strip_suffix('し')
            .filter(|h| !h.ends_with("だ") && !h.ends_with("です"))
        {
            // ×高いだし: い-adj / verb hosts attach し directly.
            return norm_in == format!("{host}だし");
        }
        false
    })
}

/// 静かだし ↔ 静かですし (register). Host must match the target.
fn shi_register_hint(norm_in: &str, targets: &[String]) -> Option<String> {
    targets.iter().find_map(|t| {
        if let Some(host) = t.strip_suffix("だし")
            && norm_in == format!("{host}ですし")
        {
            return Some(register_hint_user_polite(true));
        }
        if let Some(host) = t.strip_suffix("ですし")
            && norm_in == format!("{host}だし")
        {
            return Some(register_hint_user_polite(false));
        }
        None
    })
}

// ---------------------------------------------------------------------------
// Unit 11 part 2: だけ / しか / 一〜も limits
// ---------------------------------------------------------------------------

fn hint_has_shika_cue(hint: &str) -> bool {
    hint.contains("しか") || hint.to_ascii_lowercase().contains("nothing but")
}

fn hint_has_dake_cue(hint: &str) -> bool {
    hint.contains("だけ")
        || hint.to_ascii_lowercase().contains("(only, neutral)")
        || hint.to_ascii_lowercase().contains("only, neutral")
}

fn is_shika_card(targets: &[String], hint: &str) -> bool {
    targets.iter().any(|t| t.contains("しか")) || hint_has_shika_cue(hint)
}

fn is_dake_card(targets: &[String], hint: &str) -> bool {
    targets.iter().any(|t| t.contains("だけ")) || hint_has_dake_cue(hint)
}

fn is_ichi_x_mo_card(targets: &[String], hint: &str) -> bool {
    // 何回も + affirmative is grammatical — do NOT include it here.
    const MARKERS: &[&str] = &["一回も", "一人も", "一度も"];
    MARKERS
        .iter()
        .any(|m| targets.iter().any(|t| t.contains(m)) || hint.contains(m))
}

fn looks_negative_predicate(s: &str) -> bool {
    s.ends_with("ませんでした")
        || s.ends_with("ません")
        || s.ends_with("なかった")
        || s.ends_with("ないです")
        || (s.ends_with("ない") && !s.ends_with("なさい"))
}

/// Affirmative where the target is negative via shared `POLARITY_PAIRS`
/// (must hard-fail on しか / 一回も cards instead of polarity AlmostRight).
fn is_affirmative_polarity_of(norm_in: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| looks_negative_predicate(t))
        && super::try_pair_transform(norm_in, targets, super::POLARITY_PAIRS) == Some(true)
}

fn replace_first_str(haystack: &str, from: &str, to: &str) -> Option<String> {
    let idx = haystack.find(from)?;
    let mut out = String::with_capacity(haystack.len() - from.len() + to.len());
    out.push_str(&haystack[..idx]);
    out.push_str(to);
    out.push_str(&haystack[idx + from.len()..]);
    Some(out)
}

fn swap_dake_shika(s: &str) -> Option<String> {
    if s.contains("だけ") && !s.contains("しか") {
        return replace_first_str(s, "だけ", "しか");
    }
    if s.contains("しか") && !s.contains("だけ") {
        return replace_first_str(s, "しか", "だけ");
    }
    None
}

/// しかありません ↔ だけあります (contrast existence pair).
fn is_shika_dake_existence_swap(norm_in: &str, target: &str) -> bool {
    matches!(
        (norm_in, target),
        ("しかありません", "だけあります")
            | ("だけあります", "しかありません")
            | ("しかない", "だけある")
            | ("だけある", "しかない")
    ) || {
        // Same host prefix: 千円しかありません ↔ 千円だけあります
        if let Some(stem) = target.strip_suffix("しかありません")
            && norm_in == format!("{stem}だけあります")
        {
            true
        } else if let Some(stem) = target.strip_suffix("だけあります")
            && norm_in == format!("{stem}しかありません")
        {
            true
        } else {
            false
        }
    }
}

/// Kana 〜かい reading → kanji numeral + 回 (for embedded misreading fixes).
fn kai_kana_to_kanji(kana: &str) -> Option<&'static str> {
    Some(match kana {
        "いっかい" => "一回",
        "にかい" => "二回",
        "さんかい" => "三回",
        "よんかい" => "四回",
        "ごかい" => "五回",
        "ろっかい" => "六回",
        "ななかい" => "七回",
        "はっかい" | "はちかい" => "八回",
        "きゅうかい" => "九回",
        "じゅっかい" | "じっかい" => "十回",
        _ => return None,
    })
}

/// If `norm_in` contains a wrong 回 reading from `known_incorrect` (correct ends in かい)
/// and replacing the first occurrence with the correct kana or its kanji form yields a
/// target, that is hard Incorrect (not typo AlmostRight). Stays in sync with
/// `content/known_incorrect.json` (includes にっかい → にかい).
fn has_embedded_kai_misreading(norm_in: &str, targets: &[String]) -> bool {
    for (wrong, correct) in super::known_incorrect_pairs() {
        if !correct.ends_with("かい") || !norm_in.contains(wrong.as_str()) {
            continue;
        }
        let mut rights = vec![correct.as_str()];
        if let Some(kanji) = kai_kana_to_kanji(correct) {
            rights.push(kanji);
        }
        for right in rights {
            if let Some(fixed) = replace_first_str(norm_in, wrong, right)
                && targets.iter().any(|t| t == &fixed)
            {
                return true;
            }
        }
    }
    false
}

/// 何度も ↔ 何回も (same "many times" meaning). Card practises 回, so synonym AlmostRight.
fn nando_mo_synonym_hint(norm_in: &str, targets: &[String]) -> Option<String> {
    for t in targets {
        if !t.contains("何回も") && !t.contains("なんかいも") {
            continue;
        }
        let swapped = if t.contains("何回も") {
            t.replacen("何回も", "何度も", 1)
        } else {
            t.replacen("なんかいも", "なんども", 1)
        };
        if norm_in == swapped {
            return Some(
                "何度も also means 'many times'. This card practises 回: 何回も.".to_string(),
            );
        }
    }
    None
}

/// Hard-`Incorrect` limit mistakes that must beat polarity AlmostRight.
pub(super) fn is_unit11_limits_structural_error(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> bool {
    // ×をしか / ×をだけ against particle-blank しか / だけ.
    if matches!(norm_in, "をしか" | "をだけ") && targets.iter().any(|t| t == "しか" || t == "だけ")
    {
        return true;
    }

    // Particle-blank meaning swap: だけ ↔ しか.
    if targets.iter().any(|t| t == "だけ") && norm_in == "しか" {
        return true;
    }
    if targets.iter().any(|t| t == "しか") && norm_in == "だけ" {
        return true;
    }

    // Contrast existence: しかありません ↔ だけあります.
    if targets
        .iter()
        .any(|t| is_shika_dake_existence_swap(norm_in, t))
    {
        return true;
    }

    // Longer answer strings that only differ by だけ↔しか on a limits card.
    if (is_dake_card(targets, hint) || is_shika_card(targets, hint))
        && targets
            .iter()
            .any(|t| swap_dake_shika(t).is_some_and(|swapped| swapped == norm_in))
    {
        return true;
    }

    // Wrong 回 reading embedded in a longer answer (いちかいも行った… etc.).
    if has_embedded_kai_misreading(norm_in, targets) {
        return true;
    }

    // しか card: affirmative verb where the target is negative → hard Incorrect
    // (must not become polarity AlmostRight).
    if is_shika_card(targets, hint) && is_affirmative_polarity_of(norm_in, targets) {
        return true;
    }

    // 一回も / 一人も / 一度も + affirmative vs a negative target.
    // 何回も + affirmative stays Correct (not covered by is_ichi_x_mo_card).
    if is_ichi_x_mo_card(targets, hint) && is_affirmative_polarity_of(norm_in, targets) {
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// Entry points used by grade_answer
// ---------------------------------------------------------------------------

/// Unit 11 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit11_structural_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    is_unit11_potential_form_error(norm_in, targets, hint)
        || is_unit11_you_ni_naru_error(norm_in, targets)
        || is_unit11_sou_error(norm_in, targets, hint)
        || is_unit11_te_miru_error(norm_in, targets)
        || is_unit11_shi_listing_error(norm_in, targets)
        || is_unit11_limits_structural_error(norm_in, targets, hint)
}

/// Unit 11 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
pub(super) fn try_unit11_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<(String, &'static str)> {
    if potential_hint(hint)
        && let Some(h) = ra_nuki_hint(norm_in, targets)
    {
        return Some((h, "register"));
    }
    if let Some(h) = koto_potential_hint(norm_in, targets, hint) {
        return Some((h, "synonym"));
    }
    if let Some(h) = lexical_potential_hint(norm_in, targets, hint) {
        return Some((h, "synonym"));
    }
    if let Some(h) = you_ni_naru_nakunaru_hint(norm_in, targets) {
        return Some((h, "synonym"));
    }
    if let SouCombined::Synonym(h) = sou_combined(norm_in, targets, hearsay_cue(hint)) {
        return Some((h, "synonym"));
    }
    if let Some(h) = te_miru_kanji_hint(norm_in, targets) {
        return Some((h, "typo"));
    }
    if let Some(h) = shi_register_hint(norm_in, targets) {
        return Some((h, "register"));
    }
    if let Some(h) = nando_mo_synonym_hint(norm_in, targets) {
        return Some((h, "synonym"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(target: &str) -> Option<PotKind> {
        parse_potential(target).map(|p| p.kind)
    }

    #[test]
    fn parse_potential_skips_ichidan_invitations() {
        assert_eq!(kind("食べませんか"), None);
        assert_eq!(kind("読めます"), Some(PotKind::Godan));
        assert_eq!(kind("帰れますか"), Some(PotKind::Godan));
        assert_eq!(kind("切れます"), Some(PotKind::Godan));
    }

    #[test]
    fn limits_helpers_are_multibyte_safe_with_emoji_hosts() {
        let targets = vec!["飲みません".into()];
        assert!(is_unit11_limits_structural_error(
            "飲みます",
            &targets,
            "nothing but"
        ));
        assert!(is_unit11_limits_structural_error(
            "しか",
            &["だけ".into()],
            "(only, neutral)"
        ));
        assert!(is_unit11_limits_structural_error(
            "だけ",
            &["しか".into()],
            "しか / nothing but"
        ));
        assert!(is_unit11_limits_structural_error(
            "をしか",
            &["しか".into()],
            "particle"
        ));
        assert!(is_unit11_limits_structural_error(
            "をだけ",
            &["だけ".into()],
            "particle"
        ));
        assert!(is_unit11_limits_structural_error(
            "一回も行ったことがあります",
            &["一回も行ったことがありません".into()],
            "一回も"
        ));
        assert!(has_embedded_kai_misreading(
            "いちかいも行ったことがありません",
            &["一回も行ったことがありません".into()]
        ));
        // C4: にっかい from known_incorrect is covered (no dedicated 二回も seed card).
        assert!(has_embedded_kai_misreading(
            "にっかいも見ました",
            &["二回も見ました".into()]
        ));
        assert!(has_embedded_kai_misreading(
            "にっかいもみました",
            &["にかいもみました".into()]
        ));
        // Emoji-prefixed / emoji-hosted strings must not panic mid-codepoint.
        for junk in [
            "😀",
            "😀しか",
            "しか😀",
            "😀だけ",
            "を😀しか",
            "一回も😀",
            "いち😀かい",
        ] {
            let _ = is_unit11_limits_structural_error(junk, &targets, "nothing but");
            let _ = is_unit11_limits_structural_error(
                junk,
                &["😀しか".into(), "😀だけ".into()],
                "😀nothing but",
            );
            let _ = swap_dake_shika(junk);
            let _ = is_affirmative_polarity_of(junk, &["😀飲みません".into()]);
            let _ = looks_negative_predicate(junk);
            let _ = has_embedded_kai_misreading(junk, &["いっかい".into()]);
            let _ = nando_mo_synonym_hint(junk, &["何回も".into()]);
        }
        assert_eq!(swap_dake_shika("😀水だけ"), Some("😀水しか".to_string()));
        assert_eq!(swap_dake_shika("😀水しか"), Some("😀水だけ".to_string()));
    }

    #[test]
    fn limits_polarity_pairs_catch_missed_affirmatives() {
        // C10: polarity pairs that used to AlmostRight must hard-fail structurally.
        for (input, target, hint) in [
            (
                "ひらがなしか読むことができる",
                "ひらがなしか読むことができない",
                "しか / nothing but",
            ),
            ("水しか飲みたい", "水しか飲みたくない", "しか / nothing but"),
            (
                "水しか飲みたいです",
                "水しか飲みたくないです",
                "しか / nothing but",
            ),
            ("一回も見ている", "一回も見ていない", "一回も"),
            ("一回も行きたい", "一回も行きたくない", "一回も"),
            (
                "彼しか来るはずだ",
                "彼しか来るはずがない",
                "しか / nothing but",
            ),
            (
                "ひらがなしか読むことができます",
                "ひらがなしか読むことができません",
                "しか / nothing but",
            ),
            ("一回も行ったことがある", "一回も行ったことがない", "一回も"),
            ("水しか飲みます", "水しか飲みません", "しか / nothing but"),
        ] {
            assert!(
                is_unit11_limits_structural_error(input, &[target.into()], hint),
                "{input} vs {target} must be structural Incorrect"
            );
        }
        // Register still AlmostRight path outside structural (飲んでいません on plain card).
        assert!(!is_unit11_limits_structural_error(
            "水しか飲んでいません",
            &["水しか飲んでいない".into()],
            "しか / nothing but"
        ));
    }
}
