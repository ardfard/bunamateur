use crate::nlp::{
    AnalyzedToken, WkSubjectLookup, is_in_lexicon_dict, is_suru_noun_dict, lookup_lexicon_reading,
};
use crate::wanikani::is_kanji;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReadingPhrase {
    pub surface: String,
    pub lemma: String,
    pub reading: String,
    #[serde(default)]
    pub lemma_reading: String,
    pub pos: String,
    pub glosses: Vec<String>,
    pub jlpt: Option<String>,
    pub ruby: String,
    pub wk_level: Option<i32>,
    pub wk_known: bool,
    pub is_content_word: bool,
    /// True for standalone particles, copulas, and unattached auxiliaries (de-emphasised by default).
    pub is_function_word: bool,
    /// Concise grammar/auxiliary notes attached to this phrase (e.g. "ている = ongoing action or resulting state").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grammar_notes: Vec<String>,
}

/// Computes `(wk_level, wk_known)` matching `src/nlp.rs`'s WaniKani enrichment logic.
pub fn enrich_wk_fields(surface: &str, lemma: &str, wk: &WkSubjectLookup) -> (Option<i32>, bool) {
    let kanji_chars: Vec<String> = surface
        .chars()
        .filter(|&c| is_kanji(c) && c != '々')
        .map(|c| c.to_string())
        .collect();

    let suru_stem = lemma
        .strip_suffix("する")
        .filter(|stem| !stem.is_empty() && (stem.chars().any(is_kanji) || is_suru_noun_dict(stem)));

    let wk_level = wk
        .vocab_levels
        .get(lemma)
        .or_else(|| wk.vocab_levels.get(surface))
        .or_else(|| suru_stem.and_then(|stem| wk.vocab_levels.get(stem)))
        .copied()
        .or_else(|| {
            kanji_chars
                .iter()
                .filter_map(|k| wk.kanji_levels.get(k).copied())
                .max()
        });

    let wk_known =
        !kanji_chars.is_empty() && kanji_chars.iter().all(|k| wk.known_kanji.contains(k));

    (wk_level, wk_known)
}

pub fn apply_wk_enrichment_tokens(tokens: &mut [AnalyzedToken], wk: &WkSubjectLookup) {
    for tok in tokens {
        let (wk_level, wk_known) = enrich_wk_fields(&tok.surface, &tok.lemma, wk);
        tok.wk_level = wk_level;
        tok.wk_known = wk_known;
    }
}

pub fn apply_wk_enrichment_phrases(phrases: &mut [ReadingPhrase], wk: &WkSubjectLookup) {
    for phrase in phrases {
        let (wk_level, wk_known) = enrich_wk_fields(&phrase.surface, &phrase.lemma, wk);
        phrase.wk_level = wk_level;
        phrase.wk_known = wk_known;
    }
}

fn push_note_unique(notes: &mut Vec<String>, note: &str) {
    if !notes.iter().any(|existing| existing == note) {
        notes.push(note.to_string());
    }
}

fn te_subsidiary_note(lemma: &str) -> Option<&'static str> {
    match lemma {
        "いる" => Some("ている = ongoing action or resulting state"),
        "しまう" => Some("てしまう = completion or unintended result"),
        "みる" => Some("てみる = try doing"),
        "おく" => Some("ておく = do in advance / leave as is"),
        "くれる" => Some("てくれる = someone does for me/us"),
        "もらう" => Some("てもらう = have someone do"),
        "あげる" => Some("てあげる = do for someone"),
        "いただく" => Some("ていただく = humbly receive a favor"),
        "ほしい" => Some("てほしい = want someone to do"),
        "いく" => Some("ていく = continue going forward"),
        "くる" => Some("てくる = come to / change up to now"),
        _ => None,
    }
}

fn is_copula_surface(surface: &str) -> bool {
    matches!(
        surface,
        "です"
            | "だ"
            | "でした"
            | "だった"
            | "である"
            | "ではない"
            | "じゃない"
            | "ではありません"
            | "じゃありません"
    )
}

fn is_function_word_token(tok: &AnalyzedToken) -> bool {
    tok.pos == "particle" || tok.pos == "auxiliary" || is_copula_surface(&tok.surface)
}

fn is_content_head_token(tok: &AnalyzedToken) -> bool {
    let is_punct = tok.pos == "punctuation";
    !is_punct
        && !is_function_word_token(tok)
        && (!tok.glosses.is_empty()
            || tok.surface.chars().any(is_kanji)
            || matches!(
                tok.pos.as_str(),
                "noun"
                    | "verb"
                    | "i-adj"
                    | "na-adj"
                    | "adverb"
                    | "expression"
                    | "pronoun"
                    | "number"
                    | "conjunction"
            ))
}

