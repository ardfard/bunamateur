//! Unit 23 grading: part 1 judgment/advice (〜べきだ / 〜ことはない / 〜しかない /
//! 〜ことだ / contrast-should) and part 2 (〜わけにはいかない / 〜に違いない /
//! 〜ものだ / contrast-wake).
//!
//! Strictly gated on `is_unit23_slug(grammar_slug)` so Units 1–22 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `ends_with`
//! (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed answers share every
//! path: `unit23_grade_input` strips the decorative prefix once before step 0.
//!
//! The structural and near-miss hooks share one classifier (`classify`), so a form is
//! never both hard Incorrect and AlmostRight. Any input that ends in a watched ending
//! (`endings()`) is decided here, so formation errors never fall through to the generic
//! typo path.
//!
//! # Design decisions
//! 1. **Host check.** Every input is split into `host + ending`. On short blanks (the
//!    card supplies the verb) the typed host must be empty, match the shown host, or
//!    equal a host the card's own answers put inside the blank (す / する on すべき
//!    cards, である). On full-host cards the typed host must be the card host (kana
//!    spelling allowed), or its past / ない / dictionary form where a decision below
//!    names that variant. Any other host is hard **Incorrect**, including unrelated
//!    hosts (お金しかない on a 歩くしかない card). Near-misses use the same host check.
//! 2. **Formation** is hard **Incorrect**, never typo: ×行かないべき / ×行ったべき /
//!    ×行きますべき / ×のべき / ×なべき / ×学生べき; ×歩いたしかない / ×歩きますしかない /
//!    ×のしかない; ×したことだ / ×ますことだ / ×のことだ; bare ×べき; a polite or copula
//!    ending before a `jp_after` that already starts with です / だ (×ほうがいいですですよ).
//!    Host kind is read from the shown predicate. な-adjective stems are never past just
//!    because they end in た (下手 / へた), and noun / な-adj + だ is not 〜んだ past.
//! 3. **Same pattern, different ending** on the same host is AlmostRight naming the card
//!    target, with the category of what differs: `register` (べきだ ↔ べきです,
//!    しかない ↔ しかありません), `tense` (ことはない ↔ ことはなかった), `polarity`
//!    (べきだ ↔ べきではない), or `synonym` for a spelling variant with the same features
//!    (ではない ↔ じゃない ↔ でない, ことだ ↔ ことである, ほうがいい ↔ ほうがよい).
//!    すべき ↔ するべき and a kana spelling of the card's host are **Correct**
//!    (`try_unit23_exact_correct`).
//! 4. **beki-da.** ほうがいい and ことだ on the same host are AlmostRight[`synonym`]
//!    naming べきだ when they attach grammatically (dictionary host; past host for
//!    たほうがいい on full cards) and keep the card's polarity. ほうがいい on a
//!    べきではない card flips the meaning and is Incorrect.
//! 5. **koto-wa-nai.** Past host + ことはない / ことがない (experience, "have never") on
//!    the same verb is AlmostRight[`synonym`] naming ことはない. Dictionary + ことがない
//!    ("never happens"), colloquial ことない, and 必要はない are AlmostRight naming the
//!    target. なくてもいい is AlmostRight only when the typed form is the ない-stem of the
//!    card's own verb (shown verb on short blanks, or the host inside a full blank);
//!    after a shown dictionary verb, bare なくてもいい cannot attach and is Incorrect.
//! 6. **shika-nai.** Dictionary + しかない / しかありません. ほかない / ほかはない /
//!    よりほかない are AlmostRight naming しかない. しかいない (only a person) and any
//!    non-verb host are Incorrect. On verb cards N+しか ("only") can only appear with an
//!    unrelated host, so it is Incorrect under decision 1.
//! 7. **koto-da.** Dictionary / ない host + ことだ / ことです / ことである. ということだ
//!    (it means / I hear) is AlmostRight naming ことだ. ほうがいい and べきだ on the same
//!    host are AlmostRight naming ことだ (polarity kept). Advice ことだ has no past or
//!    negative, so ことだった / ことではない are Incorrect on these cards.
//! 8. **contrast-should** runs through this grader. The card target's own family
//!    (べきだ / ほうがいい / ことだ) picks the rules above, and the other two members are
//!    AlmostRight naming the target when they fit the shown host. Members that do not
//!    attach (×寝たべきだ, ×寝たことだ, ×守るたほうがいい) are Incorrect.
//! 9. Cross-pattern mix-ups outside the lists above change the function and are hard
//!    Incorrect (しかない on a べきだ card, ことだ on a ことはない card).
//! 10. Bare and emoji answers grade identically (the prefix is stripped first).
//! 11. Multibyte-safe: `char_indices` / `ends_with` / `strip_prefix` only.

use std::sync::OnceLock;

const UNIT23_PART1_SLUGS: &[&str] = &[
    "beki-da",
    "koto-wa-nai",
    "shika-nai",
    "koto-da",
    "contrast-should",
];

const UNIT23_PART2_SLUGS: &[&str] = &[
    "wake-niwa-ikanai",
    "ni-chigainai",
    "mono-da",
    "contrast-wake",
];

fn is_unit23_slug(slug: &str) -> bool {
    UNIT23_PART1_SLUGS.contains(&slug) || UNIT23_PART2_SLUGS.contains(&slug)
}

fn is_unit23_part2_slug(slug: &str) -> bool {
    UNIT23_PART2_SLUGS.contains(&slug)
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309f}').contains(&c) || ('\u{30a0}'..='\u{30ff}').contains(&c)
}

fn is_cjk_char(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3400}'..='\u{4dbf}').contains(&c)
}

fn strip_decorative_prefix(s: &str) -> &str {
    for (i, c) in s.char_indices() {
        if is_kana_char(c) || is_cjk_char(c) {
            let pre = &s[..i];
            if !pre.chars().any(|c| is_kana_char(c) || is_cjk_char(c)) {
                return &s[i..];
            }
            return s;
        }
    }
    s
}

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

/// Plain context matching `grade_answer`'s normalization (ruby stripped + kana fold).
fn plain_jp_context(s: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(s))
}

/// Hint spelling: prefer the card's primary answer (kanji display), not normalized targets.
fn wanted_display(primary: &str, targets: &[String]) -> String {
    let stripped = crate::nlp::strip_ruby_text(primary);
    let p = stripped.trim();
    if p.is_empty() {
        targets.first().cloned().unwrap_or_default()
    } else {
        p.to_string()
    }
}

// ---------------------------------------------------------------------------
// Endings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fam {
    Beki,
    KotoWaNai,
    /// Colloquial こと(は)ない without は.
    KotoNai,
    KotoGaNai,
    Hitsuyou,
    NakuteMoIi,
    ShikaNai,
    HokaNai,
    KotoDa,
    /// ことだった / ことではない: not advice.
    KotoDaOther,
    ToIuKotoDa,
    HouGaIi,
    /// Watched endings that never fit these cards (ことがある / しかいない).
    Unrelated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Tail {
    polite: bool,
    past: bool,
    neg: bool,
    /// べき with nothing after it.
    bare: bool,
}

const fn tl(polite: bool, past: bool, neg: bool) -> Tail {
    Tail {
        polite,
        past,
        neg,
        bare: false,
    }
}

struct Ending {
    text: String,
    fam: Fam,
    tail: Tail,
}

const COPULA_TAILS: &[(&str, Tail)] = &[
    ("だ", tl(false, false, false)),
    ("である", tl(false, false, false)),
    ("です", tl(true, false, false)),
    ("だった", tl(false, true, false)),
    ("であった", tl(false, true, false)),
    ("でした", tl(true, true, false)),
    ("ではない", tl(false, false, true)),
    ("じゃない", tl(false, false, true)),
    ("でない", tl(false, false, true)),
    ("ではありません", tl(true, false, true)),
    ("じゃありません", tl(true, false, true)),
    ("ではないです", tl(true, false, true)),
    ("じゃないです", tl(true, false, true)),
    ("ではなかった", tl(false, true, true)),
    ("じゃなかった", tl(false, true, true)),
    ("ではありませんでした", tl(true, true, true)),
    ("じゃありませんでした", tl(true, true, true)),
    ("ではなかったです", tl(true, true, true)),
    ("じゃなかったです", tl(true, true, true)),
];

/// Tails of lexically negative patterns (ことはない / しかない): ない is not a polarity flip.
const NAI_TAILS: &[(&str, Tail)] = &[
    ("ない", tl(false, false, false)),
    ("ないです", tl(true, false, false)),
    ("ありません", tl(true, false, false)),
    ("なかった", tl(false, true, false)),
    ("なかったです", tl(true, true, false)),
    ("ありませんでした", tl(true, true, false)),
];

const NAI_STEMS: &[(&str, Fam)] = &[
    ("ことは", Fam::KotoWaNai),
    ("ことが", Fam::KotoGaNai),
    ("しか", Fam::ShikaNai),
    ("ほか", Fam::HokaNai),
    ("ほかは", Fam::HokaNai),
    ("よりほか", Fam::HokaNai),
    ("よりほかは", Fam::HokaNai),
    ("必要は", Fam::Hitsuyou),
    ("必要が", Fam::Hitsuyou),
    ("ひつようは", Fam::Hitsuyou),
    ("ひつようが", Fam::Hitsuyou),
];

const FIXED_ENDINGS: &[(&str, Fam, Tail)] = &[
    ("ことない", Fam::KotoNai, tl(false, false, false)),
    ("ことないです", Fam::KotoNai, tl(true, false, false)),
    ("ことなかった", Fam::KotoNai, tl(false, true, false)),
    ("ことだ", Fam::KotoDa, tl(false, false, false)),
    ("ことです", Fam::KotoDa, tl(true, false, false)),
    ("ことである", Fam::KotoDa, tl(false, false, false)),
    ("ことだった", Fam::KotoDaOther, tl(false, true, false)),
    ("ことでした", Fam::KotoDaOther, tl(true, true, false)),
    ("ことではない", Fam::KotoDaOther, tl(false, false, true)),
    ("ことじゃない", Fam::KotoDaOther, tl(false, false, true)),
    (
        "ことではありません",
        Fam::KotoDaOther,
        tl(true, false, true),
    ),
    (
        "ことじゃありません",
        Fam::KotoDaOther,
        tl(true, false, true),
    ),
    ("ということだ", Fam::ToIuKotoDa, tl(false, false, false)),
    ("ということです", Fam::ToIuKotoDa, tl(true, false, false)),
    // normalize_jp folds 方 → ほう and 良か → よか.
    ("ほうがいい", Fam::HouGaIi, tl(false, false, false)),
    ("ほうがいいです", Fam::HouGaIi, tl(true, false, false)),
    ("ほうがよい", Fam::HouGaIi, tl(false, false, false)),
    ("ほうがよいです", Fam::HouGaIi, tl(true, false, false)),
    ("ほうが良い", Fam::HouGaIi, tl(false, false, false)),
    ("ほうが良いです", Fam::HouGaIi, tl(true, false, false)),
    ("ほうがいいでしょう", Fam::HouGaIi, tl(true, false, false)),
    ("ほうがいいだろう", Fam::HouGaIi, tl(false, false, false)),
    ("ほうがよかった", Fam::HouGaIi, tl(false, true, false)),
    ("ほうがよかったです", Fam::HouGaIi, tl(true, true, false)),
    ("なくてもいい", Fam::NakuteMoIi, tl(false, false, false)),
    ("なくてもいいです", Fam::NakuteMoIi, tl(true, false, false)),
    ("なくてもよい", Fam::NakuteMoIi, tl(false, false, false)),
    (
        "なくてもかまわない",
        Fam::NakuteMoIi,
        tl(false, false, false),
    ),
    (
        "なくてもかまいません",
        Fam::NakuteMoIi,
        tl(true, false, false),
    ),
    ("なくても大丈夫", Fam::NakuteMoIi, tl(false, false, false)),
    (
        "なくても大丈夫です",
        Fam::NakuteMoIi,
        tl(true, false, false),
    ),
    (
        "なくてもだいじょうぶ",
        Fam::NakuteMoIi,
        tl(false, false, false),
    ),
    (
        "なくてもだいじょうぶです",
        Fam::NakuteMoIi,
        tl(true, false, false),
    ),
    ("ことがある", Fam::Unrelated, tl(false, false, false)),
    ("ことがあります", Fam::Unrelated, tl(true, false, false)),
    ("ことがあった", Fam::Unrelated, tl(false, true, false)),
    ("ことはある", Fam::Unrelated, tl(false, false, false)),
    ("ことはあります", Fam::Unrelated, tl(true, false, false)),
    ("しかいない", Fam::Unrelated, tl(false, false, false)),
    ("しかいません", Fam::Unrelated, tl(true, false, false)),
];

fn endings() -> &'static [Ending] {
    static ENDINGS: OnceLock<Vec<Ending>> = OnceLock::new();
    ENDINGS.get_or_init(|| {
        let mut v = Vec::new();
        for &(t, tail) in COPULA_TAILS {
            v.push(Ending {
                text: format!("べき{t}"),
                fam: Fam::Beki,
                tail,
            });
        }
        v.push(Ending {
            text: "べき".into(),
            fam: Fam::Beki,
            tail: Tail {
                bare: true,
                ..Tail::default()
            },
        });
        for &(stem, fam) in NAI_STEMS {
            for &(t, tail) in NAI_TAILS {
                v.push(Ending {
                    text: format!("{stem}{t}"),
                    fam,
                    tail,
                });
            }
        }
        for &(text, fam, tail) in FIXED_ENDINGS {
            v.push(Ending {
                text: text.into(),
                fam,
                tail,
            });
        }
        v
    })
}

/// `(host, ending)` using the longest watched ending (ということだ beats ことだ).
fn split_ending(s: &str) -> Option<(&str, &'static Ending)> {
    endings()
        .iter()
        .filter_map(|e| s.strip_suffix(e.text.as_str()).map(|h| (h, e)))
        .max_by_key(|(_, e)| e.text.len())
}

/// べきだ ↔ べきである and べきだった ↔ べきであった are the same plain / tense form.
fn beki_plain_ending_equiv(a: &str, b: &str) -> bool {
    a == b
        || matches!(
            (a, b),
            ("べきだ", "べきである")
                | ("べきである", "べきだ")
                | ("べきだった", "べきであった")
                | ("べきであった", "べきだった")
        )
}

