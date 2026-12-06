//! Unit 15 grading: evidentials かもしれない / そうだ(hearsay) / ようだ / みたい / らしい
//! and contrast-evidential.
//!
//! Same contract as Unit 11–14: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone when the input is already an exact target.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`.
//!
//! Structural Incorrect (formation):
//! - ×学生だかもしれない / ×行きますかもしれない / ×かもです
//! - ×行きますそうだ / ×学生そうです (hearsay missing だ) / ×来てそうだ
//! - ×学生ようだ / ×学生だようだ / ×静かだようだ
//! - ×学生のみたい / ×静かなみたい / ×学生だみたい
//! - ×学生だらしい
//!
//! Near-miss AlmostRight:
//! - Appearance そう ↔ hearsay そうだ on Unit 15 hearsay / contrast cards
//! - ようだ ↔ みたい synonym/register
//! - らしい ↔ そうだ synonym
//! - かもしれない ↔ でしょう (higher certainty — synonym, not Incorrect)
//! - Register: かも on かもしれません; みたい on ようです; etc.

/// Grammar slugs that own Unit 15 evidential near-miss / structural logic.
const UNIT15_SLUGS: &[&str] = &[
    "kamo-shirenai",
    "sou-da-hearsay",
    "you-da",
    "mitai",
    "rashii",
    "contrast-evidential",
];

fn is_unit15_slug(slug: &str) -> bool {
    UNIT15_SLUGS.contains(&slug)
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

fn matches_exact_or_emoji_prefix(norm_in: &str, form: &str) -> bool {
    if norm_in == form {
        return true;
    }
    norm_in
        .strip_suffix(form)
        .is_some_and(|pre| !pre.is_empty() && is_decorative_prefix(pre))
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

fn card_has_kamo(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t.contains("かもしれ") || t == "かも" || matches_exact_or_emoji_prefix(t, "かも")
    })
}

fn card_has_hearsay_sou(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t == "そうだ"
            || t == "そうです"
            || t.ends_with("そうだ")
            || t.ends_with("そうです")
            || t.ends_with("だそうだ")
            || t.ends_with("だそうです")
    })
}

fn card_has_you_da(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t == "ようだ"
            || t == "ようです"
            || t == "よう"
            || t.ends_with("ようだ")
            || t.ends_with("ようです")
            || t.ends_with("ようだった")
    })
}

fn card_has_mitai(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t == "みたい"
            || t == "みたいだ"
            || t == "みたいです"
            || t.ends_with("みたい")
            || t.ends_with("みたいだ")
            || t.ends_with("みたいです")
    })
}

fn card_has_rashii(targets: &[String]) -> bool {
    targets.iter().any(|t| {
        t == "らしい"
            || t == "らしいです"
            || t.ends_with("らしい")
            || t.ends_with("らしいです")
            || t.ends_with("らしかった")
    })
}