fn append_merged_token(
    surface: &mut String,
    reading: &mut String,
    ruby: &mut String,
    tok: &AnalyzedToken,
) {
    surface.push_str(&tok.surface);
    reading.push_str(&tok.reading);
    ruby.push_str(&tok.ruby);
}

fn resolve_lemma_reading(head: &AnalyzedToken, is_suru_compound: bool) -> String {
    let head_reading = lookup_lexicon_reading(&head.lemma, Some(&head.pos))
        .map(str::to_string)
        .unwrap_or_else(|| {
            if head.surface != head.lemma && !head.lemma.chars().any(is_kanji) {
                head.lemma.clone()
            } else {
                head.reading.clone()
            }
        });
    if is_suru_compound {
        if head_reading.is_empty() {
            String::new()
        } else {
            format!("{head_reading}する")
        }
    } else {
        head_reading
    }
}

fn can_merge_suru_noun(head: &AnalyzedToken) -> bool {
    if is_suru_noun_dict(&head.surface) || is_suru_noun_dict(&head.lemma) {
        return true;
    }
    if is_in_lexicon_dict(&head.surface) || is_in_lexicon_dict(&head.lemma) {
        return false;
    }
    if matches!(
        head.surface.as_str(),
        "今週末" | "毎週末" | "来週末" | "先週末" | "一昨日" | "明後日" | "今晩"
    ) || ["曜日", "週間", "年間", "か月", "ヶ月", "時間"]
        .iter()
        .any(|suffix| head.surface.ends_with(suffix))
    {
        return false;
    }
    head.surface.chars().count() >= 2 && head.surface.chars().all(is_kanji)
}

const ITADAKU_FORMS: &[&str] = &[
    // Potential (いただける / 頂ける); bare stem "いただけ" intentionally excluded.
    "いただけませんでした",
    "いただけません",
    "いただけました",
    "いただけます",
    "いただけなかった",
    "いただけない",
    "いただけた",
    "いただけて",
    "いただければ",
    "いただけたら",
    "いただける",
    "頂けませんでした",
    "頂けません",
    "頂けました",
    "頂けます",
    "頂けなかった",
    "頂けない",
    "頂けた",
    "頂けて",
    "頂ければ",
    "頂けたら",
    "頂ける",
    // Plain / polite (いただく / 頂く)
    "いただきませんでした",
    "いただきません",
    "いただきました",
    "いただきます",
    "いただきたくなかった",
    "いただきたかった",
    "いただきたくない",
    "いただきたい",
    "いただかなかった",
    "いただかない",
    "いただいて",
    "いただいた",
    "いただいたら",
    "いただく",
    "頂きませんでした",
    "頂きません",
    "頂きました",
    "頂きます",
    "頂きたくなかった",
    "頂きたかった",
    "頂きたくない",
    "頂きたい",
    "頂かなかった",
    "頂かない",
    "頂いて",
    "頂いた",
    "頂いたら",
    "頂く",
];

fn match_te_itadaku_len(tokens: &[AnalyzedToken], j: usize) -> Option<usize> {
    let mut buf = String::new();
    let mut best = None;
    let end = tokens.len().min(j + 12);
    for (offset, tok) in tokens[j..end].iter().enumerate() {
        if tok.pos == "punctuation" {
            break;
        }
        buf.push_str(&tok.surface);
        if buf.chars().count() > 11 {
            break;
        }
        if ITADAKU_FORMS.contains(&buf.as_str()) {
            best = Some(offset + 1);
        }
    }
    best
}

