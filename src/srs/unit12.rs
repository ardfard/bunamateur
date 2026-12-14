//! Unit 12 grading: あげる / くれる / もらう viewpoint, てあげる / てくれる / てもらう
//! favors, recipient/source particles, giving-verb conjugation mistakes,
//! honorific near-misses (くださる / いただく / さしあげる), and part 2
//! てほしい / request-ladder / てよかった contrasts.
//!
//! Same contract as Unit 11: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone — the host verb (or particle blank)
//! must match a target. All string surgery goes through `strip_prefix` /
//! `strip_suffix` / `char_indices` / `chars` so multibyte input (emoji, kana,
//! kanji) can never be sliced mid-codepoint.
//!
//! Pedagogical direction / particle hints (tests assert these alongside
//! `Incorrect`; `grade_answer` itself only returns hard `Incorrect`):
//! - くれる/てくれる card + あげる/てあげる input →
//!   `"toward me or my side: くれる"`
//! - あげる/てあげる card + くれる/てくれる input →
//!   `"I give outward: あげる; くれる is never used for the speaker giving"`
//! - もらう (+ から / (I received) / 私は / もらう-family) + くれる →
//!   `"私は…に/から → もらう; くれる needs the giver as subject"`
//! - recipient に blank + から → `"から marks the giver, not the receiver"`
//! - てもらう doer に blank + から → `"the person doing the favor takes に"`
//!
//! Honorifics (seed alts make senior-card matches Correct before this module):
//! - Matching-direction くださる/いただく is mapped to its くれる/もらう counterpart;
//!   over-polite AlmostRight only when that counterpart would be Correct.
//! - Tense / polarity / register mismatches on the counterpart use the same
//!   AlmostRight categories as a plain くれる/もらう answer.
//! - Direction swaps (くださる on あげる/もらう; いただく on くれる/あげる) and
//!   さしあげる anywhere → hard Incorrect.
//!
//! Part 2 hard Incorrect (host-checked):
//! - たい on a てほしい card → `"たい is your own wish; for someone else, use てほしい"`
//! - ×いただきませんか / ×もらいませんか (missing potential) on request cards
//! - てあげませんか on a request card (offers favor, not a request)
//! - ×いかった / ×いいかった on a よかった card
//! - ×くれありがとう / ×あげてありがとう on てくれてありがとう
//! - てもよかった on a てよかった card
//!
//! Part 2 AlmostRight near-misses:
//! - Wrong request rung vs listener cue (teacher/stranger ↔ friend/casual) → register
//! - ないでよかった on なくてよかった → synonym (`standard: なくてよかった`)
//! - てもらってありがとう on てくれてありがとう → synonym

/// Ichidan conjugation tails after あげ / くれ (longest first).
const ICHIDAN_TAILS: &[&str] = &[
    "ませんでした",
    "ませんか",
    "ましたか",
    "ましょうか",
    "ましょう",
    "ました",
    "ません",
    "ますか",
    "ます",
    "なかった",
    "なくて",
    "ないで",
    "ない",
    "れば",
    "ろ",
    "るな",
    "る",
    "た",
    "て",
];

/// Godan う-verb tails after もら (longest first).
const MORAU_TAILS: &[&str] = &[
    "いませんでした",
    "いませんか",
    "いましたか",
    "いましょうか",
    "いましょう",
    "いました",
    "いません",
    "いますか",
    "います",
    "わなかった",
    "わなくて",
    "わないで",
    "わない",
    "える",
    "おう",
    "うな",
    "う",
    "った",
    "って",
];

/// Godan く-verb tails after いただ / 頂 (longest first).
const ITADAKU_TAILS: &[&str] = &[
    "きませんでした",
    "きませんか",
    "きましたか",
    "きましょうか",
    "きましょう",
    "きました",
    "きません",
    "きますか",
    "きます",
    "かなかった",
    "かなくて",
    "かないで",
    "かない",
    "ける",
    "こう",
    "くな",
    "く",
    "いた",
    "いて",
];

/// くださる polite る→い stems + plain godan tails (longest first).
const KUDASARU_POLITE_TAILS: &[&str] = &[
    "いませんでした",
    "いませんか",
    "いましたか",
    "いましょうか",
    "いましょう",
    "いました",
    "いません",
    "いますか",
    "います",
];

const KUDASARU_PLAIN_TAILS: &[&str] = &[
    "らなかった",
    "らなくて",
    "らないで",
    "らない",
    "れば",
    "れる",
    "ろう",
    "るな",
    "る",
    "った",
    "って",
    "い", // ください (imperative / request stem fragment)
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GivingFamily {
    Ageru,
    Kureru,
    Morau,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HonorificForm {
    family: GivingFamily,
    is_te: bool,
    is_polite: bool,
}

/// Strip a leading favor て/で only when what follows is a giving-verb stem.
fn strip_favor_te_prefix(s: &str) -> &str {
    for prefix in ["て", "で"] {
        if let Some(rest) = s.strip_prefix(prefix)
            && is_giving_stem_start(rest)
        {
            return rest;
        }
    }
    s
}

fn is_giving_stem_start(s: &str) -> bool {
    s.starts_with("あげ")
        || s.starts_with("上げ")
        || s.starts_with("くれ")
        || s.starts_with("呉れ")
        || s.starts_with("もら")
        || s.starts_with("貰")
        || s.starts_with("くださ")
        || s.starts_with("下さ")
        || s.starts_with("いただ")
        || s.starts_with('頂')
        || s.starts_with("さしあげ")
        || s.starts_with("差し上げ")
}

fn has_ichidan_tail(after_stem: &str) -> bool {
    ICHIDAN_TAILS.contains(&after_stem)
}

fn has_morau_tail(after_stem: &str) -> bool {
    MORAU_TAILS.contains(&after_stem)
}

fn has_itadaku_tail(after_stem: &str) -> bool {
    ITADAKU_TAILS.contains(&after_stem)
}

fn has_kudasaru_tail(after_stem: &str) -> bool {
    KUDASARU_POLITE_TAILS.contains(&after_stem) || KUDASARU_PLAIN_TAILS.contains(&after_stem)
}

/// あげる / てあげる / であげる / 上げ… conjugations (blank-sized or full).
fn is_ageru_form(s: &str) -> bool {
    if is_sashiageru_form(s) {
        return false;
    }
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("あげ") {
        return has_ichidan_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("上げ") {
        return has_ichidan_tail(rest);
    }
    false
}

/// くれる / てくれる conjugations only — never くれぐれも, never 暮れる / くださる.
fn is_kureru_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if core.starts_with("くれぐれ") || core.starts_with("くださ") || core.starts_with("下さ")
    {
        return false;
    }
    if let Some(rest) = core.strip_prefix("くれ") {
        return has_ichidan_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("呉れ") {
        return has_ichidan_tail(rest);
    }
    false
}

/// もらう / てもらう / 貰う conjugations.
fn is_morau_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("もら") {
        return has_morau_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("貰") {
        // 貰う / 貰います / 貰った / 貰って / 貰わない…
        return has_morau_tail(rest);
    }
    false
}

/// くださる / てくださる (honorific of くれる).
fn is_kudasaru_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("くださ") {
        return has_kudasaru_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("下さ") {
        return has_kudasaru_tail(rest);
    }
    false
}

/// いただく / ていただく (honorific of もらう).
fn is_itadaku_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("いただ") {
        return has_itadaku_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("頂") {
        return has_itadaku_tail(rest);
    }
    false
}

/// さしあげる / てさしあげる — always hard Incorrect on Unit 12 cards.
fn is_sashiageru_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("さしあげ") {
        return has_ichidan_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("差し上げ") {
        return has_ichidan_tail(rest);
    }
    false
}

fn form_has_favor_te(s: &str) -> bool {
    let rest = strip_favor_te_prefix(s);
    rest != s && is_giving_stem_start(rest)
}

fn form_is_polite(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    // ました / ません do not contain the substring ます — check each polite piece.
    core.contains("ました")
        || core.contains("ません")
        || core.contains("ます")
        || core.ends_with("です")
}

fn parse_honorific(s: &str) -> Option<HonorificForm> {
    let is_te = form_has_favor_te(s);
    let is_polite = form_is_polite(s);
    if is_kudasaru_form(s) {
        return Some(HonorificForm {
            family: GivingFamily::Kureru,
            is_te,
            is_polite,
        });
    }
    if is_itadaku_form(s) {
        return Some(HonorificForm {
            family: GivingFamily::Morau,
            is_te,
            is_polite,
        });
    }
    if is_sashiageru_form(s) {
        return Some(HonorificForm {
            family: GivingFamily::Ageru,
            is_te,
            is_polite,
        });
    }
    None
}

/// Map くださる / いただく conjugations onto their くれる / もらう counterparts
/// so tense / polarity / register can be judged the same way as a plain answer.
fn honorific_to_plain_counterpart(s: &str) -> Option<String> {
    let te_prefix = ["て", "で"]
        .into_iter()
        .find(|p| s.strip_prefix(p).is_some_and(is_giving_stem_start));
    let core = match te_prefix {
        Some(p) => s.strip_prefix(p).unwrap(),
        None => s,
    };

    let mapped = if let Some(rest) = core
        .strip_prefix("くださ")
        .or_else(|| core.strip_prefix("下さ"))
    {
        let ichidan = map_kudasaru_tail_to_kureru(rest)?;
        format!("くれ{ichidan}")
    } else {
        let rest = core
            .strip_prefix("いただ")
            .or_else(|| core.strip_prefix("頂"))?;
        let morau = map_itadaku_tail_to_morau(rest)?;
        format!("もら{morau}")
    };

    Some(match te_prefix {
        Some(p) => format!("{p}{mapped}"),
        None => mapped,
    })
}

fn map_kudasaru_tail_to_kureru(rest: &str) -> Option<&'static str> {
    // くださいます → くれます; くださいました → くれました; くださった → くれた; ください → くれ
    Some(match rest {
        "いませんでした" => "ませんでした",
        "いませんか" => "ませんか",
        "いましたか" => "ましたか",
        "いましょうか" => "ましょうか",
        "いましょう" => "ましょう",
        "いました" => "ました",
        "いません" => "ません",
        "いますか" => "ますか",
        "います" => "ます",
        "らなかった" => "なかった",
        "らなくて" => "なくて",
        "らないで" => "ないで",
        "らない" => "ない",
        "れば" => "れば",
        "ろう" => "よう",
        "るな" => "るな",
        "る" => "る",
        "った" => "た",
        "って" => "て",
        "い" => "", // ください → くれ
        _ => return None,
    })
}

fn map_itadaku_tail_to_morau(rest: &str) -> Option<&'static str> {
    Some(match rest {
        "きませんでした" => "いませんでした",
        "きませんか" => "いませんか",
        "きましたか" => "いましたか",
        "きましょうか" => "いましょうか",
        "きましょう" => "いましょう",
        "きました" => "いました",
        "きません" => "いません",
        "きますか" => "いますか",
        "きます" => "います",
        "かなかった" => "わなかった",
        "かなくて" => "わなくて",
        "かないで" => "わないで",
        "かない" => "わない",
        "ける" => "える",
        "こう" => "おう",
        "くな" => "うな",
        "く" => "う",
        "いた" => "った",
        "いて" => "って",
        _ => return None,
    })
}

fn over_polite_near_miss_note(family: GivingFamily) -> Option<&'static str> {
    match family {
        GivingFamily::Kureru | GivingFamily::Morau => {
            Some("Correct, but more polite than this card needs")
        }
        GivingFamily::Ageru => None,
    }
}

