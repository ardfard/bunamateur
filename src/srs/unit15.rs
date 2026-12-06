//! Unit 15 grading: evidentials かもしれない / そうだ(hearsay) / ようだ / みたい / らしい
//! and contrast-evidential.
//!
//! Same contract as Unit 11–14: structural `Incorrect` checks run in `grade_answer`
//! step 1 and never fire on an ending alone when the input is already an exact target.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`.
//!
//! Structural Incorrect (formation) is **ungated across evidential patterns** so a
//! hearsay card cannot AlmostRight-synonym ×だらしい / ×だようだ / ×いそうです.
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

/// Plain `jp_before` / `jp_after` the same way grading assembles context (ruby → kana fold).
fn plain_jp_context(s: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(s))
}

/// Char-safe concat of blank context + learner fill (ruby stripped from before/after).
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

fn card_has_kamo(targets: &[String]) -> bool {
    targets
        .iter()
        .any(|t| t.contains("かもしれ") || t == "かも" || matches_exact_or_emoji_prefix(t, "かも"))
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
            || (host.chars().next_back().is_some_and(|c| {
                matches!(
                    c,
                    'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
                )
            }) && !host.ends_with("ます"))
        {
            // Plain-form + そうだ/です is hearsay, not appearance.
            if matches!(tail, "だ" | "です" | "だった" | "でした" | "")
                && (host.ends_with('だ')
                    || host.ends_with('い')
                    || host.chars().next_back().is_some_and(|c| {
                        matches!(
                            c,
                            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
                        )
                    }))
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

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn looks_like_plain_verb_host(host: &str) -> bool {
    if host.ends_with("ほんとう") || host.ends_with("きょう") || host.ends_with("きのう")
    {
        return false;
    }
    last_char(host).is_some_and(|c| {
        matches!(
            c,
            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
        )
    })
}

fn looks_like_i_adj_host(host: &str) -> bool {
    if host.ends_with("きれい") || host.ends_with("きらい") {
        return false;
    }
    host.ends_with('い') && host.chars().count() >= 2 && !host.ends_with("ない")
}

/// True when `before` ends with an い-adjective stem (e.g. `おいし` → `おいしい`),
/// distinguishing い-adj stems from verb ます-stems (`降り`) on stem+そう cards.
fn ends_with_i_adj_stem(before: &str) -> bool {
    for (idx, _) in before.char_indices() {
        let cand_stem = &before[idx..];
        if cand_stem == "な" || cand_stem == "い" || cand_stem == "よ" {
            continue;
        }
        if crate::nlp::is_non_i_adj_word(cand_stem) {
            return false;
        }
        let cand = format!("{cand_stem}い");
        if crate::nlp::is_i_adjective_dict_form(&cand) {
            return true;
        }
    }
    false
}

fn looks_like_masu_stem_host(host: &str) -> bool {
    if host.is_empty() || host.ends_with("ない") || host.ends_with("ます") {
        return false;
    }
    if looks_like_plain_verb_host(host) {
        return false;
    }
    if host.ends_with('た') || host.ends_with('だ') || host.ends_with('て') || host.ends_with('で')
    {
        return false;
    }
    if looks_like_i_adj_host(host) {
        return false;
    }
    last_char(host).is_some_and(|c| {
        matches!(
            c,
            'い' | 'き'
                | 'ぎ'
                | 'し'
                | 'ち'
                | 'に'
                | 'び'
                | 'み'
                | 'り'
                | 'え'
                | 'け'
                | 'げ'
                | 'せ'
                | 'て'
                | 'ね'
                | 'べ'
                | 'め'
                | 'れ'
        )
    })
}

/// Plain clause hosts where both みたい and ようだ attach without の/な.
fn looks_like_plain_clause_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    looks_like_plain_verb_host(host)
        || looks_like_i_adj_host(host)
        || host.ends_with("ない")
        || host.ends_with("ている")
        || host.ends_with("てる")
        || host.ends_with('た')
        || (host.ends_with('だ')
            && !host.ends_with("そうだ")
            && !host.ends_with("ようだ")
            && !host.ends_with("みたいだ"))
}

fn looks_like_noun_no_host(host: &str) -> bool {
    host.ends_with('の')
}

fn looks_like_na_stem_host(host: &str) -> bool {
    host.ends_with('な')
}

/// Bare noun / な-adj stem (no trailing の/な) — みたい OK, ようだ needs の/な.
fn looks_like_bare_noun_or_na_stem_host(host: &str) -> bool {
    !(host.is_empty()
        || looks_like_noun_no_host(host)
        || looks_like_na_stem_host(host)
        || looks_like_plain_clause_host(host)
        || looks_like_masu_stem_host(host))
}

// ---------------------------------------------------------------------------
// Structural Incorrect
// ---------------------------------------------------------------------------

fn surface_or_assembled_has(s: &str, assembled: &str, needle: &str) -> bool {
    s.contains(needle) || assembled.contains(needle)
}

fn has_kamo_formation_error(s: &str, assembled: &str) -> bool {
    if matches_exact_or_emoji_prefix(s, "かもです") || s == "かもです" {
        return true;
    }
    if surface_or_assembled_has(s, assembled, "だかもしれ") {
        return true;
    }
    if surface_or_assembled_has(s, assembled, "ますかもしれ") {
        return true;
    }
    false
}

#[allow(clippy::collapsible_if)]
fn has_hearsay_formation_error(s: &str, assembled: &str, before: &str) -> bool {
    if surface_or_assembled_has(s, assembled, "ますそう")
        || s.ends_with("ますそうだ")
        || s.ends_with("ますそうです")
    {
        return true;
    }
    if surface_or_assembled_has(s, assembled, "てそうだ")
        || surface_or_assembled_has(s, assembled, "でそうだ")
        || surface_or_assembled_has(s, assembled, "てそうです")
        || surface_or_assembled_has(s, assembled, "でそうです")
        || s.contains("てそう")
        || s.contains("でそう")
    {
        return true;
    }
    if (s == "そうだ" || s == "そうです") && (before.ends_with('て') || before.ends_with('で'))
    {
        return true;
    }
    // Noun/na-stem host + short hearsay blank (needs だそうだ). jp_after may block
    // assembled.strip_suffix, so gate on before directly.
    if (s == "そうだ"
        || s == "そうです"
        || matches_exact_or_emoji_prefix(s, "そうです")
        || matches_exact_or_emoji_prefix(s, "そうだ"))
        && looks_like_bare_noun_or_na_stem_host(before)
    {
        return true;
    }

    if (s.starts_with("いそう")
        && (looks_like_plain_verb_host(before)
            || looks_like_i_adj_host(before)
            || before.ends_with("ない")
            || before.ends_with('た')
            || before.ends_with('だ')
            || before.ends_with('の')
            || before.ends_with('な')))
        || assembled.contains("るいそう")
        || assembled.contains("ないいそう")
        || assembled.contains("かったいそう")
    {
        return true;
    }

    if surface_or_assembled_has(s, assembled, "ているだそう")
        || surface_or_assembled_has(s, assembled, "てるだそう")
        || surface_or_assembled_has(s, assembled, "かっただそう")
        || assembled.contains("るだそう")
    {
        return true;
    }
    if s.starts_with("だそう")
        && (looks_like_plain_clause_host(before)
            || before.ends_with('の')
            || before.ends_with('な'))
    {
        return true;
    }

    for host_tail in [
        s.strip_suffix("そうです")
            .or_else(|| s.strip_suffix("そうだ")),
        assembled
            .strip_suffix("そうです")
            .or_else(|| assembled.strip_suffix("そうだ")),
    ]
    .into_iter()
    .flatten()
    {
        if host_tail.is_empty()
            || host_tail.ends_with('だ')
            || host_tail.ends_with('た')
            || host_tail.ends_with("ない")
            || host_tail.ends_with("ます")
            || host_tail.ends_with('て')
            || host_tail.ends_with('で')
            || host_tail.ends_with("なさ")
            || host_tail.ends_with("よさ")
        {
            continue;
        }
        let last = host_tail.chars().next_back();
        let plain_verb_or_iadj = last.is_some_and(|c| {
            matches!(
                c,
                'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る' | 'い'
            )
        });
        let masu_stem = last.is_some_and(|c| {
            matches!(
                c,
                'い' | 'き'
                    | 'ぎ'
                    | 'し'
                    | 'ち'
                    | 'に'
                    | 'び'
                    | 'み'
                    | 'り'
                    | 'え'
                    | 'け'
                    | 'げ'
                    | 'せ'
                    | 'て'
                    | 'ね'
                    | 'べ'
                    | 'め'
                    | 'れ'
            )
        });
        if !plain_verb_or_iadj && !masu_stem {
            return true;
        }
    }
    false
}

#[allow(clippy::collapsible_if)]
fn has_you_da_formation_error(s: &str, assembled: &str, before: &str) -> bool {
    if surface_or_assembled_has(s, assembled, "だよう") {
        return true;
    }
    // Short blank のよう* is never the seeded answer (の lives in jp_before).
    if s == "のようです"
        || s == "のようだ"
        || s == "のよう"
        || matches_exact_or_emoji_prefix(s, "のようです")
        || matches_exact_or_emoji_prefix(s, "のようだ")
    {
        return true;
    }
    if assembled.contains("たのよう") || assembled.contains("るのよう") {
        return true;
    }
    if assembled.contains("いのよう") && !before.ends_with('の') {
        if looks_like_i_adj_host(before) || looks_like_plain_verb_host(before) {
            return true;
        }
    }
    if matches!(
        s,
        "なようだ" | "なようです" | "なよう" | "だようだ" | "だようです" | "だよう"
    ) || matches_exact_or_emoji_prefix(s, "なようだ")
        || matches_exact_or_emoji_prefix(s, "なようです")
        || matches_exact_or_emoji_prefix(s, "だようだ")
        || matches_exact_or_emoji_prefix(s, "だようです")
    {
        return true;
    }

    // Bare noun/na-stem in jp_before + short よう* without の/な in the fill
    // (jp_after may block assembled.strip_suffix — gate on before directly).
    let you_short = matches!(s, "ようだ" | "ようです" | "よう" | "ようだった")
        || matches_exact_or_emoji_prefix(s, "ようです")
        || matches_exact_or_emoji_prefix(s, "ようだ")
        || matches_exact_or_emoji_prefix(s, "よう");
    if you_short
        && !s.contains('の')
        && !s.contains('な')
        && looks_like_bare_noun_or_na_stem_host(before)
    {
        return true;
    }

    for ending in ["ようです", "ようだ", "ようだった"] {
        let host_opt = s
            .strip_suffix(ending)
            .or_else(|| assembled.strip_suffix(ending));
        if let Some(host) = host_opt {
            if host.is_empty() {
                continue;
            }
            if !host.ends_with('の')
                && !host.ends_with('な')
                && !host.ends_with('い')
                && !host.chars().next_back().is_some_and(|c| {
                    matches!(
                        c,
                        'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
                    )
                })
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

fn has_mitai_formation_error(s: &str, assembled: &str, before: &str) -> bool {
    if surface_or_assembled_has(s, assembled, "のみたい")
        || surface_or_assembled_has(s, assembled, "なみたい")
        || surface_or_assembled_has(s, assembled, "だみたい")
    {
        return true;
    }
    // Short blank after の/な host assembles to ×のみたい / ×なみたい.
    let mitai_short = matches!(s, "みたい" | "みたいだ" | "みたいです")
        || matches_exact_or_emoji_prefix(s, "みたいです")
        || matches_exact_or_emoji_prefix(s, "みたいだ")
        || matches_exact_or_emoji_prefix(s, "みたい");
    mitai_short && (before.ends_with('の') || before.ends_with('な'))
}

fn has_rashii_formation_error(s: &str, assembled: &str) -> bool {
    if surface_or_assembled_has(s, assembled, "だらしく")
        || surface_or_assembled_has(s, assembled, "だらしい")
        || s.contains("だらし")
        || assembled.contains("だらし")
    {
        return true;
    }
    if s == "のらしい"
        || s == "のらしいです"
        || matches_exact_or_emoji_prefix(s, "のらしい")
        || matches_exact_or_emoji_prefix(s, "のらしいです")
        || assembled.contains("のらしい")
    {
        return true;
    }
    false
}

#[allow(clippy::collapsible_if)]
fn has_appearance_stem_evidential_error(
    s: &str,
    assembled: &str,
    before: &str,
    after: &str,
) -> bool {
    let stem_ctx = looks_like_masu_stem_host(before)
        || assembled.contains("りよう")
        || assembled.contains("りみたい")
        || assembled.contains("りらしい")
        || assembled.contains("りそうだです")
        || assembled.contains("べよう")
        || assembled.contains("べみたい")
        || assembled.contains("べらしい")
        || s.starts_with("降りよう")
        || s.starts_with("降りみたい")
        || s.starts_with("降りらしい")
        || s.starts_with("降りそうだです")
        || s.starts_with("降りようです")
        || s.starts_with("降りいそう");

    if !stem_ctx {
        return false;
    }

    if looks_like_masu_stem_host(before) {
        let bad_after_stem = [
            "ようだ",
            "ようです",
            "よう",
            "みたい",
            "みたいだ",
            "みたいです",
            "らしい",
            "らしいです",
            "そうだ",
        ];
        for end in bad_after_stem {
            if s == end || matches_exact_or_emoji_prefix(s, end) {
                return true;
            }
        }
        if (s == "そうです" || matches_exact_or_emoji_prefix(s, "そうです"))
            && after.starts_with("です")
        {
            return true;
        }
        // Verb ます-stem (e.g. 降り) cannot take いそう*; い-adj stem (おいし + いそう)
        // stays valid here so Unit 11 can offer its "Keeping い makes it hearsay" hint.
        if !ends_with_i_adj_stem(before) && s.starts_with("いそう") {
            return true;
        }
    }

    assembled.contains("りようだ")
        || assembled.contains("りようです")
        || assembled.contains("りみたい")
        || assembled.contains("りらしい")
        || assembled.contains("りそうだです")
        || assembled.contains("べようだ")
        || assembled.contains("べようです")
        || assembled.contains("べみたい")
        || assembled.contains("べらしい")
        || s.contains("降りそうだです")
        || s.contains("降りようです")
        || s.contains("降りいそう")
}

fn has_doubled_desu_error(s: &str, after: &str) -> bool {
    // jp_after です after a です / だ / だった / でした fill, or full-form ×らしいですです / ×そうだです.
    (after.starts_with("です")
        && (s.ends_with("です")
            || s.ends_with('だ')
            || s.ends_with("だった")
            || s.ends_with("でした")))
        || s.contains("ですです")
        || s.contains("そうだです")
        || s.contains("ようだです")
        || s.contains("みたいだです")
        || s.contains("だったです")
}

fn has_you_ni_after_noun_error(s: &str, before: &str, after: &str) -> bool {
    if !(s == "よう" || matches_exact_or_emoji_prefix(s, "よう")) {
        return false;
    }
    if !after.starts_with('に') {
        return false;
    }
    if looks_like_plain_verb_host(before)
        || looks_like_i_adj_host(before)
        || before.ends_with('た')
        || before.ends_with('の')
        || before.ends_with('な')
    {
        return false;
    }
    !before.is_empty()
}

/// Ungated cross-pattern formation detector. Used by near-miss (bail) and structural Incorrect.
fn is_any_evidential_formation_error(
    assembled: &str,
    norm_in: &str,
    jp_before: &str,
    jp_after: &str,
) -> bool {
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let assembled = strip_decorative_prefix(assembled);

    if has_kamo_formation_error(s, assembled) {
        return true;
    }
    if has_hearsay_formation_error(s, assembled, &before) {
        return true;
    }
    if has_you_da_formation_error(s, assembled, &before) {
        return true;
    }
    if has_mitai_formation_error(s, assembled, &before) {
        return true;
    }
    if has_rashii_formation_error(s, assembled) {
        return true;
    }
    if has_appearance_stem_evidential_error(s, assembled, &before, &after) {
        return true;
    }
    if has_doubled_desu_error(s, &after) {
        return true;
    }
    if has_you_ni_after_noun_error(s, &before, &after) {
        return true;
    }
    false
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
    if !is_unit15_slug(grammar_slug) {
        return false;
    }
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped != norm_in && targets.iter().any(|t| t == stripped) {
        return false;
    }
    let assembled = assemble_utterance(jp_before, norm_in, jp_after);
    is_any_evidential_formation_error(&assembled, norm_in, jp_before, jp_after)
}

/// Emoji / decorative-prefix exact match → Correct (before typo / near-miss paths).
pub(super) fn try_unit15_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit15_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

// ---------------------------------------------------------------------------
// Near-miss AlmostRight
// ---------------------------------------------------------------------------

fn try_kamo_deshou_synonym(norm_in: &str, targets: &[String]) -> Option<(String, &'static str)> {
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
            "でしょう / だろう is more certain. This card is teaching かもしれない (might).".into(),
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
            "かも is the casual short form. This card wants かもしれない / かもしれません.".into(),
            "register",
        ));
    }
    None
}

fn is_mitai_like_form(s: &str) -> bool {
    s == "みたい"
        || s == "みたいだ"
        || s == "みたいです"
        || s.ends_with("みたい")
        || s.ends_with("みたいだ")
        || s.ends_with("みたいです")
}

fn is_you_like_form(s: &str) -> bool {
    s == "ようだ"
        || s == "ようです"
        || s == "よう"
        || s.ends_with("ようだ")
        || s.ends_with("ようです")
}

fn you_form_supplies_no_na(s: &str) -> bool {
    !s.contains('の') && !s.contains('な')
}

fn try_you_mitai_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let mitai_like = is_mitai_like_form(s);
    let you_like = is_you_like_form(s);

    // ×のみたい / ×なみたい — structural, never synonym.
    if mitai_like && (looks_like_noun_no_host(&before) || looks_like_na_stem_host(&before)) {
        return None;
    }
    // Bare noun/na-stem + よう without の/な in the fill — Incorrect, not synonym.
    if you_like && you_form_supplies_no_na(s) && looks_like_bare_noun_or_na_stem_host(&before) {
        return None;
    }
    // Verb/i-adj host + のよう… — Incorrect (formation also catches).
    if you_like
        && (s.starts_with('の') || s.contains("のよう"))
        && looks_like_plain_clause_host(&before)
    {
        return None;
    }

    // Synonym only when the swapped form is grammatical with the shown host.
    let mitai_grammatical =
        looks_like_plain_clause_host(&before) || looks_like_bare_noun_or_na_stem_host(&before);
    let you_grammatical = looks_like_plain_clause_host(&before) || looks_like_noun_no_host(&before);

    if (grammar_slug == "you-da" || card_has_you_da(targets)) && mitai_like {
        if !mitai_grammatical {
            return None;
        }
        return Some((
            "みたい is the casual twin of ようだ. This card is teaching ようだ / ようです.".into(),
            "synonym",
        ));
    }
    if (grammar_slug == "mitai" || card_has_mitai(targets)) && you_like {
        if !you_grammatical {
            return None;
        }
        return Some((
            "ようだ is more formal. This card is teaching casual みたい.".into(),
            "synonym",
        ));
    }
    // Register-flavoured cross: みたい on a ようです card (verb/clause host only).
    if card_has_you_da(targets)
        && targets.iter().any(|t| t.contains("ようです"))
        && (s == "みたい" || s == "みたいです" || s == "みたいだ")
        && mitai_grammatical
    {
        return Some((
            "みたいです is casual; this card wants ようです.".into(),
            "register",
        ));
    }
    None
}