fn append_surface_grammar_notes(
    surface: &str,
    lemma: &str,
    pos: &str,
    notes: &mut Vec<String>,
) {
    if !matches!(pos, "verb" | "i-adj") {
        return;
    }

    // Avoid matching "ていた" inside "ていただ..." / "でいただ..." as ている.
    let surface_without_itadaku = surface
        .replace("ていただ", "")
        .replace("でいただ", "")
        .replace("て頂", "")
        .replace("で頂", "");
    let teiru_patterns = [
        "ている",
        "ています",
        "ていた",
        "ていました",
        "ていない",
        "ていません",
        "でいる",
        "でいます",
        "でいた",
        "でいました",
    ];
    if teiru_patterns
        .iter()
        .any(|p| surface_without_itadaku.contains(p))
    {
        push_note_unique(notes, "ている = ongoing action or resulting state");
    }

    let checks: &[(&[&str], &str)] = &[
        (
            &[
                "てしまう",
                "てしまった",
                "てしまいます",
                "でしまう",
                "でしまった",
            ],
            "てしまう = completion or unintended result",
        ),
        (
            &["てみる", "てみたい", "てみました", "てみた"],
            "てみる = try doing",
        ),
        (&["てくれ", "でくれ"], "てくれる = someone does for me/us"),
        (&["てもら", "でもら"], "てもらう = have someone do"),
        (
            &["ていただ", "でいただ", "て頂", "で頂"],
            "ていただく = humbly receive a favor",
        ),
        (
            &["てほしい", "でほしい"],
            "てほしい = want someone to do",
        ),
        (&["ながら"], "ながら = while doing"),
        (
            &["なければなら", "なければなり"],
            "なければならない = must / have to",
        ),
        (
            &["なくてもいい", "なくてもよい", "なくても良い"],
            "なくてもいい = don't have to",
        ),
        (&["てください", "でください"], "てください = please do"),
    ];

    for (patterns, note) in checks {
        if patterns.iter().any(|p| surface.contains(p)) {
            push_note_unique(notes, note);
        }
    }

    let has_tai = surface.contains("たい")
        || surface.contains("たかった")
        || surface.contains("たくない")
        || surface.contains("たくなかった");
    let is_te_mitai = surface.contains("てみたい")
        || surface.contains("てみたかった")
        || surface.contains("てみたくない")
        || surface.contains("てみたくなかった");
    if pos == "verb" && !lemma.ends_with("たい") && has_tai && !is_te_mitai {
        push_note_unique(notes, "たい = want to");
    }
}