fn giving_family(s: &str) -> Option<GivingFamily> {
    // Honorifics first so くださる is not confused with くれる, etc.
    if let Some(h) = parse_honorific(s) {
        return Some(h.family);
    }
    if is_kureru_form(s) {
        return Some(GivingFamily::Kureru);
    }
    if is_ageru_form(s) {
        return Some(GivingFamily::Ageru);
    }
    if is_morau_form(s) {
        return Some(GivingFamily::Morau);
    }
    None
}

fn target_family(targets: &[String]) -> Option<GivingFamily> {
    targets.iter().find_map(|t| giving_family(t))
}

fn target_is_te_favor(targets: &[String]) -> bool {
    targets.iter().any(|t| form_has_favor_te(t))
}

/// から-framed / speaker-as-receiver もらう cues on the card hint.
fn morau_receive_frame(hint: &str) -> bool {
    hint.contains("から")
        || hint.contains("(I received)")
        || hint.contains("I received")
        || hint.contains("私は")
        || hint.contains("from a friend")
        || hint.contains("from ")
}

fn kara_frame(hint: &str) -> bool {
    hint.contains("から") || hint.contains("from a friend") || hint.contains("from ")
}

fn receiver_particle_blank(targets: &[String], hint: &str) -> bool {
    targets.iter().any(|t| t == "に")
        && !targets.iter().any(|t| t == "から")
        && hint.contains("receiver")
}

fn temorau_doer_blank(targets: &[String], hint: &str) -> bool {
    targets.iter().any(|t| t == "に")
        && !targets.iter().any(|t| t == "から")
        && (hint.contains("doer")
            || hint.contains("てもら")
            || hint.contains("favor person")
            || hint.contains('撮')
            || hint.contains('直')
            || hint.contains("手伝")
            || hint.contains('作'))
}

fn source_particle_blank(targets: &[String], hint: &str) -> bool {
    // もらう/借りる/習う: に with alt から — structural must not reject から.
    targets.iter().any(|t| t == "から") || hint.contains("source")
}

/// Known wrong conjugations of giving verbs (host-checked).
fn is_bad_giving_conjugation(norm_in: &str, family: GivingFamily) -> bool {
    let core = strip_favor_te_prefix(norm_in);
    match family {
        GivingFamily::Ageru => {
            // ×あげります / ×あげりました / ×あげって (and 上げ… / てあげ…)
            bad_ichidan_ri(core, "あげ")
                || bad_ichidan_ri(core, "上げ")
                || bad_ichidan_double_tsu(core, "あげ")
                || bad_ichidan_double_tsu(core, "上げ")
        }
        GivingFamily::Kureru => {
            if core.starts_with("くれぐれ") {
                return false;
            }
            bad_ichidan_ri(core, "くれ")
                || bad_ichidan_ri(core, "呉れ")
                || bad_ichidan_double_tsu(core, "くれ")
                || bad_ichidan_double_tsu(core, "呉れ")
        }
        GivingFamily::Morau => {
            // ×もらいります, ×もらた, ×もらいた (and 貰…)
            bad_morau_conj(core, "もら") || bad_morau_conj(core, "貰")
        }
    }
}

fn bad_ichidan_ri(core: &str, stem: &str) -> bool {
    let Some(rest) = core.strip_prefix(stem) else {
        return false;
    };
    // あげり + polite/plain tails that should have been あげ + tail
    rest.starts_with('り')
        && (rest == "ります"
            || rest == "りました"
            || rest == "りません"
            || rest == "りませんでした"
            || rest == "りますか"
            || rest == "りましょう")
}

fn bad_ichidan_double_tsu(core: &str, stem: &str) -> bool {
    let Some(rest) = core.strip_prefix(stem) else {
        return false;
    };
    rest == "って" || rest == "った"
}

fn bad_morau_conj(core: &str, stem: &str) -> bool {
    let Some(rest) = core.strip_prefix(stem) else {
        return false;
    };
    matches!(
        rest,
        "いります"
            | "いりました"
            | "いりません"
            | "いりませんでした"
            | "た"
            | "いた"
            | "いて"
    )
}

fn particle_hint(norm_in: &str, targets: &[String], hint: &str) -> Option<&'static str> {
    if source_particle_blank(targets, hint) {
        return None;
    }
    if receiver_particle_blank(targets, hint) && norm_in == "から" {
        return Some("から marks the giver, not the receiver");
    }
    if temorau_doer_blank(targets, hint) && norm_in == "から" {
        return Some("the person doing the favor takes に");
    }
    None
}

fn is_unit12_particle_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    if source_particle_blank(targets, hint) {
        return false;
    }
    if receiver_particle_blank(targets, hint) {
        return matches!(norm_in, "から" | "へ" | "を");
    }
    if temorau_doer_blank(targets, hint) {
        return norm_in == "から";
    }
    false
}

fn is_unit12_conjugation_error(norm_in: &str, targets: &[String]) -> bool {
    let Some(family) = target_family(targets) else {
        return false;
    };
    // Input must look like an attempt at the same giving verb (wrong conj),
    // not an unrelated host.
    if !is_bad_giving_conjugation(norm_in, family) {
        return false;
    }
    // Confirm the input is "aiming at" this family (stem present).
    let core = strip_favor_te_prefix(norm_in);
    match family {
        GivingFamily::Ageru => core.starts_with("あげ") || core.starts_with("上げ"),
        GivingFamily::Kureru => {
            (core.starts_with("くれ") || core.starts_with("呉れ")) && !core.starts_with("くれぐれ")
        }
        GivingFamily::Morau => core.starts_with("もら") || core.starts_with("貰"),
    }
}

/// もらう ↔ あげる on a から / receive frame (hard Incorrect; no dedicated hint copy).
fn is_morau_ageru_kara_swap(norm_in: &str, targets: &[String], hint: &str) -> bool {
    let Some(tf) = target_family(targets) else {
        return false;
    };
    let Some(inf) = giving_family(norm_in) else {
        return false;
    };
    match (tf, inf) {
        (GivingFamily::Morau, GivingFamily::Ageru)
            if kara_frame(hint) || morau_receive_frame(hint) =>
        {
            true
        }
        (GivingFamily::Ageru, GivingFamily::Morau) if kara_frame(hint) => true,
        _ => false,
    }
}

/// Pedagogical hint for Unit 12 direction / particle / part-2 mistakes.
///
/// `grade_answer` does not surface these — it only returns hard `Incorrect`.
/// Tests assert the string alongside the grade.
#[allow(dead_code)]
pub(super) fn unit12_direction_hint(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<&'static str> {
    // Tests / callers without a raw primary: treat normalized target as primary.
    let raw_primary = targets.first().map(|s| s.as_str()).unwrap_or("");
    unit12_direction_hint_raw(norm_in, targets, hint, raw_primary)
}

