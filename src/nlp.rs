//! Pure-Rust Japanese morphological analyzer, deconjugator, automatic furigana
//! annotator, WaniKani enrichment engine, and grammar pattern matcher.
//!
//! Designed to run 100% offline with zero external NLP dependencies by combining
//! a curated embedded JMdict-core lexicon, longest-match morphological
//! segmentation, multi-step verb/adjective deconjugation, and okurigana-aware
//! ruby generation.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Identifier string reported in [`NlpAnalysis::analyzer_engine`].
pub const ANALYZER_ENGINE_NAME: &str = "pure-rust-morph-jmdict-v1";

/// A single morphologically analyzed Japanese token.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnalyzedToken {
    /// Exact surface slice from the normalized input text.
    pub surface: String,
    /// Dictionary / base form obtained via lexicon lookup or deconjugation.
    pub lemma: String,
    /// Hiragana reading of `surface`.
    pub reading: String,
    /// Human-readable part-of-speech tag: `"noun"`, `"verb"`, `"i-adj"`,
    /// `"na-adj"`, `"adverb"`, `"particle"`, `"auxiliary"`, `"conjunction"`,
    /// `"expression"`, `"pronoun"`, `"number"`, `"punctuation"`, or `"other"`.
    pub pos: String,
    /// English glosses from the embedded JMdict-core lexicon (empty if unknown/punctuation).
    pub glosses: Vec<String>,
    /// JLPT level tag (e.g. `Some("N5")`..`Some("N1")`) when known.
    pub jlpt: Option<String>,
    /// Auto-furigana markup for this token (e.g. `"[毎日|まいにち]"` or `"[食|た]べる"`).
    pub ruby: String,
    /// WaniKani level populated from [`WkSubjectLookup`] when available.
    pub wk_level: Option<i32>,
    /// `true` if the token contains kanji and all kanji in the token are known in WaniKani.
    pub wk_known: bool,
    /// `true` for clickable dictionary tokens with glosses or content POS / kanji.
    pub is_content_word: bool,
}

/// WaniKani subject lookup table used to enrich analyzed tokens.
#[derive(Debug, Clone, Default)]
pub struct WkSubjectLookup {
    /// Single kanji character -> WaniKani level.
    pub kanji_levels: HashMap<String, i32>,
    /// Vocabulary surface/lemma -> WaniKani level.
    pub vocab_levels: HashMap<String, i32>,
    /// Kanji characters already known by the user.
    pub known_kanji: HashSet<String>,
}

/// Complete morphological analysis output for a Japanese text passage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NlpAnalysis {
    pub tokens: Vec<AnalyzedToken>,
    /// Full text reconstructed with automatic `[漢字|かんじ]` furigana.
    pub annotated_ruby: String,
    pub analyzer_engine: String,
}

/// Pluggable Japanese morphological analyzer interface.
pub trait JapaneseAnalyzer: Send + Sync {
    fn engine_name(&self) -> &'static str;
    fn analyze(&self, text: &str, wk: &WkSubjectLookup) -> NlpAnalysis;
}

/// Pure-Rust analyzer backed by an embedded JMdict-core lexicon and rule-based deconjugator.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmbeddedJapaneseAnalyzer;

impl JapaneseAnalyzer for EmbeddedJapaneseAnalyzer {
    fn engine_name(&self) -> &'static str {
        ANALYZER_ENGINE_NAME
    }

    fn analyze(&self, text: &str, wk: &WkSubjectLookup) -> NlpAnalysis {
        analyze_japanese_text(text, wk)
    }
}

/// Strip `[漢字|かんじ]` furigana markup down to plain text (`漢字`).
pub fn strip_ruby_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            let rest = &input[i + 1..];
            if let Some(bar_rel) = rest.find('|') {
                let base = &rest[..bar_rel];
                let after_bar = &rest[bar_rel + 1..];
                if !base.contains('[')
                    && !base.contains(']')
                    && !base.contains('\n')
                    && let Some(close_rel) = after_bar.find(']')
                {
                    let reading = &after_bar[..close_rel];
                    if !reading.contains('[') && !reading.contains('\n') {
                        out.push_str(base);
                        i += 1 + bar_rel + 1 + close_rel + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Analyze Japanese text into tokens, automatic furigana, and WaniKani enrichment.
pub fn analyze_japanese_text(text: &str, wk: &WkSubjectLookup) -> NlpAnalysis {
    let plain = strip_ruby_text(text);
    let lex = lexicon();
    let char_offsets: Vec<usize> = plain
        .char_indices()
        .map(|(idx, _)| idx)
        .chain(std::iter::once(plain.len()))
        .collect();
    let total_chars = char_offsets.len().saturating_sub(1);

    let mut tokens = Vec::new();
    let mut pos = 0usize;

    while pos < total_chars {
        let start_byte = char_offsets[pos];
        let first_ch = plain[start_byte..].chars().next().unwrap();

        // 1. Punctuation or whitespace
        if is_jp_punctuation(first_ch) {
            let mut end = pos + 1;
            if first_ch.is_ascii_whitespace() {
                while end < total_chars {
                    let ch = plain[char_offsets[end]..].chars().next().unwrap();
                    if ch.is_ascii_whitespace() {
                        end += 1;
                    } else {
                        break;
                    }
                }
            }
            let surface = &plain[start_byte..char_offsets[end]];
            tokens.push(build_plain_token(surface, "", "punctuation", false, wk));
            pos = end;
            continue;
        }

        // 2. Numeric literals (ASCII or full-width digits)
        if is_digit_char(first_ch) {
            let mut end = pos + 1;
            while end < total_chars {
                let ch = plain[char_offsets[end]..].chars().next().unwrap();
                if is_digit_char(ch) {
                    end += 1;
                } else {
                    break;
                }
            }
            let surface = &plain[start_byte..char_offsets[end]];
            tokens.push(build_plain_token(surface, surface, "number", true, wk));
            pos = end;
            continue;
        }

        // 3. Longest-match lexicon + morphological deconjugation search
        let max_len = (total_chars - pos).min(16);
        let mut matched: Option<(usize, AnalyzedToken)> = None;

        for len in (1..=max_len).rev() {
            let end_byte = char_offsets[pos + len];
            let slice = &plain[start_byte..end_byte];

            // Skip spans containing punctuation/whitespace
            if slice.chars().any(is_jp_punctuation) {
                continue;
            }

            // Priority A: Exact lexicon match
            if let Some(entries) = lex.by_surface.get(slice) {
                let entry = entries[0];
                let lemma = entry.lemma.unwrap_or(entry.surface);
                let token = build_lex_token(slice, lemma, entry.reading, entry, None, wk);
                matched = Some((pos + len, token));
                break;
            }

            // Priority B: Inflected verb / i-adjective deconjugation
            let next_text = &plain[end_byte..];
            if let Some(dm) = deconjugate_for_segmenter(slice, next_text, lex) {
                let lemma = dm.entry.lemma.unwrap_or(dm.entry.surface);
                let token = build_lex_token(
                    slice,
                    lemma,
                    &dm.derived_reading,
                    dm.entry,
                    Some(dm.label),
                    wk,
                );
                matched = Some((pos + len, token));
                break;
            }
        }

        if let Some((next_pos, token)) = matched {
            // C6: とか must not steal か from a longer kana word (かわいい / かえる…).
            // If a word starting at か spans past とか, emit と + that word instead.
            if token.surface == "とか"
                && let Some((ka_end, ka_token)) =
                    find_longer_word_from_ka(&plain, &char_offsets, pos, total_chars, lex, wk)
            {
                if let Some(to_entries) = lex.by_surface.get("と") {
                    let entry = to_entries[0];
                    let lemma = entry.lemma.unwrap_or(entry.surface);
                    let to_surface = &plain[start_byte..char_offsets[pos + 1]];
                    tokens.push(build_lex_token(
                        to_surface,
                        lemma,
                        entry.reading,
                        entry,
                        None,
                        wk,
                    ));
                } else {
                    tokens.push(build_plain_token("と", "と", "particle", false, wk));
                }
                tokens.push(ka_token);
                pos = ka_end;
                continue;
            }
            tokens.push(token);
            pos = next_pos;
            continue;
        }

        // 4. Unknown token fallback (Latin, Katakana, Kanji, or single Hiragana)
        if first_ch.is_ascii_alphabetic() {
            let mut end = pos + 1;
            while end < total_chars {
                let ch = plain[char_offsets[end]..].chars().next().unwrap();
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    end += 1;
                } else {
                    break;
                }
            }
            let surface = &plain[start_byte..char_offsets[end]];
            tokens.push(build_plain_token(surface, surface, "other", false, wk));
            pos = end;
            continue;
        }

        if is_katakana(first_ch) {
            let mut end = pos + 1;
            while end < total_chars {
                let b = char_offsets[end];
                let ch = plain[b..].chars().next().unwrap();
                if !is_katakana(ch) || has_known_prefix(&plain[b..], lex) {
                    break;
                }
                end += 1;
            }
            let surface = &plain[start_byte..char_offsets[end]];
            let reading = katakana_to_hiragana(surface);
            tokens.push(build_plain_token(surface, &reading, "noun", true, wk));
            pos = end;
            continue;
        }

        if is_kanji(first_ch) {
            let mut end = pos + 1;
            while end < total_chars {
                let b = char_offsets[end];
                let ch = plain[b..].chars().next().unwrap();
                if !is_kanji(ch) || has_known_prefix(&plain[b..], lex) {
                    break;
                }
                end += 1;
            }
            let surface = &plain[start_byte..char_offsets[end]];
            tokens.push(build_plain_token(surface, "", "noun", true, wk));
            pos = end;
            continue;
        }

        // Single unknown hiragana / symbol: advance 1 char so we resync immediately
        let end = pos + 1;
        let surface = &plain[start_byte..char_offsets[end]];
        let reading = katakana_to_hiragana(surface);
        tokens.push(build_plain_token(surface, &reading, "other", false, wk));
        pos = end;
    }

    let annotated_ruby: String = tokens.iter().map(|t| t.ruby.as_str()).collect();

    NlpAnalysis {
        tokens,
        annotated_ruby,
        analyzer_engine: ANALYZER_ENGINE_NAME.to_string(),
    }
}

/// Automatically annotate plain (or partially annotated) Japanese text with `[漢字|かんじ]` furigana.
pub fn auto_annotate_ruby(text: &str) -> String {
    let empty_wk = WkSubjectLookup::default();
    analyze_japanese_text(text, &empty_wk).annotated_ruby
}

/// Deconjugate an inflected Japanese verb or adjective surface form into candidate
/// `(dictionary_lemma, conjugation_label)` pairs, prioritizing lexicon-verified entries.
pub fn deconjugate_surface(surface: &str) -> Vec<(String, &'static str)> {
    let clean = strip_ruby_text(surface).trim().to_string();
    if clean.is_empty() {
        return Vec::new();
    }

    let lex = lexicon();
    let mut verified: Vec<(String, &'static str)> = Vec::new();
    let mut unverified: Vec<(String, &'static str)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Scope the mutable borrow of `verified`/`seen`/`unverified` so the fallback
    // merge below can mutate them freely (clippy::drop_non_drop on Rust 1.92).
    {
        let mut push_candidate =
            |lemma: String, label: &'static str, allowed: TargetClass, force_verified: bool| {
                if lemma.is_empty() || lemma == clean {
                    return;
                }
                let is_verified = force_verified || is_in_lexicon_with_class(&lemma, allowed, lex);
                if is_verified {
                    if seen.insert(lemma.clone()) {
                        verified.push((lemma, label));
                    }
                } else {
                    unverified.push((lemma, label));
                }
            };

        // 1. Compound suru-verb progressive/auxiliary forms (e.g., 勉強している -> 勉強する)
        const SURU_COMPOUND_RULES: &[(&str, &str)] = &[
            ("していませんでした", "progressive-polite-negative-past"),
            ("していません", "progressive-polite-negative"),
            ("していました", "progressive-polite-past"),
            ("しています", "progressive-polite"),
            ("していなかった", "progressive-negative-past"),
            ("していない", "progressive-negative"),
            ("していた", "progressive-past"),
            ("している", "progressive"),
            ("しなければなりません", "obligation-polite"),
            ("しなければならない", "obligation"),
            ("しませんでした", "polite-negative-past"),
            ("しません", "polite-negative"),
            ("しました", "polite-past"),
            ("します", "polite"),
            ("しましょう", "polite-volitional"),
            ("しなかった", "negative-past"),
            ("しなければ", "negative-conditional"),
            ("しない", "negative"),
            ("したかった", "desiderative-past"),
            ("したくない", "desiderative-negative"),
            ("したい", "desiderative"),
            ("して", "te-form"),
            ("した", "past"),
            ("しよう", "volitional"),
            ("すれば", "conditional"),
            ("される", "passive"),
            ("された", "passive-past"),
            ("させる", "causative"),
            ("させた", "causative-past"),
            ("できる", "potential"),
            ("できた", "potential-past"),
            ("できます", "potential-polite"),
        ];

        for &(suffix, label) in SURU_COMPOUND_RULES {
            if let Some(stem) = clean.strip_suffix(suffix) {
                if stem.is_empty() {
                    push_candidate("する".to_string(), label, TargetClass::Suru, false);
                } else if is_suru_noun(stem, lex) {
                    push_candidate(format!("{stem}する"), label, TargetClass::Suru, true);
                } else if stem.chars().any(is_kanji) {
                    push_candidate(format!("{stem}する"), label, TargetClass::Suru, false);
                }
            }
        }

        // 2. Verb + progressive/auxiliary compound endings (e.g. 食べている -> 食べる, 読んでいます -> 読む)
        const TE_AUX_TAILS: &[(&str, &str)] = &[
            ("ていませんでした", "progressive-polite-negative-past"),
            ("ていません", "progressive-polite-negative"),
            ("ていました", "progressive-polite-past"),
            ("ています", "progressive-polite"),
            ("ていなかった", "progressive-negative-past"),
            ("ていない", "progressive-negative"),
            ("ていた", "progressive-past"),
            ("ている", "progressive"),
            ("てる", "progressive-casual"),
            ("てしまいました", "completive-polite-past"),
            ("てしまった", "completive-past"),
            ("てしまう", "completive"),
            ("ておきます", "preparatory-polite"),
            ("ておく", "preparatory"),
            ("てみます", "experiential-polite"),
            ("てみる", "experiential"),
            ("でいません", "progressive-polite-negative"),
            ("でいました", "progressive-polite-past"),
            ("でいます", "progressive-polite"),
            ("でいない", "progressive-negative"),
            ("でいた", "progressive-past"),
            ("でいる", "progressive"),
        ];

        for &(tail, label) in TE_AUX_TAILS {
            if let Some(prefix) = clean.strip_suffix(tail) {
                let te_char = if tail.starts_with('で') {
                    "で"
                } else {
                    "て"
                };
                let te_form = format!("{prefix}{te_char}");
                for (cand, _, cls) in generate_single_step_candidates(&te_form) {
                    push_candidate(cand, label, cls, false);
                }
            }
        }

        // 3. Single-step & chained (2-step) verb/adjective deconjugation
        let step1 = generate_single_step_candidates(&clean);
        for (cand, label, cls) in &step1 {
            push_candidate(cand.clone(), label, *cls, false);
        }

        // Chained step 2 (e.g., 読めなかった -> 読める -> 読む, 行われた -> 行われる -> 行う)
        for (mid, label1, mid_cls) in &step1 {
            if *mid_cls != TargetClass::Ichidan {
                continue;
            }
            let step2 = generate_secondary_voice_candidates(mid);
            for (cand2, label2, cls2) in step2 {
                let combined = combine_voice_label(label2, label1);
                push_candidate(cand2, combined, cls2, false);
            }
        }

        // 4. な-adjective copula forms (e.g. 静かだった -> 静か)
        const NA_ADJ_SUFFIXES: &[(&str, &str)] = &[
            ("ではありませんでした", "polite-negative-past"),
            ("ではありません", "polite-negative"),
            ("じゃありません", "polite-negative"),
            ("ではなかった", "negative-past"),
            ("じゃなかった", "negative-past"),
            ("ではない", "negative"),
            ("じゃない", "negative"),
            ("でした", "polite-past"),
            ("だった", "past"),
            ("です", "polite"),
            ("だ", "plain"),
        ];

        for &(suffix, label) in NA_ADJ_SUFFIXES {
            if let Some(stem) = clean.strip_suffix(suffix)
                && !stem.is_empty()
            {
                push_candidate(stem.to_string(), label, TargetClass::NaAdj, false);
            }
        }
    } // end push_candidate borrow scope

    // Append deduplicated unverified fallbacks only if not already in verified
    for (lemma, label) in unverified {
        if seen.insert(lemma.clone()) {
            verified.push((lemma, label));
        }
    }

    verified
}

/// Match a grammar `pattern` (e.g. `"ている"`, `"ようになる"`, `"おかげで"`,
/// `"にもかかわらず"`, `"なければならない"`, `"つもり"`) against a morphologically
/// analyzed Japanese text, returning the matched surface snippet if found.
///
/// Uses token surfaces, lemmas, readings, verb inflectional suffixes, and
/// contiguous multi-token spans while avoiding false positives inside unrelated
/// words (e.g. `"たい"` inside `大変` or `痛い`, `"のに"` inside `昨日の荷物`).
pub fn match_pattern_against_analysis(
    pattern: &str,
    plain_text: &str,
    analysis: &NlpAnalysis,
) -> Option<String> {
    let cleaned_raw = strip_ruby_text(pattern);
    let cleaned = cleaned_raw
        .trim()
        .trim_matches(|c| matches!(c, '〜' | '～' | '~' | ' '))
        .trim();
    if cleaned.is_empty() {
        return None;
    }

    let pat_chars = cleaned.chars().count();
    let pat_norm = normalize_grammar_form(cleaned);
    let tokens = &analysis.tokens;

    // Casual contracted 〜てる / 〜でる must NOT match via reading/lemma of 出る (でる) or 照る (てる).
    // Only tag real te-iru contractions: verb て/で-form + る (食べてる / 読んでる / 出てる).
    if cleaned == "てる" || cleaned == "でる" {
        return match_contracted_te_iru(cleaned, tokens);
    }

    // Unit 19: からこそ must not tag as kara-reason's 〜から tails (だから / ないから / …).
    // 〈kara-koso〉 owns 〜からこそ; keep kara-reason from stealing the shared から stem.
    if matches!(cleaned, "だから" | "ないから" | "ますから" | "ですから") {
        return match_kara_reason_tail_excluding_koso(cleaned, tokens, plain_text);
    }

    // Progressive ている must not fire inside ていただけ… / ていただい…
    if matches!(
        cleaned,
        "ている"
            | "でいる"
            | "ています"
            | "でいます"
            | "ていた"
            | "でいた"
            | "ていない"
            | "でいない"
            | "ていません"
            | "でいません"
            | "ていました"
            | "でいました"
    ) {
        return match_te_iru_not_itadaku(cleaned, tokens);
    }

    // Invitation ませんか / ましょう — not request-ladder ていただけませんか etc.
    if matches!(cleaned, "ませんか" | "ましょう" | "ましょうか") {
        return match_masenka_mashou_invite(cleaned, tokens);
    }

    // Unit 8 前に / まえに: time "before doing" only — not place の前に + ある/いる.
    if cleaned == "前に" || cleaned == "まえに" {
        return match_mae_ni_time(cleaned, tokens);
    }
    let allowed_prev_predicate = |prev: &AnalyzedToken| {
        prev.pos == "verb"
            || prev.pos == "i-adj"
            || matches!(
                prev.surface.as_str(),
                "だ" | "です"
                    | "ます"
                    | "でした"
                    | "だった"
                    | "じゃない"
                    | "ではない"
                    | "じゃなかった"
                    | "ではなかった"
                    | "じゃありません"
                    | "ではありません"
            )
            || prev.surface.ends_with("ます")
            || prev.surface.ends_with("ません")
            || prev.surface.ends_with("ました")
    };
    let allowed_prev_da_host = |prev: &AnalyzedToken| {
        matches!(prev.pos.as_str(), "noun" | "na-adj" | "pronoun") || prev.surface == "ん"
    };
    if cleaned == "けど" {
        for (idx, tok) in tokens.iter().enumerate() {
            if matches!(tok.surface.as_str(), "けど" | "けれど" | "けれども")
                && tokens
                    .get(idx.wrapping_sub(1))
                    .filter(|_| idx > 0)
                    .is_some_and(allowed_prev_predicate)
            {
                return Some(tok.surface.clone());
            }
            let prev_is_da_host = tokens
                .get(idx.wrapping_sub(1))
                .filter(|_| idx > 0)
                .is_some_and(allowed_prev_da_host);
            if tok.surface == "だけ"
                && tokens.get(idx + 1).is_some_and(|next| next.surface == "ど")
                && prev_is_da_host
            {
                return Some("だけど".to_string());
            }
            // だけれど / だけれども often tokenize as だけ + れ + ど (+ も).
            if tok.surface == "だけ"
                && tokens.get(idx + 1).is_some_and(|next| next.surface == "れ")
                && tokens.get(idx + 2).is_some_and(|next| next.surface == "ど")
                && prev_is_da_host
            {
                let with_mo = tokens.get(idx + 3).is_some_and(|next| next.surface == "も");
                return Some(
                    if with_mo {
                        "だけれども"
                    } else {
                        "だけれど"
                    }
                    .to_string(),
                );
            }
        }
        return None;
    }
    if cleaned == "が" {
        for (idx, tok) in tokens.iter().enumerate() {
            let clause_boundary = |next: &AnalyzedToken| {
                next.pos == "punctuation" || next.surface == "、" || next.surface == "。"
            };
            if tok.surface == "が"
                && tokens
                    .get(idx.wrapping_sub(1))
                    .filter(|_| idx > 0)
                    .is_some_and(allowed_prev_predicate)
                && tokens.get(idx + 1).is_none_or(clause_boundary)
            {
                return Some("が".to_string());
            }
            // noun/na-adj/pronoun/ん + だ + が (written contrastive だが)
            if tok.surface == "だ"
                && tokens.get(idx + 1).is_some_and(|next| next.surface == "が")
                && tokens
                    .get(idx.wrapping_sub(1))
                    .filter(|_| idx > 0)
                    .is_some_and(allowed_prev_da_host)
                && tokens.get(idx + 2).is_none_or(clause_boundary)
            {
                return Some("だが".to_string());
            }
            if tok.surface == "だが"
                && tokens
                    .get(idx.wrapping_sub(1))
                    .filter(|_| idx > 0)
                    .is_some_and(allowed_prev_da_host)
            {
                return Some("だが".to_string());
            }
        }
        return None;
    }
    if cleaned == "ので" || cleaned == "なので" {
        for (idx, tok) in tokens.iter().enumerate() {
            let bare_hit = tok.surface == cleaned;
            let split_nano_de = cleaned == "なので"
                && tok.surface == "な"
                && tokens
                    .get(idx + 1)
                    .is_some_and(|next| next.surface == "ので");
            let nano_ok = cleaned == "なので" && (bare_hit || split_nano_de);
            let node_ok = cleaned == "ので" && bare_hit;
            let prev_ok = if nano_ok {
                // noun/na-adj/pronoun + なので (な attaches to the noun/na-adj/pronoun, not a predicate)
                idx == 0
                    || tokens.get(idx.wrapping_sub(1)).is_some_and(|prev| {
                        matches!(prev.pos.as_str(), "noun" | "na-adj" | "pronoun")
                    })
            } else if node_ok {
                tokens
                    .get(idx.wrapping_sub(1))
                    .filter(|_| idx > 0)
                    .is_some_and(allowed_prev_predicate)
            } else {
                false
            };
            let after_idx = if split_nano_de { idx + 2 } else { idx + 1 };
            let is_explanatory_tail = tokens
                .get(after_idx)
                .is_some_and(|next| matches!(next.surface.as_str(), "も" | "す" | "した"))
                || (tokens.get(after_idx).is_some_and(|t| t.surface == "し")
                    && tokens.get(after_idx + 1).is_some_and(|t| t.surface == "ょ")
                    && tokens.get(after_idx + 2).is_some_and(|t| t.surface == "う"));
            if prev_ok && !is_explanatory_tail {
                return Some(
                    if split_nano_de {
                        "なので"
                    } else {
                        tok.surface.as_str()
                    }
                    .to_string(),
                );
            }
        }
        return None;
    }
    // Unit 10 negative-indefinite family: 誰も can surface as 誰にも / 誰へも / 誰とも / 誰からも (誰でも is excluded).
    if cleaned == "誰も" {
        for i in 0..tokens.len() {
            if tokens[i].surface != "誰" {
                continue;
            }
            if tokens.get(i + 1).is_some_and(|t| t.surface == "も") {
                return Some("誰も".to_string());
            }
            if tokens
                .get(i + 1)
                .is_some_and(|t| matches!(t.surface.as_str(), "にも" | "へも" | "とも" | "からも"))
            {
                return Some(format!("誰{}", tokens[i + 1].surface));
            }
            if tokens
                .get(i + 1)
                .is_some_and(|t| matches!(t.surface.as_str(), "に" | "へ" | "と" | "から"))
                && tokens.get(i + 2).is_some_and(|t| t.surface == "も")
            {
                return Some(format!("誰{}も", tokens[i + 1].surface));
            }
        }
        for phrase in ["だれにも", "だれとも", "だれからも", "だれへも", "だれも"]
        {
            if kana_phrase_at_boundary(plain_text, phrase) {
                return Some(phrase.to_string());
            }
        }
        return None;
    }
    if cleaned == "誰か" && kana_phrase_at_boundary(plain_text, "だれか") {
        return Some("だれか".to_string());
    }
    if cleaned == "何も" {
        for i in 0..tokens.len() {
            if tokens[i].surface != "何" {
                continue;
            }
            if tokens.get(i + 1).is_some_and(|t| t.surface == "も") {
                let is_nanimo_kamo = tokens.get(i + 2).is_some_and(|t| t.surface == "かも")
                    || (tokens.get(i + 2).is_some_and(|t| t.surface == "か")
                        && tokens.get(i + 3).is_some_and(|t| t.surface == "も"));
                if !is_nanimo_kamo {
                    return Some("何も".to_string());
                }
            }
            if tokens
                .get(i + 1)
                .is_some_and(|t| matches!(t.surface.as_str(), "にも" | "とも" | "からも"))
            {
                return Some(format!("何{}", tokens[i + 1].surface));
            }
            if tokens
                .get(i + 1)
                .is_some_and(|t| matches!(t.surface.as_str(), "に" | "と" | "から"))
                && tokens.get(i + 2).is_some_and(|t| t.surface == "も")
            {
                return Some(format!("何{}も", tokens[i + 1].surface));
            }
        }
        if kana_phrase_at_boundary(plain_text, "なんにも") {
            return Some("なんにも".to_string());
        }
        if kana_nani_phrase_at_boundary(plain_text, "なにも") {
            return Some("なにも".to_string());
        }
        for phrase in ["なににも", "なにとも", "なにからも"] {
            if kana_phrase_at_boundary(plain_text, phrase) {
                return Some(phrase.to_string());
            }
        }
        return None;
    }
    if cleaned == "何か" && kana_nani_phrase_at_boundary(plain_text, "なにか") {
        return Some("なにか".to_string());
    }

    // Unit 15 evidentials & modality (gate keys): more-specific host-anchored readers before generics.
    // 〈sou-da-hearsay〉 reuses Unit 11 hearsay classification but returns the gate key.
    if SOU_DA_HEARSAY_GATE_PATTERNS.contains(&cleaned) {
        return match_sou_da_hearsay_gate(tokens);
    }
    if YOU_DA_PATTERNS.contains(&cleaned) {
        return match_you_da(tokens, plain_text);
    }
    if MITAI_PATTERNS.contains(&cleaned) {
        return match_mitai(tokens, plain_text);
    }
    if RASHII_PATTERNS.contains(&cleaned) {
        return match_rashii(tokens, plain_text);
    }
    if KAMO_SHIRENAI_PATTERNS.contains(&cleaned) {
        return match_kamo_shirenai(tokens, plain_text);
    }
    if HAZU_GA_NAI_PATTERNS.contains(&cleaned) {
        return match_hazu_ga_nai(tokens, plain_text);
    }
    if HAZU_DA_PATTERNS.contains(&cleaned) {
        return match_hazu_da(tokens, plain_text);
    }
    if TTE_PATTERNS.contains(&cleaned) {
        return match_tte(tokens, plain_text);
    }
    if GARU_PATTERNS.contains(&cleaned) {
        return match_garu(tokens, plain_text);
    }

    // Unit 16 part 1 & part 2: host-anchored readers.
    if TE_SHIMAU_PATTERNS.contains(&cleaned) {
        return match_te_shimau(tokens, plain_text);
    }
    if TE_ARU_PATTERNS.contains(&cleaned) {
        return match_te_aru(tokens, plain_text);
    }
    if TOKORO_DA_PATTERNS.contains(&cleaned) {
        return match_tokoro_da(tokens, plain_text);
    }
    if TA_BAKARI_PATTERNS.contains(&cleaned) {
        return match_ta_bakari(tokens, plain_text);
    }
    if TE_KURU_IKU_PATTERNS.contains(&cleaned) {
        return match_te_kuru_iku(tokens, plain_text);
    }
    if MAMA_PATTERNS.contains(&cleaned) {
        return match_mama(tokens, plain_text);
    }
    if NAIDE_WITHOUT_PATTERNS.contains(&cleaned) {
        return match_naide_without(tokens, plain_text);
    }
    if FUKUGOU_DOUSHI_PATTERNS.contains(&cleaned) {
        return match_fukugou_doushi(tokens, plain_text);
    }

    // Unit 19 part 1 cause ために before Unit 17 purpose ために (mutual exclusion by host).
    if TAME_NI_CAUSE_PATTERNS.contains(&cleaned) {
        return match_tame_ni_cause(tokens, plain_text);
    }

    // Unit 17 part 1: host-anchored readers.
    if TAME_NI_PATTERNS.contains(&cleaned) {
        return match_tame_ni(tokens, plain_text);
    }
    if YOU_NI_PURPOSE_PATTERNS.contains(&cleaned) {
        return match_you_ni_purpose(tokens, plain_text);
    }
    if YOU_NI_SURU_PATTERNS.contains(&cleaned) {
        return match_you_ni_suru(tokens, plain_text);
    }

    // Unit 19 part 1: おかげで / せいで (gate keys; before bare substring fallback).
    if OKAGE_DE_PATTERNS.contains(&cleaned) {
        return match_okage_de(tokens, plain_text);
    }
    if SEI_DE_PATTERNS.contains(&cleaned) {
        return match_sei_de(tokens, plain_text);
    }

    // Unit 19 part 2: わけ* longest-first, then からこそ (before bare substring fallback).
    if WAKE_DEWA_NAI_PATTERNS.contains(&cleaned) {
        return match_wake_dewa_nai(tokens, plain_text);
    }
    if WAKE_GA_NAI_PATTERNS.contains(&cleaned) {
        return match_wake_ga_nai(tokens, plain_text);
    }
    if WAKE_DA_PATTERNS.contains(&cleaned) {
        return match_wake_da(tokens, plain_text);
    }
    if KARA_KOSO_PATTERNS.contains(&cleaned) {
        return match_kara_koso(tokens, plain_text);
    }

    // Unit 17 part 2: host-anchored readers.
    if MADE_NI_PATTERNS.contains(&cleaned) {
        return match_made_ni(tokens, plain_text);
    }
    if YASUI_NIKUI_PATTERNS.contains(&cleaned) {
        return match_yasui_nikui(tokens, plain_text);
    }
    if KATA_PATTERNS.contains(&cleaned) {
        return match_kata(tokens, plain_text);
    }
    if NONI_PATTERNS.contains(&cleaned) {
        return match_noni(tokens, plain_text);
    }
    if NO_YOU_NA_PATTERNS.contains(&cleaned) {
        return match_no_you_na(tokens, plain_text);
    }
    if KOTO_GA_ARU_SOMETIMES_PATTERNS.contains(&cleaned) {
        return match_koto_ga_aru_sometimes(tokens, plain_text);
    }

    // Unit 18 part 2: causative-passive / させてください before part 1 voice gates.
    if CAUSATIVE_PASSIVE_PATTERNS.contains(&cleaned) {
        return match_causative_passive(tokens, plain_text);
    }
    if SASETE_KUDASAI_PATTERNS.contains(&cleaned) {
        return match_sasete_kudasai(tokens, plain_text);
    }
    if MEIREIKEI_PATTERNS.contains(&cleaned) {
        return match_meireikei(tokens, plain_text);
    }
    if NASAI_PATTERNS.contains(&cleaned) {
        return match_nasai(tokens, plain_text);
    }

    // Unit 18 part 3: honorific / humble (after part-2 command gates, before part-1 voice).
    if SONKEIGO_PATTERNS.contains(&cleaned) {
        return match_sonkeigo(tokens, plain_text);
    }
    if KENJOUGO_PATTERNS.contains(&cleaned) {
        return match_kenjougo(tokens, plain_text);
    }

    // Unit 18 part 1: host-anchored passive / causative (before potential so gate keys win).
    if PASSIVE_PATTERNS.contains(&cleaned) {
        return match_passive(tokens, plain_text);
    }
    if CAUSATIVE_PATTERNS.contains(&cleaned) {
        return match_causative(tokens, plain_text);
    }

    // Unit 11 そう: one classifier on the token before そう routes each pattern to its slug —
    // appearance (降りそう / 元気そう) vs hearsay (降るそうです), never standalone そう.
    // Keep SOU_HEARSAY_PATTERNS for backward-compat tests that still pass "そうです" etc.
    if SOU_APPEARANCE_PATTERNS.contains(&cleaned) {
        return match_sou(SouClass::Appearance, cleaned, tokens);
    }
    if SOU_HEARSAY_PATTERNS.contains(&cleaned) {
        return match_sou(SouClass::Hearsay, cleaned, tokens);
    }

    // Unit 11 potential: the seed patterns are broad kana tails (られる / れます), so the
    // matcher reads verb-token deinflection labels instead of substring-matching them.
    if POTENTIAL_PATTERNS.contains(&cleaned) {
        return match_potential(tokens);
    }

    // Unit 11 ようになる: verb + ように + なる — not noun simile (先生のようになりたい).
    if pat_norm == "ようになる" {
        return match_you_ni_naru(tokens);
    }

    // Unit 11 し listing: predicate + し — not わたし / くるしい / 少し.
    if cleaned == "し" {
        for (idx, tok) in tokens.iter().enumerate() {
            if tok.surface == "し"
                && idx > 0
                && tokens
                    .get(idx + 1)
                    .is_none_or(|next| !is_shi_adjective_tail(next))
                && (allowed_prev_predicate(&tokens[idx - 1])
                    || is_shattered_i_adj_before(tokens, idx))
            {
                return Some("し".to_string());
            }
        }
        return None;
    }

    // Unit 11 part 2 limits: だけ / しか / 回 / とか — special-cased before generic
    // strategy so だけど / しかし / 回る / なんとか never leak through readings.
    if cleaned == "だけ" {
        return match_dake_limit(tokens);
    }
    if cleaned == "しか" {
        return match_shika_limit(tokens);
    }
    if cleaned == "回" {
        return match_counter_kai(tokens);
    }
    if cleaned == "一回も" {
        return match_ichi_kai_mo(tokens);
    }
    if cleaned == "何回も" {
        return match_nan_kai_mo(tokens);
    }
    if cleaned == "時間も" {
        return match_jikan_mo(tokens);
    }
    if cleaned == "一人も" {
        return match_hitori_mo(tokens);
    }
    if cleaned == "とか" {
        return match_toka_listing(tokens);
    }

    // Unit 12 giving / receiving / favors: plain あげる/くれる/もらう vs V-て favors.
    // Favor patterns win; plain giving tags only when NOT after a verb て/で-form.
    // Part 2: てほしい / request ladder / てよかった — special-cased before generics
    // so false friends (がほしい, てもよかった, bare くれない。) never leak.
    if TE_HOSHII_PATTERNS.contains(&cleaned) || TE_HOSHII_PATTERNS.contains(&pat_norm.as_str()) {
        return match_te_hoshii(cleaned, tokens);
    }
    if ITADAKE_MASENKA_PATTERNS.contains(&cleaned)
        || ITADAKE_MASENKA_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_itadakemasenka(cleaned, tokens);
    }
    if TE_YOKATTA_PATTERNS.contains(&cleaned) || TE_YOKATTA_PATTERNS.contains(&pat_norm.as_str()) {
        return match_te_yokatta(cleaned, tokens);
    }
    if TE_AGERU_MORAU_PATTERNS.contains(&cleaned)
        || TE_AGERU_MORAU_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_te_ageru_morau(cleaned, plain_text, tokens);
    }
    if TE_KURERU_PATTERNS.contains(&cleaned) || TE_KURERU_PATTERNS.contains(&pat_norm.as_str()) {
        return match_te_kureru(cleaned, tokens);
    }
    if is_plain_giving_pattern(cleaned) || is_plain_giving_pattern(&pat_norm) {
        return match_ageru_kureru_morau(cleaned, tokens);
    }
    // Thing-want がほしい — reject when immediately after a verb て/で wish (てほしい).
    if HOSHII_THING_PATTERNS.contains(&cleaned)
        || HOSHII_THING_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_hoshii_thing(cleaned, tokens);
    }

    // Unit 13: volitional / (よ)うと思う / 予定 / ておく / ことにする|なる / かどうか
    // — before generic substring / reading matches.
    if VOLITIONAL_PATTERNS.contains(&cleaned) || VOLITIONAL_PATTERNS.contains(&pat_norm.as_str()) {
        return match_volitional_plain(cleaned, tokens);
    }
    if YOU_TO_OMOU_PATTERNS.contains(&cleaned) || YOU_TO_OMOU_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_you_to_omou(cleaned, tokens);
    }
    if YOTEI_PATTERNS.contains(&cleaned) || YOTEI_PATTERNS.contains(&pat_norm.as_str()) {
        return match_yotei(cleaned, tokens);
    }
    if TE_OKU_PATTERNS.contains(&cleaned) || TE_OKU_PATTERNS.contains(&pat_norm.as_str()) {
        return match_te_oku(cleaned, tokens);
    }
    if KOTO_NI_SURU_PATTERNS.contains(&cleaned)
        || KOTO_NI_SURU_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_koto_ni_suru(cleaned, tokens);
    }
    if KOTO_NI_NARU_PATTERNS.contains(&cleaned)
        || KOTO_NI_NARU_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_koto_ni_naru(cleaned, tokens);
    }
    if KADOUKA_PATTERNS.contains(&cleaned) || KADOUKA_PATTERNS.contains(&pat_norm.as_str()) {
        return match_kadouka(cleaned, tokens);
    }

    // Unit 14 part 2 (more-specific) before core conditionals: ばいい / たらどう /
    // ばよかった / といい / ても(even-if) / 場合は.
    if BA_II_PATTERNS.contains(&cleaned) || BA_II_PATTERNS.contains(&pat_norm.as_str()) {
        return match_ba_ii(cleaned, tokens, plain_text);
    }
    if TARA_DOU_PATTERNS.contains(&cleaned) || TARA_DOU_PATTERNS.contains(&pat_norm.as_str()) {
        return match_tara_dou(cleaned, tokens, plain_text);
    }
    if BA_YOKATTA_PATTERNS.contains(&cleaned) || BA_YOKATTA_PATTERNS.contains(&pat_norm.as_str()) {
        return match_ba_yokatta(cleaned, tokens, plain_text);
    }
    if TO_II_PATTERNS.contains(&cleaned) || TO_II_PATTERNS.contains(&pat_norm.as_str()) {
        return match_to_ii(cleaned, tokens, plain_text);
    }
    if TE_MO_EVEN_IF_PATTERNS.contains(&cleaned)
        || TE_MO_EVEN_IF_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_te_mo_even_if(cleaned, tokens, plain_text);
    }
    if BAAI_WA_PATTERNS.contains(&cleaned) || BAAI_WA_PATTERNS.contains(&pat_norm.as_str()) {
        return match_baai_wa(cleaned, tokens, plain_text);
    }

    // Unit 14 conditionals: host-anchored — never bare と/ば/たら/なら substring.
    if TO_CONDITIONAL_PATTERNS.contains(&cleaned)
        || TO_CONDITIONAL_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_to_conditional(cleaned, tokens, plain_text);
    }
    if TARA_CONDITIONAL_PATTERNS.contains(&cleaned)
        || TARA_CONDITIONAL_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_tara_conditional(cleaned, tokens, plain_text);
    }
    if BA_CONDITIONAL_PATTERNS.contains(&cleaned)
        || BA_CONDITIONAL_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_ba_conditional(cleaned, tokens, plain_text);
    }
    if NARA_CONDITIONAL_PATTERNS.contains(&cleaned)
        || NARA_CONDITIONAL_PATTERNS.contains(&pat_norm.as_str())
    {
        return match_nara_conditional(cleaned, tokens, plain_text);
    }

    // Unit 9 すぎる: excess auxiliary (verb/adj + すぎ) — not clock すぎ (三時すぎ) and
    // not bare motion 過ぎる ("pass by") without a host stem.
    if matches!(
        cleaned,
        "すぎる" | "すぎます" | "すぎた" | "すぎて" | "過ぎる" | "過ぎます" | "過ぎた" | "過ぎて"
    ) {
        return match_sugiru_excess(cleaned, tokens);
    }

    // Unit 9 ほうがいい: advice after verb た/ない — not comparative こっちのほう / 安いほう.
    if matches!(
        cleaned,
        "ほうがいい" | "方がいい" | "ほうがいいです" | "方がいいです"
    ) {
        return match_hou_ga_ii_advice(cleaned, tokens);
    }

    // Patterns that must NOT match via reading alone (うん≠運, しない≠市内, なんです≠何です).
    // とき: clock 時 also reads とき in this analyzer — use the explicit clause-とき branch.
    let no_reading_match = matches!(
        cleaned,
        "うん" | "ううん" | "しない" | "なんです" | "のです" | "んだよ" | "とき"
    );
    // 〜だった normalizes to 〜だ and would tag です/だ/でした — require surface/lemma/reading.
    // Bare とき: do not normalize-match kanji 時 (clocks); use explicit clause-とき branch.
    let surface_only_norm = cleaned == "だった" || cleaned.ends_with("だった") || cleaned == "とき";

    // Strategy 1: Single-token exact surface, lemma, reading (len >= 2), or verb inflectional suffix
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.pos == "punctuation" {
            continue;
        }
        if tok.surface == cleaned || (tok.lemma == cleaned && !tok.surface.contains("ありません"))
        {
            return Some(tok.surface.clone());
        }
        if !no_reading_match && pat_chars >= 2 && !tok.reading.is_empty() && tok.reading == cleaned
        {
            return Some(tok.surface.clone());
        }
        if surface_only_norm {
            // だった: only exact surface (handled above); skip normalize==だ path.
            // とき: accept kana とき (above) or clause 時 (reading とき/トキ, not counter).
            if cleaned == "とき"
                && is_clause_toki_token(tok, tokens.get(idx.wrapping_sub(1)).filter(|_| idx > 0))
            {
                return Some(tok.surface.clone());
            }
        } else if pat_chars >= 2
            && !tok.surface.contains("ありません")
            && normalize_grammar_form(&tok.surface) == pat_norm
        {
            return Some(tok.surface.clone());
        }

        // Inflected verb suffix matching (e.g. 行きたい -> たい, 食べたくなかった -> たい)
        if tok.pos == "verb"
            && tok.surface != tok.lemma
            && let Some(suffix) = extract_verb_inflection_suffix(&tok.surface, &tok.lemma)
            && !suffix.is_empty()
            && (suffix == cleaned
                || normalize_grammar_form(suffix) == pat_norm
                || (cleaned == "たい" && is_desiderative_suffix(suffix)))
        {
            return Some(suffix.to_string());
        }

        // い-adj くて / しくて linking (安くて, 新しくて) — skip negative-te なくて auxiliaries
        if (cleaned == "くて" || cleaned == "しくて")
            && tok.pos == "i-adj"
            && tok.surface.ends_with(cleaned)
            && !tok.surface.ends_with("なくて")
        {
            return Some(cleaned.to_string());
        }

        // Verb て/で clause linking before 、 (起きて、 / 飲んで、). Requires the comma so
        // てください / てから are not tagged. Bare して without 、 would false-match those.
        if (cleaned == "て、" || cleaned == "で、") && tok.pos == "verb" {
            let te_ok = cleaned == "て、" && tok.surface.ends_with('て');
            let de_ok = cleaned == "で、"
                && tok.surface.ends_with('で')
                && !tok.surface.ends_with("ないで");
            if (te_ok || de_ok)
                && tokens
                    .get(idx + 1)
                    .is_some_and(|n| n.pos == "punctuation" && n.surface == "、")
            {
                return Some(cleaned.to_string());
            }
        }
    }

    // `て、` / `で、` are fully handled above (verb-only + trailing 、). Do not fall
    // through to Strategy 2: cleaned_core "で"/"て" would false-match particle で/て + 、
    // (駅で、 / 静かで、 / あとで、).
    if cleaned == "て、" || cleaned == "で、" {
        return None;
    }

    // Strategy 2: Contiguous multi-token spans (1..=6 tokens)
    let max_span = 6usize;
    let pattern_wants_comma = cleaned.ends_with('、');
    let cleaned_core = cleaned.strip_suffix('、').unwrap_or(cleaned);
    let pat_norm_core = normalize_grammar_form(cleaned_core);
    for i in 0..tokens.len() {
        if tokens[i].pos == "punctuation" {
            continue;
        }

        let mut span_surface = String::new();
        let mut span_reading = String::new();

        for j in i..(i + max_span).min(tokens.len()) {
            let t = &tokens[j];
            if t.pos == "punctuation" {
                break;
            }
            let prefix_surface_len = span_surface.len();
            span_surface.push_str(&t.surface);
            if t.reading.is_empty() {
                span_reading.push_str(&t.surface);
            } else {
                span_reading.push_str(&t.reading);
            }

            // Lemma-tail form: surface of tokens[i..j] + lemma of tokens[j]
            let mut span_lemma_tail = String::with_capacity(prefix_surface_len + t.lemma.len());
            span_lemma_tail.push_str(&span_surface[..prefix_surface_len]);
            span_lemma_tail.push_str(&t.lemma);

            let span_norm = normalize_grammar_form(&span_surface);
            let lemma_tail_norm = normalize_grammar_form(&span_lemma_tail);
            let reading_ok = cleaned_core.chars().count() >= 2
                && span_reading == cleaned_core
                && !matches!(
                    cleaned_core,
                    "うん"
                        | "ううん"
                        | "しない"
                        | "なんです"
                        | "のです"
                        | "んだよ"
                        | "だった"
                        | "とき"
                );

            // Direct span equality (Option A: patterns ending in 、 may consume one trailing 、)
            // Skip normalize/lemma for 〜だった and for polite ありません (〜くありません /
            // じゃありません must not tag plain くない / じゃない). Dedicated longer rows
            // (わけではありません→わけではない, …) still match via explicit allow.
            let arimasen = span_surface.contains("ありません");
            let arimasen_explicit =
                arimasen && arimasen_explicit_plain_match(&span_surface, &pat_norm_core);
            let skip_norm = cleaned_core.ends_with("だった") || (arimasen && !arimasen_explicit);
            let core_hit = span_surface == cleaned_core
                || (span_lemma_tail == cleaned_core && !arimasen)
                || (!skip_norm && (span_norm == pat_norm_core || lemma_tail_norm == pat_norm_core))
                || (arimasen_explicit && span_norm == pat_norm_core)
                || reading_ok;
            if core_hit {
                // ない + で/て + ください (particle-split) is "please don't", not てください
                let naide_kudasai = (cleaned_core == "でください" || cleaned_core == "てください")
                    && (span_surface == "でください" || span_surface == "てください")
                    && i > 0
                    && tokens[i - 1].surface.ends_with("ない");
                // Interrogative なんですか ("what is …?") vs explanatory N/な-adj + なんです(か).
                // Tokenization often splits なん as な+ん; pattern "んです" can match [ん,です]
                // after that な — guard all of んです / なんです / んですか together.
                let nandesu_family = matches!(
                    cleaned_core,
                    "んです" | "なんです" | "んですか" | "なんですか"
                ) || matches!(
                    pat_norm_core.as_str(),
                    "んです" | "なんです" | "んですか" | "なんですか"
                );
                let nani_desu = nandesu_family && {
                    let starts_nan = matches!(tokens[i].surface.as_str(), "何" | "なん")
                        || tokens[i].surface.starts_with("何")
                        || tokens[i].surface.starts_with("なん")
                        || (tokens[i].surface == "な"
                            && tokens.get(i + 1).is_some_and(|t| t.surface == "ん"));
                    let before_is_nan = i > 0
                        && (matches!(tokens[i - 1].surface.as_str(), "何" | "なん")
                            || (tokens[i - 1].surface == "な" && tokens[i].surface == "ん"));
                    let na_idx = if starts_nan {
                        Some(i)
                    } else if before_is_nan {
                        Some(i - 1)
                    } else {
                        None
                    };
                    na_idx.is_some_and(|idx| is_interrogative_nan_desu_tokens(tokens, idx))
                };
                // Possessive の+です after a noun/pronoun (私のです) often tokenizes as ので+す.
                // Explanatory のです/んです follows a plain predicate (verb / い-adj / …な).
                // Guard both patterns: normalize maps のです → んです, so pattern んです
                // would otherwise tag possessive 私のです.
                let possessive_no_desu = matches!(cleaned_core, "のです" | "んです")
                    && i > 0
                    && matches!(tokens[i - 1].pos.as_str(), "noun" | "pronoun" | "suffix")
                    && matches!(
                        tokens[i].surface.as_str(),
                        "の" | "ので" | "のです" | "んです"
                    );
                // "ますよう(に)" must not tag sentence-final ますよ
                let masu_you_false_hit = cleaned_core == "ますよ"
                    && tokens
                        .get(j + 1)
                        .is_some_and(|next| next.surface.starts_with('う'));
                if !naide_kudasai && !nani_desu && !possessive_no_desu && !masu_you_false_hit {
                    if pattern_wants_comma {
                        if let Some(next) = tokens.get(j + 1)
                            && next.pos == "punctuation"
                            && next.surface == "、"
                        {
                            return Some(format!("{span_surface}、"));
                        }
                    } else {
                        return Some(span_surface);
                    }
                }
            }

            // First-token verb inflectional suffix + rest of span
            // Examples:
            //   [食べて, いる]           -> "て" + "いる" = "ている"
            //   [食べて, いました]        -> "て" + lemma("いる") = "ている"
            //   [飲んで, いる]           -> "で" + "いる" matches "ている"
            //   [行かなければ, なりません] -> "なければ" + norm("ならない") = "なければならない"
            //   [登った, こと, が, あります] -> "た" + "ことがある" = "たことがある"
            if j > i
                && tokens[i].pos == "verb"
                && let Some(first_suffix) =
                    extract_verb_inflection_suffix(&tokens[i].surface, &tokens[i].lemma)
            {
                // ないでください is "please don't" — do not tag as て/でください
                if (cleaned == "でください" || cleaned == "てください")
                    && first_suffix.ends_with("ないで")
                {
                    continue;
                }
                // Godan past 〜んだ + よ (遊んだよ) is not explanatory んだよ
                if cleaned == "んだよ" && (first_suffix == "んだ" || first_suffix.ends_with("んだ"))
                {
                    continue;
                }
                // "ますよう(に)" must not tag sentence-final ますよ
                if cleaned_core == "ますよ"
                    && tokens
                        .get(j + 1)
                        .is_some_and(|next| next.surface.starts_with('う'))
                {
                    continue;
                }

                let rest_surface = &span_surface[tokens[i].surface.len()..];
                let rest_lemma_tail = &span_lemma_tail[tokens[i].surface.len()..];

                let joined_surface = format!("{first_suffix}{rest_surface}");
                let joined_lemma = format!("{first_suffix}{rest_lemma_tail}");

                if matches_grammar_tail(&joined_surface, &joined_lemma, cleaned, &pat_norm) {
                    return Some(joined_surface);
                }

                // Also test canonical trailing te/de/ta/da/nakereba/masu boundaries on the first token
                for &boundary in &[
                    "なければ",
                    "ます",
                    "て",
                    "で",
                    "た",
                    "だ",
                    "たい",
                    "たく",
                    "たかっ",
                ] {
                    if first_suffix.ends_with(boundary) {
                        if (cleaned == "でください" || cleaned == "てください")
                            && boundary == "で"
                            && first_suffix.ends_with("ないで")
                        {
                            continue;
                        }
                        let b_surface = format!("{boundary}{rest_surface}");
                        let b_lemma = format!("{boundary}{rest_lemma_tail}");
                        if matches_grammar_tail(&b_surface, &b_lemma, cleaned, &pat_norm) {
                            return Some(b_surface);
                        }
                    }
                }
            }

            // Unit 8 とき: dictionary-form verb / い-adj + とき|時 → るとき / いとき.
            // surface==lemma so extract_verb_inflection_suffix is None (行くとき, 眠いとき).
            if j == i + 1
                && cleaned_core.ends_with("とき")
                && cleaned_core.chars().count() == 3
                && (tokens[j].surface == "とき" || tokens[j].surface == "時")
                && matches!(tokens[i].pos.as_str(), "verb" | "i-adj")
                && tokens[i].surface == tokens[i].lemma
                && let Some(last) = tokens[i].surface.chars().last()
            {
                let joined = format!("{last}とき");
                if joined == cleaned_core || normalize_grammar_form(&joined) == pat_norm_core {
                    return Some(joined);
                }
            }
        }
    }

    // Strategy 3: Safe plain-text substring fallback ONLY for long/unambiguous patterns
    // (>= 4 chars, or >= 3 chars containing kanji) so short patterns never false-match.
    let has_kanji = cleaned.chars().any(is_kanji);
    if (pat_chars >= 4 || (pat_chars >= 3 && has_kanji)) && plain_text.contains(cleaned) {
        // Avoid tagging ないでください as で/てください via bare substring.
        if (cleaned == "でください" || cleaned == "てください")
            && plain_text.contains(&format!("ない{cleaned}"))
            && !plain_text
                .match_indices(cleaned)
                .any(|(idx, _)| !plain_text[..idx].ends_with("ない"))
        {
            return None;
        }
        // Interrogative なんですか must not tag explanatory んですか / なんです via substring.
        // Explanatory 試験なんですか (noun before な) is allowed; これはなんですか is not.
        if cleaned == "んですか"
            && !plain_text.match_indices(cleaned).any(|(idx, _)| {
                let before = &plain_text[..idx];
                if let Some(before_na) = before.strip_suffix('な') {
                    !is_interrogative_nandesu_before(before_na)
                } else {
                    true
                }
            })
        {
            return None;
        }
        if cleaned == "なんです"
            && !plain_text.match_indices("なんです").any(|(idx, _)| {
                let before = &plain_text[..idx];
                !is_interrogative_nandesu_before(before)
            })
        {
            return None;
        }
        return Some(cleaned.to_string());
    }

    None
}

/// Interrogative 「なんですか」 when `な` is sentence-initial or follows a particle /
/// pronoun / 何 — not explanatory N/な-adj + なんです(か) (試験なんです).
fn is_interrogative_nan_desu_tokens(tokens: &[AnalyzedToken], na_idx: usize) -> bool {
    if na_idx == 0 {
        return true;
    }
    let prev = &tokens[na_idx - 1];
    if matches!(prev.surface.as_str(), "何" | "なん") {
        return true;
    }
    matches!(prev.pos.as_str(), "particle" | "pronoun")
}

/// Plain-text heuristic for Strategy 3: particle/demonstrative/何 before なん…
fn is_interrogative_nandesu_before(before: &str) -> bool {
    if before.is_empty() {
        return true;
    }
    const TAILS: &[&str] = &[
        "は", "が", "も", "を", "に", "で", "と", "へ", "から", "より", "まで", "の", "や", "これ",
        "それ", "あれ", "どれ", "何", "なん",
    ];
    TAILS.iter().any(|t| before.ends_with(t))
}

/// Polite ありません forms with dedicated plain mappings (not the generic
/// ありません→ない rewrite that would tag 高くありません as 高くない).
fn arimasen_explicit_plain_match(surface: &str, pat_norm: &str) -> bool {
    const PAIRS: &[(&str, &str)] = &[
        ("わけではありません", "わけではない"),
        ("訳ではありません", "わけではない"),
        ("に違いありません", "に違いない"),
        ("にちがいありません", "に違いない"),
        ("たことがありません", "たことがある"),
    ];
    PAIRS
        .iter()
        .any(|(polite, plain)| surface.contains(polite) && pat_norm == *plain)
}

fn matches_grammar_tail(
    joined_surface: &str,
    joined_lemma: &str,
    cleaned_pattern: &str,
    pat_norm: &str,
) -> bool {
    if joined_surface == cleaned_pattern || joined_lemma == cleaned_pattern {
        return true;
    }
    let arimasen = joined_surface.contains("ありません");
    if arimasen && !arimasen_explicit_plain_match(joined_surface, pat_norm) {
        // Polite 〜ありません must not normalize-match plain 〜ない.
        return false;
    }
    let norm_surf = normalize_grammar_form(joined_surface);
    let norm_lemma = normalize_grammar_form(joined_lemma);
    if norm_surf == pat_norm || norm_lemma == pat_norm {
        return true;
    }
    // Voiced て/で and た/だ equivalence (e.g., 飲んでいる matches ている, 読んだことがある matches たことがある)
    if let Some(rest) = cleaned_pattern.strip_prefix('て') {
        let voiced = format!("で{rest}");
        let voiced_norm = normalize_grammar_form(&voiced);
        if joined_surface == voiced
            || joined_lemma == voiced
            || norm_surf == voiced_norm
            || norm_lemma == voiced_norm
        {
            return true;
        }
    }
    if let Some(rest) = cleaned_pattern.strip_prefix('た') {
        let voiced = format!("だ{rest}");
        let voiced_norm = normalize_grammar_form(&voiced);
        if joined_surface == voiced
            || joined_lemma == voiced
            || norm_surf == voiced_norm
            || norm_lemma == voiced_norm
        {
            return true;
        }
    }
    false
}

/// Normalize polite/tense/kanji variations of grammar expressions to a canonical plain form.
pub(crate) fn normalize_grammar_form(s: &str) -> String {
    // Check longest suffixes first
    const REPLACEMENTS: &[(&str, &str)] = &[
        ("なければなりませんでした", "なければならない"),
        ("なければなりません", "なければならない"),
        ("なければならなかった", "なければならない"),
        ("なくてはなりません", "なければならない"),
        ("なくてはいけません", "なければならない"),
        ("なくてはいけない", "なければならない"),
        ("わけにはいきません", "わけにはいかない"),
        ("訳にはいきません", "わけにはいかない"),
        ("訳にはいかない", "わけにはいかない"),
        ("わけではありません", "わけではない"),
        ("訳ではありません", "わけではない"),
        ("訳ではない", "わけではない"),
        ("わけじゃない", "わけではない"),
        ("にも関わらず", "にもかかわらず"),
        ("に違いありません", "に違いない"),
        ("にちがいありません", "に違いない"),
        ("にちがいない", "に違いない"),
        ("ざるを得ません", "ざるを得ない"),
        ("ざるをえません", "ざるを得ない"),
        ("ざるをえない", "ざるを得ない"),
        ("に堪えません", "に堪えない"),
        ("にたえません", "に堪えない"),
        ("にたえない", "に堪えない"),
        ("にたえる", "に堪える"),
        ("お陰で", "おかげで"),
        ("お蔭で", "おかげで"),
        ("お蔭様で", "おかげさまで"),
        ("代わりに", "かわりに"),
        ("内に", "うちに"),
        ("方がいいです", "ほうがいい"),
        ("ほうがいいです", "ほうがいい"),
        ("方がいい", "ほうがいい"),
        ("ようになりました", "ようになる"),
        ("ようになった", "ようになる"),
        ("ようになります", "ようになる"),
        ("ようにしています", "ようにする"),
        ("ようにしている", "ようにする"),
        ("ようにしました", "ようにする"),
        ("ようにします", "ようにする"),
        ("ことにしました", "ことにする"),
        ("ことにした", "ことにする"),
        ("ことにしています", "ことにする"),
        ("ことにしている", "ことにする"),
        ("ことにします", "ことにする"),
        ("てしまいました", "てしまう"),
        ("てしまった", "てしまう"),
        ("てしまいます", "てしまう"),
        ("でしまいました", "でしまう"),
        ("でしまった", "でしまう"),
        // Quoting と言う: keep 言います / 言いました distinct (else both → と言いる
        // via the generic います/いました → いる rows below).
        ("と言っていました", "と言っていた"),
        ("と言っていません", "と言っていない"),
        ("と言いませんでした", "と言わなかった"),
        ("と言いました", "と言った"),
        ("と言いません", "と言わない"),
        ("と言います", "と言う"),
        ("言っていました", "言っていた"),
        ("言っていません", "言っていない"),
        ("言いませんでした", "言わなかった"),
        ("言いました", "言った"),
        ("言いません", "言わない"),
        ("言います", "言う"),
        ("ていませんでした", "ている"),
        ("ていました", "ている"),
        ("ていません", "ている"),
        ("ています", "ている"),
        ("ていた", "ている"),
        ("ていない", "ている"),
        ("でいませんでした", "でいる"),
        ("でいました", "でいる"),
        ("でいません", "でいる"),
        ("でいます", "でいる"),
        ("でいない", "でいる"),
        ("でいた", "でいる"),
        ("ておきました", "ておく"),
        ("ておきます", "ておく"),
        ("ておいた", "ておく"),
        ("てみました", "てみる"),
        ("てみます", "てみる"),
        ("てみた", "てみる"),
        ("たことがあります", "たことがある"),
        ("たことがありません", "たことがある"),
        ("たことがない", "たことがある"),
        ("てもいいです", "てもいい"),
        ("てもいいですか", "てもいい"),
        ("てもよろしいです", "てもいい"),
        ("てもよろしいですか", "てもいい"),
        ("なくてもかまいません", "なくてもかまわない"),
        ("なくても構いません", "なくてもかまわない"),
        ("なくても構わない", "なくてもかまわない"),
        ("てもかまいません", "てもかまわない"),
        ("ても構いません", "てもかまわない"),
        ("ても構わない", "てもかまわない"),
        ("でもかまいません", "でもかまわない"),
        ("でも構いません", "でもかまわない"),
        ("でも構わない", "でもかまわない"),
        ("と思いました", "と思う"),
        ("と思いません", "と思う"),
        ("と思います", "と思う"),
        ("とおもいました", "とおもう"),
        ("とおもいません", "とおもう"),
        ("とおもいます", "とおもう"),
        ("でもいいです", "でもいい"),
        ("でもいいですか", "でもいい"),
        ("てはいけませんでした", "てはいけない"),
        ("ではいけませんでした", "ではいけない"),
        ("てはいけません", "てはいけない"),
        ("ではいけません", "ではいけない"),
        ("つもりでした", "つもりだ"),
        ("つもりだった", "つもりだ"),
        ("つもりです", "つもりだ"),
        ("はずでした", "はずだ"),
        ("はずだった", "はずだ"),
        ("はずです", "はずだ"),
        ("一方です", "一方だ"),
        ("いっぽうです", "一方だ"),
        ("いっぽうだ", "一方だ"),
        ("おかげです", "おかげで"),
        ("おかげだ", "おかげで"),
        ("せいです", "せいで"),
        ("せいだ", "せいで"),
        ("なりませんでした", "ならない"),
        ("なりません", "ならない"),
        ("ならなかった", "ならない"),
        ("ありませんでした", "ない"),
        ("ありません", "ない"),
        ("いきません", "いかない"),
        ("いませんでした", "いる"),
        ("いません", "いる"),
        ("いました", "いる"),
        ("います", "いる"),
        ("なりました", "なる"),
        ("なります", "なる"),
        ("なった", "なる"),
        ("しまいました", "しまう"),
        ("しまいます", "しまう"),
        ("しまった", "しまう"),
        ("おきました", "おく"),
        ("おきます", "おく"),
        ("おいた", "おく"),
        ("みました", "みる"),
        ("みます", "みる"),
        ("みた", "みる"),
        ("しました", "する"),
        ("します", "する"),
        ("した", "する"),
        ("たくなかった", "たい"),
        ("たくない", "たい"),
        ("たかった", "たい"),
        ("たいです", "たい"),
        // Explanatory んです / のです must NOT collapse via bare です→だ
        // (that would make pattern んです match verb past 飲んだ via んだ).
        ("なんです", "なんです"),
        ("なのです", "なんです"),
        ("んです", "んです"),
        ("のです", "んです"),
        ("なんだよ", "なんだよ"),
        ("んだよ", "んだよ"),
        ("でした", "だ"),
        ("だった", "だ"),
        ("です", "だ"),
        // Clause とき written with kanji 時 (行った時 → たとき). Bare 時 alone is
        // handled below so empty-prefix replacement does not fire (clocks stay 時).
        ("時", "とき"),
    ];

    for &(from, to) in REPLACEMENTS {
        if let Some(prefix) = s.strip_suffix(from) {
            // した/します/しました → する must not fire inside ました/でした or godan -す stems (話した ≠ 話する).
            if matches!(from, "した" | "します" | "しました")
                && ((from == "した" && (prefix.ends_with('ま') || prefix.ends_with('で')))
                    || ends_with_godan_su_stem(prefix))
            {
                continue;
            }
            // います/いました/いません/いませんでした → いる must not corrupt godan -う verbs (買います, 違います, かまいません).
            if matches!(from, "いませんでした" | "いません" | "いました" | "います")
                && should_skip_iru_replacement(prefix)
            {
                continue;
            }
            // Do not rewrite the whole string 時 → とき (ni-time clocks / bare 時).
            // Spans ≥2 chars (行った時 → たとき, 子供の時 → のとき) still normalize.
            if from == "時" && prefix.is_empty() {
                continue;
            }
            return format!("{prefix}{to}");
        }
    }
    s.to_string()
}

fn ends_with_godan_su_stem(prefix: &str) -> bool {
    if prefix.is_empty() {
        return false;
    }
    let chars: Vec<char> = prefix.chars().collect();
    for start in 0..chars.len() {
        let sub: String = chars[start..].iter().collect();
        if lexicon_has_kind(&sub, WordKind::SuruNoun) {
            return false;
        }
        if is_godan_verb_dict(&format!("{sub}す")) {
            return true;
        }
    }
    false
}

fn should_skip_iru_replacement(prefix: &str) -> bool {
    if prefix.is_empty() || prefix.ends_with('て') || prefix.ends_with('で') {
        return false;
    }
    // Common godan -う verb stems not necessarily present in EMBEDDED_LEXICON.
    const EXTRA_GODAN_U_STEMS: &[&str] = &[
        "かま",
        "構",
        "会",
        "あ",
        "歌",
        "うた",
        "迷",
        "まよ",
        "拾",
        "ひろ",
        "吸",
        "す",
        "合",
        "向",
        "むか",
        "戦",
        "たたか",
        "願",
        "ねが",
        "疑",
        "うたが",
        "似合",
        "にあ",
        "付き合",
        "つきあ",
        "間に合",
        "まにあ",
        "誘",
        "さそ",
        "奪",
        "うば",
        "祝",
        "いわ",
        "酔",
        "よ",
        "狙",
        "ねら",
        "揃",
        "そろ",
        "救",
        "すく",
        "補",
        "おぎな",
        "養",
        "やしな",
        "従",
        "したが",
        "伴",
        "ともな",
    ];
    let chars: Vec<char> = prefix.chars().collect();
    for start in 0..chars.len() {
        let sub: String = chars[start..].iter().collect();
        let is_single_kana =
            chars.len() - start == 1 && ('\u{3041}'..='\u{3096}').contains(&chars[start]);
        // Single-char kana stems (か/あ/い/す/よ) only represent a godan -う verb
        // when standing alone or right after a particle boundary (本をかいます),
        // never when split off a multi-char particle/noun/adverb (しか, だれか, まだ).
        if is_single_kana {
            let at_boundary = start == 0
                || matches!(
                    chars[start - 1],
                    'を' | 'に' | 'が' | 'は' | 'も' | 'と' | 'で'
                );
            if at_boundary
                && (is_godan_verb_dict(&format!("{sub}う"))
                    || EXTRA_GODAN_U_STEMS.contains(&sub.as_str()))
            {
                return true;
            }
            return false;
        }
        if is_non_i_adj_word(&sub) {
            return false;
        }
        if is_godan_verb_dict(&format!("{sub}う")) || EXTRA_GODAN_U_STEMS.contains(&sub.as_str()) {
            return true;
        }
    }
    false
}

fn is_desiderative_suffix(suffix: &str) -> bool {
    matches!(
        suffix,
        "たい" | "たくない" | "たかった" | "たくなかった" | "たく" | "たいです"
    ) || suffix.ends_with("たい")
        || suffix.ends_with("たくない")
        || suffix.ends_with("たかった")
        || suffix.ends_with("たくなかった")
}

/// Clause とき written as kana or kanji 時 (not clock-counter 時).
///
/// This analyzer's lexicon reads standalone 時 as とき (never じ) and tags it
/// `noun` (never `suffix`), so number/何 + 時 is treated as a counter context.
fn is_clause_toki_token(tok: &AnalyzedToken, prev: Option<&AnalyzedToken>) -> bool {
    if tok.surface == "とき" {
        return true;
    }
    if tok.surface != "時" {
        return false;
    }
    // Counter suffix (MeCab-style) or clock reading じ — reject when present.
    if tok.pos == "suffix" {
        return false;
    }
    let reading_toki = tok.reading == "とき" || tok.reading == "トキ";
    let reading_ji = tok.reading == "じ" || tok.reading == "ジ";
    if reading_ji || !reading_toki {
        return false;
    }
    // Clock o'clock: 七時 / 一時 / 何時 — prev number or 何.
    if let Some(p) = prev
        && (p.pos == "number" || p.surface == "何")
    {
        return false;
    }
    true
}

/// Unit 9 excess すぎる / すぎます / すぎた / すぎて.
/// Matches verb/adj host + すぎ… (食べすぎました / 高すぎます / よすぎる).
/// Rejects clock すぎ after 時 (三時すぎ / 3時すぎ), time-noun すぎに, and bare motion 過ぎる.
fn match_sugiru_excess(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let kana_form = match cleaned {
        "すぎる" | "過ぎる" => "すぎる",
        "すぎます" | "過ぎます" => "すぎます",
        "すぎた" | "過ぎた" => "すぎた",
        "すぎて" | "過ぎて" => "すぎて",
        _ => return None,
    };

    for (i, tok) in tokens.iter().enumerate() {
        if tok.pos == "punctuation"
            || is_clock_sugi_token(tokens, i)
            || is_time_noun_sugi_use(tokens, i)
        {
            continue;
        }

        let surface = tok.surface.as_str();
        let lemma = tok.lemma.as_str();
        let is_sugiru_lemma = lemma == "すぎる" || lemma == "過ぎる";

        // Compound host+すぎ in one token: 食べすぎる / 高すぎます / 飲みすぎて
        if compound_sugiru_matches(surface, kana_form, is_sugiru_lemma) {
            return Some(tok.surface.clone());
        }

        // Split: [食べ, すぎました] / [高, すぎます] / [食, べ, 過ぎました] — require a host stem.
        // Reject 通り + 過ぎ… (通り過ぎました) and motion 過ぎる after て/で-form clauses.
        if split_sugiru_token_matches(surface, kana_form, is_sugiru_lemma)
            && let Some(host_span) = sugiru_host_span(tokens, i)
        {
            return Some(format!("{host_span}{surface}"));
        }
    }
    None
}

/// Advice ほうがいい / 方がいい(です): require the token before ほう/方 to be a verb in た/ない form.
fn match_hou_ga_ii_advice(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let pat_norm = normalize_grammar_form(cleaned);
    for i in 0..tokens.len() {
        let hou = &tokens[i];
        if hou.surface != "ほう" && hou.surface != "方" {
            continue;
        }
        if i == 0 || !is_hou_ga_ii_verb_host(&tokens[i - 1]) {
            continue;
        }
        if tokens.get(i + 1).map(|t| t.surface.as_str()) != Some("が") {
            continue;
        }
        let Some(ii) = tokens.get(i + 2) else {
            continue;
        };
        if ii.surface != "いい" && ii.lemma != "いい" {
            continue;
        }
        let with_desu = tokens.get(i + 3).is_some_and(|t| t.surface == "です");
        let core: String = tokens[i..i + 3]
            .iter()
            .map(|t| t.surface.as_str())
            .collect();
        let full = if with_desu {
            format!("{core}です")
        } else {
            core.clone()
        };
        if cleaned.ends_with("です") && !with_desu {
            continue;
        }
        if normalize_grammar_form(&core) == pat_norm
            || normalize_grammar_form(&full) == pat_norm
            || core == cleaned
            || full == cleaned
        {
            return Some(if cleaned.ends_with("です") {
                full
            } else {
                core
            });
        }
    }
    None
}

fn is_hou_ga_ii_verb_host(tok: &AnalyzedToken) -> bool {
    if tok.pos != "verb" {
        return false;
    }
    let s = tok.surface.as_str();
    s.ends_with('た') || s.ends_with('だ') || s.ends_with("ない")
}

fn compound_sugiru_matches(surface: &str, kana_form: &str, is_sugiru_lemma: bool) -> bool {
    // Motion compound 通り過ぎる / 通りすぎる is not excess すぎる.
    if surface.starts_with("通り") || surface.starts_with("とおり") {
        return false;
    }
    if is_bare_sugiru_aux(surface) {
        return false;
    }
    let host_len = surface
        .chars()
        .count()
        .saturating_sub(kana_form.chars().count());
    if host_len == 0 {
        return false;
    }
    if surface.ends_with(kana_form) {
        return true;
    }
    // Lemma すぎる with polite/past compound surface (食べすぎました vs pattern すぎる)
    if kana_form == "すぎる" && is_sugiru_lemma && surface_ends_with_sugiru_aux(surface) {
        return surface.chars().count() > 3;
    }
    if kana_form == "すぎる" && surface.ends_with("過ぎる") && surface.chars().count() > 3 {
        return true;
    }
    false
}

fn is_bare_sugiru_aux(surface: &str) -> bool {
    matches!(
        surface,
        "すぎる"
            | "すぎます"
            | "すぎました"
            | "すぎた"
            | "すぎて"
            | "すぎない"
            | "過ぎる"
            | "過ぎます"
            | "過ぎました"
            | "過ぎた"
            | "過ぎて"
            | "過ぎない"
    )
}

fn split_sugiru_token_matches(surface: &str, kana_form: &str, is_sugiru_lemma: bool) -> bool {
    if surface == kana_form
        || surface
            == match kana_form {
                "すぎる" => "過ぎる",
                "すぎます" => "過ぎます",
                "すぎた" => "過ぎた",
                "すぎて" => "過ぎて",
                _ => "",
            }
    {
        return true;
    }
    // Pattern すぎる also tags inflected excess (すぎます / すぎました / すぎた / すぎて).
    if kana_form == "すぎる"
        && is_sugiru_lemma
        && (surface.starts_with("すぎ") || surface.starts_with("過ぎ"))
    {
        return true;
    }
    false
}

fn sugiru_host_span(tokens: &[AnalyzedToken], i: usize) -> Option<String> {
    if i == 0 {
        return None;
    }
    let prev = &tokens[i - 1];
    if matches!(prev.surface.as_str(), "通り" | "とおり") {
        return None;
    }
    if is_sugiru_host_token(tokens, i - 1) {
        return Some(prev.surface.clone());
    }
    if i < 2 || prev.pos == "punctuation" {
        return None;
    }
    let prev_prev = &tokens[i - 2];
    if matches!(prev_prev.pos.as_str(), "punctuation" | "particle")
        || matches!(prev_prev.surface.as_str(), "通り" | "とおり" | "時" | "じ")
        || prev_prev.lemma == "時"
    {
        return None;
    }
    if !is_sugiru_host_suffix_piece(prev) {
        return None;
    }
    if prev.surface == "よ" && matches!(prev_prev.surface.as_str(), "いい" | "良い" | "よい")
    {
        return None;
    }
    let combined = format!("{}{}", prev_prev.surface, prev.surface);
    if is_sugiru_host_span_text(&combined) || is_split_ichidan_stem_like(prev_prev, prev, &combined)
    {
        Some(combined)
    } else {
        None
    }
}

fn surface_ends_with_sugiru_aux(surface: &str) -> bool {
    surface.ends_with("すぎる")
        || surface.ends_with("すぎます")
        || surface.ends_with("すぎました")
        || surface.ends_with("すぎた")
        || surface.ends_with("すぎて")
        || surface.ends_with("すぎない")
        || surface.ends_with("過ぎる")
        || surface.ends_with("過ぎます")
        || surface.ends_with("過ぎた")
        || surface.ends_with("過ぎて")
}

fn is_sugiru_host_suffix_piece(tok: &AnalyzedToken) -> bool {
    let s = tok.surface.as_str();
    tok.pos != "particle" && !s.is_empty() && s.chars().all(is_hiragana) && s.chars().count() <= 2
}

fn is_sugiru_host_span_text(span: &str) -> bool {
    if span.is_empty() || span.ends_with("通り") || span.ends_with("とおり") {
        return false;
    }
    !matches!(
        span,
        s if s.ends_with("て")
            || s.ends_with("で")
            || s.ends_with("た")
            || s.ends_with("だ")
            || s.ends_with("る")
            || s.ends_with("う")
            || s.ends_with("く")
            || s.ends_with("ぐ")
            || s.ends_with("す")
            || s.ends_with("つ")
            || s.ends_with("ぬ")
            || s.ends_with("ぶ")
            || s.ends_with("む")
            || s.ends_with("ない")
            || s.ends_with("ます")
    )
}

fn is_ichidan_stem_like(surface: &str, lemma: &str) -> bool {
    matches!(
        surface,
        s if (s.ends_with('て') || s.ends_with('で')) && lemma == format!("{s}る")
    )
}

fn is_split_ichidan_stem_like(
    prev_prev: &AnalyzedToken,
    prev: &AnalyzedToken,
    combined: &str,
) -> bool {
    matches!(prev.surface.as_str(), "て" | "で")
        && !combined.is_empty()
        && !matches!(
            prev_prev.surface.as_str(),
            s if s.ends_with('っ') || s.ends_with('い')
        )
}

/// Host stem before excess すぎ: verb / i-adj / na-adj, or short i-adj stem (よ / 高 / 大き / 難し).
fn is_sugiru_host_token(tokens: &[AnalyzedToken], idx: usize) -> bool {
    let tok = &tokens[idx];
    // いい → よすぎる: the stem よ is often tagged as sentence-final particle.
    if tok.surface == "よ" {
        return idx == 0
            || tokens
                .get(idx - 1)
                .is_some_and(|prev| matches!(prev.pos.as_str(), "particle" | "punctuation"));
    }
    if tok.surface == "良" {
        return true;
    }
    // Short unknown i-adj stems (lexicon may tag 高 as noun).
    if matches!(
        tok.surface.as_str(),
        "高" | "たか" | "大き" | "おおき" | "難し" | "むずかし"
    ) {
        return true;
    }
    if !matches!(tok.pos.as_str(), "verb" | "i-adj" | "na-adj") {
        return false;
    }
    // Clock 時 must not count as a host for すぎる.
    if tok.surface == "時" || tok.surface == "じ" || tok.lemma == "時" {
        return false;
    }
    if tok.pos == "verb" {
        if is_ichidan_stem_like(tok.surface.as_str(), tok.lemma.as_str()) {
            return true;
        }
        return is_sugiru_host_span_text(tok.surface.as_str());
    }
    true
}

/// Time-noun すぎ (五分すぎに / 昼すぎに): すぎ/過ぎ followed by に/の/ごろ/から after a noun/counter.
fn is_time_noun_sugi_use(tokens: &[AnalyzedToken], i: usize) -> bool {
    let tok = &tokens[i];
    let surface = tok.surface.as_str();
    let is_sugi = matches!(surface, "すぎ" | "過ぎ")
        || surface.starts_with("すぎ")
        || surface.starts_with("過ぎ");
    if !is_sugi {
        return false;
    }
    let followed = tokens
        .get(i + 1)
        .is_some_and(|n| matches!(n.surface.as_str(), "に" | "の" | "ごろ" | "から"))
        || surface.contains("すぎに")
        || surface.contains("過ぎに")
        || surface.contains("すぎの")
        || surface.contains("過ぎの")
        || surface.contains("すぎごろ")
        || surface.contains("過ぎごろ")
        || surface.contains("すぎから")
        || surface.contains("過ぎから");
    if !followed {
        return false;
    }
    if i == 0 {
        return false;
    }
    let host = &tokens[i - 1];
    matches!(host.pos.as_str(), "noun" | "number" | "counter")
        || host.surface == "分"
        || host.lemma == "分"
}

/// True when `tokens[i]` is clock すぎ / 過ぎ after a 時 time expression (三時すぎ / 3時すぎ).
fn is_clock_sugi_token(tokens: &[AnalyzedToken], i: usize) -> bool {
    let tok = &tokens[i];
    if !matches!(tok.surface.as_str(), "すぎ" | "過ぎ") && tok.lemma != "すぎ" {
        return false;
    }
    if i == 0 {
        return false;
    }
    let prev = &tokens[i - 1];
    if prev.surface == "時" || prev.surface == "じ" || prev.lemma == "時" {
        return true;
    }
    // Combined token like 三時 / 3時
    if prev.surface.ends_with('時') || prev.surface.ends_with('じ') {
        return true;
    }
    false
}

/// Unit 8 前に / まえに: "before doing X" (time), not place "in front of".
/// (a) verb dictionary form + 前/まえ + に
/// (b) の + 前/まえ + に when the clause predicate is not existence ある/いる
///
/// Spans may be 前+に or kana-split ま+え+に (lexicon may not keep まえ intact).
fn match_mae_ni_time(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for i in 0..tokens.len() {
        if tokens[i].pos == "punctuation" {
            continue;
        }
        let mut span = String::new();
        for j in i..(i + 4).min(tokens.len()) {
            if tokens[j].pos == "punctuation" {
                break;
            }
            span.push_str(&tokens[j].surface);
            if span.chars().count() > cleaned.chars().count() {
                break;
            }
            if span != cleaned {
                continue;
            }
            let Some(before) = tokens.get(i.wrapping_sub(1)).filter(|_| i > 0) else {
                break;
            };
            // (a) dictionary-form verb + 前に
            if before.pos == "verb" && before.surface == before.lemma {
                return Some(cleaned.to_string());
            }
            // (b) Nの前に for event nouns (食事/会議/…), not place (駅/ドア/家/…).
            if before.surface == "の"
                && i >= 2
                && !is_place_noun_for_mae_ni(&tokens[i - 2])
                && !clause_has_existence_aru_iru(tokens, j + 1)
            {
                return Some(cleaned.to_string());
            }
            break;
        }
    }
    None
}

/// Place nouns whose Nの前に is spatial "in front of" (owned by position-nouns).
fn is_place_noun_for_mae_ni(tok: &AnalyzedToken) -> bool {
    matches!(
        tok.surface.as_str(),
        "駅" | "ドア"
            | "家"
            | "学校"
            | "店"
            | "公園"
            | "病院"
            | "部屋"
            | "窓"
            | "門"
            | "橋"
            | "銀行"
            | "会社"
            | "駅前"
            | "玄関"
    ) || matches!(
        tok.lemma.as_str(),
        "駅" | "ドア"
            | "家"
            | "学校"
            | "店"
            | "公園"
            | "病院"
            | "部屋"
            | "窓"
            | "門"
            | "橋"
            | "銀行"
            | "会社"
    )
}

/// True if a verb with lemma ある/いる appears before the next punctuation
/// (covers ある/あり/いる/い and conjugated あります/います, etc.).
/// Skips ている / てある auxiliaries (previous token ends in て/で).
fn clause_has_existence_aru_iru(tokens: &[AnalyzedToken], from: usize) -> bool {
    for (idx, t) in tokens.iter().enumerate().skip(from) {
        if t.pos == "punctuation" {
            break;
        }
        if t.lemma != "ある" && t.lemma != "いる" {
            continue;
        }
        // 洗って + いる / 書いて + ある → progressive/resultative, not existence.
        if idx > 0 {
            let prev = &tokens[idx - 1].surface;
            if prev.ends_with('て') || prev.ends_with('で') {
                continue;
            }
        }
        if matches!(t.surface.as_str(), "ある" | "あり" | "いる" | "い") || t.pos == "verb" {
            return true;
        }
    }
    false
}

const SOU_APPEARANCE_PATTERNS: &[&str] = &[
    "そうな",
    "そうに",
    "よさそう",
    "なさそう",
    "降りそう",
    "おいしそう",
];
const SOU_HEARSAY_PATTERNS: &[&str] = &["そうです", "そうだ", "だそうだ", "だそうです"];
const POTENTIAL_PATTERNS: &[&str] = &[
    "られます",
    "られません",
    "られる",
    "られない",
    "れます",
    "れません",
];

/// Seed `match_patterns` for `ageru-kureru-morau` (things; not after V-て).
const AGERU_KURERU_MORAU_PATTERNS: &[&str] = &[
    "あげました",
    "くれました",
    "もらいました",
    "あげます",
    "くれます",
    "もらいます",
    "あげる",
    "くれる",
    "もらう",
    "あげた",
    "くれた",
    "もらった",
    "あげない",
    "くれない",
    "もらわない",
    "あげません",
    "くれません",
    "もらいません",
    "あげませんでした",
    "くれませんでした",
    "もらいませんでした",
    "あげなかった",
    "くれなかった",
    "もらわなかった",
];

/// Seed `match_patterns` for `te-ageru-morau` (V-てあげる / V-てもらう).
const TE_AGERU_MORAU_PATTERNS: &[&str] = &[
    "てあげる",
    "てあげます",
    "てあげた",
    "てあげました",
    "であげる",
    "であげます",
    "であげた",
    "であげました",
    "てあげて",
    "であげて",
    "てあげない",
    "てあげません",
    "てもらう",
    "てもらいます",
    "てもらった",
    "てもらいました",
    "でもらう",
    "でもらいます",
    "でもらった",
    "でもらいました",
    "てもらって",
    "でもらって",
    "てもらわない",
    "てもらいません",
];

/// Seed `match_patterns` for `te-kureru` (V-てくれる).
const TE_KURERU_PATTERNS: &[&str] = &[
    "てくれる",
    "てくれます",
    "てくれた",
    "てくれました",
    "でくれる",
    "でくれた",
    "でくれました",
    "てくれて",
    "でくれて",
    "てくれません",
    "てくれない",
    "てくれませんでした",
    "てくれなかった",
    "でくれません",
    "でくれない",
    "でくれませんでした",
    "でくれなかった",
];

/// Seed `match_patterns` for `te-hoshii` (V-てほしい wish).
const TE_HOSHII_PATTERNS: &[&str] = &[
    "てほしい",
    "でほしい",
    "てほしいです",
    "でほしいです",
    "ないでほしい",
    "ないでほしいです",
    "てほしくない",
    "てほしくないです",
    "でほしくない",
    "でほしくないです",
    "てほしかった",
    "てほしかったです",
    "でほしかった",
    "でほしかったです",
    "てほしくなかった",
    "てほしくなかったです",
    "て欲しい",
    "て欲しいです",
    "ないで欲しい",
    "て欲しくない",
    "て欲しかった",
];

/// Seed `match_patterns` for `itadakemasenka` (request ladder; か/？ required for てくれ*).
const ITADAKE_MASENKA_PATTERNS: &[&str] = &[
    "ていただけませんか",
    "でいただけませんか",
    "てくださいませんか",
    "でくださいませんか",
    "てもらえませんか",
    "でもらえませんか",
    "てくれませんか",
    "でくれませんか",
    "てくれる？",
    "てくれる?",
    "でくれる？",
    "でくれる?",
    "てくれない？",
    "てくれない?",
    "でくれない？",
    "でくれない?",
];

/// Seed `match_patterns` for `te-yokatta`.
/// Decision: い-adj て + よかった (安くてよかった) is the same "glad" pattern — tag it.
const TE_YOKATTA_PATTERNS: &[&str] = &[
    "てよかった",
    "でよかった",
    "てよかったです",
    "でよかったです",
    "なくてよかった",
    "なくてよかったです",
    "てくれてありがとう",
    "でくれてありがとう",
    "てくれてありがとうございました",
    "でくれてありがとうございました",
    "て良かった",
    "て良かったです",
    "なくて良かった",
    "て呉れてありがとう",
    "て呉れてありがとうございました",
];

/// Seed `match_patterns` for thing-want `hoshii` (Nがほしい) — not V-てほしい.
const HOSHII_THING_PATTERNS: &[&str] = &["がほしい", "ほしくない", "ほしかった", "が欲しい"];

/// Seed `match_patterns` for Unit 13 plain volitional (not ましょう / ようだ / ように / ようと思う).
const VOLITIONAL_PATTERNS: &[&str] = &[
    "行こう",
    "食べよう",
    "しよう",
    "来よう",
    "こよう",
    "起きよう",
    "買おう",
    "飲もう",
    "話そう",
    "泳ごう",
    "帰ろう",
    "読もう",
    "書こう",
    "聞こう",
    "待とう",
    "遊ぼう",
    "立とう",
    "走ろう",
    // Common lesson / dialogue forms (gate only; matcher is generic).
    "見よう",
    "みよう",
    "寝よう",
    "ねよう",
    "会おう",
    "あおう",
    "頑張ろう",
    "がんばろう",
    "開けよう",
    "あけよう",
    "出かけよう",
    "でかけよう",
];

/// Seed `match_patterns` for Unit 13 〜(よ)うと思う.
const YOU_TO_OMOU_PATTERNS: &[&str] = &[
    "ようと思います",
    "ようと思う",
    "おうと思います",
    "おうと思う",
    "ようと思っています",
    "ようと思っている",
    "おうと思っています",
    "おうと思っている",
    "ようと思いました",
    "ようと思った",
    "おうと思いました",
    "おうと思った",
];

/// Seed `match_patterns` for Unit 13 予定.
/// Affirmative existence only (が/は + ある); negatives stay untagged.
const YOTEI_PATTERNS: &[&str] = &[
    "予定です",
    "予定だ",
    "の予定",
    "予定があります",
    "予定がある",
    "予定はあります",
    "予定はある",
    "予定でした",
    "予定だった",
];

/// Seed `match_patterns` for Unit 13 〜ておく / でおく (no bare とく/どく).
/// Includes `normalize_grammar_form` folds (ておきます→ておく, でおきます→でおく).
const TE_OKU_PATTERNS: &[&str] = &[
    "ておく",
    "ておきます",
    "ておいた",
    "ておきました",
    "ておいて",
    "でおく",
    "でおきます",
    "でおいた",
    "でおきました",
];

/// Seed `match_patterns` for Unit 13 〜ことにする (not ことになる).
const KOTO_NI_SURU_PATTERNS: &[&str] = &[
    "ことにする",
    "ことにします",
    "ことにした",
    "ことにしました",
    "ことにしている",
    "ことにしています",
];

/// Seed `match_patterns` for Unit 13 〜ことになる (not ことにする).
/// Includes folds: ことになります→ことになる, ことになっています→ことになっている.
const KOTO_NI_NARU_PATTERNS: &[&str] = &[
    "ことになる",
    "ことになります",
    "ことになった",
    "ことになりました",
    "ことになっている",
    "ことになっています",
];

/// Seed `match_patterns` for Unit 13 〜か / 〜かどうか.
/// Includes folds: か聞いてみます→か聞いてみる, か覚えていません→か覚えている.
const KADOUKA_PATTERNS: &[&str] = &[
    "かどうか",
    "かどうかを",
    "かどうかは",
    "かどうかも",
    "か分かりません",
    "か分からない",
    "か知っていますか",
    "か知らない",
    "か聞いてみます",
    "か聞いてみる",
    "か教えてください",
    "か覚えていません",
    "か覚えている",
];

/// Seed `match_patterns` for Unit 14 〜と (conditional).
/// Dedicated gate key only — short と endings (ると/いと/だと/…) are forbidden.
const TO_CONDITIONAL_PATTERNS: &[&str] = &["〈to-cond〉"];

/// Seed `match_patterns` for Unit 14 〜たら (dedicated key only; no bare たら/だら).
const TARA_CONDITIONAL_PATTERNS: &[&str] = &["〈tara-cond〉"];

/// Seed `match_patterns` for Unit 14 〜ば (dedicated key only; no bare れば/えば).
const BA_CONDITIONAL_PATTERNS: &[&str] = &["〈ba-cond〉"];

/// Seed `match_patterns` for Unit 14 〜なら (dedicated key only; no bare なら).
const NARA_CONDITIONAL_PATTERNS: &[&str] = &["〈nara-cond〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜ばいい / たらいい.
const BA_II_PATTERNS: &[&str] = &["〈ba-ii〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜たらどうですか (suggestion).
const TARA_DOU_PATTERNS: &[&str] = &["〈tara-dou〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜ばよかった (regret).
const BA_YOKATTA_PATTERNS: &[&str] = &["〈ba-yokatta〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜といい(です/ね) (hope).
const TO_II_PATTERNS: &[&str] = &["〈to-ii〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜ても (even if; not permission).
const TE_MO_EVEN_IF_PATTERNS: &[&str] = &["〈te-mo-even-if〉"];

/// Seed `match_patterns` for Unit 14 part 2 〜場合は / 場合に.
const BAAI_WA_PATTERNS: &[&str] = &["〈baai-wa〉"];

/// Seed `match_patterns` for Unit 15 〜かもしれない.
const KAMO_SHIRENAI_PATTERNS: &[&str] = &["〈kamo-shirenai〉"];

/// Seed `match_patterns` for Unit 15 〜そうだ (hearsay).
const SOU_DA_HEARSAY_GATE_PATTERNS: &[&str] = &["〈sou-da-hearsay〉"];

/// Seed `match_patterns` for Unit 15 〜ようだ.
const YOU_DA_PATTERNS: &[&str] = &["〈you-da〉"];

/// Seed `match_patterns` for Unit 15 〜みたい.
const MITAI_PATTERNS: &[&str] = &["〈mitai〉"];

/// Seed `match_patterns` for Unit 15 〜らしい.
const RASHII_PATTERNS: &[&str] = &["〈rashii〉"];

/// Seed `match_patterns` for Unit 15 〜はずだ.
const HAZU_DA_PATTERNS: &[&str] = &["〈hazu-da〉"];

/// Seed `match_patterns` for Unit 15 〜はずがない.
const HAZU_GA_NAI_PATTERNS: &[&str] = &["〈hazu-ga-nai〉"];

/// Seed `match_patterns` for Unit 15 〜って.
const TTE_PATTERNS: &[&str] = &["〈tte〉"];

/// Seed `match_patterns` for Unit 15 〜がる / 〜たがる.
const GARU_PATTERNS: &[&str] = &["〈garu〉"];

/// Seed `match_patterns` for Unit 16 〜てしまう / 〜ちゃう / 〜じゃう.
const TE_SHIMAU_PATTERNS: &[&str] = &["〈te-shimau〉"];

/// Seed `match_patterns` for Unit 16 〜てある / 〜である (transitive V-て + ある).
const TE_ARU_PATTERNS: &[&str] = &["〈te-aru〉"];

/// Seed `match_patterns` for Unit 16 part 2 〜ところだ.
const TOKORO_DA_PATTERNS: &[&str] = &["〈tokoro-da〉"];

/// Seed `match_patterns` for Unit 16 part 2 〜たばかり.
const TA_BAKARI_PATTERNS: &[&str] = &["〈ta-bakari〉"];

/// Seed `match_patterns` for Unit 16 part 2 〜てくる / 〜ていく.
const TE_KURU_IKU_PATTERNS: &[&str] = &["〈te-kuru-iku〉"];

/// Seed `match_patterns` for Unit 16 part 2 〜まま.
const MAMA_PATTERNS: &[&str] = &["〈mama〉"];

/// Seed `match_patterns` for Unit 16 part 2 〜ないで (without doing).
const NAIDE_WITHOUT_PATTERNS: &[&str] = &["〈naide-without〉"];

/// Seed `match_patterns` for Unit 16 part 2 compound verbs (〜始める / 〜終わる / 〜続ける / 〜出す / 〜合う).
const FUKUGOU_DOUSHI_PATTERNS: &[&str] = &["〈fukugou-doushi〉"];

/// Seed `match_patterns` for Unit 17 part 1 〜ために (volitional verb / Noun + の + ため(に/の/だ/です)).
const TAME_NI_PATTERNS: &[&str] = &["〈tame-ni〉"];

/// Seed `match_patterns` for Unit 17 part 1 〜ように (purpose / non-volitional / potential / negative).
const YOU_NI_PURPOSE_PATTERNS: &[&str] = &["〈you-ni-purpose〉"];

/// Seed `match_patterns` for Unit 17 part 1 〜ようにする (conscious effort / ongoing habit).
const YOU_NI_SURU_PATTERNS: &[&str] = &["〈you-ni-suru〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜までに (deadline by time/event or dictionary verb).
const MADE_NI_PATTERNS: &[&str] = &["〈made-ni〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜やすい / 〜にくい (verb ます-stem + い-adj ease/difficulty).
const YASUI_NIKUI_PATTERNS: &[&str] = &["〈yasui-nikui〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜方 (verb ます-stem + 方 = way of doing).
const KATA_PATTERNS: &[&str] = &["〈kata〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜のに (concessive unexpected contrast).
const NONI_PATTERNS: &[&str] = &["〈noni〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜のような / 〜のように (noun simile / representative example).
const NO_YOU_NA_PATTERNS: &[&str] = &["〈no-you-na〉"];

/// Seed `match_patterns` for Unit 17 part 2 〜ことがある (occasional occurrence — dictionary / ない form).
const KOTO_GA_ARU_SOMETIMES_PATTERNS: &[&str] = &["〈koto-ga-aru-sometimes〉"];

/// Seed `match_patterns` for Unit 18 part 1 passive 〜(ら)れる.
const PASSIVE_PATTERNS: &[&str] = &["〈passive〉"];

/// Seed `match_patterns` for Unit 18 part 1 causative 〜(さ)せる.
const CAUSATIVE_PATTERNS: &[&str] = &["〈causative〉"];

/// Seed `match_patterns` for Unit 18 part 2 causative-passive 〜させられる / short 〜される.
const CAUSATIVE_PASSIVE_PATTERNS: &[&str] = &["〈causative-passive〉"];

/// Seed `match_patterns` for Unit 18 part 2 〜させてください.
const SASETE_KUDASAI_PATTERNS: &[&str] = &["〈sasete-kudasai〉"];

/// Seed `match_patterns` for Unit 18 part 2 imperative / 〜な prohibition.
const MEIREIKEI_PATTERNS: &[&str] = &["〈meireikei〉"];

/// Seed `match_patterns` for Unit 18 part 2 〜なさい.
const NASAI_PATTERNS: &[&str] = &["〈nasai〉"];

/// Seed `match_patterns` for Unit 18 part 3 尊敬語.
const SONKEIGO_PATTERNS: &[&str] = &["〈sonkeigo〉"];

/// Seed `match_patterns` for Unit 18 part 3 謙譲語.
const KENJOUGO_PATTERNS: &[&str] = &["〈kenjougo〉"];

/// Seed `match_patterns` for Unit 19 part 1 〜おかげで (positive cause / thanks to).
const OKAGE_DE_PATTERNS: &[&str] = &["〈okage-de〉"];

/// Seed `match_patterns` for Unit 19 part 1 〜せいで (negative blame cause).
const SEI_DE_PATTERNS: &[&str] = &["〈sei-de〉"];

/// Seed `match_patterns` for Unit 19 part 1 〜ために cause (formal reason; not purpose).
const TAME_NI_CAUSE_PATTERNS: &[&str] = &["〈tame-ni-cause〉"];

/// Seed `match_patterns` for Unit 19 part 2 〜わけだ (logical conclusion).
const WAKE_DA_PATTERNS: &[&str] = &["〈wake-da〉"];

/// Seed `match_patterns` for Unit 19 part 2 〜わけではない (soft/partial negation).
const WAKE_DEWA_NAI_PATTERNS: &[&str] = &["〈wake-dewa-nai〉"];

/// Seed `match_patterns` for Unit 19 part 2 〜わけがない (strong denial).
const WAKE_GA_NAI_PATTERNS: &[&str] = &["〈wake-ga-nai〉"];

/// Seed `match_patterns` for Unit 19 part 2 〜からこそ (emphatic reason).
const KARA_KOSO_PATTERNS: &[&str] = &["〈kara-koso〉"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SouClass {
    /// 降りそう / おいしそう / よさそう / 元気そう — looks like.
    Appearance,
    /// 降るそうです / 学生だそうです — I heard.
    Hearsay,
    /// Standalone そう, かわいそう, そうじ, そうだん.
    Neither,
}

/// `(start, end)` token ranges of each そう. The analyzer usually splits it as そ + う.
fn sou_spans(tokens: &[AnalyzedToken]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].surface == "そう" {
            spans.push((i, i + 1));
            i += 1;
        } else if tokens[i].surface == "そ" && tokens.get(i + 1).is_some_and(|t| t.surface == "う")
        {
            spans.push((i, i + 2));
            i += 2;
        } else {
            i += 1;
        }
    }
    spans
}

fn is_sou_i_adj_stem(stem: &[char]) -> bool {
    // A lone kana + い is too ambiguous (よそう / お + い); kanji stems (高, 多) are fine.
    (1..=4.min(stem.len())).any(|n| {
        let tail = &stem[stem.len() - n..];
        (n >= 2 || is_kanji(tail[0]))
            && is_i_adjective_dict_form(&format!("{}い", tail.iter().collect::<String>()))
    })
}

fn is_sou_i_adj_full(prefix: &[char]) -> bool {
    (2..=5.min(prefix.len())).any(|n| {
        let tail: String = prefix[prefix.len() - n..].iter().collect();
        is_i_adjective_dict_form(&tail)
    })
}

/// ます-stem or potential stem before そう (ありそう, できそう, 行けそう) that the analyzer
/// shatters into single-kana "other" tokens. A lone kana stem never counts, but a kanji
/// plus one kana does.
fn is_sou_kana_verb_stem(prefix: &[char]) -> bool {
    (2..=4.min(prefix.len())).any(|n| {
        let tail = &prefix[prefix.len() - n..];
        if !tail[1..].iter().all(|c| is_hiragana(*c))
            || !(is_hiragana(tail[0]) || is_kanji(tail[0]))
        {
            return false;
        }
        let stem: String = tail.iter().collect();
        if is_ichidan_verb_dict(&format!("{stem}る")) {
            return true;
        }
        let last = tail[n - 1];
        let Some(u) = godan_stem_to_u(last) else {
            return false;
        };
        let dict: String = tail[..n - 1].iter().chain(std::iter::once(&u)).collect();
        is_godan_verb_dict(&dict)
    })
}

fn godan_stem_to_u(c: char) -> Option<char> {
    Some(match c {
        'い' => 'う',
        'き' => 'く',
        'ぎ' => 'ぐ',
        'し' => 'す',
        'ち' => 'つ',
        'に' => 'ぬ',
        'び' => 'ぶ',
        'み' => 'む',
        'り' => 'る',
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

/// True when `s` is a ます-stem of `lemma`: ichidan (食べ), godan i-row (行き / 降り), or
/// する / くる (し / き / 来), including compounds (勉強し).
fn is_masu_stem(s: &str, lemma: &str) -> bool {
    if s == lemma {
        return false;
    }
    if format!("{s}る") == lemma {
        return true;
    }
    let Some(last) = s.chars().last() else {
        return false;
    };
    if matches!(last, 'し' | 'き' | '来')
        && (lemma.ends_with("する") || lemma.ends_with("くる") || lemma.ends_with("来る"))
    {
        return true;
    }
    matches!(
        last,
        'い' | 'き' | 'ぎ' | 'し' | 'ち' | 'に' | 'び' | 'み' | 'り'
    )
}

/// The analyzer shatters ichidan stems like 捨て / 育て / 慌て into 捨 + て before そう.
fn is_shattered_ichidan_te_stem(tokens: &[AnalyzedToken], start: usize) -> bool {
    start >= 2
        && tokens[start - 1].surface == "て"
        && single_char(&tokens[start - 2].surface).is_some_and(is_kanji)
}

fn single_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// Classify the そう at `tokens[start..end]` from the token (and kana prefix) before it.
fn classify_sou(tokens: &[AnalyzedToken], start: usize, end: usize) -> SouClass {
    // そうじ (掃除) / そうだん (相談)
    if let Some(next) = tokens.get(end) {
        if next.surface == "じ" {
            return SouClass::Neither;
        }
        if next.surface == "だ" && tokens.get(end + 1).is_some_and(|t| t.surface == "ん") {
            return SouClass::Neither;
        }
    }
    if start == 0 {
        return SouClass::Neither;
    }
    let prefix: Vec<char> = tokens[..start]
        .iter()
        .flat_map(|t| t.surface.chars())
        .collect();
    if prefix.ends_with(&['か', 'わ', 'い']) {
        return SouClass::Neither;
    }
    // よさ / なさ / くなさ (い-adj ない and いい stems)
    if prefix.ends_with(&['よ', 'さ']) || prefix.ends_with(&['な', 'さ']) {
        return SouClass::Appearance;
    }
    let prev = &tokens[start - 1];
    match prev.pos.as_str() {
        "verb" => {
            let s = prev.surface.as_str();
            if s.ends_with("ます") || s.ends_with("ました") || s.ends_with("ません") {
                SouClass::Neither
            } else if s == prev.lemma
                || s.ends_with("たい")
                || s.ends_with('た')
                || s.ends_with('だ')
                || s.ends_with("ない")
            {
                SouClass::Hearsay
            } else if is_masu_stem(s, &prev.lemma) {
                SouClass::Appearance
            } else {
                SouClass::Neither
            }
        }
        "i-adj" => {
            let s = prev.surface.as_str();
            if s == prev.lemma || s.ends_with('た') || s.ends_with("ない") {
                SouClass::Hearsay
            } else if prev.lemma.strip_suffix('い') == Some(s) {
                SouClass::Appearance
            } else {
                SouClass::Neither
            }
        }
        "na-adj" => SouClass::Appearance,
        "auxiliary" if matches!(prev.surface.as_str(), "だ" | "だった" | "でした") => {
            if start >= 2
                && (matches!(
                    tokens[start - 2].pos.as_str(),
                    "noun" | "na-adj" | "pronoun"
                ) || tokens[start - 2].surface == "ん")
            {
                SouClass::Hearsay
            } else {
                SouClass::Neither
            }
        }
        "noun" | "other" => {
            if is_sou_i_adj_stem(&prefix) {
                SouClass::Appearance
            } else if prefix.last() == Some(&'い') && is_sou_i_adj_full(&prefix) {
                SouClass::Hearsay
            } else if (prev.pos == "other" && is_sou_kana_verb_stem(&prefix))
                || is_shattered_ichidan_te_stem(tokens, start)
            {
                SouClass::Appearance
            } else {
                SouClass::Neither
            }
        }
        _ => SouClass::Neither,
    }
}

fn match_sou(want: SouClass, cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (start, end) in sou_spans(tokens) {
        if classify_sou(tokens, start, end) != want {
            continue;
        }
        match want {
            SouClass::Appearance => {
                return Some(format!("{}そう", tokens[start - 1].surface));
            }
            SouClass::Hearsay => {
                let Some(next) = tokens.get(end) else {
                    continue;
                };
                if !matches!(next.surface.as_str(), "です" | "だ" | "でした" | "だった") {
                    continue;
                }
                if cleaned.starts_with('だ') && !tokens[start - 1].surface.ends_with('だ') {
                    continue;
                }
                return Some(format!("そう{}", next.surface));
            }
            SouClass::Neither => {}
        }
    }
    None
}

/// Unit 15 gate key 〈sou-da-hearsay〉: same hearsay span logic as `match_sou`, but always
/// returns the gate key and never applies the `cleaned.starts_with('だ')` seed-pattern filter.
fn match_sou_da_hearsay_gate(tokens: &[AnalyzedToken]) -> Option<String> {
    for (start, end) in sou_spans(tokens) {
        if classify_sou(tokens, start, end) != SouClass::Hearsay {
            continue;
        }
        let Some(next) = tokens.get(end) else {
            continue;
        };
        if !matches!(next.surface.as_str(), "です" | "だ" | "でした" | "だった") {
            continue;
        }
        return Some("〈sou-da-hearsay〉".into());
    }
    None
}

/// `(start, end)` token ranges of each よう split as よ + う (evidential, not ように expression).
fn you_spans(tokens: &[AnalyzedToken]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].surface == "よう" {
            spans.push((i, i + 1));
            i += 1;
        } else if tokens[i].surface == "よ" && tokens.get(i + 1).is_some_and(|t| t.surface == "う")
        {
            spans.push((i, i + 2));
            i += 2;
        } else {
            i += 1;
        }
    }
    spans
}

fn reconstructed_before_surface(tokens: &[AnalyzedToken], idx: usize) -> String {
    tokens[..idx].iter().map(|t| t.surface.as_str()).collect()
}

fn looks_like_shii_i_adj_host_surface(surface: &str) -> bool {
    // Tokenizer may shatter おかしい → お|か|し|い; accept lemma/surface ending in しい / い
    // when the reconstructed host looks like an i-adj.
    if surface.ends_with("しい") || surface.ends_with("い") {
        if is_i_adjective_dict_form(surface) {
            return true;
        }
        // Common 〜しい adjectives even when not in lexicon under this exact surface.
        if surface.ends_with("しい") && surface.chars().count() >= 3 {
            return true;
        }
    }
    false
}

fn you_da_host_ok(tokens: &[AnalyzedToken], you_start: usize) -> bool {
    if you_start == 0 {
        return false;
    }
    let prev = &tokens[you_start - 1];
    // Noun/pronoun + の + よう
    if prev.surface == "の" {
        if you_start < 2 {
            return false;
        }
        return matches!(
            tokens[you_start - 2].pos.as_str(),
            "noun" | "pronoun" | "na-adj"
        );
    }
    // な-adj + な + よう
    if prev.surface == "な" {
        if you_start < 2 {
            return false;
        }
        return tokens[you_start - 2].pos == "na-adj"
            || is_na_adjective_dict(&tokens[you_start - 2].surface);
    }
    // Verb / い-adj plain (including ている / past / negative surfaces).
    if matches!(prev.pos.as_str(), "verb" | "i-adj") {
        return true;
    }
    // Shattered い-adj host ending in しい / い (おかしいようです).
    let before = reconstructed_before_surface(tokens, you_start);
    looks_like_shii_i_adj_host_surface(&before) || looks_like_shii_i_adj_host_surface(&prev.surface)
}

fn you_da_continuation_forbidden(tokens: &[AnalyzedToken], after_you: usize) -> bool {
    let Some(next) = tokens.get(after_you) else {
        return true;
    };
    // ようと思う / ようとする
    if next.surface == "と" {
        return true;
    }
    // Predicative evidential tails only.
    !matches!(next.surface.as_str(), "だ" | "です" | "だった" | "でした")
}

/// Host-anchored ようだ / ようです / ようだった. Rejects purpose ように, ようと思う, ようになる.
fn match_you_da(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // Reject sentences whose only よう-like hit is the expression ように (purpose / simile path
    // that is not predicative ようだ). のようになり is covered by the expression token too.
    for (start, end) in you_spans(tokens) {
        if !you_da_host_ok(tokens, start) {
            continue;
        }
        if you_da_continuation_forbidden(tokens, end) {
            continue;
        }
        return Some("〈you-da〉".into());
    }
    // Plain-text fallback for shattered い-adj + ようです (おかしいようです).
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let ending = if rest.starts_with("ようです") {
            "ようです"
        } else if rest.starts_with("ようだった") {
            "ようだった"
        } else if rest.starts_with("ようだ") {
            "ようだ"
        } else {
            continue;
        };
        let before = &plain_text[..i];
        let after = &plain_text[i + ending.len()..];
        if after.starts_with('に') || after.starts_with('と') {
            continue;
        }
        if looks_like_shii_i_adj_host_surface(before) {
            return Some("〈you-da〉".into());
        }
    }
    None
}

fn mitai_host_ok(tokens: &[AnalyzedToken], idx: usize) -> bool {
    if idx == 0 {
        return false;
    }
    let prev = &tokens[idx - 1];
    // ×見てみたい / ×作ってみたい: て-form + みたい is てみる+たい, not evidential みたい.
    if prev.surface.ends_with('て') || prev.surface.ends_with('で') {
        return false;
    }
    if matches!(
        prev.pos.as_str(),
        "verb" | "i-adj" | "noun" | "pronoun" | "na-adj"
    ) {
        return true;
    }
    // Shattered い-adj host (おかしい → …|い) before みたい.
    let before = reconstructed_before_surface(tokens, idx);
    looks_like_shii_i_adj_host_surface(&before)
        || looks_like_shii_i_adj_host_surface(&prev.surface)
        || (prev.surface == "い" && looks_like_shii_i_adj_host_surface(&before))
}

/// Host-anchored みたい / みたいだ / みたいです. Rejects 見た・見て・見てみた / てみたい.
fn match_mitai(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "みたい" && tok.lemma != "みたい" {
            continue;
        }
        if !mitai_host_ok(tokens, idx) {
            continue;
        }
        return Some("〈mitai〉".into());
    }
    // Plain-text fallback when みたい is present after an い-adj ending in しい
    // (tokenizer may shatter おかしい so token POS never becomes i-adj).
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if !(rest.starts_with("みたいです")
            || rest.starts_with("みたいだ")
            || rest.starts_with("みたい"))
        {
            continue;
        }
        let before = &plain_text[..i];
        if before.ends_with('て') || before.ends_with('で') {
            continue;
        }
        if looks_like_shii_i_adj_host_surface(before)
            || before.chars().any(|c| is_kanji(c) || is_kana(c))
                && (before.ends_with('い')
                    || before.ends_with('る')
                    || before.ends_with('た')
                    || before.ends_with("ない"))
        {
            // Require a contentful host (not bare みたい).
            if before.chars().any(|c| is_kanji(c) || is_kana(c)) {
                return Some("〈mitai〉".into());
            }
        }
    }
    None
}

/// True when `before` + しい is a lexical i-adjective (珍しい, 新しい, …), not evidential らしい.
fn is_lexical_shii_adjective_prefix(before: &str) -> bool {
    // Common stems where しい (not らしい) is the adjective ending.
    // Include kana stems (めずら / いやら / あたら / うらやま / ただ / すば).
    const STEMS: &[&str] = &[
        "珍",
        "新",
        "羨ま",
        "正し",
        "楽し",
        "嬉し",
        "悲し",
        "厳し",
        "優し",
        "美し",
        "詳",
        "著",
        "面白",
        "美味し",
        "怖",
        "酷",
        "凄",
        "眩",
        "騒が",
        "懐か",
        "痒",
        "恥ずかし",
        "めずら",
        "いやら",
        "あたら",
        "うらやま",
        "ただ",
        "すば",
    ];
    for stem in STEMS {
        if before.ends_with(stem) {
            return true;
        }
    }
    is_i_adjective_dict_form(&format!("{before}しい"))
}

/// Lexical i-adjectives whose kana (or kanji) form embeds the substring らしい
/// (…ら + しい). Not in every embed path for 珍しい, so keep an explicit list.
const LEXICAL_RASHII_SUBSTRING_ADJECTIVES: &[&str] = &[
    "めずらしい",
    "あたらしい",
    "いやらしい",
    "うらやましい",
    "ただしい",
    "すばらしい",
    "かわいらしい",
    "わざとらしい",
    "あいらしい",
    "ばからしい",
    "あほらしい",
    "きたならしい",
    "にくらしい",
    "もっともらしい",
    "しおらしい",
    "バカらしい",
    "アホらしい",
    "珍しい",
    "新しい",
    "羨ましい",
    "正しい",
    "素晴らしい",
    "可愛らしい",
    "愛らしい",
    "馬鹿らしい",
    "阿呆らしい",
    "汚らしい",
    "憎らしい",
    "尤もらしい",
];

/// True when the らしい starting at `rashii_start` is the …ら+しい tail of a
/// lexical i-adjective (めずらしい / あたらしい), not evidential らしい.
fn is_lexical_rashii_substring_at(plain_text: &str, rashii_start: usize) -> bool {
    let Some(adj_end) = plain_text.get(rashii_start..).and_then(|rest| {
        if rest.starts_with("らしい") {
            Some(rashii_start + "らしい".len())
        } else {
            None
        }
    }) else {
        return false;
    };
    let head = &plain_text[..adj_end];
    for word in LEXICAL_RASHII_SUBSTRING_ADJECTIVES {
        if head.ends_with(word) {
            return true;
        }
    }
    // Any lexicon i-adj ending exactly at adj_end (covers あたらしい via reading).
    for (i, _) in head.char_indices() {
        let candidate = &head[i..];
        if is_i_adjective_dict_form(candidate) {
            return true;
        }
    }
    false
}

fn rashii_host_ok_before_text(before: &str) -> bool {
    let before = before.trim_end_matches(|c: char| {
        matches!(c, '。' | '、' | '！' | '？' | '!' | '?' | ' ' | '\u{3000}')
    });
    if before.is_empty() {
        return false;
    }
    if is_lexical_shii_adjective_prefix(before) {
        return false;
    }
    before.chars().any(|c| is_kanji(c) || is_kana(c))
}

fn rashii_plain_hit(plain_text: &str) -> bool {
    // Multibyte-safe scan for らしい / らしいです / らしかった / らしく / らしくない with a host.
    // Inflected markers are probed as dictionary らしい so lexical …ら+しい adjectives
    // (めずらしく / あたらしかった / すばらしかった) are rejected, not only bare らしい.
    let markers = [
        "らしくない",
        "らしかった",
        "らしいです",
        "らしいね",
        "らしく",
        "らしい",
    ];
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(_marker) = markers.iter().find(|m| rest.starts_with(**m)) else {
            continue;
        };
        // Treat every marker as dictionary らしい for the lexical-adjective check.
        let dict_probe = format!("{}らしい", &plain_text[..i]);
        if is_lexical_rashii_substring_at(&dict_probe, i) {
            continue;
        }
        let before = &plain_text[..i];
        if !rashii_host_ok_before_text(before) {
            continue;
        }
        return true;
    }
    false
}

/// Host-anchored らしい / らしいです / らしかった / らしく. Rejects lexical しい adjectives.
fn match_rashii(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // Prefer token-level auxiliary らしい when the analyzer keeps it together.
    // Lexical …らしい adjectives (めずらしい / いやらしい) are rejected via plain-text
    // and reconstructed-before checks so shattered tokens cannot false-positive.
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "らしい" && tok.lemma != "らしい" {
            continue;
        }
        if idx == 0 {
            continue;
        }
        let prev = &tokens[idx - 1];
        // Lexical i-adj ending in しい should not appear as auxiliary らしい.
        if prev.pos == "i-adj" && prev.surface.ends_with("しい") {
            continue;
        }
        let before: String = tokens[..idx].iter().map(|t| t.surface.as_str()).collect();
        if is_lexical_shii_adjective_prefix(&before)
            || is_lexical_rashii_substring_at(&format!("{before}らしい"), before.len())
        {
            continue;
        }
        if prev.surface == "だ" || prev.surface == "です" {
            continue;
        }
        if !matches!(
            prev.pos.as_str(),
            "verb" | "i-adj" | "noun" | "pronoun" | "na-adj" | "auxiliary"
        ) {
            continue;
        }
        // Require plain-text non-lexical hit, or a solid multi-mora content host token.
        let solid_host = matches!(
            prev.pos.as_str(),
            "verb" | "i-adj" | "noun" | "pronoun" | "na-adj"
        ) && prev.surface.chars().count() >= 2;
        if rashii_plain_hit(plain_text) || solid_host {
            return Some("〈rashii〉".into());
        }
    }
    // Fallback for shattered ら|し|く / ら|しか|っ|た etc.
    if rashii_plain_hit(plain_text) {
        return Some("〈rashii〉".into());
    }
    None
}

fn kamo_host_ok_before(before: &str) -> bool {
    let before = before.trim_end_matches(|c: char| {
        matches!(c, '。' | '、' | '！' | '？' | '!' | '?' | ' ' | '\u{3000}')
    });
    if before.is_empty() {
        return false;
    }
    before.chars().any(|c| is_kanji(c) || is_kana(c))
}

fn is_kamo_terminal_char(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '。' | '！' | '？' | '!' | '?' | '、' | '」' | '』' | '）' | ')' | '…' | '・'
        )
}

fn is_kamo_terminal_or_eof(s: &str) -> bool {
    s.chars().next().is_none_or(is_kamo_terminal_char)
}

/// Bare かも is only evidential when clause-final: EOF, punctuation, or
/// sentence-final particle (`ね` / `よ` / `な` / `よね` / `よな` / `なあ` / `ねえ` / `けど`)
/// followed by EOF, punctuation, or another valid sentence-final particle.
fn kamo_clause_final_after(after: &str) -> bool {
    let after = after.trim_start_matches(char::is_whitespace);
    if is_kamo_terminal_or_eof(after) {
        return true;
    }
    for sfp in [
        "よね",
        "よな",
        "なあ",
        "なぁ",
        "ねえ",
        "ねぇ",
        "けども",
        "よ",
        "ね",
        "な",
        "わ",
        "ぞ",
        "ぜ",
        "けど",
    ] {
        if let Some(rest) = after.strip_prefix(sfp) {
            if is_kamo_terminal_or_eof(rest) {
                return true;
            }
            if matches!(sfp, "けど" | "わ")
                && (rest.starts_with('ね') || rest.starts_with('よ'))
                && rest.chars().nth(1).is_none_or(is_kamo_terminal_char)
            {
                return true;
            }
        }
    }
    false
}

/// Plain host for bare かも: verb / i-adj / noun / na-adj-looking.
/// Rejects particle か alone and conjunction しかも (host ending in し).
fn kamo_bare_host_ok(before: &str) -> bool {
    let before = before.trim_end_matches(|c: char| {
        matches!(c, '。' | '、' | '！' | '？' | '!' | '?' | ' ' | '\u{3000}')
    });
    if before.is_empty() || before == "か" {
        return false;
    }
    // し + かも = しかも (conjunction), not evidential.
    if before.ends_with('し') {
        return false;
    }
    if !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    if before.ends_with("ない")
        || before.ends_with("たい")
        || before.ends_with("だ")
        || before.ends_with("です")
    {
        return true;
    }
    let Some(last) = before.chars().last() else {
        return false;
    };
    // Verb dictionary / i-adj / past-looking endings.
    if matches!(
        last,
        'る' | 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'い' | 'た' | 'ん'
    ) {
        return true;
    }
    // Particle-looking tails are not plain hosts.
    if matches!(
        last,
        'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'へ' | 'も' | 'や' | 'の' | 'ね' | 'よ'
    ) {
        return false;
    }
    // Noun / na-adj-looking content (本当, 学生, 静か…).
    before.chars().any(is_kanji) || is_na_adjective_dict(before) || before.chars().count() >= 2
}

fn is_nanimo_kamo_before(before: &str) -> bool {
    before.ends_with("なにも")
        || before.ends_with("何も")
        || before.ends_with("なに")
        || before.ends_with("何")
}

/// Host-anchored かもしれない / かもしれません / (host)かも.
fn match_kamo_shirenai(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // Expression tokens first.
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface == "かもしれない"
            || tok.surface == "かもしれません"
            || tok.lemma == "かもしれない"
            || tok.lemma == "かもしれません"
        {
            if idx == 0 {
                continue;
            }
            return Some("〈kamo-shirenai〉".into());
        }
    }
    // Char-safe scan — require a host; never tag bare 知れない or hostless かも.
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if rest.starts_with("かもしれません") || rest.starts_with("かもしれない") {
            let before = &plain_text[..i];
            if kamo_host_ok_before(before) {
                return Some("〈kamo-shirenai〉".into());
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix("かも") {
            // Skip the かも prefix inside かもしれない / かもしれません (handled above).
            if after.starts_with("しれない") || after.starts_with("しれません") {
                continue;
            }
            let before = &plain_text[..i];
            if !kamo_clause_final_after(after) {
                continue;
            }
            if !kamo_bare_host_ok(before) || is_nanimo_kamo_before(before) {
                continue;
            }
            return Some("〈kamo-shirenai〉".into());
        }
    }
    None
}

/// Find `(token_index, token_start_byte)` covering `byte_pos` in `tokens`.
fn token_index_at_byte(tokens: &[AnalyzedToken], byte_pos: usize) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        let end = offset + tok.surface.len();
        if byte_pos >= offset && byte_pos < end {
            return Some((idx, offset));
        }
        offset = end;
    }
    None
}

const HAZU_GA_NAI_TAILS: &[&str] = &[
    "がありませんでした",
    "がありません",
    "がなかった",
    "がない",
    "はありませんでした",
    "はありません",
    "はなかった",
    "はない",
];

const HAZU_DA_TAILS: &[&str] = &[
    "だった",
    "でした",
    "ですが",
    "ですから",
    "ですけど",
    "ですか",
    "ですね",
    "ですよ",
    "です",
    "だから",
    "だけど",
    "だが",
    "だね",
    "だよ",
    "だわ",
    "だと",
    "だ",
    "なのに",
    "なんです",
    "なんだ",
    "なのです",
    "なのだ",
    "なの",
    "ではありませんでした",
    "じゃありませんでした",
    "ではありません",
    "じゃありません",
    "ではなかった",
    "じゃなかった",
    "ではない",
    "じゃない",
    "でしょう",
    "だろう",
    "かも",
];

fn is_shattered_kana_iadj_before(before: &str) -> bool {
    if !before.ends_with('い') || before.ends_with("きれい") || before.ends_with("きらい") {
        return false;
    }
    let hira: Vec<char> = before
        .chars()
        .rev()
        .take_while(|c| is_hiragana(*c) && *c != 'を')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    !ends_with_non_verb_kana_word(&hira)
        && (2..=6.min(hira.len())).any(|len| {
            let cand: String = hira[hira.len() - len..].iter().collect();
            is_i_adjective_dict_form(&cand)
                && !is_na_adjective_dict(&cand)
                && !is_non_i_adj_word(&cand)
        })
}

fn is_shattered_verb_dict_before(before: &str) -> bool {
    let chars: Vec<char> = before.chars().collect();
    let Some(&last_ch) = chars.last() else {
        return false;
    };
    if !matches!(
        last_ch,
        'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
    ) {
        return false;
    }
    let hira_start = chars
        .iter()
        .rposition(|c| !is_hiragana(*c))
        .map_or(0, |p| p + 1);
    let hira = &chars[hira_start..];
    if hira.len() == 1 && hira_start > 0 && is_kanji(chars[hira_start - 1]) {
        let k = chars[hira_start - 1].to_string();
        let cand = format!("{k}{last_ch}");
        return is_godan_verb_dict(&cand)
            || is_ichidan_verb_dict(&cand)
            || (matches!(last_ch, 'う' | 'つ' | 'る') && is_godan_utsuru_stem(&k));
    }
    if hira.len() >= 2 {
        for len in (2..=6.min(hira.len())).rev() {
            let start = hira.len() - len;
            let prev_in_before = (hira_start + start > 0).then(|| chars[hira_start + start - 1]);
            let boundary_ok = prev_in_before.is_none_or(|c| {
                is_jp_punctuation(c)
                    || !is_hiragana(c)
                    || matches!(c, 'は' | 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も')
            });
            if !boundary_ok {
                continue;
            }
            let cand: String = hira[start..].iter().collect();
            if is_non_i_adj_word(&cand) || is_na_adjective_dict(&cand) {
                continue;
            }
            if is_godan_verb_dict(&cand)
                || is_ichidan_verb_dict(&cand)
                || matches!(cand.as_str(), "する" | "くる")
                || cand
                    .strip_suffix(|c| matches!(c, 'う' | 'つ' | 'る'))
                    .is_some_and(is_godan_utsuru_stem)
            {
                return true;
            }
        }
    }
    false
}

fn hazu_shattered_host_ok(before: &str) -> bool {
    if before.is_empty()
        || before.ends_with("ます")
        || before.ends_with("ません")
        || before.ends_with("ました")
        || before.ends_with("ませんでした")
        || before.ends_with('て')
        || before.ends_with('で')
        || before.ends_with("です")
        || before.ends_with('だ')
    {
        return false;
    }
    if let Some(stem) = before.strip_suffix('の') {
        let stem_has_word = stem.chars().any(|c| is_kanji(c) || is_kana(c));
        return stem_has_word && !stem.ends_with('な') && !stem.ends_with('の');
    }
    if let Some(stem) = before.strip_suffix('な') {
        return stem.chars().any(|c| is_kanji(c) || is_kana(c));
    }
    let chars: Vec<char> = before.chars().collect();
    if looks_like_shii_i_adj_host_surface(before) || is_sou_i_adj_full(&chars) {
        return !before.ends_with("きれい") && !before.ends_with("きらい");
    }
    if (before.ends_with("ない")
        || before.ends_with("かった")
        || before.ends_with("った")
        || before.ends_with('た'))
        && !before.ends_with("あした")
        && !before.ends_with("あなた")
    {
        return true;
    }
    is_shattered_kana_iadj_before(before) || is_shattered_verb_dict_before(before)
}

fn hazu_host_ok(tokens: &[AnalyzedToken], plain_text: &str, hazu_byte: usize) -> bool {
    let before = &plain_text[..hazu_byte];
    if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, hazu_byte) {
        if tok_idx == 0 {
            return false;
        }
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "punctuation"
            || prev.surface.ends_with("ます")
            || prev.surface.ends_with("ません")
            || prev.surface.ends_with("ました")
            || prev.surface.ends_with("ませんでした")
            || matches!(prev.surface.as_str(), "だ" | "です" | "て" | "で")
        {
            return false;
        }
        if prev.pos == "verb" {
            return !prev.surface.ends_with('て') && !prev.surface.ends_with('で');
        }
        if prev.pos == "i-adj" {
            return !prev.surface.ends_with("くて");
        }
        if prev.pos == "auxiliary" {
            return matches!(
                prev.surface.as_str(),
                "ない"
                    | "なかった"
                    | "だった"
                    | "たい"
                    | "たかった"
                    | "たくなかった"
                    | "たくない"
                    | "らしい"
                    | "ようだ"
                    | "みたいだ"
            );
        }
        if prev.surface == "の" {
            if tok_idx >= 2
                && matches!(
                    tokens[tok_idx - 2].pos.as_str(),
                    "noun" | "pronoun" | "number" | "suffix" | "na-adj"
                )
            {
                return true;
            }
            if tok_idx >= 2 && tokens[tok_idx - 2].pos == "other" {
                return hazu_shattered_host_ok(before);
            }
            return false;
        }
        if prev.surface == "な" {
            if tok_idx >= 2
                && (tokens[tok_idx - 2].pos == "na-adj"
                    || is_na_adjective_dict(&tokens[tok_idx - 2].surface))
            {
                return true;
            }
            if tok_idx >= 2 && tokens[tok_idx - 2].pos == "other" {
                return hazu_shattered_host_ok(before);
            }
            return false;
        }
        if matches!(
            prev.surface.as_str(),
            "そんな" | "こんな" | "あんな" | "どんな"
        ) {
            return true;
        }
        if prev.pos == "other" {
            return hazu_shattered_host_ok(before);
        }
        return false;
    }
    hazu_shattered_host_ok(before)
}

/// Host-anchored 〜はずがない / 〜はずがありません / 〜はずはない / 〜はずはありません (+ past).
/// Rejects 〜はずではない / 〜はずじゃない and affirmative 〜はずだ.
fn match_hazu_ga_nai(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after_hazu) = plain_text[i..].strip_prefix("はず") else {
            continue;
        };
        if !HAZU_GA_NAI_TAILS
            .iter()
            .any(|tail| after_hazu.starts_with(tail))
        {
            continue;
        }
        if hazu_host_ok(tokens, plain_text, i) {
            return Some("〈hazu-ga-nai〉".into());
        }
    }
    None
}

/// Host-anchored 〜はずだ / 〜はずです / 〜はずだった / 〜はずでした / 〜はずなのに /
/// 〜はずではない / 〜はずじゃない. Rejects 〜はずがない / 〜はずはない and homophones
/// (外れ / はずれ / 恥ずかしい / 弾む).
fn match_hazu_da(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after_hazu) = plain_text[i..].strip_prefix("はず") else {
            continue;
        };
        if HAZU_GA_NAI_TAILS
            .iter()
            .any(|tail| after_hazu.starts_with(tail))
        {
            continue;
        }
        let hazu_da_tail_ok = HAZU_DA_TAILS
            .iter()
            .any(|tail| after_hazu.starts_with(tail))
            || (after_hazu.starts_with('の')
                && !after_hazu.starts_with("のない")
                && after_hazu.chars().nth(1).is_some());
        if !hazu_da_tail_ok || after_hazu.starts_with("だん") {
            continue;
        }
        if hazu_host_ok(tokens, plain_text, i) {
            return Some("〈hazu-da〉".into());
        }
    }
    None
}

/// Common godan う/つ/る stems omitted from `EMBEDDED_LEXICON` (2-mora homographs,
/// compounds, and rare stems) — kept private to `tte`/`hazu` so global
/// tokenization for Units 1–15 part 1 stays untouched.
const EXTRA_GODAN_UTSURU_STEMS: &[&str] = &[
    "立",
    "目立",
    "役立",
    "建",
    "発",
    "経",
    "絶",
    "断",
    "張",
    "貼",
    "蹴",
    "釣",
    "掘",
    "彫",
    "打",
    "撃",
    "討",
    "飼",
    "折",
    "織",
    "割",
    "塗",
    "追",
    "負",
    "吸",
    "食",
    "縫",
    "寄",
    "去",
    "鳴",
    "振",
    "振る",
    "要",
    "練",
    "照",
    "湿",
    "刈",
    "狩",
    "採",
    "執",
    "捕",
    "昇",
    "載",
    "蘇",
    "承",
    "賜",
    "奉",
    "操",
    "煩",
    "患",
    "舞",
    "凝",
    "剃",
    "擦",
    "盛",
    "漏",
    "反",
    "沿",
    "添",
    "酔",
    "乞",
    "成",
    "回",
    "見回",
    "散",
    "限",
    "誓",
    "絞",
    "呪",
    "譲",
    "扱",
    "語",
    "留",
    "当",
    "混ざ",
    "混じ",
    "貰",
    "配",
    "参",
    "踊",
    "祀",
    "祭",
    "粘",
    "揺",
    "揺す",
    "揺さぶ",
    "頑張",
    "怒",
    // Kanji stems moved out of EMBEDDED_LEXICON to preserve baseline tokenization:
    "会",
    "合",
    "間に合",
    "歌",
    "誘",
    "謝",
    "眠",
    "触",
    "祝",
    "迷",
    "映",
    "写",
    "移",
    "座",
    "測",
    "量",
    "計",
    "叱",
    "削",
    "祈",
    "縛",
    "黙",
    "揃",
    "飾",
    "被",
    "頼",
    "拭",
    "拾",
    "太",
    "通",
    "育",
    "光",
    "滑",
    "握",
    "喋",
    "焦",
    "余",
    "構",
    "向か",
    "戦",
    "願",
    "疑",
    "似合",
    "付き合",
    "奪",
    "狙",
    "救",
    "補",
    "養",
    "従",
    "伴",
    "関わ",
    "伝わ",
    "替わ",
    "代わ",
    "誤",
    "受け取",
    "支払",
    "見送",
    "振り返",
    "立ち上が",
    "出来上が",
    "盛り上が",
    "引っ張",
    "繋が",
    "転が",
    "群が",
    "跨が",
    "塞が",
    "広が",
    "預か",
    "教わ",
    "助か",
    "ぶつか",
    "刺さ",
    "重な",
    "泊ま",
    "固ま",
    "静ま",
    "定ま",
    "収ま",
    "治ま",
    "埋ま",
    "腐",
    "積も",
    "実",
    "誇",
    "障",
    "劣",
    "勝",
    "悟",
    "陥",
    "嫌",
    "敬",
    "味わ",
    "担",
    "失",
    "雇",
    "競",
    "狂",
    "匂",
    "漂",
    "覆",
    "賄",
    "保",
    "放",
    "潜",
    "探",
    "巡",
    "殴",
    "尖",
    "図",
    "潤",
    "話し合",
    "助け合",
    "見守",
    "見張",
    "見舞",
    "立ち寄",
    "近寄",
    "割り切",
    "締め切",
    "裏切",
    "横切",
    "張り切",
    "出会",
    "思い切",
    "言い争",
    "言争",
    "遮",
    "滞",
    "罵",
    "偽",
    "侮",
    "灯",
    "茂",
    "繰",
    "唸",
    "嘲",
    "猛",
    // Kana stems for homographs & verbs kept out of EMBEDDED_LEXICON:
    "や",
    "た",
    "は",
    "け",
    "つ",
    "ほ",
    "う",
    "お",
    "わ",
    "ぬ",
    "す",
    "く",
    "よ",
    "さ",
    "ふ",
    "い",
    "ね",
    "あ",
    "しめ",
    "そだ",
    "くだ",
    "そ",
    "まわ",
    "みまわ",
    "かぎ",
    "ちか",
    "しぼ",
    "のろ",
    "ゆず",
    "あつか",
    "とどま",
    "まざ",
    "まじ",
    "あた",
    "もら",
    "くば",
    "まい",
    "おど",
    "まつ",
    "ねば",
    "ゆす",
    "ゆさぶ",
    "がんば",
    "おこ",
    "ねむ",
    "まにあ",
    "うた",
    "いじ",
    "いたわ",
    "いらっしゃ",
    "おっしゃ",
    "かじ",
    "くださ",
    "こだわ",
    "ちぎ",
    "なさ",
    "ねじ",
    "むし",
    "あじわ",
    "あずか",
    "あせ",
    "あま",
    "あやま",
    "いの",
    "いわ",
    "うけと",
    "うしな",
    "うたが",
    "うつ",
    "うば",
    "うやま",
    "うらぎ",
    "うるお",
    "おお",
    "おぎな",
    "おさま",
    "おそわ",
    "おちい",
    "おもいき",
    "かかわ",
    "かさな",
    "かざ",
    "かたま",
    "かぶ",
    "かま",
    "きそ",
    "きら",
    "くさ",
    "けず",
    "ことわ",
    "ころが",
    "さぐ",
    "ささ",
    "さそ",
    "さだま",
    "さと",
    "さわ",
    "しか",
    "しずま",
    "したが",
    "しはら",
    "しば",
    "しめき",
    "しゃべ",
    "すく",
    "すべ",
    "すわ",
    "そろ",
    "たすか",
    "たすけあ",
    "たたか",
    "ただよ",
    "たちあが",
    "たちよ",
    "たも",
    "たよ",
    "だま",
    "ちかよ",
    "つきあ",
    "つたわ",
    "つなが",
    "つも",
    "であ",
    "できあが",
    "とお",
    "とが",
    "ともな",
    "なぐ",
    "にあ",
    "にお",
    "にぎ",
    "にな",
    "ぬぐ",
    "ねが",
    "ねら",
    "はか",
    "はなしあ",
    "はりき",
    "ひか",
    "ひっぱ",
    "ひろ",
    "ひろが",
    "ふさが",
    "ふと",
    "ふりかえ",
    "ぶつか",
    "ほこ",
    "まかな",
    "まさ",
    "またが",
    "まよ",
    "みおく",
    "みの",
    "みは",
    "みま",
    "みまも",
    "むか",
    "むらが",
    "めぐ",
    "もぐ",
    "もりあが",
    "やしな",
    "やと",
    "よこぎ",
    "わりき",
];

fn is_godan_utsuru_stem(stem: &str) -> bool {
    !stem.is_empty()
        && (EXTRA_GODAN_UTSURU_STEMS.contains(&stem)
            || ['う', 'つ', 'る']
                .iter()
                .any(|u| is_godan_verb_dict(&format!("{stem}{u}"))))
}

fn is_tte_boundary_particle(c: char) -> bool {
    matches!(
        c,
        'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も' | 'の'
    )
}

fn has_kanji_ending_godan_utsuru_stem(chars: &[char]) -> bool {
    let Some(&last_ch) = chars.last() else {
        return false;
    };
    if !is_kanji(last_ch) {
        return false;
    }
    let kanji_start = chars
        .iter()
        .rposition(|c| !is_kanji(*c))
        .map_or(0, |p| p + 1);
    let kanji_tail: String = chars[kanji_start..].iter().collect();
    if is_godan_utsuru_stem(&kanji_tail) {
        return true;
    }
    // Mixed kanji+hiragana+kanji stems ending in kanji (e.g. 振り返, 言い争, 受け取):
    // scan 3..=5 char tails crossing into an earlier kanji without crossing particles/punctuation.
    let mut scan_start = chars.len();
    while scan_start > 0 && chars.len() - scan_start < 5 {
        let prev = chars[scan_start - 1];
        if (!is_kanji(prev) && !is_hiragana(prev)) || is_tte_boundary_particle(prev) {
            break;
        }
        scan_start -= 1;
        if scan_start < kanji_start && chars.len() - scan_start >= 3 && is_kanji(prev) {
            let tail: String = chars[scan_start..].iter().collect();
            if is_godan_utsuru_stem(&tail) {
                return true;
            }
        }
    }
    false
}

fn is_verb_te_before_oku(before_tokens: &[AnalyzedToken]) -> bool {
    let Some(last) = before_tokens.last() else {
        return false;
    };
    if last.pos == "verb" && (last.surface.ends_with('て') || last.surface.ends_with('で')) {
        return true;
    }
    if last.surface == "て" && before_tokens.len() >= 2 {
        let host = &before_tokens[before_tokens.len() - 2];
        return matches!(host.pos.as_str(), "verb" | "auxiliary" | "i-adj")
            || matches!(host.surface.as_str(), "っ" | "き" | "し");
    }
    if last.surface == "で" && before_tokens.len() >= 2 {
        let host = &before_tokens[before_tokens.len() - 2];
        return host.surface.ends_with("ない")
            || matches!(host.pos.as_str(), "verb" | "auxiliary")
            || host.surface == "ん";
    }
    false
}

fn is_godan_da_te_verb_stem(before: &str) -> bool {
    let Some(before_da) = before.strip_suffix('だ') else {
        return false;
    };
    let chars: Vec<char> = before_da.chars().collect();
    let hira_start = chars
        .iter()
        .rposition(|c| !is_hiragana(*c))
        .map_or(0, |p| p + 1);
    let hira = &chars[hira_start..];
    if hira.is_empty() {
        return false;
    }
    for len in 1..=4.min(hira.len()) {
        let tail: String = hira[hira.len() - len..].iter().collect();
        if len == 1 {
            let prev_in_before = if chars.len() > 1 {
                Some(chars[chars.len() - 2])
            } else {
                None
            };
            let boundary_ok = prev_in_before.is_none_or(|c| {
                is_jp_punctuation(c) || !is_hiragana(c) || is_tte_boundary_particle(c)
            });
            if !boundary_ok {
                continue;
            }
        }
        let stem_with_da = format!("{tail}だ");
        if is_godan_utsuru_stem(&stem_with_da) {
            return true;
        }
    }
    false
}

fn longest_non_verb_kana_word_len(hira: &[char]) -> usize {
    for klen in (2..=6.min(hira.len())).rev() {
        let suf: String = hira[hira.len() - klen..].iter().collect();
        if (is_non_i_adj_word(&suf)
            || is_i_adjective_dict_form(&suf)
            || is_na_adjective_dict(&suf)
            || suf == "ところが")
            && !is_godan_utsuru_stem(&suf)
        {
            return klen;
        }
    }
    0
}

fn ends_with_non_verb_kana_word(hira: &[char]) -> bool {
    longest_non_verb_kana_word_len(hira) > 0
}

fn is_kanji_masu_stem_okurigana(prev_kanji: char, okuri: char) -> bool {
    let u_endings: &[char] = match okuri {
        'い' => &['う'],
        'き' => &['く'],
        'ぎ' => &['ぐ'],
        'し' => &['す'],
        'ち' => &['つ'],
        'に' => &['ぬ'],
        'び' => &['ぶ'],
        'み' => &['む'],
        'り' => &['る'],
        _ => return false,
    };
    let k = prev_kanji.to_string();
    u_endings.iter().any(|u| {
        let dict = format!("{k}{u}");
        is_godan_verb_dict(&dict)
            || (*u == 'う' && is_godan_utsuru_stem(&k))
            || (*u == 'つ' && is_godan_utsuru_stem(&k))
            || (*u == 'る' && is_godan_utsuru_stem(&k))
    })
}

fn ends_with_kanji_verb_stem_before_okurigana(prefix_chars: &[char], okuri: char) -> bool {
    let Some(&prev_kanji) = prefix_chars.last() else {
        return false;
    };
    if !is_kanji(prev_kanji) {
        return false;
    }
    if is_kanji_masu_stem_okurigana(prev_kanji, okuri) {
        return true;
    }
    if matches!(
        okuri,
        'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
    ) {
        let dict = format!("{prev_kanji}{okuri}");
        if is_godan_verb_dict(&dict) || is_ichidan_verb_dict(&dict) {
            return true;
        }
        if matches!(okuri, 'う' | 'つ' | 'る') && has_kanji_ending_godan_utsuru_stem(prefix_chars)
        {
            return true;
        }
    }
    false
}

fn is_godan_tsu_verb_before(tokens: &[AnalyzedToken], before: &str, tte_byte: usize) -> bool {
    if before.is_empty() || before.ends_with('」') || before.ends_with('』') {
        return false;
    }
    let exact_tok_idx = token_index_at_byte(tokens, tte_byte)
        .and_then(|(idx, start)| (start == tte_byte).then_some(idx));
    if let Some(tok_idx) = exact_tok_idx
        && tok_idx > 0
    {
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "i-adj" {
            return false;
        }
        if prev.pos == "auxiliary" {
            return prev.surface == "だ" && is_godan_da_te_verb_stem(before);
        }
        if prev.pos == "verb" {
            if prev.surface == "おく" {
                let is_te_oku = tok_idx >= 2 && is_verb_te_before_oku(&tokens[..tok_idx - 1]);
                return !is_te_oku;
            }
            return prev.surface == "つく";
        }
        if matches!(
            prev.pos.as_str(),
            "noun" | "na-adj" | "pronoun" | "number" | "suffix"
        ) && prev.surface.chars().count() >= 2
            && lexicon_has_surface(&prev.surface)
        {
            return false;
        }
    }

    let chars: Vec<char> = before.chars().collect();
    let Some(&last_ch) = chars.last() else {
        return false;
    };
    if is_kanji(last_ch) {
        return has_kanji_ending_godan_utsuru_stem(&chars);
    }
    if !is_hiragana(last_ch) {
        return false;
    }
    if is_godan_da_te_verb_stem(before) {
        return true;
    }
    // Case particle (に/で/を/が/と) + も/は + って is a verb て-form (持つ / 貼る / 這う),
    // e.g. 友達にもってよかった / みんなではって帰った — never casual topic って.
    if chars.len() >= 3
        && matches!(last_ch, 'も' | 'は')
        && matches!(chars[chars.len() - 2], 'に' | 'で' | 'を' | 'が' | 'と')
        && (is_kanji(chars[chars.len() - 3]) || is_kana(chars[chars.len() - 3]))
    {
        return true;
    }

    let hira_start = chars
        .iter()
        .rposition(|c| !is_hiragana(*c))
        .map_or(0, |p| p + 1);
    let hira = &chars[hira_start..];
    if hira.is_empty() {
        return false;
    }

    // Kanji + okurigana stem (e.g. 関わ, 伝わ, 立ち上が, 出来上が).
    if hira_start > 0 && hira.len() <= 4 {
        let hira_str: String = hira.iter().collect();
        for kcount in 1..=2.min(hira_start) {
            let kslice = &chars[hira_start - kcount..hira_start];
            if kslice.iter().all(|c| is_kanji(*c)) {
                let stem = format!("{}{}", kslice.iter().collect::<String>(), hira_str);
                if is_godan_utsuru_stem(&stem) {
                    return true;
                }
            }
        }
    }

    // Pure hiragana multi-char godan stem (2..=6 chars), e.g. がんば / おく / あら / うた / おこ / ねむ.
    // Never split a longer recognized non-verb kana word (せまい / しゅうまつ / いつも / そろそろ).
    let non_verb_len = longest_non_verb_kana_word_len(hira);
    for len in (2..=6.min(hira.len())).rev() {
        if len <= non_verb_len {
            continue;
        }
        let tail: String = hira[hira.len() - len..].iter().collect();
        if !is_godan_utsuru_stem(&tail) {
            continue;
        }
        if len < hira.len() && len == 2 {
            let prev_ch = hira[hira.len() - len - 1];
            let tail_byte: usize = chars[..chars.len() - len]
                .iter()
                .map(|c| c.len_utf8())
                .sum();
            let token_boundary_ok =
                token_index_at_byte(tokens, tail_byte).is_some_and(|(idx, s)| {
                    s == tail_byte
                        && idx > 0
                        && matches!(
                            tokens[idx - 1].pos.as_str(),
                            "adverb" | "noun" | "pronoun" | "number" | "verb"
                        )
                });
            if !is_tte_boundary_particle(prev_ch)
                && !matches!(prev_ch, 'て' | 'で')
                && !token_boundary_ok
            {
                continue;
            }
        }
        return true;
    }

    // Single-char hiragana stem (き / か / ま / あ / い / ...): require a clean boundary
    // and never split a recognized non-verb kana word (きのう / ほんとう / もの / こと / にく / ...).
    if non_verb_len == 0 {
        let tail = last_ch.to_string();
        if is_godan_utsuru_stem(&tail) {
            let prefix_chars = &chars[..chars.len() - 1];
            let prev_ch = prefix_chars.last().copied();
            let mut boundary_ok = match prev_ch {
                None => true,
                Some(p) if is_jp_punctuation(p) || !is_hiragana(p) && !is_kanji(p) => true,
                Some(p) if is_tte_boundary_particle(p) => true,
                Some(p) if is_kanji(p) => {
                    !ends_with_kanji_verb_stem_before_okurigana(prefix_chars, last_ch)
                }
                _ => false,
            };
            if !boundary_ok
                && let Some(tok_idx) = exact_tok_idx
                && tok_idx >= 2
                && tokens[tok_idx - 1].pos == "other"
                && tokens[tok_idx - 1].surface.chars().count() == 1
                && (matches!(
                    tokens[tok_idx - 2].pos.as_str(),
                    "noun" | "pronoun" | "number" | "punctuation" | "adverb" | "expression"
                ) || (tokens[tok_idx - 2].pos == "verb"
                    && (tokens[tok_idx - 2].surface.ends_with('て')
                        || tokens[tok_idx - 2].surface.ends_with('で')))
                    || matches!(tokens[tok_idx - 2].surface.as_str(), "て" | "で"))
                && !ends_with_kanji_verb_stem_before_okurigana(prefix_chars, last_ch)
            {
                boundary_ok = true;
            }
            if boundary_ok {
                return true;
            }
        }
    }

    false
}

fn tte_quote_after_ok(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    if trimmed.is_empty() {
        return true;
    }
    if let Some(first) = trimmed.chars().next()
        && matches!(
            first,
            '。' | '！' | '？' | '!' | '?' | '、' | '」' | '』' | '）' | ')' | '…'
        )
    {
        return true;
    }
    for sfp in [
        "よね", "よな", "かな", "っけ", "ね", "よ", "さ", "わ", "な", "か",
    ] {
        if let Some(rest) = trimmed.strip_prefix(sfp) {
            let rest = rest.trim_start_matches(char::is_whitespace);
            if rest.chars().next().is_none_or(|c| {
                matches!(
                    c,
                    '。' | '！' | '？' | '!' | '?' | '、' | '」' | '』' | '）' | ')' | '…'
                )
            }) {
                return true;
            }
        }
    }
    const QUOTE_VERBS: &[&str] = &[
        "言っ",
        "言わ",
        "言う",
        "言い",
        "言え",
        "いっ",
        "いう",
        "いい",
        "聞い",
        "聞く",
        "聞き",
        "聞け",
        "きい",
        "きく",
        "書い",
        "かい",
        "思っ",
        "思う",
        "思い",
        "おも",
        "伝え",
        "話し",
        "話す",
        "知っ",
        "こと",
        "ほんとう",
        "本当",
    ];
    QUOTE_VERBS.iter().any(|v| trimmed.starts_with(v))
}

fn has_non_i_adj_suffix_before_da(before_da: &str) -> bool {
    let chars: Vec<char> = before_da.chars().collect();
    for len in 1..=6.min(chars.len()) {
        let tail: String = chars[chars.len() - len..].iter().collect();
        if is_non_i_adj_word(&tail) || is_na_adjective_dict(&tail) {
            return true;
        }
    }
    false
}

fn is_tte_godan_utsuru_clause_before(before: &str) -> bool {
    let before_hira: Vec<char> = before
        .chars()
        .rev()
        .take_while(|c| is_hiragana(*c) && *c != 'を')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if longest_non_verb_kana_word_len(&before_hira) >= 2 {
        return false;
    }
    for suf in ["った", "う", "つ", "る"] {
        let Some(rest) = before.strip_suffix(suf) else {
            continue;
        };
        let rchars: Vec<char> = rest.chars().collect();
        let Some(&r_last) = rchars.last() else {
            continue;
        };
        if is_kanji(r_last) {
            if has_kanji_ending_godan_utsuru_stem(&rchars) {
                return true;
            }
            continue;
        }
        if !is_hiragana(r_last) {
            continue;
        }
        let hira_start = rchars
            .iter()
            .rposition(|c| !is_hiragana(*c))
            .map_or(0, |p| p + 1);
        let hira = &rchars[hira_start..];
        // Kanji + okurigana stem (e.g. 関わ + る / 立ち上が + った)
        if hira_start > 0 && hira.len() <= 4 {
            let hira_str: String = hira.iter().collect();
            for kcount in 1..=2.min(hira_start) {
                let kslice = &rchars[hira_start - kcount..hira_start];
                if kslice.iter().all(|c| is_kanji(*c)) {
                    let stem = format!("{}{}", kslice.iter().collect::<String>(), hira_str);
                    if is_godan_utsuru_stem(&stem) {
                        return true;
                    }
                }
            }
        }
        // Pure hiragana stem (2..=6 chars, or 1 char at a clean word/particle boundary)
        for len in (1..=6.min(hira.len())).rev() {
            let start = hira.len() - len;
            let prev = (hira_start + start > 0).then(|| rchars[hira_start + start - 1]);
            let prev_prev = (hira_start + start > 1).then(|| rchars[hira_start + start - 2]);
            let boundary_ok = prev.is_none_or(|c| {
                is_jp_punctuation(c)
                    || (!is_hiragana(c) && (len >= 2 || !is_kanji(c)))
                    || (is_tte_boundary_particle(c)
                        && (len >= 2 || prev_prev.is_none_or(|pp| !is_hiragana(pp))))
            });
            if !boundary_ok {
                continue;
            }
            let stem: String = hira[start..].iter().collect();
            let full = format!("{stem}{suf}");
            if !is_non_i_adj_word(&full)
                && !is_na_adjective_dict(&full)
                && !is_i_adjective_dict_form(&full)
                && is_godan_utsuru_stem(&stem)
            {
                return true;
            }
        }
    }
    false
}

fn tte_quote_before_ok(tokens: &[AnalyzedToken], before: &str, tte_byte: usize) -> bool {
    if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    // Check if the token right before って is part of tokens.
    let prev_idx = match token_index_at_byte(tokens, tte_byte) {
        Some((idx, _)) if idx > 0 => idx - 1,
        _ => return false,
    };
    let prev = &tokens[prev_idx];
    if prev.pos == "punctuation"
        || prev.surface.ends_with("ます")
        || prev.surface.ends_with("ません")
        || prev.surface.ends_with("ました")
        || prev.surface.ends_with("ませんでした")
        || matches!(prev.surface.as_str(), "て" | "で")
    {
        return false;
    }
    if prev.pos == "verb" {
        return !prev.surface.ends_with('て')
            && !prev.surface.ends_with('で')
            && (prev.surface == prev.lemma
                || prev.surface.ends_with('た')
                || prev.surface.ends_with('だ')
                || prev.surface.ends_with("ない")
                || prev.surface.ends_with("たい")
                || !is_masu_stem(&prev.surface, &prev.lemma));
    }
    if prev.pos == "i-adj" {
        return !prev.surface.ends_with("くて");
    }
    if prev.pos == "auxiliary" {
        if matches!(
            prev.surface.as_str(),
            "ない"
                | "なかった"
                | "たい"
                | "たかった"
                | "たくない"
                | "らしい"
                | "ようだ"
                | "みたいだ"
        ) {
            return true;
        }
        if matches!(
            prev.surface.as_str(),
            "だ" | "だった" | "じゃない" | "ではない" | "じゃなかった" | "ではなかった"
        ) {
            if is_godan_da_te_verb_stem(before) {
                return false;
            }
            if prev_idx == 0 {
                return false;
            }
            let host = &tokens[prev_idx - 1];
            if host.pos == "punctuation" || !host.surface.chars().any(|c| is_kanji(c) || is_kana(c))
            {
                return false;
            }
            if matches!(
                host.pos.as_str(),
                "noun" | "na-adj" | "pronoun" | "number" | "suffix"
            ) || host.surface == "ん"
            {
                return true;
            }
            if host.pos == "other"
                && let Some(before_da) = before
                    .strip_suffix("だった")
                    .or_else(|| before.strip_suffix("じゃない"))
                    .or_else(|| before.strip_suffix("ではない"))
                    .or_else(|| before.strip_suffix('だ'))
            {
                return has_non_i_adj_suffix_before_da(before_da);
            }
            return false;
        }
    }
    // Plain-text fallback for shattered verb/i-adj plain forms (e.g. 忙しかった / 来ない / せまい / ふる).
    if prev.pos == "other" || matches!(prev.surface.as_str(), "い" | "た" | "る") {
        if looks_like_shii_i_adj_host_surface(before)
            || is_sou_i_adj_full(&before.chars().collect::<Vec<_>>())
            || is_shattered_kana_iadj_before(before)
            || is_shattered_verb_dict_before(before)
            || is_tte_godan_utsuru_clause_before(before)
        {
            return true;
        }
        if before.ends_with("かった") || before.ends_with("ない") || before.ends_with("なかった")
        {
            return before.chars().count() >= 3;
        }
    }
    false
}

fn is_tte_split_of_non_verb_word(before: &str) -> bool {
    let hira: Vec<char> = before
        .chars()
        .rev()
        .take_while(|c| is_hiragana(*c) && *c != 'を')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    longest_non_verb_kana_word_len(&hira) >= 2
        || looks_like_shii_i_adj_host_surface(before)
        || is_shattered_kana_iadj_before(before)
}

fn tte_nominal_before_ok(tokens: &[AnalyzedToken], before: &str, tte_byte: usize) -> bool {
    if before.is_empty() {
        return false;
    }
    if before.ends_with('」') || before.ends_with('』') {
        let (open, close_len) = if before.ends_with('」') {
            ('「', '」'.len_utf8())
        } else {
            ('『', '』'.len_utf8())
        };
        if let Some(pos) = before.rfind(open) {
            let inner = &before[pos + open.len_utf8()..before.len() - close_len];
            return inner.chars().any(|c| is_kanji(c) || is_kana(c));
        }
        return false;
    }
    if is_godan_tsu_verb_before(tokens, before, tte_byte) {
        return false;
    }
    let Some((tok_idx, _)) = token_index_at_byte(tokens, tte_byte) else {
        return false;
    };
    if tok_idx == 0 {
        return false;
    }
    let prev = &tokens[tok_idx - 1];
    // Recognized non-verb kana word ending `before` (e.g. あした / おかね / しごと / さかな /
    // ほんとう / せんせい / からだ) even when the tokenizer split a trailing particle or した.
    let hira_chars: Vec<char> = before
        .chars()
        .rev()
        .take_while(|c| is_hiragana(*c) && *c != 'を')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let non_verb_kana_len = longest_non_verb_kana_word_len(&hira_chars);
    if non_verb_kana_len > 0
        && (prev.pos != "verb" || non_verb_kana_len > prev.surface.chars().count())
    {
        return true;
    }
    if prev.pos == "verb"
        && prev.surface == prev.lemma
        && !prev.surface.ends_with('て')
        && !prev.surface.ends_with('で')
    {
        return true;
    }
    if matches!(
        prev.pos.as_str(),
        "verb" | "i-adj" | "auxiliary" | "conjunction" | "adverb" | "punctuation"
    ) || matches!(prev.surface.as_str(), "と" | "だ" | "て" | "で" | "や")
    {
        return false;
    }
    // Check 田中さん / お兄さん (noun + さ + ん)
    if prev.surface == "ん"
        && tok_idx >= 3
        && tokens[tok_idx - 2].surface == "さ"
        && matches!(tokens[tok_idx - 3].pos.as_str(), "noun" | "pronoun")
    {
        return true;
    }
    if matches!(
        prev.pos.as_str(),
        "noun" | "pronoun" | "number" | "suffix" | "na-adj"
    ) {
        return true;
    }
    // Shattered hiragana noun like ねこ / わさび / さくら (>= 2 hiragana chars not crossing を),
    // even when a leading syllable happens to match a 1-char particle like ね / か / な / と / の.
    if prev.pos == "other" {
        return hira_chars.len() >= 2;
    }
    false
}

fn tte_toiu_after_ok(tokens: &[AnalyzedToken], plain_text: &str, after_byte: usize) -> bool {
    let after = &plain_text[after_byte..];
    let ws_bytes = after.len() - after.trim_start_matches(char::is_whitespace).len();
    let start_byte = after_byte + ws_bytes;
    let Some((idx, _)) = token_index_at_byte(tokens, start_byte) else {
        return false;
    };
    let tok = &tokens[idx];
    tok.pos == "noun"
}

fn tte_topic_after_ok(tokens: &[AnalyzedToken], plain_text: &str, after_byte: usize) -> bool {
    let after = &plain_text[after_byte..];
    let trimmed = after.trim_start_matches(|c: char| c.is_whitespace() || c == '、');
    if trimmed.is_empty() {
        return false;
    }
    const QUESTION_WORDS: &[&str] = &[
        "何",
        "なに",
        "なん",
        "誰",
        "だれ",
        "どこ",
        "いつ",
        "どう",
        "どれ",
        "どちら",
        "どっち",
        "どんな",
        "いくら",
        "いくつ",
        "なぜ",
        "どうして",
    ];
    if trimmed.starts_with('？')
        || trimmed.starts_with('?')
        || QUESTION_WORDS.iter().any(|q| trimmed.starts_with(q))
    {
        return true;
    }
    // Disallow verb te-form helpers unless genuine topic noun + predicate.
    const TE_HELPER_STARTS: &[&str] = &[
        "いる",
        "いた",
        "います",
        "いました",
        "いない",
        "いません",
        "いなかった",
        "しまう",
        "しまった",
        "しまいます",
        "くる",
        "きた",
        "きます",
        "みる",
        "みた",
        "みます",
        "みたい",
        "おく",
        "おいた",
        "おきます",
        "いく",
        "いった",
        "いきます",
        "ください",
        "くれる",
        "くれた",
        "くれます",
        "あげる",
        "あげた",
        "あげます",
        "もらう",
        "もらった",
        "もらいます",
        "ほしい",
    ];
    let skip_bytes = after.len() - trimmed.len();
    let start_byte = after_byte + skip_bytes;
    if TE_HELPER_STARTS.iter().any(|h| trimmed.starts_with(h)) {
        // Allow e.g. 田中さんっている？ when it's a question with noun+さん/pronoun.
        let is_question = trimmed.contains('？') || trimmed.contains('?');
        let before = &plain_text[..after_byte - "って".len()];
        return is_question && (before.ends_with("さん") || before.ends_with('君'));
    }
    if let Some((idx, _)) = token_index_at_byte(tokens, start_byte) {
        let tok = &tokens[idx];
        if matches!(
            tok.pos.as_str(),
            "i-adj" | "na-adj" | "verb" | "adverb" | "noun" | "pronoun"
        ) {
            return true;
        }
    }
    // Shattered kana adjective/noun predicate after って (e.g. やさしい / たのしい / たいへん / たいせつ / すごい).
    let tchars: Vec<char> = trimmed.chars().take(6).collect();
    for len in 2..=tchars.len() {
        let pref: String = tchars[..len].iter().collect();
        if is_i_adjective_dict_form(&pref)
            || is_na_adjective_dict(&pref)
            || is_non_i_adj_word(&pref)
        {
            return true;
        }
    }
    looks_like_shii_i_adj_host_surface(trimmed)
}

/// Host-anchored 〜って (casual quoting, という-replacement, casual topic).
/// Rejects っ-verb て-forms (言って / 待って / 行って / 立って / 座って / やって /
/// 間に合って / 会って / がんばって / きって / おくって …), とっても, ずっと, やっぱり,
/// and standalone clause-initial 「だって、…」.
fn match_tte(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("って") else {
            continue;
        };
        let before = &plain_text[..i];
        if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, i) {
            let tok = &tokens[tok_idx];
            // A kana word ending in い/な/あ before って (せんせいって / さかなって / せまいって)
            // can get mis-segmented with a trailing verb token (いって / なって / あって).
            let fake_verb_tte_split = tok.pos == "verb"
                && tok.surface.ends_with("って")
                && tok_start < i
                && is_tte_split_of_non_verb_word(before);
            if !fake_verb_tte_split
                && (tok.pos == "verb"
                    || matches!(tok.pos.as_str(), "expression" | "conjunction" | "adverb"))
            {
                continue;
            }
            if !(before.ends_with('」') || before.ends_with('』'))
                && tok_idx > 0
                && !fake_verb_tte_split
                && tokens[tok_idx - 1].surface == "や"
            {
                continue;
            }
        }
        // Reject とっても.
        if before.ends_with('と') && after.starts_with('も') {
            continue;
        }
        // Reject godan う/つ/る っ-verb stems unless explicitly quoted 「...」/『...』.
        if is_godan_tsu_verb_before(tokens, before, i) {
            continue;
        }
        // 1. Casual quoting
        if tte_quote_after_ok(after) && tte_quote_before_ok(tokens, before, i) {
            return Some("〈tte〉".into());
        }
        // 2. Casual という-replacement before noun / 3. Casual topic marker
        let after_byte = i + "って".len();
        if tte_nominal_before_ok(tokens, before, i)
            && (tte_toiu_after_ok(tokens, plain_text, after_byte)
                || tte_topic_after_ok(tokens, plain_text, after_byte))
        {
            return Some("〈tte〉".into());
        }
    }
    None
}

const GARU_TAILS: &[&str] = &[
    "がっています",
    "がっている",
    "がっていました",
    "がっていた",
    "がっていません",
    "がっていない",
    "がっていなかった",
    "がってなかった",
    "がってる",
    "がってます",
    "がってた",
    "がってました",
    "がってない",
    "がってません",
    "がって",
    "がりました",
    "がります",
    "がりませんでした",
    "がりません",
    "がらなかった",
    "がらない",
    "がった",
    "がったら",
    "がる",
    "がれば",
];

const LEXICAL_GARU_VERBS: &[&str] = &[
    "上がる",
    "あがる",
    "下がる",
    "さがる",
    "曲がる",
    "まがる",
    "広がる",
    "ひろがる",
    "つながる",
    "繋がる",
    "転がる",
    "ころがる",
    "群がる",
    "むらがる",
    "跨がる",
    "またがる",
    "召し上がる",
    "出来上がる",
    "立ち上がる",
    "盛り上がる",
    "ぶら下がる",
    "引き下がる",
    "折れ曲がる",
    "塞がる",
    "ふさがる",
    "尖がる",
    "とがる",
];

fn is_rejected_garu_stem(stem: &str) -> bool {
    matches!(
        stem,
        "広" | "ひろ"
            | "上"
            | "あ"
            | "下"
            | "さ"
            | "曲"
            | "ま"
            | "つな"
            | "繋"
            | "転"
            | "ころ"
            | "群"
            | "むら"
            | "跨"
            | "また"
            | "塞"
            | "ふさ"
            | "尖"
            | "と"
            | "気"
            | "き"
    )
}

fn is_valid_garu_masu_stem(v_stem: &str) -> bool {
    let chars: Vec<char> = v_stem.chars().collect();
    if chars.is_empty() {
        return false;
    }
    for len in 1..=6.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if cand == "来" {
            return true;
        }
        let boundary_ok = if chars.len() > len {
            let prev = chars[chars.len() - len - 1];
            !is_hiragana(prev)
                || matches!(prev, 'を' | 'が' | 'は' | 'に' | 'へ' | 'で' | 'と' | 'も')
        } else {
            true
        };
        if cand == "き" && boundary_ok {
            return true;
        }
        if cand == "し" {
            if boundary_ok {
                return true;
            }
            // Allow SuruNoun + し (e.g. 勉強し), but reject i-adj しい stems.
            if chars.len() >= 2 && is_kanji(chars[chars.len() - 2]) {
                return true;
            }
        }
        if is_ichidan_verb_dict(&format!("{cand}る"))
            && (len >= 2 || boundary_ok || matches!(cand.as_str(), "見" | "出" | "寝" | "着"))
        {
            return true;
        }
        if len >= 2
            && let Some(last) = cand.chars().last()
            && let Some(u) = godan_stem_to_u(last)
        {
            let stem_head: String = cand.chars().take(len - 1).collect();
            let dict = format!("{stem_head}{u}");
            if is_godan_verb_dict(&dict) {
                return true;
            }
        }
    }
    false
}

fn is_valid_garu_adj_stem(before: &str) -> bool {
    const SAFE_IADJ_STEMS: &[&str] = &[
        "寒",
        "さむ",
        "暑",
        "あつ",
        "怖",
        "こわ",
        "痛",
        "いた",
        "嬉し",
        "うれし",
        "悲し",
        "かなし",
        "寂し",
        "さびし",
        "羨まし",
        "うらやまし",
        "恥ずかし",
        "はずかし",
        "眠",
        "ねむ",
        "欲し",
        "ほし",
        "重",
        "おも",
        "痒",
        "かゆ",
        "苦し",
        "くるし",
        "辛",
        "つら",
        "強",
        "つよ",
        "珍し",
        "めずらし",
        "面倒くさ",
        "めんどうくさ",
        "面白",
        "おもしろ",
        "可愛",
        "かわい",
        "ありがた",
    ];
    const SAFE_NAADJ_STEMS: &[&str] = &[
        "嫌",
        "いや",
        "残念",
        "ざんねん",
        "不思議",
        "ふしぎ",
        "得意",
        "とくい",
        "苦手",
        "にがて",
        "面倒",
        "めんどう",
    ];
    if SAFE_IADJ_STEMS.iter().any(|s| before.ends_with(s))
        || SAFE_NAADJ_STEMS.iter().any(|s| before.ends_with(s))
    {
        return true;
    }
    let chars: Vec<char> = before.chars().collect();
    for len in 1..=6.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if is_rejected_garu_stem(&cand) {
            continue;
        }
        let is_kanji_single =
            len == 1 && chars[chars.len() - 1] != '気' && is_kanji(chars[chars.len() - 1]);
        if (len >= 2 || is_kanji_single)
            && (is_i_adjective_dict_form(&format!("{cand}い")) || is_na_adjective_dict(&cand))
        {
            return true;
        }
    }
    false
}

/// Host-anchored 〜がる / 〜たがる (V-masu-stem + たがる, い-adj / な-adj stem + がる).
/// Rejects lexical -がる verbs (上がる / 下がる / 曲がる / 広がる / つながる / 転がる / 群がる / 跨がる).
fn match_garu(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if !GARU_TAILS.iter().any(|tail| rest.starts_with(tail)) {
            continue;
        }
        if let Some((tok_idx, _)) = token_index_at_byte(tokens, i)
            && LEXICAL_GARU_VERBS.contains(&tokens[tok_idx].lemma.as_str())
        {
            continue;
        }
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        if let Some(v_stem) = before.strip_suffix('た')
            && is_valid_garu_masu_stem(v_stem)
        {
            return Some("〈garu〉".into());
        }
        if is_valid_garu_adj_stem(before) {
            return Some("〈garu〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 16 part 1: 〈te-shimau〉 and 〈te-aru〉 host-anchored matchers
// ---------------------------------------------------------------------------

const UNIT16_CHAU_TAILS: &[&str] = &[
    "ちゃいませんでした",
    "ちゃいましょう",
    "ちゃいませんか",
    "ちゃわなかった",
    "ちゃいました",
    "ちゃいません",
    "ちゃわない",
    "ちゃったら",
    "ちゃいます",
    "ちゃった",
    "ちゃって",
    "ちゃえば",
    "ちゃおう",
    "ちゃう",
];

const UNIT16_JAU_TAILS: &[&str] = &[
    "じゃいませんでした",
    "じゃいましょう",
    "じゃいませんか",
    "じゃわなかった",
    "じゃいました",
    "じゃいません",
    "じゃわない",
    "じゃったら",
    "じゃいます",
    "じゃった",
    "じゃって",
    "じゃえば",
    "じゃおう",
    "じゃう",
];

const UNIT16_SHIMAU_SURFACES: &[&str] = &[
    "しまいます",
    "しまいません",
    "しまいませんか",
    "しまいませんでした",
    "しまいました",
    "しまいましょう",
    "しまいそう",
    "しまいそうだ",
    "しまいそうです",
    "しまわない",
    "しまわなかった",
    "しまったら",
    "しまった",
    "しまって",
    "しまえば",
    "しまおう",
    "しまう",
];

const UNIT16_EXTRA_UTSURU_STEMS: &[&str] = &["割", "貼", "仕舞", "分か", "わ", "は", "わか"];

const UNIT16_EXTRA_GODAN_DICTS: &[&str] = &[
    // ぐ-verbs (for negative 〜がない / onbin)
    "急ぐ",
    "いそぐ",
    "泳ぐ",
    "およぐ",
    "脱ぐ",
    "ぬぐ",
    "稼ぐ",
    "かせぐ",
    "騒ぐ",
    "さわぐ",
    "防ぐ",
    "ふせぐ",
    "繋ぐ",
    "つなぐ",
    "注ぐ",
    "そそぐ",
    "嗅ぐ",
    "研ぐ",
    "剥ぐ",
    "跨ぐ",
    "またぐ",
    "塞ぐ",
    "ふさぐ",
    "紡ぐ",
    "つむぐ",
    // ぶ/む/ぬ-verbs (for negative 〜ばない/まない/なない / onbin)
    "呼ぶ",
    "よぶ",
    "頼む",
    "たのむ",
    "死ぬ",
    "しぬ",
    "遊ぶ",
    "あそぶ",
    "飲む",
    "のむ",
    "読む",
    "よむ",
    "選ぶ",
    "えらぶ",
    "住む",
    "すむ",
    "進む",
    "すすむ",
    "休む",
    "やすむ",
    "飛ぶ",
    "とぶ",
    "運ぶ",
    "はこぶ",
    "並ぶ",
    "ならぶ",
    "結ぶ",
    "むすぶ",
    "積む",
    "つむ",
    "組む",
    "くむ",
    "踏む",
    "ふむ",
    "噛む",
    "かむ",
    "込む",
    "こむ",
    "摘む",
    "つむ",
    "汲む",
    "くむ",
    "富む",
    "とむ",
    "好む",
    "このむ",
    "望む",
    "のぞむ",
    "楽しむ",
    "たのしむ",
    "悲しむ",
    "かなしむ",
    "苦しむ",
    "くるしむ",
    "包む",
    "つつむ",
    "盗む",
    "ぬすむ",
    "沈む",
    "しずむ",
    "恨む",
    "うらむ",
    "叫ぶ",
    "さけぶ",
    "喜ぶ",
    "よろこぶ",
    "転ぶ",
    "ころぶ",
    "学ぶ",
    "まなぶ",
];

fn is_unit16_godan_dict(dict: &str) -> bool {
    is_godan_verb_dict(dict) || UNIT16_EXTRA_GODAN_DICTS.contains(&dict)
}

const UNIT16_EXTRA_KU_ONBIN_STEMS: &[&str] = &[
    "焼い",
    "吹い",
    "弾い",
    "続い",
    "届い",
    "抜い",
    "乾い",
    "渇い",
    "輝い",
    "叩い",
    "磨い",
    "抱い",
    "向い",
    "動い",
    "驚い",
    "築い",
    "気づい",
    "気付い",
    "やい",
    "ふい",
    "ひい",
    "つづい",
    "とどい",
    "ぬい",
    "かわい",
];

const UNIT16_EXTRA_GU_ONBIN_STEMS: &[&str] = &[
    "急い",
    "稼い",
    "騒い",
    "防い",
    "繋い",
    "注い",
    "嗅い",
    "研い",
    "剥い",
    "跨い",
    "塞い",
    "紡い",
    "いそい",
    "かせい",
    "さわい",
    "ふせい",
    "つない",
    "そそい",
];

const UNIT16_EXTRA_ICHIDAN_STEMS: &[&str] = &[
    "付け",
    "つけ",
    "立て",
    "たて",
    "捨て",
    "すて",
    "当て",
    "あて",
    "育て",
    "そだて",
    "混ぜ",
    "まぜ",
    "載せ",
    "のせ",
    "痩せ",
    "やせ",
    "逃げ",
    "にげ",
    "投げ",
    "なげ",
    "下げ",
    "さげ",
    "上げ",
    "あげ",
    "掛け",
    "かけ",
    "助け",
    "たすけ",
    "片付け",
    "かたづけ",
    "届け",
    "とどけ",
    "抜け",
    "ぬけ",
    "避け",
    "さけ",
    "溶け",
    "とけ",
    "焦げ",
    "こげ",
    "砕け",
    "くだけ",
    "締め",
    "しめ",
    "炒め",
    "いため",
    "温め",
    "あたため",
    "冷め",
    "さめ",
    "諦め",
    "あきらめ",
    "認め",
    "みとめ",
    "求め",
    "もとめ",
    "眺め",
    "ながめ",
    "勧め",
    "すすめ",
    "責め",
    "せめ",
    "褒め",
    "ほめ",
    "貯め",
    "ため",
    "溜め",
    "暴れ",
    "あばれ",
    "崩れ",
    "くずれ",
    "潰れ",
    "つぶれ",
    "溢れ",
    "あふれ",
    "揉め",
    "もめ",
    "歪め",
    "ゆがめ",
    "あけ",
    "おき",
    "かり",
    "あび",
    "おり",
    "でき",
    "出来",
    "足り",
    "たり",
    "信じ",
    "しんじ",
    "閉じ",
    "とじ",
    "過ぎ",
    "すぎ",
    "落ち",
    "おち",
    "生き",
    "いき",
    "感じ",
    "かんじ",
    "浴び",
    "借り",
    "起き",
    "生まれ",
    "うまれ",
    "別れ",
    "わかれ",
    "建て",
    "連れ",
    "つれ",
    "見",
    "寝",
    "着",
    "似",
    "煮",
];

const UNIT16_EXTRA_SU_STEMS: &[&str] = &[
    "冷やし",
    "ひやし",
    "なくし",
    "失くし",
    "押し",
    "おし",
    "起こし",
    "おこし",
    "回し",
    "まわし",
    "殺し",
    "ころし",
    "倒し",
    "たおし",
    "汚し",
    "よごし",
    "濡らし",
    "ぬらし",
    "乾かし",
    "かわかし",
    "燃やし",
    "もやし",
    "外し",
    "はずし",
    "崩し",
    "くずし",
    "潰し",
    "つぶし",
    "散らかし",
    "ちらかし",
    "隠し",
    "かくし",
    "引っ越し",
    "ひっこし",
    "騙し",
    "だまし",
    "渡し",
    "わたし",
];

const UNIT16_EXTRA_N_ONBIN_STEMS: &[&str] = &[
    "つん",
    "くん",
    "むすん",
    "とん",
    "やすん",
    "すん",
    "こん",
    "ふん",
    "かん",
];

const UNIT16_INTRANSITIVE_LEMMAS: &[&str] = &[
    "開く",
    "あく",
    "閉まる",
    "しまる",
    "付く",
    "つく",
    "着く",
    "消える",
    "きえる",
    "始まる",
    "はじまる",
    "壊れる",
    "こわれる",
    "落ちる",
    "おちる",
    "入る",
    "はいる",
    "出る",
    "でる",
    "冷える",
    "ひえる",
    "並ぶ",
    "ならぶ",
];

const UNIT16_INTRANSITIVE_TE_PREFIXES: &[&str] = &[
    "開いて",
    "あいて",
    "閉まって",
    "ついて",
    "付いて",
    "消えて",
    "きえて",
    "始まって",
    "はじまって",
    "壊れて",
    "こわれて",
    "落ちて",
    "おちて",
    "入って",
    "はいって",
    "出て",
    "冷えて",
    "ひえて",
    "並んで",
    "ならんで",
];

fn is_unit16_utsuru_stem(stem: &str) -> bool {
    !stem.is_empty() && (UNIT16_EXTRA_UTSURU_STEMS.contains(&stem) || is_godan_utsuru_stem(stem))
}

fn is_unit16_gu_onbin_before_i(before_i: &str) -> bool {
    if before_i.is_empty() {
        return false;
    }
    let chars: Vec<char> = before_i.chars().collect();
    for len in 1..=5.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if is_unit16_godan_dict(&format!("{cand}ぐ")) {
            return true;
        }
        let with_i = format!("{cand}い");
        if UNIT16_EXTRA_GU_ONBIN_STEMS.contains(&with_i.as_str()) {
            return true;
        }
    }
    false
}

fn is_unit16_ku_onbin_before_i(before_i: &str) -> bool {
    if before_i.is_empty() {
        return false;
    }
    let chars: Vec<char> = before_i.chars().collect();
    for len in 1..=5.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if is_godan_verb_dict(&format!("{cand}く")) {
            return true;
        }
        let with_i = format!("{cand}い");
        if UNIT16_EXTRA_KU_ONBIN_STEMS.contains(&with_i.as_str()) {
            return true;
        }
    }
    false
}

fn is_unit16_kana_n_onbin(tokens: &[AnalyzedToken], frag_idx: usize) -> bool {
    if frag_idx == 0 || tokens[frag_idx].surface != "ん" {
        return false;
    }
    if is_known_kana_onbin_stem(tokens, frag_idx) {
        return true;
    }
    for n in 1..=4.min(frag_idx) {
        let mut s = String::new();
        for t in &tokens[frag_idx - n..frag_idx] {
            s.push_str(&t.surface);
        }
        let head_idx = frag_idx - n;
        let single_kana_ok = s.chars().count() > 1
            || s.chars().all(is_kanji)
            || head_idx == 0
            || tokens[head_idx - 1].pos == "punctuation"
            || matches!(
                tokens[head_idx - 1].surface.as_str(),
                "は" | "が" | "を" | "に" | "へ" | "で" | "と" | "も"
            );
        if single_kana_ok
            && ['む', 'ぶ', 'ぬ']
                .iter()
                .any(|u| is_unit16_godan_dict(&format!("{s}{u}")))
        {
            return true;
        }
        let with_n = format!("{s}ん");
        if UNIT16_EXTRA_N_ONBIN_STEMS.contains(&with_n.as_str()) {
            // Avoid honorific くん after a person/kanji noun (田中くん).
            if with_n == "くん"
                && head_idx > 0
                && matches!(tokens[head_idx - 1].pos.as_str(), "noun" | "pronoun")
            {
                continue;
            }
            return true;
        }
    }
    false
}

fn is_unit16_verb_te_or_de_host(tokens: &[AnalyzedToken], host_idx: usize) -> bool {
    let tok = &tokens[host_idx];
    let ends_te = tok.surface.ends_with('て');
    let ends_de = tok.surface.ends_with('で');
    if !ends_te && !ends_de {
        return false;
    }
    // Reject negative V-なくて / V-ないで (e.g. 食べなくて / 食べないで).
    if tok.surface.ends_with("なくて") || is_negative_te_de_host(tokens, host_idx) {
        return false;
    }
    if tok.pos == "verb" {
        return true;
    }
    if tok.surface == "で" && host_idx > 0 {
        let frag = &tokens[host_idx - 1];
        if frag.surface == "ん" {
            if frag_idx_kanji_or_verb(tokens, host_idx - 1)
                || is_unit16_kana_n_onbin(tokens, host_idx - 1)
            {
                return true;
            }
            return false;
        }
        if frag.surface == "い" && host_idx >= 2 {
            let joined = joined_surface_before(tokens, host_idx - 1, 6);
            return is_unit16_gu_onbin_before_i(&joined);
        }
        return false;
    }
    if tok.surface == "て" && tok.pos != "particle" && tok.pos != "conjunction" && host_idx > 0 {
        if is_non_verb_te_word(tokens, host_idx) {
            return false;
        }
        let frag = &tokens[host_idx - 1];
        if frag.surface == "っ" {
            if host_idx < 2 {
                return false;
            }
            let prev = &tokens[host_idx - 2];
            if prev.pos == "noun" && !token_has_kanji(prev) && prev.surface.chars().count() >= 2 {
                return false;
            }
            let joined = joined_surface_before(tokens, host_idx - 1, 8);
            let jchars: Vec<char> = joined.chars().collect();
            if has_kanji_ending_godan_utsuru_stem(&jchars) {
                return true;
            }
            for len in 1..=6.min(jchars.len()) {
                let tail: String = jchars[jchars.len() - len..].iter().collect();
                if is_unit16_utsuru_stem(&tail) {
                    if len == 1
                        && let Some(&ch) = jchars.last()
                        && !is_kanji(ch)
                        && jchars.len() >= 2
                        && is_hiragana(jchars[jchars.len() - 2])
                        && !matches!(
                            jchars[jchars.len() - 2],
                            'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も' | 'の'
                        )
                    {
                        continue;
                    }
                    return true;
                }
            }
            if is_topic_quote_tte(tokens, host_idx) {
                return false;
            }
            return prev.pos == "verb" || token_has_kanji(prev);
        }
        if is_topic_quote_tte(tokens, host_idx) {
            return false;
        }
        if frag.surface == "い" {
            let joined = joined_surface_before(tokens, host_idx - 1, 6);
            return is_unit16_ku_onbin_before_i(&joined)
                || frag_idx_ichidan_i_before(tokens, host_idx - 1);
        }
        // Only genuine ichidan / suru / kuru stem kana before lone て (not と / か / ま).
        let ps = frag.surface.as_str();
        if token_has_kanji(frag)
            || matches!(
                ps,
                "え" | "け"
                    | "げ"
                    | "せ"
                    | "ぜ"
                    | "て"
                    | "で"
                    | "ね"
                    | "へ"
                    | "べ"
                    | "め"
                    | "れ"
                    | "い"
                    | "き"
                    | "ぎ"
                    | "し"
                    | "じ"
                    | "ち"
                    | "に"
                    | "び"
                    | "み"
                    | "り"
            )
        {
            return true;
        }
    }
    false
}

fn frag_idx_kanji_or_verb(tokens: &[AnalyzedToken], frag_idx: usize) -> bool {
    frag_idx > 0 && (tokens[frag_idx - 1].pos == "verb" || token_has_kanji(&tokens[frag_idx - 1]))
}

fn frag_idx_ichidan_i_before(tokens: &[AnalyzedToken], frag_idx: usize) -> bool {
    if tokens[frag_idx].surface != "い" {
        return false;
    }
    if frag_idx == 0 {
        return true;
    }
    let prev = &tokens[frag_idx - 1];
    matches!(prev.pos.as_str(), "particle" | "punctuation")
        || prev
            .surface
            .chars()
            .next_back()
            .is_some_and(|c| !is_hiragana(c) && !is_kanji(c))
}

fn is_unit16_godan_causative_or_passive_e_stem(cand: &str) -> bool {
    // e.g. 終わらせ (終わる), 行かせ (行く), 食べさせ (食べる), 食べられ (食べる)
    if let Some(stem) = cand
        .strip_suffix("させ")
        .or_else(|| cand.strip_suffix("られ"))
        && !stem.is_empty()
    {
        return is_ichidan_verb_dict(&format!("{stem}る"))
            || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&stem);
    }
    if let Some(stem_a) = cand.strip_suffix('せ').or_else(|| cand.strip_suffix('れ'))
        && let Some(last_a) = stem_a.chars().next_back()
    {
        let head = &stem_a[..stem_a.len() - last_a.len_utf8()];
        let u = match last_a {
            'わ' => Some('う'),
            'か' => Some('く'),
            'が' => Some('ぐ'),
            'さ' => Some('す'),
            'た' => Some('つ'),
            'な' => Some('ぬ'),
            'ば' => Some('ぶ'),
            'ま' => Some('む'),
            'ら' => Some('る'),
            _ => None,
        };
        if let Some(u_ch) = u {
            let dict = format!("{head}{u_ch}");
            if is_godan_verb_dict(&dict) {
                return true;
            }
        }
    }
    false
}

fn is_unit16_chau_token_boundary_ok(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    at: usize,
    tail: &str,
) -> bool {
    if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, at)
        && tok_start < at
        && tokens[tok_idx].pos != "verb"
    {
        return false;
    }
    let end_at = at + tail.len();
    let after = &plain_text[end_at..];
    if after.is_empty() {
        return true;
    }
    let first = after.chars().next().unwrap();
    if is_jp_punctuation(first) || first.is_whitespace() {
        return true;
    }
    if matches!(tail, "ちゃう" | "じゃう") {
        // Reject mid-word collisions like めっちゃうまい / おちゃうけ / かぼちゃうまい.
        if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, end_at - 'う'.len_utf8())
            && tok_start == end_at - 'う'.len_utf8()
            && tokens[tok_idx].surface.chars().count() >= 2
            && tokens[tok_idx].pos != "verb"
        {
            return false;
        }
        return matches!(
            first,
            'よ' | 'ね'
                | 'わ'
                | 'な'
                | 'か'
                | 'さ'
                | 'ぞ'
                | 'ぜ'
                | 'の'
                | 'ん'
                | 'と'
                | 'が'
                | 'し'
        ) || after.starts_with("から")
            || after.starts_with("けど")
            || after.starts_with("けれど")
            || after.starts_with("って")
            || after.starts_with("のに")
            || after.starts_with("ので")
            || after.starts_with("なら")
            || after.starts_with("かも")
            || after.starts_with("はず")
            || after.starts_with("そう")
            || after.starts_with("よう")
            || after.starts_with("みたい")
            || after.starts_with("らしい")
            || after.starts_with("ばかり")
            || after.starts_with("だけ")
            || after.starts_with("まで")
            || after.starts_with("ため")
            || after.starts_with("もの")
            || after.starts_with("もん");
    }
    true
}

fn is_unit16_valid_jau_stem(before: &str) -> bool {
    let chars: Vec<char> = before.chars().collect();
    let Some(&last) = chars.last() else {
        return false;
    };
    if last == 'ん' {
        let before_n = &before[..before.len() - 'ん'.len_utf8()];
        if before_n.is_empty() {
            return false;
        }
        let n_chars: Vec<char> = before_n.chars().collect();
        if n_chars.last().is_some_and(|c| is_kanji(*c)) {
            return true;
        }
        for len in 1..=5.min(n_chars.len()) {
            let cand: String = n_chars[n_chars.len() - len..].iter().collect();
            if ['む', 'ぶ', 'ぬ']
                .iter()
                .any(|u| is_godan_verb_dict(&format!("{cand}{u}")))
            {
                return true;
            }
            let with_n = format!("{cand}ん");
            if matches!(
                with_n.as_str(),
                "よん"
                    | "のん"
                    | "あそん"
                    | "たのん"
                    | "はこん"
                    | "しん"
                    | "よろこん"
                    | "ころん"
                    | "えらん"
                    | "つつん"
                    | "やん"
                    | "つん"
                    | "むすん"
                    | "とん"
                    | "やすん"
                    | "すん"
                    | "こん"
                    | "ふん"
                    | "かん"
            ) {
                return len >= 2
                    || n_chars.len() == 1
                    || !is_hiragana(n_chars[n_chars.len() - 2])
                    || matches!(
                        n_chars[n_chars.len() - 2],
                        'を' | 'が' | 'は' | 'に' | 'で' | 'と' | 'も'
                    );
            }
        }
        return false;
    }
    if last == 'い' {
        let before_i = &before[..before.len() - 'い'.len_utf8()];
        return is_unit16_gu_onbin_before_i(before_i);
    }
    false
}

fn is_unit16_valid_chau_stem(before: &str, tokens: &[AnalyzedToken], at: usize) -> bool {
    let chars: Vec<char> = before.chars().collect();
    let Some(&last) = chars.last() else {
        return false;
    };

    // 1. Godan う/つ/る + 行く sokuon stem ending in っ
    if last == 'っ' {
        let before_tsu = &before[..before.len() - 'っ'.len_utf8()];
        if before_tsu.is_empty() {
            return false;
        }
        let tchars: Vec<char> = before_tsu.chars().collect();
        if tchars.last().is_some_and(|c| is_kanji(*c)) {
            // Reject noun/non-verb kanji before っ if any? Wait: 買っ, 言っ, 割っ, 貼っ, 行っ, 待っ, 立っ, 持っ, 作っ, 帰っ.
            return before_tsu.ends_with('行')
                || has_kanji_ending_godan_utsuru_stem(&tchars)
                || tchars
                    .last()
                    .is_some_and(|c| UNIT16_EXTRA_UTSURU_STEMS.contains(&c.to_string().as_str()));
        }
        let hira_start = tchars
            .iter()
            .rposition(|c| !is_hiragana(*c))
            .map_or(0, |p| p + 1);
        let hira = &tchars[hira_start..];
        if hira.is_empty() {
            return false;
        }
        // Check kanji+okurigana stem (e.g. 終わっ, 始まっ, 頑張っ, 伝わっ)
        if hira_start > 0 && hira.len() <= 4 {
            let hira_str: String = hira.iter().collect();
            for kcount in 1..=2.min(hira_start) {
                let kslice = &tchars[hira_start - kcount..hira_start];
                if kslice.iter().all(|c| is_kanji(*c)) {
                    let stem = format!("{}{}", kslice.iter().collect::<String>(), hira_str);
                    if is_unit16_utsuru_stem(&stem) {
                        return true;
                    }
                }
            }
        }
        let non_verb_len = longest_non_verb_kana_word_len(hira);
        for len in (2..=6.min(hira.len())).rev() {
            if len <= non_verb_len {
                continue;
            }
            let cand: String = hira[hira.len() - len..].iter().collect();
            if is_unit16_utsuru_stem(&cand) || cand == "い" {
                return true;
            }
        }
        if hira.len() == 1 || (non_verb_len == 0 && !is_hiragana(tchars[tchars.len() - 2])) {
            let single = hira[hira.len() - 1];
            if single == 'い' || is_unit16_utsuru_stem(&single.to_string()) {
                return true;
            }
        }
        // Single-char kana stem right after a particle / て / で (e.g. これやっちゃう / 持って行っちゃう / てやっ).
        let single = hira[hira.len() - 1];
        if hira.len() >= 2
            && (single == 'い' || is_unit16_utsuru_stem(&single.to_string()))
            && matches!(
                hira[hira.len() - 2],
                'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も' | 'の' | 'て'
            )
            && non_verb_len == 0
        {
            return true;
        }
        return false;
    }

    // 2. Godan く onbin stem ending in い (書い, 聞い, 歩い) or ichidan いる
    if last == 'い' {
        let before_i = &before[..before.len() - 'い'.len_utf8()];
        if is_unit16_ku_onbin_before_i(before_i) {
            return true;
        }
        for len in 1..=5.min(chars.len()) {
            let cand: String = chars[chars.len() - len..].iter().collect();
            if cand == "い" {
                let boundary = chars.len() == 1
                    || (!is_hiragana(chars[chars.len() - 2]) && !is_kanji(chars[chars.len() - 2]))
                    || matches!(
                        chars[chars.len() - 2],
                        'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も' | 'て'
                    );
                if boundary {
                    return true;
                }
            } else if is_ichidan_verb_dict(&format!("{cand}る")) {
                return true;
            }
        }
        return false;
    }

    // 3. Godan す or irregular する stem ending in し
    if last == 'し' {
        for len in 1..=6.min(chars.len()) {
            let cand: String = chars[chars.len() - len..].iter().collect();
            if cand == "し" {
                if let Some((prev_idx, _)) = token_index_at_byte(tokens, at - 'し'.len_utf8())
                    && prev_idx > 0
                {
                    let prev = &tokens[prev_idx - 1];
                    if lexicon_has_kind(&prev.surface, WordKind::SuruNoun)
                        || (prev.surface.chars().count() >= 2 && prev.surface.chars().all(is_kanji))
                        || matches!(
                            prev.pos.as_str(),
                            "particle" | "pronoun" | "adverb" | "punctuation"
                        )
                        || prev
                            .surface
                            .chars()
                            .next_back()
                            .is_some_and(|c| !is_hiragana(c) && !is_kanji(c))
                    {
                        return true;
                    }
                }
                if chars.len() == 1
                    || (!is_hiragana(chars[chars.len() - 2]) && !is_kanji(chars[chars.len() - 2]))
                    || matches!(
                        chars[chars.len() - 2],
                        'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も'
                    )
                {
                    return true;
                }
            }
            if cand
                .strip_suffix('し')
                .is_some_and(|stem| !stem.is_empty() && is_godan_verb_dict(&format!("{stem}す")))
                || UNIT16_EXTRA_SU_STEMS.contains(&cand.as_str())
            {
                return true;
            }
        }
        return false;
    }

    // 4. 来る (来 / き) and ichidan stems (忘れ, 食べ, 起き, 見, 寝, 着, 終わらせ, …)
    if last == '来' {
        return true;
    }
    if last == 'き'
        && (chars.len() == 1
            || (!is_hiragana(chars[chars.len() - 2]) && !is_kanji(chars[chars.len() - 2]))
            || matches!(
                chars[chars.len() - 2],
                'は' | 'が' | 'を' | 'に' | 'で' | 'へ' | 'と' | 'も' | 'て'
            ))
    {
        return true;
    }
    for len in 1..=6.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if (len >= 2 || is_kanji(chars[chars.len() - 1]))
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str())
                || is_unit16_godan_causative_or_passive_e_stem(&cand))
        {
            return true;
        }
    }
    false
}

/// Host-anchored 〜てしまう / 〜でしまう / 〜ちゃう / 〜じゃう.
/// Rejects bare ちゃう/じゃう/しまった, lexical ちゃん/お茶/おもちゃ/かぼちゃ/めっちゃ/じゃんけん/んじゃ.
fn match_te_shimau(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // 1. Standard V-て/で + しまう family (including shattered しまいそう/そうだ/そうです).
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_unit16_verb_te_or_de_host(tokens, idx - 1) {
            continue;
        }
        if tok.lemma == "しまう" && UNIT16_SHIMAU_SURFACES.contains(&tok.surface.as_str()) {
            return Some("〈te-shimau〉".into());
        }
        let tail_joined: String = tokens[idx..]
            .iter()
            .take(6)
            .map(|t| t.surface.as_str())
            .collect();
        if tail_joined.starts_with("しまいそう") {
            return Some("〈te-shimau〉".into());
        }
    }

    // 2. Casual contractions V-ちゃう / V-じゃう family
    for (at, _) in plain_text.char_indices() {
        let rest = &plain_text[at..];
        let before = &plain_text[..at];
        if before.is_empty() {
            continue;
        }
        if let Some(tail) = UNIT16_JAU_TAILS.iter().find(|t| rest.starts_with(**t))
            && is_unit16_chau_token_boundary_ok(tokens, plain_text, at, tail)
            && is_unit16_valid_jau_stem(before)
        {
            return Some("〈te-shimau〉".into());
        }
        if let Some(tail) = UNIT16_CHAU_TAILS.iter().find(|t| rest.starts_with(**t))
            && is_unit16_chau_token_boundary_ok(tokens, plain_text, at, tail)
            && is_unit16_valid_chau_stem(before, tokens, at)
        {
            return Some("〈te-shimau〉".into());
        }
    }
    None
}

fn is_unit16_intransitive_te_aru_host(tokens: &[AnalyzedToken], host_idx: usize) -> bool {
    let host = &tokens[host_idx];
    if UNIT16_INTRANSITIVE_LEMMAS.contains(&host.lemma.as_str()) {
        return true;
    }
    // Hiragana でて ("出る") only counts at a word/particle boundary, never inside ゆでて/茹でて/撫でて.
    if host_idx >= 1
        && host.surface == "て"
        && tokens[host_idx - 1].surface == "で"
        && (host_idx == 1
            || matches!(
                tokens[host_idx - 2].pos.as_str(),
                "punctuation" | "conjunction"
            )
            || matches!(
                tokens[host_idx - 2].surface.as_str(),
                "は" | "が" | "を" | "に" | "へ" | "と" | "も" | "から" | "まで" | "より"
            )
            || tokens[host_idx - 2]
                .surface
                .chars()
                .next_back()
                .is_some_and(|c| !is_hiragana(c) && !is_kanji(c)))
    {
        return true;
    }
    let joined = joined_surface_before(tokens, host_idx + 1, 6);
    UNIT16_INTRANSITIVE_TE_PREFIXES
        .iter()
        .any(|p| joined.ends_with(p))
}

/// Host-anchored 〜てある / 〜である (transitive V-て/で + ある family).
/// Rejects copula/location である / であっても / ではありません, casual てない / てなかった
/// (ambiguous with ている negative), てないでください, ている negative, てありがとう, and intransitives.
fn match_te_aru(tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 {
            continue;
        }
        let is_aru = tok.lemma == "ある"
            && matches!(
                tok.surface.as_str(),
                "ある"
                    | "あります"
                    | "あった"
                    | "ありました"
                    | "ありません"
                    | "ありませんでした"
                    | "あって"
            );
        if !is_aru {
            continue;
        }
        if tokens
            .get(idx + 1)
            .is_some_and(|n| matches!(n.surface.as_str(), "く" | "き" | "け" | "か" | "こ"))
        {
            continue;
        }
        let host_idx = idx - 1;
        if is_unit16_intransitive_te_aru_host(tokens, host_idx) {
            continue;
        }
        if is_unit16_verb_te_or_de_host(tokens, host_idx) {
            return Some("〈te-aru〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 16 part 2: 〈tokoro-da〉, 〈ta-bakari〉, 〈te-kuru-iku〉, 〈mama〉,
// 〈naide-without〉, and 〈fukugou-doushi〉 host-anchored matchers
// ---------------------------------------------------------------------------

const UNIT16_NON_VERB_TA_WORDS: &[&str] = &[
    "あした",
    "あなた",
    "うた",
    "また",
    "かた",
    "からだ",
    "なみだ",
    "ただ",
    "まだ",
    "だだ",
    "した",
    "きた",
];

const UNIT16_ICHIDAN_TE_DE_STEMS: &[&str] = &[
    "捨て",
    "すて",
    "立て",
    "たて",
    "建て",
    "たて",
    "育て",
    "そだて",
    "当て",
    "あて",
    "混ぜ",
    "まぜ",
    "撫で",
    "なで",
    "茹で",
    "ゆで",
    "果て",
    "はて",
    "慌て",
    "あわて",
    "で",
];

fn is_unit16_clean_kana_boundary(chars: &[char], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let prev = chars[idx - 1];
    !is_hiragana(prev)
        || matches!(
            prev,
            'は' | 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も' | 'の'
        )
}

fn is_unit16_verb_te_host_before(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    te_end_byte: usize,
) -> bool {
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, te_end_byte - 'て'.len_utf8())
        && is_unit16_verb_te_or_de_host(tokens, tok_idx)
    {
        return true;
    }
    let before_te_full = &plain_text[..te_end_byte];
    let Some(stem) = before_te_full
        .strip_suffix('て')
        .or_else(|| before_te_full.strip_suffix('で'))
    else {
        return false;
    };
    let is_de = before_te_full.ends_with('で');
    if stem.is_empty() || stem.ends_with("なく") || stem.ends_with("ない") || stem.ends_with('く')
    {
        return false;
    }
    if is_de {
        if let Some(before_n) = stem.strip_suffix('ん') {
            return !before_n.is_empty()
                && (before_n.chars().last().is_some_and(is_kanji)
                    || ['む', 'ぶ', 'ぬ'].iter().any(|u| {
                        let chars: Vec<char> = before_n.chars().collect();
                        (1..=4.min(chars.len())).any(|len| {
                            let cand: String = chars[chars.len() - len..].iter().collect();
                            let single_hiragana = len == 1 && !is_kanji(chars[chars.len() - 1]);
                            (!single_hiragana
                                || is_unit16_clean_kana_boundary(&chars, chars.len() - 1))
                                && is_unit16_godan_dict(&format!("{cand}{u}"))
                        })
                    }));
        }
        if let Some(before_i) = stem.strip_suffix('い') {
            return is_unit16_gu_onbin_before_i(before_i);
        }
        return UNIT16_ICHIDAN_TE_DE_STEMS
            .iter()
            .any(|s| s.ends_with('で') && before_te_full.ends_with(s));
    }
    if stem == "し" || stem.ends_with('し') {
        return true;
    }
    if let Some(before_tsu) = stem.strip_suffix('っ') {
        return !before_tsu.is_empty();
    }
    if let Some(before_i) = stem.strip_suffix('い') {
        return is_unit16_ku_onbin_before_i(before_i);
    }
    let chars: Vec<char> = stem.chars().collect();
    (1..=6.min(chars.len())).any(|len| {
        let cand: String = chars[chars.len() - len..].iter().collect();
        (len >= 2 || chars[chars.len() - 1] != 'い')
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str()))
    })
}

fn is_unit16_suru_stem_prefix(prev_kanji: &str) -> bool {
    let pchars: Vec<char> = prev_kanji.chars().collect();
    let kanji_tail = pchars.iter().rev().take_while(|c| is_kanji(**c)).count();
    kanji_tail >= 2
        || (1..=5.min(pchars.len())).any(|len| {
            let cand: String = pchars[pchars.len() - len..].iter().collect();
            lexicon_has_kind(&cand, WordKind::SuruNoun)
        })
}

fn is_unit16_iadj_katta_before(before_ka: &str) -> bool {
    if before_ka.ends_with('よ') || before_ka.ends_with('良') {
        return true;
    }
    let iadj_cand = format!("{before_ka}い");
    let hira: Vec<char> = iadj_cand
        .chars()
        .rev()
        .take_while(|c| is_hiragana(*c) && *c != 'を')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if hira.len() >= 3 && iadj_cand.ends_with("しい") {
        return true;
    }
    if (2..=6.min(hira.len())).any(|len| {
        let cand: String = hira[hira.len() - len..].iter().collect();
        let boundary_ok =
            len == hira.len() || is_unit16_clean_kana_boundary(&hira, hira.len() - len);
        boundary_ok
            && is_i_adjective_dict_form(&cand)
            && !is_na_adjective_dict(&cand)
            && !is_non_i_adj_word(&cand)
    }) {
        return true;
    }
    let chars: Vec<char> = iadj_cand.chars().collect();
    (2..=6.min(chars.len())).any(|len| {
        let start = chars.len() - len;
        let cand: String = chars[start..].iter().collect();
        cand.chars().any(is_kanji)
            && is_i_adjective_dict_form(&cand)
            && !is_na_adjective_dict(&cand)
            && !is_non_i_adj_word(&cand)
    })
}

/// Shared verifier for plain-past `Verb [た/だ]` hosts (excluding adjectives `かった`,
/// copula `だった`, desiderative/negative past, standalone `ある`/`いる`, and nouns
/// ending in `た` like `明日` / `歌` / `また` / `パスタ`).
fn is_unit16_verb_past_before(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    before_byte: usize,
    reject_aru_iru: bool,
) -> bool {
    if before_byte == 0 {
        return false;
    }
    let before = &plain_text[..before_byte];
    let Some(last_ch) = before.chars().next_back() else {
        return false;
    };
    if last_ch != 'た' && last_ch != 'だ' {
        return false;
    }
    if before.ends_with("ていた")
        || before.ends_with("でいた")
        || before.ends_with("なかった")
        || before.ends_with("たかった")
        || before.ends_with("くなかった")
    {
        return false;
    }

    if let Some((tok_idx, _)) = token_index_at_byte(tokens, before_byte - last_ch.len_utf8()) {
        let tok = &tokens[tok_idx];
        if tok.pos == "verb" {
            if tok.surface.ends_with("ました")
                || tok.surface.ends_with("でした")
                || tok.surface.ends_with("たかった")
                || tok.surface.ends_with("なかった")
                || tok
                    .glosses
                    .iter()
                    .any(|g| g.contains("desiderative") || g.contains("negative"))
            {
                return false;
            }
            if !tok.surface.chars().any(is_kanji)
                && let Some(before_ka) = before.strip_suffix("かった")
                && is_unit16_iadj_katta_before(before_ka)
            {
                return false;
            }
            if reject_aru_iru && matches!(tok.lemma.as_str(), "ある" | "いる") {
                return false;
            }
            return tok.surface.ends_with('た') || tok.surface.ends_with('だ');
        }
        if tok.surface != "だ"
            && matches!(
                tok.pos.as_str(),
                "i-adj"
                    | "na-adj"
                    | "noun"
                    | "pronoun"
                    | "adverb"
                    | "auxiliary"
                    | "particle"
                    | "conjunction"
                    | "expression"
                    | "punctuation"
            )
        {
            return false;
        }
    }

    // Shattered kana / unknown verb past fallback
    let chars: Vec<char> = before.chars().collect();
    let hira_start = chars
        .iter()
        .rposition(|c| !is_hiragana(*c))
        .map_or(0, |p| p + 1);
    let hira = &chars[hira_start..];
    let hira_str: String = hira.iter().collect();
    if UNIT16_NON_VERB_TA_WORDS
        .iter()
        .any(|w| hira_str == *w || (w.len() >= 6 && hira_str.ends_with(w)))
    {
        // Note: `した` and `きた` may still be `する` / `来る` past when preceded by suru-noun / て.
        if !before.ends_with("した") && !before.ends_with("きた") {
            return false;
        }
    }

    if let Some(prefix) = before.strip_suffix("した") {
        if before.ends_with("あした") {
            return false;
        }
        let pchars: Vec<char> = prefix.chars().collect();
        if prefix.is_empty()
            || matches!(
                pchars.last().copied(),
                Some('を' | 'が' | 'に' | 'も' | 'は' | 'で' | 'と')
            )
            || pchars
                .last()
                .is_some_and(|c| !is_hiragana(*c) && !is_kanji(*c))
        {
            return true;
        }
        for len in 1..=6.min(pchars.len()) {
            let cand: String = pchars[pchars.len() - len..].iter().collect();
            if lexicon_has_kind(&cand, WordKind::SuruNoun)
                || is_godan_verb_dict(&format!("{cand}す"))
                || UNIT16_EXTRA_SU_STEMS.contains(&format!("{cand}し").as_str())
            {
                return true;
            }
        }
        let kanji_tail_count = pchars.iter().rev().take_while(|c| is_kanji(**c)).count();
        return kanji_tail_count >= 2;
    }

    if let Some(prefix) = before.strip_suffix("きた") {
        if let Some(p_last) = prefix.chars().next_back() {
            if matches!(p_last, 'て' | 'で')
                && is_unit16_verb_te_host_before(tokens, plain_text, prefix.len())
            {
                return true;
            }
            if !is_hiragana(p_last) && !is_kanji(p_last)
                || matches!(
                    p_last,
                    'は' | 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も'
                )
                || prefix.ends_with("から")
                || prefix.ends_with("まで")
            {
                return true;
            }
        } else {
            return true;
        }
        // Check ichidan verb ending in き (おきた / できた / あきた) below.
    }

    if let Some(stem) = before.strip_suffix("った") {
        if before == "いった"
            || before.ends_with("行った")
            || before
                .strip_suffix("いった")
                .is_some_and(|p| p.chars().next_back().is_some_and(|c| !is_hiragana(c)))
        {
            return true;
        }
        let mut was_unclean_katta = false;
        if let Some(before_ka) = before.strip_suffix("かった") {
            // Pure kana かった (買った / 勝った) only at clean boundary; reject i-adj かった
            // while allowing non-adjective った stems like わかった / つかった / かかった.
            let bchars: Vec<char> = before_ka.chars().collect();
            if is_unit16_clean_kana_boundary(&bchars, bchars.len()) {
                return true;
            }
            if is_unit16_iadj_katta_before(before_ka) {
                return false;
            }
            was_unclean_katta = true;
        }
        if let Some(before_da) = before.strip_suffix("だった") {
            let dchars: Vec<char> = before_da.chars().collect();
            let d_hira_start = dchars
                .iter()
                .rposition(|c| !is_hiragana(*c))
                .map_or(0, |p| p + 1);
            let d_hira: String = dchars[d_hira_start..].iter().collect();
            return matches!(d_hira.as_str(), "そ" | "め")
                || before_da.ends_with("育")
                || before_da.ends_with("目立")
                || before_da.ends_with("旅立");
        }
        let schars: Vec<char> = stem.chars().collect();
        if schars.last().is_some_and(|c| is_kanji(*c)) {
            return has_kanji_ending_godan_utsuru_stem(&schars)
                || is_unit16_utsuru_stem(&schars.last().unwrap().to_string());
        }
        let shira_start = schars
            .iter()
            .rposition(|c| !is_hiragana(*c))
            .map_or(0, |p| p + 1);
        let shira = &schars[shira_start..];
        if shira_start > 0 && shira.len() <= 4 {
            let s_str: String = shira.iter().collect();
            for kcount in 1..=2.min(shira_start) {
                let kslice = &schars[shira_start - kcount..shira_start];
                if kslice.iter().all(|c| is_kanji(*c)) {
                    let cand = format!("{}{}", kslice.iter().collect::<String>(), s_str);
                    if is_unit16_utsuru_stem(&cand) {
                        return true;
                    }
                }
            }
        }
        for len in (1..=5.min(shira.len())).rev() {
            if len == 1 && !is_unit16_clean_kana_boundary(shira, shira.len() - 1) {
                continue;
            }
            if was_unclean_katta && !is_unit16_clean_kana_boundary(shira, shira.len() - len) {
                let prefix: String = shira[..shira.len() - len].iter().collect();
                if !["よく", "もう", "すぐ", "やっと", "ぜんぜん", "まったく"]
                    .iter()
                    .any(|adv| prefix.ends_with(adv))
                {
                    continue;
                }
            }
            let cand: String = shira[shira.len() - len..].iter().collect();
            if reject_aru_iru && cand == "あ" {
                continue;
            }
            if is_unit16_utsuru_stem(&cand) {
                return true;
            }
        }
        return false;
    }

    if let Some(stem) = before.strip_suffix("んだ") {
        let schars: Vec<char> = stem.chars().collect();
        if schars.is_empty() {
            return false;
        }
        if schars.last().is_some_and(|c| is_kanji(*c)) {
            return true;
        }
        for len in 1..=5.min(schars.len()) {
            let cand: String = schars[schars.len() - len..].iter().collect();
            let single_hiragana = len == 1 && !is_kanji(schars[schars.len() - 1]);
            if (!single_hiragana || is_unit16_clean_kana_boundary(&schars, schars.len() - 1))
                && ['む', 'ぶ', 'ぬ']
                    .iter()
                    .any(|u| is_unit16_godan_dict(&format!("{cand}{u}")))
            {
                return true;
            }
            let with_n = format!("{cand}ん");
            if UNIT16_EXTRA_N_ONBIN_STEMS.contains(&with_n.as_str())
                || matches!(
                    with_n.as_str(),
                    "のん" | "よん" | "あそん" | "たのん" | "はこん" | "えらん" | "しん"
                )
            {
                return true;
            }
        }
        return false;
    }

    if let Some(stem) = before.strip_suffix("いた") {
        return is_unit16_ku_onbin_before_i(stem);
    }

    if let Some(stem) = before.strip_suffix("いだ") {
        return is_unit16_gu_onbin_before_i(stem);
    }

    if let Some(stem) = before.strip_suffix('た') {
        if stem.is_empty()
            || stem.ends_with('っ')
            || stem.ends_with('ん')
            || stem.ends_with('く')
            || stem.ends_with('だ')
        {
            return false;
        }
        if stem.ends_with("て") && !UNIT16_ICHIDAN_TE_DE_STEMS.iter().any(|s| stem.ends_with(s)) {
            return false;
        }
        let schars: Vec<char> = stem.chars().collect();
        for len in 1..=6.min(schars.len()) {
            let cand: String = schars[schars.len() - len..].iter().collect();
            if reject_aru_iru && cand == "い" {
                continue;
            }
            if (len >= 2
                || is_unit16_clean_kana_boundary(&schars, schars.len() - 1)
                || is_kanji(schars[schars.len() - 1]))
                && (is_ichidan_verb_dict(&format!("{cand}る"))
                    || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str()))
            {
                return true;
            }
        }
    }
    false
}

/// Shared verifier for plain-negative `Verb [ない]` hosts (used by `〈mama〉` and
/// `〈naide-without〉`). Rejects `じゃない` / `ではない`, `くない` (`i-adj` / `たくない`),
/// particle+`ない`, and lexical `い`-adjectives ending in `ない` (`少ない` / `危ない` / `汚い`).
fn is_unit16_verb_nai_before(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    nai_start_byte: usize,
) -> bool {
    let before = &plain_text[..nai_start_byte];
    if before.is_empty()
        || before.ends_with('く')
        || before.ends_with("じゃ")
        || before.ends_with("では")
    {
        return false;
    }

    // Reject lexical い-adjectives ending in ない (e.g. 少ない / 汚い / 危ない / 幼い / 切ない).
    let with_nai = &plain_text[..nai_start_byte + "ない".len()];
    let wchars: Vec<char> = with_nai.chars().collect();
    for len in 3..=6.min(wchars.len()) {
        let cand: String = wchars[wchars.len() - len..].iter().collect();
        if is_i_adjective_dict_form(&cand) {
            return false;
        }
    }

    if let Some((tok_idx, _)) = token_index_at_byte(tokens, nai_start_byte) {
        let tok = &tokens[tok_idx];
        if tok.pos == "verb" {
            if let Some(stem_tok) = tok.surface.strip_suffix("ない")
                && stem_tok.chars().count() == 1
                && stem_tok.chars().all(is_hiragana)
                && let Some(prev_kanji) = before.strip_suffix(stem_tok)
                && prev_kanji.chars().next_back().is_some_and(is_kanji)
                && !(stem_tok == "し"
                    && tok.lemma == "する"
                    && is_unit16_suru_stem_prefix(prev_kanji))
            {
                return false;
            }
            return tok.surface.ends_with("ない")
                && !tok.surface.ends_with("くない")
                && !tok.glosses.iter().any(|g| g.contains("desiderative"));
        }
        if tok.surface != "ない" && matches!(tok.pos.as_str(), "i-adj" | "auxiliary") {
            return false;
        }
    }

    // Reject particle + ない (note: が can also be godan ぐ negative stem like 防がない/泳がない).
    if before.chars().next_back().is_some_and(|c| {
        matches!(
            c,
            'は' | 'も' | 'を' | 'に' | 'へ' | 'と' | 'で' | 'や' | 'の'
        )
    }) {
        return false;
    }

    let bchars: Vec<char> = before.chars().collect();
    let last = *bchars.last().unwrap();
    if last == 'し' {
        let before_shi = &before[..before.len() - 'し'.len_utf8()];
        if before_shi.is_empty()
            || before_shi.chars().next_back().is_some_and(|c| {
                !is_hiragana(c) || matches!(c, 'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'も')
            })
        {
            return true;
        }
        let ps: Vec<char> = before_shi.chars().collect();
        if (1..=5.min(ps.len())).any(|len| {
            let cand: String = ps[ps.len() - len..].iter().collect();
            lexicon_has_kind(&cand, WordKind::SuruNoun)
        }) {
            return true;
        }
    }
    if last == '来' {
        return true;
    }
    if last == 'こ'
        && (is_unit16_clean_kana_boundary(&bchars, bchars.len() - 1)
            || before
                .strip_suffix('こ')
                .is_some_and(|p| p.ends_with('て') || p.ends_with('で')))
    {
        return true;
    }

    // Godan a-row + ない
    let a_to_u = [
        ('わ', 'う'),
        ('か', 'く'),
        ('が', 'ぐ'),
        ('さ', 'す'),
        ('た', 'つ'),
        ('な', 'ぬ'),
        ('ば', 'ぶ'),
        ('ま', 'む'),
        ('ら', 'る'),
    ];
    if let Some((_, u)) = a_to_u.iter().find(|(a, _)| *a == last) {
        let stem_head = &before[..before.len() - last.len_utf8()];
        let hchars: Vec<char> = stem_head.chars().collect();
        for len in 1..=5.min(hchars.len()) {
            let cand: String = hchars[hchars.len() - len..].iter().collect();
            let single_hiragana = len == 1 && !is_kanji(hchars[hchars.len() - 1]);
            if single_hiragana && !is_unit16_clean_kana_boundary(&hchars, hchars.len() - 1) {
                continue;
            }
            if is_unit16_godan_dict(&format!("{cand}{u}"))
                || (matches!(*u, 'う' | 'つ' | 'る') && is_unit16_utsuru_stem(&cand))
            {
                return true;
            }
        }
    }

    // Ichidan stem + ない
    for len in 1..=6.min(bchars.len()) {
        let cand: String = bchars[bchars.len() - len..].iter().collect();
        let prev_is_kanji = len == 1 && bchars.len() >= 2 && is_kanji(bchars[bchars.len() - 2]);
        if (len >= 2
            || is_kanji(last)
            || (!prev_is_kanji && is_unit16_clean_kana_boundary(&bchars, bchars.len() - 1)))
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str()))
        {
            return true;
        }
    }
    false
}

fn tokoro_da_after_ok(after: &str) -> bool {
    const TAILS: &[&str] = &[
        "でした",
        "だった",
        "です",
        "なので",
        "なのに",
        "なんです",
        "なんだ",
        "なの",
        "じゃありませんでした",
        "じゃありません",
        "じゃなかった",
        "じゃない",
        "ではありませんでした",
        "ではありません",
        "ではなかった",
        "ではない",
        "でしょう",
        "だろう",
        "かもしれません",
        "かもしれない",
        "かも",
        "みたい",
        "らしい",
        "のよう",
    ];
    if TAILS.iter().any(|t| after.starts_with(t)) {
        return true;
    }
    if let Some(after_da) = after.strip_prefix('だ') {
        if after_da.starts_with("から")
            || after_da.starts_with("けど")
            || after_da.starts_with("けれど")
            || after_da.starts_with("が")
            || after_da.starts_with("って")
            || after_da.starts_with("と")
        {
            return true;
        }
        return after_da.chars().next().is_none_or(|c| {
            is_jp_punctuation(c)
                || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'か')
        });
    }
    let trimmed = after.trim_start_matches(char::is_whitespace);
    if trimmed.is_empty()
        || trimmed.chars().next().is_some_and(|c| {
            matches!(
                c,
                '。' | '！' | '？' | '!' | '?' | '」' | '』' | '）' | ')' | '…'
            )
        })
    {
        return true;
    }
    if let Some(first) = trimmed.chars().next()
        && matches!(first, 'よ' | 'ね' | 'わ' | 'さ')
        && trimmed[first.len_utf8()..].chars().next().is_none_or(|c| {
            matches!(
                c,
                '。' | '！' | '？' | '!' | '?' | '」' | '』' | '）' | ')' | '…'
            )
        })
    {
        return true;
    }
    false
}

fn is_unit16_verb_dict_before(before: &str) -> bool {
    let chars: Vec<char> = before.chars().collect();
    if let Some(stem) = before.strip_suffix('る') {
        let schars: Vec<char> = stem.chars().collect();
        for len in 1..=6.min(schars.len()) {
            let start = schars.len() - len;
            let cand: String = schars[start..].iter().collect();
            let has_kanji = cand.chars().any(is_kanji);
            let boundary_ok = if has_kanji {
                start == 0 || !is_kanji(schars[start - 1])
            } else {
                len >= 2 && is_unit16_clean_kana_boundary(&schars, start)
            };
            if boundary_ok && UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str()) {
                return true;
            }
        }
    }
    for len in 2..=5.min(chars.len()) {
        let start = chars.len() - len;
        let cand: String = chars[start..].iter().collect();
        let has_kanji = cand.chars().any(is_kanji);
        let boundary_ok = if has_kanji {
            start == 0 || !is_kanji(chars[start - 1])
        } else {
            is_unit16_clean_kana_boundary(&chars, start)
        };
        if boundary_ok && UNIT16_EXTRA_GODAN_DICTS.contains(&cand.as_str()) {
            return true;
        }
    }
    false
}

fn tokoro_da_verb_dict_before(tokens: &[AnalyzedToken], before: &str, tokoro_byte: usize) -> bool {
    if before.ends_with("ある") || before.ends_with("いる") {
        // Standalone ある / いる before ところ is place-noun ("a place where...").
        // V-ている / V-てる is handled separately before calling this.
        return false;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, tokoro_byte)
        && tok_idx > 0
    {
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "verb" {
            return prev.surface == prev.lemma && !matches!(prev.lemma.as_str(), "ある" | "いる");
        }
        if matches!(
            prev.pos.as_str(),
            "i-adj" | "na-adj" | "noun" | "pronoun" | "particle" | "auxiliary" | "adverb"
        ) {
            return false;
        }
    }
    is_shattered_verb_dict_before(before) || is_unit16_verb_dict_before(before)
}

fn is_tokoro_da_clean_kana_match(te_host: &str, stem: &str, allow_ha: bool) -> Option<usize> {
    let before_stem = te_host.strip_suffix(stem)?;
    let prev = before_stem.chars().next_back();
    let boundary_ok = match prev {
        None => true,
        Some(c) if !is_hiragana(c) => true,
        Some('は') => allow_ha,
        Some(c) => matches!(c, 'が' | 'を' | 'に' | 'へ' | 'で' | 'と' | 'も' | 'の'),
    };
    boundary_ok.then_some(before_stem.len())
}

fn is_tokoro_da_progressive_adverb_before(prefix: &str) -> bool {
    let trimmed = prefix.trim_end_matches(|c: char| c.is_whitespace() || c == '、' || c == ',');
    if trimmed.is_empty() {
        return false;
    }
    for adv in ["たった今", "ただ今", "今"] {
        if let Some(before_adv) = trimmed.strip_suffix(adv) {
            let prev = before_adv.chars().next_back();
            if prev.is_none_or(|c| !is_kanji(c) && (!is_hiragana(c) || is_tte_boundary_particle(c)))
            {
                return true;
            }
        }
    }
    for adv in [
        "たったいま",
        "ただいま",
        "いま",
        "ちょうど",
        "丁度",
        "まさに",
    ] {
        if let Some(before_adv) = trimmed.strip_suffix(adv) {
            let prev = before_adv.chars().next_back();
            if prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c)) {
                return true;
            }
        }
    }
    false
}

fn contains_tokoro_da_place_frame_prefix(tokens: &[AnalyzedToken], prefix: &str) -> bool {
    contains_tokoro_da_place_frame_prefix_in_range(tokens, prefix, 0, prefix.len(), true)
}

fn contains_tokoro_da_place_frame_prefix_in_range(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    start_byte: usize,
    end_byte: usize,
    include_subject_ga_no: bool,
) -> bool {
    let prefix = &plain_text[start_byte..end_byte];
    if prefix.is_empty() {
        return false;
    }
    for pat in [
        "ここは",
        "そこは",
        "あそこは",
        "どこは",
        "ここが",
        "そこが",
        "あそこが",
        "どこが",
        "こちらは",
        "そちらは",
        "あちらは",
        "どちらは",
    ] {
        for (idx, _) in prefix.match_indices(pat) {
            let prev = prefix[..idx].chars().next_back();
            if prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c)) {
                return true;
            }
        }
    }
    for loc in [
        "場所",
        "部屋",
        "家",
        "うち",
        "町",
        "街",
        "市",
        "国",
        "村",
        "県",
        "都",
        "府",
        "区",
        "駅",
        "店",
        "会社",
        "学校",
        "大学",
        "工場",
        "事務所",
        "職場",
        "ビル",
        "建物",
        "アパート",
        "マンション",
        "寮",
        "公園",
        "教室",
        "図書館",
        "病院",
        "レストラン",
        "カフェ",
        "東京",
        "大阪",
        "京都",
        "日本",
        "ここ",
        "そこ",
        "あそこ",
        "どこ",
        "ところ",
        "所",
        "へや",
        "まち",
        "かいしゃ",
        "がっこう",
        "だいがく",
        "こうえん",
    ] {
        let with_ha = format!("{loc}は");
        if prefix.contains(&with_ha) {
            return true;
        }
    }
    if include_subject_ga_no {
        for subj in [
            "私",
            "わたし",
            "わたくし",
            "僕",
            "ぼく",
            "俺",
            "おれ",
            "あなた",
            "彼",
            "かれ",
            "彼女",
            "かのじょ",
            "友達",
            "ともだち",
            "友だち",
            "父",
            "ちち",
            "母",
            "はは",
            "お父さん",
            "おとうさん",
            "お母さん",
            "おかあさん",
            "兄",
            "あに",
            "姉",
            "あね",
            "弟",
            "おとうと",
            "妹",
            "いもうと",
            "家族",
            "かぞく",
            "先生",
            "せんせい",
            "みんな",
            "誰",
            "だれ",
            "誰か",
            "だれか",
            "人",
            "ひと",
        ] {
            let has_kanji_subj = subj.chars().any(is_kanji);
            for particle in ["が", "の"] {
                let pat = format!("{subj}{particle}");
                for (idx, _) in prefix.match_indices(&pat) {
                    let prev = prefix[..idx].chars().next_back();
                    let boundary_ok = if has_kanji_subj {
                        prev.is_none_or(|c| !is_kanji(c))
                    } else {
                        prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c))
                    };
                    if boundary_ok {
                        return true;
                    }
                }
            }
        }
    }
    // Also reject pronoun / person-suffix + が/の (when enabled) or place-noun + は via token stream before the verb.
    let mut byte_pos = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        let tok_start = byte_pos;
        byte_pos += tok.surface.len();
        if tok_start < start_byte {
            continue;
        }
        if tok_start >= end_byte {
            break;
        }
        let Some(next) = tokens.get(idx + 1) else {
            break;
        };
        if include_subject_ga_no
            && matches!(next.surface.as_str(), "が" | "の")
            && (tok.pos == "pronoun"
                || tok.surface.ends_with("さん")
                || tok.surface.ends_with("くん")
                || tok.surface.ends_with("ちゃん"))
        {
            return true;
        }
        if next.surface == "は"
            && tok.pos == "noun"
            && tok.glosses.iter().any(|g| {
                g.contains("place")
                    || g.contains("room")
                    || g.contains("building")
                    || g.contains("city")
                    || g.contains("country")
                    || g.contains("school")
                    || g.contains("company")
                    || g.contains("station")
            })
        {
            return true;
        }
    }
    false
}

/// Guards `V-ている/てる/ていた/てた + ところ` against stative verbs (住んでいる, 知っている,
/// 勤めている, 似ている, 持っている, 結婚している, 分かっている, 聞こえている, 見えている,
/// できている, 通っている, ある, いる) and relative-clause place frames (ここは私が働いているところ).
fn is_tokoro_da_stative_or_place_te_host(
    tokens: &[AnalyzedToken],
    te_host: &str,
    te_end: usize,
) -> bool {
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, te_end - 'て'.len_utf8()) {
        let tok = &tokens[tok_idx];
        if tok.pos == "verb" {
            let is_shattered_ku_onbin_ite = tok.surface == "いて"
                && te_host
                    .strip_suffix("いて")
                    .is_some_and(is_unit16_ku_onbin_before_i);
            let is_compound_au_atte = tok.surface == "あって"
                && te_host.strip_suffix("あって").is_some_and(|p| {
                    p.chars().next_back().is_some_and(|c| {
                        matches!(
                            c,
                            '出' | '見' | 'で' | 'し' | 'き' | 'り' | 'ち' | 'み' | 'に' | 'び'
                        )
                    })
                });
            if matches!(
                tok.lemma.as_str(),
                "住む"
                    | "すむ"
                    | "知る"
                    | "しる"
                    | "勤める"
                    | "つとめる"
                    | "似る"
                    | "にる"
                    | "持つ"
                    | "もつ"
                    | "結婚する"
                    | "けっこんする"
                    | "分かる"
                    | "わかる"
                    | "聞こえる"
                    | "きこえる"
                    | "見える"
                    | "みえる"
                    | "できる"
                    | "出来る"
                    | "通う"
                    | "かよう"
            ) || (matches!(tok.lemma.as_str(), "いる" | "居る") && !is_shattered_ku_onbin_ite)
                || (matches!(tok.lemma.as_str(), "ある" | "有る" | "在る") && !is_compound_au_atte)
            {
                return true;
            }
        }
    }

    for kanji_stative in [
        "住んで",
        "知って",
        "勤めて",
        "務めて",
        "似て",
        "持って",
        "結婚して",
        "分かって",
        "聞こえて",
        "見えて",
        "出来て",
        "通って",
        "有って",
        "在って",
        "居て",
    ] {
        if te_host.ends_with(kanji_stative) {
            return true;
        }
    }

    for (kana_stative, allow_ha) in [
        ("すんで", true),
        ("しって", false),
        ("つとめて", true),
        ("にて", true),
        ("もって", true),
        ("けっこんして", true),
        ("わかって", true),
        ("きこえて", true),
        ("みえて", true),
        ("できて", true),
        ("かよって", true),
    ] {
        if is_tokoro_da_clean_kana_match(te_host, kana_stative, allow_ha).is_some() {
            return true;
        }
    }

    // Hiragana あって / いて: reject only at non-kanji clean boundary (never 書いて / 出会って / 履いて / 解いて).
    for kana_exist in ["あって", "いて"] {
        if let Some(before_exist) = te_host.strip_suffix(kana_exist) {
            let prev = before_exist.chars().next_back();
            let boundary_ok = match prev {
                None => true,
                Some(c) if !is_hiragana(c) && !is_kanji(c) => true,
                Some('が' | 'に' | 'も') => true,
                _ => false,
            };
            if boundary_ok {
                return true;
            }
        }
    }

    // Relative-clause place frame guard for 働いている / 勉強している / 暮らしている (+ 住んでいる above).
    let mut matched_verb_start: Option<usize> = None;
    for kanji_verb in ["働いて", "勉強して", "暮らして"] {
        if let Some(before_v) = te_host.strip_suffix(kanji_verb) {
            matched_verb_start = Some(before_v.len());
            break;
        }
    }
    if matched_verb_start.is_none() {
        for kana_verb in ["はたらいて", "べんきょうして", "くらして"] {
            if let Some(idx) = is_tokoro_da_clean_kana_match(te_host, kana_verb, true) {
                matched_verb_start = Some(idx);
                break;
            }
        }
    }
    if let Some(verb_start) = matched_verb_start {
        let prefix = &te_host[..verb_start];
        if !is_tokoro_da_progressive_adverb_before(prefix)
            && contains_tokoro_da_place_frame_prefix(tokens, prefix)
        {
            return true;
        }
    }

    false
}

fn has_tokoro_da_immediate_cue(sent_prefix: &str, include_yatto: bool) -> bool {
    if sent_prefix.is_empty() {
        return false;
    }
    for cue in ["たった今", "ただ今"] {
        for (idx, _) in sent_prefix.match_indices(cue) {
            let prev = sent_prefix[..idx].chars().next_back();
            if prev.is_none_or(|c| !is_kanji(c) && (!is_hiragana(c) || is_tte_boundary_particle(c)))
            {
                return true;
            }
        }
    }
    for (idx, _) in sent_prefix.match_indices("今") {
        let prev = sent_prefix[..idx].chars().next_back();
        let prev_ok =
            prev.is_none_or(|c| !is_kanji(c) && (!is_hiragana(c) || is_tte_boundary_particle(c)));
        let after = &sent_prefix[idx + "今".len()..];
        let not_ima_compound = ![
            "年", "週", "月", "日", "朝", "夜", "晩", "回", "後", "度", "頃", "ごろ", "まで",
            "さら", "更", "季", "世", "学", "期", "冬", "夏", "春", "秋",
        ]
        .iter()
        .any(|s| after.starts_with(s));
        if prev_ok && not_ima_compound {
            return true;
        }
    }
    for (idx, _) in sent_prefix.match_indices("いま") {
        let prev = sent_prefix[..idx].chars().next_back();
        let prev_ok = prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c));
        let after = &sent_prefix[idx + "いま".len()..];
        let not_ima_compound = !["まで", "ごろ", "さら", "す", "せ", "し"]
            .iter()
            .any(|s| after.starts_with(s));
        if prev_ok && not_ima_compound {
            return true;
        }
    }
    for cue in ["たったいま", "ただいま", "ちょうど", "丁度", "さっき"] {
        let is_kanji_cue = cue.chars().any(is_kanji);
        for (idx, _) in sent_prefix.match_indices(cue) {
            let prev = sent_prefix[..idx].chars().next_back();
            let prev_ok = prev.is_none_or(|c| {
                (!is_kanji_cue || !is_kanji(c)) && (!is_hiragana(c) || is_tte_boundary_particle(c))
            });
            if prev_ok {
                return true;
            }
        }
    }
    if include_yatto {
        for cue in ["やっと", "ようやく"] {
            for (idx, _) in sent_prefix.match_indices(cue) {
                let prev = sent_prefix[..idx].chars().next_back();
                if prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c)) {
                    return true;
                }
            }
        }
    }
    false
}

fn is_tokoro_da_biographical_past_host(sent_prefix: &str) -> bool {
    for kanji_host in [
        "生まれた",
        "育った",
        "住んだ",
        "通った",
        "勤めた",
        "務めた",
        "泊まった",
    ] {
        if sent_prefix.ends_with(kanji_host) {
            return true;
        }
    }
    for kana_host in ["うまれた", "そだった", "すんだ", "かよった", "つとめた"] {
        if is_tokoro_da_clean_kana_match(sent_prefix, kana_host, true).is_some() {
            return true;
        }
    }
    false
}

fn contains_tokoro_da_past_span_time_word(sent_prefix: &str) -> bool {
    if sent_prefix.is_empty() {
        return false;
    }
    for w in ["去年", "昔", "先週", "先月"] {
        for (idx, _) in sent_prefix.match_indices(w) {
            let after = &sent_prefix[idx + w.len()..];
            if !after.starts_with('の') {
                return true;
            }
        }
    }
    for w in ["むかし", "おととし"] {
        for (idx, _) in sent_prefix.match_indices(w) {
            let prev = sent_prefix[..idx].chars().next_back();
            let after = &sent_prefix[idx + w.len()..];
            if prev.is_none_or(|c| !is_hiragana(c) || is_tte_boundary_particle(c))
                && !after.starts_with('の')
            {
                return true;
            }
        }
    }
    for (idx, _) in sent_prefix.match_indices("この前") {
        let prev = sent_prefix[..idx].chars().next_back();
        if prev.is_none_or(|c| !is_kanji(c) && (!is_hiragana(c) || is_tte_boundary_particle(c))) {
            return true;
        }
    }
    for w in ["年前", "か月前", "ヶ月前", "ヵ月前", "週間前", "日前"] {
        for (idx, _) in sent_prefix.match_indices(w) {
            let prev = sent_prefix[..idx].chars().next_back();
            let valid_num = prev.is_none_or(|c| {
                c.is_ascii_digit()
                    || ('０'..='９').contains(&c)
                    || matches!(
                        c,
                        '一' | '二'
                            | '三'
                            | '四'
                            | '五'
                            | '六'
                            | '七'
                            | '八'
                            | '九'
                            | '十'
                            | '百'
                            | '千'
                            | '万'
                            | '何'
                            | '数'
                            | '半'
                    )
            });
            if valid_num {
                return true;
            }
        }
    }
    for (idx, _) in sent_prefix.match_indices("前に") {
        let before_mae = &sent_prefix[..idx];
        let prev = before_mae.chars().next_back();
        if prev.is_none_or(|c| (!is_kanji(c) && !is_hiragana(c)) || matches!(c, 'は' | 'も' | 'が'))
            || [
                "ずっと",
                "かなり",
                "だいぶ",
                "少し",
                "すこし",
                "もっと",
                "はるか",
            ]
            .iter()
            .any(|adv| before_mae.ends_with(adv))
        {
            return true;
        }
    }
    false
}

/// Host-anchored 〜ところだ (aspectual: V-dict / V-ている / V-てる / V-た + ところだ).
/// Rejects noun ところ (いいところ / 静かなところ / 私のところ / 行くところがない),
/// Unit 21 ところへ / ところに, standalone あるところ / いるところ, stative V-ている hosts,
/// relative-clause place frames, and adjective hosts.
fn match_tokoro_da(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("ところ") else {
            continue;
        };
        if !tokoro_da_after_ok(after) {
            continue;
        }
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        // 1. V-ている / V-てる / V-ていた / V-てた (+ で variants)
        let mut te_iru_hit = false;
        let mut te_iru_blocked = false;
        for te_tail in [
            "ている",
            "てる",
            "ていた",
            "てた",
            "でいる",
            "でる",
            "でいた",
            "でた",
        ] {
            if let Some(before_iru) = before.strip_suffix(te_tail) {
                let te_end = before_iru.len()
                    + if te_tail.starts_with('で') {
                        'で'.len_utf8()
                    } else {
                        'て'.len_utf8()
                    };
                if is_unit16_verb_te_host_before(tokens, plain_text, te_end) {
                    if is_tokoro_da_stative_or_place_te_host(tokens, &plain_text[..te_end], te_end)
                    {
                        te_iru_blocked = true;
                    } else {
                        te_iru_hit = true;
                    }
                    break;
                }
            }
        }
        if te_iru_blocked {
            continue;
        }
        if te_iru_hit {
            return Some("〈tokoro-da〉".into());
        }
        // 2. V-た / V-だ (excluding standalone ある/いる, adjectives, place frames,
        // biographical/place hosts without immediate cues, and past-span time words)
        if is_unit16_verb_past_before(tokens, plain_text, i, true) {
            let sentence_start = before
                .rfind(['。', '！', '？', '!', '?', '\n'])
                .map_or(0, |p| p + before[p..].chars().next().unwrap().len_utf8());
            let sent_prefix = &before[sentence_start..];
            let blocked_past_tokoro = contains_tokoro_da_past_span_time_word(sent_prefix)
                || (!has_tokoro_da_immediate_cue(sent_prefix, false)
                    && is_tokoro_da_biographical_past_host(sent_prefix))
                || (!has_tokoro_da_immediate_cue(sent_prefix, true)
                    && contains_tokoro_da_place_frame_prefix_in_range(
                        tokens,
                        plain_text,
                        sentence_start,
                        i,
                        false,
                    ));
            if !blocked_past_tokoro {
                return Some("〈tokoro-da〉".into());
            }
        }
        // 3. V-dict (excluding standalone ある/いる)
        if tokoro_da_verb_dict_before(tokens, before, i) {
            return Some("〈tokoro-da〉".into());
        }
    }
    None
}

fn ta_bakari_after_ok(after: &str) -> bool {
    if after.starts_with('に') {
        // Reject 〜ばかりに ("precisely because ~", N2) while keeping 〜ばかりなのに.
        return false;
    }
    if after.is_empty() {
        return true;
    }
    const TAILS: &[&str] = &[
        "でした",
        "だった",
        "です",
        "だ",
        "なの",
        "なん",
        "の",
        "で",
        "だろう",
        "でしょう",
        "かも",
        "みたい",
        "らしい",
        "よう",
    ];
    if TAILS.iter().any(|t| after.starts_with(t)) {
        return true;
    }
    let trimmed = after.trim_start_matches(char::is_whitespace);
    trimmed.is_empty()
        || trimmed.chars().next().is_some_and(|c| {
            matches!(
                c,
                '。' | '、'
                    | '！'
                    | '？'
                    | '!'
                    | '?'
                    | '」'
                    | '』'
                    | '）'
                    | ')'
                    | '…'
                    | 'よ'
                    | 'ね'
                    | 'な'
                    | 'わ'
                    | 'さ'
                    | 'か'
            )
        })
}

/// Host-anchored 〜たばかり / 〜たばっかり (Verb[た/だ] + ばかり).
/// Rejects Unit 25 〜ばかり ("nothing but": noun+ばかり, V-て+ばかり, standalone ばかりだ),
/// adjective かった, and nouns ending in た (明日 / 歌 / また / パスタ).
fn match_ta_bakari(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(after) = rest
            .strip_prefix("ばかり")
            .or_else(|| rest.strip_prefix("ばっかり"))
        else {
            continue;
        };
        if !ta_bakari_after_ok(after) {
            continue;
        }
        if is_unit16_verb_past_before(tokens, plain_text, i, true) {
            return Some("〈ta-bakari〉".into());
        }
    }
    None
}

fn is_non_kuru_iku_te_word(tokens: &[AnalyzedToken], te_idx: usize) -> bool {
    let joined = joined_surface_before(tokens, te_idx + 1, 6);
    joined.ends_with("こうして")
        || joined.ends_with("そうして")
        || joined.ends_with("まして")
        || joined.ends_with("すべて")
        || joined.ends_with("せめて")
        || joined.ends_with("かつて")
        || joined.ends_with("初めて")
        || joined.ends_with("はじめて")
}

/// Host-anchored 〜てくる / 〜ていく (including で variants, shattered kana きた/きて,
/// and unambiguous casual てく/てった). Rejects てくれる, ていけない, いくら/いくつ/いちご,
/// standalone 行く/来た, 寒くない, 見ています, 食べてある, 食べておく.
fn match_te_kuru_iku(tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    const KURU_SURFACES: &[&str] = &[
        "くる",
        "きます",
        "きました",
        "きません",
        "きませんでした",
        "こない",
        "こなかった",
        "くれば",
        "こよう",
        "来る",
        "来た",
        "来ます",
        "来ました",
        "来て",
        "来ない",
        "来なかった",
        "来れば",
        "来よう",
        "来ません",
        "来ませんでした",
        "来たい",
        "来たかった",
        "来たくない",
        "来たくなかった",
    ];
    const IKU_SURFACES: &[&str] = &[
        "いく",
        "いった",
        "いきます",
        "いきました",
        "いって",
        "いかない",
        "いかなかった",
        "いかないで",
        "いけば",
        "いこう",
        "いきたい",
        "いきたかった",
        "いきたくない",
        "いきたくなかった",
        "行く",
        "行った",
        "行きます",
        "行きました",
        "行って",
        "行かない",
        "行かなかった",
        "行けば",
        "行こう",
        "行きたい",
        "行きたかった",
        "行きたくない",
        "行きたくなかった",
        "いきません",
        "いきませんでした",
        "行きません",
        "行きませんでした",
    ];

    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 {
            continue;
        }
        let surf = tok.surface.as_str();
        // When a non-lexicon む/ぶ/ぬ/ぐ verb's で merges with くる into できる
        // (e.g. 混んできました -> 混 | ん | できました), verify the onbin host before で.
        if tok.lemma == "できる"
            && matches!(
                surf,
                "できます"
                    | "できました"
                    | "できた"
                    | "できて"
                    | "できません"
                    | "できませんでした"
                    | "できたい"
                    | "できたかった"
                    | "できたくない"
                    | "できたくなかった"
            )
            && idx >= 2
        {
            let frag = &tokens[idx - 1];
            let de_host_ok = (frag.surface == "ん"
                && (frag_idx_kanji_or_verb(tokens, idx - 1)
                    || is_unit16_kana_n_onbin(tokens, idx - 1)))
                || (frag.surface == "い"
                    && is_unit16_gu_onbin_before_i(&joined_surface_before(tokens, idx - 1, 6)));
            if de_host_ok {
                return Some("〈te-kuru-iku〉".into());
            }
        }
        let host_idx = idx - 1;
        if !is_unit16_verb_te_or_de_host(tokens, host_idx)
            || is_non_kuru_iku_te_word(tokens, host_idx)
        {
            continue;
        }
        if matches!(tok.lemma.as_str(), "来る" | "くる") && KURU_SURFACES.contains(&surf) {
            return Some("〈te-kuru-iku〉".into());
        }
        if matches!(tok.lemma.as_str(), "行く" | "いく") && IKU_SURFACES.contains(&surf) {
            return Some("〈te-kuru-iku〉".into());
        }
        // Shattered kana きた / きて / きたい / きたかった / きたくない / きたくなかった
        // (KURU_KANA_FORMS omits きた/きて/きたい…).
        if surf == "き" {
            let is_kitanai = tokens.get(idx + 1).is_some_and(|n| n.surface == "た")
                && tokens.get(idx + 2).is_some_and(|n2| n2.surface == "ない");
            let mut rest = String::new();
            for t in tokens.iter().skip(idx + 1).take(6) {
                rest.push_str(&t.surface);
            }
            if !is_kitanai
                && (rest.starts_with("たかった")
                    || rest.starts_with("たくなかった")
                    || rest.starts_with("たくない")
                    || rest.starts_with("たい")
                    || tokens
                        .get(idx + 1)
                        .is_some_and(|n| matches!(n.surface.as_str(), "た" | "て")))
            {
                return Some("〈te-kuru-iku〉".into());
            }
        }
        // Casual contraction: V-て/で + く (not くれる / ください / くろい) or V-て/で + った.
        if surf == "く" {
            let next_ok = tokens.get(idx + 1).is_none_or(|next| {
                next.pos == "punctuation"
                    || matches!(
                        next.surface.as_str(),
                        "よ" | "ね"
                            | "な"
                            | "わ"
                            | "か"
                            | "ぞ"
                            | "ぜ"
                            | "から"
                            | "けど"
                            | "ので"
                            | "のに"
                    )
            });
            if next_ok {
                return Some("〈te-kuru-iku〉".into());
            }
        }
        if surf == "っ"
            && tokens.get(idx + 1).is_some_and(|n| n.surface == "た")
            && tokens.get(idx + 2).is_none_or(|n2| {
                n2.pos == "punctuation"
                    || matches!(
                        n2.surface.as_str(),
                        "よ" | "ね" | "な" | "わ" | "か" | "から" | "けど" | "ので" | "のに"
                    )
            })
        {
            return Some("〈te-kuru-iku〉".into());
        }
    }
    None
}

fn mama_demonstrative_before(before: &str) -> bool {
    for demo in ["その", "この", "あの", "どの"] {
        if let Some(pre) = before.strip_suffix(demo)
            && (pre.is_empty()
                || pre
                    .chars()
                    .next_back()
                    .is_some_and(|c| !is_hiragana(c) || is_tte_boundary_particle(c)))
        {
            return true;
        }
    }
    false
}

fn mama_noun_no_before(tokens: &[AnalyzedToken], before: &str, mama_byte: usize) -> bool {
    let Some(stem) = before.strip_suffix('の') else {
        return false;
    };
    if stem.is_empty() || stem.ends_with('な') || stem.ends_with('の') {
        return false;
    }
    if let Some((no_idx, _)) = token_index_at_byte(tokens, mama_byte - 'の'.len_utf8())
        && no_idx > 0
    {
        let host = &tokens[no_idx - 1];
        if matches!(host.pos.as_str(), "noun" | "pronoun" | "number" | "suffix") {
            return true;
        }
        if matches!(
            host.pos.as_str(),
            "verb" | "i-adj" | "na-adj" | "particle" | "conjunction" | "punctuation"
        ) {
            return false;
        }
    }
    // Fallback for shattered kana nouns (くつのまま / こどものまま).
    let schars: Vec<char> = stem.chars().collect();
    if schars
        .last()
        .is_some_and(|c| is_kanji(*c) || is_katakana(*c))
    {
        return true;
    }
    (2..=6.min(schars.len())).any(|len| {
        let cand: String = schars[schars.len() - len..].iter().collect();
        is_non_i_adj_word(&cand)
    })
}

fn mama_na_adj_before(tokens: &[AnalyzedToken], before: &str, mama_byte: usize) -> bool {
    let Some(stem) = before.strip_suffix('な') else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    if let Some((na_idx, _)) = token_index_at_byte(tokens, mama_byte - 'な'.len_utf8())
        && na_idx > 0
    {
        let host = &tokens[na_idx - 1];
        if host.pos == "na-adj" || is_na_adjective_dict(&host.surface) {
            return true;
        }
    }
    let schars: Vec<char> = stem.chars().collect();
    (1..=6.min(schars.len())).any(|len| {
        let cand: String = schars[schars.len() - len..].iter().collect();
        is_na_adjective_dict(&cand)
    })
}

fn mama_i_adj_before(tokens: &[AnalyzedToken], before: &str, mama_byte: usize) -> bool {
    if !before.ends_with('い') || before.ends_with("きれい") || before.ends_with("きらい") {
        return false;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, mama_byte - 'い'.len_utf8()) {
        let tok = &tokens[tok_idx];
        if tok.pos == "i-adj" {
            return !tok.surface.ends_with("くて") && !tok.surface.ends_with('く');
        }
        if tok.surface != "らしい"
            && matches!(
                tok.pos.as_str(),
                "na-adj" | "noun" | "pronoun" | "particle" | "auxiliary"
            )
        {
            return false;
        }
        if tok.surface == "らしい"
            && !is_lexical_rashii_substring_at(before, before.len() - "らしい".len())
            && !is_shattered_kana_iadj_before(before)
        {
            return false;
        }
    }
    let bchars: Vec<char> = before.chars().collect();
    if before.ends_with("いい") && is_unit16_clean_kana_boundary(&bchars, bchars.len() - 2) {
        return true;
    }
    looks_like_shii_i_adj_host_surface(before) || is_shattered_kana_iadj_before(before)
}

/// Host-anchored 〜まま (`Verb[た/ない] + まま`, `Noun+の+まま`, `い-adj + まま`,
/// `な-adj+な+まま`, and `そのまま`/`このまま`/`あのまま`/`どのまま`).
/// Rejects ママ, わがまま, おままごと, いままで, たまたま, さまざまな,
/// ×開けるまま, ×靴まま, ×開けてまま, ×きれいまま.
fn match_mama(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("まま") else {
            continue;
        };
        if after.starts_with("ごと") || after.starts_with("ざま") {
            continue;
        }
        let before = &plain_text[..i];
        if before.is_empty() || before.ends_with("わが") || before.ends_with('お') {
            continue;
        }
        if mama_demonstrative_before(before)
            || mama_noun_no_before(tokens, before, i)
            || mama_na_adj_before(tokens, before, i)
            || is_unit16_verb_past_before(tokens, plain_text, i, false)
        {
            return Some("〈mama〉".into());
        }
        if let Some(nai_start) = before.strip_suffix("ない").map(str::len)
            && is_unit16_verb_nai_before(tokens, plain_text, nai_start)
        {
            return Some("〈mama〉".into());
        }
        if mama_i_adj_before(tokens, before, i) {
            return Some("〈mama〉".into());
        }
    }
    None
}

fn naide_direct_rejects(after: &str) -> bool {
    if after.starts_with("しょ") {
        return true;
    }
    if let Some(after_su) = after.strip_prefix('す') {
        // Reject directly-attached `〜ないです` (e.g. 食べないです。 / 食べないですか / 食べないですけど),
        // while allowing clause continuations such as `食べないですぐ寝た`.
        return after_su.is_empty()
            || after_su.starts_with(|c: char| {
                c.is_whitespace()
                    || is_jp_punctuation(c)
                    || c == '…'
                    || matches!(
                        c,
                        'か' | 'よ'
                            | 'ね'
                            | 'わ'
                            | 'な'
                            | 'ぞ'
                            | 'ぜ'
                            | 'さ'
                            | 'の'
                            | 'が'
                            | 'け'
                            | 'し'
                            | 'と'
                            | 'も'
                            | 'っ'
                    )
            });
    }
    false
}

fn naide_without_clause_after_ok(after: &str) -> bool {
    if after.starts_with("ください")
        || after.starts_with("下さい")
        || after.starts_with("くれ")
        || after.starts_with("くださ")
        || after.starts_with("ほしい")
        || after.starts_with("欲しい")
        || after.starts_with("もら")
        || after.starts_with("いただ")
        || after.starts_with("もいい")
        || after.starts_with("もよい")
        || after.starts_with("もかまわ")
        || after.starts_with("も大丈夫")
        || after.starts_with("もだいじょうぶ")
    {
        return false;
    }
    let trimmed = after.trim_start_matches(char::is_whitespace);
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    let is_end_punct = |c: char| {
        matches!(
            c,
            '。' | '！' | '？' | '!' | '?' | '」' | '』' | '）' | ')' | '…'
        )
    };
    if is_end_punct(first) {
        return false;
    }
    if matches!(first, '、' | ',') {
        let after_comma = trimmed[first.len_utf8()..].trim_start_matches(char::is_whitespace);
        return naide_without_clause_after_ok(after_comma);
    }
    // Reject sentence-final particles (よ/ね/な/わ/さ/の/ぞ/ぜ/か) at end or before punctuation.
    let mut rest = trimmed;
    let mut sfp_count = 0usize;
    while let Some(c) = rest.chars().next()
        && matches!(
            c,
            'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'の' | 'ぞ' | 'ぜ' | 'か'
        )
    {
        sfp_count += 1;
        rest = &rest[c.len_utf8()..];
        if sfp_count >= 2 {
            break;
        }
    }
    if sfp_count > 0
        && rest
            .trim_start_matches(char::is_whitespace)
            .chars()
            .next()
            .is_none_or(|c| is_end_punct(c) || matches!(c, '、' | ','))
    {
        return false;
    }
    // Reject permission-style いい / よい / 良い (while keeping 言いました / いいました).
    for good in ["いい", "よい"] {
        if let Some(after_good) = trimmed.strip_prefix(good)
            && !after_good
                .chars()
                .next()
                .is_some_and(|c| matches!(c, 'ま' | 'た' | 'っ' | 'つ'))
        {
            return false;
        }
    }
    !(trimmed.starts_with("良い")
        || trimmed.starts_with("大丈夫")
        || trimmed.starts_with("だいじょうぶ")
        || trimmed.starts_with("かまわ"))
}

fn naide_without_after_ok(after: &str) -> bool {
    !naide_direct_rejects(after) && naide_without_clause_after_ok(after)
}

/// Host-anchored 〜ないで ("without doing": `Verb[ない] + で` + following predicate clause).
/// Rejects sentence-final ないで / ないでよ / ないでね, ないでください / ないでほしい /
/// ないでくれる / ないでもらう / ないでいただく / ないでもいい / ないでいい,
/// noun/na-adj ではない / じゃない, ないです / ないでしょう, and なくていい.
fn match_naide_without(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("ないで") else {
            continue;
        };
        if !naide_without_after_ok(after) {
            continue;
        }
        if is_unit16_verb_nai_before(tokens, plain_text, i) {
            return Some("〈naide-without〉".into());
        }
    }
    None
}

const UNIT16_FUKUGOU_V2_SURFACES: &[&str] = &[
    "始めませんでした",
    "始めません",
    "始めました",
    "始めます",
    "始めなかった",
    "始めない",
    "始めています",
    "続けている",
    "続けています",
    "続けていました",
    "続けていた",
    "続けませんでした",
    "続けません",
    "続けました",
    "続けます",
    "続けなかった",
    "続けない",
    "終わりませんでした",
    "終わりません",
    "終わりました",
    "終わります",
    "終わらなかった",
    "終わらない",
    "終わっています",
    "終わっている",
    "出しませんでした",
    "出しません",
    "出しました",
    "出します",
    "出さなかった",
    "出さない",
    "出しています",
    "出している",
    "合いませんでした",
    "合いません",
    "合いました",
    "合います",
    "合わなかった",
    "合わない",
    "合っています",
    "合っている",
    "始めている",
    "始めた",
    "始めて",
    "始める",
    "始めれば",
    "始めよう",
    "始めたら",
    "続けた",
    "続けて",
    "続ける",
    "続ければ",
    "続けよう",
    "続けたら",
    "終わった",
    "終わって",
    "終わる",
    "終われば",
    "終わろう",
    "終わったら",
    "出した",
    "出して",
    "出す",
    "出せば",
    "出そう",
    "出したら",
    "合った",
    "合って",
    "合う",
    "合えば",
    "合おう",
    "合ったら",
    "はじめませんでした",
    "はじめません",
    "はじめました",
    "はじめます",
    "はじめなかった",
    "はじめない",
    "はじめています",
    "はじめている",
    "はじめた",
    "はじめて",
    "はじめる",
    "はじめれば",
    "はじめよう",
    "はじめたら",
    "つづけませんでした",
    "つづけません",
    "つづけました",
    "つづけます",
    "つづけなかった",
    "つづけない",
    "つづけています",
    "つづけている",
    "つづけていました",
    "つづけていた",
    "つづけた",
    "つづけて",
    "つづける",
    "つづければ",
    "つづけよう",
    "つづけたら",
    "おわりませんでした",
    "おわりません",
    "おわりました",
    "おわります",
    "おわらなかった",
    "おわらない",
    "おわっています",
    "おわっている",
    "おわった",
    "おわって",
    "おわる",
    "おわれば",
    "おわろう",
    "おわったら",
    "だしませんでした",
    "だしません",
    "だしました",
    "だします",
    "ださなかった",
    "ださない",
    "だしています",
    "だしている",
    "だした",
    "だして",
    "だす",
    "だせば",
    "だそう",
    "だしたら",
    "あいませんでした",
    "あいません",
    "あいました",
    "あいます",
    "あわなかった",
    "あわない",
    "あっています",
    "あっている",
    "あった",
    "あって",
    "あう",
    "あえば",
    "あおう",
    "あったら",
];

fn is_unit16_single_kana_ichidan_stem_before_v2(chars: &[char], before: &str, v2: &str) -> bool {
    let Some(&last_ch) = chars.last() else {
        return false;
    };
    let prev = (chars.len() >= 2).then(|| chars[chars.len() - 2]);
    match last_ch {
        'み' | 'き' => match prev {
            None => true,
            Some(c) if !is_hiragana(c) && !is_kanji(c) => true,
            Some(c) => matches!(c, 'を' | 'が' | 'は' | 'も' | 'に' | 'へ' | 'で' | 'と'),
        },
        'ね' => {
            prev.is_none_or(|c| {
                (!is_hiragana(c) && !is_kanji(c)) || matches!(c, 'が' | 'は' | 'も')
            }) || before.ends_with("もうね")
                || before.ends_with("すぐね")
                || before.ends_with("よくね")
                || before.ends_with("ずっとね")
        }
        'で' => {
            prev.is_none_or(|c| !is_hiragana(c) && !is_kanji(c))
                || prev.is_some_and(|c| matches!(c, 'が' | 'は' | 'も'))
        }
        'に' => {
            let v2_is_au = v2.starts_with('合') || v2.starts_with('あ');
            prev == Some('を')
                || prev.is_none_or(|c| !is_hiragana(c) && !is_kanji(c))
                || (v2_is_au
                    && (before.ends_with("よくに")
                        || before.ends_with("とてもに")
                        || before.ends_with("すごくに")))
        }
        _ => false,
    }
}

fn is_unit16_clean_shini_before(before: &str) -> bool {
    before.strip_suffix("しに").is_some_and(|pre| {
        pre.chars()
            .next_back()
            .is_none_or(|c| !is_kanji(c) && (!is_hiragana(c) || matches!(c, 'が' | 'は' | 'も')))
    })
}

fn is_unit16_masu_stem_before_v2(
    tokens: &[AnalyzedToken],
    before: &str,
    v2_byte: usize,
    v2: &str,
) -> bool {
    if before.is_empty() {
        return false;
    }
    let Some(last_ch) = before.chars().next_back() else {
        return false;
    };
    // A Japanese verb ます-stem ends in い-row, え-row, or single kanji (見/来/出/着/寝/似/煮/居).
    let valid_end = is_kanji(last_ch)
        || matches!(
            last_ch,
            'い' | 'き'
                | 'ぎ'
                | 'し'
                | 'じ'
                | 'ち'
                | 'に'
                | 'び'
                | 'み'
                | 'り'
                | 'え'
                | 'け'
                | 'げ'
                | 'せ'
                | 'ぜ'
                | 'て'
                | 'で'
                | 'ね'
                | 'へ'
                | 'べ'
                | 'め'
                | 'れ'
        );
    if !valid_end {
        return false;
    }
    let chars: Vec<char> = before.chars().collect();
    if is_unit16_single_kana_ichidan_stem_before_v2(&chars, before, v2) {
        return true;
    }
    // Exclude particles / connectors unless genuine multi-char verb stem (死に / 捨て / 立て).
    if matches!(last_ch, 'に' | 'へ' | 'で')
        && !before.ends_with("死に")
        && !is_unit16_clean_shini_before(before)
        && !UNIT16_ICHIDAN_TE_DE_STEMS
            .iter()
            .any(|s| s.ends_with('で') && before.ends_with(s))
    {
        return false;
    }

    if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, v2_byte)
        && tok_start == v2_byte
        && tok_idx > 0
    {
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "verb" {
            if prev.glosses.iter().any(|g| g == "(te-form)")
                || prev.surface.ends_with("て")
                    && !UNIT16_ICHIDAN_TE_DE_STEMS
                        .iter()
                        .any(|s| prev.surface.ends_with(s))
            {
                return false;
            }
            return prev.glosses.iter().any(|g| g == "(masu-stem)")
                || is_masu_stem(&prev.surface, &prev.lemma);
        }
        let is_shini_ni = prev.surface == "に"
            && (before.ends_with("死に") || is_unit16_clean_shini_before(before));
        if !is_shini_ni
            && matches!(
                prev.pos.as_str(),
                "particle"
                    | "conjunction"
                    | "punctuation"
                    | "adverb"
                    | "pronoun"
                    | "i-adj"
                    | "na-adj"
            )
        {
            return false;
        }
    }

    // Reject Verb-て/で forms (e.g. ×食べて始める, ×降りて始める, ×書いて終わる, ×覚えて続ける, ×笑って出す).
    if matches!(last_ch, 'て' | 'で')
        && !UNIT16_ICHIDAN_TE_DE_STEMS
            .iter()
            .any(|s| before.ends_with(s))
    {
        return false;
    }

    if last_ch == 'し' {
        let before_shi = &before[..before.len() - 'し'.len_utf8()];
        if before_shi.is_empty()
            || before_shi.chars().next_back().is_some_and(|c| {
                !is_hiragana(c) || matches!(c, 'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'も')
            })
        {
            return true;
        }
        let pchars: Vec<char> = before_shi.chars().collect();
        for len in 1..=5.min(pchars.len()) {
            let cand: String = pchars[pchars.len() - len..].iter().collect();
            if lexicon_has_kind(&cand, WordKind::SuruNoun) {
                return true;
            }
        }
        if pchars.iter().rev().take_while(|c| is_kanji(**c)).count() >= 2 {
            return true;
        }
    }
    if last_ch == '来' {
        return chars.len() == 1 || !is_kanji(chars[chars.len() - 2]);
    }
    if last_ch == 'き' && is_unit16_clean_kana_boundary(&chars, chars.len() - 1) {
        return true;
    }
    if matches!(last_ch, '見' | '着' | '寝' | '出' | '似' | '煮' | '居') {
        return true;
    }

    // Godan i-row stem
    if let Some(u) = godan_stem_to_u(last_ch)
        && matches!(
            u,
            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
        )
    {
        let head = &before[..before.len() - last_ch.len_utf8()];
        let hchars: Vec<char> = head.chars().collect();
        for len in 1..=5.min(hchars.len()) {
            let stem_part: String = hchars[hchars.len() - len..].iter().collect();
            let full_stem = format!("{stem_part}{last_ch}");
            if matches!(full_stem.as_str(), "わたし" | "すこし" | "あまり") {
                continue;
            }
            let dict = format!("{stem_part}{u}");
            let boundary_ok =
                stem_part.chars().any(is_kanji) || (len >= 1 && !is_non_i_adj_word(&full_stem));
            if boundary_ok
                && (is_unit16_godan_dict(&dict)
                    || (matches!(u, 'う' | 'つ' | 'る') && is_unit16_utsuru_stem(&stem_part))
                    || UNIT16_EXTRA_SU_STEMS.contains(&full_stem.as_str()))
            {
                return true;
            }
        }
    }

    // Ichidan stem
    for len in 1..=6.min(chars.len()) {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if (len >= 2 || is_unit16_clean_kana_boundary(&chars, chars.len() - 1))
            && !is_non_i_adj_word(&cand)
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str()))
        {
            return true;
        }
    }
    false
}

/// Host-anchored compound verbs: `Verb[ます-stem]` + 始める / 終わる / 続ける / 出す / 合う
/// (and hiragana forms はじめる / おわる / つづける / だす / あう).
/// Rejects particle + verb (仕事が始まる / 授業を始める / ゴミを出す / 間に合う / まにあう),
/// 出しっぱなし, いただきます, 友だち, and ×Verb-dict/て + V2.
fn match_fukugou_doushi(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(v2) = UNIT16_FUKUGOU_V2_SURFACES
            .iter()
            .find(|v| rest.starts_with(**v))
        else {
            continue;
        };
        let after = &plain_text[i + v2.len()..];
        if after.starts_with("っぱなし") {
            continue;
        }
        // Reject mid-token lexical matches (e.g. ただしい / いただきます / ともだち),
        // while allowing unlexiconed kanji runs straddling a single-kanji V1 stem + V2
        // (e.g. 見始 | めました, 寝始 | めた, 出始 | める).
        if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, i)
            && tok_start < i
        {
            let tok = &tokens[tok_idx];
            let straddles_kanji_v1_v2 = tok.pos == "noun"
                && !lexicon_has_surface(&tok.surface)
                && tok.surface.chars().all(is_kanji)
                && matches!(
                    plain_text[..i].chars().next_back(),
                    Some('見' | '着' | '寝' | '出' | '来' | '似' | '煮' | '居')
                );
            if tok.pos != "verb" && !straddles_kanji_v1_v2 {
                continue;
            }
        }
        let before = &plain_text[..i];
        if is_unit16_masu_stem_before_v2(tokens, before, i, v2) {
            return Some("〈fukugou-doushi〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 17 part 1: 〈tame-ni〉, 〈you-ni-purpose〉, 〈you-ni-suru〉
// ---------------------------------------------------------------------------

const UNIT17_SURU_TAILS: &[&str] = &[
    "していませんでした",
    "しませんでした",
    "してください",
    "していました",
    "していません",
    "しています",
    "して下さい",
    "しなければ",
    "しなくては",
    "しなくちゃ",
    "しましょう",
    "しなかった",
    "しません",
    "しないで",
    "しました",
    "しなきゃ",
    "しなさい",
    "している",
    "していた",
    "すれば",
    "すると",
    "しよう",
    "します",
    "しない",
    "する",
    "した",
    "して",
    "しろ",
    "せよ",
    "させ",
];

const UNIT17_NON_VOLITIONAL_VERBS: &[&str] = &[
    "聞こえる",
    "きこえる",
    "見える",
    "みえる",
    "冷める",
    "さめる",
    "分かる",
    "わかる",
    "治る",
    "なおる",
    "直る",
    "座れる",
    "すわれる",
    "会える",
    "あえる",
];

const UNIT17_EXTRA_DICT_VERBS: &[&str] = &[
    "聞こえる",
    "きこえる",
    "見える",
    "みえる",
    "冷める",
    "さめる",
    "間違える",
    "まちがえる",
    "出来る",
    "できる",
    "慣れる",
    "なれる",
    "治る",
    "なおる",
    "直る",
    "届く",
    "とどく",
    "ひらく",
    "育てる",
    "そだてる",
    "建てる",
    "たてる",
    "座れる",
    "すわれる",
    "会える",
    "あえる",
    "逃す",
    "のがす",
    "眠る",
    "ねむる",
    "割れる",
    "われる",
    "汚れる",
    "よごれる",
    "乾く",
    "かわく",
    "滑る",
    "すべる",
    "溶ける",
    "とける",
    "傷つく",
    "きずつく",
    "育つ",
    "そだつ",
    "折れる",
    "おれる",
    "折る",
    "おる",
    "歌う",
    "うたう",
    "弾く",
    "ひく",
    "引く",
    "過ごす",
    "すごす",
    "片付ける",
    "かたづける",
    "生きる",
    "いきる",
    "入れる",
    "いれる",
];

const UNIT17_EXTRA_ICHIDAN_STEMS: &[&str] =
    &["間違え", "まちがえ", "座れ", "会え", "眠れ", "ねむれ"];

const UNIT17_EXTRA_KANA_NAI_STEMS: &[&str] = &["ひらか", "すわれ", "あえ", "ねむら"];

const UNIT17_HUMAN_SUFFIXES: &[&str] = &[
    "ちゃん",
    "たち",
    "だち",
    "さん",
    "くん",
    "さま",
    "がた",
    "達",
    "様",
    "方",
];

const UNIT17_KNOWN_HUMAN_STEMS: &[&str] = &[
    "おきゃく",
    "おとも",
    "おかあ",
    "おとう",
    "おにい",
    "おねえ",
    "おばあ",
    "おじい",
    "わたし",
    "わたくし",
    "あなた",
    "かのじょ",
    "じぶん",
    "みんな",
    "せんせい",
    "がくせい",
    "子ども",
    "こども",
    "とも",
    "ぼく",
    "かれ",
    "みな",
    "あか",
    "おじ",
    "おば",
    "ひと",
    "きみ",
    "おれ",
    "だれ",
    "先生",
    "学生",
    "田中",
    "友",
    "赤",
];

const UNIT17_RA_STEMS: &[&str] = &[
    "わたし",
    "かのじょ",
    "じぶん",
    "子ども",
    "こども",
    "ぼく",
    "おれ",
    "きみ",
    "これ",
    "それ",
    "あれ",
    "どれ",
    "だれ",
    "彼女",
    "自分",
    "彼",
    "私",
    "僕",
    "俺",
    "君",
    "誰",
];

fn unit17_after_is_suru_tail(after: &str) -> bool {
    let Some(tail) = UNIT17_SURU_TAILS.iter().find(|t| after.starts_with(**t)) else {
        return false;
    };
    let rem = &after[tail.len()..];
    if *tail == "して"
        && (rem.starts_with("ある") || rem.starts_with("あり") || rem.starts_with("あっ"))
    {
        return false;
    }
    if *tail == "しろ" && rem.starts_with('い') {
        return false;
    }
    if *tail == "する"
        && rem
            .chars()
            .next()
            .is_some_and(|c| matches!(c, 'る' | 'り' | 'れ' | 'ろ' | 'め'))
    {
        return false;
    }
    true
}

fn unit17_after_is_sentence_end(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    trimmed.is_empty()
        || trimmed.chars().next().is_some_and(|c| {
            matches!(
                c,
                '。' | '！' | '？' | '!' | '?' | '」' | '』' | '）' | ')' | '…'
            )
        })
}

fn unit17_after_is_clause_or_sentence_end(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    unit17_after_is_sentence_end(trimmed) || trimmed.starts_with(['、', ','])
}

fn unit17_after_is_purpose_forbidden(after: &str) -> bool {
    if unit17_after_is_suru_tail(after) {
        return true;
    }
    // ようになる family
    if ["なる", "なり", "なっ", "なら", "なれ", "なろ"]
        .iter()
        .any(|p| after.starts_with(p))
    {
        return true;
    }
    let trimmed = after.trim_start_matches(char::is_whitespace);
    // Simile / appearance perception after ように (食べるように見える / 聞こえる / 感じる / 思える)
    if [
        "見え",
        "みえ",
        "聞こえ",
        "きこえ",
        "感じ",
        "かんじ",
        "思え",
        "おもえ",
        "思わ",
        "おもわ",
    ]
    .iter()
    .any(|p| trimmed.starts_with(p))
    {
        return true;
    }
    // Unit 24 quoted command / request / transmission immediately after ように
    if [
        "言わ",
        "言っ",
        "言い",
        "言う",
        "言え",
        "いわ",
        "いった",
        "いって",
        "いいます",
        "いました",
        "いわれ",
        "いう",
        "いえ",
        "頼む",
        "頼ん",
        "頼み",
        "頼ま",
        "たのむ",
        "たのん",
        "たのみ",
        "たのま",
        "伝え",
        "つたえ",
        "注意され",
        "ちゅういされ",
        "指示",
        "しじ",
        "お願い",
        "おねがい",
        "命令",
        "めいれい",
    ]
    .iter()
    .any(|p| {
        if *p == "いう" {
            trimmed.strip_prefix("いう").is_some_and(|r| {
                r.is_empty()
                    || r.starts_with(|c: char| {
                        is_jp_punctuation(c) || matches!(c, 'と' | 'の' | 'か' | 'よ' | 'ね')
                    })
                    || r.starts_with("から")
                    || r.starts_with("ので")
                    || r.starts_with("けど")
            })
        } else {
            trimmed.starts_with(p)
        }
    }) {
        return true;
    }
    false
}

fn is_unit17_shattered_potential_dict_before(before: &str) -> bool {
    let bchars: Vec<char> = before.chars().collect();
    if before.ends_with("できる") || before.ends_with("出来る") {
        let head_len = before
            .strip_suffix("できる")
            .or_else(|| before.strip_suffix("出来る"))
            .map_or(0, |h| h.chars().count());
        return is_unit16_clean_kana_boundary(&bchars, head_len)
            || (head_len > 0 && is_kanji(bchars[head_len - 1]))
            || (2..=6.min(head_len)).any(|len| {
                let cand: String = bchars[head_len - len..head_len].iter().collect();
                lexicon_has_kind(&cand, WordKind::SuruNoun)
            });
    }
    if let Some(before_rareru) = before.strip_suffix("られる") {
        let rchars: Vec<char> = before_rareru.chars().collect();
        for len in 1..=6.min(rchars.len()) {
            let start = rchars.len() - len;
            let cand: String = rchars[start..].iter().collect();
            let boundary_ok =
                cand.chars().any(is_kanji) || is_unit16_clean_kana_boundary(&rchars, start);
            if boundary_ok
                && (is_ichidan_verb_dict(&format!("{cand}る"))
                    || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str())
                    || matches!(cand.as_str(), "来" | "こ"))
            {
                return true;
            }
        }
    }
    if before.ends_with('る') {
        for len in 3..=6.min(bchars.len()) {
            let start = bchars.len() - len;
            let cand: String = bchars[start..].iter().collect();
            let boundary_ok =
                cand.chars().any(is_kanji) || is_unit16_clean_kana_boundary(&bchars, start);
            if !boundary_ok {
                continue;
            }
            if is_ichidan_verb_dict(&cand) || is_godan_verb_dict(&cand) {
                continue;
            }
            if let Some(dict) = godan_potential_dict_form(&cand)
                && is_godan_verb_dict(&dict)
            {
                return true;
            }
        }
    }
    false
}

fn is_unit17_potential_or_non_volitional_verb_before(
    tokens: &[AnalyzedToken],
    before: &str,
    before_byte: usize,
) -> bool {
    let Some(last_ch) = before.chars().next_back() else {
        return false;
    };
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, before_byte - last_ch.len_utf8())
        && tokens[tok_idx].pos == "verb"
    {
        let tok = &tokens[tok_idx];
        if matches!(
            tok.lemma.as_str(),
            "できる"
                | "出来る"
                | "分かる"
                | "わかる"
                | "聞こえる"
                | "きこえる"
                | "見える"
                | "みえる"
                | "冷める"
                | "さめる"
                | "治る"
                | "なおる"
                | "直る"
        ) {
            return true;
        }
        if tok.glosses.iter().any(|g| g.starts_with("(potential"))
            && !LEXICAL_RERU_ICHIDAN.contains(&tok.surface.as_str())
        {
            return true;
        }
    }
    let bchars: Vec<char> = before.chars().collect();
    for &verb in UNIT17_NON_VOLITIONAL_VERBS {
        if let Some(head) = before.strip_suffix(verb) {
            let head_len = head.chars().count();
            if verb.chars().any(is_kanji)
                || is_unit16_clean_kana_boundary(&bchars, head_len)
                || (head_len > 0 && is_kanji(bchars[head_len - 1]))
            {
                return true;
            }
        }
    }
    is_unit17_shattered_potential_dict_before(before)
}

fn unit17_kana_boundary_or_word_before(tokens: &[AnalyzedToken], head: &str) -> bool {
    let hchars: Vec<char> = head.chars().collect();
    if is_unit16_clean_kana_boundary(&hchars, hchars.len())
        || hchars.last().is_some_and(|c| is_kanji(*c))
    {
        return true;
    }
    let Some(last_ch) = hchars.last() else {
        return true;
    };
    let Some((idx, start)) = token_index_at_byte(tokens, head.len() - last_ch.len_utf8()) else {
        return false;
    };
    let tok = &tokens[idx];
    start + tok.surface.len() == head.len() && tok.pos != "other"
}

fn is_unit17_extra_verb_dict_before(tokens: &[AnalyzedToken], before: &str) -> bool {
    let bchars: Vec<char> = before.chars().collect();
    for &verb in UNIT17_EXTRA_DICT_VERBS {
        if let Some(head) = before.strip_suffix(verb) {
            let head_len = head.chars().count();
            let has_kanji = verb.chars().any(is_kanji);
            let boundary_ok = if has_kanji {
                true
            } else {
                is_unit16_clean_kana_boundary(&bchars, head_len)
                    || (head_len > 0 && is_kanji(bchars[head_len - 1]))
                    || unit17_kana_boundary_or_word_before(tokens, head)
            };
            if boundary_ok {
                return true;
            }
        }
    }
    is_unit17_shattered_potential_dict_before(before)
}

fn is_unit17_verb_nai_before(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    nai_start_byte: usize,
) -> bool {
    if is_unit16_verb_nai_before(tokens, plain_text, nai_start_byte) {
        return true;
    }
    let before_nai = &plain_text[..nai_start_byte];
    if UNIT17_EXTRA_ICHIDAN_STEMS
        .iter()
        .any(|stem| before_nai.ends_with(stem))
    {
        return true;
    }
    if before_nai.ends_with("引か") || before_nai.ends_with("眠ら") {
        return true;
    }
    if let Some(head) = before_nai.strip_suffix("ひか") {
        let hchars: Vec<char> = head.chars().collect();
        return is_unit16_clean_kana_boundary(&hchars, hchars.len());
    }
    for &stem in UNIT17_EXTRA_KANA_NAI_STEMS {
        if let Some(head) = before_nai.strip_suffix(stem)
            && unit17_kana_boundary_or_word_before(tokens, head)
        {
            return true;
        }
    }
    false
}

fn is_unit17_masu_verb_before(tokens: &[AnalyzedToken], before: &str, before_byte: usize) -> bool {
    let Some(before_masu) = before.strip_suffix("ます") else {
        return false;
    };
    if before_masu.is_empty() {
        return false;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, before_byte - 'す'.len_utf8()) {
        let tok = &tokens[tok_idx];
        if tok.pos == "verb" && tok.surface.ends_with("ます") {
            return true;
        }
        if matches!(
            tok.pos.as_str(),
            "noun" | "pronoun" | "i-adj" | "na-adj" | "particle" | "conjunction" | "punctuation"
        ) {
            return false;
        }
    }
    let mchars: Vec<char> = before_masu.chars().collect();
    for len in 1..=6.min(mchars.len()) {
        let start = mchars.len() - len;
        let cand: String = mchars[start..].iter().collect();
        let boundary_ok =
            cand.chars().any(is_kanji) || is_unit16_clean_kana_boundary(&mchars, start);
        if boundary_ok
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str())
                || matches!(
                    cand.as_str(),
                    "でき" | "出来" | "聞こえ" | "きこえ" | "見え" | "みえ"
                ))
        {
            return true;
        }
    }
    false
}

fn is_unit17_verb_host_before(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    before_byte: usize,
    allow_potential_or_non_volitional: bool,
    allow_negative: bool,
    allow_past: bool,
    allow_masu: bool,
) -> bool {
    let before = &plain_text[..before_byte];
    if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    if mama_demonstrative_before(before) {
        return false;
    }
    if before.ends_with('て')
        || before.ends_with('で')
        || before.ends_with('の')
        || before.ends_with('な')
        || before.ends_with("たい")
        || before.ends_with("ました")
        || before.ends_with("ません")
        || before.ends_with("ませんでした")
        || before.ends_with("ましょう")
    {
        return false;
    }
    if before.ends_with("ます") {
        return allow_masu && is_unit17_masu_verb_before(tokens, before, before_byte);
    }
    if let Some(nai_start) = before.strip_suffix("ない").map(str::len) {
        if !allow_negative {
            return false;
        }
        return is_unit17_verb_nai_before(tokens, plain_text, nai_start);
    }
    if before.ends_with('た') || before.ends_with('だ') {
        if !allow_past {
            return false;
        }
        if !is_unit16_verb_past_before(tokens, plain_text, before_byte, false) {
            return false;
        }
        return true;
    }
    let Some(last_ch) = before.chars().next_back() else {
        return false;
    };
    if !matches!(
        last_ch,
        'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
    ) {
        return false;
    }
    if !allow_potential_or_non_volitional
        && is_unit17_potential_or_non_volitional_verb_before(tokens, before, before_byte)
    {
        return false;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, before_byte - last_ch.len_utf8()) {
        let tok = &tokens[tok_idx];
        if tok.pos == "verb" {
            let bad_inflection = tok.glosses.iter().any(|g| {
                g.contains("desiderative")
                    || g.contains("volitional")
                    || g.contains("conditional")
                    || g.contains("imperative")
                    || g.contains("negative")
                    || g.contains("polite")
                    || g.contains("te-form")
                    || g.contains("past")
            });
            let is_plain_dict_or_potential =
                tok.surface == tok.lemma || tok.glosses.iter().any(|g| g.starts_with("(potential"));
            return !bad_inflection && is_plain_dict_or_potential;
        }
        if matches!(
            tok.pos.as_str(),
            "noun"
                | "pronoun"
                | "i-adj"
                | "na-adj"
                | "particle"
                | "conjunction"
                | "adverb"
                | "auxiliary"
                | "punctuation"
        ) {
            return false;
        }
    }
    is_shattered_verb_dict_before(before)
        || is_unit16_verb_dict_before(before)
        || is_unit17_extra_verb_dict_before(tokens, before)
}

fn unit17_human_suffix_stem_ok(tokens: &[AnalyzedToken], stem: &str) -> bool {
    if let Some(before_ra) = stem.strip_suffix('ら')
        && !before_ra.is_empty()
    {
        for &kstem in UNIT17_RA_STEMS {
            if let Some(head) = before_ra.strip_suffix(kstem)
                && (kstem.chars().any(is_kanji)
                    || unit17_kana_boundary_or_word_before(tokens, head))
            {
                return true;
            }
        }
        if let Some(last_ch) = before_ra.chars().next_back()
            && is_kanji(last_ch)
            && token_index_at_byte(tokens, before_ra.len() - last_ch.len_utf8())
                .is_none_or(|(idx, _)| matches!(tokens[idx].pos.as_str(), "noun" | "pronoun"))
        {
            return true;
        }
        return false;
    }

    for &suf in UNIT17_HUMAN_SUFFIXES {
        let Some(before_suf) = stem.strip_suffix(suf) else {
            continue;
        };
        if before_suf.is_empty() {
            continue;
        }
        for &kstem in UNIT17_KNOWN_HUMAN_STEMS {
            if let Some(head) = before_suf.strip_suffix(kstem)
                && (kstem.chars().any(is_kanji)
                    || unit17_kana_boundary_or_word_before(tokens, head))
            {
                return true;
            }
        }
        if let Some(last_ch) = before_suf.chars().next_back()
            && let Some((idx, start)) =
                token_index_at_byte(tokens, before_suf.len() - last_ch.len_utf8())
        {
            let tok = &tokens[idx];
            if start + tok.surface.len() == before_suf.len()
                && matches!(tok.pos.as_str(), "noun" | "pronoun" | "number")
            {
                return true;
            }
            if (is_kanji(last_ch) || is_katakana(last_ch))
                && !matches!(
                    tok.pos.as_str(),
                    "verb"
                        | "i-adj"
                        | "particle"
                        | "conjunction"
                        | "adverb"
                        | "punctuation"
                        | "auxiliary"
                )
            {
                return true;
            }
        }
    }
    false
}

fn unit17_noun_no_before(tokens: &[AnalyzedToken], plain_text: &str, tame_byte: usize) -> bool {
    let before = &plain_text[..tame_byte];
    let Some(stem) = before.strip_suffix('の') else {
        return false;
    };
    if stem.is_empty() || stem.ends_with('の') || !stem.chars().any(|c| is_kanji(c) || is_kana(c))
    {
        return false;
    }
    if mama_demonstrative_before(before) {
        return false;
    }
    if let Some((no_idx, _)) = token_index_at_byte(tokens, tame_byte - 'の'.len_utf8())
        && no_idx > 0
    {
        let host = &tokens[no_idx - 1];
        if matches!(
            host.pos.as_str(),
            "noun" | "pronoun" | "number" | "suffix" | "na-adj"
        ) {
            return true;
        }
        if matches!(
            host.pos.as_str(),
            "verb" | "i-adj" | "particle" | "conjunction" | "punctuation" | "auxiliary" | "adverb"
        ) {
            return false;
        }
    }
    if unit17_human_suffix_stem_ok(tokens, stem) {
        return true;
    }
    if is_unit16_verb_past_before(tokens, plain_text, stem.len(), false) {
        return false;
    }
    if stem.ends_with("子ども") {
        return true;
    }
    let schars: Vec<char> = stem.chars().collect();
    if schars
        .last()
        .is_some_and(|c| is_kanji(*c) || is_katakana(*c))
    {
        return true;
    }
    if (2..=6.min(schars.len())).any(|len| {
        let cand: String = schars[schars.len() - len..].iter().collect();
        is_non_i_adj_word(&cand)
    }) {
        return true;
    }
    for w in ["こおり", "とり", "かいわ"] {
        if let Some(head) = stem.strip_suffix(w)
            && unit17_kana_boundary_or_word_before(tokens, head)
        {
            return true;
        }
    }
    if let Some(head) = stem.strip_suffix('え') {
        let hchars: Vec<char> = head.chars().collect();
        if is_unit16_clean_kana_boundary(&hchars, hchars.len()) {
            return true;
        }
    }
    false
}

fn unit17_tame_tail_ok(rest: &str) -> bool {
    if let Some(after) = rest.strip_prefix("ために") {
        return !((after.starts_with('で')
            && !after.starts_with("でき")
            && !after.starts_with("でも"))
            || after.starts_with("です")
            || after.starts_with('だ')
            || after.starts_with('に'));
    }
    if let Some(after) = rest.strip_prefix("ための") {
        return !after.is_empty()
            && !after.starts_with('に')
            && !after.starts_with('で')
            && !after.starts_with('だ')
            && !after.starts_with(|c: char| is_jp_punctuation(c));
    }
    if rest.starts_with("ためでした")
        || rest.starts_with("ためでしょう")
        || rest.starts_with("ためです")
    {
        return true;
    }
    if let Some(after) = rest
        .strip_prefix("ためだった")
        .or_else(|| rest.strip_prefix("ためだろう"))
    {
        return after.is_empty()
            || after.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'か' | 'と' | 'が')
            })
            || after.starts_with("から")
            || after.starts_with("けど")
            || after.starts_with("って");
    }
    if let Some(after) = rest.strip_prefix("ためだ") {
        return after.is_empty()
            || after.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(
                        c,
                        'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'か' | 'と' | 'が'
                    )
            })
            || after.starts_with("から")
            || after.starts_with("けど")
            || after.starts_with("けれど")
            || after.starts_with("って");
    }
    if let Some(after) = rest.strip_prefix("ため") {
        return unit17_after_is_clause_or_sentence_end(after);
    }
    false
}

/// Host-anchored 〜ために (`Verb [Plain dict] + ために/ための/ためだ/ためです/ため。`
/// and `Noun + の + ために/ための/ためだ/ためです/ため。`).
/// Rejects past-verb cause (体調が悪化したため), potential/non-volitional/negative verbs + ために,
/// ます/て-form + ために, missing の after noun (健康ために), demonstratives (そのために), bare ために。,
/// and Unit 19 event-cause nouns (台風のため / 事故のために) which belong to `〈tame-ni-cause〉`.
fn match_tame_ni(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if !rest.starts_with("ため") || !unit17_tame_tail_ok(rest) {
            continue;
        }
        if unit17_noun_no_before(tokens, plain_text, i) {
            let before = &plain_text[..i];
            if before
                .strip_suffix('の')
                .is_some_and(unit19_is_event_cause_noun_stem)
            {
                continue;
            }
            return Some("〈tame-ni〉".into());
        }
        if is_unit17_verb_host_before(tokens, plain_text, i, false, false, false, false) {
            return Some("〈tame-ni〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 19 part 1: 〈okage-de〉, 〈sei-de〉, 〈tame-ni-cause〉
// ---------------------------------------------------------------------------

/// Event / situation nouns that read as formal cause with 〜のため(に), not purpose.
/// Purpose `match_tame_ni` intentionally misses these; `match_tame_ni_cause` tags them.
const UNIT19_EVENT_CAUSE_NOUNS: &[&str] = &[
    "事故",
    "じこ",
    "台風",
    "たいふう",
    "大雪",
    "おおゆき",
    "大雨",
    "おおあめ",
    "地震",
    "じしん",
    "火事",
    "かじ",
    "火災",
    "かさい",
    "病気",
    "びょうき",
    "風邪",
    "かぜ",
    "渋滞",
    "じゅうたい",
    "故障",
    "こしょう",
    "遅延",
    "ちえん",
    "災害",
    "さいがい",
    "戦争",
    "せんそう",
    "騒音",
    "そうおん",
    "工事",
    "こうじ",
    "影響",
    "えいきょう",
    "問題",
    "もんだい",
    "雨",
    "あめ",
    "雪",
    "ゆき",
    // Common formal-cause nouns (Ardin R1): keep purpose from stealing these.
    "強風",
    "きょうふう",
    "停電",
    "ていでん",
    "不足",
    "ふそく",
    "ぶそく",
    "不良",
    "ふりょう",
    "悪天候",
    "あくてんこう",
    "寝坊",
    "ねぼう",
    "濃霧",
    "のうむ",
    "津波",
    "つなみ",
    "噴火",
    "ふんか",
    // Event / state nouns (review leftovers): cause ため, not purpose.
    "残業",
    "ざんぎょう",
    "用事",
    "ようじ",
    "満席",
    "まんせき",
];

fn unit19_is_event_cause_noun_stem(stem: &str) -> bool {
    let stem = stem.trim_end_matches(|c: char| is_jp_punctuation(c) || c.is_whitespace());
    if stem.is_empty() {
        return false;
    }
    // Prefer longer entries first so 大雨 wins over 雨.
    let mut nouns: Vec<&str> = UNIT19_EVENT_CAUSE_NOUNS.to_vec();
    nouns.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    for n in nouns {
        if let Some(head) = stem.strip_suffix(n) {
            if head.is_empty() {
                return true;
            }
            if head.chars().next_back().is_some_and(|c| {
                is_jp_punctuation(c)
                    || c.is_whitespace()
                    || matches!(c, 'の' | 'な' | 'が' | 'を' | 'に' | 'は' | 'も' | 'と' | 'で')
                    || is_kanji(c)
                    // Multibyte prefixes (🌸/😀) and other non-kana script before the noun.
                    || (!is_hiragana(c) && !is_katakana(c))
            }) {
                return true;
            }
            // Modifier noun compounds: 交通渋滞 / 大事故
            if head
                .chars()
                .next_back()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
                && n.chars().next().is_some_and(is_kanji)
            {
                return true;
            }
        }
    }
    false
}

/// True when `start_byte..start_byte+phrase_bytes` is a metalinguistic 「…」/『…』 mention.
fn unit19_is_quoted_mention(plain_text: &str, start_byte: usize, phrase_bytes: usize) -> bool {
    if start_byte >= plain_text.len() || start_byte + phrase_bytes > plain_text.len() {
        return false;
    }
    let before = &plain_text[..start_byte];
    let after = &plain_text[start_byte + phrase_bytes..];
    let open_jp = before.ends_with('「');
    let open_dbl = before.ends_with('『');
    if open_jp {
        return after.starts_with('」');
    }
    if open_dbl {
        return after.starts_with('』');
    }
    false
}

fn unit19_okage_tail_len(after: &str) -> Option<usize> {
    // おかげ(で|だ|です|さま?/様?) — おかげさまで / おかげ様で are lexicalized gratitude.
    for sama in ["さまで", "様で"] {
        if after.starts_with(sama) {
            return Some(sama.len());
        }
    }
    for sama in ["さま", "様"] {
        if let Some(rem) = after.strip_prefix(sama)
            && (rem.is_empty()
                || rem.starts_with(|c: char| {
                    is_jp_punctuation(c) || matches!(c, 'よ' | 'ね' | 'な' | 'と' | 'っ')
                })
                || rem.starts_with("って"))
        {
            return Some(sama.len());
        }
    }
    if after.starts_with("です") {
        return Some("です".len());
    }
    if let Some(rem) = after.strip_prefix('で') {
        // で / で、 / でって / だと handled via だ branch; keep で before 、とって
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'と' | 'は' | 'も')
            })
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            // Reject でき… only when it's the potential auxiliary glued on (rare after おかげ).
            if rem.starts_with("き") {
                return None;
            }
            return Some('で'.len_utf8());
        }
    }
    if let Some(rem) = after.strip_prefix('だ') {
        // Accept だった / だろう (past / conjecture); still reject だん…
        if rem.starts_with("った") {
            return Some("だった".len());
        }
        if rem.starts_with("ろう") {
            return Some("だろう".len());
        }
        if rem.starts_with('ん') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(
                        c,
                        'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'と' | 'が'
                    )
            })
            || rem.starts_with("から")
            || rem.starts_with("けど")
            || rem.starts_with("って")
        {
            return Some('だ'.len_utf8());
        }
    }
    None
}

fn unit19_sei_tail_len(after: &str) -> Option<usize> {
    if after.starts_with("です") {
        return Some("です".len());
    }
    if let Some(rem) = after.strip_prefix('で') {
        if rem.starts_with('き') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'と' | 'は' | 'も')
            })
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some('で'.len_utf8());
        }
    }
    if let Some(rem) = after.strip_prefix('だ') {
        if rem.starts_with("った") {
            return Some("だった".len());
        }
        if rem.starts_with("ろう") {
            return Some("だろう".len());
        }
        if rem.starts_with('ん') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(
                        c,
                        'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'と' | 'が'
                    )
            })
            || rem.starts_with("から")
            || rem.starts_with("けど")
            || rem.starts_with("って")
        {
            return Some('だ'.len_utf8());
        }
    }
    if let Some(rem) = after.strip_prefix('か') {
        // Accept せいかもしれない (suspected cause + かもしれない).
        if rem.starts_with("もしれ") {
            return Some('か'.len_utf8());
        }
        // Reject kana look-alikes: せいかく / せいかい / せいかん / … / せいかが / せいかを.
        // Also reject せいから (not せいか、).
        if rem.starts_with(|c: char| {
            matches!(c, 'く' | 'い' | 'ん' | 'つ' | 'ち' | 'が' | 'を' | 'ら')
        }) {
            return None;
        }
        // Everyday short せいかも / せいかもね。 / せいかもよ。
        // Count よ/ね only when text ends or punctuation follows (私のせいかもよ。).
        // Reject せいかもよかった (成果も + よかった) and せいかもでた.
        if let Some(after_mo) = rem.strip_prefix('も') {
            if after_mo.is_empty() || after_mo.starts_with(|c: char| is_jp_punctuation(c)) {
                return Some('か'.len_utf8());
            }
            for particle in ['よ', 'ね'] {
                if let Some(rest) = after_mo.strip_prefix(particle)
                    && (rest.is_empty()
                        || rest.starts_with(|c: char| is_jp_punctuation(c))
                        // Quotative 〜よって / 〜ねって still ends the short form.
                        || rest.starts_with("って"))
                {
                    return Some('か'.len_utf8());
                }
            }
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c) || matches!(c, 'よ' | 'ね' | 'な' | 'と')
            })
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some('か'.len_utf8());
        }
    }
    None
}

/// Drop leading decorative / non-word chars so `🌸さむい` still lexicon-matches.
fn unit19_host_stem_word_start(stem: &str) -> &str {
    let start = stem
        .char_indices()
        .find(|&(_, c)| is_kanji(c) || is_kana(c))
        .map(|(i, _)| i)
        .unwrap_or(stem.len());
    &stem[start..]
}

/// True when `stem` (text immediately before の) is clearly a verb or い-adj form.
/// Kana nouns that share a verb reading (ふく / やつ / かえる) stay hosts when the
/// lexicon has a noun entry for that exact kana. Also rejects a dictionary verb
/// after the last particle (`雨がふるの`). Avoids shattered/utsuru false friends
/// (やつ↛やる). `あおい` is the い-adj (reject), not the noun 青 (`あお`).
fn unit19_no_host_is_clear_verb_or_iadj(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    stem: &str,
    no_byte: usize,
) -> bool {
    let stem = unit19_host_stem_word_start(stem);
    if stem.is_empty() {
        return false;
    }
    let is_nounish = |w: &str| {
        lexicon_has_kind(w, WordKind::Noun)
            || lexicon_has_kind(w, WordKind::SuruNoun)
            || lexicon_has_kind(w, WordKind::Pronoun)
    };
    // Noun reading wins over shared verb (ふく / かえる).
    if is_nounish(stem) {
        return false;
    }
    // い-adj dictionary (さむい / あおい) or past 〜かった.
    if is_i_adjective_dict_form(stem) {
        return true;
    }
    if let Some(base) = stem.strip_suffix("かった")
        && is_i_adjective_dict_form(&format!("{base}い"))
    {
        return true;
    }
    // Exact dictionary-form verb on the full stem or the word after the last
    // particle (雨がふる / くるまがはしる) — not shattered/utsuru.
    let last = stem
        .rsplit_once(['が', 'を', 'は', 'も', 'に', 'で'])
        .map(|(_, r)| r)
        .filter(|r| !r.is_empty())
        .unwrap_or(stem);
    let is_exact_verb = |w: &str| {
        is_godan_verb_dict(w) || is_ichidan_verb_dict(w) || matches!(w, "する" | "くる" | "来る")
    };
    if [stem, last]
        .iter()
        .any(|w| !is_nounish(w) && is_exact_verb(w))
    {
        return true;
    }
    // Past verb (たべた / おくれた); あなた/あした excluded inside the helper.
    is_unit16_verb_past_before(tokens, plain_text, no_byte, false)
}

/// Host before おかげ / せい: Noun+の, plain verb/い-adj (incl. past / ている / ない), な-adj+な.
fn unit19_okage_sei_host_ok(tokens: &[AnalyzedToken], plain_text: &str, at_byte: usize) -> bool {
    let before = &plain_text[..at_byte];
    if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    // Copula だ rejects (×元気だおかげで), but verb past 〜んだ/〜いだ and だった are hosts.
    let da_is_ok_past = before.ends_with("だった")
        || (before.ends_with('だ')
            && is_unit16_verb_past_before(tokens, plain_text, at_byte, false));
    let polite_or_copula = before.ends_with("ます")
        || before.ends_with("ません")
        || before.ends_with("ました")
        || before.ends_with("ませんでした")
        || before.ends_with("です")
        || (before.ends_with('だ') && !da_is_ok_past);
    let bare_te_de = (before.ends_with('て') || before.ends_with('で'))
        && !before.ends_with("ている")
        && !before.ends_with("でいる")
        && !before.ends_with("ていない")
        && !before.ends_with("でいない");
    if polite_or_copula || bare_te_de {
        return false;
    }
    if before.ends_with("だった") {
        return true;
    }

    if let Some((tok_idx, _)) = token_index_at_byte(tokens, at_byte) {
        if tok_idx == 0 {
            return false;
        }
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "punctuation" {
            return false;
        }
        if prev.surface == "の" {
            if tok_idx >= 2 {
                let host = &tokens[tok_idx - 2];
                // ×練習したのおかげで / ×行くのせいで — no の after verb/adj hosts.
                if matches!(host.pos.as_str(), "verb" | "i-adj" | "auxiliary") {
                    return false;
                }
                if matches!(
                    host.pos.as_str(),
                    "noun" | "pronoun" | "number" | "suffix" | "na-adj"
                ) {
                    return true;
                }
            }
            // Shattered kana: reject only when the host before の is clearly a verb
            // or い-adj form (dict / past). Kana nouns (ぼく/べんきょう/りょこう) stay.
            if let Some(stem) = before.strip_suffix('の') {
                let no_byte = at_byte - 'の'.len_utf8();
                if unit19_no_host_is_clear_verb_or_iadj(tokens, plain_text, stem, no_byte) {
                    return false;
                }
            }
            return hazu_shattered_host_ok(before);
        }
        if prev.surface == "な" {
            if tok_idx >= 2
                && (tokens[tok_idx - 2].pos == "na-adj"
                    || is_na_adjective_dict(&tokens[tok_idx - 2].surface))
            {
                return true;
            }
            return hazu_shattered_host_ok(before);
        }
        if prev.pos == "verb" {
            return !prev.surface.ends_with('て')
                && !prev.surface.ends_with('で')
                && !prev.surface.ends_with("ます")
                && !prev.surface.ends_with("ました");
        }
        if prev.pos == "i-adj" {
            return !prev.surface.ends_with("くて");
        }
        if prev.pos == "auxiliary" {
            return matches!(
                prev.surface.as_str(),
                "ない" | "なかった" | "たい" | "たかった" | "たくない" | "たくなかった" | "らしい"
            );
        }
        if prev.pos == "other" {
            return hazu_shattered_host_ok(before);
        }
    }
    hazu_shattered_host_ok(before)
}

/// Reject せい when it is glued inside a lookalike word (先生/学生/製/性/… / たいせい…).
fn unit19_sei_lookalike_before(before: &str) -> bool {
    if before.is_empty() {
        return true;
    }
    // Host particle/predicate endings are fine.
    if before.ends_with('の') || before.ends_with('な') {
        return false;
    }
    // Verb past (飲んだ/急いだ) and だった must not fall through to the final reject.
    if before.ends_with("だった")
        || before.ends_with("んだ")
        || before.ends_with("いだ")
        || before.ends_with("った")
        || before.ends_with("いた")
        || before.ends_with('た')
    {
        return false;
    }
    if hazu_shattered_host_ok(before) {
        // Still reject if the immediate kana/kanji run before せい is a known compound body
        // without の/な (e.g. たいせい, せんせい, がくせい).
        const BAD_SUFFIXES: &[&str] = &[
            "先",
            "学",
            "生",
            "徒",
            "人",
            "男",
            "女",
            "同",
            "個",
            "属",
            "人",
            "日",
            "本",
            "製",
            "正",
            "西",
            "晴",
            "一",
            "反",
            "再",
            "大",
            "勢",
            "姓",
            "成",
            "績",
            "たい",
            "せん",
            "がく",
            "せいと",
            "せいせい",
            "にほん",
            "だん",
            "じょ",
            "せいせき",
            "はん",
            "いっ",
            "おお",
        ];
        // If before already ends with plain verb/adj morphology, not a lookalike compound.
        if before.ends_with("ない")
            || before.ends_with("なかった")
            || before.ends_with("かった")
            || before.ends_with("いる")
            || before.ends_with('た')
            || before.ends_with('だ')
            || before.ends_with('う')
            || before.ends_with('く')
            || before.ends_with('ぐ')
            || before.ends_with('す')
            || before.ends_with('つ')
            || before.ends_with('ぬ')
            || before.ends_with('ぶ')
            || before.ends_with('む')
            || before.ends_with('る')
            || before.ends_with('い')
        {
            return false;
        }
        return BAD_SUFFIXES.iter().any(|s| before.ends_with(s));
    }
    true
}

/// Host-anchored 〜おかげで / おかげだ / おかげです / おかげさま(で) / おかげ様で.
/// Decision: lexicalized おかげさまで / お陰様で / お蔭様で are tagged (gratitude).
/// Kanji お陰 / お蔭 are accepted.
/// Sentence-initial おかげで、 (comma) is tagged. Rejects metalinguistic 「おかげで」… quotes.
fn match_okage_de(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let (stem_len, after) = if let Some(a) = rest.strip_prefix("おかげ") {
            ("おかげ".len(), a)
        } else if let Some(a) = rest.strip_prefix("お陰") {
            ("お陰".len(), a)
        } else if let Some(a) = rest.strip_prefix("お蔭") {
            ("お蔭".len(), a)
        } else {
            continue;
        };
        let Some(tail_len) = unit19_okage_tail_len(after) else {
            continue;
        };
        let phrase_bytes = stem_len + tail_len;
        if unit19_is_quoted_mention(plain_text, i, phrase_bytes) {
            continue;
        }
        let is_sama = after.starts_with("さま") || after.starts_with('様');
        // Optional: sentence-initial おかげで、 (comma-continued clause), not bare おかげで。
        // Allow decorative 🌸/😀 prefixes before the stem.
        let before_stem = &plain_text[..i];
        let sentence_initial = before_stem.is_empty()
            || before_stem.chars().all(|c| {
                c.is_whitespace()
                    || matches!(c, '。' | '！' | '？' | '!' | '?' | '\n')
                    || (!is_kana(c) && !is_kanji(c) && !is_jp_punctuation(c))
            })
            || before_stem
                .chars()
                .rev()
                .find(|c| !c.is_whitespace())
                .is_none_or(|c| matches!(c, '。' | '！' | '？' | '!' | '?' | '\n'));
        let after_phrase = &plain_text[i + phrase_bytes..];
        let initial_okage_de =
            sentence_initial && after.starts_with('で') && after_phrase.starts_with('、');
        if is_sama || initial_okage_de || unit19_okage_sei_host_ok(tokens, plain_text, i) {
            return Some("〈okage-de〉".into());
        }
    }
    None
}

/// Host-anchored 〜せいで / せいだ / せいか / せいです.
/// CRITICAL: bare せい is dangerous — require の / plain / な host and free-noun せい.
/// Decision: kanji 所為 is SKIPPED (rare). 運動不足のせいか may co-tag with yasui-nikui.
fn match_sei_de(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        // Skip rare kanji 所為 entirely (documented decision).
        if rest.starts_with("所為") {
            continue;
        }
        let Some(after) = rest.strip_prefix("せい") else {
            continue;
        };
        let Some(tail_len) = unit19_sei_tail_len(after) else {
            continue;
        };
        let phrase_bytes = "せい".len() + tail_len;
        if unit19_is_quoted_mention(plain_text, i, phrase_bytes) {
            continue;
        }
        let before = &plain_text[..i];
        if unit19_sei_lookalike_before(before) {
            continue;
        }
        if unit19_okage_sei_host_ok(tokens, plain_text, i) {
            return Some("〈sei-de〉".into());
        }
    }
    None
}

fn unit19_adj_host_before(tokens: &[AnalyzedToken], plain_text: &str, at_byte: usize) -> bool {
    let before = &plain_text[..at_byte];
    if before.is_empty() {
        return false;
    }
    if let Some(stem) = before.strip_suffix('な') {
        if stem.is_empty() {
            return false;
        }
        if let Some((tok_idx, _)) = token_index_at_byte(tokens, at_byte - 'な'.len_utf8())
            && tok_idx > 0
            && (tokens[tok_idx - 1].pos == "na-adj"
                || is_na_adjective_dict(&tokens[tok_idx - 1].surface))
        {
            return true;
        }
        return is_na_adjective_dict(stem)
            || stem
                .chars()
                .next_back()
                .is_some_and(|c| is_kanji(c) || is_kana(c));
    }
    if looks_like_shii_i_adj_host_surface(before)
        || is_sou_i_adj_full(&before.chars().collect::<Vec<_>>())
        || is_shattered_kana_iadj_before(before)
    {
        return true;
    }
    if before.ends_with("かった") || before.ends_with("くない") || before.ends_with("くなかった")
    {
        return before.chars().count() >= 3;
    }
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, at_byte)
        && tok_idx > 0
        && tokens[tok_idx - 1].pos == "i-adj"
    {
        return true;
    }
    if before.ends_with('い') && !before.ends_with("ない") && is_i_adjective_dict_form(before) {
        return true;
    }
    // Shattered: …い at end with kana/kanji stem
    if before.ends_with('い') && before.chars().count() >= 2 {
        let stem = before.trim_end_matches('い');
        if stem.chars().any(|c| is_kanji(c) || is_kana(c)) {
            return is_i_adjective_dict_form(before)
                || looks_like_shii_i_adj_host_surface(before)
                || is_shattered_kana_iadj_before(before);
        }
    }
    false
}

fn unit19_tame_trap_at(plain_text: &str, tame_byte: usize) -> bool {
    let rest = &plain_text[tame_byte..];
    // Lexical compounds / verbs — not grammar ため(に).
    if rest.starts_with("ためし")
        || rest.starts_with("ためらい")
        || rest.starts_with("ためらう")
        || rest.starts_with("ためらっ")
        || rest.starts_with("ためる")
        || rest.starts_with("ためっ")
        || rest.starts_with("ためいき")
        || rest.starts_with("ため息")
        || rest.starts_with("ため池")
        || rest.starts_with("溜め池")
        || rest.starts_with("ためになる")
        || rest.starts_with("ためになり")
        || rest.starts_with("ためになった")
    {
        return true;
    }
    let before = &plain_text[..tame_byte];
    if before.ends_with('試') || before.ends_with("だめ") || before.ends_with("ダメ") {
        return true;
    }
    // 貯める / 溜め — surface may be ためる already handled; kanji stems:
    if rest.starts_with("溜め") || before.ends_with('貯') || before.ends_with('溜') {
        return true;
    }
    false
}

/// True when a suffix of `before` is a lexical i-adjective ending in ない
/// (少ない, 危ない, つまらない, だらしない, …), including common kana readings.
fn unit19_cause_nai_iadj_suffix(before: &str) -> bool {
    if !before.ends_with("ない") {
        return false;
    }
    // Explicit kana readings that may not share the kanji surface in the lexicon.
    if before.ends_with("すくない")
        || before.ends_with("あぶない")
        || before.ends_with("つまらない")
        || before.ends_with("だらしない")
    {
        return true;
    }
    let chars: Vec<char> = before.chars().collect();
    // Try short trailing windows (adj stems are short); avoid scanning the whole clause.
    let max = chars.len().min(8);
    for len in 3..=max {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if cand.ends_with("ない") && is_i_adjective_dict_form(&cand) {
            return true;
        }
    }
    false
}

/// Cause hosts ending in ない: state/existence, lexical ない-adjectives, くない,
/// じゃない, and Vていない(かった). Volitional verb + ないために stays purpose.
fn unit19_cause_state_nai_before(before: &str) -> bool {
    if before.ends_with("がない")
        || before.ends_with("はない")
        || before.ends_with("もない")
        || before.ends_with("がいない")
        || before.ends_with("はいない")
        || before.ends_with("もいない")
        || before.ends_with("足りない")
        || before.ends_with("たりない")
        || before.ends_with("できない")
        || before.ends_with("出来ない")
    {
        return true;
    }
    // Progressive / resultative negative (and past)
    if before.ends_with("ていない")
        || before.ends_with("でいない")
        || before.ends_with("ていなかった")
        || before.ends_with("でいなかった")
    {
        return true;
    }
    // い-adj negative conjugation (安くない / 安くなかった)
    if before.ends_with("くない")
        || before.ends_with("くなかった")
        || before.ends_with("じゃない")
        || before.ends_with("じゃなかった")
    {
        return true;
    }
    unit19_cause_nai_iadj_suffix(before)
}

/// Cause-only tail check. Keeps `unit17_tame_tail_ok` unchanged for purpose.
/// Extra acceptances vs purpose: notice-style `ため` + kanji, and `ためだそう`.
fn unit19_tame_cause_tail_ok(rest: &str) -> bool {
    if unit17_tame_tail_ok(rest) {
        return true;
    }
    // ためだそうです / ためだろう / ためだった — hearsay / conjecture / past copula.
    if let Some(after) = rest.strip_prefix("ためだそう") {
        return after.is_empty()
            || after.starts_with('で')
            || after.starts_with('だ')
            || after.starts_with(|c: char| {
                is_jp_punctuation(c) || matches!(c, 'よ' | 'ね' | 'な' | 'と' | 'が')
            })
            || after.starts_with("って");
    }
    if let Some(after) = rest
        .strip_prefix("ためだろう")
        .or_else(|| rest.strip_prefix("ためだった"))
    {
        return after.is_empty()
            || after.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'か' | 'と' | 'が')
            })
            || after.starts_with("から")
            || after.starts_with("けど")
            || after.starts_with("って");
    }
    // Notice style: 台風のため休校。 / 故障のため運休。 (ため + kanji, not ために/ための/ためだ…)
    if let Some(after) = rest.strip_prefix("ため") {
        if after.starts_with('に')
            || after.starts_with('の')
            || after.starts_with('だ')
            || after.starts_with('で')
            || after.starts_with("し")
            || after.starts_with("ら")
            || after.starts_with("っ")
        {
            return false;
        }
        return after.chars().next().is_some_and(is_kanji);
    }
    false
}

/// Host-anchored cause 〜ため(に): past verb / event-cause Nの / adjective + ため(に).
/// Leaves dictionary-verb purpose and beneficiary Nの to `〈tame-ni〉`. Never double-tags.
fn match_tame_ni_cause(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if !rest.starts_with("ため") || !unit19_tame_cause_tail_ok(rest) {
            continue;
        }
        if unit19_tame_trap_at(plain_text, i) {
            continue;
        }
        // Quote only the full ため phrase span when clearly 「ため」 alone.
        if unit19_is_quoted_mention(plain_text, i, "ため".len()) {
            continue;
        }
        let before = &plain_text[..i];
        // ていた / でいた / だった hosts (is_unit16_verb_past deliberately skips these).
        if before.ends_with("ていた") || before.ends_with("でいた") || before.ends_with("だった")
        {
            return Some("〈tame-ni-cause〉".into());
        }
        // Negative past verb cause: 行けなかったため (is_unit16_verb_past rejects なかった).
        if before.ends_with("なかった")
            && !before.ends_with("ではなかった")
            && !before.ends_with("じゃなかった")
            && before.chars().count() > 4
        {
            return Some("〈tame-ni-cause〉".into());
        }
        // Affirmative past verb cause: 遅れたため / 悪化したために
        if is_unit16_verb_past_before(tokens, plain_text, i, false) {
            return Some("〈tame-ni-cause〉".into());
        }
        // Event-cause noun + の
        if let Some(stem) = before.strip_suffix('の')
            && unit19_is_event_cause_noun_stem(stem)
            && unit17_noun_no_before(tokens, plain_text, i)
        {
            return Some("〈tame-ni-cause〉".into());
        }
        // State ない cause only (お金がないために); skip purpose 失敗しないために.
        if unit19_cause_state_nai_before(before) {
            return Some("〈tame-ni-cause〉".into());
        }
        // Adjective cause: 忙しいため / 不便なために (not verb+ない).
        if before.ends_with("ない") && !unit19_cause_state_nai_before(before) {
            continue;
        }
        if unit19_adj_host_before(tokens, plain_text, i) {
            return Some("〈tame-ni-cause〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 19 part 2: 〈wake-da〉, 〈wake-dewa-nai〉, 〈wake-ga-nai〉, 〈kara-koso〉
// ---------------------------------------------------------------------------

/// Longest-match order when scanning わけ/訳 (never double-tag):
/// 1) skip Unit 23 わけにはいかない / わけにもいかない
/// 2) わけではない family → 〈wake-dewa-nai〉
/// 3) わけがない / casual わけない → 〈wake-ga-nai〉
/// 4) わけだ family → 〈wake-da〉
///
/// Decide-and-document:
/// - だからこそ at sentence start: TAG 〈kara-koso〉
/// - どういうわけか / わけもなく: REJECT (all wake-* gates)
/// - 訳 kanji accepted as alt of わけ for the three wake families
fn unit19_wake_stem_at(rest: &str) -> Option<(&str, usize)> {
    if let Some(after) = rest.strip_prefix("わけ") {
        return Some((after, "わけ".len()));
    }
    if let Some(after) = rest.strip_prefix('訳') {
        return Some((after, '訳'.len_utf8()));
    }
    None
}

/// Lexical / Unit-23 traps that must not tag as any wake-* gate.
fn unit19_wake_lexical_trap(plain_text: &str, wake_byte: usize, stem_len: usize) -> bool {
    let before = &plain_text[..wake_byte];
    let after = &plain_text[wake_byte + stem_len..];
    let stem = &plain_text[wake_byte..wake_byte + stem_len];

    // 言い訳 / bare いいわけ… ; allow clause-linker + いいわけ (ば/て/で/も/と/が/に/、)
    if before.ends_with("いい") {
        let head = before.strip_suffix("いい").unwrap_or("");
        if !head.ends_with(['ば', 'て', 'で', 'も', 'と', 'が', 'に', '、']) {
            return true;
        }
    }

    // 言訳 / 申し訳 / もうしわけ / 内訳 / 翻訳 / 通訳
    if before.ends_with('言')
        || before.ends_with("もうし")
        || before.ends_with("申し")
        || before.ends_with('内')
        || before.ends_with('翻')
        || before.ends_with('通')
        || before.ends_with('分')
    {
        return true;
    }

    // Translation 訳: 英訳/和訳/対訳/直訳/重訳, Nの訳 (not の+訳がない), 訳を…, 訳す/訳し…
    if stem == "訳"
        && (before.ends_with('英')
            || before.ends_with('和')
            || before.ends_with('対')
            || before.ends_with('直')
            || before.ends_with('重')
            || (before.ends_with('の') && unit19_wake_ga_nai_tail_len(after, before).is_none())
            || after.starts_with('を')
            || after
                .chars()
                .next()
                .is_some_and(|c| matches!(c, 'す' | 'し' | 'さ' | 'せ' | 'そ')))
    {
        return true;
    }

    // 分ける / わける / わけて / わけた (not grammar わけだ/で/か)
    if after.starts_with('る')
        || after.starts_with("られ")
        || after.starts_with("よう")
        || after.starts_with('て')
        || after.starts_with('た')
        || after.starts_with("ます")
        || after.starts_with("まし")
        || after.starts_with("ませ")
    {
        return true;
    }
    // をわけない — object of 分ける, not casual わけない
    if before.ends_with('を') && after.starts_with("ない") {
        return true;
    }

    // わけがわからない / 訳が分からない
    if after.starts_with("がわから")
        || after.starts_with("が分から")
        || after.starts_with("がわかん")
        || after.starts_with("が分かん")
    {
        return true;
    }

    // わけもなく (lexicalized "for no particular reason")
    if after.starts_with("もなく") {
        return true;
    }

    // どういうわけか (and どういうわけ… lexicalized "somehow")
    if before.ends_with("どういう") || before.ends_with("どうゆう") {
        return true;
    }

    // Unit 23: わけにはいかない / わけにもいかない (never wake-*)
    if after.starts_with("にはいか")
        || after.starts_with("にもいか")
        || after.starts_with("にはいけ")
        || after.starts_with("にもいけ")
        || after.starts_with("には行")
        || after.starts_with("にも行")
    {
        return true;
    }

    false
}

fn unit19_wake_dewa_nai_tail_len(after: &str) -> Option<usize> {
    // Longest first.
    const TAILS: &[&str] = &[
        "じゃありません",
        "ではありません",
        "ではなかった",
        "じゃなかった",
        "でもなかった",
        "ではない",
        "でもない",
        "じゃない",
        "ではなく",
        "じゃなく",
    ];
    for t in TAILS {
        if after.starts_with(t) {
            return Some(t.len());
        }
    }
    None
}

fn unit19_wake_casual_nai_boundary(after_nai: &str) -> bool {
    after_nai.is_empty()
        || after_nai.starts_with(|c: char| is_jp_punctuation(c) || matches!(c, 'よ' | '！' | '？'))
        || after_nai.starts_with("だろう")
        || after_nai.starts_with("でしょう")
        || after_nai.starts_with("です")
        || after_nai.starts_with("と思")
        || after_nai.starts_with("じゃ")
        || after_nai.starts_with("だろ")
        || after_nai.starts_with("んだ")
        || after_nai.starts_with("って")
        || after_nai.starts_with("し、")
        || after_nai.starts_with("から")
        || after_nai.starts_with('か')
}

fn unit19_wake_ga_nai_tail_len(after: &str, before: &str) -> Option<usize> {
    // Longest first among が/は + ない family.
    if after.starts_with("がありません") {
        return Some("がありません".len());
    }
    if after.starts_with("はありません") {
        return Some("はありません".len());
    }
    if after.starts_with("がなかった") {
        return Some("がなかった".len());
    }
    if after.starts_with("はなかった") {
        return Some("はなかった".len());
    }
    if after.starts_with("がない") {
        return Some("がない".len());
    }
    if after.starts_with("はない") {
        return Some("はない".len());
    }
    // Casual drop-が: わけない / 訳ない — sentence-final or allowed boundary.
    // NOT after を (ケーキをわけない) — handled in lexical trap, but guard here too.
    if before.ends_with('を') {
        return None;
    }
    if let Some(rem) = after.strip_prefix("ない")
        && unit19_wake_casual_nai_boundary(rem)
    {
        return Some("ない".len());
    }
    None
}

fn unit19_wake_da_tail_len(after: &str) -> Option<usize> {
    // Never steal longer wake families or Unit 23.
    if unit19_wake_dewa_nai_tail_len(after).is_some() {
        return None;
    }
    // わけなんです / わけなんだ — check before other wake-da / ga-nai rejects.
    if after.starts_with("なんです") {
        return Some("なんです".len());
    }
    if let Some(rem) = after.strip_prefix("なんだ") {
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(
                        c,
                        'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'と' | 'が'
                    )
            })
            || rem.starts_with("から")
            || rem.starts_with("けど")
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some("なんだ".len());
        }
        return None;
    }
    if after.starts_with("がありません")
        || after.starts_with("はありません")
        || after.starts_with("がなかった")
        || after.starts_with("はなかった")
        || after.starts_with("がない")
        || after.starts_with("はない")
        || after.starts_with("にはいか")
        || after.starts_with("にもいか")
        || after.starts_with("にはいけ")
        || after.starts_with("にもいけ")
        || after.starts_with("には行")
        || after.starts_with("にも行")
        || after.starts_with("もなく")
    {
        return None;
    }
    // Casual わけない belongs to wake-ga-nai, not wake-da.
    if let Some(rem) = after.strip_prefix("ない")
        && unit19_wake_casual_nai_boundary(rem)
    {
        return None;
    }

    if after.starts_with("です") {
        return Some("です".len());
    }
    if let Some(rem) = after.strip_prefix('だ') {
        if rem.starts_with('ん') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(
                        c,
                        'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'ぞ' | 'ぜ' | 'と' | 'が'
                    )
            })
            || rem.starts_with("から")
            || rem.starts_with("けど")
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some('だ'.len_utf8());
        }
        return None;
    }
    if let Some(rem) = after.strip_prefix('か') {
        // Reject わけから (から) and わけかも glued readings.
        if rem.starts_with('ら') || rem.starts_with('も') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c) || matches!(c, 'よ' | 'ね' | 'な' | 'と')
            })
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some('か'.len_utf8());
        }
        return None;
    }
    if let Some(rem) = after.strip_prefix('で') {
        // ではない / でもない already excluded; です handled above.
        if rem.starts_with('は') || rem.starts_with('も') {
            return None;
        }
        if rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c)
                    || matches!(c, 'よ' | 'ね' | 'な' | 'わ' | 'さ' | 'と' | 'は' | 'も')
            })
            || rem.starts_with("って")
            || rem
                .chars()
                .next()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
        {
            return Some('で'.len_utf8());
        }
    }
    None
}

/// Host before わけ/訳: plain verb/adj, の, な, である, or という (for というわけ).
fn unit19_wake_host_ok(tokens: &[AnalyzedToken], plain_text: &str, at_byte: usize) -> bool {
    let before = &plain_text[..at_byte];
    if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
        return false;
    }
    // である / というわけ / demonstrative＋いうわけ (そういうわけで…); shattered
    // verb-boundary logic otherwise rejects いう after そう/こう/ああ.
    if before.ends_with("である")
        || before.ends_with("という")
        || before.ends_with("そういう")
        || before.ends_with("こういう")
        || before.ends_with("ああいう")
    {
        return true;
    }
    // N/pronoun/suffix + な + わけ (専門家なわけではない); hazu only allows na-adj + な.
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, at_byte)
        && tok_idx >= 2
        && tokens[tok_idx - 1].surface == "な"
        && matches!(
            tokens[tok_idx - 2].pos.as_str(),
            "noun" | "pronoun" | "suffix"
        )
    {
        return true;
    }
    // Mirror hazu: reject polite / copula だ / bare te-form.
    hazu_host_ok(tokens, plain_text, at_byte)
}

fn unit19_match_wake_at(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    family: &str,
) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some((after, stem_len)) = unit19_wake_stem_at(rest) else {
            continue;
        };
        if unit19_wake_lexical_trap(plain_text, i, stem_len) {
            continue;
        }
        let before = &plain_text[..i];
        let (tail_len, gate) = match family {
            "dewa-nai" => match unit19_wake_dewa_nai_tail_len(after) {
                Some(n) => (n, "〈wake-dewa-nai〉"),
                None => continue,
            },
            "ga-nai" => match unit19_wake_ga_nai_tail_len(after, before) {
                Some(n) => (n, "〈wake-ga-nai〉"),
                None => continue,
            },
            "da" => match unit19_wake_da_tail_len(after) {
                Some(n) => (n, "〈wake-da〉"),
                None => continue,
            },
            _ => continue,
        };
        let phrase_bytes = stem_len + tail_len;
        if unit19_is_quoted_mention(plain_text, i, phrase_bytes)
            || unit19_is_quoted_mention(plain_text, i, stem_len)
        {
            continue;
        }
        if unit19_wake_host_ok(tokens, plain_text, i) {
            return Some(gate.into());
        }
    }
    None
}

/// Host-anchored 〜わけではない / わけじゃない / わけでもない / わけではありません (+ 訳).
fn match_wake_dewa_nai(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    unit19_match_wake_at(tokens, plain_text, "dewa-nai")
}

/// Host-anchored 〜わけがない / わけがありません / casual わけない (+ 訳).
fn match_wake_ga_nai(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    unit19_match_wake_at(tokens, plain_text, "ga-nai")
}

/// Host-anchored 〜わけだ / わけです / わけか / わけで / というわけ(+だ/です) (+ 訳).
/// Skips わけではない / わけがない / わけない / わけにはいかない (longest-match).
fn match_wake_da(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    unit19_match_wake_at(tokens, plain_text, "da")
}

fn unit19_kara_koso_tail_ok(after: &str) -> bool {
    after.is_empty()
        || after.starts_with(|c: char| {
            is_jp_punctuation(c) || matches!(c, 'と' | 'よ' | 'ね' | 'な' | 'わ' | 'さ')
        })
        || after.starts_with("って")
        || after
            .chars()
            .next()
            .is_some_and(|c| is_kanji(c) || is_kana(c))
}

/// Host for からこそ: plain verb/i-adj, or だ (N/な-adj + だ).
/// Decision: sentence-initial だからこそ is tagged.
fn unit19_kara_koso_host_ok(tokens: &[AnalyzedToken], plain_text: &str, at_byte: usize) -> bool {
    let before = &plain_text[..at_byte];
    if before.is_empty() {
        return false;
    }
    // だ (incl. sentence-start だからこそ). Reject ×のでこそ via not matching からこそ.
    if before.ends_with('だ') {
        return true;
    }
    // Formation does not use の/な alone before からこそ (need だ for N/na-adj).
    if before.ends_with('の') || before.ends_with('な') {
        return false;
    }
    if before.ends_with("ます")
        || before.ends_with("ません")
        || before.ends_with("ました")
        || before.ends_with("ませんでした")
        || before.ends_with("です")
        || ((before.ends_with('て') || before.ends_with('で'))
            && !before.ends_with("ている")
            && !before.ends_with("でいる")
            && !before.ends_with("ていない")
            && !before.ends_with("でいない"))
    {
        return false;
    }

    if let Some((tok_idx, _)) = token_index_at_byte(tokens, at_byte) {
        if tok_idx == 0 {
            return false;
        }
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "punctuation" {
            return false;
        }
        if prev.pos == "verb" {
            return !prev.surface.ends_with('て')
                && !prev.surface.ends_with('で')
                && !prev.surface.ends_with("ます")
                && !prev.surface.ends_with("ました");
        }
        if prev.pos == "i-adj" {
            return !prev.surface.ends_with("くて");
        }
        if prev.pos == "auxiliary" {
            return matches!(
                prev.surface.as_str(),
                "ない"
                    | "なかった"
                    | "だった"
                    | "たい"
                    | "たかった"
                    | "たくない"
                    | "たくなかった"
                    | "らしい"
            );
        }
        if prev.pos == "other" {
            return unit19_kara_koso_shattered_host_ok(before);
        }
        // Bare noun / na-adj without だ → reject (×学生からこそ / ×静かからこそ).
        return false;
    }
    unit19_kara_koso_shattered_host_ok(before)
}

fn unit19_kara_koso_shattered_host_ok(before: &str) -> bool {
    if before.is_empty()
        || before.ends_with("ます")
        || before.ends_with("ません")
        || before.ends_with("ました")
        || before.ends_with("ませんでした")
        || before.ends_with('て')
        || before.ends_with('で')
        || before.ends_with("です")
        || before.ends_with('だ')
        || before.ends_with('の')
        || before.ends_with('な')
    {
        // だ is handled in the caller; shattered path should not see it as "plain".
        if before.ends_with('だ') {
            return true;
        }
        return false;
    }
    let chars: Vec<char> = before.chars().collect();
    if looks_like_shii_i_adj_host_surface(before) || is_sou_i_adj_full(&chars) {
        return !before.ends_with("きれい") && !before.ends_with("きらい");
    }
    if (before.ends_with("ない")
        || before.ends_with("かった")
        || before.ends_with("った")
        || before.ends_with('た'))
        && !before.ends_with("あした")
        && !before.ends_with("あなた")
    {
        return true;
    }
    is_shattered_kana_iadj_before(before) || is_shattered_verb_dict_before(before)
}

/// kara-reason tails (`だから` / `ないから` / …) excluding Unit 19 `〜からこそ`.
fn match_kara_reason_tail_excluding_koso(
    cleaned: &str,
    _tokens: &[AnalyzedToken],
    plain_text: &str,
) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(after) = rest.strip_prefix(cleaned) else {
            continue;
        };
        // だからこそ / ないからこそ belong to 〈kara-koso〉, not kara-reason.
        if after.starts_with("こそ") {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

/// Host-anchored 〜からこそ (emphatic reason). Tags だからこそ even at sentence start.
/// Rejects bare こそ and ×のでこそ (those strings never match `からこそ`).
fn match_kara_koso(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("からこそ") else {
            continue;
        };
        if !unit19_kara_koso_tail_ok(after) {
            continue;
        }
        let phrase_bytes = "からこそ".len();
        if unit19_is_quoted_mention(plain_text, i, phrase_bytes) {
            continue;
        }
        if unit19_kara_koso_host_ok(tokens, plain_text, i) {
            return Some("〈kara-koso〉".into());
        }
    }
    None
}

fn unit17_is_conformative_or_simile_youni(before: &str, after: &str) -> bool {
    if before.ends_with("ている") || before.ends_with("でいる") {
        return true;
    }
    let trimmed_after = after.trim_start_matches(char::is_whitespace);
    if (before.ends_with("言う") || before.ends_with("いう") || before.ends_with("述べる"))
        && trimmed_after.starts_with(['、', ','])
    {
        return true;
    }
    let after_clause =
        trimmed_after.trim_start_matches(|c: char| c == '、' || c == ',' || c.is_whitespace());
    (before.ends_with("思う") || before.ends_with("おもう"))
        && ["いか", "でき", "進ま", "すすま", "なら"]
            .iter()
            .any(|p| after_clause.starts_with(p))
}

/// Host-anchored 〜ように purpose (`Verb [Plain non-past / potential / ない / sentence-final ます] + ように`).
/// Rejects ようにする, ようになる, ようだ, Noun+のように, demonstratives, ように見える/聞こえる,
/// conformative/simile ているように/言うように、/思うようにいかない,
/// Unit 24 ように言われた/頼む/伝える/注意され, and bare ように。.
fn match_you_ni_purpose(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("ように") else {
            continue;
        };
        if unit17_after_is_purpose_forbidden(after)
            || unit17_is_conformative_or_simile_youni(&plain_text[..i], after)
        {
            continue;
        }
        let allow_masu = unit17_after_is_sentence_end(after);
        if is_unit17_verb_host_before(tokens, plain_text, i, true, true, false, allow_masu) {
            return Some("〈you-ni-purpose〉".into());
        }
    }
    None
}

/// Host-anchored 〜ようにする (`Verb [Plain non-past / ない] + ように + <immediate する inflection>`).
/// Rejects どのようにしますか, そのようにしました, Noun+のようにする, non-adjacent する,
/// ようになる, ように見える, bare ようにする。, and ×ようする.
fn match_you_ni_suru(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("ように") else {
            continue;
        };
        if !unit17_after_is_suru_tail(after) {
            continue;
        }
        if is_unit17_verb_host_before(tokens, plain_text, i, true, true, false, false) {
            return Some("〈you-ni-suru〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 17 part 2: 〈made-ni〉, 〈yasui-nikui〉, 〈kata〉, 〈noni〉, 〈no-you-na〉, 〈koto-ga-aru-sometimes〉
// ---------------------------------------------------------------------------

const UNIT17_PART2_GODAN_DICTS: &[&str] = &[
    "乾く",
    "かわく",
    "滑る",
    "すべる",
    "傷つく",
    "きずつく",
    "育つ",
    "そだつ",
    "折る",
    "おる",
    "逃す",
    "のがす",
    "歌う",
    "うたう",
    "弾く",
    "ひく",
    "引く",
    "過ごす",
    "すごす",
    "眠る",
    "ねむる",
    "渡す",
    "わたす",
    "探す",
    "さがす",
    "貸す",
    "かす",
    "消す",
    "けす",
    "押す",
    "おす",
    "回す",
    "まわす",
    "落とす",
    "おとす",
    "直す",
    "なおす",
    "治す",
    "話す",
    "はなす",
    "出す",
    "だす",
    "返す",
    "かえす",
    "やる",
];

const UNIT17_PART2_ICHIDAN_STEMS: &[&str] = &[
    "割れ",
    "われ",
    "汚れ",
    "よごれ",
    "壊れ",
    "こわれ",
    "溶け",
    "とけ",
    "冷め",
    "さめ",
    "折れ",
    "おれ",
    "片付け",
    "かたづけ",
    "育て",
    "そだて",
    "建て",
    "たて",
    "立て",
    "捨て",
    "すて",
    "当て",
    "あて",
    "混ぜ",
    "まぜ",
    "乗せ",
    "のせ",
    "入れ",
    "いれ",
    "生き",
    "いき",
    "慣れ",
    "なれ",
    "忘れ",
    "わすれ",
    "覚え",
    "おぼえ",
    "疲れ",
    "つかれ",
    "教え",
    "おしえ",
    "伝え",
    "つたえ",
    "調べ",
    "しらべ",
    "並べ",
    "ならべ",
    "考え",
    "かんがえ",
    "始め",
    "はじめ",
    "続け",
    "つづけ",
    "止め",
    "とめ",
    "開け",
    "あけ",
    "閉め",
    "しめ",
    "見つけ",
    "みつけ",
    "落ち",
    "おち",
    "増え",
    "ふえ",
    "見え",
    "みえ",
    "聞こえ",
    "きこえ",
    "出来",
    "でき",
    "眠れ",
    "ねむれ",
];

const UNIT17_PART2_ICHIDAN_TE_DE_STEMS: &[&str] = &[
    "育て",
    "そだて",
    "建て",
    "たて",
    "立て",
    "捨て",
    "すて",
    "当て",
    "あて",
    "混ぜ",
    "まぜ",
    "乗せ",
    "のせ",
];

const UNIT17_STEM_NOUN_EXCEPTIONS: &[&str] = &[
    "休み",
    "やすみ",
    "遊び",
    "あそび",
    "帰り",
    "かえり",
    "終わり",
    "おわり",
    "始まり",
    "はじまり",
    "考え",
    "かんがえ",
    "調べ",
    "しらべ",
    "伝え",
    "つたえ",
    "教え",
    "おしえ",
    "覚え",
    "おぼえ",
    "答え",
    "こたえ",
    "疲れ",
    "つかれ",
    "笑い",
    "わらい",
    "泣き",
    "なき",
    "走り",
    "はしり",
    "泳ぎ",
    "およぎ",
    "買い",
    "かい",
    "話し",
    "はなし",
    "読み",
    "よみ",
    "書き",
    "かき",
    "使い",
    "つかい",
    "歩き",
    "あるき",
    "作り",
    "つくり",
    "行き",
    "いき",
];

const UNIT17_MADENI_TIME_SUFFIXES: &[&str] = &[
    "締め切り",
    "締切り",
    "締切",
    "夏休み",
    "冬休み",
    "春休み",
    "誕生日",
    "引っ越し",
    "月曜日",
    "火曜日",
    "水曜日",
    "木曜日",
    "金曜日",
    "土曜日",
    "日曜日",
    "週末",
    "月末",
    "年末",
    "年始",
    "正月",
    "連休",
    "今日",
    "明日",
    "昨日",
    "今週",
    "来週",
    "今月",
    "来月",
    "今年",
    "来年",
    "午前",
    "午後",
    "正午",
    "深夜",
    "夕方",
    "朝",
    "昼",
    "夜",
    "春",
    "夏",
    "秋",
    "冬",
    "休み",
    "期限",
    "期日",
    "予定",
    "会議",
    "試験",
    "試合",
    "テスト",
    "パーティー",
    "卒業",
    "出発",
    "到着",
    "開始",
    "終了",
    "帰国",
    "結婚",
    "旅行",
    "発表",
    "提出",
    "本番",
    "当日",
    "最初",
    "最後",
    "今度",
    "今回",
    "次回",
    "時半",
    "曜日",
    "時間",
    "時",
    "分",
    "秒",
    "日",
    "週",
    "月",
    "年",
    "頃",
    "ごろ",
];

const UNIT17_MADENI_KANA_WORDS: &[&str] = &[
    "げつようび",
    "かようび",
    "すいようび",
    "もくようび",
    "きんようび",
    "どようび",
    "にちようび",
    "じゅういちじ",
    "じゅうにじ",
    "なつやすみ",
    "ふゆやすみ",
    "はるやすみ",
    "こんしゅう",
    "らいしゅう",
    "しゅうまつ",
    "しゅっぱつ",
    "そつぎょう",
    "ぱーてぃー",
    "こんげつ",
    "らいげつ",
    "らいねん",
    "じゅうじ",
    "しめきり",
    "あさって",
    "ついたち",
    "ゆうがた",
    "きょう",
    "あした",
    "きのう",
    "ことし",
    "なんじ",
    "いちじ",
    "さんじ",
    "ろくじ",
    "しちじ",
    "はちじ",
    "ふつか",
    "みっか",
    "よっか",
    "いつか",
    "むいか",
    "なのか",
    "ようか",
    "ここのか",
    "とおか",
    "かいぎ",
    "しけん",
    "しあい",
    "てすと",
    "あす",
    "よる",
    "あさ",
    "ひる",
    "ごじ",
    "にじ",
    "よじ",
    "くじ",
    "いつ",
    "それ",
];

fn unit17_made_ni_after_is_continuous(after: &str) -> bool {
    let clause = after
        .split(['。', '！', '？', '!', '?'])
        .next()
        .unwrap_or(after);
    let mut cur = clause.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '、' | ','));
    for _ in 0..3 {
        let mut advanced = false;
        for adv in [
            "ずっと",
            "いつも",
            "毎日",
            "ここで",
            "そこに",
            "あそこで",
            "ここに",
            "そこに",
            "あそこに",
            "駅で",
            "図書館で",
            "部屋で",
            "家で",
            "学校で",
            "会社で",
            "東京に",
            "日本に",
        ] {
            if let Some(rest) = cur.strip_prefix(adv) {
                cur =
                    rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '、' | ','));
                advanced = true;
                break;
            }
        }
        if !advanced {
            break;
        }
    }
    for wait_pat in [
        "待って",
        "待ち",
        "待つ",
        "待た",
        "まって",
        "開いてい",
        "あいてい",
        "働いてい",
        "働きます",
        "働く",
        "はたらいてい",
        "はたらきます",
        "はたらく",
        "寝てい",
        "ねてい",
        "住んでい",
        "すんでい",
    ] {
        if cur.starts_with(wait_pat) {
            return true;
        }
    }
    // Kana 待つ: require a verb-form boundary so また連絡 / まつり / まちで / まちの are not rejected.
    // Do NOT treat の as a wait boundary (まちの図書館 = "town's library").
    if let Some(rem) = cur.strip_prefix("まち")
        && (rem.starts_with("ます")
            || rem.starts_with("まし")
            || rem.starts_with("ませ")
            || rem.starts_with("ながら")
            || rem.starts_with("続け")
            || rem.starts_with("つづけ")
            || rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c) || matches!(c, 'か' | 'よ' | 'ね' | 'わ' | 'さ')
            }))
    {
        return true;
    }
    if let Some(rem) = cur.strip_prefix("まつ")
        && (rem.is_empty()
            || rem.starts_with(|c: char| {
                is_jp_punctuation(c) || matches!(c, 'か' | 'よ' | 'ね' | 'の' | 'わ' | 'さ')
            })
            || rem.starts_with("から")
            || rem.starts_with("ので")
            || rem.starts_with("けど"))
    {
        return true;
    }
    if let Some(rem) = cur.strip_prefix("また")
        && (rem.starts_with("ない")
            || rem.starts_with("なかっ")
            || rem.starts_with("なけれ")
            || rem.starts_with("なく")
            || rem.starts_with("ず")
            || rem.starts_with("せ"))
    {
        return true;
    }
    for iru in ["います", "いました", "いません", "いる", "いた", "いない"] {
        if let Some(rem) = cur.strip_prefix(iru)
            && (rem.is_empty()
                || rem.starts_with(|c: char| {
                    is_jp_punctuation(c) || matches!(c, 'か' | 'よ' | 'ね' | 'の' | 'け' | 'と')
                })
                || rem.starts_with("から")
                || rem.starts_with("ので")
                || rem.starts_with("けど"))
        {
            return true;
        }
    }
    // Continuous progressive studying still rejects までに; bare 勉強する / してください
    // can be a deadline ("finish studying by…") and must remain taggable.
    for benkyou in [
        "勉強してい",
        "勉強してる",
        "勉強してた",
        "勉強してます",
        "勉強しつづけ",
        "勉強し続け",
        "べんきょうしてい",
        "べんきょうしてる",
        "べんきょうしてた",
        "べんきょうしてます",
        "べんきょうしつづけ",
        "べんきょうし続け",
    ] {
        if cur.starts_with(benkyou) {
            return true;
        }
    }
    false
}

/// True when `text` ends with a `UNIT17_MADENI_TIME_SUFFIXES` entry. Short suffixes
/// (`時` / `分` / `秒` / `日` / `週` / `月` / `年`) also need a digit or kanji-numeral
/// (etc.) prefix — same rule as the noun-host check for `までに`.
fn unit17_ends_with_madeni_time_suffix(text: &str) -> bool {
    for &suf in UNIT17_MADENI_TIME_SUFFIXES {
        if let Some(head) = text.strip_suffix(suf) {
            if matches!(suf, "時" | "分" | "秒" | "日" | "週" | "月" | "年") {
                let valid_prefix = head.chars().next_back().is_some_and(|c| {
                    is_digit_char(c)
                        || matches!(
                            c,
                            '一' | '二'
                                | '三'
                                | '四'
                                | '五'
                                | '六'
                                | '七'
                                | '八'
                                | '九'
                                | '十'
                                | '何'
                                | '今'
                                | '来'
                                | '先'
                                | '毎'
                                | '半'
                                | '当'
                                | '翌'
                                | '初'
                                | '休'
                                | '祝'
                                | '平'
                                | '曜'
                        )
                });
                if valid_prefix {
                    return true;
                }
                continue;
            }
            return true;
        }
    }
    false
}

/// Text after the last sentence/clause boundary in `before` (current clause only).
fn unit17_clause_after_last_boundary(before: &str) -> &str {
    let mut cut = 0;
    for (i, ch) in before.char_indices() {
        if matches!(ch, '。' | '！' | '？' | '!' | '?' | '、' | ',') {
            cut = i + ch.len_utf8();
        }
    }
    &before[cut..]
}

/// Calendar / clock atoms for a pure `から…までに` time span (kanji + kana).
/// Event nouns (`テスト` / `旅行` / `試験` / …) are intentionally excluded — those
/// make the stretch a reason/plan clause, not a continuous study window.
const UNIT17_KARA_MADENI_PURE_TIME_ATOMS: &[&str] = &[
    // Longer first so greedy strip prefers しあさって over あさって, じゅういちじ over いちじ, …
    "じゅういちがつ",
    "じゅうにがつ",
    "げつようび",
    "かようび",
    "すいようび",
    "もくようび",
    "きんようび",
    "どようび",
    "にちようび",
    "じゅういちじ",
    "じゅうにじ",
    "しあさって",
    "こんしゅう",
    "らいしゅう",
    "せんしゅう",
    "しゅうまつ",
    "いちがつ",
    "にがつ",
    "さんがつ",
    "よんがつ",
    "ごがつ",
    "ろくがつ",
    "しちがつ",
    "はちがつ",
    "くがつ",
    "じゅうがつ",
    "こんげつ",
    "らいげつ",
    "せんげつ",
    "らいねん",
    "ゆうがた",
    "あさって",
    "じゅうじ",
    "ごぜん",
    "ことし",
    "きょう",
    "あした",
    "きのう",
    "こんや",
    "いちじ",
    "さんじ",
    "ろくじ",
    "しちじ",
    "ななじ",
    "はちじ",
    "ごご",
    "ごじ",
    "くじ",
    "よじ",
    "にじ",
    "あす",
    "けさ",
    "よる",
    "あさ",
    "ひる",
    "月曜日",
    "火曜日",
    "水曜日",
    "木曜日",
    "金曜日",
    "土曜日",
    "日曜日",
    "明明後日",
    "夏休み",
    "冬休み",
    "春休み",
    "再来週",
    "再来月",
    "再来年",
    "今週末",
    "来週末",
    "今月末",
    "明後日",
    "週末",
    "月末",
    "月初",
    "年末",
    "年始",
    "正月",
    "連休",
    "今日",
    "明日",
    "昨日",
    "今週",
    "来週",
    "先週",
    "今月",
    "来月",
    "先月",
    "今年",
    "来年",
    "去年",
    "昨年",
    "午前",
    "午後",
    "正午",
    "深夜",
    "夕方",
    "今夜",
    "今朝",
    "昨晩",
    "お昼",
    "時半",
    "曜日",
    "時間",
    "春",
    "夏",
    "秋",
    "冬",
    "朝",
    "昼",
    "夜",
];

fn unit17_is_kara_madeni_time_numeral(c: char) -> bool {
    is_digit_char(c)
        || matches!(
            c,
            '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '何' | '半'
        )
}

const UNIT17_KARA_MADENI_NUMERAL_SUFFIXES: &[&str] = &[
    "がつ", "時半", "時間", "時", "分", "秒", "日", "週", "月", "年", "頃", "ごろ", "じ",
];

/// Digit / kanji-numeral + short clock/calendar suffix (`時` / `じ` / `がつ` / …).
fn unit17_strip_leading_numeral_time_suffix(s: &str) -> Option<&str> {
    let mut chars = s.char_indices();
    let (_, first) = chars.next()?;
    if !unit17_is_kara_madeni_time_numeral(first) {
        return None;
    }
    let mut last_num_end = first.len_utf8();
    for (i, c) in chars {
        if unit17_is_kara_madeni_time_numeral(c) {
            last_num_end = i + c.len_utf8();
            continue;
        }
        break;
    }
    let after_num = &s[last_num_end..];
    for &suf in UNIT17_KARA_MADENI_NUMERAL_SUFFIXES {
        if let Some(rest) = after_num.strip_prefix(suf) {
            return Some(rest);
        }
    }
    None
}

fn unit17_strip_leading_pure_time_atom(s: &str) -> Option<&str> {
    for &atom in UNIT17_KARA_MADENI_PURE_TIME_ATOMS {
        if let Some(rest) = s.strip_prefix(atom) {
            return Some(rest);
        }
    }
    unit17_strip_leading_numeral_time_suffix(s)
}

/// True when `between` (text after `から`, before `までに`) is only calendar/clock
/// material: day/date/time nouns in kanji or kana, numerals + `時`/`日`/`月`/`週`/
/// `がつ`/`じ`, linking `の`, and approximate `ごろ`/`頃` after a time atom
/// (`九時ごろ`). Anything else (verb te/de-forms, `ので` / `けど` / `し` / `なら` /
/// `のに`, objects with `を`/`が`, nouns like `旅行` / `家で`, …) means the `から`
/// is not a pure time-span partner — keep the `made-ni` tag.
fn unit17_kara_to_madeni_stretch_is_pure_time(between: &str) -> bool {
    let mut rem = between.trim_start_matches(|c: char| c.is_whitespace());
    if rem.is_empty() {
        return false;
    }
    let mut saw_atom = false;
    while !rem.is_empty() {
        if let Some(rest) = rem.strip_prefix('の') {
            rem = rest;
            continue;
        }
        // Softeners after a clock/calendar atom (九時ごろ / 九時頃) — same role as `の`.
        if let Some(rest) = rem.strip_prefix("ごろ") {
            rem = rest;
            continue;
        }
        if let Some(rest) = rem.strip_prefix('頃') {
            rem = rest;
            continue;
        }
        if let Some(rest) = unit17_strip_leading_pure_time_atom(rem) {
            saw_atom = true;
            rem = rest;
            continue;
        }
        return false;
    }
    saw_atom
}

/// True when `text` ends with a calendar/clock host suitable for `〈time〉から…までに`.
/// Uses the pure-time atom list (not event nouns like `試験` / `テスト` / `旅行`).
/// One trailing `ごろ` / `頃` is stripped first so `七時ごろから` matches like `七時から`.
fn unit17_ends_with_kara_madeni_time_host(text: &str) -> bool {
    let text = text
        .strip_suffix("ごろ")
        .or_else(|| text.strip_suffix('頃'))
        .unwrap_or(text);
    if UNIT17_KARA_MADENI_PURE_TIME_ATOMS
        .iter()
        .any(|atom| text.ends_with(atom))
    {
        return true;
    }
    for &suf in UNIT17_KARA_MADENI_NUMERAL_SUFFIXES {
        if let Some(head) = text.strip_suffix(suf)
            && head
                .chars()
                .next_back()
                .is_some_and(unit17_is_kara_madeni_time_numeral)
        {
            return true;
        }
    }
    false
}

/// Continuous study span `〈time〉から…までに` + study verb — not a deadline.
///
/// Algorithm (same-clause + pure time stretch):
/// 1. Take only the current clause of `before` (after the last `。` `！` `？` `!` `?` `、` `,`).
/// 2. Find the last `から` in that clause segment.
/// 3. Require the text immediately before that `から` to end with a calendar/clock
///    host (kanji day/time suffixes, kana `きょう` / `げつようび` / `ごご` / …,
///    numeral + `時`/`じ`/`がつ`). Rejects `これから` / `先生から` / `家から` /
///    `試験だから`.
/// 4. Require the stretch between that `から` and `までに` to be a **pure time
///    phrase** (only day/date/time nouns + `の`). Anything else — verb te/de-forms
///    (`始めて` / `よんで` / `見ないで` / `急いで`), `ので` / `けど` / `し` / `なら` /
///    `のに`, objects with `を`/`が`, nouns like `旅行`, locative `家で` — keeps the
///    tag. Pure stretches (`九時` / `あさって` / `金曜日` / `ゆうがた` / `きんようび`)
///    still trap.
/// 5. Require `after` (leading whitespace / `、` stripped) to **start with**
///    `勉強し` / `勉強する` / `べんきょうし` / `べんきょうする` (not mere contains).
///    So `今日から金曜日までに勉強の計画を出してください` stays tagged: 勉強の計画
///    is a noun object of 出す (one-off deadline), not the continuous-study trap.
///
/// So `七時から九時までに勉強します` / `月曜日から金曜日までに勉強します` /
/// `ごごからゆうがたまでに勉強します` / `きょうからあさってまでに勉強します` trap,
/// while cross-clause / te-form / reason cases stay taggable.
fn unit17_made_ni_kara_benkyou_trap(before: &str, after: &str) -> bool {
    let clause = unit17_clause_after_last_boundary(before);
    let Some(kara_rel) = clause.rfind("から") else {
        return false;
    };
    let before_kara = &clause[..kara_rel];
    if !unit17_ends_with_kara_madeni_time_host(before_kara) {
        return false;
    }
    let between = &clause[kara_rel + "から".len()..];
    if !unit17_kara_to_madeni_stretch_is_pure_time(between) {
        return false;
    }
    let trimmed = after.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '、' | ','));
    ["勉強し", "勉強する", "べんきょうし", "べんきょうする"]
        .iter()
        .any(|p| trimmed.starts_with(p))
}

fn unit17_made_ni_noun_host_before(
    tokens: &[AnalyzedToken],
    before: &str,
    made_byte: usize,
) -> bool {
    let Some(last_ch) = before.chars().next_back() else {
        return false;
    };
    if let Some((tok_idx, _)) = token_index_at_byte(tokens, made_byte - last_ch.len_utf8()) {
        let prev = &tokens[tok_idx];
        if matches!(
            prev.pos.as_str(),
            "particle" | "punctuation" | "conjunction" | "i-adj" | "na-adj"
        ) {
            return false;
        }
    }
    if unit17_ends_with_madeni_time_suffix(before) {
        return true;
    }
    for &kw in UNIT17_MADENI_KANA_WORDS {
        if let Some(head) = before.strip_suffix(kw)
            && unit17_kana_boundary_or_word_before(tokens, head)
        {
            return true;
        }
    }
    false
}

/// Host-anchored 〜までに (deadline `<Time / Event Noun / それ / いつ> + までに` or
/// `<Verb [Plain dict]> + までに`). Rejects continuous predicates (待つ/います/勉強している),
/// `から…までに` + 勉強/べんきょう spans, plain まで, past/ます/て verbs + までに, doubled に,
/// place nouns, and bare までに。.
fn match_made_ni(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("までに") else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty()
            || !before.chars().any(|c| is_kanji(c) || is_kana(c))
            || before.ends_with('に')
        {
            continue;
        }
        if after.starts_with('に')
            || after.starts_with("です")
            || after.starts_with("でした")
            || after.starts_with("だった")
            || (after.starts_with('だ') && unit17_after_is_sentence_end(&after['だ'.len_utf8()..]))
        {
            continue;
        }
        if unit17_made_ni_after_is_continuous(after) {
            continue;
        }
        if unit17_made_ni_kara_benkyou_trap(before, after) {
            continue;
        }
        if unit17_made_ni_noun_host_before(tokens, before, i)
            || is_unit17_verb_host_before(tokens, plain_text, i, true, false, false, false)
        {
            return Some("〈made-ni〉".into());
        }
    }
    None
}

/// Shared verb `ます`-stem recognizer for Unit 17 (`match_yasui_nikui` & `match_kata`).
/// Returns the matched stem slice within `before` when `before` ends with a valid verb ます-stem.
fn is_unit17_verb_masu_stem_before<'a>(
    tokens: &[AnalyzedToken],
    before: &'a str,
    byte_idx: usize,
) -> Option<&'a str> {
    let last_ch = before.chars().next_back()?;
    let valid_end = matches!(
        last_ch,
        'い' | 'き'
            | 'ぎ'
            | 'し'
            | 'じ'
            | 'ち'
            | 'に'
            | 'び'
            | 'み'
            | 'り'
            | 'え'
            | 'け'
            | 'げ'
            | 'せ'
            | 'ぜ'
            | 'て'
            | 'で'
            | 'ね'
            | 'へ'
            | 'べ'
            | 'め'
            | 'れ'
            | '見'
            | '来'
            | '出'
            | '着'
            | '寝'
            | '似'
            | '煮'
            | '居'
    );
    if !valid_end {
        return None;
    }

    let chars: Vec<char> = before.chars().collect();

    if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, byte_idx)
        && tok_start == byte_idx
        && tok_idx > 0
    {
        let prev = &tokens[tok_idx - 1];
        if prev.pos == "verb" {
            let te_form = prev.glosses.iter().any(|g| g == "(te-form)")
                || ((prev.surface.ends_with('て') || prev.surface.ends_with('で'))
                    && !UNIT16_ICHIDAN_TE_DE_STEMS
                        .iter()
                        .any(|s| prev.surface.ends_with(s))
                    && !UNIT17_PART2_ICHIDAN_TE_DE_STEMS
                        .iter()
                        .any(|s| prev.surface.ends_with(s)));
            if te_form
                || prev.surface == prev.lemma
                || prev.surface.ends_with("ます")
                || prev.surface.ends_with("ました")
                || prev.surface.ends_with("ません")
                || prev.surface.ends_with("ない")
                || prev.surface.ends_with("たい")
            {
                return None;
            }
            if (prev.glosses.iter().any(|g| g == "(masu-stem)")
                || is_masu_stem(&prev.surface, &prev.lemma))
                && let Some(matched) = before.get(before.len().saturating_sub(prev.surface.len())..)
                && matched == prev.surface
            {
                return Some(matched);
            }
            return None;
        }
        let is_shini = prev.surface == "に" && before.ends_with("死に");
        if !is_shini
            && matches!(
                prev.pos.as_str(),
                "particle"
                    | "conjunction"
                    | "punctuation"
                    | "adverb"
                    | "pronoun"
                    | "i-adj"
                    | "na-adj"
                    | "number"
                    | "auxiliary"
            )
        {
            return None;
        }
        if prev.pos == "noun"
            && lexicon_has_surface(&prev.surface)
            && !UNIT17_STEM_NOUN_EXCEPTIONS.contains(&prev.surface.as_str())
        {
            return None;
        }
    }

    if matches!(last_ch, 'て' | 'で')
        && !UNIT16_ICHIDAN_TE_DE_STEMS
            .iter()
            .any(|s| before.ends_with(s))
        && !UNIT17_PART2_ICHIDAN_TE_DE_STEMS
            .iter()
            .any(|s| before.ends_with(s))
    {
        return None;
    }
    if matches!(last_ch, 'に' | 'へ') && !before.ends_with("死に") {
        return None;
    }

    if last_ch == 'し' {
        let before_shi = &before[..before.len() - 'し'.len_utf8()];
        let pchars: Vec<char> = before_shi.chars().collect();
        for len in (1..=5.min(pchars.len())).rev() {
            let cand: String = pchars[pchars.len() - len..].iter().collect();
            if lexicon_has_kind(&cand, WordKind::SuruNoun) {
                let total_len = cand.len() + 'し'.len_utf8();
                return Some(&before[before.len() - total_len..]);
            }
        }
        if before_shi.is_empty()
            || before_shi.chars().next_back().is_some_and(|c| {
                !is_hiragana(c)
                    || matches!(c, 'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'も' | 'の')
            })
        {
            if let Some(prev_kanji_len) = pchars
                .iter()
                .rev()
                .take_while(|c| is_kanji(**c))
                .map(|c| c.len_utf8())
                .reduce(|a, b| a + b)
                && pchars.iter().rev().take_while(|c| is_kanji(**c)).count() >= 2
            {
                let total_len = prev_kanji_len + 'し'.len_utf8();
                return Some(&before[before.len() - total_len..]);
            }
            return Some(&before[before.len() - 'し'.len_utf8()..]);
        }
    }

    if last_ch == '来' && (chars.len() == 1 || !is_kanji(chars[chars.len() - 2])) {
        return Some(&before[before.len() - last_ch.len_utf8()..]);
    }
    if last_ch == 'き' && is_unit16_clean_kana_boundary(&chars, chars.len() - 1) {
        return Some(&before[before.len() - last_ch.len_utf8()..]);
    }
    if matches!(last_ch, '見' | '着' | '寝' | '出' | '似' | '煮' | '居')
        && (chars.len() == 1 || !is_kanji(chars[chars.len() - 2]) || before.ends_with("出来"))
    {
        return Some(&before[before.len() - last_ch.len_utf8()..]);
    }

    // Godan i-row stem
    if let Some(u) = godan_stem_to_u(last_ch) {
        let head = &before[..before.len() - last_ch.len_utf8()];
        let hchars: Vec<char> = head.chars().collect();
        for len in (1..=5.min(hchars.len())).rev() {
            let stem_part: String = hchars[hchars.len() - len..].iter().collect();
            let full_stem = format!("{stem_part}{last_ch}");
            if matches!(
                full_stem.as_str(),
                "わたし" | "すこし" | "あまり" | "ひとり" | "ふたり"
            ) {
                continue;
            }
            let dict = format!("{stem_part}{u}");
            let has_kanji = stem_part.chars().any(is_kanji);
            let boundary_ok = if has_kanji {
                hchars.len() == len || !is_kanji(hchars[hchars.len() - len - 1])
            } else {
                unit17_kana_boundary_or_word_before(tokens, &head[..head.len() - stem_part.len()])
                    && (!is_non_i_adj_word(&full_stem)
                        || UNIT17_STEM_NOUN_EXCEPTIONS.contains(&full_stem.as_str()))
            };
            if boundary_ok
                && (is_unit16_godan_dict(&dict)
                    || UNIT17_PART2_GODAN_DICTS.contains(&dict.as_str())
                    || (matches!(u, 'う' | 'つ' | 'る') && is_unit16_utsuru_stem(&stem_part))
                    || UNIT16_EXTRA_SU_STEMS.contains(&full_stem.as_str()))
            {
                return Some(&before[before.len() - full_stem.len()..]);
            }
        }
    }

    // Ichidan stem
    for len in (1..=6.min(chars.len())).rev() {
        let cand: String = chars[chars.len() - len..].iter().collect();
        let has_kanji = cand.chars().any(is_kanji);
        let boundary_ok = if has_kanji {
            chars.len() == len || !is_kanji(chars[chars.len() - len - 1])
        } else {
            len >= 2
                && unit17_kana_boundary_or_word_before(tokens, &before[..before.len() - cand.len()])
                && (!is_non_i_adj_word(&cand)
                    || UNIT17_STEM_NOUN_EXCEPTIONS.contains(&cand.as_str()))
        };
        if boundary_ok
            && (is_ichidan_verb_dict(&format!("{cand}る"))
                || UNIT16_EXTRA_ICHIDAN_STEMS.contains(&cand.as_str())
                || UNIT17_PART2_ICHIDAN_STEMS.contains(&cand.as_str()))
        {
            return Some(&before[before.len() - cand.len()..]);
        }
    }
    None
}

fn unit17_yasui_nikui_tail_ok(tail: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "くありませんでした",
        "くありません",
        "くなかったら",
        "くなかったです",
        "くなかった",
        "くないです",
        "くない",
        "くなくて",
        "かったら",
        "かったです",
        "かった",
        "ければ",
        "くても",
        "くて",
        "そう",
    ];
    if PREFIXES.iter().any(|p| tail.starts_with(p)) {
        return true;
    }
    if let Some(rem) = tail.strip_prefix('く') {
        return !rem.starts_with(['っ', 'ま']);
    }
    if let Some(rem) = tail.strip_prefix('さ') {
        return !rem.starts_with(['い', 'く', 'れ', 'せ', 'ま']);
    }
    if let Some(rem) = tail.strip_prefix('い') {
        if rem.starts_with("でした")
            || rem.starts_with("ません")
            || rem.starts_with("ました")
            || rem.starts_with("ます")
            || rem.starts_with("かった")
            || rem.starts_with("ない")
            || rem.starts_with("ありません")
        {
            return false;
        }
        if rem.starts_with('だ') && !rem.starts_with("だろう") && !rem.starts_with("だけ") {
            return false;
        }
        return true;
    }
    false
}

/// Host-anchored 〜やすい / 〜にくい (`Verb [ます-stem] + やすい/にくい/...`).
/// Rejects standalone adjective 安い / やすい ("cheap"), V-dict + やすい, V-て + やすい,
/// V-ます + やすい, and bare やすい。.
fn match_yasui_nikui(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let tail = if let Some(t) = rest.strip_prefix("やす") {
            t
        } else if let Some(t) = rest.strip_prefix("にく") {
            t
        } else {
            continue;
        };
        if !unit17_yasui_nikui_tail_ok(tail) {
            continue;
        }
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        if is_unit17_verb_masu_stem_before(tokens, before, i).is_some() {
            return Some("〈yasui-nikui〉".into());
        }
    }
    None
}

fn is_shikata_nai_tail(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    let core = trimmed
        .strip_prefix('が')
        .or_else(|| trimmed.strip_prefix('は'))
        .or_else(|| trimmed.strip_prefix('も'))
        .unwrap_or(trimmed)
        .trim_start_matches(char::is_whitespace);
    ["ない", "ありませ", "なけれ", "なかっ", "なく"]
        .iter()
        .any(|p| core.starts_with(p))
}

/// Host-anchored 〜方 (`Verb [ます-stem] + 方/かた` and `の仕方` not followed by ない).
/// Rejects あの方, 夕方, 味方, 一方, ほうがいい, 仕方ない, ×書く方, ×書いて方, ×漢字を書き方, and bare 方。.
fn match_kata(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let (is_kana_kata, after) = if let Some(a) = rest.strip_prefix("方") {
            (false, a)
        } else if let Some(a) = rest.strip_prefix("かた") {
            (true, a)
        } else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() || after.starts_with('々') {
            continue;
        }
        // `仕方` / `しかた` ("way of doing", e.g. 挨拶の仕方 / 勉強の仕方), excluding `仕方ない`.
        if !is_kana_kata && before.ends_with('仕') {
            if !is_shikata_nai_tail(after) {
                return Some("〈kata〉".into());
            }
            continue;
        }
        if is_kana_kata && let Some(pre_shi) = before.strip_suffix('し') {
            let shi_boundary = pre_shi.is_empty()
                || pre_shi.ends_with('の')
                || pre_shi
                    .chars()
                    .next_back()
                    .is_some_and(|c| !is_hiragana(c) || is_tte_boundary_particle(c));
            if shi_boundary {
                if !is_shikata_nai_tail(after) {
                    return Some("〈kata〉".into());
                }
                continue;
            }
        }
        if let Some((tok_idx, tok_start)) = token_index_at_byte(tokens, i)
            && tok_start < i
            && matches!(
                tokens[tok_idx].surface.as_str(),
                "一方" | "夕方" | "方法" | "両方" | "地方"
            )
        {
            continue;
        }
        if before.ends_with('味') || mama_demonstrative_before(before) {
            continue;
        }
        if is_kana_kata
            && let Some(pre_mi) = before.strip_suffix('み')
            && pre_mi.chars().next_back().is_none_or(|c| {
                !is_kanji(c) && (!is_hiragana(c) || (c != 'の' && is_tte_boundary_particle(c)))
            })
        {
            continue;
        }
        let Some(stem) = is_unit17_verb_masu_stem_before(tokens, before, i) else {
            continue;
        };
        let pre_stem = &before[..before.len() - stem.len()];
        if pre_stem.ends_with('を') {
            continue;
        }
        if let Some(suru_noun) = stem.strip_suffix('し')
            && !suru_noun.is_empty()
            && !is_godan_verb_dict(&format!("{suru_noun}す"))
            && (lexicon_has_kind(suru_noun, WordKind::SuruNoun)
                || (suru_noun.chars().count() >= 2 && suru_noun.chars().all(is_kanji)))
        {
            // `勉強し方` without `の` is invalid; `勉強のし方` has `stem == "し"`.
            continue;
        }
        return Some("〈kata〉".into());
    }
    None
}

fn unit17_noni_after_is_purpose_or_contrast_prep(
    tokens: &[AnalyzedToken],
    plain_text: &str,
    noni_byte: usize,
    after: &str,
) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    if [
        "対し",
        "たいし",
        "対する",
        "たいする",
        "比べ",
        "くらべ",
        "反し",
        "はんし",
        "伴っ",
        "ともなっ",
    ]
    .iter()
    .any(|p| trimmed.starts_with(p))
    {
        return true;
    }
    // Purpose `のに` only occurs after plain non-past dictionary verbs.
    let before = &plain_text[..noni_byte];
    let is_plain_dict = !before.ends_with("いる")
        && !before.ends_with("ある")
        && is_unit17_verb_host_before(tokens, plain_text, noni_byte, true, false, false, false);
    if !is_plain_dict {
        return false;
    }
    let clause = trimmed
        .trim_start_matches(|c: char| matches!(c, '、' | ',') || c.is_whitespace())
        .split(['。', '！', '？', '!', '?'])
        .next()
        .unwrap_or("");
    if [
        "必要",
        "ひつよう",
        "便利",
        "べんり",
        "役に立",
        "やくにた",
        "役立つ",
        "やくだつ",
        "適して",
        "てきして",
        "ふさわしい",
        "ちょうどいい",
        "ちょうどよい",
        "十分",
        "じゅうぶん",
        "かか",
        "時間",
        "じかん",
        "お金",
        "おかね",
        "費用",
        "ひよう",
    ]
    .iter()
    .any(|p| clause.starts_with(p))
    {
        return true;
    }
    if let Some(rem) = clause
        .strip_prefix("いい")
        .or_else(|| clause.strip_prefix("よい"))
        && (rem.is_empty()
            || rem.starts_with("です")
            || rem.starts_with(|c: char| is_jp_punctuation(c) || matches!(c, 'よ' | 'ね' | 'の')))
    {
        return true;
    }
    if [
        "使う",
        "使います",
        "使った",
        "使いました",
        "つかう",
        "つかいます",
        "つかった",
    ]
    .iter()
    .any(|p| clause.starts_with(p))
    {
        return true;
    }
    // Duration / cost phrase before かかる / 必要 (e.g. `10分かかります`, `十分かかります`).
    let first_seg = clause.split(['、', ',']).next().unwrap_or(clause);
    if [
        "かかり",
        "かかる",
        "かかっ",
        "必要",
        "ひつよう",
        "便利",
        "べんり",
        "役に立",
        "やくにた",
    ]
    .iter()
    .any(|p| first_seg.contains(p))
    {
        return true;
    }
    // Mid-clause affirmative 使う purpose (タクシーを使いました) ONLY when no comma
    // follows のに. Concessive のに typically has 、 before the surprising clause
    // (話せるのに、英語を使います) and must stay tagged as 〈noni〉.
    //
    // Comma-purpose cases are ambiguous (駅まで行くのに、タクシーを使いました。 /
    // 料理するのに、この鍋を使います。) — leave current behavior (comma short-circuits
    // purpose → stays tagged). Without a comma, still keep 〈noni〉 when the verb before
    // のに is potential / non-volitional, or the main clause has concessive cue まだ
    // (日本語が話せるのに英語を使います / 毎日練習するのにまだ辞書を使っています).
    // Do not use いつも here — it is equally natural with habitual purpose
    // (駅まで行くのにいつもタクシーを使います).
    let after_trim = trimmed.trim_start_matches(char::is_whitespace);
    if after_trim.starts_with('、') || after_trim.starts_with(',') {
        return false;
    }
    if is_unit17_potential_or_non_volitional_verb_before(tokens, before, noni_byte)
        || first_seg.contains("まだ")
    {
        return false;
    }
    [
        "使いました",
        "使います",
        "使った",
        "使う",
        "使って",
        "つかいました",
        "つかいます",
        "つかった",
        "つかう",
        "つかって",
    ]
    .iter()
    .any(|p| first_seg.contains(p))
        && ![
            "使えない",
            "使えません",
            "使えなかっ",
            "使えず",
            "使わない",
            "使いません",
            "使わなかっ",
            "使わず",
            "つかえない",
            "つかえません",
            "つかえなかっ",
            "つかわない",
            "つかいません",
            "つかわなかっ",
        ]
        .iter()
        .any(|p| first_seg.contains(p))
}

fn unit17_noni_after_has_forbidden_mood(after: &str) -> bool {
    let sent = after
        .split(['。', '！', '？', '!', '?'])
        .next()
        .unwrap_or(after)
        .trim();
    let core = sent.trim_end_matches(['よ', 'ね', 'な', 'わ', 'さ']);
    if [
        "ください",
        "下さい",
        "ましょうか",
        "ましょう",
        "なさい",
        "てくれ",
        "でくれ",
        "てちょうだい",
        "でちょうだい",
    ]
    .iter()
    .any(|end| core.ends_with(end))
    {
        return true;
    }
    [
        "食べよう",
        "たべよう",
        "行こう",
        "いこう",
        "見よう",
        "みよう",
        "しよう",
        "飲もう",
        "のもう",
        "買おう",
        "かおう",
        "書こう",
        "かこう",
        "読もう",
        "よもう",
        "作ろう",
        "つくろう",
        "話そう",
        "はなそう",
        "待とう",
        "まとう",
        "寝よう",
        "ねよう",
        "帰ろう",
        "かえろう",
        "来よう",
        "こよう",
        "遊ぼう",
        "あそぼう",
        "泳ごう",
        "およごう",
    ]
    .iter()
    .any(|v| core.ends_with(v))
}

fn unit17_noni_na_host_ok(tokens: &[AnalyzedToken], before_na: &str, noni_byte: usize) -> bool {
    if before_na.is_empty() {
        return false;
    }
    if before_na.ends_with('な')
        || before_na.ends_with('だ')
        || before_na.ends_with('て')
        || before_na.ends_with('で')
        || before_na.ends_with("ます")
    {
        return false;
    }
    if [
        "はず",
        "つもり",
        "わけ",
        "ばかり",
        "みたい",
        "そう",
        "よう",
        "がち",
    ]
    .iter()
    .any(|s| before_na.ends_with(s))
    {
        return true;
    }
    if let Some((na_idx, _)) = token_index_at_byte(tokens, noni_byte - 'な'.len_utf8())
        && na_idx > 0
    {
        let host = &tokens[na_idx - 1];
        if matches!(
            host.pos.as_str(),
            "noun" | "pronoun" | "na-adj" | "number" | "suffix"
        ) {
            return true;
        }
        if matches!(
            host.pos.as_str(),
            "verb" | "i-adj" | "particle" | "conjunction" | "punctuation" | "auxiliary" | "adverb"
        ) {
            return false;
        }
    }
    if looks_like_shii_i_adj_host_surface(before_na) || is_shattered_kana_iadj_before(before_na) {
        return false;
    }
    if before_na.ends_with("ない") || before_na.ends_with("かった") {
        return false;
    }
    let schars: Vec<char> = before_na.chars().collect();
    if schars
        .last()
        .is_some_and(|c| is_kanji(*c) || is_katakana(*c))
    {
        return true;
    }
    (1..=6.min(schars.len())).any(|len| {
        let cand: String = schars[schars.len() - len..].iter().collect();
        is_na_adjective_dict(&cand) || is_non_i_adj_word(&cand)
    })
}

fn unit17_noni_plain_host_ok(tokens: &[AnalyzedToken], plain_text: &str, noni_byte: usize) -> bool {
    let before = &plain_text[..noni_byte];
    if before.ends_with("です")
        || before.ends_with("ます")
        || before.ends_with("ました")
        || before.ends_with("ません")
        || before.ends_with("ませんでした")
        || before.ends_with('て')
        || before.ends_with('で')
    {
        return false;
    }
    if let Some(before_na) = before.strip_suffix('な') {
        return unit17_noni_na_host_ok(tokens, before_na, noni_byte);
    }
    if let Some(pre) = before.strip_suffix("だった") {
        return !pre.is_empty()
            && !looks_like_shii_i_adj_host_surface(pre)
            && !is_shattered_kana_iadj_before(pre);
    }
    if let Some(pre) = before
        .strip_suffix("ではない")
        .or_else(|| before.strip_suffix("じゃない"))
    {
        return !pre.is_empty();
    }
    if let Some(pre) = before
        .strip_suffix("ていた")
        .or_else(|| before.strip_suffix("でいた"))
    {
        return is_unit16_verb_te_host_before(tokens, plain_text, pre.len() + 'て'.len_utf8());
    }
    if let Some(pre) = before
        .strip_suffix("ていなかった")
        .or_else(|| before.strip_suffix("でいなかった"))
        .or_else(|| before.strip_suffix("ていない"))
        .or_else(|| before.strip_suffix("でいない"))
    {
        return is_unit16_verb_te_host_before(tokens, plain_text, pre.len() + 'て'.len_utf8());
    }
    if let Some(pre) = before.strip_suffix("なかった") {
        let rebuilt = format!("{pre}ない");
        let idx = rebuilt.len() - "ない".len();
        if is_unit17_verb_nai_before(tokens, &rebuilt, idx) {
            return true;
        }
    }
    if let Some((tok_idx, _)) = token_index_at_byte(
        tokens,
        noni_byte - before.chars().next_back().map_or(0, char::len_utf8),
    ) {
        let tok = &tokens[tok_idx];
        if tok.pos == "i-adj" {
            return !tok.surface.ends_with("くて") && !tok.surface.ends_with('く');
        }
        if tok.pos == "verb" && (tok.surface.ends_with("たい") || tok.surface.ends_with("たかった"))
        {
            return true;
        }
        if tok.pos == "auxiliary"
            && matches!(
                tok.surface.as_str(),
                "ない"
                    | "なかった"
                    | "たい"
                    | "たかった"
                    | "たくない"
                    | "たくなかった"
                    | "らしい"
                    | "だった"
            )
        {
            return true;
        }
    }
    if is_unit17_verb_host_before(tokens, plain_text, noni_byte, true, true, true, false) {
        return true;
    }
    // い-adj plain / かった / くない / くなかった (including shattered kana stems)
    if before.ends_with("くなかった") {
        return before.chars().count() >= 5;
    }
    if (before.ends_with("かった") || before.ends_with("くない"))
        && !before.ends_with("あした")
        && !before.ends_with("あなた")
    {
        return before.chars().count() >= 3;
    }
    if before.ends_with('い')
        && !before.ends_with("きれい")
        && !before.ends_with("きらい")
        && !before.ends_with("ゆうめい")
        && !before.ends_with("学生")
        && !before.ends_with("先生")
    {
        if let Some((tok_idx, _)) = token_index_at_byte(tokens, noni_byte - 'い'.len_utf8())
            && matches!(
                tokens[tok_idx].pos.as_str(),
                "noun" | "na-adj" | "pronoun" | "particle" | "adverb" | "conjunction"
            )
        {
            return false;
        }
        let bchars: Vec<char> = before.chars().collect();
        if (before.ends_with("いい") || before.ends_with("よい"))
            && is_unit16_clean_kana_boundary(&bchars, bchars.len() - 2)
        {
            return true;
        }
        return looks_like_shii_i_adj_host_surface(before) || is_shattered_kana_iadj_before(before);
    }
    false
}

/// Host-anchored concessive 〜のに (`Verb/い-Adj [Plain] + のに`, `な-Adj/Noun + なのに`,
/// `〜はずなのに`, `〜つもりなのに`, `〜だったのに`).
/// Rejects purpose のに (行くのに10分かかります), のに対して, command/volitional clauses,
/// ×学生のに, ×静かのに, ×日曜日だのに, ×忙しいなのに, ×約束しますのに, and bare のに。.
fn match_noni(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let Some(after) = plain_text[i..].strip_prefix("のに") else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() || !before.chars().any(|c| is_kanji(c) || is_kana(c)) {
            continue;
        }
        if after.starts_with("です")
            || after.starts_with("でした")
            || after.starts_with("だった")
            || after.starts_with('に')
            || (after.starts_with('だ') && unit17_after_is_sentence_end(&after['だ'.len_utf8()..]))
        {
            continue;
        }
        if unit17_noni_after_is_purpose_or_contrast_prep(tokens, plain_text, i, after)
            || unit17_noni_after_has_forbidden_mood(after)
        {
            continue;
        }
        if unit17_noni_plain_host_ok(tokens, plain_text, i) {
            return Some("〈noni〉".into());
        }
    }
    None
}

/// Host-anchored simile / example 〜のような / 〜のように (`Noun + のような + N`,
/// `Noun + のように + V/Adj/Clause`). Rejects ようだ, V+ように, demonstratives そのように,
/// ×夢ような, ×鳥ように, bare のような。, and bare のように。.
fn match_no_you_na(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let (is_na, after) = if let Some(a) = rest.strip_prefix("ような") {
            (true, a)
        } else if let Some(a) = rest.strip_prefix("ように") {
            (false, a)
        } else {
            continue;
        };
        if !unit17_noun_no_before(tokens, plain_text, i) {
            continue;
        }
        let trimmed = after.trim_start_matches(char::is_whitespace);
        if trimmed.starts_with("だ")
            || trimmed.starts_with("です")
            || trimmed.starts_with("だった")
            || trimmed.starts_with("でした")
            || trimmed.starts_with('に')
            || trimmed.starts_with('な')
        {
            continue;
        }
        if is_na {
            if unit17_after_is_clause_or_sentence_end(trimmed) {
                continue;
            }
        } else {
            let after_comma =
                trimmed.trim_start_matches(|c: char| matches!(c, '、' | ',') || c.is_whitespace());
            if unit17_after_is_sentence_end(after_comma)
                || unit17_after_is_suru_tail(after_comma)
                || ["なる", "なり", "なっ", "なら", "なれ", "なろ"]
                    .iter()
                    .any(|p| after_comma.starts_with(p))
            {
                continue;
            }
        }
        return Some("〈no-you-na〉".into());
    }
    None
}

/// Host-anchored 〜ことがある (occasional occurrence: `Verb [Plain non-past dict / potential / ない] + ことがある/あった/あります/ありました` and `ことも…`/`ことは…`).
/// Rejects past experience V-た + ことがある (富士山に登ったことがある), 聞きたいことがある,
/// Nのことがある, 〜ますことがある, 〜てことがある, and bare ことがある。.
fn match_koto_ga_aru_sometimes(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    const TAILS: &[&str] = &[
        "がありました",
        "があります",
        "があった",
        "がある",
        "もありました",
        "もあります",
        "もあった",
        "もある",
        "はありました",
        "はあります",
        "はあった",
        "はある",
    ];
    for (i, _) in plain_text.char_indices() {
        let Some(after_koto) = plain_text[i..].strip_prefix("こと") else {
            continue;
        };
        let Some(tail) = TAILS.iter().find(|t| after_koto.starts_with(**t)) else {
            continue;
        };
        let rem = &after_koto[tail.len()..];
        if rem.starts_with("です")
            || rem.starts_with("でした")
            || (rem.starts_with('だ') && unit17_after_is_sentence_end(&rem['だ'.len_utf8()..]))
        {
            continue;
        }
        if is_unit17_verb_host_before(tokens, plain_text, i, true, true, false, false) {
            return Some("〈koto-ga-aru-sometimes〉".into());
        }
    }
    None
}

/// Lexical -れる verbs (切れる "be sharp", 売れる "sell well" …) are their own intransitives,
/// not taught as potentials; `match_potential` skips them on purpose.
const LEXICAL_RERU_ICHIDAN: &[&str] = &[
    "売れる",
    "晴れる",
    "忘れる",
    "疲れる",
    "遅れる",
    "入れる",
    "生まれる",
    "慣れる",
    "壊れる",
    "流れる",
    "倒れる",
    "別れる",
    "離れる",
    "現れる",
    "触れる",
    "揺れる",
    "切れる",
    "乱れる",
    "隠れる",
    "汚れる",
    "溺れる",
    "優れる",
    "恐れる",
    "折れる",
    "割れる",
    "破れる",
    "濡れる",
    "外れる",
    "暮れる",
    "枯れる",
    "荒れる",
    "連れる",
];

fn godan_potential_dict_form(lemma: &str) -> Option<String> {
    let mut chars: Vec<char> = lemma.chars().collect();
    let last = chars.pop()?;
    let e = match last {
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
    };
    chars.push(e);
    chars.push('る');
    Some(chars.into_iter().collect())
}

fn is_agent_noun(tok: &AnalyzedToken) -> bool {
    const PEOPLE: &[&str] = &[
        "先生",
        "友達",
        "友だち",
        "ともだち",
        "母",
        "父",
        "兄",
        "姉",
        "弟",
        "妹",
        "親",
        "両親",
        "子供",
        "子ども",
        "人",
        "上司",
        "店長",
        "社長",
        "先輩",
        "後輩",
        "客",
        "家族",
        "祖母",
        "祖父",
        "医者",
        "みんな",
        "学生",
        "生徒",
        "夫",
        "妻",
        "クラスメート",
    ];
    const DEMONSTRATIVES: &[&str] = &[
        "ここ",
        "そこ",
        "あそこ",
        "どこ",
        "これ",
        "それ",
        "あれ",
        "どれ",
    ];
    match tok.pos.as_str() {
        "pronoun" => !DEMONSTRATIVES.contains(&tok.surface.as_str()),
        "noun" => {
            PEOPLE.contains(&tok.surface.as_str())
                || ["さん", "ちゃん", "くん", "君", "先生", "長"]
                    .iter()
                    .any(|s| tok.surface.ends_with(s))
        }
        _ => false,
    }
}

/// Lexical ichidan verbs ending in せる that are not productive causatives.
const LEXICAL_SERU_ICHIDAN: &[&str] = &[
    "知らせる",
    "しらせる",
    "合わせる",
    "あわせる",
    "済ませる",
    "すませる",
    "任せる",
    "まかせる",
    "見せる",
    "みせる",
    "着せる",
    "きせる",
    "乗せる",
    "のせる",
    "混ぜる",
    "まぜる",
    "寄せる",
    "よせる",
];

fn gloss_is_passive(label: &str) -> bool {
    label == "passive"
        || label.starts_with("passive-")
        || label.starts_with("passive/")
        || label == "potential/passive"
        || label.starts_with("potential/passive")
}

fn gloss_is_causative(label: &str) -> bool {
    label == "causative" || label.starts_with("causative-")
}

fn is_a_row_kana(c: char) -> bool {
    matches!(
        c,
        'あ' | 'か'
            | 'が'
            | 'さ'
            | 'ざ'
            | 'た'
            | 'だ'
            | 'な'
            | 'は'
            | 'ば'
            | 'ぱ'
            | 'ま'
            | 'や'
            | 'ら'
            | 'わ'
    )
}

/// Short causative-passive (飲まされる) vs ordinary す-verb passive (励まされた).
fn surface_looks_like_causative_passive(surface: &str, lemma: Option<&str>) -> bool {
    if surface.contains("させられ") {
        return true;
    }
    if let Some(lem) = lemma {
        // 励ます / だます / 動かす → …まされた is plain passive.
        if lem.ends_with('す') && !matches!(lem, "する" | "為る") && surface.contains("され")
        {
            return false;
        }
    }
    // Lexical す-verb passives (わたされた / こわされた) beat the a-row+され heuristic.
    if let Some(i) = surface.find("され") {
        let host = &surface[..i];
        if is_lexical_su_verb_passive_stem(host)
            || [
                "励ま",
                "だま",
                "悩ま",
                "動か",
                "驚か",
                "こわ",
                "わた",
                "荒ら",
                "濡ら",
                "散らか",
                "甘やか",
                "冷やか",
                "脅か",
                "落と",
                "隠",
                "壊",
            ]
            .iter()
            .any(|s| host.ends_with(s))
        {
            return false;
        }
    }
    for stem in [
        "まされ",
        "かされ",
        "がされ",
        "ばされ",
        "わされ",
        "なされ",
        "たされ",
        "らされ",
    ] {
        if let Some(idx) = surface.find(stem) {
            let before = &surface[..idx];
            if before
                .chars()
                .last()
                .is_some_and(|c| is_kanji(c) || is_kana(c))
            {
                return true;
            }
        }
    }
    false
}

fn is_time_place_or_demonstrative_ni_host(tok: &AnalyzedToken) -> bool {
    if matches!(
        tok.surface.as_str(),
        "ここ" | "そこ" | "あそこ" | "どこ" | "これ" | "それ" | "あれ" | "どれ"
    ) {
        return true;
    }
    // Exact short markers only (ends_with would drop 作家 / 店員 incorrectly).
    const EXACT: &[&str] = &[
        "時", "じ", "分", "朝", "昼", "晩", "夜", "今朝", "今日", "明日", "昨日", "毎日", "毎朝",
        "今", "後", "前", "家", "駅", "店", "部屋", "教室", "日本", "東京", "会議",
    ];
    if EXACT.iter().any(|s| tok.surface == *s) {
        return true;
    }
    if tok.surface == "学校" {
        return true;
    }
    tok.surface.chars().any(|c| {
        matches!(c, '時' | '分' | '秒') || c.is_ascii_digit() || ('０'..='９').contains(&c)
    })
}

fn is_known_person_or_org_agent(surface: &str) -> bool {
    matches!(
        surface,
        "雨" | "あめ"
            | "風"
            | "かぜ"
            | "雪"
            | "ゆき"
            | "犬"
            | "いぬ"
            | "猫"
            | "ねこ"
            | "虫"
            | "部下"
            | "ぶか"
            | "部長"
            | "ぶちょう"
            | "泥棒"
            | "どろぼう"
            | "誰"
            | "だれ"
            | "友だち"
            | "友達"
            | "ともだち"
            | "弟"
            | "妹"
            | "兄"
            | "姉"
            | "母"
            | "父"
            | "先生"
            | "子供"
            | "子ども"
            | "人"
            | "警察"
            | "警官"
            | "男"
            | "女"
            | "店員"
            | "お客様"
            | "客"
            | "会社"
            | "作家"
            | "医者"
            | "医者さん"
            | "学生"
            | "生徒"
            | "上司"
            | "夫"
            | "妻"
            | "クラスメート"
            | "隣の人"
            | "知らない人"
    ) || surface.ends_with("人")
        || surface.ends_with("さん")
        || surface.ends_with("ちゃん")
        || surface.ends_with("くん")
        || surface.ends_with("の子")
        || surface.ends_with("たち")
}

fn is_passive_agent_host(tok: &AnalyzedToken) -> bool {
    // Person/org agents win over time/place ends_with collisions (作家, 店員).
    if is_known_person_or_org_agent(&tok.surface) || is_agent_noun(tok) {
        return true;
    }
    if is_time_place_or_demonstrative_ni_host(tok) {
        return false;
    }
    false
}

/// Ordinary dictionary す-verbs whose passive (励ます→励まされた) looks like short
/// causative-passive. `a_stem` is the text *before* `され` (こわ / わた, not こわさ).
fn is_lexical_su_verb_passive_stem(a_stem: &str) -> bool {
    matches!(
        a_stem,
        "励ま"
            | "だま"
            | "騙ま"
            | "悩ま"
            | "動か"
            | "驚か"
            | "満た"
            | "渡"
            | "わた"
            | "出"
            | "だ"
            | "直"
            | "なお"
            | "治"
            | "返"
            | "かえ"
            | "消"
            | "け"
            | "落と"
            | "おと"
            | "隠"
            | "かく"
            | "壊"
            | "こわ"
            | "探"
            | "捜"
            | "さが"
            | "汚"
            | "よご"
            | "沸"
            | "わ"
            | "荒ら"
            | "濡ら"
            | "散らか"
            | "甘やか"
            | "冷やか"
            | "脅か"
    )
}

fn strip_leading_non_jp(s: &str) -> &str {
    let mut out = s;
    while let Some(c) = out.chars().next() {
        if is_kana(c) || is_kanji(c) {
            break;
        }
        out = &out[c.len_utf8()..];
    }
    out
}

fn joined_before_particle(
    tokens: &[AnalyzedToken],
    particle_idx: usize,
    max_parts: usize,
) -> String {
    let start = particle_idx.saturating_sub(max_parts);
    let joined: String = tokens[start..particle_idx]
        .iter()
        .map(|t| t.surface.as_str())
        .collect();
    strip_leading_non_jp(&joined).to_string()
}

fn ni_host_is_passive_agent(
    tokens: &[AnalyzedToken],
    ni_idx: usize,
    ambiguous_only: bool,
    allow_any_non_time_place_noun: bool,
) -> bool {
    if ni_idx == 0 {
        return false;
    }
    let prev = &tokens[ni_idx - 1];
    if is_passive_agent_host(prev) {
        return true;
    }
    let joined = joined_before_particle(tokens, ni_idx, 4);
    const JOIN_AGENTS: &[&str] = &[
        "友だち",
        "友達",
        "ともだち",
        "子供",
        "子ども",
        "こども",
        "警察",
        "警官",
        "男",
        "女",
        "店員",
        "お客様",
        "会社",
        "作家",
        "先生",
        "部下",
        "部長",
        "弟",
        "妹",
        "兄",
        "姉",
        "母",
        "父",
        "犬",
        "猫",
        "雨",
        "あめ",
        "風",
        "かぜ",
        "雪",
        "ゆき",
        "学生",
        "生徒",
        "上司",
        "夫",
        "妻",
        "クラスメート",
        "隣の人",
        "知らない人",
        "知らない男",
    ];
    if JOIN_AGENTS.iter().any(|a| joined.ends_with(a))
        || joined.ends_with("さん")
        || joined.ends_with("ちゃん")
        || joined.ends_with("くん")
        || joined.ends_with("の子")
        || joined.ends_with("たち")
        || (joined.ends_with('人') && !joined.ends_with("日本人"))
    {
        return true;
    }
    if allow_any_non_time_place_noun
        && matches!(prev.pos.as_str(), "noun" | "pronoun")
        && !is_time_place_or_demonstrative_ni_host(prev)
    {
        return true;
    }
    if !ambiguous_only
        && matches!(prev.pos.as_str(), "noun" | "pronoun")
        && !is_time_place_or_demonstrative_ni_host(prev)
    {
        return true;
    }
    false
}

fn clause_has_ni_agent_strict(
    tokens: &[AnalyzedToken],
    verb_idx: usize,
    ambiguous_only: bool,
) -> bool {
    clause_has_ni_agent_with_policy(tokens, verb_idx, ambiguous_only, false)
}

/// Motion verbs where に marks destination; org/place hosts are not agents.
fn is_motion_verb_lemma(lemma: &str) -> bool {
    matches!(
        lemma,
        "来る" | "くる" | "行く" | "いく" | "帰る" | "かえる" | "戻る" | "もどる"
    )
}

/// Org/place nouns that are agents for some verbs (会社に認められた) but destinations
/// with motion verbs (会社に来られる).
fn is_org_place_destination_for_motion(surface: &str, joined: &str) -> bool {
    const ORGS: &[&str] = &["会社"];
    ORGS.iter().any(|o| surface == *o || joined.ends_with(o))
}

fn clause_has_ni_agent_with_policy(
    tokens: &[AnalyzedToken],
    verb_idx: usize,
    ambiguous_only: bool,
    allow_any_non_time_place_noun: bool,
) -> bool {
    let clause_start = tokens[..verb_idx]
        .iter()
        .rposition(|t| t.pos == "punctuation")
        .map_or(0, |p| p + 1);
    let verb_lemma = tokens.get(verb_idx).map(|t| t.lemma.as_str()).unwrap_or("");
    let motion = is_motion_verb_lemma(verb_lemma);
    (clause_start + 1..verb_idx).any(|j| {
        if tokens[j].surface != "に" {
            return false;
        }
        if !ni_host_is_passive_agent(tokens, j, ambiguous_only, allow_any_non_time_place_noun) {
            return false;
        }
        // 会社に来られますか: 会社 is destination, not agent. Person agents
        // (警察に来られた) still count.
        if motion && j > 0 {
            let joined = joined_before_particle(tokens, j, 4);
            if is_org_place_destination_for_motion(&tokens[j - 1].surface, &joined) {
                return false;
            }
        }
        true
    })
}

fn clause_has_wo_before(tokens: &[AnalyzedToken], verb_idx: usize) -> bool {
    let clause_start = tokens[..verb_idx]
        .iter()
        .rposition(|t| t.pos == "punctuation")
        .map_or(0, |p| p + 1);
    tokens[clause_start..verb_idx]
        .iter()
        .any(|t| t.surface == "を")
}

/// Potential markers that keep ambiguous を+られ as potential, not passive.
fn has_potential_context_markers(plain_text: &str) -> bool {
    plain_text.contains("ますか")
        || plain_text.contains("ようになり")
        || plain_text.contains("ようになっ")
        || plain_text.contains("たい")
        || plain_text.contains("ことができる")
}

/// E1: ambiguous られ with を and *affirmative* past ending → passive
/// (unless potential-marked). Negative past with を and no に-agent is almost
/// always potential ("couldn't do X"), so なかった / なくて / ない / ません
/// tails are excluded here; agent-marked negatives still match via the agent path.
fn ambiguous_wo_past_passive(
    tokens: &[AnalyzedToken],
    verb_idx: usize,
    surface_or_tail: &str,
    plain_text: &str,
) -> bool {
    if has_potential_context_markers(plain_text) {
        return false;
    }
    // `られなかった`.contains("られた") is true — reject negatives first.
    if surface_or_tail.contains("なかった")
        || surface_or_tail.contains("なくて")
        || surface_or_tail.contains("られない")
        || surface_or_tail.contains("られません")
        || surface_or_tail.contains("ない")
        || surface_or_tail.contains("ません")
    {
        return false;
    }
    let pastish = surface_or_tail.contains("られた")
        || surface_or_tail.contains("られました")
        || surface_or_tail.ends_with("られた")
        || surface_or_tail.ends_with("られました")
        || matches!(
            surface_or_tail,
            "られた" | "られました" | "求められた" | "求められました"
        );
    // Tail-only forms from surface fallback (affirmative past only).
    let past_tail = matches!(surface_or_tail, "られた" | "られました")
        || surface_or_tail.starts_with("られた")
        || surface_or_tail.starts_with("られました");
    if !(pastish || past_tail) {
        return false;
    }
    // Non-past polite られます / dictionary られる stay untagged without agent.
    if (surface_or_tail.contains("られます") && !surface_or_tail.contains("られました"))
        || surface_or_tail.ends_with("られる")
        || surface_or_tail == "られる"
        || surface_or_tail == "られます"
    {
        // Allow only if clearly past (られました already handled).
        if !surface_or_tail.contains("られた") && !surface_or_tail.contains("られました") {
            return false;
        }
    }
    clause_has_wo_before(tokens, verb_idx)
}

fn lemma_ru_potential_surface(tok: &AnalyzedToken) -> bool {
    // Godan 〜る potentials: lemma 集まる → surface 集まれ… (never passive 集まられる).
    // Not 来る/くる: potential and passive share 来られる.
    let lemma = tok.lemma.as_str();
    if matches!(lemma, "来る" | "くる") {
        return false;
    }
    if !lemma.ends_with('る') || lemma.chars().count() < 2 {
        return false;
    }
    let stem: String = lemma.chars().take(lemma.chars().count() - 1).collect();
    tok.surface.starts_with(&format!("{stem}れ"))
}

fn shattered_short_causative_passive(tokens: &[AnalyzedToken], idx: usize) -> bool {
    let tok = &tokens[idx];
    let is_sareru = matches!(
        tok.surface.as_str(),
        "される" | "された" | "されて" | "されます" | "されました" | "されない"
    ) || (tok.lemma == "する" && tok.surface.starts_with("され"));
    if !is_sareru || idx == 0 {
        return false;
    }
    let prev = &tokens[idx - 1];
    // Walk back over shattered host pieces (散らか / 甘やか / 励 + ま).
    if prev.surface.chars().count() == 1 && prev.surface.chars().next().is_some_and(is_a_row_kana) {
        let mut stem = prev.surface.clone();
        let mut j = idx - 1;
        while j > 0 {
            j -= 1;
            let t = &tokens[j];
            if t.pos == "punctuation" {
                break;
            }
            // Keep walking over mis-tagged kana particles (わ in わた).
            if t.pos == "particle"
                && !(t.surface.chars().count() == 1
                    && is_kana(t.surface.chars().next().unwrap_or(' ')))
            {
                break;
            }
            stem = format!("{}{}", t.surface, stem);
            if is_lexical_su_verb_passive_stem(&stem) {
                return false;
            }
        }
        return true;
    }
    let combined = format!("{}{}", prev.surface, tok.surface);
    if combined
        .find("され")
        .map(|i| &combined[..i])
        .is_some_and(is_lexical_su_verb_passive_stem)
    {
        return false;
    }
    // Multi-token host immediately before される (荒ら / 濡ら).
    if idx >= 2 {
        let host = format!("{}{}", tokens[idx - 2].surface, prev.surface);
        if is_lexical_su_verb_passive_stem(&host) {
            return false;
        }
    }
    surface_looks_like_causative_passive(&combined, None)
}

fn is_lexical_seru_lemma(lemma: &str, surface: &str) -> bool {
    LEXICAL_SERU_ICHIDAN.contains(&lemma)
        || LEXICAL_SERU_ICHIDAN.contains(&surface)
        || matches!(
            lemma,
            "知らせる"
                | "合わせる"
                | "済ませる"
                | "任せる"
                | "見せる"
                | "着せる"
                | "乗せる"
                | "混ぜる"
                | "寄せる"
                | "やせる"
                | "痩せる"
        )
        || matches!(
            surface,
            "知らせる"
                | "しらせる"
                | "合わせる"
                | "あわせる"
                | "済ませる"
                | "すませる"
                | "任せる"
                | "まかせる"
                | "見せる"
                | "やせる"
                | "痩せる"
        )
}

fn passive_lexical_before_blocked(before: &str) -> bool {
    // `before` ends immediately before the れ… tail, so stems must NOT include trailing れ.
    const STEMS: &[&str] = &[
        "くれ",
        "忘",
        "わす",
        "生ま",
        "うま",
        "疲",
        "つか",
        "入",
        "はい",
        "おく",
        "はな",
        "知",
        "晴",
        "売",
        "作",
        "登",
        "のぼ",
        "泊ま",
        "がんば",
        "あらわ",
        "なが",
        "わか",
        "上が",
        "あが",
        "終わ",
        "おわ",
        "慣",
        // Kana godan-る potential stems (tokenizer often splits these).
        "すわ",
        "とま",
        "あつま",
        "わた",
    ];
    STEMS.iter().any(|s| before.ends_with(s))
        || before.ends_with("かもしれ")
        || before.ends_with("かも知れ")
        || before.ends_with("につれ")
        || before.ends_with("に連れ")
}

fn godan_ru_verb_lemma(lemma: &str) -> bool {
    // Unambiguous passives of godan 〜る: 〜られる is never the potential.
    matches!(
        lemma,
        "殴る"
            | "叱る"
            | "取る"
            | "撮る"
            | "知る"
            | "切る"
            | "売る"
            | "作る"
            | "帰る"
            | "走る"
            | "座る"
            | "怒る"
            | "守る"
            | "送る"
            | "踊る"
            | "触る"
    )
}

/// Verbs whose に marks a recipient (not a passive agent) with an を-object.
fn is_recipient_transfer_verb(lemma: &str) -> bool {
    matches!(
        lemma,
        "かける"
            | "掛ける"
            | "伝える"
            | "あげる"
            | "上げる"
            | "見せる"
            | "教える"
            | "届ける"
            | "渡す"
            | "わたす"
    )
}

/// Negative or non-past られ… tail (recipient に must not count as agent).
fn passive_tail_negative_or_nonpast(surface_or_tail: &str) -> bool {
    let s = surface_or_tail;
    if s.contains("なかった") || s.contains("なくて") || s.contains("ない") || s.contains("ません")
    {
        return true;
    }
    // Affirmative past / te keep the agent reading (かけられた / 教えられて).
    if s.contains("られた")
        || s.contains("られました")
        || s.contains("られて")
        || s.starts_with("れた")
        || s.starts_with("れて")
        || s == "た"
        || s == "て"
    {
        return false;
    }
    // Non-past dictionary / polite / question.
    true
}

fn recipient_transfer_stem_before(before: &str) -> bool {
    // Include optional trailing ら for split `ら`+`れます` surfaces (見せら|れます).
    const STEMS: &[&str] = &[
        "かけ", "伝え", "あげ", "見せ", "教え", "届け", "渡し", "わた",
    ];
    STEMS
        .iter()
        .any(|s| before.ends_with(s) || before.ends_with(&format!("{s}ら")))
}

/// Compound かける stems where に marks an agent (spoken to / chased), not a recipient.
/// Optional trailing ら covers split `ら`+`れます` surfaces.
fn compound_kakeru_agent_passive_stem(before: &str) -> bool {
    const STEMS: &[&str] = &[
        "話しかけ",
        "話し掛け",
        "はなしかけ",
        "はなし掛け",
        "追いかけ",
        "追い掛け",
        "おいかけ",
        "おい掛け",
        "呼びかけ",
        "呼び掛け",
        "よびかけ",
        "よび掛け",
        "声をかけ",
        "声を掛け",
        "こえをかけ",
        "こえを掛け",
    ];
    STEMS
        .iter()
        .any(|s| before.ends_with(s) || before.ends_with(&format!("{s}ら")))
}

/// Recipient に on transfer verbs with negative/non-past → potential, not passive.
/// (を is common but not required: 母に何もあげられなかった.)
fn recipient_ni_blocks_passive_agent(
    tokens: &[AnalyzedToken],
    verb_idx: usize,
    surface_or_tail: &str,
    before: Option<&str>,
) -> bool {
    // 話しかけ/追いかけ/呼びかけ/声をかけ: the に-marked person is the agent.
    if before.is_some_and(compound_kakeru_agent_passive_stem) {
        return false;
    }
    let lemma = tokens.get(verb_idx).map(|t| t.lemma.as_str()).unwrap_or("");
    let verb_ok =
        is_recipient_transfer_verb(lemma) || before.is_some_and(recipient_transfer_stem_before);
    if !verb_ok {
        return false;
    }
    passive_tail_negative_or_nonpast(surface_or_tail)
}

fn is_inanimate_subject_passive_verb(lemma: &str) -> bool {
    matches!(lemma, "建てる" | "捨てる" | "植える")
}

fn clause_has_ha_or_ga_before(tokens: &[AnalyzedToken], verb_idx: usize) -> bool {
    let clause_start = tokens[..verb_idx]
        .iter()
        .rposition(|t| t.pos == "punctuation")
        .map_or(0, |p| p + 1);
    tokens[clause_start..verb_idx]
        .iter()
        .any(|t| t.surface == "は" || t.surface == "が")
}

fn inanimate_passive_stem_before(before: &str) -> bool {
    // Optional trailing ら for split `ら`+`れた` (建てら|れた).
    const STEMS: &[&str] = &["建て", "捨て", "植え"];
    STEMS
        .iter()
        .any(|s| before.ends_with(s) || before.ends_with(&format!("{s}ら")))
}

/// Ichidan inanimate-subject passive (建てられた / 捨てられていた) without a に-agent.
fn ambiguous_inanimate_subject_passive(
    tokens: &[AnalyzedToken],
    verb_idx: usize,
    surface_or_tail: &str,
    plain_text: &str,
    before: Option<&str>,
) -> bool {
    let lemma = tokens.get(verb_idx).map(|t| t.lemma.as_str()).unwrap_or("");
    let stem_ok = is_inanimate_subject_passive_verb(lemma)
        || before.is_some_and(inanimate_passive_stem_before);
    if !stem_ok {
        return false;
    }
    if has_potential_context_markers(plain_text) {
        return false;
    }
    if clause_has_wo_before(tokens, verb_idx) {
        return false;
    }
    if !clause_has_ha_or_ga_before(tokens, verb_idx) {
        return false;
    }
    // Affirmative られた / られました / られて(いる…) only — not potentials.
    let s = surface_or_tail;
    if s.contains("ない") || s.contains("ません") || s.contains("なかった") || s.contains("なくて")
    {
        return false;
    }
    s.contains("られた")
        || s.contains("られました")
        || s.contains("られて")
        || s.starts_with("れた")
        || s.starts_with("れて")
        || matches!(s, "られた" | "られました" | "られて" | "れた" | "れて")
}

/// Host-anchored passive 〜(ら)れる (`〈passive〉`).
fn match_passive(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        let Some(label) = tok
            .glosses
            .iter()
            .find_map(|g| g.strip_prefix('(').and_then(|r| r.strip_suffix(')')))
        else {
            continue;
        };
        if !gloss_is_passive(label) {
            continue;
        }
        if surface_looks_like_causative_passive(&tok.surface, Some(tok.lemma.as_str()))
            || shattered_short_causative_passive(tokens, idx)
            || surface_is_long_causative_passive(&tok.surface)
        {
            continue;
        }
        if LEXICAL_RERU_ICHIDAN.contains(&tok.lemma.as_str())
            || matches!(
                tok.lemma.as_str(),
                "晴れる"
                    | "忘れる"
                    | "生まれる"
                    | "疲れる"
                    | "入れる"
                    | "離れる"
                    | "遅れる"
                    | "くれる"
                    | "売れる"
                    | "慣れる"
                    | "分かれる"
                    | "現れる"
                    | "流れる"
            )
        {
            continue;
        }
        if lemma_ru_potential_surface(tok) {
            continue;
        }
        if (tok.lemma == "知る" || tok.surface.starts_with("知ら"))
            && !clause_has_ni_agent_strict(tokens, idx, true)
        {
            continue;
        }
        let ambiguous = label.starts_with("potential/passive");
        if ambiguous {
            let broad_godan_ru = godan_ru_verb_lemma(&tok.lemma);
            let mut has_agent = clause_has_ni_agent_with_policy(tokens, idx, true, broad_godan_ru);
            // Recipient に (友だちに電話をかけられなかった) is not a passive agent.
            if has_agent && recipient_ni_blocks_passive_agent(tokens, idx, &tok.surface, None) {
                has_agent = false;
            }
            // E1: past られた/られました + を (no potential markers) → passive.
            // Non-past with を alone stays untagged.
            // Inanimate-subject ichidan (建てられた / 捨てられた) with は/が, no を.
            if !has_agent
                && !ambiguous_wo_past_passive(tokens, idx, &tok.surface, plain_text)
                && !ambiguous_inanimate_subject_passive(tokens, idx, &tok.surface, plain_text, None)
            {
                continue;
            }
        }
        return Some("〈passive〉".into());
    }
    match_passive_surface_fallback(tokens, plain_text)
}

/// Long causative-passive 〜せられ / 〜させられ (not ordinary passive).
fn surface_is_long_causative_passive(surface: &str) -> bool {
    if surface.contains("させられ") {
        return true;
    }
    // a-row + せられ…, excluding lexical 知らせられ / 合わせられ / 済ませられ / まかせられ
    if let Some(i) = surface.find("せられ") {
        let before = &surface[..i];
        if is_causative_passive_lexical_a_stem(before) {
            return false;
        }
        if before.chars().next_back().is_some_and(is_a_row_kana) {
            return true;
        }
    }
    false
}

fn match_passive_surface_fallback(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    const TAILS: &[&str] = &[
        "られませんでした",
        "られなかった",
        "られなくて",
        "られました",
        "られません",
        "られます",
        "られた",
        "られて",
        "られない",
        "られる",
        "れませんでした",
        "れなかった",
        "れなくて",
        "れました",
        "れません",
        "れます",
        "れた",
        "れて",
        "れない",
        "れる",
    ];
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(tail) = TAILS.iter().find(|t| rest.starts_with(**t)) else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() || passive_lexical_before_blocked(before) {
            continue;
        }
        let full = format!("{before}{tail}");
        let lemma = token_index_at_byte(tokens, i).map(|(ti, _)| tokens[ti].lemma.as_str());
        if before.ends_with("させ")
            || surface_looks_like_causative_passive(&full, lemma)
            || surface_is_long_causative_passive(&full)
            || (tail.starts_with("られ")
                && before.chars().next_back().is_some_and(|c| c == 'せ')
                && {
                    let host = before.strip_suffix('せ').unwrap_or(before);
                    host.chars().next_back().is_some_and(is_a_row_kana)
                        && !is_causative_passive_lexical_a_stem(host)
                })
        {
            continue;
        }
        let Some((vidx, _)) = token_index_at_byte(tokens, i) else {
            continue;
        };
        if lemma_ru_potential_surface(&tokens[vidx]) {
            continue;
        }
        let Some(last) = before.chars().next_back() else {
            continue;
        };
        // No verb has a passive in 〜やれる; やられる matches as やら+れる (last=ら).
        if last == 'や' && !tail.starts_with("られ") {
            continue;
        }
        // `られる` and the split `ら`+`れる` shape are potential/passive-ambiguous.
        let ambiguous_rareru = tail.starts_with("られ") || last == 'ら';
        if ambiguous_rareru {
            let lemma_s = tokens[vidx].lemma.as_str();
            let broad = godan_ru_verb_lemma(lemma_s);
            let mut has_agent = clause_has_ni_agent_with_policy(tokens, vidx, true, broad);
            if has_agent && recipient_ni_blocks_passive_agent(tokens, vidx, tail, Some(before)) {
                has_agent = false;
            }
            // E1 documented rule: past られた/られました + を + no potential markers → passive;
            // non-past with を → no tag. Strict agent otherwise.
            // Inanimate-subject ichidan (建てられた) with は/が and no を.
            if !has_agent
                && !ambiguous_wo_past_passive(tokens, vidx, tail, plain_text)
                && !ambiguous_inanimate_subject_passive(
                    tokens,
                    vidx,
                    tail,
                    plain_text,
                    Some(before),
                )
            {
                continue;
            }
        } else {
            // P1: godan …れる requires a-row kana immediately before the tail.
            if !is_a_row_kana(last) {
                continue;
            }
            // Recipient potential with shattered tokens (見せ + られます) may land here
            // when only the short れ… tail matched after せ.
            if recipient_ni_blocks_passive_agent(tokens, vidx, tail, Some(before)) {
                continue;
            }
            if !clause_has_ni_agent_strict(tokens, vidx, false)
                && !clause_has_wo_before(tokens, vidx)
            {
                continue;
            }
        }
        return Some("〈passive〉".into());
    }
    None
}

fn causative_te_followed_by_request_aux(plain_text: &str, te_start: usize, te_len: usize) -> bool {
    let after = plain_text.get(te_start + te_len..).unwrap_or("");
    let trimmed = after.trim_start_matches(char::is_whitespace);
    // Prefixes cover all conjugations (もらえますか / もらった / いただいた…).
    // させてあげる / させてくれた stay tagged (do not start with these).
    trimmed.starts_with("ください")
        || trimmed.starts_with("下さい")
        || trimmed.starts_with("いただ")
        || trimmed.starts_with("もら")
}

fn is_causative_lexical_boundary_char(c: char) -> bool {
    matches!(
        c,
        '。' | '、'
            | '」'
            | '』'
            | '）'
            | ')'
            | ' '
            | '\u{3000}'
            | 'を'
            | 'が'
            | 'に'
            | 'は'
            | 'も'
            | 'で'
            | 'と'
            | 'へ'
    ) || is_kanji(c)
        || !(is_kana(c) || is_kanji(c)) // emoji / decorative / Latin
}

fn match_causative(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for tok in tokens.iter() {
        let Some(label) = tok
            .glosses
            .iter()
            .find_map(|g| g.strip_prefix('(').and_then(|r| r.strip_suffix(')')))
        else {
            continue;
        };
        if !gloss_is_causative(label) {
            continue;
        }
        if surface_looks_like_causative_passive(&tok.surface, Some(tok.lemma.as_str())) {
            continue;
        }
        if is_lexical_seru_lemma(&tok.lemma, &tok.surface) {
            continue;
        }
        if [
            "見せ",
            "着せ",
            "乗せ",
            "知らせ",
            "合わせ",
            "済ませ",
            "任せ",
            "混ぜ",
            "寄せ",
            "しらせ",
            "あわせ",
            "すませ",
            "まかせ",
            "やせ",
            "痩せ",
        ]
        .iter()
        .any(|s| tok.surface.starts_with(s) || tok.lemma.starts_with(s))
        {
            continue;
        }
        if tok.glosses.iter().any(|g| g.contains("potential")) {
            continue;
        }
        if (tok.surface.ends_with("させて") || tok.surface.ends_with("せて"))
            && plain_text.find(&tok.surface).is_some_and(|at| {
                causative_te_followed_by_request_aux(plain_text, at, tok.surface.len())
            })
        {
            continue;
        }
        return Some("〈causative〉".into());
    }
    match_causative_surface_fallback(tokens, plain_text)
}

fn match_causative_surface_fallback(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    const TAILS: &[&str] = &[
        "させました",
        "させません",
        "させます",
        "させた",
        "させて",
        "させない",
        "させる",
        "せました",
        "せません",
        "せます",
        "せた",
        "せて",
        "せない",
        "せる",
    ];
    // Kanji lexical stems: always block regardless of preceding char.
    const KANJI_STEMS: &[&str] = &[
        "知ら", "合わ", "済ま", "任せ", "見せ", "着せ", "乗せ", "混ぜ", "寄せ", "痩せ", "痩",
    ];
    // Kana stems: only at a word boundary (particle/punct/emoji/kanji/start).
    const KANA_STEMS: &[&str] = &[
        "しら",
        "あわ",
        "すま",
        "まかせ",
        "まか",
        "みせ",
        "きせ",
        "のせ",
        "まぜ",
        "よせ",
        "やせ",
    ];
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(tail) = TAILS.iter().find(|t| rest.starts_with(**t)) else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        if before.ends_with("させ") && tail.starts_with('れ') {
            continue;
        }
        if KANJI_STEMS.iter().any(|s| before.ends_with(s)) {
            continue;
        }
        if KANA_STEMS.iter().any(|s| {
            before.ends_with(s)
                && before.strip_suffix(s).is_none_or(|pre| {
                    pre.is_empty()
                        || pre
                            .chars()
                            .next_back()
                            .is_some_and(is_causative_lexical_boundary_char)
                        // Adverb before kana lexical stem: もうしらせ / すぐしら.
                        || pre.ends_with("もう")
                        || pre.ends_with("すぐ")
                        || token_index_at_byte(tokens, i.saturating_sub(s.len()))
                            .is_some_and(|(ti, _)| {
                                ti > 0 && tokens[ti - 1].pos == "adverb"
                            })
                })
        }) {
            continue;
        }
        // す-verb potentials (はなせる / さがせる / 動かせる / だせる).
        if matches!(
            *tail,
            "せる" | "せた" | "せて" | "せます" | "せました" | "せない" | "せません"
        ) && !before.ends_with('さ')
            && !before.ends_with("させ")
        {
            const POT_SU_STEMS: &[&str] = &["はな", "さが", "なお", "動か", "うごか", "だ", "わた"];
            if POT_SU_STEMS.iter().any(|s| before.ends_with(s)) {
                continue;
            }
            if token_index_at_byte(tokens, i)
                .is_some_and(|(ti, _)| tokens[ti].glosses.iter().any(|g| g.contains("potential")))
            {
                continue;
            }
        }
        let full = format!("{before}{tail}");
        let lemma = token_index_at_byte(tokens, i).map(|(ti, _)| tokens[ti].lemma.as_str());
        if surface_looks_like_causative_passive(&full, lemma) {
            continue;
        }
        if (*tail == "させて" || *tail == "せて")
            && causative_te_followed_by_request_aux(plain_text, i, tail.len())
        {
            continue;
        }
        let productive = before.ends_with('さ')
            || before.ends_with("させ")
            || [
                "食べさ",
                "見さ",
                "書か",
                "読ま",
                "遊ば",
                "泣か",
                "言わ",
                "飲ま",
                "掃除さ",
                "報告さ",
                "来さ",
                "こさ",
                "行か",
                "撮ら",
            ]
            .iter()
            .any(|s| before.ends_with(s))
            || (before.chars().next_back().is_some_and(is_a_row_kana)
                && (tail.starts_with('せ') || tail.starts_with("させ")));
        if !productive {
            continue;
        }
        if before.ends_with('任') || before.ends_with("任せ") {
            continue;
        }
        // やせる / やせた must never productive-match via a-row や.
        if before.ends_with('や') || before.ends_with('痩') || before.ends_with("やせ") {
            continue;
        }
        return Some("〈causative〉".into());
    }
    None
}

/// Lexical a-stems that take ordinary される / せられる (知らせる / 合わせる / す-verb passive…),
/// not productive causative-passive.
fn is_causative_passive_lexical_a_stem(before: &str) -> bool {
    // No productive godan a-stem ends in だ / や / は (冷やされた / やせられ / …).
    if before.ends_with('だ') || before.ends_with('や') || before.ends_with('は') {
        return true;
    }
    // Particle + される (準備がされて / 電話はされ) — except real ぐ-verb a-stems.
    if before.ends_with('が') {
        const GU_A: &[&str] = &[
            "急が",
            "泳が",
            "脱が",
            "騒が",
            "稼が",
            "注が",
            "いそが",
            "およが",
            "ぬが",
            "さわが",
            "かせが",
            "そそが",
        ];
        return !GU_A.iter().any(|s| before.ends_with(s));
    }
    [
        "済ま", "すま", "任せ", "まか", "任", "話", "はな", "出", "渡", "わた", "知ら", "しら",
        "合わ", "あわ", "励ま", "だま", "悩ま", "動か", "驚か",
    ]
    .iter()
    .any(|s| before.ends_with(s))
}

/// Host-anchored causative-passive (`〈causative-passive〉`).
fn match_causative_passive(tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // Longest first: させられ (ru / する) before せられ (godan long) before short され.
    const TAILS: &[&str] = &[
        "させられませんでした",
        "させられなかった",
        "させられなくて",
        "させられました",
        "させられません",
        "させられます",
        "させられた",
        "させられて",
        "させられない",
        "させられる",
        "せられませんでした",
        "せられなかった",
        "せられなくて",
        "せられました",
        "せられません",
        "せられます",
        "せられた",
        "せられて",
        "せられない",
        "せられる",
        "されませんでした",
        "されなかった",
        "されなくて",
        "されました",
        "されません",
        "されます",
        "された",
        "されて",
        "されない",
        "される",
    ];
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(tail) = TAILS.iter().find(|t| rest.starts_with(**t)) else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        // Skip ordinary す-verb / lexical せる passives only on the short され… tail.
        if tail.starts_with("され") && is_causative_passive_lexical_a_stem(before) {
            continue;
        }
        let full = format!("{before}{tail}");
        let lemma = token_index_at_byte(tokens, i).map(|(ti, _)| tokens[ti].lemma.as_str());
        // Long ru/する: …させられ…
        if tail.starts_with("させられ") {
            return Some("〈causative-passive〉".into());
        }
        // Long godan: a-stem + せられ… (書かせられた). Lexical 合わせられ… is potential.
        if tail.starts_with("せられ") {
            if is_causative_passive_lexical_a_stem(before) {
                continue;
            }
            if before.chars().next_back().is_some_and(is_a_row_kana) {
                return Some("〈causative-passive〉".into());
            }
            continue;
        }
        // Short form a-stem + され…
        if surface_looks_like_causative_passive(&full, lemma)
            || shattered_short_causative_passive_at(tokens, i)
        {
            if before.ends_with('さ')
                && !before.ends_with("かさ")
                && !before.ends_with("がさ")
                && !surface_looks_like_causative_passive(&full, lemma)
            {
                continue;
            }
            return Some("〈causative-passive〉".into());
        }
    }
    // Token path: only after the surface loop (so a す-verb passive elsewhere cannot hide a hit).
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface.contains("させられ") {
            return Some("〈causative-passive〉".into());
        }
        if surface_looks_like_causative_passive(&tok.surface, Some(tok.lemma.as_str()))
            || shattered_short_causative_passive(tokens, idx)
        {
            if causative_passive_token_is_lexical(tokens, idx, plain_text, &tok.surface) {
                continue;
            }
            return Some("〈causative-passive〉".into());
        }
    }
    None
}

fn causative_passive_token_is_lexical(
    tokens: &[AnalyzedToken],
    idx: usize,
    plain_text: &str,
    surface: &str,
) -> bool {
    // Prefer host immediately before され in this surface / plain_text occurrence.
    if let Some(rel) = surface.find("され") {
        if let Some(abs) = plain_text.find(surface) {
            let before = &plain_text[..abs + rel];
            if is_causative_passive_lexical_a_stem(before) {
                return true;
            }
        }
        // Surface-local host (済まされ / 話され…).
        let host = &surface[..rel];
        if is_causative_passive_lexical_a_stem(host) {
            return true;
        }
    }
    // Shattered 済|ま|された: walk back one token for a-row + prior stem.
    if idx > 0 {
        let prev = &tokens[idx - 1].surface;
        if prev.chars().count() == 1 && prev.chars().next().is_some_and(is_a_row_kana) && idx > 1 {
            let stem = format!("{}{}", tokens[idx - 2].surface, prev);
            if is_causative_passive_lexical_a_stem(&stem) {
                return true;
            }
        }
        if is_causative_passive_lexical_a_stem(prev) {
            return true;
        }
    }
    false
}

fn shattered_short_causative_passive_at(tokens: &[AnalyzedToken], byte_i: usize) -> bool {
    token_index_at_byte(tokens, byte_i)
        .is_some_and(|(ti, _)| shattered_short_causative_passive(tokens, ti))
}

/// Causative te + ください / もらえ / いただ (`〈sasete-kudasai〉`).
fn match_sasete_kudasai(_tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    const TE_TAILS: &[&str] = &["させて", "せて"];
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(te) = TE_TAILS.iter().find(|t| rest.starts_with(**t)) else {
            continue;
        };
        let before = &plain_text[..i];
        if before.is_empty() {
            continue;
        }
        // Productive causative te host (食べさ / 行か / 休ま / 説明さ / …).
        let productive = before.ends_with('さ')
            || [
                "食べさ",
                "見さ",
                "書か",
                "読ま",
                "遊ば",
                "泣か",
                "言わ",
                "飲ま",
                "休ま",
                "行か",
                "撮ら",
                "歌わ",
                "開けさ",
                "開け",
                "説明さ",
                "掃除さ",
                "来さ",
                "こさ",
            ]
            .iter()
            .any(|s| before.ends_with(s))
            || before.chars().next_back().is_some_and(is_a_row_kana);
        if !productive {
            continue;
        }
        // Lexical せる te hosts: before ends just before せて, so check a-stems too.
        // やすませてください ends with すま but is 休む causative, not 済ます.
        if [
            "見せ", "着せ", "乗せ", "任せ", "混ぜ", "寄せ", "知ら", "しら", "合わ", "あわ", "済ま",
            "すま", "まか",
        ]
        .iter()
        .any(|s| before.ends_with(s))
            && !before.ends_with("やすま")
        {
            continue;
        }
        if causative_te_followed_by_request_aux(plain_text, i, te.len()) {
            return Some("〈sasete-kudasai〉".into());
        }
    }
    None
}

fn is_i_row_kana(c: char) -> bool {
    matches!(
        c,
        'い' | 'き' | 'ぎ' | 'し' | 'じ' | 'ち' | 'ぢ' | 'に' | 'ひ' | 'び' | 'ぴ' | 'み' | 'り'
    )
}

fn is_e_row_kana(c: char) -> bool {
    matches!(
        c,
        'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'へ' | 'べ' | 'ぺ' | 'め' | 'れ'
    )
}

fn is_u_row_kana(c: char) -> bool {
    matches!(
        c,
        'う' | 'く'
            | 'ぐ'
            | 'す'
            | 'ず'
            | 'つ'
            | 'づ'
            | 'ぬ'
            | 'ふ'
            | 'ぶ'
            | 'ぷ'
            | 'む'
            | 'ゆ'
            | 'る'
    )
}

/// Imperative / dict+な prohibition (`〈meireikei〉`).
/// Casual stem+な (食べな ≈ なさい short) is intentionally NOT matched.
fn match_meireikei(_tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    // Godan e-row imperatives (closed list — collision-prone).
    const GODAN_E: &[&str] = &[
        "行け",
        "いけ",
        "書け",
        "かけ",
        "待て",
        "まて",
        "読め",
        "よめ",
        "飲め",
        "のめ",
        "聞け",
        "きけ",
        "走れ",
        "はしれ",
        "笑え",
        "わらえ",
        "歌え",
        "うたえ",
        "立て",
        "たて",
        "座れ",
        "すわれ",
        "止まれ",
        "とまれ",
        "頑張れ",
        "がんばれ",
        "帰れ",
        "かえれ",
        "急げ",
        "いそげ",
        "言え",
        // kana いえ is polite "no" / 家 — keep kanji 言え only
        "黙れ",
        "だまれ",
        "やれ",
        "出せ",
        "返せ",
        "取れ",
        "使え",
        "持て",
        "話せ",
        "作れ",
        "落ち着け",
        "おちつけ",
        "戻れ",
        "もどれ",
        "勝て",
        "かて",
    ];
    for imp in GODAN_E {
        if let Some(at) = find_substring(plain_text, imp)
            && meireikei_boundary_ok(plain_text, at, imp, MeireiKind::GodanE)
        {
            return Some("〈meireikei〉".into());
        }
    }
    // Irregulars — scan every occurrence so a concessive にしろ pair does not
    // hide a later real command (雨にしろ雪にしろ、静かにしろ。).
    for imp in ["しろ", "せよ", "来い", "こい", "くれ"] {
        for (at, _) in plain_text.char_indices() {
            if plain_text[at..].starts_with(imp)
                && meireikei_boundary_ok(plain_text, at, imp, MeireiKind::Irregular)
            {
                return Some("〈meireikei〉".into());
            }
        }
    }
    // Pattern: (i/e-row kana | 見/寝/出/着) + ろ
    for (i, _c) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        let Some(stem_ch) = rest.chars().next() else {
            continue;
        };
        let after_stem = rest.get(stem_ch.len_utf8()..).unwrap_or("");
        if !after_stem.starts_with('ろ') {
            continue;
        }
        let ok_stem = is_i_row_kana(stem_ch)
            || is_e_row_kana(stem_ch)
            || matches!(stem_ch, '見' | '寝' | '出' | '着');
        if !ok_stem {
            continue;
        }
        let form_len = stem_ch.len_utf8() + 'ろ'.len_utf8();
        let form = &plain_text[i..i + form_len];
        if meireikei_boundary_ok(plain_text, i, form, MeireiKind::Ro) {
            return Some("〈meireikei〉".into());
        }
    }
    // Pattern: (kanji | く/に/を) + しろ — covered by irregular しろ with left boundary allowing
    // 勉強しろ / 早くしろ via particle/kanji before し.
    // Dictionary + な: u-row kana + な (するな / 行くな / 食べるな via るな)
    for (i, c) in plain_text.char_indices() {
        if !is_u_row_kana(c) {
            continue;
        }
        let rest = &plain_text[i..];
        let after_u = rest.get(c.len_utf8()..).unwrap_or("");
        if !after_u.starts_with('な') {
            continue;
        }
        // Include optional kanji/kana host before the u-row char as part of the form start.
        let form_start = i;
        let form_len = c.len_utf8() + 'な'.len_utf8();
        let form = &plain_text[form_start..form_start + form_len];
        if na_prohibition_boundary_ok(plain_text, form_start, form) {
            return Some("〈meireikei〉".into());
        }
    }
    None
}

#[derive(Clone, Copy)]
enum MeireiKind {
    GodanE,
    Irregular,
    Ro,
}

fn find_substring(plain_text: &str, form: &str) -> Option<usize> {
    plain_text
        .char_indices()
        .find(|&(i, _)| plain_text[i..].starts_with(form))
        .map(|(i, _)| i)
}

/// True when `between` has no sentence-level break (optional `、` is allowed).
fn concessive_pair_between_ok(between: &str) -> bool {
    !between
        .chars()
        .any(|c| matches!(c, '。' | '！' | '!' | '？' | '?' | '」' | '』' | '\n'))
}

/// After the second `にしろ`/`にせよ` of a pair: sentence-final → both are commands
/// (unless the second host is concessive-shaped — see
/// `ni_shiro_second_host_is_concessive_shape`).
///
/// Aligns with `meireikei_boundary_ok`: よ/ね/ぞ/ったら, quotative って/と, and
/// ellipsis count as final. `とにかく` is not quotative と (main clause).
fn ni_shiro_pair_second_is_sentence_final(after_second: &str) -> bool {
    if after_second.starts_with("って") {
        return true;
    }
    if after_second.starts_with('と') && !after_second.starts_with("とにかく") {
        return true;
    }
    let rest = if let Some(r) = after_second.strip_prefix("ったら") {
        r
    } else if let Some(r) = after_second.strip_prefix(['よ', 'ね', 'ぞ']) {
        r
    } else {
        after_second
    };
    match rest.chars().next() {
        None => true,
        Some(c) => {
            matches!(
                c,
                '。' | '！' | '!' | '？' | '?' | '」' | '』' | '\n' | '…' | '‥'
            )
        }
    }
}

/// Host X immediately before に in `Xにしろ` (after prior marker / punctuation).
fn ni_shiro_host_before_ni(before_ni: &str) -> &str {
    let mut start = 0;
    for marker in ["にしろ", "にせよ"] {
        if let Some(i) = before_ni.rfind(marker) {
            start = start.max(i + marker.len());
        }
    }
    for (i, c) in before_ni.char_indices() {
        if matches!(c, '。' | '！' | '!' | '？' | '?' | '」' | '』' | '\n') {
            start = start.max(i + c.len_utf8());
        }
    }
    before_ni[start..]
        .trim_start_matches(|c: char| matches!(c, '、' | ',' | ' ' | '\t') || c.is_whitespace())
}

/// Sentence-final pair stays concessive when the second host is a verb dict / ない
/// form, or a plain noun (not a な-adj / adverbial 〜にする host).
fn ni_shiro_second_host_is_concessive_shape(host: &str) -> bool {
    let host = host.trim();
    if host.is_empty() {
        return false;
    }
    // Predicate after the last case/topic particle (車を買う / 椅子もまっすぐ).
    let pred = host
        .rsplit_once(['を', 'が', 'も', 'は', 'と', 'や'])
        .map(|(_, r)| r)
        .filter(|r| !r.is_empty())
        .unwrap_or(host);

    if pred.ends_with("ない") {
        return true;
    }
    let chars: Vec<char> = pred.chars().collect();
    for len in (2..=6.min(chars.len())).rev() {
        let cand: String = chars[chars.len() - len..].iter().collect();
        if is_godan_verb_dict(&cand)
            || is_ichidan_verb_dict(&cand)
            || matches!(cand.as_str(), "する" | "くる" | "来る")
        {
            return true;
        }
    }
    // な-adj → command (静かにしろ / きれいにしろ).
    if is_na_adjective_dict(pred) {
        return false;
    }
    // い-adj adverbial 〜く (早くしろ).
    if let Some(stem) = pred.strip_suffix('く')
        && !stem.is_empty()
        && is_i_adjective_dict_form(&format!("{stem}い"))
    {
        return false;
    }
    // Plain noun (男 / 女 / 学生) → concessive; 勝手/いい加減/まっすぐ stay commands.
    lexicon_has_kind(pred, WordKind::Noun)
        || lexicon_has_kind(pred, WordKind::SuruNoun)
        || lexicon_has_kind(pred, WordKind::Pronoun)
        || lexicon_has_kind(host, WordKind::Noun)
        || lexicon_has_kind(host, WordKind::SuruNoun)
        || lexicon_has_kind(host, WordKind::Pronoun)
}

fn ni_shiro_pair_is_concessive(plain_text: &str, second_ni_at: usize, after_second: &str) -> bool {
    if !ni_shiro_pair_second_is_sentence_final(after_second) {
        return true;
    }
    let host = ni_shiro_host_before_ni(&plain_text[..second_ni_at]);
    ni_shiro_second_host_is_concessive_shape(host)
}

/// Concessive pair `〜にしろ〜にしろ` / `〜にせよ〜にせよ` (either half).
///
/// Concessive = two markers forming a pair where the **second** runs on into `、`
/// or a main clause, **or** is sentence-final but the second host is verb/ない /
/// plain noun. Lone `にしろ`, or a pair whose second is sentence-final with a
/// な-adj / adverbial host, are commands.
fn is_concessive_ni_shiro_or_seyo_pair(plain_text: &str, at: usize, form: &str) -> bool {
    let marker = match form {
        "しろ" => "にしろ",
        "せよ" => "にせよ",
        _ => return false,
    };
    if !plain_text[..at].ends_with('に') {
        return false;
    }
    let marker_at = at - 'に'.len_utf8();
    let marker_end = at + form.len();
    let before = &plain_text[..marker_at];
    let after_form = &plain_text[marker_end..];

    // Pair with a previous marker: we are the second member.
    if let Some(idx) = before.rfind(marker) {
        let between = &before[idx + marker.len()..];
        if concessive_pair_between_ok(between)
            && ni_shiro_pair_is_concessive(plain_text, marker_at, after_form)
        {
            return true;
        }
    }
    // Pair with a following marker: we are the first; inspect after the second.
    if let Some(rel) = after_form.find(marker) {
        let between = &after_form[..rel];
        if concessive_pair_between_ok(between) {
            let second_ni_at = marker_end + rel;
            let second_end = second_ni_at + marker.len();
            let after_second = &plain_text[second_end..];
            if ni_shiro_pair_is_concessive(plain_text, second_ni_at, after_second) {
                return true;
            }
        }
    }
    false
}

fn meireikei_boundary_ok(plain_text: &str, at: usize, form: &str, kind: MeireiKind) -> bool {
    let form_chars = form.chars().count();
    let before = &plain_text[..at];
    let after_start = plain_text[at..]
        .char_indices()
        .nth(form_chars)
        .map(|(i, _)| at + i)
        .unwrap_or(plain_text.len());
    let after = &plain_text[after_start..];

    // Volitional 〜よう must not match via よ boundary (かけよう / 立てよう).
    if after.starts_with("よう") {
        return false;
    }
    // なくなって is not 泣くな + って.
    if form.ends_with("なくな") && after.starts_with("って") {
        return false;
    }
    // かけ / 立て before comma is te-stem chaining, not imperative.
    if matches!(kind, MeireiKind::GodanE)
        && matches!(form, "かけ" | "立て" | "たて")
        && after.starts_with('、')
    {
        return false;
    }
    // Potential / mid-sentence connective before 、 after が/も/に
    // (このカードが使え、… / 試合に勝て、…), not an imperative.
    if matches!(kind, MeireiKind::GodanE)
        && after.starts_with('、')
        && (before.ends_with('が') || before.ends_with('も') || before.ends_with('に'))
    {
        return false;
    }

    let after_ok = after.is_empty()
        || after.starts_with('」')
        || after.starts_with('』')
        || after.starts_with('！')
        || after.starts_with('!')
        || after.starts_with('。')
        || after.starts_with('、')
        || after.starts_with('よ')
        || after.starts_with('と')
        || after.starts_with("って")
        || after.starts_with('ね');
    if !after_ok {
        return false;
    }

    let form_head = form.chars().next();
    if form_head.is_some_and(is_kanji) {
        return true;
    }
    // Pattern ろ (食べろ / やめろ / 開けろ): host may be kanji + stem kana or multi-mora
    // kana. Reject いろいろ (…ろ + いろ); むしろ/うしろ (む/う + しろ); bare いろ/きいろ.
    if matches!(kind, MeireiKind::Ro) {
        if before.ends_with('ろ') {
            return false;
        }
        if form == "しろ" {
            // むしろ / うしろ / 色はしろ / しろとくろ
            if before.ends_with('う') || before.ends_with('む') || before.ends_with('は') {
                return false;
            }
            // Idiom どちらにしろ / どっちにしろ / いずれにしろ / 何にしろ / なんにしろ
            if before.ends_with("どちらに")
                || before.ends_with("どっちに")
                || before.ends_with("いずれに")
                || before.ends_with("何に")
                || before.ends_with("なんに")
            {
                return false;
            }
            // Concessive 〜にしろ〜にしろ (either half; with/without 、).
            if is_concessive_ni_shiro_or_seyo_pair(plain_text, at, form) {
                return false;
            }
            // Reject bare しろとくろ (no kana/kanji before); keep 勉強しろと…
            if after.starts_with('と')
                && !after.starts_with("と言")
                && !after.starts_with("って")
                && !before
                    .chars()
                    .next_back()
                    .is_some_and(|c| is_kana(c) || is_kanji(c))
            {
                return false;
            }
            return true;
        }
        if form == "いろ" {
            return before.ends_with('て') || before.ends_with('で') || before.ends_with('に');
        }
        return true;
    }
    // しろ after noun (勉強しろ) / adverb (早くしろ): allow kanji or i-row before し.
    // Reject 色はしろ / しろとくろ (は/と noun contexts) and むしろ/うしろ.
    if form == "しろ" || form == "せよ" {
        if before.ends_with('う') || before.ends_with('む') || before.ends_with('は') {
            return false;
        }
        // Idiom どちらにしろ / どっちにしろ / いずれにしろ / 何にしろ / なんにしろ
        if before.ends_with("どちらに")
            || before.ends_with("どっちに")
            || before.ends_with("いずれに")
            || before.ends_with("何に")
            || before.ends_with("なんに")
        {
            return false;
        }
        // Concessive 〜にしろ〜にしろ / 〜にせよ〜にせよ (either half; with/without 、).
        if is_concessive_ni_shiro_or_seyo_pair(plain_text, at, form) {
            return false;
        }
        // Reject bare しろとくろ (no kana/kanji before); keep 勉強しろと先生に…
        if after.starts_with('と')
            && !after.starts_with("と言")
            && !after.starts_with("って")
            && !before
                .chars()
                .next_back()
                .is_some_and(|c| is_kana(c) || is_kanji(c))
        {
            return false;
        }
        return at == 0
            || before.chars().next_back().is_some_and(|c| {
                is_kanji(c)
                    || is_i_row_kana(c)
                    || matches!(c, 'を' | 'に' | 'が' | 'で' | 'も' | '「' | '『')
                    || (!is_kana(c) && !is_kanji(c))
            });
    }
    // て/で + くれ (待ってくれ / やめてくれ)
    if form == "くれ" {
        return at == 0
            || before.ends_with('て')
            || before.ends_with('で')
            || before.chars().next_back().is_some_and(|c| {
                is_kanji(c)
                    || matches!(
                        c,
                        'を' | 'に' | 'が' | 'は' | 'と' | 'で' | 'も' | '「' | '『'
                    )
                    || (!is_kana(c) && !is_kanji(c))
            });
    }
    // て + こい (出てこい); reject コーヒーはこい (adjective 濃い)
    if form == "こい" || form == "来い" {
        if before.ends_with('は') || before.ends_with('が') {
            return false;
        }
        return at == 0
            || before.ends_with('て')
            || before.ends_with('で')
            || before.chars().next_back().is_some_and(|c| {
                is_kanji(c)
                    || matches!(c, 'を' | 'に' | 'と' | 'で' | 'も' | '「' | '『')
                    || (!is_kana(c) && !is_kanji(c))
            });
    }
    at == 0
        || before.ends_with('「')
        || before.ends_with('『')
        || before.ends_with('。')
        || before.ends_with('、')
        || before.ends_with('！')
        || before.ends_with('!')
        || before.ends_with('？')
        || before.ends_with('?')
        || before.ends_with(' ')
        || before.ends_with('\u{3000}')
        || before.ends_with("って")
        || before.chars().next_back().is_some_and(|c| {
            (!is_kana(c) && !is_kanji(c))
                || matches!(c, 'と' | 'は' | 'が' | 'を' | 'に' | 'で' | 'も')
        })
}

fn na_prohibition_boundary_ok(plain_text: &str, at: usize, form: &str) -> bool {
    let form_chars = form.chars().count();
    let after_start = plain_text[at..]
        .char_indices()
        .nth(form_chars)
        .map(|(i, _)| at + i)
        .unwrap_or(plain_text.len());
    let after = &plain_text[after_start..];
    // Volitional / chaining guards shared with other imperatives.
    if after.starts_with("よう") {
        return false;
    }
    // なくなって (財布がなくなって…) is not 泣くな + って; form is only the final くな.
    let before = &plain_text[..at];
    if after.starts_with("って")
        && (form.ends_with("なくな") || (form == "くな" && before.ends_with('な')))
    {
        return false;
    }
    // Reject every くなって by default (review 4918699520 / 4919011873).
    // Re-allow only allowlisted kanji く-verb hosts before 言-quotative or って、.
    // Adj く + って言* (遅くなって言った) must not tag.
    if form == "くな" && after.starts_with("って") {
        let quoted = ["って言わ", "って言っ", "って言い", "って言う"]
            .iter()
            .any(|q| after.starts_with(q));
        // Kanji く-verb hosts only (review 4919011873; not kana — い ends adj stems).
        // 開 covers ひらく/あく.
        let verb_host = [
            "動", "行", "泣", "聞", "書", "歩", "働", "置", "近づ", "開", "引", "弾", "吹", "履",
            "描", "抜", "驚",
        ]
        .iter()
        .any(|v| before.ends_with(v));
        if !(verb_host && (quoted || after.starts_with("って、"))) {
            return false;
        }
    }
    // どうなって / そうなって / こうなって / もうなって; だろうな / でしょうな;
    // そうなとき / ようなところ (evidential / similative な, not prohibition).
    if form == "うな" {
        if before.ends_with("だろ") || before.ends_with("でしょ") {
            return false;
        }
        // そうな / ような + noun (とき / ところ / …)
        if before.ends_with('そ') || before.ends_with('よ') {
            return false;
        }
        if after.starts_with("って")
            && (before.ends_with('ど')
                || before.ends_with('そ')
                || before.ends_with('こ')
                || before.ends_with('も'))
        {
            return false;
        }
        // ありがとうな (musing)
        if before.ends_with("ありがと") || before.ends_with("りがと") {
            return false;
        }
    }
    // 私は思うな (musing) — not a sharp prohibition
    if (form == "むな" || form == "うな")
        && (before.ends_with("は思")
            || before.ends_with("はおも")
            || before.ends_with('思')
            || before.ends_with("おも"))
        && !after.starts_with('！')
        && !after.starts_with('!')
    {
        return false;
    }
    let after_ok = after.is_empty()
        || after.starts_with('」')
        || after.starts_with('』')
        || after.starts_with('！')
        || after.starts_with('!')
        || after.starts_with('。')
        || after.starts_with('、')
        || after.starts_with('よ')
        || after.starts_with('と')
        || after.starts_with("って")
        || after.starts_with('ね');
    if !after_ok {
        return false;
    }
    // Reject なら / なく / ないで / なさい / なあ / くなって
    // (くなって also covers 寒くなって via u-row く + な + くなって).
    if after.starts_with("くなって") {
        return false;
    }
    !(after.starts_with('ら')
        || after.starts_with('く')
        || after.starts_with("いで")
        || after.starts_with("さい")
        || after.starts_with('あ')
        || after.starts_with('ぁ'))
}

/// Stem + なさい (`〈nasai〉`).
fn match_nasai(_tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    const NASAI: &str = "なさい";
    for (i, _) in plain_text.char_indices() {
        if !plain_text[i..].starts_with(NASAI) {
            continue;
        }
        let before = &plain_text[..i];
        let after = &plain_text[i + NASAI.len()..];
        if after.starts_with('ま') {
            // なさいます / なさいました
            continue;
        }
        if before.ends_with("おやすみ")
            || before.ends_with("お休み")
            || before.ends_with("おかえり")
            || before.ends_with("お帰り")
        {
            continue;
        }
        // Reject dictionary+なさい (食べるなさい) and te+なさい (食べてなさい),
        // but keep 捨て / 立て / 育て hosts.
        if before.ends_with('る') {
            continue;
        }
        if (before.ends_with('て') || before.ends_with('で'))
            && !(before.ends_with("捨て") || before.ends_with("立て") || before.ends_with("育て"))
        {
            continue;
        }
        let Some(prev) = before.chars().next_back() else {
            continue;
        };
        let ok_prev = is_i_row_kana(prev)
            || is_e_row_kana(prev)
            || matches!(prev, '来' | '見' | '寝' | '出' | '着' | 'し');
        if !ok_prev {
            continue;
        }
        // Right boundary: end / punct / ね / よ / quoted と・って / ？
        let after_ok = after.is_empty()
            || after.starts_with('。')
            || after.starts_with('！')
            || after.starts_with('!')
            || after.starts_with('？')
            || after.starts_with('?')
            || after.starts_with('」')
            || after.starts_with('ね')
            || after.starts_with('よ')
            || after.starts_with('と')
            || after.starts_with("って")
            || after.starts_with('、');
        if after_ok {
            return Some("〈nasai〉".into());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 18 part 3: 尊敬語 / 謙譲語 readers
//
// Decisions encoded here (also in unit18.rs / lessons):
// - いただきます tags 〈kenjougo〉 (humble いただく, including meal greeting).
// - お願いする / お願いします tags 〈kenjougo〉 (お〜する).
// - お世話になる does NOT tag 〈sonkeigo〉 via お〜になる (fixed phrase; 世話 ≠ verb stem).
// - まいった / 参った do NOT tag 〈kenjougo〉 via 参る ("I give up").
// - 申し込む / 申し訳 / 申し訳ありません do NOT tag via 申す.
// - ご飯 / ご主人 / ご家族 alone do NOT tag 〈sonkeigo〉.
// - Kana もうす forms only after と; kana まいる needs particle/start boundary;
//   kana おる/おります only after verb て/で or に/は.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeigoRightEdge {
    /// ます-family: punctuation / particles / ませ continuation.
    Strict,
    /// て / た / dictionary / ない / たら: any continuation (noun-modifying, て＋ください/いる).
    Open,
}

/// Right-edge ok for keigo surfaces: end / punct / quote / 、/と/って / particles / ねよ / ませ.
fn keigo_after_ok(after: &str) -> bool {
    after.is_empty()
        || after.starts_with('。')
        || after.starts_with('！')
        || after.starts_with('!')
        || after.starts_with('？')
        || after.starts_with('?')
        || after.starts_with('」')
        || after.starts_with('』')
        || after.starts_with('、')
        || after.starts_with('と')
        || after.starts_with("って")
        || after.starts_with('ね')
        || after.starts_with('よ')
        || after.starts_with('か')
        || after.starts_with('が')
        || after.starts_with('を')
        || after.starts_with('に')
        || after.starts_with('は')
        || after.starts_with('も')
        || after.starts_with('で')
        || after.starts_with('の')
        || after.starts_with('へ')
        || after.starts_with("から")
        || after.starts_with("まで")
        || after.starts_with("ませ")
}

fn keigo_form_at_edge(plain_text: &str, at: usize, form: &str, edge: KeigoRightEdge) -> bool {
    if !plain_text[at..].starts_with(form) {
        return false;
    }
    let after_start = plain_text[at..]
        .char_indices()
        .nth(form.chars().count())
        .map(|(i, _)| at + i)
        .unwrap_or(plain_text.len());
    match edge {
        KeigoRightEdge::Open => true,
        KeigoRightEdge::Strict => keigo_after_ok(&plain_text[after_start..]),
    }
}

/// Closed native verb stems for お+stem+になる / お+stem+ください / お+stem+する.
/// Also used as a fast path; open masu-stem matching covers stems not listed here.
const O_VERB_STEMS: &[&str] = &[
    "読み",
    "よみ",
    "待ち",
    "まち",
    "帰り",
    "かえり",
    "書き",
    "かき",
    "使い",
    "つかい",
    "聞き",
    "きき",
    "呼び",
    "よび",
    "持ち",
    "もち",
    "送り",
    "おくり",
    "話し",
    "はなし",
    "歩き",
    "あるき",
    "買い",
    "かい",
    "売り",
    "うり",
    "作り",
    "つくり",
    "座り",
    "すわり",
    "立ち",
    "たち",
    "走り",
    "はしり",
    "泳ぎ",
    "およぎ",
    "遊び",
    "あそび",
    "休み",
    "やすみ",
    "入り",
    "はいり",
    "出し",
    "だし",
    "始め",
    "はじめ",
    "教え",
    "おしえ",
    "考え",
    "かんがえ",
    "調べ",
    "しらべ",
    "開け",
    "あけ",
    "閉じ",
    "とじ",
    "忘れ",
    "わすれ",
    "覚え",
    "おぼえ",
    "借り",
    "かり",
    "貸し",
    "かし",
    "願い",
    "ねがい",
    "選び",
    "えらび",
    "探し",
    "さがし",
    "直し",
    "なおし",
    "渡し",
    "わたし",
    "届け",
    "とどけ",
    "答え",
    "こたえ",
    "決め",
    "きめ",
    // Everyday stems (Ardin / teacher)
    "飲み",
    "のみ",
    "乗り",
    "のり",
    "降り",
    "おり",
    "取り",
    "とり",
    "急ぎ",
    "いそぎ",
    "召し上がり",
    "めしあがり",
    "会い",
    "あい",
    "手伝い",
    "てつだい",
    "見せ",
    "みせ",
    "知らせ",
    "しらせ",
    "伝え",
    "つたえ",
    "越し",
    "こし",
    "いで",
    "見え",
    "みえ",
    "電話",
    "でんわ",
    // Closed list: kana とおり contains particle-looking と, so open-stem scan rejects it.
    "通り",
    "とおり",
];

/// Nouns rejected as お〜になる / お〜する hosts (fixed phrases / non-verb stems).
const O_NARU_REJECT_STEMS: &[&str] = &[
    "金",
    "かね",
    "湯",
    "ゆ",
    "世話",
    "せわ",
    "昼",
    "ひる",
    "なか",
    "腹",
    "はら",
    "菓子",
    "かし",
    "茶",
    "ちゃ",
    "礼",
    "れい",
    // Everyday お＋noun (Ardin 4919486739) — not verb ます-stems
    "しゃれ",
    "しゃべり",
    "金持ち",
    "かねもち",
    "年寄り",
    "としより",
    "祭り",
    "まつり",
    "かわり",
    "代わり",
    "すし",
    "寿司",
    "鮨",
    // Keep 通り/とおり out of rejects — お通り/おとおりください is real keigo.
    "におい",
    "匂い",
    "友だち",
    "ともだち",
    "昼休み",
    "ひるやすみ",
    "喋り",
    // Everyday お＋noun false hits (Unit 18 reader leftovers)
    "つり",
    "釣り",
    "しぼり",
    "絞り",
    "しまい",
    "仕舞い",
    "まけ",
    "負け",
];

/// Sino-Japanese verbal nouns for ご+N+になる / ご+N+ください / ご+N+する.
const GO_SINO_NOUNS: &[&str] = &[
    "利用",
    "りよう",
    "説明",
    "せつめい",
    "確認",
    "かくにん",
    "案内",
    "あんない",
    "連絡",
    "れんらく",
    "相談",
    "そうだん",
    "報告",
    "ほうこく",
    "来店",
    "らいてん",
    "来社",
    "らいしゃ",
    "入場",
    "にゅうじょう",
    "記入",
    "きにゅう",
    "提出",
    "ていしゅつ",
    "準備",
    "じゅんび",
    "協力",
    "きょうりょく",
    "検討",
    "けんとう",
    "参加",
    "さんか",
    "出席",
    "しゅっせき",
    "注意",
    "ちゅうい",
    "紹介",
    "しょうかい",
    "用意",
    "ようい",
    "遠慮",
    "えんりょ",
    "予約",
    "よやく",
    "乗車",
    "じょうしゃ",
    "質問",
    "しつもん",
    "安心",
    "あんしん",
    "理解",
    "りかい",
    "了承",
    "りょうしょう",
];

/// Honorific special-verb family: generate conjugations from stems.
struct KeigoVerbFamily {
    /// ます-stem (いらっしゃい / 召し上がり / なさい / ください).
    masu_stem: &'static str,
    /// Dictionary form when it should match with an open right edge.
    dict: Option<&'static str>,
    /// て-form.
    te: Option<&'static str>,
    /// た-form.
    ta: Option<&'static str>,
    /// 未然形 stem for ない / なかった (いらっしゃら).
    a_stem: Option<&'static str>,
    /// Extra fixed surfaces (longest-relevant phrases).
    extras: &'static [&'static str],
}

fn push_masu_family(out: &mut Vec<(String, KeigoRightEdge)>, stem: &str) {
    for end in [
        "ませんでした",
        "ません",
        "ました",
        "ましょう",
        "ます",
        "ませ",
    ] {
        out.push((format!("{stem}{end}"), KeigoRightEdge::Strict));
    }
}

fn generate_keigo_family(fam: &KeigoVerbFamily) -> Vec<(String, KeigoRightEdge)> {
    let mut out = Vec::new();
    push_masu_family(&mut out, fam.masu_stem);
    if let Some(te) = fam.te {
        out.push((te.to_string(), KeigoRightEdge::Open));
    }
    if let Some(ta) = fam.ta {
        out.push((ta.to_string(), KeigoRightEdge::Open));
        out.push((format!("{ta}ら"), KeigoRightEdge::Open));
    }
    if let Some(dict) = fam.dict {
        out.push((dict.to_string(), KeigoRightEdge::Open));
    }
    if let Some(a) = fam.a_stem {
        out.push((format!("{a}ない"), KeigoRightEdge::Open));
        out.push((format!("{a}なかった"), KeigoRightEdge::Open));
    }
    for extra in fam.extras {
        // Extras that look like te/ta/dict/nai get open edges; masu-family stay strict.
        let edge = if extra.ends_with("ませんでした")
            || extra.ends_with("ません")
            || extra.ends_with("ました")
            || extra.ends_with("ましょう")
            || extra.ends_with("ます")
            || extra.ends_with("ませ")
            || extra.ends_with("です")
            || extra.ends_with('だ')
        {
            KeigoRightEdge::Strict
        } else if extra.ends_with('て')
            || extra.ends_with('で')
            || extra.ends_with('た')
            || extra.ends_with('だ')
            || extra.ends_with("ない")
            || extra.ends_with("なかった")
            || extra.ends_with("たら")
            || extra.ends_with("たい")
            || extra.ends_with('る')
            || extra.ends_with('う')
            || extra.ends_with('く')
            || extra.ends_with('ぐ')
            || extra.ends_with('す')
            || extra.ends_with('つ')
            || extra.ends_with('ぬ')
            || extra.ends_with('ぶ')
            || extra.ends_with('む')
        {
            KeigoRightEdge::Open
        } else {
            KeigoRightEdge::Strict
        };
        out.push(((*extra).to_string(), edge));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

fn sonkeigo_special_forms() -> &'static [(String, KeigoRightEdge)] {
    static FORMS: OnceLock<Vec<(String, KeigoRightEdge)>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let families = [
            KeigoVerbFamily {
                masu_stem: "いらっしゃい",
                dict: Some("いらっしゃる"),
                te: Some("いらっしゃって"),
                ta: Some("いらっしゃった"),
                a_stem: Some("いらっしゃら"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "おっしゃい",
                dict: Some("おっしゃる"),
                te: Some("おっしゃって"),
                ta: Some("おっしゃった"),
                a_stem: Some("おっしゃら"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "召し上がり",
                dict: Some("召し上がる"),
                te: Some("召し上がって"),
                ta: Some("召し上がった"),
                a_stem: Some("召し上がら"),
                extras: &[
                    "お召し上がりになりました",
                    "お召し上がりになります",
                    "お召し上がりになる",
                    "お召し上がりください",
                ],
            },
            KeigoVerbFamily {
                masu_stem: "めしあがり",
                dict: Some("めしあがる"),
                te: Some("めしあがって"),
                ta: Some("めしあがった"),
                a_stem: Some("めしあがら"),
                extras: &[
                    "おめしあがりになりました",
                    "おめしあがりになります",
                    "おめしあがりになる",
                    "おめしあがりください",
                ],
            },
            KeigoVerbFamily {
                masu_stem: "なさい",
                dict: Some("なさる"),
                te: Some("なさって"),
                ta: Some("なさった"),
                a_stem: Some("なさら"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "ください",
                dict: Some("くださる"),
                te: Some("くださって"),
                ta: Some("くださった"),
                a_stem: Some("くださら"),
                extras: &[],
            },
        ];
        let mut out = Vec::new();
        for fam in &families {
            out.extend(generate_keigo_family(fam));
        }
        // ご覧になる / ごらんになる via family so ません / って / った hit (Ardin 4919486761).
        out.extend(generate_keigo_family(&KeigoVerbFamily {
            masu_stem: "ご覧になり",
            dict: Some("ご覧になる"),
            te: Some("ご覧になって"),
            ta: Some("ご覧になった"),
            a_stem: Some("ご覧になら"),
            extras: &["ご覧くださいませ", "ご覧ください"],
        }));
        out.extend(generate_keigo_family(&KeigoVerbFamily {
            masu_stem: "ごらんになり",
            dict: Some("ごらんになる"),
            te: Some("ごらんになって"),
            ta: Some("ごらんになった"),
            a_stem: Some("ごらんになら"),
            extras: &["ごらんくださいませ", "ごらんください"],
        }));
        // ご存じ / お休み fixed phrases (ご存じない is honorific, not humble 存じ)
        for (form, edge) in [
            ("ご存じありません", KeigoRightEdge::Strict),
            ("ご存じない", KeigoRightEdge::Open),
            ("ご存じでしょうか", KeigoRightEdge::Strict),
            ("ご存じですか", KeigoRightEdge::Strict),
            ("ご存じです", KeigoRightEdge::Strict),
            ("ご存じだ", KeigoRightEdge::Strict),
            ("ご存じ", KeigoRightEdge::Strict),
            ("ご存知ありません", KeigoRightEdge::Strict),
            ("ご存知ない", KeigoRightEdge::Open),
            ("ご存知でしょうか", KeigoRightEdge::Strict),
            ("ご存知ですか", KeigoRightEdge::Strict),
            ("ご存知です", KeigoRightEdge::Strict),
            ("ご存知だ", KeigoRightEdge::Strict),
            ("ご存知", KeigoRightEdge::Strict),
            ("お休みになりました", KeigoRightEdge::Strict),
            ("お休みになります", KeigoRightEdge::Strict),
            ("お休みになる", KeigoRightEdge::Open),
            ("おやすみになりました", KeigoRightEdge::Strict),
            ("おやすみになります", KeigoRightEdge::Strict),
            ("おやすみになる", KeigoRightEdge::Open),
        ] {
            out.push((form.to_string(), edge));
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    })
}

fn kenjougo_special_forms() -> &'static [(String, KeigoRightEdge)] {
    static FORMS: OnceLock<Vec<(String, KeigoRightEdge)>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let families = [
            KeigoVerbFamily {
                masu_stem: "参り",
                dict: Some("参る"),
                te: Some("参って"),
                ta: Some("参った"),
                a_stem: Some("参ら"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "まいり",
                dict: Some("まいる"),
                te: Some("まいって"),
                ta: Some("まいった"),
                a_stem: Some("まいら"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "申し上げ",
                dict: Some("申し上げる"),
                te: Some("申し上げて"),
                ta: Some("申し上げた"),
                a_stem: Some("申し上げ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "もうしあげ",
                dict: Some("もうしあげる"),
                te: Some("もうしあげて"),
                ta: Some("もうしあげた"),
                a_stem: Some("もうしあげ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "申し",
                dict: Some("申す"),
                te: Some("申して"),
                ta: Some("申した"),
                a_stem: Some("申さ"),
                extras: &["申しております", "申しておる"],
            },
            // Kana もうし… kept for もうしあげ (above) and 〜ともうします / もうしております.
            KeigoVerbFamily {
                masu_stem: "もうし",
                dict: Some("もうす"),
                te: Some("もうして"),
                ta: Some("もうした"),
                a_stem: Some("もうさ"),
                extras: &["もうしております", "もうしておる"],
            },
            KeigoVerbFamily {
                masu_stem: "いただき",
                dict: Some("いただく"),
                te: Some("いただいて"),
                ta: Some("いただいた"),
                a_stem: Some("いただか"),
                // 連用中止 いただき、
                extras: &["いただき"],
            },
            KeigoVerbFamily {
                masu_stem: "頂き",
                dict: Some("頂く"),
                te: Some("頂いて"),
                ta: Some("頂いた"),
                a_stem: Some("頂か"),
                extras: &["頂き"],
            },
            KeigoVerbFamily {
                masu_stem: "拝見し",
                dict: Some("拝見する"),
                te: Some("拝見して"),
                ta: Some("拝見した"),
                a_stem: None,
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "はいけんし",
                dict: Some("はいけんする"),
                te: Some("はいけんして"),
                ta: Some("はいけんした"),
                a_stem: None,
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "いたし",
                dict: Some("いたす"),
                te: Some("いたして"),
                ta: Some("いたした"),
                a_stem: Some("いたさ"),
                extras: &[],
            },
            // Kanji 致す (お願い致します)
            KeigoVerbFamily {
                masu_stem: "致し",
                dict: Some("致す"),
                te: Some("致して"),
                ta: Some("致した"),
                a_stem: Some("致さ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "伺い",
                dict: Some("伺う"),
                te: Some("伺って"),
                ta: Some("伺った"),
                a_stem: Some("伺わ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "うかがい",
                dict: Some("うかがう"),
                te: Some("うかがって"),
                ta: Some("うかがった"),
                a_stem: Some("うかがわ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "存じ",
                dict: Some("存じる"),
                te: Some("存じて"),
                ta: Some("存じた"),
                a_stem: Some("存じ"),
                extras: &["存じております", "存じています", "存じます"],
            },
            KeigoVerbFamily {
                masu_stem: "存じ上げ",
                dict: Some("存じ上げる"),
                te: Some("存じ上げて"),
                ta: Some("存じ上げた"),
                a_stem: Some("存じ上げ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "ぞんじ",
                dict: Some("ぞんじる"),
                te: Some("ぞんじて"),
                ta: Some("ぞんじた"),
                a_stem: Some("ぞんじ"),
                extras: &["ぞんじております", "ぞんじます"],
            },
            KeigoVerbFamily {
                masu_stem: "差し上げ",
                dict: Some("差し上げる"),
                te: Some("差し上げて"),
                ta: Some("差し上げた"),
                a_stem: Some("差し上げ"),
                extras: &[],
            },
            KeigoVerbFamily {
                masu_stem: "さしあげ",
                dict: Some("さしあげる"),
                te: Some("さしあげて"),
                ta: Some("さしあげた"),
                a_stem: Some("さしあげ"),
                extras: &[],
            },
        ];
        let mut out = Vec::new();
        for fam in &families {
            out.extend(generate_keigo_family(fam));
        }
        // おる / おります / おりません with left-boundary checks in matcher.
        out.extend(generate_keigo_family(&KeigoVerbFamily {
            masu_stem: "おり",
            dict: Some("おる"),
            te: Some("おって"),
            ta: Some("おった"),
            a_stem: Some("おら"),
            extras: &[],
        }));
        // お目にかかる via family so ません / って / った hit (Ardin 4919486761).
        out.extend(generate_keigo_family(&KeigoVerbFamily {
            masu_stem: "お目にかかり",
            dict: Some("お目にかかる"),
            te: Some("お目にかかって"),
            ta: Some("お目にかかった"),
            a_stem: Some("お目にかから"),
            extras: &["お目にかかれて", "お目にかかりたい"],
        }));
        for (form, edge) in [
            ("ております", KeigoRightEdge::Strict),
            ("ておる", KeigoRightEdge::Open),
        ] {
            out.push((form.to_string(), edge));
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    })
}

fn sonkeigo_o_naru_reject(before_o: &str, stem: &str) -> bool {
    if O_NARU_REJECT_STEMS.contains(&stem) {
        return true;
    }
    // おなかになる / お腹になる
    if stem == "なか" || stem == "腹" || stem == "はら" {
        return before_o.ends_with('お') || before_o.is_empty();
    }
    false
}

fn looks_like_masu_stem_token(stem: &str) -> bool {
    let n = stem.chars().count();
    // One-kana "stems" (り / い) false-hit inside とおり / におい (Ardin 4919486739).
    // Allow only 話 as a single-character stem (お話します / お話になる).
    if stem.is_empty() || n > 8 || (n == 1 && stem != "話") {
        return false;
    }
    if O_NARU_REJECT_STEMS.contains(&stem) {
        return false;
    }
    // Reject stems that are only the honorific prefixes themselves.
    if matches!(stem, "お" | "ご") {
        return false;
    }
    // Open-stem scan must not eat particles / clause material
    // (お大事にして…, おみやげを買ったりします…).
    if stem.contains("から")
        || stem.contains("まで")
        || stem.contains("たり")
        || stem.chars().any(|c| {
            matches!(
                c,
                'を' | 'が'
                    | 'に'
                    | 'へ'
                    | 'で'
                    | 'と'
                    | 'は'
                    | 'も'
                    | 'の'
                    | 'や'
                    | '、'
                    | '。'
                    | '「'
                    | '』'
                    | '」'
                    | '『'
            )
        })
    {
        return false;
    }
    let Some(last) = stem.chars().last() else {
        return false;
    };
    // ます-stem endings only (godan i-row / ichidan e-row / し). Do NOT allow て/で —
    // that false-tagged ておいてください / お酒を飲まないでください as お〜ください.
    matches!(
        last,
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
            | 'ぜ'
            | 'べ'
            | 'め'
            | 'れ'
            | '話' // お電話
    ) || stem == "いで"
        || stem == "越し"
        || stem == "電話"
        || stem == "でんわ"
}

const O_GO_NARU_TAILS: &[&str] = &[
    "になりました",
    "になりません", // before になります (prefix)
    "になります",
    "になって",
    "になった",
    "になる",
    "くださいませ",
    "ください",
    "下さいませ",
    "下さい",
];

const O_GO_SURU_TAILS: &[&str] = &[
    "しております",
    "いたしました",
    "いたします",
    "しましょう",
    "しません", // before します
    "しました",
    "します",
    "して",
    "した",
    "する",
    "いたす",
    "いただき",
];

fn o_go_form_edge(tail: &str) -> KeigoRightEdge {
    if tail.ends_with('て')
        || tail.ends_with('で')
        || tail.ends_with('た')
        || tail == "する"
        || tail == "いたす"
        || tail == "になる"
        || tail == "いただき"
    {
        KeigoRightEdge::Open
    } else {
        KeigoRightEdge::Strict
    }
}

fn match_sonkeigo_o_go_patterns(plain_text: &str) -> bool {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if rest.starts_with('お') {
            let after_o = &rest['お'.len_utf8()..];
            let before_o = &plain_text[..i];
            // Closed + open stem scan with explicit form+edge check.
            let mut stems: Vec<&str> = O_VERB_STEMS.to_vec();
            stems.sort_by_key(|b| std::cmp::Reverse(b.chars().count()));
            let mut matched = false;
            for stem in &stems {
                if !after_o.starts_with(stem) {
                    continue;
                }
                if sonkeigo_o_naru_reject(before_o, stem) {
                    continue;
                }
                let after_stem = &after_o[stem.len()..];
                for tail in O_GO_NARU_TAILS {
                    if after_stem.starts_with(tail)
                        && keigo_form_at_edge(
                            plain_text,
                            i,
                            &format!("お{stem}{tail}"),
                            o_go_form_edge(tail),
                        )
                    {
                        matched = true;
                        break;
                    }
                }
                if matched {
                    break;
                }
            }
            if !matched {
                for (byte_idx, _) in after_o.char_indices() {
                    if byte_idx == 0 {
                        continue;
                    }
                    let stem = &after_o[..byte_idx];
                    if !looks_like_masu_stem_token(stem) || sonkeigo_o_naru_reject(before_o, stem) {
                        continue;
                    }
                    let after_stem = &after_o[byte_idx..];
                    for tail in O_GO_NARU_TAILS {
                        if after_stem.starts_with(tail)
                            && keigo_form_at_edge(
                                plain_text,
                                i,
                                &format!("お{stem}{tail}"),
                                o_go_form_edge(tail),
                            )
                        {
                            matched = true;
                            break;
                        }
                    }
                    if matched {
                        break;
                    }
                }
            }
            if matched {
                return true;
            }
        }
        if rest.starts_with('ご') {
            let after_go = &rest['ご'.len_utf8()..];
            if after_go.starts_with("飯")
                || after_go.starts_with("はん")
                || after_go.starts_with("主人")
                || after_go.starts_with("しゅじん")
                || after_go.starts_with("家族")
                || after_go.starts_with("かぞく")
            {
                let skip_bare = !(after_go.starts_with("飯になる")
                    || after_go.starts_with("はんになる")
                    || after_go.starts_with("主人になる")
                    || after_go.starts_with("しゅじんになる")
                    || after_go.starts_with("家族になる")
                    || after_go.starts_with("かぞくになる")
                    || after_go.starts_with("飯ください")
                    || after_go.starts_with("主人ください")
                    || after_go.starts_with("家族ください"));
                if skip_bare {
                    continue;
                }
            }
            let mut nouns: Vec<&str> = GO_SINO_NOUNS.to_vec();
            nouns.sort_by_key(|b| std::cmp::Reverse(b.chars().count()));
            for noun in nouns {
                if !after_go.starts_with(noun) {
                    continue;
                }
                let after_n = &after_go[noun.len()..];
                for tail in O_GO_NARU_TAILS {
                    if after_n.starts_with(tail)
                        && keigo_form_at_edge(
                            plain_text,
                            i,
                            &format!("ご{noun}{tail}"),
                            o_go_form_edge(tail),
                        )
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// 尊敬語 (`〈sonkeigo〉`): special verbs, お/ご〜になる, お/ご〜ください.
fn match_sonkeigo(_tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        for (form, edge) in sonkeigo_special_forms() {
            if !keigo_form_at_edge(plain_text, i, form, *edge) {
                continue;
            }
            // Optional teacher trap: しなさいます is not honorific なさる.
            if form.starts_with("なさい") && plain_text[..i].ends_with('し') {
                continue;
            }
            return Some("〈sonkeigo〉".into());
        }
    }
    if match_sonkeigo_o_go_patterns(plain_text) {
        return Some("〈sonkeigo〉".into());
    }
    None
}

fn kenjougo_mousu_blocked(plain_text: &str, at: usize) -> bool {
    let rest = &plain_text[at..];
    rest.starts_with("申し込む")
        || rest.starts_with("申し込み")
        || rest.starts_with("もうしこむ")
        || rest.starts_with("もうしこみ")
        || rest.starts_with("申し訳")
        || rest.starts_with("もうしわけ")
        || rest.starts_with("申込")
}

fn kenjougo_left_particle_ok(before: &str) -> bool {
    before.is_empty()
        || before.ends_with('。')
        || before.ends_with('！')
        || before.ends_with('？')
        || before.ends_with('」')
        || before.ends_with('』')
        || before.ends_with('、')
        || before.ends_with('を')
        || before.ends_with('が')
        || before.ends_with('に')
        || before.ends_with('へ')
        || before.ends_with('と')
        || before.ends_with('で')
        || before.ends_with('は')
        || before.ends_with('も')
        || before.ends_with('の')
        || before.ends_with("から")
        || before.ends_with("まで")
        || before.ends_with("より")
}

fn kenjougo_mousu_kana_ok(plain_text: &str, at: usize, form: &str) -> bool {
    // もうしあげ… always ok.
    if form.starts_with("もうしあげ") {
        return true;
    }
    // もうし…ております / もうしております extras ok anywhere.
    if form.starts_with("もうしております") || form.starts_with("もうしておる") {
        return true;
    }
    // Bare kana もうす family only after と (〜ともうします).
    if form.starts_with("もうし") || form.starts_with("もうす") || form.starts_with("もうさ")
    {
        return plain_text[..at].ends_with('と');
    }
    true
}

fn kenjougo_mairu_kana_ok(plain_text: &str, at: usize, form: &str) -> bool {
    if !(form.starts_with("まい") || form.starts_with("まいる") || form.starts_with("参")) {
        return true;
    }
    let before = &plain_text[..at];
    // 〜にまいって / 〜に参って ("worn out by…"), not humble go.
    // Keep 会社にまいります / まいります (masu family) tagged.
    let te_worn_out = form == "まいって"
        || form == "参って"
        || form.starts_with("まいって")
        || form.starts_with("参って");
    if te_worn_out && before.ends_with('に') {
        return false;
    }
    // Kanji 参る family otherwise fine.
    if form.starts_with("参") {
        return true;
    }
    // うまいって / まいった / まいる need a left boundary; まいります after an
    // adverb or time word (すぐまいります / これからまいります) must stay tagged
    // (Ardin 4919023982). Only gate the short dangerous surfaces.
    if form.starts_with("まいりま") || form.starts_with("まいりまし") {
        return true;
    }
    if matches!(form, "まいって" | "まいった" | "まいる" | "まいっ") || form == "まい"
    {
        return kenjougo_left_particle_ok(before);
    }
    // Other まいり… (まいります already handled): allow without particle edge.
    if form.starts_with("まいり") {
        return true;
    }
    kenjougo_left_particle_ok(before)
}

fn kenjougo_oru_blocked(plain_text: &str, at: usize, form: &str) -> bool {
    if form.starts_with('折') || form.starts_with('織') {
        return true;
    }
    // Explicit progressive humble forms.
    if form.starts_with("ており") || form.starts_with("ておる") {
        return false;
    }
    let is_kana_oru = form == "おる"
        || form.starts_with("おり")
        || form.starts_with("おら")
        || form.starts_with("おって")
        || form.starts_with("おった");
    if !is_kana_oru {
        return false;
    }
    let before = &plain_text[..at];
    if before.ends_with('を') || before.ends_with('が') {
        return true;
    }
    // におう / はおる false hits: kana おって・おった after に/は are lexical verbs,
    // not humble おる. Keep 父はおりません / 東京に住んでおります.
    let te_ta_oru = form.starts_with("おって") || form.starts_with("おった");
    if te_ta_oru && (before.ends_with('に') || before.ends_with('は')) {
        return true;
    }
    // Allow after verb て, verb で-form (んで/いで), に, は, も — not particle で
    // after a place noun (次の駅でおります) (Ardin 4919023982).
    if before.ends_with('て')
        || before.ends_with("んで")
        || before.ends_with("いで")
        || before.ends_with('に')
        || before.ends_with('は')
        || before.ends_with('も')
    {
        return false;
    }
    true
}

fn match_kenjougo_o_go_suru(plain_text: &str) -> bool {
    for (i, _) in plain_text.char_indices() {
        let rest = &plain_text[i..];
        if rest.starts_with('お') {
            let after_o = &rest['お'.len_utf8()..];
            let before_o = &plain_text[..i];
            let mut stems: Vec<&str> = O_VERB_STEMS.to_vec();
            stems.sort_by_key(|b| std::cmp::Reverse(b.chars().count()));
            for stem in &stems {
                if !after_o.starts_with(stem) {
                    continue;
                }
                if sonkeigo_o_naru_reject(before_o, stem) {
                    continue;
                }
                if matches!(
                    *stem,
                    "菓子"
                        | "かし"
                        | "茶"
                        | "ちゃ"
                        | "なか"
                        | "腹"
                        | "はら"
                        | "礼"
                        | "れい"
                        | "越し"
                        | "こし"
                ) {
                    continue;
                }
                let after_stem = &after_o[stem.len()..];
                for tail in O_GO_SURU_TAILS {
                    if after_stem.starts_with(tail)
                        && keigo_form_at_edge(
                            plain_text,
                            i,
                            &format!("お{stem}{tail}"),
                            o_go_form_edge(tail),
                        )
                    {
                        return true;
                    }
                }
            }
            for (byte_idx, _) in after_o.char_indices() {
                if byte_idx == 0 {
                    continue;
                }
                let stem = &after_o[..byte_idx];
                if !looks_like_masu_stem_token(stem) || sonkeigo_o_naru_reject(before_o, stem) {
                    continue;
                }
                if matches!(
                    stem,
                    "菓子" | "かし" | "茶" | "ちゃ" | "なか" | "腹" | "はら" | "礼" | "れい"
                ) {
                    continue;
                }
                // Lexical お出かけ / お泊まり are not humble お〜する; keep
                // お出かけになります / お泊まりになります as sonkeigo (Ardin 4919839037).
                // お越しします is a lesson ✗ (not humble お〜する); keep
                // お越しください / お越しになります as sonkeigo.
                if matches!(
                    stem,
                    "出かけ" | "でかけ" | "泊まり" | "とまり" | "越し" | "こし"
                ) {
                    continue;
                }
                let after_stem = &after_o[byte_idx..];
                for tail in O_GO_SURU_TAILS {
                    if after_stem.starts_with(tail)
                        && keigo_form_at_edge(
                            plain_text,
                            i,
                            &format!("お{stem}{tail}"),
                            o_go_form_edge(tail),
                        )
                    {
                        return true;
                    }
                }
            }
        }
        if rest.starts_with('ご') {
            let after_go = &rest['ご'.len_utf8()..];
            let mut nouns: Vec<&str> = GO_SINO_NOUNS.to_vec();
            nouns.sort_by_key(|b| std::cmp::Reverse(b.chars().count()));
            for noun in nouns {
                if !after_go.starts_with(noun) {
                    continue;
                }
                let after_n = &after_go[noun.len()..];
                for tail in O_GO_SURU_TAILS {
                    if after_n.starts_with(tail)
                        && keigo_form_at_edge(
                            plain_text,
                            i,
                            &format!("ご{noun}{tail}"),
                            o_go_form_edge(tail),
                        )
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// 謙譲語 (`〈kenjougo〉`): special verbs, お/ご〜する・いたす.
fn match_kenjougo(_tokens: &[AnalyzedToken], plain_text: &str) -> Option<String> {
    for (i, _) in plain_text.char_indices() {
        for (form, edge) in kenjougo_special_forms() {
            if !keigo_form_at_edge(plain_text, i, form, *edge) {
                continue;
            }
            // まいった / 参った ("I give up") — not humble 参る.
            if form == "まいった" || form == "参った" {
                continue;
            }
            if (form.starts_with("申") || form.starts_with("もうし") || form.starts_with("もうす"))
                && kenjougo_mousu_blocked(plain_text, i)
            {
                continue;
            }
            if !kenjougo_mousu_kana_ok(plain_text, i, form) {
                continue;
            }
            if !kenjougo_mairu_kana_ok(plain_text, i, form) {
                continue;
            }
            if kenjougo_oru_blocked(plain_text, i, form) {
                continue;
            }
            // ご存じない is honorific ご存じ, not humble 存じ (Ardin 4919486781).
            if (form.starts_with("存じ") || form.starts_with("ぞんじ"))
                && plain_text[..i].ends_with('ご')
            {
                continue;
            }
            return Some("〈kenjougo〉".into());
        }
    }
    if match_kenjougo_o_go_suru(plain_text) {
        return Some("〈kenjougo〉".into());
    }
    None
}

/// Potential verbs: godan e-row (話せる / 読めない), ichidan / 来る られる, and
/// noun-suru + できる (運転できる). Not lexical -れる ichidan, 見える, いけない,
/// ことができる, bare Nができる, or passives with a に-agent.
fn match_potential(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.pos != "verb" {
            continue;
        }
        if matches!(tok.lemma.as_str(), "できる" | "出来る") {
            // Adjacent suru-noun only: 運転できる / 勉強できる. A particle in between (ご飯が
            // できる, ことができる) is existence / koto-ga-dekiru, and a plain noun (昨日できた,
            // 友達できた) is "come into being", not suru-noun potential.
            if idx > 0 {
                let prev = &tokens[idx - 1];
                let plain_noun = lexicon_has_kind(&prev.surface, WordKind::Noun)
                    && !lexicon_has_kind(&prev.surface, WordKind::SuruNoun);
                if prev.pos == "noun" && prev.surface != "こと" && !plain_noun {
                    return Some(format!("{}{}", prev.surface, tok.surface));
                }
            }
            continue;
        }
        let Some(label) = tok
            .glosses
            .iter()
            .find_map(|g| g.strip_prefix("(potential"))
        else {
            continue;
        };
        // てはいけない / なければいけない
        if tok.surface.starts_with("いけ") && matches!(tok.lemma.as_str(), "いく" | "行く") {
            continue;
        }
        let ambiguous_with_passive = label.starts_with("/passive");
        if !ambiguous_with_passive
            && godan_potential_dict_form(&tok.lemma).is_some_and(|dict| {
                LEXICAL_RERU_ICHIDAN.contains(&dict.as_str())
                    || lexicon_has_kind(&dict, WordKind::Ichidan)
            })
        {
            continue;
        }
        if ambiguous_with_passive {
            let clause_start = tokens[..idx]
                .iter()
                .rposition(|t| t.pos == "punctuation")
                .map_or(0, |p| p + 1);
            let has_agent_ni = (clause_start + 1..idx)
                .any(|j| tokens[j].surface == "に" && is_agent_noun(&tokens[j - 1]));
            if has_agent_ni {
                continue;
            }
        }
        return Some(tok.surface.clone());
    }
    match_shattered_godan_u_potential(tokens)
}

/// Godan -う stems the analyzer often splits as noun+kana (会|え|て for 会える).
const SHATTERED_GODAN_U_POTENTIAL_STEMS: &[&str] = &["会"];

/// 会|え|て / 会|え|る / 会|え|ます — analyzer splits 会う's potential as noun+kana.
fn match_shattered_godan_u_potential(tokens: &[AnalyzedToken]) -> Option<String> {
    for i in 0..tokens.len().saturating_sub(2) {
        if !SHATTERED_GODAN_U_POTENTIAL_STEMS.contains(&tokens[i].surface.as_str()) {
            continue;
        }
        if tokens[i + 1].surface != "え" {
            continue;
        }
        let mut rest = String::new();
        for t in &tokens[i + 2..] {
            if t.pos == "punctuation" || t.pos == "i-adj" || t.pos == "particle" {
                break;
            }
            let all_hira = !t.surface.is_empty()
                && t.surface
                    .chars()
                    .all(|c| ('\u{3041}'..='\u{3096}').contains(&c));
            if !all_hira || !matches!(t.pos.as_str(), "other" | "auxiliary" | "verb") {
                break;
            }
            rest.push_str(&t.surface);
            if rest.chars().count() >= 6 {
                break;
            }
        }
        if rest.is_empty() {
            continue;
        }
        let ok = rest.starts_with('る')
            || rest.starts_with('て')
            || rest.starts_with('た')
            || rest.starts_with("ます")
            || rest.starts_with("ません")
            || rest.starts_with("ない")
            || rest.starts_with("なかっ")
            || rest.starts_with("れば")
            || rest.starts_with("よう")
            || rest.starts_with('ろ');
        if !ok {
            continue;
        }
        let ending: String = if rest.starts_with("ません") {
            "ません".to_string()
        } else if rest.starts_with("ます") {
            "ます".to_string()
        } else if rest.starts_with("なかっ") {
            "なかった".to_string()
        } else if rest.starts_with("ない") {
            "ない".to_string()
        } else if rest.starts_with("れば") {
            "れば".to_string()
        } else {
            rest.chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_default()
        };
        return Some(format!("{}え{ending}", tokens[i].surface));
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 11 part 2 limits: だけ / しか / 回 / とか
// ---------------------------------------------------------------------------

/// だけ "only" — not だけど / だけれど(も) (copula だ + けど), and not bare たけ/竹.
fn lex_entry_matches_reading_class(
    lemma_or_reading: &str,
    cls: TargetClass,
) -> Option<&'static LexEntry> {
    EMBEDDED_LEXICON
        .iter()
        .find(|e| e.reading == lemma_or_reading && cls.matches(e.kind))
}

fn is_verb_or_adj_kind(kind: WordKind) -> bool {
    matches!(
        kind,
        WordKind::Godan
            | WordKind::Ichidan
            | WordKind::SuruVerb
            | WordKind::KuruVerb
            | WordKind::IAdj
            | WordKind::NaAdj
    )
}

/// Verb / i-/na-adj lexicon hit by kana reading (帰る is kanji surface, reading かえる).
fn lex_verb_adj_by_kana_reading(slice: &str) -> Option<&'static LexEntry> {
    if !slice.chars().all(is_hiragana) || slice.chars().count() < 2 {
        return None;
    }
    EMBEDDED_LEXICON
        .iter()
        .find(|e| e.reading == slice && is_verb_or_adj_kind(e.kind))
}

fn ka_candidate_ends_at_boundary(
    plain: &str,
    char_offsets: &[usize],
    end_pos: usize,
    total_chars: usize,
) -> bool {
    if end_pos >= total_chars {
        return true;
    }
    let next = plain[char_offsets[end_pos]..].chars().next().unwrap();
    if is_jp_punctuation(next) || is_kanji(next) || is_katakana(next) {
        return true;
    }
    // Single-kana particle after the candidate is a boundary; mid-hiragana run is not.
    if is_hiragana(next) {
        const PARTICLES: &[char] = &[
            'が', 'を', 'に', 'で', 'は', 'も', 'の', 'と', 'や', 'へ', 'か',
        ];
        return PARTICLES.contains(&next);
    }
    // ASCII / digits / other scripts count as boundaries.
    !is_hiragana(next)
}

/// Longest lexicon / deconjugation match starting at `start_pos` (any word kind).
fn longest_match_end_from(
    plain: &str,
    char_offsets: &[usize],
    start_pos: usize,
    total_chars: usize,
    lex: &LexiconIndex,
) -> Option<usize> {
    if start_pos >= total_chars {
        return None;
    }
    let start_byte = char_offsets[start_pos];
    let max_len = (total_chars - start_pos).min(16);
    for len in (1..=max_len).rev() {
        let end_byte = char_offsets[start_pos + len];
        let slice = &plain[start_byte..end_byte];
        if slice.chars().any(is_jp_punctuation) {
            continue;
        }
        if lex.by_surface.contains_key(slice) {
            return Some(start_pos + len);
        }
        let next_text = &plain[end_byte..];
        if deconjugate_for_segmenter(slice, next_text, lex).is_some() {
            return Some(start_pos + len);
        }
    }
    None
}

/// When longest-match would take とか, look for a longer *verb/adj* starting at か
/// (かわいい, かえる / かえります, …). Nouns like かみ/かさ/かお must not win.
fn find_longer_word_from_ka(
    plain: &str,
    char_offsets: &[usize],
    to_pos: usize,
    total_chars: usize,
    lex: &LexiconIndex,
    wk: &WkSubjectLookup,
) -> Option<(usize, AnalyzedToken)> {
    let ka_pos = to_pos + 1;
    if ka_pos >= total_chars {
        return None;
    }
    let after_toka = to_pos + 2;
    let rival_end = longest_match_end_from(plain, char_offsets, after_toka, total_chars, lex);
    let ka_start_byte = char_offsets[ka_pos];
    let max_len = (total_chars - ka_pos).min(16);
    for len in (2..=max_len).rev() {
        let end_pos = ka_pos + len;
        let end_byte = char_offsets[end_pos];
        let slice = &plain[ka_start_byte..end_byte];
        if slice.chars().any(is_jp_punctuation) {
            continue;
        }
        if !ka_candidate_ends_at_boundary(plain, char_offsets, end_pos, total_chars) {
            continue;
        }
        // Coverage: a word starting right after とか that reaches at least as far
        // means とか is the better split (テレビとかみる → keep とか, not 紙).
        if rival_end.is_some_and(|r| r >= end_pos) {
            continue;
        }
        let next_text = &plain[end_byte..];

        if let Some(entries) = lex.by_surface.get(slice) {
            let entry = entries
                .iter()
                .copied()
                .find(|e| is_verb_or_adj_kind(e.kind));
            if let Some(entry) = entry {
                let lemma = entry.lemma.unwrap_or(entry.surface);
                let token = build_lex_token(slice, lemma, entry.reading, entry, None, wk);
                return Some((end_pos, token));
            }
        }
        if let Some(entry) = lex_verb_adj_by_kana_reading(slice) {
            let lemma = entry.lemma.unwrap_or(entry.surface);
            let token = build_lex_token(slice, lemma, entry.reading, entry, None, wk);
            return Some((end_pos, token));
        }
        // Deconjugate, matching lemma by surface or by reading (かえります → かえる → 帰る).
        let step1 = generate_single_step_candidates(slice);
        for (lemma, label, cls) in &step1 {
            let entry = find_lex_entry_with_class(lemma, *cls, lex)
                .or_else(|| lex_entry_matches_reading_class(lemma, *cls));
            if let Some(entry) = entry.filter(|e| is_verb_or_adj_kind(e.kind)) {
                let derived_reading = derive_inflected_reading(slice, entry.surface, entry.reading);
                let lemma_s = entry.lemma.unwrap_or(entry.surface);
                let token =
                    build_lex_token(slice, lemma_s, &derived_reading, entry, Some(*label), wk);
                return Some((end_pos, token));
            }
        }
        if let Some(dm) = deconjugate_for_segmenter(slice, next_text, lex)
            && is_verb_or_adj_kind(dm.entry.kind)
        {
            let lemma = dm.entry.lemma.unwrap_or(dm.entry.surface);
            let token = build_lex_token(
                slice,
                lemma,
                &dm.derived_reading,
                dm.entry,
                Some(dm.label),
                wk,
            );
            return Some((end_pos, token));
        }
    }
    None
}

fn match_dake_limit(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "だけ" {
            continue;
        }
        // 学生だけど / 一つだけど → だけ + ど
        if tokens.get(idx + 1).is_some_and(|n| n.surface == "ど") {
            continue;
        }
        // 静かだけれど / だけれども → だけ + れ + ど (+ も)
        if tokens.get(idx + 1).is_some_and(|n| n.surface == "れ")
            && tokens.get(idx + 2).is_some_and(|n| n.surface == "ど")
        {
            continue;
        }
        // ていただけませんか / いただけますか — だけ is inside いただける, not limit だけ.
        if is_itadake_dake_false_friend(tokens, idx) {
            continue;
        }
        return Some("だけ".to_string());
    }
    None
}

/// いただけ / いただき / いただい around a だけ token (ていただけませんか).
/// Progressive ていた + limit だけ (`寝ていただけです`) must still tag だけ.
fn is_itadake_dake_false_friend(tokens: &[AnalyzedToken], dake_idx: usize) -> bool {
    let joined = joined_surface_before(tokens, dake_idx + 1, 8);
    if !(joined.contains("いただ") || joined.contains("頂")) {
        return false;
    }
    dake_continues_as_itadakeru_verb(tokens, dake_idx)
}

/// True when `だけ` continues as いただける inflection (ます/ません/る/ない/た),
/// not limit だけです / だけだ / だけ。
fn dake_continues_as_itadakeru_verb(tokens: &[AnalyzedToken], dake_idx: usize) -> bool {
    let Some(next) = tokens.get(dake_idx + 1) else {
        return false; // end of text → limit だけ
    };
    let s = next.surface.as_str();
    if next.pos == "punctuation"
        || matches!(
            s,
            "です" | "だ" | "。" | "、" | "！" | "？" | "." | "!" | "?"
        )
    {
        return false;
    }
    // いただけます / いただけません / いただける / いただけない / いただけた
    s.starts_with('ま') || s == "る" || s == "ない" || s.starts_with("ない") || s == "た"
}

fn token_looks_negative_predicate(tok: &AnalyzedToken) -> bool {
    let s = tok.surface.as_str();
    // Affirmative い-adjectives like 少ない / 危ない end in ない but are not negatives.
    // Bare ない and conjugated forms (危なくない: surface ≠ lemma) still count.
    if tok.pos == "i-adj" && tok.surface == tok.lemma && s != "ない" {
        return false;
    }
    s.ends_with("ませんでした")
        || s.ends_with("ません")
        || s.ends_with("なかった")
        || (s.ends_with("ない") && s != "なさい" && !s.ends_with("なさい"))
        || matches!(tok.pos.as_str(), "verb" | "i-adj" | "auxiliary")
            && tok.glosses.iter().any(|g| {
                let gl = g.to_ascii_lowercase();
                gl.contains("negative") || gl.contains("(neg)")
            })
}

fn clause_has_negative_after(tokens: &[AnalyzedToken], start: usize) -> bool {
    for tok in tokens.iter().skip(start) {
        if tok.pos == "punctuation" || matches!(tok.surface.as_str(), "。" | "、" | "！" | "？")
        {
            break;
        }
        if token_looks_negative_predicate(tok) {
            return true;
        }
    }
    false
}

fn shika_host_ok(prev: &AnalyzedToken) -> bool {
    // `other` allowed: unlisted kana nouns (りんご/すし) host しか. たしか(に) is
    // in the lexicon, so the old lone-fragment reject is no longer needed.
    matches!(
        prev.pos.as_str(),
        "noun" | "number" | "pronoun" | "adverb" | "particle" | "other"
    )
}

/// しか "nothing but" — only with a following negative predicate in the clause.
/// Rejects sentence-initial しか, たしか(に) splits, しかし/しかも, しかた/しかる/しかく,
/// noun 鹿が…, and affirmative ない-adjectives (少ない / 危ない).
fn match_shika_limit(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "しか" {
            continue;
        }
        if idx == 0 {
            continue;
        }
        if !shika_host_ok(&tokens[idx - 1]) {
            continue;
        }
        let next = tokens.get(idx + 1);
        // しかたがない / しかる / しかく
        if next.is_some_and(|n| matches!(n.surface.as_str(), "た" | "る" | "く")) {
            continue;
        }
        // 鹿がいます — noun しか + が
        if next.is_some_and(|n| n.surface == "が") {
            continue;
        }
        if clause_has_negative_after(tokens, idx + 1) {
            return Some("しか".to_string());
        }
    }
    None
}

fn is_kai_number_host(tok: &AnalyzedToken) -> bool {
    tok.pos == "number"
        || matches!(
            tok.surface.as_str(),
            "何" | "なん"
                | "幾"
                | "一"
                | "二"
                | "三"
                | "四"
                | "五"
                | "六"
                | "七"
                | "八"
                | "九"
                | "十"
        )
}

fn is_mawaru_kana_run(run: &str) -> bool {
    matches!(
        run,
        "る" | "ります"
            | "りました"
            | "りません"
            | "った"
            | "って"
            | "らない"
            | "らなかった"
            | "れば"
            | "ろう"
            | "り"
    )
}

/// True when 回 is the start of verb 回る / noun-ish 一回り, not frequency-count 回.
fn kai_followed_by_mawaru(tokens: &[AnalyzedToken], kai_idx: usize) -> bool {
    if tokens
        .get(kai_idx + 1)
        .is_some_and(|n| n.pos == "verb" && n.lemma == "回る")
    {
        return true;
    }
    let mut run = String::new();
    let mut i = kai_idx + 1;
    while let Some(t) = tokens.get(i) {
        let all_hira = !t.surface.is_empty() && t.surface.chars().all(is_hiragana);
        let is_hira_other = t.pos == "other" && all_hira;
        let is_embed_particle = t.pos == "particle"
            && t.surface.chars().count() == 1
            && !matches!(t.surface.as_str(), "を" | "が" | "に" | "で" | "は" | "も");
        if is_hira_other || is_embed_particle {
            run.push_str(&t.surface);
            i += 1;
            continue;
        }
        break;
    }
    if run.is_empty() {
        return false;
    }
    if is_mawaru_kana_run(&run) {
        return true;
    }
    // Analyzer may split りました as り+ま+した(する); try appending the next verb/aux tail.
    if let Some(n) = tokens.get(i)
        && matches!(n.pos.as_str(), "verb" | "auxiliary")
    {
        let candidate = format!("{run}{}", n.surface);
        if is_mawaru_kana_run(&candidate) {
            return true;
        }
    }
    false
}

/// Frequency counter 回 after a number/何.
///
/// Decision: do **not** tag 今回 / 次回. Those mean "this/next occasion", not a
/// counted frequency with 回 as the counter. We require a numeric/何 host before 回,
/// which also keeps 今回/次回 out even if they ever segment as 今+回 / 次+回.
///
/// The analyzer sometimes fuses 回 with the next kanji (三 + 回泳 + ぎます for
/// 三回泳ぎます); treat a token that *starts with* 回 the same as bare 回 when
/// the previous token is a number/何 host.
fn match_counter_kai(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        // Ordinal 回目 ("the Nth time") is not frequency-count 回.
        if tok.surface.contains("回目")
            || (tok.surface == "回"
                && tokens
                    .get(idx + 1)
                    .is_some_and(|n| n.surface.starts_with('目')))
            || (tok.surface.ends_with('回')
                && tokens
                    .get(idx + 1)
                    .is_some_and(|n| n.surface.starts_with('目')))
        {
            continue;
        }
        let starts_with_kai = tok.surface == "回" || tok.surface.starts_with('回');
        if !starts_with_kai {
            // Fused counter word: 三回 / 何回 as a single surface (not 三回目).
            // Allowed at idx == 0 so a future fused sentence-initial 三回 still tags.
            if tok.surface.ends_with('回') {
                let mut chars = tok.surface.chars();
                let Some('回') = chars.next_back() else {
                    continue;
                };
                let host: String = chars.collect();
                if !host.is_empty()
                    && (matches!(
                        host.as_str(),
                        "何" | "なん"
                            | "一"
                            | "二"
                            | "三"
                            | "四"
                            | "五"
                            | "六"
                            | "七"
                            | "八"
                            | "九"
                            | "十"
                    ) || host.chars().all(|c| c.is_ascii_digit()))
                {
                    return Some("回".to_string());
                }
            }
            continue;
        }
        if idx == 0 {
            continue;
        }
        let prev = &tokens[idx - 1];
        // 今回 / 次回 (if ever split) — occasion words, not frequency counts.
        if matches!(prev.surface.as_str(), "今" | "次") {
            continue;
        }
        if !is_kai_number_host(prev) {
            continue;
        }
        // 一回回りました → 一 + 回回 + りました: first 回 is the counter, second starts 回る.
        if tok.surface.starts_with("回回") {
            return Some("回".to_string());
        }
        // Verb 回る / 一回り — not frequency-count 回.
        if tok.surface.starts_with("回る") || tok.lemma == "回る" {
            continue;
        }
        if kai_followed_by_mawaru(tokens, idx) {
            continue;
        }
        return Some("回".to_string());
    }
    None
}

fn match_ichi_kai_mo(tokens: &[AnalyzedToken]) -> Option<String> {
    for i in 0..tokens.len().saturating_sub(2) {
        if tokens[i].surface == "一"
            && tokens[i + 1].surface == "回"
            && tokens[i + 2].surface == "も"
        {
            return Some("一回も".to_string());
        }
    }
    // Fused 一回 + も
    for i in 0..tokens.len().saturating_sub(1) {
        if tokens[i].surface == "一回" && tokens[i + 1].surface == "も" {
            return Some("一回も".to_string());
        }
    }
    None
}

fn match_nan_kai_mo(tokens: &[AnalyzedToken]) -> Option<String> {
    for i in 0..tokens.len().saturating_sub(2) {
        if matches!(tokens[i].surface.as_str(), "何" | "なん")
            && tokens[i + 1].surface == "回"
            && tokens[i + 2].surface == "も"
        {
            return Some("何回も".to_string());
        }
    }
    for i in 0..tokens.len().saturating_sub(1) {
        if matches!(tokens[i].surface.as_str(), "何回" | "なんかい")
            && tokens[i + 1].surface == "も"
        {
            return Some("何回も".to_string());
        }
    }
    None
}

fn is_jikan_number_prefix(host: &str) -> bool {
    !host.is_empty()
        && (host.chars().all(|c| c.is_ascii_digit())
            || matches!(
                host,
                "一" | "二" | "三" | "四" | "五" | "六" | "七" | "八" | "九" | "十" | "何" | "なん"
            ))
}

/// Emphatic number + 時間 + も (三時間も待ちました). Not bare 時間も / 時間もない.
fn match_jikan_mo(tokens: &[AnalyzedToken]) -> Option<String> {
    for i in 0..tokens.len().saturating_sub(2) {
        if is_kai_number_host(&tokens[i])
            && tokens[i + 1].surface == "時間"
            && tokens[i + 2].surface == "も"
        {
            return Some("時間も".to_string());
        }
    }
    // Fused 三時間 + も (not bare 時間も).
    for i in 0..tokens.len().saturating_sub(1) {
        let surf = tokens[i].surface.as_str();
        if let Some(host) = surf.strip_suffix("時間")
            && !host.is_empty()
            && is_jikan_number_prefix(host)
            && tokens[i + 1].surface == "も"
        {
            return Some("時間も".to_string());
        }
    }
    None
}

/// 一人も + negative predicate later in the clause (一人も来ませんでした).
fn match_hitori_mo(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        let mo_idx =
            if tok.surface == "一人" && tokens.get(idx + 1).is_some_and(|n| n.surface == "も") {
                Some(idx + 1)
            } else if tok.surface == "一"
                && tokens.get(idx + 1).is_some_and(|n| n.surface == "人")
                && tokens.get(idx + 2).is_some_and(|n| n.surface == "も")
            {
                Some(idx + 2)
            } else {
                None
            };
        if let Some(mo) = mo_idx
            && clause_has_negative_after(tokens, mo + 1)
        {
            return Some("一人も".to_string());
        }
    }
    None
}

/// POS values allowed as the host before listing とか (shared by both matcher branches).
const TOKA_HOSTS: &[&str] = &[
    "noun", "verb", "number", "pronoun", "na-adj", "i-adj", "other",
];

fn toka_prev_is_nanto(tokens: &[AnalyzedToken], toka_idx: usize) -> bool {
    if toka_idx == 0 {
        return false;
    }
    let prev = &tokens[toka_idx - 1];
    if matches!(prev.surface.as_str(), "なん" | "何") {
        return true;
    }
    toka_idx >= 2 && tokens[toka_idx - 2].surface == "な" && tokens[toka_idx - 1].surface == "ん"
}

fn toka_prev_is_host(tokens: &[AnalyzedToken], toka_idx: usize) -> bool {
    toka_idx > 0 && TOKA_HOSTS.contains(&tokens[toka_idx - 1].pos.as_str())
}

fn toka_after_is_boundary(tok: &AnalyzedToken) -> bool {
    tok.pos == "punctuation"
        || matches!(tok.surface.as_str(), "。" | "、" | "！" | "？" | "」")
        || matches!(
            tok.surface.as_str(),
            "に" | "を" | "が" | "で" | "は" | "も" | "の"
        )
}

/// After とか: end of text, punctuation, listing particle, content word, or unlisted kana.
/// Only rejects specific false friends とかす / とかい / とかげ (す/い/げ + boundary).
fn toka_after_ok(tokens: &[AnalyzedToken], after_idx: usize) -> bool {
    let Some(next) = tokens.get(after_idx) else {
        return true;
    };
    // とかす / とかい / とかげ — and mid-sentence 山とかいに / 本とかすを
    if matches!(next.surface.as_str(), "す" | "い" | "げ") {
        let after = tokens.get(after_idx + 1);
        if after.is_none_or(toka_after_is_boundary) {
            return false;
        }
    }
    if next.pos == "punctuation"
        || matches!(next.surface.as_str(), "。" | "、" | "！" | "？" | "」")
    {
        return true;
    }
    // Particles (listing が/を/…, and false ね from unlisted ねこ) are fine after とか.
    if next.pos == "particle"
        || matches!(
            next.surface.as_str(),
            "が" | "を" | "に" | "で" | "は" | "も" | "の" | "と" | "や"
        )
    {
        return true;
    }
    matches!(
        next.pos.as_str(),
        "noun" | "verb" | "i-adj" | "na-adj" | "number" | "pronoun" | "adverb" | "other"
    )
}

/// Casual listing とか — not なんとか, とかす, とかい, とかげ, or か stolen from かえる/かわいい.
fn match_toka_listing(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface == "とか" {
            if toka_prev_is_nanto(tokens, idx) || !toka_prev_is_host(tokens, idx) {
                continue;
            }
            if toka_after_ok(tokens, idx + 1) {
                return Some("とか".to_string());
            }
            continue;
        }
        // Split と + か (in case lexicon order changes).
        if tok.surface == "と" && tokens.get(idx + 1).is_some_and(|n| n.surface == "か") {
            if toka_prev_is_nanto(tokens, idx) || !toka_prev_is_host(tokens, idx) {
                continue;
            }
            if toka_after_ok(tokens, idx + 2) {
                return Some("とか".to_string());
            }
        }
    }
    None
}

/// 〜ようになる with a verb host (読めるようになる). Noun simile のようになる is excluded.
fn match_you_ni_naru(tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || tokens[idx - 1].pos != "verb" {
            continue;
        }
        let follow = if tok.surface == "ように" {
            idx + 1
        } else if tok.surface == "よう" && tokens.get(idx + 1).is_some_and(|t| t.surface == "に")
        {
            idx + 2
        } else {
            continue;
        };
        if let Some(naru) = tokens.get(follow)
            && naru.pos == "verb"
            && naru.lemma == "なる"
        {
            return Some(format!("ように{}", naru.surface));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 12 giving / receiving / favors: あげる・くれる・もらう / てあげる・てもらう / てくれる
// ---------------------------------------------------------------------------

/// Kana giving/receiving lemma only — kanji 上げる ("raise") and compounds stay out.
fn giving_family_lemma(cleaned: &str) -> Option<&'static str> {
    if cleaned.contains("もら") {
        Some("もらう")
    } else if cleaned.contains("くれ") {
        Some("くれる")
    } else if cleaned.contains("あげ") {
        Some("あげる")
    } else {
        None
    }
}

/// Plain giving patterns (seed list plus extra conjugations like あげて/くれて) that are
/// not V-て favor patterns.
fn is_plain_giving_pattern(cleaned: &str) -> bool {
    if TE_AGERU_MORAU_PATTERNS.contains(&cleaned) || TE_KURERU_PATTERNS.contains(&cleaned) {
        return false;
    }
    if AGERU_KURERU_MORAU_PATTERNS.contains(&cleaned) {
        return true;
    }
    // Catch conjugations absent from the seed list (あげて, くれて, もらって, …)
    // without stealing てあげる / でくれる favor patterns.
    giving_family_lemma(cleaned).is_some()
        && !cleaned.starts_with('て')
        && !cleaned.starts_with('で')
}

/// Real もらう conjugations (もらう/もらい/もらっ/もらわ/もらえ/もらお) — not もらす or まもら….
fn is_morau_conjugation_surface(surface: &str) -> bool {
    let Some(rest) = surface.strip_prefix("もら") else {
        return false;
    };
    rest.starts_with('う')
        || rest.starts_with('い')
        || rest.starts_with('っ')
        || rest.starts_with('わ')
        || rest.starts_with('え')
        || rest.starts_with('お')
}

fn is_kana_giving_verb_token(tok: &AnalyzedToken, family: &str) -> bool {
    if tok.pos != "verb" || tok.lemma != family {
        return false;
    }
    if family == "もらう" {
        return is_morau_conjugation_surface(&tok.surface)
            || is_morau_conjugation_surface(&tok.reading);
    }
    true
}

fn giving_conjugation_matches_pattern(tok: &AnalyzedToken, pattern_verb: &str) -> bool {
    let pat_norm = normalize_grammar_form(pattern_verb);
    if tok.surface == pattern_verb
        || (!tok.reading.is_empty() && tok.reading == pattern_verb)
        || normalize_grammar_form(&tok.surface) == pat_norm
        || (!tok.reading.is_empty() && normalize_grammar_form(&tok.reading) == pat_norm)
    {
        return true;
    }
    // Dictionary-form pattern matches any conjugation (てもらう ↔ てもらえます),
    // mirroring Strategy 2 lemma-tail matching for favor auxiliaries.
    pattern_verb == tok.lemma.as_str() || pat_norm == tok.lemma
}

fn is_kanji_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

fn token_has_kanji(tok: &AnalyzedToken) -> bool {
    tok.surface.chars().any(is_kanji_char)
}

/// Onbin mora fragment left when the lexicon misses the verb (呼|ん, 頼|ん).
/// Exact ん/っ/い only — not い-adjectives.
fn is_te_form_stem_fragment(tok: &AnalyzedToken) -> bool {
    if tok.pos == "i-adj" || is_i_adjective_dict_form(&tok.surface) {
        return false;
    }
    matches!(tok.surface.as_str(), "ん" | "っ" | "い")
}

fn is_hiragana_token(tok: &AnalyzedToken) -> bool {
    !tok.surface.is_empty()
        && tok
            .surface
            .chars()
            .all(|c| ('\u{3041}'..='\u{3096}').contains(&c))
}

fn is_all_hiragana(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| ('\u{3041}'..='\u{3096}').contains(&c))
}

/// Known kana verb onbin stems (呼んで / 喜んで / …) when the analyzer splits
/// them without a kanji head. Joins up to 4 tokens before the ん/っ/い fragment.
fn is_known_kana_onbin_stem(tokens: &[AnalyzedToken], frag_idx: usize) -> bool {
    if frag_idx == 0 {
        return false;
    }
    let frag = tokens[frag_idx].surface.as_str();
    if !matches!(frag, "ん" | "っ" | "い") {
        return false;
    }
    for n in 1..=4.min(frag_idx) {
        let mut s = String::new();
        for t in &tokens[frag_idx - n..frag_idx] {
            s.push_str(&t.surface);
        }
        s.push_str(frag);
        if matches!(
            s.as_str(),
            "よん"
                | "のん"
                | "あそん"
                | "たのん"
                | "はこん"
                | "しん"
                | "よろこん"
                | "ころん"
                | "えらん"
                | "つつん"
                | "およい"
                | "やん" // 止む → やんでほしい
        ) {
            return true;
        }
        // Sokuon: kana run ending in っ (かって / つくって / てつだって).
        if frag == "っ" && s.chars().count() >= 2 && is_all_hiragana(&s) {
            return true;
        }
    }
    false
}

fn is_topic_tte_head(tok: &AnalyzedToken) -> bool {
    tok.pos == "pronoun" || (tok.pos == "noun" && token_has_kanji(tok)) || tok.surface == "だ"
}

/// Topic/quote って (これって / だって / 彼って / 雨って), not verb sokuon って.
fn is_topic_quote_tte(tokens: &[AnalyzedToken], te_idx: usize) -> bool {
    if te_idx < 2 || tokens[te_idx].surface != "て" || tokens[te_idx - 1].surface != "っ" {
        return false;
    }
    let before_tsu = &tokens[te_idx - 2];
    // Bare だって — but てつだって has kana before だ.
    if before_tsu.surface == "だ" {
        if te_idx >= 3 {
            let before_da = &tokens[te_idx - 3];
            if is_hiragana_token(before_da) || before_da.surface == "て" {
                return false;
            }
        }
        return true;
    }
    is_topic_tte_head(before_tsu)
}

/// Onbin before shattered で/て/でも: require a kanji stem (or known verb /
/// known kana onbin reading) right before the ん/っ/い fragment so kana nouns
/// (にほん / かばん / おいわい) and topic って / だって do not false-positive.
fn is_onbin_before_de(tokens: &[AnalyzedToken], frag_idx: usize) -> bool {
    let tok = &tokens[frag_idx];
    if !is_te_form_stem_fragment(tok) {
        return false;
    }
    if frag_idx == 0 {
        return false;
    }
    // Topic/quote って: never treat as verb onbin.
    if tok.surface == "っ"
        && frag_idx + 1 < tokens.len()
        && is_topic_quote_tte(tokens, frag_idx + 1)
    {
        return false;
    }
    if is_known_kana_onbin_stem(tokens, frag_idx) {
        return true;
    }
    // Verb sokuon っ after a kana/kanji stem when not topic.
    if tok.surface == "っ" {
        let stem = &tokens[frag_idx - 1];
        if is_hiragana_token(stem) || token_has_kanji(stem) || stem.pos == "verb" {
            return true;
        }
    }
    let stem = &tokens[frag_idx - 1];
    // Known verb lemma or a kanji stem fragment (呼|ん, 運|ん, 嗅|い).
    if stem.pos == "verb" || token_has_kanji(stem) {
        // 祝|い okurigana only — other single-kanji + い can be いで onbin (嗅い/研い).
        if tok.surface == "い" && stem.pos == "noun" && stem.surface == "祝" {
            return false;
        }
        return true;
    }
    false
}

fn is_negative_te_de_host(tokens: &[AnalyzedToken], de_idx: usize) -> bool {
    // 言わない|で|くれた / いわない|で|ほしい — particle で after V-ない
    // (POS may be verb or shattered kana "other").
    if de_idx == 0 || !matches!(tokens[de_idx].surface.as_str(), "で") {
        return false;
    }
    let prev = &tokens[de_idx - 1];
    if prev.surface.ends_with("ない") {
        return true;
    }
    // Shatter: いわ|な|い|で or な|い|で
    if prev.surface == "い" && de_idx >= 2 && tokens[de_idx - 2].surface.ends_with('な') {
        return true;
    }
    false
}

fn joined_surface_before(tokens: &[AnalyzedToken], end_idx: usize, max_chars: usize) -> String {
    let mut out = String::new();
    for tok in tokens[..end_idx].iter().rev() {
        let next = format!("{}{}", tok.surface, out);
        if next.chars().count() > max_chars {
            break;
        }
        out = next;
    }
    out
}

fn is_non_verb_te_word(tokens: &[AnalyzedToken], te_idx: usize) -> bool {
    // 初めて / はじめて ("for the first time") before もらう/あげる.
    let joined = joined_surface_before(tokens, te_idx + 1, 6);
    joined.ends_with("初めて") || joined.ends_with("はじめて")
}

fn is_plausible_unknown_verb_te_stem(tokens: &[AnalyzedToken], te_idx: usize) -> bool {
    // Lone て/で after a short stem: 揚|げ|て, おし|え|て, き|て, ね|て, か|っ|て.
    // Reject topic って / だって / 彼って and adverb はじめて / 初めて.
    if te_idx == 0 {
        return false;
    }
    if is_non_verb_te_word(tokens, te_idx) {
        return false;
    }
    if is_topic_quote_tte(tokens, te_idx) {
        return false;
    }
    let prev = &tokens[te_idx - 1];
    // Verb sokuon っ (買って / 待って / 作って / 手伝って) — not topic って.
    if prev.surface == "っ" {
        return is_onbin_before_de(tokens, te_idx - 1);
    }
    // Single-kana verb stems (来て / 寝て / 出て) even if POS is particle.
    if matches!(
        prev.surface.as_str(),
        "き" | "ね" | "で" | "な" | "み" | "し" | "い" | "り" | "ち" | "に" | "び" | "ぎ"
    ) {
        return true;
    }
    if prev.surface == "ない" {
        // 泣いて (ない|て) — not V-ないで (handled separately).
        return tokens[te_idx].surface == "て";
    }
    if prev.pos == "pronoun" || prev.pos == "auxiliary" {
        return false;
    }
    if prev.pos == "particle" {
        return false;
    }
    let s = prev.surface.as_str();
    s.chars().count() <= 2
        && (token_has_kanji(prev)
            || matches!(
                s,
                "げ" | "せ"
                    | "え"
                    | "べ"
                    | "け"
                    | "め"
                    | "ね"
                    | "れ"
                    | "い"
                    | "し"
                    | "み"
                    | "ぎ"
                    | "び"
                    | "り"
                    | "つ"
                    | "く"
                    | "か"
                    | "ま"
                    | "と"
            ))
}

/// Verb (or shattered stem+) ending in て/で that can host a favor auxiliary.
fn is_te_form_favor_host(tokens: &[AnalyzedToken], te_idx: usize, want_te: bool) -> bool {
    let tok = &tokens[te_idx];
    let ends_te = tok.surface.ends_with('て');
    // V-ないで favors are valid (言わないでくれた); do not exclude ないで.
    let ends_de = tok.surface.ends_with('で');
    if want_te && !ends_te {
        return false;
    }
    if !want_te && !ends_de {
        return false;
    }
    if tok.pos == "verb" {
        return true;
    }
    // 言わない|で|くれた — particle で after V-ない.
    if !want_te && is_negative_te_de_host(tokens, te_idx) {
        return true;
    }
    // Shattered te-form: て/で alone after kanji+onbin — 呼ん|で|くれた.
    if matches!(tok.surface.as_str(), "て" | "で")
        && te_idx > 0
        && is_onbin_before_de(tokens, te_idx - 1)
    {
        return true;
    }
    // Unknown verbs sometimes shatter (揚|げ|て); lone て/で after a plausible stem.
    matches!(tok.surface.as_str(), "て" | "で")
        && tok.pos != "particle"
        && tok.pos != "conjunction"
        && is_plausible_unknown_verb_te_stem(tokens, te_idx)
}

fn prev_is_verb_te_form(tokens: &[AnalyzedToken], idx: usize) -> bool {
    if idx == 0 {
        return false;
    }
    let prev = &tokens[idx - 1];
    // Include V-ないで (食べないで) as a real te-host for plain-giving suppression.
    if prev.pos == "verb" && (prev.surface.ends_with('て') || prev.surface.ends_with('で')) {
        return true;
    }
    // 言わない|で|くれる — particle で after V-ない.
    if is_negative_te_de_host(tokens, idx - 1) {
        return true;
    }
    // Shattered て/で after kanji+onbin — suppress plain giving.
    if matches!(prev.surface.as_str(), "て" | "で")
        && idx >= 2
        && is_onbin_before_de(tokens, idx - 2)
    {
        return true;
    }
    // Last fallback: lone て/で after a plausible unknown verb stem
    // (揚|げ|て|あげる) — not これって / だって.
    if matches!(prev.surface.as_str(), "て" | "で")
        && prev.pos != "particle"
        && prev.pos != "conjunction"
        && is_plausible_unknown_verb_te_stem(tokens, idx - 1)
    {
        return true;
    }
    false
}

/// Real もらう conjugation after a shattered `でも|ら|…` (not もらく).
fn shattered_morau_form_after_demo(tokens: &[AnalyzedToken], demo_idx: usize) -> Option<String> {
    let ra = tokens.get(demo_idx + 1)?;
    if ra.surface != "ら" {
        return None;
    }
    // Join surfaces after ら. もらっ/もらい/もらわ/もらえ/もらお — not もらく.
    let mut rest = String::new();
    for t in &tokens[demo_idx + 2..] {
        rest.push_str(&t.surface);
        // Stop once we have a plausible conjugation tail (avoid swallowing the next clause).
        if rest.chars().count() >= 8 {
            break;
        }
    }
    if rest.is_empty() {
        return None;
    }
    let first = rest.chars().next()?;
    // もらく guard: ら + く is not a もらう form.
    if first == 'く' {
        return None;
    }
    if !matches!(first, 'う' | 'い' | 'っ' | 'わ' | 'え' | 'お') {
        return None;
    }
    Some(format!("もら{rest}"))
}

/// Decision: kana あげる after 手を is "raise (your) hand", not give —
/// do NOT tag as ageru-kureru-morau or te-ageru-morau.
fn is_te_o_ageru_raise_hand(tokens: &[AnalyzedToken], idx: usize) -> bool {
    idx >= 2 && tokens[idx - 2].surface == "手" && tokens[idx - 1].surface == "を"
}

/// くれる false friends the analyzer may lemma as くれる (かくれる, 日がくれる dusk).
/// くれぐれも / おくれる / 暮れる usually shatter and never become lemma くれる.
fn is_kureru_false_friend(tokens: &[AnalyzedToken], idx: usize) -> bool {
    // かくれる / 隠れる → often か + くれる
    if idx > 0 && tokens[idx - 1].surface == "か" {
        return true;
    }
    // ひがくれる / 日がくれる (dusk) misread as くれる
    if idx >= 2
        && tokens[idx - 1].surface == "が"
        && matches!(tokens[idx - 2].surface.as_str(), "日" | "ひ")
    {
        return true;
    }
    false
}

/// Plain あげる / くれる / もらう (things) — not after V-て, not raise/fry/dusk false friends.
fn match_ageru_kureru_morau(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let family = giving_family_lemma(cleaned)?;
    for (idx, tok) in tokens.iter().enumerate() {
        if !is_kana_giving_verb_token(tok, family) {
            continue;
        }
        if !giving_conjugation_matches_pattern(tok, cleaned) {
            continue;
        }
        // Precedence: V-てあげる/もらう/くれる belongs to the favor points only.
        if prev_is_verb_te_form(tokens, idx) {
            continue;
        }
        if family == "あげる" && is_te_o_ageru_raise_hand(tokens, idx) {
            continue;
        }
        if family == "くれる" && is_kureru_false_friend(tokens, idx) {
            continue;
        }
        return Some(tok.surface.clone());
    }
    // Analyzer often splits noun+でもらった as でも|ら|っ|た (no もらう verb token).
    // When the host is not a favor te-form, tag plain もらう.
    if family == "もらう" {
        let pat_norm = normalize_grammar_form(cleaned);
        for (i, tok) in tokens.iter().enumerate() {
            if tok.surface != "でも" || i == 0 {
                continue;
            }
            let favor_host = is_onbin_before_de(tokens, i - 1)
                || (tokens[i - 1].pos == "verb" && tokens[i - 1].surface.ends_with("ない"));
            if favor_host {
                continue;
            }
            let Some(morau) = shattered_morau_form_after_demo(tokens, i) else {
                continue;
            };
            if morau == cleaned
                || normalize_grammar_form(&morau) == pat_norm
                || cleaned == "もらう"
                || pat_norm == "もらう"
            {
                return Some(morau);
            }
        }
    }
    None
}

fn match_te_giving_favor(cleaned: &str, tokens: &[AnalyzedToken], family: &str) -> Option<String> {
    let want_te = cleaned.starts_with('て');
    let want_de = cleaned.starts_with('で');
    if !want_te && !want_de {
        return None;
    }
    let verb_pat = &cleaned[cleaned.chars().next().unwrap().len_utf8()..];
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 {
            continue;
        }
        if !is_kana_giving_verb_token(tok, family) {
            continue;
        }
        if !giving_conjugation_matches_pattern(tok, verb_pat) {
            continue;
        }
        if family == "あげる" && is_te_o_ageru_raise_hand(tokens, idx) {
            continue;
        }
        if family == "くれる" && is_kureru_false_friend(tokens, idx) {
            continue;
        }
        let prev = &tokens[idx - 1];
        if !is_te_form_favor_host(tokens, idx - 1, want_te) {
            continue;
        }
        let te_char = if prev.surface.ends_with('で') {
            'で'
        } else {
            'て'
        };
        if want_te && te_char != 'て' {
            continue;
        }
        if want_de && te_char != 'で' {
            continue;
        }
        return Some(format!("{te_char}{}", tok.surface));
    }
    None
}

/// ん/い/っ + でも + ら + もらう-tail (analyzer misreads Vで + もら as conjunction でも).
fn match_shattered_de_morau(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    if !cleaned.starts_with('で') {
        return None;
    }
    let verb_pat = &cleaned[cleaned.chars().next().unwrap().len_utf8()..];
    let pat_norm = normalize_grammar_form(verb_pat);
    for (i, tok) in tokens.iter().enumerate() {
        if tok.surface != "でも" || i == 0 {
            continue;
        }
        let favor_host = is_onbin_before_de(tokens, i - 1)
            || (tokens[i - 1].pos == "verb" && tokens[i - 1].surface.ends_with("ない"));
        if !favor_host {
            continue;
        }
        let Some(morau) = shattered_morau_form_after_demo(tokens, i) else {
            continue;
        };
        if morau == verb_pat
            || normalize_grammar_form(&morau) == pat_norm
            || verb_pat == "もらう"
            || pat_norm == "もらう"
        {
            return Some(format!("で{morau}"));
        }
    }
    None
}

fn match_te_ageru_morau(
    cleaned: &str,
    _plain_text: &str,
    tokens: &[AnalyzedToken],
) -> Option<String> {
    let family = giving_family_lemma(cleaned)?;
    if family != "あげる" && family != "もらう" {
        return None;
    }
    if let Some(hit) = match_te_giving_favor(cleaned, tokens, family) {
        return Some(hit);
    }
    // Unknown-verb でもら… shatter (運んでもらった → ん|でも|ら|っ|た).
    // Only で-patterns: raw onbin+で is never a て-host.
    if family == "もらう"
        && cleaned.starts_with('で')
        && let Some(hit) = match_shattered_de_morau(cleaned, tokens)
    {
        return Some(hit);
    }
    None
}

fn match_te_kureru(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    // Per-candidate: request questions (…てくれませんか / てくれない？) belong to
    // itadakemasenka, but a statement てくれる in the same text still tags te-kureru.
    let want_te = cleaned.starts_with('て');
    let want_de = cleaned.starts_with('で');
    if !want_te && !want_de {
        return None;
    }
    let verb_pat = &cleaned[cleaned.chars().next().unwrap().len_utf8()..];
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_kana_giving_verb_token(tok, "くれる") {
            continue;
        }
        if is_kureru_false_friend(tokens, idx) {
            continue;
        }
        if !giving_conjugation_matches_pattern(tok, verb_pat) {
            continue;
        }
        if !(is_te_form_favor_host(tokens, idx - 1, want_te)
            || (want_de && is_te_form_favor_host(tokens, idx - 1, false)))
        {
            continue;
        }
        if giving_token_followed_by_question(tokens, idx) {
            continue; // leave this hit to itadakemasenka
        }
        let te_char = if tokens[idx - 1].surface.ends_with('で') {
            'で'
        } else {
            'て'
        };
        if (want_te && te_char != 'て') || (want_de && te_char != 'で') {
            continue;
        }
        return Some(format!("{te_char}{}", tok.surface));
    }
    None
}

fn giving_token_followed_by_question(tokens: &[AnalyzedToken], idx: usize) -> bool {
    tokens
        .get(idx + 1)
        .is_some_and(|next| matches!(next.surface.as_str(), "か" | "？" | "?"))
}

/// Real ほしい / 欲しい inflection (ほしい / ほしく / ほしかっ) — not ほし (star) or ほして (干す).
fn is_hoshii_wish_inflection(surface: &str) -> bool {
    surface.starts_with("ほしい")
        || surface.starts_with("ほしく")
        || surface.starts_with("ほしかっ")
        || surface.starts_with("欲しい")
        || surface.starts_with("欲しく")
        || surface.starts_with("欲しかっ")
}

fn te_hoshii_host_char(tokens: &[AnalyzedToken], host_idx: usize) -> Option<char> {
    if !is_te_form_favor_host(tokens, host_idx, true)
        && !is_te_form_favor_host(tokens, host_idx, false)
    {
        return None;
    }
    let host = &tokens[host_idx];
    if host.surface.ends_with('で') {
        Some('で')
    } else if host.surface.ends_with('て') {
        Some('て')
    } else {
        None
    }
}

fn hoshii_pattern_tail(cleaned: &str) -> Option<&str> {
    cleaned
        .strip_prefix("ないで")
        .or_else(|| cleaned.strip_prefix('て'))
        .or_else(|| cleaned.strip_prefix('で'))
}

fn hoshii_tail_matches(pat_tail: &str, surface: &str) -> bool {
    let pat = pat_tail.strip_suffix("です").unwrap_or(pat_tail);
    let surf = surface.strip_suffix("です").unwrap_or(surface);
    if surf == pat || normalize_grammar_form(surf) == normalize_grammar_form(pat) {
        return true;
    }
    // Dictionary てほしい / て欲しい matches any real ほしい conjugation.
    matches!(pat, "ほしい" | "欲しい") && is_hoshii_wish_inflection(surf)
        || (pat.starts_with("ほし") && surf.starts_with("ほし"))
        || (pat.starts_with('欲') && surf.starts_with('欲'))
}

fn span_looks_like_itadaku_request(span: &str) -> bool {
    span.contains("いただ")
        || span.contains("頂")
        || span.contains("くださ")
        || span.contains("下さ")
}

/// Tokenizer splits ていただけ → いた+だけ, ていただきました → いた+だ+きました,
/// and ていただいて → いた+だ+いて. Those are いただける / いただいた, not progressive ていた.
/// Progressive ていた + limit だけ (`寝ていただけです`) must still tag te-iru.
fn te_iru_followed_by_itadaku_dake(tokens: &[AnalyzedToken], end_idx: usize) -> bool {
    let Some(next) = tokens.get(end_idx + 1) else {
        return false;
    };
    if next.surface == "だけ" || next.lemma == "だけ" {
        // Only いただける (だけ + verb inflection), not ていた + limit だけ.
        return dake_continues_as_itadakeru_verb(tokens, end_idx + 1);
    }
    // いた + だ + き/け/い… → いただい / いただき / いただけ / いただいて
    if next.surface == "だ" {
        return tokens.get(end_idx + 2).is_some_and(|t| {
            t.surface.starts_with('き')
                || t.surface.starts_with('け')
                || t.surface.starts_with('い') // いて (いただいて)
                || t.surface.contains("き")
                || t.lemma.contains("いただく")
                || t.lemma.contains("頂く")
        });
    }
    false
}

fn te_iru_cand_matches(cand: &str, cleaned: &str, pat_norm: &str) -> bool {
    if cand.is_empty() {
        return false;
    }
    if cand == cleaned || normalize_grammar_form(cand) == pat_norm {
        return true;
    }
    // Voiced て/で: 飲んでいない matches pattern ています (→ ている ↔ でいる).
    if let Some(rest) = cleaned.strip_prefix('て') {
        let voiced = format!("で{rest}");
        if cand == voiced || normalize_grammar_form(cand) == normalize_grammar_form(&voiced) {
            return true;
        }
    }
    if let Some(rest) = cleaned.strip_prefix('で') {
        let unvoiced = format!("て{rest}");
        if cand == unvoiced || normalize_grammar_form(cand) == normalize_grammar_form(&unvoiced) {
            return true;
        }
    }
    false
}

fn match_te_iru_not_itadaku(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    // Reuse generic span matching but reject ていただ… / いた+だけ stems.
    let pat_norm = normalize_grammar_form(cleaned);
    for i in 0..tokens.len() {
        if tokens[i].pos == "punctuation" {
            continue;
        }
        let mut span = String::new();
        for j in i..(i + 6).min(tokens.len()) {
            if tokens[j].pos == "punctuation" {
                break;
            }
            span.push_str(&tokens[j].surface);
            if span_looks_like_itadaku_request(&span) || te_iru_followed_by_itadaku_dake(tokens, j)
            {
                continue;
            }
            if tokens[i].pos == "verb"
                && let Some(suf) =
                    extract_verb_inflection_suffix(&tokens[i].surface, &tokens[i].lemma)
            {
                let rest = &span[tokens[i].surface.len()..];
                for cand in [format!("{suf}{rest}"), {
                    let mut c = String::new();
                    if suf.ends_with('て') {
                        c = format!("て{rest}");
                    } else if suf.ends_with('で') {
                        c = format!("で{rest}");
                    }
                    c
                }] {
                    if span_looks_like_itadaku_request(&cand)
                        || te_iru_followed_by_itadaku_dake(tokens, j)
                    {
                        continue;
                    }
                    if te_iru_cand_matches(&cand, cleaned, &pat_norm) {
                        return Some(cand);
                    }
                }
            }
            if te_iru_cand_matches(&span, cleaned, &pat_norm)
                && !span_looks_like_itadaku_request(&span)
                && !te_iru_followed_by_itadaku_dake(tokens, j)
            {
                // Require a real progressive host: verb て/で + いる family.
                if i > 0
                    && (tokens[i - 1].surface.ends_with('て')
                        || tokens[i - 1].surface.ends_with('で')
                        || tokens[i].surface.starts_with('て')
                        || tokens[i].surface.starts_with('で'))
                {
                    return Some(span);
                }
            }
        }
    }
    None
}

fn match_masenka_mashou_invite(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        let surface = tok.surface.as_str();
        let next_ka = tokens.get(idx + 1).is_some_and(|n| n.surface == "か");
        let hit = match cleaned {
            "ませんか" => {
                surface.ends_with("ませんか") || (surface.ends_with("ません") && next_ka)
            }
            "ましょうか" => {
                surface.ends_with("ましょうか") || (surface.ends_with("ましょう") && next_ka)
            }
            "ましょう" => {
                surface.ends_with("ましょう") && !surface.ends_with("ましょうか") && !next_ka
            }
            _ => false,
        };
        if !hit {
            continue;
        }
        // Reject when ませんか hangs off te-form + giving/receiving (ていただけ / てくれ…).
        if request_ladder_before_masenka(tokens, idx) {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

fn request_ladder_before_masenka(tokens: &[AnalyzedToken], idx: usize) -> bool {
    let joined = joined_surface_before(tokens, idx + 1, 12);
    joined.contains("ていただけ")
        || joined.contains("でいただけ")
        || joined.contains("てください")
        || joined.contains("でください")
        || joined.contains("てもらえ")
        || joined.contains("でもらえ")
        || joined.contains("てくれ")
        || joined.contains("でくれ")
        || joined.contains("て頂")
        || joined.contains("て貰")
        || joined.contains("てくださ")
}

fn token_has_volitional_gloss(tok: &AnalyzedToken) -> bool {
    tok.glosses.iter().any(|g| g == "(volitional)")
}

fn token_has_polite_volitional_gloss(tok: &AnalyzedToken) -> bool {
    tok.glosses.iter().any(|g| g == "(polite-volitional)")
}

fn is_omou_lemma(tok: &AnalyzedToken) -> bool {
    matches!(tok.lemma.as_str(), "思う" | "おもう")
        || tok.surface.starts_with("思")
        || tok.surface.starts_with("おも")
}

fn volitional_excluded_surface(surf: &str) -> bool {
    matches!(
        surf,
        "できよう" | "出来よう" | "思おう" | "おもおう" | "ましょう" | "ましょうか"
    ) || surf.starts_with("できよう")
        || surf.starts_with("出来よう")
}

fn volitional_excluded_lemma(lemma: &str) -> bool {
    matches!(lemma, "できる" | "出来る" | "思う" | "おもう")
}

fn volitional_followed_by_to_omou_or_to_suru(tokens: &[AnalyzedToken], idx: usize) -> bool {
    if tokens.get(idx + 1).is_none_or(|n| n.surface != "と") {
        return false;
    }
    if tokens.get(idx + 2).is_some_and(is_omou_lemma) {
        return true;
    }
    if tokens.get(idx + 2).is_some_and(|n| n.surface == "は")
        && tokens.get(idx + 3).is_some_and(is_omou_lemma)
    {
        return true;
    }
    tokens.get(idx + 2).is_some_and(|n| {
        n.lemma == "する"
            || matches!(
                n.surface.as_str(),
                "する" | "した" | "して" | "します" | "しない" | "しよう"
            )
    })
}

/// しようがない / しょうがない — fixed "can't be helped", not invitation.
fn volitional_followed_by_ga_nai(tokens: &[AnalyzedToken], idx: usize) -> bool {
    tokens.get(idx + 1).is_some_and(|n| n.surface == "が")
        && tokens.get(idx + 2).is_some_and(|n| {
            n.surface == "ない"
                || n.surface == "無い"
                || n.lemma == "ない"
                || n.surface.starts_with("ない")
                || n.surface.starts_with("ありませ")
        })
}

/// みようじ (名字) — analyzer may split みよう|じ; reject kana continuation.
fn volitional_has_kana_continuation(tokens: &[AnalyzedToken], idx: usize) -> bool {
    tokens.get(idx + 1).is_some_and(|n| {
        n.pos == "other"
            && !n.surface.is_empty()
            && n.surface.chars().all(|c| is_kana(c) || c == 'ー')
    })
}

fn is_volitional_stem_token(tok: &AnalyzedToken) -> bool {
    tok.pos == "verb"
        || tok.pos == "noun"
        || (tok.pos == "other" && tok.surface.chars().any(is_kanji))
}

/// Plain volitional verb — not ましょう, not before と思う, not ようだ/ように / ようとする.
/// Generic: any volitional-glossed verb token (見よう / 寝よう / 頑張ろう / …),
/// excluding potential できる/出来る (できよう/出来ようはずがない) and odd 思おう.
/// Boundary-safe joined fallback covers Sudachi splits like 会+お+う → 会おう only.
fn match_volitional_plain(_cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.pos != "verb" || !token_has_volitional_gloss(tok) {
            continue;
        }
        if token_has_polite_volitional_gloss(tok) {
            continue;
        }
        let surf = tok.surface.as_str();
        if volitional_excluded_lemma(tok.lemma.as_str())
            || volitional_excluded_surface(surf)
            || surf == "出来る"
            || surf == "できる"
        {
            continue;
        }
        if volitional_followed_by_to_omou_or_to_suru(tokens, idx)
            || volitional_followed_by_ga_nai(tokens, idx)
            || volitional_has_kana_continuation(tokens, idx)
        {
            continue;
        }
        return Some(tok.surface.clone());
    }

    // Fallback for mis-tokenized godan volitionals (会+お+う): join non-punct surfaces,
    // but only accept spans that start and end on token boundaries and begin with a
    // verb/stem. No raw plain_text substring search (avoids 来よう⊂出来よう, みよう⊂みようじ).
    let content: Vec<(usize, &AnalyzedToken)> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.pos != "punctuation")
        .collect();
    let joined: String = content.iter().map(|(_, t)| t.surface.as_str()).collect();
    for pat in VOLITIONAL_PATTERNS {
        if volitional_excluded_surface(pat) {
            continue;
        }
        let mut search_from = 0usize;
        while let Some(rel) = joined[search_from..].find(pat) {
            let at = search_from + rel;
            let end_at = at + pat.len();
            // Map byte offsets → content indices; require exact token boundaries.
            let mut cursor = 0usize;
            let mut start_ci = None;
            let mut end_ci = None;
            for (ci, (_, tok)) in content.iter().enumerate() {
                let next = cursor + tok.surface.len();
                if start_ci.is_none() && at == cursor {
                    start_ci = Some(ci);
                }
                if end_at == next {
                    end_ci = Some(ci);
                    break;
                }
                if at < next && start_ci.is_none() {
                    // Mid-token start (e.g. 来よう inside 出来よう).
                    break;
                }
                cursor = next;
            }
            // Advance by one Unicode scalar so UTF-8 multibyte stems stay aligned.
            search_from = at
                + joined[at..]
                    .chars()
                    .next()
                    .map(|c| c.len_utf8())
                    .unwrap_or(1);
            let (Some(start_ci), Some(end_ci)) = (start_ci, end_ci) else {
                continue;
            };
            let start_tok = content[start_ci].1;
            let end_tok_idx = content[end_ci].0;
            if !is_volitional_stem_token(start_tok) {
                continue;
            }
            // Single-token hit must actually be a verb (not a noun that happens to match).
            if start_ci == end_ci && start_tok.pos != "verb" {
                continue;
            }
            if token_has_polite_volitional_gloss(content[end_ci].1) {
                continue;
            }
            if volitional_followed_by_to_omou_or_to_suru(tokens, end_tok_idx)
                || volitional_followed_by_ga_nai(tokens, end_tok_idx)
                || volitional_has_kana_continuation(tokens, end_tok_idx)
            {
                continue;
            }
            if volitional_excluded_lemma(start_tok.lemma.as_str())
                || volitional_excluded_surface(start_tok.surface.as_str())
            {
                continue;
            }
            return Some((*pat).to_string());
        }
    }
    None
}

fn omou_tail_matches_pattern(pat: &str, tokens: &[AnalyzedToken], omou_idx: usize) -> bool {
    let want_prog = pat.contains("ている") || pat.contains("ています");
    let want_past = pat.contains("た") && !want_prog;
    let want_polite = pat.contains("ます") || pat.contains("ました");
    let tok = &tokens[omou_idx];
    let surf = tok.surface.as_str();
    let next = tokens.get(omou_idx + 1).map(|t| t.surface.as_str());

    if want_prog {
        // 思って + います / いる, or surface 思っている
        if surf.contains("って") || surf.ends_with("って") {
            return next.is_some_and(|n| {
                n.starts_with("い") || n == "る" || n.starts_with("ます") || n.starts_with("る")
            }) || surf.contains("いる")
                || surf.contains("います");
        }
        return surf.contains("ている") || surf.contains("ています") || surf.contains("てる");
    }
    if want_past {
        return surf.contains("った")
            || surf.contains("いました")
            || next.is_some_and(|n| n.contains("ました") || n == "た");
    }
    if want_polite {
        return surf.ends_with("ます")
            || surf.ends_with("います")
            || next.is_some_and(|n| n.starts_with("ます"));
    }
    // Plain 思う
    surf == "思う"
        || surf == "おもう"
        || (surf.starts_with("思") && !surf.contains("って") && !surf.contains("った"))
}

/// Volitional + と思う / 思います / 思っている …
/// Requires 思う immediately after と (optional single は: 行こうとは思わない).
fn match_you_to_omou(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_ou = cleaned.starts_with("おう");
    let want_you = cleaned.starts_with("よう");
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.pos != "verb" || !token_has_volitional_gloss(tok) {
            continue;
        }
        let vol = tok.surface.as_str();
        let ends_ou = vol.ends_with("おう")
            || (vol.ends_with('う')
                && vol.chars().nth_back(1).is_some_and(|c| {
                    matches!(
                        c,
                        'お' | 'こ' | 'ご' | 'そ' | 'と' | 'の' | 'ぼ' | 'も' | 'ろ'
                    )
                }));
        let ends_you = vol.ends_with("よう");
        if want_ou && !ends_ou {
            continue;
        }
        if want_you && !ends_you {
            continue;
        }
        if tokens.get(idx + 1).is_none_or(|n| n.surface != "と") {
            continue;
        }
        // Adjacent 思う only — do not search the rest of the sentence.
        let omou_idx = if tokens.get(idx + 2).is_some_and(is_omou_lemma) {
            idx + 2
        } else if tokens.get(idx + 2).is_some_and(|n| n.surface == "は")
            && tokens.get(idx + 3).is_some_and(is_omou_lemma)
        {
            idx + 3
        } else {
            continue;
        };
        if !omou_tail_matches_pattern(cleaned, tokens, omou_idx) {
            continue;
        }
        let mut hit = vol.to_string();
        hit.push('と');
        if omou_idx == idx + 3 {
            hit.push('は');
        }
        for t in &tokens[omou_idx..] {
            if t.pos == "punctuation" {
                break;
            }
            hit.push_str(&t.surface);
            // Stop after a complete 思う chunk.
            if hit.ends_with("思います")
                || hit.ends_with("思う")
                || hit.ends_with("思っています")
                || hit.ends_with("思っている")
                || hit.ends_with("思った")
                || hit.ends_with("思いました")
                || hit.ends_with("おもいます")
                || hit.ends_with("おもう")
                || hit.ends_with("思わない")
                || hit.ends_with("おもわない")
            {
                break;
            }
            if hit.chars().count() > vol.chars().count() + 14 {
                break;
            }
        }
        return Some(hit);
    }
    None
}

/// 予定だ / です / の予定 / 予定がある — require the 予定 noun; skip bare よてい readings elsewhere.
fn match_yotei(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        let is_yotei = tok.surface == "予定"
            || tok.lemma == "予定"
            || tok.surface == "よてい"
            || tok.reading == "よてい";
        if !is_yotei {
            continue;
        }
        if cleaned == "の予定" {
            if idx > 0 && tokens[idx - 1].surface == "の" {
                return Some("の予定".into());
            }
            continue;
        }
        if cleaned.contains("がある")
            || cleaned.contains("があります")
            || cleaned.contains("はある")
            || cleaned.contains("はあります")
        {
            // Affirmative existence only: 予定 + が/は + ある/あります (not ない).
            let particle_ok = tokens
                .get(idx + 1)
                .is_some_and(|n| n.surface == "が" || n.surface == "は");
            let aru_ok = tokens.get(idx + 2).is_some_and(|n| {
                matches!(
                    n.surface.as_str(),
                    "ある" | "あります" | "あった" | "ありました"
                )
            });
            if particle_ok && aru_ok {
                let mut hit = tok.surface.clone();
                hit.push_str(&tokens[idx + 1].surface);
                hit.push_str(&tokens[idx + 2].surface);
                return Some(hit);
            }
            continue;
        }
        // 予定だ / です / だった / でした
        let next = tokens.get(idx + 1).map(|t| t.surface.as_str());
        let ok = match cleaned {
            "予定だ" => next == Some("だ"),
            "予定です" => next == Some("です"),
            "予定だった" => next == Some("だった"),
            "予定でした" => next == Some("でした"),
            _ => next.is_some_and(|n| matches!(n, "だ" | "です" | "だった" | "でした")),
        };
        if ok {
            return Some(format!("{}{}", tok.surface, next.unwrap_or("")));
        }
    }
    None
}

/// True when this token is the preparatory auxiliary おく (not lexical 置く "put").
fn is_oku_auxiliary_token(tok: &AnalyzedToken) -> bool {
    if tok.lemma == "置く" || tok.surface == "置く" || tok.surface == "置きます" {
        return false;
    }
    // おいしい / i-adj never count as おく (surface "おいし…" starts with おい).
    if tok.lemma == "おいしい" || tok.pos == "i-adj" {
        return false;
    }
    tok.lemma == "おく"
        || (tok.pos == "verb"
            && (tok.surface.starts_with("おく")
                || tok.surface.starts_with("おき")
                || tok.surface.starts_with("おい")))
}

fn te_oku_host_char(tokens: &[AnalyzedToken], host_idx: usize) -> Option<char> {
    if is_te_form_favor_host(tokens, host_idx, true) {
        return Some('て');
    }
    if is_te_form_favor_host(tokens, host_idx, false) {
        return Some('で');
    }
    None
}

/// 〜ておく / でおく — host must be a real V-て/で; reject bare 置く, ておくれ, てある.
fn match_te_oku(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_te = cleaned.starts_with('て');
    let want_de = cleaned.starts_with('で');
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_oku_auxiliary_token(tok) {
            continue;
        }
        // ておくれ — おく followed by dangling れ.
        if tokens
            .get(idx + 1)
            .is_some_and(|n| n.surface == "れ" || n.surface.starts_with("れ"))
        {
            continue;
        }
        let Some(te_char) = te_oku_host_char(tokens, idx - 1) else {
            continue;
        };
        if want_te && te_char != 'て' {
            continue;
        }
        if want_de && te_char != 'で' {
            continue;
        }
        return Some(format!("{te_char}{}", tok.surface));
    }
    match_te_oku_contraction(cleaned, tokens)
}

/// Clear V-て/で → とく/どく contractions at token boundaries (書いとく / しとく / 読んどく).
/// Never tags bare とく/どく; prefers missing over false positives.
fn match_te_oku_contraction(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_toku = cleaned.starts_with('て');
    let want_doku = cleaned.starts_with('で');
    let content: Vec<&AnalyzedToken> = tokens.iter().filter(|t| t.pos != "punctuation").collect();
    if content.is_empty() {
        return None;
    }
    let joined: String = content.iter().map(|t| t.surface.as_str()).collect();
    // Longest colloquial tails first.
    const TAILS: &[&str] = &[
        "ときました",
        "ときます",
        "といた",
        "といて",
        "とく",
        "どきました",
        "どきます",
        "どいた",
        "どいて",
        "どく",
    ];
    for tail in TAILS {
        let is_doku = tail.starts_with('ど');
        if want_toku && is_doku {
            continue;
        }
        if want_doku && !is_doku {
            continue;
        }
        let mut search_from = 0usize;
        while let Some(rel) = joined[search_from..].find(tail) {
            let at = search_from + rel;
            let end_at = at + tail.len();
            // Advance by one Unicode scalar (multibyte-safe).
            search_from = at
                + joined[at..]
                    .chars()
                    .next()
                    .map(|c| c.len_utf8())
                    .unwrap_or(1);
            if at == 0 {
                // Bare とく/どく — never tag.
                continue;
            }
            let before = joined[..at].chars().next_back();
            // Te-sound / onbin / ichidan stem immediately before とく/どく.
            let stem_ok = match before {
                Some('し') | Some('い') | Some('っ') | Some('み') | Some('り') | Some('え')
                | Some('れ') | Some('て') | Some('で') | Some('べ') | Some('け') | Some('ね')
                | Some('め') | Some('げ') | Some('せ') | Some('ぜ') => !is_doku,
                Some('ん') => is_doku,
                _ => false,
            };
            if !stem_ok {
                continue;
            }
            // Start and end of とく/どく must land on token boundaries.
            // Reject adverb hosts (もっと/ずっと) and っと-ending tokens.
            let mut cursor = 0usize;
            let mut start_boundary = false;
            let mut end_boundary = false;
            let mut prev_tok: Option<&&AnalyzedToken> = None;
            for tok in &content {
                if at == cursor {
                    start_boundary = true;
                }
                let next = cursor + tok.surface.len();
                if at == next {
                    prev_tok = Some(tok);
                }
                if end_at == next {
                    end_boundary = true;
                }
                cursor = next;
            }
            if !start_boundary
                || !end_boundary
                || !joined.is_char_boundary(at)
                || !joined.is_char_boundary(end_at)
            {
                continue;
            }
            if prev_tok.is_some_and(|p| p.pos == "adverb" || p.surface.ends_with("っと")) {
                continue;
            }
            let stem_start = joined[..at]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
            return Some(joined[stem_start..end_at].to_string());
        }
    }
    None
}

fn is_suru_decision_verb(tok: &AnalyzedToken) -> bool {
    tok.lemma == "する"
        && !matches!(
            tok.surface.as_str(),
            "なる" | "なります" | "なった" | "なりました" | "なって"
        )
}

fn is_naru_decision_verb(tok: &AnalyzedToken) -> bool {
    tok.lemma == "なる"
}

/// Predicate immediately before ことにする/なる: a verb, or ない negation.
fn is_koto_ni_predicate_host(tok: &AnalyzedToken) -> bool {
    if tok.pos == "verb" {
        return true;
    }
    tok.lemma == "ない"
        || tok.surface == "ない"
        || (tok.pos == "auxiliary" && tok.surface.ends_with("ない"))
}

/// こと + に + する family — never ことになる / ことがある / ことができる.
fn match_koto_ni_suru(_cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "こと" && tok.lemma != "こと" {
            continue;
        }
        // Require a verbal predicate before こと (reject な/の/その/この/pronoun/na-adj).
        if idx == 0 || !is_koto_ni_predicate_host(&tokens[idx - 1]) {
            continue;
        }
        if tokens.get(idx + 1).is_none_or(|n| n.surface != "に") {
            continue;
        }
        let Some(verb) = tokens.get(idx + 2) else {
            continue;
        };
        if is_naru_decision_verb(verb) || !is_suru_decision_verb(verb) {
            continue;
        }
        let mut hit = format!("ことに{}", verb.surface);
        if (verb.surface == "して" || verb.surface.ends_with("して"))
            && tokens
                .get(idx + 3)
                .is_some_and(|n| n.lemma == "いる" || n.surface.starts_with("い"))
        {
            hit.push_str(&tokens[idx + 3].surface);
        }
        return Some(hit);
    }
    None
}

/// こと + に + なる family — never ことにする / ことになっているよう.
fn match_koto_ni_naru(_cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "こと" && tok.lemma != "こと" {
            continue;
        }
        // Require a verbal predicate before こと (reject な/の/その/この/pronoun/na-adj).
        if idx == 0 || !is_koto_ni_predicate_host(&tokens[idx - 1]) {
            continue;
        }
        if tokens.get(idx + 1).is_none_or(|n| n.surface != "に") {
            continue;
        }
        let Some(verb) = tokens.get(idx + 2) else {
            continue;
        };
        if !is_naru_decision_verb(verb) {
            continue;
        }
        let mut end = idx + 2;
        if verb.surface.ends_with('て')
            && let Some(iru) = tokens.get(idx + 3)
            && (iru.lemma == "いる" || iru.surface.starts_with("い"))
        {
            end = idx + 3;
            // ことになっているよう — softener; do not tag.
            // Analyzer may keep よう whole or split よ|う.
            let softener = tokens.get(idx + 4).is_some_and(|n| {
                n.surface.starts_with("よう")
                    || n.lemma == "よう"
                    || (n.surface == "よ"
                        && tokens
                            .get(idx + 5)
                            .is_some_and(|m| m.surface == "う" || m.surface.starts_with("う")))
            });
            if softener {
                continue;
            }
        }
        let mut hit = String::from("ことに");
        for t in &tokens[idx + 2..=end] {
            hit.push_str(&t.surface);
        }
        return Some(hit);
    }
    None
}

fn is_kadouka_cognize_token(tok: &AnalyzedToken) -> bool {
    matches!(
        tok.lemma.as_str(),
        "分かる" | "わかる" | "知る" | "聞く" | "教える" | "覚える" | "忘れる" | "決める"
    ) || tok.surface.starts_with("分か")
        || tok.surface.starts_with("わか")
        || tok.surface.starts_with("知")
        || tok.surface.starts_with("聞")
        || tok.surface.starts_with("教")
        || tok.surface.starts_with("覚")
        || tok.surface.starts_with("忘")
        || tok.surface.starts_with("決")
}

/// 何か / 誰か / どこか / いつか / どうか — indefinite, not embedded-question か.
fn is_indefinite_ka_host(tokens: &[AnalyzedToken], ka_idx: usize) -> bool {
    if ka_idx == 0 {
        return false;
    }
    let prev = tokens[ka_idx - 1].surface.as_str();
    if !matches!(
        prev,
        "何" | "なに" | "なん" | "誰" | "だれ" | "どこ" | "いつ" | "どれ" | "どう"
    ) {
        return false;
    }
    // かどうか: か + どう + か — the first か is not indefinite.
    if tokens.get(ka_idx + 1).is_some_and(|n| n.surface == "どう")
        && tokens.get(ka_idx + 2).is_some_and(|n| n.surface == "か")
    {
        return false;
    }
    // Immediate WH+か is always indefinite. Real WH embeds put a predicate
    // between WH and か (誰が来るか), so they never hit this helper.
    true
}

/// Soft adverbs allowed between embedded か and a cognition verb (かまだ分かりません).
fn is_kadouka_soft_adverb(tok: &AnalyzedToken) -> bool {
    matches!(
        tok.surface.as_str(),
        "まだ" | "よく" | "ぜんぜん" | "全然" | "もう" | "ちょっと"
    ) || (tok.pos == "adverb"
        && matches!(
            tok.lemma.as_str(),
            "まだ" | "よく" | "ぜんぜん" | "全然" | "もう" | "ちょっと"
        ))
}

/// After WH/yes-no か, skip at most one 、 and up to two soft adverbs before the cognize verb.
fn kadouka_cognize_after(tokens: &[AnalyzedToken], after_ka: usize) -> Option<usize> {
    let mut i = after_ka;
    if tokens
        .get(i)
        .is_some_and(|t| t.pos == "punctuation" && (t.surface == "、" || t.surface == ","))
    {
        i += 1;
    }
    let mut skipped_adv = 0usize;
    while skipped_adv < 2 && tokens.get(i).is_some_and(is_kadouka_soft_adverb) {
        i += 1;
        skipped_adv += 1;
    }
    let cog = tokens.get(i)?;
    // Sentence-final か + 。 must not tag via a later cognize in another clause.
    if cog.pos == "punctuation" {
        return None;
    }
    if is_kadouka_cognize_token(cog) {
        return Some(i);
    }
    None
}

/// Embedded かどうか / WH+か before 分かる・知る・聞く… — not sentence-final か, not 何か.
fn match_kadouka(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_kadouka = cleaned.starts_with("かどうか");
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "か" {
            continue;
        }
        let is_kadouka_span = tokens.get(idx + 1).is_some_and(|n| n.surface == "どう")
            && tokens.get(idx + 2).is_some_and(|n| n.surface == "か");

        if want_kadouka {
            if !is_kadouka_span {
                continue;
            }
            let mut hit = String::from("かどうか");
            if let Some(rest) = cleaned.strip_prefix("かどうか")
                && matches!(rest, "を" | "は" | "も")
                && tokens.get(idx + 3).is_some_and(|n| n.surface == rest)
            {
                hit.push_str(rest);
            }
            return Some(hit);
        }

        // Cognize patterns (か分かりません…): require か + cognize, not かどうか's trailing か.
        if is_kadouka_span {
            continue;
        }
        if is_indefinite_ka_host(tokens, idx) {
            continue;
        }
        let Some(next) = tokens.get(idx + 1) else {
            continue;
        };
        // Optional object/topic particle before the skip window.
        let after_particle = if matches!(next.surface.as_str(), "を" | "は" | "も") {
            idx + 2
        } else {
            idx + 1
        };
        if kadouka_cognize_after(tokens, after_particle).is_some() {
            // Pattern gate already selected a か+cognize seed form — tagging the embed is enough.
            return Some(cleaned.to_string());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Unit 14 conditionals — host-anchored matchers (never bare と/ば/たら/なら)
// ---------------------------------------------------------------------------

fn is_to_conditional_volitional_host(tok: &AnalyzedToken) -> bool {
    token_has_volitional_gloss(tok)
        || tok.surface.ends_with("よう")
        || tok.surface.ends_with("おう")
}

fn to_conditional_quotation_lemma(lemma: &str) -> bool {
    matches!(
        lemma,
        "思う"
            | "おもう"
            | "言う"
            | "いう"
            | "聞く"
            | "きく"
            | "答える"
            | "こたえる"
            | "答え"
            | "約束する"
            | "約束"
            | "やくそく"
            | "書く"
            | "かく"
            | "決める"
            | "きめる"
            | "伝える"
            | "つたえる"
            | "考える"
            | "かんがえる"
            | "呼ぶ"
            | "よぶ"
            | "叫ぶ"
            | "さけぶ"
            | "頼む"
            | "たのむ"
            | "話す"
            | "はなす"
            | "一緒"
            | "いっしょ"
            | "という"
            | "か"
            | "も"
    )
}

fn to_conditional_quotation_surface(surface: &str) -> bool {
    // Kanji stems + long kana stems. Avoid short ambiguous prefixes (はな→花, い alone).
    // 答え is often noun-tokenised (答え|ま|した) — surface prefix required.
    surface.starts_with("思")
        || surface.starts_with("おも")
        || surface.starts_with("言")
        || matches!(
            surface,
            "いう" | "いって" | "いった" | "いいます" | "いえ" | "いえば" | "いおう"
        )
        || surface.starts_with("聞")
        || surface.starts_with("きい")
        || surface.starts_with("きく")
        || surface.starts_with("答")
        || surface.starts_with("答え")
        || surface.starts_with("こたえ")
        || surface.starts_with("約束")
        || surface.starts_with("やくそく")
        || surface.starts_with("書")
        || surface.starts_with("かい")
        || surface.starts_with("かく")
        || surface.starts_with("かいて")
        || surface.starts_with("決")
        || surface.starts_with("きめ")
        || surface.starts_with("伝")
        || surface.starts_with("つたえ")
        || surface.starts_with("考")
        || surface.starts_with("かんがえ")
        || surface.starts_with("呼")
        || surface.starts_with("よん")
        || surface.starts_with("よぶ")
        || surface.starts_with("叫")
        || surface.starts_with("さけ")
        || surface.starts_with("頼")
        || surface.starts_with("たの")
        || surface.starts_with("話")
        || surface.starts_with("はなし")
        || surface.starts_with("はなす")
        || surface.starts_with("一緒")
        || surface.starts_with("いっしょ")
        || surface.starts_with("という")
        || surface == "か"
        || surface == "も"
}

fn to_conditional_obligation_follower(surface: &str) -> bool {
    matches!(
        surface,
        "いけない"
            | "いけません"
            | "だめ"
            | "駄目"
            | "ならない"
            | "なりません"
            | "いけなかった"
            | "ならなかった"
    ) || surface.starts_with("いけな")
        || surface.starts_with("いけませ")
        || surface.starts_with("ならな")
        || surface.starts_with("なりません")
        || surface.starts_with("駄目")
        || surface.starts_with("だめ")
}

fn to_conditional_bad_follower(tokens: &[AnalyzedToken], start: usize) -> bool {
    let Some(next) = tokens.get(start) else {
        return true;
    };
    let s = next.surface.as_str();
    // 〜ないといけない / ならない / だめ — obligation, not conditional result.
    if to_conditional_obligation_follower(s) {
        return true;
    }
    // とか / とも remnants if ever split; とても is a single adverb token.
    if to_conditional_quotation_surface(s) || to_conditional_quotation_lemma(next.lemma.as_str()) {
        return true;
    }
    if is_omou_lemma(next) {
        return true;
    }
    // Analyzer often splits という as と + い + う.
    if s == "い"
        && tokens
            .get(start + 1)
            .is_some_and(|t| t.surface == "う" || t.surface.starts_with('う'))
    {
        return true;
    }
    false
}

fn to_conditional_result_surface_ok(joined: &str) -> bool {
    joined.ends_with("ます")
        || joined.ends_with("ました")
        || joined.ends_with("ません")
        || joined.ends_with("です")
        || joined.ends_with("でした")
        || joined.ends_with("じゃない")
        || joined.ends_with("ではない")
        || joined.ends_with("だった")
        || (joined.ends_with('る') && joined.chars().count() >= 2)
        || (joined.ends_with('た') && joined.chars().count() >= 2)
        || joined.ends_with('だ')
}

/// After と, require a result-like predicate (verb / い-adj / だ・です) in the clause.
fn to_conditional_has_result_predicate(tokens: &[AnalyzedToken], start: usize) -> bool {
    let mut joined = String::new();
    for t in tokens.iter().skip(start) {
        if t.pos == "punctuation" {
            if t.surface == "、" || t.surface == "," {
                continue;
            }
            break;
        }
        if matches!(t.pos.as_str(), "verb" | "i-adj") {
            return true;
        }
        if matches!(
            t.surface.as_str(),
            "だ" | "です" | "だった" | "でした" | "じゃない" | "ではない"
        ) {
            return true;
        }
        // Shattered conjugations (見|え|ま|す) lose verb POS — join surfaces as fallback.
        joined.push_str(&t.surface);
        if to_conditional_result_surface_ok(&joined) {
            return true;
        }
    }
    false
}

fn to_conditional_dict_ending_host(tokens: &[AnalyzedToken], to_idx: usize, want: char) -> bool {
    let prev = &tokens[to_idx - 1];
    if prev.pos == "verb" {
        return prev.surface.chars().next_back().is_some_and(|c| c == want);
    }
    // Split okurigana (このボタンを押|す|と): short trailing fragment + stem before it.
    // Require a kanji-bearing stem so kana scraps like ぼ|く|と / い|ぬ|と do not hit.
    if prev.surface.chars().count() <= 2 && prev.surface.ends_with(want) && to_idx >= 2 {
        let stem = &tokens[to_idx - 2];
        if matches!(stem.pos.as_str(), "noun" | "verb" | "other" | "suffix")
            && stem.pos != "particle"
            && stem.pos != "punctuation"
            && stem.surface.chars().any(is_kanji)
        {
            return true;
        }
    }
    false
}

fn to_conditional_nai_host(tokens: &[AnalyzedToken], to_idx: usize) -> bool {
    let prev = &tokens[to_idx - 1];
    matches!(prev.pos.as_str(), "verb" | "i-adj" | "auxiliary") && prev.surface.ends_with("ない")
}

/// Plain nonpast host immediately before particle と (verb dict/ない, い-adj, or noun/na-adj+だ).
fn to_conditional_host_ok(cleaned: &str, tokens: &[AnalyzedToken], to_idx: usize) -> bool {
    if to_idx == 0 {
        return false;
    }
    let prev = &tokens[to_idx - 1];
    if is_to_conditional_volitional_host(prev) {
        return false;
    }

    // Gate key: any valid plain-nonpast host (union of specific keys + ない hosts).
    if cleaned == "〈to-cond〉" {
        if prev.surface == "だ" && to_idx >= 2 {
            let host = &tokens[to_idx - 2];
            if matches!(
                host.pos.as_str(),
                "noun" | "na-adj" | "pronoun" | "suffix" | "number"
            ) {
                return true;
            }
        }
        if prev.pos == "i-adj" && prev.surface.ends_with('い') && !prev.surface.ends_with("ない")
        {
            return true;
        }
        if to_conditional_nai_host(tokens, to_idx) {
            return true;
        }
        const ENDINGS: &[char] = &['る', 'う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む'];
        return ENDINGS
            .iter()
            .any(|&want| to_conditional_dict_ending_host(tokens, to_idx, want));
    }

    if cleaned == "だと" {
        if prev.surface != "だ" {
            return false;
        }
        if to_idx < 2 {
            return false;
        }
        let host = &tokens[to_idx - 2];
        return matches!(
            host.pos.as_str(),
            "noun" | "na-adj" | "pronoun" | "suffix" | "number"
        );
    }

    if cleaned == "いと" {
        // い-adj plain only — verb 〜ない is covered by 〈to-cond〉, not this key.
        return prev.pos == "i-adj"
            && prev.surface.ends_with('い')
            && !prev.surface.ends_with("ない");
    }

    // Xと where X is a single dictionary-form ending kana (る/う/く/…).
    let Some(want) = cleaned.chars().next() else {
        return false;
    };
    if cleaned.chars().count() != 2 {
        return false;
    }

    to_conditional_dict_ending_host(tokens, to_idx, want)
}

/// いい / よい advice tail after ば or たら (ばいい / たらいい).
fn ba_ii_like_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(n) = tokens.get(after) else {
        return false;
    };
    let s = n.surface.as_str();
    s == "いい"
        || s.starts_with("いい")
        || s == "よい"
        || s.starts_with("よい")
        || s == "良い"
        || s.starts_with("良い")
}

/// よかった regret tail after ば (ばよかった) — not bare よかったら.
fn ba_yokatta_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(n) = tokens.get(after) else {
        return false;
    };
    let s = n.surface.as_str();
    s.starts_with("よかった") || s.starts_with("良かった")
}

/// Hope といい / とよいです / いいですね / いいんですが / いいね / いいな / いいのに /
/// sentence-final いい・よい before 。/！/EOF.
fn to_ii_hope_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(ii) = tokens.get(after) else {
        return false;
    };
    let s = ii.surface.as_str();
    let is_ii = s == "いい" || s.starts_with("いい");
    let is_yoi = s == "よい" || s.starts_with("よい") || s == "良い" || s.starts_with("良い");
    if !(is_ii || is_yoi) {
        return false;
    }
    // Single-token packs: いいです / よいです / いいね / よいですね / …
    if s.starts_with("いいです")
        || s.starts_with("よいです")
        || s.starts_with("良いです")
        || s.starts_with("いいね")
        || s.starts_with("よいね")
        || s.starts_with("いいな")
        || s.starts_with("よいな")
        || s.starts_with("いいんですが")
        || s.starts_with("よいんですが")
        || s.starts_with("いいのに")
        || s.starts_with("よいのに")
    {
        return true;
    }
    let Some(n1) = tokens.get(after + 1) else {
        // Bare sentence-final いい / よい (EOF).
        return s == "いい" || s == "よい" || s == "良い";
    };
    let s1 = n1.surface.as_str();
    // Sentence-final いい。/ よい！
    if matches!(s1, "。" | "！" | "!" | "?" | "？") {
        return true;
    }
    // いいね / よいな / いいなあ
    if s1 == "ね" || s1.starts_with('ね') || s1 == "な" || s1 == "なあ" || s1.starts_with("なあ")
    {
        return true;
    }
    // いいです / よいです / いいですね
    if s1.starts_with("です") {
        return true;
    }
    // いいんですが / いいのに
    if s1 == "のに" || s1.starts_with("のに") {
        return true;
    }
    if (s1 == "ん" || s1 == "の")
        && tokens
            .get(after + 2)
            .is_some_and(|t| t.surface.starts_with("です") || t.surface.starts_with("に"))
    {
        return true;
    }
    false
}

/// Permission tails that steal ても from even-if: いい / よろしい / 大丈夫 / かまわない /
/// past permission よかった(です) (行かなくてもよかった / 来てもよかったです).
fn te_mo_permission_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(n) = tokens.get(after) else {
        return false;
    };
    let s = n.surface.as_str();
    if s == "いい"
        || s.starts_with("いい")
        || s == "よい"
        || s.starts_with("よい")
        || s == "良い"
        || s.starts_with("良い")
        || s.starts_with("よろしい")
        || s.starts_with("よかった")
        || s.starts_with("良かった")
    {
        return true;
    }
    if s.starts_with("大丈夫") || s.starts_with("だいじょうぶ") {
        return true;
    }
    // 大|丈夫
    if s == "大"
        && tokens
            .get(after + 1)
            .is_some_and(|t| t.surface.starts_with("丈夫"))
    {
        return true;
    }
    if s.starts_with("かまわ")
        || s.starts_with("かまい")
        || s.starts_with("構わ")
        || s.starts_with("構い")
    {
        return true;
    }
    // Shattered か|ま|わ|ない / か|まい|ま|せ|ん
    if s == "か" || s.starts_with("かま") {
        let joined: String = tokens
            .iter()
            .skip(after)
            .take(5)
            .map(|t| t.surface.as_str())
            .collect();
        if joined.starts_with("かまわない")
            || joined.starts_with("かまいません")
            || joined.starts_with("かまわなか")
            || joined.starts_with("構わない")
            || joined.starts_with("構いません")
        {
            return true;
        }
    }
    false
}

fn te_mo_has_consequence(tokens: &[AnalyzedToken], after: usize) -> bool {
    let mut joined = String::new();
    for t in tokens.iter().skip(after) {
        if t.pos == "punctuation" {
            if t.surface == "、" || t.surface == "," {
                continue;
            }
            break;
        }
        if matches!(t.pos.as_str(), "verb" | "i-adj" | "auxiliary") {
            return true;
        }
        if matches!(
            t.surface.as_str(),
            "だ" | "です" | "だった" | "でした" | "じゃない" | "ではない"
        ) {
            return true;
        }
        // Shattered conjugations (や|り|ま|す) lose verb POS — join surfaces as fallback.
        joined.push_str(&t.surface);
        if to_conditional_result_surface_ok(&joined) {
            return true;
        }
    }
    false
}

fn te_mo_even_if_host_ok(tokens: &[AnalyzedToken], te_idx: usize) -> bool {
    let host = &tokens[te_idx];
    // Verb / い-adj て・で (降って / 高くて / なくて).
    if matches!(host.pos.as_str(), "verb" | "i-adj")
        && (host.surface.ends_with('て') || host.surface.ends_with('で'))
    {
        return true;
    }
    if is_te_form_favor_host(tokens, te_idx, true) || is_te_form_favor_host(tokens, te_idx, false) {
        return true;
    }
    if is_i_adj_kute_host(tokens, te_idx) {
        return true;
    }
    // Na-adj + lone で before も (静か|で|も). Noun/pronoun/number hosts are excluded.
    if host.surface == "で" && te_idx > 0 {
        return tokens[te_idx - 1].pos == "na-adj";
    }
    false
}

/// 〜ばいい / どうしたらいい — advice; more specific than core ば / たら.
fn match_ba_ii(cleaned: &str, tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.pos.as_str(), "verb" | "i-adj")
            && ba_surface_matches("〈ba-cond〉", &tok.surface)
        {
            if ba_obligation_continuation(tokens, idx + 1) {
                continue;
            }
            if ba_ii_like_continuation(tokens, idx + 1) {
                return Some(cleaned.to_string());
            }
        }
        if matches!(tok.pos.as_str(), "verb" | "i-adj")
            && tara_surface_matches("〈tara-cond〉", &tok.surface)
            && ba_ii_like_continuation(tokens, idx + 1)
        {
            return Some(cleaned.to_string());
        }
        if tok.surface == "ら"
            && tara_match_split("〈tara-cond〉", tokens, idx).is_some()
            && ba_ii_like_continuation(tokens, idx + 1)
        {
            return Some(cleaned.to_string());
        }
    }
    None
}

/// 〜たらどうですか suggestion (どうです / ですか / ？ / bare どう).
fn match_tara_dou(cleaned: &str, tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.pos.as_str(), "verb" | "i-adj")
            && tara_surface_matches("〈tara-cond〉", &tok.surface)
            && tara_followed_by_dou_suggestion(tokens, idx + 1)
        {
            return Some(cleaned.to_string());
        }
        if tok.surface == "ら"
            && tara_match_split("〈tara-cond〉", tokens, idx).is_some()
            && tara_followed_by_dou_suggestion(tokens, idx + 1)
        {
            return Some(cleaned.to_string());
        }
    }
    None
}

/// 〜ばよかった regret. Never tags てよかった (no ば host).
fn match_ba_yokatta(cleaned: &str, tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if !matches!(tok.pos.as_str(), "verb" | "i-adj") {
            continue;
        }
        // Require a real ば-conditional host surface (…ば), never て/で + よかった.
        if !tok.surface.ends_with('ば') || !ba_surface_matches("〈ba-cond〉", &tok.surface) {
            continue;
        }
        if ba_obligation_continuation(tokens, idx + 1) {
            continue;
        }
        if ba_yokatta_continuation(tokens, idx + 1) {
            return Some(cleaned.to_string());
        }
    }
    None
}

/// 〜といいです / いいですね / いいんですが / いいね hope.
fn match_to_ii(cleaned: &str, tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "と" {
            continue;
        }
        if !to_ii_hope_continuation(tokens, idx + 1) {
            continue;
        }
        if !to_conditional_host_ok("〈to-cond〉", tokens, idx) {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

/// True when the clause after でも looks like an invitation/suggestion
/// (〜ませんか / 〜ましょう), not a concessive consequence.
fn te_mo_suggestion_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let joined: String = tokens
        .iter()
        .skip(after)
        .take(6)
        .map(|t| t.surface.as_str())
        .collect();
    joined.contains("ませんか") || joined.contains("ましょう")
}

/// 〜ても / でも even-if; miss permission てもいい / よろしい / 大丈夫 / かまわない.
///
/// Single-token でも and split で|も are limited to **na-adj** hosts
/// (静かでも / 暇|で|も). Bare noun/pronoun + でも is dropped to avoid
/// false hits like お茶でも飲みませんか / 電車でも行けます / 誰でもできます.
fn match_te_mo_even_if(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    _plain_text: &str,
) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        // Na-adj + でも (single token). Noun/pronoun hosts are intentionally excluded.
        if tok.surface == "でも" && idx > 0 {
            let prev = &tokens[idx - 1];
            if prev.pos == "na-adj"
                && !te_mo_permission_continuation(tokens, idx + 1)
                && !te_mo_suggestion_continuation(tokens, idx + 1)
                && te_mo_has_consequence(tokens, idx + 1)
            {
                return Some(cleaned.to_string());
            }
            continue;
        }
        if tok.surface != "も" || idx == 0 {
            continue;
        }
        let te_idx = idx - 1;
        if !te_mo_even_if_host_ok(tokens, te_idx) {
            continue;
        }
        if te_mo_permission_continuation(tokens, idx + 1) {
            continue;
        }
        if te_mo_suggestion_continuation(tokens, idx + 1) {
            continue;
        }
        if !te_mo_has_consequence(tokens, idx + 1) {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

/// Span of 場合 / ばあい starting at `start`; returns index after the span.
fn baai_span_end(tokens: &[AnalyzedToken], start: usize) -> Option<usize> {
    let tok = tokens.get(start)?;
    if tok.surface == "場合" || tok.surface == "ばあい" {
        return Some(start + 1);
    }
    // Shattered ば|あ|い
    if tok.surface == "ば"
        && tokens.get(start + 1).is_some_and(|t| t.surface == "あ")
        && tokens.get(start + 2).is_some_and(|t| t.surface == "い")
    {
        return Some(start + 3);
    }
    None
}

fn baai_particle_ok(surface: &str) -> bool {
    // Exact particles only — never starts_with("に"), which tagged による / によって.
    matches!(surface, "は" | "に" | "には" | "も")
}

/// 〜場合は / 場合に / ばあい — "in the case that".
fn match_baai_wa(cleaned: &str, tokens: &[AnalyzedToken], _plain_text: &str) -> Option<String> {
    for (idx, _) in tokens.iter().enumerate() {
        let Some(end) = baai_span_end(tokens, idx) else {
            continue;
        };
        // Need a host/modifier before 場合 (not sentence-initial bare 場合は).
        if idx == 0 || tokens[idx - 1].pos == "punctuation" {
            continue;
        }
        let Some(part) = tokens.get(end) else {
            continue;
        };
        if baai_particle_ok(&part.surface) {
            return Some(cleaned.to_string());
        }
    }
    None
}

/// 〜と conditional: plain nonpast host + と + result clause (not と思う / という / と一緒 / listing).
fn match_to_conditional(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    _plain_text: &str,
) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "と" {
            continue;
        }
        // Part 2 hope といいです* wins over core と-conditional.
        if to_ii_hope_continuation(tokens, idx + 1) {
            continue;
        }
        if to_conditional_bad_follower(tokens, idx + 1) {
            continue;
        }
        if !to_conditional_has_result_predicate(tokens, idx + 1) {
            continue;
        }
        if !to_conditional_host_ok(cleaned, tokens, idx) {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

/// True when tokens from `after` start a shattered いかが (い|か|が).
fn tara_ikaga_span_end(tokens: &[AnalyzedToken], after: usize) -> Option<usize> {
    let n0 = tokens.get(after)?;
    if n0.surface == "いかが" || n0.surface.starts_with("いかが") {
        return Some(after + 1);
    }
    // Shattered い|か|が (and packed いか|が).
    if n0.surface == "い"
        && tokens.get(after + 1).is_some_and(|t| t.surface == "か")
        && tokens
            .get(after + 2)
            .is_some_and(|t| t.surface == "が" || t.surface.starts_with('が'))
    {
        return Some(after + 3);
    }
    if (n0.surface == "いか" || n0.surface.starts_with("いか"))
        && tokens
            .get(after + 1)
            .is_some_and(|t| t.surface == "が" || t.surface.starts_with('が'))
    {
        return Some(after + 2);
    }
    None
}

/// Skip たらどう / たらいかが only for suggestion forms
/// (どうです / いかがですか / ですか / でしょうか / ？ / 。).
/// Keep hits for 〜たらどうする / 〜たらどうしよう.
fn tara_followed_by_dou_suggestion(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(dou) = tokens.get(after) else {
        return false;
    };
    let ikaga_end = tara_ikaga_span_end(tokens, after);
    let is_ikaga = ikaga_end.is_some();
    let is_dou = dou.surface == "どう" || dou.surface.starts_with("どう");
    if !is_dou && !is_ikaga {
        return false;
    }
    // どうする / どうしよう → real conditional question, not a soft suggestion.
    // いかが does not take する/しよう in the suggestion sense.
    if is_dou {
        for (i, n) in tokens.iter().enumerate().skip(after + 1) {
            if n.pos == "punctuation" {
                break;
            }
            let s = n.surface.as_str();
            if s.starts_with("する") || s.starts_with("しよう") {
                return false;
            }
            if s == "し"
                && let Some(n2) = tokens.get(i + 1)
            {
                let s2 = n2.surface.as_str();
                if s2.starts_with("よう") || s2 == "よ" || s2.starts_with("よる") {
                    return false;
                }
            }
        }
    }
    let after_head = ikaga_end.unwrap_or(after + 1);
    let Some(next) = tokens.get(after_head) else {
        // Bare …たらどう / …たらいかが
        return true;
    };
    if matches!(next.surface.as_str(), "？" | "?" | "。" | "！") {
        return true;
    }
    if next.surface.starts_with("です")
        || next.surface.starts_with("でしょうか")
        || next.surface.starts_with("ですか")
    {
        return true;
    }
    // Split で|す|か / で|しょ|う|か
    if next.surface == "で" || next.surface.starts_with("でし") || next.surface == "です" {
        return true;
    }
    false
}

/// Reject 〜たらしい (らしい hearsay/semblance), including split し|い / し|く / し|かっ.
fn tara_followed_by_rashii(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(n) = tokens.get(after) else {
        return false;
    };
    let s = n.surface.as_str();
    if s.starts_with("らしい")
        || s.starts_with("しい")
        || s.starts_with("しく")
        || s.starts_with("しかっ")
    {
        return true;
    }
    if s == "し" {
        return tokens.get(after + 1).is_some_and(|n2| {
            let s2 = n2.surface.as_str();
            s2.starts_with('い') || s2.starts_with('く') || s2.starts_with("かっ")
        });
    }
    false
}

fn tara_surface_matches(cleaned: &str, surface: &str) -> bool {
    match cleaned {
        "かったら" => surface.ends_with("かったら"),
        "だったら" => surface.ends_with("だったら"),
        "なかったら" => surface.ends_with("なかったら"),
        "だら" => surface.ends_with("だら"),
        "たら" | "〈tara-cond〉" => surface.ends_with("たら") || surface.ends_with("だら"),
        _ => false,
    }
}

/// Split た/だ/なかった/だった/かった + ら (and poorly split き|た|ら).
fn tara_match_split(cleaned: &str, tokens: &[AnalyzedToken], ra_idx: usize) -> Option<String> {
    if cleaned == "〈tara-cond〉" {
        for key in ["なかったら", "だったら", "かったら", "だら", "たら"] {
            if tara_match_split(key, tokens, ra_idx).is_some() {
                return Some(cleaned.to_string());
            }
        }
        return None;
    }
    if ra_idx == 0 || tokens[ra_idx].surface != "ら" {
        return None;
    }
    let prev = &tokens[ra_idx - 1];
    let ps = prev.surface.as_str();

    let ok = match cleaned {
        "なかったら" => ps.ends_with("なかった"),
        "だったら" => ps == "だった" || ps.ends_with("だった"),
        "かったら" => ps.ends_with("かった") && !ps.ends_with("なかった"),
        "だら" => {
            (ps.ends_with('だ') && ps != "だ" && !ps.ends_with("だった"))
                || (ps == "だ"
                    && ra_idx >= 2
                    && matches!(
                        tokens[ra_idx - 2].pos.as_str(),
                        "verb" | "i-adj" | "noun" | "na-adj"
                    ))
        }
        "たら" => {
            if ps == "た" {
                // Standalone た (は|た|ら|く, ぐ|う|た|ら, 来|た|ら / き|た|ら):
                // require a real verb/い-adj stem, kanji fragment, or 来る kana stem
                // (き / く / 来). Reject when ら is still inside a kana word.
                if ra_idx < 2 {
                    false
                } else {
                    let stem = &tokens[ra_idx - 2];
                    let stem_ok = matches!(stem.pos.as_str(), "verb" | "i-adj")
                        || stem.surface.chars().any(is_kanji)
                        || matches!(stem.surface.as_str(), "き" | "く" | "来");
                    let continues_kana_word = tokens.get(ra_idx + 1).is_some_and(|n| {
                        n.pos == "other"
                            && n.surface.chars().count() == 1
                            && n.surface.chars().next().is_some_and(is_kana)
                    });
                    stem_ok && !continues_kana_word
                }
            } else {
                ps.ends_with('た')
                    && !ps.ends_with("だった")
                    && !ps.ends_with("なかった")
                    && !ps.ends_with("かった")
            }
        }
        _ => false,
    };
    if ok { Some(cleaned.to_string()) } else { None }
}

fn tara_should_skip_hit(tokens: &[AnalyzedToken], after: usize) -> bool {
    tara_followed_by_dou_suggestion(tokens, after)
        || tara_followed_by_rashii(tokens, after)
        || ba_ii_like_continuation(tokens, after)
}

/// 〜たら after a real た-form host; reject suggestion たらどう and たらしい.
fn match_tara_conditional(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    _plain_text: &str,
) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.pos.as_str(), "verb" | "i-adj")
            && tara_surface_matches(cleaned, &tok.surface)
        {
            if tara_should_skip_hit(tokens, idx + 1) {
                continue;
            }
            return Some(cleaned.to_string());
        }
        if tok.surface == "ら"
            && let Some(hit) = tara_match_split(cleaned, tokens, idx)
        {
            if tara_should_skip_hit(tokens, idx + 1) {
                continue;
            }
            return Some(hit);
        }
    }
    None
}

fn ba_obligation_continuation(tokens: &[AnalyzedToken], after: usize) -> bool {
    let Some(n) = tokens.get(after) else {
        return false;
    };
    let s = n.surface.as_str();
    s.starts_with("ならな")
        || s.starts_with("なりません")
        || s.starts_with("ならなか")
        || s.starts_with("いけな")
        || s.starts_with("いけませ")
        || matches!(
            s,
            "ならない" | "なりません" | "ならなかった" | "いけない" | "いけません" | "いけなかった"
        )
}

fn ba_surface_matches(cleaned: &str, surface: &str) -> bool {
    match cleaned {
        "すれば" => surface.ends_with("すれば"),
        "くれば" => surface.ends_with("くれば"),
        "あれば" => surface.ends_with("あれば"),
        "よければ" => surface.ends_with("よければ"),
        "ければ" => surface.ends_with("ければ"),
        "れば" => surface.ends_with("れば"),
        // Seed "えば" stands for godan e-stem + ば (書けば / 話せば / 言えば…),
        // not only the literal kana sequence えば.
        "えば" => {
            surface.ends_with("えば")
                || surface.ends_with("けば")
                || surface.ends_with("げば")
                || surface.ends_with("せば")
                || surface.ends_with("ぜば")
                || surface.ends_with("てば")
                || surface.ends_with("でば")
                || surface.ends_with("ねば")
                || surface.ends_with("へば")
                || surface.ends_with("べば")
                || surface.ends_with("めば")
        }
        "〈ba-cond〉" => {
            ba_surface_matches("すれば", surface)
                || ba_surface_matches("くれば", surface)
                || ba_surface_matches("あれば", surface)
                || ba_surface_matches("よければ", surface)
                || ba_surface_matches("ければ", surface)
                || ba_surface_matches("れば", surface)
                || ba_surface_matches("えば", surface)
        }
        _ => false,
    }
}

/// 〜ば conditional — verb/い-adj hosts only; never obligation なければ + ならない/いけない.
/// Also misses part-2 ばいい / ばよかった (more-specific patterns win).
fn match_ba_conditional(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    _plain_text: &str,
) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if !matches!(tok.pos.as_str(), "verb" | "i-adj") {
            continue;
        }
        if !ba_surface_matches(cleaned, &tok.surface) {
            continue;
        }
        if ba_obligation_continuation(tokens, idx + 1)
            || ba_ii_like_continuation(tokens, idx + 1)
            || ba_yokatta_continuation(tokens, idx + 1)
        {
            continue;
        }
        return Some(cleaned.to_string());
    }
    None
}

fn nara_single_kana_other(tok: &AnalyzedToken) -> bool {
    tok.pos == "other"
        && tok.surface.chars().count() == 1
        && tok.surface.chars().next().is_some_and(is_kana)
}

fn nara_host_ok(prev: &AnalyzedToken) -> bool {
    // Never treat object-marking を as a なら host (漢字をならう / 本をならべる).
    if prev.surface == "を" {
        return false;
    }
    matches!(
        prev.pos.as_str(),
        "noun" | "na-adj" | "pronoun" | "verb" | "i-adj" | "auxiliary"
    ) || matches!(prev.surface.as_str(), "の" | "ん")
}

/// 〜なら after a plain host; nouns/na-adj without だ. Reject だなら / bare なら.
fn match_nara_conditional(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    _plain_text: &str,
) -> Option<String> {
    let accept_no = cleaned == "のなら" || cleaned == "〈nara-cond〉";
    let accept_bare = cleaned == "なら" || cleaned == "〈nara-cond〉";
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.surface != "なら" {
            continue;
        }
        // Ungrammatical だなら — do not teach as a hit.
        if idx > 0 && tokens[idx - 1].surface == "だ" {
            continue;
        }
        // さようなら — previous tokens spell さよう.
        if idx >= 3
            && tokens[idx - 3].surface == "さ"
            && tokens[idx - 2].surface == "よ"
            && tokens[idx - 1].surface == "う"
        {
            continue;
        }
        // ならう / ならべる / ならん / ならび — word continues after なら.
        if tokens.get(idx + 1).is_some_and(nara_single_kana_other) {
            continue;
        }
        if accept_no && idx > 0 && tokens[idx - 1].surface == "の" {
            return Some(cleaned.to_string());
        }
        if cleaned == "のなら" {
            continue;
        }
        // cleaned == "なら" / 〈nara-cond〉: need a real host (それなら is fine; bare ならいい is not).
        if !accept_bare {
            continue;
        }
        if idx == 0 {
            continue;
        }
        let prev = &tokens[idx - 1];
        if prev.pos == "punctuation" || !nara_host_ok(prev) {
            continue;
        }
        // Prefer not treating のなら hosts as bare なら when pattern is specifically のなら —
        // 〈nara-cond〉 already returned above for の.
        return Some(cleaned.to_string());
    }
    None
}

fn match_te_hoshii(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_naide = cleaned.starts_with("ないで");
    let want_te = cleaned.starts_with('て');
    let want_de = cleaned.starts_with('で');
    let pat_tail = hoshii_pattern_tail(cleaned)?;
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_hoshii_wish_inflection(&tok.surface) {
            continue;
        }
        let host_idx = idx - 1;
        let Some(te_char) = te_hoshii_host_char(tokens, host_idx) else {
            continue;
        };
        if want_naide && !is_negative_te_de_host(tokens, host_idx) {
            continue;
        }
        if want_te && te_char != 'て' {
            continue;
        }
        if want_de && !want_naide && te_char != 'で' {
            continue;
        }
        if !hoshii_tail_matches(pat_tail, &tok.surface) {
            continue;
        }
        let mut hit = if want_naide {
            format!("ないで{}", tok.surface)
        } else {
            format!("{te_char}{}", tok.surface)
        };
        if cleaned.ends_with("です") && tokens.get(idx + 1).is_some_and(|n| n.surface == "です")
        {
            hit.push_str("です");
        }
        return Some(hit);
    }
    None
}

fn match_hoshii_thing(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let wants_ga = cleaned.starts_with('が');
    for (idx, tok) in tokens.iter().enumerate() {
        if !is_hoshii_wish_inflection(&tok.surface) {
            continue;
        }
        // Precedence: V-てほしい belongs to te-hoshii, not thing-want hoshii.
        if idx > 0 && te_hoshii_host_char(tokens, idx - 1).is_some() {
            continue;
        }
        if wants_ga {
            if idx == 0 || tokens[idx - 1].surface != "が" {
                continue;
            }
            return Some(format!("が{}", tok.surface));
        }
        let pat = cleaned.strip_suffix("です").unwrap_or(cleaned);
        if tok.surface == cleaned
            || tok.surface.starts_with(pat)
            || normalize_grammar_form(&tok.surface) == normalize_grammar_form(cleaned)
        {
            return Some(tok.surface.clone());
        }
    }
    None
}

fn match_itadakemasenka(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    // Seed patterns always end in か / ？ / ? — statements without them are te-kureru.
    let q_mark = cleaned
        .chars()
        .next_back()
        .filter(|c| matches!(c, 'か' | '？' | '?'))?;
    let core: String = cleaned.chars().take(cleaned.chars().count() - 1).collect();
    let want_te = core.starts_with('て');
    let want_de = core.starts_with('で');
    if !want_te && !want_de {
        return None;
    }
    let verb_pat = &core[core.chars().next().unwrap().len_utf8()..];

    if verb_pat.starts_with("いただけ")
        || verb_pat.starts_with("ください")
        || verb_pat.starts_with("もらえ")
    {
        return match_itadake_span(cleaned, tokens, want_te, want_de);
    }

    if !verb_pat.starts_with("くれ") {
        return None;
    }
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_kana_giving_verb_token(tok, "くれる") {
            continue;
        }
        if is_kureru_false_friend(tokens, idx) {
            continue;
        }
        if !(is_te_form_favor_host(tokens, idx - 1, want_te)
            || (want_de && is_te_form_favor_host(tokens, idx - 1, false)))
        {
            continue;
        }
        let te_char = if tokens[idx - 1].surface.ends_with('で') {
            'で'
        } else {
            'て'
        };
        if (want_te && te_char != 'て') || (want_de && te_char != 'で') {
            continue;
        }
        if !giving_conjugation_matches_pattern(tok, verb_pat) && tok.surface != verb_pat {
            continue;
        }
        if tokens
            .get(idx + 1)
            .is_none_or(|n| !n.surface.starts_with(q_mark))
        {
            continue;
        }
        return Some(format!("{te_char}{}{q_mark}", tok.surface));
    }
    None
}

fn match_itadake_span(
    cleaned: &str,
    tokens: &[AnalyzedToken],
    want_te: bool,
    want_de: bool,
) -> Option<String> {
    let pat_norm = normalize_grammar_form(cleaned);
    for i in 0..tokens.len() {
        if tokens[i].pos == "punctuation" {
            continue;
        }
        let mut span = String::new();
        for j in i..(i + 8).min(tokens.len()) {
            let t = &tokens[j];
            if t.pos == "punctuation" {
                break;
            }
            span.push_str(&t.surface);
            let first = &tokens[i];
            // Topic って (この本っていただけませんか) is not a request host.
            if is_topic_quote_tte(tokens, i) || (i > 0 && is_topic_quote_tte(tokens, i - 1)) {
                continue;
            }
            let host_ok = (want_te
                && (first.surface.ends_with('て')
                    || (i > 0 && is_te_form_favor_host(tokens, i - 1, true))))
                || (want_de
                    && (first.surface.ends_with('で')
                        || (i > 0 && is_te_form_favor_host(tokens, i - 1, false))));
            if !host_ok {
                continue;
            }
            let mut candidates = vec![span.clone()];
            if tokens[i].pos == "verb"
                && let Some(suf) =
                    extract_verb_inflection_suffix(&tokens[i].surface, &tokens[i].lemma)
            {
                let rest = &span[tokens[i].surface.len()..];
                candidates.push(format!("{suf}{rest}"));
                for &b in &["て", "で"] {
                    if suf.ends_with(b) {
                        candidates.push(format!("{b}{rest}"));
                    }
                }
            }
            for cand in &candidates {
                if (cand == cleaned || normalize_grammar_form(cand) == pat_norm)
                    && cand.ends_with('か')
                {
                    return Some(cand.clone());
                }
            }
        }
    }
    None
}

fn is_yokatta_surface(surface: &str) -> bool {
    surface.starts_with("よかった") || surface.starts_with("良かった")
}

fn is_i_adj_kute_host(tokens: &[AnalyzedToken], host_idx: usize) -> bool {
    let host = &tokens[host_idx];
    if !(host.surface.ends_with("くて")
        || (host.surface == "て" && host_idx > 0 && tokens[host_idx - 1].surface.ends_with('く')))
    {
        return false;
    }
    if host.pos == "i-adj" {
        return true;
    }
    // 安|く|て or single-token 安くて
    if host.surface.ends_with("くて") {
        return true;
    }
    host_idx > 0
        && (tokens[host_idx - 1].pos == "i-adj"
            || tokens[host_idx - 1].surface.ends_with('く')
            || is_i_adjective_dict_form(&format!(
                "{}い",
                tokens[host_idx - 1].surface.trim_end_matches('く')
            )))
}

fn is_na_adj_de_yokatta_host(tokens: &[AnalyzedToken], host_idx: usize) -> bool {
    // Tag only real な-adjective + で (元気でよかった / 静かでよかった), not plain nouns.
    let host = &tokens[host_idx];
    if !(host.surface.ends_with('で') || host.surface == "で") {
        return false;
    }
    if host.pos == "na-adj" {
        return true;
    }
    if host.surface == "で" && host_idx > 0 {
        return tokens[host_idx - 1].pos == "na-adj"
            || matches!(
                tokens[host_idx - 1].surface.as_str(),
                "元気"
                    | "げんき"
                    | "静か"
                    | "しずか"
                    | "有名"
                    | "ゆうめい"
                    | "便利"
                    | "べんり"
                    | "きれい"
                    | "好き"
                    | "すき"
                    | "嫌い"
                    | "きらい"
                    | "大変"
                    | "たいへん"
                    | "大丈夫"
                    | "だいじょうぶ"
            );
    }
    // Single token 元気で
    let stem = host.surface.trim_end_matches('で');
    matches!(
        stem,
        "元気"
            | "げんき"
            | "静か"
            | "しずか"
            | "有名"
            | "ゆうめい"
            | "便利"
            | "べんり"
            | "きれい"
            | "好き"
            | "すき"
            | "嫌い"
            | "きらい"
            | "大変"
            | "たいへん"
            | "大丈夫"
            | "だいじょうぶ"
    ) || host.pos == "na-adj"
}

fn is_te_yokatta_host_ok(tokens: &[AnalyzedToken], host_idx: usize) -> bool {
    // Reject topic って (映画ってよかった) and 初めてよかった.
    if is_topic_quote_tte(tokens, host_idx) || is_non_verb_te_word(tokens, host_idx) {
        return false;
    }
    // Real verb / onbin / V-ないで te-hosts.
    if is_te_form_favor_host(tokens, host_idx, true)
        || is_te_form_favor_host(tokens, host_idx, false)
    {
        return true;
    }
    // い-adj くて (安くてよかった).
    if is_i_adj_kute_host(tokens, host_idx) {
        return true;
    }
    // な-adj + で only (元気でよかった) — not これで / 電車で / 雨で.
    if is_na_adj_de_yokatta_host(tokens, host_idx) {
        return true;
    }
    // Shattered potential 会|え|て.
    if (tokens[host_idx].surface == "て" || tokens[host_idx].surface.ends_with('て'))
        && host_idx >= 2
        && tokens[host_idx - 1].surface == "え"
        && tokens[host_idx - 2].surface == "会"
    {
        return true;
    }
    false
}

fn match_te_yokatta(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    if cleaned.contains("ありがとう") {
        return match_te_yokatta_arigatou(cleaned, tokens);
    }
    // Decision: い-adj くて + よかった (安くてよかった) is the same "glad" pattern — tag it.
    // な-adj + でよかった (元気でよかった) also tags; plain noun でよかった does not.
    let want_nakute = cleaned.starts_with("なくて");
    let cleaned_norm = cleaned.replace('良', "よ");
    for (idx, tok) in tokens.iter().enumerate() {
        if idx == 0 || !is_yokatta_surface(&tok.surface) {
            continue;
        }
        // Reject てもよかった (permission) — も between て and よかった.
        if tokens[idx - 1].surface == "も" {
            continue;
        }
        let host_idx = idx - 1;
        let host = &tokens[host_idx];
        if want_nakute {
            if !host.surface.ends_with("なくて") {
                continue;
            }
        } else if !is_te_yokatta_host_ok(tokens, host_idx) {
            continue;
        }
        let de_ok = host.surface.ends_with('で') || host.surface == "で";
        let te_char = if de_ok && !host.surface.ends_with("なくて") {
            'で'
        } else {
            'て'
        };
        let yokatta = tok.surface.replace('良', "よ");
        let yokatta_base = yokatta.strip_suffix("です").unwrap_or(&yokatta);
        let with_desu = cleaned.ends_with("です")
            && (tok.surface.ends_with("です")
                || tokens.get(idx + 1).is_some_and(|n| n.surface == "です"));
        let hit = if want_nakute {
            if with_desu {
                format!("なくて{yokatta_base}です")
            } else {
                format!("なくて{yokatta_base}")
            }
        } else if with_desu {
            format!("{te_char}{yokatta_base}です")
        } else {
            format!("{te_char}{yokatta_base}")
        };
        let hit_base = hit.strip_suffix("です").unwrap_or(&hit);
        let pat_base = cleaned_norm.strip_suffix("です").unwrap_or(&cleaned_norm);
        if hit == cleaned_norm || hit_base == pat_base {
            return Some(if cleaned.contains('良') {
                hit.replacen("よかった", "良かった", 1)
            } else {
                hit
            });
        }
    }
    None
}

fn match_te_yokatta_arigatou(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    for (idx, tok) in tokens.iter().enumerate() {
        if idx < 2 || !tok.surface.starts_with("ありがとう") {
            continue;
        }
        let prev = &tokens[idx - 1];
        let kureru_te = matches!(prev.surface.as_str(), "くれて" | "呉れて")
            || (prev.lemma == "くれる" && prev.surface.ends_with('て'));
        if !kureru_te || !prev_is_verb_te_form(tokens, idx - 1) {
            continue;
        }
        let te_char = if tokens[idx - 2].surface.ends_with('で') {
            'で'
        } else {
            'て'
        };
        let kurere = if cleaned.contains('呉') {
            "呉れて"
        } else {
            "くれて"
        };
        let hit = format!("{te_char}{kurere}{}", tok.surface);
        if hit == cleaned
            || hit.starts_with(cleaned.strip_suffix("ございました").unwrap_or(cleaned))
            || cleaned.starts_with(&format!("{te_char}{kurere}ありがとう"))
        {
            return Some(hit);
        }
    }
    None
}

/// い-adjective the lexicon lacks as one token (うれしい → う·れ·し·い) right before `tokens[idx]`.
fn is_shattered_i_adj_before(tokens: &[AnalyzedToken], idx: usize) -> bool {
    if tokens[idx - 1].pos != "other" || tokens[idx - 1].surface != "い" {
        return false;
    }
    let prefix: Vec<char> = tokens[..idx]
        .iter()
        .flat_map(|t| t.surface.chars())
        .collect();
    is_sou_i_adj_full(&prefix)
}

/// Fragments that mean the し belongs to an い-adjective (くるしい / しく), not listing し.
fn is_shi_adjective_tail(next: &AnalyzedToken) -> bool {
    matches!(next.surface.as_str(), "い" | "く" | "ゃ" | "ゅ" | "ょ")
}

/// Match casual contracted 〜てる / 〜でる (て-form + いる → てる).
/// Rejects bare 出る / 照る whose readings are でる / てる.
fn match_contracted_te_iru(cleaned: &str, tokens: &[AnalyzedToken]) -> Option<String> {
    let want_de = cleaned == "でる";
    for (i, tok) in tokens.iter().enumerate() {
        if tok.pos != "verb" {
            continue;
        }

        // Split tokenization: [食べて, る] / [読んで, る] / [出て, る]
        if let Some(next) = tokens.get(i + 1)
            && next.surface == "る"
        {
            let ends_te = tok.surface.ends_with('て');
            let ends_de = tok.surface.ends_with('で') && !tok.surface.ends_with("ないで");
            if (want_de && ends_de) || (!want_de && ends_te) {
                return Some(cleaned.to_string());
            }
            continue;
        }

        // Single-token contraction: 食べてる / 読んでる / 出てる (not dictionary 出る/照る,
        // and not potential forms like 勝てる/持てる/待てる — godan -つ contracts to ってる, never てる).
        if tok.surface == tok.lemma || tok.surface == "出る" || tok.surface == "照る" {
            continue;
        }
        if tok.glosses.iter().any(|g| g.contains("(potential")) {
            continue;
        }
        if !want_de && tok.lemma.ends_with('つ') && !tok.surface.ends_with("ってる") {
            continue;
        }
        let ends_ok = if want_de {
            tok.surface.ends_with("でる")
        } else {
            tok.surface.ends_with("てる")
        };
        if !ends_ok {
            continue;
        }
        if let Some(suffix) = extract_verb_inflection_suffix(&tok.surface, &tok.lemma) {
            let suf_ok = if want_de {
                suffix == "でる" || suffix.ends_with("でる")
            } else {
                suffix == "てる" || suffix.ends_with("てる")
            };
            if suf_ok {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

/// Extract the inflectional kana suffix of an inflected verb relative to its lemma.
/// Example: `("食べて", "食べる")` -> `Some("て")`,
///          `("行かなければ", "行く")` -> `Some("かなければ")`,
///          `("して", "する")` -> `Some("て")`.
fn extract_verb_inflection_suffix<'a>(surface: &'a str, lemma: &str) -> Option<&'a str> {
    if surface == lemma {
        return None;
    }
    if lemma == "する" {
        for &suf in &[
            "しなければ",
            "しませんでした",
            "しません",
            "しました",
            "します",
            "しなかった",
            "しない",
            "したかった",
            "したくない",
            "したい",
            "して",
            "した",
        ] {
            if surface == suf {
                // For して/した, return "て"/"た" so して + いる matches ている!
                return Some(suf.strip_prefix('し').unwrap_or(suf));
            }
        }
        return Some(surface);
    }

    let mut s_chars = surface.char_indices().peekable();
    let mut l_chars = lemma.chars().peekable();
    let mut common_byte = 0usize;

    while let (Some(&(idx, sc)), Some(&lc)) = (s_chars.peek(), l_chars.peek()) {
        if sc == lc {
            common_byte = idx + sc.len_utf8();
            s_chars.next();
            l_chars.next();
        } else {
            break;
        }
    }

    if common_byte < surface.len() {
        Some(&surface[common_byte..])
    } else {
        None
    }
}

// ============================================================================
// Character Classification & Okurigana-Aware Ruby Formatter
// ============================================================================

fn is_kanji(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c) || c == '々'
}

fn is_hiragana(c: char) -> bool {
    ('\u{3040}'..='\u{309F}').contains(&c)
}

fn is_katakana(c: char) -> bool {
    ('\u{30A0}'..='\u{30FF}').contains(&c)
}

fn is_kana(c: char) -> bool {
    is_hiragana(c) || is_katakana(c)
}

fn is_digit_char(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

fn is_jp_punctuation(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '。' | '、'
                | '！'
                | '？'
                | '「'
                | '」'
                | '『'
                | '』'
                | '（'
                | '）'
                | '・'
                | '…'
                | '〜'
                | '～'
                | '：'
                | '；'
                | '【'
                | '】'
                | '《'
                | '》'
                | '〈'
                | '〉'
                | '—'
                | '―'
                | '.'
                | ','
                | '!'
                | '?'
                | '('
                | ')'
                | '['
                | ']'
                | ':'
                | ';'
                | '"'
                | '\''
                | '/'
                | '　'
        )
}

/// True when byte offset `abs` is at a text/token boundary (sentence start,
/// punctuation, non-hiragana, or hiragana particle), not mid-word hiragana
/// (e.g. ん+なにか inside みんなにか…).
fn is_kana_boundary_at(text: &str, abs: usize) -> bool {
    if abs == 0 {
        return true;
    }
    let before = text[..abs].chars().next_back().unwrap_or('\0');
    is_jp_punctuation(before)
        || matches!(
            before,
            'は' | 'が' | 'を' | 'も' | 'に' | 'へ' | 'で' | 'と' | 'や' | 'の'
        )
        || !is_hiragana(before)
}

/// True when `phrase` occurs at a text/token boundary and satisfies `accept(abs)`.
fn kana_phrase_at_boundary_with<F>(text: &str, phrase: &str, mut accept: F) -> bool
where
    F: FnMut(usize) -> bool,
{
    if phrase.is_empty() {
        return false;
    }
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find(phrase) {
        let abs = search_from + rel;
        if is_kana_boundary_at(text, abs) && accept(abs) {
            return true;
        }
        let step = phrase.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        search_from = abs + step;
    }
    false
}

/// True when `phrase` occurs at a text/token boundary (sentence start, punctuation,
/// space, or particle), not mid-word hiragana (e.g. ん+なにか inside みんなにか…).
fn kana_phrase_at_boundary(text: &str, phrase: &str) -> bool {
    kana_phrase_at_boundary_with(text, phrase, |_| true)
}

/// Kana nouns ending in な that commonly take に+か/も; a particle-boundary
/// `なにか`/`なにも` match inside them is 〜に…, not indefinite 何*.
/// Keep only safe stems — do not list はな (breaks topic は + なに*).
const NANI_KANA_FALSE_STEMS: &[&str] = &["おとな", "ひらがな"];

/// Char-safe: `abs` is a char boundary from `find`. True when the match is
/// really `<stem ending in な> + に…` rather than indefinite なに*.
fn kana_nani_false_stem_at(text: &str, abs: usize, phrase: &str) -> bool {
    for stem in NANI_KANA_FALSE_STEMS {
        let Some(prefix) = stem.strip_suffix('な') else {
            continue;
        };
        if text[..abs].ends_with(prefix) && text[abs..].starts_with(phrase) {
            return true;
        }
    }
    false
}

/// Kana-fallback なにか / なにも: boundary match, deny-list stems, per-occurrence なにもかも exclusion.
fn kana_nani_phrase_at_boundary(text: &str, phrase: &str) -> bool {
    kana_phrase_at_boundary_with(text, phrase, |abs| {
        let is_nanimo_kamo = phrase == "なにも" && text[abs..].starts_with("なにもかも");
        !is_nanimo_kamo && !kana_nani_false_stem_at(text, abs, phrase)
    })
}

fn kana_char_to_hiragana(c: char) -> char {
    if ('\u{30A1}'..='\u{30F6}').contains(&c) {
        char::from_u32(c as u32 - 0x60).unwrap_or(c)
    } else {
        c
    }
}

fn katakana_to_hiragana(s: &str) -> String {
    s.chars().map(kana_char_to_hiragana).collect()
}

/// Format okurigana-aware `[漢字|かんじ]` ruby markup.
///
/// Examples:
/// - `("食べる", "たべる")` -> `"[食|た]べる"`
/// - `("新聞", "しんぶん")` -> `"[新聞|しんぶん]"`
/// - `("少しずつ", "すこしずつ")` -> `"[少|すこ]しずつ"`
/// - `("お茶", "おちゃ")` -> `"お[茶|ちゃ]"`
/// - `("乗り換え", "のりかえ")` -> `"[乗|の]り[換|か]え"`
/// - `("美しい", "うつくしい")` -> `"[美|うつく]しい"`
fn format_ruby(surface: &str, reading: &str) -> String {
    if reading.is_empty() || !surface.chars().any(is_kanji) {
        return surface.to_string();
    }

    let s_chars: Vec<char> = surface.chars().collect();
    let r_chars: Vec<char> = reading.chars().map(kana_char_to_hiragana).collect();

    // Peel matching leading kana (e.g., お in お茶 / お菓子)
    let mut s_start = 0usize;
    let mut r_start = 0usize;
    while s_start < s_chars.len()
        && r_start < r_chars.len()
        && is_kana(s_chars[s_start])
        && kana_char_to_hiragana(s_chars[s_start]) == r_chars[r_start]
    {
        s_start += 1;
        r_start += 1;
    }

    // Peel matching trailing kana (okurigana, e.g., べる in 食べる, しずつ in 少しずつ)
    let mut s_end = s_chars.len();
    let mut r_end = r_chars.len();
    while s_end > s_start
        && r_end > r_start
        && is_kana(s_chars[s_end - 1])
        && kana_char_to_hiragana(s_chars[s_end - 1]) == r_chars[r_end - 1]
    {
        let remaining_kanji = s_chars[s_start..s_end - 1]
            .iter()
            .filter(|&&c| is_kanji(c))
            .count();
        if r_end - 1 - r_start < remaining_kanji.max(1) {
            break;
        }
        s_end -= 1;
        r_end -= 1;
    }

    let prefix: String = s_chars[..s_start].iter().collect();
    let suffix: String = s_chars[s_end..].iter().collect();
    let mid_s = &s_chars[s_start..s_end];
    let mid_r = &r_chars[r_start..r_end];

    if mid_s.is_empty() || mid_r.is_empty() {
        return format!("[{surface}|{reading}]");
    }

    // Handle internal kana between kanji blocks (e.g., 乗り換 / のりか -> [乗|の]り[換|か])
    if mid_s.iter().any(|&c| is_kana(c))
        && let Some(split_mid) = format_internal_kana_ruby(mid_s, mid_r)
    {
        return format!("{prefix}{split_mid}{suffix}");
    }

    let mid_s_str: String = mid_s.iter().collect();
    let mid_r_str: String = mid_r.iter().collect();
    format!("{prefix}[{mid_s_str}|{mid_r_str}]{suffix}")
}

fn format_internal_kana_ruby(mid_s: &[char], mid_r: &[char]) -> Option<String> {
    // Split mid_s into alternating (is_kana, slice) segments
    let mut segments: Vec<(bool, Vec<char>)> = Vec::new();
    for &ch in mid_s {
        let ch_is_kana = is_kana(ch);
        if let Some(last) = segments.last_mut()
            && last.0 == ch_is_kana
        {
            last.1.push(ch);
            continue;
        }
        segments.push((ch_is_kana, vec![ch]));
    }

    // Only attempt alignment when we have at least Kanji + Kana + Kanji
    if segments.len() < 3 {
        return None;
    }

    let mut out = String::new();
    let mut r_pos = 0usize;

    let mut seg_idx = 0usize;
    while seg_idx < segments.len() {
        let (seg_is_kana, ref chars) = segments[seg_idx];
        if seg_is_kana {
            let kana_hira: Vec<char> = chars.iter().map(|&c| kana_char_to_hiragana(c)).collect();
            if r_pos + kana_hira.len() > mid_r.len()
                || mid_r[r_pos..r_pos + kana_hira.len()] != kana_hira[..]
            {
                return None;
            }
            for &c in chars {
                out.push(c);
            }
            r_pos += kana_hira.len();
            seg_idx += 1;
        } else if seg_idx + 1 < segments.len() {
            // Look ahead to the next kana separator
            let next_kana: Vec<char> = segments[seg_idx + 1]
                .1
                .iter()
                .map(|&c| kana_char_to_hiragana(c))
                .collect();
            let remaining_min_tail: usize = segments[seg_idx + 2..]
                .iter()
                .map(|(_, v)| v.len().min(1))
                .sum();

            let search_start = r_pos + 1;
            let search_end = mid_r
                .len()
                .saturating_sub(next_kana.len() + remaining_min_tail);
            if search_start > search_end {
                return None;
            }

            let found = (search_start..=search_end)
                .find(|&pos| mid_r[pos..pos + next_kana.len()] == next_kana[..])?;

            let kanji_str: String = chars.iter().collect();
            let reading_str: String = mid_r[r_pos..found].iter().collect();
            out.push_str(&format!("[{kanji_str}|{reading_str}]"));
            r_pos = found;
            seg_idx += 1;
        } else {
            // Final kanji segment consumes the rest of mid_r
            if r_pos >= mid_r.len() {
                return None;
            }
            let kanji_str: String = chars.iter().collect();
            let reading_str: String = mid_r[r_pos..].iter().collect();
            out.push_str(&format!("[{kanji_str}|{reading_str}]"));
            r_pos = mid_r.len();
            seg_idx += 1;
        }
    }

    if r_pos == mid_r.len() {
        Some(out)
    } else {
        None
    }
}

// ============================================================================
// Token Builders & WaniKani Enrichment
// ============================================================================

fn enrich_wanikani(surface: &str, lemma: &str, wk: &WkSubjectLookup) -> (Option<i32>, bool) {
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

fn build_lex_token(
    surface: &str,
    lemma: &str,
    reading: &str,
    entry: &LexEntry,
    conj_label: Option<&'static str>,
    wk: &WkSubjectLookup,
) -> AnalyzedToken {
    let pos = entry.kind.pos_str();
    let mut glosses: Vec<String> = entry.glosses.iter().map(|s| (*s).to_string()).collect();
    if let Some(label) = conj_label {
        glosses.push(format!("({label})"));
    }

    let ruby = format_ruby(surface, reading);
    let (wk_level, wk_known) = enrich_wanikani(surface, lemma, wk);
    let has_kanji = surface.chars().any(is_kanji);
    let is_content_word = pos != "punctuation"
        && (!glosses.is_empty()
            || has_kanji
            || matches!(
                pos,
                "noun" | "verb" | "i-adj" | "na-adj" | "adverb" | "expression" | "pronoun"
            ));

    AnalyzedToken {
        surface: surface.to_string(),
        lemma: lemma.to_string(),
        reading: reading.to_string(),
        pos: pos.to_string(),
        glosses,
        jlpt: entry.jlpt.map(str::to_string),
        ruby,
        wk_level,
        wk_known,
        is_content_word,
    }
}

fn build_plain_token(
    surface: &str,
    reading: &str,
    pos: &str,
    is_content_word: bool,
    wk: &WkSubjectLookup,
) -> AnalyzedToken {
    let (wk_level, wk_known) = enrich_wanikani(surface, surface, wk);
    AnalyzedToken {
        surface: surface.to_string(),
        lemma: surface.to_string(),
        reading: reading.to_string(),
        pos: pos.to_string(),
        glosses: Vec::new(),
        jlpt: None,
        ruby: surface.to_string(),
        wk_level,
        wk_known,
        is_content_word,
    }
}

fn has_known_prefix(rest: &str, lex: &LexiconIndex) -> bool {
    let offsets: Vec<usize> = rest
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(rest.len()))
        .collect();
    let count = offsets.len().saturating_sub(1);
    let max_check = count.min(8);
    for len in (2..=max_check).rev() {
        let slice = &rest[..offsets[len]];
        if lex.by_surface.contains_key(slice) {
            return true;
        }
    }
    false
}

// ============================================================================
// Morphological Deconjugation Engine
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordKind {
    Noun,
    SuruNoun,
    Godan,
    Ichidan,
    SuruVerb,
    KuruVerb,
    IAdj,
    NaAdj,
    Adverb,
    Particle,
    Auxiliary,
    Conjunction,
    Expression,
    Pronoun,
    Number,
}

impl WordKind {
    fn pos_str(self) -> &'static str {
        match self {
            WordKind::Noun | WordKind::SuruNoun => "noun",
            WordKind::Godan | WordKind::Ichidan | WordKind::SuruVerb | WordKind::KuruVerb => "verb",
            WordKind::IAdj => "i-adj",
            WordKind::NaAdj => "na-adj",
            WordKind::Adverb => "adverb",
            WordKind::Particle => "particle",
            WordKind::Auxiliary => "auxiliary",
            WordKind::Conjunction => "conjunction",
            WordKind::Expression => "expression",
            WordKind::Pronoun => "pronoun",
            WordKind::Number => "number",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetClass {
    Godan,
    Ichidan,
    Suru,
    Kuru,
    IAdj,
    NaAdj,
}

impl TargetClass {
    fn matches(self, kind: WordKind) -> bool {
        match self {
            TargetClass::Godan => kind == WordKind::Godan,
            TargetClass::Ichidan => kind == WordKind::Ichidan,
            TargetClass::Suru => kind == WordKind::SuruVerb,
            TargetClass::Kuru => kind == WordKind::KuruVerb,
            TargetClass::IAdj => kind == WordKind::IAdj,
            TargetClass::NaAdj => kind == WordKind::NaAdj,
        }
    }
}

struct DeconjMatch {
    entry: &'static LexEntry,
    label: &'static str,
    derived_reading: String,
}

fn is_suru_noun(surface: &str, lex: &LexiconIndex) -> bool {
    lex.by_surface
        .get(surface)
        .is_some_and(|entries| entries.iter().any(|e| e.kind == WordKind::SuruNoun))
}

/// True when `surface` is an い-adjective dictionary form in the embedded JMdict-core
/// lexicon (kanji `surface` or kana `reading`). Used by SRS grading to hard-fail
/// ungrammatical い-adj + でした/だ without blocking nouns/な-adj that end in い.
pub fn is_i_adjective_dict_form(surface: &str) -> bool {
    if surface.is_empty() {
        return false;
    }
    let lex = lexicon();
    if lex
        .by_surface
        .get(surface)
        .is_some_and(|entries| entries.iter().any(|e| e.kind == WordKind::IAdj))
    {
        return true;
    }
    EMBEDDED_LEXICON
        .iter()
        .any(|e| e.kind == WordKind::IAdj && e.reading == surface)
}

fn lexicon_has_kind(surface: &str, kind: WordKind) -> bool {
    if surface.is_empty() {
        return false;
    }
    let lex = lexicon();
    if lex
        .by_surface
        .get(surface)
        .is_some_and(|entries| entries.iter().any(|e| e.kind == kind))
    {
        return true;
    }
    EMBEDDED_LEXICON
        .iter()
        .any(|e| e.kind == kind && e.reading == surface)
}

fn lexicon_has_surface(surface: &str) -> bool {
    !surface.is_empty() && lexicon().by_surface.contains_key(surface)
}

/// True when `surface` (kanji surface or kana reading) is a な-adjective stem in the
/// embedded lexicon. Unlike `is_non_i_adj_word`, plain nouns do not qualify.
pub fn is_na_adjective_dict(surface: &str) -> bool {
    lexicon_has_kind(surface, WordKind::NaAdj)
}

/// True when `surface` is an ichidan verb dictionary form (kanji or kana reading).
pub fn is_ichidan_verb_dict(surface: &str) -> bool {
    lexicon_has_kind(surface, WordKind::Ichidan)
}

/// True when `surface` is a godan verb dictionary form (kanji or kana reading).
pub fn is_godan_verb_dict(surface: &str) -> bool {
    lexicon_has_kind(surface, WordKind::Godan)
}

/// True when `surface` (kanji surface or kana reading) appears in the embedded
/// lexicon as a nominal, adverbial, particle, pronoun, or な-adjective word
/// (used by SRS grading to avoid treating words like くらい/あんない/だいたい as い-adj).
pub fn is_non_i_adj_word(surface: &str) -> bool {
    if surface.is_empty() {
        return false;
    }
    let is_non_iadj = |kind: WordKind| {
        matches!(
            kind,
            WordKind::Noun
                | WordKind::SuruNoun
                | WordKind::NaAdj
                | WordKind::Adverb
                | WordKind::Particle
                | WordKind::Pronoun
        )
    };
    let lex = lexicon();
    if lex
        .by_surface
        .get(surface)
        .is_some_and(|entries| entries.iter().any(|e| is_non_iadj(e.kind)))
    {
        return true;
    }
    EMBEDDED_LEXICON
        .iter()
        .any(|e| is_non_iadj(e.kind) && e.reading == surface)
}

fn is_in_lexicon_with_class(lemma: &str, cls: TargetClass, lex: &LexiconIndex) -> bool {
    lex.by_surface
        .get(lemma)
        .is_some_and(|entries| entries.iter().any(|e| cls.matches(e.kind)))
}

fn find_lex_entry_with_class(
    lemma: &str,
    cls: TargetClass,
    lex: &LexiconIndex,
) -> Option<&'static LexEntry> {
    lex.by_surface
        .get(lemma)?
        .iter()
        .copied()
        .find(|e| cls.matches(e.kind))
}

/// Attempt to deconjugate a candidate substring during morphological segmentation.
fn deconjugate_for_segmenter(
    surface: &str,
    next_text: &str,
    lex: &LexiconIndex,
) -> Option<DeconjMatch> {
    // 1. Direct single-step inflections
    let step1 = generate_single_step_candidates(surface);
    for (lemma, label, cls) in &step1 {
        if let Some(entry) = find_lex_entry_with_class(lemma, *cls, lex) {
            let derived_reading = derive_inflected_reading(surface, entry.surface, entry.reading);
            return Some(DeconjMatch {
                entry,
                label,
                derived_reading,
            });
        }
    }

    // 2. Two-step voice chains (potential/passive/causative + outer inflection)
    //    e.g., 読めなかった -> 読める -> 読む, 行われた -> 行われる -> 行う
    for (mid, label1, mid_cls) in &step1 {
        if *mid_cls != TargetClass::Ichidan {
            continue;
        }
        for (lemma2, label2, cls2) in generate_secondary_voice_candidates(mid) {
            if let Some(entry) = find_lex_entry_with_class(&lemma2, cls2, lex) {
                let derived_reading =
                    derive_inflected_reading(surface, entry.surface, entry.reading);
                return Some(DeconjMatch {
                    entry,
                    label: combine_voice_label(label2, label1),
                    derived_reading,
                });
            }
        }
    }

    // 3. Bare masu-stem ONLY when containing kanji (>= 2 chars) AND followed by a stem-attaching suffix
    if surface.chars().count() >= 2
        && surface.chars().any(is_kanji)
        && is_masu_stem_follower(next_text)
    {
        for (lemma, cls) in generate_masu_stem_candidates(surface) {
            if let Some(entry) = find_lex_entry_with_class(&lemma, cls, lex) {
                let derived_reading =
                    derive_inflected_reading(surface, entry.surface, entry.reading);
                return Some(DeconjMatch {
                    entry,
                    label: "masu-stem",
                    derived_reading,
                });
            }
        }
    }

    None
}

fn is_masu_stem_follower(next_text: &str) -> bool {
    const FOLLOWERS: &[&str] = &[
        "ながら",
        "やすい",
        "にくい",
        "すぎる",
        "すぎ",
        "方",
        "そう",
        "なさい",
        "始める",
        "始め",
        "終わる",
        "終わ",
        "続ける",
        "続け",
        "合う",
        "合",
    ];
    FOLLOWERS.iter().any(|&f| next_text.starts_with(f))
}

fn generate_masu_stem_candidates(surface: &str) -> Vec<(String, TargetClass)> {
    let mut out = Vec::new();
    // Godan i-stem -> u-ending
    const I_TO_U: &[(char, char)] = &[
        ('い', 'う'),
        ('き', 'く'),
        ('ぎ', 'ぐ'),
        ('し', 'す'),
        ('ち', 'つ'),
        ('に', 'ぬ'),
        ('び', 'ぶ'),
        ('み', 'む'),
        ('り', 'る'),
    ];
    if let Some(last) = surface.chars().last() {
        let prefix = &surface[..surface.len() - last.len_utf8()];
        for &(i_ch, u_ch) in I_TO_U {
            if last == i_ch && !prefix.is_empty() {
                out.push((format!("{prefix}{u_ch}"), TargetClass::Godan));
            }
        }
    }
    // Ichidan stem + る
    out.push((format!("{surface}る"), TargetClass::Ichidan));
    out
}

/// Generate single-step verb & i-adjective deconjugation candidates.
fn generate_single_step_candidates(surface: &str) -> Vec<(String, &'static str, TargetClass)> {
    let mut out = Vec::new();

    // --- Irregular する ---
    const SURU_FORMS: &[(&str, &str)] = &[
        ("しませんでした", "polite-negative-past"),
        ("しません", "polite-negative"),
        ("しました", "polite-past"),
        ("します", "polite"),
        ("しましょう", "polite-volitional"),
        ("しなければ", "negative-conditional"),
        ("しなくて", "negative-te"),
        ("しなかった", "negative-past"),
        ("しない", "negative"),
        ("したくなかった", "desiderative-negative-past"),
        ("したかった", "desiderative-past"),
        ("したくない", "desiderative-negative"),
        ("したい", "desiderative"),
        ("したら", "conditional-tara"),
        ("して", "te-form"),
        ("した", "past"),
        ("しよう", "volitional"),
        ("すれば", "conditional"),
        ("される", "passive"),
        ("させる", "causative"),
        ("せずに", "negative-literary"),
        ("せず", "negative-literary"),
    ];
    for &(form, label) in SURU_FORMS {
        if surface == form {
            out.push(("する".to_string(), label, TargetClass::Suru));
        }
    }

    // --- Irregular 来る / くる ---
    const KURU_KANJI_FORMS: &[(&str, &str)] = &[
        ("来ませんでした", "polite-negative-past"),
        ("来ません", "polite-negative"),
        ("来ました", "polite-past"),
        ("来ます", "polite"),
        ("来ましょう", "polite-volitional"),
        ("来なければ", "negative-conditional"),
        ("来なくて", "negative-te"),
        ("来なかった", "negative-past"),
        ("来ない", "negative"),
        ("来たくなかった", "desiderative-negative-past"),
        ("来たかった", "desiderative-past"),
        ("来たくない", "desiderative-negative"),
        ("来たい", "desiderative"),
        ("来たら", "conditional-tara"),
        ("来て", "te-form"),
        ("来た", "past"),
        ("来よう", "volitional"),
        ("来れば", "conditional"),
        ("来られる", "potential/passive"),
        ("来させる", "causative"),
    ];
    for &(form, label) in KURU_KANJI_FORMS {
        if surface == form {
            out.push(("来る".to_string(), label, TargetClass::Kuru));
        }
    }

    const KURU_KANA_FORMS: &[(&str, &str)] = &[
        ("きませんでした", "polite-negative-past"),
        ("きません", "polite-negative"),
        ("きました", "polite-past"),
        ("きます", "polite"),
        ("こなければ", "negative-conditional"),
        ("こなかった", "negative-past"),
        ("こない", "negative"),
        ("こよう", "volitional"),
        ("くれば", "conditional"),
        ("こられる", "potential/passive"),
    ];
    for &(form, label) in KURU_KANA_FORMS {
        if surface == form {
            out.push(("くる".to_string(), label, TargetClass::Kuru));
        }
    }

    // --- Irregular いい / 良い ---
    const II_FORMS: &[(&str, &str, &str)] = &[
        ("よくなかった", "いい", "negative-past"),
        ("よくなければ", "いい", "negative-conditional"),
        ("よくなくて", "いい", "negative-te"),
        ("よくない", "いい", "negative"),
        ("よかったら", "いい", "conditional-tara"),
        ("よかった", "いい", "past"),
        ("よければ", "いい", "conditional"),
        ("よくて", "いい", "te-form"),
        ("良くなかった", "良い", "negative-past"),
        ("良くなければ", "良い", "negative-conditional"),
        ("良くなくて", "良い", "negative-te"),
        ("良くない", "良い", "negative"),
        ("良かったら", "良い", "conditional-tara"),
        ("良かった", "良い", "past"),
        ("良ければ", "良い", "conditional"),
        ("良くて", "良い", "te-form"),
    ];
    for &(form, lemma, label) in II_FORMS {
        if surface == form {
            out.push((lemma.to_string(), label, TargetClass::IAdj));
        }
    }

    // --- Irregular 行く te/ta/tara exception ---
    for &(form, lemma, label) in &[
        ("行って", "行く", "te-form"),
        ("行った", "行く", "past"),
        ("行ったら", "行く", "conditional-tara"),
        ("いって", "いく", "te-form"),
        ("いった", "いく", "past"),
        ("いったら", "いく", "conditional-tara"),
    ] {
        if surface == form {
            out.push((lemma.to_string(), label, TargetClass::Godan));
        }
    }

    // --- Godan verb inflections ---
    // 1) Polite & desiderative (i-stem + suffix)
    const GODAN_I_SUFFIXES: &[(&str, &str)] = &[
        ("ませんでした", "polite-negative-past"),
        ("ません", "polite-negative"),
        ("ました", "polite-past"),
        ("ます", "polite"),
        ("ましょう", "polite-volitional"),
        ("たくなかった", "desiderative-negative-past"),
        ("たかった", "desiderative-past"),
        ("たくない", "desiderative-negative"),
        ("たい", "desiderative"),
    ];
    const I_TO_U: &[(char, char)] = &[
        ('い', 'う'),
        ('き', 'く'),
        ('ぎ', 'ぐ'),
        ('し', 'す'),
        ('ち', 'つ'),
        ('に', 'ぬ'),
        ('び', 'ぶ'),
        ('み', 'む'),
        ('り', 'る'),
    ];
    for &(suffix, label) in GODAN_I_SUFFIXES {
        if let Some(stem_with_i) = surface.strip_suffix(suffix)
            && let Some(last) = stem_with_i.chars().last()
        {
            let stem = &stem_with_i[..stem_with_i.len() - last.len_utf8()];
            if !stem.is_empty() {
                for &(i_ch, u_ch) in I_TO_U {
                    if last == i_ch {
                        out.push((format!("{stem}{u_ch}"), label, TargetClass::Godan));
                    }
                }
            }
        }
    }

    // 2) Negative, passive, causative (a-stem + suffix)
    const GODAN_A_SUFFIXES: &[(&str, &str)] = &[
        ("なければ", "negative-conditional"),
        ("なくて", "negative-te"),
        ("なかった", "negative-past"),
        ("ない", "negative"),
        ("ずに", "negative-literary"),
        ("ず", "negative-literary"),
        ("れる", "passive"),
        ("せる", "causative"),
    ];
    const A_TO_U: &[(char, char)] = &[
        ('わ', 'う'),
        ('か', 'く'),
        ('が', 'ぐ'),
        ('さ', 'す'),
        ('た', 'つ'),
        ('な', 'ぬ'),
        ('ば', 'ぶ'),
        ('ま', 'む'),
        ('ら', 'る'),
    ];
    for &(suffix, label) in GODAN_A_SUFFIXES {
        if let Some(stem_with_a) = surface.strip_suffix(suffix)
            && let Some(last) = stem_with_a.chars().last()
        {
            let stem = &stem_with_a[..stem_with_a.len() - last.len_utf8()];
            if !stem.is_empty() {
                for &(a_ch, u_ch) in A_TO_U {
                    if last == a_ch {
                        out.push((format!("{stem}{u_ch}"), label, TargetClass::Godan));
                    }
                }
            }
        }
    }

    // 3) Potential (e-stem + る) & Conditional (e-stem + ば)
    const E_TO_U: &[(char, char)] = &[
        ('え', 'う'),
        ('け', 'く'),
        ('げ', 'ぐ'),
        ('せ', 'す'),
        ('て', 'つ'),
        ('ね', 'ぬ'),
        ('べ', 'ぶ'),
        ('め', 'む'),
        ('れ', 'る'),
    ];
    for &(suffix, label) in &[("る", "potential"), ("ば", "conditional")] {
        if let Some(stem_with_e) = surface.strip_suffix(suffix)
            && let Some(last) = stem_with_e.chars().last()
        {
            let stem = &stem_with_e[..stem_with_e.len() - last.len_utf8()];
            if !stem.is_empty() {
                for &(e_ch, u_ch) in E_TO_U {
                    if last == e_ch {
                        out.push((format!("{stem}{u_ch}"), label, TargetClass::Godan));
                    }
                }
            }
        }
    }

    // 4) Volitional (o-stem + う)
    const O_TO_U: &[(char, char)] = &[
        ('お', 'う'),
        ('こ', 'く'),
        ('ご', 'ぐ'),
        ('そ', 'す'),
        ('と', 'つ'),
        ('の', 'ぬ'),
        ('ぼ', 'ぶ'),
        ('も', 'む'),
        ('ろ', 'る'),
    ];
    if let Some(stem_with_o) = surface.strip_suffix('う')
        && let Some(last) = stem_with_o.chars().last()
    {
        let stem = &stem_with_o[..stem_with_o.len() - last.len_utf8()];
        if !stem.is_empty() {
            for &(o_ch, u_ch) in O_TO_U {
                if last == o_ch {
                    out.push((format!("{stem}{u_ch}"), "volitional", TargetClass::Godan));
                }
            }
        }
    }

    // 5) Te-form / Ta-form / Tara-form (Godan euphonic changes)
    const GODAN_TETA: &[(&str, &[char], &str)] = &[
        ("ったら", &['る', 'う', 'つ'], "conditional-tara"),
        ("って", &['る', 'う', 'つ'], "te-form"),
        ("った", &['る', 'う', 'つ'], "past"),
        ("いたら", &['く'], "conditional-tara"),
        ("いて", &['く'], "te-form"),
        ("いた", &['く'], "past"),
        ("いだら", &['ぐ'], "conditional-tara"),
        ("いで", &['ぐ'], "te-form"),
        ("いだ", &['ぐ'], "past"),
        ("したら", &['す'], "conditional-tara"),
        ("して", &['す'], "te-form"),
        ("した", &['す'], "past"),
        ("んだら", &['む', 'ぶ', 'ぬ'], "conditional-tara"),
        ("んで", &['む', 'ぶ', 'ぬ'], "te-form"),
        ("んだ", &['む', 'ぶ', 'ぬ'], "past"),
    ];
    for &(suffix, endings, label) in GODAN_TETA {
        if let Some(stem) = surface.strip_suffix(suffix)
            && !stem.is_empty()
        {
            for &end_ch in endings {
                out.push((format!("{stem}{end_ch}"), label, TargetClass::Godan));
            }
        }
    }

    // --- Ichidan verb inflections (stem + suffix -> stem + る) ---
    const ICHIDAN_SUFFIXES: &[(&str, &str)] = &[
        ("ませんでした", "polite-negative-past"),
        ("ません", "polite-negative"),
        ("ました", "polite-past"),
        ("ます", "polite"),
        ("ましょう", "polite-volitional"),
        ("なければ", "negative-conditional"),
        ("なくて", "negative-te"),
        ("なかった", "negative-past"),
        ("ない", "negative"),
        ("たくなかった", "desiderative-negative-past"),
        ("たかった", "desiderative-past"),
        ("たくない", "desiderative-negative"),
        ("たい", "desiderative"),
        ("られる", "potential/passive"),
        ("させる", "causative"),
        ("れる", "potential-casual"),
        ("よう", "volitional"),
        ("れば", "conditional"),
        ("たら", "conditional-tara"),
        ("ずに", "negative-literary"),
        ("ず", "negative-literary"),
        ("て", "te-form"),
        ("た", "past"),
        ("ろ", "imperative"),
    ];
    for &(suffix, label) in ICHIDAN_SUFFIXES {
        if let Some(stem) = surface.strip_suffix(suffix)
            && !stem.is_empty()
        {
            out.push((format!("{stem}る"), label, TargetClass::Ichidan));
        }
    }

    // --- い-Adjective inflections (stem + suffix -> stem + い) ---
    const IADJ_SUFFIXES: &[(&str, &str)] = &[
        ("くなかった", "negative-past"),
        ("くなければ", "negative-conditional"),
        ("くなくて", "negative-te"),
        ("くない", "negative"),
        ("かったら", "conditional-tara"),
        ("かった", "past"),
        ("ければ", "conditional"),
        ("くて", "te-form"),
        ("く", "adverbial"),
    ];
    for &(suffix, label) in IADJ_SUFFIXES {
        if let Some(stem) = surface.strip_suffix(suffix)
            && !stem.is_empty()
            // Guard against 1-char pure kana stems producing spurious い-adjs for く
            && (suffix != "く" || stem.chars().any(is_kanji))
        {
            out.push((format!("{stem}い"), label, TargetClass::IAdj));
        }
    }

    out
}

/// Secondary voice deinflection for ichidan-shaped potential/passive/causative stems.
/// Example: `"読める"` -> `"読む"`, `"行われる"` -> `"行う"`, `"食べさせる"` -> `"食べる"`.
fn generate_secondary_voice_candidates(mid: &str) -> Vec<(String, &'static str, TargetClass)> {
    let mut out = Vec::new();

    // Irregular suru/kuru voice stems
    if mid == "される" {
        out.push(("する".to_string(), "passive", TargetClass::Suru));
    } else if mid == "させる" {
        out.push(("する".to_string(), "causative", TargetClass::Suru));
    } else if mid == "来られる" {
        out.push(("来る".to_string(), "potential/passive", TargetClass::Kuru));
    } else if mid == "来させる" {
        out.push(("来る".to_string(), "causative", TargetClass::Kuru));
    }

    // Ichidan potential/passive/causative
    if let Some(stem) = mid.strip_suffix("られる")
        && !stem.is_empty()
    {
        out.push((
            format!("{stem}る"),
            "potential/passive",
            TargetClass::Ichidan,
        ));
    }
    if let Some(stem) = mid.strip_suffix("させる")
        && !stem.is_empty()
    {
        out.push((format!("{stem}る"), "causative", TargetClass::Ichidan));
    }

    // Godan passive (a-stem + れる) & causative (a-stem + せる)
    const A_TO_U: &[(char, char)] = &[
        ('わ', 'う'),
        ('か', 'く'),
        ('が', 'ぐ'),
        ('さ', 'す'),
        ('た', 'つ'),
        ('な', 'ぬ'),
        ('ば', 'ぶ'),
        ('ま', 'む'),
        ('ら', 'る'),
    ];
    for &(suffix, label) in &[("れる", "passive"), ("せる", "causative")] {
        if let Some(stem_a) = mid.strip_suffix(suffix)
            && let Some(last) = stem_a.chars().last()
        {
            let stem = &stem_a[..stem_a.len() - last.len_utf8()];
            if !stem.is_empty() {
                for &(a_ch, u_ch) in A_TO_U {
                    if last == a_ch {
                        out.push((format!("{stem}{u_ch}"), label, TargetClass::Godan));
                    }
                }
            }
        }
    }

    // Godan potential (e-stem + る)
    const E_TO_U: &[(char, char)] = &[
        ('え', 'う'),
        ('け', 'く'),
        ('げ', 'ぐ'),
        ('せ', 'す'),
        ('て', 'つ'),
        ('ね', 'ぬ'),
        ('べ', 'ぶ'),
        ('め', 'む'),
        ('れ', 'る'),
    ];
    if let Some(stem_e) = mid.strip_suffix('る')
        && let Some(last) = stem_e.chars().last()
    {
        let stem = &stem_e[..stem_e.len() - last.len_utf8()];
        if !stem.is_empty() {
            for &(e_ch, u_ch) in E_TO_U {
                if last == e_ch {
                    out.push((format!("{stem}{u_ch}"), "potential", TargetClass::Godan));
                }
            }
        }
    }

    out
}

fn combine_voice_label(voice: &'static str, outer: &'static str) -> &'static str {
    match (voice, outer) {
        ("potential", "negative") => "potential-negative",
        ("potential", "negative-past") => "potential-negative-past",
        ("potential", "past") => "potential-past",
        ("potential", "polite") => "potential-polite",
        ("potential", "polite-past") => "potential-polite-past",
        ("potential", "polite-negative") => "potential-polite-negative",
        ("potential", "te-form") => "potential-te",
        ("passive", "past") => "passive-past",
        ("passive", "negative") => "passive-negative",
        ("passive", "polite") => "passive-polite",
        ("passive", "polite-past") => "passive-polite-past",
        ("passive", "te-form") => "passive-te",
        ("causative", "past") => "causative-past",
        ("causative", "negative") => "causative-negative",
        ("causative", "polite") => "causative-polite",
        ("causative", "te-form") => "causative-te",
        ("potential/passive", "past") => "potential/passive-past",
        ("potential/passive", "negative") => "potential/passive-negative",
        ("potential/passive", "polite") => "potential/passive-polite",
        _ => voice,
    }
}

/// Derive the hiragana reading of an inflected surface from its dictionary lemma & reading.
fn derive_inflected_reading(surface: &str, lemma: &str, lemma_reading: &str) -> String {
    if !surface.chars().any(is_kanji) {
        return katakana_to_hiragana(surface);
    }

    // Irregular 来る kanji reading shifts: く (plain/ba), き (masu/te/ta/tai), こ (nai/you/rareru/saseru)
    if lemma == "来る"
        && let Some(tail) = surface.strip_prefix('来')
    {
        let kanji_read = if tail.starts_with("な")
            || tail.starts_with("よ")
            || tail.starts_with("ら")
            || tail.starts_with("さ")
        {
            "こ"
        } else if tail.starts_with("れ") || tail == "る" {
            "く"
        } else {
            "き"
        };
        return format!("{kanji_read}{}", katakana_to_hiragana(tail));
    }

    // Shared prefix alignment: e.g. lemma="読む" (よむ), surface="読める" -> shared="読",
    // lemma_tail="む", stem_reading="よ", surface_tail="める" => "よめる".
    let s_chars: Vec<char> = surface.chars().collect();
    let l_chars: Vec<char> = lemma.chars().collect();
    let mut common = 0usize;
    while common < s_chars.len() && common < l_chars.len() && s_chars[common] == l_chars[common] {
        common += 1;
    }

    let lemma_tail: String = l_chars[common..]
        .iter()
        .map(|&c| kana_char_to_hiragana(c))
        .collect();
    let surface_tail: String = s_chars[common..]
        .iter()
        .map(|&c| kana_char_to_hiragana(c))
        .collect();

    if let Some(stem_reading) = lemma_reading.strip_suffix(&lemma_tail) {
        return format!("{stem_reading}{surface_tail}");
    }

    lemma_reading.to_string()
}

// ============================================================================
// Embedded JMdict-Core Lexicon
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct LexEntry {
    surface: &'static str,
    lemma: Option<&'static str>,
    reading: &'static str,
    kind: WordKind,
    jlpt: Option<&'static str>,
    glosses: &'static [&'static str],
}

struct LexiconIndex {
    by_surface: HashMap<&'static str, Vec<&'static LexEntry>>,
}

fn lexicon() -> &'static LexiconIndex {
    static INDEX: OnceLock<LexiconIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut by_surface: HashMap<&'static str, Vec<&'static LexEntry>> =
            HashMap::with_capacity(EMBEDDED_LEXICON.len());
        for entry in EMBEDDED_LEXICON {
            by_surface.entry(entry.surface).or_default().push(entry);
        }
        LexiconIndex { by_surface }
    })
}

const fn lex(
    surface: &'static str,
    reading: &'static str,
    kind: WordKind,
    jlpt: Option<&'static str>,
    glosses: &'static [&'static str],
) -> LexEntry {
    LexEntry {
        surface,
        lemma: None,
        reading,
        kind,
        jlpt,
        glosses,
    }
}

const fn lex_lemma(
    surface: &'static str,
    lemma: &'static str,
    reading: &'static str,
    kind: WordKind,
    jlpt: Option<&'static str>,
    glosses: &'static [&'static str],
) -> LexEntry {
    LexEntry {
        surface,
        lemma: Some(lemma),
        reading,
        kind,
        jlpt,
        glosses,
    }
}

static EMBEDDED_LEXICON: &[LexEntry] = &[
    // ==================== Grammar Expressions & Auxiliaries ====================
    lex(
        "にもかかわらず",
        "にもかかわらず",
        WordKind::Expression,
        Some("N2"),
        &["in spite of", "despite (formal)"],
    ),
    lex(
        "にも関わらず",
        "にもかかわらず",
        WordKind::Expression,
        Some("N2"),
        &["in spite of", "despite (formal)"],
    ),
    lex(
        "わけにはいかない",
        "わけにはいかない",
        WordKind::Expression,
        Some("N2"),
        &["cannot possibly", "cannot bring oneself to"],
    ),
    lex(
        "わけではない",
        "わけではない",
        WordKind::Expression,
        Some("N3"),
        &["it does not mean that", "not necessarily"],
    ),
    lex(
        "ざるを得ない",
        "ざるをえない",
        WordKind::Expression,
        Some("N1"),
        &["have no choice but to", "cannot help but"],
    ),
    lex(
        "ざるをえない",
        "ざるをえない",
        WordKind::Expression,
        Some("N1"),
        &["have no choice but to", "cannot help but"],
    ),
    lex(
        "に違いない",
        "にちがいない",
        WordKind::Expression,
        Some("N2"),
        &["must be", "no doubt that"],
    ),
    lex(
        "にちがいない",
        "にちがいない",
        WordKind::Expression,
        Some("N2"),
        &["must be", "no doubt that"],
    ),
    lex(
        "おかげで",
        "おかげで",
        WordKind::Expression,
        Some("N3"),
        &["thanks to", "owing to (positive outcome)"],
    ),
    lex(
        "お陰で",
        "おかげで",
        WordKind::Expression,
        Some("N3"),
        &["thanks to", "owing to (positive outcome)"],
    ),
    lex(
        "せいで",
        "せいで",
        WordKind::Expression,
        Some("N3"),
        &["because of", "fault of (negative outcome)"],
    ),
    lex(
        "によって",
        "によって",
        WordKind::Expression,
        Some("N3"),
        &["depending on", "by means of", "due to"],
    ),
    lex(
        "によっては",
        "によっては",
        WordKind::Expression,
        Some("N3"),
        &["depending on", "in some cases"],
    ),
    lex(
        "による",
        "による",
        WordKind::Expression,
        Some("N3"),
        &["due to", "by means of", "according to"],
    ),
    lex(
        "により",
        "により",
        WordKind::Expression,
        Some("N2"),
        &["due to", "by means of (formal)"],
    ),
    lex(
        "について",
        "について",
        WordKind::Expression,
        Some("N4"),
        &["about", "concerning", "regarding"],
    ),
    lex(
        "にとって",
        "にとって",
        WordKind::Expression,
        Some("N3"),
        &["for", "to", "from the standpoint of"],
    ),
    lex(
        "に対して",
        "にたいして",
        WordKind::Expression,
        Some("N3"),
        &["toward", "against", "in contrast to"],
    ),
    lex(
        "において",
        "において",
        WordKind::Expression,
        Some("N2"),
        &["in", "at", "regarding (formal)"],
    ),
    lex(
        "に関して",
        "にかんして",
        WordKind::Expression,
        Some("N2"),
        &["regarding", "concerning"],
    ),
    lex(
        "を通じて",
        "をつうじて",
        WordKind::Expression,
        Some("N2"),
        &["through", "throughout"],
    ),
    lex(
        "かわりに",
        "かわりに",
        WordKind::Expression,
        Some("N3"),
        &["instead of", "in exchange for"],
    ),
    lex(
        "代わりに",
        "かわりに",
        WordKind::Expression,
        Some("N3"),
        &["instead of", "in exchange for"],
    ),
    lex(
        "うちに",
        "うちに",
        WordKind::Expression,
        Some("N3"),
        &["while (before conditions change)"],
    ),
    lex(
        "内に",
        "うちに",
        WordKind::Expression,
        Some("N3"),
        &["while", "within"],
    ),
    lex(
        "ために",
        "ために",
        WordKind::Expression,
        Some("N4"),
        &["in order to", "for the sake of"],
    ),
    lex(
        "ための",
        "ための",
        WordKind::Expression,
        Some("N4"),
        &["for the purpose of", "intended for"],
    ),
    lex(
        "ように",
        "ように",
        WordKind::Expression,
        Some("N4"),
        &["so that", "in order to", "like / as"],
    ),
    lex(
        "つもり",
        "つもり",
        WordKind::Noun,
        Some("N4"),
        &["intention", "plan"],
    ),
    lex(
        "はず",
        "はず",
        WordKind::Noun,
        Some("N4"),
        &["expectation", "should be (logical deduction)"],
    ),
    lex(
        "わけ",
        "わけ",
        WordKind::Noun,
        Some("N3"),
        &["reason", "meaning", "circumstance"],
    ),
    lex(
        "一方",
        "いっぽう",
        WordKind::Noun,
        Some("N2"),
        &["one way", "on the other hand", "continuing trend"],
    ),
    lex(
        "ほう",
        "ほう",
        WordKind::Noun,
        Some("N5"),
        &["direction", "side", "alternative"],
    ),
    lex(
        "方",
        "ほう",
        WordKind::Noun,
        Some("N5"),
        &["direction", "side", "way of"],
    ),
    lex(
        "べき",
        "べき",
        WordKind::Auxiliary,
        Some("N3"),
        &["should", "ought to"],
    ),
    lex(
        "かもしれない",
        "かもしれない",
        WordKind::Expression,
        Some("N4"),
        &["might", "may", "perhaps"],
    ),
    lex(
        "かもしれません",
        "かもしれません",
        WordKind::Expression,
        Some("N4"),
        &["might", "may (polite)"],
    ),
    lex(
        "らしい",
        "らしい",
        WordKind::Auxiliary,
        Some("N4"),
        &["seems like", "apparently", "typical of"],
    ),
    lex(
        "みたい",
        "みたい",
        WordKind::Auxiliary,
        Some("N4"),
        &["like", "similar to", "seems"],
    ),
    lex(
        "まま",
        "まま",
        WordKind::Noun,
        Some("N4"),
        &["as it is", "remaining in a state"],
    ),
    lex(
        "ところ",
        "ところ",
        WordKind::Noun,
        Some("N4"),
        &["place", "point in time", "about to / just did"],
    ),
    lex(
        "とおり",
        "とおり",
        WordKind::Noun,
        Some("N4"),
        &["in the same way as", "as expected"],
    ),
    lex(
        "通り",
        "とおり",
        WordKind::Noun,
        Some("N4"),
        &["street", "way", "as (expected/scheduled)"],
    ),
    lex(
        "ください",
        "ください",
        WordKind::Auxiliary,
        Some("N5"),
        &["please (do/give)"],
    ),
    lex(
        "下さい",
        "ください",
        WordKind::Auxiliary,
        Some("N5"),
        &["please (do/give)"],
    ),
    lex_lemma(
        "ではありません",
        "ではない",
        "ではありません",
        WordKind::Auxiliary,
        Some("N5"),
        &["is not (formal polite negative copula)"],
    ),
    lex_lemma(
        "じゃありません",
        "じゃない",
        "じゃありません",
        WordKind::Auxiliary,
        Some("N5"),
        &["is not (polite negative copula)"],
    ),
    lex(
        "ではない",
        "ではない",
        WordKind::Auxiliary,
        Some("N4"),
        &["is not (formal negative copula)"],
    ),
    lex(
        "じゃない",
        "じゃない",
        WordKind::Auxiliary,
        Some("N5"),
        &["is not (casual negative copula)"],
    ),
    lex_lemma(
        "でした",
        "です",
        "でした",
        WordKind::Auxiliary,
        Some("N5"),
        &["was (polite past copula)"],
    ),
    lex(
        "です",
        "です",
        WordKind::Auxiliary,
        Some("N5"),
        &["be", "is (polite copula)"],
    ),
    lex_lemma(
        "だった",
        "だ",
        "だった",
        WordKind::Auxiliary,
        Some("N5"),
        &["was (plain past copula)"],
    ),
    lex(
        "だ",
        "だ",
        WordKind::Auxiliary,
        Some("N5"),
        &["be", "is (plain copula)"],
    ),
    lex(
        "でしょう",
        "でしょう",
        WordKind::Auxiliary,
        Some("N5"),
        &["probably", "right? (polite)"],
    ),
    lex(
        "だろう",
        "だろう",
        WordKind::Auxiliary,
        Some("N4"),
        &["probably", "I suppose (plain)"],
    ),
    // Excess auxiliary すぎる (ichidan). Also covers motion 過ぎる; matcher requires a host
    // stem for bare すぎる patterns so clock すぎ / lone "pass by" do not false-tag.
    lex(
        "すぎる",
        "すぎる",
        WordKind::Ichidan,
        Some("N5"),
        &["too much", "excessively"],
    ),
    lex(
        "過ぎる",
        "すぎる",
        WordKind::Ichidan,
        Some("N5"),
        &["to pass", "to exceed", "too much"],
    ),
    // ==================== Particles & Conjunctions ====================
    lex(
        "は",
        "は",
        WordKind::Particle,
        Some("N5"),
        &["topic marker"],
    ),
    lex(
        "が",
        "が",
        WordKind::Particle,
        Some("N5"),
        &["subject marker", "but (conjunctive)"],
    ),
    lex(
        "を",
        "を",
        WordKind::Particle,
        Some("N5"),
        &["direct object marker"],
    ),
    lex(
        "に",
        "に",
        WordKind::Particle,
        Some("N5"),
        &["in", "at", "to", "indirect object marker"],
    ),
    lex(
        "で",
        "で",
        WordKind::Particle,
        Some("N5"),
        &["at (location of action)", "by means of"],
    ),
    lex(
        "へ",
        "へ",
        WordKind::Particle,
        Some("N5"),
        &["toward", "to (direction)"],
    ),
    lex(
        "と",
        "と",
        WordKind::Particle,
        Some("N5"),
        &["and", "with", "quotation marker"],
    ),
    lex(
        "も",
        "も",
        WordKind::Particle,
        Some("N5"),
        &["also", "too", "even"],
    ),
    lex(
        "の",
        "の",
        WordKind::Particle,
        Some("N5"),
        &["possessive", "of", "nominalizer"],
    ),
    lex(
        "や",
        "や",
        WordKind::Particle,
        Some("N5"),
        &["and (non-exhaustive list)"],
    ),
    lex(
        "か",
        "か",
        WordKind::Particle,
        Some("N5"),
        &["question marker", "or"],
    ),
    lex(
        "ね",
        "ね",
        WordKind::Particle,
        Some("N5"),
        &["isn't it?", "right? (seeking agreement)"],
    ),
    lex(
        "よ",
        "よ",
        WordKind::Particle,
        Some("N5"),
        &["emphasis / informing listener"],
    ),
    lex(
        "な",
        "な",
        WordKind::Particle,
        Some("N5"),
        &["na-adjective connector", "don't (prohibitive)"],
    ),
    lex(
        "わ",
        "わ",
        WordKind::Particle,
        Some("N4"),
        &["emphatic sentence-ending particle"],
    ),
    lex(
        "から",
        "から",
        WordKind::Particle,
        Some("N5"),
        &["from", "because", "since"],
    ),
    lex(
        "まで",
        "まで",
        WordKind::Particle,
        Some("N5"),
        &["until", "up to", "as far as"],
    ),
    lex(
        "より",
        "より",
        WordKind::Particle,
        Some("N5"),
        &["than", "more than", "from"],
    ),
    lex(
        "だけ",
        "だけ",
        WordKind::Particle,
        Some("N5"),
        &["only", "just"],
    ),
    lex(
        "しか",
        "しか",
        WordKind::Particle,
        Some("N4"),
        &["only (used with negative)"],
    ),
    lex(
        "ばかり",
        "ばかり",
        WordKind::Particle,
        Some("N3"),
        &["nothing but", "just finished doing"],
    ),
    lex(
        "ばっかり",
        "ばっかり",
        WordKind::Particle,
        Some("N3"),
        &["nothing but (casual)"],
    ),
    lex(
        "ほど",
        "ほど",
        WordKind::Particle,
        Some("N4"),
        &["to the extent of", "about", "as much as"],
    ),
    lex(
        "くらい",
        "くらい",
        WordKind::Particle,
        Some("N5"),
        &["approximately", "about"],
    ),
    lex(
        "ぐらい",
        "ぐらい",
        WordKind::Particle,
        Some("N5"),
        &["approximately", "about"],
    ),
    lex(
        "など",
        "など",
        WordKind::Particle,
        Some("N4"),
        &["and so on", "etc."],
    ),
    lex(
        "とか",
        "とか",
        WordKind::Particle,
        Some("N4"),
        &["and such", "things like (casual listing)"],
    ),
    lex(
        "ながら",
        "ながら",
        WordKind::Particle,
        Some("N4"),
        &["while doing (simultaneous action)"],
    ),
    lex(
        "のに",
        "のに",
        WordKind::Conjunction,
        Some("N4"),
        &["even though", "despite (unexpected)"],
    ),
    lex(
        "ので",
        "ので",
        WordKind::Conjunction,
        Some("N4"),
        &["because", "since (objective/soft)"],
    ),
    lex(
        "けど",
        "けど",
        WordKind::Conjunction,
        Some("N5"),
        &["but", "however", "although"],
    ),
    lex(
        "けれど",
        "けれど",
        WordKind::Conjunction,
        Some("N4"),
        &["but", "however"],
    ),
    lex(
        "けれども",
        "けれども",
        WordKind::Conjunction,
        Some("N4"),
        &["but", "however (polite)"],
    ),
    lex(
        "ても",
        "ても",
        WordKind::Particle,
        Some("N5"),
        &["even if", "even though"],
    ),
    lex(
        "でも",
        "でも",
        WordKind::Conjunction,
        Some("N5"),
        &["but", "however", "even"],
    ),
    lex(
        "には",
        "には",
        WordKind::Particle,
        Some("N5"),
        &["in", "to", "for (topic/contrast)"],
    ),
    lex(
        "では",
        "では",
        WordKind::Particle,
        Some("N5"),
        &["in", "at (topic)", "well then"],
    ),
    lex(
        "とは",
        "とは",
        WordKind::Particle,
        Some("N3"),
        &["as for", "what is called"],
    ),
    lex(
        "にも",
        "にも",
        WordKind::Particle,
        Some("N5"),
        &["also in", "even to"],
    ),
    lex(
        "なら",
        "なら",
        WordKind::Conjunction,
        Some("N4"),
        &["if", "in the case of"],
    ),
    lex(
        "しかし",
        "しかし",
        WordKind::Conjunction,
        Some("N4"),
        &["however", "but"],
    ),
    lex(
        "だが",
        "だが",
        WordKind::Conjunction,
        Some("N3"),
        &["however", "but (written)"],
    ),
    lex(
        "ところが",
        "ところが",
        WordKind::Conjunction,
        Some("N3"),
        &["however", "even so"],
    ),
    lex(
        "それでも",
        "それでも",
        WordKind::Conjunction,
        Some("N4"),
        &["even so", "nevertheless"],
    ),
    lex(
        "そして",
        "そして",
        WordKind::Conjunction,
        Some("N5"),
        &["and then", "and"],
    ),
    lex(
        "それから",
        "それから",
        WordKind::Conjunction,
        Some("N5"),
        &["after that", "and then"],
    ),
    lex(
        "それで",
        "それで",
        WordKind::Conjunction,
        Some("N4"),
        &["so", "therefore"],
    ),
    lex(
        "だから",
        "だから",
        WordKind::Conjunction,
        Some("N5"),
        &["so", "therefore"],
    ),
    lex(
        "ですから",
        "ですから",
        WordKind::Conjunction,
        Some("N5"),
        &["therefore (polite)"],
    ),
    lex(
        "または",
        "または",
        WordKind::Conjunction,
        Some("N3"),
        &["or", "otherwise"],
    ),
    lex(
        "あるいは",
        "あるいは",
        WordKind::Conjunction,
        Some("N2"),
        &["or", "possibly"],
    ),
    lex(
        "つまり",
        "つまり",
        WordKind::Conjunction,
        Some("N3"),
        &["in other words", "that is to say"],
    ),
    lex(
        "ただし",
        "ただし",
        WordKind::Conjunction,
        Some("N3"),
        &["however", "provided that"],
    ),
    lex(
        "しかも",
        "しかも",
        WordKind::Conjunction,
        Some("N3"),
        &["moreover", "furthermore"],
    ),
    lex(
        "さらに",
        "さらに",
        WordKind::Adverb,
        Some("N3"),
        &["furthermore", "even more"],
    ),
    lex(
        "したがって",
        "したがって",
        WordKind::Conjunction,
        Some("N2"),
        &["therefore", "consequently"],
    ),
    // ==================== Pronouns & Demonstratives ====================
    lex("私", "わたし", WordKind::Pronoun, Some("N5"), &["I", "me"]),
    lex(
        "僕",
        "ぼく",
        WordKind::Pronoun,
        Some("N4"),
        &["I", "me (masculine)"],
    ),
    lex(
        "俺",
        "おれ",
        WordKind::Pronoun,
        Some("N3"),
        &["I", "me (casual masculine)"],
    ),
    lex("あなた", "あなた", WordKind::Pronoun, Some("N5"), &["you"]),
    lex(
        "彼",
        "かれ",
        WordKind::Pronoun,
        Some("N4"),
        &["he", "him", "boyfriend"],
    ),
    lex(
        "彼女",
        "かのじょ",
        WordKind::Pronoun,
        Some("N4"),
        &["she", "her", "girlfriend"],
    ),
    lex(
        "私たち",
        "わたしたち",
        WordKind::Pronoun,
        Some("N5"),
        &["we", "us"],
    ),
    lex(
        "みんな",
        "みんな",
        WordKind::Pronoun,
        Some("N5"),
        &["everyone", "all"],
    ),
    lex(
        "皆様",
        "みなさま",
        WordKind::Pronoun,
        Some("N3"),
        &["everyone (honorific)"],
    ),
    lex("誰", "だれ", WordKind::Pronoun, Some("N5"), &["who"]),
    lex("何", "なに", WordKind::Pronoun, Some("N5"), &["what"]),
    lex(
        "これ",
        "これ",
        WordKind::Pronoun,
        Some("N5"),
        &["this (near speaker)"],
    ),
    lex(
        "それ",
        "それ",
        WordKind::Pronoun,
        Some("N5"),
        &["that (near listener)"],
    ),
    lex(
        "あれ",
        "あれ",
        WordKind::Pronoun,
        Some("N5"),
        &["that over there"],
    ),
    lex(
        "どれ",
        "どれ",
        WordKind::Pronoun,
        Some("N5"),
        &["which one"],
    ),
    lex("この", "この", WordKind::Pronoun, Some("N5"), &["this (~)"]),
    lex("その", "その", WordKind::Pronoun, Some("N5"), &["that (~)"]),
    lex(
        "あの",
        "あの",
        WordKind::Pronoun,
        Some("N5"),
        &["that (~ over there)"],
    ),
    lex(
        "どの",
        "どの",
        WordKind::Pronoun,
        Some("N5"),
        &["which (~)"],
    ),
    lex("ここ", "ここ", WordKind::Pronoun, Some("N5"), &["here"]),
    lex("そこ", "そこ", WordKind::Pronoun, Some("N5"), &["there"]),
    lex(
        "あそこ",
        "あそこ",
        WordKind::Pronoun,
        Some("N5"),
        &["over there"],
    ),
    lex("どこ", "どこ", WordKind::Pronoun, Some("N5"), &["where"]),
    lex(
        "こちら",
        "こちら",
        WordKind::Pronoun,
        Some("N5"),
        &["this way", "here (polite)"],
    ),
    lex(
        "そちら",
        "そちら",
        WordKind::Pronoun,
        Some("N5"),
        &["that way", "there (polite)"],
    ),
    lex(
        "そんな",
        "そんな",
        WordKind::Pronoun,
        Some("N4"),
        &["such", "that sort of"],
    ),
    lex(
        "こんな",
        "こんな",
        WordKind::Pronoun,
        Some("N4"),
        &["like this", "this sort of"],
    ),
    // ==================== Greetings & Common Expressions ====================
    lex(
        "おはよう",
        "おはよう",
        WordKind::Expression,
        Some("N5"),
        &["good morning"],
    ),
    lex(
        "こんにちは",
        "こんにちは",
        WordKind::Expression,
        Some("N5"),
        &["hello", "good afternoon"],
    ),
    lex(
        "こんばんは",
        "こんばんは",
        WordKind::Expression,
        Some("N5"),
        &["good evening"],
    ),
    lex(
        "ありがとう",
        "ありがとう",
        WordKind::Expression,
        Some("N5"),
        &["thank you"],
    ),
    lex(
        "すみません",
        "すみません",
        WordKind::Expression,
        Some("N5"),
        &["excuse me", "sorry"],
    ),
    lex(
        "ごめんなさい",
        "ごめんなさい",
        WordKind::Expression,
        Some("N5"),
        &["I'm sorry"],
    ),
    lex(
        "お願いします",
        "おねがいします",
        WordKind::Expression,
        Some("N5"),
        &["please"],
    ),
    lex(
        "よろしく",
        "よろしく",
        WordKind::Expression,
        Some("N5"),
        &["best regards", "please treat me well"],
    ),
    // ==================== Time & Calendar Nouns ====================
    lex(
        "毎日",
        "まいにち",
        WordKind::Noun,
        Some("N5"),
        &["every day", "daily"],
    ),
    lex(
        "毎週",
        "まいしゅう",
        WordKind::Noun,
        Some("N5"),
        &["every week"],
    ),
    lex(
        "毎月",
        "まいつき",
        WordKind::Noun,
        Some("N5"),
        &["every month"],
    ),
    lex(
        "毎年",
        "まいとし",
        WordKind::Noun,
        Some("N5"),
        &["every year"],
    ),
    lex(
        "毎朝",
        "まいあさ",
        WordKind::Noun,
        Some("N5"),
        &["every morning"],
    ),
    lex(
        "毎晩",
        "まいばん",
        WordKind::Noun,
        Some("N5"),
        &["every evening"],
    ),
    lex("今日", "きょう", WordKind::Noun, Some("N5"), &["today"]),
    lex("昨日", "きのう", WordKind::Noun, Some("N5"), &["yesterday"]),
    lex("明日", "あした", WordKind::Noun, Some("N5"), &["tomorrow"]),
    lex("今", "いま", WordKind::Noun, Some("N5"), &["now"]),
    lex(
        "今朝",
        "けさ",
        WordKind::Noun,
        Some("N5"),
        &["this morning"],
    ),
    lex("今夜", "こんや", WordKind::Noun, Some("N4"), &["tonight"]),
    lex("今年", "ことし", WordKind::Noun, Some("N5"), &["this year"]),
    lex(
        "去年",
        "きょねん",
        WordKind::Noun,
        Some("N5"),
        &["last year"],
    ),
    lex(
        "来年",
        "らいねん",
        WordKind::Noun,
        Some("N5"),
        &["next year"],
    ),
    lex(
        "今週",
        "こんしゅう",
        WordKind::Noun,
        Some("N5"),
        &["this week"],
    ),
    lex(
        "先週",
        "せんしゅう",
        WordKind::Noun,
        Some("N5"),
        &["last week"],
    ),
    lex(
        "来週",
        "らいしゅう",
        WordKind::Noun,
        Some("N5"),
        &["next week"],
    ),
    lex(
        "今月",
        "こんげつ",
        WordKind::Noun,
        Some("N5"),
        &["this month"],
    ),
    lex(
        "先月",
        "せんげつ",
        WordKind::Noun,
        Some("N5"),
        &["last month"],
    ),
    lex(
        "来月",
        "らいげつ",
        WordKind::Noun,
        Some("N5"),
        &["next month"],
    ),
    lex("朝", "あさ", WordKind::Noun, Some("N5"), &["morning"]),
    lex(
        "昼",
        "ひる",
        WordKind::Noun,
        Some("N5"),
        &["noon", "daytime"],
    ),
    lex(
        "夕方",
        "ゆうがた",
        WordKind::Noun,
        Some("N5"),
        &["evening", "dusk"],
    ),
    lex(
        "夜",
        "よる",
        WordKind::Noun,
        Some("N5"),
        &["night", "evening"],
    ),
    lex(
        "週末",
        "しゅうまつ",
        WordKind::Noun,
        Some("N5"),
        &["weekend"],
    ),
    lex("平日", "へいじつ", WordKind::Noun, Some("N3"), &["weekday"]),
    lex("春", "はる", WordKind::Noun, Some("N5"), &["spring"]),
    lex("夏", "なつ", WordKind::Noun, Some("N5"), &["summer"]),
    lex(
        "秋",
        "あき",
        WordKind::Noun,
        Some("N5"),
        &["autumn", "fall"],
    ),
    lex("冬", "ふゆ", WordKind::Noun, Some("N5"), &["winter"]),
    lex(
        "月曜日",
        "げつようび",
        WordKind::Noun,
        Some("N5"),
        &["Monday"],
    ),
    lex(
        "火曜日",
        "かようび",
        WordKind::Noun,
        Some("N5"),
        &["Tuesday"],
    ),
    lex(
        "水曜日",
        "すいようび",
        WordKind::Noun,
        Some("N5"),
        &["Wednesday"],
    ),
    lex(
        "木曜日",
        "もくようび",
        WordKind::Noun,
        Some("N5"),
        &["Thursday"],
    ),
    lex(
        "金曜日",
        "きんようび",
        WordKind::Noun,
        Some("N5"),
        &["Friday"],
    ),
    lex(
        "土曜日",
        "どようび",
        WordKind::Noun,
        Some("N5"),
        &["Saturday"],
    ),
    lex(
        "日曜日",
        "にちようび",
        WordKind::Noun,
        Some("N5"),
        &["Sunday"],
    ),
    lex(
        "時間",
        "じかん",
        WordKind::Noun,
        Some("N5"),
        &["time", "hour"],
    ),
    lex("時", "とき", WordKind::Noun, Some("N5"), &["time", "when"]),
    lex(
        "とき",
        "とき",
        WordKind::Noun,
        Some("N5"),
        &["time", "when"],
    ),
    lex(
        "分",
        "ふん",
        WordKind::Noun,
        Some("N5"),
        &["minute", "part"],
    ),
    lex(
        "秒",
        "びょう",
        WordKind::Noun,
        Some("N4"),
        &["second (unit of time)"],
    ),
    lex("年", "とし", WordKind::Noun, Some("N5"), &["year", "age"]),
    lex(
        "最近",
        "さいきん",
        WordKind::Noun,
        Some("N4"),
        &["recently", "lately"],
    ),
    lex(
        "将来",
        "しょうらい",
        WordKind::Noun,
        Some("N4"),
        &["future", "prospects"],
    ),
    lex(
        "昔",
        "むかし",
        WordKind::Noun,
        Some("N4"),
        &["old days", "long ago"],
    ),
    lex(
        "最初",
        "さいしょ",
        WordKind::Noun,
        Some("N4"),
        &["beginning", "first"],
    ),
    lex(
        "最後",
        "さいご",
        WordKind::Noun,
        Some("N4"),
        &["end", "last"],
    ),
    lex(
        "前",
        "まえ",
        WordKind::Noun,
        Some("N5"),
        &["before", "in front"],
    ),
    lex(
        "後",
        "あと",
        WordKind::Noun,
        Some("N5"),
        &["after", "later", "behind"],
    ),
    lex(
        "間",
        "あいだ",
        WordKind::Noun,
        Some("N4"),
        &["interval", "between", "while"],
    ),
    lex(
        "途中",
        "とちゅう",
        WordKind::Noun,
        Some("N4"),
        &["on the way", "midway"],
    ),
    lex(
        "ころ",
        "ころ",
        WordKind::Noun,
        Some("N4"),
        &["approximate time", "around when"],
    ),
    // ==================== People & Family ====================
    lex(
        "人々",
        "ひとびと",
        WordKind::Noun,
        Some("N4"),
        &["people", "everybody"],
    ),
    lex(
        "人",
        "ひと",
        WordKind::Noun,
        Some("N5"),
        &["person", "human"],
    ),
    lex("大人", "おとな", WordKind::Noun, Some("N5"), &["adult"]),
    lex(
        "子供",
        "こども",
        WordKind::Noun,
        Some("N5"),
        &["child", "children"],
    ),
    lex(
        "子ども",
        "こども",
        WordKind::Noun,
        Some("N5"),
        &["child", "children"],
    ),
    lex("男", "おとこ", WordKind::Noun, Some("N5"), &["man", "male"]),
    lex(
        "女",
        "おんな",
        WordKind::Noun,
        Some("N5"),
        &["woman", "female"],
    ),
    lex("家族", "かぞく", WordKind::Noun, Some("N5"), &["family"]),
    lex(
        "お父さん",
        "おとうさん",
        WordKind::Noun,
        Some("N5"),
        &["father", "dad"],
    ),
    lex("父", "ちち", WordKind::Noun, Some("N5"), &["my father"]),
    lex(
        "お母さん",
        "おかあさん",
        WordKind::Noun,
        Some("N5"),
        &["mother", "mom"],
    ),
    lex("母", "はは", WordKind::Noun, Some("N5"), &["my mother"]),
    lex(
        "お兄さん",
        "おにいさん",
        WordKind::Noun,
        Some("N5"),
        &["older brother"],
    ),
    lex(
        "兄",
        "あに",
        WordKind::Noun,
        Some("N5"),
        &["my older brother"],
    ),
    lex(
        "お姉さん",
        "おねえさん",
        WordKind::Noun,
        Some("N5"),
        &["older sister"],
    ),
    lex(
        "姉",
        "あね",
        WordKind::Noun,
        Some("N5"),
        &["my older sister"],
    ),
    lex(
        "弟",
        "おとうと",
        WordKind::Noun,
        Some("N5"),
        &["younger brother"],
    ),
    lex(
        "妹",
        "いもうと",
        WordKind::Noun,
        Some("N5"),
        &["younger sister"],
    ),
    lex(
        "友達",
        "ともだち",
        WordKind::Noun,
        Some("N5"),
        &["friend", "companion"],
    ),
    lex(
        "友人",
        "ゆうじん",
        WordKind::Noun,
        Some("N3"),
        &["friend (formal)"],
    ),
    lex(
        "先生",
        "せんせい",
        WordKind::Noun,
        Some("N5"),
        &["teacher", "instructor", "master"],
    ),
    lex(
        "教師",
        "きょうし",
        WordKind::Noun,
        Some("N3"),
        &["teacher", "educator"],
    ),
    lex("学生", "がくせい", WordKind::Noun, Some("N5"), &["student"]),
    lex(
        "生徒",
        "せいと",
        WordKind::Noun,
        Some("N4"),
        &["pupil", "school student"],
    ),
    lex(
        "医者",
        "いしゃ",
        WordKind::Noun,
        Some("N5"),
        &["doctor", "physician"],
    ),
    lex(
        "会社員",
        "かいしゃいん",
        WordKind::Noun,
        Some("N5"),
        &["company employee"],
    ),
    lex(
        "店員",
        "てんいん",
        WordKind::Noun,
        Some("N4"),
        &["shop clerk", "salesperson"],
    ),
    lex(
        "お客様",
        "おきゃくさま",
        WordKind::Noun,
        Some("N4"),
        &["customer", "guest (honorific)"],
    ),
    lex(
        "客",
        "きゃく",
        WordKind::Noun,
        Some("N4"),
        &["guest", "customer"],
    ),
    lex(
        "自分",
        "じぶん",
        WordKind::Noun,
        Some("N4"),
        &["oneself", "myself"],
    ),
    lex(
        "相手",
        "あいて",
        WordKind::Noun,
        Some("N3"),
        &["partner", "opponent", "other party"],
    ),
    // ==================== Places, Geography & Nature ====================
    lex(
        "日本語",
        "にほんご",
        WordKind::Noun,
        Some("N5"),
        &["Japanese language"],
    ),
    lex("日本", "にほん", WordKind::Noun, Some("N5"), &["Japan"]),
    lex("東京", "とうきょう", WordKind::Noun, Some("N5"), &["Tokyo"]),
    lex("京都", "きょうと", WordKind::Noun, Some("N5"), &["Kyoto"]),
    lex("大阪", "おおさか", WordKind::Noun, Some("N5"), &["Osaka"]),
    lex(
        "北海道",
        "ほっかいどう",
        WordKind::Noun,
        Some("N4"),
        &["Hokkaido"],
    ),
    lex(
        "富士山",
        "ふじさん",
        WordKind::Noun,
        Some("N5"),
        &["Mt. Fuji"],
    ),
    lex(
        "国",
        "くに",
        WordKind::Noun,
        Some("N5"),
        &["country", "nation"],
    ),
    lex("世界", "せかい", WordKind::Noun, Some("N4"), &["world"]),
    lex(
        "街",
        "まち",
        WordKind::Noun,
        Some("N4"),
        &["town", "city street"],
    ),
    lex("町", "まち", WordKind::Noun, Some("N5"), &["town", "block"]),
    lex("村", "むら", WordKind::Noun, Some("N5"), &["village"]),
    lex("駅", "えき", WordKind::Noun, Some("N5"), &["train station"]),
    lex("空港", "くうこう", WordKind::Noun, Some("N4"), &["airport"]),
    lex(
        "公園",
        "こうえん",
        WordKind::Noun,
        Some("N5"),
        &["park (public)"],
    ),
    lex("学校", "がっこう", WordKind::Noun, Some("N5"), &["school"]),
    lex(
        "大学",
        "だいがく",
        WordKind::Noun,
        Some("N5"),
        &["university", "college"],
    ),
    lex(
        "教室",
        "きょうしつ",
        WordKind::Noun,
        Some("N5"),
        &["classroom"],
    ),
    lex(
        "図書館",
        "としょかん",
        WordKind::Noun,
        Some("N5"),
        &["library"],
    ),
    lex(
        "病院",
        "びょういん",
        WordKind::Noun,
        Some("N5"),
        &["hospital"],
    ),
    lex("銀行", "ぎんこう", WordKind::Noun, Some("N5"), &["bank"]),
    lex(
        "郵便局",
        "ゆうびんきょく",
        WordKind::Noun,
        Some("N5"),
        &["post office"],
    ),
    lex(
        "会社",
        "かいしゃ",
        WordKind::Noun,
        Some("N5"),
        &["company", "corporation"],
    ),
    lex("店", "みせ", WordKind::Noun, Some("N5"), &["shop", "store"]),
    lex(
        "レストラン",
        "れすとらん",
        WordKind::Noun,
        Some("N5"),
        &["restaurant"],
    ),
    lex("ホテル", "ほてる", WordKind::Noun, Some("N5"), &["hotel"]),
    lex("家", "いえ", WordKind::Noun, Some("N5"), &["house", "home"]),
    lex("部屋", "へや", WordKind::Noun, Some("N5"), &["room"]),
    lex(
        "台所",
        "だいどころ",
        WordKind::Noun,
        Some("N5"),
        &["kitchen"],
    ),
    lex(
        "庭",
        "にわ",
        WordKind::Noun,
        Some("N5"),
        &["garden", "yard"],
    ),
    lex(
        "道路",
        "どうろ",
        WordKind::Noun,
        Some("N3"),
        &["road", "highway"],
    ),
    lex(
        "道",
        "みち",
        WordKind::Noun,
        Some("N5"),
        &["road", "path", "way"],
    ),
    lex("橋", "はし", WordKind::Noun, Some("N5"), &["bridge"]),
    lex("山", "やま", WordKind::Noun, Some("N5"), &["mountain"]),
    lex("川", "かわ", WordKind::Noun, Some("N5"), &["river"]),
    lex("海", "うみ", WordKind::Noun, Some("N5"), &["sea", "ocean"]),
    lex("空", "そら", WordKind::Noun, Some("N5"), &["sky"]),
    lex("森", "もり", WordKind::Noun, Some("N4"), &["forest"]),
    lex("木", "き", WordKind::Noun, Some("N5"), &["tree", "wood"]),
    lex("花", "はな", WordKind::Noun, Some("N5"), &["flower"]),
    lex("草", "くさ", WordKind::Noun, Some("N4"), &["grass"]),
    lex(
        "大雨",
        "おおあめ",
        WordKind::Noun,
        Some("N3"),
        &["heavy rain", "downpour"],
    ),
    lex("雨", "あめ", WordKind::Noun, Some("N5"), &["rain"]),
    lex("雪", "ゆき", WordKind::Noun, Some("N5"), &["snow"]),
    lex(
        "風",
        "かぜ",
        WordKind::Noun,
        Some("N5"),
        &["wind", "breeze"],
    ),
    lex("台風", "たいふう", WordKind::Noun, Some("N4"), &["typhoon"]),
    lex("雲", "くも", WordKind::Noun, Some("N4"), &["cloud"]),
    lex("太陽", "たいよう", WordKind::Noun, Some("N3"), &["sun"]),
    lex("月", "つき", WordKind::Noun, Some("N5"), &["moon", "month"]),
    lex("星", "ほし", WordKind::Noun, Some("N4"), &["star"]),
    lex("天気", "てんき", WordKind::Noun, Some("N5"), &["weather"]),
    lex("季節", "きせつ", WordKind::Noun, Some("N4"), &["season"]),
    lex(
        "自然",
        "しぜん",
        WordKind::NaAdj,
        Some("N3"),
        &["nature", "natural"],
    ),
    lex(
        "環境",
        "かんきょう",
        WordKind::Noun,
        Some("N3"),
        &["environment"],
    ),
    lex(
        "場所",
        "ばしょ",
        WordKind::Noun,
        Some("N4"),
        &["place", "location"],
    ),
    lex(
        "中",
        "なか",
        WordKind::Noun,
        Some("N5"),
        &["inside", "middle", "during"],
    ),
    lex("外", "そと", WordKind::Noun, Some("N5"), &["outside"]),
    lex(
        "上",
        "うえ",
        WordKind::Noun,
        Some("N5"),
        &["above", "on top"],
    ),
    lex(
        "下",
        "した",
        WordKind::Noun,
        Some("N5"),
        &["below", "under"],
    ),
    lex("右", "みぎ", WordKind::Noun, Some("N5"), &["right"]),
    lex("左", "ひだり", WordKind::Noun, Some("N5"), &["left"]),
    lex(
        "横",
        "よこ",
        WordKind::Noun,
        Some("N5"),
        &["beside", "horizontal"],
    ),
    lex(
        "隣",
        "となり",
        WordKind::Noun,
        Some("N5"),
        &["next to", "neighbor"],
    ),
    lex(
        "近く",
        "ちかく",
        WordKind::Noun,
        Some("N5"),
        &["nearby", "neighborhood"],
    ),
    // ==================== Everyday, Study, Food, Work & Society Nouns ====================
    lex(
        "英語",
        "えいご",
        WordKind::Noun,
        Some("N5"),
        &["English language"],
    ),
    lex(
        "言葉",
        "ことば",
        WordKind::Noun,
        Some("N5"),
        &["word", "language", "expression"],
    ),
    lex(
        "ことば",
        "ことば",
        WordKind::Noun,
        Some("N5"),
        &["word", "language"],
    ),
    lex(
        "漢字",
        "かんじ",
        WordKind::Noun,
        Some("N5"),
        &["kanji", "Chinese characters"],
    ),
    lex(
        "ひらがな",
        "ひらがな",
        WordKind::Noun,
        Some("N5"),
        &["hiragana"],
    ),
    lex(
        "カタカナ",
        "かたかな",
        WordKind::Noun,
        Some("N5"),
        &["katakana"],
    ),
    lex(
        "文字",
        "もじ",
        WordKind::Noun,
        Some("N4"),
        &["letter", "character"],
    ),
    lex(
        "文章",
        "ぶんしょう",
        WordKind::Noun,
        Some("N3"),
        &["sentence", "text", "essay"],
    ),
    lex(
        "意味",
        "いみ",
        WordKind::SuruNoun,
        Some("N5"),
        &["meaning", "significance"],
    ),
    lex(
        "新聞",
        "しんぶん",
        WordKind::Noun,
        Some("N5"),
        &["newspaper"],
    ),
    lex("雑誌", "ざっし", WordKind::Noun, Some("N5"), &["magazine"]),
    lex("本", "ほん", WordKind::Noun, Some("N5"), &["book"]),
    lex("手紙", "てがみ", WordKind::Noun, Some("N5"), &["letter"]),
    lex(
        "日記",
        "にっき",
        WordKind::Noun,
        Some("N4"),
        &["diary", "journal"],
    ),
    lex(
        "辞書",
        "じしょ",
        WordKind::Noun,
        Some("N5"),
        &["dictionary"],
    ),
    lex(
        "ノート",
        "のーと",
        WordKind::Noun,
        Some("N5"),
        &["notebook"],
    ),
    lex("紙", "かみ", WordKind::Noun, Some("N5"), &["paper"]),
    lex(
        "写真",
        "しゃしん",
        WordKind::Noun,
        Some("N5"),
        &["photograph", "photo"],
    ),
    lex(
        "映画",
        "えいが",
        WordKind::Noun,
        Some("N5"),
        &["movie", "film"],
    ),
    lex("音楽", "おんがく", WordKind::Noun, Some("N5"), &["music"]),
    lex("歌", "うた", WordKind::Noun, Some("N5"), &["song"]),
    lex(
        "絵",
        "え",
        WordKind::Noun,
        Some("N5"),
        &["picture", "painting"],
    ),
    lex(
        "テレビ",
        "てれび",
        WordKind::Noun,
        Some("N5"),
        &["television", "TV"],
    ),
    lex(
        "パソコン",
        "ぱそこん",
        WordKind::Noun,
        Some("N4"),
        &["personal computer"],
    ),
    lex(
        "スマホ",
        "すまほ",
        WordKind::Noun,
        Some("N4"),
        &["smartphone"],
    ),
    lex(
        "電話",
        "でんわ",
        WordKind::SuruNoun,
        Some("N5"),
        &["telephone", "phone call"],
    ),
    lex("ゲーム", "げーむ", WordKind::Noun, Some("N5"), &["game"]),
    lex(
        "ニュース",
        "にゅーす",
        WordKind::Noun,
        Some("N4"),
        &["news"],
    ),
    lex(
        "レポート",
        "れぽーと",
        WordKind::Noun,
        Some("N4"),
        &["report", "paper"],
    ),
    lex(
        "ピクニック",
        "ぴくにっく",
        WordKind::Noun,
        Some("N4"),
        &["picnic"],
    ),
    lex(
        "電車",
        "でんしゃ",
        WordKind::Noun,
        Some("N5"),
        &["train", "electric train"],
    ),
    lex(
        "地下鉄",
        "ちかてつ",
        WordKind::Noun,
        Some("N5"),
        &["subway", "metro"],
    ),
    lex("バス", "ばす", WordKind::Noun, Some("N5"), &["bus"]),
    lex(
        "タクシー",
        "たくしー",
        WordKind::Noun,
        Some("N5"),
        &["taxi"],
    ),
    lex(
        "車",
        "くるま",
        WordKind::Noun,
        Some("N5"),
        &["car", "vehicle"],
    ),
    lex(
        "自転車",
        "じてんしゃ",
        WordKind::Noun,
        Some("N5"),
        &["bicycle"],
    ),
    lex(
        "飛行機",
        "ひこうき",
        WordKind::Noun,
        Some("N5"),
        &["airplane"],
    ),
    lex("船", "ふね", WordKind::Noun, Some("N4"), &["ship", "boat"]),
    lex("切符", "きっぷ", WordKind::Noun, Some("N5"), &["ticket"]),
    lex(
        "乗り換え",
        "のりかえ",
        WordKind::SuruNoun,
        Some("N4"),
        &["transfer (trains/buses)"],
    ),
    lex(
        "交通",
        "こうつう",
        WordKind::Noun,
        Some("N4"),
        &["traffic", "transportation"],
    ),
    lex("事故", "じこ", WordKind::Noun, Some("N4"), &["accident"]),
    lex("傘", "かさ", WordKind::Noun, Some("N5"), &["umbrella"]),
    lex(
        "鞄",
        "かばん",
        WordKind::Noun,
        Some("N5"),
        &["bag", "satchel"],
    ),
    lex("財布", "さいふ", WordKind::Noun, Some("N5"), &["wallet"]),
    lex("お金", "おかね", WordKind::Noun, Some("N5"), &["money"]),
    lex("鍵", "かぎ", WordKind::Noun, Some("N5"), &["key", "lock"]),
    lex(
        "時計",
        "とけい",
        WordKind::Noun,
        Some("N5"),
        &["clock", "watch"],
    ),
    lex(
        "眼鏡",
        "めがね",
        WordKind::Noun,
        Some("N5"),
        &["glasses", "eyeglasses"],
    ),
    lex("窓", "まど", WordKind::Noun, Some("N5"), &["window"]),
    lex("服", "ふく", WordKind::Noun, Some("N5"), &["clothes"]),
    // Kana noun hosts that share verb/い-adj readings (せい/おかげ gate).
    lex("奴", "やつ", WordKind::Noun, Some("N1"), &["guy", "fellow"]),
    lex("砂糖", "さとう", WordKind::Noun, Some("N5"), &["sugar"]),
    lex("猿", "さる", WordKind::Noun, Some("N3"), &["monkey"]),
    lex("鶴", "つる", WordKind::Noun, Some("N2"), &["crane"]),
    lex("蛙", "かえる", WordKind::Noun, Some("N3"), &["frog"]),
    lex("青", "あお", WordKind::Noun, Some("N5"), &["blue"]),
    lex("靴", "くつ", WordKind::Noun, Some("N5"), &["shoes"]),
    lex("コート", "こーと", WordKind::Noun, Some("N5"), &["coat"]),
    lex("食べ物", "たべもの", WordKind::Noun, Some("N5"), &["food"]),
    lex(
        "飲み物",
        "のみもの",
        WordKind::Noun,
        Some("N5"),
        &["drink", "beverage"],
    ),
    lex(
        "朝ごはん",
        "あさごはん",
        WordKind::Noun,
        Some("N5"),
        &["breakfast"],
    ),
    lex(
        "昼ごはん",
        "ひるごはん",
        WordKind::Noun,
        Some("N5"),
        &["lunch"],
    ),
    lex(
        "晩ご飯",
        "ばんごはん",
        WordKind::Noun,
        Some("N5"),
        &["dinner", "supper"],
    ),
    lex(
        "ご飯",
        "ごはん",
        WordKind::Noun,
        Some("N5"),
        &["cooked rice", "meal"],
    ),
    lex("パン", "ぱん", WordKind::Noun, Some("N5"), &["bread"]),
    lex("肉", "にく", WordKind::Noun, Some("N5"), &["meat"]),
    lex("魚", "さかな", WordKind::Noun, Some("N5"), &["fish"]),
    lex("野菜", "やさい", WordKind::Noun, Some("N5"), &["vegetable"]),
    lex("果物", "くだもの", WordKind::Noun, Some("N5"), &["fruit"]),
    lex("卵", "たまご", WordKind::Noun, Some("N5"), &["egg"]),
    lex(
        "牛乳",
        "ぎゅうにゅう",
        WordKind::Noun,
        Some("N5"),
        &["cow's milk"],
    ),
    lex("水", "みず", WordKind::Noun, Some("N5"), &["water"]),
    lex(
        "お茶",
        "おちゃ",
        WordKind::Noun,
        Some("N5"),
        &["tea", "green tea"],
    ),
    lex("茶", "ちゃ", WordKind::Noun, Some("N5"), &["tea"]),
    lex(
        "緑茶",
        "りょくちゃ",
        WordKind::Noun,
        Some("N4"),
        &["green tea"],
    ),
    lex(
        "紅茶",
        "こうちゃ",
        WordKind::Noun,
        Some("N5"),
        &["black tea"],
    ),
    lex(
        "コーヒー",
        "こーひー",
        WordKind::Noun,
        Some("N5"),
        &["coffee"],
    ),
    lex(
        "お酒",
        "おさけ",
        WordKind::Noun,
        Some("N5"),
        &["alcohol", "sake"],
    ),
    lex(
        "酒",
        "さけ",
        WordKind::Noun,
        Some("N5"),
        &["alcohol", "sake"],
    ),
    lex(
        "ラーメン",
        "らーめん",
        WordKind::Noun,
        Some("N5"),
        &["ramen"],
    ),
    lex("寿司", "すし", WordKind::Noun, Some("N5"), &["sushi"]),
    lex(
        "納豆",
        "なっとう",
        WordKind::Noun,
        Some("N4"),
        &["natto (fermented soybeans)"],
    ),
    lex(
        "お菓子",
        "おかし",
        WordKind::Noun,
        Some("N5"),
        &["sweets", "snacks", "confectionery"],
    ),
    lex(
        "料理",
        "りょうり",
        WordKind::SuruNoun,
        Some("N5"),
        &["cooking", "cuisine", "dish"],
    ),
    lex(
        "味",
        "あじ",
        WordKind::Noun,
        Some("N4"),
        &["taste", "flavor"],
    ),
    lex(
        "勉強",
        "べんきょう",
        WordKind::SuruNoun,
        Some("N5"),
        &["study", "studying"],
    ),
    lex(
        "練習",
        "れんしゅう",
        WordKind::SuruNoun,
        Some("N5"),
        &["practice", "training"],
    ),
    lex(
        "宿題",
        "しゅくだい",
        WordKind::Noun,
        Some("N5"),
        &["homework"],
    ),
    lex(
        "試験",
        "しけん",
        WordKind::Noun,
        Some("N4"),
        &["examination", "exam"],
    ),
    lex(
        "テスト",
        "てすと",
        WordKind::SuruNoun,
        Some("N5"),
        &["test", "quiz"],
    ),
    lex(
        "問題",
        "もんだい",
        WordKind::Noun,
        Some("N5"),
        &["problem", "question"],
    ),
    lex(
        "質問",
        "しつもん",
        WordKind::SuruNoun,
        Some("N5"),
        &["question", "inquiry"],
    ),
    lex(
        "答え",
        "こたえ",
        WordKind::Noun,
        Some("N4"),
        &["answer", "reply"],
    ),
    lex(
        "返事",
        "へんじ",
        WordKind::SuruNoun,
        Some("N4"),
        &["reply", "response"],
    ),
    lex(
        "仕事",
        "しごと",
        WordKind::SuruNoun,
        Some("N5"),
        &["work", "job", "occupation"],
    ),
    lex(
        "会議",
        "かいぎ",
        WordKind::SuruNoun,
        Some("N4"),
        &["meeting", "conference"],
    ),
    lex(
        "予定通り",
        "よていどおり",
        WordKind::Noun,
        Some("N3"),
        &["as scheduled", "according to plan"],
    ),
    lex(
        "予定",
        "よてい",
        WordKind::SuruNoun,
        Some("N4"),
        &["plan", "schedule", "arrangement"],
    ),
    lex(
        "計画",
        "けいかく",
        WordKind::SuruNoun,
        Some("N4"),
        &["plan", "project", "scheme"],
    ),
    lex(
        "約束",
        "やくそく",
        WordKind::SuruNoun,
        Some("N4"),
        &["promise", "appointment"],
    ),
    lex(
        "規則",
        "きそく",
        WordKind::Noun,
        Some("N4"),
        &["rule", "regulation"],
    ),
    lex(
        "生活",
        "せいかつ",
        WordKind::SuruNoun,
        Some("N4"),
        &["daily life", "living"],
    ),
    lex(
        "習慣",
        "しゅうかん",
        WordKind::Noun,
        Some("N4"),
        &["habit", "custom"],
    ),
    lex(
        "経験",
        "けいけん",
        WordKind::SuruNoun,
        Some("N4"),
        &["experience"],
    ),
    lex(
        "趣味",
        "しゅみ",
        WordKind::Noun,
        Some("N4"),
        &["hobby", "interest"],
    ),
    lex(
        "運動",
        "うんどう",
        WordKind::SuruNoun,
        Some("N4"),
        &["exercise", "physical movement"],
    ),
    lex(
        "旅行",
        "りょこう",
        WordKind::SuruNoun,
        Some("N5"),
        &["travel", "trip"],
    ),
    lex(
        "散歩",
        "さんぽ",
        WordKind::SuruNoun,
        Some("N5"),
        &["walk", "stroll"],
    ),
    lex(
        "掃除",
        "そうじ",
        WordKind::SuruNoun,
        Some("N5"),
        &["cleaning"],
    ),
    lex(
        "洗濯",
        "せんたく",
        WordKind::SuruNoun,
        Some("N5"),
        &["laundry", "washing"],
    ),
    lex(
        "買い物",
        "かいもの",
        WordKind::SuruNoun,
        Some("N5"),
        &["shopping"],
    ),
    lex(
        "食事",
        "しょくじ",
        WordKind::SuruNoun,
        Some("N4"),
        &["meal", "dining"],
    ),
    lex(
        "予約",
        "よやく",
        WordKind::SuruNoun,
        Some("N4"),
        &["reservation", "booking"],
    ),
    lex(
        "出発",
        "しゅっぱつ",
        WordKind::SuruNoun,
        Some("N4"),
        &["departure"],
    ),
    lex(
        "到着",
        "とうちゃく",
        WordKind::SuruNoun,
        Some("N3"),
        &["arrival"],
    ),
    lex(
        "遅刻",
        "ちこく",
        WordKind::SuruNoun,
        Some("N3"),
        &["lateness", "being late"],
    ),
    lex(
        "残業",
        "ざんぎょう",
        WordKind::SuruNoun,
        Some("N3"),
        &["overtime work"],
    ),
    lex(
        "休み",
        "やすみ",
        WordKind::Noun,
        Some("N5"),
        &["rest", "holiday", "break"],
    ),
    lex(
        "休日",
        "きゅうじつ",
        WordKind::Noun,
        Some("N3"),
        &["holiday", "day off"],
    ),
    lex(
        "挨拶",
        "あいさつ",
        WordKind::SuruNoun,
        Some("N4"),
        &["greeting", "salutation"],
    ),
    lex(
        "仕方",
        "しかた",
        WordKind::Noun,
        Some("N4"),
        &["way", "method", "means"],
    ),
    lex(
        "方法",
        "ほうほう",
        WordKind::Noun,
        Some("N3"),
        &["method", "process", "way"],
    ),
    lex(
        "理由",
        "りゆう",
        WordKind::Noun,
        Some("N4"),
        &["reason", "cause"],
    ),
    lex(
        "原因",
        "げんいん",
        WordKind::Noun,
        Some("N4"),
        &["cause", "origin"],
    ),
    lex(
        "結果",
        "けっか",
        WordKind::Noun,
        Some("N3"),
        &["result", "outcome"],
    ),
    lex(
        "目的",
        "もくてき",
        WordKind::Noun,
        Some("N3"),
        &["purpose", "goal", "objective"],
    ),
    lex(
        "目標",
        "もくひょう",
        WordKind::Noun,
        Some("N3"),
        &["target", "goal"],
    ),
    lex("夢", "ゆめ", WordKind::Noun, Some("N4"), &["dream"]),
    lex(
        "希望",
        "きぼう",
        WordKind::SuruNoun,
        Some("N3"),
        &["hope", "wish"],
    ),
    lex(
        "気持ち",
        "きもち",
        WordKind::Noun,
        Some("N4"),
        &["feeling", "mood"],
    ),
    lex(
        "心",
        "こころ",
        WordKind::Noun,
        Some("N4"),
        &["heart", "mind", "spirit"],
    ),
    lex(
        "体",
        "からだ",
        WordKind::Noun,
        Some("N5"),
        &["body", "health"],
    ),
    lex(
        "頭",
        "あたま",
        WordKind::Noun,
        Some("N5"),
        &["head", "mind"],
    ),
    lex("目", "め", WordKind::Noun, Some("N5"), &["eye"]),
    lex("耳", "みみ", WordKind::Noun, Some("N5"), &["ear"]),
    lex("口", "くち", WordKind::Noun, Some("N5"), &["mouth"]),
    lex("手", "て", WordKind::Noun, Some("N5"), &["hand"]),
    lex("足", "あし", WordKind::Noun, Some("N5"), &["foot", "leg"]),
    lex("声", "こえ", WordKind::Noun, Some("N5"), &["voice"]),
    lex("顔", "かお", WordKind::Noun, Some("N5"), &["face"]),
    lex("名前", "なまえ", WordKind::Noun, Some("N5"), &["name"]),
    lex(
        "健康",
        "けんこう",
        WordKind::NaAdj,
        Some("N3"),
        &["health", "healthy"],
    ),
    lex(
        "病気",
        "びょうき",
        WordKind::Noun,
        Some("N5"),
        &["illness", "sickness"],
    ),
    lex("風邪", "かぜ", WordKind::Noun, Some("N5"), &["common cold"]),
    lex("熱", "ねつ", WordKind::Noun, Some("N4"), &["fever", "heat"]),
    lex("薬", "くすり", WordKind::Noun, Some("N5"), &["medicine"]),
    lex(
        "経済",
        "けいざい",
        WordKind::Noun,
        Some("N4"),
        &["economy", "economics"],
    ),
    lex("社会", "しゃかい", WordKind::Noun, Some("N4"), &["society"]),
    lex(
        "政治",
        "せいじ",
        WordKind::Noun,
        Some("N4"),
        &["politics", "government"],
    ),
    lex("文化", "ぶんか", WordKind::Noun, Some("N4"), &["culture"]),
    lex("歴史", "れきし", WordKind::Noun, Some("N4"), &["history"]),
    lex("科学", "かがく", WordKind::Noun, Some("N4"), &["science"]),
    lex(
        "技術",
        "ぎじゅつ",
        WordKind::Noun,
        Some("N4"),
        &["technology", "skill"],
    ),
    lex(
        "教育",
        "きょういく",
        WordKind::SuruNoun,
        Some("N4"),
        &["education"],
    ),
    lex(
        "情報",
        "じょうほう",
        WordKind::Noun,
        Some("N3"),
        &["information"],
    ),
    lex(
        "物価",
        "ぶっか",
        WordKind::Noun,
        Some("N2"),
        &["prices of goods", "cost of living"],
    ),
    lex(
        "価格",
        "かかく",
        WordKind::Noun,
        Some("N3"),
        &["price", "value"],
    ),
    lex(
        "値段",
        "ねだん",
        WordKind::Noun,
        Some("N4"),
        &["price", "cost"],
    ),
    lex(
        "試合",
        "しあい",
        WordKind::SuruNoun,
        Some("N4"),
        &["match", "game", "bout"],
    ),
    lex(
        "応援",
        "おうえん",
        WordKind::SuruNoun,
        Some("N3"),
        &["support", "cheering"],
    ),
    lex(
        "感謝",
        "かんしゃ",
        WordKind::SuruNoun,
        Some("N3"),
        &["gratitude", "thanks"],
    ),
    lex(
        "合格",
        "ごうかく",
        WordKind::SuruNoun,
        Some("N3"),
        &["passing an exam", "success"],
    ),
    lex(
        "変更",
        "へんこう",
        WordKind::SuruNoun,
        Some("N3"),
        &["change", "modification"],
    ),
    lex(
        "留学",
        "りゅうがく",
        WordKind::SuruNoun,
        Some("N4"),
        &["studying abroad"],
    ),
    lex(
        "上達",
        "じょうたつ",
        WordKind::SuruNoun,
        Some("N2"),
        &["improvement", "progress"],
    ),
    lex(
        "説明",
        "せつめい",
        WordKind::SuruNoun,
        Some("N4"),
        &["explanation"],
    ),
    lex(
        "準備",
        "じゅんび",
        WordKind::SuruNoun,
        Some("N4"),
        &["preparation"],
    ),
    lex(
        "確認",
        "かくにん",
        WordKind::SuruNoun,
        Some("N3"),
        &["confirmation", "verification"],
    ),
    lex(
        "参加",
        "さんか",
        WordKind::SuruNoun,
        Some("N3"),
        &["participation"],
    ),
    lex(
        "紹介",
        "しょうかい",
        WordKind::SuruNoun,
        Some("N4"),
        &["introduction"],
    ),
    lex(
        "案内",
        "あんない",
        WordKind::SuruNoun,
        Some("N4"),
        &["guidance", "showing around"],
    ),
    lex(
        "利用",
        "りよう",
        WordKind::SuruNoun,
        Some("N4"),
        &["use", "utilization"],
    ),
    lex(
        "努力",
        "どりょく",
        WordKind::SuruNoun,
        Some("N3"),
        &["effort", "endeavor"],
    ),
    lex(
        "協力",
        "きょうりょく",
        WordKind::SuruNoun,
        Some("N3"),
        &["cooperation"],
    ),
    lex(
        "理解",
        "りかい",
        WordKind::SuruNoun,
        Some("N3"),
        &["understanding", "comprehension"],
    ),
    lex(
        "連絡",
        "れんらく",
        WordKind::SuruNoun,
        Some("N4"),
        &["contact", "communication"],
    ),
    lex(
        "相談",
        "そうだん",
        WordKind::SuruNoun,
        Some("N4"),
        &["consultation", "discussion"],
    ),
    lex(
        "報告",
        "ほうこく",
        WordKind::SuruNoun,
        Some("N3"),
        &["report"],
    ),
    lex(
        "発表",
        "はっぴょう",
        WordKind::SuruNoun,
        Some("N3"),
        &["announcement", "presentation"],
    ),
    lex(
        "研究",
        "けんきゅう",
        WordKind::SuruNoun,
        Some("N4"),
        &["research", "study"],
    ),
    lex(
        "結婚",
        "けっこん",
        WordKind::SuruNoun,
        Some("N5"),
        &["marriage"],
    ),
    lex(
        "卒業",
        "そつぎょう",
        WordKind::SuruNoun,
        Some("N4"),
        &["graduation"],
    ),
    lex(
        "心配",
        "しんぱい",
        WordKind::SuruNoun,
        Some("N4"),
        &["worry", "concern"],
    ),
    lex(
        "安心",
        "あんしん",
        WordKind::SuruNoun,
        Some("N4"),
        &["relief", "peace of mind"],
    ),
    lex(
        "注意",
        "ちゅうい",
        WordKind::SuruNoun,
        Some("N4"),
        &["caution", "attention"],
    ),
    lex(
        "成功",
        "せいこう",
        WordKind::SuruNoun,
        Some("N3"),
        &["success"],
    ),
    lex(
        "失敗",
        "しっぱい",
        WordKind::SuruNoun,
        Some("N4"),
        &["failure", "mistake"],
    ),
    lex(
        "解決",
        "かいけつ",
        WordKind::SuruNoun,
        Some("N3"),
        &["solution", "resolution"],
    ),
    lex(
        "荷物",
        "にもつ",
        WordKind::Noun,
        Some("N5"),
        &["luggage", "baggage"],
    ),
    lex(
        "全部",
        "ぜんぶ",
        WordKind::Noun,
        Some("N5"),
        &["all", "entire", "everything"],
    ),
    lex("半分", "はんぶん", WordKind::Noun, Some("N5"), &["half"]),
    lex(
        "本当",
        "ほんとう",
        WordKind::Noun,
        Some("N5"),
        &["truth", "reality", "really"],
    ),
    lex(
        "早め",
        "はやめ",
        WordKind::Noun,
        Some("N3"),
        &["a little early", "on the early side"],
    ),
    lex(
        "夜更かし",
        "よふかし",
        WordKind::SuruNoun,
        Some("N3"),
        &["staying up late"],
    ),
    lex(
        "物",
        "もの",
        WordKind::Noun,
        Some("N5"),
        &["thing", "object"],
    ),
    lex(
        "もの",
        "もの",
        WordKind::Noun,
        Some("N5"),
        &["thing", "object"],
    ),
    lex(
        "事",
        "こと",
        WordKind::Noun,
        Some("N5"),
        &["thing", "matter", "abstract fact"],
    ),
    lex(
        "こと",
        "こと",
        WordKind::Noun,
        Some("N5"),
        &["thing", "matter", "nominalizer"],
    ),
    lex(
        "ため",
        "ため",
        WordKind::Noun,
        Some("N4"),
        &["sake", "benefit", "purpose"],
    ),
    // ==================== Verbs (Irregular, Ichidan, Godan) ====================
    lex(
        "する",
        "する",
        WordKind::SuruVerb,
        Some("N5"),
        &["to do", "to make"],
    ),
    lex("来る", "くる", WordKind::KuruVerb, Some("N5"), &["to come"]),
    lex(
        "くる",
        "くる",
        WordKind::KuruVerb,
        Some("N5"),
        &["to come", "to become (auxiliary)"],
    ),
    lex(
        "ある",
        "ある",
        WordKind::Godan,
        Some("N5"),
        &["to exist (inanimate)", "to have"],
    ),
    lex(
        "いる",
        "いる",
        WordKind::Ichidan,
        Some("N5"),
        &["to exist (animate)", "ongoing state (~ている)"],
    ),
    lex("なる", "なる", WordKind::Godan, Some("N5"), &["to become"]),
    lex("行く", "いく", WordKind::Godan, Some("N5"), &["to go"]),
    lex(
        "いく",
        "いく",
        WordKind::Godan,
        Some("N5"),
        &["to go", "to continue (auxiliary)"],
    ),
    lex(
        "行う",
        "おこなう",
        WordKind::Godan,
        Some("N3"),
        &["to perform", "to carry out", "to hold (an event)"],
    ),
    lex(
        "帰る",
        "かえる",
        WordKind::Godan,
        Some("N5"),
        &["to return home"],
    ),
    lex(
        "出る",
        "でる",
        WordKind::Ichidan,
        Some("N5"),
        &["to leave", "to exit", "to attend"],
    ),
    lex("入る", "はいる", WordKind::Godan, Some("N5"), &["to enter"]),
    lex(
        "入れる",
        "いれる",
        WordKind::Ichidan,
        Some("N5"),
        &["to put in", "to insert"],
    ),
    lex(
        "出す",
        "だす",
        WordKind::Godan,
        Some("N5"),
        &["to take out", "to submit"],
    ),
    lex(
        "食べる",
        "たべる",
        WordKind::Ichidan,
        Some("N5"),
        &["to eat"],
    ),
    lex("飲む", "のむ", WordKind::Godan, Some("N5"), &["to drink"]),
    lex(
        "見る",
        "みる",
        WordKind::Ichidan,
        Some("N5"),
        &["to see", "to watch", "to look at"],
    ),
    lex(
        "みる",
        "みる",
        WordKind::Ichidan,
        Some("N4"),
        &["to try doing (~てみる)", "to see"],
    ),
    lex(
        "聞く",
        "きく",
        WordKind::Godan,
        Some("N5"),
        &["to listen", "to hear", "to ask"],
    ),
    lex(
        "話す",
        "はなす",
        WordKind::Godan,
        Some("N5"),
        &["to speak", "to talk"],
    ),
    lex(
        "言う",
        "いう",
        WordKind::Godan,
        Some("N5"),
        &["to say", "to tell"],
    ),
    lex("読む", "よむ", WordKind::Godan, Some("N5"), &["to read"]),
    lex("書く", "かく", WordKind::Godan, Some("N5"), &["to write"]),
    lex("買う", "かう", WordKind::Godan, Some("N5"), &["to buy"]),
    lex("売る", "うる", WordKind::Godan, Some("N5"), &["to sell"]),
    lex(
        "作る",
        "つくる",
        WordKind::Godan,
        Some("N5"),
        &["to make", "to create"],
    ),
    lex("使う", "つかう", WordKind::Godan, Some("N5"), &["to use"]),
    lex(
        "持つ",
        "もつ",
        WordKind::Godan,
        Some("N5"),
        &["to hold", "to possess"],
    ),
    lex("待つ", "まつ", WordKind::Godan, Some("N5"), &["to wait"]),
    lex(
        "取る",
        "とる",
        WordKind::Godan,
        Some("N5"),
        &["to take", "to pick up"],
    ),
    lex(
        "撮る",
        "とる",
        WordKind::Godan,
        Some("N5"),
        &["to take (a photo)"],
    ),
    lex(
        "渡す",
        "わたす",
        WordKind::Godan,
        Some("N5"),
        &["to hand over"],
    ),
    lex("送る", "おくる", WordKind::Godan, Some("N4"), &["to send"]),
    lex(
        "届く",
        "とどく",
        WordKind::Godan,
        Some("N4"),
        &["to reach", "to arrive"],
    ),
    lex(
        "届ける",
        "とどける",
        WordKind::Ichidan,
        Some("N4"),
        &["to deliver"],
    ),
    lex(
        "開ける",
        "あける",
        WordKind::Ichidan,
        Some("N5"),
        &["to open (transitive)"],
    ),
    lex(
        "開く",
        "あく",
        WordKind::Godan,
        Some("N5"),
        &["to open (intransitive)"],
    ),
    lex(
        "閉める",
        "しめる",
        WordKind::Ichidan,
        Some("N5"),
        &["to close (transitive)"],
    ),
    lex(
        "閉まる",
        "しまる",
        WordKind::Godan,
        Some("N5"),
        &["to close (intransitive)"],
    ),
    lex(
        "始まる",
        "はじまる",
        WordKind::Godan,
        Some("N5"),
        &["to begin (intransitive)"],
    ),
    lex(
        "始める",
        "はじめる",
        WordKind::Ichidan,
        Some("N4"),
        &["to start (transitive)"],
    ),
    lex(
        "終わる",
        "おわる",
        WordKind::Godan,
        Some("N5"),
        &["to end", "to finish"],
    ),
    lex(
        "起きる",
        "おきる",
        WordKind::Ichidan,
        Some("N5"),
        &["to wake up", "to happen"],
    ),
    lex(
        "寝る",
        "ねる",
        WordKind::Ichidan,
        Some("N5"),
        &["to sleep", "to go to bed"],
    ),
    lex(
        "休む",
        "やすむ",
        WordKind::Godan,
        Some("N5"),
        &["to rest", "to take a day off"],
    ),
    lex(
        "働く",
        "はたらく",
        WordKind::Godan,
        Some("N5"),
        &["to work"],
    ),
    lex(
        "遊ぶ",
        "あそぶ",
        WordKind::Godan,
        Some("N5"),
        &["to play", "to hang out"],
    ),
    lex("歩く", "あるく", WordKind::Godan, Some("N5"), &["to walk"]),
    lex("走る", "はしる", WordKind::Godan, Some("N5"), &["to run"]),
    lex("泳ぐ", "およぐ", WordKind::Godan, Some("N5"), &["to swim"]),
    lex(
        "飛ぶ",
        "とぶ",
        WordKind::Godan,
        Some("N5"),
        &["to fly", "to jump"],
    ),
    lex(
        "登る",
        "のぼる",
        WordKind::Godan,
        Some("N5"),
        &["to climb", "to ascend"],
    ),
    lex(
        "降りる",
        "おりる",
        WordKind::Ichidan,
        Some("N5"),
        &["to get off", "to descend"],
    ),
    lex(
        "乗る",
        "のる",
        WordKind::Godan,
        Some("N5"),
        &["to ride", "to board"],
    ),
    lex(
        "乗り換える",
        "のりかえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to transfer (trains/buses)"],
    ),
    lex(
        "着く",
        "つく",
        WordKind::Godan,
        Some("N5"),
        &["to arrive at"],
    ),
    lex(
        "着る",
        "きる",
        WordKind::Ichidan,
        Some("N5"),
        &["to wear (upper body)"],
    ),
    lex(
        "脱ぐ",
        "ぬぐ",
        WordKind::Godan,
        Some("N5"),
        &["to take off (clothes/shoes)"],
    ),
    lex("洗う", "あらう", WordKind::Godan, Some("N5"), &["to wash"]),
    lex("知る", "しる", WordKind::Godan, Some("N5"), &["to know"]),
    lex(
        "分かる",
        "わかる",
        WordKind::Godan,
        Some("N5"),
        &["to understand", "to be clear"],
    ),
    lex(
        "わかる",
        "わかる",
        WordKind::Godan,
        Some("N5"),
        &["to understand"],
    ),
    lex(
        "覚える",
        "おぼえる",
        WordKind::Ichidan,
        Some("N5"),
        &["to memorize", "to remember"],
    ),
    lex(
        "忘れる",
        "わすれる",
        WordKind::Ichidan,
        Some("N5"),
        &["to forget"],
    ),
    lex(
        "考える",
        "かんがえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to think", "to consider"],
    ),
    lex(
        "思う",
        "おもう",
        WordKind::Godan,
        Some("N4"),
        &["to think", "to feel"],
    ),
    lex(
        "信じる",
        "しんじる",
        WordKind::Ichidan,
        Some("N3"),
        &["to believe", "to trust"],
    ),
    lex(
        "決める",
        "きめる",
        WordKind::Ichidan,
        Some("N4"),
        &["to decide"],
    ),
    lex(
        "決まる",
        "きまる",
        WordKind::Godan,
        Some("N4"),
        &["to be decided"],
    ),
    lex(
        "選ぶ",
        "えらぶ",
        WordKind::Godan,
        Some("N4"),
        &["to choose", "to select"],
    ),
    lex(
        "探す",
        "さがす",
        WordKind::Godan,
        Some("N4"),
        &["to search for", "to look for"],
    ),
    lex(
        "見つける",
        "みつける",
        WordKind::Ichidan,
        Some("N4"),
        &["to find"],
    ),
    lex(
        "見つかる",
        "みつかる",
        WordKind::Godan,
        Some("N4"),
        &["to be found"],
    ),
    lex(
        "教える",
        "おしえる",
        WordKind::Ichidan,
        Some("N5"),
        &["to teach", "to tell"],
    ),
    lex(
        "習う",
        "ならう",
        WordKind::Godan,
        Some("N5"),
        &["to learn (from someone)"],
    ),
    lex(
        "学ぶ",
        "まなぶ",
        WordKind::Godan,
        Some("N3"),
        &["to study", "to learn"],
    ),
    lex(
        "伝える",
        "つたえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to convey", "to report"],
    ),
    lex(
        "手伝う",
        "てつだう",
        WordKind::Godan,
        Some("N4"),
        &["to help", "to assist"],
    ),
    lex(
        "助ける",
        "たすける",
        WordKind::Ichidan,
        Some("N3"),
        &["to save", "to rescue"],
    ),
    lex(
        "守る",
        "まもる",
        WordKind::Godan,
        Some("N3"),
        &["to protect", "to obey"],
    ),
    lex(
        "変える",
        "かえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to change (transitive)"],
    ),
    lex(
        "変わる",
        "かわる",
        WordKind::Godan,
        Some("N4"),
        &["to change (intransitive)"],
    ),
    lex(
        "直す",
        "なおす",
        WordKind::Godan,
        Some("N4"),
        &["to fix", "to correct"],
    ),
    lex(
        "直る",
        "なおる",
        WordKind::Godan,
        Some("N4"),
        &["to be fixed"],
    ),
    lex(
        "治る",
        "なおる",
        WordKind::Godan,
        Some("N4"),
        &["to recover", "to heal"],
    ),
    lex(
        "壊す",
        "こわす",
        WordKind::Godan,
        Some("N4"),
        &["to break (transitive)"],
    ),
    lex(
        "壊れる",
        "こわれる",
        WordKind::Ichidan,
        Some("N4"),
        &["to break (intransitive)"],
    ),
    lex("切る", "きる", WordKind::Godan, Some("N5"), &["to cut"]),
    lex(
        "落とす",
        "おとす",
        WordKind::Godan,
        Some("N4"),
        &["to drop"],
    ),
    lex(
        "落ちる",
        "おちる",
        WordKind::Ichidan,
        Some("N4"),
        &["to fall"],
    ),
    lex(
        "上げる",
        "あげる",
        WordKind::Ichidan,
        Some("N5"),
        &["to raise", "to give"],
    ),
    lex(
        "上がる",
        "あがる",
        WordKind::Godan,
        Some("N4"),
        &["to rise", "to go up"],
    ),
    lex(
        "下げる",
        "さげる",
        WordKind::Ichidan,
        Some("N4"),
        &["to lower"],
    ),
    lex(
        "下がる",
        "さがる",
        WordKind::Godan,
        Some("N4"),
        &["to go down", "to drop"],
    ),
    lex(
        "増える",
        "ふえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to increase (intransitive)"],
    ),
    lex(
        "増やす",
        "ふやす",
        WordKind::Godan,
        Some("N3"),
        &["to increase (transitive)"],
    ),
    lex(
        "減る",
        "へる",
        WordKind::Godan,
        Some("N3"),
        &["to decrease"],
    ),
    lex(
        "減らす",
        "へらす",
        WordKind::Godan,
        Some("N3"),
        &["to reduce"],
    ),
    lex(
        "続ける",
        "つづける",
        WordKind::Ichidan,
        Some("N4"),
        &["to continue (transitive)"],
    ),
    lex(
        "続く",
        "つづく",
        WordKind::Godan,
        Some("N4"),
        &["to continue (intransitive)"],
    ),
    lex(
        "止める",
        "とめる",
        WordKind::Ichidan,
        Some("N4"),
        &["to stop (transitive)"],
    ),
    lex(
        "止まる",
        "とまる",
        WordKind::Godan,
        Some("N5"),
        &["to stop (intransitive)"],
    ),
    lex(
        "やめる",
        "やめる",
        WordKind::Ichidan,
        Some("N4"),
        &["to quit", "to stop doing"],
    ),
    lex(
        "頑張る",
        "がんばる",
        WordKind::Godan,
        Some("N4"),
        &["to do one's best", "to persevere"],
    ),
    lex(
        "慣れる",
        "なれる",
        WordKind::Ichidan,
        Some("N4"),
        &["to get used to"],
    ),
    lex(
        "遅れる",
        "おくれる",
        WordKind::Ichidan,
        Some("N4"),
        &["to be late", "to be delayed"],
    ),
    lex("急ぐ", "いそぐ", WordKind::Godan, Some("N4"), &["to hurry"]),
    lex(
        "近づく",
        "ちかづく",
        WordKind::Godan,
        Some("N3"),
        &["to approach", "to draw near"],
    ),
    lex(
        "離れる",
        "はなれる",
        WordKind::Ichidan,
        Some("N3"),
        &["to separate", "to move away"],
    ),
    lex(
        "降る",
        "ふる",
        WordKind::Godan,
        Some("N5"),
        &["to fall (rain/snow)"],
    ),
    lex(
        "晴れる",
        "はれる",
        WordKind::Ichidan,
        Some("N5"),
        &["to clear up (weather)"],
    ),
    lex(
        "曇る",
        "くもる",
        WordKind::Godan,
        Some("N5"),
        &["to become cloudy"],
    ),
    lex(
        "吹く",
        "ふく",
        WordKind::Godan,
        Some("N5"),
        &["to blow (wind)"],
    ),
    lex("咲く", "さく", WordKind::Godan, Some("N5"), &["to bloom"]),
    lex(
        "笑う",
        "わらう",
        WordKind::Godan,
        Some("N4"),
        &["to laugh", "to smile"],
    ),
    lex("泣く", "なく", WordKind::Godan, Some("N4"), &["to cry"]),
    lex(
        "怒る",
        "おこる",
        WordKind::Godan,
        Some("N4"),
        &["to get angry", "to scold"],
    ),
    lex(
        "喜ぶ",
        "よろこぶ",
        WordKind::Godan,
        Some("N4"),
        &["to be delighted", "to rejoice"],
    ),
    lex(
        "驚く",
        "おどろく",
        WordKind::Godan,
        Some("N4"),
        &["to be surprised"],
    ),
    lex(
        "困る",
        "こまる",
        WordKind::Godan,
        Some("N5"),
        &["to be troubled"],
    ),
    lex(
        "疲れる",
        "つかれる",
        WordKind::Ichidan,
        Some("N5"),
        &["to get tired"],
    ),
    lex(
        "住む",
        "すむ",
        WordKind::Godan,
        Some("N5"),
        &["to live", "to reside"],
    ),
    lex(
        "通う",
        "かよう",
        WordKind::Godan,
        Some("N4"),
        &["to commute", "to attend regularly"],
    ),
    lex(
        "出かける",
        "でかける",
        WordKind::Ichidan,
        Some("N5"),
        &["to go out"],
    ),
    lex(
        "集まる",
        "あつまる",
        WordKind::Godan,
        Some("N4"),
        &["to gather (intransitive)"],
    ),
    lex(
        "集める",
        "あつめる",
        WordKind::Ichidan,
        Some("N4"),
        &["to collect", "to gather"],
    ),
    lex(
        "並べる",
        "ならべる",
        WordKind::Ichidan,
        Some("N5"),
        &["to line up (transitive)"],
    ),
    lex(
        "並ぶ",
        "ならぶ",
        WordKind::Godan,
        Some("N5"),
        &["to line up (intransitive)"],
    ),
    lex(
        "置く",
        "おく",
        WordKind::Godan,
        Some("N5"),
        &["to place", "to put"],
    ),
    lex(
        "おく",
        "おく",
        WordKind::Godan,
        Some("N4"),
        &["to do in advance (~ておく)", "to leave as is"],
    ),
    lex(
        "しまう",
        "しまう",
        WordKind::Godan,
        Some("N4"),
        &["to finish completely / accidentally (~てしまう)"],
    ),
    lex(
        "残る",
        "のこる",
        WordKind::Godan,
        Some("N4"),
        &["to remain", "to be left over"],
    ),
    lex(
        "残す",
        "のこす",
        WordKind::Godan,
        Some("N3"),
        &["to leave behind"],
    ),
    lex(
        "足りる",
        "たりる",
        WordKind::Ichidan,
        Some("N4"),
        &["to be sufficient", "to be enough"],
    ),
    lex("勝つ", "かつ", WordKind::Godan, Some("N4"), &["to win"]),
    lex(
        "負ける",
        "まける",
        WordKind::Ichidan,
        Some("N4"),
        &["to lose", "to be defeated"],
    ),
    lex(
        "乱れる",
        "みだれる",
        WordKind::Ichidan,
        Some("N2"),
        &["to be disrupted", "to be thrown into disorder"],
    ),
    lex(
        "堪える",
        "たえる",
        WordKind::Ichidan,
        Some("N1"),
        &["to endure", "to be worthy of"],
    ),
    lex(
        "耐える",
        "たえる",
        WordKind::Ichidan,
        Some("N2"),
        &["to withstand", "to bear"],
    ),
    lex(
        "受ける",
        "うける",
        WordKind::Ichidan,
        Some("N4"),
        &["to receive", "to take (an exam)"],
    ),
    lex(
        "渡る",
        "わたる",
        WordKind::Godan,
        Some("N5"),
        &["to cross over"],
    ),
    lex(
        "曲がる",
        "まがる",
        WordKind::Godan,
        Some("N5"),
        &["to turn", "to bend"],
    ),
    lex(
        "進む",
        "すすむ",
        WordKind::Godan,
        Some("N4"),
        &["to advance", "to move forward"],
    ),
    lex(
        "戻る",
        "もどる",
        WordKind::Godan,
        Some("N4"),
        &["to turn back", "to return"],
    ),
    lex(
        "返す",
        "かえす",
        WordKind::Godan,
        Some("N5"),
        &["to return (something)"],
    ),
    lex(
        "借りる",
        "かりる",
        WordKind::Ichidan,
        Some("N5"),
        &["to borrow"],
    ),
    lex("貸す", "かす", WordKind::Godan, Some("N5"), &["to lend"]),
    lex("払う", "はらう", WordKind::Godan, Some("N4"), &["to pay"]),
    lex(
        "違う",
        "ちがう",
        WordKind::Godan,
        Some("N5"),
        &["to differ", "to be wrong"],
    ),
    lex(
        "比べる",
        "くらべる",
        WordKind::Ichidan,
        Some("N4"),
        &["to compare"],
    ),
    lex(
        "調べる",
        "しらべる",
        WordKind::Ichidan,
        Some("N4"),
        &["to investigate", "to look up"],
    ),
    lex(
        "できる",
        "できる",
        WordKind::Ichidan,
        Some("N5"),
        &["to be able to", "can do", "to be completed"],
    ),
    lex(
        "出来る",
        "できる",
        WordKind::Ichidan,
        Some("N5"),
        &["to be able to", "can do"],
    ),
    lex(
        "くれる",
        "くれる",
        WordKind::Ichidan,
        Some("N4"),
        &["to give (to speaker)"],
    ),
    lex(
        "あげる",
        "あげる",
        WordKind::Ichidan,
        Some("N5"),
        &["to give"],
    ),
    lex(
        "もらう",
        "もらう",
        WordKind::Godan,
        Some("N5"),
        &["to receive"],
    ),
    lex(
        "消す",
        "けす",
        WordKind::Godan,
        Some("N5"),
        &["to turn off", "to erase"],
    ),
    lex(
        "消える",
        "きえる",
        WordKind::Ichidan,
        Some("N4"),
        &["to disappear", "to go out"],
    ),
    lex(
        "かける",
        "かける",
        WordKind::Ichidan,
        Some("N5"),
        &["to hang", "to call", "to spend"],
    ),
    lex(
        "かかる",
        "かかる",
        WordKind::Godan,
        Some("N5"),
        &["to take (time/money)", "to hang"],
    ),
    // ==================== い-Adjectives ====================
    lex(
        "ない",
        "ない",
        WordKind::IAdj,
        Some("N5"),
        &["not exist", "nonexistent"],
    ),
    lex(
        "いい",
        "いい",
        WordKind::IAdj,
        Some("N5"),
        &["good", "fine"],
    ),
    lex(
        "良い",
        "よい",
        WordKind::IAdj,
        Some("N5"),
        &["good", "fine"],
    ),
    lex(
        "よい",
        "よい",
        WordKind::IAdj,
        Some("N5"),
        &["good", "fine"],
    ),
    lex(
        "悪い",
        "わるい",
        WordKind::IAdj,
        Some("N5"),
        &["bad", "poor"],
    ),
    lex(
        "大きい",
        "おおきい",
        WordKind::IAdj,
        Some("N5"),
        &["big", "large"],
    ),
    lex(
        "小さい",
        "ちいさい",
        WordKind::IAdj,
        Some("N5"),
        &["small", "little"],
    ),
    lex(
        "高い",
        "たかい",
        WordKind::IAdj,
        Some("N5"),
        &["high", "tall", "expensive"],
    ),
    lex(
        "低い",
        "ひくい",
        WordKind::IAdj,
        Some("N5"),
        &["low", "short"],
    ),
    lex(
        "安い",
        "やすい",
        WordKind::IAdj,
        Some("N5"),
        &["cheap", "inexpensive"],
    ),
    lex(
        "新しい",
        "あたらしい",
        WordKind::IAdj,
        Some("N5"),
        &["new", "fresh"],
    ),
    lex(
        "古い",
        "ふるい",
        WordKind::IAdj,
        Some("N5"),
        &["old (things)"],
    ),
    lex("長い", "ながい", WordKind::IAdj, Some("N5"), &["long"]),
    lex("短い", "みじかい", WordKind::IAdj, Some("N5"), &["short"]),
    lex(
        "広い",
        "ひろい",
        WordKind::IAdj,
        Some("N5"),
        &["spacious", "wide"],
    ),
    lex(
        "狭い",
        "せまい",
        WordKind::IAdj,
        Some("N5"),
        &["narrow", "cramped"],
    ),
    lex(
        "多い",
        "おおい",
        WordKind::IAdj,
        Some("N5"),
        &["many", "much"],
    ),
    lex(
        "少ない",
        "すくない",
        WordKind::IAdj,
        Some("N5"),
        &["few", "little"],
    ),
    lex(
        "早い",
        "はやい",
        WordKind::IAdj,
        Some("N5"),
        &["early", "fast"],
    ),
    lex(
        "速い",
        "はやい",
        WordKind::IAdj,
        Some("N5"),
        &["fast", "quick"],
    ),
    lex(
        "遅い",
        "おそい",
        WordKind::IAdj,
        Some("N5"),
        &["slow", "late"],
    ),
    lex(
        "近い",
        "ちかい",
        WordKind::IAdj,
        Some("N5"),
        &["near", "close"],
    ),
    lex(
        "遠い",
        "とおい",
        WordKind::IAdj,
        Some("N5"),
        &["far", "distant"],
    ),
    lex("強い", "つよい", WordKind::IAdj, Some("N5"), &["strong"]),
    lex("弱い", "よわい", WordKind::IAdj, Some("N5"), &["weak"]),
    lex("重い", "おもい", WordKind::IAdj, Some("N5"), &["heavy"]),
    lex(
        "軽い",
        "かるい",
        WordKind::IAdj,
        Some("N5"),
        &["light (weight)"],
    ),
    lex(
        "暑い",
        "あつい",
        WordKind::IAdj,
        Some("N5"),
        &["hot (weather)"],
    ),
    lex(
        "熱い",
        "あつい",
        WordKind::IAdj,
        Some("N5"),
        &["hot (to touch)"],
    ),
    lex(
        "寒い",
        "さむい",
        WordKind::IAdj,
        Some("N5"),
        &["cold (weather)"],
    ),
    lex(
        "冷たい",
        "つめたい",
        WordKind::IAdj,
        Some("N5"),
        &["cold (to touch)"],
    ),
    lex(
        "温かい",
        "あたたかい",
        WordKind::IAdj,
        Some("N5"),
        &["warm (objects/kindness)"],
    ),
    lex(
        "暖かい",
        "あたたかい",
        WordKind::IAdj,
        Some("N5"),
        &["warm (weather)"],
    ),
    lex(
        "涼しい",
        "すずしい",
        WordKind::IAdj,
        Some("N5"),
        &["cool", "refreshing"],
    ),
    lex(
        "明るい",
        "あかるい",
        WordKind::IAdj,
        Some("N5"),
        &["bright", "cheerful"],
    ),
    lex(
        "暗い",
        "くらい",
        WordKind::IAdj,
        Some("N5"),
        &["dark", "gloomy"],
    ),
    lex("白い", "しろい", WordKind::IAdj, Some("N5"), &["white"]),
    lex("黒い", "くろい", WordKind::IAdj, Some("N5"), &["black"]),
    lex("赤い", "あかい", WordKind::IAdj, Some("N5"), &["red"]),
    lex("青い", "あおい", WordKind::IAdj, Some("N5"), &["blue"]),
    lex(
        "美しい",
        "うつくしい",
        WordKind::IAdj,
        Some("N4"),
        &["beautiful", "lovely"],
    ),
    lex(
        "可愛い",
        "かわいい",
        WordKind::IAdj,
        Some("N5"),
        &["cute", "adorable"],
    ),
    lex(
        "かわいい",
        "かわいい",
        WordKind::IAdj,
        Some("N5"),
        &["cute", "adorable"],
    ),
    lex(
        "楽しい",
        "たのしい",
        WordKind::IAdj,
        Some("N5"),
        &["fun", "enjoyable"],
    ),
    lex(
        "嬉しい",
        "うれしい",
        WordKind::IAdj,
        Some("N4"),
        &["happy", "glad"],
    ),
    lex("悲しい", "かなしい", WordKind::IAdj, Some("N4"), &["sad"]),
    lex(
        "寂しい",
        "さびしい",
        WordKind::IAdj,
        Some("N4"),
        &["lonely"],
    ),
    lex(
        "怖い",
        "こわい",
        WordKind::IAdj,
        Some("N4"),
        &["scary", "frightening"],
    ),
    lex(
        "痛い",
        "いたい",
        WordKind::IAdj,
        Some("N5"),
        &["painful", "sore"],
    ),
    lex("甘い", "あまい", WordKind::IAdj, Some("N5"), &["sweet"]),
    lex(
        "辛い",
        "からい",
        WordKind::IAdj,
        Some("N5"),
        &["spicy", "hot"],
    ),
    lex(
        "美味しい",
        "おいしい",
        WordKind::IAdj,
        Some("N5"),
        &["delicious", "tasty"],
    ),
    lex(
        "おいしい",
        "おいしい",
        WordKind::IAdj,
        Some("N5"),
        &["delicious", "tasty"],
    ),
    lex(
        "難しい",
        "むずかしい",
        WordKind::IAdj,
        Some("N5"),
        &["difficult", "hard"],
    ),
    lex(
        "易しい",
        "やさしい",
        WordKind::IAdj,
        Some("N5"),
        &["easy", "simple"],
    ),
    lex(
        "優しい",
        "やさしい",
        WordKind::IAdj,
        Some("N4"),
        &["kind", "gentle"],
    ),
    lex(
        "厳しい",
        "きびしい",
        WordKind::IAdj,
        Some("N4"),
        &["strict", "severe"],
    ),
    lex(
        "忙しい",
        "いそがしい",
        WordKind::IAdj,
        Some("N5"),
        &["busy"],
    ),
    lex(
        "面白い",
        "おもしろい",
        WordKind::IAdj,
        Some("N5"),
        &["interesting", "funny"],
    ),
    lex(
        "つまらない",
        "つまらない",
        WordKind::IAdj,
        Some("N5"),
        &["boring", "dull"],
    ),
    lex("眠い", "ねむい", WordKind::IAdj, Some("N4"), &["sleepy"]),
    lex(
        "正しい",
        "ただしい",
        WordKind::IAdj,
        Some("N4"),
        &["correct", "right"],
    ),
    lex(
        "素晴らしい",
        "すばらしい",
        WordKind::IAdj,
        Some("N4"),
        &["wonderful", "splendid"],
    ),
    lex(
        "危ない",
        "あぶない",
        WordKind::IAdj,
        Some("N5"),
        &["dangerous"],
    ),
    lex("若い", "わかい", WordKind::IAdj, Some("N5"), &["young"]),
    lex(
        "欲しい",
        "ほしい",
        WordKind::IAdj,
        Some("N5"),
        &["wanted", "desired"],
    ),
    lex(
        "ほしい",
        "ほしい",
        WordKind::IAdj,
        Some("N5"),
        &["wanted", "desired"],
    ),
    lex(
        "よろしい",
        "よろしい",
        WordKind::IAdj,
        Some("N4"),
        &["good", "all right (formal)"],
    ),
    // ==================== な-Adjectives ====================
    lex(
        "静か",
        "しずか",
        WordKind::NaAdj,
        Some("N5"),
        &["quiet", "peaceful"],
    ),
    lex(
        "賑やか",
        "にぎやか",
        WordKind::NaAdj,
        Some("N5"),
        &["lively", "bustling"],
    ),
    lex(
        "綺麗",
        "きれい",
        WordKind::NaAdj,
        Some("N5"),
        &["pretty", "clean", "beautiful"],
    ),
    lex(
        "きれい",
        "きれい",
        WordKind::NaAdj,
        Some("N5"),
        &["pretty", "clean"],
    ),
    lex(
        "元気",
        "げんき",
        WordKind::NaAdj,
        Some("N5"),
        &["energetic", "healthy", "well"],
    ),
    lex(
        "暇",
        "ひま",
        WordKind::NaAdj,
        Some("N5"),
        &["free (time)", "unoccupied"],
    ),
    lex(
        "便利",
        "べんり",
        WordKind::NaAdj,
        Some("N5"),
        &["convenient", "handy"],
    ),
    lex(
        "不便",
        "ふべん",
        WordKind::NaAdj,
        Some("N4"),
        &["inconvenient"],
    ),
    lex("有名", "ゆうめい", WordKind::NaAdj, Some("N5"), &["famous"]),
    lex(
        "親切",
        "しんせつ",
        WordKind::NaAdj,
        Some("N4"),
        &["kind", "helpful"],
    ),
    lex(
        "丁寧",
        "ていねい",
        WordKind::NaAdj,
        Some("N4"),
        &["polite", "careful"],
    ),
    lex(
        "大好き",
        "だいすき",
        WordKind::NaAdj,
        Some("N5"),
        &["love", "very fond of"],
    ),
    lex(
        "好き",
        "すき",
        WordKind::NaAdj,
        Some("N5"),
        &["liked", "favorite"],
    ),
    lex(
        "嫌い",
        "きらい",
        WordKind::NaAdj,
        Some("N5"),
        &["disliked", "hated"],
    ),
    lex(
        "上手",
        "じょうず",
        WordKind::NaAdj,
        Some("N5"),
        &["skillful", "good at"],
    ),
    lex(
        "下手",
        "へた",
        WordKind::NaAdj,
        Some("N5"),
        &["unskillful", "poor at"],
    ),
    lex(
        "得意",
        "とくい",
        WordKind::NaAdj,
        Some("N3"),
        &["strong point", "good at"],
    ),
    lex(
        "苦手",
        "にがて",
        WordKind::NaAdj,
        Some("N3"),
        &["weak at", "not fond of"],
    ),
    lex(
        "大切",
        "たいせつ",
        WordKind::NaAdj,
        Some("N5"),
        &["important", "precious"],
    ),
    lex(
        "大事",
        "だいじ",
        WordKind::NaAdj,
        Some("N4"),
        &["important", "valuable"],
    ),
    lex(
        "必要",
        "ひつよう",
        WordKind::NaAdj,
        Some("N4"),
        &["necessary", "essential"],
    ),
    lex(
        "重要",
        "じゅうよう",
        WordKind::NaAdj,
        Some("N3"),
        &["important", "significant"],
    ),
    lex(
        "大変",
        "たいへん",
        WordKind::NaAdj,
        Some("N5"),
        &["tough", "hard", "very"],
    ),
    lex(
        "簡単",
        "かんたん",
        WordKind::NaAdj,
        Some("N4"),
        &["simple", "easy"],
    ),
    lex(
        "複雑",
        "ふくざつ",
        WordKind::NaAdj,
        Some("N4"),
        &["complex", "complicated"],
    ),
    lex(
        "安全",
        "あんぜん",
        WordKind::NaAdj,
        Some("N4"),
        &["safe", "safety"],
    ),
    lex(
        "危険",
        "きけん",
        WordKind::NaAdj,
        Some("N4"),
        &["dangerous", "danger"],
    ),
    lex(
        "自由",
        "じゆう",
        WordKind::NaAdj,
        Some("N4"),
        &["free", "freedom"],
    ),
    lex(
        "無理",
        "むり",
        WordKind::NaAdj,
        Some("N4"),
        &["impossible", "unreasonable", "overdoing"],
    ),
    lex(
        "素敵",
        "すてき",
        WordKind::NaAdj,
        Some("N4"),
        &["lovely", "wonderful"],
    ),
    lex(
        "立派",
        "りっぱ",
        WordKind::NaAdj,
        Some("N4"),
        &["splendid", "admirable"],
    ),
    lex(
        "丈夫",
        "じょうぶ",
        WordKind::NaAdj,
        Some("N5"),
        &["sturdy", "healthy"],
    ),
    lex(
        "真面目",
        "まじめ",
        WordKind::NaAdj,
        Some("N4"),
        &["serious", "earnest"],
    ),
    lex(
        "特別",
        "とくべつ",
        WordKind::NaAdj,
        Some("N4"),
        &["special"],
    ),
    lex(
        "普通",
        "ふつう",
        WordKind::NaAdj,
        Some("N4"),
        &["ordinary", "normal"],
    ),
    // ==================== Adverbs ====================
    lex(
        "少しずつ",
        "すこしずつ",
        WordKind::Adverb,
        Some("N4"),
        &["little by little", "gradually"],
    ),
    lex(
        "少し",
        "すこし",
        WordKind::Adverb,
        Some("N5"),
        &["a little", "a bit"],
    ),
    lex(
        "一緒に",
        "いっしょに",
        WordKind::Adverb,
        Some("N5"),
        &["together"],
    ),
    lex(
        "一緒",
        "いっしょ",
        WordKind::Noun,
        Some("N5"),
        &["together", "same"],
    ),
    lex(
        "とても",
        "とても",
        WordKind::Adverb,
        Some("N5"),
        &["very", "extremely"],
    ),
    lex(
        "すごく",
        "すごく",
        WordKind::Adverb,
        Some("N4"),
        &["terribly", "amazingly", "very"],
    ),
    lex(
        "かなり",
        "かなり",
        WordKind::Adverb,
        Some("N3"),
        &["considerably", "fairly"],
    ),
    lex(
        "ちょっと",
        "ちょっと",
        WordKind::Adverb,
        Some("N5"),
        &["a little", "just a moment"],
    ),
    lex(
        "あまり",
        "あまり",
        WordKind::Adverb,
        Some("N5"),
        &["not very (with negative)", "excessively"],
    ),
    lex(
        "全然",
        "ぜんぜん",
        WordKind::Adverb,
        Some("N5"),
        &["not at all (with negative)"],
    ),
    lex(
        "まったく",
        "まったく",
        WordKind::Adverb,
        Some("N3"),
        &["entirely", "not at all"],
    ),
    lex(
        "本当に",
        "ほんとうに",
        WordKind::Adverb,
        Some("N5"),
        &["really", "truly"],
    ),
    lex(
        "確かに",
        "たしかに",
        WordKind::Adverb,
        Some("N3"),
        &["surely", "certainly"],
    ),
    lex(
        "たしかに",
        "たしかに",
        WordKind::Adverb,
        Some("N3"),
        &["surely", "certainly"],
    ),
    lex(
        "確か",
        "たしか",
        WordKind::Adverb,
        Some("N3"),
        &["surely", "certainly"],
    ),
    lex(
        "たしか",
        "たしか",
        WordKind::Adverb,
        Some("N3"),
        &["surely", "certainly"],
    ),
    lex(
        "きっと",
        "きっと",
        WordKind::Adverb,
        Some("N4"),
        &["surely", "undoubtedly"],
    ),
    lex(
        "たぶん",
        "たぶん",
        WordKind::Adverb,
        Some("N4"),
        &["probably", "perhaps"],
    ),
    lex(
        "多分",
        "たぶん",
        WordKind::Adverb,
        Some("N4"),
        &["probably", "perhaps"],
    ),
    lex(
        "ぜひ",
        "ぜひ",
        WordKind::Adverb,
        Some("N4"),
        &["by all means", "certainly"],
    ),
    lex(
        "必ず",
        "かならず",
        WordKind::Adverb,
        Some("N4"),
        &["without fail", "certainly"],
    ),
    lex(
        "絶対",
        "ぜったい",
        WordKind::Adverb,
        Some("N3"),
        &["absolutely", "definitely"],
    ),
    lex(
        "ちょうど",
        "ちょうど",
        WordKind::Adverb,
        Some("N5"),
        &["just", "exactly"],
    ),
    lex(
        "やっと",
        "やっと",
        WordKind::Adverb,
        Some("N4"),
        &["at last", "finally"],
    ),
    lex(
        "ようやく",
        "ようやく",
        WordKind::Adverb,
        Some("N3"),
        &["finally", "at last"],
    ),
    lex(
        "すぐに",
        "すぐに",
        WordKind::Adverb,
        Some("N5"),
        &["immediately", "soon"],
    ),
    lex(
        "すぐ",
        "すぐ",
        WordKind::Adverb,
        Some("N5"),
        &["immediately", "right away"],
    ),
    lex(
        "もうすぐ",
        "もうすぐ",
        WordKind::Adverb,
        Some("N4"),
        &["soon", "before long"],
    ),
    lex(
        "もう一度",
        "もういちど",
        WordKind::Adverb,
        Some("N5"),
        &["once more", "again"],
    ),
    lex(
        "もう",
        "もう",
        WordKind::Adverb,
        Some("N5"),
        &["already", "anymore", "soon"],
    ),
    lex(
        "まだ",
        "まだ",
        WordKind::Adverb,
        Some("N5"),
        &["still", "not yet"],
    ),
    lex(
        "また",
        "また",
        WordKind::Adverb,
        Some("N5"),
        &["again", "also"],
    ),
    lex(
        "よく",
        "よく",
        WordKind::Adverb,
        Some("N5"),
        &["often", "well"],
    ),
    lex(
        "いつも",
        "いつも",
        WordKind::Adverb,
        Some("N5"),
        &["always"],
    ),
    lex(
        "たいてい",
        "たいてい",
        WordKind::Adverb,
        Some("N5"),
        &["usually", "mostly"],
    ),
    lex(
        "時々",
        "ときどき",
        WordKind::Adverb,
        Some("N5"),
        &["sometimes"],
    ),
    lex(
        "ときどき",
        "ときどき",
        WordKind::Adverb,
        Some("N5"),
        &["sometimes"],
    ),
    lex(
        "たまに",
        "たまに",
        WordKind::Adverb,
        Some("N3"),
        &["occasionally"],
    ),
    lex(
        "ほとんど",
        "ほとんど",
        WordKind::Adverb,
        Some("N4"),
        &["almost", "mostly"],
    ),
    lex(
        "すべて",
        "すべて",
        WordKind::Noun,
        Some("N3"),
        &["all", "everything"],
    ),
    lex(
        "全て",
        "すべて",
        WordKind::Noun,
        Some("N3"),
        &["all", "everything"],
    ),
    lex(
        "だいたい",
        "だいたい",
        WordKind::Adverb,
        Some("N4"),
        &["roughly", "mostly"],
    ),
    lex(
        "どんどん",
        "どんどん",
        WordKind::Adverb,
        Some("N4"),
        &["rapidly", "steadily"],
    ),
    lex(
        "だんだん",
        "だんだん",
        WordKind::Adverb,
        Some("N5"),
        &["gradually"],
    ),
    lex(
        "ゆっくり",
        "ゆっくり",
        WordKind::Adverb,
        Some("N5"),
        &["slowly", "at ease"],
    ),
    lex(
        "はっきり",
        "はっきり",
        WordKind::Adverb,
        Some("N4"),
        &["clearly", "distinctly"],
    ),
    lex(
        "しっかり",
        "しっかり",
        WordKind::Adverb,
        Some("N4"),
        &["firmly", "properly"],
    ),
    lex(
        "ずっと",
        "ずっと",
        WordKind::Adverb,
        Some("N4"),
        &["all along", "much more"],
    ),
    lex("もっと", "もっと", WordKind::Adverb, Some("N5"), &["more"]),
    lex(
        "一番",
        "いちばん",
        WordKind::Adverb,
        Some("N5"),
        &["most", "number one"],
    ),
    lex(
        "特に",
        "とくに",
        WordKind::Adverb,
        Some("N4"),
        &["especially", "particularly"],
    ),
    lex(
        "別に",
        "べつに",
        WordKind::Adverb,
        Some("N4"),
        &["not particularly"],
    ),
    lex(
        "決して",
        "けっして",
        WordKind::Adverb,
        Some("N3"),
        &["never", "by no means"],
    ),
    lex(
        "もちろん",
        "もちろん",
        WordKind::Adverb,
        Some("N4"),
        &["of course"],
    ),
    lex(
        "やはり",
        "やはり",
        WordKind::Adverb,
        Some("N4"),
        &["as expected", "after all"],
    ),
    lex(
        "やっぱり",
        "やっぱり",
        WordKind::Adverb,
        Some("N4"),
        &["as expected (casual)"],
    ),
    lex(
        "ついに",
        "ついに",
        WordKind::Adverb,
        Some("N3"),
        &["finally", "at last"],
    ),
    lex(
        "つい",
        "つい",
        WordKind::Adverb,
        Some("N3"),
        &["unintentionally", "just now"],
    ),
    lex(
        "そろそろ",
        "そろそろ",
        WordKind::Adverb,
        Some("N4"),
        &["soon", "it's about time"],
    ),
    lex(
        "まず",
        "まず",
        WordKind::Adverb,
        Some("N4"),
        &["first of all"],
    ),
    lex(
        "次に",
        "つぎに",
        WordKind::Adverb,
        Some("N4"),
        &["next", "secondly"],
    ),
    lex(
        "例えば",
        "たとえば",
        WordKind::Adverb,
        Some("N4"),
        &["for example"],
    ),
    lex(
        "たとえば",
        "たとえば",
        WordKind::Adverb,
        Some("N4"),
        &["for example"],
    ),
    lex("なぜ", "なぜ", WordKind::Adverb, Some("N5"), &["why"]),
    lex(
        "どうして",
        "どうして",
        WordKind::Adverb,
        Some("N5"),
        &["why", "how"],
    ),
    lex(
        "どう",
        "どう",
        WordKind::Adverb,
        Some("N5"),
        &["how", "in what way"],
    ),
    lex("いつ", "いつ", WordKind::Adverb, Some("N5"), &["when"]),
    lex(
        "いくら",
        "いくら",
        WordKind::Adverb,
        Some("N5"),
        &["how much"],
    ),
    lex(
        "いくつ",
        "いくつ",
        WordKind::Adverb,
        Some("N5"),
        &["how many", "how old"],
    ),
    lex(
        "いろいろ",
        "いろいろ",
        WordKind::NaAdj,
        Some("N5"),
        &["various"],
    ),
    lex(
        "なるべく",
        "なるべく",
        WordKind::Adverb,
        Some("N4"),
        &["as much as possible"],
    ),
    // ==================== Numbers & Counters ====================
    lex(
        "一つ",
        "ひとつ",
        WordKind::Number,
        Some("N5"),
        &["one (thing)"],
    ),
    lex(
        "二つ",
        "ふたつ",
        WordKind::Number,
        Some("N5"),
        &["two (things)"],
    ),
    lex(
        "三つ",
        "みっつ",
        WordKind::Number,
        Some("N5"),
        &["three (things)"],
    ),
    lex(
        "一人",
        "ひとり",
        WordKind::Number,
        Some("N5"),
        &["one person", "alone"],
    ),
    lex(
        "二人",
        "ふたり",
        WordKind::Number,
        Some("N5"),
        &["two people"],
    ),
    lex("一", "いち", WordKind::Number, Some("N5"), &["one"]),
    lex("二", "に", WordKind::Number, Some("N5"), &["two"]),
    lex("三", "さん", WordKind::Number, Some("N5"), &["three"]),
    lex("四", "よん", WordKind::Number, Some("N5"), &["four"]),
    lex("五", "ご", WordKind::Number, Some("N5"), &["five"]),
    lex("六", "ろく", WordKind::Number, Some("N5"), &["six"]),
    lex("七", "なな", WordKind::Number, Some("N5"), &["seven"]),
    lex("八", "はち", WordKind::Number, Some("N5"), &["eight"]),
    lex("九", "きゅう", WordKind::Number, Some("N5"), &["nine"]),
    lex("十", "じゅう", WordKind::Number, Some("N5"), &["ten"]),
    lex("百", "ひゃく", WordKind::Number, Some("N5"), &["hundred"]),
    lex("千", "せん", WordKind::Number, Some("N5"), &["thousand"]),
    lex(
        "万",
        "まん",
        WordKind::Number,
        Some("N5"),
        &["ten thousand"],
    ),
    lex("円", "えん", WordKind::Noun, Some("N5"), &["yen"]),
];

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_reading_lab_default_sample() {
        let sample = "毎日日本語を勉強しているおかげで、少しずつ日本の新聞が読めるようになりました。雨にもかかわらず、公園へ行くつもりです。";
        let analysis = analyze_japanese_text(sample, &WkSubjectLookup::default());

        assert_eq!(analysis.analyzer_engine, ANALYZER_ENGINE_NAME);

        let find_tok = |surf: &str| {
            analysis
                .tokens
                .iter()
                .find(|t| t.surface == surf)
                .unwrap_or_else(|| {
                    panic!(
                        "missing token `{surf}`; tokens were: {:?}",
                        analysis
                            .tokens
                            .iter()
                            .map(|t| (&t.surface, &t.lemma, &t.reading))
                            .collect::<Vec<_>>()
                    )
                })
        };

        let mainichi = find_tok("毎日");
        assert_eq!(mainichi.reading, "まいにち");
        assert_eq!(mainichi.ruby, "[毎日|まいにち]");
        assert!(!mainichi.glosses.is_empty());

        let nihongo = find_tok("日本語");
        assert_eq!(nihongo.reading, "にほんご");
        assert_eq!(nihongo.ruby, "[日本語|にほんご]");
        assert!(!nihongo.glosses.is_empty());

        let benkyou = find_tok("勉強");
        assert_eq!(benkyou.reading, "べんきょう");
        assert_eq!(benkyou.ruby, "[勉強|べんきょう]");
        assert!(!benkyou.glosses.is_empty());

        let okagede = find_tok("おかげで");
        assert_eq!(okagede.reading, "おかげで");
        assert!(!okagede.glosses.is_empty());

        let sukoshizutsu = find_tok("少しずつ");
        assert_eq!(sukoshizutsu.reading, "すこしずつ");
        assert_eq!(sukoshizutsu.ruby, "[少|すこ]しずつ");
        assert!(!sukoshizutsu.glosses.is_empty());

        let shinbun = find_tok("新聞");
        assert_eq!(shinbun.reading, "しんぶん");
        assert_eq!(shinbun.ruby, "[新聞|しんぶん]");
        assert!(!shinbun.glosses.is_empty());

        let yomeru = find_tok("読める");
        assert_eq!(yomeru.lemma, "読む");
        assert_eq!(yomeru.reading, "よめる");
        assert_eq!(yomeru.ruby, "[読|よ]める");
        assert_eq!(yomeru.pos, "verb");
        assert!(!yomeru.glosses.is_empty());

        let ame = find_tok("雨");
        assert_eq!(ame.reading, "あめ");
        assert_eq!(ame.ruby, "[雨|あめ]");

        let nimokakawarazu = find_tok("にもかかわらず");
        assert_eq!(nimokakawarazu.reading, "にもかかわらず");
        assert!(!nimokakawarazu.glosses.is_empty());

        let kouen = find_tok("公園");
        assert_eq!(kouen.reading, "こうえん");
        assert_eq!(kouen.ruby, "[公園|こうえん]");

        let iku = find_tok("行く");
        assert_eq!(iku.lemma, "行く");
        assert_eq!(iku.reading, "いく");
        assert_eq!(iku.ruby, "[行|い]く");

        let tsumori = find_tok("つもり");
        assert_eq!(tsumori.reading, "つもり");
        assert!(!tsumori.glosses.is_empty());

        assert_eq!(
            analysis.annotated_ruby,
            "[毎日|まいにち][日本語|にほんご]を[勉強|べんきょう]しているおかげで、[少|すこ]しずつ[日本|にほん]の[新聞|しんぶん]が[読|よ]めるようになりました。[雨|あめ]にもかかわらず、[公園|こうえん]へ[行|い]くつもりです。"
        );
    }

    #[test]
    fn okurigana_aware_ruby_splitting() {
        assert_eq!(format_ruby("食べる", "たべる"), "[食|た]べる");
        assert_eq!(format_ruby("美しい", "うつくしい"), "[美|うつく]しい");
        assert_eq!(format_ruby("新聞", "しんぶん"), "[新聞|しんぶん]");
        assert_eq!(format_ruby("少しずつ", "すこしずつ"), "[少|すこ]しずつ");
        assert_eq!(format_ruby("お茶", "おちゃ"), "お[茶|ちゃ]");
        assert_eq!(format_ruby("乗り換え", "のりかえ"), "[乗|の]り[換|か]え");
        assert_eq!(format_ruby("ひらがな", "ひらがな"), "ひらがな");
    }

    #[test]
    fn deconjugation_handles_common_inflections() {
        let has_lemma = |surf: &str, expected: &str| {
            let cands = deconjugate_surface(surf);
            assert!(
                cands.iter().any(|(l, _)| l == expected),
                "expected `{surf}` to deconjugate to `{expected}`, got {cands:?}"
            );
        };

        has_lemma("食べなかった", "食べる");
        has_lemma("読める", "読む");
        has_lemma("読めなかった", "読む");
        has_lemma("高かった", "高い");
        has_lemma("行きました", "行く");
        has_lemma("勉強している", "勉強する");
        has_lemma("買わなければ", "買う");
        has_lemma("来ない", "来る");
        has_lemma("行われる", "行う");
        has_lemma("行われた", "行う");
        has_lemma("静かだった", "静か");
        has_lemma("良くない", "良い");
    }

    #[test]
    fn wanikani_enrichment_sets_level_and_known_flags() {
        let mut wk = WkSubjectLookup::default();
        wk.vocab_levels.insert("新聞".to_string(), 10);
        wk.kanji_levels.insert("読".to_string(), 10);
        wk.kanji_levels.insert("新".to_string(), 9);
        wk.kanji_levels.insert("聞".to_string(), 10);
        wk.known_kanji.insert("新".to_string());
        wk.known_kanji.insert("聞".to_string());

        let analysis = analyze_japanese_text("新聞が読める。", &wk);
        let shinbun = analysis
            .tokens
            .iter()
            .find(|t| t.surface == "新聞")
            .unwrap();
        assert_eq!(shinbun.wk_level, Some(10));
        assert!(shinbun.wk_known);

        let yomeru = analysis
            .tokens
            .iter()
            .find(|t| t.surface == "読める")
            .unwrap();
        assert_eq!(yomeru.wk_level, Some(10));
        assert!(!yomeru.wk_known);

        let ga = analysis.tokens.iter().find(|t| t.surface == "が").unwrap();
        assert_eq!(ga.wk_level, None);
        assert!(!ga.wk_known);
    }

    #[test]
    fn grammar_pattern_matching_handles_inflections_and_avoids_false_positives() {
        let wk = WkSubjectLookup::default();

        let check_match = |text: &str, pattern: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let res = match_pattern_against_analysis(pattern, text, &analysis);
            assert!(
                res.is_some(),
                "expected pattern `{pattern}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        let check_no_match = |text: &str, pattern: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let res = match_pattern_against_analysis(pattern, text, &analysis);
            assert!(
                res.is_none(),
                "expected pattern `{pattern}` NOT to match `{text}`, but matched {res:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        check_match("毎日ご飯を食べている。", "ている");
        check_match("昨日勉強していました。", "ている");
        check_match("日本の新聞が読めるようになりました。", "ようになる");
        check_match("勉強しているおかげで合格しました。", "おかげで");
        check_match("雨にもかかわらず、公園へ行く。", "にもかかわらず");
        check_match("明日早く行かなければなりません。", "なければならない");
        check_match(
            "新しい傘を買わなければなりませんでした。",
            "なければならない",
        );
        check_match("公園へ行くつもりです。", "つもり");
        check_match("公園へ行くつもりです。", "つもりだ");
        check_match("この店は高いけど、人気です。", "けど");
        check_match("この町は静かですが、便利です。", "ですが");
        check_match("今日は何か食べましたか。", "何か");
        check_match("いいえ、何も食べませんでした。", "何も");
        check_match("昨日は誰にも会いませんでした。", "誰も");
        check_match("休みの日はどこにも行きません。", "どこにも");
        check_match("休みの日はどこへも行きません。", "どこへも");
        check_match("本がありますが、読みません。", "が");
        check_match("行きませんが、電話します。", "が");
        check_match("すみませんが、駅はどこですか。", "が");
        check_match("学生だけど、毎日アルバイトがあります。", "けど");
        check_match("静かだけど、便利です。", "けど");
        check_match("高いけれど、買います。", "けど");
        check_match("だれもいません。", "誰も");
        check_match("なにか飲みますか。", "何か");
        check_match("なにも食べません。", "何も");
        check_match("学生なので、割引があります。", "なので");
        check_match("静かなので、ここで勉強します。", "なので");
        check_match("雨なので、行きません。", "なので");
        check_match("学生だが、働いている。", "が");
        // C6: copula auxiliaries before が / けど / ので
        check_match("昨日は雨でしたが、出かけました。", "が");
        check_match("静かだったけど、楽しかった。", "けど");
        check_match("学生じゃないけど、行きます。", "けど");
        check_match("雨だったので、行きませんでした。", "ので");
        check_match("雨でしたので、行きませんでした。", "ので");
        check_match("学生じゃないので、割引はありません。", "ので");
        // C13: だけれど(も) split tokens
        check_match("学生だけれど、毎日アルバイトをしています。", "けど");
        check_match("静かだけれども、便利です。", "けど");
        check_no_match("学生だけ来ました。", "けど");
        // C1: emoji / topic は + なにも; deny only おとな
        check_match("😀なにも食べません", "何も");
        check_match("é なにも", "何も");
        check_no_match("😀おとなにも", "何も");
        check_match("私はなにも食べませんでした。", "何も");
        check_match("わたしはなにもたべません。", "何も");
        check_match("きょうはなにもしません。", "何も");
        // C7: なにか deny-list + だれ* boundary
        check_no_match("おとなにかいました。", "何か");
        check_match("きょうはなにかたべた？", "何か");
        check_match("だれかいますか。", "誰か");
        check_no_match("よだれかけを買いました。", "誰か");
        check_no_match("なだれもありました。", "誰も");
        // C20: per-occurrence なにもかも exclusion
        check_match("なにもかもわすれた。なにもしない。", "何も");
        check_no_match("なにもかも忘れました。", "何も");
        // C21: kana fallback parity for 誰も / 何も + kanji particle-inserted 何も
        check_match("だれとも話しませんでした。", "誰も");
        check_match("だれからも連絡がありません。", "誰も");
        check_match("だれへも送りませんでした。", "誰も");
        check_match("いいえ、なんにも食べませんでした。", "何も");
        check_match("何にも使いません。", "何も");
        check_match("何とも思いません。", "何も");
        check_no_match("何でも食べます。", "何も");
        // だけど / だけれど(も) / だが / なので after pronoun, explanatory ん, and ます expressions
        check_match("質問があるんだけど、今いいですか。", "けど");
        check_match("学生なんだけど、割引はありますか。", "けど");
        check_match("質問があるんだけれど、今いいですか。", "けど");
        check_match("これだけど、高いです。", "けど");
        check_match("質問があるんだが、今いいですか。", "が");
        check_match("これだが、高い。", "が");
        check_match("これなので、高いです。", "なので");
        check_match("私なので、大丈夫です。", "なので");
        check_match("お願いしますが、いいですか。", "が");
        // Trailing contrastive が without 。
        check_match("雨が降っていますが", "が");
        check_match("高いですが", "が");
        // どこか vs どこから
        check_match("週末はどこかへ行きたいです。", "どこか");
        check_no_match("どこから来ましたか。", "どこか");
        check_match("生活が大変なわけではありません。", "わけではない");
        check_match("遅れるわけにはいきません。", "わけにはいかない");
        check_match("日本へ行きたいです。", "たい");
        check_match("今日は忙しくて休めません。", "くて");
        check_match("安くておいしいです。", "くて");
        check_match("新しくて面白いです。", "しくて");
        check_match("部屋は静かできれいです。", "静かできれい");
        check_match("今日は忙しいです。でも、明日は暇です。", "でも、");
        check_match("宿題をして、遊びます。", "て、");
        check_match("お茶を飲んで、休みます。", "で、");
        check_match("ここで写真を撮ってもいいです。", "てもいいです");
        check_match("ここでお酒を飲んでもいいです。", "でもいいです");
        check_match("ここで走ってはいけません。", "てはいけない");
        check_match("ここで食べてはいけない。", "てはいけません");
        check_match("食べちゃいけないよ。", "ちゃいけない");
        check_match("水を飲んでください。", "でください");

        // False-positive avoidance
        check_no_match("台風が近づいている。", "たい");
        check_no_match("大切な約束です。", "たい");
        check_no_match("頭が痛いです。", "たい");
        check_no_match("昨日の荷物です。", "のに");
        check_no_match("まだ分からない漢字があります。", "から");
        check_no_match("行かなくていいです。", "くて");
        check_no_match("ここに入らないでください。", "でください");
        // Bare て/で without 、 must not tag てください / てから
        check_no_match("起きてください。", "て、");
        check_no_match("してから遊びます。", "て、");
        // Particle/na-adj で、 must not false-tag te-form's で、
        check_no_match("駅で、友達に会いました。", "で、");
        check_no_match("部屋は静かで、きれいです。", "で、");
        check_no_match("仕事のあとで、会います。", "で、");
        // Compact 静かで would false-hit 静かでした — keep compound patterns only
        check_no_match("静かでした。", "静かできれい");
        // Casual contracted te-iru / formal permission still detectable
        check_match("今ご飯を食べてる。", "てる");
        check_match("本を読んでる。", "でる");
        check_match("写真を撮ってもかまいません。", "てもかまいません");
        // 出る / 照る must not false-tag via reading でる / てる
        check_no_match("毎朝七時に家を出ます。", "でる");
        check_no_match("家を出る。", "でる");
        check_no_match("日が照る。", "てる");
        // 出てる (出る → 出て + る) is a real contraction — tags via てる, not bare 出る
        check_match("もう家を出てる。", "てる");
        // te-iru negatives / pasts via normalize → ている/でいる (reader detection)
        check_match("まだ結婚していません。", "ています");
        check_match("まだ東京に住んでいません。", "でいます");
        check_match("昨日は雨が降っていませんでした。", "ています");
        check_match("その時は東京に住んでいませんでした。", "でいます");
        check_match("まだその本を読んでいない。", "ています");
        check_match("まだ東京に住んでいない。", "でいます");
        check_match("先週まで東京に住んでいた。", "でいます");

        // Unit 7 plain forms / quoting / ないでください / んです / noun modifiers
        check_match("明日このかばんを買わない。", "買わない");
        check_match("宿題をしない。", "しない");
        check_match("明日学校に来ない。", "来ない");
        check_match("このレストランは高くない。", "高くない");
        check_match("彼は学生じゃない。", "学生じゃない");
        check_match("部屋は静かじゃない。", "静かじゃない");
        check_match("昨日図書館に行った。", "行った");
        check_match("お茶を飲んだ。", "飲んだ");
        check_match("名前を書いた。", "書いた");
        check_match("天気がよかった。", "天気がよかった");
        check_match("学生だった。", "学生だった");
        check_match("部屋は静かだった。", "静かだった");
        check_match("食べなかった。", "食べなかった");
        check_match("行かなかった。", "行かなかった");
        check_match("彼は学生じゃなかった。", "学生じゃなかった");
        check_match("うん、行く。", "うん");
        check_match("ううん、行かない。", "ううん");
        check_match("学生だよ。", "だよ");
        check_match("きれいだね。", "だね");
        // だよ/だね also hit 飲んだよ/読んだね — accepted as casual speech (noted in seeds).
        check_match("田中さんは来ると言いました。", "と言いました");
        check_match("山田さんは忙しいと言っていました。", "と言っていました");
        check_match("ここに入らないでください。", "ないでください");
        check_match("写真を撮らないでください。", "ないでください");
        check_match("昨日買った本はおもしろい。", "買った本");
        check_match("日本に住んでいる友達。", "住んでいる友達");
        check_match("行かない人。", "行かない人");
        check_match("友達が作ったケーキ。", "作ったケーキ");
        check_match("頭が痛いんです。", "んです");
        check_match("明日は試験なんです。", "なんです");
        check_match("明日は試験なんですか。", "なんです"); // explanatory question
        check_match("明日は試験なんですか。", "んですか");
        check_match("どうしたんですか。", "んですか");
        check_match("実はまだ終わっていないんだよ。", "んだよ");
        check_match("疲れたのです。", "のです");

        // Negatives: short/overlapping forms must not false-hit
        check_no_match("お茶を飲んだ。", "んです"); // んだ ≠ explanatory んです
        check_no_match("公園で遊んだ。", "んだよ");
        check_no_match("公園で遊んだよ。", "んだよ"); // godan past + よ ≠ explanatory
        check_no_match("本を読んだよ。", "んだよ");
        check_no_match("写真を撮ってください。", "ないでください");
        check_no_match("水を飲んでください。", "ないでください");
        check_no_match("日本に行きたいです。", "高くない"); // たい ≠ くない adj
        check_no_match("食べたくないです。", "高くない");
        check_no_match("何ですか。", "んですか");
        check_no_match("これは何なんですか。", "んですか"); // なんですか is ka-question's pattern
        check_no_match("これは何ですか。", "なんです"); // 何ですか ≠ explanatory なんです
        check_no_match("何ですか。", "なんです"); // 何 sentence-initial
        check_no_match("これはなんですか。", "なんです"); // kana なんですか ≠ explanatory
        check_no_match("なんですか。", "なんです");
        check_no_match("これはなんですか。", "んです"); // な+ん+です must not tag んです
        check_no_match("なんですか。", "んです");
        check_no_match("これはなんですか。", "んですか");
        check_no_match("この傘は私のです。", "のです"); // possessive の + です
        check_no_match("この傘は私のです。", "んです"); // のです→んです must not tag possessive
        check_no_match("今日は運がいい。", "うん"); // 運 reading うん
        check_no_match("市内のホテルに泊まる。", "しない"); // 市内 reading しない
        check_no_match("やけどが痛いです。", "けど");
        check_no_match("田中さんが来ました。", "ですが");
        check_no_match("田中さんが来ました。", "が");
        check_no_match("本があります。", "が");
        check_no_match("彼が好きです。", "けど");
        check_no_match("家のでんわは古いです。", "ので");
        check_no_match("好きなのですか。", "なので");
        check_no_match("静かなのです。", "なので");
        check_no_match("歩くので運動になります。", "のです");
        check_no_match("歩くのでも楽しいです。", "ので");
        check_no_match("静かなのでも大丈夫です。", "なので");
        check_no_match("行くのでした。", "ので");
        check_no_match("静かなのでした。", "なので");
        check_no_match("行くのでしょう。", "ので");
        check_no_match("雨なのでしょう。", "なので");
        check_no_match("そのつもりではありません。", "つもりだ");
        check_no_match("何回日本へ行きましたか。", "何か");
        check_no_match("何もかも忘れました。", "何も");
        check_no_match("みんなにかさをかしました。", "何か");
        check_no_match("みんなにもはなしました。", "何も");
        check_no_match("おとなにもこどもにも人気です。", "何も");
        check_no_match("ひらがなにもなれました。", "何も");
        check_no_match("漢字をひらがなにかえます。", "何か");
        check_no_match("誰が来ましたか。", "誰か");
        check_no_match("誰でもできます。", "誰も");
        check_no_match("どこもきれいです。", "どこにも");
        check_no_match("学生です。", "だった"); // bare だった must not tag via です→だ
        check_no_match("静かでした。", "だった");
        check_no_match("田中さんだ。", "だった");
        check_no_match("学生です。", "学生だった");
        check_no_match("静かでした。", "静かだった");
        check_no_match("学生だ。", "学生だった");
        check_no_match("静かだ。", "静かだった");
        check_no_match("学生でした。", "学生だった");
        check_no_match("高くありませんでした。", "高くない");
        check_no_match("学生じゃありませんでした。", "学生じゃない");
        check_no_match("静かじゃありませんでした。", "静かじゃない");
        check_no_match("高くありません。", "高くない");
        check_no_match("学生じゃありません。", "学生じゃない");
        check_no_match("静かじゃありません。", "静かじゃない");
        // Dedicated polite→plain rows still match.
        check_match("生活が大変なわけではありません。", "わけではない");
        check_no_match("雨だと思います。", "と言いました");
        check_no_match("来ると思います。", "と言っていました");
        check_no_match("私は田中と言います。", "と言いました"); // self-intro ≠ quoted speech
        check_no_match("田中と言います。", "と言いました");
        check_no_match("田中と言いません。", "と言いました");

        // Unit 8 time / experience / simultaneous — anchored patterns (前に, あとで/後で,
        // ながら, たことがある, たとき/るとき, concrete たり, mou-mada phrases).
        check_match("寝る前に歯を磨きます。", "前に");
        check_match("食事の前に手を洗います。", "前に");
        check_match("会議の前に資料を確認しています。", "前に");
        check_match("出かけるまえに鍵を閉めた。", "まえに");
        check_match("仕事が終わったあとで会います。", "あとで");
        check_match("映画を見た後で食べました。", "後で");
        check_match("音楽を聞きながら散歩する。", "ながら");
        check_match("富士山に登ったことがある。", "たことがある");
        check_match("納豆を食べたことがあります。", "たことがあります");
        check_match("日本へ行くとき、パスポートを持っていきます。", "とき");
        check_match("家を出るとき、窓を閉めてください。", "るとき"); // dict る-verb + とき
        check_match("日本へ行ったとき、写真を撮りました。", "たとき");
        check_match("子供のとき、よく泳ぎました。", "のとき");
        check_match("眠いとき、コーヒーを飲みます。", "いとき");
        check_match(
            "京都では寺に行ったり、おいしいものを食べたりしました。",
            "行ったり",
        );
        check_match("昼ごはんはラーメンを食べたりします。", "食べたり");
        check_match("掃除をしたり、洗濯をしたりしました。", "したり");
        // Contiguous 行ったり/食べたり/したり patterns carry AたりBたり detection
        // (a span たりしたり never appears in real tokenizations).
        check_match("昼ごはんはもう食べました。", "もう食べました");
        check_match("いいえ、まだ食べていません。", "まだ食べていません");
        check_match("田中さんはまだ行っていません。", "まだ行っていません");
        check_match("仕事はもう終わった。", "もう終わった");
        check_match("映画はまだ見ていない。", "まだ見ていない");
        // Clause とき as kanji 時 (normalize on ≥2-char spans; bare とき via surface/reading guard)
        check_match("その時、雨が降っていました。", "とき");
        check_match("日本へ行った時、写真を撮りました。", "たとき");

        // Short kana traps against real Unit 8 patterns (seeds never use bare まえ/あと/もう/まだ —
        // those would over-tag 名前 / おとうと / もう一度 / まだまだ via Strategy 1).
        check_no_match("名前は田中です。", "前に");
        check_no_match("名前は田中です。", "まえに");
        check_no_match("弟は学生です。", "あとで");
        check_no_match("弟は学生です。", "後で");
        check_no_match("もう一度お願いします。", "もう食べました");
        check_no_match("もう一度お願いします。", "もう行きました");
        check_no_match("まだまだ練習が必要です。", "まだ食べていません");
        check_no_match("まだまだ練習が必要です。", "まだ行っていません");
        // Place の前に + ある/いる must not tag time 前に
        check_no_match("駅の前に銀行があります。", "前に");
        check_no_match("ドアの前に猫がいます。", "前に");
        // Place の前に + ている (not existence) — heuristic still partial; document no-match intent
        check_no_match("ドアの前に立っている。", "前に");
        check_no_match("家の前に車を止めた。", "前に");
        // Place/time disambiguation: ni-time clock 時 must not fire clause とき endings.
        check_no_match("七時に起きます。", "とき");
        check_no_match("何時ですか。", "とき");
        check_no_match("一時から勉強します。", "とき");
        check_no_match("時々映画を見ます。", "とき");
        check_no_match("時間がありません。", "とき");
        check_no_match("七時に起きます。", "たとき");
        check_no_match("七時に起きます。", "るとき");
        check_no_match("一時から勉強します。", "たとき");
        // あとで already handled as a unit; bare trailing で、 must stay clear
        check_no_match("仕事のあとで、会います。", "で、");

        // Unit 9 ability / advice / excess / probability
        check_match("ケーキを食べすぎました。", "すぎる");
        check_match("このかばんは高すぎます。", "すぎます");
        check_match("このかばんは高すぎます。", "すぎる");
        check_match("この服はよすぎる。", "すぎる");
        check_match("この服はよすぎる。", "よすぎる");
        check_match("ケーキを食べすぎました。", "食べすぎる");
        check_match("ケーキを食べ過ぎました。", "すぎる");
        check_match("このかばんは高すぎます。", "高すぎる");
        check_match("物を捨てすぎました。", "すぎる");
        check_match("慌てすぎないでください。", "すぎる");

        let analysis = analyze_japanese_text("ケーキを食べ過ぎました。", &wk);
        assert_eq!(
            match_pattern_against_analysis("すぎる", "ケーキを食べ過ぎました。", &analysis),
            Some("食べ過ぎました".to_string())
        );
        let analysis = analyze_japanese_text("このかばんは高すぎます。", &wk);
        assert_eq!(
            match_pattern_against_analysis("すぎる", "このかばんは高すぎます。", &analysis),
            Some("高すぎます".to_string())
        );

        check_match("明日は雨でしょう。", "でしょう");
        check_match("彼は学生だろう。", "だろう");

        check_match("日本語を話すことができる。", "ことができる");
        check_match("早く寝たほうがいいです。", "ほうがいい");
        check_match("飲まないほうがいいです。", "ほうがいい");
        check_match("行かなければなりません。", "なければならない");
        check_match("行かなくてもいいです。", "なくてもいい");
        // Clinic reading: 飲みすぎない tagged as sugiru excess
        check_match("お酒を飲みすぎないでください。", "すぎる");

        // Clock すぎ is not excess すぎる
        check_no_match("三時すぎに来てください。", "すぎる");
        check_no_match("3時すぎに来てください。", "すぎる");
        check_no_match("三時すぎに来てください。", "すぎます");

        // Time-noun / motion すぎ・過ぎ — not excess すぎる
        check_no_match("五分すぎに着きました。", "すぎる");
        check_no_match("二十歳すぎの人です。", "すぎる");
        check_no_match("昼すぎに来てください。", "すぎる");
        check_no_match("駅を通り過ぎました。", "すぎる");
        check_no_match("駅を通って過ぎた。", "すぎる");
        check_no_match("公園の前を歩いて過ぎました。", "すぎる");
        check_no_match("いいよ過ぎた。", "すぎる");
        check_no_match("時間が過ぎました。", "すぎる");
        check_no_match("時間が過ぎた。", "すぎた");
        check_no_match("電車が駅を過ぎた。", "すぎる");
        check_no_match("電車が駅を過ぎた。", "すぎた");
        check_no_match("三時を過ぎました。", "すぎる");

        // でしょう must not tag でした / bare です
        check_no_match("学生でした。", "でしょう");
        check_no_match("これは本です。", "でしょう");

        // ことができる must not tag completed/made ご飯ができました
        check_no_match("ご飯ができました。", "ことができる");

        // Directional / comparative ほう is not advice ほうがいい
        check_no_match("こっちのほうへ行きます。", "ほうがいい");
        check_no_match("駅のほうです。", "ほうがいい");
        check_no_match("こっちのほうがいいです。", "ほうがいい");
        check_no_match("安いほうがいいです。", "ほうがいい");

        // Unit 11 pattern-level guards (slug-level coverage lives in the unit11_* tests)
        check_match("この店は安いし、おいしいです。", "し");
        check_match("😀静かだし、きれいです。", "し");
        check_no_match("わたしは学生です。", "し");
        check_no_match("くるしいです。", "し");
        check_match("話せるようになりたいです。", "ようになる");
        check_no_match("先生のようになりたいです。", "ようになる");
        check_match("雨が降りそうです。", "そうな");
        check_no_match("明日は雨が降るそうです。", "そうな");
        check_match("明日は雨が降るそうです。", "そうです");
        check_no_match("雨が降りそうです。", "そうです");
        check_no_match("😀そうですか。", "そうです");
        check_match("日本語が話せます。", "れます");
        check_no_match("忘れました。", "れます");
        check_no_match("ここで写真を撮ってはいけません。", "れません");

        // Unit 12 giving / receiving / favors (pattern-level; slug coverage in unit12_*)
        check_match("友達に本をあげました。", "あげました");
        check_match("父が時計をくれました。", "くれました");
        check_match("田中さんから手紙をもらいました。", "もらいました");
        check_match("何をもらいましたか。", "もらいました");
        check_match("😀友達に本をあげました。", "あげました");
        check_match("手伝ってあげました。", "てあげました");
        check_match("作ってあげる。", "てあげる");
        check_match("教えてあげてください。", "てあげて");
        check_match("撮ってもらいました。", "てもらいました");
        check_match("読んでもらう。", "でもらう");
        check_match("直してもらえますか。", "てもらう");
        check_match("手伝ってくれました。", "てくれました");
        check_match("来てくれて。", "てくれて");
        check_match("読んでくれた。", "でくれた");
        check_match("手伝ってくれませんでした。", "てくれませんでした");
        check_match("😀手伝ってくれました。", "てくれました");

        // Plain giving must not fire on V-て favors (favor point only)
        check_no_match("手伝ってあげました。", "あげました");
        check_no_match("撮ってもらいました。", "もらいました");
        check_no_match("手伝ってくれました。", "くれました");
        check_no_match("来てくれて。", "くれて");
        check_no_match("読んでくれた。", "くれた");

        // Raise / fry / dusk / false friends
        check_no_match("手を上げる。", "あげる");
        check_no_match("値段を上げる。", "あげる");
        check_no_match("上げました。", "あげました");
        check_no_match("見上げる。", "あげる");
        check_no_match("持ち上げる。", "あげる");
        check_no_match("申し上げる。", "あげる");
        // Decision: kana あげる after 手を is raise-hand, not give.
        check_no_match("手をあげてください。", "あげて");
        check_no_match("手をあげてください。", "てあげて");
        check_no_match("天ぷらを揚げる。", "あげる");
        check_no_match("揚げて。", "あげて");
        check_no_match("天ぷらを揚げてください。", "てあげる");
        check_no_match("日が暮れる。", "くれる");
        check_no_match("くれぐれも。", "くれる");
        check_no_match("かくれる。", "くれる");
        check_no_match("ひがくれる。", "くれる");
        check_no_match("日がくれて。", "くれて");
        check_no_match("日がくれて。", "てくれて");
        check_no_match("まもらない。", "もらう");
        check_no_match("もらす。", "もらう");
        check_no_match("練習してもらくになりません。", "てもらう");
        check_no_match("練習してもらくになりません。", "もらう");
        // Unit 12 part 2: te-hoshii / itadakemasenka / te-yokatta
        check_match("来てほしい。", "てほしい");
        check_match("言わないでほしい。", "ないでほしい");
        check_match("勉強してほしいです。", "てほしい");
        check_match("やんでほしい。", "でほしい");
        check_match("😀来てほしい。", "てほしい");
        check_no_match("水がほしい。", "てほしい");
        check_no_match("服をほしてください。", "てほしい");
        check_no_match("ほしがきれい。", "てほしい");
        check_match("水がほしい。", "がほしい");
        check_no_match("来てほしくない。", "ほしくない");
        check_no_match("来てほしかった。", "ほしかった");

        check_match("撮っていただけませんか。", "ていただけませんか");
        check_match("教えてくださいませんか。", "てくださいませんか");
        check_match("手伝ってくれませんか。", "てくれませんか");
        check_match("電話してもらえませんか。", "てもらえませんか");
        check_match("取ってくれない？", "てくれない？");
        check_match("手伝ってくれる？", "てくれる？");
        check_match("😀撮っていただけませんか。", "ていただけませんか");
        check_no_match("いただきます。", "ていただけませんか");
        check_no_match("返事をしてくれない。", "てくれない？");
        check_no_match("撮ってください。", "てくださいませんか");
        check_no_match("手伝ってくれませんか。", "てくれません");

        // Decision: 安くてよかった is te-yokatta (i-adj て + よかった).
        check_match("来てよかった。", "てよかった");
        check_match("会えてよかったです。", "てよかったです");
        check_match("遅れなくてよかった。", "なくてよかった");
        check_match("手伝ってくれてありがとう。", "てくれてありがとう");
        check_match("安くてよかった。", "てよかった");
        check_match("元気でよかった。", "でよかった");
        check_match("静かでよかった。", "でよかった");
        check_match("😀来てよかった。", "てよかった");
        check_no_match("帰ってもよかった。", "てよかった");
        check_no_match("食べてもよかったです。", "てよかったです");
        check_no_match("よかったら、食べてください。", "てよかった");
        check_no_match("ありがとう。", "てくれてありがとう");
        // Round 2: topic って / place-instrument で / 初めて — not te-yokatta.
        for text in [
            "あの映画ってよかったね。",
            "旅行ってよかった。",
            "日本ってよかった。",
            "試験ってよかった？",
            "これでよかった。",
            "それでよかったです。",
            "ここでよかった。",
            "みんなでよかった。",
            "電車でよかった。",
            "家でよかったです。",
            "ひとりでよかった。",
            "雨でよかった。",
            "初めてよかった。",
        ] {
            check_no_match(text, "てよかった");
            check_no_match(text, "でよかった");
            check_no_match(text, "てよかったです");
            check_no_match(text, "でよかったです");
        }
        // Round 2: kana ないでほしい.
        check_match("いわないでほしい。", "ないでほしい");
        check_match("たべないでほしい。", "ないでほしい");
        check_match("わすれないでほしいです。", "ないでほしいです");
        check_no_match("これってほしい。", "てほしい");
        check_no_match("この本っていただけませんか。", "ていただけませんか");
        // ていただけ must not also look like progressive / limit だけ / invitation ませんか.
        check_no_match("撮っていただけませんか。", "ている");
        check_no_match("教えていただけますか。", "ている");
        check_no_match("撮っていただけませんか。", "だけ");
        check_no_match("教えていただけますか。", "だけ");
        check_no_match("撮っていただけませんか。", "ませんか");
        check_no_match("手伝ってくれませんか。", "ませんか");
        // te-kureru keeps statement hits even when a request also appears.
        check_match(
            "友達が手伝ってくれました。でも、もう一度手伝ってくれませんか。",
            "てくれました",
        );
        check_match(
            "友達が手伝ってくれました。でも、もう一度手伝ってくれませんか。",
            "てくれませんか",
        );
    }

    fn unit11_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        let analysis = analyze_japanese_text(text, wk);
        let grammar = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("unknown grammar slug {slug}"));
        grammar
            .match_patterns
            .iter()
            .find_map(|pat| match_pattern_against_analysis(pat, text, &analysis))
    }

    fn unit12_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        unit11_slug_hits(wk, slug, text)
    }

    fn unit13_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        unit11_slug_hits(wk, slug, text)
    }

    fn unit14_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        unit11_slug_hits(wk, slug, text)
    }

    fn unit15_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        unit11_slug_hits(wk, slug, text)
    }

    fn unit16_slug_hits(wk: &WkSubjectLookup, slug: &str, text: &str) -> Option<String> {
        unit11_slug_hits(wk, slug, text)
    }

    #[test]
    fn unit12_reader_matchers_giving_receiving_favors() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit12_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit12_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // ageru-kureru-morau (things)
        for text in [
            "友達に本をあげました。",
            "父が時計をくれました。",
            "田中さんから手紙をもらいました。",
            "何をもらいましたか。",
            "😀友達に本をあげました。",
            "😀父が時計をくれました。",
        ] {
            hit("ageru-kureru-morau", text);
        }
        for text in [
            "手を上げる。",
            "値段を上げる。",
            "上げました。",
            "見上げる。",
            "持ち上げる。",
            "申し上げる。",
            "天ぷらを揚げる。",
            "例を挙げる。",
            "日が暮れる。",
            "暮れ。",
            "夕暮れ。",
            "年の暮れ。",
            "ひがくれる。",
            "くれぐれも。",
            "かくれる。",
            "おくれる。",
            "まもらない。",
            "もらす。",
            // Decision: kana あげる after 手を is raise-hand, not give.
            "手をあげてください。",
            "😀手をあげてください。",
            "手伝ってあげました。",
            "撮ってもらいました。",
            "手伝ってくれました。",
        ] {
            miss("ageru-kureru-morau", text);
        }

        // te-ageru-morau
        for text in [
            "手伝ってあげました。",
            "作ってあげる。",
            "教えてあげて。",
            "教えてあげてください。",
            "撮ってもらいました。",
            "読んでもらう。",
            "直してもらえますか。",
            // Unknown-verb shatter: ん|で|あげる and ん|でも|ら|…
            "頼んであげた。",
            "運んでもらった。",
            "包んでもらいました。",
            "呼んでもらった。",
            "よんでもらった。",
            "泳いであげた。",
            "😀手伝ってあげました。",
            "😀撮ってもらいました。",
            "😀運んでもらった。",
        ] {
            hit("te-ageru-morau", text);
            miss("ageru-kureru-morau", text);
        }
        // Round 3 R2: kana/unknown te-hosts — favor only (no plain double-tag).
        for text in [
            "天ぷらを揚げてあげる。",
            "揚げてあげた。",
            "おしえてあげる。",
            "たべてあげる。",
            "見せてあげる。",
            "みせてあげた。",
        ] {
            hit("te-ageru-morau", text);
            miss("ageru-kureru-morau", text);
        }
        for text in [
            "揚げて。",
            "天ぷらを揚げてください。",
            "手をあげて。",
            "手をあげてください。",
            "練習してもらくになりません。",
            // Round 3 R1: place/tool で and い-adj / 祝い hosts are not te-favors.
            "店でもらった。",
            "日本でもらった。",
            "駅でもらいました。",
            "会社でもらいました。",
            "学校でもらった。",
            "駅であげた。",
            "お祝いでもらった。",
            "大きいでもらう。",
            "かわいいでもらった。",
            "😀手をあげてください。",
        ] {
            miss("te-ageru-morau", text);
        }

        // te-kureru
        for text in [
            "手伝ってくれました。",
            "来てくれて。",
            "読んでくれた。",
            "手伝ってくれませんでした。",
            // Unknown-verb shatter: ん|で|くれた
            "呼んでくれた。",
            "選んでくれた。",
            "おしえてくれた。",
            "😀手伝ってくれました。",
            "😀来てくれて。",
            "😀呼んでくれた。",
        ] {
            hit("te-kureru", text);
            // Favor only — plain giving must not also fire on the same token.
            miss("ageru-kureru-morau", text);
        }
        for text in ["日がくれて。", "暮れて。", "くれぐれも。", "😀日がくれて。"]
        {
            miss("te-kureru", text);
            miss("ageru-kureru-morau", text);
        }
        // Place で + くれる/あげる: not a favor te-form (plain giving may still tag).
        for text in ["駅でくれた。", "病院でくれた。", "大学でくれた。"] {
            miss("te-kureru", text);
        }

        // Round 4: topic って / だって — not te-favor; plain giving OK.
        for text in ["これってあげた？", "だってあげたよ"] {
            miss("te-ageru-morau", text);
            hit("ageru-kureru-morau", text);
        }
        // Round 4: 初めて / はじめて + もらう — no favor tag
        // (analyzer may shatter もら…; plain tag is optional).
        for text in ["初めてもらいました。", "はじめてもらいました。"] {
            miss("te-ageru-morau", text);
            miss("te-kureru", text);
        }
        // Round 4: kana nouns + で before giving verbs — no favor tags.
        for text in [
            "にほんでもらった。",
            "かばんでもらった。",
            "おいわいでもらった。",
            "おこづかいでもらった。",
        ] {
            miss("te-ageru-morau", text);
        }
        miss("te-kureru", "びょういんでくれた。");
        // Round 4: V-ないで favors.
        hit("te-kureru", "言わないでくれた。");
        miss("ageru-kureru-morau", "言わないでくれた。");
        hit("te-ageru-morau", "食べないであげた。");
        miss("ageru-kureru-morau", "食べないであげた。");
        hit("te-ageru-morau", "見ないでもらった。");
        miss("ageru-kureru-morau", "見ないでもらった。");
        // Round 4: noun+で + plain もらう (shatter でも|ら) — plain tag, not favor.
        for text in ["駅でもらった。", "会社でもらいました。"] {
            hit("ageru-kureru-morau", text);
            miss("te-ageru-morau", text);
        }
        // 学校でもらった keeps plain giving; de-place is separate (pattern で).
        hit("ageru-kureru-morau", "学校でもらった。");
        miss("te-ageru-morau", "学校でもらった。");
        // Dead raw_text_de_morau_hit removed: shattered path still tags real onbin favors.
        hit("te-ageru-morau", "運んでもらった。");
        hit("te-ageru-morau", "呼んでもらった。");
        hit("te-kureru", "呼んでくれた。");

        // Round 5 P2: kana te-forms are favor-only again.
        for text in [
            "てつだってくれた。",
            "まってくれた。",
            "とってくれた。",
            "きてくれた。",
            "ねてくれた。",
            "でてくれた。",
            "ないてくれた。",
        ] {
            hit("te-kureru", text);
            miss("ageru-kureru-morau", text);
        }
        for text in ["つくってあげた。", "かってあげた。"] {
            hit("te-ageru-morau", text);
            miss("ageru-kureru-morau", text);
        }
        hit("te-ageru-morau", "よろこんでもらった。");
        miss("ageru-kureru-morau", "よろこんでもらった。");
        // Round 5 P2 nit: いで onbin with kanji stem.
        hit("te-ageru-morau", "嗅いでもらう。");
        miss("ageru-kureru-morau", "嗅いでもらう。");
        hit("te-ageru-morau", "研いでもらった。");
        miss("ageru-kureru-morau", "研いでもらった。");
        // Round 5 P3: topic って after pronoun/noun — not favor.
        for text in ["彼ってくれた。", "雨ってくれた。"] {
            miss("te-kureru", text);
        }
        for text in ["私ってあげた。", "手ってあげた。"] {
            miss("te-ageru-morau", text);
        }
    }

    #[test]
    fn unit12_reader_matchers_te_hoshii_itadake_yokatta() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit12_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit12_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // te-hoshii
        for text in [
            "来てほしい。",
            "言わないでほしい。",
            "勉強してほしいです。",
            "やんでほしい。",
            "😀来てほしい。",
        ] {
            hit("te-hoshii", text);
        }
        for text in [
            "水がほしい。",
            "新しい靴がほしいです。",
            "服をほしてください。",
            "星がきれい。",
            "ほしがきれい。",
        ] {
            miss("te-hoshii", text);
        }
        // hoshii thing-want must not steal V-てほしい conjugations
        hit("hoshii", "水がほしい。");
        hit("hoshii", "新しい靴がほしいです。");
        miss("hoshii", "来てほしい。");
        miss("hoshii", "来てほしくない。");
        miss("hoshii", "来てほしかった。");

        // itadakemasenka (requests only)
        for text in [
            "撮っていただけませんか。",
            "教えてくださいませんか。",
            "手伝ってくれませんか。",
            "電話してもらえませんか。",
            "取ってくれない？",
            "手伝ってくれる？",
            "😀撮っていただけませんか。",
        ] {
            hit("itadakemasenka", text);
        }
        for text in [
            "いただきます。",
            "山の頂。",
            "誰も手伝ってくれませんでした。",
            "返事をしてくれない。",
            "撮ってください。",
        ] {
            miss("itadakemasenka", text);
        }
        // Request questions prefer itadakemasenka; statements stay te-kureru.
        miss("te-kureru", "手伝ってくれませんか。");
        miss("te-kureru", "取ってくれない？");
        hit("te-kureru", "返事をしてくれない。");
        hit("te-kureru", "誰も手伝ってくれませんでした。");

        // te-yokatta — Decision: 安くてよかった (i-adj て + よかった) is tagged.
        for text in [
            "来てよかった。",
            "会えてよかったです。",
            "遅れなくてよかった。",
            "手伝ってくれてありがとう。",
            "安くてよかった。",
            "😀来てよかった。",
        ] {
            hit("te-yokatta", text);
        }
        for text in [
            "帰ってもよかった。",
            "食べてもよかったです。",
            "よかったら、食べてください。",
            "ありがとう。",
        ] {
            miss("te-yokatta", text);
        }
        hit("potential", "会えてよかったです。");
    }

    #[test]
    fn unit12_round2_reader_guards() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit12_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}`"
            );
        };
        let miss = |slug: &str, text: &str| {
            assert_eq!(
                unit12_slug_hits(&wk, slug, text),
                None,
                "expected `{slug}` NOT to tag `{text}`"
            );
        };
        for text in [
            "いわないでほしい。",
            "たべないでほしい。",
            "わすれないでほしいです。",
            "😀いわないでほしい。",
        ] {
            hit("te-hoshii", text);
        }
        for text in [
            "あの映画ってよかったね。",
            "これでよかった。",
            "電車でよかった。",
            "雨でよかった。",
            "初めてよかった。",
            "日本ってよかった。",
        ] {
            miss("te-yokatta", text);
        }
        hit("te-yokatta", "元気でよかった。");
        hit("te-yokatta", "安くてよかった。");
        miss("itadakemasenka", "この本っていただけませんか。");
        miss("te-iru", "撮っていただけませんか。");
        miss("dake", "撮っていただけませんか。");
        miss("masenka-mashou", "撮っていただけませんか。");
        miss("te-iru", "教えていただけますか。");
        miss("dake", "教えていただけますか。");
        miss("te-iru", "先生に教えていただきました。");
        miss("dake", "先生に教えていただきました。");
        miss("te-iru", "先生にほめていただきました。");
        miss("dake", "先生にほめていただきました。");
        // Round 4: ていただいて (te-form) must not tag te-iru / dake either.
        miss("te-iru", "先生に教えていただいて、うれしかった。");
        miss("dake", "先生に教えていただいて、うれしかった。");
        miss("te-iru", "先生にほめていただいて、うれしかった。");
        miss("dake", "先生にほめていただいて、うれしかった。");
        // Round 5: progressive ていた + limit だけ must tag both again.
        for text in [
            "寝ていただけです。",
            "見ていただけだ。",
            "本を読んでいただけです。",
            "待っていただけ。",
        ] {
            hit("te-iru", text);
            hit("dake", text);
        }
        // Non-blocking: ていたんだ / ていただろう / plain ていた still tag te-iru.
        hit("te-iru", "食べていただろう。");
        hit("te-iru", "見ていたんだ。");
        hit("te-iru", "本を読んでいた。");
        miss("masenka-mashou", "手伝ってくれませんか。");
        // Both statement te-kureru and request itadakemasenka in one text.
        let both = "友達が手伝ってくれました。でも、もう一度手伝ってくれませんか。";
        hit("te-kureru", both);
        hit("itadakemasenka", both);
        for text in [
            "あえて言わない。",
            "ほうれん草をあえて食べる。",
            "あえる料理です。",
        ] {
            miss("potential", text);
        }
        hit("potential", "会えてよかったです。");
    }

    #[test]
    fn unit12_homestay_passage_tags_expected_grammar() {
        let wk = WkSubjectLookup::default();
        let passage = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.starts_with("ホストファミリーへのお礼"))
            .expect("Unit 12 homestay passage");
        let plain = strip_ruby_text(passage.content_ruby);
        for slug in [
            "te-kureru",
            "ageru-kureru-morau",
            "te-ageru-morau",
            "te-hoshii",
            "itadakemasenka",
            "potential",
            "te-yokatta",
        ] {
            assert!(
                unit12_slug_hits(&wk, slug, &plain).is_some(),
                "homestay passage should tag `{slug}`"
            );
        }
        assert_eq!(
            unit12_slug_hits(&wk, "te-mo-ii", &plain),
            None,
            "homestay passage must not tag te-mo-ii"
        );
        for slug in ["te-iru", "dake", "masenka-mashou"] {
            assert_eq!(
                unit12_slug_hits(&wk, slug, &plain),
                None,
                "homestay passage must not tag `{slug}`"
            );
        }
    }

    #[test]
    fn unit13_reader_matchers_volitional_you_to_omou_yotei() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit13_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit13_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // volitional hits (generic matcher — lesson sentences, not only the allowlist)
        for text in [
            "行こう。",
            "食べよう。",
            "しよう。",
            "来よう。",
            "こよう。",
            "起きよう。",
            "買おう。",
            "😀行こう。",
            "😀起きよう。",
            "一緒に映画を見よう。",
            "今日は早く寝よう。",
            "駅で会おう。",
            "みんなで頑張ろう。",
            "きょうはえいがをみよう。",
            "🙂今日は早く寝よう！",
            "窓を開けよう。",
            "一緒に出かけよう。",
        ] {
            hit("volitional", text);
        }
        // must NOT tag ましょう / ようだ / ように / ようと思う / ようとする /
        // literary できよう/出来よう / set phrases / greetings / false substrings
        for text in [
            "行きましょう。",
            "雨のようだ。",
            "忘れないように。",
            "先生のように話しません。",
            "行こうと思います。",
            "買おうと思っています。",
            "食べようとしたら、電話が鳴った。",
            "寝ようとする。",
            "できようはずがない。",
            "出来ようはずがない。",
            "しようがない。",
            "みようじを書いてください。",
            "ありがとう。",
            "おはよう。",
        ] {
            miss("volitional", text);
        }
        hit("volitional", "待とう。");
        hit("volitional", "駅で少し待とう。");
        hit("volitional", "宿題をしよう。");

        // you-to-omou hits
        for text in [
            "行こうと思います。",
            "食べようと思う。",
            "買おうと思っています。",
            "しようと思った。",
            "😀行こうと思います。",
        ] {
            hit("you-to-omou", text);
        }
        // prediction / bare と思う — not you-to-omou
        for text in ["行くと思う。", "行くと思います。", "雨だと思います。"] {
            miss("you-to-omou", text);
        }
        // Quoted volitional + later unrelated と思う must not stitch into you-to-omou.
        for text in [
            "行こうと言ったけど、重いと思う。",
            "一緒に行こうと誘われたが、無理だと思う。",
        ] {
            miss("you-to-omou", text);
        }
        // bare volitional without と思う stays on volitional
        hit("volitional", "行こう。");
        miss("you-to-omou", "行こう。");

        // yotei: affirmative が/は + ある only; negatives stay untagged
        for text in [
            "行く予定です。",
            "会議の予定だ。",
            "予定があります。",
            "予定がある。",
            "予定はありますか。",
            "来年の予定はありますか。",
            "😀行く予定です。",
        ] {
            hit("yotei", text);
        }
        for text in [
            "予定がない。",
            "週末は予定がない。",
            "今日は何も予定がありません。",
            "予定外のニュース。",
            "予定表を見てください。",
        ] {
            miss("yotei", text);
        }
    }

    #[test]
    fn unit13_reader_matchers_te_oku_koto_ni_kadouka() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit13_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit13_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // te-oku hits
        for text in [
            "予約しておく。",
            "予約しておきます。",
            "開けておきました。",
            "しておきたい。",
            "残しておいてください。",
            "言っておく。",
            "😀予約しておく。",
            "😀開けておきました。",
            // clear colloquial contractions (token-boundary)
            "😀書いとく。",
            "😀しとく。",
            "😀読んどく。",
            "書いとく。",
            "しとく。",
            "読んどく。",
            // ichidan colloquial
            "食べとく。",
        ] {
            hit("te-oku", text);
        }
        for text in [
            "本を机に置く。",
            "本を机に置きます。",
            "特別です。",
            "特に難しい。",
            "時計を見ます。",
            "毒です。",
            "届く。",
            "ておくれ。",
            "窓が開けてある。",
            // おいしい is not auxiliary おく
            "ケーキを食べておいしかった。",
            "飲んでおいしいと思った。",
            // adverb + く must not look like っとく
            "もっとくわしく。",
            "ずっとくらしている。",
        ] {
            miss("te-oku", text);
        }

        // koto-ni-suru hits — never naru
        for text in [
            "毎日走ることにしました。",
            "飲まないことにする。",
            "飲むことにしています。",
            "😀毎日走ることにしました。",
        ] {
            hit("koto-ni-suru", text);
            miss("koto-ni-naru", text);
        }
        // koto-ni-naru hits — never suru
        for text in [
            "転勤することになりました。",
            "靴を脱ぐことになっています。",
            "😀転勤することになりました。",
        ] {
            hit("koto-ni-naru", text);
            miss("koto-ni-suru", text);
        }
        for text in [
            "富士山に登ったことがある。",
            "日本語を話すことができる。",
            "すること。",
            "ことになっているようです。",
            // no verbal predicate before こと
            "大変なことになった。",
            "そのことにします。",
        ] {
            miss("koto-ni-suru", text);
            miss("koto-ni-naru", text);
        }

        // kadouka hits
        for text in [
            "来るかどうか分かりません。",
            "安いかどうか聞いてみます。",
            "学生かどうか覚えていません。",
            "何時か分からない。",
            "誰が来るか知っていますか。",
            "😀来るかどうか分かりません。",
            "😀何時か分からない。",
            // 、 / soft adverb between か and cognize
            "何時に集まるかまだ分かりません。",
            "試験が何時から始まるか、知っていますか。",
            "駅がどこにあるか、教えてください。",
            "😀何時に集まるかまだ分かりません。",
        ] {
            hit("kadouka", text);
        }
        for text in [
            "行きますか。",
            "これは本ですか。",
            "何か食べます。",
            "誰か来ますか。",
            "どこかへ行きます。",
            "いつか日本へ行きたい。",
            "どうかお願いします。",
            // WH+か indefinite even before cognize verbs
            "何か知っていますか。",
            "何か分かりませんか。",
            "誰か知っていますか。",
            "誰か分かる人はいますか。",
            "誰か教えてください。",
            "どうか教えてください。",
            "いつか分かると思う。",
            "どこか知らない町へ行きたい。",
            // comma after indefinite WH+か still not an embed
            "何か、分かりますか。",
            "誰か、知っていますか。",
        ] {
            miss("kadouka", text);
        }
    }

    #[test]
    fn unit14_reader_matchers_conditionals() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit14_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit14_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // --- to-conditional hits ---
        for text in [
            "春になると暖かくなります。",
            "右に曲がると郵便局があります。",
            "このボタンを押すと窓が開きます。",
            "駅を出ると雨が降っていた。",
            "毎日歩くと健康になる。",
            "安いとすぐ売れる。",
            "信号を右に曲がると学校が見えます。",
            "😀春になると暖かくなります。",
            "😀信号を右に曲がると学校が見えます。",
        ] {
            hit("to-conditional", text);
        }
        // --- to-conditional misses ---
        for text in [
            "行こうと思います。",
            "😀行こうと思います。",
            "日本という国。",
            "パンとご飯。",
            "友達と一緒に行きます。",
            "そのとき。",
            "とても大きい。",
            "行くと思う。",
            // Quotation / reporting と (Round 2 READER)
            "明日行くと答えました。",
            "行くと聞きました。",
            "彼は先生だと聞いた。",
            "来ると約束した。",
            "😀来ると約束した。",
            "来ると約束したのに…",
            "😀来ると約束したのに…",
            "行くと書いてある。",
            "早く寝ると決めた。",
            "😀行くと聞きました。",
            // Obligation ないと… (must not steal from nakereba-naranai)
            "明日までに本を返さないといけない。",
            "😀明日までに本を返さないといけない。",
            "勉強しないといけない。",
            "😀勉強しないといけない。",
            // Split-okurigana kana scraps (ぼくと / いぬと)
            "今日ぼくと遊ぶ。",
            "昨日いぬとさんぽした。",
            // らしい (no と-conditional)
            "したらしい。",
            "😀したらしい。",
        ] {
            miss("to-conditional", text);
        }

        // --- tara-conditional hits ---
        for text in [
            "駅に着いたら連絡してください。",
            "安かったら買うつもりだ。",
            "雨だったらピクニックは中止にしよう。",
            "薬を飲まなかったらもっと悪くなっていたよ。",
            "窓を開けたら雪が降っていた。",
            "書いたら教えて。",
            "遊んだら寝る。",
            "来たら連絡して。",
            "😀安かったら買う。",
            "食べたら寝る。",
            "学生だったら困る。",
            "😀来たら連絡して。",
            // kana きたら (来る) must hit — not blocked by はたらく guards
            "きたら",
            "春がきたら旅行しよう。",
            "😀春がきたら旅行しよう。",
            // たらどうする is a real conditional question (not soft suggestion)
            "雨だったらどうする？",
            "😀雨だったらどうする？",
        ] {
            hit("tara-conditional", text);
        }
        // Prefer missing suggestion たらどうです* ; keep したらしい out (らしい).
        miss("tara-conditional", "したらどうですか。");
        miss("tara-conditional", "😀したらどうですか。");
        miss("tara-conditional", "したらしい。");
        miss("tara-conditional", "😀したらしい。");
        // たら inside kana words (はたらく / たらこ / ぐうたら)
        for text in [
            "はたらく人が多い。",
            "毎日はたらいている。",
            "ぼくはたらこが好きだ。",
            "彼はぐうたらだ。",
            "😀はたらく人が多い。",
        ] {
            miss("tara-conditional", text);
        }

        // --- ba-conditional hits ---
        for text in [
            "毎日練習すれば上手になります。",
            "時間があれば行きます。",
            "わからなければ質問してください。",
            "天気がよければ山が見える。",
            "安ければ買いましょう。",
            "食べればわかる。",
            "書けば上手になる。",
            "😀時間があれば行く。",
            "😀食べればわかる。",
            "静かであれば、ここで勉強できます。",
            "😀静かであれば、ここで勉強できます。",
        ] {
            hit("ba-conditional", text);
        }
        // --- ba-conditional misses (incl. obligation must win) ---
        for text in [
            "ばかり。",
            "ばあい。",
            "場合。",
            "ばら。",
            "ばかな。",
            "行かなければならない。",
            "食べなければいけない。",
            "行かなければなりません。",
            "食べなければいけません。",
            "😀行かなければならない。",
            "😀食べなければいけない。",
            // Part 2 more-specific: ばいい / ばよかった
            "早ければいい。",
            "聞けばいい。",
            "どうすればいいですか。",
            "😀聞けばいいです。",
            "行けばよかった。",
            "言わなければよかった。",
            "😀連絡すればよかったです。",
        ] {
            miss("ba-conditional", text);
        }
        // Part 2 hope といい* must not tag core to-conditional.
        for text in [
            "晴れるといいですね。",
            "合格するといいですね。",
            "安いといいんですが。",
            "学生だといいです。",
            "😀晴れるといいですね。",
            "😀安いといいんですが。",
        ] {
            miss("to-conditional", text);
        }
        // Obligation still tags via なければならない (regression); ba must not steal it.
        for text in ["行かなければならない。", "行かなければなりません。"] {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis("なければならない", text, &analysis).is_some(),
                "obligation must still match なければならない in `{text}`"
            );
            miss("ba-conditional", text);
        }
        // なければいけない is also obligation-shaped — ba must miss even if
        // the long なければならない pattern does not fold いけない.
        miss("ba-conditional", "食べなければいけない。");
        miss("ba-conditional", "食べなければいけません。");

        // --- nara-conditional hits ---
        for text in [
            "日本へ行くなら京都がおすすめです。",
            "寿司なら駅の前の店がおいしいよ。",
            "行きたくないなら無理をしなくてもいいよ。",
            "元気なら大丈夫。",
            "それなら私も行く。",
            "😀寿司なら食べる。",
            "そうするのならいい。",
            "行くんなら教える。",
            "😀行くなら京都。",
        ] {
            hit("nara-conditional", text);
        }
        // --- nara-conditional misses ---
        for text in [
            "ならない。",
            "ならいい。",
            "学生だなら。",
            "😀学生だなら困る。",
            "漢字をならう。",
            "本をならべる。",
            "さようなら。",
            "さようならと言った。",
        ] {
            miss("nara-conditional", text);
        }
    }

    /// Unit 14 part 2 gate keys (seeds may be empty — match gate keys directly).
    #[test]
    fn unit14_reader_matchers_part2() {
        let wk = WkSubjectLookup::default();
        let gate_hit = |key: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(key, text, &analysis).is_some(),
                "expected `{key}` to tag `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |key: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(key, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{key}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // --- ba-ii hits (ばいい + たらいい) ---
        for text in [
            "早ければいい。",
            "聞けばいい。",
            "どうすればいいですか。",
            "どうしたらいいですか。",
            "😀聞けばいいです。",
            "😀どうしたらいいですか。",
        ] {
            gate_hit("〈ba-ii〉", text);
        }
        // Core ば without いい must miss ba-ii.
        for text in [
            "行けば分かります。",
            "安ければ買います。",
            "😀時間があれば行く。",
        ] {
            gate_miss("〈ba-ii〉", text);
        }
        // Obligation stays nakereba — not ba-ii.
        for text in [
            "行かなければならない。",
            "食べなければいけない。",
            "😀行かなければならない。",
        ] {
            gate_miss("〈ba-ii〉", text);
        }

        // --- tara-dou hits ---
        for text in [
            "休んだらどうですか。",
            "相談したらどう?",
            "行ってみたらどうですか。",
            "医者に行ったらいかがですか。",
            "医者に行ったらどうでしょう。",
            "😀休んだらどうですか。",
            "😀行ってみたらどうですか。",
            "😀医者に行ったらいかがですか。",
            "😀医者に行ったらどうでしょう。",
        ] {
            gate_hit("〈tara-dou〉", text);
        }
        // Real conditional たらどうする / plain たら — not suggestion.
        for text in [
            "雨だったらどうする？",
            "着いたら電話して。",
            "😀着いたら電話して。",
        ] {
            gate_miss("〈tara-dou〉", text);
        }
        // tara-conditional still misses suggestion たらどう / いかが and ba-ii たらいい.
        let miss_tara = |text: &str| {
            assert!(
                unit14_slug_hits(&wk, "tara-conditional", text).is_none(),
                "tara-conditional must miss suggestion `{text}`"
            );
        };
        miss_tara("休んだらどうですか。");
        miss_tara("😀休んだらどうですか。");
        miss_tara("相談したらどう?");
        miss_tara("医者に行ったらいかがですか。");
        miss_tara("😀医者に行ったらいかがですか。");
        miss_tara("医者に行ったらどうでしょう。");
        miss_tara("どうしたらいいですか。");
        miss_tara("😀どうしたらいいですか。");
        miss_tara("行ったらいいよ。");
        miss_tara("😀行ったらいいよ。");

        // --- ba-yokatta hits ---
        for text in [
            "行けばよかった。",
            "持ってくればよかった。",
            "言わなければよかった。",
            "連絡すればよかったです。",
            "😀行けばよかった。",
            "😀連絡すればよかったです。",
        ] {
            gate_hit("〈ba-yokatta〉", text);
        }
        // Must not tag てよかった (relief).
        for text in ["来てよかった。", "会えてよかったです。", "😀来てよかった。"]
        {
            gate_miss("〈ba-yokatta〉", text);
        }
        gate_miss("〈ba-yokatta〉", "行けば分かります。");

        // --- to-ii hits ---
        for text in [
            "晴れるといいですね。",
            "晴れるとよいですね。",
            "合格するといいですね。",
            "安いといいんですが。",
            "学生だといいです。",
            "晴れるといいな。",
            "合格するといいな。",
            "晴れるといい。",
            "😀晴れるといいですね。",
            "😀晴れるとよいですね。",
            "😀安いといいんですが。",
            "😀晴れるといいな。",
            "😀晴れるといい。",
        ] {
            gate_hit("〈to-ii〉", text);
        }
        // Core automatic と — not hope. とよい hope must not stay only on to-conditional.
        for text in [
            "春になると暖かくなります。",
            "右に曲がると郵便局があります。",
            "😀春になると暖かくなります。",
        ] {
            gate_miss("〈to-ii〉", text);
        }
        gate_miss("〈to-conditional〉", "晴れるとよいですね。");
        gate_miss("〈to-conditional〉", "😀晴れるとよいですね。");

        // --- te-mo-even-if hits ---
        // Verb/い-adj て・で hosts, plus na-adj + でも (noun + でも dropped).
        for text in [
            "雨が降っても行きます。",
            "雨が降っても、試合をします。",
            "高くても買います。",
            "読んでもわかりません。",
            "静かでも聞こえる。",
            "不便でも、ここに住みたいです。",
            "少し遅れても、来てください。",
            "今から来ても、間に合いますよ。",
            "😀雨が降っても行きます。",
            "😀雨が降っても、試合をします。",
            "😀高くても買います。",
            "😀読んでもわかりません。",
            "😀静かでも聞こえる。",
            "😀不便でも、ここに住みたいです。",
            "😀少し遅れても、来てください。",
            "😀今から来ても、間に合いますよ。",
        ] {
            gate_hit("〈te-mo-even-if〉", text);
        }
        // Permission / soft permission / past permission — even-if must miss.
        for text in [
            "行ってもいいです。",
            "食べても大丈夫です。",
            "食べてもかまわない。",
            "食べてもよろしいですか。",
            "行かなくてもよかった。",
            "出さなくてもよかったです。",
            "来てもよかったです。",
            "😀行ってもいいです。",
            "😀食べてもよろしいですか。",
            "😀行かなくてもよかった。",
            "😀出さなくてもよかったです。",
            "😀来てもよかったです。",
        ] {
            gate_miss("〈te-mo-even-if〉", text);
        }
        // Noun/pronoun + でも offer / means / free-choice — not concessive even-if.
        for text in [
            "お茶でも飲みませんか。",
            "コーヒーでも飲みましょう。",
            "コーヒーでも飲みに行こう。",
            "東京でも雨が降っています。",
            "電車でも行けます。",
            "日曜日でも開いています。",
            "休みでも働きます。",
            "雨の日でも行きます。",
            "誰でもできます。",
            "子供でも分かる。",
            "家でも勉強しますか。",
            "何でも食べます。",
            "😀お茶でも飲みませんか。",
            "😀コーヒーでも飲みましょう。",
            "😀コーヒーでも飲みに行こう。",
            "😀東京でも雨が降っています。",
            "😀電車でも行けます。",
            "😀日曜日でも開いています。",
            "😀休みでも働きます。",
            "😀雨の日でも行きます。",
            "😀誰でもできます。",
            "😀子供でも分かる。",
            "😀家でも勉強しますか。",
            "😀何でも食べます。",
        ] {
            gate_miss("〈te-mo-even-if〉", text);
        }

        // --- baai-wa hits ---
        for text in [
            "遅れた場合は連絡してください。",
            "雨の場合は中止です。",
            "わからない場合は聞いてください。",
            "雨のばあいは中止です。",
            "😀遅れた場合は連絡してください。",
            "😀雨のばあいは中止です。",
        ] {
            gate_hit("〈baai-wa〉", text);
        }
        // Bare / decoy ばあい without host particle context; による/により is not に.
        for text in [
            "場合。",
            "ばあい。",
            "時と場合による。",
            "時と場合によります。",
            "😀場合。",
            "😀時と場合による。",
            "😀時と場合によります。",
        ] {
            gate_miss("〈baai-wa〉", text);
        }

        assert_eq!(BA_II_PATTERNS, &["〈ba-ii〉"]);
        assert_eq!(TARA_DOU_PATTERNS, &["〈tara-dou〉"]);
        assert_eq!(BA_YOKATTA_PATTERNS, &["〈ba-yokatta〉"]);
        assert_eq!(TO_II_PATTERNS, &["〈to-ii〉"]);
        assert_eq!(TE_MO_EVEN_IF_PATTERNS, &["〈te-mo-even-if〉"]);
        assert_eq!(BAAI_WA_PATTERNS, &["〈baai-wa〉"]);
    }

    #[test]
    fn unit14_conditional_patterns_forbid_short_keys() {
        const FORBIDDEN: &[&str] = &[
            "と",
            "ば",
            "たら",
            "だら",
            "なら",
            "れば",
            "えば",
            "なければ",
            "ないと",
            "ると",
            "うと",
            "くと",
            "ぐと",
            "すと",
            "つと",
            "ぬと",
            "ぶと",
            "むと",
            "いと",
            "だと",
        ];
        for key in FORBIDDEN {
            assert!(
                !TO_CONDITIONAL_PATTERNS.contains(key),
                "to-conditional const must not list forbidden `{key}`"
            );
            assert!(
                !TARA_CONDITIONAL_PATTERNS.contains(key),
                "tara-conditional const must not list forbidden `{key}`"
            );
            assert!(
                !BA_CONDITIONAL_PATTERNS.contains(key),
                "ba-conditional const must not list forbidden `{key}`"
            );
            assert!(
                !NARA_CONDITIONAL_PATTERNS.contains(key),
                "nara-conditional const must not list forbidden `{key}`"
            );
            assert!(
                !BA_II_PATTERNS.contains(key),
                "ba-ii const must not list forbidden `{key}`"
            );
            assert!(
                !TARA_DOU_PATTERNS.contains(key),
                "tara-dou const must not list forbidden `{key}`"
            );
            assert!(
                !BA_YOKATTA_PATTERNS.contains(key),
                "ba-yokatta const must not list forbidden `{key}`"
            );
            assert!(
                !TO_II_PATTERNS.contains(key),
                "to-ii const must not list forbidden `{key}`"
            );
            assert!(
                !TE_MO_EVEN_IF_PATTERNS.contains(key),
                "te-mo-even-if const must not list forbidden `{key}`"
            );
            assert!(
                !BAAI_WA_PATTERNS.contains(key),
                "baai-wa const must not list forbidden `{key}`"
            );
        }
        assert_eq!(TO_CONDITIONAL_PATTERNS, &["〈to-cond〉"]);
        assert_eq!(TARA_CONDITIONAL_PATTERNS, &["〈tara-cond〉"]);
        assert_eq!(BA_CONDITIONAL_PATTERNS, &["〈ba-cond〉"]);
        assert_eq!(NARA_CONDITIONAL_PATTERNS, &["〈nara-cond〉"]);
    }

    #[test]
    fn unit11_reader_matchers_disambiguate_potential_sou_shi_and_you_ni_naru() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit11_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit11_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // Potential
        for text in [
            "日本語が話せます。",
            "漢字が読めない。",
            "肉が食べられます。",
            "明日来られますか。",
            "早く帰れます。",
            "運転できます。",
            "勉強できません。",
            "毎朝五時に起きられる。",
            "電話に出られる。",
            "話せるようになりたいです。",
            "😀日本語が話せます。",
            "😀運転できます。",
        ] {
            hit("potential", text);
        }
        for text in [
            "晴れています。",
            "忘れました。",
            "疲れました。",
            "遅れました。",
            "入れてください。",
            "生まれました。",
            "慣れました。",
            "壊れました。",
            "売れています。",
            "窓から山が見えます。",
            "鳥の声が聞こえます。",
            "ここで写真を撮ってはいけません。",
            "宿題をしなければいけません。",
            "本を読まないといけません。",
            "日本語を話すことができます。",
            "ご飯ができました。",
            "駅の前に店ができました。",
            "😀ご飯ができました。",
            "先生に褒められました。",
            "先生に叱られました。",
            "母に叱られました。",
        ] {
            miss("potential", text);
        }
        // Potential must not leak into koto-ga-dekiru
        hit("koto-ga-dekiru", "日本語を話すことができます。");
        miss("koto-ga-dekiru", "運転できます。");
        miss("koto-ga-dekiru", "日本語が話せます。");

        // そう: appearance
        for text in [
            "雨が降りそうです。",
            "このケーキはおいしそうですね。",
            "天気がよさそうです。",
            "時間がなさそうです。",
            "元気そうですね。",
            "高そうな時計。",
            "楽しそうに遊んでいます。",
            "高くなさそうです。",
            "😀雨が降りそうです。",
            "😀天気がよさそうです。",
        ] {
            hit("sou-appearance", text);
            miss("sou-da-hearsay", text);
        }
        // そう: hearsay
        for text in [
            "明日は雨が降るそうです。",
            "あの店はおいしいそうです。",
            "あの人は学生だそうです。",
            "静かだそうです。",
            "昨日雨が降ったそうだ。",
            "先生が来なかったそうです。",
            "😀明日は雨が降るそうです。",
            "😀あの人は学生だそうです。",
        ] {
            hit("sou-da-hearsay", text);
            miss("sou-appearance", text);
        }
        // そう: neither
        for text in [
            "そうですか。",
            "そうですね、明日にしましょう。",
            "私もそう思います。",
            "そうします。",
            "かわいそうですね。",
            "部屋をそうじしました。",
            "先生にそうだんしました。",
            "😀そうですか。",
            "😀かわいそうですね。",
        ] {
            miss("sou-appearance", text);
            miss("sou-da-hearsay", text);
        }

        // ようになる
        hit("you-ni-naru", "話せるようになりたいです。");
        hit("you-ni-naru", "漢字が書けるようになりました。");
        miss("you-ni-naru", "先生のようになりたいです。");
        miss("you-ni-naru", "😀先生のようになりたいです。");

        // てみる
        for text in [
            "作ってみたいです。",
            "食べてみてください。",
            "読んでみます。",
            "読んでみました。",
            "読んでみたい。",
            "😀作ってみたいです。",
        ] {
            hit("te-miru", text);
        }
        for text in [
            "そしてみんなで食べました。",
            "映画を見てみんなで話しました。",
            "やってみせます。",
        ] {
            miss("te-miru", text);
        }

        // し listing
        for text in [
            "この店は安いし、おいしいです。",
            "部屋は静かだし、きれいです。",
            "私は学生だし、お金がありません。",
            "昨日は行ったし、今日は休みます。",
            "高かったし、買いませんでした。",
            "よく行きますし、好きです。",
            "昨日は雨でしたし、寒かったです。",
            "😀安いし、おいしい。",
        ] {
            hit("shi-listing", text);
        }
        for text in [
            "わたしは学生です。",
            "私は学生です。",
            "おいしいです。",
            "くるしいです。",
            "医者に会いました。",
            "石です。",
            "まだしていません。",
            "本を出しました。",
            "だしました。",
            "しかし、行きません。",
            "少し待ってください。",
            "😀わたしは学生です。",
        ] {
            miss("shi-listing", text);
        }
    }

    #[test]
    fn unit11_reader_n3_one_kana_sou_stems_and_ureshii_shi() {
        let wk = WkSubjectLookup::default();
        for (slug, text) in [
            ("sou-appearance", "雨が降りそうです。"),
            ("sou-appearance", "ありそうです。"),
            ("sou-appearance", "今日中にできそうです。"),
            ("sou-appearance", "明日は行けそうです。"),
            ("shi-listing", "うれしいし、楽しいです。"),
        ] {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                unit11_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        }
        for text in ["ありそうです。", "できそうです。", "行けそうです。"] {
            assert!(
                unit11_slug_hits(&wk, "sou-da-hearsay", text).is_none(),
                "`{text}` is appearance, not hearsay"
            );
        }
    }

    fn unit11_check(wk: &WkSubjectLookup, slug: &str, text: &str, want_hit: bool) {
        let got = unit11_slug_hits(wk, slug, text);
        assert_eq!(
            got.is_some(),
            want_hit,
            "`{slug}` on `{text}` matched {got:?} (tokens: {:?})",
            analyze_japanese_text(text, wk)
                .tokens
                .iter()
                .map(|t| (&t.surface, &t.pos, &t.lemma))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn unit11_reader_sou_whitelists_appearance_stems() {
        let wk = WkSubjectLookup::default();
        for text in ["行きたいそうです。", "食べたいそうです。"] {
            unit11_check(&wk, "sou-da-hearsay", text, true);
            unit11_check(&wk, "sou-appearance", text, false);
        }
        for text in [
            "行ったらそう言いました。",
            "行けばそうなる。",
            "高くてそう思った。",
            "よかったらそうしてください。",
            "安ければそうします。",
            "食べろそう。",
            "行かずそう思った。",
            "食べてそう思った。",
            "見てそう思った。",
        ] {
            unit11_check(&wk, "sou-appearance", text, false);
            unit11_check(&wk, "sou-da-hearsay", text, false);
        }
        for text in [
            "雨が降りそうです。",
            "出かけそうです。",
            "問題がありそうです。",
            "できそうですね。",
            "行けそうです。",
            "おいしそうです。",
            "天気がよさそうです。",
            "ゴミを捨てそうです。",
            "子供を育てそうです。",
            "慌てそうです。",
        ] {
            unit11_check(&wk, "sou-appearance", text, true);
            unit11_check(&wk, "sou-da-hearsay", text, false);
        }
        unit11_check(&wk, "sou-da-hearsay", "明日は雨が降るそうです。", true);
        unit11_check(&wk, "sou-appearance", "明日は雨が降るそうです。", false);
    }

    #[test]
    fn unit11_reader_potential_dekiru_needs_suru_noun_or_unknown_noun() {
        let wk = WkSubjectLookup::default();
        for text in [
            "昨日できました。",
            "今年できた店です。",
            "友達できた。",
            "今日できますか。",
            "日本語ができます。",
            "ご飯ができました。",
            "このはさみはよく切れます。",
        ] {
            unit11_check(&wk, "potential", text, false);
        }
        for text in [
            "運転できます。",
            "勉強できます。",
            "予約できます。",
            "写真が撮れる。",
        ] {
            unit11_check(&wk, "potential", text, true);
        }
    }

    #[test]
    fn unit11_reader_shi_listing_ignores_shi_before_small_ya_yu_yo() {
        let wk = WkSubjectLookup::default();
        for text in ["おいしいしょうゆ。", "食べるしゅうかん。", "高いしゃしん。"]
        {
            unit11_check(&wk, "shi-listing", text, false);
        }
        for text in ["高いし、安い。", "うれしいし。"] {
            unit11_check(&wk, "shi-listing", text, true);
        }
    }

    #[test]
    fn unit11p2_reader_dake_shika_kai_toka_matchers() {
        let wk = WkSubjectLookup::default();
        let check_match = |text: &str, pattern: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let res = match_pattern_against_analysis(pattern, text, &analysis);
            assert!(
                res.is_some(),
                "expected `{pattern}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let check_no_match = |text: &str, pattern: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let res = match_pattern_against_analysis(pattern, text, &analysis);
            assert!(
                res.is_none(),
                "expected `{pattern}` NOT to match `{text}`, got {res:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        // だけ
        check_match("水だけ飲みます", "だけ");
        check_match("一つだけ", "だけ");
        check_match("見るだけです", "だけ");
        check_match("😀水だけ飲みます", "だけ");
        check_no_match("学生だけど", "だけ");
        check_no_match("静かだけれど", "だけ");
        check_no_match("一つだけど", "だけ");
        check_no_match("たけ", "だけ");
        check_no_match("竹", "だけ");
        // kedo-ga still owns だけど
        check_match("学生だけど、毎日アルバイトがあります。", "けど");

        // しか — negative predicate required; host + not たしか / affirmative ない-adj
        check_match("水しか飲みません", "しか");
        check_match("水しかありません", "しか");
        check_match("水しか飲まない", "しか");
        check_match("少ししかない", "しか");
        check_match("千円しかありません", "しか");
        check_match("駅しか危なくない", "しか");
        check_match("😀水しか飲みません", "しか");
        // P3: unlisted kana noun hosts still tag
        check_match("りんごしかない", "しか");
        check_match("りんごしかありません", "しか");
        check_match("すししかない", "しか");
        check_no_match("しかし", "しか");
        check_no_match("しかも", "しか");
        check_no_match("しかたがない", "しか");
        check_no_match("仕方がない", "しか");
        check_no_match("しかる", "しか");
        check_no_match("しかく", "しか");
        check_no_match("しかがいます", "しか");
        check_no_match("すこし", "しか");
        // C8 false positives
        check_no_match("しかはいません", "しか");
        check_no_match("しかけがありません", "しか");
        check_no_match("たしかにありません", "しか");
        check_no_match("たしかに行きません", "しか");
        check_no_match("たしかに少ないです", "しか");
        check_no_match("たしかに危ない", "しか");
        check_no_match("水しか少ないです", "しか");

        // 回 / 一回も / 何回も / 時間も / 一人も
        // Decision: 今回/次回 are occasion words, not frequency-count 回 (see match_counter_kai).
        check_match("一週間に三回", "回");
        check_match("一回も行ったことがありません", "回");
        check_match("一回も行ったことがありません", "一回も");
        check_match("何回も行きました", "何回も");
        check_match("😀三回も見ました", "回");
        check_match("三時間も待ちました。", "時間も");
        check_match("😀三時間も待ちました", "時間も");
        check_match("一人も来ませんでした。", "一人も");
        check_match("三回泳ぎます", "回");
        check_match("一回回りました", "回");
        // C9: frequency 回 before unrelated ら/り/る/れ/ろ words
        check_match("一回りんごを食べました", "回");
        check_match("三回れんしゅうしました", "回");
        check_match("二回ろうかを歩きました", "回");
        check_match("二回るすでした", "回");
        check_match("三回", "回");
        check_no_match("時間もない。", "時間も");
        check_no_match("一人で行きます。", "一人も");
        check_no_match("私も行きます。", "一人も");
        check_no_match("回る", "回");
        check_no_match("まわる", "回");
        check_no_match("今回行きます", "回");
        check_no_match("次回", "回");
        check_no_match("三回目です", "回");
        // C9: verb 回る / 一回り — not frequency 回
        check_no_match("一回ります", "回");
        check_no_match("コマが一回りました", "回");
        check_no_match("一回り大きい", "回");
        check_no_match("一回りする", "回");
        // 何回 must not fire nanika-nanimo (何も)
        check_no_match("何回も行きました", "何も");
        check_no_match("何か食べます", "何も");

        // とか (incl. い-adjective hosts)
        check_match("りんごとかバナナとか", "とか");
        check_match("りんごとかみかんとか", "とか");
        check_match("映画を見るとか", "とか");
        check_match("本とか雑誌とか", "とか");
        check_match("😀本とか雑誌とか", "とか");
        check_match("高いとか安いとか", "とか");
        check_match("寒いとか暑いとか言う", "とか");
        check_match("高かったとか", "とか");
        check_match("彼とか私とか", "とか");
        check_match("ゲームとかアニメとかが好きです。", "とか");
        check_match("駅とかコンビニとかに行きます。", "とか");
        check_match("すしとか", "とか");
        // P1: unlisted kana after とか still tags
        check_match("犬とかねこが好き", "とか");
        check_match("犬とかねことか", "とか");
        check_match("いぬとかねことか", "とか");
        check_match("日曜日とかひまです", "とか");
        check_match("パンとかたべます", "とか");
        check_match("本とかかいました", "とか");
        // P2: noun か-reads must not steal とか (紙/傘/顔)
        check_match("テレビとかみる", "とか");
        check_match("映画とかみました", "とか");
        check_match("肉とかさかなとか", "とか");
        check_match("パンとかおにぎりとか", "とか");
        check_no_match("なんとか", "とか");
        check_no_match("とかす", "とか");
        check_no_match("とかい", "とか");
        check_no_match("都会", "とか");
        check_no_match("とかげ", "とか");
        // C6/C7: とか must not steal か / mid-sentence false friends
        check_no_match("友達とかえります", "とか");
        check_no_match("犬とかわいい猫", "とか");
        check_no_match("友達とかえる。", "とか");
        check_no_match("山とかいに住む", "とか");
        check_no_match("本とかすを", "とか");
        // P2: no 紙/傘/顔 tokens when とか is kept
        for text in [
            "テレビとかみる",
            "映画とかみました",
            "肉とかさかなとか",
            "パンとかおにぎりとか",
            "りんごとかみかんとか",
        ] {
            let analysis = analyze_japanese_text(text, &wk);
            for bad in ["紙", "傘", "顔"] {
                assert!(
                    analysis
                        .tokens
                        .iter()
                        .all(|t| t.surface != bad && t.lemma != bad),
                    "{text}: must not emit {bad} (tokens: {:?})",
                    analysis
                        .tokens
                        .iter()
                        .map(|t| (&t.surface, &t.pos, &t.lemma))
                        .collect::<Vec<_>>()
                );
            }
        }

        // Slug-level once seeds expose match_patterns.
        unit11_check(&wk, "dake", "水だけ飲みます。", true);
        unit11_check(&wk, "dake", "学生だけど。", false);
        unit11_check(&wk, "shika-negative", "水しか飲みません。", true);
        unit11_check(&wk, "shika-negative", "しかし。", false);
        unit11_check(&wk, "kai-mo", "一週間に三回泳ぎます。", true);
        unit11_check(&wk, "kai-mo", "三回も見ました。", true);
        unit11_check(&wk, "kai-mo", "一回も行ったことがありません。", true);
        unit11_check(&wk, "kai-mo", "何回も聞きました。", true);
        unit11_check(&wk, "kai-mo", "三時間も待ちました。", true);
        unit11_check(&wk, "kai-mo", "一人も来ませんでした。", true);
        unit11_check(&wk, "kai-mo", "時間もない。", false);
        unit11_check(&wk, "kai-mo", "一人で行きます。", false);
        unit11_check(&wk, "kai-mo", "三回目です。", false);
        unit11_check(&wk, "toka-toka", "本とか雑誌とかを買った。", true);
        unit11_check(&wk, "toka-toka", "なんとかします。", false);
    }

    #[test]
    fn unit11_bakery_passage_tags_expected_grammar() {
        let wk = WkSubjectLookup::default();
        let passage = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.starts_with("新しい仕事でできること"))
            .expect("Unit 11 bakery passage");
        let plain = strip_ruby_text(passage.content_ruby);
        for slug in [
            "potential",
            "you-ni-naru",
            "sou-appearance",
            "te-miru",
            "shi-listing",
        ] {
            assert!(
                unit11_slug_hits(&wk, slug, &plain).is_some(),
                "bakery passage should tag `{slug}`"
            );
        }
        assert_eq!(
            unit11_slug_hits(&wk, "sou-da-hearsay", &plain),
            None,
            "bakery passage uses appearance そう only"
        );
        assert_eq!(unit11_slug_hits(&wk, "koto-ga-dekiru", &plain), None);
    }

    #[test]
    fn normalize_grammar_form_does_not_rewrite_mashita_via_shita() {
        // した→する must not fire inside ました / でした.
        assert_eq!(normalize_grammar_form("食べました"), "食べました");
        assert_eq!(normalize_grammar_form("借りました"), "借りました");
        assert_eq!(normalize_grammar_form("書きました"), "書きました");
        assert_eq!(normalize_grammar_form("学生でした"), "学生だ");
        assert_eq!(normalize_grammar_form("しました"), "する");
        assert_eq!(normalize_grammar_form("した"), "する");
        // Longer explicit rows still win.
        assert_eq!(normalize_grammar_form("ようになりました"), "ようになる");
        assert_eq!(
            normalize_grammar_form("わけにはいきません"),
            "わけにはいかない"
        );
        // Explicit かまいません / と思います rules.
        assert_eq!(normalize_grammar_form("てもかまいません"), "てもかまわない");
        assert_eq!(
            normalize_grammar_form("なくてもかまいません"),
            "なくてもかまわない"
        );
        assert_eq!(normalize_grammar_form("と思います"), "と思う");
        assert_eq!(normalize_grammar_form("と思いました"), "と思う");
        assert_eq!(normalize_grammar_form("と思いません"), "と思う");
        // Godan -す / -う stems must not be corrupted into する / いる.
        assert_eq!(normalize_grammar_form("話した"), "話した");
        assert_eq!(normalize_grammar_form("出しました"), "出しました");
        assert_eq!(normalize_grammar_form("買います"), "買います");
        assert_eq!(normalize_grammar_form("かいます"), "かいます");
        assert_eq!(normalize_grammar_form("ちがいます"), "ちがいます");
        assert_eq!(normalize_grammar_form("かまいません"), "かまいません");
        assert_eq!(normalize_grammar_form("電話した"), "電話する");
        // Legitimate いる after particles / adverbs / nouns still normalizes.
        assert_eq!(normalize_grammar_form("猫がいます"), "猫がいる");
        assert_eq!(normalize_grammar_form("ずっといます"), "ずっといる");
        assert_eq!(normalize_grammar_form("犬といます"), "犬といる");
        assert_eq!(normalize_grammar_form("まだいません"), "まだいる");
        assert_eq!(normalize_grammar_form("一人しかいません"), "一人しかいる");
    }

    #[test]
    fn contracted_te_iru_rejects_godan_tsu_potential_forms() {
        let analyzer = EmbeddedJapaneseAnalyzer;
        let wk = WkSubjectLookup::default();
        for text in ["試合に勝てる。", "重い荷物が持てる。", "ここで待てる。"]
        {
            let analysis = analyzer.analyze(text, &wk);
            assert_eq!(
                match_pattern_against_analysis("てる", text, &analysis),
                None,
                "potential form in '{text}' must not match contracted 〜てる"
            );
        }
        // Real contracted te-iru forms still match.
        for text in ["今ご飯を食べてる。", "駅で待ってる。", "傘を持ってる。"]
        {
            let analysis = analyzer.analyze(text, &wk);
            assert!(
                match_pattern_against_analysis("てる", text, &analysis).is_some(),
                "real contracted te-iru in '{text}' should match 〜てる"
            );
        }
    }

    #[test]
    fn pattern_te_mo_kamawanai_matches_plain_from_polite_pattern() {
        let analyzer = EmbeddedJapaneseAnalyzer;
        let wk = WkSubjectLookup::default();
        let text = "写真を撮ってもかまわない。";
        let analysis = analyzer.analyze(text, &wk);
        assert!(
            match_pattern_against_analysis("てもかまいません", text, &analysis).is_some(),
            "polite pattern てもかまいません should match plain 写真を撮ってもかまわない。"
        );
    }

    #[test]
    fn strip_and_auto_annotate_ruby_roundtrip() {
        let ruby = "[毎日|まいにち][日本語|にほんご]を[勉強|べんきょう]する。";
        let plain = strip_ruby_text(ruby);
        assert_eq!(plain, "毎日日本語を勉強する。");
        assert_eq!(auto_annotate_ruby(&plain), ruby);
    }

    #[test]
    fn analyzes_all_seed_passages_cleanly() {
        let passages = [
            "毎日日本語を勉強しているおかげで、少しずつ日本の新聞が読めるようになりました。まだ分からない漢字もありますが、毎日読んでみることにしています。来年、日本で働くために、今も頑張っています。",
            "昨日は雨が降っていましたが、友達と公園へ行きました。傘を忘れてしまいましたから、駅で新しい傘を買わなければなりませんでした。でも、一緒に温かいお茶を飲みながら話して、とても楽しかったです。",
            "先月日本に来たばかりなので、まだ電車の乗り換えに慣れていません。国によって規則や挨拶の仕方が違います。生活が大変なわけではありませんが、早く日本語が上手になるようにしています。",
            "台風が近づいているにもかかわらず、会議は予定通り行われるはずです。大切な約束なので、遅れるわけにはいきません。大雨のせいで交通が乱れるに違いないので、早めに出発しておくつもりです。",
        ];

        let analyzer = EmbeddedJapaneseAnalyzer;
        let wk = WkSubjectLookup::default();
        for p in passages {
            let analysis = analyzer.analyze(p, &wk);
            let stripped = strip_ruby_text(&analysis.annotated_ruby);
            assert_eq!(
                stripped, p,
                "ruby roundtrip must preserve exact surface text"
            );
            // Ensure no kanji-bearing word in our seed passages was left without furigana
            assert!(
                !analysis
                    .tokens
                    .iter()
                    .any(|t| t.surface.chars().any(is_kanji) && t.reading.is_empty()),
                "all kanji tokens in seed passage should have readings: {:?}",
                analysis
                    .tokens
                    .iter()
                    .filter(|t| t.surface.chars().any(is_kanji) && t.reading.is_empty())
                    .map(|t| &t.surface)
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn unit15_reader_matchers_evidentials() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit15_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit15_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos))
                    .collect::<Vec<_>>()
            );
        };

        assert_eq!(KAMO_SHIRENAI_PATTERNS, &["〈kamo-shirenai〉"]);
        assert_eq!(SOU_DA_HEARSAY_GATE_PATTERNS, &["〈sou-da-hearsay〉"]);
        assert_eq!(YOU_DA_PATTERNS, &["〈you-da〉"]);
        assert_eq!(MITAI_PATTERNS, &["〈mitai〉"]);
        assert_eq!(RASHII_PATTERNS, &["〈rashii〉"]);

        // --- kamo-shirenai ---
        for text in [
            "雨が降るかもしれない。",
            "本当かもしれません。",
            "彼は来ないかも。",
            "雨が降るかもね。",
            "本当かもよ。",
            "そうかもよね。",
            "雨かもなあ。",
            "😀雨が降るかもしれない。",
            "😀本当かも。",
            "🌸明日は雨かもよ。",
        ] {
            hit("kamo-shirenai", text);
            gate_hit("〈kamo-shirenai〉", text);
        }
        for text in [
            "知れない。",
            "😀知れない。",
            "かも。",
            "なにもかも。",
            // Bare かも must not fire inside nouns / conjunctions / mid-clause.
            "かもめ。",
            "しかも。",
            "誰かもう。",
            "誰かもよく知らない。",
            "🌸誰かもよく知らない。",
            "誰かもなく。",
            "誰かもない。",
            "誰かもねむい。",
            "ばかもの。",
            "てよかった。",
            "行けばいい。",
        ] {
            miss("kamo-shirenai", text);
            gate_miss("〈kamo-shirenai〉", text);
        }

        // --- sou-da-hearsay (gate key + Unit 11 regression) ---
        for text in [
            "明日は雨が降るそうです。",
            "あの人は学生だそうです。",
            "😀明日は雨が降るそうです。",
        ] {
            hit("sou-da-hearsay", text);
            gate_hit("〈sou-da-hearsay〉", text);
            // Backward-compat seed patterns still work.
            gate_hit("そうです", text);
        }
        for text in [
            "雨が降りそうです。",
            "そうですね、明日にしましょう。",
            "そうですか。",
            "😀そうですね。",
            "かわいそうですね。",
        ] {
            miss("sou-da-hearsay", text);
            gate_miss("〈sou-da-hearsay〉", text);
        }

        // --- you-da ---
        for text in [
            "外は雨が降っているようです。",
            "彼は風邪をひいたようだ。",
            "学生のようだ。",
            "静かなようです。",
            "😀外は雨が降っているようです。",
            "😀学生のようだ。",
        ] {
            hit("you-da", text);
            gate_hit("〈you-da〉", text);
        }
        for text in [
            "行こうと思う。",
            "忘れないようにする。",
            "合格するように勉強する。",
            "先生のようになりたい。",
            "そういう人。",
            "どのようにしますか。",
            "😀行こうと思う。",
            "😀先生のようになりたい。",
            "てよかった。",
            "行けばいい。",
            "ようだ。",
        ] {
            miss("you-da", text);
            gate_miss("〈you-da〉", text);
        }

        // --- mitai ---
        for text in [
            "雨が降るみたいです。",
            "子供みたいだ。",
            "静かみたい。",
            "😀雨が降るみたいです。",
            "😀子供みたいだ。",
        ] {
            hit("mitai", text);
            gate_hit("〈mitai〉", text);
        }
        for text in [
            "見た。",
            "見て。",
            "見てみた。",
            "作ってみたいです。",
            "読んでみたい。",
            "😀見てみた。",
            "😀作ってみたいです。",
            "みたいです。",
        ] {
            miss("mitai", text);
            gate_miss("〈mitai〉", text);
        }

        // --- rashii ---
        for text in [
            "明日は雪が降るらしいです。",
            "彼は学生らしい。",
            "おいしいらしいよ。",
            "学生らしい",
            "降るらしい",
            "雪が降るらしいです",
            "😀彼は学生らしい。",
            "😀明日は雪が降るらしいです。",
        ] {
            hit("rashii", text);
            gate_hit("〈rashii〉", text);
        }
        for text in [
            "珍しい本。",
            "新しい車。",
            "羨ましい。",
            "正しい答え。",
            "楽しい。",
            "嬉しい。",
            // Kana lexical …ら+しい must not tag (substring らしい), including inflected.
            "めずらしい本。",
            "あたらしい車。",
            "めずらしいですね。",
            "めずらしく雪が降った。",
            "あたらしかった。",
            "すばらしかった。",
            "いやらしい人だ。",
            "めずらしいですね",
            "いやらしい。",
            "かわいらしい。",
            "わざとらしい。",
            "可愛らしい犬",
            "可愛らしかった。",
            "愛らしい。",
            "ばからしい",
            "ばからしくなった。",
            "馬鹿らしい。",
            "あほらしい",
            "汚らしい",
            "汚らしく",
            "憎らしい。",
            "もっともらしい。",
            "しおらしい。",
            "😀めずらしい本。",
            "😀あたらしい車。",
            "😀めずらしいですね",
            "😀いやらしい。",
            "😀珍しい本。",
            "😀新しい車。",
            "🌸可愛らしい犬",
            "🌸ばからしい",
            "🌸汚らしい",
            "🌸愛らしい",
            "🌸馬鹿らしい",
            "🌸あほらしい",
            "🌸憎らしい",
            "🌸もっともらしい",
            "🌸しおらしい",
            "らしい。",
        ] {
            miss("rashii", text);
            gate_miss("〈rashii〉", text);
        }
        // Nested evidential after lexical あたらしい / 可愛らしい must still tag the second らしい.
        hit("rashii", "あたらしいらしい");
        gate_hit("〈rashii〉", "あたらしいらしい");
        hit("rashii", "🌸可愛らしいらしい");
        gate_hit("〈rashii〉", "🌸可愛らしいらしい");
        // Shattered い-adj hosts should still tag mitai / you-da.
        hit("mitai", "おかしいみたいです");
        gate_hit("〈mitai〉", "おかしいみたいです");
        hit("you-da", "おかしいようです");
        gate_hit("〈you-da〉", "おかしいようです");

        // contrast-evidential and contrast-certainty have empty match_patterns — no reader hits expected.
        for slug in ["contrast-evidential", "contrast-certainty"] {
            assert!(
                crate::seed_data_extra::all_seed_grammar()
                    .into_iter()
                    .find(|g| g.slug == slug)
                    .unwrap()
                    .match_patterns
                    .is_empty(),
                "{slug} must have empty match_patterns"
            );
        }
    }

    #[test]
    fn unit15_part2_reader_matchers_hazu_tte_garu() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit15_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit15_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos))
                    .collect::<Vec<_>>()
            );
        };

        assert_eq!(HAZU_DA_PATTERNS, &["〈hazu-da〉"]);
        assert_eq!(HAZU_GA_NAI_PATTERNS, &["〈hazu-ga-nai〉"]);
        assert_eq!(TTE_PATTERNS, &["〈tte〉"]);
        assert_eq!(GARU_PATTERNS, &["〈garu〉"]);

        // --- hazu-ga-nai ---
        for text in [
            "そんな簡単な問題を間違えるはずがありません。",
            "そんなことが起きるはずがない。",
            "この時計がそんなに安いはずがない。",
            "彼は先生のはずがない。",
            "このテストが簡単なはずがない。",
            "そんなことを知っているはずがなかった。",
            "彼が忘れるはずがありませんでした。",
            "そんなはずはない。",
            "忘れるはずはありません。",
            "そんなはずはなかった。",
            "忘れるはずはありませんでした。",
            "そんなはずがないね。",
            "彼が嘘をつくはずがない。",
            "彼がそんな嘘をつくはずがありません。",
            "🌸そんなことが起きるはずがない。",
            "🌸彼は先生のはずはありません。",
            "🌸彼が嘘をつくはずがない。",
            "🌸彼がそんな嘘をつくはずがありません。",
        ] {
            hit("hazu-ga-nai", text);
            gate_hit("〈hazu-ga-nai〉", text);
            // hazu-da must NOT steal hazu-ga-nai sentences!
            miss("hazu-da", text);
            gate_miss("〈hazu-da〉", text);
        }
        for text in [
            "はずがない。",
            "こんなことになるはずではない。",
            "そんなはずじゃない。",
            "こんなことになるはずではなかった。",
            "そんなはずじゃなかった。",
            "彼はもう駅に着いているはずです。",
            "外れだ。",
            "恥ずかしい。",
            "弾む。",
            "はずれだ。",
            "🌸はずがない。",
        ] {
            miss("hazu-ga-nai", text);
            gate_miss("〈hazu-ga-nai〉", text);
        }

        // --- hazu-da ---
        for text in [
            "彼はもう駅に着いているはずです。",
            "今日は日曜日だから、図書館は閉まっているはずです。",
            "鍵はテーブルの上に置いたはずなのに、ない。",
            "会議は三時から始まるはずだった。",
            "会議は三時から始まるはずでした。",
            "昨日メールを送ったから、もう届いているはずだ。",
            "彼は学生のはずです。",
            "図書館は静かなはずだ。",
            "今日は雨が降らないはずだ。",
            "来るはずですが、まだ着きません。",
            "来るはずなんです。",
            "こんなことになるはずではなかった。",
            "そんなはずじゃなかった。",
            "彼は学生のはずではない。",
            "本を読んだはずだ。",
            "彼が嘘をつくはずだ。",
            "友達に会うはずだ。",
            "🌸彼は学生のはずです。",
            "🌸図書館は静かなはずだ。",
            "🌸彼が嘘をつくはずだ。",
            "🌸友達に会うはずだ。",
        ] {
            hit("hazu-da", text);
            gate_hit("〈hazu-da〉", text);
            miss("hazu-ga-nai", text);
            gate_miss("〈hazu-ga-nai〉", text);
        }
        for text in [
            "はずだ。",
            "はずがない。",
            "外れだ。",
            "はずれだ。",
            "恥ずかしい。",
            "弾む。",
            "学生はずだ。",
            "静かはずだ。",
            "行きますはずだ。",
            "行ってはずだ。",
            "学生だはずだ。",
            "一つはずだ。",
            "きのうはずだ。",
            "🌸はずだ。",
        ] {
            miss("hazu-da", text);
            gate_miss("〈hazu-da〉", text);
        }

        // --- tte ---
        for text in [
            "明日休みだって。",
            "彼は学生だって。",
            "本当だって。",
            "部屋は静かだって。",
            "昨日は元気だったって。",
            "田中さんも来るって言っていたよ。",
            "来月から雨が降るって。",
            "あの店のケーキはおいしいって。",
            "昨日はとても忙しかったって。",
            "彼も食べたって言った。",
            "明日は来ないって聞いた。",
            "ここに書いてあったって思う。",
            "来るってね。",
            "来るってよ。",
            "来るってよね。",
            "来るってさ。",
            "「さくら」って店を知っている？",
            "「会」って何？",
            "「歌」って何？",
            "『合う』って何？",
            "「ねこ」って店",
            "『待つ』ってどういう意味？",
            "田中って人から電話があったよ。",
            "これって何？",
            "田中さんって優しいね。",
            "漢字って難しいよね。",
            "大阪って、遠いよね。",
            "大阪って遠いよね。",
            "日本語って難しいね。",
            "試合って緊張するね。",
            "勝負って面白いね。",
            "勝負って何？",
            "ねこってかわいいね。",
            "あしたって楽しいね。",
            "あしたって何？",
            "せんせいって優しいね。",
            "せんせいってやさしいね。",
            "おかねって大切だね。",
            "おかねって何？",
            "しごとって大変だね。",
            "しごとって何？",
            "さかなっておいしいね。",
            "さかなって何？",
            "ほんとうって大切だね。",
            "わさびって何？",
            "メールって何？",
            "ゲームって楽しいね。",
            "働くって。",
            "働くって何？",
            "働くって大変だね。",
            "行くって言っていた。",
            "買っておくって言っていた。",
            "読んでおくって言っていた。",
            "歌っておくって言っていた。",
            "あめがふるって。",
            "くるって言っていたよ。",
            "せまいって。",
            "しゅうまつって楽しいね。",
            "銀行って便利だね。",
            "旅行ってよかった。",
            "大切ってどう書く？",
            "きのうって何？",
            "ほんとうって何？",
            "みそっておいしい。",
            "ぼくだって。",
            "めずらしいって。",
            "🌸明日休みだって。",
            "🌸田中さんも来るって言っていたよ。",
            "🌸おいしいって。",
            "🌸忙しかったって聞いた。",
            "🌸「さくら」って店",
            "🌸「会」って何？",
            "🌸「歌」って何？",
            "🌸『合う』って何？",
            "🌸「ねこ」って店",
            "🌸『待つ』ってどういう意味？",
            "🌸これって何？",
            "🌸田中さんって優しいね。",
            "🌸漢字って難しいよね。",
            "🌸大阪って遠いよね。",
            "🌸日本語って難しいね。",
            "🌸試合って緊張するね。",
            "🌸勝負って面白いね。",
            "🌸ねこってかわいいね。",
            "🌸あしたって楽しいね。",
            "🌸せんせいって優しいね。",
            "🌸せんせいってやさしいね。",
            "🌸おかねって大切だね。",
            "🌸しごとって大変だね。",
            "🌸さかなっておいしいね。",
            "🌸ほんとうって大切だね。",
            "🌸メールって何？",
            "🌸ゲームって楽しいね。",
            "🌸働くって。",
            "🌸行くって言っていた。",
            "🌸買っておくって言っていた。",
            // P1-3a: multi-kanji compound nouns ending in a stem-kanji must pass 〈tte〉
            "単語って何？",
            "弁当って何？",
            "復習って何？",
            "予習って何？",
            "出張って何？",
            "留守って何？",
            "一回って何？",
            "今回って何回目？",
            "担当って誰？",
            "物語って長いね。",
            "招待って何？",
            "放送って何？",
            "機会って何？",
            "体育って何？",
            "国会って何？",
            "口座って何？",
            "国語って何？",
            "決勝って何？",
            "販売って何？",
            "🌸単語って何？",
            "🌸弁当って何？",
            "🌸復習って何？",
            "🌸出張って何？",
            "🌸留守って何？",
            "🌸一回って何？",
            "🌸今回って何回目？",
            "🌸担当って誰？",
            "🌸物語って長いね。",
            "🌸招待って何？",
            "🌸放送って何？",
            "🌸機会って何？",
            "🌸体育って何？",
            "🌸国会って何？",
            "🌸口座って何？",
            // P1-3b: godan う/つ/る dictionary & past forms from EXTRA_GODAN_UTSURU_STEMS
            "会うって。",
            "歌うって言ってた。",
            "歌ったって。",
            "誘うって。",
            "踊ったって。",
            "🌸会うって。",
            "🌸歌うって言ってた。",
            "🌸歌ったって。",
            "🌸誘うって。",
            "🌸踊ったって。",
            // P2-S4: bare casual echo/topic question ほんとうって？
            "ほんとうって？",
            "🌸ほんとうって？",
        ] {
            hit("tte", text);
            gate_hit("〈tte〉", text);
        }
        for text in [
            "言って。",
            "待って！",
            "学校に行って。",
            "パンを買って。",
            "そう思って。",
            "よく知って。",
            "ケーキを作って。",
            "雨が降って。",
            "写真をとって。",
            "写真を撮って。",
            "電車に乗って。",
            "家に帰って。",
            "ここに立って。",
            "椅子に座って。",
            "公園を走って。",
            "辞書を使って。",
            "荷物を持って。",
            "みんなで笑って。",
            "ちょっと困って。",
            "色が違って。",
            "忘れてしまって。",
            "これをやって。",
            "先生になって。",
            "先生はそう言っている。",
            "友達を待っていた。",
            "みんな帰ってしまった。",
            "友達が帰ってきた。",
            // P1-1: godan う/つ/る って-forms (kanji, compound, & pure-kana) must never tag 〈tte〉
            "目立ってよかった。",
            "役立って、帰った。",
            "貰ってよかった。",
            "配って何？",
            "参ってよかった。",
            "踊ってよかった。",
            "おどってくれた。",
            "みんなでおくって帰った。",
            "一人でおくって帰った。",
            "バスでおくってくれた。",
            "祀ってよかった。",
            "粘ってよかった。",
            "揺すってみた。",
            "揺さぶってみた。",
            "間に合ってよかった。",
            "会ってよかった。",
            "歌ってくれた。",
            "誘って、帰った。",
            "がんばってよかった。",
            "謝って何？",
            "眠ってよかった。",
            "触ってみたい。",
            "握ってくれた。",
            "断ってよかった。",
            "戦っていた。",
            "祝ってくれた。",
            "願っていた。",
            "迷っている。",
            "嫌っていた。",
            "扱っていた。",
            "失ってしまった。",
            "育っている。",
            "経っていた。",
            "光っていた。",
            "写っていた。",
            "映っている。",
            "移っていた。",
            "滑ってしまった。",
            "喋っていた。",
            "きってくれた。",
            "紙をきってくれた。",
            "パンをかってくれた。",
            "友達にあってよかった。",
            "おくってくれた。",
            "手紙をおくって。",
            "あらってくれた。",
            "うたってくれた。",
            "おこっていた。",
            "ねむっていた。",
            "もらってよかった。",
            "くばってくれた。",
            "まいってよかった。",
            "ねばっていた。",
            "ゆすっていた。",
            "ゆさぶっていた。",
            "まつっていた。",
            "食べていって。",
            "とってもおいしい。",
            "ずっと勉強している。",
            "やっぱり寒いですね。",
            "だって、時間がないんだよ。",
            "だって寒いんだもん。",
            "人によって違う。",
            "あなたによって違う。",
            "私にとって大切だ。",
            "🌸待って！",
            "🌸立っている。",
            "🌸だって、仕方ないよ。",
            "🌸とってもおいしい。",
            "🌸目立ってよかった。",
            "🌸役立って、帰った。",
            "🌸貰ってよかった。",
            "🌸配って何？",
            "🌸参ってよかった。",
            "🌸踊ってよかった。",
            "🌸おどってくれた。",
            "🌸みんなでおくって帰った。",
            "🌸間に合ってよかった。",
            "🌸会ってよかった。",
            "🌸歌ってくれた。",
            "🌸誘って、帰った。",
            "🌸がんばってよかった。",
            "🌸謝って何？",
            "🌸眠ってよかった。",
            "🌸触ってみたい。",
            "🌸断ってよかった。",
            "🌸祝ってくれた。",
            "🌸迷っている。",
            "🌸映っている。",
            "🌸きってくれた。",
            "🌸おくってくれた。",
            "🌸あらってくれた。",
            "🌸うたってくれた。",
            "🌸おこっていた。",
            "🌸ねむっていた。",
            // P2-S1: kanji+hiragana+kanji stems & rare 1-kanji godan う/つ/る verbs
            "振り返って見た。",
            "言い争っていた。",
            "言争っていた。",
            "遮っていた。",
            "滞っていた。",
            "罵っていた。",
            "偽っていた。",
            "侮っていた。",
            "灯っていた。",
            "茂っていた。",
            "繰っていた。",
            "唸っていた。",
            "嘲っていた。",
            "猛っていた。",
            "🌸振り返って見た。",
            "🌸言い争っていた。",
            "🌸言争っていた。",
            "🌸遮っていた。",
            "🌸滞っていた。",
            "🌸罵っていた。",
            "🌸偽っていた。",
            "🌸侮っていた。",
            "🌸灯っていた。",
            "🌸茂っていた。",
            "🌸繰っていた。",
            "🌸唸っていた。",
            "🌸嘲っていた。",
            "🌸猛っていた。",
            // P2-S2: case particle + も/は + って (持つ / 貼る / 這う)
            "友達にもってよかった。",
            "みんなではって帰った。",
            "🌸友達にもってよかった。",
            "🌸みんなではって帰った。",
        ] {
            miss("tte", text);
            gate_miss("〈tte〉", text);
        }

        // --- garu ---
        for text in [
            "子供は新しいゲームを欲しがっています。",
            "妹は冬になるといつも寒がります。",
            "猫はお風呂を嫌がっている。",
            "弟は毎日公園へ行きたがっています。",
            "友達は日本のアニメを見たがっていた。",
            "犬は外に出たがらない。",
            "犬が暑がっている。",
            "子供が犬を怖がります。",
            "頭を痛がっていた。",
            "みんなが嬉しがった。",
            "別れを悲しがりました。",
            "みんな寂しがっている。",
            "友達を羨ましがっている。",
            "人前で恥ずかしがる。",
            "昼から眠がっている。",
            "荷物を重がる。",
            "背中を痒がっていた。",
            "息を苦しがっている。",
            "辛い仕事を辛がる。",
            "いつも強がっている。",
            "客が珍しがります。",
            "友達は残念がっていました。",
            "みんな不思議がっている。",
            "得意がっている。",
            "みんな苦手がる。",
            "面倒くさがらないで。",
            "ケーキを食べたがっている。",
            "🌸子供は新しいゲームを欲しがっています。",
            "🌸弟は毎日公園へ行きたがっています。",
            "🌸猫はお風呂を嫌がっている。",
        ] {
            hit("garu", text);
            gate_hit("〈garu〉", text);
        }
        for text in [
            "物価が上がる。",
            "階段を上がっている。",
            "気温が下がる。",
            "右に曲がる。",
            "道が広がる。",
            "電線がつながる。",
            "道が繋がっている。",
            "ボールが転がる。",
            "鳥が群がる。",
            "山に跨がる。",
            "階段をあがる。",
            "熱がさがる。",
            "角をまがる。",
            "世界がひろがる。",
            "ボールがころがる。",
            "がる。",
            "たがる。",
            "🌸階段を上がる。",
            "🌸道が広がる。",
            "🌸熱がさがる。",
        ] {
            miss("garu", text);
            gate_miss("〈garu〉", text);
        }

        // SEED_PASSAGES passage 11 ("オフィスのうわさ話") tags all Unit 15 gate keys cleanly.
        let gossip = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.contains("オフィスのうわさ話"))
            .expect("passage 11 must exist");
        let plain = strip_ruby_text(gossip.content_ruby);
        for slug in [
            "kamo-shirenai",
            "sou-da-hearsay",
            "you-da",
            "mitai",
            "rashii",
            "hazu-da",
            "hazu-ga-nai",
            "tte",
            "garu",
        ] {
            hit(slug, &plain);
        }
    }

    #[test]
    fn yo_ne_masu_yo_preserves_corpus_hits_after_lexicon_revert() {
        let wk = WkSubjectLookup::default();
        for text in [
            "でも、歌は歌えますよ。",
            "はい。終わったあとで会えますよ。",
            "今から来ても、間に合いますよ。",
            "今からきても、間に合いますよ。",
            "毎日デザートを食べすぎると、太りますよ。",
            "毎日デザートをたべすぎると、太りますよ。",
            "行きますよ。",
            "待ちますよ。",
            "🌸でも、歌は歌えますよ。",
            "🌸はい。終わったあとで会えますよ。",
            "🌸今から来ても、間に合いますよ。",
            "🌸今からきても、間に合いますよ。",
            "🌸毎日デザートを食べすぎると、太りますよ。",
            "🌸毎日デザートをたべすぎると、太りますよ。",
            "🌸行きますよ。",
            "🌸待ちますよ。",
        ] {
            let analysis = analyze_japanese_text(text, &wk);
            let matched = ["ですよ", "ですね", "ますよ", "ますね"]
                .iter()
                .any(|pat| match_pattern_against_analysis(pat, text, &analysis).is_some());
            assert!(
                matched,
                "expected `yo-ne` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
            assert!(
                match_pattern_against_analysis("ますよ", text, &analysis).is_some(),
                "expected `ますよ` pattern to match `{text}`"
            );
        }

        for text in [
            "行きますよう、お願いします。",
            "🌸行きますよう、お願いします。",
            "間に合いますよう、お願いします。",
            "歌いますよう、お願いします。",
            "🌸歌いますよう、お願いします。",
        ] {
            let analysis = analyze_japanese_text(text, &wk);
            for pat in ["ですよ", "ですね", "ますよ", "ますね"] {
                let got = match_pattern_against_analysis(pat, text, &analysis);
                assert!(
                    got.is_none(),
                    "expected `yo-ne` pattern `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                    analysis
                        .tokens
                        .iter()
                        .map(|t| (&t.surface, &t.pos, &t.lemma))
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn unit16_reader_matchers_te_shimau_and_te_aru() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit16_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit16_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        assert_eq!(TE_SHIMAU_PATTERNS, &["〈te-shimau〉"]);
        assert_eq!(TE_ARU_PATTERNS, &["〈te-aru〉"]);

        // --- te-shimau hits (standard + casual contractions + 🌸 multibyte prefix) ---
        for text in [
            "電車の中に傘を忘れてしまいました。",
            "電車に傘を忘れてしまった。",
            "全部忘れてしまう。",
            "仕事が終わらせてしまいます。",
            "締め切りまでに仕事を終わらせてしまいます。",
            "忘れてしまって、ごめんなさい。",
            "忘れてしまわないでください。",
            "食べてしまいませんか。",
            "食べてしまえば楽になる。",
            "その本は昨日のうちに全部読んでしまった。",
            "ジュースを飲んでしまいます。",
            "本を読んでしまいました。",
            "遊んでしまって、宿題ができなかった。",
            "割ってしまいました。",
            "忘れちゃう。",
            "忘れちゃった。",
            "食べちゃう。",
            "食べちゃいました。",
            "読んじゃう。",
            "読んじゃった。",
            "飲んじゃった。",
            "書いちゃう。",
            "買っちゃう。",
            "やっちゃう。",
            "言っちゃった。",
            "しちゃう。",
            "勉強しちゃう。",
            "きちゃった。",
            "来ちゃった。",
            "泳いじゃった。",
            "急いじゃう。",
            "忘れちゃいます。",
            "忘れちゃって。",
            "忘れちゃわない。",
            "読んじゃいます。",
            "読んじゃいました。",
            "読んじゃって。",
            "読んじゃわない。",
            "🌸電車の中に傘を忘れてしまいました。",
            "🌸その本は昨日のうちに全部読んでしまった。",
            "🌸忘れちゃう。",
            "🌸忘れちゃった。",
            "🌸食べちゃいました。",
            "🌸読んじゃった。",
            "🌸しちゃう。",
            "🌸きちゃった。",
            "消しちゃった。",
            "出しちゃった。",
            "話しちゃった。",
            "壊しちゃいました。",
            "落としてしまった。",
            "落としちゃった。",
            "貸しちゃいました。",
            "押しちゃった。",
            "起こしちゃった。",
            "回しちゃった。",
            "失くしちゃった。",
            "急いでいたから、メールを消しちゃいました。",
            "寝る前に宿題をやってしまいましょう。",
            "やってしまおう。",
            "忘れてしまいそう。",
            "忘れてしまいそうだ。",
            "忘れてしまいそうです。",
            "食べちゃおう。",
            "読んじゃおう。",
            "忘れちゃいましょう。",
            "読んじゃいましょう。",
            "食べちゃいませんか。",
            "読んじゃいませんか。",
            "食べちゃえば。",
            "読んじゃえば。",
            "🌸消しちゃった。",
            "🌸出しちゃった。",
            "🌸話しちゃった。",
            "🌸壊しちゃいました。",
            "🌸落としてしまった。",
            "🌸落としちゃった。",
            "🌸貸しちゃいました。",
            "🌸押しちゃった。",
            "🌸起こしちゃった。",
            "🌸回しちゃった。",
            "🌸失くしちゃった。",
            "🌸急いでいたから、メールを消しちゃいました。",
            "🌸寝る前に宿題をやってしまいましょう。",
            "🌸忘れてしまいそうです。",
            "🌸読んじゃいましょう。",
        ] {
            hit("te-shimau", text);
            gate_hit("〈te-shimau〉", text);
        }

        // --- te-shimau traps (MUST NOT hit) ---
        for text in [
            "赤ちゃんが笑っている。",
            "おっちゃんが来た。",
            "おばあちゃんに会った。",
            "ゆいちゃんに案内してもらいました。",
            "温かい紅茶を飲みます。",
            "こうちゃうまいね。",
            "おもちゃで遊ぶ。",
            "おもちゃうりばはどこ？",
            "かぼちゃを食べる。",
            "かぼちゃうまい。",
            "ぐちゃぐちゃになった。",
            "ぐちゃぐちゃうるさい。",
            "めっちゃおいしい。",
            "めっちゃうまい。",
            "ちゃんと勉強してください。",
            "ちゃわんを洗う。",
            "じゃんけんしよう。",
            "そんなんじゃない。",
            "んじゃ、また明日。",
            "ちゃう。",
            "じゃう。",
            "しまった！",
            "本を机にしまう。",
            "てしまう。",
            "忘れてちゃう。",
            "読んでちゃう。",
            "好きちゃう。",
            "高いちゃう。",
            "🌸赤ちゃんが笑っている。",
            "🌸おばあちゃん。",
            "🌸紅茶を飲む。",
            "🌸めっちゃうまい。",
            "🌸じゃんけんしよう。",
        ] {
            miss("te-shimau", text);
            gate_miss("〈te-shimau〉", text);
        }

        // --- te-aru hits (transitive V-て/で + ある/あります/あった/ありました + 🌸) ---
        for text in [
            "窓が開けてある。",
            "窓が開けてあります。",
            "地図が貼ってある。",
            "名前が書いてあります。",
            "電気がつけてある。",
            "電気が付けてあります。",
            "お皿が並べてあります。",
            "ジュースが冷やしてある。",
            "ドアが閉めてあった。",
            "電気が消してあります。",
            "頼んである。",
            "たのんである。",
            "壁にはってある。",
            "名前がかいてあります。",
            "窓があけてある。",
            "お皿がならべてあります。",
            "ジュースがひやしてある。",
            "ドアがしめてあった。",
            "電気がけしてあります。",
            "友達を呼んである。",
            "荷物が積んである。",
            "予定が組んであります。",
            "机が運んであった。",
            "ひもが結んでありました。",
            "🌸窓が開けてある。",
            "🌸地図が貼ってある。",
            "🌸名前が書いてあります。",
            "🌸電気がつけてある。",
            "🌸お皿が並べてあります。",
            "🌸ジュースが冷やしてある。",
            "🌸閉めてあった。",
            "🌸消してあります。",
            "🌸頼んである。",
            "🌸壁にはってある。",
            "書いてありません。",
            "書いてありませんでした。",
            "メモが書いてあって助かった。",
            "ゆでてある。",
            "茹でてある。",
            "撫でてある。",
            "なでてある。",
            "かなでてある。",
            "しまってある。",
            "仕舞ってある。",
            "🌸書いてありません。",
            "🌸書いてありませんでした。",
            "🌸メモが書いてあって助かった。",
            "🌸ゆでてある。",
            "🌸茹でてある。",
            "🌸撫でてある。",
            "🌸しまってある。",
            "🌸仕舞ってある。",
        ] {
            hit("te-aru", text);
            gate_hit("〈te-aru〉", text);
        }

        // --- te-aru traps (copula/location である, てありがとう, intransitives, bare ある) ---
        for text in [
            "彼は学生である。",
            "図書館は静かである。",
            "約束は大切である。",
            "実はそうである。",
            "本当なのである。",
            "行くわけである。",
            "雨が降るようである。",
            "来るはずである。",
            "明日行く予定である。",
            "今出発するところである。",
            "ここは図書館である。",
            "ここは東京である。",
            "待ち合わせはここである。",
            "問題はこれである。",
            "犯人は一人である。",
            "田中くんである。",
            "平日であるにもかかわらず。",
            "初心者であるものの。",
            "こんにちはってある。",
            "それってある？",
            "そんなことってある？",
            "来てありがとう。",
            "手伝ってくれてありがとうございます。",
            "本当にありがとうございました。",
            "窓が開いてある。",
            "電気がついてある。",
            "ドアが閉まってある。",
            "お皿が並んである。",
            "ジュースが冷えてある。",
            "机の上に本がある。",
            "食べていない。",
            "食べないである。",
            "食べなくてある。",
            "歩いてあるく。",
            "🌸彼は学生である。",
            "🌸静かである。",
            "🌸図書館である。",
            "🌸来てありがとう。",
            "🌸窓が開いてある。",
            "書いてないでください。",
            "学生であっても。",
            "学生ではありません。",
            "窓が開いてありません。",
            "閉まってない。",
            "電気がついてありません。",
            "出てある。",
            "部屋をでてある。",
            "でてある。",
            "ドアが閉まってある。",
            "🌸書いてないでください。",
            "🌸学生であっても。",
            "🌸学生ではありません。",
            "🌸窓が開いてありません。",
            "🌸閉まってない。",
            "🌸食べていない。",
            "🌸出てある。",
            "🌸でてある。",
            "🌸ドアが閉まってある。",
            // Casual ている negatives (〜てない / 〜てなかった) must not match 〜てある
            "まだ食べてない。",
            "まだ来てない。",
            "行ってない。",
            "寝てない。",
            "雨は降ってない。",
            "食べてなかった。",
            "書いてない。",
            "名前が書いてない。",
            "書いてなかった。",
            "🌸まだ食べてない。",
            "🌸まだ来てない。",
            "🌸行ってない。",
            "🌸寝てない。",
            "🌸雨は降ってない。",
            "🌸食べてなかった。",
            "🌸書いてない。",
            "🌸名前が書いてない。",
            "🌸書いてなかった。",
        ] {
            miss("te-aru", text);
            gate_miss("〈te-aru〉", text);
        }

        // SEED_PASSAGES check: passage 2 hits te-shimau, passage 7 (ゆいちゃん/お茶/ありがとう) misses both!
        let p2 = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.contains("ピクニック"))
            .expect("passage 2 must exist");
        let p2_plain = strip_ruby_text(p2.content_ruby);
        hit("te-shimau", &p2_plain);
        miss("te-aru", &p2_plain);

        let p7 = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.contains("ホストファミリー"))
            .expect("passage 7 must exist");
        let p7_plain = strip_ruby_text(p7.content_ruby);
        miss("te-shimau", &p7_plain);
        miss("te-aru", &p7_plain);

        // jidoushi-tadoushi, contrast-te-iru-te-aru, and contrast-just-did have empty match_patterns
        for slug in [
            "jidoushi-tadoushi",
            "contrast-te-iru-te-aru",
            "contrast-just-did",
        ] {
            assert!(
                crate::seed_data_extra::all_seed_grammar()
                    .into_iter()
                    .find(|g| g.slug == slug)
                    .unwrap()
                    .match_patterns
                    .is_empty(),
                "{slug} must have empty match_patterns"
            );
        }
    }

    #[test]
    fn unit16_part2_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let hit = |slug: &str, text: &str| {
            assert!(
                unit16_slug_hits(&wk, slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = unit16_slug_hits(&wk, slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |gate: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(gate, text, &analysis).is_some(),
                "expected gate `{gate}` to hit `{text}`"
            );
        };
        let gate_miss = |gate: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(gate, text, &analysis);
            assert!(
                got.is_none(),
                "expected gate `{gate}` NOT to hit `{text}`, got {got:?}"
            );
        };

        assert_eq!(TOKORO_DA_PATTERNS, &["〈tokoro-da〉"]);
        assert_eq!(TA_BAKARI_PATTERNS, &["〈ta-bakari〉"]);
        assert_eq!(TE_KURU_IKU_PATTERNS, &["〈te-kuru-iku〉"]);
        assert_eq!(MAMA_PATTERNS, &["〈mama〉"]);
        assert_eq!(NAIDE_WITHOUT_PATTERNS, &["〈naide-without〉"]);
        assert_eq!(FUKUGOU_DOUSHI_PATTERNS, &["〈fukugou-doushi〉"]);

        // 1. tokoro-da hits & traps (+ 🌸 multibyte prefix)
        for text in [
            "これから出かけるところです。",
            "今、ご飯を作っているところです。",
            "今働いているところです。",
            "書いてるところだよ。",
            "勉強しているところだ。",
            "今書いてるところです。",
            "たった今、駅に着いたところです。",
            "ちょうど昼ごはんを食べるところでした。",
            "食べるところだった。",
            "さっき会議が終わったところだ。",
            "出かけるところなので、あとで話しましょう。",
            "出かけるところだけど、ちょっと待って。",
            "今帰るところ。",
            "終わったところかもしれない。",
            "出かけるところらしい。",
            "出かけるところのようだ。",
            "出かけるところみたいだ。",
            "たべるところです。",
            "ついたところです。",
            "のんだところです。",
            "おわったところです。",
            "かいているところです。",
            "きたところです。",
            "分かったところです。",
            "わかったところです。",
            "🌸これから出かけるところです。",
            "🌸今、ご飯を作っているところです。",
            "🌸今働いているところです。",
            "🌸書いてるところだよ。",
            "🌸勉強しているところだ。",
            "🌸たった今、駅に着いたところです。",
            "🌸今書いてるところです。",
            "🌸分かったところです。",
            // P2-B: immediate-cue & non-place-frame たところ hits (bare + 🌸)
            "赤ちゃんが今生まれたところです",
            "🌸赤ちゃんが今生まれたところです",
            "たった今駅に着いたところです",
            "🌸たった今駅に着いたところです",
            "今起きたところです",
            "🌸今起きたところです",
            "仕事が終わったところだから",
            "🌸仕事が終わったところだから",
            "終わったところだ",
            "🌸終わったところだ",
            "休んだところです",
            "🌸休んだところです",
            "名前に驚いたところです",
            "🌸名前に驚いたところです",
            // P3-3: dictionary-form tokoro-da stems from Unit 16 private lists (bare + 🌸)
            "生まれるところです",
            "🌸生まれるところです",
            "別れるところだ",
            "🌸別れるところだ",
            "連れるところです",
            "🌸連れるところです",
            "つけるところです",
            "🌸つけるところです",
            "呼ぶところです",
            "🌸呼ぶところです",
            "頼むところです",
            "🌸頼むところです",
            "死ぬところです",
            "🌸死ぬところです",
            // P2-C: non-place person/pronoun subjects on たところ (bare + 🌸)
            "彼が帰ったところです。",
            "🌸彼が帰ったところです。",
            "父が起きたところです。",
            "🌸父が起きたところです。",
            "先生が来たところです。",
            "🌸先生が来たところです。",
            "みんなが集まったところです。",
            "🌸みんなが集まったところです。",
            "私の宿題が終わったところです。",
            "🌸私の宿題が終わったところです。",
            "友達の家に着いたところです。",
            "🌸友達の家に着いたところです。",
            "赤ちゃんが今生まれたところです。",
            "🌸赤ちゃんが今生まれたところです。",
            "仕事が終わったところだから。",
            "🌸仕事が終わったところだから。",
            // P3-time-noun: past-span time words followed by の modifying a noun (bare + 🌸)
            "去年の写真を見たところです。",
            "🌸去年の写真を見たところです。",
            "先週の本を読み終わったところです。",
            "🌸先週の本を読み終わったところです。",
            "昔の写真を見つけたところだ。",
            "🌸昔の写真を見つけたところだ。",
            "先月のメールを読んだところです。",
            "🌸先月のメールを読んだところです。",
            "おととしの写真を整理したところです。",
            "🌸おととしの写真を整理したところです。",
            "むかしの写真を見つけたところです。",
            "🌸むかしの写真を見つけたところです。",
        ] {
            hit("tokoro-da", text);
            gate_hit("〈tokoro-da〉", text);
        }
        for text in [
            "ここはいいところです。",
            "この町は静かなところです。",
            "いろいろなところに行きました。",
            "好きなところです。",
            "私のところです。",
            "行くところがない。",
            "着いたところに友達が来た。",
            "出かけるところへ電話が鳴った。",
            "本があるところです。",
            "犬がいるところです。",
            "本があったところです。",
            "犬がいたところです。",
            "ここは遠いところです。",
            "駅から近いところです。",
            "綺麗なところです。",
            "桜が綺麗なところですね。",
            "食べるところを見られた。",
            "知らないところです。",
            "今食べてるどころじゃない。",
            "友達が住んでいるところです。",
            "私が住んでいるところだ。",
            "住んでいるところ。",
            "すんでいるところ。",
            "私が知っているところ。",
            "父が勤めているところです。",
            "ここは私が働いているところです。",
            "よく似ているところです。",
            "たくさん持っているところです。",
            "先月結婚しているところです。",
            "みんなが分かっているところです。",
            "遠くから聞こえているところです。",
            "ここから見えているところです。",
            "もうできているところです。",
            "毎日通っているところです。",
            "そこは友達が暮らしているところです。",
            "私が勉強しているところです。",
            "🌸ここはいいところです。",
            "🌸着いたところに友達が来た。",
            "🌸本があるところです。",
            "🌸友達が住んでいるところです。",
            "🌸私が住んでいるところだ。",
            "🌸住んでいるところ。",
            "🌸私が知っているところ。",
            "🌸父が勤めているところです。",
            "🌸ここは私が働いているところです。",
            // P2-B: place frames, biographical hosts, and past-span time words on たところ
            "ここは私が生まれたところです",
            "🌸ここは私が生まれたところです",
            "京都は私が生まれたところだ",
            "🌸京都は私が生まれたところだ",
            "私が生まれたところです",
            "🌸私が生まれたところです",
            "生まれたところ",
            "🌸生まれたところ",
            "私が育ったところです",
            "🌸私が育ったところです",
            "ここが事故が起きたところです",
            "🌸ここが事故が起きたところです",
            "去年行ったところです",
            "🌸去年行ったところです",
            "前に泊まったところです",
            "🌸前に泊まったところです",
            "先月来たところです",
            "🌸先月来たところです",
            "私が住んだところです",
            "🌸私が住んだところです",
            "学校に通ったところです",
            "🌸学校に通ったところです",
            "会社に勤めたところです",
            "🌸会社に勤めたところです",
            "三日前に来たところです",
            "🌸三日前に来たところです",
            "二年前行ったところです",
            "🌸二年前行ったところです",
            "一か月前に来たところです",
            "🌸一か月前に来たところです",
            "二週間前に来たところです",
            "🌸二週間前に来たところです",
            "昔住んだところです",
            "🌸昔住んだところです",
            "むかし住んだところです",
            "🌸むかし住んだところです",
            "おととし来たところです",
            "🌸おととし来たところです",
            "この前来たところです",
            "🌸この前来たところです",
            // P2-C & P3-time-noun MISS regressions (bare + 🌸)
            "ここは私が生まれたところです。",
            "🌸ここは私が生まれたところです。",
            "京都は私が生まれたところだ。",
            "🌸京都は私が生まれたところだ。",
            "私が生まれたところです。",
            "🌸私が生まれたところです。",
            "生まれたところ。",
            "🌸生まれたところ。",
            "私が育ったところです。",
            "🌸私が育ったところです。",
            "ここが事故が起きたところです。",
            "🌸ここが事故が起きたところです。",
            "去年行ったところです。",
            "🌸去年行ったところです。",
            "前に泊まったところです。",
            "🌸前に泊まったところです。",
            "私が泊まったところです。",
            "🌸私が泊まったところです。",
            "先週引っ越したところです",
            "🌸先週引っ越したところです",
            "昔住んでいたところ",
            "🌸昔住んでいたところ",
        ] {
            miss("tokoro-da", text);
            gate_miss("〈tokoro-da〉", text);
        }

        // 2. ta-bakari hits & traps (must never steal Unit 25 bakari)
        for text in [
            "先月日本に来たばかりです。",
            "三日前に新しい仕事を始めたばかりです。",
            "昨日、母が大阪から来たばかりです。",
            "昨日買ったばかりの靴がもう汚れた。",
            "三日前に引っ越してきたばかりなので、まだ近所の道が分かりません。",
            "昨日掃除したばかりなのに、もう部屋が汚れています。",
            "ごはんを食べたばかりだ。",
            "コーヒーを飲んだばかりです。",
            "きたばかりです。",
            "たべたばっかりだ。",
            "のんだばかりです。",
            "はじめたばかりです。",
            "かったばかりです。",
            "おきたばかりです。",
            "生まれたばかりの赤ちゃん。",
            "うまれたばかりの赤ちゃん。",
            "別れたばかりです。",
            "わかれたばかりです。",
            "建てたばかりの家。",
            "分かったばかりです。",
            "わかったばかりです。",
            "🌸先月日本に来たばかりです。",
            "🌸昨日買ったばかりの靴がもう汚れた。",
            "🌸コーヒーを飲んだばかりです。",
            "🌸生まれたばかりの赤ちゃん。",
            "🌸別れたばかりです。",
            "🌸建てたばかりの家。",
            "🌸分かったばかりです。",
        ] {
            hit("ta-bakari", text);
            gate_hit("〈ta-bakari〉", text);
        }
        for text in [
            "甘いものばかり食べる。",
            "ゲームばかりしている。",
            "漫画を読んでばかりいる。",
            "食べてばかりいる。",
            "遊んでばかりいた。",
            "お金ばかりかかる。",
            "歌ばかり歌う。",
            "うたばかり歌う。",
            "パスタばかり食べる。",
            "高かったばかりに買えなかった。",
            "おいしかったばかりに食べすぎた。",
            "こわかったばかり。",
            "わかかったばかり。",
            "ばかりだ。",
            "明日ばかりは忙しい。",
            "あしたばかりは忙しい。",
            "またばかり。",
            "机の下ばかり見る。",
            "🌸甘いものばかり食べる。",
            "🌸漫画を読んでばかりいる。",
            "🌸高かったばかりに買えなかった。",
            // P3-2: leading emoji/decorative prefix must never break i-adj + かった exclusion
            "🌸わかかったばかり",
            "🌸わかかったばかり。",
            "😀わかかったばかり",
            "🌸高かったばかりに",
            "🌸高かったばかり",
            "🌸こわかったばかり",
            "🌸おいしかったばかり",
        ] {
            miss("ta-bakari", text);
            gate_miss("〈ta-bakari〉", text);
        }

        // 3. te-kuru-iku hits & traps
        for text in [
            "明日お菓子を持ってきます。",
            "駅へ行く途中で、忘れ物を届けていきます。",
            "ちょっとスーパーで牛乳を買ってきます。",
            "最近、だんだん寒くなってきました。",
            "これからも日本語をもっと頑張っていきます。",
            "さっきから電車がだんだん混んできました。",
            "持って来る。",
            "持っていく。",
            "持ってこない。",
            "持ってこなかった。",
            "持っていかなかった。",
            "もってきます。",
            "とどけていきます。",
            "かってきます。",
            "こんできました。",
            "さむくなってきました。",
            "がんばっていきます。",
            "買ってく。",
            "持ってった。",
            "続けていきたい。",
            "持っていきたい。",
            "続けていきたかった。",
            "持っていきたくない。",
            "持っていきたくなかった。",
            "続けて行きたい。",
            "持って行きたい。",
            "持ってきたい。",
            "持ってきたかった。",
            "持ってきたくない。",
            "持ってきたくなかった。",
            "持って来たい。",
            "🌸明日お菓子を持ってきます。",
            "🌸最近、だんだん寒くなってきました。",
            "🌸さっきから電車がだんだん混んできました。",
            "🌸続けていきたい。",
            "🌸持っていきたい。",
            "🌸持ってきたい。",
            "🌸持って来たい。",
        ] {
            hit("te-kuru-iku", text);
            gate_hit("〈te-kuru-iku〉", text);
        }
        assert!(
            analyze_japanese_text("続けていきたい。", &wk)
                .tokens
                .iter()
                .any(|t| t.surface == "いきたい" && t.pos == "verb")
        );
        assert!(
            analyze_japanese_text("持っていきたい。", &wk)
                .tokens
                .iter()
                .any(|t| t.surface == "いきたい" && t.pos == "verb")
        );
        for text in [
            "手伝ってくれる。",
            "教えてくれた。",
            "送ってくれます。",
            "これはいくらですか。",
            "みかんをいくつ買いましたか。",
            "いちごが好きです。",
            "ここで写真を撮っていけない。",
            "食べていけません。",
            "学校に行く。",
            "友達が来た。",
            "友達が遊びに来ました。",
            "今日は寒くない。",
            "映画を見ています。",
            "窓が開けてある。",
            "荷物を入れておく。",
            "どうして来ないんですか。",
            "決して来ません。",
            "🌸手伝ってくれる。",
            "🌸食べていけません。",
            "🌸学校に行く。",
        ] {
            miss("te-kuru-iku", text);
            gate_miss("〈te-kuru-iku〉", text);
        }

        // 4. mama hits & traps
        for text in [
            "電気をつけたまま寝てしまいました。",
            "窓を開けたまま出かけました。",
            "顔を洗わないまま出かけました。",
            "靴のまま部屋に入らないでください。",
            "くつのまま部屋に入らないでください。",
            "まだきれいなままです。",
            "荷物はそのまま置いておいてください。",
            "このまま行きましょう。",
            "あのまま変わらない。",
            "若いままです。",
            "冷たいまま食べます。",
            "あたらしいままです。",
            "犬を連れたまま入りました。",
            "生まれたままの姿。",
            "泳がないまま帰った。",
            "脱がないまま上がった。",
            "呼ばないまま始めた。",
            "🌸電気をつけたまま寝てしまいました。",
            "🌸靴のまま部屋に入らないでください。",
            "🌸荷物はそのまま置いておいてください。",
            "🌸犬を連れたまま入りました。",
            "🌸泳がないまま帰った。",
            // P2-A: kanji suru-noun + しないまま (bare + 🌸)
            "結婚しないまま。",
            "🌸結婚しないまま。",
            "運動しないまま。",
            "🌸運動しないまま。",
        ] {
            hit("mama", text);
            gate_hit("〈mama〉", text);
        }
        for text in [
            "ママに聞いた。",
            "わがままを言う。",
            "おままごとをする。",
            "いままでありがとう。",
            "たまたま会った。",
            "さまざまな本がある。",
            "窓を開けるまま出かけた。",
            "靴まま部屋に入った。",
            "窓を開けてまま出かけた。",
            "きれいままです。",
            "きらいままです。",
            "静かままです。",
            "食べるのままです。",
            "急いでまま。",
            "話しないまま。",
            "🌸話しないまま。",
            "🌸ママに聞いた。",
            "🌸いままでありがとう。",
            "🌸窓を開けるまま出かけた。",
            "🌸靴まま部屋に入った。",
        ] {
            miss("mama", text);
            gate_miss("〈mama〉", text);
        }

        // 5. naide-without hits & traps
        for text in [
            "朝ごはんを食べないで寝た。",
            "食べないで、出かけた。",
            "使わないで読みます。",
            "辞書を使わないで読む。",
            "彼は電話をしないで来た。",
            "傘を持たないで家を出た。",
            "今日は一度も休まないで働きました。",
            "田中さんは会社に来ないで家から仕事をしました。",
            "たべないでねた。",
            "つかわないでよむ。",
            "しないでみた。",
            "こないでねた。",
            "もたないででた。",
            "やすまないではたらいた。",
            "急がないで歩いた。",
            "泳がないで見ていた。",
            "脱がないで入った。",
            "防がないで負けた。",
            "繋がないで置いた。",
            "騒がないで聞いた。",
            "注がないで置いた。",
            "呼ばないで始めた。",
            "頼まないで自分でやった。",
            "死なないで生き残った。",
            "遊ばないで勉強した。",
            "飲まないで帰った。",
            "読まないで捨てた。",
            "選ばないで全部買った。",
            "住まないで売った。",
            "進まないで待った。",
            "休まないで続けた。",
            "🌸朝ごはんを食べないで寝た。",
            "🌸食べないで、出かけた。",
            "🌸辞書を使わないで読む。",
            "🌸電話をしないで来た。",
            "🌸急がないで歩いた。",
            "🌸泳がないで見ていた。",
            "🌸脱がないで入った。",
            "🌸呼ばないで始めた。",
            "🌸頼まないで自分でやった。",
            "🌸死なないで生き残った。",
            // P2-A: kanji suru-noun + しないで (bare + 🌸)
            "勉強しないで寝た。",
            "🌸勉強しないで寝た。",
            "心配しないで待つ。",
            "🌸心配しないで待つ。",
            "電話しないで来ました。",
            "🌸電話しないで来ました。",
            "掃除しないで出かけた。",
            "🌸掃除しないで出かけた。",
            "練習しないで試合に出た。",
            "🌸練習しないで試合に出た。",
            "遠慮しないで食べた。",
            "🌸遠慮しないで食べた。",
            "何も準備しないで行った。",
            "🌸何も準備しないで行った。",
            "買い物しないで帰った。",
            "🌸買い物しないで帰った。",
            // P3-1: comma + clause continues
            "誰にも言わないで、一人で行った。",
            "🌸誰にも言わないで、一人で行った。",
            // P3-naide: comma + clause starting with す/しょ (plus direct すぐ)
            "食べないで、すぐ寝た。",
            "🌸食べないで、すぐ寝た。",
            "何も言わないで、すぐ帰った。",
            "🌸何も言わないで、すぐ帰った。",
            "食べないですぐ寝た。",
            "🌸食べないですぐ寝た。",
            "食べないで、しょうゆを買った。",
            "🌸食べないで、しょうゆを買った。",
        ] {
            hit("naide-without", text);
            gate_hit("〈naide-without〉", text);
        }
        for text in [
            "食べないでください。",
            "来ないでほしい。",
            "言わないでくれてありがとう。",
            "来ないでもらえますか。",
            "見ないでいただけますか。",
            "学生じゃないです。",
            "静かじゃないでしょう。",
            "行かないです。",
            "食べないでしょう。",
            "食べないでもいい。",
            "食べなくていい。",
            "高くないです。",
            "少ないです。",
            "すくないです。",
            "あぶないです。",
            "きたないです。",
            "お金がないです。",
            "問題がないでしょう。",
            "食べないでね。",
            "見ないで！",
            "行かないでよ。",
            "言わないで。",
            "食べないで",
            "食べないでいい。",
            "言いないで。",
            "言いないで寝た。",
            "買いないで寝た。",
            "飲みないで寝た。",
            "買いないで。",
            "飲みないで。",
            "話しないで。",
            "急いで帰った。",
            "泣かないで、ね。",
            "泣かないで、よね。",
            "泣かないで、。",
            "食べないです。",
            "🌸食べないです。",
            "🌸食べないでしょう。",
            "🌸食べないでください。",
            "🌸学生じゃないです。",
            "🌸食べなくていい。",
            "🌸食べないでね。",
            "🌸見ないで！",
            "🌸行かないでよ。",
            "🌸言わないで。",
            "🌸食べないで",
            "🌸食べないでいい。",
            "🌸言いないで。",
            "🌸買いないで。",
            "🌸飲みないで。",
            "🌸話しないで。",
            "🌸泣かないで、ね。",
            "🌸泣かないで、よね。",
        ] {
            miss("naide-without", text);
            gate_miss("〈naide-without〉", text);
        }

        // 6. fukugou-doushi hits & traps
        for text in [
            "さっきから雨が降り始めました。",
            "ようやく宿題を書き終わりました。",
            "毎日漢字を覚え続けています。",
            "赤ちゃんが急に泣き出しました。",
            "みんなで問題を話し合いました。",
            "おもしろい話を聞いて、みんな急に笑い出しました。",
            "雨がふりはじめました。",
            "宿題をかきおわりました。",
            "漢字をおぼえつづけています。",
            "赤ちゃんがなきだしました。",
            "みんなではなしあいました。",
            "みんながわらいだしました。",
            "部屋を片付け始めました。",
            "荷物を整理し終わったところです。",
            "長く住み続けていくのが楽しみです。",
            "食べ始めました。",
            "捨て始めました。",
            "立て始めました。",
            "見始めました。",
            "テレビを見始めた。",
            "寝始めた。",
            "見続けます。",
            "見終わりました。",
            "出始める。",
            "着始める。",
            "み始めました。",
            "ね始めた。",
            "で始める。",
            "き始める。",
            "よくにあう。",
            "🌸さっきから雨が降り始めました。",
            "🌸赤ちゃんが急に泣き出しました。",
            "🌸みんなで問題を話し合いました。",
            "🌸見始めました。",
            "🌸テレビを見始めた。",
            "🌸寝始めた。",
            "🌸見続けます。",
            "🌸見終わりました。",
            "🌸出始める。",
            "🌸着始める。",
            "🌸み始めました。",
            "🌸ね始めた。",
            // P3-3: 来始める / きはじめる / 死に始める (bare + 🌸)
            "来始める",
            "🌸来始める",
            "来始めた",
            "🌸来始めた",
            "きはじめる",
            "🌸きはじめる",
            "死に始める",
            "🌸死に始める",
            "しに始める",
            "🌸しに始める",
        ] {
            hit("fukugou-doushi", text);
            gate_hit("〈fukugou-doushi〉", text);
        }
        for text in [
            "仕事が始まる。",
            "授業を始める。",
            "ゴミを出す。",
            "手紙を出した。",
            "勉強を始める。",
            "電車に間に合う。",
            "まにあう。",
            "本を出しっぱなしにする。",
            "いただきます。",
            "友だちと遊ぶ。",
            "食べて始める。",
            "食べる始める。",
            "書いて終わる。",
            "書く終わる。",
            "降った始めました。",
            "書いた終わりました。",
            "覚えて続けています。",
            "窓が開けてあった。",
            "机の上にあった。",
            "将来始める。",
            "わたし始める。",
            "すこし始める。",
            "こえだす。",
            "見出しを見る。",
            "お出汁を取る。",
            "見ます。",
            "出た。",
            "学校で始める。",
            "私に合う。",
            "話しに出す。",
            "🌸仕事が始まる。",
            "🌸間に合う。",
            "🌸いただきます。",
            "🌸食べて始める。",
            "🌸書く終わる。",
            "🌸見出しを見る。",
            "🌸お出汁を取る。",
            "🌸見ます。",
            "🌸出た。",
        ] {
            miss("fukugou-doushi", text);
            gate_miss("〈fukugou-doushi〉", text);
        }

        // Passage check: "新しいアパートへの引っ越し" must tag all 9 Unit 16 / Unit 13 patterns.
        let moving = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.contains("新しいアパートへの引っ越し"))
            .expect("moving apartment passage must exist");
        let moving_plain = strip_ruby_text(moving.content_ruby);
        for slug in [
            "te-aru",
            "te-oku",
            "te-shimau",
            "tokoro-da",
            "ta-bakari",
            "te-kuru-iku",
            "mama",
            "naide-without",
            "fukugou-doushi",
        ] {
            hit(slug, &moving_plain);
        }
    }

    #[test]
    fn unit17_part1_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let slug_hits = |slug: &str, text: &str| unit11_slug_hits(&wk, slug, text);
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        assert_eq!(TAME_NI_PATTERNS, &["〈tame-ni〉"]);
        assert_eq!(YOU_NI_PURPOSE_PATTERNS, &["〈you-ni-purpose〉"]);
        assert_eq!(YOU_NI_SURU_PATTERNS, &["〈you-ni-suru〉"]);

        // --- tame-ni hits (bare + 🌸 + 😀 multibyte prefix) ---
        for text in [
            "来年、日本で働くために、今も頑張っています。",
            "毎日日本語を勉強しているのは、来年日本で働くためです。",
            "健康のために毎日野菜を食べています。",
            "家族のために、一生懸命働いている。",
            "留学のための準備をしています。",
            "これは仕事のためのパソコンです。",
            "これは自分の将来のためだ。",
            "日本で働くため、来日しました。",
            "試験に合格するために、毎日復習しました。",
            "自分の店を開くために、お金を貯めています。",
            "自分の店をひらくために、お金を貯めています。",
            "子どもを育てるために、一生懸命働いている。",
            "花をそだてるために、土を買った。",
            "家を建てるために、お金を貯めている。",
            "家をたてるために、土地を探している。",
            "子どものために貯金しています。",
            "みんなのためです。",
            "子どもたちのために貯金しています。",
            "子どもたちのための本です。",
            "子どもたちのため、引っ越しました。",
            "学生たちのために準備しています。",
            "学生たちのための部屋です。",
            "学生たちのため、安くしました。",
            "友だちのためにプレゼントを買った。",
            "友だちのためのプレゼントです。",
            "友だちのため、急いで行きました。",
            "彼らのために頑張ります。",
            "彼らのための席です。",
            "彼らのため、道案内をしました。",
            "お客さんのために掃除します。",
            "お客さんのための駐車場です。",
            "お客さんのため、丁寧に対応します。",
            "田中さんのために作りました。",
            "田中さんのためのメモです。",
            "田中さんのため、残しておきます。",
            "赤ちゃんのために静かにしています。",
            "赤ちゃんのための部屋です。",
            "赤ちゃんのため、部屋を暖かくしました。",
            "皆さんのために準備しました。",
            "皆さんのための資料です。",
            "皆さんのため、簡単に説明します。",
            "自分たちのために努力しています。",
            "自分たちのための時間です。",
            "自分たちのため、計画を立てました。",
            "ともだちのために本を貸した。",
            "こどもたちのために作った。",
            "あかちゃんのために静かにする。",
            "みなさんのために話す。",
            "かわいいあかちゃんのために買った。",
            "おかあさんのために手伝う。",
            "あなたがたのために用意しました。",
            "先生方のために準備しました。",
            "彼女らのために席を取った。",
            "これらのための資料です。",
            "🌸来年、日本で働くために、今も頑張っています。",
            "🌸健康のために毎日野菜を食べています。",
            "🌸留学のための準備をしています。",
            "🌸これは自分の将来のためです。",
            "🌸子どもたちのために貯金しています。",
            "🌸子どもたちのための本です。",
            "🌸子どもたちのため、引っ越しました。",
            "🌸学生たちのために準備しています。",
            "🌸友だちのためにプレゼントを買った。",
            "🌸彼らのために頑張ります。",
            "🌸お客さんのために掃除します。",
            "🌸田中さんのために作りました。",
            "🌸赤ちゃんのために静かにしています。",
            "🌸皆さんのために準備しました。",
            "🌸自分たちのために努力しています。",
            "🌸自分の店をひらくために、お金を貯めています。",
            "🌸子どもを育てるために、一生懸命働いている。",
            "🌸家を建てるために、お金を貯めている。",
            "😀子どもたちのために貯金しています。",
            "😀学生たちのための部屋です。",
            "😀友だちのため、急いで行きました。",
            "😀彼らのために頑張ります。",
            "😀お客さんのための駐車場です。",
            "😀田中さんのため、残しておきます。",
            "😀赤ちゃんのために静かにしています。",
            "😀皆さんのための資料です。",
            "😀自分たちのため、計画を立てました。",
        ] {
            hit("tame-ni", text);
            gate_hit("〈tame-ni〉", text);
        }

        // --- tame-ni MUST-MISS (bare + 🌸 + 😀) ---
        for text in [
            "後ろの人にも聞こえるために、大きな声で話しました。",
            "試験に合格できるために、毎日勉強しています。",
            "子どもでも読めるために、わかりやすく書きました。",
            "日本語がもっと話せるために、毎日練習しています。",
            "忘れないために、ノートに書いておきます。",
            "スープが冷めないために、ふたをしておきました。",
            "黒板の字が見えるために、前の席に座りました。",
            "前の席に座れるために、早く来ました。",
            "椅子にすわれるために、早く来ました。",
            "友達に会えるために、急ぎました。",
            "先生にあえるために、待ちました。",
            "体調が悪化したため、入院せざるを得なかった。",
            "雨が降ったため、試合は中止になった。",
            "電車が遅れたために、会議に間に合わなかった。",
            // Unit 19: event-cause nouns are cause, not purpose
            "台風のため、計画を変更せざるを得なかった。",
            "事故のために遅れました。",
            "大雨のために電車が止まった。",
            "日本へ行きますために、お金を貯めています。",
            "日本へ行ってために、お金を貯めています。",
            "健康ために、毎日運動しています。",
            "そのために、毎日頑張っています。",
            "このため、電車が遅れました。",
            "からのために頑張る。",
            "ならのために行く。",
            "食べたらのために準備する。",
            "見たらのために買う。",
            "読んだらのために残す。",
            "すらのために働く。",
            "元気なために運動する。",
            "子どもたちために貯金する。",
            "ために。",
            "健康のため息。",
            "お金をためる。",
            "買うのために貯金する。",
            "留学のためのに準備する。",
            "健康のためにで運動する。",
            "🌸聞こえるために、大きな声で話した。",
            "🌸合格できるために勉強する。",
            "🌸忘れないためにメモした。",
            "🌸体調が悪化したため、入院せざるを得なかった。",
            "🌸台風のため、計画を変更せざるを得なかった。",
            "🌸事故のために遅れました。",
            "🌸前の席に座れるために、早く来ました。",
            "🌸友達に会えるために、急ぎました。",
            "🌸行きますために。",
            "🌸行ってために。",
            "🌸健康ために。",
            "🌸そのために頑張る。",
            "🌸からのために。",
            "🌸ならのために。",
            "🌸元気なために。",
            "🌸ために。",
            "😀体調が悪化したため、入院せざるを得なかった。",
            "😀台風のため、計画を変更せざるを得なかった。",
            "😀事故のために遅れました。",
            "😀前の席に座れるために、早く来ました。",
            "😀友達に会えるために、急ぎました。",
            "😀からのために。",
            "😀ならのために。",
            "😀元気なために。",
            "😀健康ために。",
            "😀そのために。",
        ] {
            miss("tame-ni", text);
            gate_miss("〈tame-ni〉", text);
        }

        // --- you-ni-suru hits (bare + 🌸 + 😀) ---
        for text in [
            "健康のために毎日野菜を食べるようにしています。",
            "毎日野菜を食べるようにしている。",
            "次からは遅刻しないようにします。",
            "忘れないようにする。",
            "早く起きるようにした。",
            "早く起きるようにしました。",
            "寝る前にスマホを見ないようにしていた。",
            "毎日復習するようにしていました。",
            "部屋を出るときは、電気を消すようにしてください。",
            "無理をしないようにして、ゆっくり休んだ。",
            "風邪をひかないようにしないで出かけた。",
            "夜遅く食べないようにしない。",
            "毎日運動するようにしません。",
            "もう遅刻しないようにしなかった。",
            "食べ過ぎないようにしませんでした。",
            "明日から早起きするようにしよう。",
            "毎日日本語を話すようにしましょう。",
            "毎日日本語が上手になるようにしています。",
            "毎日野菜を食べるようにすれば健康になる。",
            "毎日復習するようにしなければならない。",
            "忘れ物をしないようにしなくてはいけない。",
            "早く寝るようにしなくちゃ。",
            "毎日運動するようにしなきゃ。",
            "静かに話すようにしなさい。",
            "毎日練習するようにすると上手になる。",
            "約束を守るようにしろ。",
            "時間を守るようにせよ。",
            "子どもに野菜を食べるようにさせる。",
            "毎日育てるようにしています。",
            "毎日建てるようにしています。",
            "🌸健康のために毎日野菜を食べるようにしています。",
            "🌸忘れないようにする。",
            "🌸毎日日本語が上手になるようにしています。",
            "🌸次からは遅刻しないようにします。",
            "🌸部屋を出るときは、電気を消すようにしてください。",
            "🌸毎日野菜を食べるようにすれば健康になる。",
            "🌸毎日復習するようにしなければならない。",
            "🌸静かに話すようにしなさい。",
            "🌸約束を守るようにしろ。",
            "🌸時間を守るようにせよ。",
            "🌸毎日運動するようにしなきゃ。",
            "🌸毎日育てるようにしています。",
            "😀毎日野菜を食べるようにすれば健康になる。",
            "😀毎日復習するようにしなければならない。",
            "😀静かに話すようにしなさい。",
            "😀約束を守るようにしろ。",
            "😀時間を守るようにせよ。",
            "😀毎日運動するようにしなきゃ。",
        ] {
            hit("you-ni-suru", text);
            gate_hit("〈you-ni-suru〉", text);
        }

        // --- you-ni-suru MUST-MISS (bare + 🌸) ---
        for text in [
            "どのようにしますか。",
            "そのようにしました。",
            "先生のようにする。",
            "合格するように勉強する。",
            "食べるように見える。",
            "日本語が話せるようになりました。",
            "ようにする。",
            "毎日野菜を食べるようしています。",
            "毎日野菜を食べるようする。",
            "毎日野菜を食べるようにしろい。",
            "毎日野菜を食べるようにしります。",
            "毎日野菜を食べるようにしっています。",
            "毎日野菜を食べますようにしています。",
            "毎日野菜を食べたようにします。",
            "毎日野菜を食べてようにする。",
            "🌸どのようにしますか。",
            "🌸そのようにしました。",
            "🌸先生のようにする。",
            "🌸合格するように勉強する。",
            "🌸食べるように見える。",
            "🌸話せるようになる。",
            "🌸ようにする。",
            "🌸ようする。",
        ] {
            miss("you-ni-suru", text);
            gate_miss("〈you-ni-suru〉", text);
        }

        // --- you-ni-purpose hits (bare + 🌸 + 😀) ---
        for text in [
            "忘れないように、ノートに書いておきます。",
            "後ろの人にも聞こえるように、大きな声で話しました。",
            "先生の声がよく聞こえるように、前の席に座りました。",
            "N4の試験に合格できるように、毎日勉強しています。",
            "子どもでも読めるように、わかりやすく書きました。",
            "スープが冷めないように、ふたをしておきました。",
            "日本語がもっと話せるように、毎日声に出して読んでいます。",
            "合格するように勉強する。",
            "日本語が上手になるように、毎日勉強しています。",
            "黒板の字が見えるように、前の席に座りました。",
            "いつでも使えるように、机の上に置いてあります。",
            "前の席に座れるように、早く来ました。",
            "椅子にすわれるように、席を空けました。",
            "友達に会えるように、仕事を早く終わらせた。",
            "先生にあえるように、教室で待っています。",
            "間違えないように注意して書いた。",
            "間違えないように気をつけて書いた。",
            "合格できますように。",
            "明日晴れますように！",
            "先生の声がよく聞こえるようにです。",
            "合格できるようにいい本を買いました。",
            "風邪をひかないように、手をよく洗うようにしています。",
            "🌸忘れないように、ノートに書いておきます。",
            "🌸先生の声がよく聞こえるように、前の席に座りました。",
            "🌸後ろの人にも聞こえるように、大きな声で話しました。",
            "🌸合格できるように、毎日勉強しています。",
            "🌸読めるように、わかりやすく書いた。",
            "🌸冷めないように、ふたをした。",
            "🌸合格するように、毎日勉強している。",
            "🌸前の席に座れるように、早く来ました。",
            "🌸友達に会えるように、仕事を早く終わらせた。",
            "🌸間違えないように注意して書いた。",
            "🌸合格できますように。",
            "🌸日本語が上手になるように、毎日勉強しています。",
            "😀間違えないように注意して書いた。",
            "😀前の席に座れるように、早く来ました。",
            "😀友達に会えるように、仕事を早く終わらせた。",
            "😀先生の声がよく聞こえるように、前の席に座りました。",
        ] {
            hit("you-ni-purpose", text);
            gate_hit("〈you-ni-purpose〉", text);
        }

        // --- you-ni-purpose MUST-MISS (bare + 🌸 + 😀) ---
        for text in [
            "毎日野菜を食べるようにしています。",
            "忘れないようにします。",
            "遅刻しないようにする。",
            "毎日日本語が上手になるようにしています。",
            "毎日野菜を食べるようにすれば健康になる。",
            "毎日復習するようにしなければならない。",
            "静かに話すようにしなさい。",
            "約束を守るようにしろ。",
            "時間を守るようにせよ。",
            "毎日運動するようにしなきゃ。",
            "日本語が話せるようになりました。",
            "雨が降っているようです。",
            "明日も降るようだ。",
            "先生のように話す。",
            "山のように仕事がある。",
            "どのようにしますか。",
            "そのように言った。",
            "食べるように見える。",
            "泣いているように聞こえる。",
            "泣いているように静かだ。",
            "遊んでいるように見えた。",
            "先生の言うように、練習しました。",
            "本に書いてあるというように、毎日続けた。",
            "専門家が述べるように、睡眠は大切だ。",
            "思うようにいかない。",
            "思うようにできなかった。",
            "思うように進まない。",
            "思うようにならない。",
            "早く来るように言われた。",
            "遅刻しないように注意された。",
            "忘れ物をしないように頼む。",
            "すぐ連絡するように伝える。",
            "ように。",
            "健康のようです。",
            "健康のように野菜を食べます。",
            "よく見えますように、めがねをかけました。",
            "聞こえてように話した。",
            "食べたように話した。",
            "🌸毎日野菜を食べるようにしています。",
            "🌸日本語が上手になるようにしています。",
            "🌸毎日野菜を食べるようにすれば健康になる。",
            "🌸毎日復習するようにしなければならない。",
            "🌸静かに話すようにしなさい。",
            "🌸約束を守るようにしろ。",
            "🌸時間を守るようにせよ。",
            "🌸毎日運動するようにしなきゃ。",
            "🌸話せるようになりました。",
            "🌸先生のように話す。",
            "🌸どのようにしますか。",
            "🌸食べるように見える。",
            "🌸泣いているように静かだ。",
            "🌸先生の言うように、練習しました。",
            "🌸思うようにいかない。",
            "🌸早く来るように言われた。",
            "🌸遅刻しないように注意された。",
            "🌸ように。",
            "🌸健康のようです。",
            "😀毎日野菜を食べるようにすれば健康になる。",
            "😀毎日復習するようにしなければならない。",
            "😀静かに話すようにしなさい。",
            "😀約束を守るようにしろ。",
            "😀時間を守るようにせよ。",
            "😀毎日運動するようにしなきゃ。",
            "😀泣いているように静かだ。",
            "😀先生の言うように、練習しました。",
            "😀思うようにいかない。",
        ] {
            miss("you-ni-purpose", text);
            gate_miss("〈you-ni-purpose〉", text);
        }
    }

    #[test]
    fn unit17_part2_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let slug_hits = |slug: &str, text: &str| unit11_slug_hits(&wk, slug, text);
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?} (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };

        assert_eq!(MADE_NI_PATTERNS, &["〈made-ni〉"]);
        assert_eq!(YASUI_NIKUI_PATTERNS, &["〈yasui-nikui〉"]);
        assert_eq!(KATA_PATTERNS, &["〈kata〉"]);
        assert_eq!(NONI_PATTERNS, &["〈noni〉"]);
        assert_eq!(NO_YOU_NA_PATTERNS, &["〈no-you-na〉"]);
        assert_eq!(
            KOTO_GA_ARU_SOMETIMES_PATTERNS,
            &["〈koto-ga-aru-sometimes〉"]
        );

        // --- 1. made-ni hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "この本は金曜日までに返してください。",
            "宿題は5時までに出さなければなりません。",
            "宿題は五時までに出してください。",
            "返事は来週の月曜日までに送ります。",
            "週末までに今週の復習をしておきましょう。",
            "明日までに本を返します。",
            "あしたまでに部屋を片付けます。",
            "今日までに連絡します。",
            "来月までに決めます。",
            "月末までに払います。",
            "テストまでに復習します。",
            "締め切りまでに仕事を終わらせてしまいます。",
            "卒業までに旅行したいです。",
            "出発までに荷物を準備します。",
            "それまでに戻ります。",
            "いつまでに返せばいいですか。",
            "パーティーが始まるまでに、料理を作っておきましょう。",
            "電車が出るまでに、お弁当を買います。",
            "夏休みが終わるまでに、この本を全部読みたいです。",
            "母が帰るまでに、晩ご飯を作りました。",
            "田中さんが来るまでに部屋もきれいにしましょう。",
            "駅に着くまでに切符を買っておきます。",
            "夜十時までに家に帰らなければなりません。",
            "寝るまでに終わらせます。",
            "店が閉まるまでに買いに行きます。",
            "暗くなるまでに家に帰りましょう。",
            "五時までに、また連絡します。",
            "金曜日までにまつりの準備をします。",
            "週末までにまちで買い物します。",
            "テストまでに勉強しておきます。",
            "来週までに勉強し終えます。",
            "テストまでに勉強してください。",
            "5時までに勉強します。",
            // Cross-clause / non-span から — must stay tagged (Ardin 4914392546 / 6332524590).
            "明日は試験だから、夜までに勉強を終わらせます。",
            "寒いから、テストまでに家で勉強してください。",
            "先生から宿題をもらいました。金曜日までに勉強しておきます。",
            "これからテストまでに勉強しておきます。",
            // 勉強の計画を出す: 勉強 is a noun object of 出す (one-off deadline), not continuous study.
            "今日から金曜日までに勉強の計画を出してください。",
            "試験だから金曜日までに勉強してください。",
            "友達から借りた本をテストまでに勉強しておきます。",
            "家から近いけど五時までに勉強を終わらせます。",
            // Non-pure stretch between から and までに (reason / te/de / し / なら / のに / …).
            "明日からテストなので今日までに勉強しておきます。",
            "九時から授業があるので八時までに勉強してください。",
            "来週から旅行に行くので週末までに勉強しておきます。",
            "来週から試験だけど週末までに勉強しておきます。",
            "今日から始めて金曜日までに勉強します。",
            // Voiced / kana / negative te-forms (Ardin 4914985394 + teacher pure-time review).
            "今日から計画を立てて金曜日までに勉強します。",
            "今日からがんばって金曜日までに勉強します。",
            "今日から本をよんで金曜日までに勉強します。",
            "今日から本を読んで金曜日までに勉強します。",
            // Optional nit r4915095913: bare んで/いで te-forms (no を).
            "今日から読んで金曜日までに勉強します。",
            "今日から休んで金曜日までに勉強します。",
            "今日からスマホを見ないで金曜日までに勉強します。",
            "今日からスマホをみないで金曜日までに勉強します。",
            "今日から遊んで金曜日までに勉強します。",
            "今日から飲んで金曜日までに勉強します。",
            "今日から泳いで金曜日までに勉強します。",
            "今日から急いで金曜日までに勉強します。",
            "今日から休みで金曜日までに勉強します。",
            "今日から忙しいし金曜日までに勉強します。",
            "今日から旅行へ行くのに金曜日までに勉強します。",
            "今日から旅行なら金曜日までに勉強します。",
            // Locative 家で is not a pure time phrase — keep the tag.
            "今日から家で金曜日までに勉強します。",
            "来週から始めて、テストまでに勉強してください",
            "先生から言われたので、テストまでに勉強しておきます",
            "家から駅まで歩いて、五時までに勉強します",
            "🌸明日は試験だから、夜までに勉強を終わらせます。",
            "🌸これからテストまでに勉強しておきます。",
            "🌸今日から金曜日までに勉強の計画を出してください。",
            "🌸先生から宿題をもらいました。金曜日までに勉強しておきます。",
            "🌸明日からテストなので今日までに勉強しておきます。",
            "🌸来週から試験だけど週末までに勉強しておきます。",
            "🌸今日から始めて金曜日までに勉強します。",
            "🌸今日から計画を立てて金曜日までに勉強します。",
            "🌸今日から本をよんで金曜日までに勉強します。",
            "🌸今日から本を読んで金曜日までに勉強します。",
            "🌸今日から読んで金曜日までに勉強します。",
            "🌸今日から休んで金曜日までに勉強します。",
            "🌸今日から急いで金曜日までに勉強します。",
            "🌸今日からスマホを見ないで金曜日までに勉強します。",
            "🌸今日から遊んで金曜日までに勉強します。",
            "🌸今日から休みで金曜日までに勉強します。",
            "😀九時から授業があるので八時までに勉強してください。",
            "😀来週から旅行に行くので週末までに勉強しておきます。",
            "😀今日からがんばって金曜日までに勉強します。",
            "😀今日から急いで金曜日までに勉強します。",
            "😀今日から読んで金曜日までに勉強します。",
            "😀今日から休んで金曜日までに勉強します。",
            "😀今日から飲んで金曜日までに勉強します。",
            "😀今日から旅行なら金曜日までに勉強します。",
            "🌸来週から始めて、テストまでに勉強してください",
            "明日までにまちの図書館に本を返します。",
            "🌸週末までに今週の復習をしておきましょう。",
            "🌸パーティーが始まるまでに、料理を作っておきましょう。",
            "🌸五時までに、また連絡します。",
            "🌸テストまでに勉強してください。",
            "😀あしたまでに部屋を片付けます。",
            "😀金曜日までにまつりの準備をします。",
            "😀テストまでに勉強しておきます。",
            "😀明日までにまちの図書館に本を返します。",
        ] {
            hit("made-ni", text);
            gate_hit("〈made-ni〉", text);
        }

        for text in [
            "5時まで待ちます。",
            "5時までに待つ。",
            "5時までに待ちます。",
            "5時までに待っている。",
            "5時までに駅で待っています。",
            "5時までにここでずっと待っています。",
            "5時までにいます。",
            "来週までに東京にいます。",
            "5時までに勉強している。",
            "5時までに勉強しています。",
            "5時までに勉強してる。",
            "5時までに勉強してた。",
            "5時までに勉強しつづけます。",
            "5時までに勉強し続けます。",
            "5時までにべんきょうしてる。",
            "5時までにべんきょうしてた。",
            // Pure time-span から…までに + study verb = continuous span (must miss).
            "毎日七時から九時までに勉強します。",
            "七時から九時までに勉強します。",
            // ごろ / 頃 softener after clock times (Ardin 4915233078).
            "七時から九時ごろまでに勉強します。",
            "七時ごろから九時ごろまでに勉強します。",
            "三時頃から五時頃までに勉強します。",
            // Seasonal / relative calendar spans (teacher review of 1138369).
            "今日から夏休みまでに勉強します。",
            "来月から再来月までに勉強します。",
            "月曜日から金曜日までに勉強します。",
            "来週の月曜日から金曜日までに勉強します。",
            "さんがつからごがつまでに勉強します。",
            // あさって / しあさって: calendar nouns (pure time stretch).
            "今日からあさってまでに勉強します。",
            "月曜日からあさってまでに勉強します。",
            "きょうからあさってまでに勉強します。",
            // Kana calendar/clock spans (teacher review of f15cdfb).
            "ごごからゆうがたまでに勉強します。",
            "きょうからゆうがたまでにべんきょうします。",
            "げつようびからきんようびまでに勉強します。",
            "らいしゅうのげつようびからきんようびまでに勉強します。",
            "五時までにまたなければなりません。",
            "五時までにまたなくていいです。",
            "夜十時までに開いています。",
            "駅までに自転車で行きます。",
            "これまでに何度も行ったことがある。",
            "いままでに何度も行った。",
            "始まったまでに。",
            "始まりますまでに。",
            "始まってまでに。",
            "明日までにに。",
            "までに。",
            "🌸5時までに待ちます。",
            "🌸始まったまでに。",
            "🌸五時までにまたなければなりません。",
            "🌸毎日七時から九時までに勉強します。",
            "🌸七時から九時までに勉強します。",
            "🌸七時から九時ごろまでに勉強します。",
            "🌸七時ごろから九時ごろまでに勉強します。",
            "🌸三時頃から五時頃までに勉強します。",
            "🌸今日から夏休みまでに勉強します。",
            "🌸来月から再来月までに勉強します。",
            "🌸月曜日から金曜日までに勉強します。",
            "🌸今日からあさってまでに勉強します。",
            "🌸ごごからゆうがたまでに勉強します。",
            "🌸げつようびからきんようびまでに勉強します。",
            "😀これまでに何度も行ったことがある。",
            "😀いままでに何度も行った。",
            "😀五時までにまたなくていいです。",
            "😀七時から九時までに勉強します。",
            "😀七時から九時ごろまでに勉強します。",
            "😀七時ごろから九時ごろまでに勉強します。",
            "😀三時頃から五時頃までに勉強します。",
            "😀今日から夏休みまでに勉強します。",
            "😀来月から再来月までに勉強します。",
            "😀月曜日からあさってまでに勉強します。",
            "😀きょうからゆうがたまでにべんきょうします。",
            "😀らいしゅうのげつようびからきんようびまでに勉強します。",
            "😀5時までに勉強してる。",
        ] {
            miss("made-ni", text);
            gate_miss("〈made-ni〉", text);
        }

        // --- 2. yasui-nikui hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "この辞書はとても使いやすいです。",
            "その字は小さくて読みにくいです。",
            "先生の説明は分かりやすかった。",
            "先生の説明はわかりやすかった。",
            "この道は夜になると歩きにくい。",
            "このグラスは割れやすいから、気をつけてね。",
            "この靴はあまり歩きやすくないです。",
            "この靴は歩きやすくありません。",
            "誰にでも分かりやすく説明しました。",
            "軽くてとても歩きやすいですよ。それに、汚れにくいです。",
            "ちょっと重くてあまり歩きやすくなかったんです。",
            "ここは駅から近くて、住みやすい町です。",
            "冬は風邪をひきやすいです。",
            "運動不足のせいか、最近疲れやすい。",
            "この漢字は覚えやすいです。",
            "このペンはとても書きやすいです。",
            "日本のニュースは漢字が多くて読みにくいかもしれません。",
            "やさしい本から始めると読みやすいですよ。",
            "食べやすくておいしいです。",
            "話しやすければ教えてください。",
            "壊れやすかったら気をつけます。",
            "割れやすそうです。",
            "読みにくさがあります。",
            "乾きやすい服です。",
            "滑りにくい靴です。",
            "治りやすい病気です。",
            "溶けやすい氷です。",
            "冷めにくいスープです。",
            "傷つきやすい心です。",
            "育ちやすい花です。",
            "増えやすい問題です。",
            "減りにくい体重です。",
            "落ちやすい汚れです。",
            "折れやすい枝です。",
            "見やすくなりました。",
            "聞きやすい声です。",
            "🌸やさしい本から始めると読みやすいですよ。",
            "🌸この靴はあまり歩きやすくないです。",
            "😀冬は風邪をひきやすいです。",
        ] {
            hit("yasui-nikui", text);
            gate_hit("〈yasui-nikui〉", text);
        }

        for text in [
            "この服は安いです。",
            "この店は一番やすいです。",
            "やすくなりました。",
            "とても安かったです。",
            "読むやすいです。",
            "使うやすいです。",
            "歩くにくいです。",
            "読んでやすいです。",
            "読みますやすいです。",
            "割れるやすいです。",
            "歩きやすいません。",
            "やすい。",
            "にくい。",
            "やすかった。",
            "🌸この服は安いです。",
            "🌸読むやすいです。",
            "😀一番やすいです。",
        ] {
            miss("yasui-nikui", text);
            gate_miss("〈yasui-nikui〉", text);
        }

        // --- 3. kata hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "この漢字の書き方を教えてください。",
            "この漢字のかきかたを教えてください。",
            "この本の読み方が分かりません。",
            "この本のよみかたがわかりません。",
            "パソコンの使い方を習いました。",
            "おいしいケーキの作り方を知っていますか。",
            "駅への行き方を聞きました。",
            "友達に納豆の食べ方を教えてもらいました。",
            "田中さんは話し方がとても丁寧です。",
            "やり方を教えてください。",
            "写真の見方を説明します。",
            "電車の乗り方を調べました。",
            "日本語の教え方を勉強しています。",
            "漢字の覚え方を見つけることです。",
            "気持ちの伝え方を考えました。",
            "言葉の調べ方を習いました。",
            "クロールの泳ぎ方を練習します。",
            "この曲の歌い方が好きです。",
            "ピアノの弾き方を教わりました。",
            "子どもたちの遊び方を見ています。",
            "休日の過ごし方が大切だ。",
            "自転車の直し方を知っています。",
            "部屋の片付け方を覚えました。",
            "本の選び方を聞きました。",
            "お皿の並べ方を習いました。",
            "人によって、考え方はさまざまです。",
            "正しい歩き方を練習します。",
            "速い走り方を教えました。",
            "新しい働き方を考えます。",
            "自分の生き方を決めます。",
            "切符の買い方がわかりません。",
            "電車の待ち方を説明します。",
            "はしの持ち方が上手です。",
            "野菜の切り方を習いました。",
            "折り紙の折り方を教えてください。",
            "セーターの洗い方を調べました。",
            "花の育て方を聞きました。",
            "家の建て方を勉強します。",
            "おいしいお茶のいれ方を調べました。",
            "ドアの開け方・開き方がわからない。",
            "窓の閉め方を教えました。",
            "機械の止め方を知っていますか。",
            "勉強の続け方を考えましょう。",
            "会話の始め方と終わり方を練習します。",
            "仕事の見つけ方を調べました。",
            "この町への行き方を地図で調べました。",
            "国によって、挨拶の仕方が違います。",
            "自分の勉強の仕方や漢字の覚え方を見つけることです。",
            "ホテルの予約のし方がわかりません。",
            "料理のし方を教えてくれました。",
            "🌸自分の勉強の仕方や漢字の覚え方を見つけることです。",
            "🌸この漢字のかきかたを教えてください。",
            "😀国によって、挨拶の仕方が違います。",
        ] {
            hit("kata", text);
            gate_hit("〈kata〉", text);
        }

        for text in [
            "あの方は新しい先生の山田さんです。",
            "この方はどなたですか。",
            "その方にお渡しください。",
            "どの方ですか。",
            "先生方を歓迎します。",
            "皆さんの方を見ました。",
            "早く寝た方がいいですよ。",
            "もっと野菜を食べたほうがいいですね。",
            "男の方はこちらへどうぞ。",
            "女性の方が多いです。",
            "こちらの方が安いです。",
            "両方の意見を読みました。",
            "東の方へ歩きました。",
            "今日の夕方までに連絡しますね。",
            "味方になってくれました。",
            "みかたが多いです。",
            "経験の有無を問わず、意欲のある方を歓迎します。",
            "物価は今年も上がる一方だ。",
            "仕方ないですね。",
            "仕方がない。",
            "仕方ありません。",
            "しかたがないよ。",
            "この漢字を書く方。",
            "この漢字を書いて方。",
            "この漢字を書きます方。",
            "この漢字を書き方。",
            "パソコンを使い方。",
            "日本語を勉強し方。",
            "方。",
            "🌸あの方は先生です。",
            "🌸仕方ないですね。",
            "🌸この漢字を書き方。",
            "😀早く寝た方がいいですよ。",
        ] {
            miss("kata", text);
            gate_miss("〈kata〉", text);
        }

        // --- 4. noni hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "雨が降っているのに、彼はピクニックに行った。",
            "日曜日なのに、会社で働かなければなりません。",
            "たくさん勉強したのに、試験に合格できませんでした。",
            "約束したのに、彼は来なかった。",
            "薬を飲んだのに、まだ熱が下がらない。",
            "連絡したのに、返事をしてくれませんでした。",
            "鍵はテーブルの上に置いたはずなのに、ない。",
            "この店は安いはずなのに、高かった。",
            "さっき昼ごはんを食べたばかりなのに、もうお腹がすいた。",
            "忙しいのに、丁寧に説明してくれた。",
            "高いのに、買ってしまった。",
            "おいしいのに、誰も食べない。",
            "悲しいのに、笑っている。",
            "寒いのに、コートを着ない。",
            "暑いのに、エアコンをつけない。",
            "眠いのに、寝られない。",
            "新しいのに、もう壊れた。",
            "面白いのに、人気がない。",
            "忙しかったのに、来てくれた。",
            "高くなかったのに、買わなかった。",
            "静かなのに、眠れない。",
            "学生なのに、全然勉強しない。",
            "雨なのに、外で遊んでいる。",
            "元気なのに、学校を休んだ。",
            "暇なのに、手伝ってくれない。",
            "便利なのに、あまり使われない。",
            "大変なのに、笑顔で働いている。",
            "病気なのに、会社へ行った。",
            "好きなのに、食べられない。",
            "上手なのに、自信がない。",
            "行くつもりなのに、まだ準備していない。",
            "嫌いなわけではないのに、食べない。",
            "静かだったのに、急にうるさくなった。",
            "雨が降っていたのに、出かけた。",
            "🌸たくさん勉強したのに、すぐ忘れてしまったら悲しいですよね。",
            "🌸日曜日なのに、会社で働かなければなりません。",
            "😀忙しいのに、丁寧に説明してくれた。",
            "毎日勉強するのに、なかなか上手に使えない。",
            "日本語が話せるのに、英語を使います。",
            "彼は漢字が読めるのに、ひらがなを使います。",
            "毎日練習するのに、まだ辞書を使っています。",
            "弟は車を運転するのに、いつも電車を使います。",
            // Without-comma concessives: potential before のに, or まだ in main clause.
            "日本語が話せるのに英語を使います。",
            "毎日練習するのにまだ辞書を使っています。",
            "🌸毎日勉強するのに、なかなか上手に使えない。",
            "🌸日本語が話せるのに、英語を使います。",
            "🌸日本語が話せるのに英語を使います。",
            "😀毎日勉強するのに、なかなか上手に使えない。",
            "😀弟は車を運転するのに、いつも電車を使います。",
            "😀毎日練習するのにまだ辞書を使っています。",
        ] {
            hit("noni", text);
            gate_hit("〈noni〉", text);
        }

        for text in [
            "駅まで行くのに10分かかります。",
            "駅まで行くのに十分かかります。",
            "漢字を覚えるのに便利です。",
            "作るのに時間がかかる。",
            "生きるのに必要です。",
            "駅まで行くのにタクシーを使いました。",
            "駅へ行くのにタクシーを使いました。",
            "日本語を勉強するのによく辞書を使います。",
            // Habitual purpose with いつも (no comma) must miss — not concessive.
            "駅まで行くのにいつもタクシーを使います。",
            "料理するのにいつもこの鍋を使います。",
            "会社へ行くのにいつも電車を使います。",
            "高いのに、買ってください。",
            "雨が降っているのに、行きましょう。",
            "遅いのに食べよう。",
            "兄は静かなのに対して、弟はとてもにぎやかだ。",
            "都会は便利なのに対して、田舎は自然が豊かです。",
            "昨日の荷物です。",
            "危ないものに触ってはいけません。",
            "学生のに。",
            "日曜日のに。",
            "静かのに。",
            "日曜日だのに。",
            "静かだのに。",
            "忙しいなのに。",
            "約束しますのに。",
            "のに。",
            "🌸駅まで行くのに10分かかります。",
            "🌸駅まで行くのにタクシーを使いました。",
            "🌸高いのに、買ってください。",
            "🌸静かなのに対して、弟はにぎやかだ。",
            "😀学生のに。",
            "😀日本語を勉強するのによく辞書を使います。",
        ] {
            miss("noni", text);
            gate_miss("〈noni〉", text);
        }

        // --- 5. no-you-na hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "まるで夢のような話ですね。",
            "映画のような場所に行ってみたいです。",
            "ここはまるで絵のような景色ですね。",
            "いつか鳥のように空を飛んでみたいです。",
            "今日は手が氷のように冷たいです。",
            "父は子どものように嬉しそうに笑いました。",
            "友達との会話のような自然な表現をノートに書いてください。",
            "子どものように声に出して練習してみてください。",
            "雪のように白い花です。",
            "アニメのような絵を描きます。",
            "田中さんのように上手に話したいです。",
            "先生のように説明できません。",
            "彼らのように頑張りたいです。",
            "すしやラーメンのような日本の料理が好きです。",
            "京都のような古い町に行ってみたいです。",
            "まるでえのようなけしきですね。",
            "とりのようにとびたいです。",
            "こおりのようにつめたいです。",
            "彼女は歌手のように歌が上手です。",
            "友達のような先生に習いたいです。",
            "🌸友達との会話のような自然な表現です。",
            "🌸子どものように声に出して練習してみてください。",
            "🌸彼女は歌手のように歌が上手です。",
            "😀まるで夢のような話ですね。",
            "😀友達のような先生に習いたいです。",
        ] {
            hit("no-you-na", text);
            gate_hit("〈no-you-na〉", text);
        }

        for text in [
            "雨が降っているようです。",
            "明日も降るようだ。",
            "学生のようです。",
            "忘れないように、メモします。",
            "聞こえるように大きく話します。",
            "野菜を食べるようにしています。",
            "話せるようになりました。",
            "そのように言いました。",
            "このような問題があります。",
            "どのように書けばいいですか。",
            "あのように話してください。",
            "夢ような話ですね。",
            "鳥ように飛びたい。",
            "夢だような話。",
            "夢なような話。",
            "のような。",
            "のように。",
            "鳥のように。",
            "夢のような。",
            "🌸雨が降っているようです。",
            "🌸忘れないようにメモします。",
            "😀そのように言いました。",
            "😀どのように書けばいいですか。",
        ] {
            miss("no-you-na", text);
            gate_miss("〈no-you-na〉", text);
        }

        // --- 6. koto-ga-aru-sometimes hits & traps (bare + 🌸 + 😀) ---
        for text in [
            "忙しいときは、昼ごはんを食べないことがあります。",
            "たまに終電を逃すことがある。",
            "冬でもこの地域は暖かくなることがあります。",
            "寝坊して遅刻することがありますか。",
            "昔はよく迷子になることがあった。",
            "疲れていても眠れないことがある。",
            "ときどき忙しくて夜まで仕事が終わらないこともあります。",
            "時々、日本語で夢を見ることがあります。",
            "学生のときは、夜おそくまで勉強することがありました。",
            "疲れた日は、ソファで寝てしまうことがあります。",
            "冬は雪が降ることがある。",
            "忘れることもある。",
            "行くことはあります。",
            "🌸ときどき忙しくて夜まで仕事が終わらないこともありますが。",
            "🌸たまに終電を逃すことがある。",
            "😀冬でもこの地域は暖かくなることがあります。",
        ] {
            hit("koto-ga-aru-sometimes", text);
            gate_hit("〈koto-ga-aru-sometimes〉", text);
        }

        for text in [
            "私は富士山に登ったことがあります。",
            "納豆を食べたことがありますか。",
            "北海道に行ったことがあります。",
            "日本の映画を見たことがあります。",
            "聞いたことがあります。",
            "聞きたいことがあるんですが、今いいですか。",
            "彼のことがあるので心配です。",
            "遅刻しますことがある。",
            "食べてことがある。",
            "ことがある。",
            "🌸富士山に登ったことがあります。",
            "😀聞きたいことがあるんですが。",
        ] {
            miss("koto-ga-aru-sometimes", text);
            gate_miss("〈koto-ga-aru-sometimes〉", text);
        }

        // --- 7. Passage #13 ("日本語の勉強のコツ") full Unit 17 coverage ---
        let p13 = crate::seed_data::SEED_PASSAGES
            .iter()
            .find(|p| p.title.contains("日本語の勉強のコツ"))
            .expect("Passage #13 must exist");
        let p13_plain = strip_ruby_text(p13.content_ruby);
        for slug in [
            "tame-ni",
            "kata",
            "yasui-nikui",
            "koto-ga-aru-sometimes",
            "you-ni-suru",
            "you-ni-purpose",
            "no-you-na",
            "noni",
            "made-ni",
        ] {
            hit(slug, &p13_plain);
        }

        // --- 8. Corpus preservation across main seed/lesson sentences ---
        for (slug, text) in [
            ("yasui-nikui", "狭いながらも住みやすい部屋だ。"),
            (
                "yasui-nikui",
                "安かったんですが、ちょっと重くてあまり歩きやすくなかったんです。",
            ),
            (
                "made-ni",
                "友達が来るまで待って、来るまでに部屋を片づけます。",
            ),
            (
                "noni",
                "さっき昼ごはんを食べたばかりなのに、もうお腹がすいた。",
            ),
            ("noni", "約束したのに、おかしいですね。"),
            ("noni", "来ると約束したのに、来ませんでした。"),
            ("noni", "電話したのに、出ませんでした。"),
        ] {
            hit(slug, text);
        }
        miss(
            "yasui-nikui",
            "安かったんですが、ちょっと重くてあまり歩きませんでした。",
        );
    }

    #[test]
    fn unit18_part1_passive_causative_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let slug_hits = |slug: &str, text: &str| unit11_slug_hits(&wk, slug, text);
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma, &t.glosses))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma, &t.glosses))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}`"
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_none(),
                "expected `{pat}` NOT to match `{text}`"
            );
        };

        assert_eq!(PASSIVE_PATTERNS, &["〈passive〉"]);
        assert_eq!(CAUSATIVE_PATTERNS, &["〈causative〉"]);

        let passive_hits = [
            "先生に褒められました。",
            "弟にケーキを食べられた。",
            "雨に降られて、試合が中止になった。",
            "財布を盗まれた。",
            "犬に噛まれた。",
            "名前を呼ばれる。",
            "先生に叱られました。",
            "🙂先生に叱られた",
            "🌸先生に褒められました。",
            "😀弟にケーキを食べられた。",
            "先生に褒められなかった。",
            "先生に叱られなかった。",
            "犬に噛まれなかった。",
            "先生に叱られない。",
            "先生に叱られませんでした。",
            "友だちに励まされた。",
            "妹に励まされて、頑張った。",
            "友だちにだまされた。",
            "🌸犬に噛まれなかった。",
            "😀友だちに励まされた。",
            // E1
            "会議で意見を求められた。",
            "🌸会議で意見を求められた。",
            "会議で意見を求められました。",
            "🌸会議で意見を求められました。",
            // E5
            "あめにふられた。",
            "🌸あめにふられた。",
            // Ardin agents
            "警察に捕まえられた。",
            "警察に止められた。",
            "男に殴られた。",
            "男に叱られた。",
            "知らない男に見られた。",
            "会社に認められた。",
            "店員に間違えられた。",
            "作家に褒められた。",
            "🌸警察に捕まえられた。",
            "🌸作家に褒められた。",
            // す-verb passives
            "弟にカメラをこわされた。",
            "先生にプリントをわたされた。",
            "泥棒に部屋を荒らされた。",
            "弟に服を濡らされた。",
            "子どもに部屋を散らかされた。",
            "母に甘やかされて育った。",
            "🌸弟にカメラをこわされた。",
            "🌸母に甘やかされて育った。",
            "夜遅く友だちに来られた。",
            "🌸夜遅く友だちに来られた。",
            // Everyday people agents
            "女の子に話しかけられた。",
            "男の子に話しかけられた。",
            "子どもたちに見られた。",
            "学生に見られた。",
            "生徒に見られた。",
            "上司に褒められた。",
            "夫に褒められた。",
            "妻に見られた。",
            "クラスメートに助けられた。",
            "🌸女の子に話しかけられた。",
            "😀学生に見られた。",
            "🌸上司に褒められた。",
            "🌸先生に褒められなかった。",
            "🌸会社に認められた。",
            "😀警察に捕まえられた。",
            // Recipient past still passive
            "女の子に声をかけられた。",
            "先生に教えられた。",
            "🌸女の子に声をかけられた。",
            // Compound かける agent passives (non-past / neg): not recipient+potential
            "知らない人に話しかけられます。",
            "よく外国人に話しかけられる。",
            "知らない人に話しかけられなかった。",
            "犬に追いかけられる夢を見た。",
            "警察に追いかけられる。",
            "よく知らない人に声をかけられます。",
            "女の子に声をかけられなかった。",
            "🌸知らない人に話しかけられます。",
            "😀よく外国人に話しかけられる。",
            "🌸知らない人に話しかけられなかった。",
            "😀犬に追いかけられる夢を見た。",
            "🌸警察に追いかけられる。",
            "😀よく知らない人に声をかけられます。",
            "🌸女の子に声をかけられなかった。",
            // Inanimate-subject ichidan
            "この寺は千年前に建てられた。",
            "このビルは去年建てられた。",
            "学校が建てられました。",
            "ごみが捨てられていた。",
            "木がたくさん植えられました。",
            "🌸この寺は千年前に建てられた。",
            "😀ごみが捨てられていた。",
            "🌸木がたくさん植えられました。",
        ];
        for text in passive_hits {
            hit("passive", text);
            gate_hit("〈passive〉", text);
        }

        let passive_misses = [
            "友達が本をくれました。",
            "母がお弁当を作ってくれました。",
            "名前を忘れた。",
            "かばんに本を入れます。",
            "授業に遅れた。",
            "日本に生まれた。",
            "彼はもう駅に着いているかもしれない。",
            "時代の変化につれて、言葉の使い方も変わる。",
            "富士山に登れる。",
            "寿司を作れます。",
            "先生に本をくれました。",
            "弟に名前を忘れた。",
            "彼は駅に着いているかもしれない。",
            "六時に起きられますか。",
            "毎朝五時に起きられるようになりました。",
            "日本語で電話に出られるようになりたいです。",
            "ここに来られてよかった。",
            "納豆を食べられますか。",
            "漢字をたくさん覚えられる。",
            "一人で着物を着られます。",
            "刺身が食べられる。",
            "晴れる。",
            "忘れる。",
            "生まれる。",
            "疲れる。",
            "入れる。",
            "離れる。",
            "知られる。",
            "飲まされる。",
            "食べさせられる。",
            "🌸友達が本をくれました。",
            "😀名前を忘れた。",
            "🌸六時に起きられますか。",
            "😀納豆を食べられますか。",
            "🌸漢字をたくさん覚えられる。",
            "😀一人で着物を着られます。",
            // Ardin potentials / lexical
            "医者になれる。",
            "ホテルに泊まれますか。",
            "みんなで公園に集まれますか。",
            "舞台に上がれる。",
            "仕事をがんばれる。",
            "十時に仕事を終われる。",
            "日本の生活になれた。",
            "三つのグループに分かれて話します。",
            "駅をはなれた。",
            "町に熊があらわれた。",
            "川にながれた。",
            "🌸医者になれる。",
            "🌸ホテルに泊まれますか。",
            "🌸みんなで公園に集まれますか。",
            "🌸日本の生活になれた。",
            "🌸駅をはなれた。",
            "🌸川にながれた。",
            // short causative-passive stays miss
            "飲まされた。",
            "待たされた。",
            "歌わされた。",
            "🌸飲まされた。",
            // を+negative past is potential, not E1 passive
            "忙しくて昼ご飯を食べられなかった。",
            "漢字を覚えられなかった。",
            "ドアを開けられなかった。",
            "試験を受けられなかった。",
            "あの人を忘れられなかった。",
            "彼の名前を覚えられなくて、困った。",
            "🌸漢字を覚えられなかった。",
            "😀ドアを開けられなかった。",
            "🌸忙しくて昼ご飯を食べられなかった。",
            // 会社に + motion verb = destination, not agent
            "明日会社に来られますか。",
            "土曜日は会社に来られません。",
            "病気で会社に来られなかった。",
            "🌸明日会社に来られますか。",
            "😀土曜日は会社に来られません。",
            "🌸病気で会社に来られなかった。",
            // Kana potentials (tokenizer-split stems)
            "席にすわれますか。",
            "ホテルにとまれますか。",
            "公園にあつまれますか。",
            "橋をわたれますか。",
            "仕事をやれますか。",
            "🌸席にすわれますか。",
            "🌸ホテルにとまれますか。",
            "😀橋をわたれますか。",
            "🌸仕事をやれますか。",
            // Recipient に + を + potential (negative / non-past)
            "友だちに電話をかけられなかった。",
            "友だちに電話をかけられません。",
            "友だちに本当のことを伝えられない。",
            "母に何もあげられなかった。",
            "友だちに写真を見せられますか。",
            "子供に漢字を教えられますか。",
            "妻に電話をかけられますか。",
            "学生に日本語を教えられるようになりたい。",
            "🌸友だちに電話をかけられなかった。",
            "😀妻に電話をかけられますか。",
            "😀友だちに本当のことを伝えられない。",
            "🌸子供に漢字を教えられますか。",
            // Inanimate potentials stay untagged
            "家が建てられない。",
            "この庭に家は建てられません。",
            "家を建てられる。",
            "捨てられない。",
            "🌸家が建てられない。",
            "😀家を建てられる。",
        ];
        for text in passive_misses {
            miss("passive", text);
            gate_miss("〈passive〉", text);
        }

        let causative_hits = [
            "子どもに野菜を食べさせた。",
            "学生に作文を書かせます。",
            "子どもを公園で遊ばせた。",
            "妹を泣かせた。",
            "🙂部下に報告させる",
            "🌸子どもに野菜を食べさせた。",
            "😀学生に作文を書かせます。",
            "母は子どもに野菜を食べさせた。子どもは「ケーキを食べさせてください」と言った。",
            "母は子どもに野菜を食べさせた。子どもは「食べさせていただく」と言った。",
        ];
        for text in causative_hits {
            hit("causative", text);
            gate_hit("〈causative〉", text);
        }

        let causative_misses = [
            "知らせる。",
            "合わせる。",
            "済ませる。",
            "任せる。",
            "見せる。",
            "着せる。",
            "乗せる。",
            "みんなにしらせた。",
            "仕事をまかせた。",
            "仕事をすませた。",
            "時計をあわせた。",
            "英語がはなせる。",
            "宝物をさがせる。",
            "食べさせてください。",
            "子どもを行かせてください。",
            "写真を撮らせてください。",
            "食べさせられた。",
            "🌸みんなにしらせた。",
            "😀英語がはなせる。",
            "🌸子どもを行かせてください。",
            // E2
            "🌸知らせる。",
            "🌸しらせる。",
            "🌸任せる。",
            "🌸済ませる。",
            "🌸合わせる。",
            "🌸見せる。",
            // Ardin lexical せる regressions
            "もう知らせました。",
            "すぐ知らせる。",
            "駅に着いたら知らせます。",
            "もう済ませた。",
            "早く済ませた。",
            "電話で問い合わせた。",
            "駅で待ち合わせた。",
            "二つの色を組み合わせる。",
            "彼はやせた。",
            "三キロやせました。",
            "🌸もう知らせました。",
            "🌸すぐ知らせる。",
            "🌸もう済ませた。",
            "🌸電話で問い合わせた。",
            "🌸彼はやせた。",
            "🌸三キロやせました。",
            // E4 いただく/もらう
            "させていただく",
            "させていただきます",
            "先生に説明させていただきました",
            "食べさせていただく",
            "🌸させていただく",
            "🌸させていただきます",
            "🌸先生に説明させていただきました",
            "🌸食べさせていただく",
            // もら/いただ prefixes (all conjugations)
            "写真を撮らせてもらえますか。",
            "明日休ませてもらえませんか。",
            "写真を撮らせてもらった。",
            "早く帰らせてもらって、ありがとう。",
            "発表させていただいた。",
            "🌸写真を撮らせてもらえますか。",
            "😀明日休ませてもらえませんか。",
            "🌸写真を撮らせてもらった。",
            "🌸発表させていただいた。",
            // す-verb potentials + kana lexical after adverb
            "この机を動かせますか。",
            "車を動かせない。",
            "お金をだせますか。",
            "荷物をわたせますか。",
            "もうしらせました。",
            "すぐしらせます。",
            "もうすませた。",
            "🌸この机を動かせますか。",
            "😀お金をだせますか。",
            "🌸もうしらせました。",
            "🌸すぐしらせます。",
            "😀もうすませた。",
        ];
        for text in causative_misses {
            miss("causative", text);
            gate_miss("〈causative〉", text);
        }

        // させてあげる / させてくれた stay tagged causative
        for text in [
            "子供に遊ばせてあげた。",
            "友達に休ませてくれた。",
            "🌸子供に遊ばせてあげた。",
            "😀友達に休ませてくれた。",
        ] {
            hit("causative", text);
            gate_hit("〈causative〉", text);
        }
    }

    #[test]
    fn unit18_part2_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let slug_hits = |slug: &str, text: &str| unit11_slug_hits(&wk, slug, text);
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma, &t.glosses))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?}"
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}`"
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_none(),
                "expected `{pat}` NOT to match `{text}`"
            );
        };

        assert_eq!(CAUSATIVE_PASSIVE_PATTERNS, &["〈causative-passive〉"]);
        assert_eq!(SASETE_KUDASAI_PATTERNS, &["〈sasete-kudasai〉"]);
        assert_eq!(MEIREIKEI_PATTERNS, &["〈meireikei〉"]);
        assert_eq!(NASAI_PATTERNS, &["〈nasai〉"]);

        let cp_hits = [
            "飲まされた。",
            "待たされた。",
            "食べさせられた。",
            "書かされる。",
            "🙂部長に歌わされた",
            "母に野菜を食べさせられた。",
            "🌸飲まされた。",
            "😀待たされた。",
            "🌸食べさせられた。",
            "書かせられた。",
            "話させられた。",
            // r4916574448 — long CP with に must not also tag passive
            "先生に作文を書かせられた。",
            "学生は先生に書かせられた。",
            "先輩に荷物を持たせられた。",
            "母に買い物に行かせられた。",
            "🌸先生に作文を書かせられた。",
            "😀先輩に荷物を持たせられた。",
        ];
        for text in cp_hits {
            hit("causative-passive", text);
            gate_hit("〈causative-passive〉", text);
            miss("passive", text);
            miss("causative", text);
        }

        // r4916574461 — a す-verb passive elsewhere must not hide a real CP
        for text in [
            "駅で待たされて、先生に宿題を出された。",
            "昨日は会社で話されたことを書かされた。",
            "三時間待たされたと話された。",
            "🌸駅で待たされて、先生に宿題を出された。",
            "😀昨日は会社で話されたことを書かされた。",
        ] {
            hit("causative-passive", text);
            gate_hit("〈causative-passive〉", text);
        }

        let cp_misses = [
            "任される。",
            "話される。",
            "出される。",
            "渡された。",
            "済まされない。",
            "励まされた。",
            "だまされた。",
            "褒められた。",
            "食べさせた。",
            "される。",
            "🌸任される。",
            "😀話される。",
            "🌸渡された。",
            "🌸済まされない。",
            // lexical せる potential must not be CP
            "予定を合わせられない。",
            "時間を合わせられますか。",
            "😀予定を合わせられない。",
            // r4917147033
            "なかなかやせられない。",
            "やせられません。",
            "準備がされています。",
            "発表がされました。",
            "電話はされましたか。",
            "冷やされた。",
            "🌸なかなかやせられない。",
            "😀準備がされています。",
        ];
        for text in cp_misses {
            miss("causative-passive", text);
            gate_miss("〈causative-passive〉", text);
        }
        for text in [
            "急がされた。",
            "泳がせられた。",
            "お酒を注がされた。",
            "酒をそそがされた。",
            "🌸急がされた。",
            "😀お酒を注がされた。",
        ] {
            hit("causative-passive", text);
            gate_hit("〈causative-passive〉", text);
        }

        let sk_hits = [
            "行かせてください。",
            "少し休ませてください。",
            "説明させてください。",
            "私に歌わせてください。",
            "撮らせてもらえますか。",
            "説明させていただけますか。",
            "🌸行かせてください。",
            "😀少し休ませてください。",
            "終わらせてください。",
            "使わせてください。",
            "聞かせてください。",
            // r4917147047 kana 休ませて
            "やすませてください。",
            "🌸やすませてください。",
            "😀やすませてください。",
        ];
        for text in sk_hits {
            hit("sasete-kudasai", text);
            gate_hit("〈sasete-kudasai〉", text);
            miss("causative", text);
        }

        let sk_misses = [
            "行ってください。",
            "食べさせて。",
            "休ませます。",
            "窓を開けてください。",
            "🌸行ってください。",
            "😀食べさせて。",
            // r4916574434 lexical せる te + ください
            "結果を知らせてください。",
            "あとで知らせてください。",
            "電話番号を知らせてもらえますか。",
            "時間を合わせてください。",
            "仕事を早く済ませてください。",
            "しらせてください。",
            "🌸結果を知らせてください。",
            "😀時間を合わせてください。",
        ];
        for text in sk_misses {
            miss("sasete-kudasai", text);
            gate_miss("〈sasete-kudasai〉", text);
        }

        let mei_hits = [
            "行け！",
            "書け。",
            "待て。",
            "食べろ。",
            "見ろ。",
            "しろ。",
            "こい。",
            "来い。",
            "「止まれ」",
            "頑張れ！",
            "行くな。",
            "触るな。",
            "食べるな。",
            "🌸行け！",
            "😀「止まれ」",
            "🌸食べるな。",
            // r4916574404 everyday commands
            "早くしろ！",
            "勉強しろ！",
            "父に勉強しろと言われた。",
            "やめろ！",
            "逃げろ！",
            "寝ろ！",
            "窓を開けろ！",
            "気をつけろ！",
            "帰れ。",
            "急げ！",
            "言え！",
            "黙れ！",
            "ここに入るな！",
            "言うな！",
            "忘れるな！",
            "写真を撮るな。",
            "ここに車を止めるな。",
            "心配するな。",
            "くれ。",
            "待ってくれ。",
            "🌸早くしろ！",
            "😀やめろ！",
            "🌸ここに入るな！",
            "行けよ。",
            "見ろよ。",
            "待て、シューズを履け。",
            "言うな！",
            "そんなことを言うなって言われた。",
            "なんとかしろ！",
            "ゆっくりしろ！",
            "ここにいろ！",
            "じっとしていろ！",
            // r4917147053
            "金を出せ！",
            "返せ！",
            "使え！",
            "取れ！",
            "持て！",
            "出てこい！",
            "ついてこい！",
            "連れてこい！",
            "🌸金を出せ！",
            "😀出てこい！",
            "落ち着け！",
            "戻れ！",
            "勝て！",
            "🌸落ち着け！",
            "😀戻れ！",
            "🌸勝て！",
            // Follow-up: keep adverbial にしろ commands (not concessive pairs)
            "部屋をきれいにしろ！",
            "静かにしろ。",
            "静かにしろ、と言った。",
            "きれいにしろ！",
            "🌸部屋をきれいにしろ！",
            "😀静かにしろ。",
            "🌸静かにしろ、と言った。",
            "😀きれいにしろ！",
            // PR #43 leftovers: real commands after / beside concessive pairs
            "雨にしろ雪にしろ、静かにしろ。",
            "静かにしろ、これをきれいにしろ！",
            "窓を静かにしろ、部屋もきれいにしろ。",
            "🌸雨にしろ雪にしろ、静かにしろ。",
            "😀静かにしろ、これをきれいにしろ！",
            "🌸窓を静かにしろ、部屋もきれいにしろ。",
            // Review 4922013753: command pairs after 「 / もう / emoji
            "「静かにしろ、早くきれいにしろ！」と先生が言った。",
            "もう静かにしろ、早くきれいにしろ！",
            "🌸静かにしろ、早くきれいにしろ！",
            "😀静かにしろ、早くきれいにしろ！",
            "🌸もう静かにしろ、早くきれいにしろ！",
            "😀「静かにしろ、早くきれいにしろ！」と先生が言った。",
            // Lone / pair-final にしろ commands (second ends with 。；lone before 、clause)
            "いい加減にしろ、勝手にしろ。",
            "机をまっすぐにしろ、椅子もまっすぐにしろ。",
            "勝手にしろ、もう知らない。",
            "🌸いい加減にしろ、勝手にしろ。",
            "😀机をまっすぐにしろ、椅子もまっすぐにしろ。",
            "🌸勝手にしろ、もう知らない。",
            "😀いい加減にしろ、勝手にしろ。",
            "🌸机をまっすぐにしろ、椅子もまっすぐにしろ。",
            "😀勝手にしろ、もう知らない。",
            // Review 4922883233: command pair + よ/と/って/…
            "静かにしろ、早くきれいにしろよ！",
            "静かにしろ、きれいにしろと言われた。",
            "静かにしろ、早くきれいにしろって言われた。",
            "部屋をきれいにしろ、静かにしろと母に言われた。",
            "静かにしろ、きれいにしろ…",
            "いい加減にしろ、勝手にしろよ。",
            "🌸静かにしろ、早くきれいにしろよ！",
            "😀静かにしろ、きれいにしろと言われた。",
            "🌸静かにしろ、早くきれいにしろって言われた。",
            "😀部屋をきれいにしろ、静かにしろと母に言われた。",
            "🌸静かにしろ、きれいにしろ…",
            "😀いい加減にしろ、勝手にしろよ。",
            // r4917770715 quotative dict+な (verb host only)
            "行くなって言われた。",
            "行くなと言われた。",
            "食べるなと言った。",
            "泣くなって言った。",
            "🌸行くなって言われた。",
            "😀食べるなと言った。",
            // Follow-up: verb dict く + な before 、 (not adjective くなって)
            "動くなって、警察が言った。",
            "🌸動くなって、警察が言った。",
            "😀動くなって、警察が言った。",
            // review 4918699520: full emoji parity on quotative verb hits
            "😀行くなって言われた。",
            "🌸泣くなって言った。",
            "😀泣くなって言った。",
            // review 4919011873: more く-verb quotative hits (kanji hosts)
            "近づくなって言われた。",
            "開くなって言われた。",
            "弾くなって言われた。",
            "引くなって言う。",
            "履くなって言う。",
            "吹くなって言う。",
            "描くなって言う。",
            "抜くなって言う。",
            "驚くなって言った。",
            "🌸近づくなって言われた。",
            "😀開くなって言われた。",
            "🌸弾くなって言われた。",
            "😀引くなって言う。",
            "🌸履くなって言う。",
            "😀吹くなって言う。",
            "🌸描くなって言う。",
            "😀抜くなって言う。",
            "🌸驚くなって言った。",
            "😀近づくなって言われた。",
            "🌸開くなって言われた。",
            "😀弾くなって言われた。",
            "🌸引くなって言う。",
            "😀履くなって言う。",
            "🌸吹くなって言う。",
            "😀描くなって言う。",
            "🌸抜くなって言う。",
            "😀驚くなって言った。",
            // r4917770732 quoted しろと… / しろって
            "勉強しろと先生に言われた。",
            "勉強しろと母に怒られた。",
            "宿題をしろと父に言われた。",
            "勉強しろと何度も言われた。",
            "早くしろと怒られた。",
            "静かにしろと叱られた。",
            "勉強しろといわれた。",
            "勉強しろって言われた。",
            "🌸勉強しろと母に怒られた。",
            "😀勉強しろって言われた。",
        ];
        for text in mei_hits {
            hit("meireikei", text);
            gate_hit("〈meireikei〉", text);
        }

        let mei_misses = [
            "晴れ。",
            "それ。",
            "これ。",
            "食べれ。",
            "来ろ。",
            "しれ。",
            "行けな。",
            "静かな部屋。",
            "行くなら。",
            "行かなく。",
            "行かないで。",
            "行きなさい。",
            "食べるなあ。",
            "食べな。",
            "🌸晴れ。",
            "😀それ。",
            "🌸食べな。",
            // r4916574388 volitional / chaining / なくなって
            "電話をかけよう。",
            "友だちに電話をかけようと思う。",
            "眼鏡をかけよう。",
            "旅行の計画を立てよう。",
            "計画を立てようと思います。",
            "電話をかけ、話した。",
            "計画を立て、実行した。",
            "財布がなくなって困った。",
            "お金がなくなって、帰れなかった。",
            "寒くなってきました。",
            "🌸電話をかけよう。",
            "😀計画を立てよう。",
            "🌸財布がなくなって困った。",
            "ところ。",
            "後ろ。",
            "そろそろ。",
            "いろいろ。",
            "だろう。",
            "いいな。",
            "行きたいな。",
            // r4917146981 / r4917146995 / r4917147009
            "どうなっていますか。",
            "これからどうなっていくのだろう。",
            "そうなって困った。",
            "こうなってしまった。",
            "明日は雨だろうな。",
            "彼は来るだろうなと思った。",
            "いえ、違います。",
            "いえ、けっこうです。",
            "「いえ、大丈夫です。」",
            "いえと学校。",
            "むしろ、こちらのほうがいいです。",
            "うしろと前を見てください。",
            "車のうしろ、危ないよ。",
            "このいろ、かわいいね。",
            "きいろと赤。",
            "🌸どうなっていますか。",
            "😀いえ、違います。",
            "🌸むしろ、こちらのほうがいいです。",
            "色はしろ。",
            "しろとくろ。",
            "このコーヒーはこい。",
            "私は思うな。",
            "ありがとうな。",
            "🌸色はしろ。",
            "😀このコーヒーはこい。",
            "🌸私は思うな。",
            // r4917529615 そうな / ような / もうなって
            "雨が降りそうなとき、傘を持っていきます。",
            "おいしそうなところ。",
            "どのようなところに住んでいますか。",
            "このようなとき、どうしますか。",
            "もうなっています。",
            "🌸雨が降りそうなとき、傘を持っていきます。",
            "😀どのようなところに住んでいますか。",
            "🌸もうなっています。",
            // r4917529637 potential / connective before 、
            "このカードが使え、便利です。",
            "ボタンが取れ、困った。",
            "日本語が話せ、英語も読めます。",
            "漢字が読め、書けます。",
            "🌸このカードが使え、便利です。",
            "😀日本語が話せ、英語も読めます。",
            // review body: idiom どちらにしろ
            "どちらにしろ、行く。",
            "どっちにしろ、決めた。",
            "いずれにしろ、行く。",
            "何にしろ、決めた。",
            "なんにしろ、決めた。",
            "🌸どちらにしろ、行く。",
            "😀どっちにしろ、決めた。",
            "🌸なんにしろ、決めた。",
            "😀なんにしろ、決めた。",
            // Follow-up / PR #41: concessive 〜にしろ/にせよ pairs (either half; with/without 、)
            "男にしろ女にしろ、同じだ。",
            "男にしろ、女にしろ、同じだ。",
            "田中にしろ鈴木にしろ、来ない。",
            "男にせよ女にせよ、同じだ。",
            "男にせよ、女にせよ、同じだ。",
            "🌸男にしろ女にしろ、同じだ。",
            "😀男にしろ、女にしろ、同じだ。",
            "🌸田中にしろ鈴木にしろ、来ない。",
            "😀男にせよ女にせよ、同じだ。",
            "🌸男にせよ、女にせよ、同じだ。",
            "😀田中にしろ鈴木にしろ、来ない。",
            // Review 4922013753: verb/い-adj concessives with を/が must not tag meireikei
            "車を買うにしろ、借りるにしろ、お金がいる。",
            "雨が降るにしろ、降らないにしろ、行きます。",
            "仕事を続けるにせよ、やめるにせよ、決めた。",
            "🌸車を買うにしろ、借りるにしろ、お金がいる。",
            "😀雨が降るにしろ、降らないにしろ、行きます。",
            "🌸仕事を続けるにせよ、やめるにせよ、決めた。",
            "行くにしろ、行かないにしろ、連絡する。",
            "🌸行くにしろ、行かないにしろ、連絡する。",
            // な-adj concessive pair (second runs into 、main clause) — not command
            "好きにしろ嫌いにしろ、食べなさい。",
            "🌸好きにしろ嫌いにしろ、食べなさい。",
            "😀好きにしろ嫌いにしろ、食べなさい。",
            // Verb concessives without 、 between halves
            "雨が降るにしろ降らないにしろ、行きます。",
            "彼が来るにしろ来ないにしろ、会う。",
            "🌸雨が降るにしろ降らないにしろ、行きます。",
            "😀彼が来るにしろ来ないにしろ、会う。",
            "🌸彼が来るにしろ来ないにしろ、会う。",
            "😀雨が降るにしろ降らないにしろ、行きます。",
            // Review 4922883241: sentence-final concessive fragments (verb/noun hosts)
            "車を買うにしろ、借りるにしろ",
            "家を建てるにしろ、買うにしろ",
            "雨が降るにしろ、降らないにしろ",
            "男にしろ、女にしろ",
            "大人にしろ子供にしろ。",
            "🌸車を買うにしろ、借りるにしろ",
            "😀家を建てるにしろ、買うにしろ",
            "🌸雨が降るにしろ、降らないにしろ",
            "😀男にしろ、女にしろ",
            "🌸大人にしろ子供にしろ。",
            "😀大人にしろ子供にしろ。",
            // r4917770715 寒くなって / になって (not verb dict+な)
            "寒くなって、風邪をひいた。",
            "足が痛くなって、病院に行きました。",
            "忙しくなって、会えない。",
            "寒くなって言葉も出ない。",
            "目が悪くなって、小さい字が読めなくなりました。",
            "空が暗くなって、急に雨が降り出しました。",
            "きれいになって、嬉しい。",
            "🌸寒くなって、風邪をひいた。",
            "😀きれいになって、嬉しい。",
            // Follow-up / review 4918699520: adjective くなって must not tag
            "遅くなって言った。",
            "🌸遅くなって言った。",
            "😀遅くなって言った。",
            "寒くなって言った。",
            "悪くなって言われた。",
            "😀寒くなって言った。",
            "大きくなって、医者になりたい。",
            "🌸大きくなって、医者になりたい。",
            "😀大きくなって、医者になりたい。",
            "大きくなってきた。",
            "🌸大きくなってきた。",
            "😀大きくなってきた。",
            "早く大きくなってね。",
            "🌸早く大きくなってね。",
            "😀早く大きくなってね。",
            "食べたくなって、買った。",
            "🌸食べたくなって、買った。",
            "😀食べたくなって、買った。",
            "眠くなって、寝た。",
            "🌸眠くなって、寝た。",
            "😀眠くなって、寝た。",
            "祖父が亡くなって、一年です。",
            "🌸祖父が亡くなって、一年です。",
            "😀祖父が亡くなって、一年です。",
            "おそくなってすみません。",
            "🌸おそくなってすみません。",
            "😀おそくなってすみません。",
            "さむくなって、かぜをひいた。",
            "🌸さむくなって、かぜをひいた。",
            "😀さむくなって、かぜをひいた。",
            "最近、だんだんさむくなってきました。",
            "🌸最近、だんだんさむくなってきました。",
            "😀最近、だんだんさむくなってきました。",
            // potential before 、 after に
            "試合に勝て、嬉しかった。",
            "🌸試合に勝て、嬉しかった。",
        ];
        for text in mei_misses {
            miss("meireikei", text);
            gate_miss("〈meireikei〉", text);
        }

        let nasai_hits = [
            "食べなさい。",
            "早く寝なさい。",
            "勉強しなさい。",
            "答えなさい。",
            "🌸食べなさい。",
            "😀勉強しなさい。",
            // r4916574420 lesson / everyday なさい
            "歯を磨きなさい。",
            "走りなさい。",
            "起きなさい。",
            "手を洗いなさい。",
            "言いなさい。",
            "部屋を片付けなさい。",
            "薬を飲みなさい。",
            "黒板を見なさい。",
            "正しい答えを選びなさい。",
            "宿題を出しなさい。",
            "練習しなさい。",
            "食べなさいね。",
            "🌸歯を磨きなさい。",
            "😀走りなさい。",
            // r4917147020 quoted なさい
            "早く寝なさいと言われた。",
            "母に勉強しなさいと言われました。",
            "早く起きなさいって言われた。",
            "🌸早く寝なさいと言われた。",
            "😀母に勉強しなさいと言われました。",
        ];
        for text in nasai_hits {
            hit("nasai", text);
            gate_hit("〈nasai〉", text);
        }

        let nasai_misses = [
            "食べるなさい。",
            "食べてなさい。",
            "しなさいます。",
            "ください。",
            "食べな。",
            "🌸食べるなさい。",
            "😀しなさいます。",
            "おやすみなさい。",
            "おかえりなさい。",
            "ごめんなさい。",
        ];
        for text in nasai_misses {
            miss("nasai", text);
            gate_miss("〈nasai〉", text);
        }

        // PR #40 restore: compound かける passives stay tagged
        for text in [
            "知らない人に話しかけられます。",
            "よく外国人に話しかけられる。",
            "犬に追いかけられる夢を見た。",
            "よく知らない人に声をかけられます。",
            "🌸知らない人に話しかけられます。",
            "😀犬に追いかけられる夢を見た。",
        ] {
            hit("passive", text);
            gate_hit("〈passive〉", text);
        }
    }

    #[test]
    fn unit18_part3_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        // Seed may not yet list sonkeigo/kenjougo in this worktree — hardcode gate keys.
        let slug_hits = |slug: &str, text: &str| -> Option<String> {
            let pats: &[&str] = match slug {
                "sonkeigo" => &["〈sonkeigo〉"],
                "kenjougo" => &["〈kenjougo〉"],
                _ => {
                    return unit11_slug_hits(&wk, slug, text);
                }
            };
            let analysis = analyze_japanese_text(text, &wk);
            pats.iter()
                .find_map(|pat| match_pattern_against_analysis(pat, text, &analysis))
        };
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma, &t.glosses))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?}"
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}`"
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_none(),
                "expected `{pat}` NOT to match `{text}`"
            );
        };
        // Every Ardin/new example: bare + 🌸 + 😀
        let variants =
            |s: &str| -> [String; 3] { [s.to_string(), format!("🌸{s}"), format!("😀{s}")] };

        assert_eq!(SONKEIGO_PATTERNS, &["〈sonkeigo〉"]);
        assert_eq!(KENJOUGO_PATTERNS, &["〈kenjougo〉"]);

        let son_hits = [
            "先生はもういらっしゃいます。",
            "社長がおっしゃいました。",
            "お客様はケーキを召し上がります。",
            "ご覧ください。",
            "ご覧になります。",
            "少々お待ちください。",
            "ご利用ください。",
            "先生は本をお読みになります。",
            "ご説明になります。",
            "ご存じですか。",
            "お休みになります。",
            "先生がなさいます。",
            "先生がくださいます。",
            "「お待ちください」",
            "お待ちください、と言われた。",
            "お待ちくださいって言われた。",
            "いらっしゃいませ。",
            // Ardin 4918740228 + teacher P1-3
            "先生はいらっしゃいません。",
            "何も召し上がりませんでした。",
            "召し上がってください。",
            "ご覧になってください。",
            "おっしゃっていました。",
            "先生がいらっしゃる時間",
            "おっしゃること",
            "召し上がってみてください。",
            "先生は何とおっしゃっていましたか。",
            "いらっしゃらない。",
            "いらっしゃったら、教えてください。",
            "いらっしゃる方はこちらへ。",
            "お待ちくださいませ。",
            "お飲みください。",
            "お乗りください。",
            "お降りください。",
            "お取りください。",
            "お急ぎください。",
            "お召し上がりください。",
            "おいでになります。",
            "お越しください。",
            "お見えになる。",
            "ご注意ください。",
            "ご遠慮ください。",
            // Ardin 4919023994 productive negatives
            "お読みになりません。",
            "お帰りになりませんか。",
            // Ardin 4919486761 / 4919486781
            "この映画をご覧になりませんか。",
            "先生はテレビをご覧になりません。",
            "ごらんになりません。",
            "ご存じないですか。",
            "ご存じない方もいます。",
            "ご存じありませんか。",
            "ご存じでしょうか。",
            "お着きになりました。",
            "おかけください。",
            "お支払いください。",
            // Ardin 4919839037
            "どうぞお通りください。",
            "こちらをお通りください。",
            "おとおりください。",
            "お出かけになります。",
            "お泊まりになりますか。",
            // ご+noun+ください
            "ご安心ください。",
            "ご確認ください。",
            "ご連絡ください。",
            "ご理解ください。",
            "ご了承ください。",
            "ご確認下さい。",
            "お待ち下さい。",
        ];
        for text in son_hits {
            for v in variants(text) {
                hit("sonkeigo", &v);
                gate_hit("〈sonkeigo〉", &v);
            }
        }

        let son_misses = [
            "お金になる。",
            "お湯になる。",
            "お世話になる。",
            "お昼になる。",
            "おなかがすいた。",
            "ご飯を食べます。",
            "ご主人はいますか。",
            "ご家族は元気ですか。",
            // Teacher P3-8 optional
            "しなさいます。",
            // Ardin 4919486739 open-stem false hits (every listed example)
            "思ったとおりになりました。",
            "言ったとおりになった。",
            "いつもどおり。",
            "その通り。",
            "お金持ちになる。",
            "お年寄りになる。",
            "お祭りになります。",
            "明日はお祭りになります。",
            "おすしください。",
            "おしゃれします。",
            "おかわりします。",
            "いいにおいします。",
            // Ardin 4919839037
            "お友だちになる。",
            "お昼休みになりました。",
            // Unit 18 reader leftovers — everyday お＋noun
            "おつりになります。",
            "千円のおつりになります。",
            "お釣りになります。",
            "おつりください。",
            "おしぼりください。",
            "おしまいになりました。",
            "お仕舞いになりました。",
            "おまけします。",
        ];
        for text in son_misses {
            for v in variants(text) {
                miss("sonkeigo", &v);
                gate_miss("〈sonkeigo〉", &v);
            }
        }

        let ken_hits = [
            "明日会社に参ります。",
            "田中と申します。",
            "いただきます。",
            "資料を拝見します。",
            "荷物をお持ちします。",
            "駅までご案内します。",
            "資料をお送りいたします。",
            "少し伺ってもよろしいですか。",
            "よろしくお願いいたします。",
            "お願いします。",
            "お願いする。",
            "存じております。",
            "存じます。",
            "存じ上げます。",
            "お目にかかります。",
            "差し上げます。",
            "しております。",
            // Ardin 4918740216 hits
            "田中ともうします。",
            "お礼をもうしあげます。",
            "父がそう申しております。",
            // Ardin 4918740228
            "父はおりません。",
            "何も存じません。",
            "いただいた本",
            "よろしくお願い致します。",
            "お目にかかれて、うれしいです。",
            "お目にかかりたいです。",
            // Ardin 4918740240 / teacher
            "お会いします。",
            "お手伝いします。",
            "お見せします。",
            "お知らせします。",
            "お伝えします。",
            "ご紹介します。",
            "ご用意します。",
            "ご予約します。",
            "ご来店いただき、ありがとうございます。",
            // Ardin 4919023982 restored humble forms
            "東京に住んでおります。",
            "本を読んでおります。",
            "会議は進んでおります。",
            "弟もおります。",
            "すぐまいります。",
            "これからまいります。",
            "明日まいります。",
            "会社にまいります。",
            // Ardin 4919023994 offers / negatives
            "荷物をお持ちしましょうか。",
            "お手伝いしましょうか。",
            "ご案内しましょうか。",
            "お送りしません。",
            // Ardin 4919486761
            "昨日先生にお目にかかった。",
            "先生にお目にかかって話しました。",
            "お目にかかりません。",
        ];
        for text in ken_hits {
            for v in variants(text) {
                hit("kenjougo", &v);
                gate_hit("〈kenjougo〉", &v);
            }
        }

        let ken_misses = [
            "紙を折る。",
            "布を織る。",
            "まいった。",
            "申し込む。",
            "申し訳ありません。",
            "申し訳ない。",
            "お菓子する。",
            "お茶する。",
            "おなかがする。",
            // Ardin 4918740216 false hits
            "宿題はもうしました。",
            "宿題はもうします。",
            "病気がなおります。",
            "自転車がなおる。",
            "この道をとおる。",
            "花がかおる。",
            "次の駅でおります。",
            "うまいって。",
            "もうしました。今から食べます。",
            // Ardin 4919486739 open-stem false hits (must miss both tags)
            "思ったとおりになりました。",
            "言ったとおりになった。",
            "お金持ちになる。",
            "お年寄りになる。",
            "お祭りになります。",
            "おすしください。",
            "おしゃれします。",
            "友達とおしゃべりしました。",
            "おかわりします。",
            "いいにおいします。",
            // Ardin 4919486781 — honorific, not humble
            "ご存じないですか。",
            "ご存じない方もいます。",
            "ご存じでしょうか。",
            // Ardin 4919839037 — lexical, not humble お〜する
            "お出かけします。",
            "友達の家にお泊まりした。",
            "お喋りしました。",
            // Unit 18 reader leftovers
            "おまけします。",
            "暑さにまいっています。",
            "花がにおっている。",
            "コートをはおって。",
            "お越しします。",
            "おつりになります。",
            "お釣りになります。",
            "おつりください。",
            "おしぼりください。",
            "おしまいになりました。",
            "お仕舞いになりました。",
            "いつもどおり。",
            "その通り。",
        ];
        for text in ken_misses {
            for v in variants(text) {
                miss("kenjougo", &v);
                gate_miss("〈kenjougo〉", &v);
            }
        }
    }

    #[test]
    fn unit19_part1_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        // Seed match_patterns may still be bare おかげで/せいで until updated — hardcode gates.
        let slug_hits = |slug: &str, text: &str| -> Option<String> {
            let pats: &[&str] = match slug {
                "okage-de" => &["〈okage-de〉"],
                "sei-de" => &["〈sei-de〉"],
                "tame-ni-cause" => &["〈tame-ni-cause〉"],
                "tame-ni" => &["〈tame-ni〉"],
                "yasui-nikui" => &["〈yasui-nikui〉"],
                _ => {
                    return unit11_slug_hits(&wk, slug, text);
                }
            };
            let analysis = analyze_japanese_text(text, &wk);
            pats.iter()
                .find_map(|pat| match_pattern_against_analysis(pat, text, &analysis))
        };
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?}"
            );
        };
        let variants =
            |s: &str| -> [String; 3] { [s.to_string(), format!("🌸{s}"), format!("😀{s}")] };

        assert_eq!(OKAGE_DE_PATTERNS, &["〈okage-de〉"]);
        assert_eq!(SEI_DE_PATTERNS, &["〈sei-de〉"]);
        assert_eq!(TAME_NI_CAUSE_PATTERNS, &["〈tame-ni-cause〉"]);

        // --- okage-de hits ---
        let okage_hits = [
            "先生のおかげで合格しました。",
            "毎日練習したおかげで、上手に話せるようになりました。",
            "早く出発したおかげで、渋滞に遭わなかった。",
            "毎日練習しているおかげで、少しずつ上達しています。",
            "元気になったのは薬のおかげです。",
            "友達のおかげだ。",
            "先生のおかげで、N3に合格できました。",
            "丁寧に教えてくれたおかげで理解できた。",
            "おかげさまで元気です。",
            "おかげさま。",
            "おかげ様で元気です。",
            "お陰様で助かりました。",
            // Review 4922013762: お蔭 / お蔭様 (grading-accepted kanji)
            "先生のお蔭で合格した。",
            "お蔭様で元気です。",
            "先生のおかげで、",
            "おかげで、助かりました。",
            "先生のおかげだと聞いた。",
            "先生のおかげでって言われた。",
            "便利なおかげで助かった。",
        ];
        for text in okage_hits {
            for v in variants(text) {
                hit("okage-de", &v);
                gate_hit("〈okage-de〉", &v);
            }
        }
        // お陰 kanji fold
        for v in variants("先生のおかげで合格した。") {
            hit("okage-de", &v);
        }

        // --- okage-de misses (quoted / no host / lookalike) ---
        let okage_misses = [
            "「おかげで」という言葉を覚えた。",
            "『おかげです』と書いた。",
            "おかげで。",
            "おかげだ。",
            "おかげです。",
            "ますおかげで。",
            "食べておかげで。",
            "練習したのおかげで、上手になった。",
        ];
        for text in okage_misses {
            for v in variants(text) {
                miss("okage-de", &v);
                gate_miss("〈okage-de〉", &v);
            }
        }

        // --- sei-de hits ---
        let sei_hits = [
            "雨のせいで、試合が中止になりました。",
            "昨日よく寝られなかったせいで、頭が痛い。",
            "遅刻したのは電車が遅れたせいです。",
            "運動不足のせいか、最近疲れやすい。",
            "スマホを見すぎたせいで、目が疲れました。",
            "大雨のせいで電車が遅れてしまいました。",
            "彼のせいだ。",
            "騒音のせいで眠れない。",
            "忙しいせいで行けなかった。",
            "不便なせいで困った。",
            "雨のせいで、",
            "雨のせいだと怒った。",
            "雨のせいでって言った。",
        ];
        for text in sei_hits {
            for v in variants(text) {
                hit("sei-de", &v);
                gate_hit("〈sei-de〉", &v);
            }
        }
        // yasui may still match independently on せいか sentence
        for v in variants("運動不足のせいか、最近疲れやすい。") {
            hit("sei-de", &v);
            hit("yasui-nikui", &v);
        }

        // --- sei-de MUST-MISS lookalikes (extensive) ---
        let sei_misses = [
            "先生です。",
            "先生で待っています。",
            "学生です。",
            "学生で頑張る。",
            "生徒です。",
            "日本製です。",
            "日本製で作った。",
            "にほんせいで買った。",
            "男性です。",
            "男性で申し込みます。",
            "正解です。",
            "西です。",
            "晴天です。",
            "一斉に走り出した。",
            "反省しています。",
            "せいせきが悪い。",
            "再生しました。",
            "大勢で出かけた。",
            "姓は田中です。",
            "たいせいで守る。",
            "所為で遅れた。",
            "「せいで」という言葉。",
            "『せいだ』と書いた。",
            "せいで。",
            "せいだ。",
            "せいです。",
            "せいか。",
            "食べてせいで。",
            "ますせいで。",
        ];
        for text in sei_misses {
            for v in variants(text) {
                miss("sei-de", &v);
                gate_miss("〈sei-de〉", &v);
            }
        }

        // --- tame-ni-cause hits ---
        let cause_hits = [
            "台風のため、計画を変更せざるを得なかった。",
            "事故のために遅れました。",
            "大雨のために電車が止まった。",
            "体調が悪化したため、入院せざるを得なかった。",
            "雨が降ったため、試合は中止になった。",
            "電車が遅れたために、会議に間に合わなかった。",
            "忙しいために休めなかった。",
            "不便なために時間がかかった。",
            "病気のために会社を休んだ。",
            "渋滞のために遅刻した。",
            "地震のため、授業が中止になった。",
            "雪のために電車が遅れた。",
            "故障のために動かない。",
            "遅延のために会議に遅れた。",
            "行けなかったため、残念だった。",
            "残業のため、今日は早く帰れない。",
            "用事のために会社を出た。",
            "満席のため、次の便になりました。",
        ];
        for text in cause_hits {
            for v in variants(text) {
                hit("tame-ni-cause", &v);
                gate_hit("〈tame-ni-cause〉", &v);
                // never double-tag purpose
                miss("tame-ni", &v);
                gate_miss("〈tame-ni〉", &v);
            }
        }

        // --- purpose regression: still 〈tame-ni〉, not cause ---
        let purpose_hits = [
            "来年、日本で働くために、今も頑張っています。",
            "健康のために毎日野菜を食べています。",
            "家族のために、一生懸命働いている。",
            "これは仕事のためのパソコンです。",
            "留学のための準備をしています。",
            "試験に合格するために、毎日復習しました。",
            "子どものために貯金しています。",
        ];
        for text in purpose_hits {
            for v in variants(text) {
                hit("tame-ni", &v);
                gate_hit("〈tame-ni〉", &v);
                miss("tame-ni-cause", &v);
                gate_miss("〈tame-ni-cause〉", &v);
            }
        }

        // --- tame-ni-cause misses (traps + purpose-shaped) ---
        let cause_misses = [
            "試しにやってみた。",
            "ためしに食べた。",
            "ためらう。",
            "お金をためる。",
            "お金を貯める。",
            "水が溜められた。",
            "ためいきをついた。",
            "ため息をついた。",
            "駄目だ。",
            "ダメだ。",
            "健康のために毎日野菜を食べています。",
            "働くために頑張る。",
            "ために。",
            "「ため」という言葉。",
            // Purpose verb+ないために must NOT tag as cause
            "失敗しないために、準備する。",
            "負けないために、毎日練習する。",
            "後悔しないために、頑張ります。",
            "風邪をひかないために、手を洗う。",
            "忘れないために、メモを取る。",
            "太らないために、運動する。",
            "遅くならないために、急ぐ。",
            "風邪を引かないために、手を洗う。",
            // Lexical compounds — not cause ため
            "大きなため池がある。",
            "古いため池で釣りをした。",
            "小さなため池に落ちた。",
            "溜め池の水がきれいだ。",
            "この本はためになる。",
            "勉強はためになるよ。",
        ];
        for text in cause_misses {
            for v in variants(text) {
                miss("tame-ni-cause", &v);
                gate_miss("〈tame-ni-cause〉", &v);
            }
        }

        // Ardin High: んだ / いだ past verb hosts for おかげで / せいで
        let nda_ida_okage = [
            "薬を飲んだおかげで、よくなりました。",
            "本をたくさん読んだおかげで、語彙が増えた。",
            "プールで泳いだおかげで、体が軽くなった。",
            "昨日ゆっくり休んだおかげで、元気が出た。",
            "急いだおかげで、間に合った。",
            "静かだったおかげで、よく眠れた。",
        ];
        for text in nda_ida_okage {
            for v in variants(text) {
                hit("okage-de", &v);
                gate_hit("〈okage-de〉", &v);
            }
        }
        let nda_ida_sei = [
            "お酒を飲んだせいで、頭が痛い。",
            "雨の中で遊んだせいで、風邪をひいた。",
            "病気だったせいで、行けなかった。",
        ];
        for text in nda_ida_sei {
            for v in variants(text) {
                hit("sei-de", &v);
                gate_hit("〈sei-de〉", &v);
            }
        }
        // Copula だ still rejected
        for text in ["元気だおかげで助かった。", "病気だせいで休んだ。"] {
            for v in variants(text) {
                miss("okage-de", &v);
                miss("sei-de", &v);
            }
        }

        // Ardin Low: おかげだった / せいだった / おかげだろう
        for text in [
            "君のおかげだった。",
            "これも先生のおかげだろう。",
            "彼のせいだった。",
        ] {
            for v in variants(text) {
                if text.contains("せい") {
                    hit("sei-de", &v);
                } else {
                    hit("okage-de", &v);
                }
            }
        }

        // Ardin Medium: ていた / だった cause hosts + expanded nouns
        let more_cause = [
            "道路が混んでいたために、会議に遅れてしまった。",
            "雪が降っていたため、電車が遅れた。",
            "病気だったために、行けなかった。",
            "休みだったため、人が多かった。",
            "強風のために、試合は延期された。",
            "停電のため、授業は中止です。",
            "体調不良のため、欠席します。",
            "悪天候のため、欠航となりました。",
            "人手不足のため、閉店します。",
            "寝坊のために遅刻した。",
            "お金がないために、買えなかった。",
            "予算が足りないため、中止になった。",
            // Ardin Medium: ない-adj / ていない / いない cause hosts
            "人が少ないため、バスは来ません。",
            "ここは危ないために、立ち入り禁止です。",
            "安くないため、買わない。",
            "つまらないため、見なかった。",
            "だらしないため、怒られた。",
            "準備ができていないため、始められない。",
            "荷物が届いていないため、確認できない。",
            "準備ができていなかったため、始められなかった。",
            "子供がいないため、静かだ。",
        ];
        for text in more_cause {
            for v in variants(text) {
                hit("tame-ni-cause", &v);
                miss("tame-ni", &v);
            }
        }

        // Every tame-ni-cause seed sentence must tag its own gate
        for g in crate::seed_data_extra::all_seed_grammar() {
            if g.slug != "tame-ni-cause" {
                continue;
            }
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let text = format!(
                    "{}{}{}",
                    strip_ruby_text(s.jp_before),
                    s.answer,
                    strip_ruby_text(s.jp_after)
                );
                for v in variants(&text) {
                    hit("tame-ni-cause", &v);
                    miss("tame-ni", &v);
                }
            }
        }

        // Notice-style ため + kanji (cause-only tail; purpose unit17_tame_tail_ok unchanged)
        let notice_hits = [
            "台風のため休校。",
            "大雪のため休校です。",
            "故障のため運休。",
            "体調不良のため欠席します。",
            "駅のアナウンスでは、事故のためだそうです。",
            "駅のアナウンスによると、事故のためだそうです。",
        ];
        for text in notice_hits {
            for v in variants(text) {
                hit("tame-ni-cause", &v);
                miss("tame-ni", &v);
            }
        }

        // せいか look-alikes must miss; uncertain-cause hits must tag
        let seika_misses = [
            "あなたのせいかくはいい。",
            "テストのせいかいはどれ？",
            "わたしのせいかくはあかるい。",
            "けんきゅうのせいかがでた。",
            "けんきゅうのせいかもでた。",
            "テストのせいかもよかった。",
            "行くのせいで疲れた。",
            // Kana verb / い-adj + の (wrong host) — match kanji ×行くのせいで / ×寒かったのせいで
            "たべたのせいで疲れた。",
            "さむいのせいで行けない。",
            "あおいのせいで困った。",
            "さむかったのせいで困った。",
            // Verb after particle + の (雨がふるの)
            "雨がふるのせいで試合が中止になった。",
            "あめがふるのせいで困った。",
            "電車がおくれるのせいで遅刻した。",
            "くるまがはしるのせいで危ない。",
            "子どもがなくのせいで眠れない。",
            "いくのせいで疲れた。",
            "おくれたのせいで怒られた。",
        ];
        for text in seika_misses {
            for v in variants(text) {
                miss("sei-de", &v);
                gate_miss("〈sei-de〉", &v);
            }
        }
        let seika_hits = [
            "年のせいか、最近疲れやすい。",
            "年のせいかな。",
            "気のせいかもしれない。",
            "寝不足のせいか、今日は眠いです。",
            "私のせいかも。",
            "私のせいかもね。",
            "私のせいかもよ。",
            // Teacher P3: quotative って after よ/ね still ends short せいかもよ
            "彼のせいかもよって言われた。",
            "私のせいかもねって言った。",
        ];
        for text in seika_hits {
            for v in variants(text) {
                hit("sei-de", &v);
                gate_hit("〈sei-de〉", &v);
            }
        }

        // Review 4922013744: kana nouns before のおかげで / のせいで (no ends_with verb drop)
        let kana_noun_okage_sei = [
            "ぼくのせいで、負けた。",
            "べんきょうのおかげで、ごうかくした。",
            "りょこうのせいで、つかれた。",
            // Review 4922883247: kana nouns sharing verb/い-adj readings
            "ふくのせいで困った。",
            "やつのせいで困った。",
            "さとうのせいで困った。",
            "さるのせいで困った。",
            "つるのせいで困った。",
            "かえるのせいで困った。",
            "ひかるのせいで困った。",
            "ふくのおかげで助かった。",
            "やつのおかげで助かった。",
            "さとうのおかげで助かった。",
            "さるのおかげで助かった。",
            "つるのおかげで助かった。",
            "かえるのおかげで助かった。",
            "ひかるのおかげで助かった。",
        ];
        for text in kana_noun_okage_sei {
            for v in variants(text) {
                if text.contains("おかげ") {
                    hit("okage-de", &v);
                    gate_hit("〈okage-de〉", &v);
                } else {
                    hit("sei-de", &v);
                    gate_hit("〈sei-de〉", &v);
                }
            }
        }
        // Kana verb/い-adj + のおかげで must miss (same gate as せい)
        let kana_verb_iadj_okage_misses = [
            "たべたのおかげで元気になった。",
            "さむいのおかげで早く寝た。",
            "あおいのおかげで助かった。",
            "雪がふるのおかげで休校になった。",
            "れんしゅうしたのおかげで受かった。",
            "おくれたのおかげで助かった。",
        ];
        for text in kana_verb_iadj_okage_misses {
            for v in variants(text) {
                miss("okage-de", &v);
                gate_miss("〈okage-de〉", &v);
            }
        }
        // せいかもよかった false-hit fix still holds (成果も + よかった)
        for v in variants("テストのせいかもよかった。") {
            miss("sei-de", &v);
            gate_miss("〈sei-de〉", &v);
        }
    }

    #[test]
    fn unit19_part2_reader_matchers_and_traps() {
        let wk = WkSubjectLookup::default();
        let slug_hits = |slug: &str, text: &str| -> Option<String> {
            let pats: &[&str] = match slug {
                "wake-da" => &["〈wake-da〉"],
                "wake-dewa-nai" => &["〈wake-dewa-nai〉"],
                "wake-ga-nai" => &["〈wake-ga-nai〉"],
                "kara-koso" => &["〈kara-koso〉"],
                "okage-de" => &["〈okage-de〉"],
                "sei-de" => &["〈sei-de〉"],
                "tame-ni-cause" => &["〈tame-ni-cause〉"],
                _ => return unit11_slug_hits(&wk, slug, text),
            };
            let analysis = analyze_japanese_text(text, &wk);
            pats.iter()
                .find_map(|pat| match_pattern_against_analysis(pat, text, &analysis))
        };
        let hit = |slug: &str, text: &str| {
            assert!(
                slug_hits(slug, text).is_some(),
                "expected `{slug}` to tag `{text}` (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let miss = |slug: &str, text: &str| {
            let got = slug_hits(slug, text);
            assert!(
                got.is_none(),
                "expected `{slug}` NOT to tag `{text}`, matched {got:?} (tokens: {:?})",
                analyze_japanese_text(text, &wk)
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_hit = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            assert!(
                match_pattern_against_analysis(pat, text, &analysis).is_some(),
                "expected `{pat}` to match `{text}` (tokens: {:?})",
                analysis
                    .tokens
                    .iter()
                    .map(|t| (&t.surface, &t.pos, &t.lemma))
                    .collect::<Vec<_>>()
            );
        };
        let gate_miss = |pat: &str, text: &str| {
            let analysis = analyze_japanese_text(text, &wk);
            let got = match_pattern_against_analysis(pat, text, &analysis);
            assert!(
                got.is_none(),
                "expected `{pat}` NOT to match `{text}`, got {got:?}"
            );
        };
        let variants =
            |s: &str| -> [String; 3] { [s.to_string(), format!("🌸{s}"), format!("😀{s}")] };

        assert_eq!(WAKE_DA_PATTERNS, &["〈wake-da〉"]);
        assert_eq!(WAKE_DEWA_NAI_PATTERNS, &["〈wake-dewa-nai〉"]);
        assert_eq!(WAKE_GA_NAI_PATTERNS, &["〈wake-ga-nai〉"]);
        assert_eq!(KARA_KOSO_PATTERNS, &["〈kara-koso〉"]);

        // --- wake-da hits ---
        let wake_da_hits = [
            "毎日練習しているから、上手なわけだ。",
            "どうりで寒いわけだ。窓が開いている。",
            "今日は祝日のわけだ。",
            "彼はもう帰ったわけですね。",
            "雨が降っているわけか。",
            "そういうわけで、明日の予定を変えます。",
            "駅が近いわけで、通いやすいです。",
            "元気であるわけだ。",
            "学生のわけだ。",
            "学生であるわけだ。",
            "静かなわけだ。",
            "そういうわけだ。",
            "そういうわけです。",
            "上手な訳だ。",
            "寒い訳か。",
            "近い訳で助かった。",
            "そういう訳だ。",
            "というわけだ。",
            // N+な host; わけなんです / わけなんだ; clause-linker + いいわけ
            "学生なわけだ。",
            "寒いわけなんです。",
            "寒いわけなんだ。",
            "寒いわけなんだよ。",
            "それでいいわけだ。",
        ];
        for text in wake_da_hits {
            for v in variants(text) {
                hit("wake-da", &v);
                gate_hit("〈wake-da〉", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-dewa-nai〉", &v);
                gate_miss("〈wake-ga-nai〉", &v);
            }
        }

        // --- wake-dewa-nai hits ---
        let wake_dewa_hits = [
            "上手なわけではないが、毎日練習しています。",
            "嫌いなわけではないのに、食べない。",
            "全部わかるわけじゃない。",
            "忙しいわけでもない。",
            "生活が大変なわけではありません。",
            "便利な訳ではない。",
            "簡単な訳じゃない。",
            "特別な訳ではありません。",
            "暇な訳でもない。",
            // past / polite / て-form tails; N+な; clause-linker + いいわけ
            "忙しいわけじゃありません。",
            "忙しいわけではなかった。",
            "忙しいわけじゃなかった。",
            "忙しいわけでもなかった。",
            "忙しいわけではなく、暇だ。",
            "忙しいわけじゃなく、暇だ。",
            "専門家なわけではない。",
            "高いからといって、いいわけではない。",
            "安ければいいわけではない。",
        ];
        for text in wake_dewa_hits {
            for v in variants(text) {
                hit("wake-dewa-nai", &v);
                gate_hit("〈wake-dewa-nai〉", &v);
                miss("wake-da", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-da〉", &v);
                gate_miss("〈wake-ga-nai〉", &v);
            }
        }

        // --- wake-ga-nai hits ---
        let wake_ga_hits = [
            "夏なのに雪が降るわけがない。",
            "彼が忘れるわけがない。",
            "そんなはずがあるわけがありません。",
            "嘘をつくわけない。",
            "間に合わないわけないよ。",
            "勝てるわけないだろう。",
            "負ける訳がない。",
            "できる訳がありません。",
            "知る訳ない。",
            "来るわけないでしょう。",
            "分かるわけない、",
            // が/は past & は variants; expanded casual boundaries; N+な; いい host
            "来るわけがなかった。",
            "来るわけはない。",
            "来るわけはありません。",
            "来るわけはなかった。",
            "来るわけないです。",
            "来るわけないと思う。",
            "来るわけないじゃん。",
            "来るわけないだろ。",
            "来るわけないんだ。",
            "来るわけないって。",
            "来るわけないし、行かない。",
            "来るわけないから。",
            "来るわけないか。",
            "本当なわけがない。",
            "変なわけがない。",
            "頭がいいわけがない。",
            // Ardin 4922638937: の+訳 ga-nai/wa-nai/arimasen is wake-ga-nai, not translation trap.
            "本物の訳がない。",
            "本物の訳がありません。",
            "本物の訳ない。",
            "本物の訳はない。",
            "本物の訳はありません。",
        ];
        for text in wake_ga_hits {
            for v in variants(text) {
                hit("wake-ga-nai", &v);
                gate_hit("〈wake-ga-nai〉", &v);
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                gate_miss("〈wake-da〉", &v);
                gate_miss("〈wake-dewa-nai〉", &v);
            }
        }

        // --- kara-koso hits ---
        let kara_hits = [
            "若いからこそ、いろいろ挑戦してください。",
            "学生だからこそ、今が大事だ。",
            "静かだからこそ集中できる。",
            "だからこそ、頑張れる。",
            "失敗したからこそ、成長できた。",
            "好きだからこそ、厳しい。",
            "忙しいからこそ、計画する。",
            "いるからこそ、安心する。",
            "見たからこそ、分かった。",
            "寒いからこそ、温かい飲み物がおいしい。",
            "大切な人だからこそ、正直に話す。",
            "若いからこそ、",
            "若いからこそと言われた。",
            "若いからこそって言った。",
            "学生だったからこそ、今が大事だ。",
        ];
        for text in kara_hits {
            for v in variants(text) {
                hit("kara-koso", &v);
                gate_hit("〈kara-koso〉", &v);
            }
        }

        // --- reject: 言い訳 / bare いいわけ / 申し訳 / もうしわけ / 内訳 ---
        let iiwake = [
            "それは言い訳だ。",
            "いいわけをしないで。",
            "申し訳ない。",
            "もうしわけありません。",
            "給料の内訳を見た。",
            "それはいいわけだ。",
            "いいわけをするな。",
            "言い訳ではない。",
        ];
        for text in iiwake {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-da〉", &v);
                gate_miss("〈wake-dewa-nai〉", &v);
                gate_miss("〈wake-ga-nai〉", &v);
            }
        }

        // --- reject: 訳す / 翻訳 / 通訳 / bare translation 訳 ---
        let yakusu = [
            "英語を訳す。",
            "文章を訳した。",
            "翻訳してください。",
            "通訳が必要だ。",
            "この訳は難しい。",
            "英訳を読む。",
            "和訳が難しい。",
            "対訳を使う。",
            "直訳しないで。",
            "重訳になった。",
            "英語の訳だ。",
            "私の訳です。",
            "訳を確認する。",
        ];
        for text in yakusu {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
            }
        }

        // --- reject: 分ける / わける / わけて / わけた / をわけない ---
        let wakeru = [
            "ケーキを分ける。",
            "ケーキをわける。",
            "仕事をわけて進める。",
            "カードをわけた。",
            "ケーキをわけない。",
        ];
        for text in wakeru {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-da〉", &v);
                gate_miss("〈wake-dewa-nai〉", &v);
                gate_miss("〈wake-ga-nai〉", &v);
            }
        }

        // --- reject: わけがわからない ---
        let wakaranai = [
            "わけがわからない。",
            "わけが分からない。",
            "訳が分からない。",
        ];
        for text in wakaranai {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
            }
        }

        // --- reject: わけもなく / どういうわけか ---
        let lexical = ["わけもなく怒った。", "どういうわけか雨が止んだ。"];
        for text in lexical {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-da〉", &v);
            }
        }

        // --- reject: quoted 「わけ」/「訳」 ---
        let quoted = [
            "「わけ」という言葉を覚えた。",
            "『わけだ』と書いた。",
            "「訳」の意味は？",
            "『わけではない』と書いた。",
        ];
        for text in quoted {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
            }
        }

        // --- reject: わけにはいかない must NOT tag as wake-* ---
        let niwa = [
            "遅れるわけにはいかない。",
            "負けるわけにもいかない。",
            "休むわけにはいけません。",
            "行くわけにもいけません。",
        ];
        for text in niwa {
            for v in variants(text) {
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                gate_miss("〈wake-da〉", &v);
                gate_miss("〈wake-dewa-nai〉", &v);
                gate_miss("〈wake-ga-nai〉", &v);
            }
        }

        // --- reject: host errors for wake-da ---
        let bad_hosts = [
            "学生わけだ。",
            "静かわけだ。",
            "静かだわけだ。",
            "ますわけだ。",
            "食べてわけだ。",
        ];
        for text in bad_hosts {
            for v in variants(text) {
                miss("wake-da", &v);
                gate_miss("〈wake-da〉", &v);
            }
        }

        // --- kara-koso rejects: bare こそ / ×のでこそ / missing だ ---
        let kara_misses = [
            "今年こそ頑張る。",
            "こちらこそ。",
            "これこそ大切だ。",
            "若いのでこそ挑戦する。",
            "静かなのでこそ集中できる。",
            "学生からこそ、今が大事だ。",
            "静かからこそ集中できる。",
            "からこそ頑張る。",
            "「からこそ」という言葉。",
        ];
        for text in kara_misses {
            for v in variants(text) {
                miss("kara-koso", &v);
                gate_miss("〈kara-koso〉", &v);
            }
        }

        // --- kara-reason must not steal 〜からこそ ---
        for text in [
            "学生だからこそ、今が大事だ。",
            "好きだからこそ、厳しい。",
            "だからこそ、頑張れる。",
            "少ないからこそ、大切にする。",
        ] {
            for v in variants(text) {
                hit("kara-koso", &v);
                gate_hit("〈kara-koso〉", &v);
                let analysis = analyze_japanese_text(&v, &wk);
                if v.contains("だからこそ") {
                    assert!(
                        match_pattern_against_analysis("だから", &v, &analysis).is_none(),
                        "だから tagged だからこそ in {v}"
                    );
                }
                if v.contains("少ないからこそ") {
                    assert!(
                        match_pattern_against_analysis("ないから", &v, &analysis).is_none(),
                        "ないから tagged 少ないからこそ in {v}"
                    );
                }
            }
        }

        // --- no double-tag across wake families (overlap sentences) ---
        for text in ["上手なわけではない。", "降るわけがない。", "寒いわけだ。"]
        {
            for v in variants(text) {
                let tags = [
                    slug_hits("wake-da", &v).is_some(),
                    slug_hits("wake-dewa-nai", &v).is_some(),
                    slug_hits("wake-ga-nai", &v).is_some(),
                ];
                assert_eq!(
                    tags.iter().filter(|x| **x).count(),
                    1,
                    "expected exactly one wake-* tag for `{v}`, got da/dewa/ga={tags:?}"
                );
            }
        }

        // Part1 regression: okage/sei/tame still tag; wake must not steal those hosts.
        for text in [
            "先生のおかげで合格しました。",
            "雨のせいで試合が中止になった。",
            "台風のため、計画を変更した。",
        ] {
            for v in variants(text) {
                if v.contains("おかげ") {
                    hit("okage-de", &v);
                }
                if v.contains("せい") {
                    hit("sei-de", &v);
                }
                if v.contains("ため") {
                    hit("tame-ni-cause", &v);
                }
                miss("wake-da", &v);
                miss("wake-dewa-nai", &v);
                miss("wake-ga-nai", &v);
                miss("kara-koso", &v);
            }
        }
    }
}