fn slug_fam(slug: &str, primary_fam: Option<Fam>) -> Option<Fam> {
    match slug {
        "beki-da" => Some(Fam::Beki),
        "koto-wa-nai" => Some(Fam::KotoWaNai),
        "shika-nai" => Some(Fam::ShikaNai),
        "koto-da" => Some(Fam::KotoDa),
        "contrast-should" => {
            primary_fam.filter(|f| matches!(f, Fam::Beki | Fam::HouGaIi | Fam::KotoDa))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Hosts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dict,
    Past,
    Neg,
    Masu,
    IAdj,
    Nominal,
    Other,
}

/// Kana な-adjective stems that end in た (下手 → へた) and are not past verbs.
const KANA_NA_TA: &[&str] = &["へた"];

/// な-adjective stems ending in い, so their + だ is the copula, not 〜いだ past.
const NA_STEMS_I: &[&str] = &[
    "きれい",
    "嫌い",
    "きらい",
    "ゆうめい",
    "ていねい",
    "しつれい",
];

/// Fold 下手 → へた (and other grammar kanji) before host-shape checks so a
/// な-adjective stem ending in た is never classified as a past verb.
fn fold_host(s: &str) -> String {
    super::normalize_jp(s)
}

/// Shape of the predicate a fill attaches to.
fn pred_kind(s: &str) -> Kind {
    let folded = fold_host(s);
    let s = if folded.is_empty() {
        s
    } else {
        folded.as_str()
    };
    let Some(last) = last_char(s) else {
        return Kind::Other;
    };
    if KANA_NA_TA.iter().any(|st| s.ends_with(st)) {
        return Kind::Nominal;
    }
    if is_cjk_char(last) {
        return Kind::Nominal;
    }
    if s.ends_with("ない") {
        return Kind::Neg;
    }
    if s.ends_with("ます") {
        return Kind::Masu;
    }
    if last == 'た' {
        return Kind::Past;
    }
    if let Some(stem) = s.strip_suffix('だ') {
        let verb_past = stem.chars().any(is_cjk_char)
            && matches!(last_char(stem), Some('ん' | 'い'))
            && !NA_STEMS_I.iter().any(|st| stem.ends_with(st));
        return if verb_past { Kind::Past } else { Kind::Nominal };
    }
    if "うくぐすつぬぶむる".contains(last) {
        return Kind::Dict;
    }
    if last == 'い' {
        return Kind::IAdj;
    }
    Kind::Other
}

fn is_particle_boundary(c: char) -> bool {
    matches!(
        c,
        'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'へ' | 'も' | 'の' | 'や' | 'か' | '、' | '。'
    )
}

fn kanji_run_start(chars: &[(usize, char)], mut i: usize) -> usize {
    while i > 0 && is_cjk_char(chars[i - 1].1) {
        i -= 1;
    }
    i
}

/// する-verb host: include a kanji noun immediately before する/した/し, otherwise
/// just the する-form (無理をしない → しない).
fn suru_host(s: &str, cut: usize) -> &str {
    let pre: Vec<(usize, char)> = s[..cut].char_indices().collect();
    if pre.is_empty() {
        return &s[cut..];
    }
    let start = kanji_run_start(&pre, pre.len());
    if start < pre.len() {
        &s[pre[start].0..]
    } else {
        &s[cut..]
    }
}

/// Trailing predicate of `s` (already ruby-stripped / optionally folded).
fn trailing_predicate(s: &str) -> &str {
    if s.is_empty() {
        return s;
    }
    for st in KANA_NA_TA {
        if s.ends_with(st) {
            return &s[s.len() - st.len()..];
        }
    }
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let last_i = chars.len() - 1;
    let last = chars[last_i].1;

    if is_cjk_char(last) {
        let start = kanji_run_start(&chars, chars.len());
        return &s[chars[start].0..];
    }

    // 〜がる / 〜たがる (怖がらない / 欲しがる): keep the kanji stem with がる.
    for suf in ["たがらない", "がらない", "たがる", "がる"] {
        if let Some(stem) = s.strip_suffix(suf) {
            let pre: Vec<(usize, char)> = stem.char_indices().collect();
            if pre.is_empty() {
                return &s[s.len() - suf.len()..];
            }
            let start = kanji_run_start(&pre, pre.len());
            return if start < pre.len() {
                &s[pre[start].0..]
            } else {
                &s[s.len() - suf.len()..]
            };
        }
    }

    // 〜たくない / い-adj 〜くない: keep the whole predicate (行きたくない / 高くない).
    // Must run before the generic ない peel, which would otherwise leave only くない.
    if s.ends_with("くない") {
        let mut i = chars.len();
        while i > 0 && is_kana_char(chars[i - 1].1) && !is_particle_boundary(chars[i - 1].1) {
            i -= 1;
        }
        let start = kanji_run_start(&chars, i);
        return if start < chars.len() {
            &s[chars[start].0..]
        } else {
            s
        };
    }

    // ない-form: 歩かない / 心配しない / しない
    if s.ends_with("ない") {
        let nai_start = s.len() - "ない".len();
        let before: Vec<(usize, char)> = s[..nai_start].char_indices().collect();
        if before.is_empty() {
            return s;
        }
        if s[..nai_start].ends_with("し") {
            let shi = nai_start - "し".len();
            return suru_host(s, shi);
        }
        // a-row + ない: consume the a-row kana, then kanji stem (歩か / 言わ).
        let mut i = before.len();
        if i > 0 && is_kana_char(before[i - 1].1) {
            i -= 1;
        }
        let start = kanji_run_start(&before, i);
        return if start < before.len() {
            &s[before[start].0..]
        } else {
            s
        };
    }

    // する-verb past / dict: 心配した / 心配する / した / する
    if s.ends_with("する") || s.ends_with("した") {
        let cut = if s.ends_with("する") {
            s.len() - "する".len()
        } else {
            s.len() - "した".len()
        };
        return suru_host(s, cut);
    }

    // Past た / だ: 守った / 読んだ / 寝た / 来た
    if last == 'た' || (last == 'だ' && pred_kind(s) == Kind::Past) {
        let mut i = chars.len() - 1; // index of た/だ
        // った / んだ / いた / いだ / した already handled; consume extra okurigana kana.
        while i > 0 && is_kana_char(chars[i - 1].1) {
            i -= 1;
        }
        let start = kanji_run_start(&chars, i);
        return if start < chars.len() {
            &s[chars[start].0..]
        } else {
            s
        };
    }

    // Trailing な-adjective including な: …親切な / …しずかな.
    if last == 'な' {
        let na_i = chars.len() - 1;
        if na_i > 0 && is_cjk_char(chars[na_i - 1].1) {
            let start = kanji_run_start(&chars, na_i);
            return &s[chars[start].0..];
        }
        let mut i = na_i;
        while i > 0 && is_kana_char(chars[i - 1].1) && !is_particle_boundary(chars[i - 1].1) {
            i -= 1;
        }
        return if i < chars.len() { &s[chars[i].0..] } else { s };
    }

    // Dictionary / ます / い-adj: consume trailing kana, then kanji stem.
    if "うくぐすつぬぶむる".contains(last) || s.ends_with("ます") || last == 'い' {
        let mut i = chars.len();
        while i > 0 && is_kana_char(chars[i - 1].1) && !is_particle_boundary(chars[i - 1].1) {
            i -= 1;
        }
        let start = kanji_run_start(&chars, i);
        return if start < chars.len() {
            &s[chars[start].0..]
        } else {
            s
        };
    }

    s
}

/// Host shown on a short-blank card, from `jp_before`.
fn shown_host(raw_before: &str) -> String {
    let plain = crate::nlp::strip_ruby_text(raw_before);
    let trimmed = plain.trim_end_matches(|c: char| c.is_whitespace() || "、。，,".contains(c));
    let from_plain = trailing_predicate(trimmed).to_string();
    let folded = fold_host(trimmed);
    if folded.is_empty() || folded.as_str() == trimmed {
        return from_plain;
    }
    let from_folded = trailing_predicate(&folded).to_string();
    // normalize_jp can partially kana-fy a noun (間違い → 間ちがい), collapsing the
    // shown host to a useless trailing い. Prefer the plain peel when that happens.
    if from_plain.chars().count() > from_folded.chars().count()
        && (from_plain.ends_with(&from_folded) || from_folded.chars().count() <= 1)
    {
        return from_plain;
    }
    from_folded
}

/// Trailing `[base|reading]okurigana` from `jp_before` → reading+okurigana
/// (`[謝|あやま]る` → あやまる). Used when `jp_reading("謝る")` has no lexicon hit.
fn trailing_ruby_host_reading(raw_before: &str) -> Option<String> {
    let trimmed = raw_before.trim_end_matches(|c: char| c.is_whitespace() || "、。，,".contains(c));
    let close = trimmed.rfind(']')?;
    let after = &trimmed[close + 1..];
    if !after.is_empty() && !after.chars().all(is_kana_char) {
        return None;
    }
    let open = trimmed[..close].rfind('[')?;
    let inner = &trimmed[open + 1..close];
    let (base, reading) = inner.split_once('|')?;
    if base.is_empty()
        || reading.is_empty()
        || base.contains(['[', ']', '\n'])
        || reading.contains(['[', '\n'])
    {
        return None;
    }
    let surface = format!("{base}{after}");
    let host = shown_host(raw_before);
    if host != surface && !host.ends_with(&surface) {
        return None;
    }
    Some(super::normalize_jp(&format!("{reading}{after}")))
}

/// Trailing host reading from `jp_before` ruby (fallback when `jp_reading` misses).
fn shown_host_reading(raw_before: &str) -> String {
    if let Some(r) = trailing_ruby_host_reading(raw_before) {
        return r;
    }
    jp_reading(&shown_host(raw_before))
}

/// Hiragana reading of a short host, so 歩く / あるく compare equal.
fn jp_reading(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    if s.chars().count() > 64 {
        return super::normalize_jp(s);
    }
    let wk = crate::nlp::WkSubjectLookup::default();
    let analysis = crate::nlp::analyze_japanese_text(s, &wk);
    let mut out = String::new();
    for tok in analysis.tokens {
        let piece = if tok.reading.is_empty() {
            tok.surface.as_str()
        } else {
            tok.reading.as_str()
        };
        out.push_str(&super::normalize_jp(piece));
    }
    if out.is_empty() {
        super::normalize_jp(s)
    } else {
        out
    }
}

fn readings_equal(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (a == b || jp_reading(a) == jp_reading(b))
}

fn host_matches_shown(shown: &str, shown_reading: &str, user_host: &str) -> bool {
    if host_equiv_reading(shown, user_host) {
        return true;
    }
    if shown_reading.is_empty() {
        return false;
    }
    let user = super::normalize_jp(user_host);
    !user.is_empty()
        && (user == *shown_reading
            || readings_equal(shown_reading, &user)
            || jp_reading(&user) == *shown_reading)
}

fn host_equiv_reading(card_host: &str, user_host: &str) -> bool {
    card_host == user_host || readings_equal(card_host, user_host)
}

/// すべき ↔ するべき host swap (beki only).
fn swap_su(h: &str) -> Option<String> {
    if let Some(stem) = h.strip_suffix("する") {
        return Some(format!("{stem}す"));
    }
    h.strip_suffix('す').map(|stem| format!("{stem}する"))
}

fn host_equiv(fam: Fam, card_host: &str, user_host: &str) -> bool {
    if card_host == user_host {
        return true;
    }
    if fam == Fam::Beki && swap_su(user_host).is_some_and(|sw| sw == card_host) {
        return true;
    }
    readings_equal(card_host, user_host)
}

/// Beki blank is す / する after a shown する-noun (相談 / 管理): accept
/// `相談すべきだった` / `そうだんするべきだった` as the card host.
fn beki_shown_suru_noun_host(
    shown: &str,
    shown_reading: &str,
    card_host: &str,
    user_host: &str,
) -> bool {
    if !matches!(card_host, "す" | "する") || shown.is_empty() || user_host.is_empty() {
        return false;
    }
    let nouns = [shown, shown_reading];
    for noun in nouns.into_iter().filter(|n| !n.is_empty()) {
        for su in ["す", "する"] {
            let full = format!("{noun}{su}");
            if user_host != full && !readings_equal(&full, user_host) {
                continue;
            }
            if su == card_host || swap_su(su).as_deref() == Some(card_host) {
                return true;
            }
        }
    }
    false
}

fn past_forms(d: &str) -> Vec<String> {
    if let Some(stem) = d.strip_suffix("する") {
        return vec![format!("{stem}した")];
    }
    if let Some(stem) = d.strip_suffix("来る") {
        return vec![format!("{stem}きた"), format!("{stem}来た")];
    }
    if d == "くる" || d.ends_with("てくる") {
        let stem = d.strip_suffix("くる").unwrap_or("");
        return vec![format!("{stem}きた")];
    }
    if let Some(stem) = d.strip_suffix("行く") {
        return vec![format!("{stem}行った")];
    }
    if d == "いく" || d.ends_with("ていく") {
        let stem = d.strip_suffix("いく").unwrap_or("");
        return vec![format!("{stem}いった")];
    }
    let Some(last) = last_char(d) else {
        return Vec::new();
    };
    let stem = d.strip_suffix(last).unwrap_or("");
    match last {
        'う' | 'つ' => vec![format!("{stem}った")],
        'る' => vec![format!("{stem}た"), format!("{stem}った")],
        'ぬ' | 'ぶ' | 'む' => vec![format!("{stem}んだ")],
        'く' => vec![format!("{stem}いた")],
        'ぐ' => vec![format!("{stem}いだ")],
        'す' => vec![format!("{stem}した")],
        _ => Vec::new(),
    }
}

fn nai_forms(d: &str) -> Vec<String> {
    if let Some(stem) = d.strip_suffix("する") {
        return vec![format!("{stem}しない")];
    }
    if let Some(stem) = d.strip_suffix("来る") {
        return vec![format!("{stem}こない"), format!("{stem}来ない")];
    }
    if d == "くる" || d.ends_with("てくる") {
        let stem = d.strip_suffix("くる").unwrap_or("");
        return vec![format!("{stem}こない")];
    }
    // 〜がる / 〜たがる: 怖がる → 怖がらない (not 怖がない).
    if let Some(stem) = d.strip_suffix("たがる") {
        return vec![format!("{stem}たがらない")];
    }
    if let Some(stem) = d.strip_suffix("がる") {
        return vec![format!("{stem}がらない")];
    }
    if let Some(stem) = d.strip_suffix("ある") {
        return vec![format!("{stem}ない")];
    }
    let Some(last) = last_char(d) else {
        return Vec::new();
    };
    let stem = d.strip_suffix(last).unwrap_or("");
    let a_row = match last {
        'う' => "わ",
        'く' => "か",
        'ぐ' => "が",
        'す' => "さ",
        'つ' => "た",
        'ぬ' => "な",
        'ぶ' => "ば",
        'む' => "ま",
        'る' => return vec![format!("{stem}ない"), format!("{stem}らない")],
        _ => return Vec::new(),
    };
    vec![format!("{stem}{a_row}ない")]
}

fn any_form_matches(forms: &[String], user: &str) -> bool {
    forms.iter().any(|f| f == user || readings_equal(f, user))
}

struct Entry<'a> {
    host: &'a str,
    ending: &'static Ending,
}

/// One cloze card: its pattern, every listed answer split into host + ending, and context.
struct Card<'a> {
    fam: Fam,
    entries: Vec<Entry<'a>>,
    /// Every answer leaves the host outside the blank.
    short: bool,
    shown: Kind,
    /// Predicate sitting immediately before a short blank (守る / 心配する / へた).
    shown_host: String,
    /// Ruby-derived reading of `shown_host` (`[謝|あやま]る` → あやまる).
    shown_reading: String,
    neg: bool,
}

