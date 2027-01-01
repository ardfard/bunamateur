use crate::nlp::{AnalyzedToken, WkSubjectLookup};
use crate::wanikani::is_kanji;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReadingPhrase {
    pub surface: String,
    pub lemma: String,
    pub reading: String,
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

    let wk_level = wk
        .vocab_levels
        .get(lemma)
        .or_else(|| wk.vocab_levels.get(surface))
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

fn append_surface_grammar_notes(
    surface: &str,
    lemma: &str,
    pos: &str,
    notes: &mut Vec<String>,
) {
    if !matches!(pos, "verb" | "i-adj") {
        return;
    }

    let checks: &[(&[&str], &str)] = &[
        (
            &[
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
            ],
            "ている = ongoing action or resulting state",
        ),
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
            &["ていただ", "でいただ"],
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
        (&["なくてもいい"], "なくてもいい = don't have to"),
        (&["てください", "でください"], "てください = please do"),
    ];

    for (patterns, note) in checks {
        if patterns.iter().any(|p| surface.contains(p)) {
            push_note_unique(notes, note);
        }
    }

    if pos == "verb"
        && !lemma.ends_with("たい")
        && surface.contains("たい")
        && !surface.contains("てみたい")
    {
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
        let mut j = i + 1;

        // Rule A: Suru-verb compound (e.g. 勉強 + する/して/している)
        if pos == "noun" && j < tokens.len() {
            let next = &tokens[j];
            if next.lemma == "する"
                && (next.surface.starts_with('し')
                    || next.surface.starts_with('す')
                    || next.surface.starts_with('さ'))
            {
                append_merged_token(&mut surface, &mut reading, &mut ruby, next);
                lemma = format!("{}する", lemma);
                pos = "verb".to_string();
                j += 1;
            }
        }

        // Rule B: Attached auxiliaries & subsidiary verbs
        while matches!(pos.as_str(), "verb" | "i-adj" | "na-adj") && j < tokens.len() {
            let next = &tokens[j];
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
                    "たい" | "たく" | "たかった" | "たくない" | "たければ"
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
                    || surface.ends_with("ない")
                    || surface.ends_with("なかった")
                    || surface.ends_with("そう")
                    || surface.ends_with("よかった")))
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

    #[test]
    fn enrich_wk_fields_and_apply_enrichment_phrases_match_nlp_rules() {
        let mut wk = WkSubjectLookup::default();
        wk.vocab_levels.insert("勉強する".to_string(), 12);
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

        // All kanji known -> wk_known = true, vocab level preferred
        assert_eq!(
            enrich_wk_fields("勉強している", "勉強する", &wk),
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
        assert_eq!(benkyo.wk_level, Some(12));
        assert!(benkyo.wk_known);

        let shinbun = phrases.iter().find(|p| p.surface == "新聞").unwrap();
        assert_eq!(shinbun.wk_level, Some(10));
        assert!(!shinbun.wk_known);
    }
}
