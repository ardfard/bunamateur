//! Unit 15 grading: evidentials かもしれない / そうだ(hearsay) / ようだ / みたい / らしい,
//! contrast-evidential, and Part 2: はずだ / はずがない / って / がる / contrast-certainty.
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
//! - Part 2: はずだ / はずがない / って / がる / contrast-certainty (all strictly slug-gated)

/// Grammar slugs that own Unit 15 Part 1 evidential near-miss / structural logic.
const UNIT15_PART1_SLUGS: &[&str] = &[
    "kamo-shirenai",
    "sou-da-hearsay",
    "you-da",
    "mitai",
    "rashii",
    "contrast-evidential",
];

/// Grammar slugs that own Unit 15 Part 2 modality / quoting / 3rd-person logic.
const UNIT15_PART2_SLUGS: &[&str] = &[
    "hazu-da",
    "hazu-ga-nai",
    "tte",
    "garu",
    "contrast-certainty",
];

fn is_unit15_part1_slug(slug: &str) -> bool {
    UNIT15_PART1_SLUGS.contains(&slug)
}

fn is_unit15_part2_slug(slug: &str) -> bool {
    UNIT15_PART2_SLUGS.contains(&slug)
}

fn is_unit15_slug(slug: &str) -> bool {
    is_unit15_part1_slug(slug) || is_unit15_part2_slug(slug)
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
    if is_unit15_part2_slug(grammar_slug) {
        return is_unit15_part2_structural_error(
            norm_in,
            targets,
            grammar_slug,
            jp_after,
            jp_before,
            &assembled,
        );
    }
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
    if targets.iter().any(|t| t == "かもしれません")
        && (s == "かもしれないです" || matches_exact_or_emoji_prefix(s, "かもしれないです"))
    {
        return Some((
            "Colloquial polite かもしれないです is heard, though かもしれません is standard polite."
                .into(),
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
    if is_unit15_structural_error(norm_in, targets, hint, grammar_slug, jp_after, jp_before) {
        return None;
    }
    if is_unit15_part2_slug(grammar_slug) {
        return try_unit15_part2_near_miss(norm_in, targets, grammar_slug, jp_after, jp_before);
    }
    // Cross-pattern formation must not become AlmostRight synonym.
    let assembled = assemble_utterance(jp_before, norm_in, jp_after);
    if is_any_evidential_formation_error(&assembled, norm_in, jp_before, jp_after) {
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

// ---------------------------------------------------------------------------
// Unit 15 Part 2: はずだ / はずがない / って / がる / contrast-certainty
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part2HostKind {
    Empty,
    PlainClause,
    BareNoun,
    BareNaAdj,
    NounNo,
    NaAdjNa,
    MasuTail,
    TeTail,
    DaTail,
    Other,
}

fn ends_with_na_adj_kana_or_kanji(host: &str) -> bool {
    const EXTRA_NA: &[&str] = &[
        "静か",
        "しずか",
        "元気",
        "げんき",
        "簡単",
        "かんたん",
        "便利",
        "べんり",
        "きれい",
        "好き",
        "すき",
        "嫌い",
        "きらい",
        "大切",
        "たいせつ",
        "有名",
        "ゆうめい",
        "親切",
        "しんせつ",
        "大丈夫",
        "だいじょうぶ",
        "大変",
        "たいへん",
        "暇",
        "ひま",
        "安全",
        "あんぜん",
        "危険",
        "きけん",
        "複雑",
        "ふくざつ",
        "特別",
        "とくべつ",
        "上手",
        "じょうず",
        "下手",
        "へた",
        "得意",
        "とくい",
        "苦手",
        "にがて",
        "真面目",
        "まじめ",
        "素敵",
        "すてき",
        "立派",
        "りっぱ",
        "丈夫",
        "じょうぶ",
        "自由",
        "じゆう",
        "無理",
        "むり",
        "必要",
        "ひつよう",
        "重要",
        "じゅうよう",
        "大事",
        "だいじ",
        "にぎやか",
        "嫌",
        "いや",
    ];
    if EXTRA_NA.iter().any(|w| host.ends_with(w)) {
        return true;
    }
    let chars: Vec<char> = host.chars().collect();
    for len in 2..=6.min(chars.len()) {
        let tail: String = chars[chars.len() - len..].iter().collect();
        if crate::nlp::is_na_adjective_dict(&tail) {
            return true;
        }
    }
    false
}

fn ends_with_known_noun_kana_or_kanji(host: &str) -> bool {
    const COMMON_NOUNS: &[&str] = &[
        "学生",
        "がくせい",
        "先生",
        "せんせい",
        "雨",
        "あめ",
        "休み",
        "やすみ",
        "医者",
        "いしゃ",
        "会社員",
        "かいしゃいん",
        "友達",
        "ともだち",
        "子供",
        "こども",
        "子ども",
        "時計",
        "とけい",
        "漢字",
        "かんじ",
        "これ",
        "それ",
        "あれ",
        "どれ",
        "彼",
        "かれ",
        "彼女",
        "かのじょ",
        "日本",
        "にほん",
        "日本語",
        "にほんご",
        "本当",
        "ほんとう",
    ];
    if COMMON_NOUNS.iter().any(|w| host.ends_with(w)) {
        return true;
    }
    let chars: Vec<char> = host.chars().collect();
    for len in 2..=6.min(chars.len()) {
        let tail: String = chars[chars.len() - len..].iter().collect();
        if crate::nlp::is_non_i_adj_word(&tail) && !crate::nlp::is_na_adjective_dict(&tail) {
            return true;
        }
    }
    false
}

fn classify_part2_host(before: &str) -> Part2HostKind {
    if before.is_empty() {
        return Part2HostKind::Empty;
    }
    let wk = crate::nlp::WkSubjectLookup::default();
    let analysis = crate::nlp::analyze_japanese_text(before, &wk);
    let tokens = &analysis.tokens;
    let Some(last) = tokens.last() else {
        return Part2HostKind::Empty;
    };
    if last.surface.ends_with("ます")
        || last.surface.ends_with("ません")
        || last.surface.ends_with("ました")
        || last.surface.ends_with("ませんでした")
    {
        return Part2HostKind::MasuTail;
    }
    if last.surface == "だ" && last.pos == "auxiliary" {
        return Part2HostKind::DaTail;
    }
    if matches!(last.surface.as_str(), "て" | "で")
        || (last.pos == "verb" && (last.surface.ends_with('て') || last.surface.ends_with('で')))
        || (last.pos == "i-adj" && last.surface.ends_with("くて"))
    {
        return Part2HostKind::TeTail;
    }
    if last.surface == "の" && last.pos == "particle" {
        if tokens.len() >= 2 {
            let prev = &tokens[tokens.len() - 2];
            if matches!(
                prev.pos.as_str(),
                "noun" | "pronoun" | "number" | "suffix" | "na-adj"
            ) {
                return Part2HostKind::NounNo;
            }
            if prev.pos == "other"
                && let Some(stem) = before.strip_suffix('の')
                && ends_with_known_noun_kana_or_kanji(stem)
            {
                return Part2HostKind::NounNo;
            }
        }
        return Part2HostKind::Other;
    }
    if last.surface == "な" && matches!(last.pos.as_str(), "particle" | "auxiliary") {
        if tokens.len() >= 2 {
            let prev = &tokens[tokens.len() - 2];
            if prev.pos == "na-adj" || crate::nlp::is_na_adjective_dict(&prev.surface) {
                return Part2HostKind::NaAdjNa;
            }
            if prev.pos == "other"
                && let Some(stem) = before.strip_suffix('な')
                && ends_with_na_adj_kana_or_kanji(stem)
            {
                return Part2HostKind::NaAdjNa;
            }
        }
        return Part2HostKind::Other;
    }
    if last.pos == "na-adj" {
        return Part2HostKind::BareNaAdj;
    }
    if matches!(last.pos.as_str(), "noun" | "pronoun" | "number" | "suffix") {
        if ends_with_na_adj_kana_or_kanji(before) {
            return Part2HostKind::BareNaAdj;
        }
        return Part2HostKind::BareNoun;
    }
    if last.pos == "verb" || last.pos == "i-adj" {
        return Part2HostKind::PlainClause;
    }
    if last.pos == "auxiliary"
        && matches!(
            last.surface.as_str(),
            "ない"
                | "なかった"
                | "だった"
                | "じゃない"
                | "ではない"
                | "じゃなかった"
                | "ではなかった"
                | "たい"
                | "たかった"
                | "たくない"
                | "らしい"
                | "ようだ"
                | "みたいだ"
        )
    {
        return Part2HostKind::PlainClause;
    }
    // Fallback for shattered kana hosts (e.g. ゆうめい / せんせい / おかしい).
    if ends_with_na_adj_kana_or_kanji(before) {
        return Part2HostKind::BareNaAdj;
    }
    if ends_with_known_noun_kana_or_kanji(before) {
        return Part2HostKind::BareNoun;
    }
    if looks_like_i_adj_host(before)
        || before.ends_with("かった")
        || before.ends_with("ない")
        || before.ends_with("った")
        || looks_like_plain_verb_host(before)
    {
        return Part2HostKind::PlainClause;
    }
    Part2HostKind::Other
}

fn is_hazu_ga_nai_negative_confusion(s: &str) -> bool {
    const CONFUSED: &[&str] = &[
        "はずじゃない",
        "はずではない",
        "はずじゃありません",
        "はずではありません",
        "はずじゃなかった",
        "はずではなかった",
        "はずじゃありませんでした",
        "はずではありませんでした",
    ];
    CONFUSED.iter().any(|p| s.contains(p))
}

fn has_hazu_attachment_error(s: &str, assembled: &str, before: &str, after: &str) -> bool {
    if has_doubled_desu_error(s, after) {
        return true;
    }
    if matches!(s, "はず" | "はずな" | "のはず" | "なはず")
        && (after.is_empty() || after.starts_with('。'))
    {
        return true;
    }
    if s.starts_with("だはず")
        || s.starts_with("ますはず")
        || s.starts_with("ませんはず")
        || s.starts_with("ましたはず")
        || s.starts_with("ませんでしたはず")
        || s.starts_with("てはず")
        || s.starts_with("ではず")
    {
        return true;
    }
    if surface_or_assembled_has(s, assembled, "ますはず")
        || surface_or_assembled_has(s, assembled, "ませんはず")
        || surface_or_assembled_has(s, assembled, "ましたはず")
        || assembled.contains("ないないはず")
    {
        return true;
    }
    if s.starts_with("ないはず") && !before.is_empty() {
        let host = classify_part2_host(before);
        if matches!(
            host,
            Part2HostKind::PlainClause
                | Part2HostKind::BareNoun
                | Part2HostKind::BareNaAdj
                | Part2HostKind::NounNo
                | Part2HostKind::NaAdjNa
                | Part2HostKind::MasuTail
                | Part2HostKind::TeTail
                | Part2HostKind::DaTail
        ) && !before.ends_with("じゃ")
            && !before.ends_with("では")
        {
            return true;
        }
    }
    // Check assembled host right before はず using full morphological analysis.
    if let Some(hazu_idx) = assembled.rfind("はず") {
        let host_str = &assembled[..hazu_idx];
        let tail = &assembled[hazu_idx + "はず".len()..];
        if tail.is_empty() && (after.is_empty() || after.starts_with('。')) {
            return true;
        }
        if !host_str.is_empty() {
            let host_kind = classify_part2_host(host_str);
            if matches!(
                host_kind,
                Part2HostKind::BareNoun
                    | Part2HostKind::BareNaAdj
                    | Part2HostKind::MasuTail
                    | Part2HostKind::TeTail
                    | Part2HostKind::DaTail
            ) && !host_str.ends_with("そんな")
                && !host_str.ends_with("こんな")
                && !host_str.ends_with("あんな")
                && !host_str.ends_with("どんな")
            {
                return true;
            }
            if let Some(before_no) = host_str.strip_suffix('の') {
                let inner_kind = classify_part2_host(before_no);
                if matches!(
                    inner_kind,
                    Part2HostKind::PlainClause
                        | Part2HostKind::BareNaAdj
                        | Part2HostKind::MasuTail
                        | Part2HostKind::TeTail
                        | Part2HostKind::DaTail
                ) {
                    return true;
                }
            }
            if let Some(before_na) = host_str.strip_suffix('な')
                && !host_str.ends_with("そんな")
                && !host_str.ends_with("こんな")
                && !host_str.ends_with("あんな")
                && !host_str.ends_with("どんな")
            {
                let inner_kind = classify_part2_host(before_na);
                if matches!(
                    inner_kind,
                    Part2HostKind::BareNoun
                        | Part2HostKind::PlainClause
                        | Part2HostKind::MasuTail
                        | Part2HostKind::TeTail
                        | Part2HostKind::DaTail
                ) {
                    return true;
                }
            }
        }
    }
    // Also check fill prefix on blank when assembled failed to contain はず (shouldn't happen, safe).
    let before_kind = classify_part2_host(before);
    if s.starts_with("のはず") && before_kind != Part2HostKind::BareNoun && !before.is_empty() {
        return true;
    }
    if s.starts_with("なはず") && before_kind != Part2HostKind::BareNaAdj && !before.is_empty() {
        return true;
    }
    false
}

fn is_tte_reporting_after(after: &str) -> bool {
    after.starts_with("言っ")
        || after.starts_with("いっ")
        || after.starts_with("聞い")
        || after.starts_with("きい")
        || after.starts_with("書い")
        || after.starts_with("かい")
        || after.starts_with("思")
        || after.starts_with("おも")
}

fn is_tte_sentence_end_after(after: &str) -> bool {
    after.is_empty() || after == "よ" || after == "ね" || after == "よね"
}

fn has_tte_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    assembled: &str,
) -> bool {
    if has_doubled_desu_error(s, after) {
        return true;
    }
    if matches!(s, "とって" | "てって" | "なって" | "のって")
        || s.starts_with("とって")
        || s.starts_with("てって")
        || s.starts_with("ますって")
        || s.starts_with("ですって")
    {
        return true;
    }
    // Doubled reporting verb when jp_after already supplies 言っていた / 聞いた etc.
    if (after.starts_with("言っ")
        || after.starts_with("いっ")
        || after.starts_with("聞い")
        || after.starts_with("きい"))
        && (s.contains("言っ")
            || s.contains("いっ")
            || s.contains("聞い")
            || s.contains("きい")
            || s.ends_with("ってた")
            || s.ends_with("ていた"))
    {
        return true;
    }
    // Missing だ on quoting noun/な-adj hearsay cards (targets == ["だって"]).
    let targets_only_datte = !targets.is_empty() && targets.iter().all(|t| t == "だって");
    if targets_only_datte && s == "って" {
        return true;
    }
    let before_kind = classify_part2_host(before);
    // Explanatory んだって / なんだって must match host POS and hearsay/quoting context.
    let hearsay_or_quote_after = is_tte_sentence_end_after(after) || is_tte_reporting_after(after);
    if s == "んだって"
        && before_kind != Part2HostKind::Empty
        && (before_kind != Part2HostKind::PlainClause || !hearsay_or_quote_after)
    {
        return true;
    }
    if s == "なんだって"
        && before_kind != Part2HostKind::Empty
        && (!matches!(
            before_kind,
            Part2HostKind::BareNoun | Part2HostKind::BareNaAdj
        ) || !hearsay_or_quote_after)
    {
        return true;
    }
    // ×だって / ×だってば after verb / い-adj plain clause, OR on topic って cards.
    if s == "だってば" {
        return true;
    }
    if s.starts_with("だって") || s.starts_with("だっと") {
        if before_kind == Part2HostKind::PlainClause {
            return true;
        }
        if !targets.is_empty() && targets.iter().all(|t| t == "って") {
            return true;
        }
    }
    if (s.starts_with("だそう") || s.starts_with("だと"))
        && before_kind == Part2HostKind::PlainClause
    {
        return true;
    }
    if (s.starts_with("って") || s.starts_with("だって"))
        && matches!(
            before_kind,
            Part2HostKind::MasuTail | Part2HostKind::TeTail | Part2HostKind::DaTail
        )
    {
        return true;
    }
    // Noun/na-adj hearsay ×そうだ without だ (明日は休みそうだ).
    if before_kind == Part2HostKind::BareNoun && matches!(s, "そうだ" | "そうです") {
        return true;
    }
    // Full-form bad だって inside assembled/s (e.g. 来るだって, おいしいだって, 忙しかっただって, これだって何),
    // while distinguishing explanatory んだって / なんだって from bare だって.
    if let Some(idx) = assembled.find("だって") {
        let host_before = &assembled[..idx];
        let rest_after = &assembled[idx + "だって".len()..];
        if let Some(host_stem) = host_before.strip_suffix("なん") {
            let ok_after =
                is_tte_sentence_end_after(rest_after) || is_tte_reporting_after(rest_after);
            let hk = classify_part2_host(host_stem);
            if !host_stem.is_empty()
                && (!matches!(hk, Part2HostKind::BareNoun | Part2HostKind::BareNaAdj) || !ok_after)
            {
                return true;
            }
        } else if let Some(host_stem) = host_before.strip_suffix('ん') {
            let ok_after =
                is_tte_sentence_end_after(rest_after) || is_tte_reporting_after(rest_after);
            let hk = classify_part2_host(host_stem);
            if !host_stem.is_empty() && (hk != Part2HostKind::PlainClause || !ok_after) {
                return true;
            }
        } else if !host_before.is_empty() {
            let hk = classify_part2_host(host_before);
            if hk == Part2HostKind::PlainClause {
                return true;
            }
            if targets.iter().all(|t| t == "って") && !rest_after.is_empty() {
                return true;
            }
        }
    }
    false
}

fn garu_has_first_person_declarative(before: &str, jp_after: &str) -> bool {
    if jp_after.contains('？') || jp_after.contains('?') {
        return false;
    }
    if before.contains("ころ") || before.contains("頃") {
        return false;
    }
    const FIRST_PERSON: &[&str] = &[
        "私は",
        "私が",
        "僕は",
        "僕が",
        "俺は",
        "俺が",
        "わたしは",
        "わたしが",
        "ぼくは",
        "ぼくが",
        "おれは",
        "おれが",
    ];
    FIRST_PERSON.iter().any(|p| before.contains(p))
}

fn has_garu_structural_error(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
    jp_after: &str,
    assembled: &str,
) -> bool {
    if has_doubled_desu_error(s, after)
        || s.ends_with("がるです")
        || s.ends_with("がったです")
        || s.ends_with("がっているです")
        || s.ends_with("がっていたです")
    {
        return true;
    }
    // Incomplete stem or bare て-form before 。 / EOF.
    if (after.is_empty() || after.starts_with('。'))
        && matches!(
            s,
            "が" | "がっ"
                | "がり"
                | "がら"
                | "がれ"
                | "がって"
                | "たが"
                | "たがっ"
                | "たがり"
                | "たがら"
                | "たがれ"
                | "たがって"
        )
    {
        return true;
    }
    // Bad godan conjugation tails of がる.
    for bad in [
        "がるない",
        "がるます",
        "がりた",
        "がりて",
        "がてる",
        "がていた",
        "がています",
        "がりない",
        "がらなった",
        "がるだった",
    ] {
        if s.contains(bad) {
            return true;
        }
    }
    // 1st-person declarative using 〜がる / 〜たがる.
    if garu_has_first_person_declarative(assembled, jp_after)
        && (s.contains("がる") || s.contains("がり") || s.contains("がっ") || s.contains("がら"))
    {
        return true;
    }
    // Wrong stem connector prefixes on blank fill.
    const BAD_PREFIXES: &[&str] = &[
        "いが",
        "なが",
        "だが",
        "のが",
        "だたが",
        "のたが",
        "いたが",
        "ますたが",
        "ますが",
        "ませんたが",
        "ましたたが",
        "るたが",
        "くたが",
        "うたが",
        "すたが",
        "つたが",
        "むたが",
        "ぶたが",
        "ぬたが",
        "ぐたが",
        "てたが",
        "たたが",
        "でたが",
    ];
    if BAD_PREFIXES.iter().any(|p| s.starts_with(p)) {
        return true;
    }
    // Full-form attachment errors in s or assembled.
    const BAD_FULL_SNIPPETS: &[&str] = &[
        "寒いが",
        "さむいが",
        "寒いたが",
        "さむいたが",
        "欲しいが",
        "ほしいが",
        "欲しいたが",
        "ほしいたが",
        "暑いが",
        "あついが",
        "怖いが",
        "こわいが",
        "痛いが",
        "いたいが",
        "嬉しいが",
        "うれしいが",
        "悲しいが",
        "かなしいが",
        "寂しいが",
        "さびしいが",
        "眠いが",
        "ねむいが",
        "重いが",
        "おもいが",
        "嫌なが",
        "いやなが",
        "嫌なたが",
        "いやなたが",
        "残念なが",
        "ざんねんなが",
        "不思議なが",
        "ふしぎなが",
        "得意なが",
        "とくいなが",
        "苦手なが",
        "にがてなが",
        "行きがる",
        "いきがる",
        "見がる",
        "出がる",
        "食べがる",
        "行くたが",
        "いくたが",
        "食べるたが",
        "たべるたが",
        "見るたが",
        "みるたが",
        "出るたが",
        "でるたが",
        "飲むたが",
        "のむたが",
        "読むたが",
        "よむたが",
        "書くたが",
        "かくたが",
        "待つたが",
        "まつたが",
        "遊ぶたが",
        "あそぶたが",
        "話すたが",
        "はなすたが",
        "するたが",
        "来るたが",
        "くるたが",
        "帰るたが",
        "かえるたが",
        "買うたが",
        "かうたが",
        "ますたが",
        "行ってたが",
        "見てたが",
        "食べてたが",
    ];
    for pat in BAD_FULL_SNIPPETS {
        if let Some(idx) = assembled.find(pat) {
            let after_ga = &assembled[idx + pat.len()..];
            if pat.ends_with("がる")
                || after_ga.starts_with('る')
                || after_ga.starts_with('り')
                || after_ga.starts_with('っ')
                || after_ga.starts_with('ら')
                || after_ga.starts_with('れ')
            {
                return true;
            }
        }
    }
    // Stem-family mismatch on adj vs verb-stem blanks.
    let targets_want_tagaru = !targets.is_empty() && targets.iter().all(|t| t.contains("たが"));
    let targets_want_garu = !targets.is_empty()
        && targets
            .iter()
            .all(|t| t.contains('が') && !t.contains("たが"));
    if targets_want_garu
        && (s.starts_with("たが")
            || s.starts_with("たい")
            || s.starts_with("たかっ")
            || s.starts_with("たくな"))
    {
        return true;
    }
    if targets_want_tagaru
        && (s.starts_with("が")
            || matches!(s, "い" | "いです" | "かった" | "かったです" | "くない"))
    {
        return true;
    }
    if (before.ends_with('嫌') || before.ends_with("いや"))
        && (s.starts_with('い') || s.starts_with('だ'))
    {
        return true;
    }
    false
}

fn has_contrast_certainty_structural_error(
    s: &str,
    before: &str,
    after: &str,
    assembled: &str,
) -> bool {
    if has_doubled_desu_error(s, after) || has_kamo_formation_error(s, assembled) {
        return true;
    }
    if (s.contains("はず") || assembled.contains("はず"))
        && has_hazu_attachment_error(s, assembled, before, after)
    {
        return true;
    }
    // Incomplete bare はず / かもです / かもしれないだ.
    if matches!(s, "はず" | "はずな" | "のはず" | "なはず") {
        return true;
    }
    if surface_or_assembled_has(s, assembled, "だかもしれ")
        || surface_or_assembled_has(s, assembled, "ますかもしれ")
        || surface_or_assembled_has(s, assembled, "てかもしれ")
        || surface_or_assembled_has(s, assembled, "でかもしれ")
        || surface_or_assembled_has(s, assembled, "なかもしれ")
        || surface_or_assembled_has(s, assembled, "のかもし")
        || s.ends_with("かもしれないだ")
        || s.ends_with("かもしれませんです")
    {
        return true;
    }
    if s.starts_with("だでしょ")
        || s.starts_with("だだろ")
        || s.starts_with("のでしょ")
        || s.starts_with("のだろ")
        || s.starts_with("なでしょ")
        || s.starts_with("なだろ")
        || s.starts_with("ますでしょ")
        || s.starts_with("ますだろ")
        || s.starts_with("てでしょ")
        || s.starts_with("てだろ")
        || s.ends_with("でしょうです")
        || s.ends_with("だろうです")
        || s.ends_with("でしょうだ")
        || s.ends_with("だろうだ")
    {
        return true;
    }
    // Check assembled for ×だでしょう / ×だだろう / ×ますでしょう / ×なでしょう.
    for bad in [
        "だでしょう",
        "だだろう",
        "ますでしょう",
        "ますだろう",
        "なでしょう",
        "なだろう",
    ] {
        if assembled.contains(bad) {
            return true;
        }
    }
    let host = classify_part2_host(before);
    (s.starts_with("でしょう")
        || s.starts_with("だろう")
        || s.starts_with("かもしれ")
        || s == "かも")
        && matches!(
            host,
            Part2HostKind::NounNo
                | Part2HostKind::NaAdjNa
                | Part2HostKind::MasuTail
                | Part2HostKind::TeTail
                | Part2HostKind::DaTail
        )
}

fn is_unit15_part2_structural_error(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    assembled: &str,
) -> bool {
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let assembled = strip_decorative_prefix(assembled);

    match grammar_slug {
        "hazu-da" => has_hazu_attachment_error(s, assembled, &before, &after),
        "hazu-ga-nai" => {
            is_hazu_ga_nai_negative_confusion(s)
                || has_hazu_attachment_error(s, assembled, &before, &after)
        }
        "tte" => has_tte_structural_error(s, targets, &before, &after, assembled),
        "garu" => has_garu_structural_error(s, targets, &before, &after, jp_after, assembled),
        "contrast-certainty" => {
            has_contrast_certainty_structural_error(s, &before, &after, assembled)
        }
        _ => false,
    }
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

fn strip_hazu_no_na(s: &str) -> (&str, &str) {
    if let Some(rest) = s.strip_prefix('の') {
        ("の", rest)
    } else if let Some(rest) = s.strip_prefix('な') {
        ("な", rest)
    } else {
        ("", s)
    }
}

fn try_hazu_da_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_error(s, after) {
        return None;
    }
    let (in_pre, in_tail) = strip_hazu_no_na(s);
    for t in targets {
        let (t_pre, t_tail) = strip_hazu_no_na(t);
        if in_pre == t_pre {
            // Register
            match (in_tail, t_tail) {
                ("はずです", "はずだ") | ("はずでした", "はずだった") => {
                    return Some(register_msg(true));
                }
                ("はずだ", "はずです") | ("はずだった", "はずでした") => {
                    return Some(register_msg(false));
                }
                // Tense
                ("はずだ", "はずだった")
                | ("はずです", "はずでした")
                | ("はずなのに", "はずだったのに") => {
                    return Some(tense_msg(true));
                }
                ("はずだった", "はずだ")
                | ("はずでした", "はずです")
                | ("はずだったのに", "はずなのに") => {
                    return Some(tense_msg(false));
                }
                // Polarity (はずだ ↔ はずがない / はずはない)
                ("はずだ", "はずがない")
                | ("はずだ", "はずはない")
                | ("はずです", "はずがありません")
                | ("はずです", "はずはありません") => return Some(polarity_msg(true)),
                ("はずがない", "はずだ")
                | ("はずはない", "はずだ")
                | ("はずがありません", "はずです")
                | ("はずはありません", "はずです") => return Some(polarity_msg(false)),
                _ => {}
            }
        }
    }
    // Cross polite/casual polarity (e.g. はずがない on はずです or はずはありません on はずだ)
    if targets.iter().any(|t| {
        let (t_pre, t_tail) = strip_hazu_no_na(t);
        t_pre == in_pre && matches!(t_tail, "はずだ" | "はずです")
    }) && matches!(
        in_tail,
        "はずがない" | "はずがありません" | "はずはない" | "はずはありません"
    ) {
        return Some(polarity_msg(false));
    }
    // Full-form verb/adj polarity inside はずだ (e.g. 降らないはずだ vs 降るはずだ)
    if before.is_empty() {
        for ending in ["はずです", "はずだ", "はずでした", "はずだった"] {
            if let Some(in_host) = s.strip_suffix(ending) {
                for t in targets {
                    if let Some(t_host) = t.strip_suffix(ending) {
                        if super::expected_plain_negative(t_host).as_deref() == Some(in_host) {
                            return Some(polarity_msg(false));
                        }
                        if super::expected_plain_negative(in_host).as_deref() == Some(t_host) {
                            return Some(polarity_msg(true));
                        }
                    }
                }
            }
        }
    }
    None
}

fn try_hazu_ga_nai_near_miss(
    s: &str,
    targets: &[String],
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_error(s, after) {
        return None;
    }
    let (in_pre, in_tail) = strip_hazu_no_na(s);
    let is_present_hazu_nai = |tail: &str| {
        matches!(
            tail,
            "はずがない" | "はずがありません" | "はずはない" | "はずはありません"
        )
    };
    let is_past_hazu_nai = |tail: &str| {
        matches!(
            tail,
            "はずがなかった"
                | "はずがありませんでした"
                | "はずはなかった"
                | "はずはありませんでした"
        )
    };
    let dropped_ga_present = matches!(in_tail, "はずない" | "はずないです");
    let dropped_ga_past = matches!(in_tail, "はずなかった" | "はずなかったです");
    for t in targets {
        let (t_pre, t_tail) = strip_hazu_no_na(t);
        if in_pre != t_pre {
            continue;
        }
        // Dropped が (e.g. はずない / はずないです / はずなかった)
        if dropped_ga_present {
            if is_present_hazu_nai(t_tail) {
                return Some((
                    "Casual speech sometimes drops が (はずない), though はずがない / はずはない is standard.".into(),
                    "register",
                ));
            }
            if is_past_hazu_nai(t_tail) {
                return Some(tense_msg(true));
            }
        }
        if dropped_ga_past {
            if is_past_hazu_nai(t_tail) {
                return Some((
                    "Casual speech sometimes drops が (はずない), though はずがない / はずはない is standard.".into(),
                    "register",
                ));
            }
            if is_present_hazu_nai(t_tail) {
                return Some(tense_msg(false));
            }
        }
        // Register
        match (in_tail, t_tail) {
            ("はずがありません", "はずがない")
            | ("はずはありません", "はずはない")
            | ("はずがありませんでした", "はずがなかった")
            | ("はずはありませんでした", "はずはなかった") => {
                return Some(register_msg(true));
            }
            ("はずがない", "はずがありません")
            | ("はずはない", "はずはありません")
            | ("はずがなかった", "はずがありませんでした")
            | ("はずはなかった", "はずはありませんでした") => {
                return Some(register_msg(false));
            }
            _ => {}
        }
        // Tense
        if is_present_hazu_nai(in_tail) && is_past_hazu_nai(t_tail) {
            return Some(tense_msg(true));
        }
        if is_past_hazu_nai(in_tail) && is_present_hazu_nai(t_tail) {
            return Some(tense_msg(false));
        }
        // Polarity
        if matches!(in_tail, "はずだ" | "はずです" | "はずだった" | "はずでした")
            && (is_present_hazu_nai(t_tail) || is_past_hazu_nai(t_tail))
        {
            return Some(polarity_msg(true));
        }
    }
    None
}

fn try_tte_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    let host = classify_part2_host(before);
    let after_reporting = is_tte_reporting_after(after);
    let after_sentence_end = is_tte_sentence_end_after(after);

    // 1. Quoting before reporting verb (e.g. 来る【って】言っていたよ)
    if after_reporting {
        if host == Part2HostKind::PlainClause {
            if s == "と" {
                return Some((
                    "と is the standard/neutral quoting particle; って is casual spoken speech."
                        .into(),
                    "register",
                ));
            }
            if s == "んだって" {
                return Some((
                    "Adding 〜んだ adds explanatory tone; here bare って / だって is expected."
                        .into(),
                    "register",
                ));
            }
        }
        if matches!(host, Part2HostKind::BareNoun | Part2HostKind::BareNaAdj) {
            if s == "だと" {
                return Some((
                    "だと is the standard/neutral quoting form; だって is casual spoken speech."
                        .into(),
                    "register",
                ));
            }
            if s == "なんだって" {
                return Some((
                    "Adding 〜んだ adds explanatory tone; here bare って / だって is expected."
                        .into(),
                    "register",
                ));
            }
        }
        return None;
    }

    // 2. Sentence-final hearsay (e.g. 休み【だって】。 / おいしい【って】。 / 忙しかった【って】。)
    if after_sentence_end {
        if host == Part2HostKind::PlainClause {
            if matches!(s, "そうだ" | "そうです") {
                return Some((
                    "そうだ / そうです is the standard hearsay form; sentence-final って is casual spoken speech.".into(),
                    "register",
                ));
            }
            if matches!(s, "らしい" | "らしいです") {
                return Some((
                    "らしい also reports secondhand info ('apparently'); this card is teaching casual って.".into(),
                    "synonym",
                ));
            }
            if s == "んだって" {
                return Some((
                    "Adding 〜んだ adds explanatory tone; here bare って / だって is expected."
                        .into(),
                    "register",
                ));
            }
            if matches!(
                s,
                "と言っていた" | "と言っていました" | "と言った" | "と言いました"
            ) {
                return Some((
                    "と言っていた is standard/explicit; sentence-final って is the casual spoken shortcut.".into(),
                    "register",
                ));
            }
            if matches!(
                s,
                "っていっていた"
                    | "って言っていた"
                    | "って言っていました"
                    | "って言った"
                    | "って言いました"
                    | "っていった"
                    | "っていいました"
            ) {
                return Some((
                    "Sentence-final って quotes this on its own — use bare って (or と言っていた in standard speech).".into(),
                    "register",
                ));
            }
        }
        if matches!(host, Part2HostKind::BareNoun | Part2HostKind::BareNaAdj) {
            if matches!(s, "だそうだ" | "だそうです") {
                return Some((
                    "だそうだ / だそうです is the standard hearsay form; だって is casual spoken speech.".into(),
                    "register",
                ));
            }
            if matches!(s, "らしい" | "らしいです") {
                return Some((
                    "らしい also reports secondhand info ('apparently'); this card is teaching casual だって.".into(),
                    "synonym",
                ));
            }
            if s == "なんだって" {
                return Some((
                    "Adding 〜んだ adds explanatory tone; here bare って / だって is expected."
                        .into(),
                    "register",
                ));
            }
            if matches!(
                s,
                "だと言っていた" | "だと言っていました" | "だと言った" | "だと言いました"
            ) {
                return Some((
                    "だと言っていた is standard/explicit; だって is the casual spoken shortcut."
                        .into(),
                    "register",
                ));
            }
            if matches!(
                s,
                "だって言っていた" | "だって言っていました" | "だって言った" | "だって言いました"
            ) {
                return Some((
                    "Sentence-final だって quotes this on its own — use bare だって (or だと言っていた in standard speech).".into(),
                    "register",
                ));
            }
        }
        return None;
    }

    // 3. Casual topic (e.g. これ【って】何？ / 漢字【って】難しいよね)
    if targets.iter().any(|t| t == "って")
        && matches!(host, Part2HostKind::BareNoun | Part2HostKind::BareNaAdj)
    {
        if s == "は" {
            return Some((
                "は is standard; って is the casual spoken topic marker.".into(),
                "register",
            ));
        }
        if matches!(s, "とは" | "というのは" | "っていうのは") {
            return Some((
                "とは / というのは is the standard explanatory topic marker; って is casual spoken speech.".into(),
                "register",
            ));
        }
    }
    None
}

fn try_garu_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    jp_after: &str,
) -> Option<(String, &'static str)> {
    if garu_has_first_person_declarative(before, jp_after) {
        return None;
    }
    let targets_want_tagaru = !targets.is_empty() && targets.iter().all(|t| t.starts_with("たが"));
    let targets_want_garu = !targets.is_empty() && targets.iter().all(|t| t.starts_with("が"));

    // Direct 1st-person wish/feeling confusion (ほしい / たい / direct い-adj) on 3rd-person cards.
    if targets_want_garu {
        if (before.ends_with("欲し") || before.ends_with("ほし"))
            && matches!(
                s,
                "い" | "いです" | "かった" | "かったです" | "くない" | "くないです"
            )
        {
            return Some((
                "ほしい expresses the speaker's own wish; for a third person's observable wish use 〜がる / 〜がっている.".into(),
                "synonym",
            ));
        }
        if (before.ends_with('寒')
            || before.ends_with("さむ")
            || before.ends_with('暑')
            || before.ends_with('怖')
            || before.ends_with('痛')
            || before.ends_with("嬉し")
            || before.ends_with("悲し")
            || before.ends_with("寂し")
            || before.ends_with('眠'))
            && matches!(
                s,
                "い" | "いです" | "かった" | "かったです" | "くない" | "くないです"
            )
        {
            return Some((
                "Direct い-adjectives express the speaker's own sensation; for a third person's observable feeling use 〜がる / 〜がります.".into(),
                "synonym",
            ));
        }
    }
    if targets_want_tagaru
        && matches!(
            s,
            "たい"
                | "たいです"
                | "たかった"
                | "たかったです"
                | "たくない"
                | "たくないです"
                | "たくありません"
                | "たくなかった"
                | "たくなかったです"
        )
    {
        return Some((
            "たい expresses the speaker's own wish; for a third person's observable wish use 〜たがる / 〜たがっています.".into(),
            "synonym",
        ));
    }
    if before.is_empty() {
        if targets
            .iter()
            .any(|t| t.contains("欲しが") || t.contains("ほしが"))
            && matches!(s, "欲しい" | "ほしい" | "欲しいです" | "ほしいです")
        {
            return Some((
                "ほしい expresses the speaker's own wish; for a third person's observable wish use 〜欲しがる.".into(),
                "synonym",
            ));
        }
        if targets.iter().any(|t| t.contains("たが"))
            && (s.ends_with("たい") || s.ends_with("たいです") || s.ends_with("たかった"))
        {
            return Some((
                "たい expresses the speaker's own wish; for a third person's observable wish use 〜たがる.".into(),
                "synonym",
            ));
        }
        for (short, full_plain, full_polite) in [
            ("ってる", "っている", "っています"),
            ("ってます", "っている", "っています"),
            ("ってた", "っていた", "っていました"),
            ("ってました", "っていた", "っていました"),
        ] {
            if let Some(stem) = s.strip_suffix(short)
                && (stem.ends_with("が") || stem.ends_with("たが"))
                && targets.iter().any(|t| {
                    t == &format!("{stem}{full_plain}") || t == &format!("{stem}{full_polite}")
                })
            {
                return Some((
                    "Almost! 〜てる (がってる / たがってる) drops い in casual speech — write out 〜ている."
                        .into(),
                    "register",
                ));
            }
        }
    }

    // Polarity / Tense / Register among がる / たがる forms.
    fn strip_opt_ta(f: &str) -> Option<(bool, &str)> {
        if let Some(rest) = f.strip_prefix("たが") {
            Some((true, rest))
        } else {
            f.strip_prefix("が").map(|rest| (false, rest))
        }
    }
    let (in_ta, in_tail) = strip_opt_ta(s)?;
    let is_present = |tail: &str| matches!(tail, "る" | "ります" | "っている" | "っています");
    let is_past = |tail: &str| matches!(tail, "った" | "りました" | "っていた" | "っていました");
    let is_neg = |tail: &str| {
        matches!(
            tail,
            "らない"
                | "りません"
                | "っていない"
                | "っていません"
                | "らなかった"
                | "りませんでした"
                | "っていなかった"
                | "っていませんでした"
        )
    };
    let is_neg_past = |tail: &str| {
        matches!(
            tail,
            "らなかった" | "りませんでした" | "っていなかった" | "っていませんでした"
        )
    };

    // Intercept 〜てる / 〜てます / 〜てた / 〜てました (and negative) contractions before global REGISTER_PAIRS.
    let same_family_targets: Vec<&str> = targets
        .iter()
        .filter_map(|t| {
            strip_opt_ta(t).and_then(|(t_ta, t_tail)| (t_ta == in_ta).then_some(t_tail))
        })
        .collect();
    if !same_family_targets.is_empty() {
        let contraction_msg = || {
            (
                "Almost! 〜てる (がってる / たがってる) drops い in casual speech — write out 〜ている."
                    .to_string(),
                "register",
            )
        };
        if matches!(in_tail, "ってる" | "ってます") {
            if same_family_targets.iter().any(|t| is_present(t)) {
                return Some(contraction_msg());
            }
            if same_family_targets.iter().any(|t| is_past(t)) {
                return Some(tense_msg(true));
            }
            if same_family_targets.iter().any(|t| is_neg(t)) {
                return Some(polarity_msg(true));
            }
        }
        if matches!(in_tail, "ってた" | "ってました") {
            if same_family_targets.iter().any(|t| is_past(t)) {
                return Some(contraction_msg());
            }
            if same_family_targets.iter().any(|t| is_present(t)) {
                return Some(tense_msg(false));
            }
            if same_family_targets.iter().any(|t| is_neg(t)) {
                return Some(polarity_msg(true));
            }
        }
        if matches!(
            in_tail,
            "ってない" | "ってません" | "ってなかった" | "ってませんでした"
        ) {
            if same_family_targets.iter().any(|t| is_neg(t)) {
                return Some(contraction_msg());
            }
            if same_family_targets
                .iter()
                .any(|t| is_present(t) || is_past(t))
            {
                return Some(polarity_msg(false));
            }
        }
    }

    for t in targets {
        let Some((t_ta, t_tail)) = strip_opt_ta(t) else {
            continue;
        };
        if in_ta != t_ta {
            continue;
        }
        if is_present(in_tail) && is_past(t_tail) {
            return Some(tense_msg(true));
        }
        if is_past(in_tail) && is_present(t_tail) {
            return Some(tense_msg(false));
        }
        if (is_present(in_tail) || is_past(in_tail)) && is_neg(t_tail) && !is_neg_past(t_tail) {
            return Some(polarity_msg(true));
        }
        if is_neg(in_tail) && (is_present(t_tail) || is_past(t_tail)) {
            return Some(polarity_msg(false));
        }
        match (in_tail, t_tail) {
            ("っています", "っている")
            | ("ります", "る")
            | ("っていました", "っていた")
            | ("りました", "った")
            | ("りません", "らない")
            | ("っていません", "っていない") => return Some(register_msg(true)),
            ("っている", "っています")
            | ("る", "ります")
            | ("っていた", "っていました")
            | ("った", "りました")
            | ("らない", "りません")
            | ("っていない", "っていません") => return Some(register_msg(false)),
            ("る", "っている")
            | ("ります", "っています")
            | ("った", "っていた")
            | ("りました", "っていました") => {
                return Some((
                    "Almost! Ongoing visible feelings/wishes usually use 〜ている / 〜ています."
                        .into(),
                    "register",
                ));
            }
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CertaintyBucket {
    Hazu { past: bool },
    Deshou,
    Kamo,
}

fn classify_certainty_form(s: &str, host: Part2HostKind) -> Option<(CertaintyBucket, bool)> {
    // Returns (bucket, is_polite) if form is grammatical for `host`.
    let (pre, tail) = strip_hazu_no_na(s);
    if matches!(tail, "はずだ" | "はずです" | "はずだった" | "はずでした") {
        let host_ok = match host {
            Part2HostKind::BareNoun => pre == "の",
            Part2HostKind::BareNaAdj => pre == "な",
            Part2HostKind::PlainClause | Part2HostKind::Empty => pre.is_empty(),
            _ => false,
        };
        if host_ok {
            let polite = matches!(tail, "はずです" | "はずでした");
            let past = matches!(tail, "はずだった" | "はずでした");
            return Some((CertaintyBucket::Hazu { past }, polite));
        }
        return None;
    }
    if matches!(s, "でしょう" | "だろう") {
        let host_ok = matches!(
            host,
            Part2HostKind::PlainClause
                | Part2HostKind::BareNoun
                | Part2HostKind::BareNaAdj
                | Part2HostKind::Empty
        );
        if host_ok {
            return Some((CertaintyBucket::Deshou, s == "でしょう"));
        }
        return None;
    }
    if matches!(
        s,
        "かもしれません" | "かもしれない" | "かも" | "かもしれないです"
    ) {
        let host_ok = matches!(
            host,
            Part2HostKind::PlainClause
                | Part2HostKind::BareNoun
                | Part2HostKind::BareNaAdj
                | Part2HostKind::Empty
        );
        if host_ok {
            return Some((
                CertaintyBucket::Kamo,
                matches!(s, "かもしれません" | "かもしれないです"),
            ));
        }
        return None;
    }
    None
}

fn try_contrast_certainty_near_miss(
    s: &str,
    targets: &[String],
    before: &str,
    after: &str,
) -> Option<(String, &'static str)> {
    if has_doubled_desu_error(s, after) {
        return None;
    }
    let host = classify_part2_host(before);
    let (in_bucket, in_polite) = classify_certainty_form(s, host)?;
    let (t_bucket, t_polite) = targets
        .iter()
        .find_map(|t| classify_certainty_form(t, host))?;

    match (in_bucket, t_bucket) {
        (CertaintyBucket::Hazu { past: in_past }, CertaintyBucket::Hazu { past: t_past }) => {
            if in_past != t_past {
                return Some(tense_msg(!in_past));
            }
            (in_polite != t_polite).then(|| register_msg(in_polite))
        }
        (CertaintyBucket::Deshou, CertaintyBucket::Deshou) => {
            (in_polite != t_polite).then(|| register_msg(in_polite))
        }
        (CertaintyBucket::Kamo, CertaintyBucket::Kamo) => {
            if s == "かも" && !targets.iter().any(|t| t == "かも") {
                return Some((
                    "かも is the casual short form. This card wants かもしれない / かもしれません."
                        .into(),
                    "register",
                ));
            }
            if s == "かもしれないです" && targets.iter().any(|t| t == "かもしれません") {
                return Some((
                    "Colloquial polite かもしれないです is heard, though かもしれません is standard polite."
                        .into(),
                    "register",
                ));
            }
            (in_polite != t_polite).then(|| register_msg(in_polite))
        }
        _ => Some((
            "Close — check the certainty cue: 〜はずだ is high-certainty logical expectation, 〜でしょう is neutral probability, 〜かもしれない is uncertain (~50% or less).".into(),
            "synonym",
        )),
    }
}

fn try_unit15_part2_near_miss(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> Option<(String, &'static str)> {
    let s = strip_decorative_prefix(norm_in);
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);

    match grammar_slug {
        "hazu-da" => try_hazu_da_near_miss(s, targets, &before, &after),
        "hazu-ga-nai" => try_hazu_ga_nai_near_miss(s, targets, &after),
        "tte" => try_tte_near_miss(s, targets, &before, &after),
        "garu" => try_garu_near_miss(s, targets, &before, jp_after),
        "contrast-certainty" => try_contrast_certainty_near_miss(s, targets, &before, &after),
        _ => None,
    }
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

        for input in ["かもしれないです", "🌸かもしれないです"] {
            let (h_kamo, cat_kamo) = try_unit15_near_miss(
                &n(input),
                &kamo,
                "",
                "kamo-shirenai",
                "。",
                "[午後|ごご]から[雨|あめ]が[降|ふ]る",
            )
            .expect("かもしれないです register on kamo-shirenai");
            assert_eq!(cat_kamo, "register");
            assert_eq!(
                h_kamo,
                "Colloquial polite かもしれないです is heard, though かもしれません is standard polite."
            );
            match crate::srs::grade_answer(
                input,
                "かもしれません",
                &[n("かもしれない")],
                "polite • might rain",
                "kamo-shirenai",
                "。",
                "[午後|ごご]から[雨|あめ]が[降|ふ]る",
            ) {
                crate::srs::GradeOutcome::AlmostRight { hint, category } => {
                    assert_eq!(category, "register");
                    assert_eq!(
                        hint,
                        "Colloquial polite かもしれないです is heard, though かもしれません is standard polite."
                    );
                }
                other => panic!("expected register AlmostRight for {input}, got {other:?}"),
            }
        }
        assert_eq!(
            crate::srs::grade_answer(
                "かもしれないです",
                "かもしれません",
                &[],
                "",
                "kamo-shirenai",
                "です。",
                "[午後|ごご]から[雨|あめ]が[降|ふ]る",
            ),
            crate::srs::GradeOutcome::Incorrect
        );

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

    #[test]
    fn unit15_part2_hazu_da_and_hazu_ga_nai_grading() {
        let hazu_noun = [n("のはずです"), n("のはずだ")];
        for bad in [
            "はずだ",
            "はずです",
            "なはずだ",
            "だはずだ",
            "🌸はずだ",
            "🌸なはずだ",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_noun,
                "hazu-da",
                "。",
                "[彼|かれ]は[学生|がくせい]",
            );
        }
        let hazu_na = [n("なはずだ"), n("なはずです")];
        for bad in [
            "はずだ",
            "はずです",
            "のはずだ",
            "だはずだ",
            "🌸はずだ",
            "🌸のはずだ",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_na,
                "hazu-da",
                "。",
                "[図書館|としょかん]は[静|しず]か",
            );
        }
        let hazu_verb = [n("はずです"), n("はずだ")];
        for bad in [
            "のはずだ",
            "なはずだ",
            "だはずだ",
            "ますはずだ",
            "てはずだ",
            "🌸のはずだ",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_verb,
                "hazu-da",
                "。",
                "[彼|かれ]はもう[駅|えき]に[着|つ]いている",
            );
        }
        assert_formation_hard(&n("はずだ"), &[n("はずです")], "hazu-da", "。", "着きます");
        assert_formation_hard(&n("はずだ"), &[n("はずです")], "hazu-da", "。", "着いて");
        assert_formation_hard(
            &n("ないはずだ"),
            &hazu_verb,
            "hazu-da",
            "。",
            "[今日|きょう]は[雨|あめ]が[降|ふ]らない",
        );
        // Doubled です
        assert_formation_hard(
            &n("はずだ"),
            &[n("はず")],
            "hazu-da",
            "です。",
            "着いている",
        );

        // 読んだはずだ is valid verb past (not copula だ!).
        assert!(!is_unit15_structural_error(
            &n("はずだ"),
            &[n("はずです")],
            "",
            "hazu-da",
            "。",
            "その本を[読|よ]んだ",
        ));
        assert_eq!(
            try_unit15_near_miss(
                &n("🌸はずだ"),
                &[n("はずです")],
                "",
                "hazu-da",
                "。",
                "その本を[読|よ]んだ",
            )
            .map(|(_, c)| c),
            Some("register")
        );

        // hazu-ga-nai structural checks
        let hazu_nai_verb = [
            n("はずがない"),
            n("はずがありません"),
            n("はずはない"),
            n("はずはありません"),
        ];
        for bad in [
            "はずじゃない",
            "はずではない",
            "はずではありません",
            "はずじゃありません",
            "はずではなかった",
            "はずじゃなかった",
            "🌸はずじゃない",
            "🌸はずではなかった",
            "だはずがない",
            "ますはずがない",
            "てはずがない",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_nai_verb,
                "hazu-ga-nai",
                "。",
                "そんなことが[起|お]きる",
            );
        }
        let hazu_nai_noun = [n("のはずがない"), n("のはずはない")];
        for bad in [
            "はずがない",
            "はずがありません",
            "なはずがない",
            "のはずじゃない",
            "のはずではない",
            "🌸はずがない",
            "🌸なはずがない",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_nai_noun,
                "hazu-ga-nai",
                "。",
                "[彼|かれ]は[先生|せんせい]",
            );
        }
        let hazu_nai_na = [n("なはずがない"), n("なはずはない")];
        for bad in [
            "はずがない",
            "のはずがない",
            "なはずじゃない",
            "なはずではない",
            "🌸のはずがない",
        ] {
            assert_formation_hard(
                &n(bad),
                &hazu_nai_na,
                "hazu-ga-nai",
                "。",
                "このテストが[簡単|かんたん]",
            );
        }
        // Emoji exact match on hazu-ga-nai
        assert_eq!(
            try_unit15_emoji_exact_correct(&n("🌸はずはありません"), &hazu_nai_verb, "hazu-ga-nai"),
            Some(n("はずはありません"))
        );
        // Past vs present tense on hazu-ga-nai
        assert_eq!(
            try_unit15_near_miss(
                &n("はずがない"),
                &[n("はずがなかった"), n("はずがありませんでした")],
                "",
                "hazu-ga-nai",
                "。",
                "そんなことを[知|し]っている",
            )
            .map(|(_, c)| c),
            Some("tense")
        );
    }

    #[test]
    fn unit15_part2_tte_grading() {
        let tte_only = [n("って")];
        let datte_only = [n("だって")];
        for bad in [
            "だって",
            "だってば",
            "🌸だって",
            "とって",
            "てって",
            "だそうだ",
            "だと",
        ] {
            assert_formation_hard(
                &n(bad),
                &tte_only,
                "tte",
                "。",
                "あの[店|みせ]のケーキはおいしい",
            );
        }
        assert_formation_hard(
            &n("だって"),
            &tte_only,
            "tte",
            "。",
            "[昨日|きのう]はとても[忙|いそが]しかった",
        );
        assert_formation_hard(&n("だって"), &tte_only, "tte", "[何|なに]？", "これ");
        assert_formation_hard(
            &n("だって"),
            &tte_only,
            "tte",
            "[難|むずか]しいよね。",
            "[日本語|にほんご]の[漢字|かんじ]",
        );
        assert_formation_hard(
            &n("って言っていた"),
            &tte_only,
            "tte",
            "[言|い]っていたよ。",
            "[田中|たなか]さんも[来|く]る",
        );
        assert_formation_hard(
            &n("って"),
            &datte_only,
            "tte",
            "。",
            "[明日|あした]は[休|やす]み",
        );
        assert_formation_hard(
            &n("そうだ"),
            &datte_only,
            "tte",
            "。",
            "[明日|あした]は[休|やす]み",
        );

        // Near-misses gated on BOTH jp_before and jp_after
        assert_eq!(
            try_unit15_near_miss(
                &n("と"),
                &tte_only,
                "",
                "tte",
                "[言|い]っていたよ。",
                "[田中|たなか]さんも[来|く]る"
            )
            .map(|(_, c)| c),
            Some("register")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("だそうだ"),
                &datte_only,
                "",
                "tte",
                "。",
                "[明日|あした]は[休|やす]み"
            )
            .map(|(_, c)| c),
            Some("register")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("らしい"),
                &datte_only,
                "",
                "tte",
                "。",
                "[明日|あした]は[休|やす]み"
            )
            .map(|(_, c)| c),
            Some("synonym")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("そうだ"),
                &tte_only,
                "",
                "tte",
                "。",
                "あの[店|みせ]のケーキはおいしい"
            )
            .map(|(_, c)| c),
            Some("register")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("と言っていた"),
                &tte_only,
                "",
                "tte",
                "。",
                "[昨日|きのう]はとても[忙|いそが]しかった"
            )
            .map(|(_, c)| c),
            Some("register")
        );
        assert_eq!(
            try_unit15_near_miss(&n("は"), &tte_only, "", "tte", "[何|なに]？", "これ")
                .map(|(_, c)| c),
            Some("register")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("🌸は"),
                &tte_only,
                "",
                "tte",
                "[難|むずか]しいよね。",
                "[日本語|にほんご]の[漢字|かんじ]"
            )
            .map(|(_, c)| c),
            Some("register")
        );
        // Ungrammatical swaps between jp_before & jp_after must NOT return AlmostRight
        assert!(
            try_unit15_near_miss(&n("と"), &tte_only, "", "tte", "[何|なに]？", "これ").is_none()
        );
        assert!(
            try_unit15_near_miss(
                &n("は"),
                &tte_only,
                "",
                "tte",
                "[言|い]っていたよ。",
                "[田中|たなか]さんも[来|く]る"
            )
            .is_none()
        );
    }

    #[test]
    fn unit15_part2_garu_and_contrast_certainty_grading() {
        let hoshi = [n("がっています"), n("がっている"), n("がる"), n("がります")];
        for bad in ["いがっています", "いがる", "たがる", "たい", "🌸いがる"] {
            assert_formation_hard(
                &n(bad),
                &hoshi,
                "garu",
                "。",
                "[子供|こども]は[新|あたら]しいゲームを[欲|ほ]し",
            );
        }
        let samu = [n("がります"), n("がる")];
        for bad in ["いがる", "たがる", "がり", "がって", "🌸いがる"] {
            assert_formation_hard(
                &n(bad),
                &samu,
                "garu",
                "。",
                "[妹|いもうと]は[冬|ふゆ]になるといつも[寒|さむ]",
            );
        }
        let iya = [n("がっている"), n("がっています")];
        for bad in [
            "ながっている",
            "ながる",
            "たがっている",
            "い",
            "だ",
            "🌸ながる",
        ] {
            assert_formation_hard(
                &n(bad),
                &iya,
                "garu",
                "。",
                "[猫|ねこ]はお[風呂|ふろ]を[嫌|いや]",
            );
        }
        let iki = [
            n("たがっています"),
            n("たがっている"),
            n("たがる"),
            n("たがります"),
        ];
        for bad in [
            "くたがっています",
            "るたがる",
            "ますたがっている",
            "てたがる",
            "がっています",
            "がる",
            "🌸がっています",
        ] {
            assert_formation_hard(
                &n(bad),
                &iki,
                "garu",
                "。",
                "[弟|おとうと]は[毎日|まいにち][公園|こうえん]へ[行|い]き",
            );
        }
        // Full-form & 1st-person errors
        assert_formation_hard(&n("寒いがる"), &[n("寒がる")], "garu", "。", "");
        assert_formation_hard(&n("欲しいがる"), &[n("欲しがる")], "garu", "。", "");
        assert_formation_hard(&n("行くたがる"), &[n("行きたがる")], "garu", "。", "");
        assert_formation_hard(&n("食べるたがる"), &[n("食べたがる")], "garu", "。", "");
        assert_formation_hard(&n("嫌ながる"), &[n("嫌がる")], "garu", "。", "");
        assert_formation_hard(&n("行きたがる"), &[n("行きたい")], "garu", "。", "私は");

        // 1st-person wish confusion on 3rd-person cards -> AlmostRight[synonym]
        assert_eq!(
            try_unit15_near_miss(
                &n("い"),
                &hoshi,
                "",
                "garu",
                "。",
                "[子供|こども]は[新|あたら]しいゲームを[欲|ほ]し"
            )
            .map(|(_, c)| c),
            Some("synonym")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("たい"),
                &iki,
                "",
                "garu",
                "。",
                "[弟|おとうと]は[毎日|まいにち][公園|こうえん]へ[行|い]き"
            )
            .map(|(_, c)| c),
            Some("synonym")
        );

        // contrast-certainty formation errors vs swaps
        assert_formation_hard(
            &n("のはずだ"),
            &[n("はずです")],
            "contrast-certainty",
            "。",
            "東京に[着|つ]く",
        );
        assert_formation_hard(
            &n("ますはずだ"),
            &[n("はずです")],
            "contrast-certainty",
            "。",
            "東京に[着|つ]く",
        );
        assert_formation_hard(
            &n("だかもしれない"),
            &[n("だろう")],
            "contrast-certainty",
            "。",
            "とても[寒|さむ]い",
        );
        assert_formation_hard(
            &n("だでしょう"),
            &[n("だろう")],
            "contrast-certainty",
            "。",
            "とても[寒|さむ]い",
        );
        assert_formation_hard(
            &n("はずです"),
            &[n("でしょう")],
            "contrast-certainty",
            "。",
            "[彼|かれ]は[学生|がくせい]",
        );

        let (h_reg, c_reg) = try_unit15_near_miss(
            &n("🌸だろう"),
            &[n("でしょう")],
            "",
            "contrast-certainty",
            "。",
            "もっと[暖|あたた]かくなる",
        )
        .expect("だろう register on でしょう");
        assert_eq!(c_reg, "register", "{h_reg}");

        let (h_kamo, c_kamo) = try_unit15_near_miss(
            &n("かも"),
            &[n("かもしれません")],
            "",
            "contrast-certainty",
            "。",
            "[少|すこ]し[遅|おく]れる",
        )
        .expect("かも register on かもしれません");
        assert_eq!(c_kamo, "register", "{h_kamo}");

        let (h_syn, c_syn) = try_unit15_near_miss(
            &n("でしょう"),
            &[n("はずです")],
            "",
            "contrast-certainty",
            "。",
            "東京に[着|つ]く",
        )
        .expect("でしょう synonym on はずです");
        assert_eq!(c_syn, "synonym");
        assert!(h_syn.contains("certainty"), "{h_syn}");

        // Grammatical noun/な-adj cross-pattern swaps on contrast-certainty
        assert_eq!(
            try_unit15_near_miss(
                &n("のはずです"),
                &[n("でしょう")],
                "",
                "contrast-certainty",
                "。",
                "[彼|かれ]は[学生|がくせい]"
            )
            .map(|(_, c)| c),
            Some("synonym")
        );
        assert_eq!(
            try_unit15_near_miss(
                &n("かもしれない"),
                &[n("なはずだ")],
                "",
                "contrast-certainty",
                "。",
                "[図書館|としょかん]は[静|しず]か"
            )
            .map(|(_, c)| c),
            Some("synonym")
        );

        // Slug-gate off for non-Unit-15 slugs
        let hazu_noun = [n("のはずです")];
        assert!(!is_unit15_structural_error(
            &n("はずだ"),
            &hazu_noun,
            "",
            "desu-da",
            "。",
            "[彼|かれ]は[学生|がくせい]"
        ));
        assert!(
            try_unit15_near_miss(
                &n("でしょう"),
                &[n("はずです")],
                "",
                "hazu-da",
                "。",
                "着く"
            )
            .is_none()
        );
    }

    #[test]
    fn unit15_p2_3_and_p2_6_regressions() {
        // P2-3a: tte cards — explanatory んだって / なんだって when host-grammatical -> AlmostRight[register]
        let tte_only = [n("って")];
        let datte_only = [n("だって")];
        for (input, targets, after, before) in [
            (
                "なんだって",
                &datte_only[..],
                "。",
                "[明日|あした]は[休|やす]み",
            ),
            (
                "🌸なんだって",
                &datte_only[..],
                "。",
                "[明日|あした]は[休|やす]み",
            ),
            (
                "んだって",
                &tte_only[..],
                "。",
                "あの[店|みせ]のケーキはおいしい",
            ),
            (
                "🌸んだって",
                &tte_only[..],
                "。",
                "[昨日|きのう]はとても[忙|いそが]しかった",
            ),
            (
                "んだって",
                &tte_only[..],
                "[言|い]っていたよ。",
                "[田中|たなか]さんも[来|く]る",
            ),
        ] {
            let (hint, cat) = try_unit15_near_miss(&n(input), targets, "", "tte", after, before)
                .unwrap_or_else(|| panic!("expected explanatory AlmostRight for `{input}`"));
            assert_eq!(cat, "register", "{hint}");
            assert!(hint.contains("んだ"), "{hint}");
            assert!(!is_unit15_structural_error(
                &n(input),
                targets,
                "",
                "tte",
                after,
                before
            ));
        }
        // Ungrammatical host combinations for んだって / なんだって must remain hard Incorrect.
        assert_formation_hard(
            &n("んだって"),
            &datte_only,
            "tte",
            "。",
            "[明日|あした]は[休|やす]み",
        );
        assert_formation_hard(
            &n("なんだって"),
            &tte_only,
            "tte",
            "。",
            "あの[店|みせ]のケーキはおいしい",
        );
        assert_formation_hard(&n("なんだって"), &tte_only, "tte", "[何|なに]？", "これ");
        assert_formation_hard(
            &n("なんだって"),
            &tte_only,
            "tte",
            "[難|むずか]しいよね。",
            "[日本語|にほんご]の[漢字|かんじ]",
        );

        // P2-3b: hazu-ga-nai dropped が (はずない / はずないです / はずなかった) -> AlmostRight[register]
        let hazu_nai_present = [
            n("はずがない"),
            n("はずはありません"),
            n("はずがありません"),
            n("はずはない"),
        ];
        for (input, targets, before) in [
            ("はずない", &hazu_nai_present[..], "そんなことが[起|お]きる"),
            (
                "はずないです",
                &hazu_nai_present[..],
                "そんなことが[起|お]きる",
            ),
            (
                "🌸はずない",
                &hazu_nai_present[..],
                "この[時計|とけい]がそんなに[安|やす]い",
            ),
            (
                "のはずない",
                &[n("のはずがない"), n("のはずはない")],
                "[彼|かれ]は[先生|せんせい]",
            ),
            (
                "なはずない",
                &[n("なはずがない"), n("なはずはない")],
                "このテストが[簡単|かんたん]",
            ),
            (
                "はずなかった",
                &[n("はずがなかった"), n("はずがありませんでした")],
                "そんなことを[知|し]っている",
            ),
        ] {
            let (hint, cat) =
                try_unit15_near_miss(&n(input), targets, "", "hazu-ga-nai", "。", before)
                    .unwrap_or_else(|| panic!("expected dropped-が AlmostRight for `{input}`"));
            assert_eq!(cat, "register", "{hint}");
            assert!(hint.contains("はずない"), "{hint}");
        }
        // Doubled です or missing の/な with dropped が must still hard-fail!
        assert_formation_hard(
            &n("はずないです"),
            &hazu_nai_present,
            "hazu-ga-nai",
            "です。",
            "そんなことが[起|お]きる",
        );
        assert_formation_hard(
            &n("はずない"),
            &[n("のはずがない")],
            "hazu-ga-nai",
            "。",
            "[彼|かれ]は[先生|せんせい]",
        );
        assert_formation_hard(
            &n("はずない"),
            &[n("なはずがない")],
            "hazu-ga-nai",
            "。",
            "このテストが[簡単|かんたん]",
        );

        // P2-3c: contrast-certainty かもしれません card with かもしれないです -> AlmostRight[register]
        for input in ["かもしれないです", "🌸かもしれないです"] {
            let (hint, cat) = try_unit15_near_miss(
                &n(input),
                &[n("かもしれません")],
                "",
                "contrast-certainty",
                "。",
                "[道|みち]が[混|こ]んでいるから、[少|すこ]し[遅|おく]れる",
            )
            .expect("かもしれないです register on かもしれません");
            assert_eq!(cat, "register", "{hint}");
            assert!(hint.contains("かもしれないです"), "{hint}");
        }
        assert_formation_hard(
            &n("かもしれないです"),
            &[n("かもしれません")],
            "contrast-certainty",
            "です。",
            "[少|すこ]し[遅|おく]れる",
        );

        // P2-6a: tte card おいしい + って言っていた (jp_after == 。) must mention bare って, not "と言っていた is standard"
        let (tte_hint, tte_cat) = try_unit15_near_miss(
            &n("って言っていた"),
            &tte_only,
            "",
            "tte",
            "。",
            "あの[店|みせ]のケーキはおいしい",
        )
        .expect("って言っていた on sentence-final おいしい");
        assert_eq!(tte_cat, "register");
        assert!(
            tte_hint.contains("Sentence-final って") && tte_hint.contains("bare って"),
            "hint should match input starting with って: {tte_hint}"
        );
        let (to_hint, to_cat) = try_unit15_near_miss(
            &n("と言っていた"),
            &tte_only,
            "",
            "tte",
            "。",
            "[昨日|きのう]はとても[忙|いそが]しかった",
        )
        .expect("と言っていた on sentence-final 忙しかった");
        assert_eq!(to_cat, "register");
        assert!(to_hint.starts_with("と言っていた is standard"), "{to_hint}");

        // P2-6b: garu 〜てる contractions must NOT hit global REGISTER_PAIRS ("try the polite form")
        let iya_alts = vec![n("がっています"), n("がる"), n("がります")];
        match crate::srs::grade_answer(
            "がってる",
            "がっている",
            &iya_alts,
            "",
            "garu",
            "。",
            "[猫|ねこ]はお[風呂|ふろ]を[嫌|いや]",
        ) {
            crate::srs::GradeOutcome::AlmostRight { hint, category } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("drops い") && hint.contains("〜ている"),
                    "unexpected contraction hint: {hint}"
                );
            }
            other => panic!("expected AlmostRight contraction hint, got {other:?}"),
        }
        let iki_alts = vec![n("たがっている"), n("たがる"), n("たがります")];
        for (input, primary, alts, before) in [
            (
                "たがってる",
                "たがっています",
                &iki_alts,
                "[弟|おとうと]は[毎日|まいにち][公園|こうえん]へ[行|い]き",
            ),
            (
                "がってます",
                "がっている",
                &iya_alts,
                "[猫|ねこ]はお[風呂|ふろ]を[嫌|いや]",
            ),
            (
                "たがってた",
                "たがっていた",
                &vec![n("たがっていました")],
                "[昨日|きのう]、[友達|ともだち]は[日本|にほん]のアニメを[見|み]",
            ),
        ] {
            match crate::srs::grade_answer(input, primary, alts, "", "garu", "。", before) {
                crate::srs::GradeOutcome::AlmostRight { hint, category } => {
                    assert_eq!(category, "register");
                    assert!(hint.contains("drops い"), "{hint}");
                }
                other => panic!("expected contraction AlmostRight for {input}, got {other:?}"),
            }
        }
        // Contraction with wrong tense on past card still flags tense
        match crate::srs::grade_answer(
            "たがってる",
            "たがっていた",
            &[n("たがっていました")],
            "",
            "garu",
            "。",
            "[昨日|きのう]、[友達|ともだち]は[日本|にほん]のアニメを[見|み]",
        ) {
            crate::srs::GradeOutcome::AlmostRight { category, .. } => {
                assert_eq!(category, "tense")
            }
            other => panic!("expected tense AlmostRight, got {other:?}"),
        }
    }
}