impl Card<'_> {
    /// Dictionary hosts inside the blank (相談する, 心配する), skipping the す of すべき.
    fn dict_hosts(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .entries
            .iter()
            .map(|e| e.host)
            .filter(|h| {
                !h.is_empty()
                    && pred_kind(h) == Kind::Dict
                    && !(h.ends_with('す')
                        && self
                            .entries
                            .iter()
                            .any(|e| e.host.strip_suffix('る') == Some(*h)))
            })
            .collect();
        if self.short && pred_kind(&self.shown_host) == Kind::Dict {
            v.push(self.shown_host.as_str());
        }
        v
    }

    fn listed_hosts(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.entries.iter().map(|e| e.host).collect();
        if self.short && !self.shown_host.is_empty() {
            v.push(self.shown_host.as_str());
        }
        // Ruby reading of the shown host (こわがらない for 怖がらない) so kana
        // polarity / tense variants match when jp_reading has no lexicon hit.
        if self.short && !self.shown_reading.is_empty() && self.shown_reading != self.shown_host {
            v.push(self.shown_reading.as_str());
        }
        v
    }

    fn kind_of(&self, user_host: &str) -> Kind {
        if user_host.is_empty() {
            self.shown
        } else {
            pred_kind(user_host)
        }
    }
}

enum HostRel {
    Same(Kind),
    Variant(Kind),
    Mismatch,
}

fn hosts_same_verb(card_host: &str, user_host: &str) -> bool {
    if card_host.is_empty() || user_host.is_empty() {
        return false;
    }
    if card_host == user_host || readings_equal(card_host, user_host) {
        return true;
    }
    if any_form_matches(&past_forms(card_host), user_host)
        || any_form_matches(&nai_forms(card_host), user_host)
    {
        return true;
    }
    if any_form_matches(&past_forms(user_host), card_host)
        || any_form_matches(&nai_forms(user_host), card_host)
    {
        return true;
    }
    false
}

fn host_rel(card: &Card<'_>, user_host: &str) -> HostRel {
    if card.entries.iter().any(|e| {
        host_equiv(card.fam, e.host, user_host)
            || (card.fam == Fam::Beki
                && beki_shown_suru_noun_host(
                    &card.shown_host,
                    &card.shown_reading,
                    e.host,
                    user_host,
                ))
    }) {
        return HostRel::Same(card.kind_of(user_host));
    }
    // Short blank: empty typed host uses the shown predicate. A typed host must
    // still be that same shown host (Ardin PR #54); unrelated hosts are Incorrect.
    if card.short && user_host.is_empty() {
        return HostRel::Same(card.shown);
    }
    if card.short && !user_host.is_empty() {
        let shown_ok = host_equiv(card.fam, &card.shown_host, user_host)
            || host_matches_shown(&card.shown_host, &card.shown_reading, user_host);
        let suru_ok = card.fam == Fam::Beki
            && card.entries.iter().any(|e| {
                beki_shown_suru_noun_host(&card.shown_host, &card.shown_reading, e.host, user_host)
            });
        if shown_ok || suru_ok {
            return HostRel::Same(card.kind_of(user_host));
        }
    }
    if user_host.is_empty() {
        return HostRel::Mismatch;
    }
    for h in card.dict_hosts() {
        if any_form_matches(&past_forms(h), user_host) {
            return HostRel::Variant(Kind::Past);
        }
        if any_form_matches(&nai_forms(h), user_host) {
            return HostRel::Variant(Kind::Neg);
        }
    }
    // Contrast ほうがいい cards list a past / ない host (寝た / 歩かない). The
    // dictionary form of that same verb is a variant, so べきだ / ことだ near-misses
    // can still match the shown verb.
    for h in card.listed_hosts() {
        if h.is_empty() {
            continue;
        }
        if pred_kind(h) == Kind::Past && any_form_matches(&past_forms(user_host), h) {
            return HostRel::Variant(pred_kind(user_host));
        }
        if pred_kind(h) == Kind::Neg && any_form_matches(&nai_forms(user_host), h) {
            return HostRel::Variant(pred_kind(user_host));
        }
        if hosts_same_verb(h, user_host) && pred_kind(h) != pred_kind(user_host) {
            return HostRel::Variant(pred_kind(user_host));
        }
    }
    HostRel::Mismatch
}

/// なくてもいい built on the ない-stem of the card's own verb.
fn nakute_fits(card: &Card<'_>, user_host: &str) -> bool {
    if user_host.is_empty() {
        return false;
    }
    let nai = format!("{user_host}ない");
    card.dict_hosts()
        .iter()
        .any(|h| any_form_matches(&nai_forms(h), &nai))
}

fn build_card<'a>(targets: &'a [String], grammar_slug: &str, raw_before: &str) -> Option<Card<'a>> {
    let primary_fam = targets
        .first()
        .and_then(|t| split_ending(t))
        .map(|(_, e)| e.fam);
    let fam = slug_fam(grammar_slug, primary_fam)?;
    let entries: Vec<Entry<'_>> = targets
        .iter()
        .filter_map(|t| split_ending(t))
        .filter(|(_, e)| e.fam == fam && !e.tail.bare)
        .map(|(host, ending)| Entry { host, ending })
        .collect();
    let first = entries.first()?;
    let short = entries.iter().all(|e| e.host.is_empty());
    let shown_host = shown_host(raw_before);
    let shown_reading = shown_host_reading(raw_before);
    let shown = pred_kind(&shown_host);
    let host_kind = if first.host.is_empty() {
        shown
    } else {
        pred_kind(first.host)
    };
    let neg = first.ending.tail.neg || host_kind == Kind::Neg;
    Some(Card {
        fam,
        entries,
        short,
        shown,
        shown_host,
        shown_reading,
        neg,
    })
}

// ---------------------------------------------------------------------------
// Classifier
// ---------------------------------------------------------------------------

enum Verdict {
    Pass,
    Incorrect,
    Near(String, &'static str),
}

fn allowed(fam: Fam, kind: Kind) -> bool {
    match fam {
        Fam::Beki
        | Fam::KotoWaNai
        | Fam::KotoNai
        | Fam::Hitsuyou
        | Fam::ShikaNai
        | Fam::HokaNai => kind == Kind::Dict,
        Fam::KotoGaNai => matches!(kind, Kind::Dict | Kind::Past),
        Fam::KotoDa => matches!(kind, Kind::Dict | Kind::Neg),
        Fam::ToIuKotoDa => matches!(kind, Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj),
        Fam::HouGaIi => matches!(kind, Kind::Dict | Kind::Past | Kind::Neg),
        Fam::NakuteMoIi | Fam::KotoDaOther | Fam::Unrelated => false,
    }
}

/// `jp_after` already supplies the copula (ですよ), so a copula / polite tail doubles it.
fn doubles_after_copula(ending: &str, after: &str) -> bool {
    let after_copula = after.starts_with("です")
        || after.starts_with("でし")
        || (after.starts_with('だ') && !after.starts_with("だけ"));
    after_copula
        && [
            "です",
            "でした",
            "だ",
            "だった",
            "ません",
            "ませんでした",
            "でしょう",
            "だろう",
            "である",
        ]
        .iter()
        .any(|t| ending.ends_with(t))
}

fn tail_category(card: &Card<'_>, user_host: &str, ending: &Ending) -> Option<&'static str> {
    let same: Vec<&Entry<'_>> = card
        .entries
        .iter()
        .filter(|e| {
            host_equiv(card.fam, e.host, user_host)
                || (card.short
                    && e.host.is_empty()
                    && !user_host.is_empty()
                    && (host_matches_shown(&card.shown_host, &card.shown_reading, user_host)
                        || host_equiv(card.fam, &card.shown_host, user_host)))
        })
        .collect();
    if same.iter().any(|e| {
        e.ending.text == ending.text
            || (card.fam == Fam::Beki
                && ending.fam == Fam::Beki
                && beki_plain_ending_equiv(&e.ending.text, &ending.text))
    }) {
        return None;
    }
    let u = ending.tail;
    let diff = |e: &&Entry<'_>| {
        let t = e.ending.tail;
        (t.neg != u.neg, t.past != u.past, t.polite != u.polite)
    };
    let cat = if same.iter().any(|e| diff(e) == (false, false, false)) {
        "synonym"
    } else if same.iter().any(|e| diff(e) == (false, false, true)) {
        "register"
    } else if same.iter().any(|e| !diff(e).0) {
        "tense"
    } else {
        "polarity"
    };
    Some(cat)
}

fn tail_message(cat: &str, wanted: &str) -> String {
    match cat {
        "register" => {
            format!("Almost! Right pattern, different politeness; this card wants → {wanted}")
        }
        "tense" => format!("Almost! Right pattern, check the tense; this card wants → {wanted}"),
        "polarity" => format!("Almost! Right pattern, check polarity; this card wants → {wanted}"),
        _ => format!("Almost! Same pattern, another spelling; this card lists → {wanted}"),
    }
}

fn cross_message(card: Fam, user: Fam, kind: Kind, wanted: &str) -> Option<String> {
    let msg = match (card, user) {
        (Fam::Beki, Fam::HouGaIi) => format!(
            "Almost! ほうがいい is friendly advice; this card wants a duty or principle (ought to) → {wanted}"
        ),
        (Fam::Beki, Fam::KotoDa) => format!(
            "Almost! ことだ gives advice (the best thing is to); this card wants a duty (ought to) → {wanted}"
        ),
        (Fam::KotoDa, Fam::HouGaIi) => format!(
            "Almost! ほうがいい is a friendly suggestion; this card wants advice (the best thing to do) → {wanted}"
        ),
        (Fam::KotoDa, Fam::Beki) => format!(
            "Almost! べきだ states a duty; this card wants advice (the best thing to do) → {wanted}"
        ),
        (Fam::KotoDa, Fam::ToIuKotoDa) => format!(
            "Almost! ということだ explains or reports (it means / I hear); this card wants advice → {wanted}"
        ),
        (Fam::HouGaIi, Fam::Beki) => format!(
            "Almost! べきだ states a duty; this card wants a friendly suggestion → {wanted}"
        ),
        (Fam::HouGaIi, Fam::KotoDa) => format!(
            "Almost! ことだ gives firm advice; this card wants a friendly suggestion → {wanted}"
        ),
        (Fam::KotoWaNai, Fam::KotoNai) => {
            format!("Almost! Casual speech drops は; this card wants → {wanted}")
        }
        (Fam::KotoWaNai, Fam::KotoGaNai) if kind == Kind::Past => format!(
            "Almost! Past + ことがない is experience (have never done); for there's no need to, use the dictionary form → {wanted}"
        ),
        (Fam::KotoWaNai, Fam::KotoGaNai) => format!(
            "Almost! ことがない after the dictionary form means it never happens; for there's no need to, use → {wanted}"
        ),
        (Fam::KotoWaNai, Fam::Hitsuyou) => format!(
            "Almost! 必要はない is a neutral no need; this card wants the reassuring → {wanted}"
        ),
        (Fam::ShikaNai, Fam::HokaNai) => {
            format!("Almost! ほかない is the formal no choice but; this card wants → {wanted}")
        }
        _ => return None,
    };
    Some(msg)
}

/// Cross-pattern pairs whose meaning depends on polarity (duty / advice / suggestion).
fn polarity_sensitive(fam: Fam) -> bool {
    matches!(
        fam,
        Fam::Beki | Fam::KotoDa | Fam::HouGaIi | Fam::ToIuKotoDa
    )
}

// ---------------------------------------------------------------------------
// Part 2 endings / classifier (わけにはいかない / に違いない / ものだ / contrast-wake)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P2Fam {
    WakeNiwa,
    WakeNiwaCasual,
    WakeDa,
    WakeDewa,
    WakeGa,
    NiChigai,
    Hazu,
    NiKimatte,
    MonoDa,
    Beki,
    KotoDa,
    HouGaIi,
}

#[derive(Debug, Clone, Copy)]
struct P2Ending {
    text: &'static str,
    fam: P2Fam,
    polite: bool,
    past: bool,
    neg: bool,
}