pub(super) fn unit12_direction_hint_raw(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    raw_primary: &str,
) -> Option<&'static str> {
    if let Some(h) = particle_hint(norm_in, targets, hint) {
        return Some(h);
    }
    if let Some(h) = unit12_part2_structural_hint(norm_in, targets, hint, raw_primary) {
        return Some(h);
    }

    let tf = target_family(targets)?;
    let inf = giving_family(norm_in)?;
    if tf == inf {
        return None;
    }

    match (tf, inf) {
        (GivingFamily::Kureru, GivingFamily::Ageru) => Some("toward me or my side: くれる"),
        (GivingFamily::Ageru, GivingFamily::Kureru) => {
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        }
        // もらう-family (or から / (I received) / 私は cues) + くれる / くださる
        (GivingFamily::Morau, GivingFamily::Kureru) => {
            Some("私は…に/から → もらう; くれる needs the giver as subject")
        }
        // くれる card + いただく (receive-direction honorific)
        (GivingFamily::Kureru, GivingFamily::Morau) => Some("toward me or my side: くれる"),
        // あげる card + いただく
        (GivingFamily::Ageru, GivingFamily::Morau) => {
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Part 2: てほしい / request ladder / てよかった
// ---------------------------------------------------------------------------

fn target_has_tehoshii(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t.contains("てほし") || t.contains("でほし") || t.contains("て欲し") || t.contains("で欲し")
    })
}

fn input_has_tehoshii(s: &str) -> bool {
    s.contains("てほし") || s.contains("でほし") || s.contains("て欲し") || s.contains("で欲し")
}

/// たい / たいです / たくない / たかった… tails (longest first).
const TAI_TAILS: &[&str] = &[
    "たくなかったです",
    "たくなかった",
    "たくないです",
    "たくない",
    "たかったです",
    "たかった",
    "たいです",
    "たい",
];

fn strip_tai_tail(s: &str) -> Option<&str> {
    for tail in TAI_TAILS {
        if let Some(host) = s.strip_suffix(tail) {
            // Reject auxiliary みたい / non-desiderative *たい nouns via whole-string check
            // only when the full form ends with desiderative たい (not みたい alone).
            if *tail == "たい" || *tail == "たいです" {
                let before = host.chars().last();
                // みたい ends with み + たい — treat as non-desiderative.
                if before == Some('み') {
                    continue;
                }
            }
            return Some(host);
        }
    }
    None
}

fn looks_like_tai_form(s: &str) -> bool {
    let Some(host) = strip_tai_tail(s) else {
        return false;
    };
    if input_has_tehoshii(s) {
        return false;
    }
    // てもらいたい / ていただきたい are favor-wish forms, not bare たい.
    // たい attaches to the ます-stem (もらい / いただき), so the host ends in …もらい / …いただき.
    if host_is_temoraitai_stem(host) {
        return false;
    }
    true
}

fn host_is_temoraitai_stem(host: &str) -> bool {
    host.ends_with("てもらい")
        || host.ends_with("でもらい")
        || host.ends_with("ていただき")
        || host.ends_with("でいただき")
        || host.ends_with("て貰い")
        || host.ends_with("で貰い")
        || host.ends_with("て頂き")
        || host.ends_with("で頂き")
}

fn is_temoraitai_form(s: &str) -> bool {
    let Some(host) = strip_tai_tail(s) else {
        return false;
    };
    host_is_temoraitai_stem(host)
}

/// Weather / thing cards (が + V-てほしい) — でもらいたい is unnatural.
fn tehoshii_card_is_non_person(hint: &str, targets: &[String]) -> bool {
    let h = hint.to_ascii_lowercase();
    if h.contains("rain") || h.contains("want it to happen") || hint.contains("雨") {
        return true;
    }
    targets
        .iter()
        .any(|t| t.starts_with('で') && t.contains("ほし"))
}

/// Strip て/で + ほしい family from a target → host before the wish chunk.
/// Longest / most specific tails first (ないでほしい before でほしい).
fn strip_tehoshii_chunk(s: &str) -> Option<&str> {
    for tail in [
        "ないでほしくなかったです",
        "ないでほしくなかった",
        "ないでほしくないです",
        "ないでほしくない",
        "ないでほしかったです",
        "ないでほしかった",
        "ないでほしいです",
        "ないでほしい",
        "ないで欲しいです",
        "ないで欲しい",
        "てほしくなかったです",
        "てほしくなかった",
        "でほしくなかったです",
        "でほしくなかった",
        "てほしくないです",
        "てほしくない",
        "でほしくないです",
        "でほしくない",
        "てほしかったです",
        "てほしかった",
        "でほしかったです",
        "でほしかった",
        "てほしいです",
        "てほしい",
        "でほしいです",
        "でほしい",
        "て欲しくなかったです",
        "て欲しくなかった",
        "て欲しくないです",
        "て欲しくない",
        "て欲しかったです",
        "て欲しかった",
        "て欲しいです",
        "て欲しい",
        "で欲しいです",
        "で欲しい",
    ] {
        if let Some(host) = s.strip_suffix(tail) {
            return Some(host);
        }
    }
    None
}

/// Pure blank is only the てほしい chunk (no verb host in the answer itself).
fn is_pure_tehoshii_blank(t: &str) -> bool {
    matches!(
        t,
        "てほしい"
            | "てほしいです"
            | "でほしい"
            | "でほしいです"
            | "て欲しい"
            | "て欲しいです"
            | "で欲しい"
            | "で欲しいです"
            | "てほしくない"
            | "てほしくないです"
            | "てほしかった"
            | "てほしかったです"
            | "て欲しくない"
            | "て欲しくないです"
            | "て欲しかった"
            | "て欲しかったです"
            | "ほしい"
            | "ほしいです"
            | "欲しい"
            | "欲しいです"
            | "ほしくないです"
            | "ほしかったです"
            | "欲しくないです"
            | "欲しかったです"
    )
}

/// たい uses the ます-stem (手伝い) while てほしい uses the て-stem (手伝っ / 書い).
/// Exact equality covers ichidan (食べ); shared-prefix + at most one trailing char
/// covers godan sound changes without accepting unrelated verbs.
fn tehoshii_tai_hosts_related(te_host: &str, tai_host: &str) -> bool {
    if te_host == tai_host {
        return true;
    }
    if te_host.is_empty() || tai_host.is_empty() {
        return false;
    }
    let common = te_host
        .chars()
        .zip(tai_host.chars())
        .take_while(|(a, b)| a == b)
        .count();
    if common == 0 {
        return false;
    }
    let min_len = te_host.chars().count().min(tai_host.chars().count());
    common + 1 >= min_len
}

fn is_tai_for_tehoshii(norm_in: &str, targets: &[String]) -> bool {
    if !target_has_tehoshii(targets) || !looks_like_tai_form(norm_in) {
        return false;
    }
    let Some(in_host) = strip_tai_tail(norm_in) else {
        return false;
    };
    for t in targets {
        if !t.contains("てほし")
            && !t.contains("でほし")
            && !t.contains("て欲し")
            && !t.contains("で欲し")
        {
            continue;
        }
        if is_pure_tehoshii_blank(t) {
            // Blank is only てほしい(です): any たい / きたいです-style attempt is the
            // classic own-wish confusion (host lives in jp_before).
            return true;
        }
        if let Some(t_host) = strip_tehoshii_chunk(t)
            && tehoshii_tai_hosts_related(t_host, in_host)
        {
            return true;
        }
    }
    false
}

#[allow(dead_code)]
fn target_is_polite_request(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t.contains("いただけませんか")
            || t.contains("頂けませんか")
            || t.contains("くださいませんか")
            || t.contains("下さいませんか")
            || t.contains("もらえませんか")
            || t.contains("貰えませんか")
            || t.contains("くれませんか")
            || t.contains("呉れませんか")
    })
}

fn has_arigatou_gozaimasu(s: &str) -> bool {
    s.contains("ございます") || s.contains("ございました")
}

/// Request card if raw answer ends in ？/?, or target is a ますか/ませんか rung.
/// Never from bare normalized てくれる / てくれない (statement cards share that shape).
fn target_is_any_request(targets: &[String], raw_primary: &str) -> bool {
    let raw = raw_primary.trim_end();
    if raw.ends_with('？') || raw.ends_with('?') {
        return true;
    }
    targets.iter().any(|t| {
        let core = strip_request_te_prefix(t);
        let has_ka =
            core.contains("ませんか") || (core.contains("ますか") && !core.contains("ませんか"));
        has_ka
            && (core.contains("くれ")
                || core.contains("呉れ")
                || core.contains("もらえ")
                || core.contains("貰え")
                || core.contains("いただ")
                || core.contains("頂")
                || core.contains("ください")
                || core.contains("下さい"))
    })
}