pub fn group_tokens_into_phrases(
    tokens: &[AnalyzedToken],
    wk: &WkSubjectLookup,
) -> Vec<ReadingPhrase> {
    let mut phrases = Vec::new();
    let mut i = 0;

    while i < tokens.len() {
        let head = &tokens[i];
        if !is_content_head_token(head) {
            let is_punct = head.pos == "punctuation";
            let is_func = !is_punct && is_function_word_token(head);
            let (wk_level, wk_known) = enrich_wk_fields(&head.surface, &head.lemma, wk);
            phrases.push(ReadingPhrase {
                surface: head.surface.clone(),
                lemma: head.lemma.clone(),
                reading: head.reading.clone(),
                lemma_reading: resolve_lemma_reading(head, false),
                pos: head.pos.clone(),
                glosses: head.glosses.clone(),
                jlpt: head.jlpt.clone(),
                ruby: head.ruby.clone(),
                wk_level,
                wk_known,
                is_content_word: false,
                is_function_word: is_func,
                grammar_notes: Vec::new(),
            });
            i += 1;
            continue;
        }

        let mut surface = head.surface.clone();
        let mut lemma = head.lemma.clone();
        let mut reading = head.reading.clone();
        let mut pos = head.pos.clone();
        let glosses = head.glosses.clone();
        let jlpt = head.jlpt.clone();
        let mut ruby = head.ruby.clone();
        let mut grammar_notes = Vec::new();
        let mut is_suru_compound = false;
        let mut j = i + 1;

        // Rule A: Suru-verb compound (e.g. 勉強 + する/して/している)
        if pos == "noun" && can_merge_suru_noun(head) && j < tokens.len() {
            let next = &tokens[j];
            if next.lemma == "する"
                && (next.surface.starts_with('し')
                    || next.surface.starts_with('す')
                    || next.surface.starts_with('さ'))
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                lemma = format!("{}する", lemma);
                pos = "verb".to_string();
                is_suru_compound = true;
                j += 1;
            }
        }

        // Rule B: Attached auxiliaries & subsidiary verbs
        while matches!(pos.as_str(), "verb" | "i-adj" | "na-adj") && j < tokens.len() {
            let next = &tokens[j];
            if (surface.ends_with('て') || surface.ends_with('で'))
                && let Some(span_len) = match_te_itadaku_len(tokens, j)
            {
                for tok in &tokens[j..j + span_len] {
                    append_merged_token(&mut surface, &mut reading, &mut ruby, tok);
                }
                push_note_unique(&mut grammar_notes, "ていただく = humbly receive a favor");
                j += span_len;
                continue;
            }

            if (surface.ends_with('て') || surface.ends_with('で'))
                && matches!(next.pos.as_str(), "verb" | "auxiliary" | "i-adj")
                && let Some(note) = te_subsidiary_note(&next.lemma)
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, note);
                j += 1;
                continue;
            }

            if pos == "verb" && next.surface == "ながら" {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "ながら = while doing");
                j += 1;
            } else if matches!(pos.as_str(), "verb" | "i-adj" | "na-adj")
                && (next.surface.starts_with("すぎ") || next.surface.starts_with("過ぎ"))
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "すぎる = too much");
                j += 1;
            } else if pos == "verb"
                && matches!(
                    next.surface.as_str(),
                    "たい" | "たく" | "たかった" | "たくない" | "たくなかった" | "たければ"
                )
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "たい = want to");
                j += 1;
            } else if (surface.ends_with('て') || surface.ends_with('で'))
                && matches!(next.surface.as_str(), "ください" | "下さい")
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "てください = please do");
                j += 1;
            } else if surface.ends_with("なければ")
                && matches!(
                    next.surface.as_str(),
                    "ならない"
                        | "なりません"
                        | "なりませんでした"
                        | "ならなかった"
                        | "いけない"
                        | "いけません"
                )
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "なければならない = must / have to");
                j += 1;
            } else if surface.ends_with("なくても")
                && matches!(
                    next.surface.as_str(),
                    "いい" | "よい" | "いいです" | "よいです"
                )
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                push_note_unique(&mut grammar_notes, "なくてもいい = don't have to");
                j += 1;
            } else if surface.ends_with("なくて")
                && next.surface == "も"
                && tokens.get(j + 1).is_some_and(|t| {
                    matches!(
                        t.surface.as_str(),
                        "いい" | "よい" | "良い" | "いいです" | "よいです" | "良いです"
                    )
                })
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                append_merged_token(&mut surface, &mut reading, &mut ruby, &tokens[j + 1]);
                push_note_unique(&mut grammar_notes, "なくてもいい = don't have to");
                j += 2;
            } else if matches!(next.surface.as_str(), "なければ" | "なくても") {
                let is_must = next.surface == "なければ";
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                j += 1;
                if j < tokens.len() {
                    let tail = &tokens[j];
                    let matches_must = is_must
                        && matches!(
                            tail.surface.as_str(),
                            "ならない"
                                | "なりません"
                                | "なりませんでした"
                                | "ならなかった"
                                | "いけない"
                                | "いけません"
                        );
                    let matches_optional = !is_must
                        && matches!(
                            tail.surface.as_str(),
                            "いい" | "よい" | "いいです" | "よいです"
                        );
                    if matches_must || matches_optional {
                        append_merged_token(&mut surface, &mut reading, &mut ruby, tail);
                        j += 1;
                        push_note_unique(
                            &mut grammar_notes,
                            if is_must {
                                "なければならない = must / have to"
                            } else {
                                "なくてもいい = don't have to"
                            },
                        );
                    }
                }
            } else if (matches!(next.surface.as_str(), "です" | "でした")
                && (surface.ends_with("たい")
                    || surface.ends_with("たかった")
                    || surface.ends_with("ない")
                    || surface.ends_with("なかった")
                    || surface.ends_with("そう")
                    || surface.ends_with("よかった")
                    || surface.ends_with("なくてもいい")
                    || surface.ends_with("なくてもよい")
                    || surface.ends_with("なくても良い")))
                || (next.pos == "auxiliary"
                    && !matches!(next.surface.as_str(), "だ" | "だった" | "です" | "でした"))
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                j += 1;
            } else {
                break;
            }
        }

        // Rule C: Single-token / merged-surface grammar notes
        append_surface_grammar_notes(&surface, &lemma, &pos, &mut grammar_notes);

        let (wk_level, wk_known) = enrich_wk_fields(&surface, &lemma, wk);
        phrases.push(ReadingPhrase {
            surface,
            lemma,
            reading,
            lemma_reading: resolve_lemma_reading(head, is_suru_compound),
            pos,
            glosses,
            jlpt,
            ruby,
            wk_level,
            wk_known,
            is_content_word: true,
            is_function_word: false,
            grammar_notes,
        });
        i = j;
    }

    phrases
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nlp::analyze_japanese_text;
    use crate::seed_data::SEED_PASSAGES;
    use crate::wanikani::strip_ruby_markup;

    #[test]
    fn all_seed_passages_preserve_exact_surface_and_ruby() {
        let wk = WkSubjectLookup::default();
        for (idx, passage) in SEED_PASSAGES.iter().enumerate() {
            let plain = strip_ruby_markup(passage.content_ruby);
            let analysis = analyze_japanese_text(&plain, &wk);
            let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);

            let joined_surface: String = phrases.iter().map(|p| p.surface.as_str()).collect();
            let joined_ruby: String = phrases.iter().map(|p| p.ruby.as_str()).collect();

            assert_eq!(
                joined_surface, plain,
                "surface mismatch on seed passage {idx}: {}",
                passage.title
            );
            assert_eq!(
                joined_ruby, analysis.annotated_ruby,
                "ruby mismatch on seed passage {idx}: {}",
                passage.title
            );
        }
    }

    #[test]
    fn passage_1_groups_suru_teiru_and_classifies_particles_and_punct() {
        let wk = WkSubjectLookup::default();
        let plain = strip_ruby_markup(SEED_PASSAGES[0].content_ruby);
        let analysis = analyze_japanese_text(&plain, &wk);
        let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);

        let benkyo = phrases
            .iter()
            .find(|p| p.surface == "勉強している")
            .unwrap_or_else(|| {
                let debug_tokens: Vec<_> = analysis
                    .tokens
                    .iter()
                    .map(|t| format!("{}/{}({})", t.surface, t.lemma, t.pos))
                    .collect();
                let debug_phrases: Vec<_> = phrases
                    .iter()
                    .map(|p| format!("{}/{}({})", p.surface, p.lemma, p.pos))
                    .collect();
                panic!(
                    "expected single 勉強している phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}"
                );
            });
        assert_eq!(benkyo.lemma, "勉強する");
        assert!(benkyo.is_content_word);
        assert!(!benkyo.is_function_word);
        assert!(
            benkyo.grammar_notes.iter().any(|n| n.contains("ている")),
            "expected ている grammar note on 勉強している, got {:?}",
            benkyo.grammar_notes
        );

        for particle in ["を", "は", "で", "が", "も", "と", "から"] {
            let matches: Vec<_> = phrases.iter().filter(|p| p.surface == particle).collect();
            assert!(
                !matches.is_empty(),
                "expected particle {particle} in passage 1 phrases"
            );
            for p in matches {
                assert!(
                    p.is_function_word && !p.is_content_word,
                    "particle {particle} should be function word, got {p:?}"
                );
            }
        }

        for punct in ["。", "、"] {
            let matches: Vec<_> = phrases.iter().filter(|p| p.surface == punct).collect();
            assert!(
                !matches.is_empty(),
                "expected punctuation {punct} in passage 1 phrases"
            );
            for p in matches {
                assert!(
                    !p.is_content_word && !p.is_function_word,
                    "punctuation {punct} should be neither content nor function word, got {p:?}"
                );
            }
        }
    }

    #[test]
    fn passage_2_attaches_expected_grammar_notes_and_preserves_text() {
        let wk = WkSubjectLookup::default();
        let plain = strip_ruby_markup(SEED_PASSAGES[1].content_ruby);
        let analysis = analyze_japanese_text(&plain, &wk);
        let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);

        let joined_surface: String = phrases.iter().map(|p| p.surface.as_str()).collect();
        assert_eq!(joined_surface, plain);

        let debug_tokens: Vec<_> = analysis
            .tokens
            .iter()
            .map(|t| format!("{}/{}({})", t.surface, t.lemma, t.pos))
            .collect();
        let debug_phrases: Vec<_> = phrases
            .iter()
            .map(|p| format!("{}/{}({}):{:?}", p.surface, p.lemma, p.pos, p.grammar_notes))
            .collect();

        let rain = phrases
            .iter()
            .find(|p| p.surface.contains("降って"))
            .unwrap_or_else(|| {
                panic!("missing 降って phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}")
            });
        assert!(
            rain.grammar_notes.iter().any(|n| n.contains("ている")),
            "expected ている note on {}, got {:?}\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}",
            rain.surface,
            rain.grammar_notes
        );

        let forgot = phrases
            .iter()
            .find(|p| p.surface.contains("忘れてしまった"))
            .unwrap_or_else(|| {
                panic!("missing 忘れてしまった phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}")
            });
        assert!(
            forgot
                .grammar_notes
                .iter()
                .any(|n| n.contains("てしまう")),
            "expected てしまう note on {}, got {:?}",
            forgot.surface,
            forgot.grammar_notes
        );

        let drinking = phrases
            .iter()
            .find(|p| p.surface.contains("飲みながら"))
            .unwrap_or_else(|| {
                panic!("missing 飲みながら phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}")
            });
        assert!(
            drinking
                .grammar_notes
                .iter()
                .any(|n| n.contains("ながら")),
            "expected ながら note on {}, got {:?}",
            drinking.surface,
            drinking.grammar_notes
        );

        let buy = phrases
            .iter()
            .find(|p| p.surface.contains("買わなければ"))
            .unwrap_or_else(|| {
                panic!("missing 買わなければ phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}")
            });
        assert!(
            buy.grammar_notes
                .iter()
                .any(|n| n.contains("なければならない")),
            "expected なければならない note on {}, got {:?}\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}",
            buy.surface,
            buy.grammar_notes
        );
    }

    fn debug_analysis(
        tokens: &[AnalyzedToken],
        phrases: &[ReadingPhrase],
    ) -> (Vec<String>, Vec<String>) {
        let debug_tokens = tokens
            .iter()
            .map(|t| format!("{}/{}({})[{}]", t.surface, t.lemma, t.pos, t.reading))
            .collect();
        let debug_phrases = phrases
            .iter()
            .map(|p| {
                format!(
                    "{}/{}({})[{}]:{:?}",
                    p.surface, p.lemma, p.pos, p.lemma_reading, p.grammar_notes
                )
            })
            .collect();
        (debug_tokens, debug_phrases)
    }

    #[test]
    fn enrich_wk_fields_and_apply_enrichment_phrases_match_nlp_rules() {
        let mut wk = WkSubjectLookup::default();
        wk.vocab_levels.insert("勉強".to_string(), 15);
        wk.vocab_levels.insert("テスト".to_string(), 3);
        wk.kanji_levels.insert("勉".to_string(), 12);
        wk.kanji_levels.insert("強".to_string(), 7);
        wk.kanji_levels.insert("新".to_string(), 9);
        wk.kanji_levels.insert("聞".to_string(), 10);
        wk.known_kanji.insert("勉".to_string());
        wk.known_kanji.insert("強".to_string());
        wk.known_kanji.insert("新".to_string());

        // Iteration mark '々' is ignored for wk_known / wk_level
        wk.kanji_levels.insert("人".to_string(), 1);
        wk.known_kanji.insert("人".to_string());
        assert_eq!(enrich_wk_fields("人々", "人々", &wk), (Some(1), true));

        // All kanji known -> wk_known = true, bare-noun vocab level preferred over kanji levels
        assert_eq!(
            enrich_wk_fields("勉強している", "勉強する", &wk),
            (Some(15), true)
        );

        // Kana/katakana suru-noun bare vocab fallback works even without kanji
        assert_eq!(
            enrich_wk_fields("テストした", "テストする", &wk),
            (Some(3), false)
        );

        // Explicit 勉強する entry takes precedence over bare noun 勉強
        let mut wk_explicit = wk.clone();
        wk_explicit.vocab_levels.insert("勉強する".to_string(), 12);
        assert_eq!(
            enrich_wk_fields("勉強している", "勉強する", &wk_explicit),
            (Some(12), true)
        );

        // Partial kanji known -> wk_known = false, max kanji level used when vocab missing
        assert_eq!(enrich_wk_fields("新聞", "新聞", &wk), (Some(10), false));

        // No kanji -> wk_known = false, vocab level still works
        assert_eq!(enrich_wk_fields("する", "する", &wk), (None, false));

        let mut phrases = group_tokens_into_phrases(
            &analyze_japanese_text("勉強している新聞。", &wk).tokens,
            &WkSubjectLookup::default(),
        );
        assert!(phrases.iter().all(|p| p.wk_level.is_none() && !p.wk_known));

        apply_wk_enrichment_phrases(&mut phrases, &wk);
        let benkyo = phrases.iter().find(|p| p.surface == "勉強している").unwrap();
        assert_eq!(benkyo.wk_level, Some(15));
        assert!(benkyo.wk_known);

        let shinbun = phrases.iter().find(|p| p.surface == "新聞").unwrap();
        assert_eq!(shinbun.wk_level, Some(10));
        assert!(!shinbun.wk_known);
    }

    #[test]
    fn homestay_passage_merges_split_te_itadaku_without_false_te_iru() {
        let wk = WkSubjectLookup::default();
        let passage = SEED_PASSAGES
            .iter()
            .find(|p| strip_ruby_markup(p.content_ruby).contains("送っていただけませんか"))
            .expect("expected seeded homestay passage with 送っていただけませんか");
        let plain = strip_ruby_markup(passage.content_ruby);
        let analysis = analyze_japanese_text(&plain, &wk);
        let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
        let (debug_tokens, debug_phrases) = debug_analysis(&analysis.tokens, &phrases);

        let send = phrases
            .iter()
            .find(|p| p.surface == "送っていただけません")
            .unwrap_or_else(|| {
                panic!(
                    "expected single 送っていただけません phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}"
                )
            });
        assert_eq!(send.lemma, "送る");
        assert_eq!(send.lemma_reading, "おくる");
        assert!(
            send.grammar_notes.iter().any(|n| n.contains("ていただく")),
            "expected ていただく note on {}, got {:?}\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}",
            send.surface,
            send.grammar_notes
        );
        assert!(
            !send.grammar_notes.iter().any(|n| n.contains("ている")),
            "did not expect ている note on {}, got {:?}",
            send.surface,
            send.grammar_notes
        );

        let sleeping_analysis = analyze_japanese_text("寝ていただけです。", &wk);
        let sleeping_phrases = group_tokens_into_phrases(&sleeping_analysis.tokens, &wk);
        let (sleep_toks, sleep_phs) = debug_analysis(&sleeping_analysis.tokens, &sleeping_phrases);
        let sleeping = sleeping_phrases
            .iter()
            .find(|p| p.surface == "寝ていた")
            .unwrap_or_else(|| {
                panic!(
                    "expected 寝ていた phrase for 寝ていただけです。\ntokens: {sleep_toks:?}\nphrases: {sleep_phs:?}"
                )
            });
        assert!(
            sleeping.grammar_notes.iter().any(|n| n.contains("ている")),
            "expected ている note on 寝ていた, got {:?}",
            sleeping.grammar_notes
        );
        assert!(
            !sleeping
                .grammar_notes
                .iter()
                .any(|n| n.contains("ていただく")),
            "did not expect ていただく note on 寝ていた, got {:?}",
            sleeping.grammar_notes
        );

        let polite_analysis = analyze_japanese_text("送っていただきました。", &wk);
        let polite_phrases = group_tokens_into_phrases(&polite_analysis.tokens, &wk);
        let (polite_toks, polite_phs) = debug_analysis(&polite_analysis.tokens, &polite_phrases);
        let polite = polite_phrases
            .iter()
            .find(|p| p.surface == "送っていただきました")
            .unwrap_or_else(|| {
                panic!(
                    "expected single 送っていただきました phrase.\ntokens: {polite_toks:?}\nphrases: {polite_phs:?}"
                )
            });
        assert!(
            polite.grammar_notes.iter().any(|n| n.contains("ていただく")),
            "expected ていただく note on 送っていただきました, got {:?}",
            polite.grammar_notes
        );
        assert!(
            !polite.grammar_notes.iter().any(|n| n.contains("ている")),
            "did not expect ている note on 送っていただきました, got {:?}",
            polite.grammar_notes
        );
    }

    #[test]
    fn clinic_passage_merges_nakutemo_ii_desu_and_yoi() {
        let wk = WkSubjectLookup::default();
        let passage = SEED_PASSAGES
            .iter()
            .find(|p| strip_ruby_markup(p.content_ruby).contains("来なくてもいいです"))
            .expect("expected seeded clinic passage with 来なくてもいいです");
        let plain = strip_ruby_markup(passage.content_ruby);
        let analysis = analyze_japanese_text(&plain, &wk);
        let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
        let (debug_tokens, debug_phrases) = debug_analysis(&analysis.tokens, &phrases);

        let come = phrases
            .iter()
            .find(|p| p.surface == "来なくてもいいです")
            .unwrap_or_else(|| {
                panic!(
                    "expected single 来なくてもいいです phrase.\ntokens: {debug_tokens:?}\nphrases: {debug_phrases:?}"
                )
            });
        assert_eq!(come.lemma, "来る");
        assert_eq!(come.lemma_reading, "くる");
        assert!(
            come.grammar_notes
                .iter()
                .any(|n| n.contains("なくてもいい")),
            "expected なくてもいい note on {}, got {:?}",
            come.surface,
            come.grammar_notes
        );

        let eat_analysis = analyze_japanese_text("食べなくてもよい。", &wk);
        let eat_phrases = group_tokens_into_phrases(&eat_analysis.tokens, &wk);
        let (eat_toks, eat_phs) = debug_analysis(&eat_analysis.tokens, &eat_phrases);
        let eat = eat_phrases
            .iter()
            .find(|p| p.surface == "食べなくてもよい")
            .unwrap_or_else(|| {
                panic!(
                    "expected single 食べなくてもよい phrase.\ntokens: {eat_toks:?}\nphrases: {eat_phs:?}"
                )
            });
        assert!(
            eat.grammar_notes
                .iter()
                .any(|n| n.contains("なくてもいい")),
            "expected なくてもいい note on 食べなくてもよい, got {:?}",
            eat.grammar_notes
        );
    }

    #[test]
    fn desiderative_past_and_negative_forms_get_tai_note_and_lemma_reading() {
        let wk = WkSubjectLookup::default();
        for (sentence, expected_surface, expected_lemma_reading) in [
            ("行きたかった。", "行きたかった", "いく"),
            ("食べたくない。", "食べたくない", "たべる"),
            ("食べたくなかった。", "食べたくなかった", "たべる"),
            ("行きたかったです。", "行きたかったです", "いく"),
        ] {
            let analysis = analyze_japanese_text(sentence, &wk);
            let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
            let (toks, phs) = debug_analysis(&analysis.tokens, &phrases);
            let phrase = phrases
                .iter()
                .find(|p| p.surface == expected_surface)
                .unwrap_or_else(|| {
                    panic!(
                        "expected {expected_surface} in {sentence}.\ntokens: {toks:?}\nphrases: {phs:?}"
                    )
                });
            assert_eq!(phrase.lemma_reading, expected_lemma_reading);
            assert!(
                phrase.grammar_notes.iter().any(|n| n == "たい = want to"),
                "expected 'たい = want to' on {expected_surface}, got {:?}",
                phrase.grammar_notes
            );
        }

        for sentence in ["痛くなかった。", "食べなかった。"] {
            let analysis = analyze_japanese_text(sentence, &wk);
            let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
            let (toks, phs) = debug_analysis(&analysis.tokens, &phrases);
            assert!(
                phrases
                    .iter()
                    .all(|p| !p.grammar_notes.iter().any(|n| n.contains("たい"))),
                "did not expect たい note in {sentence}.\ntokens: {toks:?}\nphrases: {phs:?}"
            );
        }
    }

    #[test]
    fn suru_merge_blocks_plain_time_nouns_and_merges_valid_compounds() {
        let wk = WkSubjectLookup::default();

        for (sentence, forbidden_lemma) in [
            ("毎日します。", "毎日する"),
            ("明日します。", "明日する"),
        ] {
            let analysis = analyze_japanese_text(sentence, &wk);
            let phrases = group_tokens_into_phrases(&analysis.tokens, &wk);
            let (toks, phs) = debug_analysis(&analysis.tokens, &phrases);
            assert!(
                phrases.iter().all(|p| p.lemma != forbidden_lemma),
                "did not expect {forbidden_lemma} in {sentence}.\ntokens: {toks:?}\nphrases: {phs:?}"
            );
            assert!(
                phrases.len() >= 3,
                "expected separate noun and する phrases in {sentence}.\ntokens: {toks:?}\nphrases: {phs:?}"
            );
        }

        let benkyo_analysis = analyze_japanese_text("勉強している。", &wk);
        let benkyo_phrases = group_tokens_into_phrases(&benkyo_analysis.tokens, &wk);
        let (btoks, bphs) = debug_analysis(&benkyo_analysis.tokens, &benkyo_phrases);
        let benkyo = benkyo_phrases
            .iter()
            .find(|p| p.surface == "勉強している")
            .unwrap_or_else(|| {
                panic!("expected 勉強している.\ntokens: {btoks:?}\nphrases: {bphs:?}")
            });
        assert_eq!(benkyo.lemma, "勉強する");
        assert_eq!(benkyo.lemma_reading, "べんきょうする");

        let dokyo_analysis = analyze_japanese_text("同居している。", &wk);
        let dokyo_phrases = group_tokens_into_phrases(&dokyo_analysis.tokens, &wk);
        let (dtoks, dphs) = debug_analysis(&dokyo_analysis.tokens, &dokyo_phrases);
        let dokyo = dokyo_phrases
            .iter()
            .find(|p| p.surface == "同居している")
            .unwrap_or_else(|| {
                panic!("expected 同居している.\ntokens: {dtoks:?}\nphrases: {dphs:?}")
            });
        assert_eq!(dokyo.lemma, "同居する");
        assert_eq!(dokyo.lemma_reading, "");
    }
}