fn p2_endings() -> &'static [P2Ending] {
    static E: OnceLock<Vec<P2Ending>> = OnceLock::new();
    E.get_or_init(|| {
        let mut v = Vec::new();
        let push = |v: &mut Vec<P2Ending>,
                    text: &'static str,
                    fam: P2Fam,
                    polite: bool,
                    past: bool,
                    neg: bool| {
            v.push(P2Ending {
                text,
                fam,
                polite,
                past,
                neg,
            });
        };
        // Longest first via max_by_key on text len at split time.
        for (t, p, past, neg) in [
            ("わけにはいきませんでした", true, true, false),
            ("わけにはいかなかった", false, true, false),
            ("わけにはいきません", true, false, false),
            ("わけにはいかないです", true, false, false),
            ("わけにはいかなかったです", true, true, false),
            ("わけにはいかない", false, false, false),
            ("訳にはいきませんでした", true, true, false),
            ("訳にはいかなかった", false, true, false),
            ("訳にはいきません", true, false, false),
            ("訳にはいかないです", true, false, false),
            ("訳にはいかなかったです", true, true, false),
            ("訳にはいかない", false, false, false),
            ("わけにいきませんでした", true, true, false),
            ("わけにいかなかった", false, true, false),
            ("わけにいきません", true, false, false),
            ("わけにいかない", false, false, false),
            ("訳にいきません", true, false, false),
            ("訳にいかない", false, false, false),
        ] {
            push(
                &mut v,
                t,
                if t.contains('は') {
                    P2Fam::WakeNiwa
                } else {
                    P2Fam::WakeNiwaCasual
                },
                p,
                past,
                neg,
            );
        }
        for (t, p, past, neg) in [
            ("に違いありませんでした", true, true, false),
            ("に違いなかった", false, true, false),
            ("に違いありません", true, false, false),
            ("に違いないです", true, false, false),
            ("に違いなかったです", true, true, false),
            ("に違いない", false, false, false),
            ("にちがいありませんでした", true, true, false),
            ("にちがいなかった", false, true, false),
            ("にちがいなかったです", true, true, false),
            ("にちがいありません", true, false, false),
            ("にちがいないです", true, false, false),
            ("にちがいない", false, false, false),
        ] {
            push(&mut v, t, P2Fam::NiChigai, p, past, neg);
        }
        for (t, p, past, neg) in [
            ("はずではありませんでした", true, true, true),
            ("はずじゃありませんでした", true, true, true),
            ("はずではなかった", false, true, true),
            ("はずじゃなかった", false, true, true),
            ("はずではありません", true, false, true),
            ("はずじゃありません", true, false, true),
            ("はずではない", false, false, true),
            ("はずじゃない", false, false, true),
            ("はずでした", true, true, false),
            ("はずだった", false, true, false),
            ("はずです", true, false, false),
            ("はずだ", false, false, false),
            ("はずである", false, false, false),
        ] {
            push(&mut v, t, P2Fam::Hazu, p, past, neg);
        }
        for (t, p, past) in [
            ("に決まっています", true, false),
            ("に決まっている", false, false),
            ("に決まっていました", true, true),
            ("に決まっていた", false, true),
            ("に決まってる", false, false),
        ] {
            push(&mut v, t, P2Fam::NiKimatte, p, past, false);
        }
        for (t, fam, p, past, neg) in [
            (
                "わけではありませんでした",
                P2Fam::WakeDewa,
                true,
                true,
                true,
            ),
            (
                "わけじゃありませんでした",
                P2Fam::WakeDewa,
                true,
                true,
                true,
            ),
            ("わけではなかった", P2Fam::WakeDewa, false, true, true),
            ("わけじゃなかった", P2Fam::WakeDewa, false, true, true),
            ("わけではありません", P2Fam::WakeDewa, true, false, true),
            ("わけじゃありません", P2Fam::WakeDewa, true, false, true),
            ("わけではない", P2Fam::WakeDewa, false, false, true),
            ("わけじゃない", P2Fam::WakeDewa, false, false, true),
            ("わけがありませんでした", P2Fam::WakeGa, true, true, false),
            ("わけがなかった", P2Fam::WakeGa, false, true, false),
            ("わけがありません", P2Fam::WakeGa, true, false, false),
            ("わけがないです", P2Fam::WakeGa, true, false, false),
            ("わけがなかったです", P2Fam::WakeGa, true, true, false),
            ("わけがない", P2Fam::WakeGa, false, false, false),
            ("わけありません", P2Fam::WakeGa, true, false, false),
            ("わけないです", P2Fam::WakeGa, true, false, false),
            ("わけない", P2Fam::WakeGa, false, false, false),
            ("わけでした", P2Fam::WakeDa, true, true, false),
            ("わけだった", P2Fam::WakeDa, false, true, false),
            ("わけです", P2Fam::WakeDa, true, false, false),
            ("わけだ", P2Fam::WakeDa, false, false, false),
            ("わけである", P2Fam::WakeDa, false, false, false),
        ] {
            push(&mut v, t, fam, p, past, neg);
        }
        for (t, p, past, neg) in [
            ("ものではありませんでした", true, true, true),
            ("ものじゃありませんでした", true, true, true),
            ("ものではなかった", false, true, true),
            ("ものじゃなかった", false, true, true),
            ("ものではありません", true, false, true),
            ("ものじゃありません", true, false, true),
            ("ものではないです", true, false, true),
            ("ものじゃないです", true, false, true),
            ("ものではない", false, false, true),
            ("ものじゃない", false, false, true),
            ("ものでした", true, true, false),
            ("ものだった", false, true, false),
            ("ものであった", false, true, false),
            ("ものです", true, false, false),
            ("ものだ", false, false, false),
            ("ものである", false, false, false),
            ("もんではありません", true, false, true),
            ("もんじゃありません", true, false, true),
            ("もんではないです", true, false, true),
            ("もんじゃないです", true, false, true),
            ("もんではない", false, false, true),
            ("もんじゃない", false, false, true),
            ("もんです", true, false, false),
            ("もんだ", false, false, false),
            ("物です", true, false, false),
            ("物だ", false, false, false),
        ] {
            push(&mut v, t, P2Fam::MonoDa, p, past, neg);
        }
        for (t, p, past, neg) in [
            ("べきではありませんでした", true, true, true),
            ("べきじゃありませんでした", true, true, true),
            ("べきではなかった", false, true, true),
            ("べきじゃなかった", false, true, true),
            ("べきではありません", true, false, true),
            ("べきじゃありません", true, false, true),
            ("べきではない", false, false, true),
            ("べきじゃない", false, false, true),
            ("べきでした", true, true, false),
            ("べきだった", false, true, false),
            ("べきです", true, false, false),
            ("べきだ", false, false, false),
        ] {
            push(&mut v, t, P2Fam::Beki, p, past, neg);
        }
        for (t, p) in [("ことです", true), ("ことだ", false), ("ことである", false)] {
            push(&mut v, t, P2Fam::KotoDa, p, false, false);
        }
        for (t, p) in [
            ("ほうがいいです", true),
            ("ほうがいい", false),
            ("ほうがよいです", true),
            ("ほうがよい", false),
        ] {
            push(&mut v, t, P2Fam::HouGaIi, p, false, false);
        }
        // Hard Incorrect fragment endings watched so they never fall through to typo.
        // Missing に: わけは… / 訳は… (いか / いき / いけ).
        for (t, p, past) in [
            ("わけはいきませんでした", true, true),
            ("わけはいかなかった", false, true),
            ("わけはいきません", true, false),
            ("わけはいかない", false, false),
            ("わけはいけませんでした", true, true),
            ("わけはいけません", true, false),
            ("わけはいけない", false, false),
            ("訳はいきませんでした", true, true),
            ("訳はいかなかった", false, true),
            ("訳はいきません", true, false),
            ("訳はいかない", false, false),
            ("訳はいけませんでした", true, true),
            ("訳はいけません", true, false),
            ("訳はいけない", false, false),
        ] {
            push(&mut v, t, P2Fam::WakeNiwa, p, past, false);
        }
        v
    })
}

fn split_p2(s: &str) -> Option<(&str, &'static P2Ending)> {
    p2_endings()
        .iter()
        .filter_map(|e| s.strip_suffix(e.text).map(|h| (h, e)))
        .max_by_key(|(_, e)| e.text.len())
}

fn p2_slug_fam(slug: &str, primary: &str) -> Option<P2Fam> {
    match slug {
        "wake-niwa-ikanai" => Some(P2Fam::WakeNiwa),
        "ni-chigainai" => Some(P2Fam::NiChigai),
        "mono-da" => Some(P2Fam::MonoDa),
        "contrast-wake" => split_p2(primary).map(|(_, e)| e.fam).filter(|f| {
            matches!(
                f,
                P2Fam::WakeDa
                    | P2Fam::WakeDewa
                    | P2Fam::WakeGa
                    | P2Fam::WakeNiwa
                    | P2Fam::WakeNiwaCasual
            )
        }),
        _ => None,
    }
}

fn p2_wake_family(f: P2Fam) -> bool {
    matches!(
        f,
        P2Fam::WakeDa | P2Fam::WakeDewa | P2Fam::WakeGa | P2Fam::WakeNiwa | P2Fam::WakeNiwaCasual
    )
}

fn p2_is_missing_ni_wake(text: &str) -> bool {
    text.starts_with("わけはいか")
        || text.starts_with("わけはいき")
        || text.starts_with("わけはいけ")
        || text.starts_with("訳はいか")
        || text.starts_with("訳はいき")
        || text.starts_with("訳はいけ")
}

fn p2_ni_chigai_host_ok(host: &str) -> bool {
    if host.is_empty() {
        return true;
    }
    if host.ends_with('だ') || host.ends_with('な') || host.ends_with('の') {
        return false;
    }
    if host.ends_with("ます") || host.ends_with('て') || host.ends_with('で') {
        return false;
    }
    true
}

/// はずだ host: verbs / real い-adj / な+な / N+の. Nouns like 間違い need の
/// (never treat every …い noun as an い-adjective).
fn p2_hazu_host_ok(host: &str) -> bool {
    if host.is_empty() {
        return true;
    }
    if host.ends_with('の') || host.ends_with('な') {
        return true;
    }
    if matches!(pred_kind(host), Kind::Dict | Kind::Past | Kind::Neg) {
        return true;
    }
    host.ends_with('い') && crate::nlp::is_i_adjective_dict_form(host)
}

fn p2_wake_niwa_host_ok(host: &str) -> bool {
    if host.is_empty() {
        return true;
    }
    matches!(pred_kind(host), Kind::Dict | Kind::Neg)
}

fn p2_same_host(card_host: &str, user_host: &str, shown: &str, short: bool) -> bool {
    if user_host == card_host {
        return true;
    }
    if short && card_host.is_empty() {
        return user_host.is_empty() || p2_matches_shown_host(user_host, shown);
    }
    fold_host(user_host) == fold_host(card_host)
}

/// Short-blank host compatibility: exact shown, な-adj peel, or verb suffix of shown.
fn p2_matches_shown_host(user_host: &str, shown: &str) -> bool {
    if user_host.is_empty() {
        return true;
    }
    if user_host == shown || fold_host(user_host) == fold_host(shown) {
        return true;
    }
    // な-adj retype: shown `彼は本当に親切な` / `親切な` ↔ user `親切な`.
    if user_host.ends_with('な') && shown.ends_with(user_host) {
        return true;
    }
    // Verb suffix of shown: `今帰る` ↔ `帰る` (not unrelated `食べる` / `破る`).
    if shown.ends_with(user_host)
        && matches!(pred_kind(user_host), Kind::Dict | Kind::Neg | Kind::Past)
    {
        return true;
    }
    false
}

/// Genuine noun host that can take `の` before はずだ (間違い / 学生).
/// Rejects verbs, real い-adj, and clause/particle endings like から.
fn p2_shown_is_noun_for_hazu_no(shown: &str) -> bool {
    if shown.is_empty() {
        return false;
    }
    // Clause connectives / particles cannot take の before はずだ.
    if shown.ends_with("から")
        || shown.ends_with("まで")
        || shown.ends_with("より")
        || shown.ends_with("など")
        || shown.ends_with("ので")
        || shown.ends_with("のに")
        || shown.ends_with("ため")
    {
        return false;
    }
    let Some(last) = last_char(shown) else {
        return false;
    };
    if is_particle_boundary(last) {
        return false;
    }
    match pred_kind(shown) {
        Kind::Nominal => true,
        // 間違い looks like IAdj to pred_kind but is a noun (not a real い-adj).
        Kind::IAdj | Kind::Other
            if shown.ends_with('い')
                && !crate::nlp::is_i_adjective_dict_form(shown)
                && shown.chars().any(is_cjk_char) =>
        {
            true
        }
        _ => false,
    }
}

/// Noun + の linker typed with はずだ on a ni-chigainai short blank.
fn p2_is_noun_no_hazu_linker(user_host: &str, shown: &str) -> bool {
    if !p2_shown_is_noun_for_hazu_no(shown) {
        return false;
    }
    if user_host == "の" {
        return true;
    }
    let Some(stem) = user_host.strip_suffix('の') else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    stem == shown
        || fold_host(stem) == fold_host(shown)
        || shown.ends_with(stem)
        || stem.ends_with(shown)
}

fn p2_tail_cat(
    card_polite: bool,
    card_past: bool,
    card_neg: bool,
    e: &P2Ending,
) -> Option<&'static str> {
    if e.neg != card_neg {
        return Some("polarity");
    }
    if e.past != card_past {
        return Some("tense");
    }
    if e.polite != card_polite {
        return Some("register");
    }
    Some("synonym")
}