fn is_appearance_sou_form(s: &str) -> bool {
    let s = strip_decorative_prefix(s);
    // Stem + そう / そうです / そうだ / そうな / そうに — but NOT plain-form hearsay
    // (…るそうです / …いそうです / …だそうです).
    if let Some(idx) = s.find("そう") {
        let host = &s[..idx];
        let tail = &s[idx + "そう".len()..];
        if host.is_empty() {
            return false;
        }
        // Hearsay hosts: plain verb/i-adj/だ
        if host.ends_with('だ')
            || host.ends_with("ない")
            || (host.ends_with('い') && host.chars().count() >= 2)
            || host
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'))
                && !host.ends_with("ます")
        {
            // Plain-form + そうだ/です is hearsay, not appearance.
            if matches!(tail, "だ" | "です" | "だった" | "でした" | "")
                && (host.ends_with('だ')
                    || host.ends_with('い')
                    || host
                        .chars()
                        .next_back()
                        .is_some_and(|c| matches!(c, 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る')))
            {
                // ます-stem appearance: 降りそう — host ends with り/い-row, not dictionary る
                // Heuristic: if host ends with dictionary-looking plain and tail is だ/です → hearsay.
                if host.ends_with("ます") {
                    return false;
                }
                // おいしそう (appearance stem) vs おいしいそう (hearsay) — hearsay keeps い.
                if host.ends_with('い') && !matches!(tail, "な" | "に") {
                    // Could be hearsay い-adj; treat predicate だ/です as hearsay.
                    if matches!(tail, "だ" | "です" | "だった" | "でした") {
                        return false;
                    }
                }
                if host.ends_with('だ') {
                    return false;
                }
            }
        }
        // Appearance connectors / stem forms.
        if matches!(tail, "" | "だ" | "です" | "な" | "に" | "ですね") {
            return true;
        }
    }
    false
}

fn is_hearsay_sou_form(s: &str) -> bool {
    let s = strip_decorative_prefix(s);
    s.ends_with("だそうです")
        || s.ends_with("だそうだ")
        || s == "そうです"
        || s == "そうだ"
        || (s.ends_with("そうです") && !is_appearance_sou_form(s))
        || (s.ends_with("そうだ") && !is_appearance_sou_form(s))
}

// ---------------------------------------------------------------------------
// Structural Incorrect
// ---------------------------------------------------------------------------

fn is_bad_kamo_formation(norm_in: &str, targets: &[String]) -> bool {
    if !card_has_kamo(targets) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if matches_exact_or_emoji_prefix(s, "かもです") || s == "かもです" {
        return true;
    }
    // ×だかもしれない / ×だかもしれません (noun/な-adj must drop だ)
    if s.contains("だかもしれ") {
        return true;
    }
    // ×行きますかもしれない (polite before かも)
    if s.contains("ますかもしれ") {
        return true;
    }
    false
}

fn is_bad_hearsay_formation(norm_in: &str, targets: &[String], jp_before: &str) -> bool {
    let s = strip_decorative_prefix(norm_in);
    let before = jp_before;

    // ×行きますそうだ — polite before hearsay そう
    if s.contains("ますそう") || s.ends_with("ますそうだ") || s.ends_with("ますそうです") {
        return true;
    }
    // ×来てそうだ — て-form before hearsay
    if s.contains("てそうだ")
        || s.contains("でそうだ")
        || s.contains("てそうです")
        || s.contains("でそうです")
        || s.contains("てそう")
        || s.contains("でそう")
    {
        return true;
    }
    if (s == "そうだ" || s == "そうです") && (before.ends_with('て') || before.ends_with('で')) {
        return true;
    }
    // ×学生そうです — noun/な-adj stem + そうです without だ.
    // Do NOT flag appearance stems (降りそう / おいしそう / 元気そう).
    if let Some(host) = s.strip_suffix("そうです").or_else(|| s.strip_suffix("そうだ"))
        && !host.is_empty()
        && !host.ends_with('だ')
        && !host.ends_with("ない")
        && !host.ends_with("ます")
        && !host.ends_with('て')
        && !host.ends_with('で')
        && !host.ends_with("なさ")
        && !host.ends_with("よさ")
        && card_has_hearsay_sou(targets)
    {
        let last = host.chars().next_back();
        // Verb dictionary / い-adj plain → hearsay host (OK shape, not this error).
        let plain_verb_or_iadj = last.is_some_and(|c| {
            matches!(
                c,
                'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る' | 'い'
            )
        });
        // ます-stem (appearance) ends in い-row kana — not missing-だ.
        let masu_stem = last.is_some_and(|c| {
            matches!(
                c,
                'い' | 'き' | 'ぎ' | 'し' | 'ち' | 'に' | 'び' | 'み' | 'り' | 'え'
                    | 'け' | 'げ' | 'せ' | 'て' | 'ね' | 'べ' | 'め' | 'れ'
            )
        });
        if !plain_verb_or_iadj && !masu_stem {
            return true;
        }
    }
    false
}

fn is_bad_you_da_formation(norm_in: &str, targets: &[String]) -> bool {
    if !card_has_you_da(targets) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    // ×学生ようだ (missing の) — noun/な-stem directly + ようだ
    // ×学生だようだ / ×静かだようだ (だ before よう)
    if s.contains("だよう") {
        return true;
    }
    for ending in ["ようです", "ようだ", "ようだった"] {
        if let Some(host) = s.strip_suffix(ending) {
            if host.is_empty() {
                continue;
            }
            // Missing の after noun-like host (no の, not verb/i-adj ending).
            if !host.ends_with('の')
                && !host.ends_with('な')
                && !host.ends_with('い')
                && !host
                    .chars()
                    .next_back()
                    .is_some_and(|c| matches!(c, 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'))
                && !host.ends_with("ない")
                && !host.ends_with('た')
                && !host.ends_with('だ')
            {
                return true;
            }
        }
    }
    false
}

fn is_bad_mitai_formation(norm_in: &str, targets: &[String]) -> bool {
    if !card_has_mitai(targets) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    // ×学生のみたい / ×静かなみたい / ×学生だみたい
    s.contains("のみたい") || s.contains("なみたい") || s.contains("だみたい")
}

fn is_bad_rashii_formation(norm_in: &str, targets: &[String]) -> bool {
    if !card_has_rashii(targets) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    // ×学生だらしい
    s.contains("だらしく") || s.contains("だらし")
}

/// Unit 15 hard-`Incorrect` structural checks (grade_answer step 1).
pub(super) fn is_unit15_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    let _ = (jp_after,);
    if !is_unit15_slug(grammar_slug) {
        return false;
    }
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    if is_bad_kamo_formation(norm_in, targets) {
        return true;
    }
    if (grammar_slug == "sou-da-hearsay" || grammar_slug == "contrast-evidential")
        && is_bad_hearsay_formation(norm_in, targets, jp_before)
    {
        return true;
    }
    if is_bad_you_da_formation(norm_in, targets) {
        return true;
    }
    if is_bad_mitai_formation(norm_in, targets) {
        return true;
    }
    if is_bad_rashii_formation(norm_in, targets) {
        return true;
    }
    // Full-form structural examples from the brief (host inside the answer).
    let s = strip_decorative_prefix(norm_in);
    const FULL_BAD: &[&str] = &[
        "学生だかもしれない",
        "行きますかもしれない",
        "かもです",
        "行きますそうだ",
        "学生そうです",
        "来てそうだ",
        "学生ようだ",
        "学生だようだ",
        "静かだようだ",
        "学生のみたい",
        "静かなみたい",
        "学生だみたい",
        "学生だらしい",
    ];
    if FULL_BAD.iter().any(|b| matches_exact_or_emoji_prefix(s, b) || s == *b) {
        // Only when the card is teaching a related ending (avoid poisoning unrelated alts).
        return card_has_kamo(targets)
            || card_has_hearsay_sou(targets)
            || card_has_you_da(targets)
            || card_has_mitai(targets)
            || card_has_rashii(targets)
            || grammar_slug == "contrast-evidential";
    }
    false
}

// ---------------------------------------------------------------------------
// Near-miss AlmostRight
// ---------------------------------------------------------------------------

fn try_kamo_deshou_synonym(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    if !card_has_kamo(targets) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s == "でしょう"
        || s == "だろう"
        || s.ends_with("でしょう")
        || s.ends_with("だろう")
        || matches_exact_or_emoji_prefix(s, "でしょう")
    {
        return Some((
            "でしょう / だろう is more certain. This card is teaching かもしれない (might)."
                .into(),
            "synonym",
        ));
    }
    None
}

fn try_kamo_register(norm_in: &str, targets: &[String]) -> Option<(String, &'static str)> {
    if !card_has_kamo(targets) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let wants_full = targets
        .iter()
        .any(|t| t.contains("かもしれません") || t.contains("かもしれない"));
    if wants_full && (s == "かも" || matches_exact_or_emoji_prefix(s, "かも")) {
        return Some((
            "かも is the casual short form. This card wants かもしれない / かもしれません."
                .into(),
            "register",
        ));
    }
    None
}

fn try_you_mitai_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(norm_in);
    let mitai_like = s == "みたい"
        || s == "みたいだ"
        || s == "みたいです"
        || s.ends_with("みたい")
        || s.ends_with("みたいだ")
        || s.ends_with("みたいです");
    let you_like = s == "ようだ"
        || s == "ようです"
        || s == "よう"
        || s.ends_with("ようだ")
        || s.ends_with("ようです");

    if (grammar_slug == "you-da" || card_has_you_da(targets)) && mitai_like {
        return Some((
            "みたい is the casual twin of ようだ. This card is teaching ようだ / ようです."
                .into(),
            "synonym",
        ));
    }
    if (grammar_slug == "mitai" || card_has_mitai(targets)) && you_like {
        return Some((
            "ようだ is more formal. This card is teaching casual みたい."
                .into(),
            "synonym",
        ));
    }
    // Register: みたい on a ようです card (you-da polite target)
    if card_has_you_da(targets)
        && targets.iter().any(|t| t.contains("ようです"))
        && (s == "みたい" || s == "みたいです" || s == "みたいだ")
    {
        return Some((
            "みたいです is casual; this card wants ようです."
                .into(),
            "register",
        ));
    }
    None
}

fn try_rashii_sou_synonym(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(norm_in);
    let hearsay_like = is_hearsay_sou_form(s) || s == "そうだ" || s == "そうです";
    let rashii_like = s == "らしい"
        || s == "らしいです"
        || s.ends_with("らしい")
        || s.ends_with("らしいです");

    if (grammar_slug == "rashii" || card_has_rashii(targets)) && hearsay_like {
        return Some((
            "そうだ also means hearsay. This card is teaching らしい."
                .into(),
            "synonym",
        ));
    }
    if (grammar_slug == "sou-da-hearsay" || card_has_hearsay_sou(targets)) && rashii_like {
        return Some((
            "らしい is close (apparently). This card is teaching hearsay そうだ."
                .into(),
            "synonym",
        ));
    }
    None
}

fn try_appearance_on_hearsay(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<(String, &'static str)> {
    // Unit 11 already owns fine-grained appearance↔hearsay on sou-da-hearsay blanks
    // (including ×いそうです with the stem outside the blank). Only offer a coarse
    // full-form appearance synonym here for contrast cards and clear stem+そう answers.
    if grammar_slug != "sou-da-hearsay" && grammar_slug != "contrast-evidential" {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let idx = s.find("そう")?;
    let host = &s[..idx];
    // Require a real stem (降り / おいし / よさ), not a stray い/な/さ outside the blank.
    if host.chars().count() < 2 || matches!(host, "い" | "な" | "さ" | "く" | "よ" | "良") {
        return None;
    }
    if is_appearance_sou_form(s) && !is_hearsay_sou_form(s) && !targets.iter().any(|t| t == s) {
        return Some((
            "that means it looks like… For hearsay ('I heard that…'), keep the plain form + そうだ."
                .into(),
            "synonym",
        ));
    }
    None
}

fn try_contrast_evidential_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<(String, &'static str)> {
    if grammar_slug != "contrast-evidential" {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let target_joined = targets.join("/");
    // Wrong evidential ending among the contrast set.
    let endings = ["そうだ", "そうです", "ようだ", "ようです", "らしい", "らしいです", "みたい", "みたいだ", "みたいです", "そう"];
    if !endings.iter().any(|e| s == *e || matches_exact_or_emoji_prefix(s, e)) {
        return None;
    }
    if targets.iter().any(|t| t == s || matches_exact_or_emoji_prefix(s, t)) {
        return None;
    }
    // If input is a different cue's ending, synonym near-miss.
    Some((
        format!(
            "Close — check the English cue. This card wants {target_joined} among そう / そうだ / ようだ / らしい / みたい."
        ),
        "synonym",
    ))
}

/// Unit 15 near-misses → `(hint, category)`. Runs before structural Incorrect.
pub(super) fn try_unit15_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let _ = (jp_after, jp_before);
    if !is_unit15_slug(grammar_slug) {
        return None;
    }
    if is_unit15_structural_error(norm_in, targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return None;
    }
    if let Some(r) = try_kamo_deshou_synonym(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_kamo_register(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_you_mitai_near_miss(norm_in, targets, grammar_slug) {
        return Some(r);
    }
    if let Some(r) = try_rashii_sou_synonym(norm_in, targets, grammar_slug) {
        return Some(r);
    }
    if let Some(r) = try_appearance_on_hearsay(norm_in, targets, grammar_slug) {
        return Some(r);
    }
    if let Some(r) = try_contrast_evidential_near_miss(norm_in, targets, grammar_slug) {
        return Some(r);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> String {
        // Tests pass already-normalized kana/kanji strings.
        s.to_string()
    }

    #[test]
    fn unit15_kamo_formation_hard_incorrect() {
        let kamo = [n("かもしれない"), n("かもしれません")];
        assert!(is_unit15_structural_error(
            &n("学生だかもしれない"),
            &kamo,
            "",
            "kamo-shirenai",
            "",
            "学生",
        ));
        assert!(is_unit15_structural_error(
            &n("行きますかもしれない"),
            &kamo,
            "",
            "kamo-shirenai",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("かもです"),
            &kamo,
            "",
            "kamo-shirenai",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("😀かもです"),
            &kamo,
            "",
            "kamo-shirenai",
            "",
            "",
        ));
    }

    #[test]
    fn unit15_hearsay_formation_hard_incorrect() {
        let sou = [n("そうだ"), n("そうです")];
        assert!(is_unit15_structural_error(
            &n("行きますそうだ"),
            &sou,
            "",
            "sou-da-hearsay",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("学生そうです"),
            &sou,
            "",
            "sou-da-hearsay",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("来てそうだ"),
            &sou,
            "",
            "sou-da-hearsay",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("😀学生そうです"),
            &sou,
            "",
            "sou-da-hearsay",
            "",
            "",
        ));
    }

    #[test]
    fn unit15_you_mitai_rashii_formation_hard_incorrect() {
        let you = [n("ようだ"), n("ようです")];
        assert!(is_unit15_structural_error(
            &n("学生ようだ"),
            &you,
            "",
            "you-da",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("学生だようだ"),
            &you,
            "",
            "you-da",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("静かだようだ"),
            &you,
            "",
            "you-da",
            "",
            "",
        ));

        let mitai = [n("みたい"), n("みたいだ")];
        assert!(is_unit15_structural_error(
            &n("学生のみたい"),
            &mitai,
            "",
            "mitai",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("静かなみたい"),
            &mitai,
            "",
            "mitai",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("学生だみたい"),
            &mitai,
            "",
            "mitai",
            "",
            "",
        ));

        let rashii = [n("らしい"), n("らしいです")];
        assert!(is_unit15_structural_error(
            &n("学生だらしい"),
            &rashii,
            "",
            "rashii",
            "",
            "",
        ));
        assert!(is_unit15_structural_error(
            &n("😀学生だらしい"),
            &rashii,
            "",
            "rashii",
            "",
            "",
        ));
    }

    #[test]
    fn unit15_near_miss_synonyms_and_register() {
        let kamo = [n("かもしれません")];
        let (h, cat) = try_unit15_near_miss(&n("でしょう"), &kamo, "", "kamo-shirenai", "", "")
            .expect("でしょう synonym");
        assert_eq!(cat, "synonym");
        assert!(h.contains("かもしれない"));

        let (h2, cat2) =
            try_unit15_near_miss(&n("かも"), &kamo, "", "kamo-shirenai", "", "").expect("かも register");
        assert_eq!(cat2, "register");
        assert!(h2.contains("かも"));

        let you = [n("ようです")];
        let (_h3, cat3) =
            try_unit15_near_miss(&n("みたい"), &you, "", "you-da", "", "").expect("みたい synonym");
        assert_eq!(cat3, "synonym");

        let mitai = [n("みたいだ")];
        let (h4, cat4) =
            try_unit15_near_miss(&n("ようだ"), &mitai, "", "mitai", "", "").expect("ようだ synonym");
        assert_eq!(cat4, "synonym");
        assert!(h4.contains("みたい"));

        let rashii = [n("らしい")];
        let (h5, cat5) = try_unit15_near_miss(&n("そうだ"), &rashii, "", "rashii", "", "")
            .expect("そうだ synonym on rashii");
        assert_eq!(cat5, "synonym");
        assert!(h5.contains("らしい"));

        let sou = [n("そうです")];
        let (h6, cat6) = try_unit15_near_miss(&n("降りそうです"), &sou, "", "sou-da-hearsay", "", "")
            .expect("appearance on hearsay");
        assert_eq!(cat6, "synonym");
        assert!(h6.contains("looks like") || h6.contains("looks"));

        // Emoji-prefixed near-miss still works.
        let (h7, _) =
            try_unit15_near_miss(&n("😀でしょう"), &kamo, "", "kamo-shirenai", "", "")
                .expect("emoji でしょう");
        assert!(h7.contains("かもしれない"));
    }

    #[test]
    fn unit15_slug_gate_off_for_other_units() {
        let kamo = [n("かもしれません")];
        assert!(!is_unit15_structural_error(
            &n("かもです"),
            &kamo,
            "",
            "te-form",
            "",
            "",
        ));
        assert!(try_unit15_near_miss(&n("でしょう"), &kamo, "", "deshou", "", "").is_none());
    }
}