fn is_missing_potential_request(norm_in: &str, targets: &[String], raw_primary: &str) -> bool {
    let missing_itadake = (norm_in.contains("いただきませんか")
        || norm_in.contains("頂きませんか"))
        && !norm_in.contains("いただけませんか")
        && !norm_in.contains("頂けませんか");
    let missing_morae = (norm_in.contains("もらいませんか") || norm_in.contains("貰いませんか"))
        && !norm_in.contains("もらえませんか")
        && !norm_in.contains("貰えませんか");
    if !(missing_itadake || missing_morae) {
        return false;
    }
    if target_is_any_request(targets, raw_primary) {
        return true;
    }
    // Casual てくれる？ / てくれない？ normalize by stripping ？. Prefer can-form over
    // the Morau→Kureru direction hint when the blank is that casual くれる shape.
    targets.iter().any(|t| {
        let core = strip_request_te_prefix(t);
        matches!(core, "くれる" | "くれない" | "呉れる" | "呉れない")
            && !t.contains("ます")
            && !t.contains("ません")
    })
}

fn is_ageru_request_error(norm_in: &str, targets: &[String], raw_primary: &str) -> bool {
    if !target_is_any_request(targets, raw_primary) {
        return false;
    }
    // ×てあげませんか / ×あげませんか offers a favor to a third person — not a request.
    norm_in.contains("あげませんか") || norm_in.contains("上げませんか")
}