fn hearsay_host_allows_sou_synonym(before: &str, s: &str) -> bool {
    looks_like_plain_verb_host(before)
        || looks_like_i_adj_host(before)
        || before.ends_with("ない")
        || before.ends_with("ている")
        || before.ends_with("てる")
        || before.ends_with('た')
        // Noun/na: hearsay needs だそうだ supplied in the fill.
        || s.starts_with("だそう")
        || s.contains("だそうだ")
        || s.contains("だそうです")
}

fn try_rashii_sou_synonym(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    hint: &str,
    jp_before: &str,
    jp_after: &str,
) -> Option<(String, &'static str)> {
    // "Typical of" らしい is lexical/typical, not hearsay — never offer そうだ synonym.
    if hint.contains("typical of") {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    if has_doubled_desu_error(s, &after) {
        return None;
    }

    let hearsay_like = is_hearsay_sou_form(s) || s == "そうだ" || s == "そうです";
    let rashii_like =
        s == "らしい" || s == "らしいです" || s.ends_with("らしい") || s.ends_with("らしいです");

    if (grammar_slug == "rashii" || card_has_rashii(targets)) && hearsay_like {
        if !hearsay_host_allows_sou_synonym(&before, s) {
            return None;
        }
        return Some((
            "そうだ also means hearsay. This card is teaching らしい.".into(),
            "synonym",
        ));
    }
    if (grammar_slug == "sou-da-hearsay" || card_has_hearsay_sou(targets)) && rashii_like {
        return Some((
            "らしい is close (apparently). This card is teaching hearsay そうだ.".into(),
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

fn contrast_ending_grammatical_after(before: &str, s: &str, after: &str) -> bool {
    if has_doubled_desu_error(s, after) {
        return false;
    }
    // Masu-stem / i-adj stem (い dropped): only appearance そう is grammatical.
    if looks_like_masu_stem_host(before) {
        return s == "そう" || matches_exact_or_emoji_prefix(s, "そう");
    }
    if looks_like_plain_clause_host(before) {
        // Plain clause: hearsay そうだ, ようだ, らしい, みたい — not bare stem そう.
        return matches!(
            s,
            "そうだ"
                | "そうです"
                | "ようだ"
                | "ようです"
                | "よう"
                | "らしい"
                | "らしいです"
                | "みたい"
                | "みたいだ"
                | "みたいです"
        ) || matches_exact_or_emoji_prefix(s, "そうです")
            || matches_exact_or_emoji_prefix(s, "そうだ")
            || matches_exact_or_emoji_prefix(s, "ようです")
            || matches_exact_or_emoji_prefix(s, "ようだ")
            || matches_exact_or_emoji_prefix(s, "らしいです")
            || matches_exact_or_emoji_prefix(s, "らしい")
            || matches_exact_or_emoji_prefix(s, "みたいです")
            || matches_exact_or_emoji_prefix(s, "みたいだ")
            || matches_exact_or_emoji_prefix(s, "みたい");
    }
    if looks_like_noun_no_host(before) {
        return matches!(s, "ようだ" | "ようです" | "よう")
            || matches_exact_or_emoji_prefix(s, "ようです")
            || matches_exact_or_emoji_prefix(s, "ようだ");
    }
    if looks_like_bare_noun_or_na_stem_host(before) {
        return matches!(
            s,
            "らしい"
                | "らしいです"
                | "みたい"
                | "みたいだ"
                | "みたいです"
                | "だそうだ"
                | "だそうです"
        ) || matches_exact_or_emoji_prefix(s, "らしいです")
            || matches_exact_or_emoji_prefix(s, "らしい")
            || matches_exact_or_emoji_prefix(s, "みたいです")
            || matches_exact_or_emoji_prefix(s, "みたいだ")
            || matches_exact_or_emoji_prefix(s, "みたい")
            || matches_exact_or_emoji_prefix(s, "だそうです")
            || matches_exact_or_emoji_prefix(s, "だそうだ");
    }
    // Unknown host: do not invent a cue near-miss.
    false
}

fn try_contrast_evidential_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
    jp_after: &str,
) -> Option<(String, &'static str)> {
    if grammar_slug != "contrast-evidential" {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let target_joined = targets.join("/");
    // Wrong evidential ending among the contrast set.
    let endings = [
        "そうだ",
        "そうです",
        "ようだ",
        "ようです",
        "らしい",
        "らしいです",
        "みたい",
        "みたいだ",
        "みたいです",
        "そう",
    ];
    if !endings
        .iter()
        .any(|e| s == *e || matches_exact_or_emoji_prefix(s, e))
    {
        return None;
    }
    if targets
        .iter()
        .any(|t| t == s || matches_exact_or_emoji_prefix(s, t))
    {
        return None;
    }
    if !contrast_ending_grammatical_after(&before, s, &after) {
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

/// Slug-gated polite↔plain for らしい / みたい (removed from global REGISTER_PAIRS).
fn try_unit15_evidential_register(
    norm_in: &str,
    targets: &[String],
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(norm_in);
    const MITAI_PAIRS: &[(&str, &str)] = &[
        ("みたいです", "みたいだ"),
        ("みたいです", "みたい"),
        ("みたいだ", "みたい"),
    ];
    const RASHII_PAIRS: &[(&str, &str)] = &[("らしいです", "らしい")];

    let hit = |pairs: &[(&str, &str)]| -> Option<bool> {
        for &(a, b) in pairs {
            if (s == a || matches_exact_or_emoji_prefix(s, a)) && targets.iter().any(|t| t == b) {
                return Some(true);
            }
            if (s == b || matches_exact_or_emoji_prefix(s, b)) && targets.iter().any(|t| t == a) {
                return Some(false);
            }
        }
        None
    };

    if let Some(user_was_polite) = hit(MITAI_PAIRS).or_else(|| hit(RASHII_PAIRS)) {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return Some((msg.into(), "register"));
    }
    None
}

/// Unit 15 near-misses → `(hint, category)`. Runs before structural Incorrect.
pub(super) fn try_unit15_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit15_slug(grammar_slug) {
        return None;
    }
    // Cross-pattern formation must not become AlmostRight synonym.
    let assembled = assemble_utterance(jp_before, norm_in, jp_after);
    if is_any_evidential_formation_error(&assembled, norm_in, jp_before, jp_after) {
        return None;
    }
    if is_unit15_structural_error(norm_in, targets, hint, grammar_slug, jp_after, jp_before) {
        return None;
    }
    if let Some(r) = try_kamo_deshou_synonym(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_kamo_register(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_unit15_evidential_register(norm_in, targets) {
        return Some(r);
    }
    if let Some(r) = try_you_mitai_near_miss(norm_in, targets, grammar_slug, jp_before) {
        return Some(r);
    }
    if let Some(r) =
        try_rashii_sou_synonym(norm_in, targets, grammar_slug, hint, jp_before, jp_after)
    {
        return Some(r);
    }
    if let Some(r) = try_appearance_on_hearsay(norm_in, targets, grammar_slug) {
        return Some(r);
    }
    if let Some(r) =
        try_contrast_evidential_near_miss(norm_in, targets, grammar_slug, jp_before, jp_after)
    {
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

    fn assert_formation_hard(
        norm_in: &str,
        targets: &[String],
        slug: &str,
        after: &str,
        before: &str,
    ) {
        assert!(
            try_unit15_near_miss(norm_in, targets, "", slug, after, before).is_none(),
            "near_miss must be None for formation error `{norm_in}` on {slug}"
        );
        assert!(
            is_unit15_structural_error(norm_in, targets, "", slug, after, before),
            "structural must be true for formation error `{norm_in}` on {slug}"
        );
    }

    #[test]
    fn unit15_cross_pattern_formation_not_near_miss() {
        let sou = [n("そうだ"), n("そうです")];
        for bad in [
            "だらしい",
            "だようだ",
            "のようだ",
            "なようだ",
            "のらしい",
            "いそうです",
            "😀だらしい",
            "😀いそうです",
        ] {
            assert_formation_hard(&n(bad), &sou, "sou-da-hearsay", "。", "降る");
        }
        assert_formation_hard(&n("選手だらしい"), &sou, "sou-da-hearsay", "。", "");
        assert_formation_hard(
            &n("😀選手だらしい"),
            &sou,
            "sou-da-hearsay",
            "。",
            "[彼|かれ]はプロ[選手|せんしゅ]",
        );
    }

    #[test]
    fn unit15_you_da_and_mitai_cross_formation() {
        let you = [n("ようだ"), n("ようです")];
        for bad in [
            "のみたい",
            "なみたいです",
            "だみたい",
            "学生のみたいだ",
            "静かなみたいだ",
            "降っているだそうだ",
            "😀のみたい",
        ] {
            assert_formation_hard(&n(bad), &you, "you-da", "。", "");
        }
        assert_formation_hard(&n("帰ったのようです"), &you, "you-da", "。", "");
        assert_formation_hard(&n("のようです"), &you, "you-da", "。", "帰った");

        let mitai = [n("みたい"), n("みたいだ"), n("みたいです")];
        for bad in ["字ようだ", "のようだ", "なようだ", "だようだ", "😀字ようだ"]
        {
            assert_formation_hard(&n(bad), &mitai, "mitai", "ね。", "字");
        }
        assert_formation_hard(&n("よう"), &mitai, "mitai", "に暖かいね。", "春");
        assert_formation_hard(&n("😀よう"), &mitai, "mitai", "に暖かいね。", "今日は春");
    }

    #[test]
    fn unit15_appearance_stem_and_doubled_desu() {
        let contrast_sou = [n("そう")];
        assert_formation_hard(
            &n("そうだ"),
            &contrast_sou,
            "contrast-evidential",
            "です。",
            "雨が降り",
        );
        assert_formation_hard(
            &n("ようです"),
            &contrast_sou,
            "contrast-evidential",
            "です。",
            "雨が降り",
        );
        assert_formation_hard(
            &n("降りそうだです"),
            &contrast_sou,
            "contrast-evidential",
            "",
            "",
        );
        assert_formation_hard(
            &n("降りようです"),
            &contrast_sou,
            "contrast-evidential",
            "",
            "",
        );

        let rashii = [n("らしい")];
        assert_formation_hard(&n("らしいです"), &rashii, "rashii", "です。", "降る");
        assert_formation_hard(&n("😀らしいです"), &rashii, "rashii", "です。", "降る");
        assert_formation_hard(&n("らしいですです"), &rashii, "rashii", "", "");

        let sou = [n("そうです")];
        assert_formation_hard(&n("そうですです"), &sou, "sou-da-hearsay", "", "");
        // Doubled です when the fill already ends with です and jp_after supplies です
        // (target must not equal the fill — exact targets short-circuit structural).
        assert_formation_hard(&n("らしいです"), &[n("らしい")], "rashii", "です。", "降る");
    }

    #[test]
    fn unit15_emoji_exact_helper() {
        let sou = [n("そうです"), n("そうだ")];
        assert_eq!(
            try_unit15_emoji_exact_correct(&n("😀そうです"), &sou, "sou-da-hearsay"),
            Some(n("そうです"))
        );
        assert!(try_unit15_emoji_exact_correct(&n("そうです"), &sou, "sou-da-hearsay").is_none());
        assert!(try_unit15_emoji_exact_correct(&n("😀そうです"), &sou, "te-form").is_none());
    }

    #[test]
    fn unit15_well_formed_answers_not_structural() {
        let sou = [n("そうです"), n("そうだ")];
        assert!(!is_unit15_structural_error(
            &n("そうです"),
            &sou,
            "",
            "sou-da-hearsay",
            "。",
            "降る",
        ));
        let you = [n("ようです")];
        assert!(!is_unit15_structural_error(
            &n("ようです"),
            &you,
            "",
            "you-da",
            "。",
            "降っている",
        ));
        let kamo = [n("かもしれません")];
        assert!(!is_unit15_structural_error(
            &n("かもしれません"),
            &kamo,
            "",
            "kamo-shirenai",
            "。",
            "降る",
        ));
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

        let (h2, cat2) = try_unit15_near_miss(&n("かも"), &kamo, "", "kamo-shirenai", "", "")
            .expect("かも register");
        assert_eq!(cat2, "register");
        assert!(h2.contains("かも"));

        // Well-formed verb host: みたい ↔ ようだ synonym.
        let you = [n("ようです")];
        let (_h3, cat3) =
            try_unit15_near_miss(&n("みたい"), &you, "", "you-da", "。", "降っている")
                .expect("みたい synonym after verb");
        assert_eq!(cat3, "synonym");

        let mitai = [n("みたいだ")];
        let (h4, cat4) =
            try_unit15_near_miss(&n("ようだ"), &mitai, "", "mitai", "。", "降っている")
                .expect("ようだ synonym after verb");
        assert_eq!(cat4, "synonym");
        assert!(h4.contains("みたい"));

        let rashii = [n("らしい")];
        let (h5, cat5) = try_unit15_near_miss(
            &n("そうだ"),
            &rashii,
            "apparently… • rain",
            "rashii",
            "。",
            "降る",
        )
        .expect("そうだ synonym on rashii after verb");
        assert_eq!(cat5, "synonym");
        assert!(h5.contains("らしい"));

        let sou = [n("そうです")];
        let (h6, cat6) =
            try_unit15_near_miss(&n("降りそうです"), &sou, "", "sou-da-hearsay", "", "")
                .expect("appearance on hearsay");
        assert_eq!(cat6, "synonym");
        assert!(h6.contains("looks like") || h6.contains("looks"));

        // Well-formed らしい on hearsay stays synonym (not formation).
        let (h_r, cat_r) =
            try_unit15_near_miss(&n("らしい"), &sou, "", "sou-da-hearsay", "。", "降る")
                .expect("らしい synonym on hearsay");
        assert_eq!(cat_r, "synonym");
        assert!(h_r.contains("らしい") || h_r.contains("そうだ"));

        // Emoji-prefixed near-miss still works.
        let (h7, _) = try_unit15_near_miss(&n("😀でしょう"), &kamo, "", "kamo-shirenai", "", "")
            .expect("emoji でしょう");
        assert!(h7.contains("かもしれない"));

        // Slug-gated らしい / みたい register (alts empty).
        let (h_reg, cat_reg) =
            try_unit15_near_miss(&n("らしいです"), &[n("らしい")], "", "rashii", "。", "降る")
                .expect("らしいです register");
        assert_eq!(cat_reg, "register");
        assert!(h_reg.contains("register") || h_reg.contains("polite") || h_reg.contains("casual"));
        let (_, cat_m) = try_unit15_near_miss(
            &n("みたい"),
            &[n("みたいです")],
            "",
            "mitai",
            "。",
            "降っている",
        )
        .expect("みたい register");
        assert_eq!(cat_m, "register");
    }

    #[test]
    fn unit15_ardin_host_gated_near_miss_probes() {
        let you = [n("ようだ"), n("ようです")];
        // 傘の + みたい → structural Incorrect (×のみたい)
        assert_formation_hard(&n("みたい"), &you, "you-da", "。", "傘の");
        // 元気な + みたいです → Incorrect
        assert_formation_hard(&n("みたいです"), &you, "you-da", "。", "元気な");

        let mitai = [n("みたい"), n("みたいだ"), n("みたいです")];
        // 子供の字 + ようだ → Incorrect (bare noun + よう)
        assert_formation_hard(&n("ようだ"), &mitai, "mitai", "ね。", "子供の字");
        // 春 + よう (jp_after に…) → Incorrect
        assert_formation_hard(&n("よう"), &mitai, "mitai", "に暖かいね。", "春");
        // 降っている + のようです → Incorrect
        assert_formation_hard(&n("のようです"), &mitai, "mitai", "。", "降っている");

        let rashii = [n("らしい"), n("らしいです")];
        // typical-of hint + そうだ → no synonym
        assert!(
            try_unit15_near_miss(
                &n("そうだ"),
                &rashii,
                "typical of • student-like clothing",
                "rashii",
                "。",
                "とても学生",
            )
            .is_none(),
            "typical-of must not offer hearsay synonym"
        );
        // May still be structural when assembled is malformed; either way not AlmostRight.
        // 本当 + そうだ → Incorrect (noun hearsay needs だそうだ)
        assert_formation_hard(&n("そうだ"), &rashii, "rashii", "よ。", "本当");
        // 降る + そうです with jp_after です → Incorrect (doubled です)
        assert_formation_hard(&n("そうです"), &rashii, "rashii", "です。", "降る");

        let contrast = [n("そう")];
        // Stem host: other evidentials are Incorrect, not cue near-miss.
        for bad in ["らしい", "みたい", "ようだ", "みたいです", "ようです"] {
            assert_formation_hard(&n(bad), &contrast, "contrast-evidential", "です。", "降り");
        }
        assert_formation_hard(
            &n("らしい"),
            &contrast,
            "contrast-evidential",
            "です。",
            "おいし",
        );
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

    #[test]
    fn unit15_review_p1_a_b_c_d_regressions() {
        // P1-A: plain-past た hosts + そうだ/そうです on you-da with jp_after="。" must not be structural error.
        let you = [n("ようだ"), n("ようです")];
        assert!(!is_unit15_structural_error(
            &n("そうだ"),
            &you,
            "",
            "you-da",
            "。",
            "[彼|かれ]は[風邪|かぜ]をひいた",
        ));
        assert!(!is_unit15_structural_error(
            &n("そうです"),
            &you,
            "",
            "you-da",
            "。",
            "[彼女|かのじょ]はとても[忙|いそが]しかった",
        ));

        // P1-B: all 5 you-da hosts with だそうだ / だそうです / いそうです -> hard Incorrect.
        for before in [
            "[彼|かれ]は[風邪|かぜ]をひいた",
            "[彼女|かのじょ]はとても[忙|いそが]しかった",
            "だれも[部屋|へや]にいない",
            "これは[彼|かれ]の[傘|かさ]の",
            "あの[人|ひと]は[元気|げんき]な",
        ] {
            for bad in [
                "だそうだ",
                "だそうです",
                "いそうです",
                "😀だそうだ",
                "😀いそうです",
            ] {
                assert_formation_hard(&n(bad), &you, "you-da", "。", before);
            }
        }
        // Bare noun without の/な taking だそうだ on rashii remains valid synonym.
        let rashii = [n("らしい"), n("らしいです")];
        assert!(!is_unit15_structural_error(
            &n("だそうだ"),
            &rashii,
            "apparently… • it's true",
            "rashii",
            "よ。",
            "その[話|はなし]は[本当|ほんとう]",
        ));
        assert!(
            try_unit15_near_miss(
                &n("だそうだ"),
                &rashii,
                "apparently… • it's true",
                "rashii",
                "よ。",
                "その[話|はなし]は[本当|ほんとう]",
            )
            .is_some_and(|(_, cat)| cat == "synonym")
        );
        assert!(
            try_unit15_near_miss(
                &n("だそうだ"),
                &rashii,
                "apparently… • it's true",
                "rashii",
                "よ。",
                "そのはなしはほんとう",
            )
            .is_some_and(|(_, cat)| cat == "synonym")
        );

        // P1-C: doubled copula ×だ+です on 降る【らしい】です。
        let rashii_only = [n("らしい")];
        assert_formation_hard(
            &n("そうだ"),
            &rashii_only,
            "rashii",
            "です。",
            "[明日|あした]は[雪|ゆき]が[降|ふ]る",
        );
        assert_formation_hard(
            &n("😀そうだ"),
            &rashii_only,
            "rashii",
            "です。",
            "[明日|あした]は[雪|ゆき]が[降|ふ]る",
        );
        for bad in [
            "そうだ",
            "ようだ",
            "みたいだ",
            "😀そうだ",
            "😀ようだ",
            "😀みたいだ",
        ] {
            assert_formation_hard(
                &n(bad),
                &rashii_only,
                "contrast-evidential",
                "です。",
                "[明日|あした]は[雪|ゆき]が[降|ふ]る",
            );
        }
        let (_, cat) = try_unit15_near_miss(
            &n("みたい"),
            &rashii_only,
            "(apparently) • apparently it will snow",
            "contrast-evidential",
            "です。",
            "[明日|あした]は[雪|ゆき]が[降|ふ]る",
        )
        .expect("みたい stays AlmostRight before です");
        assert_eq!(cat, "synonym");

        // P1-D: stem+そう contrast-evidential guards.
        let contrast_sou = [n("そう")];
        for bad in [
            "いそう",
            "いそうだ",
            "いそうです",
            "😀いそう",
            "😀いそうだ",
            "😀いそうです",
        ] {
            assert_formation_hard(
                &n(bad),
                &contrast_sou,
                "contrast-evidential",
                "です。",
                "[雨|あめ]が[降|ふ]り",
            );
        }
        for bad in [
            "いそうです",
            "いそうだ",
            "いそうだった",
            "😀いそうです",
            "😀いそうだ",
        ] {
            assert_formation_hard(
                &n(bad),
                &contrast_sou,
                "contrast-evidential",
                "ですね。",
                "このケーキ、おいし",
            );
        }
        assert!(!is_unit15_structural_error(
            &n("いそう"),
            &contrast_sou,
            "(looks like) • looks delicious",
            "contrast-evidential",
            "ですね。",
            "このケーキ、おいし",
        ));
    }
}
