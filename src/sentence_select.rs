use crate::wanikani::strip_ruby_markup;
use chrono::{DateTime, Utc};
use std::cmp::Reverse;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormRegister {
    Polite,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormTense {
    Past,
    NonPast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormPolarity {
    Negative,
    Affirmative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentenceForm {
    pub register: FormRegister,
    pub tense: FormTense,
    pub polarity: FormPolarity,
}

#[derive(Debug, Clone, Copy)]
pub struct SentenceCandidate {
    pub id: i64,
    pub form: SentenceForm,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SentenceExposure {
    pub shown_count: i64,
    pub last_shown_at: Option<DateTime<Utc>>,
    pub last_log_id: i64,
}

const POLITE_MARKERS: &[&str] = &[
    "ます",
    "ません",
    "ました",
    "ませんでした",
    "ましょう",
    "です",
    "でした",
    "ではありません",
    "じゃありません",
    "ございます",
    "ください",
];

const NEGATIVE_MARKERS: &[&str] = &[
    "ません",
    "ませんでした",
    "じゃない",
    "ではない",
    "じゃありません",
    "ではありません",
    "なかった",
    "ない",
    "ずに",
];

const PAST_MARKERS: &[&str] = &[
    "ました",
    "ませんでした",
    "でした",
    "なかった",
    "だった",
    "かった",
];

fn ends_with_verb_past_da(trimmed: &str) -> bool {
    if let Some(prefix) = trimmed.strip_suffix("いだ") {
        return !prefix.is_empty()
            && trimmed != "よていだ"
            && trimmed != "あいだ"
            && !["みたいだ", "せいだ", "くらいだ", "ぐらいだ"]
                .iter()
                .any(|s| trimmed.ends_with(s));
    }
    if let Some(prefix) = trimmed.strip_suffix("んだ") {
        return !(prefix.is_empty()
            || trimmed.ends_with("もんだ")
            || prefix.ends_with(['な', 'る', 'い', 'う', 'く', 'ぐ', 'つ', 'ぬ', 'ぶ', 'む']));
    }
    false
}

/// Classifies a cloze sentence along register, tense, and polarity axes so sentence
/// rotation can prefer contrasting grammatical forms over repeats.
pub fn classify_sentence_form(answer: &str, jp_after: &str, hint: &str) -> SentenceForm {
    let plain_answer = strip_ruby_markup(answer);
    let plain_after = strip_ruby_markup(jp_after);
    let hint_lc = hint.to_lowercase();
    let contains_any =
        |markers: &[&str]| markers.iter().any(|m| plain_answer.contains(m) || plain_after.contains(m));

    let register = if contains_any(POLITE_MARKERS)
        || hint_lc.contains("polite")
        || hint_lc.contains("formal")
    {
        FormRegister::Polite
    } else {
        FormRegister::Plain
    };

    let polarity = if contains_any(NEGATIVE_MARKERS)
        || hint_lc.contains("negative")
        || hint_lc.contains("neg.")
    {
        FormPolarity::Negative
    } else {
        FormPolarity::Affirmative
    };

    let trimmed_answer = plain_answer
        .trim()
        .trim_end_matches(['。', '！', '？', '!', '?', '」']);
    let hint_for_tense = hint_lc
        .replace("non-past", "")
        .replace("nonpast", "")
        .replace("non past", "");
    let tense = if contains_any(PAST_MARKERS)
        || trimmed_answer.ends_with('た')
        || ends_with_verb_past_da(trimmed_answer)
        || hint_for_tense.contains("past")
    {
        FormTense::Past
    } else {
        FormTense::NonPast
    };

    SentenceForm {
        register,
        tense,
        polarity,
    }
}

/// Counts how many grammatical axes differ between two sentence forms (`0..=3`).
pub fn form_distance(a: SentenceForm, b: SentenceForm) -> u8 {
    u8::from(a.register != b.register)
        + u8::from(a.tense != b.tense)
        + u8::from(a.polarity != b.polarity)
}

/// Picks the index of the next sentence to show, balancing exposure counts, avoiding
/// consecutive repeats, and maximizing grammatical form variety relative to the last
/// shown (or explicitly excluded) sentence.
pub fn select_next_sentence(
    sentences: &[SentenceCandidate],
    history: &HashMap<i64, SentenceExposure>,
    exclude_id: Option<i64>,
) -> Option<usize> {
    if sentences.is_empty() {
        return None;
    }
    if sentences.len() == 1 {
        return if exclude_id == Some(sentences[0].id) {
            None
        } else {
            Some(0)
        };
    }

    // Ignore history entries for sentences no longer present so deleted rows cannot skew picks.
    let last_shown = sentences
        .iter()
        .filter_map(|cand| {
            let exp = history.get(&cand.id)?;
            if exp.shown_count > 0 {
                Some((cand.id, cand.form, (exp.last_shown_at, exp.last_log_id)))
            } else {
                None
            }
        })
        .max_by_key(|&(_, _, recency)| recency);
    let last_shown_id = last_shown.map(|(id, _, _)| id);

    let ref_form = exclude_id
        .and_then(|eid| sentences.iter().find(|c| c.id == eid).map(|c| c.form))
        .or_else(|| last_shown.map(|(_, form, _)| form));

    let eligible: Vec<(usize, &SentenceCandidate)> = if let Some(eid) = exclude_id {
        let filtered: Vec<_> = sentences
            .iter()
            .enumerate()
            .filter(|(_, c)| c.id != eid)
            .collect();
        if filtered.is_empty() {
            return None;
        }
        filtered
    } else {
        let all: Vec<_> = sentences.iter().enumerate().collect();
        if let Some(lid) = last_shown_id {
            let without_last: Vec<_> =
                all.iter().copied().filter(|(_, c)| c.id != lid).collect();
            if !without_last.is_empty() {
                without_last
            } else {
                all
            }
        } else {
            all
        }
    };

    let min_count = eligible
        .iter()
        .map(|(_, c)| history.get(&c.id).map_or(0, |exp| exp.shown_count))
        .min()?;

    eligible
        .into_iter()
        .filter(|(_, c)| history.get(&c.id).map_or(0, |exp| exp.shown_count) == min_count)
        .min_by_key(|&(idx, c)| {
            let exp = history.get(&c.id).copied().unwrap_or_default();
            let dist = ref_form.map_or(0, |rf| form_distance(c.form, rf));
            (Reverse(dist), exp.last_shown_at, exp.last_log_id, idx)
        })
        .map(|(idx, _)| idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn form(register: FormRegister, tense: FormTense, polarity: FormPolarity) -> SentenceForm {
        SentenceForm {
            register,
            tense,
            polarity,
        }
    }

    #[test]
    fn classifies_forms_with_ruby_markup_and_hints() {
        let polite_nonpast_aff = classify_sentence_form("[食|た]べています", "。", "");
        assert_eq!(
            polite_nonpast_aff,
            form(
                FormRegister::Polite,
                FormTense::NonPast,
                FormPolarity::Affirmative
            )
        );

        let polite_past_neg = classify_sentence_form("[飲|の]みませんでした", "", "");
        assert_eq!(
            polite_past_neg,
            form(
                FormRegister::Polite,
                FormTense::Past,
                FormPolarity::Negative
            )
        );

        let plain_past_aff = classify_sentence_form("[行|い]った", "！", "");
        assert_eq!(
            plain_past_aff,
            form(
                FormRegister::Plain,
                FormTense::Past,
                FormPolarity::Affirmative
            )
        );

        let plain_nonpast_neg_after = classify_sentence_form("[見|み]て", "いない。", "");
        assert_eq!(
            plain_nonpast_neg_after,
            form(
                FormRegister::Plain,
                FormTense::NonPast,
                FormPolarity::Negative
            )
        );

        let plain_past_neg = classify_sentence_form("行かなかった", "", "");
        assert_eq!(
            plain_past_neg,
            form(FormRegister::Plain, FormTense::Past, FormPolarity::Negative)
        );

        let polite_past_from_after = classify_sentence_form("[食|た]べて", "[い]ました。", "");
        assert_eq!(
            polite_past_from_after,
            form(
                FormRegister::Polite,
                FormTense::Past,
                FormPolarity::Affirmative
            )
        );

        let hint_only = classify_sentence_form("〜て", "", "Formal, Past, Neg.");
        assert_eq!(
            hint_only,
            form(
                FormRegister::Polite,
                FormTense::Past,
                FormPolarity::Negative
            )
        );

        let plain_nonpast_aff = classify_sentence_form("[書|か]く", "。", "");
        assert_eq!(
            plain_nonpast_aff,
            form(
                FormRegister::Plain,
                FormTense::NonPast,
                FormPolarity::Affirmative
            )
        );

        assert_eq!(form_distance(plain_nonpast_aff, polite_past_neg), 3);
        assert_eq!(form_distance(plain_nonpast_aff, plain_past_aff), 1);
        assert_eq!(form_distance(plain_nonpast_aff, plain_nonpast_aff), 0);
    }

    #[test]
    fn six_sentences_twelve_selections_no_consecutive_repeats_and_balanced_coverage() {
        let candidates = vec![
            SentenceCandidate {
                id: 1,
                form: form(
                    FormRegister::Polite,
                    FormTense::NonPast,
                    FormPolarity::Affirmative,
                ),
            },
            SentenceCandidate {
                id: 2,
                form: form(
                    FormRegister::Polite,
                    FormTense::Past,
                    FormPolarity::Affirmative,
                ),
            },
            SentenceCandidate {
                id: 3,
                form: form(
                    FormRegister::Polite,
                    FormTense::NonPast,
                    FormPolarity::Negative,
                ),
            },
            SentenceCandidate {
                id: 4,
                form: form(
                    FormRegister::Plain,
                    FormTense::NonPast,
                    FormPolarity::Affirmative,
                ),
            },
            SentenceCandidate {
                id: 5,
                form: form(
                    FormRegister::Plain,
                    FormTense::Past,
                    FormPolarity::Affirmative,
                ),
            },
            SentenceCandidate {
                id: 6,
                form: form(FormRegister::Plain, FormTense::Past, FormPolarity::Negative),
            },
        ];

        let mut history: HashMap<i64, SentenceExposure> = HashMap::new();
        let mut counts: HashMap<i64, usize> = HashMap::new();
        let base_time = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut prev_id = None;

        for step in 1..=12i64 {
            let idx = select_next_sentence(&candidates, &history, None)
                .expect("should always select a sentence");
            let picked_id = candidates[idx].id;
            if let Some(prev) = prev_id {
                assert_ne!(
                    picked_id, prev,
                    "step {step} repeated previous sentence {prev}"
                );
            }
            prev_id = Some(picked_id);
            *counts.entry(picked_id).or_default() += 1;

            let entry = history.entry(picked_id).or_default();
            entry.shown_count += 1;
            entry.last_shown_at = Some(base_time + Duration::minutes(step));
            entry.last_log_id = step;
        }

        for cand in &candidates {
            let count = counts.get(&cand.id).copied().unwrap_or(0);
            assert_eq!(count, 2, "sentence {} should appear exactly twice", cand.id);
        }
    }

    #[test]
    fn prefers_different_form_among_equally_unseen_candidates() {
        let base_form = form(
            FormRegister::Polite,
            FormTense::NonPast,
            FormPolarity::Affirmative,
        );
        let differing_form = form(FormRegister::Plain, FormTense::Past, FormPolarity::Negative);
        let candidates = vec![
            SentenceCandidate {
                id: 10,
                form: base_form,
            },
            SentenceCandidate {
                id: 20,
                form: base_form,
            },
            SentenceCandidate {
                id: 30,
                form: differing_form,
            },
        ];

        let mut history = HashMap::new();
        let t = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        history.insert(
            10,
            SentenceExposure {
                shown_count: 1,
                last_shown_at: Some(t),
                last_log_id: 1,
            },
        );

        let idx = select_next_sentence(&candidates, &history, None).unwrap();
        assert_eq!(candidates[idx].id, 30);

        let retry_idx = select_next_sentence(&candidates, &HashMap::new(), Some(10)).unwrap();
        assert_eq!(candidates[retry_idx].id, 30);
    }

    #[test]
    fn edge_cases_empty_single_two_and_skewed_history() {
        let f = form(
            FormRegister::Polite,
            FormTense::NonPast,
            FormPolarity::Affirmative,
        );
        let empty_history = HashMap::new();

        assert_eq!(select_next_sentence(&[], &empty_history, None), None);
        assert_eq!(select_next_sentence(&[], &empty_history, Some(1)), None);

        let single = vec![SentenceCandidate { id: 1, form: f }];
        assert_eq!(select_next_sentence(&single, &empty_history, None), Some(0));
        assert_eq!(
            select_next_sentence(&single, &empty_history, Some(1)),
            None
        );

        let pair = vec![
            SentenceCandidate { id: 1, form: f },
            SentenceCandidate { id: 2, form: f },
        ];
        let base_time = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        // Strict alternation across 6 steps
        let mut history = HashMap::new();
        let mut prev = None;
        for step in 1..=6i64 {
            let idx = select_next_sentence(&pair, &history, None).unwrap();
            let id = pair[idx].id;
            assert_ne!(prev, Some(id));
            prev = Some(id);
            let entry = history.entry(id).or_default();
            entry.shown_count += 1;
            entry.last_shown_at = Some(base_time + Duration::minutes(step));
            entry.last_log_id = step;
        }

        // Skewed prior history: id=1 was shown fewer times (1 vs 10) but most recently.
        let mut skewed = HashMap::new();
        skewed.insert(
            1,
            SentenceExposure {
                shown_count: 1,
                last_shown_at: Some(base_time + Duration::minutes(20)),
                last_log_id: 20,
            },
        );
        skewed.insert(
            2,
            SentenceExposure {
                shown_count: 10,
                last_shown_at: Some(base_time + Duration::minutes(10)),
                last_log_id: 10,
            },
        );
        // Deleted sentence with a newer timestamp must be ignored.
        skewed.insert(
            999,
            SentenceExposure {
                shown_count: 1,
                last_shown_at: Some(base_time + Duration::minutes(99)),
                last_log_id: 99,
            },
        );
        let idx = select_next_sentence(&pair, &skewed, None).unwrap();
        assert_eq!(pair[idx].id, 2);
    }

    #[test]
    fn distinguishes_verb_past_da_from_nonpast_copula_and_explanatory_da() {
        let nonpast_answers = [
            "はずだ",
            "つもりだ",
            "一方だ",
            "静かだ",
            "みたいだ",
            "せいだ",
            "ものだ",
            "もんだ",
            "のだ",
            "んだ",
            "行くんだ",
            "食べるんだ",
            "ないんだ",
            "学生なんだ",
            "よていだ",
            "あいだ",
            "くらいだ",
            "ぐらいだ",
            "だ",
        ];
        for answer in nonpast_answers {
            assert_eq!(
                classify_sentence_form(answer, "。", "").tense,
                FormTense::NonPast,
                "expected NonPast for {answer:?}"
            );
        }

        let past_answers = ["飲んだ", "のんだ", "泳いだ", "急いだ", "遊んだ", "行ったんだ"];
        for answer in past_answers {
            assert_eq!(
                classify_sentence_form(answer, "。", "").tense,
                FormTense::Past,
                "expected Past for {answer:?}"
            );
        }
    }

    #[test]
    fn handles_nonpast_and_past_tense_hints() {
        let nonpast_hints = [
            "polite nonpast • (as arranged) we'll have a meeting",
            "casual non-past • end up eating all of it",
            "non past form",
        ];
        for hint in nonpast_hints {
            assert_eq!(
                classify_sentence_form("〜", "", hint).tense,
                FormTense::NonPast,
                "expected NonPast for hint {hint:?}"
            );
        }

        assert_eq!(
            classify_sentence_form("〜", "", "polite past • went to Tokyo").tense,
            FormTense::Past
        );
    }
}
