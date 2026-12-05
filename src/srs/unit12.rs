//! Unit 12 grading: あげる / くれる / もらう viewpoint, てあげる / てくれる / てもらう
//! favors, recipient/source particles, giving-verb conjugation mistakes, and
//! honorific near-misses (くださる / いただく / さしあげる).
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
    if core.starts_with("くれぐれ") || core.starts_with("くださ") || core.starts_with("下さ") {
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
    let te_prefix = ["て", "で"].into_iter().find(|p| {
        s.strip_prefix(p)
            .is_some_and(is_giving_stem_start)
    });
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

/// Pedagogical hint for Unit 12 direction / particle mistakes.
///
/// `grade_answer` does not surface these — it only returns hard `Incorrect`.
/// Tests assert the string alongside the grade.
pub(super) fn unit12_direction_hint(
    norm_in: &str,
    targets: &[String],
    hint: &str,
) -> Option<&'static str> {
    if let Some(h) = particle_hint(norm_in, targets, hint) {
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
        (GivingFamily::Kureru, GivingFamily::Morau) => {
            Some("toward me or my side: くれる")
        }
        // あげる card + いただく
        (GivingFamily::Ageru, GivingFamily::Morau) => {
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        }
        _ => None,
    }
}

/// Unit 12 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit12_structural_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    // さしあげる is never accepted on Unit 12 blanks.
    if is_sashiageru_form(norm_in) {
        return true;
    }
    is_unit12_particle_error(norm_in, targets, hint)
        || is_unit12_conjugation_error(norm_in, targets)
        || unit12_direction_hint(norm_in, targets, hint).is_some()
        || is_morau_ageru_kara_swap(norm_in, targets, hint)
}

/// Unit 12 near-misses → `(hint, category)`. Runs after known_incorrect, before step 1.
///
/// Matching-direction honorifics are mapped to くれる/もらう counterparts first.
/// Over-polite AlmostRight only when that counterpart would be Correct on the card;
/// otherwise tense / polarity / register follow the same paths as the plain form.
pub(super) fn try_unit12_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
) -> Option<(String, &'static str)> {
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
    if let Some(user_was_polite) =
        super::try_pair_transform(&plain, targets, super::REGISTER_PAIRS)
    {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return Some((msg.to_string(), "register"));
    }
    if let Some(user_was_present) =
        super::try_pair_transform(&plain, targets, super::TENSE_PAIRS)
    {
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
        ] {
            let _ = is_ageru_form(s);
            let _ = is_kureru_form(s);
            let _ = is_morau_form(s);
            let _ = is_kudasaru_form(s);
            let _ = is_itadaku_form(s);
            let _ = is_sashiageru_form(s);
            let _ = giving_family(s);
            let _ = parse_honorific(s);
            let _ = try_unit12_near_miss(s, &["くれました".into()], "(gave to me)");
            let _ = is_unit12_structural_error(s, &["くれました".into()], "(gave to me)");
            let _ = unit12_direction_hint(s, &["くれました".into()], "(gave to me)");
        }
        // Genuine emoji-prefixed conjugation still parses if the form is the whole string
        // after a favor て — ensure char-safe strip on mixed strings.
        assert!(!is_kureru_form("🎁くれる"));
        assert!(is_kureru_form("くれる"));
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
        let (_, cat) =
            try_unit12_near_miss("くださった", &["くれました".into()], "(gave to me)")
                .expect("register near-miss");
        assert_eq!(cat, "register");
        // Tense / polarity mismatches — not over-polite Correct.
        let (_, cat) =
            try_unit12_near_miss("てくださいました", &["てくれませんでした".into()], "")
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

}