fn classify_part2(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    raw_before: &str,
    _jp_after: &str,
) -> Verdict {
    let wanted = wanted_display(primary, targets);
    let Some(card_fam) = p2_slug_fam(grammar_slug, primary) else {
        return Verdict::Pass;
    };
    let Some((user_host, ending)) = split_p2(s) else {
        return Verdict::Pass;
    };
    if p2_is_missing_ni_wake(ending.text) {
        return Verdict::Incorrect;
    }

    let shown = shown_host(raw_before);
    let primary_split = split_p2(primary);
    let (card_host, card_end) = match primary_split {
        Some((h, e)) => (h, e),
        None => return Verdict::Pass,
    };
    let short = targets
        .iter()
        .all(|t| split_p2(t).is_some_and(|(h, _)| h.is_empty()));

    // Host checks per family.
    let host_ok = match ending.fam {
        P2Fam::WakeNiwa | P2Fam::WakeNiwaCasual => p2_wake_niwa_host_ok(user_host),
        P2Fam::NiChigai => p2_ni_chigai_host_ok(user_host),
        P2Fam::MonoDa => {
            user_host.is_empty()
                || user_host.ends_with('な')
                || (matches!(
                    pred_kind(user_host),
                    Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj
                ) && !user_host.ends_with("ます")
                    // Past godan だ-verbs (泳いだ) are OK; bare copula だ is not.
                    && !(user_host.ends_with('だ')
                        && !user_host.ends_with("ない")
                        && pred_kind(user_host) != Kind::Past))
        }
        P2Fam::WakeDa | P2Fam::WakeDewa | P2Fam::WakeGa => {
            user_host.is_empty() || !matches!(pred_kind(user_host), Kind::Masu)
        }
        P2Fam::Hazu => p2_hazu_host_ok(user_host),
        P2Fam::NiKimatte => p2_ni_chigai_host_ok(user_host),
        P2Fam::Beki | P2Fam::KotoDa => {
            user_host.is_empty() || matches!(pred_kind(user_host), Kind::Dict | Kind::Neg)
        }
        P2Fam::HouGaIi => {
            user_host.is_empty()
                || matches!(pred_kind(user_host), Kind::Past | Kind::Neg | Kind::Dict)
        }
    };
    if !host_ok {
        return Verdict::Incorrect;
    }
    // Short blanks: a retyped host must match the shown host (never an unrelated verb/adj).
    // Full blanks: host must match the card's own host.
    // Noun+の + はずだ on ni-chigainai is allowed through for AlmostRight(synonym).
    let noun_no_hazu = ending.fam == P2Fam::Hazu
        && card_fam == P2Fam::NiChigai
        && p2_is_noun_no_hazu_linker(user_host, &shown);
    if !user_host.is_empty() && !p2_same_host(card_host, user_host, &shown, short) && !noun_no_hazu
    {
        return Verdict::Incorrect;
    }
    // Cross-pattern host checks use the shown host when the learner typed ending-only.
    // For ending-only のはずだ, treat the linker as attaching to the shown noun.
    let effective_host = if user_host.is_empty() || (noun_no_hazu && user_host == "の") {
        shown.as_str()
    } else {
        // Including 間違いのはずだ (user_host ends with の → hazu-ok).
        user_host
    };

    // Same family as card.
    let same_fam = ending.fam == card_fam
        || (card_fam == P2Fam::WakeNiwa && ending.fam == P2Fam::WakeNiwaCasual)
        || (card_fam == P2Fam::WakeNiwaCasual && ending.fam == P2Fam::WakeNiwa);

    if same_fam {
        if ending.fam == P2Fam::WakeNiwaCasual && card_fam == P2Fam::WakeNiwa {
            return Verdict::Near(
                format!(
                    "Almost! Casual speech may drop は (わけにいかない); this card wants → {wanted}"
                ),
                "register",
            );
        }
        // Exact ending already handled by try_unit23_exact_correct / targets match.
        if targets.iter().any(|t| t == s) {
            return Verdict::Pass;
        }
        // Same pattern ending listed on card?
        if targets.iter().any(|t| {
            split_p2(t).is_some_and(|(h, e)| {
                e.text == ending.text
                    && (h == user_host
                        || (h.is_empty()
                            && (user_host.is_empty() || p2_matches_shown_host(user_host, &shown))))
            })
        }) {
            return Verdict::Pass;
        }
        if let Some(cat) = p2_tail_cat(card_end.polite, card_end.past, card_end.neg, ending) {
            return Verdict::Near(tail_message(cat, &wanted), cat);
        }
        return Verdict::Pass;
    }

    // Cross-family near-misses. Use effective_host so ending-only answers still
    // validate against the shown host on short blanks.
    match (card_fam, ending.fam) {
        // wake-niwa-ikanai card
        (P2Fam::WakeNiwa, P2Fam::WakeGa)
        | (P2Fam::WakeNiwa, P2Fam::WakeDewa)
        | (P2Fam::WakeNiwa, P2Fam::WakeDa)
            if p2_wake_niwa_host_ok(effective_host) =>
        {
            Verdict::Near(
                format!(
                    "Almost! That わけ pattern has a different job; this card wants constraint (can't very well) → {wanted}"
                ),
                "synonym",
            )
        }
        // ni-chigainai card (including noun+の linker: のはずだ / 間違いのはずだ)
        (P2Fam::NiChigai, P2Fam::Hazu) if p2_hazu_host_ok(effective_host) || noun_no_hazu => {
            Verdict::Near(
                format!(
                    "Almost! はずだ is logical expectation from facts/schedules; this card wants strong personal conviction → {wanted}"
                ),
                "synonym",
            )
        }
        (P2Fam::NiChigai, P2Fam::NiKimatte) if p2_ni_chigai_host_ok(effective_host) => {
            Verdict::Near(
                format!(
                    "Almost! に決まっている is a punchy conviction; this card wants → {wanted}"
                ),
                "synonym",
            )
        }
        // mono-da card
        (P2Fam::MonoDa, P2Fam::Beki) | (P2Fam::MonoDa, P2Fam::KotoDa)
            if effective_host.is_empty()
                || matches!(pred_kind(effective_host), Kind::Dict | Kind::Neg) =>
        {
            Verdict::Near(
                format!(
                    "Almost! That pattern is duty or advice; this card wants ものだ → {wanted}"
                ),
                "synonym",
            )
        }
        // contrast-wake: other wake-family member (host must fit the chosen pattern)
        (card, user)
            if grammar_slug == "contrast-wake"
                && p2_wake_family(card)
                && p2_wake_family(user)
                && match user {
                    P2Fam::WakeNiwa | P2Fam::WakeNiwaCasual => p2_wake_niwa_host_ok(effective_host),
                    P2Fam::WakeDa | P2Fam::WakeDewa | P2Fam::WakeGa => {
                        effective_host.is_empty()
                            || !matches!(pred_kind(effective_host), Kind::Masu)
                    }
                    _ => true,
                } =>
        {
            Verdict::Near(
                format!(
                    "Almost! That わけ pattern is a different member of the family; this card wants → {wanted}"
                ),
                "synonym",
            )
        }
        _ => Verdict::Incorrect,
    }
}

fn classify(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    raw_before: &str,
    jp_after: &str,
) -> Verdict {
    if is_unit23_part2_slug(grammar_slug) {
        return classify_part2(s, primary, targets, grammar_slug, raw_before, jp_after);
    }
    let Some(card) = build_card(targets, grammar_slug, raw_before) else {
        return Verdict::Pass;
    };
    let Some((user_host, ending)) = split_ending(s) else {
        return Verdict::Pass;
    };
    let wanted = wanted_display(primary, targets);

    if doubles_after_copula(&ending.text, &plain_jp_context(jp_after)) {
        return Verdict::Incorrect;
    }
    if ending.fam == Fam::NakuteMoIi {
        if card.fam == Fam::KotoWaNai && nakute_fits(&card, user_host) {
            return Verdict::Near(
                format!(
                    "Almost! なくてもいい gives permission not to; this card wants the reassuring there's no need to → {wanted}"
                ),
                "synonym",
            );
        }
        return Verdict::Incorrect;
    }
    if ending.fam == Fam::Unrelated || ending.tail.bare {
        return Verdict::Incorrect;
    }

    let (kind, variant) = match host_rel(&card, user_host) {
        HostRel::Same(k) => (k, false),
        HostRel::Variant(k) => (k, true),
        HostRel::Mismatch => return Verdict::Incorrect,
    };
    let user_neg = kind == Kind::Neg || ending.tail.neg;

    if ending.fam == card.fam {
        if !variant {
            // The card's own answers use this host with this pattern, so the host fits.
            return match tail_category(&card, user_host, ending) {
                None => Verdict::Pass,
                Some(cat) => Verdict::Near(tail_message(cat, &wanted), cat),
            };
        }
        return match (card.fam, kind) {
            (Fam::KotoWaNai, Kind::Past) => Verdict::Near(
                format!(
                    "Almost! Past + ことはない reads as experience (have never done); for there's no need to, use the dictionary form → {wanted}"
                ),
                "synonym",
            ),
            (Fam::HouGaIi | Fam::KotoDa, _) if allowed(card.fam, kind) && user_neg != card.neg => {
                Verdict::Near(tail_message("polarity", &wanted), "polarity")
            }
            (Fam::HouGaIi, Kind::Past | Kind::Dict) => Verdict::Near(
                format!(
                    "Almost! For advice, the past form + ほうがいい is standard, but this card shows → {wanted}"
                ),
                "synonym",
            ),
            _ => Verdict::Incorrect,
        };
    }

    if !allowed(ending.fam, kind) {
        return Verdict::Incorrect;
    }
    if polarity_sensitive(card.fam) && polarity_sensitive(ending.fam) && user_neg != card.neg {
        return Verdict::Incorrect;
    }
    match cross_message(card.fam, ending.fam, kind, &wanted) {
        Some(msg) => Verdict::Near(msg, "synonym"),
        None => Verdict::Incorrect,
    }
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Correct-equivalent forms the exact target match misses: a decorative prefix,
/// すべき ↔ するべき, and a kana spelling of the card's host with the listed ending.
pub(super) fn try_unit23_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
) -> Option<String> {
    if !is_unit23_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    if let Some(t) = targets.iter().find(|t| t.as_str() == s) {
        return Some(t.clone());
    }
    let shown = shown_host(jp_before);
    let shown_reading = shown_host_reading(jp_before);

    // Part 2: host-anchored endings (ものだ / に違いない / わけにはいかない / …).
    if is_unit23_part2_slug(grammar_slug) {
        let (user_host, ending) = split_p2(s)?;
        let short = targets
            .iter()
            .all(|t| split_p2(t).is_some_and(|(h, _)| h.is_empty()));
        return targets
            .iter()
            .find(|t| {
                split_p2(t).is_some_and(|(h, e)| {
                    if e.text != ending.text {
                        return false;
                    }
                    if h == user_host {
                        return true;
                    }
                    // Short blank: retyping the shown host + listed ending
                    // (泳いだものだ / 親切なものだ / 帰るわけにはいかない on 今帰る).
                    short
                        && h.is_empty()
                        && !user_host.is_empty()
                        && (p2_matches_shown_host(user_host, &shown)
                            || (!shown_reading.is_empty() && user_host == shown_reading))
                })
            })
            .cloned();
    }

    let (user_host, ending) = split_ending(s)?;
    if ending.tail.bare || matches!(ending.fam, Fam::Unrelated | Fam::NakuteMoIi) {
        return None;
    }
    let short = targets
        .iter()
        .all(|t| split_ending(t).is_some_and(|(h, _)| h.is_empty()));
    targets
        .iter()
        .find(|t| {
            split_ending(t).is_some_and(|(h, e)| {
                let ending_ok = e.text == ending.text
                    || (e.fam == Fam::Beki
                        && ending.fam == Fam::Beki
                        && beki_plain_ending_equiv(&e.text, &ending.text));
                if !ending_ok {
                    return false;
                }
                if h == user_host
                    || host_equiv(e.fam, h, user_host)
                    || (e.fam == Fam::Beki
                        && beki_shown_suru_noun_host(&shown, &shown_reading, h, user_host))
                {
                    return true;
                }
                // Short blank: retyping the shown host plus the listed ending is the
                // card sentence (守るべきです / 怖がらないことです), not a polarity miss.
                short
                    && h.is_empty()
                    && !user_host.is_empty()
                    && (host_matches_shown(&shown, &shown_reading, user_host)
                        || host_equiv(e.fam, &shown, user_host))
            })
        })
        .cloned()
}

/// Unit 23 hard `Incorrect` formation / mix-up errors (before near-miss and confusable).
#[allow(clippy::too_many_arguments)]
pub(super) fn is_unit23_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> bool {
    if !is_unit23_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || targets.iter().any(|t| t == s) {
        return false;
    }
    matches!(
        classify(s, primary, targets, grammar_slug, jp_before, jp_after),
        Verdict::Incorrect
    )
}

/// Unit 23 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
#[allow(clippy::too_many_arguments)]
pub(super) fn try_unit23_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> Option<(String, &'static str)> {
    if !is_unit23_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || targets.iter().any(|t| t == s) {
        return None;
    }
    match classify(s, primary, targets, grammar_slug, jp_before, jp_after) {
        Verdict::Near(msg, cat) => Some((msg, cat)),
        Verdict::Incorrect | Verdict::Pass => None,
    }
}