fn is_ikatta_for_yokatta(norm_in: &str, targets: &[String]) -> bool {
    let has_yokatta = targets
        .iter()
        .any(|t| t.contains("よかった") || t.contains("良かった"));
    if !has_yokatta {
        return false;
    }
    // ×いかった / ×いいかった (and …です), including prefixed ていかった etc.
    for bad in ["いいかったです", "いいかった", "いかったです", "いかった"] {
        if norm_in == bad || norm_in.ends_with(bad) {
            // Don't fire on unrelated words that merely end with these after a different
            // morphology — require that swapping bad→よかった yields a target-shaped form,
            // OR the whole input is the bad form / て+bad.
            if norm_in == bad {
                return true;
            }
            if let Some(prefix) = norm_in.strip_suffix(bad) {
                let fixed = match bad {
                    "いいかったです" | "いかったです" => {
                        format!("{prefix}よかったです")
                    }
                    _ => format!("{prefix}よかった"),
                };
                if targets.iter().any(|t| t == &fixed || t.ends_with(&fixed)) {
                    return true;
                }
                // Also accept 良かった spelling targets after fold — compare via suffix
                // replacement against each target that contains よかった/良かった.
                for t in targets {
                    if let Some(t_pre) = t
                        .strip_suffix("よかったです")
                        .or_else(|| t.strip_suffix("良かったです"))
                        .or_else(|| t.strip_suffix("よかった"))
                        .or_else(|| t.strip_suffix("良かった"))
                        && t_pre == prefix
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn is_kure_arigatou_error(norm_in: &str, targets: &[String]) -> bool {
    let wants_te_kure = targets
        .iter()
        .any(|t| t.contains("てくれてありがとう") || t.contains("て呉れてありがとう"));
    if !wants_te_kure {
        return false;
    }
    // ×てくれありがとう (missing て before ありがとう) / ×あげてありがとう
    let missing_te = (norm_in.contains("くれありがとう") || norm_in.contains("呉れありがとう"))
        && !norm_in.contains("くれてありがとう")
        && !norm_in.contains("呉れてありがとう");
    let age_thanks = norm_in.contains("あげてありがとう") || norm_in.contains("上げてありがとう");
    missing_te || age_thanks
}

fn is_temo_yokatta_error(norm_in: &str, targets: &[String]) -> bool {
    // Target is てよかった (glad), input is てもよかった (permission).
    let wants_te_yokatta = targets.iter().any(|t| {
        (t.contains("てよかった") || t.contains("て良かった") || t.contains("でよかった"))
            && !t.contains("てもよかった")
            && !t.contains("でもよかった")
    });
    if !wants_te_yokatta {
        return false;
    }
    norm_in.contains("てもよかった") || norm_in.contains("でもよかった")
}

fn unit12_part2_structural_hint(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    raw_primary: &str,
) -> Option<&'static str> {
    // てもらいたい on weather/thing cards — not the bare たい hint.
    if is_temoraitai_on_non_person(norm_in, targets, hint) {
        return Some("Rain can't do you a favor; use てほしい for things you want to happen.");
    }
    if is_tai_for_tehoshii(norm_in, targets) {
        return Some("たい is your own wish; for someone else, use てほしい");
    }
    if is_missing_potential_request(norm_in, targets, raw_primary) {
        return Some("use the can-form: いただけませんか / もらえませんか");
    }
    if is_ageru_request_error(norm_in, targets, raw_primary) {
        return Some(
            "てあげませんか offers a favor to someone else; requests use くれる / もらう / いただく",
        );
    }
    if is_statement_masu_on_request(norm_in, targets, raw_primary) {
        return Some("this card wants a request question, not a statement");
    }
    if is_ikatta_for_yokatta(norm_in, targets) {
        return Some("いい switches to よ in the past: よかった");
    }
    if is_kure_arigatou_error(norm_in, targets) {
        return Some("thanks for a favor toward you: てくれてありがとう");
    }
    if is_temo_yokatta_error(norm_in, targets) {
        return Some("てもよかった means it was OK to");
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RequestRung {
    Casual = 0,
    Everyday = 1,
    Soft = 2,
    Very = 3,
}

fn strip_request_te_prefix(s: &str) -> &str {
    s.strip_prefix('て')
        .or_else(|| s.strip_prefix('で'))
        .unwrap_or(s)
}

fn classify_request_rung(s: &str) -> Option<RequestRung> {
    let core = strip_request_te_prefix(s);
    // Longest / most specific first.
    if core.contains("いただけませんか")
        || core.contains("頂けませんか")
        || core.contains("くださいませんか")
        || core.contains("下さいませんか")
        || core.contains("いただけますか")
        || core.contains("頂けますか")
        || core.contains("くださいますか")
        || core.contains("下さいますか")
    {
        return Some(RequestRung::Very);
    }
    if core.contains("もらえませんか")
        || core.contains("貰えませんか")
        || core.contains("もらえますか")
        || core.contains("貰えますか")
    {
        return Some(RequestRung::Soft);
    }
    if core.contains("くれませんか")
        || core.contains("呉れませんか")
        || core.contains("くれますか")
        || core.contains("呉れますか")
    {
        return Some(RequestRung::Everyday);
    }
    // Casual もらえる？ / もらえない？ (after normalize strips ？).
    if matches!(core, "もらえる" | "もらえない" | "貰える" | "貰えない")
        || ((core.ends_with("もらえる")
            || core.ends_with("もらえない")
            || core.ends_with("貰える")
            || core.ends_with("貰えない"))
            && !core.contains("ます")
            && !core.contains("ません"))
    {
        return Some(RequestRung::Casual);
    }
    // Casual after normalize_jp strips ？
    if matches!(core, "くれる" | "くれない" | "呉れる" | "呉れない")
        && !core.contains("ます")
        && !core.contains("ません")
    {
        return Some(RequestRung::Casual);
    }
    if (core.ends_with("くれる")
        || core.ends_with("くれない")
        || core.ends_with("呉れる")
        || core.ends_with("呉れない"))
        && !core.contains("ます")
        && !core.contains("ません")
        && !core.contains("もら")
        && !core.contains("いただ")
        && !core.contains("くださ")
    {
        return Some(RequestRung::Casual);
    }
    None
}

fn target_request_rung(targets: &[String]) -> Option<RequestRung> {
    targets.iter().find_map(|t| classify_request_rung(t))
}

fn is_masuka_request_form(s: &str) -> bool {
    let core = strip_request_te_prefix(s);
    (core.contains("ますか") && !core.contains("ませんか"))
        && (core.contains("くれ")
            || core.contains("呉れ")
            || core.contains("もらえ")
            || core.contains("貰え")
            || core.contains("いただけ")
            || core.contains("頂け")
            || core.contains("ください")
            || core.contains("下さい"))
}

fn is_statement_masu_on_request(norm_in: &str, targets: &[String], raw_primary: &str) -> bool {
    if !target_is_any_request(targets, raw_primary) {
        return false;
    }
    if norm_in.contains('か') {
        return false;
    }
    let core = strip_request_te_prefix(norm_in);
    // てくれます / てもらえます / ていただけます — statement, not a request question.
    core.ends_with("ます")
        && !core.ends_with("ますか")
        && (core.contains("くれ")
            || core.contains("呉れ")
            || core.contains("もらえ")
            || core.contains("貰え")
            || core.contains("いただけ")
            || core.contains("頂け")
            || core.contains("ください")
            || core.contains("下さい"))
}

fn is_moraeru_casual_ask(s: &str) -> bool {
    let core = strip_request_te_prefix(s);
    matches!(core, "もらえる" | "もらえない" | "貰える" | "貰えない")
        || ((core.ends_with("もらえる")
            || core.ends_with("もらえない")
            || core.ends_with("貰える")
            || core.ends_with("貰えない"))
            && !core.contains("ます")
            && !core.contains("ません"))
}

fn try_wrong_request_rung(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    raw_primary: &str,
) -> Option<(String, &'static str)> {
    if targets.iter().any(|t| t == norm_in) {
        return None;
    }
    if !target_is_any_request(targets, raw_primary) {
        return None;
    }
    // Hard-incorrect forms are handled structurally — don't AlmostRight them here.
    if is_missing_potential_request(norm_in, targets, raw_primary)
        || is_ageru_request_error(norm_in, targets, raw_primary)
    {
        return None;
    }
    if is_statement_masu_on_request(norm_in, targets, raw_primary) {
        return None; // structural Incorrect
    }
    if !part2_near_miss_hosts_compatible(norm_in, targets) {
        return None;
    }

    let target_rung = target_request_rung(targets)?;

    // てもらえる？ / てもらえない？ on casual くれる cards.
    if target_rung == RequestRung::Casual && is_moraeru_casual_ask(norm_in) {
        return Some((
            "Also fine; this card practices くれる.".to_string(),
            "synonym",
        ));
    }

    let input_rung = classify_request_rung(norm_in)?;

    if input_rung == target_rung {
        // Affirmative ますか at the same rung as ませんか — a bit less soft.
        if is_masuka_request_form(norm_in) {
            return Some((
                "Also fine; 〜ませんか is a bit softer.".to_string(),
                "synonym",
            ));
        }
        // Same rung otherwise already Correct via alts (くれる？↔くれない？, いただけ↔ください).
        return None;
    }
    if input_rung > target_rung {
        return Some((
            "Correct, but more polite than this card needs".to_string(),
            "synonym",
        ));
    }
    Some((
        "Almost! Match the request rung to the listener.".to_string(),
        "register",
    ))
}

fn try_naide_yokatta_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let wants = targets
        .iter()
        .any(|t| t.contains("なくてよかった") || t.contains("なくて良かった"));
    if !wants {
        return None;
    }
    if !(norm_in.contains("ないでよかった") || norm_in.contains("ないで良かった")) {
        return None;
    }
    Some(("standard: なくてよかった".to_string(), "synonym"))
}

fn try_temoratte_arigatou_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let wants = targets
        .iter()
        .any(|t| t.contains("てくれてありがとう") || t.contains("て呉れてありがとう"));
    if !wants {
        return None;
    }
    if !part2_near_miss_hosts_compatible(norm_in, targets) {
        return None;
    }
    if norm_in.contains("てもらってありがとう")
        || norm_in.contains("て貰ってありがとう")
        || norm_in.contains("ていただいてありがとう")
        || norm_in.contains("て頂いてありがとう")
    {
        return Some((
            "てくれてありがとう is the standard thanks".to_string(),
            "synonym",
        ));
    }
    None
}

/// Verb host before a Unit 12 part-2 chunk (てほしい / てもらいたい / request ladder).
fn strip_part2_chunk_host(s: &str) -> Option<&str> {
    if let Some(h) = strip_tehoshii_chunk(s) {
        return Some(h);
    }
    if is_temoraitai_form(s) {
        let host = strip_tai_tail(s)?;
        for stem in [
            "てもらい",
            "でもらい",
            "ていただき",
            "でいただき",
            "て貰い",
            "で貰い",
            "て頂き",
            "で頂き",
        ] {
            if let Some(v) = host.strip_suffix(stem) {
                return Some(v);
            }
        }
    }
    // Thanks / request ladder suffixes (longest first).
    for suf in [
        "てくれてありがとうございました",
        "でくれてありがとうございました",
        "て呉れてありがとうございました",
        "てくださってありがとうございました",
        "て下さってありがとうございました",
        "てくれてありがとうございます",
        "でくれてありがとうございます",
        "て呉れてありがとうございます",
        "てくださってありがとうございます",
        "て下さってありがとうございます",
        "てもらってありがとう",
        "て貰ってありがとう",
        "ていただいてありがとう",
        "て頂いてありがとう",
        "てくれてありがとう",
        "でくれてありがとう",
        "て呉れてありがとう",
        "てくださってありがとう",
        "て下さってありがとう",
        "ていただけませんか",
        "でいただけませんか",
        "てくださいませんか",
        "でくださいませんか",
        "てもらえませんか",
        "でもらえませんか",
        "てくれませんか",
        "でくれませんか",
        "ていただけますか",
        "でいただけますか",
        "てくださいますか",
        "でくださいますか",
        "てもらえますか",
        "でもらえますか",
        "てくれますか",
        "でくれますか",
        "てもらえる",
        "でもらえる",
        "てもらえない",
        "でもらえない",
        "てくれる",
        "でくれる",
        "てくれない",
        "でくれない",
        "て呉れる",
        "て呉れない",
        "て頂きませんか",
        "て頂けませんか",
        "て貰えませんか",
        "て貰えますか",
        "ていただきませんか",
        "てもらいませんか",
    ] {
        if let Some(h) = s.strip_suffix(suf) {
            return Some(h);
        }
    }
    if let Some(h) = strip_tehoshii_chunk(s) {
        return Some(h);
    }
    None
}

fn part2_te_de_polarity(s: &str) -> Option<char> {
    s.chars().find(|&ch| ch == 'て' || ch == 'で')
}

/// 来る allomorphs: kanji 来 is always fine; き only before て/た/ます; こ only before ない/よう.
fn kuru_allomorph_ok(host: &str, rest: &str) -> bool {
    match host {
        "来" => true,
        "き" => {
            rest.starts_with('て')
                || rest.starts_with('た')
                || rest.starts_with("ます")
                || rest.starts_with("まし")
                || rest.starts_with("ませ")
        }
        "こ" => rest.starts_with("ない") || rest.starts_with("よう") || rest.starts_with('ぬ'),
        _ => false,
    }
}

/// 来る hosts: て-form き / ないで-form こ / kanji 来 — form-aware (not bare き≡こ).
fn kuru_hosts_compatible(in_host: &str, t_host: &str, norm_in: &str, target: &str) -> bool {
    const KURU: &[&str] = &["来", "き", "こ"];
    if !(KURU.contains(&in_host) && KURU.contains(&t_host)) {
        return false;
    }
    let in_rest = norm_in.strip_prefix(in_host).unwrap_or(norm_in);
    let t_rest = target.strip_prefix(t_host).unwrap_or(target);
    kuru_allomorph_ok(in_host, in_rest) && kuru_allomorph_ok(t_host, t_rest)
}

/// Verb-host start for 来る bad-form checks: whole input, or the tail after a 来る / 来 prompt.
/// Must not treat き/こ inside another verb (起きる → 起きよう, できる → できないで…) as 来る.
fn kuru_conjugation_host(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix("来る") {
        return rest;
    }
    if let Some(rest) = s.strip_prefix("来") {
        return rest;
    }
    s
}

/// Ungrammatical 来る: ×こて / ×こた / ×きない(で) / ×くるて — hard Incorrect before near-miss/typo.
/// Only when き / こ / くる is the whole verb host (start of input, or right after 来る / 来).
fn is_bad_kuru_conjugation(s: &str) -> bool {
    let host = kuru_conjugation_host(s);
    // ×こて… (て-form of 来る is きて)
    if host.starts_with("こてほし")
        || host.starts_with("こて欲し")
        || host.starts_with("こてよか")
        || host.starts_with("こてくれ")
        || host.starts_with("こて呉れ")
        || host.starts_with("こてもらい")
        || host.starts_with("こて貰い")
        || host.starts_with("こていただ")
        || host.starts_with("こて頂")
        || host.starts_with("こたほし")
        || host.starts_with("こたよか")
    {
        return true;
    }
    // ×きない / ×きないで… (negative of 来る is こない)
    if host.starts_with("きないでほし")
        || host.starts_with("きないで欲し")
        || host.starts_with("きないでもらい")
        || host.starts_with("きないで貰い")
        || host.starts_with("きないでいただ")
        || host.starts_with("きないで頂")
        || host == "きないでほしい"
        || host == "きないで欲しい"
        || host.starts_with("きないでほしい")
        || host.starts_with("きないで欲しい")
    {
        return true;
    }
    // ×くるて… (dictionary leftover, same class as Round 2 来るてよかった)
    host.starts_with("くるてほし")
        || host.starts_with("くるて欲し")
        || host.starts_with("くるてよか")
        || host.starts_with("くるてくれ")
        || host.starts_with("くるてもらい")
        || host.starts_with("くるていただ")
}

fn target_is_naide_hoshii(targets: &[String]) -> bool {
    targets
        .iter()
        .any(|t| t.contains("ないでほし") || t.contains("ないで欲し"))
}

fn is_naide_temoraitai(norm_in: &str) -> bool {
    let Some(host) = strip_tai_tail(norm_in) else {
        return false;
    };
    host.contains("ないでもらい")
        || host.contains("ないで貰い")
        || host.contains("ないでいただき")
        || host.contains("ないで頂き")
}

/// Near-misses require the same verb host (and て/で polarity on ending blanks).
fn part2_near_miss_hosts_compatible(norm_in: &str, targets: &[String]) -> bool {
    let Some(in_host) = strip_part2_chunk_host(norm_in) else {
        // No recognizable chunk — let other paths decide.
        return true;
    };
    let in_rest = norm_in.strip_prefix(in_host).unwrap_or(norm_in);
    let in_pol = part2_te_de_polarity(in_rest);
    for t in targets {
        let Some(t_host) = strip_part2_chunk_host(t) else {
            continue;
        };
        if t_host.is_empty() {
            // Ending blank: reject a different verb host; require same て/で start.
            if !in_host.is_empty() {
                continue;
            }
            let t_pol = part2_te_de_polarity(t);
            if in_pol.is_some() && t_pol.is_some() && in_pol != t_pol {
                continue;
            }
            return true;
        }
        if in_host == t_host
            || tehoshii_tai_hosts_related(t_host, in_host)
            || kuru_hosts_compatible(in_host, t_host, norm_in, t)
        {
            return true;
        }
    }
    false
}

fn try_temoraitai_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<(String, &'static str)> {
    if !target_has_tehoshii(targets) || !is_temoraitai_form(norm_in) {
        return None;
    }
    if tehoshii_card_is_non_person(hint, targets) {
        // Unnatural on weather/thing cards — structural Incorrect with a dedicated hint.
        return None;
    }
    // Negative-wish cards: only ないでもらいたい / ないでいただきたい near-miss.
    if target_is_naide_hoshii(targets) && !is_naide_temoraitai(norm_in) {
        return None;
    }
    if !part2_near_miss_hosts_compatible(norm_in, targets) {
        return None;
    }
    // Register on top: plain てもらいたい vs polite てほしいです (and the reverse).
    let in_polite = norm_in.ends_with("です");
    let target_polite = targets.iter().any(|t| t.ends_with("です"));
    let target_plain = targets.iter().any(|t| {
        (t.contains("てほし")
            || t.contains("でほし")
            || t.contains("て欲し")
            || t.contains("で欲し"))
            && !t.ends_with("です")
    });
    if in_polite && target_plain && !target_polite {
        return Some((
            "Almost! Right grammar, wrong register — try the casual / plain form.".to_string(),
            "register",
        ));
    }
    if !in_polite && target_polite {
        return Some((
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                .to_string(),
            "register",
        ));
    }
    Some((
        "Correct Japanese; this card practices てほしい.".to_string(),
        "synonym",
    ))
}

fn is_temoraitai_on_non_person(norm_in: &str, targets: &[String], hint: &str) -> bool {
    target_has_tehoshii(targets)
        && is_temoraitai_form(norm_in)
        && tehoshii_card_is_non_person(hint, targets)
}

fn try_naide_hoshii_vs_tehoshikunai(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let wants_naide = targets
        .iter()
        .any(|t| t.contains("ないでほし") || t.contains("ないで欲し"));
    if !wants_naide {
        return None;
    }
    if (norm_in.contains("てほしくない") || norm_in.contains("て欲しくない"))
        && !norm_in.contains("ないで")
    {
        if !part2_near_miss_hosts_compatible(norm_in, targets) {
            return None;
        }
        return Some((
            "Also correct; this card practices 〜ないでほしい.".to_string(),
            "synonym",
        ));
    }
    None
}

fn try_thanks_register_near_miss(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let wants = targets.iter().any(|t| t.contains("ありがとう"));
    if !wants {
        return None;
    }
    // Direction / conjugation mistakes are structural Incorrect — not register.
    if is_kure_arigatou_error(norm_in, targets) {
        return None;
    }
    // Ending blank てくれて… rejects a repeated verb host (来てくれて… after 来[).
    if !part2_near_miss_hosts_compatible(norm_in, targets) {
        return None;
    }

    let in_has_gozaimasu = has_arigatou_gozaimasu(norm_in);
    let t_has_gozaimasu = targets.iter().any(|t| has_arigatou_gozaimasu(t));
    let in_plain = norm_in.contains("ありがとう") && !in_has_gozaimasu;
    let t_plain = targets
        .iter()
        .any(|t| t.contains("ありがとう") && !has_arigatou_gozaimasu(t));
    let t_casual = targets.iter().any(|t| {
        (t.contains("てくれてありがとう") || t.contains("て呉れてありがとう"))
            && !has_arigatou_gozaimasu(t)
    });
    let in_kudasatte = norm_in.contains("くださって") || norm_in.contains("下さって");

    // Casual card + てくださって… → over-polite synonym (even with ございます).
    if t_casual
        && (norm_in.contains("てくださってありがとう") || norm_in.contains("て下さってありがとう"))
    {
        return Some((
            "Correct, but more polite than this card needs".to_string(),
            "synonym",
        ));
    }

    // ありがとう ↔ ありがとうございます / ありがとうございました (both directions).
    // On a polite card, てくださってありがとう (missing ござい*) is register, not over-polite.
    if (in_plain && t_has_gozaimasu) || (in_has_gozaimasu && t_plain) {
        let msg = if in_has_gozaimasu {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        let _ = in_kudasatte;
        return Some((msg.to_string(), "register"));
    }
    None
}

fn try_unit12_part2_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    raw_primary: &str,
) -> Option<(String, &'static str)> {
    if let Some(r) = try_temoraitai_near_miss(norm_in, targets, hint) {
        return Some(r);
    }
    if let Some(r) = try_wrong_request_rung(norm_in, targets, hint, raw_primary) {
        return Some(r);
    }
    if let Some(r) = try_naide_hoshii_vs_tehoshikunai(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_naide_yokatta_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_temoratte_arigatou_near_miss(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_thanks_register_near_miss(norm_in, targets) {
        return Some(r);
    }
    None
}

/// Dictionary-form + て or masu-stem + て on verb-in-blank Unit 12 cards.
fn is_unit12_verb_blank_te_error(norm_in: &str, targets: &[String]) -> bool {
    const SUFFIXES: &[&str] = &[
        "ていただけませんか",
        "てくださいませんか",
        "てもらえませんか",
        "てくれませんか",
        "ていただけますか",
        "てくださいますか",
        "てもらえますか",
        "てくれますか",
        "てよかったです",
        "てよかった",
        "でよかったです",
        "でよかった",
        "なくてよかったです",
        "なくてよかった",
        "てほしいです",
        "てほしい",
        "でほしいです",
        "でほしい",
        "ないでほしいです",
        "ないでほしい",
        "てくれてありがとうございました",
        "てくれてありがとうございます",
        "てくれてありがとう",
        "てほしくないです",
        "てほしくない",
    ];
    const DICT_U: &[char] = &['る', 'む', 'く', 'う', 'す', 'ぐ', 'ぶ', 'ぬ', 'つ'];
    for t in targets {
        for suf in SUFFIXES {
            let Some(host_t) = t.strip_suffix(suf) else {
                continue;
            };
            if host_t.is_empty() {
                continue;
            }
            let Some(host_i) = norm_in.strip_suffix(suf) else {
                continue;
            };
            if host_i == host_t || host_i.is_empty() {
                continue;
            }
            // 来るて / するて / u-row leftover before て-suffix.
            if let Some(li) = host_i.chars().last()
                && DICT_U.contains(&li)
            {
                let t_ends_u = host_t
                    .chars()
                    .last()
                    .map(|c| DICT_U.contains(&c))
                    .unwrap_or(false);
                if !t_ends_u {
                    return true;
                }
            }
            // Masu-stem vs onbin te-stem: 撮り vs 撮っ.
            if let (Some(li), Some(lt)) = (host_i.chars().last(), host_t.chars().last()) {
                let masu = matches!(
                    li,
                    'り' | 'ち' | 'き' | 'ぎ' | 'び' | 'み' | 'に' | 'い' | 'し'
                );
                let onbin = matches!(lt, 'っ' | 'い' | 'ん');
                if masu && onbin {
                    let pi: String = host_i.chars().take(host_i.chars().count() - 1).collect();
                    let pt: String = host_t.chars().take(host_t.chars().count() - 1).collect();
                    if pi == pt {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Unit 12 hard-`Incorrect` structural checks (grade_answer step 1).
#[allow(dead_code)]
pub(super) fn is_unit12_structural_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    let raw_primary = targets.first().map(|s| s.as_str()).unwrap_or("");
    is_unit12_structural_error_raw(norm_in, targets, hint, raw_primary)
}

pub(super) fn is_unit12_structural_error_raw(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    raw_primary: &str,
) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    // さしあげる is never accepted on Unit 12 blanks.
    if is_sashiageru_form(norm_in) {
        return true;
    }
    // ×こて / ×きないで / ×くるて — before typo AlmostRight.
    if is_bad_kuru_conjugation(norm_in) {
        return true;
    }
    is_unit12_particle_error(norm_in, targets, hint)
        || is_unit12_conjugation_error(norm_in, targets)
        || is_unit12_verb_blank_te_error(norm_in, targets)
        || unit12_direction_hint_raw(norm_in, targets, hint, raw_primary).is_some()
        || is_morau_ageru_kara_swap(norm_in, targets, hint)
}

/// Unit 12 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
///
/// Matching-direction honorifics are mapped to くれる/もらう counterparts first.
/// Over-polite AlmostRight only when that counterpart would be Correct on the card;
/// otherwise tense / polarity / register follow the same paths as the plain form.
/// Part 2: wrong request rung, ないでよかった, てもらってありがとう.
#[allow(dead_code)]
pub(super) fn try_unit12_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<(String, &'static str)> {
    let raw_primary = targets.first().map(|s| s.as_str()).unwrap_or("");
    try_unit12_near_miss_raw(norm_in, targets, hint, raw_primary)
}

pub(super) fn try_unit12_near_miss_raw(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    raw_primary: &str,
) -> Option<(String, &'static str)> {
    // Bad 来る allomorphs are hard Incorrect (structural), never AlmostRight.
    if is_bad_kuru_conjugation(norm_in) {
        return None;
    }
    if let Some(r) = try_unit12_part2_near_miss(norm_in, targets, hint, raw_primary) {
        return Some(r);
    }

    // Request forms on statement cards (bare てくれる) stay Incorrect — not over-polite.
    if !target_is_any_request(targets, raw_primary)
        && norm_in.contains('か')
        && classify_request_rung(norm_in).is_some()
    {
        return None;
    }

    let hon = parse_honorific(norm_in)?;
    // さしあげる is hard Incorrect, never a near-miss.
    if hon.family == GivingFamily::Ageru {
        return None;
    }
    let tf = target_family(targets)?;
    if hon.family != tf {
        return None;
    }
    let plain = honorific_to_plain_counterpart(norm_in)?;
    // Same て vs plain shape as the card — otherwise not an over-polite synonym.
    // Still allow tense/polarity when the te-shape matches.
    if form_has_favor_te(&plain) != target_is_te_favor(targets) {
        return None;
    }

    // Counterpart would be Correct → over-polite synonym (friend/family cards).
    if targets.iter().any(|t| t == &plain) {
        let note = over_polite_near_miss_note(tf)?;
        return Some((note.to_string(), "synonym"));
    }

    // Register / tense / polarity on the converted plain form (same as typing it).
    if let Some(user_was_polite) = super::try_verb_register_transform(&plain, targets) {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return Some((msg.to_string(), "register"));
    }
    if let Some(user_was_polite) = super::try_pair_transform(&plain, targets, super::REGISTER_PAIRS)
    {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return Some((msg.to_string(), "register"));
    }
    if let Some(user_was_present) = super::try_pair_transform(&plain, targets, super::TENSE_PAIRS) {
        let msg = if user_was_present {
            "Almost! Check the tense — this sentence needs the past form."
        } else {
            "Almost! Check the tense — this sentence needs the non-past (present/future) form."
        };
        return Some((msg.to_string(), "tense"));
    }
    if let Some(user_was_affirmative) =
        super::try_pair_transform(&plain, targets, super::POLARITY_PAIRS)
    {
        let msg = if user_was_affirmative {
            "Almost! Check polarity — this sentence needs the negative form."
        } else {
            "Almost! Check polarity — this sentence needs the affirmative form."
        };
        return Some((msg.to_string(), "polarity"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kureru_matcher_rejects_kuregure_and_non_hosts() {
        assert!(is_kureru_form("くれる"));
        assert!(is_kureru_form("くれました"));
        assert!(is_kureru_form("てくれます"));
        assert!(is_kureru_form("くれて"));
        assert!(is_kureru_form("くれない"));
        assert!(!is_kureru_form("くれぐれも"));
        assert!(!is_kureru_form("暮れる"));
        assert!(!is_kureru_form("くれ"));
        assert!(!is_kureru_form("たべる"));
        assert!(!is_kureru_form("くださいました"));
    }

    #[test]
    fn family_matchers_accept_te_favor_and_kanji_alts() {
        assert!(is_ageru_form("あげました"));
        assert!(is_ageru_form("てあげました"));
        assert!(is_ageru_form("上げました"));
        assert!(is_morau_form("もらいました"));
        assert!(is_morau_form("てもらいました"));
        assert!(is_morau_form("貰いました"));
        assert!(is_morau_form("もらった"));
        assert!(is_morau_form("もらって"));
        assert!(is_morau_form("もらわない"));
        assert!(is_kudasaru_form("くださいました"));
        assert!(is_kudasaru_form("下さった"));
        assert!(is_kudasaru_form("てくださいました"));
        assert!(is_itadaku_form("いただきました"));
        assert!(is_itadaku_form("頂きました"));
        assert!(is_itadaku_form("ていただきました"));
        assert!(is_sashiageru_form("さしあげました"));
        assert!(!is_ageru_form("さしあげました"));
    }

    #[test]
    fn emoji_prefixed_forms_stay_multibyte_safe() {
        // Matchers look at the whole blank; emoji-prefixed blanks are not giving forms,
        // but must not panic when scanned via chars / strip_prefix.
        for s in [
            "🎁友達にあげました",
            "🎁くれました",
            "🎁もらいました",
            "🎁てくれました",
            "🎁てあげました",
            "🎁てもらいました",
            "🎁あげります",
            "くれぐれも🎁",
            "🎁くれぐれも",
            "🎁くださいました",
            "🎁いただきました",
            "🎁さしあげました",
            "🎁てほしいです",
            "🎁たいです",
            "🎁ていただけませんか",
            "🎁てよかった",
            "🎁てくれてありがとう",
        ] {
            let _ = is_ageru_form(s);
            let _ = is_kureru_form(s);
            let _ = is_morau_form(s);
            let _ = is_kudasaru_form(s);
            let _ = is_itadaku_form(s);
            let _ = is_sashiageru_form(s);
            let _ = giving_family(s);
            let _ = parse_honorific(s);
            let _ = strip_tai_tail(s);
            let _ = strip_tehoshii_chunk(s);
            let _ = try_unit12_near_miss(s, &["くれました".into()], "(gave to me)");
            let _ = try_unit12_near_miss(s, &["てほしいです".into()], "(want someone to)");
            let _ = try_unit12_near_miss(
                s,
                &["ていただけませんか".into()],
                "(very polite, to a stranger)",
            );
            let _ = is_unit12_structural_error(s, &["くれました".into()], "(gave to me)");
            let _ = is_unit12_structural_error(s, &["てほしいです".into()], "(want someone to)");
            let _ = unit12_direction_hint(s, &["くれました".into()], "(gave to me)");
            let _ = unit12_direction_hint(s, &["てよかった".into()], "(glad I did)");
        }
        // Genuine emoji-prefixed conjugation still parses if the form is the whole string
        // after a favor て — ensure char-safe strip on mixed strings.
        assert!(!is_kureru_form("🎁くれる"));
        assert!(is_kureru_form("くれる"));
    }

    #[test]
    fn round3_missing_potential_on_casual() {
        for input in ["てもらいませんか", "ていただきませんか"] {
            assert_eq!(
                unit12_direction_hint_raw(input, &["てくれる".into()], "(casual)", "てくれる？",),
                Some("use the can-form: いただけませんか / もらえませんか"),
                "{input}"
            );
            // ？ stripped from normalized primary — still prefer can-form over direction.
            assert_eq!(
                unit12_direction_hint(input, &["てくれる".into()], "(casual, to a friend)"),
                Some("use the can-form: いただけませんか / もらえませんか"),
                "no-raw {input}"
            );
        }
    }

    #[test]
    fn part2_tai_vs_tehoshii_and_request_mistakes() {
        assert_eq!(
            unit12_direction_hint("たいです", &["てほしいです".into()], "(want someone to)"),
            Some("たい is your own wish; for someone else, use てほしい")
        );
        assert!(is_unit12_structural_error(
            "きたいです",
            &["てほしいです".into()],
            "(want someone to)"
        ));
        assert!(is_unit12_structural_error(
            "持ちたいです",
            &["持ってほしいです".into()],
            "(want someone to)"
        ));
        // Unrelated host on a full-chunk card must not fire.
        assert!(!is_unit12_structural_error(
            "食べたいです",
            &["持ってほしいです".into()],
            "(want someone to)"
        ));
        assert_eq!(
            unit12_direction_hint(
                "ていただきませんか",
                &["ていただけませんか".into()],
                "(to a teacher)"
            ),
            Some("use the can-form: いただけませんか / もらえませんか")
        );
        assert!(is_unit12_structural_error(
            "てもらいませんか",
            &["てもらえませんか".into()],
            "(soft polite ask)"
        ));
        assert!(is_unit12_structural_error(
            "てあげませんか",
            &["ていただけませんか".into()],
            "(very polite, to a stranger)"
        ));
        assert!(is_unit12_structural_error(
            "ていいかった",
            &["てよかった".into()],
            "(glad I did)"
        ));
        assert!(is_unit12_structural_error(
            "てもよかった",
            &["てよかった".into()],
            "(glad I did)"
        ));
        assert!(is_unit12_structural_error(
            "くれありがとう",
            &["てくれてありがとう".into()],
            "(thanks)"
        ));
        assert!(is_unit12_structural_error(
            "あげてありがとう",
            &["てくれてありがとう".into()],
            "(thanks)"
        ));
    }

    #[test]
    fn part2_near_miss_rung_and_synonyms() {
        let (h, cat) = try_unit12_near_miss(
            "てくれる",
            &["ていただけませんか".into()],
            "(to a teacher) • teach me",
        )
        .expect("wrong rung");
        assert_eq!(cat, "register");
        assert!(h.contains("rung") || h.contains("listener") || h.contains("polite"));
        let (h, cat) = try_unit12_near_miss_raw(
            "ていただけませんか",
            &["てくれる".into()],
            "(casual, to a friend) • help",
            "てくれる？",
        )
        .expect("too polite rung");
        assert_eq!(cat, "synonym");
        assert!(
            h.contains("rung")
                || h.contains("listener")
                || h.contains("polite")
                || h.contains("more polite")
        );
        let (h, cat) = try_unit12_near_miss(
            "ないでよかった",
            &["なくてよかった".into()],
            "(glad it didn't)",
        )
        .expect("ないで synonym");
        assert_eq!(cat, "synonym");
        assert!(h.contains("なくてよかった"));
        let (h, cat) = try_unit12_near_miss(
            "てもらってありがとう",
            &["てくれてありがとう".into()],
            "(thanks)",
        )
        .expect("てもらって synonym");
        assert_eq!(cat, "synonym");
        assert!(h.contains("てくれてありがとう"));
    }

    #[test]
    fn direction_hints_match_documented_copy() {
        assert_eq!(
            unit12_direction_hint(
                "あげました",
                &["くれました".into()],
                "(verb in blank) polite past • (gave to me)"
            ),
            Some("toward me or my side: くれる")
        );
        assert_eq!(
            unit12_direction_hint(
                "てあげました",
                &["てくれました".into()],
                "(favor) polite past • (gave to me / did for me)"
            ),
            Some("toward me or my side: くれる")
        );
        assert_eq!(
            unit12_direction_hint(
                "くれました",
                &["あげました".into()],
                "(verb in blank) polite past • (I gave)"
            ),
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        );
        assert_eq!(
            unit12_direction_hint(
                "くれました",
                &["もらいました".into()],
                "(verb in blank) polite past • (I received)"
            ),
            Some("私は…に/から → もらう; くれる needs the giver as subject")
        );
        assert_eq!(
            unit12_direction_hint(
                "から",
                &["に".into()],
                "particle in blank • receiver (I gave)"
            ),
            Some("から marks the giver, not the receiver")
        );
        assert_eq!(
            unit12_direction_hint(
                "から",
                &["に".into()],
                "particle in blank • doer of てもらう (not から)"
            ),
            Some("the person doing the favor takes に")
        );
        assert_eq!(
            unit12_direction_hint(
                "くださいました",
                &["あげました".into()],
                "(verb in blank) polite past • (I gave)"
            ),
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        );
        assert_eq!(
            unit12_direction_hint(
                "いただきました",
                &["くれました".into()],
                "(verb in blank) polite past • (gave to me)"
            ),
            Some("toward me or my side: くれる")
        );
    }

    #[test]
    fn source_kara_is_not_structural_reject() {
        assert!(!is_unit12_structural_error(
            "から",
            &["に".into(), "から".into()],
            "particle in blank • source (I received)"
        ));
        assert!(
            unit12_direction_hint(
                "から",
                &["に".into(), "から".into()],
                "particle in blank • source (I received)"
            )
            .is_none()
        );
    }

    #[test]
    fn conjugation_mistakes_are_host_checked() {
        assert!(is_unit12_structural_error(
            "あげります",
            &["あげます".into()],
            "(I give)"
        ));
        assert!(is_unit12_structural_error(
            "くれります",
            &["くれます".into()],
            "(gave to me)"
        ));
        assert!(is_unit12_structural_error(
            "もらいります",
            &["もらいます".into()],
            "(I received)"
        ));
        assert!(is_unit12_structural_error(
            "もらた",
            &["もらった".into()],
            "(I received)"
        ));
        assert!(is_unit12_structural_error(
            "もらいた",
            &["もらった".into()],
            "(I received)"
        ));
        assert!(is_unit12_structural_error(
            "あげって",
            &["あげて".into()],
            "(I give)"
        ));
        assert!(is_unit12_structural_error(
            "くれって",
            &["くれて".into()],
            "(gave to me)"
        ));
        // Unrelated hosts must not fire.
        assert!(!is_unit12_structural_error(
            "あげります",
            &["食べます".into()],
            "polite"
        ));
        assert!(!is_unit12_structural_error(
            "くれぐれも",
            &["くれます".into()],
            "(gave to me)"
        ));
    }

    #[test]
    fn register_cross_plain_polite_is_not_structural() {
        // Polite ↔ plain on the same verb+direction must stay AlmostRight via register.
        assert!(!is_unit12_structural_error(
            "あげた",
            &["あげました".into()],
            "(I gave)"
        ));
        assert!(!is_unit12_structural_error(
            "くれた",
            &["くれました".into()],
            "(gave to me)"
        ));
        assert!(!is_unit12_structural_error(
            "もらった",
            &["もらいました".into()],
            "(I received)"
        ));
        assert!(!is_unit12_structural_error(
            "くださった",
            &["くれました".into()],
            "(gave to me)"
        ));
    }

    #[test]
    fn honorific_near_miss_and_sashiageru_structural() {
        let (hint, cat) =
            try_unit12_near_miss("くださいました", &["くれました".into()], "(gave to me)")
                .expect("over-polite near-miss");
        assert_eq!(cat, "synonym");
        assert!(hint.contains("more polite"));
        let (_, cat) = try_unit12_near_miss("くださった", &["くれました".into()], "(gave to me)")
            .expect("register near-miss");
        assert_eq!(cat, "register");
        // Tense / polarity mismatches — not over-polite Correct.
        let (_, cat) = try_unit12_near_miss("てくださいました", &["てくれませんでした".into()], "")
            .expect("polarity");
        assert_eq!(cat, "polarity");
        let (_, cat) =
            try_unit12_near_miss("てくださいます", &["てくれました".into()], "").expect("tense");
        assert_eq!(cat, "tense");
        let (_, cat) =
            try_unit12_near_miss("くださいます", &["くれました".into()], "").expect("tense");
        assert_eq!(cat, "tense");
        let (_, cat) =
            try_unit12_near_miss("いただきます", &["もらいました".into()], "").expect("tense");
        assert_eq!(cat, "tense");
        assert!(
            try_unit12_near_miss("てください", &["てくれた".into()], "").is_none()
                || try_unit12_near_miss("てください", &["てくれた".into()], "")
                    .is_some_and(|(_, c)| c != "synonym"),
            "てください on てくれた must not be over-polite Correct"
        );
        assert!(
            try_unit12_near_miss("くださいました", &["あげました".into()], "(I gave)").is_none()
        );
        assert!(is_unit12_structural_error(
            "さしあげました",
            &["あげました".into()],
            "(I gave)"
        ));
        assert!(is_unit12_structural_error(
            "さしあげました",
            &["くれました".into()],
            "(gave to me)"
        ));
        assert_eq!(
            honorific_to_plain_counterpart("くださいました").as_deref(),
            Some("くれました")
        );
        assert_eq!(
            honorific_to_plain_counterpart("てくださいました").as_deref(),
            Some("てくれました")
        );
        assert_eq!(
            honorific_to_plain_counterpart("いただきました").as_deref(),
            Some("もらいました")
        );
        assert_eq!(
            honorific_to_plain_counterpart("てください").as_deref(),
            Some("てくれ")
        );
    }

    #[test]
    fn bad_kuru_conjugation_requires_kuru_host_boundary() {
        // ×こて / ×きないで / ×くるて still hard Incorrect when 来る is the host.
        assert!(is_bad_kuru_conjugation("こてほしい"));
        assert!(is_bad_kuru_conjugation("こてほしくない"));
        assert!(is_bad_kuru_conjugation("きないでほしい"));
        assert!(is_bad_kuru_conjugation("きないで欲しい"));
        assert!(is_bad_kuru_conjugation("くるてほしい"));
        assert!(is_bad_kuru_conjugation("来るこてほしい"));
        assert!(is_bad_kuru_conjugation("来きないでほしい"));
        // Valid 来る allomorphs must not fire.
        assert!(!is_bad_kuru_conjugation("きてほしい"));
        assert!(!is_bad_kuru_conjugation("こないでほしい"));
        assert!(!is_bad_kuru_conjugation("こよう"));
        // Other verbs that merely contain き/こ as a mora must not fire.
        assert!(!is_bad_kuru_conjugation("起きないでほしい"));
        assert!(!is_bad_kuru_conjugation("起きないでほしいです"));
        assert!(!is_bad_kuru_conjugation("できないでほしい"));
        assert!(!is_bad_kuru_conjugation("できないでほしくないです"));
        assert!(!is_bad_kuru_conjugation("起きよう"));
        assert!(!is_unit12_structural_error(
            "起きないでほしいです",
            &["起きないでほしい".into()],
            "(want someone to)"
        ));
        assert!(!is_unit12_structural_error(
            "できないでほしくないです",
            &["できないでほしくない".into()],
            "(want someone to)"
        ));
    }
}
