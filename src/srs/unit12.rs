//! Unit 12 grading: あげる / くれる / もらう viewpoint, てあげる / てくれる / てもらう
//! favors, recipient/source particles, and giving-verb conjugation mistakes.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GivingFamily {
    Ageru,
    Kureru,
    Morau,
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
}

fn has_ichidan_tail(after_stem: &str) -> bool {
    ICHIDAN_TAILS.iter().any(|t| after_stem == *t)
}

fn has_morau_tail(after_stem: &str) -> bool {
    MORAU_TAILS.iter().any(|t| after_stem == *t)
}

/// あげる / てあげる / であげる / 上げ… conjugations (blank-sized or full).
fn is_ageru_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if let Some(rest) = core.strip_prefix("あげ") {
        return has_ichidan_tail(rest);
    }
    if let Some(rest) = core.strip_prefix("上げ") {
        return has_ichidan_tail(rest);
    }
    false
}

/// くれる / てくれる conjugations only — never くれぐれも, never 暮れる.
fn is_kureru_form(s: &str) -> bool {
    let core = strip_favor_te_prefix(s);
    if core.starts_with("くれぐれ") {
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

fn giving_family(s: &str) -> Option<GivingFamily> {
    // Prefer longer / more specific matches: te-favor blanks start with て/で.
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

fn is_te_favor_form(s: &str) -> bool {
    matches!(s.chars().next(), Some('て') | Some('で')) && {
        let rest = strip_favor_te_prefix(s);
        rest != s && is_giving_stem_start(rest)
    }
}

fn is_te_favor_kureru(s: &str) -> bool {
    is_te_favor_form(s) && is_kureru_form(s)
}

fn is_te_favor_ageru(s: &str) -> bool {
    is_te_favor_form(s) && is_ageru_form(s)
}

fn is_plain_kureru(s: &str) -> bool {
    is_kureru_form(s) && !is_te_favor_form(s)
}

fn is_plain_ageru(s: &str) -> bool {
    is_ageru_form(s) && !is_te_favor_form(s)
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

    let Some(tf) = target_family(targets) else {
        return None;
    };
    let Some(inf) = giving_family(norm_in) else {
        // Non-te あげる on a てくれる card (and the reverse).
        if targets.iter().any(|t| is_te_favor_kureru(t)) && is_plain_ageru(norm_in) {
            return Some("toward me or my side: くれる");
        }
        if targets.iter().any(|t| is_te_favor_ageru(t)) && is_plain_kureru(norm_in) {
            return Some("I give outward: あげる; くれる is never used for the speaker giving");
        }
        return None;
    };
    if tf == inf {
        return None;
    }

    match (tf, inf) {
        (GivingFamily::Kureru, GivingFamily::Ageru) => Some("toward me or my side: くれる"),
        (GivingFamily::Ageru, GivingFamily::Kureru) => {
            Some("I give outward: あげる; くれる is never used for the speaker giving")
        }
        // もらう-family (or から / (I received) / 私は cues) + くれる
        (GivingFamily::Morau, GivingFamily::Kureru) => {
            Some("私は…に/から → もらう; くれる needs the giver as subject")
        }
        _ => None,
    }
}

/// Unit 12 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit12_structural_error(norm_in: &str, targets: &[String], hint: &str) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    is_unit12_particle_error(norm_in, targets, hint)
        || is_unit12_conjugation_error(norm_in, targets)
        || unit12_direction_hint(norm_in, targets, hint).is_some()
        || is_morau_ageru_kara_swap(norm_in, targets, hint)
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
        ] {
            let _ = is_ageru_form(s);
            let _ = is_kureru_form(s);
            let _ = is_morau_form(s);
            let _ = giving_family(s);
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
    }
}
