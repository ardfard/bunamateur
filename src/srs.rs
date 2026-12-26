use chrono::{DateTime, Duration, Utc};
use std::collections::HashSet;
use std::sync::OnceLock;

mod unit11;
use unit11::{is_unit11_structural_error, try_unit11_near_miss};
mod unit12;
#[cfg(test)]
use unit12::{is_unit12_structural_error, unit12_direction_hint_raw};
use unit12::{is_unit12_structural_error_raw, try_unit12_near_miss_raw};
mod unit13;
use unit13::{is_unit13_structural_error, try_unit13_near_miss};
mod unit14;
use unit14::{is_unit14_structural_error, try_unit14_near_miss};
mod unit15;
use unit15::{is_unit15_structural_error, try_unit15_emoji_exact_correct, try_unit15_near_miss};
mod unit16;
use unit16::{is_unit16_structural_error, try_unit16_emoji_exact_correct, try_unit16_near_miss};
mod unit17;
use unit17::{
    is_unit17_structural_error, raw_ends_with_kata_方_or_kata, raw_ends_with_typed_hou,
    try_unit17_emoji_exact_correct, try_unit17_kata_hou_kata_correct, try_unit17_koto_mo_correct,
    try_unit17_near_miss,
};
mod unit18;
use unit18::{
    is_unit18_structural_error, try_unit18_emoji_exact_correct, try_unit18_near_miss,
    unit18_grade_input,
};
mod unit19;
use unit19::{
    is_unit19_structural_error, try_unit19_emoji_exact_correct, try_unit19_near_miss,
    unit19_grade_input,
};
mod unit20;
use unit20::{
    is_unit20_structural_error, try_unit20_emoji_exact_correct, try_unit20_near_miss,
    unit20_grade_input,
};
mod unit21;
use unit21::{
    is_unit21_structural_error, try_unit21_emoji_exact_correct, try_unit21_near_miss,
    unit21_grade_input,
};
mod unit22;
use unit22::{
    is_unit22_structural_error, try_unit22_emoji_exact_correct, try_unit22_near_miss,
    unit22_grade_input,
};
mod unit23;
use unit23::{
    is_unit23_structural_error, try_unit23_exact_correct, try_unit23_near_miss, unit23_grade_input,
};
mod unit24;
use unit24::{
    is_unit24_structural_error, try_unit24_exact_correct, try_unit24_near_miss, unit24_grade_input,
};
mod unit25;
use unit25::{
    is_unit25_structural_error, try_unit25_exact_correct, try_unit25_near_miss, unit25_grade_input,
};

/// Max non-penalizing near-miss retries before a miss counts (enforced by routes).
pub const MAX_NEAR_MISS_RETRIES: u32 = 2;

/// Grammar-kanji → kana folds (longest match first) so mixed kanji/kana answers compare equal.
const KANJI_TO_KANA: &[(&str, &str)] = &[
    ("上手", "じょうず"),
    ("下手", "へた"),
    ("有名", "ゆうめい"),
    ("一番", "いちばん"),
    ("面白", "おもしろ"),
    ("美味し", "おいし"),
    ("欲し", "ほし"),
    ("良く", "よく"),
    ("良か", "よか"),
    ("綺麗", "きれい"),
    ("下さい", "ください"),
    ("致し", "いたし"),
    ("致す", "いたす"),
    ("一方", "いっぽう"),
    ("関わ", "かかわ"),
    // Longer 様 compounds first so お蔭様で → おかげさまで (not おかげ様で typo).
    ("お陰様", "おかげさま"),
    ("お蔭様", "おかげさま"),
    ("おかげ様", "おかげさま"),
    ("お陰", "おかげ"),
    ("お蔭", "おかげ"),
    ("所為", "せい"),
    ("為", "ため"),
    ("違い", "ちがい"),
    ("違", "ちが"),
    ("思", "おも"),
    ("得", "え"),
    ("比", "くら"),
    ("堪え", "たえ"),
    ("耐え", "たえ"),
    ("問", "と"),
    ("限", "かぎ"),
    ("対", "たい"),
    ("代", "か"),
    ("方", "ほう"),
    ("後ろ", "うしろ"),
    ("後", "あと"),
    ("前", "まえ"),
    ("内", "うち"),
    ("途端", "とたん"),
    ("構", "かま"),
    ("訳", "わけ"),
    ("関", "かか"),
    ("誰", "だれ"),
    ("予定", "よてい"),
    ("場合", "ばあい"),
    // 来る past / conditional readings (きたら on 来たら cards; くれば on 来れば cards).
    ("来たら", "きたら"),
    ("来た", "きた"),
    ("来れば", "くれば"),
    ("来ても", "きても"),
    ("来て", "きて"),
];

/// Particles / grammatical morphemes — a 1-char edit involving these is not a "typo".
const PARTICLE_MORPHEMES: &[char] = &[
    'を', 'が', 'に', 'で', 'と', 'へ', 'は', 'も', 'の', 'や', 'か', 'ね', 'よ', 'わ', 'ば', 'て',
    'た', 'だ', 'な',
];

/// Bunpro-inspired 12-stage SRS intervals.
/// Stage 0 = New/Unlearned, Stage 12 = Burned (Mastered).
pub fn srs_interval_hours(stage: i32) -> Option<i64> {
    match stage {
        1 => Some(4),     // Apprentice I: 4h
        2 => Some(8),     // Apprentice II: 8h
        3 => Some(24),    // Apprentice III: 1d
        4 => Some(48),    // Apprentice IV: 2d
        5 => Some(96),    // Guru I: 4d
        6 => Some(192),   // Guru II: 8d
        7 => Some(336),   // Master I: 14d
        8 => Some(720),   // Master II: 30d
        9 => Some(1440),  // Enlightened I: 60d
        10 => Some(2880), // Enlightened II: 120d
        11 => Some(4320), // Seasoned: 180d
        _ => None,        // Stage 0 (New) or 12+ (Burned)
    }
}

pub fn srs_stage_label(stage: i32) -> String {
    match stage {
        0 => "New Lesson".to_string(),
        1 => "Apprentice I".to_string(),
        2 => "Apprentice II".to_string(),
        3 => "Apprentice III".to_string(),
        4 => "Apprentice IV".to_string(),
        5 => "Guru I".to_string(),
        6 => "Guru II".to_string(),
        7 => "Master I".to_string(),
        8 => "Master II".to_string(),
        9 => "Enlightened I".to_string(),
        10 => "Enlightened II".to_string(),
        11 => "Seasoned".to_string(),
        _ => "Burned".to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhostIntensity {
    Minimal,
    Standard,
    Heavy,
}

impl GhostIntensity {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "minimal" | "low" => Self::Minimal,
            "heavy" | "high" => Self::Heavy,
            _ => Self::Standard,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Standard => "standard",
            Self::Heavy => "heavy",
        }
    }

    pub fn spawn_level(self) -> i32 {
        match self {
            Self::Minimal => 1,
            Self::Standard => 3,
            Self::Heavy => 4,
        }
    }
}

pub struct SrsTransition {
    pub new_stage: i32,
    pub next_review_at: Option<DateTime<Utc>>,
    pub new_ghost_level: i32,
    pub ghost_due_at: Option<DateTime<Utc>>,
}

/// Computes next SRS stage & Ghost Review scheduling using Standard intensity.
pub fn compute_srs_transition(
    current_stage: i32,
    current_ghost_level: i32,
    is_ghost_review: bool,
    correct: bool,
    now: DateTime<Utc>,
) -> SrsTransition {
    compute_srs_transition_with_intensity(
        current_stage,
        current_ghost_level,
        is_ghost_review,
        correct,
        GhostIntensity::Standard,
        now,
    )
}

/// Computes next SRS stage & Ghost Review scheduling respecting the user's `GhostIntensity`.
pub fn compute_srs_transition_with_intensity(
    current_stage: i32,
    current_ghost_level: i32,
    is_ghost_review: bool,
    correct: bool,
    intensity: GhostIntensity,
    now: DateTime<Utc>,
) -> SrsTransition {
    if is_ghost_review {
        if correct {
            let next_ghost = (current_ghost_level - 1).max(0);
            let ghost_due = match next_ghost {
                3 => Some(now + Duration::hours(6)),
                2 => Some(now + Duration::hours(12)),
                1 => Some(now + Duration::hours(24)),
                _ => None,
            };
            SrsTransition {
                new_stage: current_stage,
                next_review_at: None, // keep existing main SRS schedule
                new_ghost_level: next_ghost,
                ghost_due_at: ghost_due,
            }
        } else {
            let reset_level = intensity.spawn_level();
            let delay_hours = match intensity {
                GhostIntensity::Heavy => 2,
                GhostIntensity::Standard => 4,
                GhostIntensity::Minimal => 12,
            };
            SrsTransition {
                new_stage: current_stage,
                next_review_at: None,
                new_ghost_level: reset_level,
                ghost_due_at: Some(now + Duration::hours(delay_hours)),
            }
        }
    } else if correct {
        let new_stage = (current_stage + 1).clamp(1, 12);
        let next_review = srs_interval_hours(new_stage).map(|h| now + Duration::hours(h));
        SrsTransition {
            new_stage,
            next_review_at: next_review,
            new_ghost_level: current_ghost_level,
            ghost_due_at: None,
        }
    } else {
        // Demote 1 stage for Apprentice, 2 stages for Guru+
        let penalty = if current_stage >= 5 { 2 } else { 1 };
        let new_stage = (current_stage - penalty).max(1);
        let next_review = srs_interval_hours(new_stage).map(|h| now + Duration::hours(h));

        let spawn_level = intensity.spawn_level();
        let ghost_delay_hours = match intensity {
            GhostIntensity::Heavy => 2,
            GhostIntensity::Standard => 4,
            GhostIntensity::Minimal => 12,
        };
        SrsTransition {
            new_stage,
            next_review_at: next_review,
            new_ghost_level: spawn_level,
            ghost_due_at: Some(now + Duration::hours(ghost_delay_hours)),
        }
    }
}

fn fold_kanji_to_kana(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let mut matched = false;
        for &(kanji, kana) in KANJI_TO_KANA {
            let kchars: Vec<char> = kanji.chars().collect();
            let len = kchars.len();
            if i + len <= chars.len() && chars[i..i + len] == kchars[..] {
                out.push_str(kana);
                i += len;
                matched = true;
                break;
            }
        }
        if !matched {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn fold_fullwidth_digits(s: &str) -> String {
    s.chars()
        .map(|c| {
            if ('０'..='９').contains(&c) {
                char::from_u32('0' as u32 + (c as u32 - '０' as u32)).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

fn arabic_to_kanji_numeral(n: u32) -> Option<&'static str> {
    Some(match n {
        1 => "一",
        2 => "二",
        3 => "三",
        4 => "四",
        5 => "五",
        6 => "六",
        7 => "七",
        8 => "八",
        9 => "九",
        10 => "十",
        _ => return None,
    })
}

/// Fold ASCII/full-width digit + 回 into kanji numeral + 回 (3回 / ３回 → 三回, 1回も → 一回も).
/// Only rewrites when digits are immediately followed by 回; bare digits are left alone.
fn fold_digit_kai(s: &str) -> String {
    let s = fold_fullwidth_digits(s);
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '回' {
                let num: String = chars[start..i].iter().collect();
                if let Ok(n) = num.parse::<u32>()
                    && let Some(kanji) = arabic_to_kanji_numeral(n)
                {
                    out.push_str(kanji);
                    out.push('回');
                    i += 1;
                    continue;
                }
            }
            for &c in &chars[start..i] {
                out.push(c);
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Normalize Japanese answer text for forgiving yet accurate grading.
/// Strips whitespace/punctuation, folds katakana→hiragana, lowercases, then
/// maps known grammar-kanji into kana so と思います and とおもいます match.
/// Also folds digit+回 (3回 / ３回) to kanji+回 (三回) so written Japanese digits grade Correct.
pub fn normalize_jp(input: &str) -> String {
    let stripped: String = input
        .trim()
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '。' | '、' | '！' | '？' | '.' | ',' | '!' | '?' | '〜' | '～' | '「' | '」'
                )
        })
        .map(|c| {
            // Convert Katakana to Hiragana for forgiving kana comparison
            let code = c as u32;
            if (0x30A1..=0x30F6).contains(&code) {
                char::from_u32(code - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect::<String>()
        .to_lowercase();
    fold_kanji_to_kana(&fold_digit_kai(&stripped))
}

/// True iff `normalize_jp(answer)` contains no residual CJK kanji (U+4E00–U+9FFF).
pub fn has_kana_equivalent_path(answer: &str) -> bool {
    !normalize_jp(answer)
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

pub fn check_answer(user_input: &str, primary: &str, alts: &[String]) -> Option<String> {
    let norm_in = normalize_jp(user_input);
    if norm_in.is_empty() {
        return None;
    }
    if norm_in == normalize_jp(primary) {
        return Some(primary.to_string());
    }
    for alt in alts {
        if norm_in == normalize_jp(alt) {
            return Some(alt.clone());
        }
    }
    None
}

/// Rich grading outcome supporting Bunpro-style non-penalizing "almost right" shake hints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GradeOutcome {
    Correct {
        matched: String,
    },
    AlmostRight {
        hint: String,
        category: &'static str,
    },
    Incorrect,
}

pub(super) const REGISTER_PAIRS: &[(&str, &str)] = &[
    ("なければなりません", "なければならない"),
    ("なければなりませんでした", "なければならなかった"),
    ("なくてはなりません", "なくてはいけない"),
    ("てはいけません", "てはいけない"),
    ("ではいけません", "ではいけない"),
    ("てはいけませんでした", "てはいけなかった"),
    ("なくてもいいです", "なくてもいい"),
    ("なくてもよかったです", "なくてもよかった"),
    ("てもいいです", "てもいい"),
    ("でもいいです", "でもいい"),
    // Unit 7 plain / explanatory / quoting register pairs
    ("と言っていました", "と言っていた"),
    ("と言いました", "と言った"),
    ("んです", "んだ"),
    ("のです", "のだ"),
    ("なんです", "なんだ"),
    ("ですよ", "だよ"),
    ("ですね", "だね"),
    ("ことができます", "ことができる"),
    ("ことができません", "ことができない"),
    ("ことができました", "ことができた"),
    ("ことができませんでした", "ことができなかった"),
    // Unit 9 でしょう ↔ だろう (probability / soft conjecture)
    ("でしょう", "だろう"),
    ("でしょうね", "だろうね"),
    ("と思います", "と思う"),
    ("と思っています", "と思っている"),
    ("と思いました", "と思った"),
    ("かもしれません", "かもしれない"),
    ("わけではありません", "わけではない"),
    ("わけにはいきません", "わけにはいかない"),
    ("に違いありません", "に違いない"),
    ("にちがいありません", "にちがいない"),
    ("ざるを得ません", "ざるを得ない"),
    ("ざるを得ませんでした", "ざるを得なかった"),
    ("ていました", "ていた"),
    ("ていません", "ていない"),
    ("ています", "ている"),
    ("ています", "てる"),
    ("でいます", "でいる"),
    ("ておきます", "ておく"),
    ("ておきました", "ておいた"),
    ("てしまいます", "てしまう"),
    ("てしまいました", "てしまった"),
    ("でしまいました", "でしまった"),
    ("てみます", "てみる"),
    ("てみました", "てみた"),
    ("てくれます", "てくれる"),
    ("てくれました", "てくれた"),
    ("てくれませんでした", "てくれなかった"),
    ("ようにしています", "ようにしている"),
    ("ようにします", "ようにする"),
    ("ようになりました", "ようになった"),
    ("なくなりました", "なくなった"),
    ("なくなります", "なくなる"),
    ("ことにしました", "ことにした"),
    ("ことにしています", "ことにしている"),
    ("ことにします", "ことにする"),
    ("ことになりました", "ことになった"),
    ("ことになっています", "ことになっている"),
    ("ことになります", "ことになる"),
    ("ことがあります", "ことがある"),
    ("ことがありました", "ことがあった"),
    ("たことがあります", "たことがある"),
    ("たことがありません", "たことがない"),
    ("ことはありません", "ことはない"),
    ("たほうがいいです", "たほうがいい"),
    ("ないほうがいいです", "ないほうがいい"),
    ("つもりです", "つもりだ"),
    ("つもりでした", "つもりだった"),
    // Unit 13 intention / schedule register
    ("予定です", "予定だ"),
    ("予定でした", "予定だった"),
    ("予定があります", "予定がある"),
    ("予定がありました", "予定があった"),
    ("行こうと思います", "行こうと思う"),
    ("行こうと思っています", "行こうと思っている"),
    ("はずです", "はずだ"),
    ("はずでした", "はずだった"),
    ("はずがありません", "はずがない"),
    ("そうです", "そうだ"),
    ("ようです", "ようだ"),
    // Unit 15 evidentials: かも↔かもしれません/かもしれない, みたいです↔みたいだ↔みたい,
    // and らしいです↔らしい are slug-gated in unit15.rs (REGISTER_PAIRS suffix swap
    // leaked into lexical 〜しい adjectives, e.g. あたらしいです ↔ あたらしい).
    ("べきです", "べきだ"),
    ("べきではありません", "べきではない"),
    ("べきでした", "べきだった"),
    ("ということです", "ということだ"),
    ("一方です", "一方だ"),
    ("やすいです", "やすい"),
    ("にくいです", "にくい"),
    ("たいです", "たい"),
    ("たかったです", "たかった"),
    // てほしい / がほしい: ほしい conjugates like an い-adj (です ↔ bare).
    ("ほしいです", "ほしい"),
    ("おかげです", "おかげだ"),
    ("せいです", "せいだ"),
    // Existence verbs (aru-iru): whole-answer / suffix pairs before short catch-alls
    // so ない↔ありません and なかった↔ありませんでした win over ません/ない.
    ("いませんでした", "いなかった"),
    ("ありませんでした", "なかった"),
    ("ありました", "あった"),
    ("あります", "ある"),
    ("います", "いる"),
    ("ありません", "ない"),
    ("じゃなかったです", "じゃなかった"),
    ("ではなかったです", "ではなかった"),
    ("じゃないです", "じゃない"),
    ("ではないです", "ではない"),
    ("くなかったです", "くなかった"),
    ("くないです", "くない"),
    ("かったです", "かった"),
    // Unit 14 part 2: といい / ばいい / たらいい polite↔plain and よい↔いい.
    ("といいんですが", "といいですね"),
    ("といいんですが", "といい"),
    ("といいですね", "といいね"),
    ("といいですね", "といいな"),
    ("といいです", "といい"),
    ("とよいですね", "といいですね"),
    ("とよいです", "といいです"),
    ("とよい", "といい"),
    ("ばいいです", "ばいい"),
    ("ばいいですよ", "ばいいです"),
    ("ればいいです", "ればいい"),
    ("ればいいですよ", "ればいいです"),
    ("ばよいです", "ばいいです"),
    ("ばよい", "ばいい"),
    ("ればよいです", "ればいいです"),
    ("ればよい", "ればいい"),
    ("たらいいでしょうか", "たらいいですか"),
    ("たらいいですか", "たらいい"),
    ("たらいいですか", "たらいいか"),
    ("たらよいですか", "たらいいですか"),
    ("たらよい", "たらいい"),
    // Bare ました↔た removed: suffix swap maps かいました→かいた (買う vs 書く).
    // Verb polite↔plain past uses try_verb_register_transform / mashita_plain_from_stem.
    ("ませんでした", "なかった"),
    ("ません", "ない"),
    ("でした", "だった"),
    ("です", "だ"),
];

pub(super) const TENSE_PAIRS: &[(&str, &str)] = &[
    ("ています", "ていました"),
    ("ている", "ていた"),
    ("てる", "てた"),
    ("なければなりません", "なければなりませんでした"),
    ("なければならない", "なければならなかった"),
    ("なくてもいいです", "なくてもよかったです"),
    ("なくてもいい", "なくてもよかった"),
    ("ことができます", "ことができました"),
    ("ことができる", "ことができた"),
    ("ことができません", "ことができませんでした"),
    ("ことができない", "ことができなかった"),
    ("と思います", "と思いました"),
    ("と思う", "と思った"),
    ("ておきます", "ておきました"),
    ("ておく", "ておいた"),
    ("てしまいます", "てしまいました"),
    ("てしまう", "てしまった"),
    ("てみます", "てみました"),
    ("てみる", "てみた"),
    ("てくれます", "てくれました"),
    ("てくれる", "てくれた"),
    ("ようにします", "ようにしました"),
    ("ようにする", "ようにした"),
    ("ことにします", "ことにしました"),
    ("ことにする", "ことにした"),
    ("ことになります", "ことになりました"),
    ("ことになる", "ことになった"),
    ("ことがあります", "ことがありました"),
    ("ことがある", "ことがあった"),
    ("つもりです", "つもりでした"),
    ("つもりだ", "つもりだった"),
    ("はずです", "はずでした"),
    ("はずだ", "はずだった"),
    ("べきです", "べきでした"),
    ("べきだ", "べきだった"),
    ("ざるを得ない", "ざるを得なかった"),
    ("ざるを得ません", "ざるを得ませんでした"),
    ("たいです", "たかったです"),
    ("たい", "たかった"),
    ("やすい", "やすかった"),
    ("にくい", "にくかった"),
    ("ません", "ませんでした"),
    ("ます", "ました"),
    ("じゃないです", "じゃなかったです"),
    ("ではないです", "ではなかったです"),
    ("じゃない", "じゃなかった"),
    ("ではない", "ではなかった"),
    ("です", "でした"),
    ("だ", "だった"),
];

pub(super) const POLARITY_PAIRS: &[(&str, &str)] = &[
    ("ています", "ていません"),
    ("ている", "ていない"),
    ("ことができます", "ことができません"),
    ("ことができる", "ことができない"),
    ("たことがあります", "たことがありません"),
    ("たことがある", "たことがない"),
    ("たほうがいいです", "ないほうがいいです"),
    ("たほうがいい", "ないほうがいい"),
    ("べきです", "べきではありません"),
    ("べきだ", "べきではない"),
    ("はずです", "はずがありません"),
    ("はずだ", "はずがない"),
    ("てくれました", "てくれませんでした"),
    ("てくれた", "てくれなかった"),
    ("たいです", "たくないです"),
    ("たい", "たくない"),
    ("やすいです", "やすくないです"),
    ("やすい", "やすくない"),
    ("ます", "ません"),
    ("ました", "ませんでした"),
];

const CONFUSABLE_GRAMMAR: &[(&str, &str, &str)] = &[
    (
        "のに",
        "ても",
        "Close contrast family: one is hypothetical ('even if'), the other marks an actual unexpected fact.",
    ),
    (
        "のに",
        "けど",
        "Close contrast family: one is a soft neutral 'but', the other carries stronger surprise.",
    ),
    (
        "のに",
        "にもかかわらず",
        "Close contrast family: check everyday vs heavier/formal unexpected-contrast wording.",
    ),
    (
        "のに",
        "ものの",
        "Close concession family: one is calm/formal, the other carries stronger surprise/contrast.",
    ),
    (
        "ために",
        "ように",
        "Close purpose/result family: one pairs with volitional goals, the other with potential/non-volitional outcomes.",
    ),
    (
        "おかげで",
        "せいで",
        "Opposite cause polarity: one marks positive gratitude, the other blames a negative result.",
    ),
    (
        "から",
        "ので",
        "This sentence wants the same reason meaning, but with a different tone or level of softness.",
    ),
    (
        "たら",
        "ば",
        "Close conditional pair — check conjugation and nuance for this sentence.",
    ),
    (
        "たら",
        "なら",
        "Close conditional pair: one picks up a contextual assumption, the other focuses on completion.",
    ),
    (
        "ば",
        "なら",
        "Close conditional pair — check which assumption/condition shape this sentence needs.",
    ),
    // Note: てはいけない ↔ なくてもいい removed (opposite meanings — hard Incorrect, not synonym).
    (
        "そして",
        "それから",
        "One adds another fact; the other stresses sequence ('after that').",
    ),
    (
        "ことにする",
        "ことになる",
        "Close decision family: personal decision vs external/scheduled decision.",
    ),
    (
        "ことにした",
        "ことになった",
        "Close decision family: 'I decided' vs 'it was decided externally'.",
    ),
    (
        "ことにしました",
        "ことになりました",
        "Close decision family: 'I decided' vs 'it was decided externally'.",
    ),
    (
        "そうだ",
        "ようだ",
        "Close conjecture family: hearsay vs direct sensory impression.",
    ),
    (
        "そうです",
        "ようです",
        "Close conjecture family: hearsay vs direct impression.",
    ),
    (
        "てみる",
        "ておく",
        "Close auxiliary pair: try doing vs do in advance.",
    ),
    (
        "ておく",
        "てしまう",
        "Close auxiliary pair: do in advance vs finish completely / regret.",
    ),
    (
        "について",
        "に対して",
        "Close particle pair: about a topic vs directed toward / in contrast to.",
    ),
    (
        "について",
        "にとって",
        "Close particle pair: about a topic vs from someone's standpoint.",
    ),
    (
        "に対して",
        "にとって",
        "Close particle pair: toward/against vs for someone's perspective.",
    ),
    // Note: bare 前に↔あとで dropped (P2-14) — formation is covered by KNOWN_INCORRECT
    // and stem-aware てから↔たあとで AlmostRight; wrong linker on a cloze is hard Incorrect.
    // わけではない ↔ わけにはいかない: on wake-dewa-nai, Unit 19 structural Incorrect
    // intercepts before this synonym path. Notes must not quote either surface form.
    (
        "わけではない",
        "わけにはいかない",
        "Close わけ family: soft 'it's not that…' vs socially/morally 'cannot afford to…'.",
    ),
    (
        "わけではありません",
        "わけにはいきません",
        "Close わけ family: soft 'it's not that…' vs socially/morally 'cannot afford to…'.",
    ),
    (
        "ばかり",
        "だけ",
        "Close limiter family: 'nothing but / just did' vs a more neutral 'only'.",
    ),
    (
        "うちに",
        "間に",
        "Close time-window pair: one emphasizes acting before a state changes.",
    ),
    (
        "にかかわらず",
        "にもかかわらず",
        "Watch the も: 'despite' and 'regardless of' are different grammar points.",
    ),
    // Unit 8 たことがある / まだ〜ていません: handled by stem-aware / generic
    // checks in grade_answer (not bare CONFUSABLE ends_with — those over-matched).
];

fn matches_any_target(candidate: &str, targets: &[String]) -> bool {
    let norm = normalize_jp(candidate);
    targets.contains(&norm)
}

/// Bare です↔でした / です↔だ / ですよ↔だよ / ですね↔だね must not forgive
/// ungrammatical い-adj attachments like くないでした, 高いだよ, おいしいだね.
/// (きれいでした / 先生だ / 学生だよ remain valid.)
fn is_desu_copula_pair(a: &str, b: &str) -> bool {
    matches!(
        (a, b),
        ("です", "でした")
            | ("でした", "です")
            | ("です", "だ")
            | ("だ", "です")
            | ("ですよ", "だよ")
            | ("だよ", "ですよ")
            | ("ですね", "だね")
            | ("だね", "ですね")
    )
}

/// Trailing non-い-adj words ending in い (particles, nouns, adverbs, な-adj) that
/// must not be mistaken for an い-adjective dictionary form directly (くらい vs 暗い)
/// or via a mid-kana suffix split (あんない → ない, けいたい → いたい, だいたい → いたい).
const NON_I_ADJ_ENDING_IN_I: &[&str] = &[
    "くらい",
    "ぐらい",
    "あんない",
    "けいたい",
    "だいたい",
    "みたい",
    "きれい",
    "綺麗",
    "きらい",
    "嫌い",
    "ゆうめい",
    "有名",
    "とくい",
    "得意",
];

fn prefix_ends_with_i_adj_dict_form(prefix: &str) -> bool {
    let chars: Vec<char> = prefix.chars().collect();
    if chars.last() != Some(&'い') {
        return false;
    }
    // Check longest suffix first:
    // 1. If a suffix is a known non-い-adj word (particle/noun/adverb/な-adj), stop
    //    immediately so we neither match ambiguous kana (くらい) nor split mid-kana
    //    inside a non-い-adj word (あんない → ない, だいたい → いたい, けいたい → いたい).
    // 2. Otherwise match embedded JMdict IAdj (電車のほうが早い, 一番高い, kana たかい,
    //    いちばんたかい, まだいい, verb-negative 〜ない, …).
    for start in 0..chars.len() {
        let suffix: String = chars[start..].iter().collect();
        if NON_I_ADJ_ENDING_IN_I.contains(&suffix.as_str())
            || crate::nlp::is_non_i_adj_word(&suffix)
        {
            return false;
        }
        if crate::nlp::is_i_adjective_dict_form(&suffix) {
            return true;
        }
    }
    false
}

fn desu_copula_swap_blocked(prefix: &str) -> bool {
    if prefix.ends_with("くなかった")
        || prefix.ends_with("かった")
        || prefix.ends_with("くない")
        || prefix.ends_with("じゃない")
        || prefix.ends_with("ではない")
        || prefix.ends_with("ほしい")
    {
        return true;
    }
    // Desiderative たい (食べたい / bare たい), but not auxiliary みたい or
    // non-adjective words ending in たい (けいたい, だいたい, ぜったい).
    let non_desiderative_tai = NON_I_ADJ_ENDING_IN_I.iter().any(|w| prefix.ends_with(w))
        || (0..prefix.chars().count()).any(|start| {
            let suffix: String = prefix.chars().skip(start).collect();
            suffix.ends_with("たい") && crate::nlp::is_non_i_adj_word(&suffix)
        });
    if (prefix == "たい" || prefix.ends_with("たい")) && !non_desiderative_tai {
        return true;
    }
    // Present い-adj dictionary form + でした/だ is ungrammatical (past is 〜かったです).
    // Detect via JMdict IAdj — do NOT treat every trailing い as an い-adj
    // (がくせい / せんせい / とくい / きれい / くらい / あんない must stay tense/register near-misses).
    prefix_ends_with_i_adj_dict_form(prefix)
}

pub(super) fn try_pair_transform(
    norm_in: &str,
    targets: &[String],
    pairs: &[(&str, &str)],
) -> Option<bool> {
    for &(a, b) in pairs {
        let na = normalize_jp(a);
        let nb = normalize_jp(b);
        let block_desu = is_desu_copula_pair(&na, &nb);
        let short_polite_plain = match (na.as_str(), nb.as_str()) {
            ("ません", "ない") | ("ない", "ません") => Some(("ません", "ない")),
            ("ました", "た") | ("た", "ました") => Some(("ました", "た")),
            ("ませんでした", "なかった") | ("なかった", "ませんでした") => {
                Some(("ませんでした", "なかった"))
            }
            _ => None,
        };
        if norm_in == na && targets.contains(&nb) {
            return Some(true); // user gave `a`, target wanted `b`
        }
        if norm_in == nb && targets.contains(&na) {
            return Some(false); // user gave `b`, target wanted `a`
        }
        if let Some(prefix) = norm_in.strip_suffix(&na)
            && !(block_desu && desu_copula_swap_blocked(prefix))
            && !short_polite_plain
                .is_some_and(|(p, pl)| short_register_same_stem_blocked(prefix, p, pl))
        {
            let swapped = format!("{}{}", prefix, nb);
            if matches_any_target(&swapped, targets) {
                return Some(true);
            }
        }
        if let Some(prefix) = norm_in.strip_suffix(&nb)
            && !(block_desu && desu_copula_swap_blocked(prefix))
            && !short_polite_plain
                .is_some_and(|(p, pl)| short_register_same_stem_blocked(prefix, p, pl))
        {
            let swapped = format!("{}{}", prefix, na);
            if matches_any_target(&swapped, targets) {
                return Some(false);
            }
        }
    }
    None
}

fn i_row_to_u(c: char) -> Option<char> {
    match c {
        'い' => Some('う'),
        'き' => Some('く'),
        'ぎ' => Some('ぐ'),
        'し' => Some('す'),
        'ち' => Some('つ'),
        'に' => Some('ぬ'),
        'ひ' => Some('ふ'),
        'び' => Some('ぶ'),
        'み' => Some('む'),
        'り' => Some('る'),
        _ => None,
    }
}

fn i_row_to_a(c: char) -> Option<char> {
    match c {
        'い' => Some('わ'), // う-verbs: 買う → 買わない
        'き' => Some('か'),
        'ぎ' => Some('が'),
        'し' => Some('さ'),
        'ち' => Some('た'),
        'に' => Some('な'),
        'ひ' => Some('は'),
        'び' => Some('ば'),
        'み' => Some('ま'),
        'り' => Some('ら'),
        _ => None,
    }
}

fn u_row_to_i(c: char) -> Option<char> {
    match c {
        'う' => Some('い'),
        'く' => Some('き'),
        'ぐ' => Some('ぎ'),
        'す' => Some('し'),
        'つ' => Some('ち'),
        'ぬ' => Some('に'),
        'ふ' => Some('ひ'),
        'ぶ' => Some('び'),
        'む' => Some('み'),
        'る' => Some('り'),
        _ => None,
    }
}

fn push_unique(out: &mut Vec<String>, s: String) {
    if !s.is_empty() && !out.iter().any(|x| x == &s) {
        out.push(s);
    }
}

fn is_e_row_kana(c: char) -> bool {
    matches!(
        c,
        'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'へ' | 'べ' | 'め' | 'れ'
    )
}

/// Fallback i-row ichidan masu-stems when JMdict miss (kana / less common).
/// 1-char kana `"み"` / `"い"` are matched exactly (or after て/で) — never via
/// unrestricted `ends_with`, or godan 飲み/買い would look ichidan.
const ICHIDAN_I_ROW_STEMS: &[&str] = &[
    "起き", "借り", "浴び", "信じ", "生き", "足り", "落ち", "過ぎ", "閉じ", "降り", "おり", "でき",
    "おき", "かり", "あび", "着", "見", "寝",
];

/// Ichidan masu-stem: e-row, JMdict ichidan (stem+る), or a small i-row allowlist.
/// Not a blanket kanji+i-row rule — ×行きない must stay a hard fail.
fn is_plausible_ichidan_stem(stem: &str) -> bool {
    let Some(last) = stem.chars().last() else {
        return false;
    };
    if is_e_row_kana(last) {
        return true;
    }
    if crate::nlp::is_ichidan_verb_dict(&format!("{stem}る")) {
        return true;
    }
    // Bare / te-form みる・いる (kana); do not `ends_with("み")` on 飲み etc.
    if stem == "み"
        || stem == "い"
        || stem.ends_with("てみ")
        || stem.ends_with("でみ")
        || stem.ends_with("てい")
        || stem.ends_with("でい")
    {
        return true;
    }
    ICHIDAN_I_ROW_STEMS
        .iter()
        .any(|s| stem == *s || stem.ends_with(s))
}

fn is_e_row_godan_dict(dict: &str) -> bool {
    crate::nlp::is_godan_verb_dict(dict)
}

/// Short yes/no register pairs — exact full-answer match only (no suffix swap).
const EXACT_REGISTER_PAIRS: &[(&str, &str)] = &[("はい", "うん"), ("いいえ", "ううん")];

/// Block generic polite↔plain suffix swaps when the polite form canonically maps to a
/// *different* plain (e.g. わけにはいきません → わけにはいかない, not ×いきない;
/// ようになりました → ようになる, not ×ようになりた), or when same-stem ない on a
/// godan masu-stem is a formation error (×行きない).
fn short_register_same_stem_blocked(prefix: &str, polite_end: &str, plain_end: &str) -> bool {
    let polite = format!("{prefix}{polite_end}");
    let same_stem_plain = format!("{prefix}{plain_end}");
    let canon = crate::nlp::normalize_grammar_form(&polite);
    if canon != polite && canon != same_stem_plain {
        return true;
    }
    // Godan i-row masu-stem + ない/なかった is ×行きない, not a register near-miss.
    if matches!(
        (polite_end, plain_end),
        ("ません", "ない") | ("ませんでした", "なかった")
    ) && prefix
        .chars()
        .last()
        .is_some_and(|c| i_row_to_a(c).is_some())
        && !is_plausible_ichidan_stem(prefix)
    {
        return true;
    }
    false
}

#[derive(Clone, Copy)]
enum MasuSuffixKind {
    /// ます → dictionary form only
    Masu,
    /// ません → ない only
    Masen,
    /// ました → た only
    Mashita,
    /// ませんでした → なかった only
    Masendeshita,
}

/// Deterministic plain-past forms for a ます-stem (ました → た).
/// Prefers godan onbin when the stem is a godan i-row; ichidan when `stem+る` is ichidan.
/// Stems ending in い (買い/言い) are treated as godan う → った, not ×stemた.
fn mashita_plain_from_stem(stem: &str) -> Vec<String> {
    let mut out = Vec::new();
    if stem.is_empty() {
        return out;
    }
    // 行く is irregular: 行きました → 行った, never ×行いた.
    if stem.ends_with("行き") {
        let p = stem.trim_end_matches("行き");
        push_unique(&mut out, format!("{p}行った"));
        return out;
    }
    if stem == "いき" {
        push_unique(&mut out, "いった".into());
        return out;
    }
    let chars: Vec<char> = stem.chars().collect();
    let last = *chars.last().unwrap();
    let prefix: String = chars[..chars.len() - 1].iter().collect();
    let dict_ru = format!("{stem}る");
    let ichidan = is_ichidan_ru_verb(&dict_ru);

    match last {
        // き/ぎ: distinguish ichidan (起きる/過ぎる) vs godan (書く/泳ぐ) via lexicon/allowlist;
        // emit both only when genuinely ambiguous (e.g. pure kana おき: 起きる vs 置く).
        'き' => {
            let lex_ichidan =
                crate::nlp::is_ichidan_verb_dict(&dict_ru) || is_plausible_ichidan_stem(stem);
            let lex_godan = crate::nlp::is_godan_verb_dict(&format!("{prefix}く"));
            if lex_ichidan && !lex_godan {
                push_unique(&mut out, format!("{stem}た"));
            } else if lex_godan && !lex_ichidan {
                push_unique(&mut out, format!("{prefix}いた"));
            } else {
                push_unique(&mut out, format!("{prefix}いた"));
                push_unique(&mut out, format!("{stem}た"));
            }
        }
        'ぎ' => {
            let lex_ichidan =
                crate::nlp::is_ichidan_verb_dict(&dict_ru) || is_plausible_ichidan_stem(stem);
            let lex_godan = crate::nlp::is_godan_verb_dict(&format!("{prefix}ぐ"));
            if lex_ichidan && !lex_godan {
                push_unique(&mut out, format!("{stem}た"));
            } else if lex_godan && !lex_ichidan {
                push_unique(&mut out, format!("{prefix}いだ"));
            } else {
                push_unique(&mut out, format!("{prefix}いだ"));
                push_unique(&mut out, format!("{stem}た"));
            }
        }
        'し' => {
            push_unique(&mut out, format!("{prefix}した"));
            push_unique(&mut out, format!("{stem}た"));
        }
        'ち' => push_unique(&mut out, format!("{prefix}った")), // 待つ
        // り: ichidan 借りる vs godan 帰る — mutually exclusive via stem+る class.
        'り' if ichidan => push_unique(&mut out, format!("{stem}た")),
        'り' => push_unique(&mut out, format!("{prefix}った")),
        'い' => {
            // 買う/言う godan う → った. Never ×かいた from かいました.
            if stem == "い" || stem == "居" {
                push_unique(&mut out, format!("{stem}た"));
            } else {
                push_unique(&mut out, format!("{prefix}った"));
            }
        }
        'み' | 'び' | 'に' => {
            let godan_u = match last {
                'み' => 'む',
                'び' => 'ぶ',
                'に' => 'ぬ',
                _ => unreachable!(),
            };
            let lex_ichidan =
                crate::nlp::is_ichidan_verb_dict(&dict_ru) || is_plausible_ichidan_stem(stem);
            let lex_godan = crate::nlp::is_godan_verb_dict(&format!("{prefix}{godan_u}"));
            if lex_ichidan && !lex_godan {
                push_unique(&mut out, format!("{stem}た"));
            } else if lex_godan && !lex_ichidan {
                push_unique(&mut out, format!("{prefix}んだ"));
            } else {
                push_unique(&mut out, format!("{prefix}んだ"));
                push_unique(&mut out, format!("{stem}た"));
            }
        }
        _ => {
            // 食べ/見/出/… ichidan (or non-i-row stem)
            push_unique(&mut out, format!("{stem}た"));
        }
    }
    out
}

/// Plain-form candidates from a polite ます-family verb, matched to the stripped suffix.
fn plain_candidates_from_masu_stem(stem: &str, kind: MasuSuffixKind) -> Vec<String> {
    let mut out = Vec::new();
    if stem.is_empty() {
        return out;
    }

    // Irregulars: bare する / 来る, and compounds (勉強し→勉強する, 持ってき→持ってくる).
    // Skip when `{p}す` is godan (話す): ×話しなかった must not be a register candidate.
    if let Some(p) = stem.strip_suffix('し') {
        let godan_su = !p.is_empty() && crate::nlp::is_godan_verb_dict(&format!("{p}す"));
        if !godan_su {
            match kind {
                MasuSuffixKind::Masu => push_unique(&mut out, format!("{p}する")),
                MasuSuffixKind::Masen => push_unique(&mut out, format!("{p}しない")),
                MasuSuffixKind::Mashita => push_unique(&mut out, format!("{p}した")),
                MasuSuffixKind::Masendeshita => push_unique(&mut out, format!("{p}しなかった")),
            }
            if p.is_empty() {
                return out;
            }
            // Non-empty suru-noun: also try godan す below if any.
        }
    }
    // て/で-form + き (持ってき / 出てき), not bare で+き (できる).
    let kuru_compound = stem.ends_with('来')
        || (stem.ends_with('き')
            && stem.strip_suffix('き').is_some_and(|p| {
                (p.ends_with('て') || p.ends_with('で')) && p.chars().count() > 1
            }));
    if stem == "き" || stem == "来" || kuru_compound {
        let p = if stem.ends_with('来') {
            stem.strip_suffix('来').unwrap_or("").to_string()
        } else {
            stem.strip_suffix('き').unwrap_or("").to_string()
        };
        match kind {
            MasuSuffixKind::Masu => {
                push_unique(&mut out, format!("{p}くる"));
                push_unique(&mut out, format!("{p}来る"));
            }
            MasuSuffixKind::Masen => {
                push_unique(&mut out, format!("{p}こない"));
                push_unique(&mut out, format!("{p}来ない"));
            }
            MasuSuffixKind::Mashita => {
                push_unique(&mut out, format!("{p}きた"));
                push_unique(&mut out, format!("{p}来た"));
            }
            MasuSuffixKind::Masendeshita => {
                push_unique(&mut out, format!("{p}こなかった"));
                push_unique(&mut out, format!("{p}来なかった"));
            }
        }
        if p.is_empty() || kuru_compound {
            return out;
        }
    }

    let chars: Vec<char> = stem.chars().collect();
    let last = *chars.last().unwrap();
    let prefix: String = chars[..chars.len() - 1].iter().collect();

    // 行く exception
    if stem.ends_with("行き") || stem == "いき" {
        let p = if stem == "いき" {
            String::new()
        } else {
            stem.trim_end_matches("行き").to_string()
        };
        match kind {
            MasuSuffixKind::Masu => {
                push_unique(&mut out, format!("{p}行く"));
                push_unique(&mut out, format!("{p}いく"));
            }
            MasuSuffixKind::Masen => {
                push_unique(&mut out, format!("{p}行かない"));
                push_unique(&mut out, format!("{p}いかない"));
            }
            MasuSuffixKind::Mashita => {
                push_unique(&mut out, format!("{p}行った"));
                push_unique(&mut out, format!("{p}いった"));
            }
            MasuSuffixKind::Masendeshita => {
                push_unique(&mut out, format!("{p}行かなかった"));
                push_unique(&mut out, format!("{p}いかなかった"));
            }
        }
    }

    match kind {
        MasuSuffixKind::Masu => {
            if is_plausible_ichidan_stem(stem) {
                push_unique(&mut out, format!("{stem}る"));
            }
            if let Some(u) = i_row_to_u(last) {
                // ×てくれります / ×食べります: e-row + り is an ichidan stem insertion, not godan.
                // Keep godan for e-row godan verbs (かえる→かえります).
                let ichidan_ri_insertion = last == 'り'
                    && stem.chars().rev().nth(1).is_some_and(is_e_row_kana)
                    && !is_e_row_godan_dict(&format!("{prefix}{u}"));
                if !ichidan_ri_insertion {
                    push_unique(&mut out, format!("{prefix}{u}"));
                }
            }
        }
        MasuSuffixKind::Masen => {
            if is_plausible_ichidan_stem(stem) {
                push_unique(&mut out, format!("{stem}ない"));
            }
            if let Some(a) = i_row_to_a(last) {
                push_unique(&mut out, format!("{prefix}{a}ない"));
            }
        }
        MasuSuffixKind::Mashita => {
            // Same-verb only: do not emit every onbin guess. Godan i-row uses
            // sound-change past; ichidan uses stem+た. Masu stems ending in い
            // (買い/言い) are godan う — never emit ×かいた from かいました.
            for plain in mashita_plain_from_stem(stem) {
                push_unique(&mut out, plain);
            }
        }
        MasuSuffixKind::Masendeshita => {
            if is_plausible_ichidan_stem(stem) {
                push_unique(&mut out, format!("{stem}なかった"));
            }
            if let Some(a) = i_row_to_a(last) {
                push_unique(&mut out, format!("{prefix}{a}なかった"));
            }
        }
    }
    out
}

fn polite_verb_plain_candidates(norm_in: &str) -> Option<Vec<String>> {
    let (stem, kind) = if let Some(s) = norm_in.strip_suffix("ませんでした") {
        (s, MasuSuffixKind::Masendeshita)
    } else if let Some(s) = norm_in.strip_suffix("ました") {
        (s, MasuSuffixKind::Mashita)
    } else if let Some(s) = norm_in.strip_suffix("ません") {
        (s, MasuSuffixKind::Masen)
    } else {
        (norm_in.strip_suffix("ます")?, MasuSuffixKind::Masu)
    };
    if stem.is_empty() {
        return None;
    }
    Some(plain_candidates_from_masu_stem(stem, kind))
}

fn plain_verb_polite_candidates(norm_in: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();

    // Irregulars / fixed (bare and compound する / 来る).
    // Godan す (話す): ×話しなかった / ×話しない are formation errors, not する compounds.
    let godan_su_prefix =
        |p: &str| !p.is_empty() && crate::nlp::is_godan_verb_dict(&format!("{p}す"));
    if let Some(p) = norm_in.strip_suffix("しなかった")
        && !godan_su_prefix(p)
    {
        push_unique(&mut out, format!("{p}しませんでした"));
        return Some(out);
    }
    if let Some(p) = norm_in.strip_suffix("しない")
        && !godan_su_prefix(p)
    {
        push_unique(&mut out, format!("{p}しません"));
        return Some(out);
    }
    if let Some(p) = norm_in.strip_suffix("する") {
        push_unique(&mut out, format!("{p}します"));
        return Some(out);
    }
    if let Some(p) = norm_in.strip_suffix("した")
        && !p.ends_with('ま')
        && !p.ends_with('で')
    {
        // Bare/compound した → しました (skip ました/でした, handled elsewhere).
        // 話した is correct godan past and maps to 話しました here (話+した).
        push_unique(&mut out, format!("{p}しました"));
        return Some(out);
    }
    // て/で-form + 来る (持ってくる); bare で is not a te-form (できる ≠ で+来る).
    let te_kuru = |p: &str| {
        p.is_empty() || ((p.ends_with('て') || p.ends_with('で')) && p.chars().count() > 1)
    };
    if let Some(p) = norm_in
        .strip_suffix("こなかった")
        .or_else(|| norm_in.strip_suffix("来なかった"))
        && te_kuru(p)
    {
        push_unique(&mut out, format!("{p}きませんでした"));
        push_unique(&mut out, format!("{p}来ませんでした"));
        return Some(out);
    }
    if let Some(p) = norm_in
        .strip_suffix("こない")
        .or_else(|| norm_in.strip_suffix("来ない"))
        && te_kuru(p)
    {
        push_unique(&mut out, format!("{p}きません"));
        push_unique(&mut out, format!("{p}来ません"));
        return Some(out);
    }
    if let Some(p) = norm_in
        .strip_suffix("くる")
        .or_else(|| norm_in.strip_suffix("来る"))
        && te_kuru(p)
    {
        push_unique(&mut out, format!("{p}きます"));
        push_unique(&mut out, format!("{p}来ます"));
        return Some(out);
    }
    if let Some(p) = norm_in
        .strip_suffix("きた")
        .or_else(|| norm_in.strip_suffix("来た"))
        && te_kuru(p)
    {
        push_unique(&mut out, format!("{p}きました"));
        push_unique(&mut out, format!("{p}来ました"));
        return Some(out);
    }
    match norm_in {
        // Kept for clarity; compounds handled above.
        "こなかった" | "来なかった" => {
            push_unique(&mut out, "きませんでした".into());
            push_unique(&mut out, "来ませんでした".into());
            return Some(out);
        }
        // ある → plain negative is ない / なかった, never ×あらない / ×あらなかった.
        "あらない" | "あらなかった" => return None,
        "行く" | "いく" => {
            push_unique(&mut out, "行きます".into());
            push_unique(&mut out, "いきます".into());
            return Some(out);
        }
        "行かない" | "いかない" => {
            push_unique(&mut out, "行きません".into());
            push_unique(&mut out, "いきません".into());
            return Some(out);
        }
        "行った" | "いった" => {
            push_unique(&mut out, "行きました".into());
            push_unique(&mut out, "いきました".into());
            return Some(out);
        }
        "行かなかった" | "いかなかった" => {
            push_unique(&mut out, "行きませんでした".into());
            push_unique(&mut out, "いきませんでした".into());
            return Some(out);
        }
        _ => {}
    }

    if let Some(stem) = norm_in.strip_suffix("なかった") {
        // Godan a-row + なかった → i-row stem + ませんでした
        let chars: Vec<char> = stem.chars().collect();
        if let Some(&last) = chars.last() {
            let prefix: String = chars[..chars.len() - 1].iter().collect();
            // Map a-row back toward i-row stem (わ→い for う-verbs)
            let i_guess = match last {
                'わ' => Some('い'),
                'か' => Some('き'),
                'が' => Some('ぎ'),
                'さ' => Some('し'),
                'た' => Some('ち'),
                'な' => Some('に'),
                'は' => Some('ひ'),
                'ば' => Some('び'),
                'ま' => Some('み'),
                'ら' => Some('り'),
                _ => None,
            };
            if let Some(i) = i_guess {
                push_unique(&mut out, format!("{prefix}{i}ませんでした"));
            }
            if is_plausible_ichidan_stem(stem) {
                push_unique(&mut out, format!("{stem}ませんでした"));
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }

    if let Some(stem) = norm_in.strip_suffix("ない") {
        let chars: Vec<char> = stem.chars().collect();
        if let Some(&last) = chars.last() {
            let prefix: String = chars[..chars.len() - 1].iter().collect();
            let i_guess = match last {
                'わ' => Some('い'),
                'か' => Some('き'),
                'が' => Some('ぎ'),
                'さ' => Some('し'),
                'た' => Some('ち'),
                'な' => Some('に'),
                'は' => Some('ひ'),
                'ば' => Some('び'),
                'ま' => Some('み'),
                'ら' => Some('り'),
                _ => None,
            };
            if let Some(i) = i_guess {
                push_unique(&mut out, format!("{prefix}{i}ません"));
            }
            if is_plausible_ichidan_stem(stem) {
                push_unique(&mut out, format!("{stem}ません"));
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }

    // Past た/だ → ました (godan onbin reverse is lossy; try common reconstructions)
    if let Some(stem) = norm_in.strip_suffix("った") {
        if !stem.is_empty() {
            push_unique(&mut out, format!("{stem}いました")); // 買う→買い
            push_unique(&mut out, format!("{stem}ちました")); // 待つ→待ち
            push_unique(&mut out, format!("{stem}りました")); // 帰る→帰り
        }
    } else if let Some(stem) = norm_in.strip_suffix("んだ") {
        if !stem.is_empty() {
            push_unique(&mut out, format!("{stem}みました"));
            push_unique(&mut out, format!("{stem}びました"));
            push_unique(&mut out, format!("{stem}にました"));
        }
    } else if let Some(stem) = norm_in.strip_suffix("いだ") {
        if !stem.is_empty() {
            push_unique(&mut out, format!("{stem}ぎました"));
        }
    } else if let Some(stem) = norm_in.strip_suffix("いた") {
        // Skip empty stem (いた≠来ました) and 〜ていた / ×行いた / ×いいた.
        if !stem.is_empty()
            && !stem.ends_with('て')
            && !stem.ends_with('で')
            && stem != "行"
            && stem != "い"
        {
            push_unique(&mut out, format!("{stem}きました"));
        }
    } else if let Some(stem) = norm_in.strip_suffix('た')
        && is_plausible_ichidan_stem(stem)
    {
        push_unique(&mut out, format!("{stem}ました"));
    }

    // Dictionary form → ます
    let chars: Vec<char> = norm_in.chars().collect();
    if let Some(&last) = chars.last() {
        let prefix: String = chars[..chars.len() - 1].iter().collect();
        if let Some(i) = u_row_to_i(last) {
            // Ichidan …eる → …eます only; do not also emit …eります (×てくれります).
            // E-row godan (かえる) still needs …ります.
            let skip_godan_ri = last == 'る'
                && prefix.chars().last().is_some_and(is_e_row_kana)
                && !is_e_row_godan_dict(norm_in);
            if !skip_godan_ri {
                push_unique(&mut out, format!("{prefix}{i}ます"));
            }
        }
        if last == 'る' && is_plausible_ichidan_stem(&prefix) {
            push_unique(&mut out, format!("{prefix}ます"));
        }
    }

    if out.is_empty() { None } else { Some(out) }
}

/// True when polite `ました` form `polite` and plain past `plain` are the same verb
/// under mashita_plain_from_stem (blocks lossy った → 借りました for 買った).
fn mashita_register_same_verb(polite: &str, plain: &str) -> bool {
    let Some(stem) = polite.strip_suffix("ました") else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    mashita_plain_from_stem(stem).iter().any(|p| p == plain)
}

/// Godan/ichidan/irregular polite↔plain register near-miss (after REGISTER_PAIRS).
pub(super) fn try_verb_register_transform(norm_in: &str, targets: &[String]) -> Option<bool> {
    // Polite → plain: candidates from polite_verb_plain_candidates are already
    // stem-class aware (including 行く).
    if let Some(cands) = polite_verb_plain_candidates(norm_in)
        && cands.iter().any(|c| matches_any_target(c, targets))
    {
        return Some(true);
    }
    // Plain → polite: onbin reverse is lossy (かった → かりました), so require
    // the polite target to conjugate back to the user's plain form.
    if let Some(cands) = plain_verb_polite_candidates(norm_in) {
        for c in &cands {
            if matches_any_target(c, targets) {
                if c.ends_with("ました") && !mashita_register_same_verb(c, norm_in) {
                    continue;
                }
                return Some(false);
            }
        }
    }
    None
}

fn levenshtein_chars(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

fn is_particle_morpheme(c: char) -> bool {
    PARTICLE_MORPHEMES.contains(&c)
}

/// Characters involved in a single Levenshtein edit (substitution → both chars;
/// insert/delete → the one inserted/deleted char). `None` if not distance-1.
fn distance1_edit_chars(a: &str, b: &str) -> Option<Vec<char>> {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let (al, bl) = (av.len(), bv.len());

    if al == bl {
        let mut diffs = Vec::new();
        for i in 0..al {
            if av[i] != bv[i] {
                diffs.push(av[i]);
                diffs.push(bv[i]);
            }
        }
        return if diffs.len() == 2 { Some(diffs) } else { None };
    }

    // Ensure `shorter`/`longer` so we only handle insertion into the shorter.
    let (shorter, longer) = if al + 1 == bl {
        (&av, &bv)
    } else if bl + 1 == al {
        (&bv, &av)
    } else {
        return None;
    };

    let mut i = 0;
    let mut j = 0;
    let mut inserted: Option<char> = None;
    while i < shorter.len() && j < longer.len() {
        if shorter[i] == longer[j] {
            i += 1;
            j += 1;
        } else if inserted.is_none() {
            inserted = Some(longer[j]);
            j += 1;
        } else {
            return None;
        }
    }
    if j < longer.len() {
        if inserted.is_some() {
            return None;
        }
        inserted = Some(longer[j]);
    }
    inserted.map(|c| vec![c])
}

fn curriculum_accepted_forms() -> &'static HashSet<String> {
    static FORMS: OnceLock<HashSet<String>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let mut set = HashSet::new();
        for g in crate::seed_data_extra::all_seed_grammar() {
            for pat in g.match_patterns {
                let n = normalize_jp(pat);
                if !n.is_empty() {
                    set.insert(n);
                }
            }
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let n = normalize_jp(s.answer);
                if !n.is_empty() {
                    set.insert(n);
                }
                for alt in s.alt_answers {
                    let n = normalize_jp(alt);
                    if !n.is_empty() {
                        set.insert(n);
                    }
                }
            }
        }
        set
    })
}

fn is_other_curriculum_form(norm_in: &str, targets: &[String]) -> bool {
    if targets.iter().any(|t| t == norm_in) {
        return false;
    }
    curriculum_accepted_forms().contains(norm_in)
}

fn is_restricted_typo(norm_in: &str, target: &str) -> bool {
    let Some(edit_chars) = distance1_edit_chars(norm_in, target) else {
        return true; // not a clean distance-1 edit → treat as restricted
    };
    edit_chars.iter().any(|&c| is_particle_morpheme(c))
}

/// Polite endings checked longest-first so ませんでした / ましょうか win over shorter tails.
const POLITE_ENDINGS: &[&str] = &[
    "ませんでした",
    "ましょうか",
    "ませんか",
    "ましょう",
    "ますか",
    "ません",
    "ました",
    "ます",
];

/// Dictionary-form u-row kana that learners sometimes leave on before a polite ending
/// (食べるます, 読むます, 行くません, 帰るませんでした, 買うます).
const DICT_FORM_U_ROW: &[char] = &['る', 'む', 'く', 'う', 'す', 'ぐ', 'ぶ', 'ぬ', 'つ'];

fn strip_polite_ending(s: &str) -> Option<(&str, &str)> {
    for ending in POLITE_ENDINGS {
        if let Some(stem) = s.strip_suffix(ending) {
            // Require a non-empty stem so bare ます/ません are not treated as conjugated.
            if !stem.is_empty() {
                return Some((stem, *ending));
            }
        }
    }
    None
}

/// て-form / てください / てから / ている tails checked longest-first (て and で twins).
const TE_FORM_TAILS: &[&str] = &[
    "ていませんでした",
    "でいませんでした",
    "ていました",
    "でいました",
    "ていません",
    "でいません",
    "ています",
    "でいます",
    "てはいけません",
    "ではいけません",
    "でもいいです",
    "てもいいです",
    "てください",
    "でください",
    "てから",
    "でから",
    "て",
    "で",
];

fn strip_te_form_tail(s: &str) -> Option<(&str, &str)> {
    for ending in TE_FORM_TAILS {
        if let Some(stem) = s.strip_suffix(ending)
            && !stem.is_empty()
        {
            return Some((stem, *ending));
        }
    }
    None
}

/// Fixed non-verb endings that look like て/で tails but are not verb て-forms.
/// Matched as whole answers (optionally with a leading の) — never via bare
/// `ends_with`, so real te-forms like 落として stay guarded.
const TE_BOUNDARY_NON_VERB_EXPRESSIONS: &[&str] = &[
    "について",
    "にとって",
    "によって",
    "にたいして",
    "に対して",
    "にくらべて",
    "に比べて",
    "につれて",
    "として",
    "あとで",
    "おかげで",
    "せいで",
    "ので",
    "なかで",
    "中で",
    "そして",
];

fn is_te_boundary_non_verb_expression(target: &str) -> bool {
    TE_BOUNDARY_NON_VERB_EXPRESSIONS.iter().any(|s| {
        let n = normalize_jp(s);
        target == n || target.strip_prefix('の') == Some(n.as_str())
    })
}

/// Voiced/semi-voiced (dakuten/handakuten) kana pairs. Used so fixed-expression typo
/// grace only covers slips like と↔ど / か↔が, not arbitrary particle swaps (に↔を).
fn is_dakuten_or_handakuten_pair(a: char, b: char) -> bool {
    const PAIRS: &[[char; 2]] = &[
        ['か', 'が'],
        ['き', 'ぎ'],
        ['く', 'ぐ'],
        ['け', 'げ'],
        ['こ', 'ご'],
        ['さ', 'ざ'],
        ['し', 'じ'],
        ['す', 'ず'],
        ['せ', 'ぜ'],
        ['そ', 'ぞ'],
        ['た', 'だ'],
        ['ち', 'ぢ'],
        ['つ', 'づ'],
        ['て', 'で'],
        ['と', 'ど'],
        ['は', 'ば'],
        ['は', 'ぱ'],
        ['ば', 'ぱ'],
        ['ひ', 'び'],
        ['ひ', 'ぴ'],
        ['び', 'ぴ'],
        ['ふ', 'ぶ'],
        ['ふ', 'ぷ'],
        ['ぶ', 'ぷ'],
        ['へ', 'べ'],
        ['へ', 'ぺ'],
        ['べ', 'ぺ'],
        ['ほ', 'ぼ'],
        ['ほ', 'ぽ'],
        ['ぼ', 'ぽ'],
    ];
    PAIRS
        .iter()
        .any(|p| (p[0] == a && p[1] == b) || (p[0] == b && p[1] == a))
}

/// True when `norm_in` is a dakuten/handakuten slip inside a fixed non-verb て/で
/// expression that does not change the expression's final て/で (so あどで→あとで
/// is a typo, but あとに→あとで and をついて→について stay Incorrect).
fn is_fixed_expression_internal_typo(norm_in: &str, target: &str) -> bool {
    if !is_te_boundary_non_verb_expression(target) {
        return false;
    }
    let Some(last) = target.chars().last() else {
        return false;
    };
    match distance1_edit_chars(norm_in, target) {
        Some(chars) if chars.contains(&last) => false,
        Some(chars) if chars.len() == 2 => is_dakuten_or_handakuten_pair(chars[0], chars[1]),
        _ => false,
    }
}

/// True when `norm_in` looks like a て-form sound-change / stem-boundary mistake against
/// `target`: shared て-family tail, and either (a) a single edit touching the last 2 kana
/// of the verb chunk before the tail, or (b) a leftover godan dictionary u-row ending
/// before て/で (書くて, 飲むて) while the target uses the proper て-form stem.
fn is_te_form_boundary_error(norm_in: &str, target: &str) -> bool {
    if is_te_boundary_non_verb_expression(target) {
        return false;
    }
    let Some((stem_t, ending)) = strip_te_form_tail(target) else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix(ending) else {
        return false;
    };
    if stem_i.is_empty() || stem_i == stem_t {
        return false;
    }

    let in_chars: Vec<char> = stem_i.chars().collect();
    let t_chars: Vec<char> = stem_t.chars().collect();

    // Dictionary-form leftover before て/で: 書くて, 飲むて, 待つて, …
    if (ending.starts_with('て') || ending.starts_with('で'))
        && let Some(&last_in) = in_chars.last()
        && DICT_FORM_U_ROW.contains(&last_in)
    {
        let target_ends_u = t_chars
            .last()
            .map(|c| DICT_FORM_U_ROW.contains(c))
            .unwrap_or(false);
        if !target_ends_u {
            return true;
        }
    }

    if levenshtein_chars(stem_i, stem_t) != 1 {
        return false;
    }

    // 1-char edit must touch the last 2 kana before the て-tail.
    if in_chars.len() == t_chars.len() {
        let n = in_chars.len();
        if n == 0 {
            return false;
        }
        let mut diff_at = None;
        for i in 0..n {
            if in_chars[i] != t_chars[i] {
                if diff_at.is_some() {
                    return false;
                }
                diff_at = Some(i);
            }
        }
        return diff_at.map(|i| i >= n.saturating_sub(2)).unwrap_or(false);
    }
    if in_chars.len() == t_chars.len() + 1 {
        // Insertion at/near the て boundary (…っ before て, or extra stem kana).
        if stem_i.starts_with(stem_t) {
            return true;
        }
        // Insertion of the second-to-last stem kana (prefix + inserted + shared last).
        if t_chars.is_empty() {
            return false;
        }
        let last_t = *t_chars.last().unwrap();
        let Some(&last_i) = in_chars.last() else {
            return false;
        };
        if last_i != last_t {
            return false;
        }
        let in_prefix: String = in_chars[..in_chars.len() - 1].iter().collect();
        let t_prefix: String = t_chars[..t_chars.len() - 1].iter().collect();
        return in_prefix.starts_with(&t_prefix) || t_prefix.starts_with(&in_prefix);
    }
    if t_chars.len() == in_chars.len() + 1 {
        // Deletion at/near the て boundary (待て vs 待って → 待 vs 待っ).
        if stem_t.starts_with(stem_i) {
            return true;
        }
        if in_chars.is_empty() {
            return false;
        }
        let last_i = *in_chars.last().unwrap();
        let Some(&last_t) = t_chars.last() else {
            return false;
        };
        if last_i != last_t {
            return false;
        }
        let in_prefix: String = in_chars[..in_chars.len() - 1].iter().collect();
        let t_prefix: String = t_chars[..t_chars.len() - 1].iter().collect();
        return t_prefix.starts_with(&in_prefix) || in_prefix.starts_with(&t_prefix);
    }
    false
}

/// True when `norm_in` looks like a masu-form stem/formation mistake against `target`:
/// same polite ending, and either (a) a single edit touching only the last stem character,
/// or (b) the answer stem ends in a dictionary-form u-row kana while the target's does not.
/// Edits earlier in the stem are left for normal typo handling.
fn is_masu_stem_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, ending)) = strip_polite_ending(target) else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix(ending) else {
        return false;
    };
    if stem_i.is_empty() || stem_i == stem_t {
        return false;
    }

    let in_chars: Vec<char> = stem_i.chars().collect();
    let t_chars: Vec<char> = stem_t.chars().collect();

    // Dictionary-form leftover: …るます / …むます / …くません / …うます / …
    if let Some(&last_in) = in_chars.last()
        && DICT_FORM_U_ROW.contains(&last_in)
    {
        let target_ends_u = t_chars
            .last()
            .map(|c| DICT_FORM_U_ROW.contains(c))
            .unwrap_or(false);
        if !target_ends_u {
            return true;
        }
    }

    // Only a 1-char edit at the stem/ending boundary (not earlier in the stem).
    if levenshtein_chars(stem_i, stem_t) != 1 {
        return false;
    }

    if in_chars.len() == t_chars.len() {
        // Substitution of the last stem character only (帰え vs 帰り, す vs し).
        let n = in_chars.len();
        return n > 0 && in_chars[..n - 1] == t_chars[..n - 1] && in_chars[n - 1] != t_chars[n - 1];
    }
    if in_chars.len() == t_chars.len() + 1 {
        // Insertion right before the polite ending (食べり vs 食べ).
        return stem_i.starts_with(stem_t);
    }
    if t_chars.len() == in_chars.len() + 1 {
        // Deletion of the last stem character (読 vs 読み, 買 vs 買い, 行 vs 行き).
        return stem_t.starts_with(stem_i);
    }
    false
}

/// Plain-form endings used by Unit 7 conjugation cards (longest first).
const PLAIN_FORM_ENDINGS: &[&str] = &[
    "ないでください",
    "なかった",
    "かった",
    "ない",
    "った",
    "んだ",
    "いだ",
    "いた",
    "した",
    "た",
    "だ",
];

fn strip_plain_form_ending(s: &str) -> Option<(&str, &str)> {
    for &ending in PLAIN_FORM_ENDINGS {
        if let Some(stem) = s.strip_suffix(ending) {
            return Some((stem, ending));
        }
    }
    None
}

/// True when `norm_in` shares a plain ending with `target` but differs by a 1-char
/// stem-boundary edit (×撮りないでください, ×書きた, ×食べらない, ×高いない, …).
fn is_plain_form_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, ending)) = strip_plain_form_ending(target) else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix(ending) else {
        return false;
    };
    if stem_i == stem_t {
        return false;
    }
    // Phrase answers (買った本): require the shared tail after the verb ending.
    // Already handled when ending strips cleanly from both.

    let in_chars: Vec<char> = stem_i.chars().collect();
    let t_chars: Vec<char> = stem_t.chars().collect();
    if levenshtein_chars(stem_i, stem_t) != 1 {
        return false;
    }
    if in_chars.len() == t_chars.len() {
        let n = in_chars.len();
        return n > 0 && in_chars[..n - 1] == t_chars[..n - 1] && in_chars[n - 1] != t_chars[n - 1];
    }
    if in_chars.len() == t_chars.len() + 1 {
        if !stem_i.starts_with(stem_t) {
            return false;
        }
        // Full てい/でい vs casual contraction (食べていた vs 食べてた).
        if stem_i.ends_with("てい") || stem_i.ends_with("でい") {
            return false;
        }
        return true;
    }
    if t_chars.len() == in_chars.len() + 1 {
        if !stem_t.starts_with(stem_i) {
            return false;
        }
        // Casual ていない→てない / ていた→てた: only missing the い of てい/でい.
        if stem_t.ends_with("てい") || stem_t.ends_with("でい") {
            return false;
        }
        return true;
    }
    false
}

/// Purpose-motion verbs after に (longest first so いき wins over き, かえり over shorter tails).
const PURPOSE_MOTIONS: &[&str] = &["帰り", "かえり", "行き", "いき", "来", "き"];

/// If `stem` ends with に + purpose motion, return the purpose verb chunk before に.
fn purpose_ni_verb_chunk(stem: &str) -> Option<&str> {
    for &motion in PURPOSE_MOTIONS {
        if let Some(before_motion) = stem.strip_suffix(motion)
            && let Some(chunk) = before_motion.strip_suffix("に")
            && !chunk.is_empty()
        {
            return Some(chunk);
        }
    }
    None
}

/// True when `norm_in` keeps a dictionary-form u-row ending on the purpose verb before
/// に+motion (×食べるに行きます, ×かうに来ます) while `target` uses the masu stem,
/// or when the purpose chunks differ by a 1-char stem-boundary edit (×買に来ます).
/// Needed because mixed alts like 食べにいきます make those wrong forms Levenshtein-1
/// from an accepted target, and the masu stem-boundary guard only watches the polite tail.
fn is_purpose_ni_dict_form_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, ending)) = strip_polite_ending(target) else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix(ending) else {
        return false;
    };
    let Some(chunk_t) = purpose_ni_verb_chunk(stem_t) else {
        return false;
    };
    let Some(chunk_i) = purpose_ni_verb_chunk(stem_i) else {
        return false;
    };

    let in_ends_dict = chunk_i
        .chars()
        .last()
        .map(|c| DICT_FORM_U_ROW.contains(&c))
        .unwrap_or(false);
    if in_ends_dict {
        let target_ends_dict = chunk_t
            .chars()
            .last()
            .map(|c| DICT_FORM_U_ROW.contains(&c))
            .unwrap_or(false);
        if !target_ends_dict {
            return true;
        }
    }

    // Same 1-char stem-boundary logic as is_masu_stem_boundary_error, on the
    // purpose verb chunk (買 vs 買い, 会 vs 会い).
    if chunk_i == chunk_t {
        return false;
    }
    let in_chars: Vec<char> = chunk_i.chars().collect();
    let t_chars: Vec<char> = chunk_t.chars().collect();
    if levenshtein_chars(chunk_i, chunk_t) != 1 {
        return false;
    }
    if in_chars.len() == t_chars.len() {
        let n = in_chars.len();
        return n > 0 && in_chars[..n - 1] == t_chars[..n - 1] && in_chars[n - 1] != t_chars[n - 1];
    }
    if in_chars.len() == t_chars.len() + 1 {
        return chunk_i.starts_with(chunk_t);
    }
    if t_chars.len() == in_chars.len() + 1 {
        return chunk_t.starts_with(chunk_i);
    }
    false
}

const KNOWN_INCORRECT_JSON: &str = include_str!("../content/known_incorrect.json");

#[derive(serde::Deserialize)]
struct KnownIncorrectFile {
    groups: Vec<KnownIncorrectGroup>,
}
#[derive(serde::Deserialize)]
struct KnownIncorrectGroup {
    #[allow(dead_code)]
    label: String,
    #[allow(dead_code)]
    #[serde(default)]
    note: Option<String>,
    pairs: Vec<KnownIncorrectPair>,
}
#[derive(serde::Deserialize)]
struct KnownIncorrectPair {
    wrong: String,
    correct: String,
    #[allow(dead_code)]
    #[serde(default)]
    note: Option<String>,
}

/// Known wrong readings/forms that must grade Incorrect (never typo forgiveness).
/// Source of truth: `content/known_incorrect.json`. Stored pre-normalized via `normalize_jp`.
static KNOWN_INCORRECT: OnceLock<Vec<(String, String)>> = OnceLock::new();

fn parse_known_incorrect(json: &str) -> anyhow::Result<Vec<(String, String)>> {
    let file: KnownIncorrectFile =
        serde_json::from_str(json).map_err(|e| anyhow::anyhow!("known_incorrect.json: {e}"))?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for group in file.groups {
        for p in group.pairs {
            let w = normalize_jp(&p.wrong);
            let c = normalize_jp(&p.correct);
            if w.is_empty() || c.is_empty() {
                anyhow::bail!(
                    "known_incorrect.json: empty form in pair ({:?}, {:?})",
                    p.wrong,
                    p.correct
                );
            }
            if w == c {
                anyhow::bail!(
                    "known_incorrect.json: wrong == correct after normalization: {:?}",
                    p.wrong
                );
            }
            if !seen.insert((w.clone(), c.clone())) {
                anyhow::bail!(
                    "known_incorrect.json: duplicate pair ({:?}, {:?})",
                    p.wrong,
                    p.correct
                );
            }
            out.push((w, c));
        }
    }
    Ok(out)
}

/// Parse + validate at startup so a bad file fails boot, not a review.
pub fn init_known_incorrect() -> anyhow::Result<()> {
    if KNOWN_INCORRECT.get().is_none() {
        let pairs = parse_known_incorrect(KNOWN_INCORRECT_JSON)?;
        let _ = KNOWN_INCORRECT.set(pairs);
    }
    Ok(())
}

pub(super) fn known_incorrect_pairs() -> &'static [(String, String)] {
    KNOWN_INCORRECT.get_or_init(|| {
        parse_known_incorrect(KNOWN_INCORRECT_JSON)
            .expect("known_incorrect.json validated at startup via init_known_incorrect")
    })
}

// Note: じっぷん is a valid alternate of じゅっぷん — do not list it as incorrect.
// Note: ななじ is accepted for 七時 (textbook しちじ remains canonical).
// Note: たくありません is a valid polite negative of たい — accept via alt_answers, not listed here.
// Note: きて is the correct reading of 来て — accept via alt_answers, never list as incorrect.
// Note: 行くほうがいい is grammatical (preference) — AlmostRight vs advice た-form, not KNOWN_INCORRECT.

fn is_known_incorrect_form(norm_in: &str, targets: &[String]) -> bool {
    known_incorrect_pairs()
        .iter()
        .any(|(wrong, correct)| norm_in == wrong && targets.contains(correct))
}

/// Strip てから / でから → (stem, voiced). でから is voiced.
fn strip_te_kara_stem(s: &str) -> Option<(&str, bool)> {
    if let Some(stem) = s.strip_suffix("でから").filter(|h| !h.is_empty()) {
        return Some((stem, true));
    }
    if let Some(stem) = s.strip_suffix("てから").filter(|h| !h.is_empty()) {
        return Some((stem, false));
    }
    None
}

/// Strip たあとで / だあとで / たあと / だあと → (stem, voiced).
/// Call on normalize_jp output so 後で has already folded to あとで.
fn strip_ta_ato_stem(s: &str) -> Option<(&str, bool)> {
    for (end, voiced) in [
        ("だあとで", true),
        ("たあとで", false),
        ("だあと", true),
        ("たあと", false),
    ] {
        if let Some(stem) = s.strip_suffix(end).filter(|h| !h.is_empty()) {
            return Some((stem, voiced));
        }
    }
    None
}

/// Stem-aware てから ↔ たあとで near-miss (same host stem + voicing parity).
fn is_te_kara_ato_de_near_miss(a: &str, b: &str) -> bool {
    match (
        strip_te_kara_stem(a),
        strip_ta_ato_stem(a),
        strip_te_kara_stem(b),
        strip_ta_ato_stem(b),
    ) {
        (Some((te, te_v)), None, None, Some((ato, ato_v)))
        | (None, Some((ato, ato_v)), Some((te, te_v)), None) => te == ato && te_v == ato_v,
        _ => false,
    }
}

fn ends_with_ta_koto_ga_aru(s: &str) -> bool {
    s.ends_with("たことがある")
        || s.ends_with("だことがある")
        || s.ends_with("たことがあります")
        || s.ends_with("だことがあります")
}

fn ends_with_koto_ga_aru(s: &str) -> bool {
    s.ends_with("ことがあります") || s.ends_with("ことがある")
}

fn strip_koto_ga_aru_host(s: &str) -> Option<&str> {
    s.strip_suffix("ことがあります")
        .or_else(|| s.strip_suffix("ことがある"))
}

/// True when `dict` looks like an ichidan （る） verb (i/e-row stem, or known
/// single-kanji ichidan). Godan る verbs (帰る/作る) return false.
fn is_ichidan_ru_verb(dict: &str) -> bool {
    if !dict.ends_with('る') {
        return false;
    }
    // Common godan -eru/-iru that look ichidan by ending (帰る/入る/走る/…).
    // Omit ambiguous きる (着る vs 切る) and いる (いる vs 要る).
    const GODAN_RU_EXCEPTIONS: &[&str] = &[
        "かえる",
        "はいる",
        "はしる",
        "しる",
        "しゃべる",
        "すべる",
        "帰る",
        "入る",
        "走る",
        "知る",
        "喋る",
        "滑る",
        "要る",
    ];
    if GODAN_RU_EXCEPTIONS.contains(&dict) {
        return false;
    }
    let stem: String = dict
        .chars()
        .take(dict.chars().count().saturating_sub(1))
        .collect();
    if stem.is_empty() {
        return false;
    }
    const SINGLE_KANJI_ICHIDAN: &[&str] =
        &["見", "出", "着", "寝", "居", "似", "煮", "射", "鋳", "経"];
    if SINGLE_KANJI_ICHIDAN.contains(&stem.as_str()) {
        return true;
    }
    const IE_ROW: &[char] = &[
        'い', 'き', 'ぎ', 'し', 'じ', 'ち', 'に', 'ひ', 'び', 'み', 'り', 'え', 'け', 'げ', 'せ',
        'ぜ', 'て', 'で', 'ね', 'へ', 'べ', 'め', 'れ',
    ];
    stem.chars().last().is_some_and(|c| IE_ROW.contains(&c))
}

/// Expected plain past for a dictionary-form verb (valid conjugation only).
fn expected_plain_past(dict: &str) -> Option<String> {
    if dict.is_empty() {
        return None;
    }
    // Progressive host already stripped by callers for ている cases.
    if dict == "する" {
        return Some("した".into());
    }
    if dict == "くる" {
        return Some("きた".into());
    }
    if dict == "来る" {
        return Some("来た".into());
    }
    // 行く is irregular: 行った, not ×行いた.
    if dict == "行く" {
        return Some("行った".into());
    }
    if dict == "いく" {
        return Some("いった".into());
    }
    // Compound する: 勉強する → 勉強した
    if let Some(stem) = dict.strip_suffix("する") {
        return Some(format!("{stem}した"));
    }
    // Compound て/で + 行く/いく/来る/くる (持って行く → 持って行った, 持ってくる → 持ってきた).
    let is_te_compound =
        |p: &str| (p.ends_with('て') || p.ends_with('で')) && p.chars().count() > 1;
    if let Some(p) = dict.strip_suffix("行く").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}行った"));
    }
    if let Some(p) = dict.strip_suffix("いく").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}いった"));
    }
    if let Some(p) = dict.strip_suffix("来る").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}来た"));
    }
    if let Some(p) = dict.strip_suffix("くる").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}きた"));
    }
    let last = dict.chars().last()?;
    let stem: String = dict.chars().take(dict.chars().count() - 1).collect();
    if stem.is_empty() {
        return None;
    }
    match last {
        'く' => Some(format!("{stem}いた")),
        'ぐ' => Some(format!("{stem}いだ")),
        'す' => Some(format!("{stem}した")),
        'む' | 'ぶ' | 'ぬ' => Some(format!("{stem}んだ")),
        'つ' | 'う' => Some(format!("{stem}った")),
        'る' if is_ichidan_ru_verb(dict) => Some(format!("{stem}た")),
        'る' => Some(format!("{stem}った")),
        _ => None,
    }
}

/// True when `past` is the valid plain past of dictionary-form `dict`.
/// Also accepts progressive …ていた ↔ …ている / …でいた ↔ …でいる.
/// Kana -eru/-iru stems also accept godan `{stem}った` when the ichidan heuristic
/// would otherwise miss 帰る/入る/走る (かえる→かえった).
fn past_form_matches_dict(past: &str, dict: &str) -> bool {
    if past.is_empty() || dict.is_empty() {
        return false;
    }
    for (p_end, d_end) in [("ていた", "ている"), ("でいた", "でいる")] {
        if let (Some(ps), Some(ds)) = (past.strip_suffix(p_end), dict.strip_suffix(d_end)) {
            return !ps.is_empty() && ps == ds;
        }
    }
    if expected_plain_past(dict).is_some_and(|p| p == past) {
        return true;
    }
    let kana_only = dict.chars().all(|c| ('\u{3041}'..='\u{3096}').contains(&c));
    if kana_only && dict.ends_with('る') && dict.chars().count() >= 2 {
        let stem: String = dict.chars().take(dict.chars().count() - 1).collect();
        if past == format!("{stem}た") || past == format!("{stem}った") {
            return true;
        }
    }
    false
}

/// Dictionary-host ことがある ("sometimes") vs experience たことがある.
/// Same-verb only: 食べることがある vs 行ったことがある (different verbs) is Incorrect.
fn is_ta_koto_ga_aru_near_miss(norm_in: &str, target: &str) -> bool {
    let in_exp = ends_with_ta_koto_ga_aru(norm_in);
    let t_exp = ends_with_ta_koto_ga_aru(target);
    if in_exp == t_exp {
        return false; // both experience, both sometimes, or neither
    }
    if !ends_with_koto_ga_aru(norm_in) || !ends_with_koto_ga_aru(target) {
        return false;
    }
    let Some(in_host) = strip_koto_ga_aru_host(norm_in) else {
        return false;
    };
    let Some(t_host) = strip_koto_ga_aru_host(target) else {
        return false;
    };
    // Bare cloze ことがある / たことがある (host empty or just た/だ) — no verb to compare.
    if in_host.is_empty()
        || t_host.is_empty()
        || matches!(in_host, "た" | "だ")
        || matches!(t_host, "た" | "だ")
    {
        return true;
    }
    if in_exp {
        past_form_matches_dict(in_host, t_host)
    } else {
        past_form_matches_dict(t_host, in_host)
    }
}

/// Generic まだ〜ていません / ていない vs まだ〜ませんでした / なかった.
/// Same-verb only (食べていません ↔ 食べませんでした); guards いる (`い`).
fn is_mada_not_yet_near_miss(norm_in: &str, target: &str) -> bool {
    /// (host before て/で, voiced=true when suffix starts with で)
    fn strip_mada_teiru_neg(s: &str) -> Option<(&str, bool)> {
        let rest = s.strip_prefix("まだ")?;
        for (end, voiced) in [
            ("でいません", true),
            ("ていません", false),
            ("でいない", true),
            ("ていない", false),
        ] {
            if let Some(host) = rest.strip_suffix(end).filter(|h| !h.is_empty()) {
                return Some((host, voiced));
            }
        }
        None
    }
    fn strip_mada_past_neg(s: &str) -> Option<(&str, bool)> {
        let rest = s.strip_prefix("まだ")?;
        for end in ["ませんでした", "なかった"] {
            if let Some(host) = rest.strip_suffix(end)
                && !host.is_empty()
                && host != "い"
            {
                return Some((host, end == "なかった"));
            }
        }
        None
    }
    /// Shared verb root from a て-stem (行っ/食べ/飲ん/し), with voicing for で.
    fn teiru_root(host: &str, voiced: bool) -> Option<String> {
        // Rebuild a plain past and reuse conjugation-aware matching via root extraction.
        let past = format!("{host}{}", if voiced { "だ" } else { "た" });
        // Prefer stripping a valid onbin ending.
        for end in ["った", "んだ", "いた", "いだ", "した", "た", "だ"] {
            if let Some(stem) = past.strip_suffix(end).filter(|h| !h.is_empty()) {
                // Validate: reconstructed past should match expected past of stem+dict ending
                // for common cases; for root identity we just need a stable key.
                return Some(stem.to_string());
            }
        }
        Some(host.to_string())
    }
    /// Candidate roots from a ます/ない stem (includes unstripped for ichidan).
    fn past_neg_roots(host: &str, from_nakatta: bool) -> Vec<String> {
        let mut out = vec![host.to_string()];
        // くる: こなかった / きませんでした ↔ きていません
        if from_nakatta && host == "こ" {
            out.push("き".into());
        }
        if !from_nakatta && host == "き" {
            out.push("き".into());
        }
        let chars: Vec<char> = host.chars().collect();
        let Some(&last) = chars.last() else {
            return out;
        };
        if from_nakatta {
            const A_ROW: &[char] = &['わ', 'か', 'が', 'さ', 'た', 'な', 'は', 'ば', 'ま', 'ら'];
            if A_ROW.contains(&last) && chars.len() >= 2 {
                out.push(chars[..chars.len() - 1].iter().collect());
            }
            // Compound する: 勉強しなかった → root 勉強 (matches teiru 勉強し→勉強).
            if last == 'し' && chars.len() >= 2 {
                out.push(chars[..chars.len() - 1].iter().collect());
            }
        } else {
            // ます-stem: drop i-row for godan (行き→行), but keep unstripped for ichidan
            // (起き/借り match te-stem 起き/借り directly via `out` above).
            const I_ROW: &[char] = &['い', 'き', 'ぎ', 'し', 'ち', 'に', 'ひ', 'び', 'み', 'り'];
            if I_ROW.contains(&last) && chars.len() >= 2 {
                out.push(chars[..chars.len() - 1].iter().collect());
            }
        }
        out
    }
    match (
        strip_mada_teiru_neg(target),
        strip_mada_past_neg(norm_in),
        strip_mada_teiru_neg(norm_in),
        strip_mada_past_neg(target),
    ) {
        (Some((te, voiced)), Some((past, nak)), _, _)
        | (_, _, Some((te, voiced)), Some((past, nak))) => {
            let Some(te_root) = teiru_root(te, voiced) else {
                return false;
            };
            past_neg_roots(past, nak).iter().any(|r| r == &te_root)
        }
        _ => false,
    }
}

fn strip_toki_host(s: &str) -> Option<&str> {
    s.strip_suffix("とき")
        .or_else(|| s.strip_suffix("時"))
        .filter(|h| !h.is_empty())
}

/// True when `host` looks like a plain past verb form (valid or not).
fn looks_like_plain_past_host(host: &str) -> bool {
    if matches!(host, "した" | "きた" | "来た" | "行った" | "いった") {
        return true;
    }
    for end in [
        "っていた",
        "でいた",
        "った",
        "んだ",
        "いた",
        "いだ",
        "した",
        "た",
        "だ",
    ] {
        if let Some(stem) = host.strip_suffix(end)
            && !stem.is_empty()
        {
            return true;
        }
    }
    false
}

/// Same-verb dictionary+とき ↔ た+とき relative-tense near-miss.
/// Only forgives when the past host is the *valid* plain past of the dictionary host.
fn is_toki_relative_tense_near_miss(a: &str, b: &str) -> bool {
    let Some(ha) = strip_toki_host(a) else {
        return false;
    };
    let Some(hb) = strip_toki_host(b) else {
        return false;
    };
    let a_past = looks_like_plain_past_host(ha);
    let b_past = looks_like_plain_past_host(hb);
    match (a_past, b_past) {
        (true, false) => past_form_matches_dict(ha, hb),
        (false, true) => past_form_matches_dict(hb, ha),
        _ => false,
    }
}

fn strip_tsumori_host(s: &str) -> Option<&str> {
    for end in [
        "つもりはありません",
        "つもりはない",
        "つもりです",
        "つもりだ",
        "つもり",
    ] {
        if let Some(host) = s.strip_suffix(end).filter(|h| !h.is_empty()) {
            return Some(host);
        }
    }
    None
}

/// つもり clause split for register comparison: host + tail class + tail politeness.
struct TsumoriRegister<'a> {
    host: &'a str,
    denial: bool,
    polite: bool,
}

impl TsumoriRegister<'_> {
    fn is_negative(&self) -> bool {
        self.denial || self.host.ends_with("ない")
    }
}

fn split_tsumori_register(s: &str) -> Option<TsumoriRegister<'_>> {
    for (end, denial, polite) in [
        ("つもりはありません", true, true),
        ("つもりはない", true, false),
        ("つもりです", false, true),
        ("つもりだ", false, false),
        ("つもり", false, false),
    ] {
        if let Some(host) = s.strip_suffix(end).filter(|h| !h.is_empty()) {
            return Some(TsumoriRegister {
                host,
                denial,
                polite,
            });
        }
    }
    None
}

/// Host before a "no intention" tail; `true` when the tail is つもりじゃない.
fn strip_tsumori_denial_host(s: &str) -> Option<(&str, bool)> {
    for (end, ja_nai) in [
        ("つもりはありません", false),
        ("つもりじゃない", true),
        ("つもりはない", false),
    ] {
        if let Some(host) = s.strip_suffix(end).filter(|h| !h.is_empty()) {
            return Some((host, ja_nai));
        }
    }
    None
}

/// ×行きますつもり / ×行かないのつもり: polite or の residue right before つもり.
fn has_masu_or_no_before_tsumori(s: &str) -> bool {
    let Some(idx) = s.rfind("つもり") else {
        return false;
    };
    let before = &s[..idx];
    ["ませんでした", "ました", "ません", "ます", "の"]
        .iter()
        .any(|e| before.ends_with(e))
}

fn is_past_tsumori_meaning_near_miss(norm_in: &str, target: &str) -> bool {
    let Some(in_host) = strip_tsumori_host(norm_in) else {
        return false;
    };
    let Some(target_host) = strip_tsumori_host(target) else {
        return false;
    };
    looks_like_plain_past_host(in_host)
        && !looks_like_plain_past_host(target_host)
        && past_form_matches_dict(in_host, target_host)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ButConnectorStyle {
    Casual,
    Formal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ButConnectorKind {
    Bare,
    Copula { polite: bool },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ButConnectorSplit<'a> {
    host: &'a str,
    style: ButConnectorStyle,
    kind: ButConnectorKind,
}

/// True when `host` ends in a known dictionary or plain-past verb form (kanji or kana).
fn host_ends_with_known_verb(host: &str) -> bool {
    let chars: Vec<char> = host.chars().collect();
    for start in 0..chars.len() {
        let suffix: String = chars[start..].iter().collect();
        if matches!(
            suffix.as_str(),
            "する" | "くる" | "来る" | "行った" | "いった"
        ) || ((start == 0 || host != "あした")
            && matches!(suffix.as_str(), "した" | "きた" | "来た"))
            || crate::nlp::is_godan_verb_dict(&suffix)
            || crate::nlp::is_ichidan_verb_dict(&suffix)
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix('た')
            && !stem.is_empty()
            && crate::nlp::is_ichidan_verb_dict(&format!("{stem}る"))
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix("った")
            && !stem.is_empty()
            && ['う', 'つ', 'る']
                .iter()
                .any(|&u| crate::nlp::is_godan_verb_dict(&format!("{stem}{u}")))
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix("んだ")
            && !stem.is_empty()
            && ['む', 'ぶ', 'ぬ']
                .iter()
                .any(|&u| crate::nlp::is_godan_verb_dict(&format!("{stem}{u}")))
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix("いた")
            && !stem.is_empty()
            && crate::nlp::is_godan_verb_dict(&format!("{stem}く"))
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix("いだ")
            && !stem.is_empty()
            && crate::nlp::is_godan_verb_dict(&format!("{stem}ぐ"))
        {
            return true;
        }
        if let Some(stem) = suffix.strip_suffix("した")
            && !stem.is_empty()
            && crate::nlp::is_godan_verb_dict(&format!("{stem}す"))
        {
            return true;
        }
    }
    false
}

/// True when `host` before bare が is a predicate (verb, い-adj, or polite/past/neg
/// marker) rather than a pronoun/nominalizer/bare copula (どれ, どちらのほう, の, です, だ, ん).
fn looks_like_but_ga_predicate_host(host: &str) -> bool {
    if host.is_empty() || matches!(host, "です" | "だ" | "ん") {
        return false;
    }
    const PREDICATE_MARKERS: &[&str] = &[
        "ませんでした",
        "ていませんでした",
        "でいませんでした",
        "ていません",
        "でいません",
        "ていました",
        "でいました",
        "ています",
        "でいます",
        "ていなかった",
        "でいなかった",
        "ていない",
        "でいない",
        "ていた",
        "でいた",
        "ている",
        "でいる",
        "ました",
        "ません",
        "ます",
        "でした",
        "だった",
        "なかった",
        "ない",
        "かった",
    ];
    if PREDICATE_MARKERS.iter().any(|e| host.ends_with(e)) {
        return true;
    }
    if prefix_ends_with_i_adj_dict_form(host) && !NA_ADJ_ENDING_IN_I.contains(&host) {
        return true;
    }
    host_ends_with_known_verb(host)
}

/// True when `host` is a verb predicate (not an い-adjective) that cannot take a
/// copula connector (`だけど`/`だが`/`ですが`/`ですけど`).
fn is_but_verb_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    const VERB_ENDINGS: &[&str] = &[
        "ませんでした",
        "ていませんでした",
        "でいませんでした",
        "ていません",
        "でいません",
        "ていました",
        "でいました",
        "ています",
        "でいます",
        "ていなかった",
        "でいなかった",
        "ていない",
        "でいない",
        "ていた",
        "でいた",
        "ている",
        "でいる",
        "ました",
        "ません",
        "ます",
    ];
    if VERB_ENDINGS.iter().any(|e| host.ends_with(e)) {
        return true;
    }
    if prefix_ends_with_i_adj_dict_form(host)
        || host.ends_with("くない")
        || host.ends_with("くなかった")
        || host.ends_with("かった")
    {
        return false;
    }
    host_ends_with_known_verb(host)
}

fn is_i_adj_but_host(host: &str) -> bool {
    (prefix_ends_with_i_adj_dict_form(host)
        || host.ends_with("くない")
        || host.ends_with("くなかった")
        || (host.ends_with("かった") && !host.ends_with("なかった")))
        && !NA_ADJ_ENDING_IN_I.contains(&host)
}

fn strip_but_connector(s: &str) -> Option<ButConnectorSplit<'_>> {
    // Bare explanatory forms belong strictly to the short-blank path, never host "ん" + "ですが".
    if matches!(
        s,
        "んですが" | "んですけど" | "んですけれど" | "んですけれども"
    ) {
        return None;
    }
    // Longest endings first. When a connector suffix matches with an empty host,
    // immediately return None instead of falling through to a shorter suffix.
    for (end, style, kind) in [
        (
            "ですけれども",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: true },
        ),
        (
            "だけれども",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: false },
        ),
        (
            "ですけれど",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: true },
        ),
        (
            "だけれど",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: false },
        ),
        (
            "けれども",
            ButConnectorStyle::Casual,
            ButConnectorKind::Bare,
        ),
        (
            "ですけど",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: true },
        ),
        ("けれど", ButConnectorStyle::Casual, ButConnectorKind::Bare),
        (
            "だけど",
            ButConnectorStyle::Casual,
            ButConnectorKind::Copula { polite: false },
        ),
        (
            "ですが",
            ButConnectorStyle::Formal,
            ButConnectorKind::Copula { polite: true },
        ),
        ("けど", ButConnectorStyle::Casual, ButConnectorKind::Bare),
        (
            "だが",
            ButConnectorStyle::Formal,
            ButConnectorKind::Copula { polite: false },
        ),
    ] {
        if let Some(host) = s.strip_suffix(end) {
            if host.is_empty() {
                return None;
            }
            return Some(ButConnectorSplit { host, style, kind });
        }
    }
    if let Some(host) = s.strip_suffix('が') {
        if looks_like_but_ga_predicate_host(host) {
            return Some(ButConnectorSplit {
                host,
                style: ButConnectorStyle::Formal,
                kind: ButConnectorKind::Bare,
            });
        }
        return None;
    }
    None
}

fn but_connector_kinds_compatible(
    in_split: ButConnectorSplit<'_>,
    target_split: ButConnectorSplit<'_>,
) -> bool {
    match (in_split.kind, target_split.kind) {
        (ButConnectorKind::Bare, ButConnectorKind::Bare) => true,
        (ButConnectorKind::Copula { .. }, ButConnectorKind::Copula { .. }) => true,
        // い-adj polite copula ↔ bare: 高いですが / 高いですけど ↔ 高いけど.
        // Verb + copula (×降っているですが / ×降っていますですが) is rejected.
        (ButConnectorKind::Copula { polite: true }, ButConnectorKind::Bare) => {
            !is_but_verb_host(target_split.host) && is_i_adj_but_host(target_split.host)
        }
        (ButConnectorKind::Bare, ButConnectorKind::Copula { polite: true }) => {
            is_i_adj_but_host(target_split.host)
        }
        // Plain だ-copula ↔ bare is never a valid register swap (×高いだけど, ×降っているだけど, ×学生けど).
        (ButConnectorKind::Copula { polite: false }, ButConnectorKind::Bare)
        | (ButConnectorKind::Bare, ButConnectorKind::Copula { polite: false }) => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BareButClass {
    Bare,
    Copula { polite: bool },
    Explanatory,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BareButInfo {
    class: BareButClass,
    style: ButConnectorStyle,
}

fn classify_bare_but(s: &str) -> Option<BareButInfo> {
    match s {
        "けど" | "けれど" | "けれども" => Some(BareButInfo {
            class: BareButClass::Bare,
            style: ButConnectorStyle::Casual,
        }),
        "が" => Some(BareButInfo {
            class: BareButClass::Bare,
            style: ButConnectorStyle::Formal,
        }),
        "だけど" | "だけれど" | "だけれども" => Some(BareButInfo {
            class: BareButClass::Copula { polite: false },
            style: ButConnectorStyle::Casual,
        }),
        "だが" => Some(BareButInfo {
            class: BareButClass::Copula { polite: false },
            style: ButConnectorStyle::Formal,
        }),
        "ですけど" | "ですけれど" | "ですけれども" => Some(BareButInfo {
            class: BareButClass::Copula { polite: true },
            style: ButConnectorStyle::Casual,
        }),
        "ですが" => Some(BareButInfo {
            class: BareButClass::Copula { polite: true },
            style: ButConnectorStyle::Formal,
        }),
        "んですけど" | "んですけれど" | "んですけれども" => Some(BareButInfo {
            class: BareButClass::Explanatory,
            style: ButConnectorStyle::Casual,
        }),
        "んですが" => Some(BareButInfo {
            class: BareButClass::Explanatory,
            style: ButConnectorStyle::Formal,
        }),
        _ => None,
    }
}

/// Short-blank けど / が register near-miss, resolved strictly from `targets[0]`
/// (the primary target) and partitioned by attachment class.
fn try_bare_but_register_near_miss(norm_in: &str, targets: &[String]) -> Option<String> {
    let primary = targets.first()?.as_str();
    let in_info = classify_bare_but(norm_in)?;
    let primary_info = classify_bare_but(primary)?;

    match primary_info.class {
        BareButClass::Bare if primary == "が" => {
            // Conjunction が cards (with alt けど) already accept bare けど/けれど/けれども
            // as Correct and hard-fail copula/explanatory in step 1. Subject-particle が skips 4c.
            None
        }
        BareButClass::Bare => {
            // Primary in [けど, けれど, けれども] (e.g. 高い【けど】):
            // allow formal が and polite い-adj です-forms; だ-copula and explanatory already hard-failed.
            match in_info.class {
                BareButClass::Bare if in_info.style != primary_info.style => {
                    Some(but_register_hint(primary_info.style))
                }
                BareButClass::Copula { polite: true } => {
                    if in_info.style != primary_info.style {
                        Some(but_register_hint(primary_info.style))
                    } else {
                        Some(register_hint_user_polite(true))
                    }
                }
                _ => None,
            }
        }
        BareButClass::Copula { polite: t_polite } => {
            let BareButClass::Copula { polite: in_polite } = in_info.class else {
                return None;
            };
            if in_info.style != primary_info.style {
                Some(but_register_hint(primary_info.style))
            } else if in_polite != t_polite {
                Some(register_hint_user_polite(in_polite))
            } else {
                None
            }
        }
        BareButClass::Explanatory => {
            if in_info.class == BareButClass::Explanatory && in_info.style != primary_info.style {
                Some(but_register_hint(primary_info.style))
            } else {
                None
            }
        }
    }
}

/// Sequential から (てから / それから) is "after / and then", not a reason.
fn is_sequential_kara(s: &str) -> bool {
    s.ends_with("てから") || s.ends_with("でから") || s.ends_with("それから")
}

/// Na-adj surfaces that end in い — must not hard-fail as false い-adj + だ + けど.
const NA_ADJ_ENDING_IN_I: &[&str] = &[
    "きれい",
    "綺麗",
    "きらい",
    "嫌い",
    "ゆうめい",
    "有名",
    "だいすき",
    "大好き",
    "すき",
    "好き",
];

fn is_false_i_adj_da_but(norm_in: &str) -> bool {
    for da_tail in ["だけれども", "だけれど", "だけど", "だが"] {
        if let Some(prefix) = norm_in.strip_suffix(da_tail)
            && prefix.ends_with('い')
            && crate::nlp::is_i_adjective_dict_form(prefix)
            && !NA_ADJ_ENDING_IN_I.contains(&prefix)
        {
            return true;
        }
    }
    false
}

fn is_false_i_adj_ku_but(norm_in: &str, targets: &[String]) -> bool {
    let Some(ku_host) = norm_in.strip_suffix("くけど") else {
        return false;
    };
    if ku_host.is_empty() {
        return false;
    }
    let i_form = format!("{ku_host}い");
    if !crate::nlp::is_i_adjective_dict_form(&i_form) {
        return false;
    }
    for t in targets {
        if let Some(split) = strip_but_connector(t)
            && split.host == i_form.as_str()
        {
            return true;
        }
    }
    false
}

fn is_unit10_connector_form_error(norm_in: &str, targets: &[String]) -> bool {
    let target_has_reason = targets.iter().any(|t| {
        t.ends_with("ので")
            || t.ends_with("なので")
            || t.ends_with("ですので")
            || t.ends_with("から")
            || t.ends_with("だから")
            || t.ends_with("ですから")
    });
    let target_has_but = targets.iter().any(|t| {
        t.ends_with("けど")
            || t.ends_with("だけど")
            || t.ends_with("が")
            || t.ends_with("ですが")
            || t.ends_with("けれど")
            || t.ends_with("けれども")
    });
    if target_has_reason && (norm_in.ends_with("だので") || norm_in.ends_with("なから")) {
        return true;
    }
    // ×食べてので: て-form + ので is neither a reason nor てから.
    if target_has_reason && (norm_in.ends_with("てので") || norm_in.ends_with("でので")) {
        return true;
    }
    if has_masu_or_no_before_tsumori(norm_in) && targets.iter().any(|t| t.contains("つもり")) {
        return true;
    }
    if target_has_but {
        // Short-blank attachment class enforcement (resolved strictly from targets[0]).
        if let Some(primary) = targets.first().map(|s| s.as_str())
            && let Some(primary_info) = classify_bare_but(primary)
            && let Some(in_info) = classify_bare_but(norm_in)
        {
            match primary_info.class {
                BareButClass::Bare if primary == "が" => {
                    // Conjunction が card (has alt けど): hard-fail copula and explanatory.
                    // Subject-particle が card (no alt けど): skip.
                    if targets.iter().any(|t| t == "けど") && in_info.class != BareButClass::Bare
                    {
                        return true;
                    }
                }
                BareButClass::Bare => {
                    // 高い【けど】: hard-fail だ-copula and explanatory (allow が and です*).
                    if matches!(
                        in_info.class,
                        BareButClass::Copula { polite: false } | BareButClass::Explanatory
                    ) {
                        return true;
                    }
                }
                BareButClass::Copula { .. } => {
                    // 学生【だけど】/ 静か【ですが】: only other copula forms allowed.
                    if !matches!(in_info.class, BareButClass::Copula { .. }) {
                        return true;
                    }
                }
                BareButClass::Explanatory => {
                    // 質問がある【んですが】: only other explanatory ん-forms allowed.
                    if in_info.class != BareButClass::Explanatory {
                        return true;
                    }
                }
            }
        }
        // ×高いだけど / ×高くけど — but not きれいだけど (na-adj) or 行くけど (verb).
        if is_false_i_adj_da_but(norm_in) || is_false_i_adj_ku_but(norm_in, targets) {
            return true;
        }
        // Host-in-blank attachment errors:
        // - ×学生けど / ×学生けれど / ×学生けれども / ×バスけど on copula target
        // - ×降っているだけど / ×降っているだが / ×降っているですが / ×降っていますですが on verb bare target
        if let Some(in_split) = strip_but_connector(norm_in) {
            for t in targets {
                if let Some(t_split) = strip_but_connector(t)
                    && hosts_match_or_register(in_split.host, t_split.host)
                    && !but_connector_kinds_compatible(in_split, t_split)
                {
                    return true;
                }
            }
        } else if !norm_in.ends_with("ですが")
            && !norm_in.ends_with("だが")
            && let Some(in_host) = norm_in.strip_suffix('が').filter(|h| !h.is_empty())
        {
            // ×学生が / ×バスが / ×静かが against a copula target (学生だけど / 学生ですが / 学生だが).
            for t in targets {
                if let Some(t_split) = strip_but_connector(t)
                    && matches!(t_split.kind, ButConnectorKind::Copula { .. })
                    && hosts_match_or_register(in_host, t_split.host)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn hosts_match_or_register(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let target = vec![b.to_string()];
    try_pair_transform(a, &target, REGISTER_PAIRS).is_some()
        || try_verb_register_transform(a, &target).is_some()
}

fn strip_reason_tail(s: &str) -> Option<(&str, &'static str)> {
    for end in [
        "ですので",
        "ましたので",
        "ますので",
        "なので",
        "ので",
        "ですから",
        "ましたから",
        "ますから",
        "だから",
        "から",
    ] {
        if let Some(host) = s.strip_suffix(end) {
            return Some((host, end));
        }
    }
    None
}

fn reason_side_is_polite(host: &str, tail: &str) -> bool {
    tail.starts_with("です")
        || tail.starts_with("ます")
        || tail.starts_with("ました")
        || host.ends_with("ます")
        || host.ends_with("ました")
        || host.ends_with("ません")
        || host.ends_with("ませんでした")
        || host.ends_with("です")
        || host.ends_with("でした")
}

/// Re-attach ます/ました peeled into the reason tail so verb register can match
/// 遅れましたので ↔ 遅れたので (hosts 遅れ+ました vs 遅れた).
fn reattach_masu_tail(host: &str, tail: &str) -> String {
    if tail.starts_with("ました") {
        format!("{host}ました")
    } else if tail.starts_with("ます") {
        format!("{host}ます")
    } else {
        host.to_string()
    }
}

/// Attachment-compatible same-family reason register pairs:
/// - Empty hosts (short blanks): ONLY なので↔ですので and だから↔ですから.
/// - Copula pair (なので↔ですので, だから↔ですから): same non-い-adj host.
/// - い-adj polite pair (ですので↔ので, ですから↔から): same い-ending host (not てい/でい or na-adj).
/// - Verb polite↔plain pair (ます/ました + ので/から ↔ ので/から): reattached forms match via register
///   (never raw host equality, so ×あるますので and ×遅れたましたので fail).
/// - Same tail with host register difference (遅れませんので↔遅れないので).
fn reason_register_pair_compatible(
    in_host: &str,
    in_tail: &str,
    target_host: &str,
    target_tail: &str,
) -> bool {
    let same_family = (in_tail.ends_with("ので") && target_tail.ends_with("ので"))
        || (in_tail.ends_with("から") && target_tail.ends_with("から"));
    if !same_family {
        return false;
    }
    if in_host.is_empty() && target_host.is_empty() {
        return matches!(
            (in_tail, target_tail),
            ("なので", "ですので")
                | ("ですので", "なので")
                | ("だから", "ですから")
                | ("ですから", "だから")
        );
    }
    if in_host.is_empty() || target_host.is_empty() {
        return false;
    }
    if matches!(
        (in_tail, target_tail),
        ("なので", "ですので")
            | ("ですので", "なので")
            | ("だから", "ですから")
            | ("ですから", "だから")
    ) {
        let is_i_adj =
            prefix_ends_with_i_adj_dict_form(in_host) && !NA_ADJ_ENDING_IN_I.contains(&in_host);
        return in_host == target_host && !is_i_adj;
    }
    if matches!(
        (in_tail, target_tail),
        ("ですので", "ので") | ("ので", "ですので") | ("ですから", "から") | ("から", "ですから")
    ) {
        return in_host == target_host
            && in_host.ends_with('い')
            && !in_host.ends_with("てい")
            && !in_host.ends_with("でい")
            && !NA_ADJ_ENDING_IN_I.contains(&in_host);
    }
    if matches!(
        (in_tail, target_tail),
        ("ますので" | "ましたので", "ので")
            | ("ので", "ますので" | "ましたので")
            | ("ますから" | "ましたから", "から")
            | ("から", "ますから" | "ましたから")
    ) {
        let in_re = reattach_masu_tail(in_host, in_tail);
        let target_re = reattach_masu_tail(target_host, target_tail);
        return hosts_match_or_register(&in_re, &target_re);
    }
    if in_tail == target_tail && in_host != target_host {
        return hosts_match_or_register(in_host, target_host);
    }
    false
}

/// ので ↔ から pairs that attach the same way: ので↔から, なので↔だから,
/// ですので↔ですから, ますので↔ますから, ましたので↔ましたから.
fn reason_tails_same_attachment(a: &str, b: &str) -> bool {
    fn class(tail: &str) -> Option<u8> {
        match tail {
            "ので" | "から" => Some(0),
            "なので" | "だから" => Some(1),
            "ですので" | "ですから" => Some(2),
            "ますので" | "ますから" => Some(3),
            "ましたので" | "ましたから" => Some(4),
            _ => None,
        }
    }
    class(a).is_some() && class(a) == class(b)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit10TailGroup {
    Tsumori,
    Reason,
    But,
}

const UNIT10_TSUMORI_TAILS: &[&str] = &[
    "つもりはありません",
    "つもりじゃない",
    "つもりはない",
    "つもりでした",
    "つもりだった",
    "つもりです",
    "つもりだ",
    "つもり",
];

/// Split a Unit 10 tail (empty host allowed). Bare が only counts as the
/// conjunction after a predicate host (降っています【が】, すみません【が】, 高い【が】)
/// — elsewhere it is usually the subject particle.
fn strip_unit10_tail(s: &str) -> Option<(&str, &'static str, Unit10TailGroup)> {
    for &end in UNIT10_TSUMORI_TAILS {
        if let Some(host) = s.strip_suffix(end) {
            return Some((host, end, Unit10TailGroup::Tsumori));
        }
    }
    if let Some((host, tail)) = strip_reason_tail(s) {
        return Some((host, tail, Unit10TailGroup::Reason));
    }
    for end in [
        "んですけれども",
        "んですけれど",
        "ですけれども",
        "だけれども",
        "んですけど",
        "ですけれど",
        "だけれど",
        "けれども",
        "ですけど",
        "んですが",
        "けれど",
        "だけど",
        "ですが",
        "けど",
        "だが",
    ] {
        if let Some(host) = s.strip_suffix(end) {
            return Some((host, end, Unit10TailGroup::But));
        }
    }
    if let Some(host) = s.strip_suffix('が')
        && looks_like_but_ga_predicate_host(host)
    {
        return Some((host, "が", Unit10TailGroup::But));
    }
    None
}

/// True when `norm_in` uses the same Unit 10 tail family as the card but the host
/// before it matches no target host (×行きつもりです, ×ありので, ×降るていますが, ×降っていが),
/// and is not a register / tense / meaning near-miss of any of them.
fn is_unit10_stem_boundary_error(norm_in: &str, targets: &[String]) -> bool {
    let parsed_in = strip_unit10_tail(norm_in).or_else(|| {
        // When a card drills a host-in-blank `But` clause (e.g. 降っていますが / 降っているが),
        // also catch malformed stem + bare が (×降っていが) so it hard-fails in step 1 instead
        // of leaking to step 6 typo forgiveness.
        let has_but_target = targets.iter().any(
            |t| matches!(strip_unit10_tail(t), Some((h, _, Unit10TailGroup::But)) if !h.is_empty()),
        );
        if has_but_target {
            norm_in
                .strip_suffix('が')
                .filter(|h| !h.is_empty())
                .map(|h| (h, "が", Unit10TailGroup::But))
        } else {
            None
        }
    });
    let Some((in_host, in_tail, group)) = parsed_in else {
        return false;
    };
    if in_host.is_empty() {
        return false;
    }
    let same_group: Vec<(&str, &str)> = targets
        .iter()
        .filter_map(|t| strip_unit10_tail(t))
        .filter(|(h, _, g)| *g == group && !h.is_empty())
        .map(|(h, tail, _)| (h, tail))
        .collect();
    if same_group.is_empty() {
        return false;
    }
    let in_denial = matches!(
        in_tail,
        "つもりはありません" | "つもりはない" | "つもりじゃない"
    );
    let near_miss = |t_host: &str, t_tail: &str| -> bool {
        match group {
            Unit10TailGroup::Tsumori => {
                in_host == t_host
                    || hosts_match_or_register(in_host, t_host)
                    || past_form_matches_dict(in_host, t_host)
                    || (in_denial && expected_plain_negative(in_host).as_deref() == Some(t_host))
            }
            Unit10TailGroup::Reason => {
                let same_attachment = reason_tails_same_attachment(in_tail, t_tail);
                (same_attachment
                    && (in_host == t_host
                        || try_pair_transform(in_host, &[t_host.to_string()], TENSE_PAIRS)
                            .is_some()))
                    || reason_register_pair_compatible(in_host, in_tail, t_host, t_tail)
            }
            Unit10TailGroup::But => {
                in_host == t_host
                    || hosts_match_or_register(in_host, t_host)
                    || try_pair_transform(in_host, &[t_host.to_string()], TENSE_PAIRS).is_some()
            }
        }
    };
    !same_group.iter().any(|&(h, tail)| near_miss(h, tail))
}

fn register_hint_user_polite(user_was_polite: bool) -> String {
    if user_was_polite {
        "Almost! Right grammar, wrong register — try the casual / plain form this card cues."
            .to_string()
    } else {
        "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form this card cues."
            .to_string()
    }
}

fn but_register_hint(target_style: ButConnectorStyle) -> String {
    match target_style {
        ButConnectorStyle::Casual => {
            "Almost! Both mean 'but' — this card cues the more casual / conversational form."
                .to_string()
        }
        ButConnectorStyle::Formal => {
            "Almost! Both mean 'but' — this card cues the more formal / careful form.".to_string()
        }
    }
}

fn reason_register_hint(input_polite: bool, target_polite: bool, target_is_kara: bool) -> String {
    if target_polite && !input_polite {
        if target_is_kara {
            "Almost! Right grammar, wrong register — this card cues the formal ですから / ます(した)から."
                .to_string()
        } else {
            "Almost! Right grammar, wrong register — this card cues the formal ですので / ます(した)ので."
                .to_string()
        }
    } else if input_polite && !target_polite {
        if target_is_kara {
            "Almost! Right grammar, wrong register — this card cues the plain / casual だから (or から)."
                .to_string()
        } else {
            "Almost! Right grammar, wrong register — this card cues the plain / casual ので (or なので)."
                .to_string()
        }
    } else if target_polite {
        "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form this card cues."
            .to_string()
    } else {
        "Almost! Right grammar, wrong register — try the casual / plain form this card cues."
            .to_string()
    }
}

/// Unit 10 host-aware register near-miss. Returns a directional hint string.
fn try_unit10_register_transform(norm_in: &str, targets: &[String]) -> Option<String> {
    if let Some(input) = split_tsumori_register(norm_in) {
        for t in targets {
            // Only the tail's politeness may vary: same host, same polarity, and
            // same tail class (affirmative つもりです/だ vs denial つもりはありません/はない).
            if let Some(target) = split_tsumori_register(t)
                && input.host == target.host
                && input.is_negative() == target.is_negative()
                && input.denial == target.denial
                && input.polite != target.polite
            {
                return Some(register_hint_user_polite(input.polite));
            }
        }
    }
    if let Some(in_split) = strip_but_connector(norm_in) {
        for t in targets {
            if let Some(target_split) = strip_but_connector(t)
                && norm_in != *t
                && hosts_match_or_register(in_split.host, target_split.host)
                && but_connector_kinds_compatible(in_split, target_split)
            {
                if in_split.style != target_split.style {
                    return Some(but_register_hint(target_split.style));
                }
                // Same connector style: check copula politeness (です* vs だ*/bare) first,
                // then host politeness (降っているが↔降っていますが). Never return AlmostRight
                // when neither style nor politeness differs.
                let kind_polite = |k: ButConnectorKind| match k {
                    ButConnectorKind::Copula { polite } => polite,
                    ButConnectorKind::Bare => false,
                };
                let in_kind_polite = kind_polite(in_split.kind);
                let target_kind_polite = kind_polite(target_split.kind);
                if in_kind_polite != target_kind_polite {
                    return Some(register_hint_user_polite(in_kind_polite));
                }
                let tgt = vec![target_split.host.to_string()];
                if let Some(user_was_polite) = try_verb_register_transform(in_split.host, &tgt)
                    .or_else(|| try_pair_transform(in_split.host, &tgt, REGISTER_PAIRS))
                {
                    return Some(register_hint_user_polite(user_was_polite));
                }
            }
        }
    }
    if !targets.iter().any(|t| is_sequential_kara(t))
        && let Some((in_host, in_tail)) = strip_reason_tail(norm_in)
    {
        for t in targets {
            if let Some((target_host, target_tail)) = strip_reason_tail(t)
                && norm_in != *t
                && reason_register_pair_compatible(in_host, in_tail, target_host, target_tail)
            {
                let input_polite = reason_side_is_polite(in_host, in_tail);
                let target_polite = reason_side_is_polite(target_host, target_tail);
                if input_polite != target_polite {
                    return Some(reason_register_hint(
                        input_polite,
                        target_polite,
                        target_tail.ends_with("から"),
                    ));
                }
            }
        }
    }
    None
}

fn normalize_kedo_variant_to_target(norm_in: &str, target: &str) -> bool {
    if let Some(host) = target.strip_suffix("けど") {
        return norm_in == format!("{host}けれど") || norm_in == format!("{host}けれども");
    }
    false
}

/// Unit 8 grammar tails whose verb stem must conjugate correctly.
const UNIT8_STEM_TAILS: &[&str] = &[
    "たことがありません",
    "だことがありません",
    "たことがあります",
    "だことがあります",
    "たことがない",
    "だことがない",
    "たことがある",
    "だことがある",
    "たり",
    "だり",
    "たあとで",
    "だあとで",
    "たあと",
    "だあと",
    "たとき",
    "だとき",
    "た時",
    "だ時",
    "ながら",
];

fn strip_unit8_stem_tail(s: &str) -> Option<(&str, &str)> {
    for ending in UNIT8_STEM_TAILS {
        if let Some(stem) = s.strip_suffix(ending)
            && !stem.is_empty()
        {
            return Some((stem, *ending));
        }
    }
    None
}

/// Strip ほうがいいです / 方がいいです / ほうがいい / 方がいい (方 already → ほう after normalize).
fn strip_hou_ga_ii_tail(s: &str) -> Option<&str> {
    let s = s.strip_suffix("です").unwrap_or(s);
    s.strip_suffix("ほうがいい").filter(|h| !h.is_empty())
}

fn hou_ga_ii_is_polite(s: &str) -> bool {
    s.ends_with("ほうがいいです")
}

/// Unit 9 advice near-miss: dictionary-form + ほうがいい ↔ textbook た-form + ほうがいい.
/// Fires when the input stem is the dictionary form of a verb whose plain past equals the target stem.
fn is_dict_vs_ta_hou_ga_ii_near_miss(norm_in: &str, target: &str) -> bool {
    let Some(stem_a) = strip_hou_ga_ii_tail(norm_in) else {
        return false;
    };
    let Some(stem_b) = strip_hou_ga_ii_tail(target) else {
        return false;
    };
    past_form_matches_dict(stem_a, stem_b) || past_form_matches_dict(stem_b, stem_a)
}

/// Obligation / "must" tails (longest-first).
const OBLIGATION_TAILS: &[&str] = &[
    "なければなりません",
    "なければいけません",
    "なくてはなりません",
    "なくてはいけません",
    "ないといけません",
    "なければならない",
    "なければいけない",
    "なくてはならない",
    "なくてはいけない",
    "ないといけない",
    "なきゃいけません",
    "なくちゃいけません",
    "なきゃいけない",
    "なくちゃいけない",
    "なきゃならない",
    "なくちゃならない",
    "なきゃ",
    "なくちゃ",
    "ないと",
];

/// なくてもいい family tails (longest-first).
const NAKUTE_MO_II_TAILS: &[&str] = &[
    "なくてもかまいません",
    "なくてもかまわない",
    "なくてもいいです",
    "なくていいです",
    "なくてもいい",
    "なくていい",
];

fn obligation_tail_is_polite(tail: &str) -> bool {
    // Polite family: ません / いけません / なりません (all end in ません).
    tail.ends_with("ません")
}

fn nakute_mo_ii_tail_is_polite(tail: &str) -> bool {
    tail.ends_with("です") || tail.ends_with("ません")
}

/// Unit 9: obligation-tail synonyms, なくてもいい family, and でしょ→でしょう.
/// Returns Correct (same register synonym) or AlmostRight register across politeness.
fn try_unit9_obligation_synonym(norm_in: &str, targets: &[String]) -> Option<GradeOutcome> {
    // でしょ → でしょう / でしょうね (exact casual confirmation → soft conjecture)
    for t in targets {
        if (norm_in == "でしょ" && (t.as_str() == "でしょう" || t.as_str() == "でしょうね"))
            || (norm_in.ends_with("でしょ")
                && t.ends_with("でしょう")
                && norm_in.strip_suffix("でしょ") == t.strip_suffix("でしょう"))
            || (norm_in.ends_with("でしょね")
                && t.ends_with("でしょうね")
                && norm_in.strip_suffix("でしょね") == t.strip_suffix("でしょうね"))
        {
            return Some(GradeOutcome::Correct { matched: t.clone() });
        }
    }

    if let Some((in_stem, in_tail)) = strip_allow_empty(norm_in, OBLIGATION_TAILS) {
        let mut register_mismatch = None;
        for t in targets {
            if let Some((t_stem, t_tail)) = strip_allow_empty(t, OBLIGATION_TAILS)
                && in_stem == t_stem
            {
                let in_polite = obligation_tail_is_polite(in_tail);
                let t_polite = obligation_tail_is_polite(t_tail);
                if in_polite == t_polite {
                    return Some(GradeOutcome::Correct { matched: t.clone() });
                }
                let hint = if in_polite {
                    "Almost! Right grammar, wrong register — try the casual / plain form."
                } else {
                    "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                };
                register_mismatch = Some(GradeOutcome::AlmostRight {
                    hint: hint.to_string(),
                    category: "register",
                });
            }
        }
        if let Some(outcome) = register_mismatch {
            return Some(outcome);
        }
    }

    if let Some((in_stem, in_tail)) = strip_allow_empty(norm_in, NAKUTE_MO_II_TAILS) {
        let mut register_mismatch = None;
        for t in targets {
            if let Some((t_stem, t_tail)) = strip_allow_empty(t, NAKUTE_MO_II_TAILS)
                && in_stem == t_stem
            {
                let in_polite = nakute_mo_ii_tail_is_polite(in_tail);
                let t_polite = nakute_mo_ii_tail_is_polite(t_tail);
                if in_polite == t_polite {
                    return Some(GradeOutcome::Correct { matched: t.clone() });
                }
                let hint = if in_polite {
                    "Almost! Right grammar, wrong register — try the casual / plain form."
                } else {
                    "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                };
                register_mismatch = Some(GradeOutcome::AlmostRight {
                    hint: hint.to_string(),
                    category: "register",
                });
            }
        }
        if let Some(outcome) = register_mismatch {
            return Some(outcome);
        }
    }

    None
}

/// ないでもいい(です) ↔ なくてもいい(です) with the same stem before ないで / なくて.
fn is_naide_mo_ii_near_miss(norm_in: &str, target: &str) -> bool {
    fn strip_naide(s: &str) -> Option<&str> {
        s.strip_suffix("ないでもいいです")
            .or_else(|| s.strip_suffix("ないでもいい"))
    }
    fn strip_nakute(s: &str) -> Option<&str> {
        s.strip_suffix("なくてもいいです")
            .or_else(|| s.strip_suffix("なくてもいい"))
    }
    match (strip_naide(norm_in), strip_nakute(target)) {
        (Some(a), Some(b)) if a == b => true,
        _ => matches!(
            (strip_nakute(norm_in), strip_naide(target)),
            (Some(a), Some(b)) if a == b
        ),
    }
}

fn strip_allow_empty<'a>(s: &'a str, tails: &[&'a str]) -> Option<(&'a str, &'a str)> {
    tails
        .iter()
        .find_map(|tail| s.strip_suffix(tail).map(|stem| (stem, *tail)))
}

const SUGIRU_TAILS: &[&str] = &["すぎました", "すぎます", "すぎた", "すぎて", "すぎる"];

fn is_unit9_sugiru_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, tail_t)) = strip_allow_empty(target, SUGIRU_TAILS) else {
        return false;
    };
    let Some((stem_i, tail_i)) = strip_allow_empty(norm_in, SUGIRU_TAILS) else {
        return false;
    };
    if tail_i != tail_t || stem_i == stem_t {
        return false;
    }
    stem_i == format!("{stem_t}く")
        || plain_candidates_from_masu_stem(stem_t, MasuSuffixKind::Masu)
            .iter()
            .any(|d| d == stem_i)
}

fn is_unit9_hou_ga_ii_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some(stem_t) = strip_hou_ga_ii_tail(target) else {
        return false;
    };
    let Some(stem_i) = strip_hou_ga_ii_tail(norm_in) else {
        return false;
    };
    if stem_i == stem_t {
        return false;
    }

    if stem_t.ends_with("ない") && stem_i.ends_with("ない") {
        let base_i = stem_i.strip_suffix("ない").unwrap_or("");
        if plain_candidates_from_masu_stem(base_i, MasuSuffixKind::Masen)
            .iter()
            .any(|c| c == stem_t)
            || expected_plain_negative(base_i).as_deref() == Some(stem_t)
        {
            return true;
        }
    }

    stem_i
        .strip_suffix('た')
        .or_else(|| stem_i.strip_suffix('だ'))
        .is_some_and(|base_i| {
            plain_candidates_from_masu_stem(base_i, MasuSuffixKind::Mashita)
                .iter()
                .any(|c| c == stem_t)
        })
}

fn is_unit9_obligation_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, tail_t)) = strip_allow_empty(target, OBLIGATION_TAILS) else {
        return false;
    };
    if let Some(stem_i) = norm_in.strip_suffix(tail_t)
        && stem_i != stem_t
        && plain_candidates_from_masu_stem(stem_t, MasuSuffixKind::Masu)
            .iter()
            .any(|d| d == stem_i)
    {
        return true;
    }
    if tail_t.starts_with("なければ") {
        let wrong_nai = target.replacen("なければ", "ないければ", 1);
        let wrong_naku = target.replacen("なければ", "なくければ", 1);
        return norm_in == wrong_nai || norm_in == wrong_naku;
    }
    false
}

fn is_unit9_nakute_mo_ii_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, tail_t)) = strip_allow_empty(target, NAKUTE_MO_II_TAILS) else {
        return false;
    };
    let wrong_nai_ku = target.replacen("なくても", "ないくても", 1);
    if norm_in == wrong_nai_ku {
        return true;
    }
    let Some(stem_i) = norm_in.strip_suffix(tail_t) else {
        return false;
    };
    if stem_i == stem_t {
        return false;
    }
    if plain_candidates_from_masu_stem(stem_t, MasuSuffixKind::Masu)
        .iter()
        .any(|d| d == stem_i)
    {
        return true;
    }
    if matches!(stem_t, "こ" | "来") && matches!(stem_i, "き" | "く" | "こない" | "来ない")
    {
        return true;
    }
    stem_i == format!("{stem_t}ない")
}

fn is_unit9_deshou_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some(stem_t) = target.strip_suffix("でしょう") else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix("でしょう") else {
        return false;
    };
    stem_i != stem_t
        && plain_candidates_from_masu_stem(stem_i, MasuSuffixKind::Masu)
            .iter()
            .any(|c| c == stem_t)
}

fn is_unit9_stem_boundary_error(norm_in: &str, target: &str) -> bool {
    is_unit9_sugiru_boundary_error(norm_in, target)
        || is_unit9_hou_ga_ii_boundary_error(norm_in, target)
        || is_unit9_obligation_boundary_error(norm_in, target)
        || is_unit9_nakute_mo_ii_boundary_error(norm_in, target)
        || is_unit9_deshou_boundary_error(norm_in, target)
}

/// Dictionary candidates that could produce this plain-past form.
fn dict_candidates_from_plain_past(past: &str) -> Vec<String> {
    let mut out = Vec::new();
    match past {
        "行った" => push_unique(&mut out, "行く".into()),
        "いった" => push_unique(&mut out, "いく".into()),
        "した" => push_unique(&mut out, "する".into()),
        "きた" => push_unique(&mut out, "くる".into()),
        "来た" => push_unique(&mut out, "来る".into()),
        _ => {}
    }
    let is_te_compound =
        |p: &str| (p.ends_with('て') || p.ends_with('で')) && p.chars().count() > 1;
    if let Some(p) = past.strip_suffix("行った").filter(|p| is_te_compound(p)) {
        push_unique(&mut out, format!("{p}行く"));
    } else if let Some(p) = past.strip_suffix("いった").filter(|p| is_te_compound(p)) {
        push_unique(&mut out, format!("{p}いく"));
    } else if let Some(p) = past.strip_suffix("来た").filter(|p| is_te_compound(p)) {
        push_unique(&mut out, format!("{p}来る"));
    } else if let Some(p) = past.strip_suffix("きた").filter(|p| is_te_compound(p)) {
        push_unique(&mut out, format!("{p}くる"));
    }
    if let Some(stem) = past.strip_suffix("んだ").filter(|s| !s.is_empty()) {
        push_unique(&mut out, format!("{stem}む"));
        push_unique(&mut out, format!("{stem}ぶ"));
        push_unique(&mut out, format!("{stem}ぬ"));
    }
    if let Some(stem) = past.strip_suffix("った").filter(|s| !s.is_empty())
        && past != "行った"
        && past != "いった"
    {
        push_unique(&mut out, format!("{stem}う"));
        push_unique(&mut out, format!("{stem}つ"));
        push_unique(&mut out, format!("{stem}る"));
    }
    if let Some(stem) = past.strip_suffix("いた").filter(|s| !s.is_empty())
        && past != "行った"
        && past != "いった"
    {
        push_unique(&mut out, format!("{stem}く"));
    }
    if let Some(stem) = past.strip_suffix("いだ").filter(|s| !s.is_empty()) {
        push_unique(&mut out, format!("{stem}ぐ"));
    }
    if let Some(stem) = past.strip_suffix("した").filter(|s| !s.is_empty()) {
        push_unique(&mut out, format!("{stem}す"));
        push_unique(&mut out, format!("{stem}する"));
    }
    // Ichidan plain past: 寝た → 寝る (after longer onbin endings are handled above).
    if past.ends_with('た')
        && !past.ends_with("った")
        && !past.ends_with("んだ")
        && !past.ends_with("いた")
        && !past.ends_with("した")
        && past != "きた"
        && let Some(stem) = past.strip_suffix('た').filter(|s| !s.is_empty())
    {
        push_unique(&mut out, format!("{stem}る"));
    }
    out.retain(|d| expected_plain_past(d).as_deref() == Some(past));
    out
}

/// Expected plain negative for a dictionary-form verb.
fn expected_plain_negative(dict: &str) -> Option<String> {
    if dict.is_empty() {
        return None;
    }
    if dict == "ある" {
        return Some("ない".into());
    }
    if dict == "する" {
        return Some("しない".into());
    }
    if dict == "くる" {
        return Some("こない".into());
    }
    if dict == "来る" {
        return Some("来ない".into());
    }
    if dict == "行く" {
        return Some("行かない".into());
    }
    if dict == "いく" {
        return Some("いかない".into());
    }
    if let Some(stem) = dict.strip_suffix("する") {
        return Some(format!("{stem}しない"));
    }
    let is_te_compound =
        |p: &str| (p.ends_with('て') || p.ends_with('で')) && p.chars().count() > 1;
    if let Some(p) = dict.strip_suffix("行く").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}行かない"));
    }
    if let Some(p) = dict.strip_suffix("いく").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}いかない"));
    }
    if let Some(p) = dict.strip_suffix("来る").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}来ない"));
    }
    if let Some(p) = dict.strip_suffix("くる").filter(|p| is_te_compound(p)) {
        return Some(format!("{p}こない"));
    }
    let last = dict.chars().last()?;
    let stem: String = dict.chars().take(dict.chars().count() - 1).collect();
    if stem.is_empty() {
        return None;
    }
    match last {
        'う' => Some(format!("{stem}わない")),
        'く' => Some(format!("{stem}かない")),
        'ぐ' => Some(format!("{stem}がない")),
        'す' => Some(format!("{stem}さない")),
        'つ' => Some(format!("{stem}たない")),
        'ぬ' => Some(format!("{stem}なない")),
        'ぶ' => Some(format!("{stem}ばない")),
        'む' => Some(format!("{stem}まない")),
        'る' if is_ichidan_ru_verb(dict) => Some(format!("{stem}ない")),
        'る' => Some(format!("{stem}らない")),
        _ => None,
    }
}

/// た/だほうがいい ↔ ないほうがいい polarity (same verb): 飲んだほうがいい ↔ 飲まないほうがいい.
fn is_hou_ga_ii_polarity_near_miss(norm_in: &str, target: &str) -> bool {
    let Some(ha) = strip_hou_ga_ii_tail(norm_in) else {
        return false;
    };
    let Some(hb) = strip_hou_ga_ii_tail(target) else {
        return false;
    };
    let (past, nai) = if looks_like_plain_past_host(ha)
        && hb.ends_with("ない")
        && !hb.ends_with("なかった")
    {
        (ha, hb)
    } else if looks_like_plain_past_host(hb) && ha.ends_with("ない") && !ha.ends_with("なかった")
    {
        (hb, ha)
    } else {
        return false;
    };
    dict_candidates_from_plain_past(past)
        .iter()
        .any(|d| expected_plain_negative(d).as_deref() == Some(nai))
}

/// True when `norm_in` shares a Unit 8 tail with `target` but the verb stem before
/// that tail is a conjugation / sound-change mistake (1-edit at the stem boundary,
/// leftover dictionary u-row, or missing/extra onbin mora). Must not get typo AlmostRight.
fn is_unit8_stem_boundary_error(norm_in: &str, target: &str) -> bool {
    let Some((stem_t, ending)) = strip_unit8_stem_tail(target) else {
        return false;
    };
    let Some(stem_i) = norm_in.strip_suffix(ending) else {
        return false;
    };
    if stem_i.is_empty() || stem_i == stem_t {
        return false;
    }

    let in_chars: Vec<char> = stem_i.chars().collect();
    let t_chars: Vec<char> = stem_t.chars().collect();

    // Dictionary-form leftover before the tail: 食べるたり, 行くながら, 帰るたり…
    if let Some(&last_in) = in_chars.last()
        && DICT_FORM_U_ROW.contains(&last_in)
    {
        let target_ends_u = t_chars
            .last()
            .map(|c| DICT_FORM_U_ROW.contains(c))
            .unwrap_or(false);
        if !target_ends_u {
            return true;
        }
    }

    // する → ×すながら (dropped し)
    if ending == "ながら" && stem_t == "し" && stem_i == "す" {
        return true;
    }

    if levenshtein_chars(stem_i, stem_t) != 1 {
        // Also catch 2-mora onbin gaps that are still local: 乗 vs 乗っ (len diff 1 already),
        // 帰り vs 帰っ (replace+?), 終わ vs 終わっ — handled below when len differs by 1.
        // Multi-edit stems (違う verb) stay for normal Incorrect / other near-misses.
        if in_chars.len().abs_diff(t_chars.len()) == 1 {
            // Insertion/deletion at stem end (待 vs 待っ, 乗 vs 乗っ, 行い vs 行っ).
            if stem_i.starts_with(stem_t) || stem_t.starts_with(stem_i) {
                return true;
            }
            // Shared prefix with trailing mora swap near boundary.
            let min_len = in_chars.len().min(t_chars.len());
            if min_len > 0
                && in_chars[..min_len.saturating_sub(1)] == t_chars[..min_len.saturating_sub(1)]
            {
                return true;
            }
        }
        return false;
    }

    // 1-char edit must touch the last 2 kana of the stem.
    if in_chars.len() == t_chars.len() {
        let n = in_chars.len();
        if n == 0 {
            return false;
        }
        let mut diff_at = None;
        for i in 0..n {
            if in_chars[i] != t_chars[i] {
                if diff_at.is_some() {
                    return false;
                }
                diff_at = Some(i);
            }
        }
        return diff_at.map(|i| i >= n.saturating_sub(2)).unwrap_or(false);
    }
    if in_chars.len() == t_chars.len() + 1 {
        if stem_i.starts_with(stem_t) {
            return true;
        }
        if t_chars.is_empty() {
            return false;
        }
        let last_t = *t_chars.last().unwrap();
        let Some(&last_i) = in_chars.last() else {
            return false;
        };
        if last_i != last_t {
            return false;
        }
        let in_prefix: String = in_chars[..in_chars.len() - 1].iter().collect();
        let t_prefix: String = t_chars[..t_chars.len() - 1].iter().collect();
        return in_prefix.starts_with(&t_prefix) || t_prefix.starts_with(&in_prefix);
    }
    if t_chars.len() == in_chars.len() + 1 {
        if stem_t.starts_with(stem_i) {
            return true;
        }
        if in_chars.is_empty() {
            return false;
        }
        let last_i = *in_chars.last().unwrap();
        let Some(&last_t) = t_chars.last() else {
            return false;
        };
        if last_i != last_t {
            return false;
        }
        let in_prefix: String = in_chars[..in_chars.len() - 1].iter().collect();
        let t_prefix: String = t_chars[..t_chars.len() - 1].iter().collect();
        return t_prefix.starts_with(&in_prefix) || in_prefix.starts_with(&t_prefix);
    }
    false
}

/// Grades a learner's answer with contextual nuance detection (politeness/register, tense,
/// polarity, confusable grammar synonyms, and 1-character kana typos).
pub fn grade_answer(
    user_input: &str,
    primary: &str,
    alts: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> GradeOutcome {
    if let Some(matched) = check_answer(user_input, primary, alts) {
        // kata: normalize_jp folds 方→ほう, so typed kana ほう must not grade Correct.
        // Accept only when raw input ends with 方 or かた (same gate as folding path).
        if grammar_slug != "kata" || raw_ends_with_kata_方_or_kata(user_input) {
            return GradeOutcome::Correct { matched };
        }
    }
    // kata typed ほう: reject before emoji-exact / typo (😀の書きほう == target after strip;
    // いきほう is distance-1 from 行きほう).
    if grammar_slug == "kata" && raw_ends_with_typed_hou(user_input) {
        return GradeOutcome::Incorrect;
    }

    let mut norm_in = normalize_jp(user_input);
    if normalize_kedo_variant_to_target(&norm_in, &normalize_jp(primary)) {
        return GradeOutcome::Correct {
            matched: primary.to_string(),
        };
    }
    if let Some(alt) = alts
        .iter()
        .find(|alt| normalize_kedo_variant_to_target(&norm_in, &normalize_jp(alt)))
    {
        return GradeOutcome::Correct {
            matched: alt.clone(),
        };
    }
    if norm_in.is_empty() {
        return GradeOutcome::Incorrect;
    }

    let mut targets = Vec::with_capacity(1 + alts.len());
    targets.push(normalize_jp(primary));
    for alt in alts {
        let n = normalize_jp(alt);
        if !n.is_empty() && !targets.contains(&n) {
            targets.push(n);
        }
    }

    // Unit 18–25: strip 🌸/😀 once before step 0 so structural / boundary / typo paths agree.
    // Each helper no-ops for non-owned slugs; compose all.
    norm_in = unit18_grade_input(norm_in, grammar_slug);
    norm_in = unit19_grade_input(norm_in, grammar_slug);
    norm_in = unit20_grade_input(norm_in, grammar_slug);
    norm_in = unit21_grade_input(norm_in, grammar_slug);
    norm_in = unit22_grade_input(norm_in, grammar_slug);
    norm_in = unit23_grade_input(norm_in, grammar_slug);
    norm_in = unit24_grade_input(norm_in, grammar_slug);
    norm_in = unit25_grade_input(norm_in, grammar_slug);
    if let Some(matched) = targets.iter().find(|t| t.as_str() == norm_in) {
        return GradeOutcome::Correct {
            matched: matched.clone(),
        };
    }

    // Tara-dou Correct-grade endings (いかがですか / どうでしょうか) on full-form cards —
    // same acceptance as short-blank seed alts (Ardin 4813775379).
    if let Some(matched) = unit14::tara_dou_correct_ending_variant(&norm_in, &targets) {
        return GradeOutcome::Correct { matched };
    }

    // 0. Pedagogical near-misses (counter sound changes, etc.) → hard Incorrect
    if is_known_incorrect_form(&norm_in, &targets) {
        return GradeOutcome::Incorrect;
    }

    // 0-pre. Unit 15 emoji exact + structural formation errors must run BEFORE
    // Unit 11 near-miss so stem+そう errors on contrast-evidential (e.g. ×降りいそう,
    // ×いそうですです) cannot hit Unit 11's hostless そう synonym path.
    if let Some(matched) = try_unit15_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit15_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit16_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit16_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit17_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    // kata: 方 folds to ほう under normalize_jp; accept trailing かた ↔ 方 only when raw
    // input ends with 方/かた (typed ほう is the wrong reading → Incorrect).
    if let Some(matched) =
        try_unit17_kata_hou_kata_correct(user_input, &norm_in, &targets, grammar_slug)
    {
        return GradeOutcome::Correct { matched };
    }
    // koto-ga-aru-sometimes: こともある(ます)/あった(ました) is Correct (が/も; "also times when"),
    // never AlmostRight[synonym]. Vた+ことがある stays Incorrect below.
    if let Some(matched) = try_unit17_koto_mo_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit17_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit18_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit18_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit19_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit19_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit20_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit20_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit21_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit21_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit22_emoji_exact_correct(&norm_in, &targets, grammar_slug) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit22_structural_error(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) = try_unit23_exact_correct(&norm_in, &targets, grammar_slug, jp_before) {
        return GradeOutcome::Correct { matched };
    }
    if is_unit23_structural_error(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) =
        try_unit24_exact_correct(&norm_in, &targets, grammar_slug, jp_before, jp_after)
    {
        return GradeOutcome::Correct { matched };
    }
    if is_unit24_structural_error(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::Incorrect;
    }
    if let Some(matched) =
        try_unit25_exact_correct(&norm_in, &targets, grammar_slug, jp_before, jp_after)
    {
        return GradeOutcome::Correct { matched };
    }
    if is_unit25_structural_error(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::Incorrect;
    }

    // 0a. Unit 11 near-misses (potential ら抜き / ことができる, そう hearsay, てみる kanji, し register).
    // Exact host-checked transforms of a target, so they cannot overlap the structural checks below.
    if let Some((hint, category)) = try_unit11_near_miss(&norm_in, &targets, _hint) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a2. Unit 12 honorific near-misses (くださる / いただく over-polite or register).
    // Must run before structural Incorrect so matching-direction honorifics are AlmostRight
    // on friend/family cards (senior cards already Correct via seed alts).
    if let Some((hint, category)) = try_unit12_near_miss_raw(&norm_in, &targets, _hint, primary) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a3. Unit 13 volitional / (よ)うと思う / 予定 near-misses (register, prediction).
    if let Some((hint, category)) = try_unit13_near_miss(&norm_in, &targets, _hint) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a4. Unit 14 conditionals (と / ば / たら / なら) — grammatical cross-conditional swaps,
    // ばいい/ばよかった on core ば cards. Must run before structural Incorrect.
    // Gated by grammar_slug so unrelated と/ば/たら cards (to-and, nakereba-naranai, …) stay clear.
    if let Some((hint, category)) =
        try_unit14_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a5. Unit 15 evidential near-misses (かも / そうだ hearsay / ようだ / みたい / らしい).
    if let Some((hint, category)) =
        try_unit15_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a6. Unit 16 part 1 near-misses (てしまう / 自動詞・他動詞 / てある / 開いている vs 開けてある).
    if let Some((hint, category)) =
        try_unit16_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a7. Unit 17 part 1 near-misses (tame-ni / you-ni-purpose / you-ni-suru / contrast-tame-youni).
    if let Some((hint, category)) =
        try_unit17_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a8. Unit 18 part 1 near-misses (passive / causative register + short causative).
    if let Some((hint, category)) =
        try_unit18_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a9. Unit 19 part 1 near-misses (おかげで / せいで / ために cause register).
    if let Some((hint, category)) =
        try_unit19_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a10. Unit 20 topic phrases (について / に関して / に対して / にとって).
    if let Some((hint, category)) =
        try_unit20_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a11. Unit 21 part 1 (うちに↔間に / たとたん↔たら / ところだ on ところに cards).
    if let Some((hint, category)) =
        try_unit21_near_miss(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a12. Unit 22 part 1 (としたら family / としても role reading / にしても on にしては).
    if let Some((hint, category)) = try_unit22_near_miss(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a13. Unit 23 part 1 (べきだ / ことはない / しかない / ことだ and their contrast).
    if let Some((hint, category)) = try_unit23_near_miss(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a14. Unit 24 quoting / naming (という N / ということだ / というのは / ように言う).
    if let Some((hint, category)) = try_unit24_near_miss(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0a15. Unit 25 part 1 (ばかり nothing but / がち / っぽい / だけでなく).
    if let Some((hint, category)) = try_unit25_near_miss(
        &norm_in,
        &targets,
        _hint,
        grammar_slug,
        jp_after,
        jp_before,
        primary,
    ) {
        return GradeOutcome::AlmostRight { hint, category };
    }

    // 0b. Unit 9 obligation / なくてもいい / でしょ synonym transforms (after known_incorrect)
    if let Some(outcome) = try_unit9_obligation_synonym(&norm_in, &targets) {
        return outcome;
    }
    // ないでもいい ↔ なくてもいい (heard near-miss, not hard-fail)
    if targets
        .iter()
        .any(|t| is_naide_mo_ii_near_miss(&norm_in, t))
    {
        return GradeOutcome::AlmostRight {
            hint: "ないでもいい is heard, but the standard form is なくてもいい.".to_string(),
            category: "synonym",
        };
    }

    // 1. Masu-form / て-form stem/formation errors at the conjugation boundary → hard Incorrect
    // Must run before verb-register so ×食べります / ×てくれります are not labelled register.
    // Purpose に+motion dictionary-form leftovers (食べるにいきます vs mixed alt
    // 食べにいきます) also hard-fail — the edit sits before に, not at the polite tail.
    if targets.iter().any(|t| {
        is_masu_stem_boundary_error(&norm_in, t)
            || is_purpose_ni_dict_form_error(&norm_in, t)
            || is_te_form_boundary_error(&norm_in, t)
            || is_plain_form_boundary_error(&norm_in, t)
            || is_unit8_stem_boundary_error(&norm_in, t)
            || is_unit9_stem_boundary_error(&norm_in, t)
    }) || is_unit10_connector_form_error(&norm_in, &targets)
        || is_unit10_stem_boundary_error(&norm_in, &targets)
        || is_unit11_structural_error(&norm_in, &targets, _hint)
        || is_unit12_structural_error_raw(&norm_in, &targets, _hint, primary)
        || is_unit13_structural_error(&norm_in, &targets, _hint)
        || is_unit14_structural_error(&norm_in, &targets, _hint, grammar_slug, jp_after, jp_before)
    {
        return GradeOutcome::Incorrect;
    }

    // 2. Politeness / Register mismatch (exact short pairs first — no suffix swap)
    for &(a, b) in EXACT_REGISTER_PAIRS {
        let na = normalize_jp(a);
        let nb = normalize_jp(b);
        if norm_in == na && targets.contains(&nb) {
            return GradeOutcome::AlmostRight {
                hint: "Almost! Right grammar, wrong register — try the casual / plain form."
                    .to_string(),
                category: "register",
            };
        }
        if norm_in == nb && targets.contains(&na) {
            return GradeOutcome::AlmostRight {
                hint:
                    "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
                        .to_string(),
                category: "register",
            };
        }
    }
    if let Some(user_was_polite) = try_pair_transform(&norm_in, &targets, REGISTER_PAIRS) {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return GradeOutcome::AlmostRight {
            hint: msg.to_string(),
            category: "register",
        };
    }
    // 2b. Verb conjugation-aware polite↔plain (行きました↔行った, 来ません↔来ない, …)
    if let Some(user_was_polite) = try_verb_register_transform(&norm_in, &targets) {
        let msg = if user_was_polite {
            "Almost! Right grammar, wrong register — try the casual / plain form."
        } else {
            "Almost! Right grammar, wrong register — try the polite (〜ます / 〜です) form."
        };
        return GradeOutcome::AlmostRight {
            hint: msg.to_string(),
            category: "register",
        };
    }
    if let Some(hint) = try_unit10_register_transform(&norm_in, &targets) {
        return GradeOutcome::AlmostRight {
            hint,
            category: "register",
        };
    }

    // 3. Tense mismatch (present <-> past)
    if let Some(user_was_present) = try_pair_transform(&norm_in, &targets, TENSE_PAIRS) {
        let msg = if user_was_present {
            "Almost! Check the tense — this sentence needs the past form."
        } else {
            "Almost! Check the tense — this sentence needs the non-past (present/future) form."
        };
        return GradeOutcome::AlmostRight {
            hint: msg.to_string(),
            category: "tense",
        };
    }

    // 4. Polarity mismatch (affirmative <-> negative)
    if let Some(user_was_affirmative) = try_pair_transform(&norm_in, &targets, POLARITY_PAIRS) {
        let msg = if user_was_affirmative {
            "Almost! Check polarity — this sentence needs the negative form."
        } else {
            "Almost! Check polarity — this sentence needs the affirmative form."
        };
        return GradeOutcome::AlmostRight {
            hint: msg.to_string(),
            category: "polarity",
        };
    }
    // Unit 9: た/だほうがいい ↔ ないほうがいい (stem-aware; suffix pairs alone miss onbin stems)
    if targets
        .iter()
        .any(|t| is_hou_ga_ii_polarity_near_miss(&norm_in, t))
    {
        let user_was_affirmative =
            strip_hou_ga_ii_tail(&norm_in).is_some_and(looks_like_plain_past_host);
        let msg = if user_was_affirmative {
            "Almost! Check polarity — this sentence needs the negative form."
        } else {
            "Almost! Check polarity — this sentence needs the affirmative form."
        };
        return GradeOutcome::AlmostRight {
            hint: msg.to_string(),
            category: "polarity",
        };
    }

    // 4b. Unit 10: past + つもり is grammatical but means something different.
    if targets
        .iter()
        .any(|t| is_past_tsumori_meaning_near_miss(&norm_in, t))
    {
        return GradeOutcome::AlmostRight {
            hint: "Almost! Past + つもり is grammatical, but it means 'I thought I had ...'; this card wants an intention / plan.".to_string(),
            category: "synonym",
        };
    }
    // Same verb only: 食べるつもりはない ↔ 食べないつもりです (dictionary host
    // must negate to the card's ない host).
    if let Some((in_host, ja_nai)) = strip_tsumori_denial_host(&norm_in)
        && let Some(expected) = expected_plain_negative(in_host)
        && targets
            .iter()
            .any(|t| t.contains("ないつもり") && strip_tsumori_host(t) == Some(expected.as_str()))
    {
        let hint = if ja_nai {
            "Almost! つもりじゃない is grammatical, but for 'intend not to' this card wants ないつもり."
        } else {
            "Almost! That's the stronger 'no intention' form; this card wants ないつもり."
        };
        return GradeOutcome::AlmostRight {
            hint: hint.to_string(),
            category: "synonym",
        };
    }

    // 4c. Unit 10: short-blank けど / が register-style near-miss (hosts outside the
    // cloze), resolved strictly from targets[0] and partitioned by attachment class.
    if let Some(hint) = try_bare_but_register_near_miss(&norm_in, &targets) {
        return GradeOutcome::AlmostRight {
            hint,
            category: "register",
        };
    }

    // 4d. Unit 10: directional から ↔ ので tone hint. Same host and same
    // attachment (ので↔から, なので↔だから, ですので↔ですから, …) only.
    let reason_family = |s: &str| s.ends_with("ので") || s.ends_with("から");
    let reason_tone_target = if targets.iter().any(|t| is_sequential_kara(t)) {
        None
    } else {
        strip_reason_tail(&norm_in).and_then(|(in_host, in_tail)| {
            targets.iter().find(|t| {
                strip_reason_tail(t).is_some_and(|(t_host, t_tail)| {
                    t_host == in_host
                        && t_tail.ends_with("ので") != in_tail.ends_with("ので")
                        && reason_tails_same_attachment(in_tail, t_tail)
                })
            })
        })
    };
    if let Some(tone_target) = reason_tone_target {
        // Bare から↔ので (both length 2) are tone near-misses on contrast cards, but
        // not on kara-made "from…to" clozes (hints say from/start/until/end …).
        let bare_kara_or_node = (norm_in == "から" || norm_in == "ので")
            && targets.iter().any(|t| t == "から" || t == "ので");
        let kara_made_hint = _hint.contains("from")
            || _hint.contains("start")
            || _hint.contains("until")
            || _hint.contains("end point")
            || _hint.contains("end time");
        let longer = norm_in.chars().count() >= 3
            || targets.iter().any(|t| t.chars().count() >= 3)
            || _hint.contains("apology")
            || _hint.contains("request")
            || _hint.contains("reason")
            || _hint.contains("direct")
            || _hint.contains("soft")
            || _hint.contains("friend")
            || (bare_kara_or_node && !kara_made_hint);
        if longer {
            let hint = if tone_target.ends_with("ので") {
                "Almost! から also means 'because', but this card wants the softer, more explanatory ので."
            } else {
                "Almost! ので also means 'because', but this card wants the more direct から."
            };
            return GradeOutcome::AlmostRight {
                hint: hint.to_string(),
                category: "synonym",
            };
        }
    }

    // 5. Close synonym / confusable grammar point
    // Bare-particle clozes (target == "から" on kara-made) must not treat a bare
    // "ので" as a free "because" synonym retry. Exact target matches count only for
    // multi-character chunks (≥3); short particles must be embedded in a longer
    // answer. Bare inputs are still fine when the target embeds the other form.
    for &(g1, g2, note) in CONFUSABLE_GRAMMAR {
        let n1 = normalize_jp(g1);
        let n2 = normalize_jp(g2);
        // Reason から ↔ ので is fully decided by step 4d (host + attachment aware).
        if reason_family(&n1) && reason_family(&n2) {
            continue;
        }
        let target_form = |hay: &str, needle: &str| {
            if hay == needle {
                return needle.chars().count() >= 3;
            }
            hay.ends_with(needle)
        };
        let target_has_1 = targets.iter().any(|t| target_form(t, &n1));
        let target_has_2 = targets.iter().any(|t| target_form(t, &n2));
        if (target_has_1 && (norm_in == n2 || norm_in.ends_with(&n2)))
            || (target_has_2 && (norm_in == n1 || norm_in.ends_with(&n1)))
        {
            return GradeOutcome::AlmostRight {
                hint: format!("Almost! {}", note),
                category: "synonym",
            };
        }
    }

    // 4b. Unit 8 stem-aware / generic near-misses (before typo forgiveness)
    // てから ↔ たあとで (same host stem; learner's form is also correct Japanese)
    if let Some(target) = targets
        .iter()
        .find(|t| is_te_kara_ato_de_near_miss(&norm_in, t))
    {
        let drills_te_kara = strip_te_kara_stem(target).is_some();
        let hint = if drills_te_kara {
            "Almost! That's also correct Japanese — this card drills てから (finish X, then Y). Use the て-form + から."
        } else {
            "Almost! That's also correct Japanese — this card drills たあとで (after X). Use the た-form + あとで."
        };
        return GradeOutcome::AlmostRight {
            hint: hint.to_string(),
            category: "synonym",
        };
    }
    // たことがある (experience) vs dictionary ことがある ("sometimes")
    if targets
        .iter()
        .any(|t| is_ta_koto_ga_aru_near_miss(&norm_in, t))
    {
        return GradeOutcome::AlmostRight {
            hint: "Almost! Dictionary form marks 'sometimes happens'; life experience needs the past-marked experience pattern.".to_string(),
            category: "synonym",
        };
    }
    // まだ〜ていません (not yet) vs まだ〜ませんでした / なかった (did not)
    if targets
        .iter()
        .any(|t| is_mada_not_yet_near_miss(&norm_in, t))
    {
        return GradeOutcome::AlmostRight {
            hint: "Almost! Not-yet uses the incomplete te-iru negative — past polite negative means 'did not', not 'not yet'.".to_string(),
            category: "synonym",
        };
    }
    // とき relative tense: dictionary+とき ↔ た+とき (same verb stem)
    if targets
        .iter()
        .any(|t| is_toki_relative_tense_near_miss(&norm_in, t))
    {
        return GradeOutcome::AlmostRight {
            hint: "Almost! Check relative tense inside とき — dictionary form means the とき event is not finished yet; past means it already is.".to_string(),
            category: "tense",
        };
    }
    // Unit 9: dictionary + ほうがいい (preference) vs textbook advice た-form + ほうがいい
    let hou_ga_ii_near_targets: Vec<&String> = targets
        .iter()
        .filter(|t| is_dict_vs_ta_hou_ga_ii_near_miss(&norm_in, t))
        .collect();
    if !hou_ga_ii_near_targets.is_empty() {
        let in_polite = hou_ga_ii_is_polite(&norm_in);
        if hou_ga_ii_near_targets
            .iter()
            .any(|t| hou_ga_ii_is_polite(t) == in_polite)
        {
            return GradeOutcome::AlmostRight {
                hint: "For advice, textbooks prefer the た-form + ほうがいい; dictionary + ほうがいい is grammatical but not the standard advice form.".to_string(),
                category: "synonym",
            };
        }
        return GradeOutcome::AlmostRight {
            hint: "Almost! For advice, use the た-form + ほうがいい, and match the card's polite/plain ending.".to_string(),
            category: "register",
        };
    }

    // 6. Minor 1-character kana typo on answers of length >= 3
    // Skip when the edit touches a particle/morpheme, or when the input is a valid
    // accepted form of a *different* grammar point in the curriculum.
    // Exception: fixed non-verb て/で expressions (あとで, おかげで, …) are lexical wholes.
    // A dakuten slip on an internal kana that happens to sit in PARTICLE_MORPHEMES
    // (e.g. と in あとで → あどで) is still a typo — but swaps of the final て/で
    // (あとで → あとに) stay hard Incorrect.
    //
    // Unit 17 note: contrast-made-madeni seeds `までいます`, so te-iru card 住ん___ +
    // までいます (distance-1 from でいます) is no longer typo-AlmostRight — it is
    // Incorrect via `is_other_curriculum_form` (documented in
    // `te_iru_madeni_curriculum_form_blocks_typo_on_deimasu`).
    //
    // 6. Minor 1-character kana typo (Unit 18 already stripped above).
    if norm_in.chars().count() >= 3 && !is_other_curriculum_form(&norm_in, &targets) {
        let typo_hit = targets.iter().any(|t| {
            t.chars().count() >= 3
                && levenshtein_chars(&norm_in, t) == 1
                && (is_fixed_expression_internal_typo(&norm_in, t)
                    || !is_restricted_typo(&norm_in, t))
        });
        if typo_hit {
            return GradeOutcome::AlmostRight {
                hint: "Almost! Looks like a small typo — double-check your kana and try again."
                    .to_string(),
                category: "typo",
            };
        }
    }

    GradeOutcome::Incorrect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_incorrect_json_parses_with_expected_count() {
        init_known_incorrect().expect("known_incorrect.json must parse and validate");
        assert_eq!(known_incorrect_pairs().len(), 1638);
    }

    #[test]
    fn known_incorrect_rejects_bad_pairs() {
        assert!(
            parse_known_incorrect(
                r#"{"groups":[{"label":"x","pairs":[{"wrong":"","correct":"a"}]}]}"#
            )
            .is_err()
        );
        assert!(
            parse_known_incorrect(
                r#"{"groups":[{"label":"x","pairs":[{"wrong":"あ","correct":"あ"}]}]}"#
            )
            .is_err()
        );
        assert!(parse_known_incorrect(r#"{"groups":[{"label":"x","pairs":[{"wrong":"い","correct":"あ"},{"wrong":"い","correct":"あ"}]}]}"#).is_err());
    }

    #[test]
    fn known_incorrect_orphans_match_baseline() {
        use crate::seed_data_extra::{all_seed_grammar, sentences_for_grammar};
        use std::collections::BTreeSet;
        let mut targets = std::collections::HashSet::new();
        for g in all_seed_grammar() {
            for s in sentences_for_grammar(g) {
                targets.insert(normalize_jp(s.answer));
                for alt in s.alt_answers {
                    targets.insert(normalize_jp(alt));
                }
            }
        }
        let current: BTreeSet<String> = known_incorrect_pairs()
            .iter()
            .map(|(_, c)| c.clone())
            .filter(|c| !targets.contains(c))
            .collect();
        let baseline: BTreeSet<String> =
            include_str!("../tests/fixtures/known_incorrect_orphan_baseline.txt")
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(String::from)
                .collect();
        let new: Vec<&String> = current.difference(&baseline).collect();
        let stale: Vec<&String> = baseline.difference(&current).collect();
        assert!(
            new.is_empty(),
            "new known_incorrect orphans (correct form matches no seed sentence answer/alt); add a seed sentence/alt or fix the pair: {new:?}"
        );
        assert!(
            stale.is_empty(),
            "stale entries in tests/fixtures/known_incorrect_orphan_baseline.txt; remove them from the baseline: {stale:?}"
        );
    }

    #[test]
    fn test_srs_promotion_and_burn() {
        let now = Utc::now();
        let t1 = compute_srs_transition(0, 0, false, true, now);
        assert_eq!(t1.new_stage, 1);
        assert!(t1.next_review_at.is_some());

        let t_burn = compute_srs_transition(11, 0, false, true, now);
        assert_eq!(t_burn.new_stage, 12);
        assert!(t_burn.next_review_at.is_none());
    }

    #[test]
    fn test_srs_miss_spawns_ghost_by_intensity() {
        let now = Utc::now();
        let min_t =
            compute_srs_transition_with_intensity(6, 0, false, false, GhostIntensity::Minimal, now);
        assert_eq!(min_t.new_stage, 4);
        assert_eq!(min_t.new_ghost_level, 1);

        let std_t = compute_srs_transition(6, 0, false, false, now);
        assert_eq!(std_t.new_ghost_level, 3);

        let heavy_t =
            compute_srs_transition_with_intensity(6, 0, false, false, GhostIntensity::Heavy, now);
        assert_eq!(heavy_t.new_ghost_level, 4);
    }

    #[test]
    fn test_ghost_review_curing() {
        let now = Utc::now();
        let g1 = compute_srs_transition(4, 3, true, true, now);
        assert_eq!(g1.new_stage, 4);
        assert_eq!(g1.new_ghost_level, 2);

        let g2 = compute_srs_transition(4, 1, true, true, now);
        assert_eq!(g2.new_ghost_level, 0);
        assert!(g2.ghost_due_at.is_none());
    }

    #[test]
    fn test_answer_normalization() {
        let alts = vec!["食べている".to_string(), "たべている".to_string()];
        assert!(check_answer(" たべている。", "たべている", &alts).is_some());
        assert!(check_answer("食べている", "たべている", &alts).is_some());
        assert!(check_answer("タベテイル", "たべている", &alts).is_some());
        assert!(check_answer("のんでいる", "たべている", &alts).is_none());
    }

    #[test]
    fn test_contextual_nuance_grading() {
        // Register mismatch: casual typed when polite expected
        match grade_answer("ている", "ています", &[], "polite • ongoing", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {:?}", other),
        }

        // Tense mismatch: present typed when past expected
        match grade_answer(
            "ています",
            "ていました",
            &[],
            "polite • past continuous",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight, got {:?}", other),
        }

        // Polarity mismatch: affirmative typed when negative expected
        match grade_answer(
            "ことができます",
            "ことができません",
            &[],
            "polite negative",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "polarity"),
            other => panic!("expected polarity AlmostRight, got {:?}", other),
        }

        // Unit 19: wrong polarity せいで on okage-de is hard Incorrect (not confusable synonym).
        assert_eq!(
            grade_answer(
                "せいで",
                "おかげで",
                &[],
                "positive gratitude",
                "okage-de",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );

        // 1-char kana typo
        match grade_answer("ていむす", "ています", &[], "polite", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "typo"),
            other => panic!("expected typo AlmostRight, got {:?}", other),
        }

        // Completely wrong answer -> Incorrect
        assert_eq!(
            grade_answer("まちがい", "ています", &[], "polite", "", "", ""),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_existence_verb_register_pairs() {
        let cases = [
            ("いる", "います"),
            ("ある", "あります"),
            ("ない", "ありません"),
            ("あった", "ありました"),
            ("いなかった", "いませんでした"),
            ("なかった", "ありませんでした"),
        ];
        for (plain, polite) in cases {
            match grade_answer(plain, polite, &[], "polite • existence", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "register",
                    "expected register for {} → {}",
                    plain, polite
                ),
                other => panic!(
                    "expected register AlmostRight for {} → {}, got {:?}",
                    plain, polite, other
                ),
            }
            // Still not Correct — target register is polite
            assert!(
                !matches!(
                    grade_answer(plain, polite, &[], "", "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{} must not grade Correct against {}",
                plain,
                polite
            );
        }
        // Unrelated answer stays Incorrect (not register)
        assert_eq!(
            grade_answer("たべる", "います", &[], "polite", "", "", ""),
            GradeOutcome::Incorrect
        );
        // ない must not fire against non-ありません targets (e.g. い-adj style)
        assert_eq!(
            grade_answer("ない", "たい", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_verb_register_rejects_lossy_onbin_cross_verb() {
        // かいました (買う) must not register-match かいた (書く past kana alt).
        assert_eq!(
            grade_answer(
                "かいました",
                "書いた",
                &["かいた".into()],
                "plain-past",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "かいました must not be register AlmostRight against かいた"
        );
        // かった (買った) must not register-match かりました (借りる).
        assert_eq!(
            grade_answer(
                "かった",
                "借りました",
                &["かりました".into()],
                "polite",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "かった must not be register AlmostRight against かりました"
        );
        // Same-verb register still works.
        for (input, target) in [
            ("かいました", "かった"),
            ("かった", "かいました"),
            ("かりました", "かりた"),
            ("かりた", "かりました"),
            ("書きました", "書いた"),
            ("書いた", "書きました"),
        ] {
            match grade_answer(input, target, &[], "register same-verb", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "register",
                    "{input} vs {target} should stay register AlmostRight"
                ),
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
    }

    #[test]
    fn test_ushiro_fold_and_position_grading() {
        assert_eq!(normalize_jp("後ろ"), "うしろ");
        assert_eq!(normalize_jp("の後ろに"), "のうしろに");
        assert!(matches!(
            grade_answer(
                "の後ろに",
                "の後ろに",
                &["のうしろに".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "のうしろに",
                "の後ろに",
                &["のうしろに".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_kana_kanji_equivalence_positives() {
        assert!(matches!(
            grade_answer("とおもいます", "と思います", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("にちがいない", "に違いない", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("ざるをえなかった", "ざるを得なかった", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("いっぽうだ", "一方だ", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("のがじょうずだった", "のが上手だった", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("にくらべ", "に比べ", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_ni_kakawarazu_vs_ni_mo_kakawarazu_stay_distinct() {
        // も must remain — these are different grammar points.
        assert!(!matches!(
            grade_answer("にかかわらず", "にもかかわらず", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(!matches!(
            grade_answer("にもかかわらず", "にかかわらず", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        // Confusable synonym near-miss is OK
        match grade_answer("にかかわらず", "にもかかわらず", &[], "", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("expected synonym AlmostRight, got {:?}", other),
        }
    }

    #[test]
    fn test_typo_bucket_rejects_particle_and_cross_grammar_edits() {
        // Particle/morpheme single-char diffs → Incorrect (not typo)
        assert_eq!(
            grade_answer("ものを", "ものの", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("あとに", "あとで", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ていますか", "ています", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );

        // True kana typo still works
        match grade_answer("ていむす", "ています", &[], "", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "typo"),
            other => panic!("expected typo AlmostRight, got {:?}", other),
        }

        // Counter sound-change mistakes must not get typo forgiveness
        assert_eq!(
            grade_answer("さんほん", "三本", &["さんぼん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("よんにん", "四人", &["よにん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ににん", "二人", &["ふたり".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("きゅうぼん", "九本", &["きゅうほん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("みつ", "三つ", &["みっつ".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );

        // Near-misses that would otherwise get Levenshtein-1 typo forgiveness
        assert_eq!(
            grade_answer("さんふん", "三分", &["さんぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("いちぷん", "一分", &["いっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じゅうぷん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ろくぷん", "六分", &["ろっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("いっふん", "一分", &["いっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じゅっふん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じっふん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ろっふん", "六分", &["ろっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        // Classic minute misreadings vs kana and kanji targets
        assert_eq!(
            grade_answer("さんぶん", "三分", &["さんぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("さんぶん", "さんぷん", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("いぷん", "一分", &["いっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("いぷん", "いっぷん", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ろぷん", "六分", &["ろっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ろぷん", "ろっぷん", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じゅぷん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じゅぷん",
                "じゅっぷん",
                &["じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "じぷん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("じぷん", "じっぷん", &["じゅっぷん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        // じっぷん is a valid alternate reading, not a known-incorrect form
        assert!(matches!(
            grade_answer(
                "じっぷん",
                "十分",
                &["じゅっぷん".into(), "じっぷん".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        // ななじ is accepted for 七時 (textbook しちじ remains canonical)
        assert!(matches!(
            grade_answer(
                "ななじ",
                "七時",
                &["しちじ".into(), "ななじ".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "しちじ",
                "七時",
                &["しちじ".into(), "ななじ".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));

        // masu-form formation mistakes must not get typo forgiveness
        assert_eq!(
            grade_answer("くます", "来ます", &["きます".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("こます", "来ます", &["きます".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("こました", "来ました", &["きました".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("くました", "来ました", &["きました".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("こません", "来ません", &["きません".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        // Stem-boundary / dictionary-form mistakes (distance-1 near-misses)
        assert_eq!(
            grade_answer(
                "食べります",
                "食べます",
                &["たべます".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "たべります",
                "食べます",
                &["たべます".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "帰えます",
                "帰ります",
                &["かえります".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "帰えませんでした",
                "帰りませんでした",
                &["かえりませんでした".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("読ます", "読みます", &["よみます".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "行ません",
                "行きません",
                &["いきません".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("買ます", "買います", &["かいます".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("すます", "します", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "食べるます",
                "食べます",
                &["たべます".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "かえます",
                "帰ります",
                &["かえります".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("帰ます", "帰ります", &["かえります".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "かえませんでした",
                "帰りませんでした",
                &["かえりませんでした".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "帰ませんでした",
                "帰りませんでした",
                &["かえりませんでした".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );

        // Correct masu answers (kanji + kana alts) still grade Correct
        assert!(matches!(
            grade_answer("食べます", "食べます", &["たべます".into()], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("たべます", "食べます", &["たべます".into()], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "帰ります",
                "帰ります",
                &["かえります".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "かえります",
                "帰ります",
                &["かえります".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("します", "します", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));

        // Non-boundary one-char slip still gets normal typo treatment
        match grade_answer(
            "かあります",
            "帰ります",
            &["かえります".into()],
            "",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "typo"),
            other => panic!(
                "expected typo AlmostRight for mid-stem slip, got {:?}",
                other
            ),
        }

        // に / へ movement destination cards accept either particle
        assert!(matches!(
            grade_answer("へ", "に", &["へ".into()], "go to school", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("に", "へ", &["に".into()], "go to school", "", "", ""),
            GradeOutcome::Correct { .. }
        ));

        // Wrong grammar form — not Correct
        assert!(!matches!(
            grade_answer("てみたい", "てみます", &["てみる".into()], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_near_miss_messages_do_not_leak_target() {
        for &(g1, g2, note) in CONFUSABLE_GRAMMAR {
            assert!(
                !note.contains("try 「") && !note.contains(" — try "),
                "confusable note must not tell the learner what to type: {}",
                note
            );
            // Do not quote either confusable surface form — that leaks the answer family.
            assert!(
                !note.contains(g1) && !note.contains(g2),
                "confusable note must not quote either form ({} / {}): {}",
                g1,
                g2,
                note
            );
        }
    }

    #[test]
    fn test_has_kana_equivalent_path_and_max_retries_export() {
        assert!(has_kana_equivalent_path("と思います"));
        assert!(has_kana_equivalent_path("とおもいます"));
        assert!(has_kana_equivalent_path("一方だ"));
        assert_eq!(MAX_NEAR_MISS_RETRIES, 2);
        // Unmapped content kanji (食) remains after normalize → false
        assert!(!has_kana_equivalent_path("食べている"));
    }

    #[test]
    fn test_unit1_kanji_and_ja_nai_near_miss_grading() {
        assert!(has_kana_equivalent_path("誰"));
        assert!(matches!(
            grade_answer("誰", "だれ", &[], "polite • who", "", "", ""),
            GradeOutcome::Correct { .. }
        ));

        match grade_answer(
            "じゃない",
            "じゃないです",
            &[
                "ではありません".into(),
                "じゃありません".into(),
                "ではないです".into(),
            ],
            "polite",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("polite"),
                    "expected polite register hint, got: {}",
                    hint
                );
            }
            other => panic!("expected register AlmostRight, got {:?}", other),
        }

        match grade_answer(
            "じゃないです",
            "じゃない",
            &["ではない".into()],
            "plain",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("casual") || hint.contains("plain"),
                    "expected casual/plain register hint, got: {}",
                    hint
                );
            }
            other => panic!("expected register AlmostRight, got {:?}", other),
        }

        // Covered via ありません↔ない and ありませんでした↔なかった suffix pairs.
        for (polite, plain) in [
            ("じゃありません", "じゃない"),
            ("ではありません", "ではない"),
            ("じゃありませんでした", "じゃなかった"),
        ] {
            match grade_answer(polite, plain, &[], "plain", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register");
                    assert!(
                        hint.contains("casual") || hint.contains("plain"),
                        "expected casual/plain register hint for {} -> {}, got: {}",
                        polite,
                        plain,
                        hint
                    );
                }
                other => panic!(
                    "expected register AlmostRight for {} -> {}, got {:?}",
                    polite, plain, other
                ),
            }
            match grade_answer(plain, polite, &[], "polite", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register");
                    assert!(
                        hint.contains("polite"),
                        "expected polite register hint for {} -> {}, got: {}",
                        plain,
                        polite,
                        hint
                    );
                }
                other => panic!(
                    "expected register AlmostRight for {} -> {}, got {:?}",
                    plain, polite, other
                ),
            }
        }

        match grade_answer(
            "じゃないです",
            "じゃなかったです",
            &["ではありませんでした".into()],
            "polite past",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight, got {:?}", other),
        }
    }

    fn grade_seed_card(slug: &str, answer: &str, input: &str) -> GradeOutcome {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
        let s = crate::seed_data_extra::sentences_for_grammar(g)
            .into_iter()
            .find(|s| s.answer == answer)
            .unwrap_or_else(|| panic!("missing {slug} card with answer {answer}"));
        let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
        grade_answer(
            input,
            s.answer,
            &alts,
            s.hint,
            slug,
            s.jp_after,
            s.jp_before,
        )
    }

    #[test]
    fn test_unit4_adjective_conjugation_mistakes_grade_incorrect() {
        for (slug, answer, input) in [
            ("na-adjective", "きれいじゃないです", "きれいくないです"),
            ("na-adjective", "きれいでした", "きれいかったです"),
            ("na-adjective", "有名じゃないです", "ゆうめいくないです"),
            ("na-adjective", "有名じゃないです", "有名くないです"),
            ("i-adjective", "よくないです", "いいくないです"),
            ("i-adjective", "よかったです", "いかったです"),
            ("i-adjective", "よかったです", "いいかったです"),
            ("i-adjective", "大きかったです", "おおきいでした"),
            ("i-adjective", "大きかったです", "大きいでした"),
            ("suki-jouzu", "好きじゃないです", "すきくないです"),
            ("suki-jouzu", "好きじゃないです", "好きくないです"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} must not be forgiven against {answer}"
            );
        }

        for (input, target) in [
            ("きれいくない", "きれいじゃない"),
            ("きれいかった", "きれいだった"),
            ("いいくない", "よくない"),
            ("いかった", "よかった"),
            ("すきくない", "すきじゃない"),
            ("ゆうめいくない", "ゆうめいじゃない"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "plain", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must not be forgiven against {target}"
            );
        }
    }

    #[test]
    fn test_unit4_adjective_negatives_accept_every_polite_ending() {
        assert!(has_kana_equivalent_path("有名じゃないです"));
        for (slug, answer, input) in [
            ("i-adjective", "よくないです", "よくありません"),
            ("i-adjective", "おもしろくないです", "おもしろくありません"),
            (
                "i-adjective",
                "おいしくなかったです",
                "おいしくありませんでした",
            ),
            ("na-adjective", "きれいじゃないです", "きれいじゃありません"),
            ("na-adjective", "きれいじゃないです", "きれいではありません"),
            ("na-adjective", "有名じゃないです", "有名じゃありません"),
            ("na-adjective", "有名じゃないです", "ゆうめいじゃないです"),
            ("suki-jouzu", "上手じゃないです", "上手ではありません"),
            ("suki-jouzu", "好きじゃないです", "すきじゃありません"),
            ("suki-jouzu", "好きじゃないです", "好きじゃありません"),
            ("suki-jouzu", "好きじゃないです", "好きではありません"),
            ("i-adjective", "おもしろくないです", "面白くないです"),
            ("i-adjective", "おもしろかったです", "面白かったです"),
            (
                "amari-zenzen",
                "おもしろくなかったです",
                "面白くなかったです",
            ),
            (
                "i-adjective",
                "おいしくなかったです",
                "美味しくなかったです",
            ),
            ("i-adjective", "よくないです", "良くないです"),
            ("i-adjective", "よかったです", "良かったです"),
            ("na-adjective", "ひまじゃないです", "暇じゃないです"),
            ("wo-kudasai", "をください", "を下さい"),
            ("wo-kudasai", "ください", "下さい"),
        ] {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}: {input} should be Correct against {answer}"
            );
        }
    }

    #[test]
    fn test_i_adj_deshita_and_da_are_hard_incorrect() {
        // Ungrammatical い-adj + でした / だ must not get tense/register near-miss.
        for (input, target) in [
            ("高いでした", "高いです"),
            ("たかいでした", "たかいです"),
            ("高いだ", "高いです"),
            ("おもしろくないでした", "おもしろくないです"),
            ("よくないでした", "よくないです"),
            ("おもしろかったでした", "おもしろかったです"),
            ("大きかったでした", "大きかったです"),
            ("よかったでした", "よかったです"),
            ("おいしくなかったでした", "おいしくなかったです"),
            ("おもしろかっただ", "おもしろかったです"),
            ("きれいじゃないだ", "きれいじゃないです"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "polite", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must be Incorrect, not AlmostRight"
            );
        }
        // な-adj / noun + でした / だ remain valid tense/register near-misses.
        match grade_answer("きれいでした", "きれいです", &[], "polite", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for な-adj past, got {other:?}"),
        }
        match grade_answer("きれいだ", "きれいです", &[], "polite", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for な-adj plain, got {other:?}"),
        }
    }

    #[test]
    fn test_masenka_mashou_stem_boundary_hard_incorrect() {
        for (input, target) in [
            ("行くましょう", "行きましょう"),
            ("いくましょう", "行きましょう"),
            ("行ましょう", "行きましょう"),
            ("行くましょうか", "行きましょうか"),
            ("会うましょう", "会いましょう"),
            ("会ましょう", "会いましょう"),
            ("持つましょうか", "持ちましょうか"),
            ("持ましょうか", "持ちましょうか"),
            ("飲むますか", "飲みますか"),
            ("飲ますか", "飲みますか"),
            ("飲むましょうか", "飲みましょうか"),
            ("見るませんか", "見ませんか"),
            ("食べるませんか", "食べませんか"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "polite", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must not get typo forgiveness"
            );
        }
    }

    #[test]
    fn test_unit5_wanting_becoming_mistakes_grade_incorrect() {
        assert!(has_kana_equivalent_path("一番"));
        for (slug, answer, input) in [
            ("naru", "高くなります", "高いなります"),
            ("naru", "高くなります", "高いになります"),
            ("naru", "高くなります", "たかいなります"),
            ("naru", "きれいになります", "きれくなります"),
            ("naru", "きれいになります", "きれいくなります"),
            ("naru", "安くなりません", "安いなりません"),
            ("naru", "安くなりません", "やすいなりません"),
            ("naru", "暖かくなりました", "暖かいなりました"),
            ("naru", "暖かくなりました", "あたたかいなりました"),
            ("ni-iku", "食べに行きます", "食べるに行きます"),
            ("ni-iku", "食べに行きます", "たべるにいきます"),
            // Mixed spellings: Levenshtein-1 from mixed alts (食べにいきます) without
            // the purpose に dict-form structural hard-fail.
            ("ni-iku", "食べに行きます", "食べるにいきます"),
            ("ni-iku", "食べに行きます", "たべるに行きます"),
            ("ni-iku", "買いに来ます", "買うに来ます"),
            ("ni-iku", "買いに来ます", "かうに来ます"),
            ("ni-iku", "買いに来ます", "買うにきます"),
            ("ni-iku", "見に行きます", "見るに行きます"),
            ("ni-iku", "見に行きます", "みるにいきます"),
            ("ni-iku", "見に行きます", "見るにいきます"),
            ("ni-iku", "会いに行きます", "会うに行きます"),
            ("ni-iku", "会いに行きます", "あうにいきます"),
            ("ni-iku", "遊びに行きます", "遊ぶに行きます"),
            ("ni-iku", "遊びに行きます", "あそぶにいきます"),
            ("ni-iku", "遊びに行きます", "あそぶに行きます"),
            ("ni-iku", "取りに帰ります", "取るに帰ります"),
            ("ni-iku", "取りに帰ります", "とるにかえります"),
            ("ni-iku", "取りに帰ります", "とるに帰ります"),
            ("ni-iku", "食べに行きました", "食べるに行きました"),
            ("ni-iku", "食べに行きました", "たべるにいきました"),
            ("ni-iku", "買いに行きません", "買うに行きません"),
            ("ni-iku", "買いに行きません", "かうにいきません"),
            ("tai", "食べたくないです", "食べたいません"),
            ("tai", "食べたくないです", "たべたいません"),
            ("tai", "たいです", "たいます"),
            ("tai", "たいです", "たいでした"),
            ("tai", "たいです", "たいだ"),
            ("tai", "たかったです", "たいでした"),
            ("hoshii", "ほしいです", "ほしいでした"),
            ("hoshii", "ほしいです", "ほしいだ"),
            ("hoshii", "ほしいです", "欲しいでした"),
            ("yori-hou-ga", "安いです", "安いでした"),
            ("yori-hou-ga", "安いです", "安いだ"),
            ("yori-hou-ga", "安いです", "やすいでした"),
            ("yori-hou-ga", "安いです", "やすいだ"),
            (
                "yori-hou-ga",
                "電車のほうが早いです",
                "電車のほうが早いでした",
            ),
            ("yori-hou-ga", "電車のほうが早いです", "電車のほうが早いだ"),
            ("ichiban", "一番安いです", "一番安いでした"),
            ("ichiban", "一番安いです", "一番安いだ"),
            ("ichiban", "一番高いです", "一番高いでした"),
            ("ichiban", "一番高いです", "一番高いだ"),
            ("ichiban", "一番背が高いです", "一番背が高いでした"),
            ("ichiban", "一番背が高いです", "一番背が高いだ"),
            ("ni-iku", "買いに来ます", "買に来ます"),
            ("ni-iku", "買いに来ます", "買にきます"),
            ("ni-iku", "会いに行きます", "会に行きます"),
            ("ni-iku", "会いに行きます", "会にいきます"),
            ("naru", "高くなります", "たかなります"),
            ("naru", "高くなります", "高なります"),
            ("naru", "安くなりません", "やすなりません"),
            ("naru", "安くなりません", "安なりません"),
            ("naru", "暖かくなりました", "あたたかなりました"),
            ("naru", "暖かくなりました", "暖かなりました"),
            ("naru", "よくなります", "よいなります"),
            ("naru", "よくなります", "いいなります"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} must not be forgiven against {answer}"
            );
        }

        // Classic near-misses that are Levenshtein-1 (or pedagogical hard-fails) vs the target.
        for (input, target) in [
            ("たかいなります", "たかくなります"),
            ("たかなります", "たかくなります"),
            ("高なります", "高くなります"),
            ("高いになります", "高くなります"),
            ("きれくなります", "きれいになります"),
            ("たべるたい", "たべたい"),
            ("食べるたいです", "食べたいです"),
            ("たべたいません", "たべたくないです"),
            ("食べたいません", "食べたくないです"),
            ("かうにきます", "かいにきます"),
            ("学生くなります", "学生になります"),
            ("がくせいくなります", "がくせいになります"),
            ("よいなります", "よくなります"),
            ("いいなります", "よくなります"),
            ("やすなりません", "やすくなりません"),
            ("あたたかなりました", "あたたかくなりました"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit5", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must not be forgiven against {target}"
            );
        }

        // な-adj / みたい + でした remain tense near-misses (not blocked by い-adj guard).
        match grade_answer("きれいでした", "きれいです", &[], "unit5", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for きれいでした, got {other:?}"),
        }
        match grade_answer("みたいでした", "みたいです", &[], "unit5", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for みたいでした, got {other:?}"),
        }
    }

    #[test]
    fn test_noun_and_na_adj_ending_i_keep_desu_near_miss() {
        // Trailing い alone must not hard-fail noun / な-adj です↔でした/だ near-misses.
        match grade_answer(
            "がくせいでした",
            "がくせいです",
            &[],
            "noun past",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for がくせいでした, got {other:?}"),
        }
        match grade_answer("せんせいだ", "せんせいです", &[], "noun plain", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for せんせいだ, got {other:?}"),
        }
        match grade_answer("とくいでした", "とくいです", &[], "na-adj past", "", "", "")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for とくいでした, got {other:?}"),
        }
        match grade_answer("きれいでした", "きれいです", &[], "na-adj past", "", "", "")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight for きれいでした, got {other:?}"),
        }
        // Genuine い-adj / たい / ほしい + でした stay hard Incorrect.
        for (input, target) in [
            ("安いでした", "安いです"),
            ("たいでした", "たいです"),
            ("ほしいでした", "ほしいです"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit5", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must stay Incorrect"
            );
        }
    }

    #[test]
    fn test_shizukai_and_nihon_counter_hard_incorrect() {
        assert_eq!(
            grade_answer(
                "静かいです",
                "静かです",
                &["しずかです".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "しずかいです",
                "静かです",
                &["しずかです".into()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("にぼん", "二本", &["にほん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("にぽん", "二本", &["にほん".into()], "", "", "", ""),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_kara_made_bare_node_is_not_because_synonym() {
        // kara-made cloze answers are bare から / まで — ので must not get a free
        // "Both mean 'because'" synonym retry.
        assert_eq!(
            grade_answer("ので", "から", &[], "from • time", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert!(matches!(
            grade_seed_card("kara-made", "から", "ので"),
            GradeOutcome::Incorrect
        ));
        // Longer reason-から answers still get the synonym near-miss when host and
        // attachment match (なので ↔ だから).
        match grade_answer("雨なので", "雨だから", &[], "reason", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("expected synonym AlmostRight for 雨なので↔雨だから, got {other:?}"),
        }
        assert_eq!(
            grade_answer("ので", "雨だから", &[], "reason", "", "", ""),
            GradeOutcome::Incorrect,
            "bare ので cannot replace 雨だから (host and attachment differ)"
        );
    }

    #[test]
    fn test_unit5_polite_alts_and_particle_flexibility() {
        for (slug, answer, input) in [
            ("tai", "食べたくないです", "食べたくありません"),
            ("tai", "食べたくないです", "たべたくありません"),
            ("tai", "たくなかったです", "たくありませんでした"),
            ("hoshii", "ほしくないです", "ほしくありません"),
            ("hoshii", "ほしくありません", "ほしくないです"),
            ("hoshii", "ほしくなかったです", "ほしくありませんでした"),
            ("tai", "が", "を"),
            ("ichiban", "一番安いです", "いちばんやすいです"),
            ("ichiban", "いちばん", "一番"),
            ("ichiban", "一番背が高いです", "一番背がたかいです"),
            ("ichiban", "一番背が高いです", "一番せが高いです"),
            ("ichiban", "一番背が高いです", "いちばんせが高いです"),
            ("naru", "有名になります", "ゆうめいになります"),
            ("naru", "よくなります", "良くなります"),
            ("naru", "きれいになります", "綺麗になります"),
            ("hoshii", "ほしいです", "欲しいです"),
            ("hoshii", "ほしくないです", "欲しくないです"),
            ("hoshii", "ほしかったです", "欲しかったです"),
            (
                "yori-hou-ga",
                "電車のほうが早いです",
                "電車のほうが速いです",
            ),
            ("yori-hou-ga", "どちらが", "どちらのほうが"),
        ] {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}: {input} should be Correct against {answer}"
            );
        }
    }

    #[test]
    fn test_unit5_mixed_kanji_kana_purpose_spellings_grade_correct() {
        // Mixed spellings differ from a full-kanji or full-kana target by one stem
        // character after folding, so without alts the masu stem-boundary guard
        // would hard-fail a correct answer (e.g. 買いにきます vs かいにきます).
        for (slug, answer, input) in [
            ("ni-iku", "買いに来ます", "買いにきます"),
            ("ni-iku", "買いに来ます", "かいに来ます"),
            ("ni-iku", "買いに来ます", "かいにきます"),
            ("ni-iku", "食べに行きます", "食べにいきます"),
            ("ni-iku", "食べに行きます", "たべに行きます"),
            ("ni-iku", "会いに行きます", "会いにいきます"),
            ("ni-iku", "会いに行きます", "あいに行きます"),
            ("ni-iku", "遊びに行きます", "遊びにいきます"),
            ("ni-iku", "遊びに行きます", "あそびに行きます"),
            ("ni-iku", "見に行きます", "見にいきます"),
            ("ni-iku", "見に行きます", "みに行きます"),
            ("ni-iku", "食べに行きました", "食べにいきました"),
            ("ni-iku", "食べに行きました", "たべに行きました"),
            ("ni-iku", "買いに行きません", "買いにいきません"),
            ("ni-iku", "買いに行きません", "かいに行きません"),
            ("ni-iku", "取りに帰ります", "取りにかえります"),
            ("ni-iku", "取りに帰ります", "とりに帰ります"),
        ] {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}: mixed spelling {input} must be Correct against {answer}"
            );
        }
    }

    #[test]
    fn test_unit5_tai_past_vs_tai_deshita() {
        // たい conjugates like an い-adjective: past is たかったです, not ×たいでした.
        // The Unit 4 い-adj + でした hard-fail must not break correct たかったです answers.
        assert!(matches!(
            grade_seed_card("tai", "たかったです", "たかったです"),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "たべたかったです",
                "たべたかったです",
                &[],
                "past desire",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "食べたかったです",
                "食べたかったです",
                &[],
                "past desire",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert_eq!(
            grade_answer(
                "たべたいでした",
                "たべたかったです",
                &["たかったです".into()],
                "past desire",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "×たいでした must hard-fail against たかったです"
        );
        assert_eq!(
            grade_answer(
                "食べたいでした",
                "食べたかったです",
                &[],
                "past desire",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card("tai", "たかったです", "たいでした"),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit6_te_form_mistakes_grade_incorrect() {
        assert!(has_kana_equivalent_path("てください"));
        for (slug, answer, input) in [
            ("te-form", "行って、", "行いて、"),
            ("te-form", "行って、", "いいて"),
            ("te-form", "書いて、", "書って、"),
            ("te-form", "書いて、", "かって"),
            ("te-form", "飲んで、", "飲って、"),
            ("te-form", "飲んで、", "飲みて"),
            ("te-form", "食べて、", "食べって、"),
            ("te-form", "して、", "しって"),
            ("te-kudasai", "書いてください", "書ってください"),
            ("te-kudasai", "書いてください", "かってください"),
            ("te-kudasai", "待ってください", "待ちてください"),
            ("te-kudasai", "待ってください", "まちてください"),
            ("te-kudasai", "飲んでください", "飲ってください"),
            ("te-kudasai", "見てください", "見ってください"),
            ("te-kudasai", "してください", "しってください"),
            ("te-kara", "帰ってから", "帰てから"),
            ("te-kara", "帰ってから", "かえてから"),
            ("te-kara", "飲んでから", "飲ってから"),
            ("te-kara", "見てから", "見ってから"),
            ("te-kara", "してから", "しってから"),
            ("te-kara", "食べてから", "食べってから"),
            ("adj-te", "安くて", "安いで"),
            ("adj-te", "安くて", "やすいで"),
            ("adj-te", "静かで", "静かくて"),
            ("adj-te", "静かで", "しずかくて"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} must not be forgiven against {answer}"
            );
        }

        for (input, target) in [
            ("行いて", "行って"),
            ("いいて", "いって"),
            ("書って", "書いて"),
            ("かって", "かいて"),
            ("飲って", "飲んで"),
            ("飲みて", "飲んで"),
            ("待ちて", "待って"),
            ("待んで", "待って"),
            ("話いて", "話して"),
            ("話って", "話して"),
            ("泳いて", "泳いで"),
            ("死って", "死んで"),
            ("帰て", "帰って"),
            ("入て", "入って"),
            ("見って", "見て"),
            ("食べって", "食べて"),
            ("しって", "して"),
            ("書ってください", "書いてください"),
            ("行いてから", "行ってから"),
            ("食べっています", "食べています"),
            ("安いで", "安くて"),
            ("静かくて", "静かで"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit6", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must not be forgiven against {target}"
            );
        }
    }

    #[test]
    fn test_unit6_te_form_correct_answers_stay_correct() {
        for (slug, answer, input) in [
            ("te-form", "来て、", "来て、"),
            ("te-form", "来て、", "きて、"),
            ("te-form", "行って、", "行って、"),
            ("te-form", "行って、", "いって、"),
            ("te-form", "書いて、", "かいて、"),
            ("te-form", "飲んで、", "のんで、"),
            ("te-form", "食べて、", "たべて、"),
            ("te-form", "して、", "して、"),
            ("te-kudasai", "書いてください", "かいてください"),
            ("te-kudasai", "来てください", "きてください"),
            ("te-kudasai", "飲んでください", "のんでください"),
            ("te-kudasai", "待ってください", "まってください"),
            ("te-kara", "来てから", "きてから"),
            ("te-kara", "食べてから", "たべてから"),
            ("te-kara", "飲んでから", "のんでから"),
            ("te-kara", "帰ってから", "かえってから"),
            ("adj-te", "安くて", "やすくて"),
            ("adj-te", "新しくて", "あたらしくて"),
            ("adj-te", "静かで", "しずかで"),
            ("adj-te", "学生で", "がくせいで"),
            ("te-iru", "結婚しています", "けっこんしています"),
            ("te-iru", "知っています", "しっています"),
            ("te-mo-ii", "てもいいです", "てもいいです"),
            ("te-mo-ii", "てもいいです", "てもよろしいです"),
            ("te-mo-ii", "てもよろしいです", "てもよろしいです"),
            ("te-mo-ii", "てもよろしいです", "てもいいです"),
            ("te-wa-ikenai", "てはいけません", "てはいけません"),
            ("te-wa-ikenai", "ではいけません", "ではいけません"),
        ] {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}: {input} should be Correct against {answer}"
            );
        }
        // Plain てもいい / でもいい keep register AlmostRight (consistent with te-iru / te-wa-ikenai).
        for (input, target) in [("てもいい", "てもいいです"), ("でもいい", "でもいいです")]
        {
            match grade_answer(input, target, &[], "te-mo-ii register", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
    }

    #[test]
    fn test_unit6_te_form_boundary_incorrect() {
        for (input, target) in [
            ("行きて", "行って"),
            ("かいて", "かって"),
            ("待て", "待って"),
            ("くてください", "きてください"),
            ("帰りて", "帰って"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit6 boundary", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must hard-fail against {target}"
            );
            assert!(
                is_te_form_boundary_error(&normalize_jp(input), &normalize_jp(target))
                    || is_known_incorrect_form(&normalize_jp(input), &[normalize_jp(target)]),
                "{input} vs {target} should trip te-boundary or known-incorrect"
            );
        }
    }

    #[test]
    fn test_unit6_te_form_boundary_correct_no_regression() {
        // Accepted kana alts must stay Correct (matched before boundary hard-fail).
        assert!(matches!(
            grade_answer(
                "かいて",
                "書いて",
                &["かいて".into()],
                "write te",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "しって",
                "知って",
                &["しって".into()],
                "know te",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("きて", "来て", &["きて".into()], "come te", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        // Same-script accepted forms are not boundary errors.
        assert!(!is_te_form_boundary_error(
            &normalize_jp("かいて"),
            &normalize_jp("かいて")
        ));
        assert!(!is_te_form_boundary_error(
            &normalize_jp("しって"),
            &normalize_jp("しって")
        ));
        assert!(!is_te_form_boundary_error(
            &normalize_jp("きて"),
            &normalize_jp("きて")
        ));
        assert!(!is_te_form_boundary_error(
            &normalize_jp("いって"),
            &normalize_jp("いって")
        ));
    }

    #[test]
    fn test_te_boundary_skips_non_verb_fixed_expressions() {
        for (input, target) in [
            ("おかけで", "おかげで"),
            ("にとて", "にとって"),
            ("あどで", "あとで"),
            ("によて", "によって"),
        ] {
            assert!(
                !is_te_form_boundary_error(&normalize_jp(input), &normalize_jp(target)),
                "{target} must not trip te-boundary for typo {input}"
            );
            match grade_answer(input, target, &[], "non-verb te-tail", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "typo",
                    "{input} vs {target} should keep typo AlmostRight"
                ),
                other => panic!("expected typo AlmostRight for {input} vs {target}, got {other:?}"),
            }
        }
        // Leading の + fixed expression is also exempt from te-boundary hard-fail.
        assert!(!is_te_form_boundary_error(
            &normalize_jp("のあどで"),
            &normalize_jp("のあとで")
        ));
        // Dakuten-only exemption: wrong leading particle stays Incorrect (not typo).
        for (input, target) in [
            ("をついて", "について"),
            ("がとって", "にとって"),
            ("をよって", "によって"),
            ("あので", "あとで"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "particle swap", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must stay Incorrect (not typo)"
            );
        }
        // 落として is a real te-form — exemption must NOT use bare ends_with("として").
        assert!(
            !is_te_boundary_non_verb_expression(&normalize_jp("落として")),
            "落として must not be treated as a non-verb fixed expression"
        );
    }

    #[test]
    fn test_i_adjective_plain_past_is_register_near_miss() {
        match grade_answer(
            "おもしろかった",
            "おもしろかったです",
            &[],
            "polite past",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        match grade_answer(
            "よかった",
            "よかったです",
            &["良かったです".into()],
            "polite past",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        match grade_answer(
            "おいしくなかった",
            "おいしくなかったです",
            &[],
            "polite past negative",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        assert!(matches!(
            grade_seed_card("i-adjective", "おもしろかったです", "おもしろかった"),
            GradeOutcome::AlmostRight { category, .. } if category == "register"
        ));
    }

    #[test]
    fn test_unit7_plain_form_mistakes_grade_incorrect() {
        for (slug, answer, input) in [
            ("plain-past", "行った", "行いた"),
            ("plain-past", "書いた", "書った"),
            ("plain-past", "飲んだ", "飲った"),
            ("plain-past", "飲んだ", "飲みた"),
            ("plain-past", "よかった", "いいかった"),
            ("plain-nonpast", "しない", "すない"),
            ("plain-nonpast", "しない", "しらない"),
            ("plain-nonpast", "来ない", "きない"),
            ("plain-nonpast", "来ない", "くない"),
            ("naide-kudasai", "食べないでください", "食べなくでください"),
            ("naide-kudasai", "食べないでください", "食べないてください"),
            ("naide-kudasai", "来ないでください", "来ないてください"),
            ("naide-kudasai", "しないでください", "しなくでください"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} must not be forgiven against {answer}"
            );
        }

        for (input, target) in [
            ("行いた", "行った"),
            ("いいた", "いった"),
            ("書った", "書いた"),
            ("かった", "かいた"),
            ("飲みた", "飲んだ"),
            ("飲った", "飲んだ"),
            ("帰た", "帰った"),
            ("かえた", "かえった"),
            ("あらない", "ない"),
            ("あらない", "ありません"), // must stay Incorrect, not register AlmostRight
            ("あらなかった", "なかった"),
            ("あらなかった", "ありませんでした"),
            ("すない", "しない"),
            ("しらない", "しない"),
            ("きない", "こない"),
            ("くない", "こない"),
            ("来なった", "来なかった"),
            ("いいかった", "よかった"),
            ("いくなかった", "よくなかった"),
            ("きれいかった", "きれいだった"),
            ("きれいくない", "きれいじゃない"),
            ("学生んです", "学生なんです"),
            ("静かんです", "静かなんです"),
            ("食べなくでください", "食べないでください"),
            ("食べないてください", "食べないでください"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit7", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must not be forgiven against {target}"
            );
        }
    }

    #[test]
    fn test_unit7_plain_form_correct_answers_stay_correct() {
        for (slug, answer, input) in [
            ("plain-past", "行った", "行った"),
            ("plain-past", "行った", "いった"),
            ("plain-past", "書いた", "かいた"),
            ("plain-past", "飲んだ", "のんだ"),
            ("plain-past", "よかった", "よかった"),
            ("plain-past", "よかった", "良かった"),
            ("plain-past", "食べなかった", "たべなかった"),
            ("plain-nonpast", "来ない", "来ない"),
            ("plain-nonpast", "来ない", "こない"),
            ("plain-nonpast", "しない", "しない"),
            ("plain-nonpast", "買わない", "かわない"),
            ("naide-kudasai", "食べないでください", "たべないでください"),
            ("naide-kudasai", "来ないでください", "こないでください"),
            ("naide-kudasai", "しないでください", "しないでください"),
            ("n-desu", "なんです", "なんです"),
            ("n-desu", "んです", "のです"),
            ("noun-modifier", "作ったケーキ", "つくったケーキ"),
            ("to-itte-ita", "と言いました", "といいました"),
            ("to-itte-ita", "と言いました", "と言っていました"),
            ("to-itte-ita", "と言っていました", "と言いました"),
            ("to-itte-ita", "と言った", "と言っていた"),
            ("casual-speech", "だよ", "だよ"),
            ("casual-speech", "うん", "うん"),
        ] {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}: {input} should be Correct against {answer}"
            );
        }
        // 帰った card may be absent from seeds — still verify kana alt via grade_answer.
        assert!(matches!(
            grade_answer(
                "かえった",
                "帰った",
                &["かえった".into()],
                "plain-past",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));

        // Polite ↔ plain register near-misses (not hard fails), including godan stem changes.
        for (input, target) in [
            ("食べません", "食べない"),
            ("食べない", "食べません"),
            ("しました", "した"),
            ("した", "しました"),
            ("学生です", "学生だ"),
            ("学生だ", "学生です"),
            ("と言いました", "と言った"),
            ("と言った", "と言いました"),
            ("と言っていました", "と言っていた"),
            ("んです", "んだ"),
            ("んだ", "んです"),
            ("なんです", "なんだ"),
            ("行きました", "行った"),
            ("飲みました", "飲んだ"),
            ("書きました", "書いた"),
            ("買いません", "買わない"),
            ("来ません", "来ない"),
            ("来ません", "こない"),
            ("行った", "行きました"),
            ("書かなかった", "書きませんでした"),
            ("はい", "うん"),
            ("いいえ", "ううん"),
            ("ですよ", "だよ"),
            ("だよ", "ですよ"),
            ("ですね", "だね"),
            ("だね", "ですね"),
            // Compound する / てくる
            ("運動します", "運動する"),
            ("運動する", "運動します"),
            ("勉強します", "勉強する"),
            ("持ってきます", "持ってくる"),
            ("持ってくる", "持ってきます"),
            // Ichidan i-row stems (JMdict / allowlist) — both directions
            ("起きる", "起きます"),
            ("起きます", "起きる"),
            ("起きた", "起きました"),
            ("起きました", "起きた"),
            ("借りる", "借ります"),
            ("借ります", "借りる"),
            ("借りた", "借りました"),
            ("借りました", "借りた"),
            ("浴びる", "浴びます"),
            ("浴びます", "浴びる"),
            ("信じる", "信じます"),
            ("信じます", "信じる"),
            ("生きる", "生きます"),
            ("生きます", "生きる"),
            ("かりる", "かります"),
            ("かります", "かりる"),
            // E-row godan kana
            ("かえる", "かえります"),
            ("かえります", "かえる"),
            // できる is ichidan, not で+来る
            ("できます", "できる"),
            ("できる", "できます"),
        ] {
            match grade_answer(input, target, &[], "unit7 register", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "register",
                    "{input} vs {target} should be register AlmostRight"
                ),
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }

        // Casual てい/でい contractions are near-misses, not stem-boundary Incorrect.
        for (input, target) in [
            ("まだ食べてない", "まだ食べていない"),
            ("見てない", "見ていない"),
            ("食べてた", "食べていた"),
            ("食べていた", "食べてた"),
        ] {
            match grade_answer(input, target, &[], "unit7 tei contraction", "", "", "") {
                GradeOutcome::Incorrect => {
                    panic!("{input} vs {target} must not be hard Incorrect (てい contraction)")
                }
                GradeOutcome::AlmostRight { .. } | GradeOutcome::Correct { .. } => {}
            }
        }

        // ×い-adj + だよ/だね must not get a register hint (casual is 高いよ / おいしいね).
        for (input, target) in [
            ("高いだよ", "高いですよ"),
            ("おいしいだね", "おいしいですね"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit7 i-adj da", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must be Incorrect, not register"
            );
        }
        // Classic formation mistakes stay hard Incorrect (KNOWN_INCORRECT runs first).
        assert_eq!(
            grade_answer("行いた", "行った", &[], "unit7", "", "", ""),
            GradeOutcome::Incorrect
        );

        // Suffix-aware register: tense/polarity mismatches must NOT get a register hint.
        for (input, target) in [
            ("行きません", "行った"),
            ("食べます", "食べた"),
            ("行きました", "行かない"),
            ("書きませんでした", "書く"),
        ] {
            match grade_answer(input, target, &[], "unit7 register narrow", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_ne!(
                    category, "register",
                    "{input} vs {target} must not be labelled register (got {category})"
                ),
                GradeOutcome::Incorrect | GradeOutcome::Correct { .. } => {}
            }
        }

        // Malformed stems must stay hard Incorrect (not register).
        for (input, target) in [
            ("わけにはいきない", "わけにはいきません"),
            ("ようになりた", "ようになりました"),
            ("てくれります", "てくれる"),
            ("行きない", "行きません"),
            ("いた", "きました"),
            ("んだ", "みました"),
            ("った", "いました"),
            ("食べていた", "食べてきました"),
            ("行いた", "行きました"),
            ("いいた", "いきました"),
            ("きないでください", "来ないでください"),
            ("撮りないでください", "撮らないでください"),
            ("書きた", "書いた"),
            ("行きった", "行った"),
            ("食べらない", "食べない"),
            ("高いない", "高くない"),
            ("おもしろいかった", "おもしろかった"),
            ("買いた本", "買った本"),
            ("分かりない", "分からない"),
            ("話しなかった", "話しませんでした"),
            ("話しない", "話しません"),
            // み/い allowlist must not make godan む/う stems look ichidan
            ("飲みない", "飲みません"),
            ("飲みなかった", "飲みませんでした"),
            ("飲みた", "飲みました"),
            ("飲みる", "飲みます"),
            ("買いない", "買いません"),
            ("読みない", "読みません"),
            ("読みた", "読みました"),
            ("あらない", "ありません"),
            ("あらなかった", "ありませんでした"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit7 malformed", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must be Incorrect, not register"
            );
        }
        // 買いました must not register-match 書いた via kana かい→かいた
        assert_eq!(
            grade_answer(
                "かいました",
                "書いた",
                &["かいた".into()],
                "unit7 kai",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "かいました vs 書いた must be Incorrect"
        );
    }

    #[test]
    fn test_unit10_grading_rules() {
        for (input, target) in [
            ("学生だので", "学生なので"),
            ("静かだので", "静かなので"),
            ("学生けど", "学生だけど"),
            ("静かけど", "静かだけど"),
            ("高いだけど", "高いけど"),
            ("行きますつもりです", "行くつもりです"),
            ("行くのつもりです", "行くつもりです"),
            ("行かないのつもりです", "行かないつもりです"),
            ("何もあります", "何かあります"),
            ("何もを食べませんでした", "何も食べませんでした"),
            ("どこも行きません", "どこにも行きません"),
            ("どこも行きません", "どこへも行きません"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit10", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must hard-fail"
            );
        }

        match grade_answer(
            "いったつもりです",
            "いくつもりです",
            &[],
            "intention",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => {
                panic!("expected synonym AlmostRight for past+tsumori near-miss, got {other:?}")
            }
        }

        match grade_answer("高いですが", "高いけど", &[], "casual contrast", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for が→けど, got {other:?}"),
        }
        match grade_answer(
            "高いが",
            "高いけど",
            &[],
            "word in blank • casual contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for 高いが→高いけど, got {other:?}"),
        }
        // Short cloze blanks on 高い【けど】: learner types only the connector.
        match grade_answer(
            "が",
            "けど",
            &[],
            "word in blank • casual contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for bare が→けど, got {other:?}"),
        }
        match grade_answer(
            "ですが",
            "けど",
            &[],
            "word in blank • casual contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for bare ですが→けど, got {other:?}"),
        }
        match grade_answer(
            "すみませんけど",
            "すみませんが",
            &[],
            "formal opener",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for けど→が, got {other:?}"),
        }
        match grade_answer(
            "電車が遅れたから",
            "電車が遅れたので",
            &[],
            "polite apology",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("expected synonym AlmostRight for から↔ので, got {other:?}"),
        }

        // R4: bare から↔ので on contrast card → synonym; kara-made "from" → Incorrect.
        match grade_answer(
            "ので",
            "から",
            &[],
            "word in blank • direct, to a friend",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => {
                panic!("expected synonym AlmostRight for bare ので↔から (friend), got {other:?}")
            }
        }
        assert_eq!(
            grade_answer("ので", "から", &[], "from • time", "", "", ""),
            GradeOutcome::Incorrect,
            "kara-made from-hint must still hard-fail bare ので"
        );

        // R5: register near-misses that previously hard-failed.
        match grade_answer(
            "遅れましたので",
            "遅れたので",
            &[],
            "verb in blank • past reason",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for ましたので↔ので, got {other:?}"),
        }
        match grade_answer(
            "降っているが",
            "降っていますが",
            &[],
            "verb in blank • formal contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for ているが↔ていますが, got {other:?}"),
        }
        match grade_answer(
            "降っているけど",
            "降っていますが",
            &[],
            "verb in blank • formal contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => {
                panic!("expected register AlmostRight for ているけど↔ていますが, got {other:?}")
            }
        }
        match grade_answer(
            "なので",
            "ですので",
            &[],
            "word in blank • formal explanation",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for なので↔ですので, got {other:?}"),
        }

        // R6: na-adj / verb 〜けど must not hard-fail; real i-adj だ/く mistakes still do.
        match grade_answer(
            "きれいだけど",
            "きれいですが",
            &[],
            "formal contrast",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for きれいだけど↔ですが, got {other:?}"),
        }
        match grade_answer("行くけど", "行きますが", &[], "formal contrast", "", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight for 行くけど↔行きますが, got {other:?}"),
        }
        assert_eq!(
            grade_answer("高いだけど", "高いけど", &[], "casual", "", "", ""),
            GradeOutcome::Incorrect,
            "高いだけど must stay Incorrect"
        );
        assert_eq!(
            grade_answer("高くけど", "高いけど", &[], "casual", "", "", ""),
            GradeOutcome::Incorrect,
            "高くけど must stay Incorrect"
        );

        for (input, target, alts) in [
            ("学生なので", "学生なので", Vec::<String>::new()),
            ("静かなので", "静かなので", Vec::<String>::new()),
            ("高いですが", "高いですが", Vec::<String>::new()),
            (
                "行くつもりです",
                "行くつもりです",
                vec!["いくつもりです".into()],
            ),
            (
                "行かないつもりです",
                "行かないつもりです",
                vec!["いかないつもりです".into()],
            ),
            (
                "どこにも行きません",
                "どこにも行きません",
                vec!["どこにもいきません".into()],
            ),
            (
                "誰にも会いませんでした",
                "誰にも会いませんでした",
                vec!["だれにもあいませんでした".into()],
            ),
            (
                "日本へ行くつもりです",
                "日本へ行くつもりです",
                vec!["にほんへいくつもりです".into()],
            ),
        ] {
            assert!(
                matches!(
                    grade_answer(input, target, &alts, "unit10 correct", "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should stay Correct against {target}"
            );
        }
    }

    fn assert_almost(outcome: GradeOutcome, want_category: &str, ctx: &str) -> String {
        match outcome {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(
                    category, want_category,
                    "{ctx}: wrong category (hint: {hint})"
                );
                hint
            }
            other => panic!("{ctx}: expected {want_category} AlmostRight, got {other:?}"),
        }
    }

    #[test]
    fn test_unit10_review_round4_kedo_variants_and_tsumori_polarity() {
        for input in ["だけれど", "だけれども"] {
            assert!(
                matches!(
                    grade_seed_card("kedo-ga", "だけど", input),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should be Correct on 学生【だけど】"
            );
        }

        for (answer, input) in [
            ("行くつもりです", "行くつもりはない"),
            ("行くつもりです", "行くつもりはありません"),
            ("辞めるつもりはありません", "辞めるつもりです"),
            ("辞めるつもりはありません", "やめるつもりです"),
            ("辞めるつもりはありません", "辞めるつもりだ"),
            ("買わないつもりです", "買うつもりです"),
        ] {
            assert_eq!(
                grade_seed_card("tsumori", answer, input),
                GradeOutcome::Incorrect,
                "tsumori polarity: {input} vs {answer}"
            );
        }
        assert!(matches!(
            grade_seed_card("tsumori", "行くつもりです", "行くつもりだ"),
            GradeOutcome::Correct { .. }
        ));
        let hint = assert_almost(
            grade_seed_card("tsumori", "行くつもりです", "行くつもり"),
            "register",
            "行くつもり",
        );
        assert!(hint.contains("polite"), "行くつもり hint: {hint}");
        assert!(matches!(
            grade_seed_card("tsumori", "辞めるつもりはありません", "辞めるつもりはない"),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_seed_card("tsumori", "買わないつもりです", "買うつもりはありません"),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit10_review_round4_bare_but_short_blanks() {
        for (answer, input) in [
            ("ですが", "けど"),
            ("ですが", "が"),
            ("だけど", "が"),
            ("だけど", "けど"),
            ("けど", "だが"),
            ("けど", "だけど"),
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", answer, input),
                GradeOutcome::Incorrect,
                "kedo-ga short blank: {input} vs {answer}"
            );
        }
        for (answer, input) in [
            ("ですが", "だけど"),
            ("だけど", "だが"),
            ("けど", "が"),
            ("けど", "ですが"),
        ] {
            assert_almost(
                grade_seed_card("kedo-ga", answer, input),
                "register",
                &format!("kedo-ga short blank: {input} vs {answer}"),
            );
        }
        assert_almost(
            grade_answer(
                "んですけど",
                "んですが",
                &[],
                "word in blank • soft preface",
                "",
                "",
                "",
            ),
            "register",
            "んですけど vs んですが",
        );
        assert_eq!(
            grade_answer("けど", "が", &[], "subject • who exists", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card("contrast-wa-ga-2", "が", "けど"),
            GradeOutcome::Incorrect,
            "雨【が】 is the subject particle, not 'but'"
        );
        assert!(matches!(
            grade_seed_card("kedo-ga", "が", "けど"),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit10_review_round4_sequential_kara_and_reason_hints() {
        for input in ["食べたので", "食べてので", "食べたから"] {
            assert_eq!(
                grade_seed_card("te-kara", "食べてから", input),
                GradeOutcome::Incorrect,
                "te-kara: {input}"
            );
        }
        assert_eq!(
            grade_answer("なので", "それから", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("ので", "それから", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );

        let hint = assert_almost(
            grade_answer("雨ですから", "雨だから", &[], "", "", "", ""),
            "register",
            "雨ですから",
        );
        assert!(
            hint.contains("だから") && !hint.contains("ので"),
            "雨ですから hint: {hint}"
        );
        let hint = assert_almost(
            grade_answer("雨だから", "雨ですから", &[], "", "", "", ""),
            "register",
            "雨だから",
        );
        assert!(
            hint.contains("ですから") && !hint.contains("ので"),
            "雨だから hint: {hint}"
        );
        let hint = assert_almost(
            grade_answer("雨ですので", "雨なので", &[], "", "", "", ""),
            "register",
            "雨ですので",
        );
        assert!(hint.contains("ので"), "雨ですので hint: {hint}");
    }

    #[test]
    fn test_unit10_review_round4_stem_boundary() {
        for (slug, answer, input) in [
            ("tsumori", "買わないつもりです", "買いませんつもりです"),
            ("tsumori", "食べないつもりです", "食べませんつもりです"),
            ("tsumori", "食べないつもりです", "食べるないつもりです"),
            ("tsumori", "行くつもりです", "行きますつもり"),
            ("tsumori", "行くつもりです", "行きつもりです"),
            ("tsumori", "行くつもりです", "行きましたつもりです"),
            ("tsumori", "起きるつもりです", "起きますつもり"),
            ("tsumori", "起きるつもりです", "起きつもりです"),
            (
                "tsumori",
                "辞めるつもりはありません",
                "辞めつもりはありません",
            ),
            ("node", "遅れたので", "遅れったので"),
            ("node", "あるので", "ありので"),
            ("kedo-ga", "降っていますが", "降るていますが"),
            ("kedo-ga", "降っていますが", "降りていますが"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} vs {answer} must hard-fail"
            );
        }

        for input in ["行ったつもりです", "いったつもりです"] {
            assert_almost(
                grade_seed_card("tsumori", "行くつもりです", input),
                "synonym",
                input,
            );
        }
        assert!(matches!(
            grade_seed_card("tsumori", "行くつもりです", "いくつもりだ"),
            GradeOutcome::Correct { .. }
        ));
        for input in ["遅れましたので", "おくれましたので"] {
            assert_almost(
                grade_seed_card("node", "遅れたので", input),
                "register",
                input,
            );
        }
        assert_almost(
            grade_seed_card("node", "遅れたので", "おくれたから"),
            "synonym",
            "おくれたから",
        );
        for input in ["降っているが", "ふっているが"] {
            assert!(
                matches!(
                    grade_seed_card("kedo-ga", "降っていますが", input),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should be Correct"
            );
        }
        for input in ["降っていますけど", "降っているけど", "ふっているけど"]
        {
            assert_almost(
                grade_seed_card("kedo-ga", "降っていますが", input),
                "register",
                input,
            );
        }
    }

    #[test]
    fn test_unit10_review_round4_tsumori_denial_host() {
        for input in [
            "行くつもりはありません",
            "走るつもりじゃない",
            "食べないつもりはありません",
            "食べないつもりじゃない",
            "食べますつもりはありません",
            "食べますつもりじゃない",
            "つもりはない",
            "つもりじゃない",
        ] {
            assert_eq!(
                grade_seed_card("tsumori", "食べないつもりです", input),
                GradeOutcome::Incorrect,
                "食べないつもりです card: {input}"
            );
        }
        for input in [
            "食べるつもりはありません",
            "食べるつもりはない",
            "たべるつもりはない",
            "食べるつもりじゃない",
        ] {
            assert_almost(
                grade_seed_card("tsumori", "食べないつもりです", input),
                "synonym",
                input,
            );
        }
    }

    #[test]
    fn test_unit10_review_round4_reason_host_and_attachment() {
        for (slug, answer, input) in [
            ("node", "あるので", "ないから"),
            ("node", "あるので", "いるから"),
            ("node", "遅れたので", "食べたから"),
            ("node", "遅れたので", "から"),
            ("node", "なので", "から"),
            ("contrast-kara-node", "なので", "から"),
            ("contrast-kara-node", "だから", "ので"),
            ("node", "ので", "だから"),
            ("contrast-kara-node", "から", "なので"),
            ("node", "ですので", "から"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}: {input} vs {answer}"
            );
        }
        assert_eq!(
            grade_answer(
                "ので",
                "雨だから",
                &[],
                "word in blank • direct and urgent",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );

        for (slug, answer, input) in [
            ("node", "あるので", "あるから"),
            ("node", "遅れたので", "遅れたから"),
            ("node", "遅れたので", "おくれたから"),
            ("contrast-kara-node", "なので", "だから"),
            ("contrast-kara-node", "だから", "なので"),
            ("contrast-kara-node", "から", "ので"),
            ("contrast-kara-node", "ので", "から"),
        ] {
            assert_almost(
                grade_seed_card(slug, answer, input),
                "synonym",
                &format!("{slug}: {input} vs {answer}"),
            );
        }
        assert_almost(
            grade_answer(
                "ですから",
                "ですので",
                &[],
                "word in blank • formal explanation",
                "",
                "",
                "",
            ),
            "synonym",
            "ですから vs ですので",
        );
        assert_almost(
            grade_seed_card("node", "ですので", "なので"),
            "register",
            "なので vs ですので",
        );
    }

    #[test]
    fn test_unit10_pr20_strip_but_connector_c16_and_empty_host() {
        // Bare connectors and bare explanatory forms must return None (no fallthrough).
        for bare in [
            "ですが",
            "だけど",
            "だが",
            "ですけど",
            "ですけれど",
            "ですけれども",
            "だけれど",
            "だけれども",
            "けど",
            "けれど",
            "けれども",
            "が",
            "んですが",
            "んですけど",
            "んですけれど",
            "んですけれども",
        ] {
            assert_eq!(
                strip_but_connector(bare),
                None,
                "strip_but_connector({bare:?}) must return None"
            );
        }

        // Pronouns, nominalizers, and bare copula/explanatory stems before が must return None.
        for non_pred in [
            "どれが",
            "どちらが",
            "どちらのほうが",
            "のほうが",
            "のが",
            "それが",
            "これが",
            "あれが",
            "んが",
        ] {
            assert_eq!(
                strip_but_connector(non_pred),
                None,
                "strip_but_connector({non_pred:?}) must return None"
            );
        }

        // Genuine predicate + が must still parse as Formal Bare.
        for pred in [
            "高いが",
            "行くが",
            "降っていますが",
            "降っているが",
            "すみませんが",
            "遅れたが",
            "あるが",
        ] {
            let split = strip_but_connector(pred);
            assert!(
                matches!(
                    split,
                    Some(ButConnectorSplit {
                        style: ButConnectorStyle::Formal,
                        kind: ButConnectorKind::Bare,
                        ..
                    })
                ),
                "strip_but_connector({pred:?}) should parse as Formal Bare, got {split:?}"
            );
        }

        // Empty-host fallthrough leaks and pronoun+けど must hard-fail.
        for (input, target) in [
            ("だだけど", "だけど"),
            ("だだけど", "ですが"),
            ("だだけど", "だが"),
            ("んけど", "んですが"),
            ("んけど", "んですけど"),
            ("どれけど", "どれが"),
            ("どちらのほうけど", "どちらのほうが"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must hard-fail"
            );
        }
    }

    #[test]
    fn test_unit10_pr20_c14_but_attachment_and_register_direction() {
        // Malformed stems (×降っていけど, ×降っていが, ×行きけど) must hard-fail (no typo leak).
        for (input, target) in [
            ("降っていけど", "降っていますが"),
            ("降っていが", "降っていますが"),
            ("降っていが", "降っているが"),
            ("行きけど", "行きますが"),
            ("行きけど", "行くけど"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "verb in blank", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must hard-fail"
            );
        }
        assert_eq!(
            grade_seed_card("kedo-ga", "降っていますが", "降っていが"),
            GradeOutcome::Incorrect,
            "降っていが must not leak to typo on 降っていますが seed card"
        );
        assert_eq!(
            grade_seed_card("kedo-ga", "降っていますが", "降っていけど"),
            GradeOutcome::Incorrect,
            "降っていけど must hard-fail on 降っていますが seed card"
        );

        // Verb + copula けど/が must hard-fail.
        for bad in [
            "降っているだけど",
            "降っているだが",
            "降っているですが",
            "降っているですけど",
            "降っていますだけど",
            "降っていますですが",
            "降っていますだが",
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", "降っていますが", bad),
                GradeOutcome::Incorrect,
                "verb + copula {bad} must hard-fail on 降っていますが seed card"
            );
            assert_eq!(
                grade_answer(bad, "降っていますが", &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "verb + copula {bad} must hard-fail against 降っていますが"
            );
            assert_eq!(
                grade_answer(bad, "降っているが", &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "verb + copula {bad} must hard-fail against 降っているが"
            );
        }

        // Noun + bare けれど/けれども/けど/が (including nouns ending in す like バス).
        for (input, target) in [
            ("学生けれど", "学生だけど"),
            ("学生けれども", "学生だけど"),
            ("学生けれど", "学生ですが"),
            ("学生けれども", "学生ですが"),
            ("学生けど", "学生だけれど"),
            ("学生けど", "学生だけれども"),
            ("学生けど", "学生だが"),
            ("学生けど", "学生ですけど"),
            ("学生が", "学生だけど"),
            ("学生が", "学生ですが"),
            ("学生が", "学生だが"),
            ("バスけど", "バスだけど"),
            ("バスけど", "バスですが"),
            ("バスけれど", "バスだけど"),
            ("バスが", "バスですが"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must hard-fail"
            );
        }

        // Same-style copula register direction: です* -> plain hint, だ* -> polite hint.
        let hint = assert_almost(
            grade_answer("学生ですが", "学生だが", &[], "", "", "", ""),
            "register",
            "学生ですが vs 学生だが",
        );
        assert!(
            hint.contains("plain") || hint.contains("casual"),
            "学生ですが vs 学生だが should cue plain/casual, got: {hint}"
        );
        assert!(
            !hint.contains("polite"),
            "学生ですが vs 学生だが must not ask for polite, got: {hint}"
        );

        let hint = assert_almost(
            grade_answer("学生だが", "学生ですが", &[], "", "", "", ""),
            "register",
            "学生だが vs 学生ですが",
        );
        assert!(
            hint.contains("polite"),
            "学生だが vs 学生ですが should cue polite, got: {hint}"
        );

        let hint = assert_almost(
            grade_answer("学生ですけど", "学生だけど", &[], "", "", "", ""),
            "register",
            "学生ですけど vs 学生だけど",
        );
        assert!(
            hint.contains("plain") || hint.contains("casual"),
            "学生ですけど vs 学生だけど should cue plain/casual, got: {hint}"
        );

        let hint = assert_almost(
            grade_answer("学生だけど", "学生ですけど", &[], "", "", "", ""),
            "register",
            "学生だけど vs 学生ですけど",
        );
        assert!(
            hint.contains("polite"),
            "学生だけど vs 学生ですけど should cue polite, got: {hint}"
        );

        // Neither style nor politeness differs -> no register transform.
        assert_eq!(
            try_unit10_register_transform("学生だけど", &["学生だけれど".to_string()]),
            None,
            "same style and same politeness must not emit register AlmostRight"
        );

        // Positive regressions: い-adj polite copula and な-adj copula register pairs still work.
        assert_almost(
            grade_answer("高いですが", "高いけど", &[], "", "", "", ""),
            "register",
            "高いですが vs 高いけど",
        );
        assert_almost(
            grade_answer("高いですけど", "高いけど", &[], "", "", "", ""),
            "register",
            "高いですけど vs 高いけど",
        );
        assert_almost(
            grade_answer("高いけど", "高いですが", &[], "", "", "", ""),
            "register",
            "高いけど vs 高いですが",
        );
        assert_almost(
            grade_answer("きれいだけど", "きれいですが", &[], "", "", "", ""),
            "register",
            "きれいだけど vs きれいですが",
        );
    }

    #[test]
    fn test_unit10_pr20_c15_short_blank_kedo_ga_classes() {
        // Primary が with alt けど (すみません【が】): copula & explanatory must hard-fail.
        for bad in [
            "ですが",
            "だが",
            "だけど",
            "だけれど",
            "だけれども",
            "ですけど",
            "ですけれど",
            "ですけれども",
            "んですが",
            "んですけど",
            "んですけれど",
            "んですけれども",
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", "が", bad),
                GradeOutcome::Incorrect,
                "すみません【が】 must hard-fail {bad}"
            );
        }
        for ok in ["けど", "けれど", "けれども"] {
            assert!(
                matches!(
                    grade_seed_card("kedo-ga", "が", ok),
                    GradeOutcome::Correct { .. }
                ),
                "すみません【が】 should accept {ok}"
            );
        }

        // Primary けど (高い【けど】): が and polite です* -> register (casual hint); だ* & ん* -> Incorrect.
        for ok_reg in ["が", "ですが", "ですけど", "ですけれど", "ですけれども"]
        {
            let hint = assert_almost(
                grade_seed_card("kedo-ga", "けど", ok_reg),
                "register",
                &format!("高い【けど】 vs {ok_reg}"),
            );
            assert!(
                hint.contains("casual") || hint.contains("plain"),
                "高い【けど】 vs {ok_reg} should cue casual/plain, got: {hint}"
            );
        }
        for bad in [
            "だけど",
            "だけれど",
            "だけれども",
            "だが",
            "んですが",
            "んですけど",
            "んですけれど",
            "んですけれども",
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", "けど", bad),
                GradeOutcome::Incorrect,
                "高い【けど】 must hard-fail {bad}"
            );
        }

        // Primary in copula class (学生【だけど】, 静か【ですが】): only other copula forms allowed.
        for bad in [
            "けど",
            "けれど",
            "けれども",
            "が",
            "んですが",
            "んですけど",
            "んですけれど",
            "んですけれども",
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", "だけど", bad),
                GradeOutcome::Incorrect,
                "学生【だけど】 must hard-fail {bad}"
            );
            assert_eq!(
                grade_seed_card("kedo-ga", "ですが", bad),
                GradeOutcome::Incorrect,
                "静か【ですが】 must hard-fail {bad}"
            );
        }

        // Copula style & politeness directions.
        let hint = assert_almost(
            grade_answer("ですが", "だが", &[], "", "", "", ""),
            "register",
            "ですが vs だが",
        );
        assert!(
            hint.contains("plain") || hint.contains("casual"),
            "hint: {hint}"
        );
        let hint = assert_almost(
            grade_answer("だが", "ですが", &[], "", "", "", ""),
            "register",
            "だが vs ですが",
        );
        assert!(hint.contains("polite"), "hint: {hint}");
        let hint = assert_almost(
            grade_answer("ですけど", "だけど", &[], "", "", "", ""),
            "register",
            "ですけど vs だけど",
        );
        assert!(
            hint.contains("plain") || hint.contains("casual"),
            "hint: {hint}"
        );
        let hint = assert_almost(
            grade_answer("だけど", "ですけど", &[], "", "", "", ""),
            "register",
            "だけど vs ですけど",
        );
        assert!(hint.contains("polite"), "hint: {hint}");
        assert_almost(
            grade_answer("ですけど", "ですが", &[], "", "", "", ""),
            "register",
            "ですけど vs ですが",
        );

        // Primary in explanatory class (質問がある【んですが】): only other ん-forms allowed.
        for bad in [
            "だけど",
            "だけれど",
            "だけれども",
            "ですけど",
            "ですけれど",
            "ですけれども",
            "ですが",
            "だが",
            "けど",
            "けれど",
            "けれども",
            "が",
        ] {
            assert_eq!(
                grade_seed_card("kedo-ga", "んですが", bad),
                GradeOutcome::Incorrect,
                "質問がある【んですが】 must hard-fail {bad}"
            );
        }
        for ok_reg in ["んですけど", "んですけれど", "んですけれども"] {
            assert_almost(
                grade_answer(
                    ok_reg,
                    "んですが",
                    &[],
                    "word in blank • soft preface",
                    "",
                    "",
                    "",
                ),
                "register",
                &format!("{ok_reg} vs んですが (no alts)"),
            );
        }
        assert_almost(
            grade_answer("んですが", "んですけど", &[], "", "", "", ""),
            "register",
            "んですが vs んですけど",
        );
    }

    #[test]
    fn test_unit10_pr20_c19_kedo_variant_matched_alt() {
        assert_eq!(
            grade_seed_card("kedo-ga", "んですが", "んですけれど"),
            GradeOutcome::Correct {
                matched: "んですけど".to_string()
            }
        );
        assert_eq!(
            grade_seed_card("kedo-ga", "んですが", "んですけれども"),
            GradeOutcome::Correct {
                matched: "んですけど".to_string()
            }
        );
        assert_eq!(
            grade_answer(
                "けれど",
                "が",
                &["けど".to_string()],
                "formal opener",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct {
                matched: "けど".to_string()
            }
        );
        assert_eq!(
            grade_answer(
                "けれども",
                "が",
                &["けど".to_string()],
                "formal opener",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct {
                matched: "けど".to_string()
            }
        );
        assert_eq!(
            grade_answer(
                "だけれども",
                "だけど",
                &["ですが".to_string()],
                "",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct {
                matched: "だけど".to_string()
            }
        );
    }

    #[test]
    fn test_unit10_pr20_c4_c12_sequential_kara_and_reason_attachment() {
        // C4: sequential から must reject copula/masu reason forms in step 1 & 2.
        for (input, target) in [
            ("それだから", "それから"),
            ("それですから", "それから"),
            ("食べてだから", "食べてから"),
            ("食べてですから", "食べてから"),
            ("食べてますから", "食べてから"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "sequential kara: {input} vs {target} must hard-fail"
            );
        }
        for bad in ["食べてだから", "食べてですから", "食べてますから"] {
            assert_eq!(
                grade_seed_card("te-kara", "食べてから", bad),
                GradeOutcome::Incorrect,
                "te-kara seed card: {bad} must hard-fail"
            );
        }

        // Empty-host reason short blanks: ONLY なので↔ですので and だから↔ですから.
        for (input, target) in [
            ("ますので", "なので"),
            ("ましたので", "なので"),
            ("ますので", "ですので"),
            ("ましたので", "ですので"),
            ("ますから", "だから"),
            ("ましたから", "だから"),
            ("ますから", "ですから"),
            ("ましたから", "ですから"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "short-blank reason: {input} vs {target} must hard-fail"
            );
        }
        assert_eq!(
            grade_seed_card("node", "なので", "ますので"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card("node", "ですので", "ましたので"),
            GradeOutcome::Incorrect
        );
        for (input, target) in [
            ("なので", "ですので"),
            ("ですので", "なので"),
            ("だから", "ですから"),
            ("ですから", "だから"),
        ] {
            assert_almost(
                grade_answer(input, target, &[], "", "", "", ""),
                "register",
                &format!("short-blank reason register: {input} vs {target}"),
            );
        }

        // Non-empty host attachment errors must hard-fail.
        for (input, target) in [
            ("あるますので", "あるので"),
            ("遅れたましたので", "遅れたので"),
            ("あるなので", "あるので"),
            ("遅れたなので", "遅れたので"),
            ("忙しいなので", "忙しいので"),
            ("忙しいなので", "忙しいですので"),
            ("学生ので", "学生なので"),
            ("学生ので", "学生ですので"),
            ("学生から", "学生だから"),
            ("学生から", "学生ですから"),
            ("雨から", "雨だから"),
            ("雨から", "雨ですから"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "reason attachment error: {input} vs {target} must hard-fail"
            );
        }

        // Legitimate non-empty host reason register near-misses still work.
        for (input, target) in [
            ("遅れましたので", "遅れたので"),
            ("遅れたので", "遅れましたので"),
            ("ありますので", "あるので"),
            ("あるので", "ありますので"),
            ("忙しいですので", "忙しいので"),
            ("忙しいので", "忙しいですので"),
            ("忙しいですから", "忙しいから"),
            ("忙しいから", "忙しいですから"),
            ("雨ですので", "雨なので"),
            ("雨ですから", "雨だから"),
        ] {
            assert_almost(
                grade_answer(input, target, &[], "", "", "", ""),
                "register",
                &format!("valid reason register: {input} vs {target}"),
            );
        }
    }

    /// Alt answers must not share a non-empty prefix/suffix overlap with
    /// `jp_before` (the 高い + 高いけれど class of double-count bug).
    #[test]
    fn test_unit10_seed_alt_no_jp_before_overlap() {
        const UNIT10_SLUGS: &[&str] = &[
            "tsumori",
            "node",
            "kedo-ga",
            "nanika-nanimo",
            "contrast-kara-node",
            "contrast-wa-ga-2",
        ];
        for g in crate::seed_data_extra::all_seed_grammar() {
            if !UNIT10_SLUGS.contains(&g.slug) {
                continue;
            }
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let plain_before = crate::nlp::strip_ruby_text(s.jp_before);
                for alt in s.alt_answers {
                    let alt_plain = crate::nlp::strip_ruby_text(alt);
                    if alt_plain.is_empty() || plain_before.is_empty() {
                        continue;
                    }
                    let before_chars: Vec<char> = plain_before.chars().collect();
                    let alt_chars: Vec<char> = alt_plain.chars().collect();
                    let max = before_chars.len().min(alt_chars.len());
                    for len in 1..=max {
                        let suffix: String =
                            before_chars[before_chars.len() - len..].iter().collect();
                        let prefix: String = alt_chars[..len].iter().collect();
                        assert_ne!(
                            suffix, prefix,
                            "Unit 10 alt overlap: slug={} answer={} alt={} jp_before overlaps alt on {:?}",
                            g.slug, s.answer, alt, suffix
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_unit8_time_experience_grading() {
        // Hard Incorrect: 前に / あとで / ながら / たり formation mistakes
        for (input, target) in [
            ("行った前に", "行く前に"),
            ("食べた前に", "食べる前に"),
            ("いったまえに", "いくまえに"),
            ("行ったまえに", "行くまえに"),
            ("食べる後で", "食べた後で"),
            ("食べるあとで", "食べたあとで"),
            ("たべるあとで", "たべたあとで"),
            ("終わる後で", "終わった後で"),
            ("終わるあとで", "終わったあとで"),
            ("おわるあとで", "おわったあとで"),
            ("食べるながら", "食べながら"),
            ("食べてながら", "食べながら"),
            ("行くながら", "行きながら"),
            ("行ってながら", "行きながら"),
            ("聞くながら", "聞きながら"),
            ("きくながら", "ききながら"),
            ("見るながら", "見ながら"),
            ("みてながら", "みながら"),
            ("みるながら", "みながら"),
            ("見ますながら", "見ながら"),
            ("飲むながら", "飲みながら"),
            ("のんでながら", "のみながら"),
            ("読むたり", "読んだり"),
            ("よむたり", "よんだり"),
            ("読みたり", "読んだり"),
            ("見るたり", "見たり"),
            ("行くたり", "行ったり"),
            ("買うたり", "買ったり"),
            // Wrong verb for てから ↔ たあとで (stems differ)
            ("食べたあとで", "洗ってから"),
            // Wrong verb for experience たことがある (including dict-form wrong verb)
            ("食べたことがある", "行ったことがある"),
            ("食べたことがあります", "行ったことがあります"),
            ("食べることがある", "行ったことがある"),
            ("食べることがあります", "行ったことがあります"),
            // Ungrammatical past must not get toki/ta-koto AlmostRight
            ("行いたとき", "行くとき"),
            ("書ったとき", "書くとき"),
            ("飲ったとき", "飲むとき"),
            ("着ったとき", "着くとき"),
            ("出ったとき", "出るとき"),
            ("行いたことがある", "行くことがある"),
            // Stem-boundary conjugation errors (must not get typo AlmostRight)
            ("行いたことがあります", "行ったことがあります"),
            ("いいたことがあります", "いったことがあります"),
            ("乗たことがありません", "乗ったことがありません"),
            ("乗りたことがありません", "乗ったことがありません"),
            ("見ったことがあります", "見たことがあります"),
            ("着ったことがない", "着たことがない"),
            ("行いたり", "行ったり"),
            ("いいたり", "行ったり"),
            ("行きたり", "行ったり"),
            ("いくたり", "行ったり"),
            ("食べるたり", "食べたり"),
            ("たべるたり", "食べたり"),
            ("買いたり", "買ったり"),
            ("かうたり", "買ったり"),
            ("みるたり", "見たり"),
            ("見ったり", "見たり"),
            ("帰たとき", "帰ったとき"),
            ("かえたとき", "帰ったとき"),
            ("帰りたとき", "帰ったとき"),
            ("着きたとき", "着いたとき"),
            ("帰た時", "帰った時"),
            ("帰りた時", "帰った時"),
            ("着きた時", "着いた時"),
            ("終わたあとで", "終わったあとで"),
            ("終わりたあとで", "終わったあとで"),
            ("すながら", "しながら"),
            ("聞ながら", "聞きながら"),
            ("食べりながら", "食べながら"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit8", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must hard-fail against {target}"
            );
        }

        // AlmostRight: dictionary ことがある vs experience たことがある
        for (input, target) in [
            ("行くことがある", "行ったことがある"),
            ("食べることがある", "食べたことがある"),
            ("勉強することがある", "勉強したことがある"),
            ("勉強したことがある", "勉強することがある"),
            ("行くことがある", "たことがある"),
            ("ことがある", "たことがある"),
            ("行くことがあります", "行ったことがあります"),
            ("ことがあります", "たことがあります"),
        ] {
            match grade_answer(input, target, &[], "unit8 experience", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(
                        category, "synonym",
                        "{input} vs {target} should be synonym AlmostRight"
                    );
                    assert!(
                        hint.contains("sometimes") || hint.contains("experience"),
                        "hint should mention experience vs sometimes: {hint}"
                    );
                }
                other => {
                    panic!("expected synonym AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }

        // AlmostRight: まだ〜ませんでした / なかった vs まだ〜ていません / ていない
        for (input, target) in [
            ("まだ食べませんでした", "まだ食べていません"),
            ("まだたべませんでした", "まだたべていません"),
            ("まだ行きませんでした", "まだ行っていません"),
            ("まだ見ませんでした", "まだ見ていない"),
            ("まだしませんでした", "まだしていません"),
            ("まだ見なかった", "まだ見ていない"),
        ] {
            match grade_answer(input, target, &[], "unit8 mou-mada", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(
                        category, "synonym",
                        "{input} vs {target} should be synonym AlmostRight"
                    );
                    assert!(
                        hint.contains("Not-yet")
                            || hint.contains("not yet")
                            || hint.contains("te-iru"),
                        "hint should explain not-yet te-iru negative: {hint}"
                    );
                }
                other => {
                    panic!("expected synonym AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
        // いる trap: まだいませんでした must NOT forgive against まだいっていません
        assert_eq!(
            grade_answer(
                "まだいませんでした",
                "まだいっていません",
                &[],
                "unit8 mou-mada",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "まだいませんでした vs まだいっていません must not be AlmostRight"
        );
        // Different verbs must stay Incorrect (same-verb near-miss only)
        assert_eq!(
            grade_answer(
                "まだ食べませんでした",
                "まだ行っていません",
                &[],
                "unit8 mou-mada",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect,
            "cross-verb まだ past-neg vs te-iru-neg must not be AlmostRight"
        );
        // Voiced んで / ichidan i-row / kana くる same-verb AlmostRight
        for (input, target) in [
            ("まだ飲みませんでした", "まだ飲んでいません"),
            ("まだ読まなかった", "まだ読んでいない"),
            ("まだ起きませんでした", "まだ起きていません"),
            ("まだ借りませんでした", "まだ借りていません"),
            ("まだこなかった", "まだきていません"),
            ("まだ勉強しなかった", "まだ勉強していません"),
            ("まだ運転しなかった", "まだ運転していません"),
        ] {
            match grade_answer(input, target, &[], "unit8 mou-mada classes", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "synonym",
                    "{input} vs {target} should be synonym AlmostRight"
                ),
                other => {
                    panic!("expected synonym AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }

        // AlmostRight: stem-aware てから ↔ たあとで / た後で / たあと
        for (input, target) in [
            ("したあとで", "してから"),
            ("してから", "したあとで"),
            ("飲んだあとで", "飲んでから"),
            ("飲んでから", "飲んだあとで"),
            ("洗った後で", "洗ってから"),
            ("洗ってから", "洗った後で"),
            ("したあと", "してから"),
        ] {
            match grade_answer(input, target, &[], "unit8 te-kara-ato", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(
                        category, "synonym",
                        "{input} vs {target} should be synonym AlmostRight"
                    );
                    assert!(
                        hint.contains("also correct"),
                        "hint should say the learner's form is also correct: {hint}"
                    );
                    assert!(
                        hint.contains("てから") || hint.contains("あとで"),
                        "hint should mention てから vs たあとで: {hint}"
                    );
                }
                other => {
                    panic!("expected synonym AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
        // Voicing mismatch must stay Incorrect (飲んた / 洗っで)
        for (input, target) in [
            ("飲んたあとで", "飲んでから"),
            ("洗っでから", "洗ったあとで"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit8 te-kara voicing", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must not forgive voicing mismatch"
            );
        }

        // AlmostRight: toki relative tense (dictionary ↔ past, same stem)
        for (input, target) in [
            ("出たとき", "出るとき"),
            ("出るとき", "出たとき"),
            ("帰ったとき", "帰るとき"),
            ("帰るとき", "帰ったとき"),
            ("かえったとき", "かえるとき"),
            ("かえるとき", "かえったとき"),
            ("出た時", "出るとき"),
            ("勉強したとき", "勉強するとき"),
            ("勉強するとき", "勉強したとき"),
            ("食べていたとき", "食べているとき"),
            ("食べているとき", "食べていたとき"),
        ] {
            match grade_answer(input, target, &[], "unit8 toki", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(
                        category, "tense",
                        "{input} vs {target} should be tense AlmostRight"
                    );
                    assert!(
                        hint.contains("とき")
                            || hint.contains("tense")
                            || hint.contains("relative"),
                        "hint should mention relative tense / とき: {hint}"
                    );
                }
                other => {
                    panic!("expected tense AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }

        // Correct: canonical Unit 8 forms (including new primaries/alts)
        for (input, target) in [
            ("行く前に", "行く前に"),
            ("食べる前に", "食べる前に"),
            ("いくまえに", "いくまえに"),
            ("食べたあとで", "食べたあとで"),
            ("食べた後で", "食べたあとで"),
            ("したあと", "したあと"),
            ("食べながら", "食べながら"),
            ("見ながら", "見ながら"),
            ("みながら", "みながら"),
            ("しながら", "しながら"),
            ("行ったり来たりする", "行ったり来たりする"),
            ("行ったことがある", "行ったことがある"),
            ("行ったことがあります", "行ったことがあります"),
            ("まだ食べていません", "まだ食べていません"),
            ("まだしていません", "まだしていません"),
            ("もう食べました", "もう食べました"),
            ("してから", "してから"),
            ("飲んでから", "飲んでから"),
            ("のんでから", "のんでから"),
            ("出るとき", "出るとき"),
            ("帰ったとき", "帰ったとき"),
        ] {
            assert!(
                matches!(
                    grade_answer(input, target, &[], "unit8 correct", "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should be Correct against {target}"
            );
        }

        // Single たり is grammatical — must NOT be listed as a known-incorrect pair.
        assert!(
            !is_known_incorrect_form(
                &normalize_jp("行ったりする"),
                &[normalize_jp("行ったり来たりする")]
            ),
            "行ったりする must not be hard-coded as KNOWN_INCORRECT vs 行ったり来たりする"
        );
    }

    #[test]
    fn test_unit9_ability_advice_grading() {
        // Hard Incorrect: each KNOWN_INCORRECT pair against its paired target
        for (input, target) in [
            // sugiru
            ("高いすぎる", "高すぎる"),
            ("たかいすぎる", "たかすぎる"),
            ("高いすぎます", "高すぎます"),
            ("たかいすぎます", "たかすぎます"),
            ("食べるすぎる", "食べすぎる"),
            ("たべるすぎる", "たべすぎる"),
            ("食べすぎります", "食べすぎます"),
            ("たべすぎります", "たべすぎます"),
            ("すぎります", "すぎます"),
            ("いいすぎる", "よすぎる"),
            ("いいすぎます", "よすぎます"),
            // deshou
            ("学生だでしょう", "学生でしょう"),
            ("がくせいだでしょう", "がくせいでしょう"),
            ("静かだでしょう", "静かでしょう"),
            ("しずかだでしょう", "しずかでしょう"),
            ("行きますでしょう", "行くでしょう"),
            ("いきますでしょう", "いくでしょう"),
            // koto-ga-dekiru
            ("行くことをできる", "行くことができる"),
            ("いくことをできる", "いくことができる"),
            ("行きことができる", "行くことができる"),
            ("いきことができる", "いくことができる"),
            ("行くことをできます", "行くことができます"),
            ("行きことができます", "行くことができます"),
            // hou-ga-ii (なかった vs ない)
            ("なかったほうがいい", "ないほうがいい"),
            ("なかった方がいい", "ない方がいい"),
            ("なかったほうがいいです", "ないほうがいいです"),
            ("飲まなかったほうがいい", "飲まないほうがいい"),
            // nakereba
            ("行かないければなりません", "行かなければなりません"),
            ("行かないければならない", "行かなければならない"),
            ("行かなきゃればならない", "行かなければならない"),
            ("行かなきゃればなりません", "行かなければなりません"),
            ("食べなくければならない", "食べなければならない"),
            ("食べなくければなりません", "食べなければなりません"),
            ("食べなくていけない", "食べなければいけない"),
            ("食べなくていけません", "食べなければいけません"),
            ("行きなければなりません", "行かなければなりません"),
            ("いきなければなりません", "いかなければなりません"),
            ("食べないければいけない", "食べなければいけない"),
            ("たべないければいけない", "たべなければいけない"),
            ("食べないければなりません", "食べなければなりません"),
            ("たべないければなりません", "たべなければなりません"),
            // koto-ga-dekiru extras
            ("話しことができる", "話すことができる"),
            ("はなしことができる", "はなすことができる"),
            ("話すことをできる", "話すことができる"),
            ("はなすことをできる", "はなすことができる"),
            ("話しことができます", "話すことができます"),
            ("話すことをできます", "話すことができます"),
            // nakute-mo-ii hard-fails (ないでもいい is AlmostRight — not listed here)
            ("行くなくてもいい", "行かなくてもいい"),
            ("いくなくてもいい", "いかなくてもいい"),
            ("行かないくてもいい", "行かなくてもいい"),
            ("食べないくてもいい", "食べなくてもいい"),
            ("たべないくてもいい", "たべなくてもいい"),
            ("食べるなくてもいいです", "食べなくてもいいです"),
            ("たべるなくてもいいです", "たべなくてもいいです"),
            // sugiru dictionary leftover
            ("飲むすぎた", "飲みすぎた"),
            ("のむすぎた", "のみすぎた"),
            ("働くすぎます", "働きすぎます"),
            ("はたらくすぎます", "はたらきすぎます"),
            // no-ga jozu / suki
            ("作りますのが上手", "作るのが上手"),
            ("つくりますのがじょうず", "つくるのがじょうず"),
            ("作るのを上手", "作るのが上手"),
            ("つくるのをじょうず", "つくるのがじょうず"),
            ("泳ぐのを好き", "泳ぐのが好き"),
            ("およぐのをすき", "およぐのがすき"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit9", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} must hard-fail against {target}"
            );
        }

        // Correct answers stay Correct (including forms similar to incorrect neighbors)
        for (input, target) in [
            ("高すぎる", "高すぎる"),
            ("食べすぎる", "食べすぎる"),
            ("よすぎる", "よすぎる"),
            ("高すぎます", "高すぎます"),
            ("食べすぎます", "食べすぎます"),
            ("よすぎます", "よすぎます"),
            ("学生でしょう", "学生でしょう"),
            ("静かでしょう", "静かでしょう"),
            ("行くでしょう", "行くでしょう"),
            ("でしょう", "でしょう"),
            ("だろう", "だろう"),
            ("行くことができる", "行くことができる"),
            ("行くことができます", "行くことができます"),
            ("ないほうがいい", "ないほうがいい"),
            ("ないほうがいいです", "ないほうがいいです"),
            ("行ったほうがいい", "行ったほうがいい"),
            ("行ったほうがいいです", "行ったほうがいいです"),
            ("行かなければならない", "行かなければならない"),
            ("行かなければなりません", "行かなければなりません"),
            ("食べなければならない", "食べなければならない"),
            ("食べなければいけない", "食べなければいけない"),
            ("食べなくてもいい", "食べなくてもいい"),
            ("食べなくてもいいです", "食べなくてもいいです"),
        ] {
            assert!(
                matches!(
                    grade_answer(input, target, &[], "unit9 correct", "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{input} should be Correct against {target}"
            );
        }

        // Register: なければなりません ↔ なければならない; でしょう ↔ だろう
        for (input, target) in [
            ("行かなければなりません", "行かなければならない"),
            ("行かなければならない", "行かなければなりません"),
            ("学生でしょう", "学生だろう"),
            ("学生だろう", "学生でしょう"),
            ("でしょう", "だろう"),
            ("だろう", "でしょう"),
        ] {
            match grade_answer(input, target, &[], "unit9 register", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "register",
                    "{input} vs {target} should be register AlmostRight"
                ),
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }

        // Dictionary + ほうがいい vs た-form + ほうがいい → AlmostRight synonym
        for (input, target) in [
            ("行くほうがいい", "行ったほうがいい"),
            ("行ったほうがいい", "行くほうがいい"),
            ("行くほうがいいです", "行ったほうがいいです"),
            ("いくほうがいい", "いったほうがいい"),
            ("寝るほうがいい", "寝たほうがいい"),
            ("飲むほうがいい", "飲んだほうがいい"),
        ] {
            match grade_answer(input, target, &[], "unit9 hou-ga-ii", "", "", "") {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(
                        category, "synonym",
                        "{input} vs {target} should be synonym AlmostRight"
                    );
                    assert!(
                        hint.contains("た-form")
                            || hint.contains("行ったほうがいい")
                            || hint.contains("dictionary"),
                        "hint should explain advice た-form preference: {hint}"
                    );
                }
                other => {
                    panic!("expected synonym AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
        match grade_answer(
            "行くほうがいいです",
            "行ったほうがいい",
            &[],
            "unit9 hou-ga-ii register",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("た-form") && hint.contains("polite/plain"),
                    "hint should merge advice-form and register guidance: {hint}"
                );
            }
            other => panic!(
                "expected register AlmostRight for 行くほうがいいです→行ったほうがいい, got {other:?}"
            ),
        }
        // Must NOT hard-fail as KNOWN_INCORRECT
        assert!(
            !is_known_incorrect_form(
                &normalize_jp("行くほうがいい"),
                &[normalize_jp("行ったほうがいい")]
            ),
            "行くほうがいい must not be listed as KNOWN_INCORRECT vs 行ったほうがいい"
        );

        // Obligation / nakute-mo-ii / deshou synonyms → Correct (same politeness) or register
        for (input, target) in [
            ("行かないといけません", "行かなければなりません"),
            ("食べなきゃ", "食べなければいけない"),
            ("食べなくちゃいけない", "食べなければいけない"),
            ("食べなくてはなりません", "食べなければなりません"),
            ("食べなきゃいけません", "食べなければなりません"),
            ("食べなくちゃいけません", "食べなければなりません"),
            ("食べなきゃならない", "食べなければならない"),
            ("食べなくちゃならない", "食べなければならない"),
            ("食べなくてもかまいません", "食べなくてもいいです"),
            ("食べなくていい", "食べなくてもいい"),
            ("でしょ", "でしょう"),
            ("学生でしょ", "学生でしょう"),
            ("行くでしょ", "行くでしょう"),
        ] {
            assert!(
                matches!(
                    grade_answer(input, target, &[], "unit9 synonym", "", "", ""),
                    GradeOutcome::Correct { .. }
                        | GradeOutcome::AlmostRight {
                            category: "register",
                            ..
                        }
                ),
                "{input} vs {target} should be Correct or register AlmostRight, got {:?}",
                grade_answer(input, target, &[], "unit9 synonym", "", "", "")
            );
        }
        // Same-register obligation / nakute-mo-ii / deshou must be Correct
        for (input, target) in [
            ("行かないといけません", "行かなければなりません"),
            ("食べなくてはなりません", "食べなければなりません"),
            ("食べなくてもかまいません", "食べなくてもいいです"),
            ("食べなくていい", "食べなくてもいい"),
            ("でしょ", "でしょう"),
            ("学生でしょ", "学生でしょう"),
        ] {
            assert!(
                matches!(
                    grade_answer(input, target, &[], "unit9 synonym correct", "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{input} vs {target} should be Correct, got {:?}",
                grade_answer(input, target, &[], "unit9 synonym correct", "", "", "")
            );
        }
        assert!(
            matches!(
                grade_answer(
                    "行かなくちゃいけない",
                    "行かなければなりません",
                    &[
                        "行かなければならない".to_string(),
                        "行かないといけない".to_string()
                    ],
                    "unit9 obligation accepted alt",
                    "",
                    "",
                    ""
                ),
                GradeOutcome::Correct { .. }
            ),
            "same-register accepted alt on a polite main answer should be Correct"
        );
        assert!(
            matches!(
                grade_answer(
                    "こなくていい",
                    "こなくてもいいです",
                    &[
                        "こなくてもいい".to_string(),
                        "こなくてもかまわない".to_string()
                    ],
                    "unit9 nakute accepted alt",
                    "",
                    "",
                    ""
                ),
                GradeOutcome::Correct { .. }
            ),
            "same-register accepted alt on a polite main answer should be Correct"
        );

        // ないでもいい → AlmostRight synonym (not Incorrect)
        match grade_answer(
            "食べないでもいい",
            "食べなくてもいい",
            &[],
            "unit9 naide",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(
                    hint.contains("ないでもいい") && hint.contains("なくてもいい"),
                    "hint={hint}"
                );
            }
            other => panic!("食べないでもいい should be synonym AlmostRight, got {other:?}"),
        }
        match grade_answer(
            "行かないでもいい",
            "行かなくてもいい",
            &[],
            "unit9 naide",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("行かないでもいい should be synonym AlmostRight, got {other:?}"),
        }
        match grade_answer(
            "ないでもいいです",
            "なくてもいいです",
            &[],
            "unit9 naide bare",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("ないでもいいです should be synonym AlmostRight, got {other:?}"),
        }
        // 食べないくてもいい remains hard Incorrect
        assert_eq!(
            grade_answer(
                "食べないくてもいい",
                "食べなくてもいい",
                &[],
                "unit9",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );

        // Polarity: 飲んだほうがいい ↔ 飲まないほうがいい
        match grade_answer(
            "飲んだほうがいい",
            "飲まないほうがいい",
            &[],
            "unit9 polarity",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "polarity"),
            other => panic!("expected polarity AlmostRight, got {other:?}"),
        }
        match grade_answer("きたほうがいい", "こないほうがいい", &[], "t", "", "", "")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "polarity"),
            other => panic!(
                "expected polarity AlmostRight for きたほうがいい→こないほうがいい, got {other:?}"
            ),
        }
        assert_eq!(
            grade_answer(
                "行ったほうがいい",
                "行わないほうがいい",
                &[],
                "t",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        match grade_answer("ないといけない", "なければなりません", &[], "t", "", "", "")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!(
                "expected register AlmostRight for ないといけない→なければなりません, got {other:?}"
            ),
        }
        match grade_answer("なきゃ", "なければならない", &[], "t", "", "", "") {
            GradeOutcome::Correct { .. } => {}
            other => panic!("expected Correct for なきゃ→なければならない, got {other:?}"),
        }
        for (input, target) in [
            ("高くすぎる", "高すぎる"),
            ("高くすぎます", "高すぎます"),
            ("飲むすぎました", "飲みすぎました"),
            ("働くすぎる", "働きすぎる"),
            ("飲みないほうがいい", "飲まないほうがいい"),
            ("飲むないほうがいい", "飲まないほうがいい"),
            ("行きたほうがいい", "行ったほうがいい"),
            ("食べるなければなりません", "食べなければなりません"),
            ("食べないければならない", "食べなければならない"),
            ("食べなくければいけない", "食べなければいけない"),
            ("行かなくければなりません", "行かなければなりません"),
            ("きなくてもいいです", "こなくてもいいです"),
            ("くなくてもいいです", "こなくてもいいです"),
            ("こないくてもいい", "こなくてもいい"),
            ("行きでしょう", "行くでしょう"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "unit9 boundary", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} should be hard Incorrect against {target}"
            );
        }

        // Opposite obligation meanings: hard Incorrect (not confusable synonym)
        assert_eq!(
            grade_answer(
                "なくてもいい",
                "てはいけません",
                &[],
                "unit9 opposite",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "てはいけません",
                "なくてもいい",
                &[],
                "unit9 opposite",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );

        // Wrong pairings don't fire: is_known_incorrect_form requires the paired target.
        assert!(
            !is_known_incorrect_form(
                &normalize_jp("高いすぎる"),
                &[normalize_jp("食べることができる")]
            ),
            "高いすぎる must not hard-fail via KNOWN_INCORRECT against an unrelated target"
        );
        assert!(
            is_known_incorrect_form(&normalize_jp("高いすぎる"), &[normalize_jp("高すぎる")]),
            "高いすぎる must hard-fail via KNOWN_INCORRECT against 高すぎる"
        );
    }

    #[test]
    fn test_every_seeded_sentence_grades_correct_including_kana_fold() {
        for g in crate::seed_data_extra::all_seed_grammar() {
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();

                match grade_answer(s.answer, s.answer, &alts, s.hint, "", "", "") {
                    GradeOutcome::Correct { .. } => {}
                    other => panic!(
                        "primary failed for {}: answer={} got {:?}",
                        g.slug, s.answer, other
                    ),
                }

                let kana = normalize_jp(s.answer);
                if kana != normalize_jp("") {
                    match grade_answer(&kana, s.answer, &alts, s.hint, "", "", "") {
                        GradeOutcome::Correct { .. } => {}
                        other => panic!(
                            "kana-fold primary failed for {}: answer={} kana={} got {:?}",
                            g.slug, s.answer, kana, other
                        ),
                    }
                }

                for alt in s.alt_answers {
                    match grade_answer(alt, s.answer, &alts, s.hint, "", "", "") {
                        GradeOutcome::Correct { .. } => {}
                        other => panic!(
                            "alt failed for {}: alt={} primary={} got {:?}",
                            g.slug, alt, s.answer, other
                        ),
                    }
                    let alt_kana = normalize_jp(alt);
                    match grade_answer(&alt_kana, s.answer, &alts, s.hint, "", "", "") {
                        GradeOutcome::Correct { .. } => {}
                        other => panic!(
                            "kana-fold alt failed for {}: alt={} kana={} got {:?}",
                            g.slug, alt, alt_kana, other
                        ),
                    }
                }
            }
        }
    }

    #[test]
    fn kanji_to_kana_taeru_does_not_double_e() {
        assert_eq!(normalize_jp("に堪える"), "にたえる");
        assert_eq!(normalize_jp("に耐える"), "にたえる");
        assert!(matches!(
            grade_answer("にたえる", "に堪える", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(!matches!(
            grade_answer("にたええる", "に堪える", &[], "", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn mashita_register_distinguishes_ichidan_vs_godan() {
        // Ichidan 起きる/過ぎる/浴びる must reject godan-style onbin forms.
        assert_eq!(
            grade_answer("起いた", "起きました", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("過いだ", "過ぎました", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("浴んだ", "浴びました", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        // Godan 書く/飲む must reject ichidan-style stem+た forms.
        assert_eq!(
            grade_answer("書きた", "書きました", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("飲みた", "飲みました", &[], "", "", "", ""),
            GradeOutcome::Incorrect
        );
        // Legitimate register swaps still grade AlmostRight { category: "register" }.
        for (input, target) in [
            ("起きた", "起きました"),
            ("過ぎた", "過ぎました"),
            ("浴びた", "浴びました"),
            ("書いた", "書きました"),
            ("飲んだ", "飲みました"),
            ("泳いだ", "泳ぎました"),
            ("おきた", "おきました"),
            ("おいた", "おきました"),
        ] {
            match grade_answer(input, target, &[], "", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "register", "{input} vs {target}");
                }
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
    }

    #[test]
    fn expected_plain_past_and_negative_handle_aru_and_te_compounds() {
        assert_eq!(expected_plain_negative("ある").as_deref(), Some("ない"));
        assert_eq!(expected_plain_past("ある").as_deref(), Some("あった"));

        assert_eq!(
            expected_plain_past("持って行く").as_deref(),
            Some("持って行った")
        );
        assert_eq!(
            expected_plain_negative("持って行く").as_deref(),
            Some("持って行かない")
        );
        assert_eq!(
            expected_plain_past("持っていく").as_deref(),
            Some("持っていった")
        );
        assert_eq!(
            expected_plain_negative("持っていく").as_deref(),
            Some("持っていかない")
        );

        assert_eq!(
            expected_plain_past("持ってくる").as_deref(),
            Some("持ってきた")
        );
        assert_eq!(
            expected_plain_negative("持ってくる").as_deref(),
            Some("持ってこない")
        );
        assert_eq!(
            expected_plain_past("持って来る").as_deref(),
            Some("持って来た")
        );
        assert_eq!(
            expected_plain_negative("持って来る").as_deref(),
            Some("持って来ない")
        );
    }

    #[test]
    fn non_i_adj_kana_words_allow_copula_register_swaps() {
        for (input, target) in [
            ("一時間くらいだ", "一時間くらいです"),
            ("あんないなので", "あんないですので"),
            ("あんないだ", "あんないです"),
            ("けいたいだ", "けいたいです"),
            ("だいたいだ", "だいたいです"),
        ] {
            match grade_answer(input, target, &[], "", "", "", "") {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "register", "{input} vs {target}");
                }
                other => {
                    panic!("expected register AlmostRight for {input} vs {target}, got {other:?}")
                }
            }
        }
        match grade_answer(
            "一時間くらいでした",
            "一時間くらいです",
            &[],
            "",
            "",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => {
                assert_eq!(category, "tense");
            }
            other => panic!("expected tense AlmostRight for 一時間くらいでした, got {other:?}"),
        }

        // Real i-adjective and verb-negative mistakes must stay hard Incorrect.
        for (input, target) in [
            ("高いだ", "高いです"),
            ("高いでした", "高いです"),
            ("高いなので", "高いですので"),
            ("行かないだ", "行かないです"),
            ("食べないでした", "食べないです"),
            ("しないだ", "しないです"),
            ("いちばんたかいでした", "いちばんたかいです"),
            ("まだいいだ", "まだいいです"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target} must stay Incorrect"
            );
        }
    }

    // ---------------------------------------------------------------------
    // Unit 11: potential / ようになる / そう (appearance) / てみる / し-listing
    // ---------------------------------------------------------------------

    fn assert_seed_incorrect(slug: &str, answer: &str, inputs: &[&str]) {
        for input in inputs {
            assert_eq!(
                grade_seed_card(slug, answer, input),
                GradeOutcome::Incorrect,
                "{slug}/{answer}: {input} must be hard Incorrect"
            );
        }
    }

    fn assert_seed_correct(slug: &str, answer: &str, inputs: &[&str]) {
        for input in inputs {
            assert!(
                matches!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Correct { .. }
                ),
                "{slug}/{answer}: {input} must stay Correct"
            );
        }
    }

    fn assert_direct_incorrect(primary: &str, hint: &str, inputs: &[&str]) {
        assert_direct_incorrect_ctx(primary, hint, "", "", inputs);
    }

    fn assert_direct_incorrect_ctx(
        primary: &str,
        hint: &str,
        grammar_slug: &str,
        jp_after: &str,
        inputs: &[&str],
    ) {
        for input in inputs {
            assert_eq!(
                grade_answer(input, primary, &[], hint, grammar_slug, jp_after, ""),
                GradeOutcome::Incorrect,
                "{primary}: {input} must be hard Incorrect"
            );
        }
    }

    fn almost_seed(slug: &str, answer: &str, input: &str, category: &str) -> String {
        assert_almost(
            grade_seed_card(slug, answer, input),
            category,
            &format!("{slug}/{answer}: {input}"),
        )
    }

    fn almost_direct(primary: &str, hint: &str, input: &str, category: &str) -> String {
        almost_direct_ctx(primary, hint, "", "", input, category)
    }

    fn almost_direct_ctx(
        primary: &str,
        hint: &str,
        grammar_slug: &str,
        jp_after: &str,
        input: &str,
        category: &str,
    ) -> String {
        assert_almost(
            grade_answer(input, primary, &[], hint, grammar_slug, jp_after, ""),
            category,
            &format!("{primary}: {input}"),
        )
    }

    #[test]
    fn test_unit11_potential_correct_forms_stay_correct() {
        assert_seed_correct("potential", "話せます", &["話せます", "はなせます"]);
        assert_seed_correct("potential", "読めません", &["読めません", "よめません"]);
        assert_seed_correct(
            "potential",
            "食べられますか",
            &["食べられますか", "たべられますか"],
        );
        assert_seed_correct(
            "potential",
            "来られますか",
            &["来られますか", "こられますか"],
        );
        assert_seed_correct("potential", "できます", &["できます"]);
        assert_seed_correct("potential", "帰れますか", &["帰れますか", "かえれますか"]);
        assert_seed_correct("potential", "走れる", &["走れる", "はしれる"]);
        assert_seed_correct(
            "potential",
            "食べられない",
            &["食べられない", "たべられない"],
        );
        for (answer, hint) in [
            ("書けます", "polite • can write"),
            ("食べられません", "polite negative • cannot eat"),
            ("こられます", "polite • can come"),
            ("来られます", "polite • can come"),
            ("運転できます", "polite • can drive"),
            ("帰れます", "polite • can get home"),
            ("見えます", "polite • can see (visible)"),
            ("聞こえます", "polite • can hear (audible)"),
            ("聞けます", "polite • can listen"),
            ("読める", "casual • can read"),
            ("取れる", "casual • can take"),
        ] {
            assert!(
                matches!(
                    grade_answer(answer, answer, &[], hint, "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{answer} must stay Correct"
            );
        }
    }

    #[test]
    fn test_unit11_potential_ra_nuki_is_register_almost_right() {
        let hint = almost_seed("potential", "食べられますか", "食べれますか", "register");
        assert!(
            hint.contains(
                "食べれる is common in casual speech (ら抜き), but the standard form is 食べられる."
            ),
            "{hint}"
        );
        almost_seed("potential", "食べられない", "食べれない", "register");
        let hint = almost_seed("potential", "来られますか", "来れますか", "register");
        assert!(
            hint.contains(
                "来れる is common in casual speech (ら抜き), but the standard form is 来られる."
            ),
            "{hint}"
        );
        let hint = almost_seed("potential", "来られますか", "これますか", "register");
        assert!(
            hint.contains("これる") && hint.contains("こられる"),
            "{hint}"
        );

        for (primary, input, base) in [
            ("見られる", "見れる", "見"),
            ("見られます", "見れます", "見"),
            ("食べられない", "食べれない", "食べ"),
            ("起きられました", "起きれました", "起き"),
            ("来られる", "来れる", "来"),
            ("こられる", "これる", "こ"),
        ] {
            let hint = almost_direct(primary, "casual • can do", input, "register");
            assert!(
                hint.contains(&format!("{base}れる is common in casual speech (ら抜き)"))
                    && hint.contains(&format!("the standard form is {base}られる.")),
                "{primary}: {hint}"
            );
        }

        // Godan potentials have no ら to drop, and a different host never qualifies.
        for (primary, input) in [("帰れる", "帰る"), ("取れる", "取る")] {
            assert!(
                !matches!(
                    grade_answer(input, primary, &[], "casual • can do", "", "", ""),
                    GradeOutcome::AlmostRight {
                        category: "register",
                        ..
                    }
                ),
                "{input} on {primary} must not be a ら抜き register near-miss"
            );
        }
        assert_direct_incorrect("見られる", "casual • can watch", &["食べれる", "着れる"]);
        // Passive-ish cards (no ability cue) are not ら抜き potentials.
        assert!(!matches!(
            grade_answer(
                "食べれる",
                "食べられる",
                &[],
                "passive • is eaten",
                "",
                "",
                ""
            ),
            GradeOutcome::AlmostRight {
                category: "register",
                ..
            }
        ));
    }

    #[test]
    fn test_unit11_potential_wrong_group_and_double_potential_hard_incorrect() {
        assert_seed_incorrect(
            "potential",
            "読めません",
            &[
                "読まれません",
                "読めれません",
                "読みれません",
                "読まりません",
                "よまれません",
            ],
        );
        assert_seed_incorrect(
            "potential",
            "帰れますか",
            &[
                "帰られますか",
                "帰れれますか",
                "帰りれますか",
                "帰らりますか",
                "かえられますか",
            ],
        );
        assert_seed_incorrect(
            "potential",
            "話せます",
            &["話されます", "話せれます", "話しれます", "話さります"],
        );
        assert_seed_incorrect(
            "potential",
            "走れる",
            &["走られる", "走れれる", "走りれる", "走らる"],
        );
        assert_seed_incorrect(
            "potential",
            "食べられますか",
            &["食べられれますか", "食べれれますか"],
        );
        assert_seed_incorrect("potential", "食べられない", &["食べられれない"]);
        assert_seed_incorrect(
            "potential",
            "来られますか",
            &[
                "きられますか",
                "くられますか",
                "こられれますか",
                "来られれますか",
                "くれますか",
            ],
        );
        assert_seed_incorrect(
            "potential",
            "できます",
            &[
                "しれます",
                "すれます",
                "されます",
                "できれます",
                "しられます",
            ],
        );

        assert_direct_incorrect(
            "書ける",
            "casual • can write",
            &["書けれる", "書かれる", "書きれる", "書かる"],
        );
        assert_direct_incorrect(
            "泳げる",
            "casual • can swim",
            &["泳ぎれる", "泳がれる", "泳げれる", "泳がる"],
        );
        assert_direct_incorrect(
            "読める",
            "casual • can read",
            &["読まれる", "読めれる", "読みれる", "読まる"],
        );
        assert_direct_incorrect(
            "帰れる",
            "casual • can get home",
            &["帰られる", "帰れれる", "帰りれる"],
        );
        assert_direct_incorrect(
            "来られる",
            "casual • can come",
            &["きられる", "くられる", "こられれる", "くれる"],
        );
        assert_direct_incorrect(
            "こられる",
            "casual • can come",
            &["きられる", "くられる", "こられれる", "くれる", "これれる"],
        );
        assert_direct_incorrect(
            "できる",
            "casual • can do",
            &["しれる", "すれる", "される", "できれる", "しられる"],
        );
        assert_direct_incorrect(
            "運転できます",
            "polite • can drive",
            &["運転しれます", "運転されます", "運転できれます"],
        );
        assert_direct_incorrect(
            "見える",
            "casual • can see (visible)",
            &["見えられる", "見えれる"],
        );
        assert_direct_incorrect(
            "読めない",
            "casual negative • cannot read",
            &["読まれない", "読めれない", "読みれない", "読まらない"],
        );
    }

    #[test]
    fn test_unit11_potential_koto_ga_dekiru_synonym() {
        for (slug, answer, input) in [
            ("potential", "話せます", "話すことができます"),
            ("potential", "読めません", "読むことができません"),
            ("potential", "食べられますか", "食べることができますか"),
            ("potential", "来られますか", "来ることができますか"),
            ("potential", "帰れますか", "帰ることができますか"),
            ("potential", "走れる", "走ることができる"),
            ("potential", "食べられない", "食べることができない"),
            ("koto-ga-dekiru", "話すことができる", "話せる"),
            ("koto-ga-dekiru", "話すことができる", "話せます"),
            ("koto-ga-dekiru", "行くことができます", "行けます"),
            ("koto-ga-dekiru", "行くことができます", "行ける"),
        ] {
            almost_seed(slug, answer, input, "synonym");
        }
        let hint = almost_seed("potential", "話せます", "話すことができます", "synonym");
        assert!(
            hint.contains("Same meaning; this card wants the potential form (話せます)"),
            "{hint}"
        );
        let hint = almost_seed("koto-ga-dekiru", "話すことができる", "話せる", "synonym");
        assert!(hint.contains("ことができる"), "{hint}");

        let hint = almost_direct(
            "読めます",
            "polite • can read",
            "読むことができます",
            "synonym",
        );
        assert!(hint.contains("(読めます)"), "{hint}");

        // Different verb / polarity / politeness is not the synonym.
        for (primary, hint, input) in [
            ("読めます", "polite • can read", "書くことができます"),
            ("読めます", "polite • can read", "読むことができません"),
            ("読めます", "polite • can read", "読むことができる"),
            (
                "読めません",
                "polite negative • cannot read",
                "読むことができます",
            ),
            ("食べられます", "polite • can eat", "飲むことができます"),
            ("できます", "polite • can do", "することができます"),
        ] {
            assert!(
                !matches!(
                    grade_answer(input, primary, &[], hint, "", "", ""),
                    GradeOutcome::AlmostRight {
                        category: "synonym",
                        ..
                    }
                ),
                "{input} on {primary} must not be the ことができる synonym"
            );
        }
        for (answer, input) in [
            ("話すことができる", "書ける"),
            ("話すことができる", "話せない"),
            ("行くことができます", "行けません"),
            ("行くことができます", "来られます"),
        ] {
            assert!(
                !matches!(
                    grade_seed_card("koto-ga-dekiru", answer, input),
                    GradeOutcome::AlmostRight {
                        category: "synonym",
                        ..
                    }
                ),
                "{input} on {answer} must not be the potential synonym"
            );
        }
        // Noun + する potential.
        almost_direct(
            "勉強できます",
            "polite • can study",
            "勉強することができます",
            "synonym",
        );
        almost_direct(
            "勉強することができる",
            "casual • can study",
            "勉強できる",
            "synonym",
        );
    }

    #[test]
    fn test_unit11_potential_lexical_pairs_are_synonym_near_misses() {
        let hint = almost_direct("見えます", "polite • can see", "見られます", "synonym");
        assert!(
            hint.contains("見える = visible on its own; 見られる = able to watch"),
            "{hint}"
        );
        let hint = almost_direct("見られます", "polite • can watch", "見えます", "synonym");
        assert!(hint.contains("見える = visible on its own"), "{hint}");
        almost_direct(
            "見えません",
            "polite negative • cannot see",
            "見られません",
            "synonym",
        );
        almost_direct("聞こえます", "polite • can hear", "聞けます", "synonym");
        let hint = almost_direct("聞けます", "polite • can listen", "聞こえます", "synonym");
        assert!(hint.contains("聞こえる = audible on its own"), "{hint}");
        almost_direct("見えた", "casual past • can see", "見られた", "synonym");

        // Polarity / politeness / tense must match, else Incorrect.
        for (primary, input) in [
            ("見えます", "見られません"),
            ("見えます", "見られる"),
            ("見えません", "見られます"),
            ("聞こえます", "聞けません"),
            ("聞こえます", "聞ける"),
            ("見えます", "聞けます"),
        ] {
            assert_eq!(
                grade_answer(input, primary, &[], "polite • can perceive", "", "", ""),
                GradeOutcome::Incorrect,
                "{input} on {primary}"
            );
        }
    }

    #[test]
    fn test_unit11_you_ni_naru_grading() {
        assert_seed_correct(
            "you-ni-naru",
            "書けるようになりました",
            &["書けるようになりました", "かけるようになりました"],
        );
        assert_seed_correct(
            "you-ni-naru",
            "読めなくなりました",
            &["読めなくなりました", "よめなくなりました"],
        );
        assert_seed_correct("you-ni-naru", "ようになりました", &["ようになりました"]);

        assert_seed_incorrect(
            "you-ni-naru",
            "書けるようになりました",
            &[
                "書けますようになりました",
                "書けるになりました",
                "書けるようなりました",
                "書けるようなりました",
                "書けまするようになりました",
                "上手ようになりました",
                "書けようになりました",
                "高いようになりました",
            ],
        );
        assert_seed_incorrect(
            "you-ni-naru",
            "ようになりました",
            &[
                "ますようになりました",
                "になりました",
                "ようなりました",
                "上手ようになりました",
                "食べようになりました",
            ],
        );
        assert_seed_incorrect("you-ni-naru", "ようになった", &["ようなった", "になった"]);
        assert_seed_incorrect("you-ni-naru", "ようになり", &["ようなり"]);
        assert_direct_incorrect(
            "食べるようになる",
            "casual • come to eat",
            &[
                "食べますようになる",
                "食べるになる",
                "食べるようなる",
                "上手ようになる",
            ],
        );

        almost_seed(
            "you-ni-naru",
            "ようになりました",
            "ようになった",
            "register",
        );
        almost_seed(
            "you-ni-naru",
            "書けるようになりました",
            "書けるようになった",
            "register",
        );
        almost_seed(
            "you-ni-naru",
            "ようになった",
            "ようになりました",
            "register",
        );

        let hint = almost_seed(
            "you-ni-naru",
            "読めなくなりました",
            "読めないようになりました",
            "synonym",
        );
        assert!(
            hint.contains("なくなりました is the usual way to say this"),
            "{hint}"
        );
        almost_seed(
            "you-ni-naru",
            "読めなくなりました",
            "よめないようになりました",
            "synonym",
        );
        let hint = almost_direct(
            "読めなくなった",
            "casual past • became unable",
            "読めないようになった",
            "synonym",
        );
        assert!(
            hint.contains("なくなった is the usual way to say this"),
            "{hint}"
        );
        // Different host is not the synonym.
        assert_eq!(
            grade_seed_card(
                "you-ni-naru",
                "読めなくなりました",
                "書けないようになりました"
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit11_sou_appearance_hearsay_is_synonym() {
        for (answer, input, expect) in [
            (
                "おいしそうですね",
                "おいしいそうですね",
                &["おいしいそう", "drop い", "おいしそう"][..],
            ),
            (
                "よさそうですね",
                "いいそうですね",
                &["いいそう", "いい→よさそう"][..],
            ),
            (
                "よさそうですね",
                "よいそうですね",
                &["よいそう", "よさそう"][..],
            ),
            (
                "なさそうですね",
                "ないそうですね",
                &["ないそう", "ない→なさそう"][..],
            ),
            (
                "降りそうです",
                "降るそうです",
                &["降るそう", "降りそう"][..],
            ),
            (
                "降りそうです",
                "ふるそうです",
                &["ふるそう", "ふりそう"][..],
            ),
            ("降りそうです", "降るそうだ", &["降るそう"][..]),
            (
                "割れそうだ",
                "割れるそうだ",
                &["割れるそう", "割れそう"][..],
            ),
        ] {
            let hint = almost_seed("sou-appearance", answer, input, "synonym");
            for piece in expect {
                assert!(hint.contains(piece), "{answer}/{input}: {hint}");
            }
            assert!(hint.contains("I hear"), "{hint}");
        }
        // Bare blank-only variants on constructed host-in-blank cards.
        for (primary, input) in [
            ("おいしそう", "おいしいそう"),
            ("降りそう", "降るそう"),
            ("よさそう", "いいそう"),
            ("なさそう", "ないそう"),
            ("高そう", "高いそう"),
        ] {
            almost_direct(primary, "(word in blank) • looks …", input, "synonym");
        }

        // Reverse: appearance form on a hearsay card.
        let hint = almost_direct(
            "降るそうです",
            "polite hearsay • I heard it will rain",
            "降りそうです",
            "synonym",
        );
        assert!(
            hint.contains("降りそう") && hint.contains("降るそう"),
            "{hint}"
        );
        almost_direct(
            "おいしいそうです",
            "polite hearsay • I heard it's delicious",
            "おいしそうです",
            "synonym",
        );
        almost_direct("いいそうです", "polite hearsay", "よさそうです", "synonym");
        almost_direct("ないそうです", "polite hearsay", "なさそうです", "synonym");
    }

    #[test]
    fn test_unit11_sou_appearance_hard_incorrect() {
        assert_seed_incorrect(
            "sou-appearance",
            "よさそうですね",
            &[
                "よそうですね",
                "いさそうですね",
                "いいさそうですね",
                "よさそうなですね",
            ],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "なさそうですね",
            &["なそうですね", "ないさそうですね"],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "おいしそうですね",
            &[
                "おいしさそうですね",
                "おいしなそうですね",
                "おいしるそうですね",
            ],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "降りそうです",
            &["降りるそうです", "降りさそうです", "ふりるそうです"],
        );
        assert_direct_incorrect(
            "よさそう",
            "(word in blank) • looks nice",
            &["よそう", "いさそう", "いいさそう"],
        );
        assert_direct_incorrect(
            "なさそう",
            "(word in blank) • looks like none",
            &["なそう", "いさそう"],
        );
        assert_direct_incorrect(
            "降りそう",
            "(verb in blank) • looks like rain",
            &["降りるそう"],
        );
        assert_direct_incorrect(
            "おいしそう",
            "(word in blank) • looks tasty",
            &["おいしさそう"],
        );
        assert_direct_incorrect(
            "静かそうです",
            "(word in blank) polite • looks quiet",
            &["静かなそうです"],
        );
        assert_direct_incorrect(
            "元気そうです",
            "(word in blank) polite • looks well",
            &["元気なそうです"],
        );
        assert_direct_incorrect("静かそう", "(word in blank) • looks quiet", &["静かなそう"]);
        // Plain い-adj + そう + connector is not a thing.
        assert_direct_incorrect(
            "おいしそうな",
            "(word in blank) • tasty-looking",
            &["おいしいそうな", "おいしいそうに"],
        );
        assert_direct_incorrect(
            "高そうな",
            "(word in blank) • looks expensive",
            &["高いそうな"],
        );
        // Host outside the blank: the retyped い before a connector.
        assert_seed_incorrect("sou-appearance", "そうな", &["いそうな", "いそうに"]);
        assert_seed_incorrect("sou-appearance", "そうに", &["いそうな", "いそうに"]);
    }

    #[test]
    fn test_unit11_sou_connector_must_fit() {
        assert_seed_incorrect(
            "sou-appearance",
            "そうな",
            &["そうに", "そう", "そうだ", "そうです", "そうで"],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "そうに",
            &["そうな", "そう", "そうだ", "そうです", "そうで"],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "割れそうだ",
            &["割れそうな", "割れそうに"],
        );
        assert_seed_incorrect(
            "sou-appearance",
            "降りそうです",
            &["降りそうな", "降りそうに"],
        );
        assert_direct_incorrect(
            "楽しそうな",
            "(word in blank) • fun-looking",
            &["楽しそうに", "楽しそうだ"],
        );
        assert_direct_incorrect(
            "楽しそうに",
            "(word in blank) • looking happy",
            &["楽しそうな", "楽しそうだ"],
        );
        assert_direct_incorrect(
            "元気そうな",
            "(word in blank) • healthy-looking",
            &["元気そうに", "元気そう"],
        );
        // Predicate register stays a register near-miss, not a connector error.
        almost_seed("sou-appearance", "降りそうです", "降りそうだ", "register");
        almost_seed("sou-appearance", "割れそうだ", "割れそうです", "register");
        almost_seed("sou-appearance", "そうです", "そうだ", "register");
    }

    #[test]
    fn test_unit11_sou_correct_forms_stay_correct() {
        assert_seed_correct(
            "sou-appearance",
            "おいしそうですね",
            &["おいしそうですね", "美味しそうですね"],
        );
        assert_seed_correct("sou-appearance", "よさそうですね", &["よさそうですね"]);
        assert_seed_correct("sou-appearance", "なさそうですね", &["なさそうですね"]);
        assert_seed_correct(
            "sou-appearance",
            "降りそうです",
            &["降りそうです", "ふりそうです"],
        );
        assert_seed_correct("sou-appearance", "そうな", &["そうな"]);
        assert_seed_correct("sou-appearance", "そうに", &["そうに"]);
        for (answer, hint) in [
            ("おいしそう", "(word in blank) • looks tasty"),
            ("よさそう", "(word in blank) • looks good"),
            ("なさそう", "(word in blank) • looks like none"),
            ("元気そうな", "(word in blank) • healthy-looking"),
            ("楽しそうに", "(word in blank) • looking happy"),
            ("降りそうです", "polite • looks like rain"),
        ] {
            assert!(
                matches!(
                    grade_answer(answer, answer, &[], hint, "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{answer} must stay Correct"
            );
        }
        // Hearsay cards keep polite↔plain alts (Ardin: cross-register alts stay).
        assert_seed_correct("sou-da-hearsay", "そうです", &["そうです", "そうだ"]);
    }

    #[test]
    fn test_unit11_te_miru_grading() {
        assert_seed_incorrect(
            "te-miru",
            "食べてみます",
            &["食べるみます", "食べみます", "食べてみ"],
        );
        assert_seed_incorrect("te-miru", "読んでみたいです", &["読んてみたいです"]);
        assert_direct_incorrect(
            "読んでみます",
            "polite • try reading",
            &["読んてみます", "読むみます", "読みてみます"],
        );
        assert_direct_incorrect(
            "書いてみます",
            "polite • try writing",
            &["書いでみます", "書くみます"],
        );
        assert_direct_incorrect(
            "行ってみます",
            "polite • try going",
            &["行きてみます", "行くてみます"],
        );
        assert_direct_incorrect("食べてみます", "polite • try eating", &["食べるみます"]);

        almost_seed("te-miru", "てみます", "てみる", "register");
        almost_seed("te-miru", "てみる", "てみます", "register");
        almost_seed("te-miru", "食べてみます", "食べてみる", "register");
        almost_seed("te-miru", "てみました", "てみた", "register");

        let hint = almost_seed("te-miru", "食べてみます", "食べて見ます", "typo");
        assert!(
            hint.contains("As a helper verb, みる is written in hiragana."),
            "{hint}"
        );
        almost_seed("te-miru", "てみます", "て見ます", "typo");
        almost_seed("te-miru", "読んでみたいです", "読んで見たいです", "typo");
        almost_direct(
            "読んでみます",
            "polite • try reading",
            "読んで見ます",
            "typo",
        );

        assert_seed_correct("te-miru", "食べてみます", &["食べてみます", "たべてみます"]);
        assert_seed_correct(
            "te-miru",
            "読んでみたいです",
            &["読んでみたいです", "よんでみたいです"],
        );
    }

    #[test]
    fn test_unit11_shi_listing_grading() {
        assert_seed_incorrect("shi-listing", "だし", &["し", "なし", "のし", "でし"]);
        assert_seed_incorrect("shi-listing", "し", &["だし", "なし"]);
        assert_direct_incorrect("静かだし", "casual • quiet", &["静かし", "静かなし"]);
        assert_direct_incorrect("学生だし", "casual • student", &["学生し", "学生なし"]);
        assert_direct_incorrect("高いし", "casual • expensive", &["高いだし"]);
        assert_direct_incorrect("行きましたし", "polite past • went", &["行きましただし"]);

        let hint = almost_seed("shi-listing", "だし", "ですし", "register");
        assert!(hint.contains("casual"), "{hint}");
        let hint = almost_direct("静かだし", "casual • quiet", "静かですし", "register");
        assert!(hint.contains("casual"), "{hint}");
        let hint = almost_direct("静かですし", "polite • quiet", "静かだし", "register");
        assert!(hint.contains("polite"), "{hint}");
        almost_direct("ですし", "polite • (ending in blank)", "だし", "register");

        assert_seed_correct("shi-listing", "だし", &["だし"]);
        assert_seed_correct("shi-listing", "し", &["し"]);
        for (answer, hint) in [
            ("静かだし", "casual • quiet"),
            ("高いし", "casual • expensive"),
            ("行きましたし", "polite past • went"),
            ("静かですし", "polite • quiet"),
        ] {
            assert!(
                matches!(
                    grade_answer(answer, answer, &[], hint, "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "{answer} must stay Correct"
            );
        }
    }

    #[test]
    fn test_unit11_multibyte_and_emoji_inputs_never_panic() {
        let junk = [
            "😀",
            "😀そう",
            "そう😀",
            "😀ようにな",
            "ようにな😀",
            "😀てみ",
            "😀だし",
            "だし😀",
            "😀し",
            "😀ことができ",
            "😀られ",
            "😀でき",
            "😀見え",
            "😀ない",
            "👨‍👩‍👧‍👦そうな",
            "来😀られます",
            "食べ😀れます",
            "なくな😀",
        ];
        let cards = [
            ("potential", "食べられますか"),
            ("potential", "来られますか"),
            ("potential", "できます"),
            ("potential", "帰れますか"),
            ("you-ni-naru", "書けるようになりました"),
            ("you-ni-naru", "読めなくなりました"),
            ("sou-appearance", "降りそうです"),
            ("sou-appearance", "おいしそうですね"),
            ("sou-appearance", "そうな"),
            ("te-miru", "食べてみます"),
            ("shi-listing", "だし"),
            ("shi-listing", "し"),
            ("koto-ga-dekiru", "話すことができる"),
        ];
        for (slug, answer) in cards {
            for input in junk {
                let out = grade_seed_card(slug, answer, input);
                assert!(
                    !matches!(out, GradeOutcome::Correct { .. }),
                    "{slug}/{answer}: junk {input:?} must not be Correct"
                );
            }
        }
        // Emoji-prefixed / emoji-hosted targets exercise every slicing path.
        for target in [
            "😀食べられます",
            "😀来られます",
            "😀運転できます",
            "😀読めます",
            "😀見えます",
            "😀降りそうです",
            "😀書けるようになりました",
            "😀読めなくなりました",
            "😀食べてみます",
            "😀静かだし",
            "😀話すことができる",
        ] {
            for input in junk.iter().chain(["😀", "😀😀"].iter()) {
                let _ = grade_answer(input, target, &[], "can do", "", "", "");
            }
            let hosted = format!("{target}😀");
            let _ = grade_answer(&hosted, target, &[], "can do", "", "", "");
        }
    }

    #[test]
    fn test_unit11_known_incorrect_pairs_hard_fail_on_seed_cards() {
        for (slug, answer, wrong) in [
            ("potential", "食べられますか", "食べられれますか"),
            ("potential", "食べられない", "食べられれない"),
            ("potential", "来られますか", "くられますか"),
            ("potential", "来られますか", "きられますか"),
            ("potential", "来られますか", "来られれますか"),
            ("potential", "来られますか", "こられれますか"),
            ("potential", "できます", "できれます"),
            ("potential", "帰れますか", "帰られますか"),
            ("potential", "帰れますか", "帰れれますか"),
            ("potential", "読めません", "読めれません"),
            ("potential", "話せます", "話せれます"),
            ("potential", "走れる", "走られる"),
            ("potential", "走れる", "走れれる"),
            ("sou-appearance", "よさそうですね", "よそうですね"),
            ("sou-appearance", "よさそうですね", "いさそうですね"),
            ("sou-appearance", "なさそうですね", "なそうですね"),
            ("sou-appearance", "おいしそうですね", "おいしさそうですね"),
            ("sou-appearance", "降りそうです", "降りるそうです"),
            ("sou-appearance", "割れそうだ", "割れそうな"),
            ("te-miru", "食べてみます", "食べるみます"),
            ("te-miru", "読んでみたいです", "読んてみたいです"),
            (
                "you-ni-naru",
                "書けるようになりました",
                "書けるようなりました",
            ),
            ("you-ni-naru", "ようになりました", "ようなりました"),
            ("you-ni-naru", "ようになった", "ようなった"),
        ] {
            assert_eq!(
                grade_seed_card(slug, answer, wrong),
                GradeOutcome::Incorrect,
                "{slug}/{answer}: {wrong}"
            );
            let targets = vec![normalize_jp(answer)];
            assert!(
                is_known_incorrect_form(&normalize_jp(wrong), &targets),
                "{wrong} on {answer} should be listed in known_incorrect.json"
            );
        }
    }

    #[test]
    fn test_unit11_review_round1_f1_embedded_potential_conjugation_errors() {
        assert_seed_incorrect(
            "you-ni-naru",
            "書けるようになりました",
            &[
                "書けれるようになりました",
                "書けられるようになりました",
                "書かるようになりました",
            ],
        );
        assert_seed_incorrect(
            "you-ni-naru",
            "読めなくなりました",
            &[
                "読めれなくなりました",
                "読まれなくなりました",
                "読みれなくなりました",
            ],
        );
        almost_seed(
            "you-ni-naru",
            "書けるようになりました",
            "書けるようになった",
            "register",
        );
        // Multibyte tails after the marker never panic.
        for input in ["書けれるようになりました😀", "読めれなくなりました😀"]
        {
            let _ = grade_seed_card("you-ni-naru", "書けるようになりました", input);
            let _ = grade_seed_card("you-ni-naru", "読めなくなりました", input);
        }
    }

    #[test]
    fn test_unit11_review_round1_f2_non_potential_negative_on_nakunaru() {
        assert_seed_incorrect(
            "you-ni-naru",
            "読めなくなりました",
            &["読まなくなりました", "読みなくなりました"],
        );
        assert_direct_incorrect(
            "食べられなくなりました",
            "(verb in blank) polite past • became unable to eat",
            &["食べなくなりました"],
        );
    }

    #[test]
    fn test_unit11_review_round1_f3_nakunaru_register_and_tense() {
        let hint = almost_seed(
            "you-ni-naru",
            "読めなくなりました",
            "読めなくなった",
            "register",
        );
        assert!(hint.contains("register"), "{hint}");
        almost_seed(
            "you-ni-naru",
            "読めなくなりました",
            "読めなくなります",
            "tense",
        );
        almost_direct(
            "読めなくなった",
            "(verb in blank) casual past • became unable to read",
            "読めなくなりました",
            "register",
        );
    }

    #[test]
    fn test_unit11_review_round1_f4_hearsay_i_with_stem_outside_blank() {
        let hint = almost_seed("sou-appearance", "そうです", "いそうです", "synonym");
        assert!(
            hint.contains("Keeping い makes it hearsay") && hint.contains("drop い"),
            "{hint}"
        );
        assert_seed_incorrect("sou-appearance", "そうです", &["なそうです"]);
        assert_direct_incorrect("そうな", "(ending in blank) • looks", &["いそうな"]);
        // On a hearsay card a stray い is not the appearance synonym.
        assert!(!matches!(
            grade_seed_card("sou-da-hearsay", "そうです", "いそうです"),
            GradeOutcome::AlmostRight {
                category: "synonym",
                ..
            }
        ));
    }

    #[test]
    fn unit15_emoji_prefixed_exact_is_correct() {
        assert!(matches!(
            grade_seed_card("sou-da-hearsay", "そうです", "😀そうです"),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_seed_card("sou-da-hearsay", "そうだ", "😀そうだ"),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn unit15_kamo_register_pair_almost_right() {
        // After seed alts drop polite↔plain twins, REGISTER_PAIRS must still AlmostRight.
        // Force empty alts so this does not depend on content-agent alt lists.
        let out = grade_answer(
            "かもしれない",
            "かもしれません",
            &[],
            "polite • might rain",
            "kamo-shirenai",
            "。",
            "午後から雨が降る",
        );
        match out {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        let out2 = grade_answer(
            "かもしれません",
            "かもしれない",
            &[],
            "casual • might",
            "kamo-shirenai",
            "。",
            "彼は今日来ない",
        );
        match out2 {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight polite→casual, got {other:?}"),
        }
    }

    #[test]
    fn unit15_rashii_mitai_register_not_global_leak() {
        // Critical: non-Unit-15 新しい card must not AlmostRight via らしいです↔らしい suffix.
        assert_eq!(
            grade_answer(
                "あたらしいです",
                "あたらしい",
                &["新しい".into()],
                "i-adjective",
                "i-adjective",
                "時計を買います。",
                "私は",
            ),
            GradeOutcome::Incorrect,
            "あたらしいです must not register-match via removed らしいです pair"
        );
        // Unit 15 empty-alts still get slug-gated register for らしい / みたい.
        match grade_answer(
            "らしいです",
            "らしい",
            &[],
            "apparently…",
            "rashii",
            "。",
            "降る",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected Unit 15 らしい register, got {other:?}"),
        }
        match grade_answer(
            "みたい",
            "みたいです",
            &[],
            "colloquial polite",
            "mitai",
            "。",
            "降っている",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected Unit 15 みたい register, got {other:?}"),
        }
    }

    #[test]
    fn unit15_cross_pattern_grades_incorrect() {
        assert_eq!(
            grade_answer(
                "だらしい",
                "そうだ",
                &["そうです".into()],
                "hearsay",
                "sou-da-hearsay",
                "。",
                "選手だ",
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "😀だらしい",
                "そうだ",
                &["そうです".into()],
                "hearsay",
                "sou-da-hearsay",
                "。",
                "選手だ",
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn unit15_review_p1_and_p2_end_to_end_grading() {
        // P1-A: plain-past た hosts on you-da + そうだ/そうです grade AlmostRight[synonym].
        for (answer, needle, input) in [
            ("ようだ", "ひいた", "そうだ"),
            ("ようだ", "ひいた", "そうです"),
            ("ようです", "忙", "そうです"),
            ("ようです", "忙", "そうだ"),
        ] {
            match grade_seed_card_matching("you-da", answer, needle, input) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, "synonym", "{needle} + {input} expected synonym")
                }
                other => panic!("{needle} + {input} expected AlmostRight, got {other:?}"),
            }
        }

        // P1-B: cross-pattern だそうだ/だそうです/いそうです on all 5 you-da cards -> Incorrect.
        for (answer, needle) in [
            ("ようだ", "ひいた"),
            ("ようです", "忙"),
            ("ようです", "いない"),
            ("ようだ", "傘"),
            ("ようです", "元気"),
        ] {
            for bad in [
                "だそうだ",
                "だそうです",
                "いそうです",
                "😀だそうだ",
                "😀いそうです",
            ] {
                assert_eq!(
                    grade_seed_card_matching("you-da", answer, needle, bad),
                    GradeOutcome::Incorrect,
                    "you-da ({needle}) + {bad} must be Incorrect"
                );
            }
        }
        // Noun host without の/な taking だそうだ on rashii remains AlmostRight[synonym].
        match grade_seed_card_matching("rashii", "らしい", "本当", "だそうだ") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("本当 + だそうだ on rashii expected AlmostRight, got {other:?}"),
        }

        // P1-C: doubled copula ×だ+です on 降る【らしい】です。
        for bad in ["そうだ", "😀そうだ"] {
            assert_eq!(
                grade_seed_card_matching("rashii", "らしい", "雪", bad),
                GradeOutcome::Incorrect,
                "rashii 降る【らしい】です + {bad} must be Incorrect"
            );
        }
        for bad in [
            "そうだ",
            "ようだ",
            "みたいだ",
            "😀そうだ",
            "😀ようだ",
            "😀みたいだ",
        ] {
            assert_eq!(
                grade_seed_card_matching("contrast-evidential", "らしい", "雪", bad),
                GradeOutcome::Incorrect,
                "contrast-evidential 降る【らしい】です + {bad} must be Incorrect"
            );
        }
        match grade_seed_card_matching("contrast-evidential", "らしい", "雪", "みたい") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!(
                "contrast-evidential 降る【らしい】です + みたい expected AlmostRight, got {other:?}"
            ),
        }

        // P1-D: contrast-evidential stem+そう cards (降り / おいし).
        for bad in [
            "いそうです",
            "いそうだ",
            "いそう",
            "😀いそうです",
            "😀いそう",
        ] {
            assert_eq!(
                grade_seed_card_matching("contrast-evidential", "そう", "[降|ふ]り", bad),
                GradeOutcome::Incorrect,
                "contrast-evidential 降り + {bad} must be Incorrect"
            );
        }
        for bad in [
            "いそうです",
            "いそうだ",
            "いそうだった",
            "😀いそうです",
            "😀いそうだ",
        ] {
            assert_eq!(
                grade_seed_card_matching("contrast-evidential", "そう", "おいし", bad),
                GradeOutcome::Incorrect,
                "contrast-evidential おいし【そう】ですね + {bad} must be Incorrect"
            );
        }
        match grade_seed_card_matching("contrast-evidential", "そう", "おいし", "いそう") {
            GradeOutcome::AlmostRight { hint, category } => {
                assert_eq!(category, "synonym");
                assert!(hint.contains("Keeping い makes it hearsay"), "{hint}");
            }
            other => {
                panic!("contrast-evidential おいし + いそう expected AlmostRight, got {other:?}")
            }
        }
        assert!(matches!(
            grade_seed_card_matching("contrast-evidential", "そう", "[降|ふ]り", "😀そう"),
            GradeOutcome::Correct { .. }
        ));

        // P2-1: かも register is slug-gated in unit15, not global REGISTER_PAIRS.
        match grade_answer(
            "かも",
            "かもしれません",
            &[],
            "polite • might rain",
            "kamo-shirenai",
            "。",
            "午後から雨が降る",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("kamo-shirenai かも expected register AlmostRight, got {other:?}"),
        }
        assert_eq!(
            grade_answer("かも", "かもしれません", &[], "", "te-form", "。", "",),
            GradeOutcome::Incorrect,
            "かも must not register-match outside Unit 15"
        );
    }

    #[test]
    fn unit15_part2_end_to_end_grading() {
        // 1. hazu-da
        assert!(matches!(
            grade_seed_card_matching("hazu-da", "のはずです", "学生", "🌸のはずだ"),
            GradeOutcome::Correct { .. }
        ));
        for bad in ["はずだ", "はずです", "なはずだ", "だはずだ", "🌸はずだ"] {
            assert_eq!(
                grade_seed_card_matching("hazu-da", "のはずです", "学生", bad),
                GradeOutcome::Incorrect,
                "hazu-da 学生 + {bad}"
            );
        }
        for bad in ["はずだ", "のはずだ", "だはずだ", "🌸のはずだ"] {
            assert_eq!(
                grade_seed_card_matching("hazu-da", "なはずだ", "静", bad),
                GradeOutcome::Incorrect,
                "hazu-da 静 + {bad}"
            );
        }
        assert_eq!(
            grade_seed_card_matching("hazu-da", "はずだ", "らない", "ないはずだ"),
            GradeOutcome::Incorrect
        );
        match grade_seed_card_matching("hazu-da", "はずです", "駅", "はずがない") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "polarity"),
            other => panic!("expected polarity AlmostRight, got {other:?}"),
        }

        // 2. hazu-ga-nai
        for ok in [
            "はずがない",
            "はずがありません",
            "はずはない",
            "はずはありません",
            "🌸はずがない",
            "🌸はずはありません",
        ] {
            assert!(
                matches!(
                    grade_seed_card_matching("hazu-ga-nai", "はずがありません", "間違", ok),
                    GradeOutcome::Correct { .. }
                ),
                "hazu-ga-nai 間違 + {ok}"
            );
        }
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
        ] {
            assert_eq!(
                grade_seed_card_matching("hazu-ga-nai", "はずがない", "そんなことが", bad),
                GradeOutcome::Incorrect,
                "hazu-ga-nai そんなことが + {bad}"
            );
        }
        for bad in [
            "はずがない",
            "なはずがない",
            "のはずじゃない",
            "🌸はずがない",
        ] {
            assert_eq!(
                grade_seed_card_matching("hazu-ga-nai", "のはずがない", "先生", bad),
                GradeOutcome::Incorrect,
                "hazu-ga-nai 先生 + {bad}"
            );
        }
        for bad in [
            "はずがない",
            "のはずがない",
            "なはずではない",
            "🌸のはずがない",
        ] {
            assert_eq!(
                grade_seed_card_matching("hazu-ga-nai", "なはずがない", "簡単", bad),
                GradeOutcome::Incorrect,
                "hazu-ga-nai 簡単 + {bad}"
            );
        }
        match grade_seed_card_matching(
            "hazu-ga-nai",
            "はずがなかった",
            "そんなことを",
            "はずがない",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("expected tense AlmostRight, got {other:?}"),
        }

        // 3. tte
        assert!(matches!(
            grade_seed_card_matching("tte", "だって", "明日", "🌸だって"),
            GradeOutcome::Correct { .. }
        ));
        assert_eq!(
            grade_seed_card_matching("tte", "だって", "明日", "って"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "だって", "明日", "そうだ"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "田中", "だって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "田中", "って言っていた"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "田中", "とって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "おいしい", "だって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "とても", "だって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "これ", "だって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "漢字", "だって"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "これ", "と"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("tte", "って", "田中", "は"),
            GradeOutcome::Incorrect
        );
        for (ans, needle, input, cat) in [
            ("って", "田中", "と", "register"),
            ("だって", "明日", "だそうだ", "register"),
            ("だって", "明日", "らしい", "synonym"),
            ("って", "おいしい", "そうだ", "register"),
            ("って", "とても", "と言っていた", "register"),
            ("って", "これ", "は", "register"),
            ("って", "漢字", "🌸は", "register"),
        ] {
            match grade_seed_card_matching("tte", ans, needle, input) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, cat, "tte {needle} + {input}")
                }
                other => panic!("tte {needle} + {input} expected AlmostRight, got {other:?}"),
            }
        }

        // 4. garu
        assert!(matches!(
            grade_seed_card_matching("garu", "たがっています", "公園", "🌸たがっています"),
            GradeOutcome::Correct { .. }
        ));
        for (ans, needle, bad) in [
            ("がっています", "ゲーム", "いがっています"),
            ("がっています", "ゲーム", "たい"),
            ("がります", "冬", "いがる"),
            ("がります", "冬", "たがる"),
            ("がります", "冬", "がり"),
            ("がっている", "風呂", "ながる"),
            ("がっている", "風呂", "だ"),
            ("たがっています", "公園", "くたがっています"),
            ("たがっています", "公園", "ますたがっている"),
            ("たがっています", "公園", "がっています"),
            ("たがっていた", "アニメ", "るたがっていた"),
            ("たがらない", "犬", "るたがらない"),
        ] {
            assert_eq!(
                grade_seed_card_matching("garu", ans, needle, bad),
                GradeOutcome::Incorrect,
                "garu {needle} + {bad}"
            );
        }
        for (ans, needle, input, cat) in [
            ("がっています", "ゲーム", "い", "synonym"),
            ("がります", "冬", "いです", "synonym"),
            ("たがっています", "公園", "たい", "synonym"),
            ("たがっていた", "アニメ", "たがっている", "tense"),
            ("たがらない", "犬", "たがる", "polarity"),
        ] {
            match grade_seed_card_matching("garu", ans, needle, input) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, cat, "garu {needle} + {input}")
                }
                other => panic!("garu {needle} + {input} expected AlmostRight, got {other:?}"),
            }
        }

        // 5. contrast-certainty
        for (ans, needle, bad) in [
            ("はずです", "新幹線", "のはずだ"),
            ("はずです", "新幹線", "ますはずだ"),
            ("だろう", "北海道", "だかもしれない"),
            ("だろう", "北海道", "だでしょう"),
            ("かもしれません", "道", "かもです"),
        ] {
            assert_eq!(
                grade_seed_card_matching("contrast-certainty", ans, needle, bad),
                GradeOutcome::Incorrect,
                "contrast-certainty {needle} + {bad}"
            );
        }
        match grade_seed_card_matching("contrast-certainty", "でしょう", "来週", "だろう")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        match grade_seed_card_matching("contrast-certainty", "かもしれません", "道", "かも")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("expected register AlmostRight, got {other:?}"),
        }
        match grade_seed_card_matching("contrast-certainty", "はずです", "新幹線", "でしょう")
        {
            GradeOutcome::AlmostRight { hint, category } => {
                assert_eq!(category, "synonym");
                assert!(hint.contains("certainty"), "{hint}");
            }
            other => panic!("expected synonym AlmostRight, got {other:?}"),
        }
    }

    #[test]
    fn test_unit15_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for (slug, answer, wrong) in [
            ("hazu-da", "はずだ", "だはずだ"),
            ("hazu-da", "はずです", "だはずです"),
            ("hazu-da", "はずだった", "だはずだった"),
            ("hazu-da", "はずだ", "ますはずだ"),
            ("hazu-da", "はずです", "ますはずです"),
            ("hazu-da", "はずだった", "ますはずだった"),
            ("hazu-ga-nai", "はずがない", "だはずがない"),
            ("hazu-ga-nai", "はずがありません", "だはずがありません"),
            ("hazu-ga-nai", "はずがなかった", "だはずがなかった"),
            ("hazu-ga-nai", "はずがない", "ますはずがない"),
            ("hazu-ga-nai", "はずがありません", "ますはずがありません"),
            ("hazu-ga-nai", "はずがなかった", "ますはずがなかった"),
            ("garu", "がっている", "いがっている"),
            ("garu", "がっています", "いがっています"),
            ("garu", "がる", "いがる"),
            ("garu", "がります", "いがります"),
            ("garu", "がっている", "ながっている"),
            ("garu", "がっています", "ながっています"),
            ("garu", "がる", "ながる"),
            ("garu", "がります", "ながります"),
            ("garu", "たがっている", "るたがっている"),
            ("garu", "たがっています", "るたがっています"),
            ("garu", "たがる", "るたがる"),
            ("garu", "たがります", "るたがります"),
            ("garu", "たがっていた", "るたがっていた"),
            ("garu", "たがらない", "るたがらない"),
            ("garu", "たがっている", "ますたがっている"),
            ("garu", "たがっています", "ますたがっています"),
            ("garu", "たがる", "ますたがる"),
            ("garu", "たがります", "ますたがります"),
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            let s = crate::seed_data_extra::sentences_for_grammar(g)
                .into_iter()
                .find(|s| s.answer == answer || s.alt_answers.contains(&answer))
                .unwrap_or_else(|| panic!("missing {slug} card accepting {answer}"));
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            assert_eq!(
                grade_answer(
                    wrong,
                    s.answer,
                    &alts,
                    s.hint,
                    slug,
                    s.jp_after,
                    s.jp_before
                ),
                GradeOutcome::Incorrect,
                "{slug}/{answer}: {wrong}"
            );
            let targets = vec![normalize_jp(answer)];
            assert!(
                is_known_incorrect_form(&normalize_jp(wrong), &targets),
                "{wrong} on {answer} should be listed in known_incorrect.json"
            );
        }
    }

    #[test]
    fn test_unit11_review_round1_f5_na_adj_appearance_on_hearsay_card() {
        let hint = almost_direct(
            "静かだそうです",
            "polite hearsay • I heard it's quiet",
            "静かそうです",
            "synonym",
        );
        assert!(
            hint.contains("静かそう") && hint.contains("looks"),
            "{hint}"
        );
        assert_eq!(
            grade_answer(
                "学生そうです",
                "学生だそうです",
                &[],
                "polite hearsay • I heard he is a student",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit11_review_round1_f11_lexical_potential_seed_cards() {
        almost_seed("potential", "見えません", "見られません", "synonym");
        assert_seed_incorrect("potential", "見えません", &["見えられません"]);
        almost_seed("potential", "聞けます", "聞こえます", "synonym");
        assert_seed_incorrect("potential", "聞けます", &["聞かれます"]);
    }

    #[test]
    fn test_unit11_review_round2_c3_sou_empty_host_gaps() {
        assert_seed_incorrect(
            "sou-appearance",
            "そうです",
            &[
                "いそうな",
                "いそうに",
                "いそうでした",
                "いそうじゃない",
                "いそう😀",
                "さそうです",
                "くそうです",
                "なそうです",
            ],
        );
        assert_seed_incorrect("sou-appearance", "そうな", &["さそうな", "くそうな"]);
        almost_seed("sou-appearance", "そうです", "いそうです", "synonym");
        almost_seed("sou-appearance", "そうです", "いそうだ", "synonym");
        almost_seed("sou-appearance", "そうです", "そうでした", "tense");
    }

    #[test]
    fn test_unit11_review_round2_c4_na_adj_and_bare_stem_hosts() {
        let looks_cold = "polite • looks cold";
        assert_direct_incorrect("さむそうです", looks_cold, &["さむさそうです"]);
        almost_direct("さむそうです", looks_cold, "さむいそうです", "synonym");
        almost_direct(
            "やすそうです",
            "polite • looks cheap",
            "やすいそうです",
            "synonym",
        );
        let looks_old = "polite • looks old";
        almost_direct("ふるそうです", looks_old, "ふるいそうです", "synonym");
        assert_direct_incorrect("ふるそうです", looks_old, &["ふるさそうです"]);
        almost_direct(
            "降るそうです",
            "polite hearsay • I heard it will rain",
            "降りそうです",
            "synonym",
        );
        almost_direct(
            "ふるそうです",
            "polite • I hear it will rain",
            "ふりそうです",
            "synonym",
        );
        assert_direct_incorrect(
            "しんせつそうです",
            "polite • looks kind",
            &["しんせつなそうです"],
        );
        let hint = almost_direct(
            "静かそうです",
            "polite • looks quiet",
            "静かだそうです",
            "synonym",
        );
        assert!(hint.contains("drop だ: 静かそう"), "{hint}");
        assert!(!hint.contains("about to"), "{hint}");
    }

    #[test]
    fn test_unit11_review_round2_c8_only_listed_bad_hosts_hard_fail() {
        assert_seed_correct("sou-appearance", "よさそうですね", &["良さそうですね"]);
        let hint = almost_seed(
            "sou-appearance",
            "おいしそうですね",
            "おいいしそうですね",
            "typo",
        );
        assert!(hint.contains("typo"), "{hint}");
        assert_direct_incorrect(
            "よさそう",
            "(word in blank) • looks nice",
            &["よそう", "いさそう", "いいさそう", "よいさそう"],
        );
        assert_direct_incorrect(
            "なさそう",
            "(word in blank) • looks like none",
            &["なそう", "ないさそう"],
        );
        assert_direct_incorrect(
            "おいしそう",
            "(word in blank) • looks tasty",
            &["おいしさそう"],
        );
        assert_direct_incorrect(
            "降りそう",
            "(verb in blank) • looks like rain",
            &["降りるそう"],
        );
        assert_direct_incorrect("静かそう", "(word in blank) • looks quiet", &["静かなそう"]);
        assert_direct_incorrect("寒そう", "(word in blank) • looks cold", &["寒さそう"]);
        assert_seed_incorrect("sou-appearance", "降りそうです", &["降りさそうです"]);
        let blank = "(word in blank) • looks nice";
        almost_direct("よさそう", blank, "いいそう", "synonym");
        almost_direct("よさそう", blank, "よいそう", "synonym");
        almost_direct(
            "なさそう",
            "(word in blank) • looks like none",
            "ないそう",
            "synonym",
        );
        almost_direct(
            "降りそう",
            "(verb in blank) • looks like rain",
            "降るそう",
            "synonym",
        );
    }

    #[test]
    fn test_unit11_review_round2_c11_lexical_pair_needs_ability_cue() {
        let outcome = grade_answer(
            "見えました",
            "見られました",
            &[],
            "passive • was seen",
            "",
            "",
            "",
        );
        assert!(
            !matches!(
                outcome,
                GradeOutcome::AlmostRight {
                    category: "synonym",
                    ..
                }
            ),
            "{outcome:?}"
        );
        almost_seed("potential", "見えません", "見られません", "synonym");
        almost_seed("potential", "聞けます", "聞こえます", "synonym");
        almost_direct("見えます", "polite • can see", "見られます", "synonym");
    }

    #[test]
    fn test_unit11_review_round2_c12_c14_potential_hygiene_and_unlisted_godan() {
        assert_direct_incorrect("帰れます", "polite • can get home", &["帰られます"]);
        assert_seed_incorrect("potential", "話せます", &["話せれます", "話されます"]);
        almost_seed("potential", "食べられますか", "食べれますか", "register");

        let hint = "polite • can grip (ことができる)";
        let outcome = grade_answer("にぎれる", "にぎることができる", &[], hint, "", "", "");
        assert!(
            matches!(
                outcome,
                GradeOutcome::AlmostRight {
                    category: "synonym",
                    ..
                }
            ),
            "{outcome:?}"
        );
        for (target, input) in [
            ("はしることができる", "はしれる"),
            ("走ることができる", "走れる"),
            ("食べることができる", "食べられる"),
        ] {
            almost_direct(target, "can do (ことができる)", input, "synonym");
        }
    }

    // ---------------------------------------------------------------------
    // Unit 11 part 2: だけ / しか / 回も / とか limits
    // ---------------------------------------------------------------------

    #[test]
    fn test_unit11p2_correct_forms_stay_correct() {
        assert_seed_correct("dake", "だけ", &["だけ"]);
        assert_seed_correct("shika-negative", "しかありません", &["しかありません"]);
        assert_seed_correct(
            "kai-mo",
            "行ったことがありません",
            &["行ったことがありません", "いったことがありません"],
        );
        assert_seed_correct("kai-mo", "見ました", &["見ました", "みました"]);
        assert_seed_correct("kai-mo", "何回も", &["何回も", "なんかいも"]);
        assert_seed_correct("kai-mo", "じゅっかい", &["じゅっかい", "じっかい"]);
        assert_seed_correct("kai-mo", "はっかい", &["はっかい", "はちかい"]);
        assert_seed_correct("toka-toka", "とか", &["とか"]);
        // Full-phrase answers that learners may type as a single blank.
        assert!(matches!(
            grade_answer("水だけ", "水だけ", &[], "(only, neutral)", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "本とか雑誌とか",
                "本とか雑誌とか",
                &[],
                "casual open list",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        // Contrast だけあります cards stay Correct; しかあります hard-fails.
        assert_seed_correct("contrast-shika-dake", "だけあります", &["だけあります"]);
        assert_seed_incorrect("contrast-shika-dake", "だけあります", &["しかあります"]);
    }

    #[test]
    fn test_unit11p2_shika_affirmative_is_hard_incorrect_not_polarity() {
        // Target negative on a しか card — affirmative must NOT be polarity AlmostRight.
        assert_seed_incorrect("shika-negative", "飲みません", &["飲みます"]);
        assert_seed_incorrect("shika-negative", "寝ませんでした", &["寝ました"]);
        assert_seed_incorrect("shika-negative", "来ませんでした", &["来ました"]);
        assert_seed_incorrect("shika-negative", "話せません", &["話せます"]);
        assert_seed_incorrect("shika-negative", "しかありません", &["しかあります"]);
        // Loop: every shika-negative seed ending in ません / ませんでした.
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == "shika-negative")
            .expect("shika-negative");
        for s in crate::seed_data_extra::sentences_for_grammar(g) {
            let aff = s
                .answer
                .strip_suffix("ませんでした")
                .map(|stem| format!("{stem}ました"))
                .or_else(|| {
                    s.answer
                        .strip_suffix("ません")
                        .map(|stem| format!("{stem}ます"))
                });
            if let Some(aff) = aff {
                assert_eq!(
                    grade_seed_card("shika-negative", s.answer, &aff),
                    GradeOutcome::Incorrect,
                    "shika-negative/{}: {} must be hard Incorrect",
                    s.answer,
                    aff
                );
            }
        }
    }

    #[test]
    fn test_unit11p2_dake_shika_particle_swaps_and_wo_stacking() {
        assert_seed_incorrect("dake", "だけ", &["しか", "をだけ"]);
        // C12: だけを is accepted; をだけ stays Incorrect.
        assert_seed_correct("dake", "だけ", &["だけを"]);
        assert_seed_incorrect("shika-negative", "しか", &["だけ", "をしか"]);
        assert_seed_incorrect("contrast-shika-dake", "だけ", &["しか"]);
        assert_seed_incorrect("contrast-shika-dake", "しか", &["だけ"]);
        assert_seed_incorrect("contrast-shika-dake", "しかありません", &["だけあります"]);
        assert_seed_incorrect("contrast-shika-dake", "だけあります", &["しかありません"]);
    }

    #[test]
    fn test_unit11p2_c10_polarity_pair_affirmatives_hard_incorrect() {
        // Full-sentence affirmatives that polarity AlmostRight used to forgive.
        assert_eq!(
            grade_answer(
                "ひらがなしか読むことができる",
                "ひらがなしか読むことができない",
                &[],
                "しか / nothing but",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "水しか飲みたい",
                "水しか飲みたくない",
                &[],
                "しか / nothing but",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "水しか飲みたいです",
                "水しか飲みたくないです",
                &[],
                "しか / nothing but",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "一回も見ている",
                "一回も見ていない",
                &[],
                "一回も (not even once)",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "一回も行きたい",
                "一回も行きたくない",
                &[],
                "一回も (not even once)",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "彼しか来るはずだ",
                "彼しか来るはずがない",
                &[],
                "しか / nothing but",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        // Already Incorrect cases stay Incorrect.
        for (input, target) in [
            ("水しか飲んでいる", "水しか飲んでいない"),
            ("水しか飲んでいます", "水しか飲んでいません"),
            (
                "ひらがなしか読むことができます",
                "ひらがなしか読むことができません",
            ),
            ("一回も行ったことがある", "一回も行ったことがない"),
            ("水しか飲む", "水しか飲まない"),
            ("水しか飲みます", "水しか飲みません"),
        ] {
            let hint = if target.contains("一回も") {
                "一回も (not even once)"
            } else {
                "しか / nothing but"
            };
            assert_eq!(
                grade_answer(input, target, &[], hint, "", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target}"
            );
        }
        // Register: polite negative on a plain-negative card stays AlmostRight(register).
        almost_direct(
            "水しか飲んでいない",
            "しか / nothing but",
            "水しか飲んでいません",
            "register",
        );
    }

    #[test]
    fn test_unit11p2_ichi_mo_affirmative_hard_incorrect() {
        assert_seed_incorrect(
            "kai-mo",
            "行ったことがありません",
            &["行ったことがあります"],
        );
        // 何回も + affirmative stays Correct.
        assert_seed_correct("kai-mo", "何回も", &["何回も"]);
        assert_seed_correct("kai-mo", "見ました", &["見ました"]);
    }

    #[test]
    fn test_unit11p2_counter_misreadings_known_incorrect() {
        assert_seed_incorrect("kai-mo", "いっかい", &["いちかい"]);
        assert_seed_incorrect("kai-mo", "ろっかい", &["ろくかい"]);
        assert_seed_incorrect("kai-mo", "じゅっかい", &["じゅうかい"]);
        assert_seed_incorrect("kai-mo", "二回", &["にっかい"]);
        // Wrong reading inside a longer answer (not typo AlmostRight).
        let long = "一回も行ったことがありません";
        let alts: Vec<String> = [
            "いっかいもいったことがありません",
            "いっかいも行ったことがありません",
            "一回もいったことがありません",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        assert_eq!(
            grade_answer(
                "いちかいも行ったことがありません",
                long,
                &alts,
                "一回も (not even once)",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "いちかいもいったことがありません",
                long,
                &alts,
                "一回も (not even once)",
                "",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert!(matches!(
            grade_answer(
                "いっかいも行ったことがありません",
                long,
                &alts,
                "一回も (not even once)",
                "",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit11p2_digit_kai_accepted_on_frequency_cards() {
        // 3回 / ３回 on 三回 → Correct; wrong digit stays Incorrect.
        assert_seed_correct("kai-mo", "三回", &["三回", "3回", "３回", "さんかい"]);
        assert_seed_incorrect("kai-mo", "三回", &["2回", "２回"]);
        assert_seed_correct("kai-mo", "二回", &["二回", "2回", "２回", "にかい"]);
        assert_seed_correct("kai-mo", "一回", &["一回", "1回", "１回", "いっかい"]);
        // Embedded 1回も / 3回も fold to 一回も / 三回も.
        assert!(matches!(
            grade_answer("1回も", "一回も", &[], "一回も (not even once)", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("３回も", "三回も", &[], "三回も (as many as)", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
        // 何回 has no digit form — leave alone (3回 must not match 何回).
        assert_seed_incorrect("kai-mo", "何回", &["3回"]);
    }

    #[test]
    fn test_unit11p2_nando_mo_is_synonym_almost_right() {
        let hint = almost_seed("kai-mo", "何回も", "何度も", "synonym");
        assert!(hint.contains("何度も") && hint.contains("何回も"), "{hint}");
        // Exact 何回も stays Correct.
        assert_seed_correct("kai-mo", "何回も", &["何回も", "なんかいも"]);
    }

    #[test]
    fn test_unit11p2_register_polite_plain_almost_right() {
        almost_seed("shika-negative", "しかありません", "しかない", "register");
        almost_seed("shika-negative", "飲みません", "飲まない", "register");
        almost_seed("shika-negative", "読めません", "読めない", "register");
        almost_seed("kai-mo", "見ました", "見た", "register");
    }

    #[test]
    fn test_unit11p2_multibyte_emoji_inputs_never_panic() {
        let junk = [
            "😀",
            "😀しか",
            "しか😀",
            "😀だけ",
            "を😀しか",
            "😀一回も",
            "いち😀かい",
            "😀とか",
        ];
        let cards = [
            ("dake", "だけ"),
            ("shika-negative", "しか"),
            ("shika-negative", "飲みません"),
            ("shika-negative", "しかありません"),
            ("kai-mo", "行ったことがありません"),
            ("kai-mo", "いっかい"),
            ("toka-toka", "とか"),
            ("contrast-shika-dake", "だけ"),
        ];
        for (slug, answer) in cards {
            for input in junk {
                let out = grade_seed_card(slug, answer, input);
                assert!(
                    !matches!(out, GradeOutcome::Correct { .. }),
                    "{slug}/{answer}: junk {input:?} must not be Correct"
                );
            }
        }
    }

    // ---------------------------------------------------------------------
    // Unit 12: あげる / くれる / もらう / てあげる / てくれる / てもらう
    // ---------------------------------------------------------------------

    fn seed_card_hint(slug: &str, answer: &str) -> &'static str {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
        crate::seed_data_extra::sentences_for_grammar(g)
            .into_iter()
            .find(|s| s.answer == answer)
            .unwrap_or_else(|| panic!("missing {slug} card with answer {answer}"))
            .hint
    }

    fn assert_unit12_incorrect_with_hint(
        slug: &str,
        answer: &str,
        input: &str,
        expected_hint: &str,
    ) {
        assert_eq!(
            grade_seed_card(slug, answer, input),
            GradeOutcome::Incorrect,
            "{slug}/{answer}: {input} must be hard Incorrect"
        );
        let hint = seed_card_hint(slug, answer);
        let (targets, raw_primary) = {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == slug)
                .unwrap();
            let s = crate::seed_data_extra::sentences_for_grammar(g)
                .into_iter()
                .find(|s| s.answer == answer)
                .unwrap();
            let mut t = vec![normalize_jp(s.answer)];
            for alt in s.alt_answers {
                let n = normalize_jp(alt);
                if !n.is_empty() && !t.contains(&n) {
                    t.push(n);
                }
            }
            (t, s.answer)
        };
        assert_eq!(
            unit12_direction_hint_raw(&normalize_jp(input), &targets, hint, raw_primary),
            Some(expected_hint),
            "{slug}/{answer}: {input} direction hint"
        );
    }

    #[test]
    fn test_unit12_correct_forms_stay_correct() {
        assert_seed_correct(
            "ageru-kureru-morau",
            "あげました",
            &["あげました", "上げました"],
        );
        assert_seed_correct(
            "ageru-kureru-morau",
            "くれました",
            &["くれました", "呉れました"],
        );
        assert_seed_correct(
            "ageru-kureru-morau",
            "もらいました",
            &["もらいました", "貰いました"],
        );
        // 友達から on もらう source blank (に with alt から) — use direct grade so we
        // hit the source card alts, not the first receiver-に blank.
        assert_seed_correct("ni-recipient", "に", &["に"]);
        assert!(
            matches!(
                grade_answer(
                    "から",
                    "に",
                    &["から".into()],
                    "particle in blank • source (I received)",
                    "",
                    "",
                    ""
                ),
                GradeOutcome::Correct { .. }
            ),
            "から must stay Correct on もらう/借りる/習う source blanks"
        );
        assert_seed_correct(
            "te-kureru",
            "てくれました",
            &["てくれました", "て呉れました"],
        );
        assert_seed_correct("te-kureru", "てくれた", &["てくれた", "て呉れた"]);
        assert_seed_correct(
            "te-ageru-morau",
            "てもらいました",
            &["てもらいました", "て貰いました"],
        );
        assert_seed_correct(
            "te-ageru-morau",
            "てあげました",
            &["てあげました", "て上げました"],
        );
        // Descriptive constructions from the unit brief stay Correct on their blanks.
        assert_seed_correct("te-kureru", "てくれます", &["てくれます"]); // 手伝ってくれます host
        assert_seed_correct("te-ageru-morau", "てもらいました", &["てもらいました"]); // 撮ってもらいました
        assert_seed_correct("te-ageru-morau", "てあげました", &["てあげました"]); // 作ってあげました
    }

    #[test]
    fn test_unit12_direction_swaps_hard_incorrect_with_hints() {
        assert_unit12_incorrect_with_hint(
            "ageru-kureru-morau",
            "くれました",
            "あげました",
            "toward me or my side: くれる",
        );
        assert_unit12_incorrect_with_hint(
            "te-kureru",
            "てくれました",
            "てあげました",
            "toward me or my side: くれる",
        );
        assert_unit12_incorrect_with_hint(
            "te-kureru",
            "てくれました",
            "あげました",
            "toward me or my side: くれる",
        );
        assert_unit12_incorrect_with_hint(
            "ageru-kureru-morau",
            "あげました",
            "くれました",
            "I give outward: あげる; くれる is never used for the speaker giving",
        );
        assert_unit12_incorrect_with_hint(
            "te-ageru-morau",
            "てあげました",
            "てくれました",
            "I give outward: あげる; くれる is never used for the speaker giving",
        );
        assert_unit12_incorrect_with_hint(
            "ageru-kureru-morau",
            "もらいました",
            "くれました",
            "私は…に/から → もらう; くれる needs the giver as subject",
        );
        assert_unit12_incorrect_with_hint(
            "contrast-giving",
            "もらいました",
            "くれました",
            "私は…に/から → もらう; くれる needs the giver as subject",
        );
        // もらう ↔ あげる on から / (I received) frame
        assert_seed_incorrect("ageru-kureru-morau", "もらいました", &["あげました"]);
        assert_seed_incorrect("contrast-giving", "もらいました", &["あげました"]);
        assert_seed_incorrect("ni-recipient", "もらいました", &["あげました"]);
    }

    #[test]
    fn test_unit12_particle_blanks() {
        // Source blanks: に and から both Correct (alt path) — structural must not reject.
        for hint in [
            "particle in blank • source (I borrowed)",
            "particle in blank • source (I received)",
            "particle in blank • source (I am learning)",
        ] {
            assert!(
                matches!(
                    grade_answer("から", "に", &["から".into()], hint, "", "", ""),
                    GradeOutcome::Correct { .. }
                ),
                "から must stay Correct on source blank ({hint})"
            );
            assert!(
                !is_unit12_structural_error("から", &["に".into(), "から".into()], hint),
                "structural must not reject から on source blank ({hint})"
            );
        }
        // Recipient に: から / へ / を → Incorrect (first に card is receiver (I gave)).
        assert_unit12_incorrect_with_hint(
            "ni-recipient",
            "に",
            "から",
            "から marks the giver, not the receiver",
        );
        assert_seed_incorrect("ni-recipient", "に", &["へ", "を"]);
        // てもらう non-transfer doer blank: から → Incorrect
        assert_unit12_incorrect_with_hint(
            "te-ageru-morau",
            "に",
            "から",
            "the person doing the favor takes に",
        );
        assert_seed_correct("te-ageru-morau", "に", &["に"]);
    }

    #[test]
    fn test_unit12_conjugation_mistakes_hard_incorrect() {
        assert_seed_incorrect("ageru-kureru-morau", "あげます", &["あげります"]);
        assert_seed_incorrect("ageru-kureru-morau", "くれました", &["くれります"]);
        // Direct targets for forms that may not appear as seed answers:
        assert_direct_incorrect("もらいます", "(I received)", &["もらいります"]);
        assert_direct_incorrect("もらった", "(I received)", &["もらた", "もらいた"]);
        assert_direct_incorrect("あげて", "(I give)", &["あげって"]);
        assert_direct_incorrect("くれて", "(gave to me)", &["くれって"]);
        // ×てくれります stays with the existing masu-stem guard (not duplicated poorly).
        assert_direct_incorrect("てくれる", "for me", &["てくれります"]);
        assert_direct_incorrect("てくれます", "for me", &["てくれります"]);
    }

    #[test]
    fn test_unit12_known_incorrect_te_form_before_favor() {
        for (wrong, correct) in [
            ("書きてあげる", "書いてあげる"),
            ("書きてあげます", "書いてあげます"),
            ("書きてあげました", "書いてあげました"),
            ("読みてもらう", "読んでもらう"),
            ("読みてもらいます", "読んでもらいます"),
            ("読みてもらいました", "読んでもらいました"),
            ("行いてくれる", "行ってくれる"),
            ("行いてくれます", "行ってくれます"),
            ("行いてくれました", "行ってくれました"),
        ] {
            assert!(
                is_known_incorrect_form(&normalize_jp(wrong), &[normalize_jp(correct)]),
                "{wrong} → {correct} must be in known_incorrect.json"
            );
            assert_eq!(
                grade_answer(wrong, correct, &[], "favor", "", "", ""),
                GradeOutcome::Incorrect,
                "{wrong} vs {correct}"
            );
        }
    }

    #[test]
    fn test_unit12_register_polite_plain_almost_right() {
        let h = almost_seed("ageru-kureru-morau", "あげました", "あげた", "register");
        assert!(
            h.to_lowercase().contains("register")
                || h.contains("polite")
                || h.contains("casual")
                || h.contains("plain")
                || !h.is_empty()
        );
        almost_seed("ageru-kureru-morau", "くれました", "くれた", "register");
        almost_seed("ageru-kureru-morau", "もらいました", "もらった", "register");
        almost_seed("te-kureru", "てくれました", "てくれた", "register");
        almost_seed("te-ageru-morau", "てあげました", "てあげた", "register");
        // Plain honorific on polite くれる card → register (not Incorrect).
        almost_seed("ageru-kureru-morau", "くれました", "くださった", "register");
    }

    /// Like `grade_seed_card`, but picks the sentence whose `jp_before` contains `needle`
    /// (needed when several Unit 12 cards share the same answer).
    fn grade_seed_card_matching(
        slug: &str,
        answer: &str,
        jp_needle: &str,
        input: &str,
    ) -> GradeOutcome {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
        let s = crate::seed_data_extra::sentences_for_grammar(g)
            .into_iter()
            .find(|s| s.answer == answer && s.jp_before.contains(jp_needle))
            .unwrap_or_else(|| {
                panic!(
                    "missing {slug} card with answer {answer} and jp_before containing {jp_needle}"
                )
            });
        let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
        grade_answer(
            input,
            s.answer,
            &alts,
            s.hint,
            slug,
            s.jp_after,
            s.jp_before,
        )
    }

    #[test]
    fn test_unit12_honorific_senior_correct_and_friend_over_polite() {
        // Senior cards: honorific alts are Correct.
        assert!(
            matches!(
                grade_seed_card_matching(
                    "ageru-kureru-morau",
                    "くれました",
                    "先生",
                    "くださいました"
                ),
                GradeOutcome::Correct { .. }
            ),
            "senior くれました + くださいました must be Correct"
        );
        assert!(
            matches!(
                grade_seed_card_matching(
                    "ageru-kureru-morau",
                    "くれました",
                    "先生",
                    "下さいました"
                ),
                GradeOutcome::Correct { .. }
            ),
            "senior くれました + 下さいました must be Correct"
        );
        assert!(
            matches!(
                grade_seed_card_matching(
                    "te-ageru-morau",
                    "てもらいました",
                    "先生",
                    "ていただきました"
                ),
                GradeOutcome::Correct { .. }
            ),
            "senior てもらいました + ていただきました must be Correct"
        );
        assert!(
            matches!(
                grade_seed_card_matching(
                    "te-ageru-morau",
                    "てもらいました",
                    "先生",
                    "て頂きました"
                ),
                GradeOutcome::Correct { .. }
            ),
            "senior てもらいました + て頂きました must be Correct"
        );
        assert!(
            matches!(
                grade_seed_card_matching(
                    "contrast-giving",
                    "もらいました",
                    "先輩",
                    "いただきました"
                ),
                GradeOutcome::Correct { .. }
            ),
            "senior もらいました + いただきました must be Correct"
        );
        assert!(
            matches!(
                grade_seed_card_matching("contrast-giving", "もらいました", "先輩", "頂きました"),
                GradeOutcome::Correct { .. }
            ),
            "senior もらいました + 頂きました must be Correct"
        );

        // Friend/family: matching-form honorific → AlmostRight (more polite than needed).
        let h = almost_seed(
            "ageru-kureru-morau",
            "くれました",
            "くださいました",
            "synonym",
        );
        assert!(
            h.contains("more polite"),
            "friend matching honorific should be neutral more-polite note, got {h}"
        );
        let h = almost_seed("te-kureru", "てくれました", "てくださいました", "synonym");
        assert!(
            h.contains("more polite"),
            "matching てくださいました on てくれました friend card, got {h}"
        );

        // Mismatched tense / polarity must NOT be treated as Correct over-polite.
        assert!(matches!(
            grade_seed_card("te-kureru", "てくれませんでした", "てくださいました"),
            GradeOutcome::AlmostRight { category, .. } if category == "polarity"
        ));
        assert!(matches!(
            grade_seed_card("te-kureru", "てくれました", "てくださいます"),
            GradeOutcome::AlmostRight { category, .. } if category == "tense"
        ));
        assert!(matches!(
            grade_seed_card("te-kureru", "てくれました", "てくださいませんでした"),
            GradeOutcome::AlmostRight { category, .. } if category == "polarity"
        ));
        // てくださいませんか → てくれませんか vs てくれました: not synonym Correct.
        let out = grade_seed_card("te-kureru", "てくれました", "てくださいませんか");
        assert!(
            !matches!(out, GradeOutcome::Correct { .. }),
            "てくださいませんか must not be Correct on てくれました, got {out:?}"
        );
        assert!(
            !matches!(
                out,
                GradeOutcome::AlmostRight { category, .. } if category == "synonym"
            ),
            "てくださいませんか must not be over-polite synonym, got {out:?}"
        );
        assert!(matches!(
            grade_seed_card_matching("ageru-kureru-morau", "くれました", "弟", "くださいます"),
            GradeOutcome::AlmostRight { category, .. } if category == "tense"
        ));
        assert!(matches!(
            grade_seed_card_matching(
                "ageru-kureru-morau",
                "くれました",
                "弟",
                "くださいませんでした"
            ),
            GradeOutcome::AlmostRight { category, .. } if category == "polarity"
        ));
        assert!(matches!(
            grade_seed_card("ageru-kureru-morau", "もらいました", "いただきます"),
            GradeOutcome::AlmostRight { category, .. } if category == "tense"
        ));
        let out = grade_seed_card("te-kureru", "てくれた", "てください");
        assert!(
            !matches!(out, GradeOutcome::Correct { .. }),
            "てください must not be Correct on てくれた, got {out:?}"
        );
        assert!(
            !matches!(
                out,
                GradeOutcome::AlmostRight { category, .. } if category == "synonym"
            ),
            "てください must not be over-polite synonym on てくれた, got {out:?}"
        );

        // Direction swaps stay hard Incorrect.
        assert_seed_incorrect("ageru-kureru-morau", "あげました", &["くださいました"]);
        assert_seed_incorrect("ageru-kureru-morau", "くれました", &["いただきました"]);
        assert_seed_incorrect("ageru-kureru-morau", "あげました", &["さしあげました"]);
        assert_seed_incorrect("ageru-kureru-morau", "くれました", &["さしあげました"]);
    }

    #[test]
    fn test_unit12_part2_correct_forms_stay_correct() {
        assert_seed_correct(
            "te-hoshii",
            "てほしいです",
            &["てほしいです", "て欲しいです"],
        );
        assert_seed_correct(
            "te-hoshii",
            "来ないでほしい",
            &["来ないでほしい", "こないでほしい"],
        );
        assert_seed_correct(
            "te-hoshii",
            "言わないでほしい",
            &["言わないでほしい", "いわないでほしい"],
        );
        assert_seed_correct(
            "itadakemasenka",
            "撮っていただけませんか",
            &[
                "撮っていただけませんか",
                "とっていただけませんか",
                "撮って頂けませんか",
                "とって頂けませんか",
                "撮ってくださいませんか",
            ],
        );
        assert_seed_correct(
            "te-hoshii",
            "持ってほしいです",
            &[
                "持ってほしいです",
                "もってほしいです",
                "持って欲しいです",
                "もって欲しいです",
            ],
        );
        assert_seed_correct(
            "te-yokatta",
            "てくれてありがとうございました",
            &[
                "てくれてありがとうございました",
                "て呉れてありがとうございました",
                "てくれてありがとうございます",
                "て呉れてありがとうございます",
            ],
        );
        assert_seed_correct(
            "itadakemasenka",
            "ていただけませんか",
            &["ていただけませんか", "て頂けませんか", "てくださいませんか"],
        );
        assert_seed_correct(
            "te-yokatta",
            "来てよかった",
            &["来てよかった", "きてよかった"],
        );
        assert_seed_correct(
            "te-yokatta",
            "なくてよかった",
            &["なくてよかった", "なくて良かった"],
        );
        assert_seed_correct(
            "te-yokatta",
            "てくれてありがとう",
            &["てくれてありがとう", "て呉れてありがとう"],
        );
        // 遅れ + なくてよかった card (glad I wasn't late).
        assert_seed_correct("te-yokatta", "なくてよかった", &["なくてよかった"]);
    }

    #[test]
    fn test_unit12_part2_tehoshii_mistakes() {
        assert_unit12_incorrect_with_hint(
            "te-hoshii",
            "てほしいです",
            "たいです",
            "たい is your own wish; for someone else, use てほしい",
        );
        assert_seed_incorrect("te-hoshii", "てほしいです", &["きたいです", "来たいです"]);
        assert_seed_incorrect("te-hoshii", "持ってほしいです", &["持ちたいです"]);
        // ×ないてほしい via known_incorrect on full-form hosts.
        assert_seed_incorrect(
            "te-hoshii",
            "来ないでほしい",
            &["来ないてほしい", "こないてほしい"],
        );
        assert_seed_incorrect(
            "te-hoshii",
            "言わないでほしい",
            &["言わないてほしい", "いわないてほしい"],
        );
        // Host-check: unrelated 泣いてほしくない is never a known_incorrect hit.
        assert!(!is_known_incorrect_form(
            &normalize_jp("泣いてほしくない"),
            &[
                normalize_jp("来ないでほしい"),
                normalize_jp("言わないでほしい"),
                normalize_jp("こないでほしい"),
                normalize_jp("いわないでほしい"),
            ]
        ));
        // ほしいです ↔ ほしい register on te-hoshii blanks.
        almost_seed("te-hoshii", "てほしいです", "てほしい", "register");
        almost_seed("te-hoshii", "ほしいです", "ほしい", "register");
    }

    #[test]
    fn test_unit12_part2_itadakemasenka_mistakes() {
        assert_unit12_incorrect_with_hint(
            "itadakemasenka",
            "ていただけませんか",
            "ていただきませんか",
            "use the can-form: いただけませんか / もらえませんか",
        );
        assert_seed_incorrect("itadakemasenka", "てもらえませんか", &["てもらいませんか"]);
        assert_seed_incorrect(
            "itadakemasenka",
            "撮っていただけませんか",
            &["撮っていただきませんか", "撮ってあげませんか"],
        );
        assert_seed_incorrect("itadakemasenka", "ていただけませんか", &["てあげませんか"]);
        // Wrong rung: casual on teacher / high polite on friend → register AlmostRight.
        let h = almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "てくれる？",
            "register",
        );
        assert!(
            h.to_lowercase().contains("rung")
                || h.to_lowercase().contains("listener")
                || h.to_lowercase().contains("register")
                || !h.is_empty()
        );
        // High polite on casual friend card → over-polite synonym.
        almost_seed(
            "itadakemasenka",
            "てくれる？",
            "ていただけませんか",
            "synonym",
        );
        almost_seed(
            "itadakemasenka",
            "てくれない？",
            "ていただけませんか",
            "synonym",
        );
    }

    #[test]
    fn test_unit12_part2_yokatta_mistakes() {
        assert_seed_incorrect("te-yokatta", "てよかった", &["ていいかった", "ていかった"]);
        assert_seed_incorrect(
            "te-yokatta",
            "てよかったです",
            &["ていいかったです", "ていかったです"],
        );
        assert_seed_incorrect(
            "te-yokatta",
            "来てよかった",
            &["来ていいかった", "来ていかった"],
        );
        assert_unit12_incorrect_with_hint(
            "te-yokatta",
            "てよかった",
            "てもよかった",
            "てもよかった means it was OK to",
        );
        assert_seed_incorrect(
            "te-yokatta",
            "てくれてありがとう",
            &["くれありがとう", "あげてありがとう"],
        );
        let h = almost_seed("te-yokatta", "なくてよかった", "ないでよかった", "synonym");
        assert!(h.contains("なくてよかった"), "got {h}");
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "てもらってありがとう",
            "synonym",
        );
        assert!(h.contains("てくれてありがとう"), "got {h}");
        almost_seed("te-yokatta", "てよかったです", "てよかった", "register");
    }

    #[test]
    fn test_unit12_round2_p0_typo_alt_and_conjugation() {
        // P0-1: typo alt gone; real kana Correct.
        assert_seed_incorrect(
            "itadakemasenka",
            "撮っていただけませんか",
            &["とっていだけませんか"],
        );
        assert_seed_correct(
            "itadakemasenka",
            "撮っていただけませんか",
            &["とっていただけませんか", "とって頂けませんか"],
        );
        // P0-3: dictionary / masu-stem て mistakes are hard Incorrect.
        assert_eq!(
            grade_seed_card("te-yokatta", "来てよかった", "来るてよかった"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card(
                "itadakemasenka",
                "撮っていただけませんか",
                "撮りていただけませんか"
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit12_round2_request_rung_ladder() {
        // Same casual rung Correct (alts).
        assert_seed_correct(
            "itadakemasenka",
            "てくれる？",
            &["てくれない？", "てくれる？"],
        );
        assert_seed_correct(
            "itadakemasenka",
            "てくれない？",
            &["てくれる？", "てくれない？"],
        );
        // Lower rung on very polite → register AlmostRight.
        let h = almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "てもらえませんか",
            "register",
        );
        assert!(
            h.contains("rung") || h.contains("listener") || h.contains("polite"),
            "{h}"
        );
        let h = almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "てくれませんか",
            "register",
        );
        assert!(
            h.contains("rung") || h.contains("listener") || h.contains("polite"),
            "{h}"
        );
        // Higher rung on 窓 てくれませんか card.
        let h = almost_seed(
            "itadakemasenka",
            "てくれませんか",
            "ていただけませんか",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");
        let h = almost_seed(
            "itadakemasenka",
            "てくれませんか",
            "てくださいませんか",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");
        let h = almost_seed(
            "itadakemasenka",
            "てくれませんか",
            "てもらえませんか",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");
        // Soft polite card.
        let h = almost_seed(
            "itadakemasenka",
            "てもらえませんか",
            "ていただけませんか",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");
        let h = almost_seed(
            "itadakemasenka",
            "てもらえませんか",
            "てくれませんか",
            "register",
        );
        assert!(
            h.contains("rung") || h.contains("listener") || h.contains("polite"),
            "{h}"
        );
        // Casual on polite / polite on casual.
        almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "てくれる？",
            "register",
        );
        let h = almost_seed("itadakemasenka", "てくれる？", "てくれませんか", "synonym");
        assert!(h.contains("more polite"), "{h}");
        // Affirmative ますか same rung → softer synonym.
        let h = almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "ていただけますか",
            "synonym",
        );
        assert!(h.contains("ませんか") || h.contains("softer"), "{h}");
        let h = almost_seed(
            "itadakemasenka",
            "てくれませんか",
            "てくれますか",
            "synonym",
        );
        assert!(h.contains("ませんか") || h.contains("softer"), "{h}");
        // てもらえる？ on casual.
        let h = almost_seed("itadakemasenka", "てくれる？", "てもらえる？", "synonym");
        assert!(h.contains("くれる"), "{h}");
        // Statement てくれます on casual → Incorrect (P1-10 / comment 3).
        assert_seed_incorrect("itadakemasenka", "てくれる？", &["てくれます"]);
        assert_seed_incorrect("itadakemasenka", "てくれない？", &["てくれます"]);
        // Hard Incorrect still.
        assert_seed_incorrect(
            "itadakemasenka",
            "ていただけませんか",
            &["てあげませんか", "ていただきませんか"],
        );
        assert_seed_incorrect("itadakemasenka", "てもらえませんか", &["てもらいませんか"]);
    }

    #[test]
    fn test_unit12_round2_tehoshii_temoraitai_and_naide() {
        // Person card: てもらいたい AlmostRight synonym, not たい hint.
        let h = almost_seed("te-hoshii", "てほしいです", "てもらいたいです", "synonym");
        assert!(h.contains("てほしい"), "{h}");
        assert!(!h.contains("たい is your own wish"), "{h}");
        let h = almost_seed(
            "te-hoshii",
            "持ってほしいです",
            "持ってもらいたいです",
            "synonym",
        );
        assert!(h.contains("てほしい"), "{h}");
        // Rain card: でもらいたい Incorrect with rain hint.
        assert_unit12_incorrect_with_hint(
            "te-hoshii",
            "でほしいです",
            "でもらいたいです",
            "Rain can't do you a favor; use てほしい for things you want to happen.",
        );
        // 来てほしくない on 来ないでほしい card.
        let h = almost_seed("te-hoshii", "来ないでほしい", "来てほしくない", "synonym");
        assert!(h.contains("ないでほしい"), "{h}");
        // ほしくない ↔ ほしくないです register.
        almost_seed("te-hoshii", "ほしくないです", "ほしくない", "register");
    }

    #[test]
    fn test_unit12_round2_thanks_register_and_honorific() {
        // Polite card: present + honorific are Correct alts.
        assert_seed_correct(
            "te-yokatta",
            "てくれてありがとうございました",
            &[
                "てくれてありがとうございます",
                "てくださってありがとうございました",
                "て下さってありがとうございます",
            ],
        );
        // Casual card: てくださって… over-polite AlmostRight.
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "てくださってありがとう",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");
        // ていただいて… synonym like てもらって.
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "ていただいてありがとう",
            "synonym",
        );
        assert!(h.contains("てくれてありがとう"), "{h}");
        // ありがとう ↔ ありがとうございます register.
        almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "てくれてありがとうございます",
            "register",
        );
    }

    #[test]
    fn test_unit12_round3_thanks_statement_host_rung() {
        // P0-A thanks.
        assert_seed_incorrect(
            "te-yokatta",
            "てくれてありがとうございました",
            &["てあげてありがとう", "てくれありがとう"],
        );
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "てくれてありがとうございました",
            "register",
        );
        assert!(h.contains("casual") || h.contains("plain"), "{h}");
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとうございました",
            "てくださってありがとう",
            "register",
        );
        assert!(h.contains("polite"), "{h}");
        // Keep polite-card Correct alts / casual over-polite.
        assert_seed_correct(
            "te-yokatta",
            "てくれてありがとうございました",
            &[
                "てくれてありがとうございます",
                "てくださってありがとうございました",
                "てくださってありがとうございます",
            ],
        );
        let h = almost_seed(
            "te-yokatta",
            "てくれてありがとう",
            "てくださってありがとう",
            "synonym",
        );
        assert!(h.contains("more polite"), "{h}");

        // P0-B statement te-kureru card.
        almost_seed("te-kureru", "てくれる", "てくれます", "register");
        almost_seed("te-kureru", "てくれる", "て呉れます", "register");
        assert_seed_incorrect(
            "te-kureru",
            "てくれる",
            &[
                "てくれませんか",
                "てくださいますか",
                "てくださいませんか",
                "ていただけませんか",
            ],
        );
        // Casual request cards still reject statement てくれます.
        assert_seed_incorrect("itadakemasenka", "てくれる？", &["てくれます"]);

        // P1-A host-check near-misses.
        assert_seed_incorrect(
            "te-hoshii",
            "てほしいです",
            &[
                "でもらいたいです",
                "持ってもらいたいです",
                "来ないでもらいたいです",
            ],
        );
        assert_seed_incorrect("te-hoshii", "言わないでほしい", &["来てほしくない"]);
        assert_seed_incorrect(
            "te-hoshii",
            "持ってほしいです",
            &["来ないでもらいたいです", "てもらいたいです"],
        );
        almost_seed(
            "te-hoshii",
            "持ってほしいです",
            "持ってもらいたいです",
            "synonym",
        );
        almost_seed("te-hoshii", "てほしいです", "てもらいたいです", "synonym");
        almost_seed("te-hoshii", "来ないでほしい", "来てほしくない", "synonym");
        assert_seed_incorrect(
            "itadakemasenka",
            "てくれませんか",
            &[
                "撮ってもらえませんか",
                "撮りていただけませんか",
                "撮るていただけませんか",
            ],
        );

        // P1-B もらえる？ on polite cards → lower-rung register.
        let h = almost_seed(
            "itadakemasenka",
            "ていただけませんか",
            "てもらえる？",
            "register",
        );
        assert!(h.contains("rung") || h.contains("listener"), "{h}");
        let h = almost_seed(
            "itadakemasenka",
            "てくれませんか",
            "てもらえない？",
            "register",
        );
        assert!(h.contains("rung") || h.contains("listener"), "{h}");
        almost_seed("itadakemasenka", "てくれる？", "てもらえる？", "synonym");

        // Nit: can-form across rungs.
        assert_unit12_incorrect_with_hint(
            "itadakemasenka",
            "てくれませんか",
            "ていただきませんか",
            "use the can-form: いただけませんか / もらえませんか",
        );
        assert_unit12_incorrect_with_hint(
            "itadakemasenka",
            "てくれる？",
            "てもらいませんか",
            "use the can-form: いただけませんか / もらえませんか",
        );
        assert_unit12_incorrect_with_hint(
            "itadakemasenka",
            "ていただけませんか",
            "てもらいませんか",
            "use the can-form: いただけませんか / もらえませんか",
        );
    }

    #[test]
    fn test_unit12_round4_kuru_host_canform_thanks() {
        // P0: 来る host fold — kana きてほしくない on 来ないでほしい.
        for input in [
            "きてほしくない",
            "きて欲しくない",
            "来てほしくない",
            "来て欲しくない",
        ] {
            let h = almost_seed("te-hoshii", "来ないでほしい", input, "synonym");
            assert!(h.contains("ないでほしい"), "{input} → {h}");
        }
        // Wrong verb still Incorrect.
        assert_seed_incorrect(
            "te-hoshii",
            "言わないでほしい",
            &["来てほしくない", "きてほしくない"],
        );

        // Nit: can-form on both casual request cards (not direction くれる).
        for answer in ["てくれる？", "てくれない？"] {
            for input in ["ていただきませんか", "てもらいませんか"] {
                assert_unit12_incorrect_with_hint(
                    "itadakemasenka",
                    answer,
                    input,
                    "use the can-form: いただけませんか / もらえませんか",
                );
            }
        }

        // Nit: verb repeated into ending thanks blank → Incorrect.
        assert_eq!(
            grade_seed_card(
                "te-yokatta",
                "てくれてありがとうございました",
                "来てくれて、ありがとう"
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card(
                "te-yokatta",
                "てくれてありがとうございました",
                "来てくれてありがとう"
            ),
            GradeOutcome::Incorrect
        );
        // Plain thanks without repeated host still register AlmostRight.
        almost_seed(
            "te-yokatta",
            "てくれてありがとうございました",
            "てくれてありがとう",
            "register",
        );
    }

    #[test]
    fn test_unit12_round5_naide_polarity_kuru_conj() {
        // P0-A: affirmative てもらいたい on negative-wish card → Incorrect.
        assert_seed_incorrect(
            "te-hoshii",
            "来ないでほしい",
            &[
                "来てもらいたい",
                "きてもらいたい",
                "来てもらいたいです",
                "来ていただきたい",
            ],
        );
        // Negative ないでもらいたい stays AlmostRight synonym (kana + kanji).
        for input in ["来ないでもらいたい", "こないでもらいたい"] {
            let h = almost_seed("te-hoshii", "来ないでほしい", input, "synonym");
            assert!(h.contains("てほしい"), "{input} → {h}");
        }
        // てほしくない synonym still works (Round 4).
        for input in [
            "来てほしくない",
            "きてほしくない",
            "来て欲しくない",
            "きて欲しくない",
        ] {
            let h = almost_seed("te-hoshii", "来ないでほしい", input, "synonym");
            assert!(h.contains("ないでほしい"), "{input} → {h}");
        }
        // Affirmative person-wish cards unchanged.
        almost_seed("te-hoshii", "てほしいです", "てもらいたいです", "synonym");
        almost_seed("te-hoshii", "てほしいです", "ていただきたいです", "synonym");
        assert_unit12_incorrect_with_hint(
            "te-hoshii",
            "でほしいです",
            "でもらいたいです",
            "Rain can't do you a favor; use てほしい for things you want to happen.",
        );

        // P0-B: bad 来る allomorphs → Incorrect (not synonym/typo/register).
        assert_seed_incorrect(
            "te-hoshii",
            "来ないでほしい",
            &[
                "こてほしくない",
                "こて欲しくない",
                "こてもらいたいです",
                "きないでほしい",
            ],
        );
        // Valid allomorphs.
        assert_seed_correct("te-hoshii", "来ないでほしい", &["こないでほしい"]);
        almost_seed(
            "te-hoshii",
            "来ないでほしい",
            "こないでもらいたい",
            "synonym",
        );
        almost_seed("te-hoshii", "来ないでほしい", "きてほしくない", "synonym");
        // Wrong verb + bad kuru still Incorrect.
        assert_seed_incorrect(
            "te-hoshii",
            "言わないでほしい",
            &["来てほしくない", "きてほしくない", "こてほしくない"],
        );
        // Host-boundary: き inside 起きる / できる must not be graded as ×きないで.
        almost_direct(
            "起きないでほしい",
            "(want someone to)",
            "起きないでほしいです",
            "register",
        );
        almost_direct(
            "できないでほしくない",
            "(want someone to)",
            "できないでほしくないです",
            "register",
        );
    }

    #[test]
    fn test_unit12_multibyte_emoji_inputs_never_panic() {
        let junk = [
            "😀",
            "🎁友達にあげました",
            "🎁くれました",
            "🎁もらいました",
            "🎁てくれました",
            "くれぐれも",
            "🎁くれぐれも",
            "👨‍👩‍👧‍👦あげます",
            "🎁てほしいです",
            "🎁ていただけませんか",
            "🎁てよかった",
        ];
        let cards = [
            ("ageru-kureru-morau", "あげました"),
            ("ageru-kureru-morau", "くれました"),
            ("ageru-kureru-morau", "もらいました"),
            ("te-kureru", "てくれました"),
            ("te-ageru-morau", "てあげました"),
            ("te-ageru-morau", "てもらいました"),
            ("ni-recipient", "に"),
            ("contrast-giving", "もらいました"),
            ("te-hoshii", "てほしいです"),
            ("itadakemasenka", "ていただけませんか"),
            ("te-yokatta", "てよかった"),
        ];
        for (slug, answer) in cards {
            for input in junk {
                let out = grade_seed_card(slug, answer, input);
                assert!(
                    !matches!(out, GradeOutcome::Correct { .. }),
                    "{slug}/{answer}: junk {input:?} must not be Correct"
                );
            }
        }
        for target in [
            "🎁あげました",
            "🎁くれました",
            "🎁もらいました",
            "🎁てくれました",
        ] {
            let _ = grade_answer("あげました", target, &[], "(I gave)", "", "", "");
            let _ = grade_answer("🎁あげります", target, &[], "(I gave)", "", "", "");
        }
    }

    // -----------------------------------------------------------------------
    // Unit 13: volitional / (よ)うと思う / 予定 / contrast-intention
    // -----------------------------------------------------------------------

    #[test]
    fn test_unit13_volitional_correct_forms_stay_correct() {
        assert_seed_correct("volitional", "行こう", &["行こう", "いこう"]);
        assert_seed_correct("volitional", "食べよう", &["食べよう", "たべよう"]);
        assert_seed_correct("volitional", "しよう", &["しよう"]);
        assert_seed_correct("volitional", "来よう", &["来よう", "こよう"]);
        assert_seed_correct("volitional", "起きよう", &["起きよう", "おきよう"]);
        assert_seed_correct("volitional", "買おう", &["買おう", "かおう"]);
        assert_seed_correct("volitional", "待とう", &["待とう", "まとう"]);
        assert_seed_correct("volitional", "話そう", &["話そう", "はなそう"]);
        // 起きよう / できよう must never be graded as ×きよう Incorrect (grader-only for できよう).
        assert!(matches!(
            grade_seed_card("volitional", "起きよう", "起きよう"),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("できよう", "できよう", &[], "plain volitional", "", "", ""),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit13_volitional_formation_hard_incorrect() {
        assert_seed_incorrect(
            "volitional",
            "行こう",
            &["行きよう", "いきよう", "行こうう", "いこうう"],
        );
        assert_seed_incorrect(
            "volitional",
            "食べよう",
            &["食べおう", "たべおう", "食べようう", "食べるよう"],
        );
        assert_seed_incorrect("volitional", "しよう", &["しろう", "しようう"]);
        assert_seed_incorrect(
            "volitional",
            "来よう",
            &["きよう", "来おう", "こようう", "来ようう"],
        );
        assert_seed_incorrect("volitional", "買おう", &["買おうう", "かおうう"]);
        // 起きよう stays Correct; ×起きおう is formation Incorrect. Bare きよう is a
        // typo near-miss vs おきよう — not the 来る ×きよう structural path.
        assert_seed_incorrect("volitional", "起きよう", &["起きおう"]);
        assert!(matches!(
            grade_seed_card("volitional", "起きよう", "起きよう"),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit13_volitional_mashou_register_almost_right() {
        almost_seed("volitional", "行こう", "行きましょう", "register");
        almost_seed("volitional", "食べよう", "食べましょう", "register");
        almost_seed("volitional", "しよう", "しましょう", "register");
        // す-row godan: 話す → 話そう ↔ 話しましょう
        almost_seed("volitional", "話そう", "話しましょう", "register");
        almost_direct("話しましょう", "(invitation)", "話そう", "register");
    }

    #[test]
    fn test_unit13_you_to_omou_correct_and_prediction_near_miss() {
        assert_seed_correct(
            "you-to-omou",
            "行こうと思います",
            &["行こうと思います", "いこうと思います", "行こうとおもいます"],
        );
        assert_seed_correct(
            "you-to-omou",
            "買おうと思っています",
            &["買おうと思っています", "かおうと思っています"],
        );
        assert_seed_correct(
            "you-to-omou",
            "来ようと思います",
            &["来ようと思います", "こようと思います"],
        );
        // Prediction 行くと思う → AlmostRight, not Incorrect
        let h = almost_seed(
            "you-to-omou",
            "行こうと思います",
            "行くと思います",
            "synonym",
        );
        assert!(
            h.contains("prediction") || h.contains("行こう") || h.contains("volitional"),
            "hint should explain prediction vs intention: {h}"
        );
        almost_seed("you-to-omou", "行こうと思います", "行くと思う", "synonym");
        // Wrong-verb predictions must NOT get the prediction AlmostRight hint.
        for input in ["行くと思う", "来ると思う"] {
            let out = grade_seed_card("you-to-omou", "食べようと思う", input);
            match out {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_ne!(
                        category, "synonym",
                        "{input} must not be prediction synonym AlmostRight (got {hint})"
                    );
                    assert!(
                        !hint.contains("prediction") && !hint.contains("Intention"),
                        "{input} must not use the prediction hint: {hint}"
                    );
                }
                GradeOutcome::Incorrect => {}
                other => panic!("unexpected grade for {input}: {other:?}"),
            }
        }
        let rain = grade_seed_card("you-to-omou", "行こうと思います", "雨が降ると思います");
        match rain {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_ne!(
                    category, "synonym",
                    "rain sentence must not be prediction synonym"
                );
                assert!(!hint.contains("prediction"), "hint: {hint}");
            }
            GradeOutcome::Incorrect => {}
            other => panic!("unexpected grade for rain sentence: {other:?}"),
        }
        // Formation errors inside と思う are hard Incorrect (not typo / prediction).
        assert_seed_incorrect("you-to-omou", "来ようと思います", &["きようと思います"]);
        assert_seed_incorrect(
            "you-to-omou",
            "行こうと思います",
            &[
                "行きようと思います",
                "行こううと思います",
                "行きますと思います",
            ],
        );
        // ましょうと思う is odd → Incorrect
        assert_seed_incorrect(
            "you-to-omou",
            "行こうと思います",
            &["行きましょうと思います", "行きましょうと思う"],
        );
        // Register / aspect
        almost_seed(
            "you-to-omou",
            "行こうと思います",
            "行こうと思う",
            "register",
        );
        almost_seed(
            "you-to-omou",
            "しようと思っています",
            "しようと思います",
            "tense",
        );
    }

    #[test]
    fn test_unit13_yotei_correct_and_register() {
        assert_seed_correct(
            "yotei",
            "行く予定です",
            &["行く予定です", "いく予定です", "いくよていです"],
        );
        assert_seed_correct("yotei", "の予定です", &["の予定です", "のよていです"]);
        assert_seed_correct(
            "yotei",
            "予定があります",
            &["予定があります", "よていがあります"],
        );
        almost_seed("yotei", "行く予定です", "行く予定だ", "register");
        almost_seed("yotei", "予定があります", "予定がある", "register");
        // Nの予定です ↔ Nの予定があります (both natural on noun frames)
        almost_seed("yotei", "の予定です", "の予定があります", "synonym");
        almost_seed(
            "contrast-intention",
            "の予定です",
            "の予定があります",
            "synonym",
        );
        // Verb + 予定です cards: 予定があります is NOT "also natural"
        // (電車は三時に着く予定があります is unnatural).
        for input in ["予定があります", "よていがあります"] {
            let out = grade_seed_card_matching("yotei", "予定です", "電車", input);
            match out {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_ne!(
                        category, "synonym",
                        "train card must not give Also-natural synonym for {input}"
                    );
                    assert!(
                        !hint.contains("Also natural"),
                        "train card must not claim Also natural for {input}: {hint}"
                    );
                }
                GradeOutcome::Incorrect | GradeOutcome::Correct { .. } => {}
            }
        }
        // Bare existence ↔ schedule swap is no longer synonym AlmostRight.
        for (answer, input) in [
            ("予定があります", "予定です"),
            ("予定です", "予定があります"),
        ] {
            let out = grade_seed_card("yotei", answer, input);
            match out {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_ne!(
                        category, "synonym",
                        "{answer}/{input} must not be synonym AlmostRight"
                    );
                    assert!(
                        !hint.contains("Also natural"),
                        "{answer}/{input} must not claim Also natural: {hint}"
                    );
                }
                GradeOutcome::Incorrect | GradeOutcome::Correct { .. } => {}
            }
        }
    }

    #[test]
    fn test_unit13_contrast_intention_cued_answers() {
        assert_seed_correct("contrast-intention", "つもりです", &["つもりです"]);
        assert_seed_correct(
            "contrast-intention",
            "行こうと思います",
            &["行こうと思います", "いこうと思います"],
        );
        assert_seed_correct(
            "contrast-intention",
            "予定です",
            &["予定です", "よていです"],
        );
    }

    #[test]
    fn test_unit13_emoji_prefixed_grading_safe() {
        for input in [
            "😀行こう",
            "😀行きよう",
            "😀きよう",
            "😀行こうと思います",
            "😀行くと思います",
            "😀予定です",
        ] {
            let _ = grade_seed_card("volitional", "行こう", input);
            let _ = grade_seed_card("volitional", "来よう", input);
            let _ = grade_seed_card("volitional", "起きよう", input);
            let _ = grade_seed_card("you-to-omou", "行こうと思います", input);
            let _ = grade_seed_card("yotei", "行く予定です", input);
        }
        // Emoji-prefixed Correct still works after normalize strips? emoji remains —
        // not Correct unless exact; just must not panic / must not false Correct on junk.
        assert!(!matches!(
            grade_seed_card("volitional", "行こう", "😀"),
            GradeOutcome::Correct { .. }
        ));
    }

    // -----------------------------------------------------------------------
    // Unit 14: と / ば / たら / なら conditionals (part 1)
    // -----------------------------------------------------------------------

    const UNIT14_HINT_MARKERS: &[&str] = &[
        "automatic/habitual と",
        "core ば conditional",
        "contextual なら",
        "completion-focused たら",
        "ばいい and ばよかった are separate",
        "This sentence wants the automatic / directions と",
        "automatic or habitual results usually take と",
        "this card practices the core ば conditional",
        "this card practices hypothetical ば",
        "this card practices contextual なら",
        "this card practices completion-focused たら",
        "んなら is the colloquial contraction",
        "ばよかった is regret",
        "ばいい is soft advice",
        "たらいい also asks/gives advice",
        "たらよかった is also regret",
        "どうしたらいいですか asks what to do",
        "たらどうですか is a soft suggestion",
        "てもいい is permission",
        "permission — this card wants even-if",
        "Core conditional と marks an automatic result",
        "たら also works as if/when; this card practices formal 場合",
        "だったのなら",
        "なのなら",
    ];

    fn outcome_has_unit14_hint(out: &GradeOutcome) -> bool {
        match out {
            GradeOutcome::AlmostRight { hint, .. } => {
                UNIT14_HINT_MARKERS.iter().any(|m| hint.contains(m))
                    || hint.contains("automatic/habitual")
                    || hint.contains("core ば")
                    || hint.contains("contextual なら")
                    || hint.contains("completion-focused たら")
                    || hint.contains("ばいい and ばよかった")
                    || hint.contains("んなら")
                    || hint.contains("ばよかった")
                    || hint.contains("ばいい")
                    || hint.contains("たらいい")
                    || hint.contains("たらどう")
                    || hint.contains("てもいい")
                    || hint.contains("場合は")
                    || hint.contains("といい")
                    || hint.contains("だったのなら")
            }
            _ => false,
        }
    }

    #[test]
    fn test_unit14_conditional_correct_forms_stay_correct() {
        assert_seed_correct("to-conditional", "と", &["と"]);
        assert_seed_correct("tara-conditional", "たら", &["たら"]);
        assert_seed_correct("ba-conditional", "れば", &["れば"]);
        assert_seed_correct("ba-conditional", "ければ", &["ければ"]);
        assert_seed_correct("nara-conditional", "なら", &["なら", "のなら"]);
        assert_seed_correct("contrast-conditionals", "と", &["と"]);
        assert_seed_correct("contrast-conditionals", "たら", &["たら"]);
        assert_seed_correct("contrast-conditionals", "ければ", &["ければ"]);
        assert_seed_correct("contrast-conditionals", "なら", &["なら", "のなら"]);
        assert!(matches!(
            grade_answer("書けば", "書けば", &[], "ば-form", "ba-conditional", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "安かったら",
                "安かったら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "学生なら",
                "学生なら",
                &[],
                "なら",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn test_unit14_formation_hard_incorrect() {
        assert_direct_incorrect_ctx(
            "書けば",
            "ば-form",
            "ba-conditional",
            "",
            &["書くば", "書きますば", "😀書くば"],
        );
        assert_direct_incorrect_ctx(
            "食べれば",
            "ば-form",
            "ba-conditional",
            "",
            &["食べればった", "食べるば", "たべればった"],
        );
        assert_direct_incorrect_ctx(
            "すれば",
            "ば-form",
            "ba-conditional",
            "",
            &["するば", "しますば", "練習するば", "練習しますば"],
        );
        assert_direct_incorrect_ctx(
            "安ければ",
            "ば-form",
            "ba-conditional",
            "",
            &["安いば", "安くば"],
        );
        assert_direct_incorrect_ctx("よければ", "ば-form", "ba-conditional", "", &["いければ"]);
        assert_direct_incorrect_ctx(
            "安かったら",
            "たら-form",
            "tara-conditional",
            "",
            &["安いだったら", "安くたら"],
        );
        assert_direct_incorrect_ctx(
            "着いたら",
            "たら-form",
            "tara-conditional",
            "",
            &["着きますたら"],
        );
        assert_direct_incorrect_ctx(
            "開けたら",
            "たら-form",
            "tara-conditional",
            "",
            &["開けるたら"],
        );
        assert_direct_incorrect_ctx(
            "帰ったら",
            "たら-form",
            "tara-conditional",
            "",
            &["帰るたら"],
        );
        assert_direct_incorrect_ctx(
            "話したら",
            "たら-form",
            "tara-conditional",
            "",
            &["話すたら"],
        );
        assert_direct_incorrect_ctx(
            "来たら",
            "たら-form",
            "tara-conditional",
            "",
            &["くたら", "こたら"],
        );
        assert_direct_incorrect_ctx("学生なら", "なら", "nara-conditional", "", &["学生だなら"]);
        assert_direct_incorrect_ctx("静かなら", "なら", "nara-conditional", "", &["静かければ"]);
        assert_direct_incorrect_ctx(
            "静かであれば",
            "なら",
            "nara-conditional",
            "",
            &["静かければ"],
        );
        assert_seed_incorrect("ba-conditional", "れば", &["るば", "ますば", "するば"]);
        assert_seed_incorrect("ba-conditional", "ければ", &["いば", "くば"]);
        assert_seed_incorrect("tara-conditional", "たら", &["ますたら", "るたら"]);
        assert_seed_incorrect("nara-conditional", "なら", &["だなら"]);
    }

    #[test]
    fn test_unit14_to_plus_request_hard_incorrect() {
        assert_eq!(
            grade_seed_card("tara-conditional", "たら", "と"),
            GradeOutcome::Incorrect,
            "と on tara request card must be hard Incorrect"
        );
        // Contrast なら card: jp_after has てください — bare と is Incorrect.
        assert_eq!(
            grade_seed_card("contrast-conditionals", "なら", "と"),
            GradeOutcome::Incorrect,
            "bare と on contrast なら request card must be Incorrect"
        );
        assert_eq!(
            grade_answer(
                "行くと早く行ってください",
                "なら",
                &["のなら".into()],
                "(if that's the plan) • if you're going, go early",
                "contrast-conditionals",
                "、早く行ってください。",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "家に帰ると電話してください",
                "たら",
                &[],
                "request after completion",
                "tara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_grammatical_cross_conditional_almost_right() {
        // Bare たら on bare と is NOT AlmostRight (needs a た-stem host).
        let bare_tara = grade_seed_card("to-conditional", "と", "たら");
        assert!(
            !matches!(bare_tara, GradeOutcome::AlmostRight { .. })
                || !outcome_has_unit14_hint(&bare_tara),
            "bare たら on と blank must not be Unit14 AlmostRight: {bare_tara:?}"
        );
        // と ↔ なら bare swap remains AlmostRight.
        almost_seed("to-conditional", "と", "なら", "synonym");
        // Full sentence shape stays AlmostRight.
        let h2 = almost_direct_ctx(
            "春になると",
            "automatic seasonal result",
            "to-conditional",
            "",
            "春になったら",
            "synonym",
        );
        assert!(
            h2.contains('と') || h2.contains("automatic") || h2.contains("たら"),
            "hint={h2}"
        );
        // Bare たら on れば is not AlmostRight; ったら on 練習す+れば is malformed Incorrect.
        let bare_on_ba = grade_seed_card("ba-conditional", "れば", "たら");
        assert!(
            !matches!(
                bare_on_ba,
                GradeOutcome::AlmostRight {
                    category: "synonym",
                    ..
                }
            ) || !outcome_has_unit14_hint(&bare_on_ba),
            "bare たら on れば must not be cross-conditional AlmostRight: {bare_on_ba:?}"
        );
        assert_eq!(
            grade_seed_card("ba-conditional", "れば", "ったら"),
            GradeOutcome::Incorrect,
            "練習す+ったら must be Incorrect"
        );
        // Well-formed っ-host + ったら on a ba card remains synonym AlmostRight.
        match grade_answer(
            "ったら",
            "れば",
            &[],
            "general result",
            "ba-conditional",
            "",
            "会っ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("会っ+ったら on ba must be synonym AlmostRight, got {other:?}"),
        }
        // Discovery たら: bare と is not AlmostRight (bare たら targets allow no swap).
        let discovery = grade_answer(
            "と",
            "たら",
            &[],
            "past discovery • when I opened",
            "tara-conditional",
            "、雪が降っていた。",
            "",
        );
        assert!(
            !matches!(discovery, GradeOutcome::AlmostRight { .. })
                || !outcome_has_unit14_hint(&discovery),
            "bare と on discovery たら must not be Unit14 AlmostRight: {discovery:?}"
        );
    }

    #[test]
    fn test_unit14_ba_yokatta_not_correct_on_ba_cards() {
        for input in ["ばよかった", "ばいい", "ばよかったです", "ばいいです"] {
            let out = grade_seed_card("ba-conditional", "れば", input);
            assert!(
                !matches!(out, GradeOutcome::Correct { .. }),
                "{input} must not be Correct on ba card: {out:?}"
            );
            match out {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym");
                    assert!(
                        hint.contains("ばいい")
                            || hint.contains("ばよかった")
                            || hint.contains("core"),
                        "hint={hint}"
                    );
                }
                GradeOutcome::Incorrect => {}
                other => panic!("unexpected grade for {input}: {other:?}"),
            }
        }
        let out = grade_answer(
            "書けばよかった",
            "書けば",
            &[],
            "ば-form",
            "ba-conditional",
            "",
            "",
        );
        assert!(
            !matches!(out, GradeOutcome::Correct { .. }),
            "書けばよかった must not be Correct: {out:?}"
        );
    }

    #[test]
    fn test_unit14_nnara_almost_right_register() {
        match grade_seed_card("nara-conditional", "なら", "んなら") {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("んなら")
                        || hint.contains("のなら")
                        || hint.contains("colloquial"),
                    "hint={hint}"
                );
            }
            other => panic!("んなら must be AlmostRight register, got {other:?}"),
        }
        // Must not become Correct via alts.
        assert!(!matches!(
            grade_seed_card("nara-conditional", "なら", "んなら"),
            GradeOutcome::Correct { .. }
        ));
        match grade_answer(
            "行くんなら",
            "行くなら",
            &[],
            "advice on a plan",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(hint.contains("んなら") || hint.contains("のなら"));
            }
            other => panic!("行くんなら must be AlmostRight register, got {other:?}"),
        }
    }

    #[test]
    fn test_unit14_slug_gate_non_unit14_seeds() {
        let probes = [
            "と",
            "たら",
            "だら",
            "なら",
            "のなら",
            "ば",
            "れば",
            "ければ",
            "ばいい",
            "なければ",
            "としたら",
            "ならば",
        ];
        let must_check = [
            "to-and",
            "to-with",
            "toka-toka",
            "contrast-to-ya",
            "to-shitara",
            "nakereba-naranai",
        ];
        let unit14 = [
            "to-conditional",
            "tara-conditional",
            "ba-conditional",
            "nara-conditional",
            "contrast-conditionals",
            "ba-ii",
            "tara-dou",
            "ba-yokatta",
            "to-ii",
            "te-mo-even-if",
            "baai-wa",
        ];
        for g in crate::seed_data_extra::all_seed_grammar() {
            if unit14.contains(&g.slug) {
                continue;
            }
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for input in probes {
                    let out = grade_answer(input, s.answer, &alts, s.hint, g.slug, s.jp_after, "");
                    assert!(
                        !outcome_has_unit14_hint(&out),
                        "Unit14 hint leaked on {} / {} with input {}: {out:?}",
                        g.slug,
                        s.answer,
                        input
                    );
                }
            }
        }
        for slug in must_check {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed {slug}"));
            let s = crate::seed_data_extra::sentences_for_grammar(g)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("no sentences for {slug}"));
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            for input in probes {
                let out = grade_answer(input, s.answer, &alts, s.hint, slug, s.jp_after, "");
                assert!(
                    !outcome_has_unit14_hint(&out),
                    "{slug} must stay free of Unit14 hints for {input}: {out:?}"
                );
            }
        }
    }

    #[test]
    fn test_unit14_emoji_prefixed_grading_safe() {
        for input in [
            "😀と",
            "😀たら",
            "😀れば",
            "😀書くば",
            "😀安いだったら",
            "😀ばよかった",
            "😀春になったら",
        ] {
            let _ = grade_seed_card("to-conditional", "と", input);
            let _ = grade_seed_card("tara-conditional", "たら", input);
            let _ = grade_seed_card("ba-conditional", "れば", input);
            let _ = grade_answer(input, "書けば", &[], "ば-form", "ba-conditional", "", "");
            let _ = grade_answer(
                input,
                "安かったら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                "",
            );
        }
        assert_eq!(
            grade_answer(
                "😀書くば",
                "書けば",
                &[],
                "ば-form",
                "ba-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card("tara-conditional", "たら", "😀と"),
            GradeOutcome::Incorrect
        );
        // Emoji + なら (allowed bare swap) on と card.
        almost_seed("to-conditional", "と", "😀なら", "synonym");
    }

    #[test]
    fn test_unit14_malformed_conditional_swaps_incorrect() {
        // P1-A: ba mid-mora / incomplete stem fills.
        assert_eq!(
            grade_seed_card_matching("ba-conditional", "れば", "練習", "たら"),
            GradeOutcome::Incorrect,
            "練習す+たら"
        );
        assert_eq!(
            grade_seed_card_matching("ba-conditional", "れば", "練習", "ったら"),
            GradeOutcome::Incorrect,
            "練習す+ったら"
        );
        assert_eq!(
            grade_seed_card_matching("ba-conditional", "れば", "時間", "たら"),
            GradeOutcome::Incorrect,
            "時間があ+たら"
        );
        assert_eq!(
            grade_seed_card_matching("ba-conditional", "れば", "時間", "なら"),
            GradeOutcome::Incorrect,
            "時間があ+なら"
        );

        // P1-A: nara / contrast 行くたら; tara 安いければ; to なるたら / 行くたら.
        assert_eq!(
            grade_seed_card_matching("nara-conditional", "なら", "日本", "行くたら"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("contrast-conditionals", "なら", "行", "行くたら"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "安いければ",
                "安かったら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                "",
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "春になるたら",
                "春になると",
                &[],
                "automatic seasonal result",
                "to-conditional",
                "",
                "",
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "行くたら",
                "行くと",
                &[],
                "automatic",
                "to-conditional",
                "",
                "",
            ),
            GradeOutcome::Incorrect
        );

        // P1-C: 帰りたら is structural Incorrect (not typo AlmostRight).
        assert_eq!(
            grade_answer(
                "帰りたら",
                "帰ったら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                "",
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_noun_nara_no_register() {
        // P1-B: noun/na-adj hosts reject のなら / んなら register (bare + full-form).
        assert_eq!(
            grade_seed_card_matching("nara-conditional", "なら", "寿司", "のなら"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_seed_card_matching("nara-conditional", "なら", "寿司", "んなら"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "寿司のなら",
                "寿司なら",
                &[],
                "casual noun topic",
                "nara-conditional",
                "",
                "寿司",
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "学生のなら",
                "学生なら",
                &[],
                "noun",
                "nara-conditional",
                "",
                "学生",
            ),
            GradeOutcome::Incorrect
        );
        // Full-form ×んなら must be Incorrect (not typo).
        for (input, target) in [
            ("学生んなら", "学生なら"),
            ("寿司んなら", "寿司なら"),
            ("静かんなら", "静かなら"),
            ("😀学生んなら", "学生なら"),
        ] {
            assert_eq!(
                grade_answer(input, target, &[], "noun", "nara-conditional", "", ""),
                GradeOutcome::Incorrect,
                "{input} vs {target}"
            );
        }
        // Verb host still AlmostRight register.
        match grade_seed_card_matching("nara-conditional", "なら", "日本", "んなら") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("verb んなら must stay register: {other:?}"),
        }
    }

    #[test]
    fn test_unit14_past_host_nara_register() {
        // P1-F: 行ったのなら / 行ったんなら / 食べたのなら / 安かったのなら → register.
        for (input, target) in [
            ("行ったのなら", "行ったなら"),
            ("行ったんなら", "行ったなら"),
            ("食べたのなら", "食べたなら"),
            ("安かったのなら", "安かったなら"),
            ("😀行ったんなら", "行ったなら"),
        ] {
            match grade_answer(input, target, &[], "nara", "nara-conditional", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("{input} on {target} must be register, got {other:?}"),
            }
        }
    }

    #[test]
    fn test_unit14_noun_nano_nara_register() {
        // P2-1: 〜なのなら is grammatical register; ×〜のなら stays Incorrect.
        for (input, target) in [
            ("寿司なのなら", "寿司なら"),
            ("学生なのなら", "学生なら"),
            ("静かなのなら", "静かなら"),
            ("😀寿司なのなら", "寿司なら"),
        ] {
            match grade_answer(input, target, &[], "noun", "nara-conditional", "", "") {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("{input} must be register, got {other:?}"),
            }
        }
        assert_eq!(
            grade_answer(
                "寿司のなら",
                "寿司なら",
                &[],
                "noun",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_kureba_kana_and_kireba() {
        // P2-2: くれば Correct on 来れば; P2-3: ×きれば Incorrect.
        assert!(matches!(
            grade_answer("くれば", "来れば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer("来れば", "くれば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Correct { .. }
        ));
        assert_eq!(
            grade_answer("きれば", "来れば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("きれば", "くれば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "😀きれば",
                "来れば",
                &[],
                "ba-form",
                "ba-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_kitara_correct_and_masuto_register() {
        // P2-2: kana きたら ↔ 来たら.
        assert!(matches!(
            grade_answer(
                "きたら",
                "来たら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "来たら",
                "きたら",
                &[],
                "たら-form",
                "tara-conditional",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));

        // P2-3: full …ますと on と cards → register; bare ますと Incorrect.
        match grade_answer(
            "行きますと",
            "と",
            &[],
            "automatic result",
            "to-conditional",
            "",
            "行く",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("ますと") || hint.contains("polite") || hint.contains("register")
                );
            }
            other => panic!("行きますと must be register AlmostRight: {other:?}"),
        }
        match grade_answer(
            "なりますと",
            "なると",
            &[],
            "automatic",
            "to-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("なりますと must be register: {other:?}"),
        }
        assert_eq!(
            grade_seed_card("to-conditional", "と", "ますと"),
            GradeOutcome::Incorrect,
            "bare ますと stays Incorrect"
        );
    }

    // -----------------------------------------------------------------------
    // Unit 14 part 2: ばいい / たらどう / ばよかった / といい / ても / 場合は
    // -----------------------------------------------------------------------

    #[test]
    fn test_unit14_part2_formation_hard_incorrect() {
        assert_direct_incorrect_ctx(
            "行けばいい",
            "advice",
            "ba-ii",
            "",
            &["行くばいい", "行きばいい", "😀行くばいい"],
        );
        assert_direct_incorrect_ctx(
            "行ったらどうですか",
            "suggestion",
            "tara-dou",
            "",
            &["行くたらどうですか", "😀行くたらどうですか"],
        );
        assert_direct_incorrect_ctx(
            "行けばよかった",
            "regret",
            "ba-yokatta",
            "",
            &["行けばいいかった", "行くばよかった", "行きばよかった"],
        );
        assert_direct_incorrect_ctx(
            "行くといいですね",
            "hope",
            "to-ii",
            "",
            &[
                "行きますといいですね",
                "行ったといいですね",
                "😀行きますといいですね",
            ],
        );
        assert_direct_incorrect_ctx("行っても", "even if", "te-mo-even-if", "", &["行くても"]);
        assert_direct_incorrect_ctx("高くても", "even if", "te-mo-even-if", "", &["高いでも"]);
        assert_direct_incorrect_ctx("静かでも", "even if", "te-mo-even-if", "", &["静かても"]);
        assert_direct_incorrect_ctx(
            "雨の場合は",
            "in the case that",
            "baai-wa",
            "",
            &["雨場合は", "😀雨場合は"],
        );
        assert_direct_incorrect_ctx(
            "遅れる場合は",
            "in the case that",
            "baai-wa",
            "",
            &["遅れるの場合は"],
        );
        assert_eq!(
            grade_answer("これば", "来れば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Incorrect,
            "×これば must be Incorrect"
        );
        assert_eq!(
            grade_answer("きれば", "来れば", &[], "ba-form", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_part2_contrasts_almost_right() {
        // ばいい ≠ ばよかった
        match grade_answer(
            "ばよかった",
            "ばいいです",
            &[],
            "advice",
            "ba-ii",
            "",
            "聞け",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(
                    hint.contains("ばよかった")
                        || hint.contains("regret")
                        || hint.contains("ばいい")
                );
            }
            other => panic!("ばよかった on ba-ii must be synonym AlmostRight: {other:?}"),
        }
        match grade_answer(
            "ばいい",
            "ばよかった",
            &[],
            "regret",
            "ba-yokatta",
            "",
            "行け",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("ばいい on ba-yokatta must be synonym: {other:?}"),
        }
        // たらいい AlmostRight on ばいい (ta-form host 聞い, not e-row 聞け)
        match grade_answer(
            "たらいいですか",
            "ばいいです",
            &[],
            "advice",
            "ba-ii",
            "",
            "聞い",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(
                    hint.contains("たらいい") || hint.contains("ばいい") || hint.contains("advice")
                );
            }
            other => panic!("たらいい on ba-ii must be synonym: {other:?}"),
        }
        // たらどう ≠ どうしたらいい
        match grade_answer(
            "どうしたらいいですか",
            "たらどうですか",
            &[],
            "suggestion",
            "tara-dou",
            "",
            "行っ",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(
                    hint.contains("どうしたら")
                        || hint.contains("たらどう")
                        || hint.contains("suggestion")
                );
            }
            other => panic!("どうしたらいい on tara-dou must be synonym: {other:?}"),
        }
        // たらよかった AlmostRight on ばよかった (ta-form host 行っ)
        match grade_answer(
            "たらよかった",
            "ばよかった",
            &[],
            "regret",
            "ba-yokatta",
            "",
            "行っ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("たらよかった on ba-yokatta must be synonym: {other:?}"),
        }
        // てもいい ≠ even-if (permission nuance — not synonym)
        match grade_answer(
            "てもいいです",
            "ても",
            &[],
            "even if",
            "te-mo-even-if",
            "",
            "降っ",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_ne!(category, "synonym", "permission must not be synonym");
                assert!(hint.contains("permission") || hint.contains("てもいい"));
            }
            other => panic!("てもいい on even-if must be AlmostRight nuance: {other:?}"),
        }
        match grade_answer(
            "でもいい",
            "でも",
            &[],
            "even if",
            "te-mo-even-if",
            "",
            "読ん",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_ne!(category, "synonym", "permission must not be synonym");
                assert!(hint.contains("permission") || hint.contains("てもいい"));
            }
            other => panic!("でもいい on even-if must be AlmostRight nuance: {other:?}"),
        }
        // core と ≠ といい
        match grade_answer("と", "といいですね", &[], "hope", "to-ii", "", "晴れる") {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(hint.contains('と') || hint.contains("といい") || hint.contains("hope"));
            }
            other => panic!("core と on to-ii must be synonym: {other:?}"),
        }
        // Bare たら on 場合は is Incorrect; full-form 遅れたら is AlmostRight.
        assert_eq!(
            grade_answer(
                "たら",
                "場合は",
                &[],
                "in the case that",
                "baai-wa",
                "",
                "遅れた"
            ),
            GradeOutcome::Incorrect,
            "bare たら on baai-wa must be Incorrect"
        );
        match grade_answer(
            "遅れたら",
            "遅れる場合は",
            &[],
            "in the case that",
            "baai-wa",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym");
                assert!(hint.contains("たら") || hint.contains("場合"));
            }
            other => panic!("遅れたら on baai-wa must be synonym: {other:?}"),
        }
    }

    #[test]
    fn test_unit14_p2_nara_na_adj_lookalike_and_datta() {
        // P2-a: きれい/嫌い/有名 are な-adj — ×のなら/んなら Incorrect; なのなら register; bare Correct.
        assert_eq!(
            grade_answer(
                "きれいのなら",
                "きれいなら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "きれいんなら",
                "きれいなら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "😀きれいのなら",
                "きれいなら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        match grade_answer(
            "きれいなのなら",
            "きれいなら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("きれいなのなら must be register: {other:?}"),
        }
        assert!(matches!(
            grade_answer(
                "きれいなら",
                "きれいなら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Correct { .. }
        ));
        assert_eq!(
            grade_answer(
                "有名のなら",
                "有名なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "嫌いんなら",
                "嫌いなら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        match grade_answer(
            "有名なのなら",
            "有名なら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("有名なのなら must be register: {other:?}"),
        }

        // P2-b: ×これば on 来れば → Incorrect (like きれば).
        assert_eq!(
            grade_answer("これば", "来れば", &[], "ba", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("😀これば", "来れば", &[], "ba", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );

        // P2-c: present 学生なら rejects だったのなら; past 学生だったなら registers it.
        assert_eq!(
            grade_answer(
                "学生だったのなら",
                "学生なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                "",
            ),
            GradeOutcome::Incorrect,
            "だったのなら on present noun なら must be Incorrect"
        );
        match grade_answer(
            "学生だったのなら",
            "学生だったなら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("学生だったのなら on past target must be register: {other:?}"),
        }
        match grade_answer(
            "学生だったんなら",
            "学生だったなら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("学生だったんなら on past target must be register: {other:?}"),
        }
        match grade_answer(
            "😀学生だったのなら",
            "学生だったなら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("emoji 学生だったのなら on past target must be register: {other:?}"),
        }
        assert_eq!(
            grade_answer(
                "学生のなら",
                "学生なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "学生んなら",
                "学生なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "だったのなら",
                "なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                "寿司",
            ),
            GradeOutcome::Incorrect,
            "だったのなら on present 寿司なら blank must be Incorrect"
        );
    }

    #[test]
    fn test_unit14_part2_emoji_prefixed_grading_safe() {
        for input in [
            "😀行けばいい",
            "😀行くばいい",
            "😀たらどうですか",
            "😀ばよかった",
            "😀といいですね",
            "😀ても",
            "😀場合は",
            "😀これば",
            "😀きれいなのなら",
        ] {
            let _ = grade_answer(input, "行けばいい", &[], "advice", "ba-ii", "", "");
            let _ = grade_answer(
                input,
                "行ったらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "",
            );
            let _ = grade_answer(input, "行けばよかった", &[], "regret", "ba-yokatta", "", "");
            let _ = grade_answer(input, "行くといいですね", &[], "hope", "to-ii", "", "");
            let _ = grade_answer(input, "行っても", &[], "even if", "te-mo-even-if", "", "");
            let _ = grade_answer(input, "雨の場合は", &[], "case", "baai-wa", "", "");
            let _ = grade_answer(input, "来れば", &[], "ba", "ba-conditional", "", "");
            let _ = grade_answer(input, "きれいなら", &[], "nara", "nara-conditional", "", "");
        }
        assert_eq!(
            grade_answer("😀行くばいい", "行けばいい", &[], "advice", "ba-ii", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("😀これば", "来れば", &[], "ba", "ba-conditional", "", ""),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn test_unit14_part2_grading_findings_round() {
        assert_eq!(
            grade_answer("たら", "場合は", &[], "case", "baai-wa", "", "雨の"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("😀たら", "場合は", &[], "case", "baai-wa", "", "雨の"),
            GradeOutcome::Incorrect
        );
        match grade_answer("遅れたら", "遅れる場合は", &[], "case", "baai-wa", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("遅れたら must be synonym: {other:?}"),
        }
        match grade_answer("雨だったら", "雨の場合は", &[], "case", "baai-wa", "", "") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("雨だったら must be synonym: {other:?}"),
        }
        assert_eq!(
            grade_answer(
                "たらいい",
                "ばいいです",
                &[],
                "advice",
                "ba-ii",
                "",
                "練習す"
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "たらよかった",
                "ばよかった",
                &[],
                "regret",
                "ba-yokatta",
                "",
                "く"
            ),
            GradeOutcome::Incorrect
        );
        // Stem-incompatible contrast (く is not an e-row ば host) must not be AlmostRight.
        assert_eq!(
            grade_answer("ばよかった", "ばいいです", &[], "advice", "ba-ii", "", "く"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("くばいい", "行けばいい", &[], "advice", "ba-ii", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "てもいい",
                "ても",
                &[],
                "even if",
                "te-mo-even-if",
                "",
                "読ん"
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "でもいい",
                "ても",
                &[],
                "even if",
                "te-mo-even-if",
                "",
                "降っ"
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("行くたらいい", "行けばいい", &[], "advice", "ba-ii", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "😀行くたらいい",
                "行けばいい",
                &[],
                "advice",
                "ba-ii",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("たらいい", "ばいいです", &[], "advice", "ba-ii", "", "行け"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "😀たらいい",
                "ばいいです",
                &[],
                "advice",
                "ba-ii",
                "",
                "行け"
            ),
            GradeOutcome::Incorrect
        );
        match grade_answer(
            "たらどう",
            "たらどうですか",
            &[],
            "suggestion",
            "tara-dou",
            "",
            "行っ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("たらどう must be register: {other:?}"),
        }
        assert!(matches!(
            grade_answer(
                "たらいかがですか",
                "たらどうですか",
                &["たらいかがですか".into()],
                "suggestion",
                "tara-dou",
                "",
                "行っ",
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "たらいかがですか",
                "たらどうですか",
                &["たらいかがですか".into()],
                "suggestion",
                "tara-dou",
                "",
                "行っ",
            ),
            GradeOutcome::Correct { .. }
        ));
        // Emoji-prefixed いかが must not be Correct (multibyte junk contract) and must not
        // fall through to register once seed alts are excluded from the tara-dou register path.
        match grade_answer(
            "😀たらいかがですか",
            "たらどうですか",
            &["たらいかがですか".into()],
            "suggestion",
            "tara-dou",
            "",
            "行っ",
        ) {
            GradeOutcome::Correct { .. } => panic!("emoji+いかが must not be Correct"),
            GradeOutcome::AlmostRight { category, .. } => {
                assert_ne!(category, "register", "emoji+いかが must not be register");
            }
            GradeOutcome::Incorrect => {}
        }
        match grade_answer(
            "行ったらどう",
            "行ったらどうですか",
            &[],
            "suggestion",
            "tara-dou",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("行ったらどう must be register: {other:?}"),
        }
        match grade_answer(
            "といいね",
            "といいですね",
            &[],
            "hope",
            "to-ii",
            "",
            "晴れる",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("といいね must be register/Correct: {other:?}"),
        }
        match grade_answer(
            "とよいですね",
            "といいですね",
            &[],
            "hope",
            "to-ii",
            "",
            "晴れる",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("とよいですね must not be Incorrect: {other:?}"),
        }
        assert_eq!(
            grade_answer(
                "だったのなら",
                "なら",
                &[],
                "nara",
                "nara-conditional",
                "",
                "寿司",
            ),
            GradeOutcome::Incorrect
        );
        match grade_answer(
            "学生だったのなら",
            "学生だったなら",
            &[],
            "nara",
            "nara-conditional",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("学生だったのなら on past target: {other:?}"),
        }
        match grade_answer("場合に", "場合は", &[], "case", "baai-wa", "", "雨の") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("場合に on 場合は: {other:?}"),
        }
        match grade_answer("雨の場合には", "雨の場合は", &[], "case", "baai-wa", "", "")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("場合には: {other:?}"),
        }
        match grade_answer("😀場合に", "場合は", &[], "case", "baai-wa", "", "雨の") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("emoji 場合に: {other:?}"),
        }

        // Teacher addenda: hard Incorrect formation pairs.
        assert_eq!(
            grade_answer(
                "行きっても",
                "行っても",
                &[],
                "even if",
                "te-mo-even-if",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "高いても",
                "高くても",
                &[],
                "even if",
                "te-mo-even-if",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "しっても",
                "しても",
                &[],
                "even if",
                "te-mo-even-if",
                "",
                ""
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer("こても", "来ても", &[], "even if", "te-mo-even-if", "", ""),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "行きったらどうですか",
                "行ったらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "",
            ),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "ったら",
                "たら",
                &[],
                "たら",
                "tara-conditional",
                "",
                "行っ"
            ),
            GradeOutcome::Incorrect,
            "行っ+ったら doubled must be Incorrect"
        );
        assert_eq!(
            grade_answer(
                "んだら",
                "だら",
                &[],
                "だら",
                "tara-conditional",
                "",
                "飲ん"
            ),
            GradeOutcome::Incorrect,
            "飲ん+んだら doubled must be Incorrect"
        );

        // きても on 来ても → Correct
        assert!(matches!(
            grade_answer("きても", "来ても", &[], "even if", "te-mo-even-if", "", ""),
            GradeOutcome::Correct { .. }
        ));

        // どうすればいい ↔ どうしたらいい synonym both ways
        match grade_answer(
            "どうすればいいですか",
            "どうしたらいいですか",
            &[],
            "advice",
            "ba-ii",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("どうすれば on どうしたら: {other:?}"),
        }
        match grade_answer(
            "どうしたらいいですか",
            "どうすればいいですか",
            &[],
            "advice",
            "ba-ii",
            "",
            "",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("どうしたら on どうすれば: {other:?}"),
        }

        // 疲れていても on ても → synonym
        match grade_answer(
            "疲れていても",
            "ても",
            &[],
            "even if",
            "te-mo-even-if",
            "",
            "疲れ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            GradeOutcome::Correct { .. } => {}
            other => panic!("疲れていても: {other:?}"),
        }
        match grade_answer(
            "ていても",
            "ても",
            &[],
            "even if",
            "te-mo-even-if",
            "",
            "疲れ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
            other => panic!("ていても fill: {other:?}"),
        }

        // Register: ばいいですよ / たらどうかな
        match grade_answer(
            "ばいいですよ",
            "ばいいです",
            &[],
            "advice",
            "ba-ii",
            "",
            "聞け",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("ばいいですよ: {other:?}"),
        }
        match grade_answer(
            "たらどうかな",
            "たらどうですか",
            &[],
            "suggestion",
            "tara-dou",
            "",
            "行っ",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("たらどうかな: {other:?}"),
        }

        // ---- Round 3 teacher P1 probes ----
        // P1-A: register / tail normalize
        for (input, primary, before) in [
            ("といいです", "といいですね", "晴れる"),
            ("といい", "といいですね", "晴れる"),
            ("といいな", "といいね", "合格する"),
            ("といいね", "といい", "間に合う"),
            ("といいな", "といい", "間に合う"),
            ("といいですね", "といい", "間に合う"),
            ("ればよいです", "ればいい", "練習す"),
            ("ればいいね", "ればいい", "練習す"),
            ("ばいいですね", "ばいいです", "聞け"),
            ("たらいいの", "たらいいですか", "どうし"),
        ] {
            match grade_answer(
                input,
                primary,
                &[],
                "advice",
                if primary.contains("といい") {
                    "to-ii"
                } else {
                    "ba-ii"
                },
                "",
                before,
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "register",
                    "P1-A {input} on {primary}: expected register"
                ),
                GradeOutcome::Correct { .. }
                    if matches!(input, "といいね" | "といいな" | "といいですね")
                        && primary == "といい" => {}
                other => panic!("P1-A {input} on {primary}: {other:?}"),
            }
        }

        // P1-B: っ-prefixed swap on ば stems → Incorrect
        for (input, primary, slug, before) in [
            ("ったらいい", "ればいい", "ba-ii", "練習す"),
            ("ったらいい", "ばいいです", "ba-ii", "聞け"),
            ("ったらよかった", "ばよかった", "ba-yokatta", "撮れ"),
            ("ったらよかったです", "ばよかったです", "ba-yokatta", "行け"),
        ] {
            assert_eq!(
                grade_answer(input, primary, &[], "advice", slug, "", before),
                GradeOutcome::Incorrect,
                "P1-B {before}+{input} must be Incorrect"
            );
        }
        // Bare たらいい / たらよかった on these cards stay Incorrect
        assert_eq!(
            grade_answer("たらいい", "ばいいです", &[], "advice", "ba-ii", "", "聞け"),
            GradeOutcome::Incorrect
        );
        assert_eq!(
            grade_answer(
                "たらよかった",
                "ばよかった",
                &[],
                "regret",
                "ba-yokatta",
                "",
                "撮れ"
            ),
            GradeOutcome::Incorrect
        );

        // P1-C: full-form いかが / どうでしょうか → Correct like short blank
        assert!(matches!(
            grade_answer(
                "行ったらいかがですか",
                "行ったらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "医者に",
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "行ったらどうでしょうか",
                "行ったらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "医者に",
            ),
            GradeOutcome::Correct { .. }
        ));
        // Short blank still Correct via alts
        assert!(matches!(
            grade_answer(
                "たらいかがですか",
                "たらどうですか",
                &["たらいかがですか".into()],
                "suggestion",
                "tara-dou",
                "",
                "行っ",
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "行ったらどうでしょう",
                "行ったらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "医者に",
            ),
            GradeOutcome::Correct { .. }
        ));

        // ---- Round 4 teacher P1 probes ----
        // P1-F: keep た vs だ when accepting ending variants
        for (input, primary, before) in [
            ("たらどうですか", "だらどうですか", "休ん"),
            ("たらいかがですか", "だらどうですか", "休ん"),
            ("たらどうでしょうか", "だらどうですか", "休ん"),
            ("たらどうですか", "だらどうですか", "飲ん"),
            ("たらいかがですか", "だらどうですか", "飲ん"),
            ("だらどうですか", "たらどうですか", "行っ"),
            ("だらいかがですか", "たらどうですか", "行っ"),
            ("だらどうですか", "たらどうですか", "相談し"),
            ("だらいかがですか", "たらどうですか", "相談し"),
            ("行っだらどうですか", "行ったらどうですか", "医者に"),
            ("休んたらどうですか", "休んだらどうですか", ""),
            ("休んたらいかがですか", "休んだらどうですか", ""),
            ("休んたらどう", "だらどうですか", "休ん"),
            ("行っだらどう", "たらどうですか", "行っ"),
        ] {
            assert_eq!(
                grade_answer(input, primary, &[], "suggestion", "tara-dou", "", before),
                GradeOutcome::Incorrect,
                "P1-F {before}+{input} vs {primary} must be Incorrect"
            );
        }
        // Voicing-correct endings still Correct
        assert!(matches!(
            grade_answer(
                "だらどうですか",
                "だらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "休ん",
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "たらどうですか",
                "たらどうですか",
                &[],
                "suggestion",
                "tara-dou",
                "",
                "行っ",
            ),
            GradeOutcome::Correct { .. }
        ));

        // P1-G: ×たらどうです (no か) Incorrect again
        for (input, primary, before) in [
            ("たらどうです", "たらどうですか", "行っ"),
            ("たらいかがです", "たらどうですか", "行っ"),
            ("だらどうです", "だらどうですか", "休ん"),
            ("だらいかがです", "だらどうですか", "休ん"),
            ("行ったらどうです", "行ったらどうですか", "医者に"),
            ("休んだらどうです", "休んだらどうですか", ""),
        ] {
            assert_eq!(
                grade_answer(input, primary, &[], "suggestion", "tara-dou", "", before),
                GradeOutcome::Incorrect,
                "P1-G {input} must be Incorrect"
            );
        }

        // P2: といいなあ / たらいいでしょう → register
        match grade_answer(
            "といいなあ",
            "といいですね",
            &[],
            "hope",
            "to-ii",
            "",
            "晴れる",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("といいなあ: {other:?}"),
        }
        match grade_answer(
            "たらいいでしょう",
            "たらいいですか",
            &[],
            "advice",
            "ba-ii",
            "",
            "どうし",
        ) {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("たらいいでしょう: {other:?}"),
        }
    }

    #[test]
    fn unit16_part1_end_to_end_grading() {
        // 1. te-shimau: all seed cards accept primary/alt answers and reject voice/doubled errors
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for slug in [
            "te-shimau",
            "jidoushi-tadoushi",
            "te-aru",
            "contrast-te-iru-te-aru",
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                assert!(matches!(
                    grade_answer(
                        s.answer,
                        s.answer,
                        &alts,
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    GradeOutcome::Correct { .. }
                ));
                for alt in &alts {
                    assert!(matches!(
                        grade_answer(alt, s.answer, &alts, s.hint, slug, s.jp_after, s.jp_before),
                        GradeOutcome::Correct { .. }
                    ));
                }
                let emoji = format!("🌸{}", s.answer);
                assert!(matches!(
                    grade_answer(
                        &emoji,
                        s.answer,
                        &alts,
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    GradeOutcome::Correct { .. }
                ));
            }
        }

        // te-shimau structural Incorrect (host mismatch + doubled て/で)
        for (ans, needle, bad) in [
            ("てしまいました", "忘", "でしまった"),
            ("てしまいました", "忘", "じゃった"),
            ("てしまいました", "忘", "てちゃう"),
            ("てしまいました", "忘", "ってちゃう"),
            ("てしまいました", "忘", "🌸てちゃう"),
            ("てしまいます", "わらせ", "でしまった"),
            ("てしまいます", "わらせ", "じゃった"),
            ("ちゃう", "ケーキ", "じゃう"),
            ("てしまいました", "割", "じゃった"),
            ("でしまった", "読", "てしまった"),
            ("でしまった", "読", "ちゃう"),
            ("でしまった", "読", "ちゃった"),
            ("でしまった", "読", "てちゃう"),
            ("でしまった", "読", "んでじゃう"),
            ("でしまった", "読", "🌸ちゃった"),
        ] {
            assert_eq!(
                grade_seed_card_matching("te-shimau", ans, needle, bad),
                GradeOutcome::Incorrect,
                "te-shimau ({needle}) + {bad} must be Incorrect"
            );
        }
        for bad in [
            "忘れってちゃう",
            "忘れてちゃう",
            "読んでじゃう",
            "飲んちゃった",
        ] {
            assert_eq!(
                grade_answer(
                    bad,
                    "忘れてしまった",
                    &["忘れちゃった".into()],
                    "past",
                    "te-shimau",
                    "。",
                    "",
                ),
                GradeOutcome::Incorrect,
                "full-form {bad} must be Incorrect"
            );
        }
        assert_eq!(
            grade_answer("てしまう", "でしまった", &[], "", "te-shimau", "。", "飲ん",),
            GradeOutcome::Incorrect
        );

        // te-shimau near-misses on 食べ【ちゃう】 (alt てしまう)
        for (input, cat) in [
            ("てしまいます", "register"),
            ("ちゃいます", "register"),
            ("🌸てしまいます", "register"),
            ("ちゃった", "tense"),
            ("てしまった", "tense"),
            ("🌸ちゃった", "tense"),
        ] {
            match grade_seed_card_matching("te-shimau", "ちゃう", "ケーキ", input) {
                GradeOutcome::AlmostRight { category, .. } => {
                    assert_eq!(category, cat, "te-shimau 食べ + {input}")
                }
                other => panic!("te-shimau 食べ + {input} expected AlmostRight, got {other:?}"),
            }
        }

        // 2. jidoushi-tadoushi: 9 core pairs both directions (が vs を) -> hard Incorrect, NEVER typo!
        let pairs: &[(&[&str], &[&str])] = &[
            (
                &["開く", "開いた", "開きます", "あく", "あいた"],
                &["開ける", "開けた", "開けます", "あける", "あけた"],
            ),
            (
                &["閉まる", "閉まった", "閉まります", "しまる", "しまった"],
                &["閉める", "閉めた", "閉めます", "しめる", "しめた"],
            ),
            (
                &["付く", "付いた", "付きます", "つく", "ついた"],
                &["付ける", "付けた", "付けます", "つける", "つけた"],
            ),
            (
                &["消える", "消えた", "消えます", "きえる", "きえた"],
                &["消す", "消した", "消します", "けす", "けした"],
            ),
            (
                &["始まる", "始まった", "始まります", "はじまる", "はじまった"],
                &["始める", "始めた", "始めます", "はじめる", "はじめた"],
            ),
            (
                &["壊れる", "壊れた", "壊れます", "こわれる", "こわれた"],
                &["壊す", "壊した", "壊します", "こわす", "こわした"],
            ),
            (
                &["落ちる", "落ちた", "落ちます", "おちる", "おちた"],
                &["落とす", "落とした", "落とします", "おとす", "おとした"],
            ),
            (
                &["入る", "入った", "入ります", "はいる", "はいった"],
                &["入れる", "入れた", "入れます", "いれる", "いれた"],
            ),
            (
                &["出る", "出た", "出ます", "でる", "でた"],
                &["出す", "出した", "出します", "だす", "だした"],
            ),
        ];
        for (intrans_list, trans_list) in pairs {
            let intrans_target = intrans_list[1];
            let trans_target = trans_list[1];
            for &bad_trans in *trans_list {
                assert_eq!(
                    grade_answer(
                        bad_trans,
                        intrans_target,
                        &[],
                        "intransitive",
                        "jidoushi-tadoushi",
                        "。",
                        "ドアが",
                    ),
                    GradeOutcome::Incorrect,
                    "が + {bad_trans} must be Incorrect"
                );
                let emoji_bad = format!("🌸{bad_trans}");
                assert_eq!(
                    grade_answer(
                        &emoji_bad,
                        intrans_target,
                        &[],
                        "intransitive",
                        "jidoushi-tadoushi",
                        "。",
                        "ドアが",
                    ),
                    GradeOutcome::Incorrect,
                    "が + {emoji_bad} must be Incorrect"
                );
            }
            for &bad_intrans in *intrans_list {
                assert_eq!(
                    grade_answer(
                        bad_intrans,
                        trans_target,
                        &[],
                        "transitive",
                        "jidoushi-tadoushi",
                        "。",
                        "ドアを",
                    ),
                    GradeOutcome::Incorrect,
                    "を + {bad_intrans} must be Incorrect"
                );
            }
        }
        // jidoushi-tadoushi register / tense preservation
        match grade_seed_card_matching("jidoushi-tadoushi", "始まります", "授業", "始まる")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
            other => panic!("始まります vs 始まる expected register, got {other:?}"),
        }
        match grade_seed_card_matching("jidoushi-tadoushi", "閉めました", "窓", "閉める") {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("閉めました vs 閉める expected tense, got {other:?}"),
        }

        // 3. te-aru: intransitive + てある & wrong-stem -> Incorrect; ておく & ている -> AlmostRight
        for bad in [
            "開いてある",
            "開いてあります",
            "あいてある",
            "閉まってある",
            "ついてある",
            "付いてある",
            "消えてある",
            "始まってある",
            "壊れてある",
            "落ちてある",
            "入ってある",
            "出てある",
            "冷えてある",
            "並んである",
            "🌸開いてある",
        ] {
            assert_eq!(
                grade_seed_card_matching("te-aru", "開けてあります", "窓", bad),
                GradeOutcome::Incorrect,
                "te-aru + {bad} must be Incorrect"
            );
        }
        for (ans, needle, bad) in [
            ("書いてあります", "名前", "書ってある"),
            ("貼ってある", "地図", "貼いてある"),
            ("冷やしてある", "ジュース", "冷やてある"),
            ("並べてあります", "皿", "並てある"),
            ("開けてあります", "窓", "しある"),
            ("開けてあります", "窓", "いある"),
        ] {
            assert_eq!(
                grade_seed_card_matching("te-aru", ans, needle, bad),
                GradeOutcome::Incorrect,
                "te-aru {needle} + {bad} must be Incorrect"
            );
        }
        for (ans, needle, input, expected_substr) in [
            ("開けてあります", "窓", "開けておきます", "in advance"),
            ("開けてあります", "窓", "開けておく", "in advance"),
            ("貼ってある", "地図", "貼っておく", "in advance"),
            ("書いてあります", "名前", "書いておきます", "in advance"),
            ("つけてある", "電気", "つけておく", "in advance"),
            ("並べてあります", "皿", "並べておきます", "in advance"),
            ("冷やしてある", "ジュース", "冷やしておく", "in advance"),
            ("開けてあります", "窓", "開いている", "plain state"),
            ("開けてあります", "窓", "開いています", "plain state"),
            ("つけてある", "電気", "ついている", "plain state"),
            ("並べてあります", "皿", "並んでいる", "plain state"),
            ("冷やしてある", "ジュース", "冷えている", "plain state"),
            ("書いてあります", "名前", "書いています", "ongoing action"),
            ("貼ってある", "地図", "貼っています", "ongoing action"),
            ("開けてあります", "窓", "🌸開けておきます", "in advance"),
        ] {
            match grade_seed_card_matching("te-aru", ans, needle, input) {
                GradeOutcome::AlmostRight { hint, category } => {
                    assert_eq!(category, "synonym", "te-aru {needle} + {input}");
                    assert!(
                        hint.contains(expected_substr),
                        "te-aru {needle} + {input}: {hint}"
                    );
                }
                other => panic!("te-aru {needle} + {input} expected AlmostRight, got {other:?}"),
            }
        }
        // te-aru tense
        match grade_seed_card_matching("te-aru", "開けてあります", "窓", "開けてありました")
        {
            GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
            other => panic!("te-aru tense expected AlmostRight, got {other:?}"),
        }

        // 4. contrast-te-iru-te-aru
        for (ans, needle, bad) in [
            ("開いています", "窓", "開いてある"),
            ("開けてあります", "窓", "開いてあります"),
            ("閉まっています", "ドア", "閉まってある"),
            ("閉めてあります", "ドア", "閉まってあります"),
            ("ついています", "電気", "ついてある"),
            ("つけてあります", "電気", "付いてあります"),
        ] {
            assert_eq!(
                grade_seed_card_matching("contrast-te-iru-te-aru", ans, needle, bad),
                GradeOutcome::Incorrect,
                "contrast {needle} + {bad} must be Incorrect"
            );
        }
        for (ans, needle, input, expected_substr) in [
            (
                "開いています",
                "窓",
                "開けている",
                "currently in the middle",
            ),
            (
                "閉まっています",
                "ドア",
                "閉めている",
                "currently in the middle",
            ),
            (
                "ついています",
                "電気",
                "つけている",
                "currently in the middle",
            ),
            ("開いています", "窓", "開けてあります", "deliberate state"),
            ("開けてあります", "窓", "開いています", "plain state"),
            (
                "閉まっています",
                "ドア",
                "閉めてあります",
                "deliberate state",
            ),
            ("閉めてあります", "ドア", "閉まっています", "plain state"),
            ("ついています", "電気", "つけてあります", "deliberate state"),
            ("つけてあります", "電気", "ついています", "plain state"),
            ("開けてあります", "窓", "🌸開いています", "plain state"),
        ] {
            match grade_seed_card_matching("contrast-te-iru-te-aru", ans, needle, input) {
                GradeOutcome::AlmostRight { hint, category } => {
                    assert_eq!(category, "synonym", "contrast {ans} + {input}");
                    assert!(hint.contains(expected_substr), "{hint}");
                }
                other => panic!("contrast {ans} + {input} expected AlmostRight, got {other:?}"),
            }
        }
    }

    #[test]
    fn test_unit16_part1_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for (slug, answer, wrong) in [
            ("te-shimau", "ちゃう", "てちゃう"),
            ("te-shimau", "ちゃった", "てちゃった"),
            ("te-shimau", "ちゃいました", "てちゃいました"),
            ("te-shimau", "じゃった", "でじゃった"),
            ("te-shimau", "じゃった", "てじゃった"),
            ("te-shimau", "てしまった", "てしまいた"),
            ("te-aru", "開けてある", "開いてある"),
            ("te-aru", "開けてあります", "開いてあります"),
            ("te-aru", "あけてある", "あいてある"),
            ("te-aru", "あけてあります", "あいてあります"),
            ("contrast-te-iru-te-aru", "閉めてある", "閉まってある"),
            (
                "contrast-te-iru-te-aru",
                "閉めてあります",
                "閉まってあります",
            ),
            ("te-aru", "つけてある", "ついてある"),
            ("te-aru", "つけてあります", "ついてあります"),
            ("te-aru", "付けてある", "付いてある"),
            ("te-aru", "付けてあります", "付いてあります"),
            ("te-aru", "冷やしてある", "冷えてある"),
            ("te-aru", "冷やしてあります", "冷えてあります"),
            ("te-aru", "ひやしてある", "ひえてある"),
            ("te-aru", "ひやしてあります", "ひえてあります"),
            ("te-aru", "並べてある", "並んである"),
            ("te-aru", "並べてあります", "並んであります"),
            ("te-aru", "ならべてある", "ならんである"),
            ("te-aru", "ならべてあります", "ならんであります"),
            ("te-aru", "貼ってある", "貼いてある"),
            ("te-aru", "貼ってあります", "貼いてあります"),
            ("te-aru", "書いてある", "書ってある"),
            ("te-aru", "書いてあります", "書ってあります"),
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            let s = crate::seed_data_extra::sentences_for_grammar(g)
                .into_iter()
                .find(|s| s.answer == answer || s.alt_answers.contains(&answer))
                .unwrap_or_else(|| panic!("missing {slug} card accepting {answer}"));
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            assert_eq!(
                grade_answer(
                    wrong,
                    s.answer,
                    &alts,
                    s.hint,
                    slug,
                    s.jp_after,
                    s.jp_before
                ),
                GradeOutcome::Incorrect,
                "{slug}/{answer}: {wrong}"
            );
            let targets = vec![normalize_jp(answer)];
            assert!(
                is_known_incorrect_form(&normalize_jp(wrong), &targets),
                "{wrong} on {answer} should be listed in known_incorrect.json"
            );
        }
    }

    #[test]
    fn unit16_part2_end_to_end_grading() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for slug in [
            "tokoro-da",
            "ta-bakari",
            "te-kuru-iku",
            "mama",
            "naide-without",
            "fukugou-doushi",
            "contrast-just-did",
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let ans_in = format!("{prefix}{}", s.answer);
                    assert!(matches!(
                        grade_answer(
                            &ans_in,
                            s.answer,
                            &alts,
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        GradeOutcome::Correct { .. }
                    ));
                    for alt in &alts {
                        let alt_in = format!("{prefix}{alt}");
                        assert!(matches!(
                            grade_answer(
                                &alt_in,
                                s.answer,
                                &alts,
                                s.hint,
                                slug,
                                s.jp_after,
                                s.jp_before
                            ),
                            GradeOutcome::Correct { .. }
                        ));
                    }
                }
            }
        }

        // 1. tokoro-da: 食べるところでした / ところでした / ところだった + structural errors & near-misses
        for prefix in ["", "😀", "🌸"] {
            assert!(matches!(
                grade_answer(
                    &format!("{prefix}食べるところでした"),
                    "食べるところでした",
                    &[],
                    "",
                    "tokoro-da",
                    "。",
                    "",
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_seed_card_matching(
                    "tokoro-da",
                    "ところでした",
                    "昼",
                    &format!("{prefix}ところでした")
                ),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_seed_card_matching(
                    "tokoro-da",
                    "ところでした",
                    "昼",
                    &format!("{prefix}ところだった")
                ),
                GradeOutcome::Correct { .. }
            ));
            match grade_seed_card_matching(
                "tokoro-da",
                "ところです",
                "これから",
                &format!("{prefix}ところでした"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
                other => panic!("expected AlmostRight[tense], got {other:?}"),
            }
            match grade_seed_card_matching(
                "tokoro-da",
                "ところです",
                "たった",
                &format!("{prefix}ばかりです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected AlmostRight[synonym], got {other:?}"),
            }
            // Dict verb before ばかり is ungrammatical -> hard Incorrect
            assert_eq!(
                grade_seed_card_matching(
                    "tokoro-da",
                    "ところです",
                    "これから",
                    &format!("{prefix}ばかりです")
                ),
                GradeOutcome::Incorrect
            );
            for bad in [
                "のところです",
                "ますところです",
                "食べますところ",
                "食べてところ",
                "書いてところです",
                "終わってところです",
                "書くのところです",
                "ところだです",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "tokoro-da",
                        "ところです",
                        "これから",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "tokoro-da + {prefix}{bad} must be Incorrect"
                );
            }
            // 書いてるところです (casual てる contraction) is grammatical -> AlmostRight[register]
            match grade_seed_card_matching(
                "tokoro-da",
                "書いているところです",
                "メール",
                &format!("{prefix}書いてるところです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => {
                    panic!("expected AlmostRight[register] for 書いてるところです, got {other:?}")
                }
            }
        }

        // 2. ta-bakari: structural Incorrect + near-misses (register / synonym)
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("始めたばかりです", "仕事", "始めるばかりです"),
                ("来たばかりです", "大阪", "来るばかりです"),
                ("来たばかりです", "大阪", "来ばかりです"),
                ("始めたばかりです", "仕事", "着きばかりです"),
                ("始めたばかりです", "仕事", "読んたばかりです"),
                ("ばかり", "買", "ばかりな"),
                ("ばかり", "買", "ばかりです"),
                ("ばかり", "三日前", "ばかりだ"),
                ("ばかり", "買", "ところです"),
            ] {
                assert_eq!(
                    grade_seed_card_matching("ta-bakari", ans, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "ta-bakari ({needle}) + {prefix}{bad} must be Incorrect"
                );
            }
            match grade_seed_card_matching(
                "ta-bakari",
                "ばかりです",
                "先月",
                &format!("{prefix}ばっかりです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected register for ばっかりです, got {other:?}"),
            }
            match grade_seed_card_matching(
                "ta-bakari",
                "ばかりです",
                "先月",
                &format!("{prefix}ところです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected synonym for ところです on ta-bakari, got {other:?}"),
            }
        }

        // 3. contrast-just-did
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("ところです", "掃除", "終わるばかりです"),
                ("ばかりです", "三日前", "来るばかりです"),
                ("ところです", "掃除", "終わってところです"),
                ("ばかりです", "三日前", "ばっかりな"),
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "contrast-just-did",
                        ans,
                        needle,
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            match grade_seed_card_matching(
                "contrast-just-did",
                "ところです",
                "掃除",
                &format!("{prefix}ばかりです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected synonym on contrast-just-did, got {other:?}"),
            }
            match grade_seed_card_matching(
                "contrast-just-did",
                "ばかりです",
                "三日前",
                &format!("{prefix}ところです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected synonym on contrast-just-did, got {other:?}"),
            }
        }

        // 4. te-kuru-iku: structural Incorrect + くる↔いく synonym + tense
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("持ってきます", "菓子", "持ちてきます"),
                ("持ってきます", "菓子", "持ちくる"),
                ("届けていきます", "途中", "届けいきます"),
                ("寒くなってきました", "最近", "寒くなりきた"),
                ("寒くなってきました", "最近", "寒くになってきました"),
                ("寒くなってきました", "最近", "寒くなてきました"),
                ("混んできました", "電車", "混んてきた"),
                ("混んできました", "電車", "混みきました"),
                ("てきます", "牛乳", "きます"),
                ("てきます", "牛乳", "ってきます"),
                ("持ってきます", "菓子", "来ますます"),
            ] {
                assert_eq!(
                    grade_seed_card_matching("te-kuru-iku", ans, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "te-kuru-iku ({needle}) + {prefix}{bad} must be Incorrect"
                );
            }
            for (ans, needle, input, exp_cat) in [
                ("持ってきます", "菓子", "持っていきます", "synonym"),
                ("届けていきます", "途中", "届けてきます", "synonym"),
                ("てきます", "牛乳", "ていきます", "synonym"),
                (
                    "寒くなってきました",
                    "最近",
                    "寒くなっていきました",
                    "synonym",
                ),
                ("ていきます", "日本語", "てきます", "synonym"),
                ("混んできました", "電車", "混んでいきます", "synonym"),
                ("持ってきます", "菓子", "持ってきました", "tense"),
                ("寒くなってきました", "最近", "寒くなってきます", "tense"),
            ] {
                match grade_seed_card_matching(
                    "te-kuru-iku",
                    ans,
                    needle,
                    &format!("{prefix}{input}"),
                ) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, exp_cat),
                    other => panic!("te-kuru-iku ({needle}) + {prefix}{input}: got {other:?}"),
                }
            }
        }

        // 5. mama: structural Incorrect + near-misses
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("開けたまま", "窓", "開けるまま"),
                ("開けたまま", "窓", "開けてまま"),
                ("開けたまま", "窓", "開くまま"),
                ("靴のまま", "", "靴まま"),
                ("靴のまま", "", "靴だまま"),
                ("なまま", "きれい", "だまま"),
                ("なまま", "きれい", "まま"),
                ("なまま", "きれい", "なままだ"),
                ("まま", "電気", "ままだ"),
            ] {
                assert_eq!(
                    grade_seed_card_matching("mama", ans, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "mama ({needle}) + {prefix}{bad} must be Incorrect"
                );
            }
            match grade_seed_card_matching("mama", "まま", "電気", &format!("{prefix}ままに"))
            {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "grammar"),
                other => panic!("mama 電気 + {prefix}ままに got {other:?}"),
            }
        }

        // 6. naide-without: structural + なくて Incorrect + ずに register
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("食べないで", "朝", "食べなくて"),
                ("使わないで", "辞書", "使わなくて"),
                ("しないで", "電話", "しなくて"),
                ("食べないで", "朝", "食べなくで"),
                ("食べないで", "朝", "食べないて"),
                ("使わないで", "辞書", "使わなくで"),
                ("使わないで", "辞書", "使いないで"),
                ("しないで", "電話", "しずに"),
                ("来ないで", "田中", "きないで"),
                ("来ないで", "田中", "こなくで"),
                ("来ないで", "田中", "来ないでなく"),
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "naide-without",
                        ans,
                        needle,
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for (ans, needle, input, exp_cat) in [
                ("食べないで", "朝", "食べずに", "register"),
                ("使わないで", "辞書", "使わずに", "register"),
                ("しないで", "電話", "せずに", "register"),
                ("来ないで", "田中", "来ずに", "register"),
                ("持たないで", "傘", "持たずに", "register"),
                ("休まないで", "一度", "休まずに", "register"),
            ] {
                match grade_seed_card_matching(
                    "naide-without",
                    ans,
                    needle,
                    &format!("{prefix}{input}"),
                ) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, exp_cat),
                    other => panic!("naide-without {needle} + {prefix}{input}: got {other:?}"),
                }
            }
        }

        // 7. fukugou-doushi: structural Incorrect + 始める↔出す synonym + tense/register
        for prefix in ["", "😀", "🌸"] {
            for (ans, needle, bad) in [
                ("降り始めました", "雨", "降る始めました"),
                ("降り始めました", "雨", "降りて始めました"),
                ("降り始めました", "雨", "降った始めました"),
                ("書き終わりました", "宿題", "書く終わりました"),
                ("書き終わりました", "宿題", "書いて終わりました"),
                ("書き終わりました", "宿題", "書いた終わりました"),
                ("覚え続けています", "漢字", "覚える続けています"),
                ("覚え続けています", "漢字", "覚えて続けています"),
                ("泣き出しました", "ちゃん", "泣く出しました"),
                ("泣き出しました", "ちゃん", "泣いて出しました"),
                ("話し合いました", "問題", "話す合いました"),
                ("話し合いました", "問題", "話して合いました"),
                ("笑い出しました", "おもしろい", "笑う出しました"),
                ("笑い出しました", "おもしろい", "笑って出しました"),
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "fukugou-doushi",
                        ans,
                        needle,
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for (ans, needle, input, exp_cat) in [
                ("降り始めました", "雨", "降り出しました", "synonym"),
                ("泣き出しました", "ちゃん", "泣き始めました", "synonym"),
                ("笑い出しました", "おもしろい", "笑い始めました", "synonym"),
                ("降り始めました", "雨", "降り始めます", "tense"),
                ("降り始めました", "雨", "降り始める", "tense"),
                ("覚え続けています", "漢字", "覚え続けてる", "register"),
            ] {
                match grade_seed_card_matching(
                    "fukugou-doushi",
                    ans,
                    needle,
                    &format!("{prefix}{input}"),
                ) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, exp_cat),
                    other => panic!("fukugou-doushi {needle} + {prefix}{input}: got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn test_unit16_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit16_p2_slugs = [
            "tokoro-da",
            "ta-bakari",
            "te-kuru-iku",
            "mama",
            "naide-without",
            "fukugou-doushi",
        ];
        // Build (slug, sentence, target_norm) lookup across Unit 16 Part 2 cards.
        let mut cards = Vec::new();
        for slug in unit16_p2_slugs {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        // Every one of the 108 Unit 16 Part 2 known_incorrect pairs must match a seed card
        // and grade hard Incorrect both bare and 🌸-prefixed!
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[701..809] {
            let (slug, s) = cards
                .iter()
                .find(|(_, s)| {
                    normalize_jp(s.answer) == *correct
                        || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
                })
                .unwrap_or_else(|| {
                    panic!(
                        "no Unit 16 Part 2 seed card matches correct={correct:?} (wrong={wrong:?})"
                    )
                });
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            for prefix in ["", "🌸"] {
                let input = format!("{prefix}{wrong}");
                assert_eq!(
                    grade_answer(
                        &input,
                        s.answer,
                        &alts,
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    GradeOutcome::Incorrect,
                    "{slug}/{correct}: {input} must grade Incorrect"
                );
            }
        }
    }

    #[test]
    fn test_unit16_part2_te_kuru_iku_blocks_cross_unit_typo_forgiveness() {
        let cross_unit_inputs = [
            "てきます",
            "ていきます",
            "ていく",
            "てくる",
            "て来る",
            "て行きます",
            "て行く",
        ];
        for (slug, answer) in [
            ("te-oku", "ておきます"),
            ("te-miru", "てみます"),
            ("te-kureru", "てくれる"),
            ("te-kureru", "てくれます"),
            ("itadakemasenka", "てくれる？"),
            ("itadakemasenka", "てくれませんか"),
        ] {
            for input in cross_unit_inputs {
                assert_eq!(
                    grade_seed_card(slug, answer, input),
                    GradeOutcome::Incorrect,
                    "{slug}/{answer}: cross-unit {input} must grade Incorrect (not typo)"
                );
            }
        }
    }

    #[test]
    fn unit17_part1_end_to_end_grading() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for slug in [
            "tame-ni",
            "you-ni-purpose",
            "you-ni-suru",
            "contrast-tame-youni",
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let ans_in = format!("{prefix}{}", s.answer);
                    assert!(
                        matches!(
                            grade_answer(
                                &ans_in,
                                s.answer,
                                &alts,
                                s.hint,
                                slug,
                                s.jp_after,
                                s.jp_before
                            ),
                            GradeOutcome::Correct { .. }
                        ),
                        "{slug}: {ans_in} should be Correct"
                    );
                    for alt in &alts {
                        let alt_in = format!("{prefix}{alt}");
                        assert!(
                            matches!(
                                grade_answer(
                                    &alt_in,
                                    s.answer,
                                    &alts,
                                    s.hint,
                                    slug,
                                    s.jp_after,
                                    s.jp_before
                                ),
                                GradeOutcome::Correct { .. }
                            ),
                            "{slug}: {alt_in} should be Correct"
                        );
                    }
                }
            }
        }

        // tame-ni & contrast-tame-youni: bare ため -> AlmostRight[grammar] (except 台風のため where ため is alt);
        // volitional verb + ように -> AlmostRight[synonym]; Noun+の + ように -> hard Incorrect;
        // potential/non-volitional/negative + ために -> hard Incorrect.
        for prefix in ["", "😀", "🌸"] {
            let tame = format!("{prefix}ため");
            match grade_seed_card_matching("tame-ni", "ために", "働", &tame) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "grammar"),
                other => {
                    panic!("tame-ni 働く + {tame} expected AlmostRight[grammar], got {other:?}")
                }
            }
            let youni = format!("{prefix}ように");
            match grade_seed_card_matching("tame-ni", "ために", "行", &youni) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => {
                    panic!("tame-ni 行く + {youni} expected AlmostRight[synonym], got {other:?}")
                }
            }
            match grade_seed_card_matching("contrast-tame-youni", "ために", "留学", &youni) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => {
                    panic!(
                        "contrast 留学する + {youni} expected AlmostRight[synonym], got {other:?}"
                    )
                }
            }
            assert_eq!(
                grade_seed_card_matching("tame-ni", "ために", "健康", &youni),
                GradeOutcome::Incorrect,
                "健康の + {youni} must be Incorrect"
            );
            assert_eq!(
                grade_seed_card_matching("contrast-tame-youni", "ために", "家族", &youni),
                GradeOutcome::Incorrect,
                "家族の + {youni} must be Incorrect"
            );
            let bad_tame = format!("{prefix}ために");
            assert_eq!(
                grade_seed_card_matching("contrast-tame-youni", "ように", "見", &bad_tame),
                GradeOutcome::Incorrect,
                "見える + {bad_tame} must be Incorrect"
            );
            assert_eq!(
                grade_seed_card_matching("contrast-tame-youni", "ように", "使", &bad_tame),
                GradeOutcome::Incorrect,
                "使える + {bad_tame} must be Incorrect"
            );
            assert_eq!(
                grade_seed_card_matching("contrast-tame-youni", "ように", "遅刻", &bad_tame),
                GradeOutcome::Incorrect,
                "遅刻しない + {bad_tame} must be Incorrect"
            );
            assert_eq!(
                grade_seed_card_matching("you-ni-purpose", "ように", "忘", &bad_tame),
                GradeOutcome::Incorrect,
                "忘れない + {bad_tame} must be Incorrect"
            );
            let hiraku_tame = format!("{prefix}開くため");
            match grade_seed_card_matching("contrast-tame-youni", "開くために", "店", &hiraku_tame)
            {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "grammar"),
                other => panic!("{hiraku_tame} expected AlmostRight[grammar], got {other:?}"),
            }
            let hiraku_youni = format!("{prefix}開くように");
            match grade_seed_card_matching("contrast-tame-youni", "開くために", "店", &hiraku_youni)
            {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("{hiraku_youni} expected AlmostRight[synonym], got {other:?}"),
            }
            let goukaku_tame = format!("{prefix}合格するために");
            match grade_seed_card_matching(
                "you-ni-purpose",
                "合格できるように",
                "N4",
                &goukaku_tame,
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("{goukaku_tame} expected AlmostRight[synonym], got {other:?}"),
            }
        }

        // you-ni-suru near-misses and errors across bare/😀/🌸
        for prefix in ["", "😀", "🌸"] {
            for (input, cat) in [
                ("ようにします", "synonym"),
                ("ようにする", "synonym"),
                ("ようにした", "tense"),
                ("ようにしました", "tense"),
                ("ようにしていた", "tense"),
                ("ようにしていました", "tense"),
                ("ことにする", "synonym"),
                ("ことにしました", "synonym"),
                ("ようになる", "synonym"),
                ("ようになりました", "synonym"),
            ] {
                let s = format!("{prefix}{input}");
                match grade_seed_card_matching("you-ni-suru", "ようにしている", "声", &s) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, cat),
                    other => panic!("you-ni-suru {s} expected AlmostRight[{cat}], got {other:?}"),
                }
            }
            for (input, cat) in [
                ("ようにしています", "synonym"),
                ("ようにしている", "synonym"),
                ("ようにしました", "tense"),
                ("ようにした", "tense"),
                ("ことにします", "synonym"),
                ("ようになります", "synonym"),
            ] {
                let s = format!("{prefix}{input}");
                match grade_seed_card_matching("you-ni-suru", "ようにします", "遅刻", &s) {
                    GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, cat),
                    other => {
                        panic!("you-ni-suru 遅刻 + {s} expected AlmostRight[{cat}], got {other:?}")
                    }
                }
            }
            for bad in [
                "ようする",
                "ようします",
                "ようしている",
                "ようしています",
                "ようした",
                "ようしました",
                "ようにしります",
                "ようにしっています",
                "ようにしる",
                "食べますようにする",
                "食べてようにする",
            ] {
                let s = format!("{prefix}{bad}");
                assert_eq!(
                    grade_seed_card_matching("you-ni-suru", "ようにしています", "毎日", &s),
                    GradeOutcome::Incorrect,
                    "you-ni-suru {s} must grade Incorrect"
                );
            }
        }
    }

    #[test]
    fn test_unit17_part1_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit17_p1_slugs = [
            "tame-ni",
            "you-ni-purpose",
            "you-ni-suru",
            "contrast-tame-youni",
        ];
        let mut cards = Vec::new();
        for slug in unit17_p1_slugs {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[809..857] {
            let (slug, s) = cards
                .iter()
                .find(|(_, s)| {
                    normalize_jp(s.answer) == *correct
                        || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
                })
                .unwrap_or_else(|| {
                    panic!(
                        "no Unit 17 Part 1 seed card matches correct={correct:?} (wrong={wrong:?})"
                    )
                });
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{wrong}");
                assert_eq!(
                    grade_answer(
                        &input,
                        s.answer,
                        &alts,
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    GradeOutcome::Incorrect,
                    "{slug}/{correct}: {input} must grade Incorrect"
                );
            }
        }
    }

    #[test]
    fn unit17_part2_end_to_end_grading() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for slug in [
            "made-ni",
            "yasui-nikui",
            "kata",
            "noni",
            "no-you-na",
            "koto-ga-aru-sometimes",
            "contrast-made-madeni",
        ] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let ans_in = format!("{prefix}{}", s.answer);
                    assert!(
                        matches!(
                            grade_answer(
                                &ans_in,
                                s.answer,
                                &alts,
                                s.hint,
                                slug,
                                s.jp_after,
                                s.jp_before
                            ),
                            GradeOutcome::Correct { .. }
                        ),
                        "{slug}: {ans_in} should be Correct"
                    );
                    for alt in &alts {
                        let alt_in = format!("{prefix}{alt}");
                        assert!(
                            matches!(
                                grade_answer(
                                    &alt_in,
                                    s.answer,
                                    &alts,
                                    s.hint,
                                    slug,
                                    s.jp_after,
                                    s.jp_before
                                ),
                                GradeOutcome::Correct { .. }
                            ),
                            "{slug}: {alt_in} should be Correct"
                        );
                    }
                }
            }
        }

        for prefix in ["", "😀", "🌸"] {
            // made-ni & contrast-made-madeni deadline vs continuous hard-fails
            assert_eq!(
                grade_seed_card_matching("made-ni", "までに", "金曜日", &format!("{prefix}まで")),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "contrast-made-madeni",
                    "まで",
                    "五時",
                    &format!("{prefix}までに")
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "contrast-made-madeni",
                    "までに出します",
                    "金曜日",
                    &format!("{prefix}まで出します")
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "contrast-made-madeni",
                    "までいます",
                    "来週",
                    &format!("{prefix}までにいます")
                ),
                GradeOutcome::Incorrect
            );
            match grade_seed_card_matching(
                "made-ni",
                "始まるまでに",
                "パーティー",
                &format!("{prefix}始まる前に"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected AlmostRight[synonym] for 始まる前に, got {other:?}"),
            }

            // yasui-nikui near-misses & structural errors
            match grade_seed_card_matching(
                "yasui-nikui",
                "やすかった",
                "説明",
                &format!("{prefix}やすいです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "tense"),
                other => panic!("expected AlmostRight[tense] on yasui-nikui, got {other:?}"),
            }
            match grade_seed_card_matching(
                "yasui-nikui",
                "やすい",
                "グラス",
                &format!("{prefix}やすいです"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected AlmostRight[register] on yasui-nikui, got {other:?}"),
            }
            for bad in [
                "にくい",
                "にくいです",
                "読むやすい",
                "読んでやすい",
                "やすいかった",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "yasui-nikui",
                        "やすいです",
                        "辞書",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }

            // kata structural errors
            for bad in [
                "を書き方",
                "の書く方",
                "の書いて方",
                "の書きます方",
                "書き方",
                "の書方",
                "方",
            ] {
                assert_eq!(
                    grade_seed_card_matching("kata", "の書き方", "漢字", &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect
                );
            }

            // noni errors & grammatical near-misses
            assert_eq!(
                grade_seed_card_matching("noni", "なのに", "日曜日", &format!("{prefix}のに")),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching("noni", "なのに", "日曜日", &format!("{prefix}けど")),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching("noni", "なのに", "日曜日", &format!("{prefix}ても")),
                GradeOutcome::Incorrect
            );
            match grade_seed_card_matching("noni", "なのに", "日曜日", &format!("{prefix}だけど"))
            {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected AlmostRight[synonym] for だけど, got {other:?}"),
            }
            match grade_seed_card_matching("noni", "のに", "約束", &format!("{prefix}けど")) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "synonym"),
                other => panic!("expected AlmostRight[synonym] for けど, got {other:?}"),
            }

            // no-you-na errors & casual みたい near-miss
            for bad in [
                "夢ような",
                "夢だような",
                "夢なような",
                "夢のように",
                "夢ようだ",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "no-you-na",
                        "夢のような",
                        "まるで",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            match grade_seed_card_matching(
                "no-you-na",
                "夢のような",
                "まるで",
                &format!("{prefix}夢みたいな"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected AlmostRight[register] for 夢みたいな, got {other:?}"),
            }

            // koto-ga-aru-sometimes: bare/retyped Vた + ことがある is Incorrect (card supplies the verb)
            for (ans, needle, exp) in [
                ("ことがあります", "ごはん", "食べたことがある"),
                ("ことがあります", "ごはん", "たことがある"),
                ("ことがある", "たまに", "逃したことがある"),
                ("ことがあります", "この", "なったことがある"),
                ("ことがあります", "して", "遅刻したことがある"),
                ("ことがある", "れていても", "眠れたことがある"),
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        ans,
                        needle,
                        &format!("{prefix}{exp}"),
                    ),
                    GradeOutcome::Incorrect,
                    "expected Incorrect for {prefix}{exp} on {needle}"
                );
            }
            for bad in [
                "ことがあるです",
                "ますことがある",
                "てことがある",
                "逃すたことがある",
                "泳いだことがある",
                "だことがある",
                "たことがある",
                "たことがあります",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        "ことがある",
                        "たまに",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            // ことも… is Correct (が/も; "also times when" — not AlmostRight[synonym])
            assert!(
                matches!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        "ことがあります",
                        "ごはん",
                        &format!("{prefix}こともあります"),
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "こともあります should be Correct"
            );
            assert!(
                matches!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        "ことがある",
                        "たまに",
                        &format!("{prefix}こともある"),
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "こともある should be Correct"
            );
            assert!(
                matches!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        "ことがあった",
                        "迷子",
                        &format!("{prefix}こともあった"),
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "こともあった should be Correct on past card"
            );
            assert!(
                matches!(
                    grade_seed_card_matching(
                        "koto-ga-aru-sometimes",
                        "ことがあった",
                        "迷子",
                        &format!("{prefix}こともありました"),
                    ),
                    GradeOutcome::Correct { .. }
                ),
                "こともありました should be Correct on past card"
            );

            // kata: trailing かた ↔ 方 grade Correct; typed ほう is Incorrect; wrong stems stay Incorrect
            for (ans, needle, good) in [
                ("の書き方", "漢字", "の書きかた"),
                ("の書き方", "漢字", "のかき方"),
                ("の書き方", "漢字", "のかきかた"),
                ("作り方", "ケーキ", "作りかた"),
                ("作り方", "ケーキ", "つくり方"),
                ("食べ方", "納豆", "食べかた"),
                ("の読み方", "本", "の読みかた"),
                ("の使い方", "パソコン", "の使いかた"),
                ("行き方", "駅", "行きかた"),
            ] {
                assert!(
                    matches!(
                        grade_seed_card_matching("kata", ans, needle, &format!("{prefix}{good}")),
                        GradeOutcome::Correct { .. }
                    ),
                    "kata {good} should be Correct for {ans}"
                );
            }
            for (ans, needle, bad) in [
                ("の書き方", "漢字", "のかきほう"),
                ("の書き方", "漢字", "の書きほう"),
                ("作り方", "ケーキ", "つくりほう"),
                ("作り方", "ケーキ", "作りほう"),
                ("食べ方", "納豆", "たべほう"),
                ("食べ方", "納豆", "食べほう"),
                ("行き方", "駅", "いきほう"),
                ("行き方", "駅", "行きほう"),
            ] {
                assert_eq!(
                    grade_seed_card_matching("kata", ans, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "typed ほう must be Incorrect for {bad}"
                );
            }
            assert_eq!(
                grade_seed_card_matching(
                    "kata",
                    "の書き方",
                    "漢字",
                    &format!("{prefix}の読みかた")
                ),
                GradeOutcome::Incorrect,
                "wrong verb stem must stay Incorrect"
            );
        }
    }

    #[test]
    fn te_iru_madeni_curriculum_form_blocks_typo_on_deimasu() {
        // Unit 17 contrast-made-madeni seeds `までいます`, so it is an other-curriculum
        // accepted form. On te-iru 住ん___ (target でいます), までいます is distance-1
        // but must stay Incorrect (not typo AlmostRight) via is_other_curriculum_form.
        init_known_incorrect().ok();
        assert_eq!(
            grade_answer(
                "までいます",
                "でいます",
                &[],
                "polite • continuing state (live)",
                "te-iru",
                "。",
                "[姉|あね]は[去年|きょねん]から[東京|とうきょう]に[住|す]ん",
            ),
            GradeOutcome::Incorrect
        );
        for prefix in ["", "😀", "🌸"] {
            assert_eq!(
                grade_answer(
                    &format!("{prefix}までいます"),
                    "でいます",
                    &[],
                    "polite • continuing state (live)",
                    "te-iru",
                    "。",
                    "[姉|あね]は[去年|きょねん]から[東京|とうきょう]に[住|す]ん",
                ),
                GradeOutcome::Incorrect
            );
        }
    }

    #[test]
    fn test_unit17_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit17_p2_slugs = [
            "made-ni",
            "yasui-nikui",
            "kata",
            "noni",
            "no-you-na",
            "koto-ga-aru-sometimes",
            "contrast-made-madeni",
        ];
        let mut cards = Vec::new();
        for slug in unit17_p2_slugs {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[857..978] {
            let (slug, s) = cards
                .iter()
                .find(|(_, s)| {
                    normalize_jp(s.answer) == *correct
                        || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
                })
                .unwrap_or_else(|| {
                    panic!(
                        "no Unit 17 Part 2 seed card matches correct={correct:?} (wrong={wrong:?})"
                    )
                });
            let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{wrong}");
                assert_eq!(
                    grade_answer(
                        &input,
                        s.answer,
                        &alts,
                        s.hint,
                        slug,
                        s.jp_after,
                        s.jp_before
                    ),
                    GradeOutcome::Incorrect,
                    "{slug}/{correct}: {input} must grade Incorrect"
                );
            }
        }
    }

    #[test]
    fn unit18_part1_end_to_end_grading() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        for slug in ["passive", "causative"] {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let ans_in = format!("{prefix}{}", s.answer);
                    assert!(
                        matches!(
                            grade_answer(
                                &ans_in,
                                s.answer,
                                &alts,
                                s.hint,
                                slug,
                                s.jp_after,
                                s.jp_before
                            ),
                            GradeOutcome::Correct { .. }
                        ),
                        "{slug}: {ans_in} should be Correct"
                    );
                    for alt in &alts {
                        let alt_in = format!("{prefix}{alt}");
                        assert!(
                            matches!(
                                grade_answer(
                                    &alt_in,
                                    s.answer,
                                    &alts,
                                    s.hint,
                                    slug,
                                    s.jp_after,
                                    s.jp_before
                                ),
                                GradeOutcome::Correct { .. }
                            ),
                            "{slug}: {alt_in} should be Correct"
                        );
                    }
                }
            }
        }

        for prefix in ["", "😀", "🌸"] {
            // Passive formation hard-fails on seed cards
            for bad in ["食べらた", "たべらた", "食べれた", "たべれた"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "食べられた",
                        "ケーキ",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "passive {bad} must be Incorrect"
                );
            }
            for bad in [
                "褒めらました",
                "ほめらました",
                "褒られました",
                "褒めれれました",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "褒められました",
                        "先生",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "passive voice-garble {prefix}{bad}"
                );
            }
            // Pure kana slip まいた→ました: AlmostRight[typo] bare and with emoji
            match grade_seed_card_matching(
                "passive",
                "褒められました",
                "先生",
                &format!("{prefix}褒められまいた"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(
                    category, "typo",
                    "褒められまいた must be typo with prefix {prefix:?}"
                ),
                other => panic!("expected typo for 褒められまいた ({prefix:?}), got {other:?}"),
            }
            assert_eq!(
                grade_seed_card_matching(
                    "passive",
                    "食べられた",
                    "ケーキ",
                    &format!("{prefix}食べれれた")
                ),
                GradeOutcome::Incorrect,
                "食べれれた must be Incorrect with prefix {prefix:?}"
            );
            for bad in ["降らられて", "ふらられて"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "降られて",
                        "雨",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in [
                "盗まらた",
                "ぬすまらた",
                "盗まされた",
                "ぬすまされた",
                "盗むれた",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "盗まれた",
                        "財布",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "passive godan wrong {bad}"
                );
            }
            for bad in [
                "噛まらた",
                "かまらた",
                "噛まされた",
                "かまされた",
                "噛むれた",
                "噛らまれた",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "噛まれた",
                        "犬",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "passive godan wrong {bad}"
                );
            }
            for bad in ["呼ばらます", "よばらます", "呼ばされます", "よばされます"]
            {
                assert_eq!(
                    grade_seed_card_matching(
                        "passive",
                        "呼ばれます",
                        "名前",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "passive godan wrong {bad}"
                );
            }

            // Causative formation hard-fails
            for bad in ["食べらせた", "たべらせた", "食べれさせた"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "食べさせた",
                        "野菜",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "causative voice-garble {prefix}{bad}"
                );
            }
            for bad in ["書きさせます", "かきさせます"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "書かせます",
                        "作文",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in ["遊ばさせた", "あそばさせた"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "遊ばせた",
                        "公園",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in ["泣かさせた", "なかさせた"] {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "泣かせた",
                        "妹",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in [
                "報告しさせる",
                "ほうこくしさせる",
                "報告される",
                "ほうこくされる",
                "報告せる",
                "報告させれる",
                "ほうこくさせれる",
                "報告すさせる",
                "報告しせる",
            ] {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "報告させる",
                        "部下",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect,
                    "causative voice/stem confusion {bad}"
                );
            }
            for bad in ["掃除しさせた", "そうじしさせた", "掃除された", "掃除しせた"]
            {
                assert_eq!(
                    grade_seed_card_matching(
                        "causative",
                        "掃除させた",
                        "部屋",
                        &format!("{prefix}{bad}")
                    ),
                    GradeOutcome::Incorrect
                );
            }
            for bad in ["食べせた", "食べれられた", "降りられて", "褒めされました"]
            {
                let (slug, answer, needle) = match bad {
                    "食べせた" => ("causative", "食べさせた", "野菜"),
                    "食べれられた" => ("passive", "食べられた", "ケーキ"),
                    "降りられて" => ("passive", "降られて", "雨"),
                    _ => ("passive", "褒められました", "先生"),
                };
                assert_eq!(
                    grade_seed_card_matching(slug, answer, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "{slug} malformed {bad}"
                );
            }

            // Register near-miss on seed hosts
            match grade_seed_card_matching(
                "passive",
                "褒められました",
                "先生",
                &format!("{prefix}褒められた"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected AlmostRight[register] for 褒められた, got {other:?}"),
            }
            match grade_seed_card_matching(
                "causative",
                "食べさせた",
                "野菜",
                &format!("{prefix}食べさせました"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "register"),
                other => panic!("expected AlmostRight[register] for 食べさせました, got {other:?}"),
            }

            // Short causative → AlmostRight[register], not Incorrect
            match grade_answer(
                &format!("{prefix}書かします"),
                "書かせます",
                &["かかせます".into()],
                "(verb in blank) polite · (makes students write essays)",
                "causative",
                "。",
                "[先生|せんせい]は[学生|がくせい]に[作文|さくぶん]を",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register");
                    assert!(
                        hint.contains("short colloquial causative"),
                        "unexpected hint: {hint}"
                    );
                }
                other => {
                    panic!("expected AlmostRight[register] for short causative, got {other:?}")
                }
            }
        }
    }

    #[test]
    fn test_unit18_part1_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit18_slugs = ["passive", "causative"];
        let mut cards = Vec::new();
        for slug in unit18_slugs {
            let Some(g) = all_grammar.iter().find(|g| g.slug == slug) else {
                // Seeds may land in a parallel change; skip rather than hard-fail the suite.
                return;
            };
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        // Part 1 block remains pairs[978..1004]; part 2 is [1004..1033]; part 3 is [1033..1059];
        // N5 伺い traps appended at [1059..1063] (Ardin 6340143906).
        // Unit 19 part 1 is [1063..1076].
        for (wrong, correct) in &pairs[978..1004] {
            // Prefer a seed card whose answer/alt matches `correct`.
            // Pedagogical dict-form corrects (書かれる, 食べさせる, …) may not be on seeds —
            // fall back to a synthetic target so known_incorrect still hard-fails.
            if let Some((slug, s)) = cards.iter().find(|(_, s)| {
                normalize_jp(s.answer) == *correct
                    || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
            }) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(
                            &input,
                            s.answer,
                            &alts,
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct}: {input} must grade Incorrect"
                    );
                }
            } else {
                // Dict-form pedagogical pairs (書かれる, 食べさせる, …) are not on seed
                // cards. known_incorrect matches on targets only (slug-agnostic).
                let slug = if correct.contains("させ")
                    || (correct.ends_with("せる") && !correct.ends_with("れる"))
                    || correct.ends_with("せた")
                    || correct.ends_with("せます")
                {
                    "causative"
                } else {
                    "passive"
                };
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(&input, correct, &[], "", slug, "。", ""),
                        GradeOutcome::Incorrect,
                        "synthetic {slug}/{correct}: {input} must grade Incorrect"
                    );
                }
            }
        }
    }

    #[test]
    fn test_unit18_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit18_slugs = ["causative-passive", "sasete-kudasai", "meireikei", "nasai"];
        let mut cards = Vec::new();
        for slug in unit18_slugs {
            let Some(g) = all_grammar.iter().find(|g| g.slug == slug) else {
                return;
            };
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[1004..1033] {
            if let Some((slug, s)) = cards.iter().find(|(_, s)| {
                normalize_jp(s.answer) == *correct
                    || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
            }) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(
                            &input,
                            s.answer,
                            &alts,
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct}: {input} must grade Incorrect"
                    );
                }
            } else {
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(&input, correct, &[], "", "causative-passive", "。", ""),
                        GradeOutcome::Incorrect,
                        "synthetic {correct}: {input} must grade Incorrect"
                    );
                }
            }
        }
    }

    #[test]
    fn test_unit18_part3_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit18_slugs = ["sonkeigo", "kenjougo"];
        let mut cards = Vec::new();
        for slug in unit18_slugs {
            let Some(g) = all_grammar.iter().find(|g| g.slug == slug) else {
                return;
            };
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[1033..1059] {
            if let Some((slug, s)) = cards.iter().find(|(_, s)| {
                normalize_jp(s.answer) == *correct
                    || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
            }) {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(
                            &input,
                            s.answer,
                            &alts,
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct}: {input} must grade Incorrect"
                    );
                }
            } else {
                let slug = if correct.contains("参")
                    || correct.contains("まい")
                    || correct.contains("申")
                    || correct.contains("もう")
                    || correct.contains("拝見")
                    || correct.contains("はいけん")
                    || correct.contains("送り")
                    || correct.contains("おくり")
                    || correct.contains("案内")
                    || correct.contains("あんない")
                {
                    "kenjougo"
                } else {
                    "sonkeigo"
                };
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(&input, correct, &[], "", slug, "。", ""),
                        GradeOutcome::Incorrect,
                        "synthetic {slug}/{correct}: {input} must grade Incorrect"
                    );
                }
            }
        }
    }

    #[test]
    fn test_unit21_part1_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let unit21_slugs = ["uchi-ni", "ta-totan", "tsuide-ni", "tokoro-e"];
        let mut cards = Vec::new();
        for slug in unit21_slugs {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((slug, s));
            }
        }
        let pairs = known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        // Unit 21 part 1 block is pairs[1159..1190].
        for (wrong, correct) in &pairs[1159..1190] {
            let matching: Vec<_> = cards
                .iter()
                .filter(|(_, s)| {
                    normalize_jp(s.answer) == *correct
                        || s.alt_answers.iter().any(|a| normalize_jp(a) == *correct)
                })
                .collect();
            assert!(
                !matching.is_empty(),
                "no Unit 21 part 1 seed card matches correct={correct:?} (wrong={wrong:?})"
            );
            for (slug, s) in matching {
                let alts: Vec<String> = s.alt_answers.iter().map(|a| (*a).to_string()).collect();
                for prefix in ["", "😀", "🌸"] {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_answer(
                            &input,
                            s.answer,
                            &alts,
                            s.hint,
                            slug,
                            s.jp_after,
                            s.jp_before
                        ),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct} on {}: {input} must grade Incorrect",
                        s.jp_before
                    );
                }
            }
        }
    }

    #[test]
    fn unit18_voice_swap_incorrect_bare_and_emoji_parity() {
        let cases: &[(&str, &str, &str, &str)] = &[
            ("passive", "降られて", "雨", "降らされて"),
            ("passive", "降られて", "雨", "降らせて"),
            ("passive", "降られて", "雨", "降るれて"),
            ("passive", "盗まれた", "財布", "盗ませた"),
            ("passive", "噛まれた", "犬", "噛ませた"),
            ("passive", "呼ばれます", "名前", "呼ばせます"),
            ("causative", "書かせます", "作文", "書かれます"),
            ("causative", "書かせます", "作文", "書かせれます"),
            ("causative", "遊ばせた", "公園", "遊ばれた"),
            ("causative", "泣かせた", "妹", "泣かれた"),
        ];
        for prefix in ["", "🌸", "😀"] {
            for &(slug, answer, needle, bad) in cases {
                assert_eq!(
                    grade_seed_card_matching(slug, answer, needle, &format!("{prefix}{bad}")),
                    GradeOutcome::Incorrect,
                    "{slug} {prefix}{bad} on {answer} must be Incorrect"
                );
            }
            // Keep prior add-on guarantees
            assert_eq!(
                grade_seed_card_matching(
                    "passive",
                    "褒められました",
                    "先生",
                    &format!("{prefix}褒られました")
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "passive",
                    "食べられた",
                    "ケーキ",
                    &format!("{prefix}食べれれた")
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "passive",
                    "噛まれた",
                    "犬",
                    &format!("{prefix}噛らまれた")
                ),
                GradeOutcome::Incorrect
            );
            assert_eq!(
                grade_seed_card_matching(
                    "causative",
                    "食べさせた",
                    "野菜",
                    &format!("{prefix}食べれさせた")
                ),
                GradeOutcome::Incorrect
            );
            match grade_seed_card_matching(
                "passive",
                "褒められました",
                "先生",
                &format!("{prefix}褒められまいた"),
            ) {
                GradeOutcome::AlmostRight { category, .. } => assert_eq!(category, "typo"),
                other => panic!("褒められまいた must stay typo ({prefix:?}): {other:?}"),
            }
        }
    }
}