/// For Unit 23 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path. Other units unchanged.
pub(super) fn unit23_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit23_slug(grammar_slug) {
        return norm_in;
    }
    let stripped = strip_decorative_prefix(&norm_in);
    if stripped.is_empty() {
        norm_in
    } else {
        stripped.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    const PREFIXES: [&str; 3] = ["", "🌸", "😀"];

    fn alts(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_string()).collect()
    }

    /// slug, primary, alts, jp_after, jp_before, typed form
    type CardCase = (
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static str,
        &'static str,
        &'static str,
    );

    fn grade(
        input: &str,
        primary: &str,
        alt: &[&str],
        slug: &str,
        after: &str,
        before: &str,
    ) -> GradeOutcome {
        grade_answer(input, primary, &alts(alt), "", slug, after, before)
    }

    fn assert_correct(o: GradeOutcome, ctx: &str) {
        assert!(
            matches!(o, GradeOutcome::Correct { .. }),
            "{ctx}: expected Correct, got {o:?}"
        );
    }

    fn assert_incorrect_not_typo(o: GradeOutcome, ctx: &str) {
        match o {
            GradeOutcome::Incorrect => {}
            GradeOutcome::AlmostRight { category, hint } => {
                panic!(
                    "{ctx}: expected Incorrect (never typo), got AlmostRight[{category}]: {hint}"
                )
            }
            other => panic!("{ctx}: expected Incorrect, got {other:?}"),
        }
    }

    fn assert_almost_naming(o: GradeOutcome, cat: &str, wanted: &str, ctx: &str) {
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, cat, "{ctx}: {hint}");
                assert!(
                    hint.contains(wanted),
                    "{ctx}: hint must name {wanted}: {hint}"
                );
            }
            other => panic!("{ctx}: expected AlmostRight[{cat}], got {other:?}"),
        }
    }

    fn each_prefix(form: &str, mut f: impl FnMut(&str)) {
        for p in PREFIXES {
            f(&format!("{p}{form}"));
        }
    }

    #[test]
    fn unit23_slug_gate_blocks_other_units() {
        for slug in UNIT23_PART1_SLUGS.iter().chain(UNIT23_PART2_SLUGS.iter()) {
            assert!(is_unit23_slug(slug));
        }
        for slug in ["hou-ga-ii", "ta-koto-ga-aru", "shika-negative", "kuse-ni"] {
            assert!(!is_unit23_slug(slug));
            assert_eq!(unit23_grade_input("🌸べきです".into(), slug), "🌸べきです");
            assert!(
                try_unit23_exact_correct("べきだ", &["べきです".into()], slug, "守る").is_none()
            );
        }
        assert_eq!(
            unit23_grade_input("🌸べきです".into(), "beki-da"),
            "べきです"
        );
        assert_eq!(
            unit23_grade_input("😀ことはない".into(), "koto-wa-nai"),
            "ことはない"
        );
    }

    #[test]
    fn unit23_retyped_shown_host_is_correct() {
        for prefix in PREFIXES {
            assert_correct(
                grade(
                    &format!("{prefix}守るべきです"),
                    "べきです",
                    &["べきだ"],
                    "beki-da",
                    "。",
                    "約束は必ず守る",
                ),
                "retyped 守るべきです",
            );
            assert_correct(
                grade(
                    &format!("{prefix}まもるべきです"),
                    "べきです",
                    &["べきだ"],
                    "beki-da",
                    "。",
                    "約束は必ず[守|まも]る",
                ),
                "retyped まもるべきです",
            );
            assert_correct(
                grade(
                    &format!("{prefix}心配することはない"),
                    "ことはない",
                    &["ことはありません"],
                    "koto-wa-nai",
                    "よ。",
                    "そんなに心配する",
                ),
                "retyped 心配することはない",
            );
            // Ruby fallback: tokenizer has no reading for 謝る, but jp_before has [謝|あやま].
            assert_correct(
                grade(
                    &format!("{prefix}あやまることはありません"),
                    "ことはありません",
                    &["ことはない"],
                    "koto-wa-nai",
                    "。",
                    "あなたが[謝|あやま]る",
                ),
                "retyped あやまることはありません",
            );
            assert_correct(
                grade(
                    &format!("{prefix}あやまることだ"),
                    "ことだ",
                    &["ことです"],
                    "koto-da",
                    "よ。",
                    "[友達|ともだち]と[仲直|なかなお]りしたいなら、[自分|じぶん]から[先|さき]に[謝|あやま]る",
                ),
                "retyped あやまることだ",
            );
        }
    }

    #[test]
    fn unit23_heta_na_adj_is_not_past() {
        assert_eq!(pred_kind("下手"), Kind::Nominal);
        assert_eq!(pred_kind("へた"), Kind::Nominal);
        assert_eq!(pred_kind("下手だ"), Kind::Nominal);
        assert_eq!(pred_kind("へただ"), Kind::Nominal);
        assert_ne!(pred_kind("へた"), Kind::Past);
        assert_eq!(shown_host("このやり方は下手"), "へた");
        assert_eq!(shown_host("[下手|へた]"), "へた");
        // Past verbs still past.
        assert_eq!(pred_kind("行った"), Kind::Past);
        assert_eq!(pred_kind("寝た"), Kind::Past);
    }

    #[test]
    fn unit23_shown_host_extracts_seed_predicates() {
        assert_eq!(
            shown_host("[約束|やくそく]は[必|かなら]ず[守|まも]る"),
            "守る"
        );
        assert_eq!(shown_host("そんなに[心配|しんぱい]する"), "心配する");
        assert_eq!(shown_host("まず[事実|じじつ]を[調|しら]べる"), "調べる");
        assert_eq!(
            shown_host("わざわざ[駅|えき]まで[迎|むか]えに[来|く]る"),
            "来る"
        );
        assert_eq!(shown_host("[無理|むり]をしない"), "しない");
        assert_eq!(shown_host("もっと[早|はや]く[相談|そうだん]"), "相談");
    }

    #[test]
    fn unit23_existing_beki_da_seed_answers_correct_bare_and_emoji() {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == "beki-da")
            .expect("beki-da seeds");
        for s in crate::seed_data_extra::sentences_for_grammar(g) {
            for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                each_prefix(form, |input| {
                    assert_correct(
                        grade(
                            input,
                            s.answer,
                            s.alt_answers,
                            "beki-da",
                            s.jp_after,
                            s.jp_before,
                        ),
                        &format!("beki-da {input} on {}", s.jp_before),
                    );
                });
            }
        }
    }

    #[test]
    fn unit23_existing_koto_wa_nai_seed_answers_correct_bare_and_emoji() {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == "koto-wa-nai")
            .expect("koto-wa-nai seeds");
        for s in crate::seed_data_extra::sentences_for_grammar(g) {
            for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                each_prefix(form, |input| {
                    assert_correct(
                        grade(
                            input,
                            s.answer,
                            s.alt_answers,
                            "koto-wa-nai",
                            s.jp_after,
                            s.jp_before,
                        ),
                        &format!("koto-wa-nai {input} on {}", s.jp_before),
                    );
                });
            }
        }
    }

    #[test]
    fn unit23_planned_and_actual_new_seed_answers_correct() {
        // Planned SEED_CARD_SPEC plus the seeds worker's actual answers.
        let cards: &[(&str, &str, &[&str], &str, &str)] = &[
            // shika-nai spec
            (
                "しかない",
                "しかありません",
                &["しかありません"],
                "。",
                "電車がないので、歩く",
            ),
            (
                "しかない",
                "しかない",
                &[],
                "。",
                "締切が近いから、今夜やる",
            ),
            ("しかありません", "しかありません", &[], "。", "ここにいる"),
            ("しかない", "しかない", &[], "。", "諦める"),
            (
                "しかない",
                "しかない",
                &[],
                "。",
                "バスが来ないので、タクシーを呼ぶ",
            ),
            ("しかない", "しかない", &[], "よ。", "待つ"),
            // shika-nai actual
            (
                "しかない",
                "しかない",
                &["しかありません"],
                "。",
                "[終電|しゅうでん]がないから、[歩|ある]いて[帰|かえ]る",
            ),
            (
                "しかありません",
                "しかありません",
                &["しかない"],
                "。",
                "バスが[来|こ]ないので、タクシーで[行|い]く",
            ),
            (
                "やるしかない",
                "やるしかない",
                &["やるしかありません"],
                "。",
                "[誰|だれ]も[手伝|てつだ]ってくれないなら、[自分|じぶん]で",
            ),
            (
                "しかなかった",
                "しかなかった",
                &["しかありませんでした"],
                "。",
                "[事故|じこ]で[電車|でんしゃ]が[止|と]まったので、[待|ま]つ",
            ),
            (
                "勉強するしかない",
                "勉強するしかない",
                &[
                    "べんきょうするしかない",
                    "勉強するしかありません",
                    "べんきょうするしかありません",
                ],
                "。",
                "[試験|しけん]まであと[三日|みっか]だ。[今|いま]から",
            ),
            (
                "聞くしかありません",
                "聞くしかありません",
                &["きくしかありません", "聞くしかない", "きくしかない"],
                "。",
                "[道|みち]が[分|わ]からないから、[人|ひと]に",
            ),
            // koto-da spec
            (
                "ことです",
                "ことです",
                &["ことだ"],
                "。",
                "上手になりたければ、毎日練習する",
            ),
            ("ことだ", "ことだ", &[], "。", "風邪の時は、よく寝る"),
            ("ことだ", "ことだ", &["ことです"], "。", "無理をしない"),
            (
                "ことです",
                "ことです",
                &[],
                "。",
                "健康のためには、野菜を食べる",
            ),
            ("ことだ", "ことだ", &[], "。", "迷ったら、先生に聞く"),
            ("ことだ", "ことだ", &[], "よ。", "早く寝る"),
            // koto-da actual
            (
                "ことです",
                "ことです",
                &["ことだ"],
                "。",
                "[風邪|かぜ]を[早|はや]く[治|なお]したいなら、ゆっくり[休|やす]む",
            ),
            (
                "ことだ",
                "ことだ",
                &["ことです"],
                "。",
                "[合格|ごうかく]したければ、[毎日|まいにち][少|すこ]しずつ[勉強|べんきょう]する",
            ),
            (
                "ことです",
                "ことです",
                &["ことだ"],
                "。",
                "[上手|じょうず]になりたいなら、[失敗|しっぱい]を[怖|こわ]がらない",
            ),
            (
                "聞くことです",
                "聞くことです",
                &["きくことです", "聞くことだ", "きくことだ"],
                "。",
                "[人|ひと]に[好|す]かれたいなら、まず[相手|あいて]の[話|はなし]をよく",
            ),
            (
                "しないことです",
                "しないことです",
                &["しないことだ"],
                "。",
                "[疲|つか]れているときは、[無理|むり]を",
            ),
            (
                "ことだ",
                "ことだ",
                &["ことです"],
                "よ。",
                "[友達|ともだち]と[仲直|なかなお]りしたいなら、[自分|じぶん]から[先|さき]に[謝|あやま]る",
            ),
            // contrast-should spec + actual
            ("べきです", "べきです", &["べきだ"], "。", "約束は守る"),
            ("ほうがいい", "ほうがいい", &[], "。", "疲れたら、早く寝た"),
            (
                "ことだ",
                "ことだ",
                &[],
                "。",
                "上手になりたければ、毎日練習する",
            ),
            (
                "べきではない",
                "べきではない",
                &[],
                "。",
                "そんなことを言う",
            ),
            ("ほうがいい", "ほうがいい", &[], "ですよ。", "薬を飲んだ"),
            ("ことだ", "ことだ", &[], "。", "風邪の時は、よく寝る"),
            (
                "べきです",
                "べきです",
                &["べきだ"],
                "。",
                "[電車|でんしゃ]の[中|なか]ではお[年寄|としよ]りに[席|せき]を[譲|ゆず]る",
            ),
            (
                "寝たほうがいい",
                "寝たほうがいい",
                &[
                    "ねたほうがいい",
                    "寝た方がいい",
                    "ねた方がいい",
                    "寝たほうがいいです",
                    "ねたほうがいいです",
                    "寝た方がいいです",
                    "ねた方がいいです",
                ],
                "よ。",
                "[熱|ねつ]があるなら、[今日|きょう]は[早|はや]く",
            ),
            (
                "ことです",
                "ことです",
                &["ことだ"],
                "。",
                "[日本語|にほんご]が[上手|じょうず]になりたいなら、[毎日|まいにち][話|はな]す",
            ),
            (
                "読むべきではありません",
                "読むべきではありません",
                &[
                    "よむべきではありません",
                    "読むべきではない",
                    "よむべきではない",
                    "読むべきじゃない",
                    "よむべきじゃない",
                    "読むべきじゃありません",
                    "よむべきじゃありません",
                ],
                "。",
                "[他人|たにん]の[手紙|てがみ]を[勝手|かって]に",
            ),
            (
                "ことです",
                "ことです",
                &["ことだ"],
                "。",
                "[太|ふと]りたくなければ、[夜|よる][遅|おそ]く[食|た]べない",
            ),
            (
                "歩かないほうがいい",
                "歩かないほうがいい",
                &[
                    "あるかないほうがいい",
                    "歩かない方がいい",
                    "あるかない方がいい",
                    "歩かないほうがいいです",
                    "あるかないほうがいいです",
                    "歩かない方がいいです",
                    "あるかない方がいいです",
                ],
                "よ。",
                "[雨|あめ]の[日|ひ]は、その[山道|やまみち]を",
            ),
        ];
        for (i, &(_tag, primary, alt, after, before)) in cards.iter().enumerate() {
            let slug = if i < 12 {
                "shika-nai"
            } else if i < 24 {
                "koto-da"
            } else {
                "contrast-should"
            };
            let forms: Vec<&str> = std::iter::once(primary)
                .chain(alt.iter().copied())
                .collect();
            for form in forms {
                each_prefix(form, |input| {
                    assert_correct(
                        grade(input, primary, alt, slug, after, before),
                        &format!("{slug} {input} on {before} / {primary}"),
                    );
                });
            }
        }
    }

    #[test]
    fn unit23_formation_errors_incorrect_never_typo() {
        let cases: &[CardCase] = &[
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "[約束|やくそく]は[必|かなら]ず[守|まも]る",
                "行かないべき",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "[約束|やくそく]は[必|かなら]ず[守|まも]る",
                "行ったべき",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "[約束|やくそく]は[必|かなら]ず[守|まも]る",
                "ますべき",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "[約束|やくそく]は[必|かなら]ず[守|まも]る",
                "のべき",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "[約束|やくそく]は[必|かなら]ず[守|まも]る",
                "なべき",
            ),
            (
                "beki-da",
                "すべきだ",
                &["するべきだ", "すべきです", "するべきです"],
                "。",
                "[自分|じぶん]の[健康|けんこう]は[自分|じぶん]で[管理|かんり]",
                "学生べき",
            ),
            (
                "shika-nai",
                "しかない",
                &["しかありません"],
                "。",
                "電車がないので、歩く",
                "歩いたしかない",
            ),
            (
                "shika-nai",
                "しかない",
                &["しかありません"],
                "。",
                "電車がないので、歩く",
                "歩きますしかない",
            ),
            (
                "shika-nai",
                "やるしかない",
                &["やるしかありません"],
                "。",
                "自分で",
                "やったしかない",
            ),
            (
                "koto-da",
                "ことです",
                &["ことだ"],
                "。",
                "ゆっくり休む",
                "したことだ",
            ),
            (
                "koto-da",
                "ことです",
                &["ことだ"],
                "。",
                "ゆっくり休む",
                "休みますことだ",
            ),
            (
                "koto-da",
                "ことです",
                &["ことだ"],
                "。",
                "ゆっくり休む",
                "休むのことだ",
            ),
            (
                "koto-da",
                "聞くことです",
                &["聞くことだ"],
                "。",
                "よく",
                "聞いたことだ",
            ),
            (
                "contrast-should",
                "べきです",
                &["べきだ"],
                "。",
                "席を譲る",
                "譲らないべき",
            ),
            (
                "contrast-should",
                "寝たほうがいい",
                &["寝たほうがいいです"],
                "よ。",
                "早く",
                "寝たべきだ",
            ),
            (
                "contrast-should",
                "ことです",
                &["ことだ"],
                "。",
                "毎日話す",
                "話したことだ",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "約束は必ず守る",
                "お金しかない",
            ),
            ("shika-nai", "しかない", &[], "。", "歩く", "食べるしかない"),
            (
                "koto-wa-nai",
                "ことはない",
                &["ことはありません"],
                "よ。",
                "そんなに心配する",
                "したことはない",
            ),
        ];
        for &(slug, primary, alt, after, before, bad) in cases {
            each_prefix(bad, |input| {
                assert_incorrect_not_typo(
                    grade(input, primary, alt, slug, after, before),
                    &format!("{slug} {input} on {before}"),
                );
            });
        }
    }

    #[test]
    fn unit23_near_miss_requires_same_shown_host() {
        // Same host: ほうがいい on a べきだ card is AlmostRight naming べきだ.
        each_prefix("ほうがいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "べきです",
                    &["べきだ"],
                    "beki-da",
                    "。",
                    "約束は必ず守る",
                ),
                "synonym",
                "べきです",
                input,
            );
        });
        each_prefix("守るほうがいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "べきです",
                    &["べきだ"],
                    "beki-da",
                    "。",
                    "約束は必ず守る",
                ),
                "synonym",
                "べきです",
                input,
            );
        });
        // Unrelated host is hard Incorrect.
        each_prefix("行くほうがいい", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "べきです",
                    &["べきだ"],
                    "beki-da",
                    "。",
                    "約束は必ず守る",
                ),
                input,
            );
        });
        each_prefix("聞くことだ", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "ことです",
                    &["ことだ"],
                    "koto-da",
                    "。",
                    "ゆっくり休む",
                ),
                input,
            );
        });
    }

    #[test]
    fn unit23_grammatical_near_misses_name_the_target() {
        // beki-da: ことだ / ほうがいい on the same host
        each_prefix("ことだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "べきだ",
                    &[],
                    "beki-da",
                    "と思います。",
                    "まず事実を調べる",
                ),
                "synonym",
                "べきだ",
                input,
            );
        });
        // koto-wa-nai: experience たことはない / たことがない
        each_prefix("心配したことはない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことはない",
                    &["ことはありません"],
                    "koto-wa-nai",
                    "よ。",
                    "そんなに心配する",
                ),
                "synonym",
                "ことはない",
                input,
            );
        });
        each_prefix("心配したことがない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことはない",
                    &["ことはありません"],
                    "koto-wa-nai",
                    "よ。",
                    "そんなに心配する",
                ),
                "synonym",
                "ことはない",
                input,
            );
        });
        each_prefix("心配しなくてもいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことはない",
                    &["ことはありません"],
                    "koto-wa-nai",
                    "よ。",
                    "そんなに心配する",
                ),
                "synonym",
                "ことはない",
                input,
            );
        });
        // shika-nai: ほかない
        each_prefix("ほかない", |input| {
            assert_almost_naming(
                grade(input, "しかない", &[], "shika-nai", "。", "歩く"),
                "synonym",
                "しかない",
                input,
            );
        });
        // koto-da: べきだ / ほうがいい / ということだ
        each_prefix("べきだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことだ",
                    &["ことです"],
                    "koto-da",
                    "。",
                    "毎日練習する",
                ),
                "synonym",
                "ことだ",
                input,
            );
        });
        each_prefix("ほうがいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことだ",
                    &["ことです"],
                    "koto-da",
                    "。",
                    "毎日練習する",
                ),
                "synonym",
                "ことだ",
                input,
            );
        });
        each_prefix("ということだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことだ",
                    &["ことです"],
                    "koto-da",
                    "。",
                    "毎日練習する",
                ),
                "synonym",
                "ことだ",
                input,
            );
        });
        // contrast-should: other members on the same host
        each_prefix("譲るほうがいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "べきです",
                    &["べきだ"],
                    "contrast-should",
                    "。",
                    "席を譲る",
                ),
                "synonym",
                "べきです",
                input,
            );
        });
        each_prefix("寝るべきだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "寝たほうがいい",
                    &["寝たほうがいいです"],
                    "contrast-should",
                    "よ。",
                    "早く",
                ),
                "synonym",
                "寝たほうがいい",
                input,
            );
        });
        each_prefix("寝ることだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "寝たほうがいい",
                    &["寝たほうがいいです"],
                    "contrast-should",
                    "よ。",
                    "早く",
                ),
                "synonym",
                "寝たほうがいい",
                input,
            );
        });
        each_prefix("歩くべきではない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "歩かないほうがいい",
                    &["歩かないほうがいいです"],
                    "contrast-should",
                    "よ。",
                    "その山道を",
                ),
                "synonym",
                "歩かないほうがいい",
                input,
            );
        });
        each_prefix("食べないほうがいい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことです",
                    &["ことだ"],
                    "contrast-should",
                    "。",
                    "夜遅く食べない",
                ),
                "synonym",
                "ことです",
                input,
            );
        });
    }

    #[test]
    fn unit23_register_mismatch_when_card_lists_one_register() {
        each_prefix("べきです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "べきだ",
                    &[],
                    "beki-da",
                    "と思います。",
                    "まず事実を調べる",
                ),
                "register",
                "べきだ",
                input,
            );
        });
        each_prefix("しかない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "しかありません",
                    &[],
                    "shika-nai",
                    "。",
                    "ここにいる",
                ),
                "register",
                "しかありません",
                input,
            );
        });
        each_prefix("ことです", |input| {
            assert_almost_naming(
                grade(input, "ことだ", &[], "koto-da", "。", "よく寝る"),
                "register",
                "ことだ",
                input,
            );
        });
        each_prefix("ことはない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ことはなかった",
                    &["ことはありませんでした"],
                    "koto-wa-nai",
                    "。",
                    "そんなに高いものを買う",
                ),
                "tense",
                "ことはなかった",
                input,
            );
        });
    }

    #[test]
    fn unit23_contrast_should_uses_this_grader() {
        assert!(is_unit23_slug("contrast-should"));
        each_prefix("寝るべきだ", |input| {
            let o = grade(
                input,
                "寝たほうがいい",
                &[],
                "contrast-should",
                "よ。",
                "早く",
            );
            assert_almost_naming(o, "synonym", "寝たほうがいい", input);
        });
        // Without the unit23 slug gate this would not get a べきだ/ほうがいい hint.
        let o = grade(
            "寝るべきだ",
            "寝たほうがいい",
            &[],
            "hou-ga-ii",
            "よ。",
            "早く",
        );
        assert!(
            !matches!(
                o,
                GradeOutcome::AlmostRight { ref hint, .. } if hint.contains("寝たほうがいい")
                    && hint.contains("べきだ")
            ),
            "hou-ga-ii must not steal contrast-should hints: {o:?}"
        );
    }

    #[test]
    fn unit23_bare_and_emoji_grade_identically() {
        let probes: &[CardCase] = &[
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "約束は必ず守る",
                "べきです",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "約束は必ず守る",
                "ほうがいい",
            ),
            (
                "beki-da",
                "べきです",
                &["べきだ"],
                "。",
                "約束は必ず守る",
                "行ったべき",
            ),
            (
                "koto-wa-nai",
                "ことはない",
                &["ことはありません"],
                "よ。",
                "そんなに心配する",
                "心配したことはない",
            ),
            ("shika-nai", "しかない", &[], "。", "歩く", "しかありません"),
            ("koto-da", "ことだ", &[], "。", "よく寝る", "ことです"),
            (
                "contrast-should",
                "寝たほうがいい",
                &[],
                "よ。",
                "早く",
                "寝るべきだ",
            ),
        ];
        for &(slug, primary, alt, after, before, form) in probes {
            let bare = grade(form, primary, alt, slug, after, before);
            for p in ["🌸", "😀"] {
                let got = grade(&format!("{p}{form}"), primary, alt, slug, after, before);
                assert_eq!(got, bare, "{slug} {p}{form}");
            }
        }
    }

    #[test]
    fn unit23_su_beki_and_suru_beki_both_correct() {
        for form in ["すべきだ", "するべきだ", "すべきです", "するべきです"] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "すべきだ",
                        &["するべきだ", "すべきです", "するべきです"],
                        "beki-da",
                        "。",
                        "自分の健康は自分で管理",
                    ),
                    input,
                );
            });
        }
    }

    #[test]
    fn unit23_shown_host_retypes_of_suru_noun_and_garu_are_correct() {
        // beki-da#2: 相談 [すべきだった]
        for form in [
            "すべきだった",
            "するべきだった",
            "相談すべきだった",
            "相談するべきだった",
            "そうだんすべきだった",
            "そうだんするべきだった",
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "すべきだった",
                        &["するべきだった", "すべきでした", "するべきでした"],
                        "beki-da",
                        "。",
                        "もっと[早|はや]く[相談|そうだん]",
                    ),
                    input,
                );
            });
        }
        for bad in [
            "相談したべきだった",
            "相談しないべきだった",
            "食べるべきだった",
        ] {
            each_prefix(bad, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "すべきだった",
                        &["するべきだった"],
                        "beki-da",
                        "。",
                        "もっと[早|はや]く[相談|そうだん]",
                    ),
                    input,
                );
            });
        }

        // beki-da#3: 管理 [すべきだ]
        for form in [
            "すべきだ",
            "するべきだ",
            "管理すべきだ",
            "管理するべきだ",
            "かんりすべきだ",
            "かんりするべきだ",
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "すべきだ",
                        &["するべきだ", "すべきです", "するべきです"],
                        "beki-da",
                        "。",
                        "[自分|じぶん]の[健康|けんこう]は[自分|じぶん]で[管理|かんり]",
                    ),
                    input,
                );
            });
        }

        // koto-da#2: 怖がらない [ことです]
        for form in [
            "ことです",
            "ことだ",
            "怖がらないことです",
            "こわがらないことです",
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "ことです",
                        &["ことだ"],
                        "koto-da",
                        "。",
                        "上手になりたいなら、失敗を[怖|こわ]がらない",
                    ),
                    input,
                );
            });
        }
        assert_eq!(shown_host("失敗を[怖|こわ]がらない"), "怖がらない");
        assert_eq!(
            shown_host_reading("失敗を[怖|こわ]がらない"),
            "こわがらない"
        );

        // Polarity near-miss: affirmative がる of the shown ない host.
        for form in ["怖がることです", "こわがることです"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(
                        input,
                        "ことです",
                        &["ことだ"],
                        "koto-da",
                        "。",
                        "上手になりたいなら、失敗を[怖|こわ]がらない",
                    ),
                    "polarity",
                    "ことです",
                    input,
                );
            });
        }
    }

    #[test]
    fn unit23_beki_dearu_written_forms() {
        // Plain present: べきである matches べきだ / べきです cards as Correct.
        for form in ["べきである", "守るべきである"] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "べきだ",
                        &["べきです"],
                        "beki-da",
                        "。",
                        "約束は守る",
                    ),
                    input,
                );
                assert_correct(
                    grade(
                        input,
                        "べきです",
                        &["べきだ"],
                        "beki-da",
                        "。",
                        "約束は守る",
                    ),
                    input,
                );
            });
        }
        // Past written form on the すべきだった card.
        for form in ["すべきであった", "するべきであった"] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "すべきだった",
                        &["するべきだった", "すべきでした", "するべきでした"],
                        "beki-da",
                        "。",
                        "もっと早く相談",
                    ),
                    input,
                );
            });
        }
        // Register mismatch: written である on a polite です card is still accepted
        // above when べきだ is an alt; without a plain alt, expect register feedback.
        each_prefix("べきである", |input| {
            assert_almost_naming(
                grade(input, "べきです", &[], "beki-da", "。", "約束は守る"),
                "register",
                "べきです",
                input,
            );
        });
        // Tense mismatch: present である on a past card.
        each_prefix("すべきである", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "すべきだった",
                    &["するべきだった"],
                    "beki-da",
                    "。",
                    "もっと早く相談",
                ),
                "tense",
                "すべきだった",
                input,
            );
        });
        each_prefix("すべきであった", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "すべきだ",
                    &["するべきだ"],
                    "beki-da",
                    "。",
                    "自分の健康は自分で管理",
                ),
                "tense",
                "すべきだ",
                input,
            );
        });
    }

    #[test]
    fn unit23_part2_seed_answers_correct_bare_and_emoji() {
        let cases: &[(&str, &str, &[&str], &str, &str)] = &[
            (
                "wake-niwa-ikanai",
                "わけにはいきません",
                &["わけにはいかない", "訳にはいきません", "訳にはいかない"],
                "。",
                "大切な約束なので、遅れる",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &["わけにはいきません"],
                "。",
                "約束を破る",
            ),
            (
                "ni-chigainai",
                "にちがいない",
                &["に違いない", "にちがいありません", "に違いありません"],
                "。",
                "鍵は部屋の中にある",
            ),
            (
                "ni-chigainai",
                "に違いありません",
                &["にちがいありません", "に違いない"],
                "。",
                "電気がついているから、彼は部屋にいる",
            ),
            (
                "mono-da",
                "ものだ",
                &["ものです", "もんだ"],
                "。",
                "約束は守る",
            ),
            ("mono-da", "ものです", &["ものだ"], "。", "人は変わる"),
            (
                "contrast-wake",
                "わけにはいきません",
                &["わけにはいかない"],
                "。まだ会議が終わっていません。",
                "今帰る",
            ),
            (
                "contrast-wake",
                "わけです",
                &["わけだ"],
                "。",
                "三時間しか寝ていないなら、眠い",
            ),
        ];
        for &(slug, primary, alt, after, before) in cases {
            each_prefix(primary, |input| {
                assert_correct(grade(input, primary, alt, slug, after, before), input);
            });
            for a in alt {
                each_prefix(a, |input| {
                    assert_correct(grade(input, primary, alt, slug, after, before), input);
                });
            }
        }
    }

    #[test]
    fn unit23_part2_formation_errors_incorrect_never_typo() {
        type Case = (
            &'static str,
            &'static str,
            &'static [&'static str],
            &'static str,
            &'static str,
            &'static str,
        );
        let cases: &[Case] = &[
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "約束を破る",
                "破ったわけにはいかない",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "帰りますわけにはいかない",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "帰ってわけにはいかない",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "わけはいかない",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいきません",
                &[],
                "。",
                "帰る",
                "わけはいきません",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいきませんでした",
                &[],
                "。",
                "帰る",
                "わけはいきませんでした",
            ),
            (
                "contrast-wake",
                "わけにはいきません",
                &["わけにはいかない"],
                "。まだ会議が終わっていません。",
                "今帰る",
                "わけはいきません",
            ),
            (
                "contrast-wake",
                "わけにはいきません",
                &["わけにはいかない"],
                "。まだ会議が終わっていません。",
                "今帰る",
                "わけはいきませんでした",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "学生",
                "学生だに違いない",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "静か",
                "静かだに違いない",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "静か",
                "静かなに違いない",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "学生",
                "学生のに違いない",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "来る",
                "来ますに違いない",
            ),
            ("mono-da", "ものだ", &[], "。", "約束は守る", "学生ものだ"),
            ("mono-da", "ものだ", &[], "。", "約束は守る", "静かものだ"),
            ("mono-da", "ものだ", &[], "。", "約束は守る", "静かだものだ"),
            (
                "mono-da",
                "ものだ",
                &[],
                "。",
                "約束は守る",
                "守りますものだ",
            ),
        ];
        for &(slug, primary, alt, after, before, form) in cases {
            each_prefix(form, |input| {
                let o = grade(input, primary, alt, slug, after, before);
                assert!(
                    matches!(o, GradeOutcome::Incorrect),
                    "{slug} {input} → {o:?}"
                );
            });
        }
    }

    #[test]
    fn unit23_part2_near_misses_name_the_target() {
        each_prefix("わけがない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけにはいかない",
                    &[],
                    "wake-niwa-ikanai",
                    "。",
                    "帰る",
                ),
                "synonym",
                "わけにはいかない",
                input,
            );
        });
        each_prefix("わけではない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけにはいかない",
                    &[],
                    "wake-niwa-ikanai",
                    "。",
                    "帰る",
                ),
                "synonym",
                "わけにはいかない",
                input,
            );
        });
        each_prefix("わけにいかない", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけにはいかない",
                    &[],
                    "wake-niwa-ikanai",
                    "。",
                    "帰る",
                ),
                "register",
                "わけにはいかない",
                input,
            );
        });
        each_prefix("はずだ", |input| {
            assert_almost_naming(
                grade(input, "に違いない", &[], "ni-chigainai", "。", "来る"),
                "synonym",
                "に違いない",
                input,
            );
        });
        each_prefix("べきだ", |input| {
            assert_almost_naming(
                grade(input, "ものだ", &[], "mono-da", "。", "約束は守る"),
                "synonym",
                "ものだ",
                input,
            );
        });
        each_prefix("ことだ", |input| {
            assert_almost_naming(
                grade(input, "ものだ", &[], "mono-da", "。", "約束は守る"),
                "synonym",
                "ものだ",
                input,
            );
        });
    }

    #[test]
    fn unit23_contrast_wake_uses_this_grader() {
        assert!(is_unit23_slug("contrast-wake"));
        each_prefix("わけがない", |input| {
            let o = grade(
                input,
                "わけにはいかない",
                &[],
                "contrast-wake",
                "。",
                "今帰る",
            );
            assert_almost_naming(o, "synonym", "わけにはいかない", input);
        });
        each_prefix("わけだ", |input| {
            let o = grade(
                input,
                "わけではない",
                &[],
                "contrast-wake",
                "。",
                "行きたくない",
            );
            assert_almost_naming(o, "synonym", "わけではない", input);
        });
    }

    #[test]
    fn unit23_part2_bare_and_emoji_grade_identically() {
        let probes: &[CardCase] = &[
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "わけにはいきません",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "わけがない",
            ),
            (
                "wake-niwa-ikanai",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "わけはいかない",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &["にちがいない"],
                "。",
                "来る",
                "はずだ",
            ),
            (
                "ni-chigainai",
                "に違いない",
                &[],
                "。",
                "学生",
                "学生だに違いない",
            ),
            ("mono-da", "ものだ", &[], "。", "守る", "べきだ"),
            ("mono-da", "ものだ", &[], "。", "守る", "学生ものだ"),
            (
                "contrast-wake",
                "わけにはいかない",
                &[],
                "。",
                "帰る",
                "わけがない",
            ),
        ];
        for &(slug, primary, alt, after, before, form) in probes {
            let bare = grade(form, primary, alt, slug, after, before);
            for p in ["🌸", "😀"] {
                let got = grade(&format!("{p}{form}"), primary, alt, slug, after, before);
                assert_eq!(got, bare, "{slug} {p}{form}");
            }
        }
    }

    #[test]
    fn unit23_part2_short_blank_host_and_cross_pattern_fixes() {
        // Unrelated hosts on short blanks → hard Incorrect (not AlmostRight).
        for form in [
            "帰るわけにはいかない",
            "🌸帰るわけにはいかない",
            "😀帰るわけにはいかない",
        ] {
            let o = grade(
                form,
                "わけにはいきません",
                &["わけにはいかない"],
                "wake-niwa-ikanai",
                "。",
                "大切な約束なので、遅れる",
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "unrelated host {form} → {o:?}"
            );
        }
        for form in [
            "食べるものだ",
            "🌸食べるものだ",
            "親切なものだ",
            "😀親切なものだ",
        ] {
            let o = grade(
                form,
                "ものだ",
                &["ものです", "もんだ"],
                "mono-da",
                "。",
                "約束は守る",
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "unrelated mono host {form} → {o:?}"
            );
        }

        // Cross-pattern: ending-only はずだ / べきだ / わけにはいかない must
        // validate against the shown host (not treat empty host as always OK).
        for form in ["はずだ", "🌸はずだ", "😀はずだ", "はずです"] {
            let o = grade(form, "に違いない", &[], "ni-chigainai", "。", "間違い");
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "間違い + {form} → {o:?}"
            );
        }
        for form in ["はずだ", "🌸はずだ", "😀はずです"] {
            let o = grade(
                form,
                "に違いない",
                &[],
                "ni-chigainai",
                "。",
                "彼が合格したのは毎日努力したから",
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "…から + {form} → {o:?}"
            );
        }
        for (before, form) in [
            ("子どものころ、よく川で泳いだ", "べきだ"),
            ("時間がたつのは早い", "べきだ"),
            ("彼は本当に親切な", "べきだ"),
            ("子どものころ、よく川で泳いだ", "ことだ"),
        ] {
            for p in ["", "🌸", "😀"] {
                let input = format!("{p}{form}");
                let o = grade(&input, "ものだ", &[], "mono-da", "。", before);
                assert!(
                    matches!(o, GradeOutcome::Incorrect),
                    "mono {before} + {input} → {o:?}"
                );
            }
        }
        for (before, form) in [
            ("三時間しか寝ていないなら、眠い", "わけにはいかない"),
            ("毎日練習しているから、上手な", "わけにはいかない"),
        ] {
            for p in ["", "🌸", "😀"] {
                let input = format!("{p}{form}");
                let o = grade(
                    &input,
                    "わけです",
                    &["わけだ"],
                    "contrast-wake",
                    "。",
                    before,
                );
                assert!(
                    matches!(o, GradeOutcome::Incorrect),
                    "contrast {before} + {input} → {o:?}"
                );
            }
        }

        // Past godan だ-verb retype (泳いだものだ) is Correct on nostalgia cards.
        each_prefix("泳いだものだ", |input| {
            assert_correct(
                grade(
                    input,
                    "ものだ",
                    &["ものです", "もんだ"],
                    "mono-da",
                    "。",
                    "子どものころ、よく川で泳いだ",
                ),
                input,
            );
        });
    }

    #[test]

    fn unit23_part2_na_adj_noun_no_and_verb_suffix_hosts() {
        let na_before = "[彼|かれ]は[本当|ほんとう]に[親切|しんせつ]な";
        assert_eq!(shown_host(na_before), "親切な");

        // P1: な-adj retype on mono-da[5] is Correct (and polite alt / casual).
        for form in [
            "親切なものだ",
            "🌸親切なものだ",
            "😀親切なものだ",
            "親切なものです",
            "🌸親切なものです",
            "😀親切なもんだ",
        ] {
            assert_correct(
                grade(
                    form,
                    "ものだ",
                    &["ものです", "もんだ"],
                    "mono-da",
                    "。",
                    na_before,
                ),
                form,
            );
        }
        // Unrelated な-adj host on mono-da[0] stays Incorrect.
        for form in ["親切なものだ", "🌸親切なものだ", "😀親切なものだ"] {
            let o = grade(
                form,
                "ものだ",
                &["ものです", "もんだ"],
                "mono-da",
                "。",
                "約束は守る",
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "unrelated な-adj {form} → {o:?}"
            );
        }

        // P2: noun+の + はずだ → AlmostRight(synonym); bare はずだ stays Incorrect.
        let noun_before = "それは[何|なに]かの[間違|まちが]い";
        assert_eq!(shown_host(noun_before), "間違い");
        for form in [
            "のはずだ",
            "🌸のはずだ",
            "😀のはずです",
            "間違いのはずだ",
            "🌸間違いのはずだ",
            "😀間違いのはずです",
        ] {
            assert_almost_naming(
                grade(form, "に違いない", &[], "ni-chigainai", "。", noun_before),
                "synonym",
                "に違いない",
                form,
            );
        }
        for form in [
            "はずだ",
            "🌸はずだ",
            "😀はずです",
            "間違いはずだ",
            "🌸間違いはずだ",
        ] {
            let o = grade(form, "に違いない", &[], "ni-chigainai", "。", noun_before);
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "missing の {form} → {o:?}"
            );
        }
        // ni-chigainai[5]: …努力したから — の cannot link after から.
        let kara_before = "彼が合格したのは毎日努力したから";
        for form in [
            "のはずだ",
            "🌸のはずだ",
            "😀のはずだ",
            "のはずです",
            "🌸のはずです",
            "😀のはずです",
        ] {
            let o = grade(
                form,
                "に違いありません",
                &["に違いない"],
                "ni-chigainai",
                "。",
                kara_before,
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "から + {form} → {o:?}"
            );
        }

        // P3: verb suffix of shown (今帰る → 帰る…) is Correct / register.
        let now_before = "[今|いま][帰|かえ]る";
        assert_eq!(shown_host(now_before), "今帰る");
        for form in [
            "帰るわけにはいかない",
            "🌸帰るわけにはいかない",
            "😀帰るわけにはいきません",
            "今帰るわけにはいかない",
            "🌸今帰るわけにはいきません",
        ] {
            let o = grade(
                form,
                "わけにはいきません",
                &["わけにはいかない"],
                "contrast-wake",
                "。まだ会議が終わっていません。",
                now_before,
            );
            let ok = matches!(o, GradeOutcome::Correct { .. })
                || matches!(
                    o,
                    GradeOutcome::AlmostRight { category, .. } if category == "register"
                );
            assert!(ok, "verb suffix {form} → {o:?}");
        }
        for form in ["食べるわけにはいかない", "🌸破るわけにはいかない"] {
            let o = grade(
                form,
                "わけにはいきません",
                &["わけにはいかない"],
                "contrast-wake",
                "。まだ会議が終わっていません。",
                now_before,
            );
            assert!(
                matches!(o, GradeOutcome::Incorrect),
                "unrelated verb {form} → {o:?}"
            );
        }
    }

    #[test]
    fn unit23_part2_review_6505778330_endings_and_taku_host() {
        // 5053670943: polite ものではないです / ものじゃないです are register, not Incorrect.
        for form in [
            "ものではないです",
            "ものじゃないです",
            "もんではないです",
            "もんじゃないです",
        ] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(
                        input,
                        "ものではない",
                        &["ものではありません", "ものじゃない", "ものじゃありません"],
                        "mono-da",
                        "。",
                        "そんなことは言う",
                    ),
                    "register",
                    "ものではない",
                    input,
                );
            });
        }

        // 5053670951: written ものである / spoken もんじゃない on matching cards.
        each_prefix("ものである", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ものだ",
                    &["ものです", "もんだ"],
                    "mono-da",
                    "。",
                    "約束は守る",
                ),
                "synonym",
                "ものだ",
                input,
            );
        });
        each_prefix("ものであった", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ものだ",
                    &["ものです", "もんだ"],
                    "mono-da",
                    "。",
                    "約束は守る",
                ),
                "tense",
                "ものだ",
                input,
            );
        });
        for form in ["もんじゃない", "もんではない"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(
                        input,
                        "ものではない",
                        &["ものではありません", "ものじゃない", "ものじゃありません"],
                        "mono-da",
                        "。",
                        "そんなことは言う",
                    ),
                    "synonym",
                    "ものではない",
                    input,
                );
            });
        }

        // 5053670948: polite ないです / なかったです.
        each_prefix("に違いないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "に違いない",
                    &["にちがいない"],
                    "ni-chigainai",
                    "。",
                    "この問題は彼女なら解ける",
                ),
                "register",
                "に違いない",
                input,
            );
        });
        each_prefix("に違いないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "に違いありません",
                    &["にちがいありません", "に違いない"],
                    "ni-chigainai",
                    "。",
                    "電気がついているから、彼は部屋にいる",
                ),
                "synonym",
                "に違いありません",
                input,
            );
        });
        each_prefix("に違いなかったです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "に違いない",
                    &["にちがいない"],
                    "ni-chigainai",
                    "。",
                    "この問題は彼女なら解ける",
                ),
                "tense",
                "に違いない",
                input,
            );
        });
        each_prefix("わけにはいかないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけにはいかない",
                    &["わけにはいきません"],
                    "wake-niwa-ikanai",
                    "。",
                    "約束を破る",
                ),
                "register",
                "わけにはいかない",
                input,
            );
        });
        each_prefix("わけにはいかないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけにはいきません",
                    &["わけにはいかない"],
                    "wake-niwa-ikanai",
                    "。",
                    "明日は大切な試験があるので、遅刻する",
                ),
                "synonym",
                "わけにはいきません",
                input,
            );
        });
        each_prefix("わけがないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけがない",
                    &[],
                    "contrast-wake",
                    "。",
                    "彼がわざと遅れる",
                ),
                "register",
                "わけがない",
                input,
            );
        });
        each_prefix("わけがないです", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "わけがありません",
                    &["わけがない", "わけない", "わけありません"],
                    "contrast-wake",
                    "。",
                    "彼がわざと遅れる",
                ),
                "synonym",
                "わけがありません",
                input,
            );
        });

        // 5053670955: retyped 〜たくない host on contrast-wake.
        assert_eq!(shown_host("[行|い]きたくない"), "行きたくない");
        for form in [
            "行きたくないわけではありません",
            "行きたくないわけではない",
            "いきたくないわけではありません",
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "わけではありません",
                        &["わけではない", "わけじゃない", "わけじゃありません"],
                        "contrast-wake",
                        "。忙しいだけです。",
                        "[行|い]きたくない",
                    ),
                    input,
                );
            });
        }
        each_prefix("食べたくないわけではありません", |input| {
            let o = grade(
                input,
                "わけではありません",
                &["わけではない", "わけじゃない", "わけじゃありません"],
                "contrast-wake",
                "。忙しいだけです。",
                "[行|い]きたくない",
            );
            assert_incorrect_not_typo(o, input);
        });
    }
}
