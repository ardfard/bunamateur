//! Unit 24 grading: quoting, naming and explaining
//! (〜という N / 〜ということだ / 〜というのは / 〜ように言う).
//!
//! Strictly gated on `is_unit24_slug(grammar_slug)` so Units 1–23 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `ends_with`
//! (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed answers share every
//! path: `unit24_grade_input` strips the decorative prefix once before step 0.
//!
//! The structural and near-miss hooks share one classifier (`classify`), so a form is
//! never both hard Incorrect and AlmostRight.
//!
//! # Design decisions
//! 1. **Host check.** Every input is split into `host + ending`. On short blanks the
//!    typed host must be empty, match the shown host, or retype the shown predicate
//!    (including a full clause such as 実った / 中止だ). Unrelated hosts are hard
//!    **Incorrect**. Near-misses use the same host check.
//! 2. **Formation** is hard **Incorrect**, never typo: ×のという / ×ますという /
//!    ×てという / ×だという on naming; ×ますということだ / ×学生ということだ /
//!    ×静かなということだ / ×のということだ / ×てということだ; ×のというのは /
//!    ×ますというのは / ×てというのは / ×なというのは / ×というの; ×のように /
//!    ×ますように / ×てように / ×てくださいように / past + ように言う /
//!    命令形 + ように / ×なくように.
//! 3. **Longest ending wins.** ということだ / というのは beat bare という, so naming
//!    cards never steal the other two patterns.
//! 4. **Register.** Casual っていう / ってこと / っていうのは / ってのは is
//!    AlmostRight[`register`] unless the card lists that form. だ ↔ である is Correct.
//! 5. **to-iu-koto-da** owns Correct on ということだ cards. Contrast そうだ / らしい
//!    hearsay and わけだ conclusion are AlmostRight when the host is grammatical.
//! 6. **to-iu-no-wa.** Bare は / とは is AlmostRight naming というのは when the host
//!    is grammatical.
//! 7. **you-ni-iu.** Dictionary / ない + ように + 言う / 頼む / 注意する / 伝える
//!    (plain, polite, past, passive). Register / tense / voice mismatches are
//!    AlmostRight. Direct と言う on an indirect blank is AlmostRight[`contrast`].
//!    Formal / written よう + speech (dropped に) is AlmostRight naming ように.
//! 8. Bare and emoji answers grade identically. Multibyte-safe throughout.
//! 9. **After-context.** `jp_after` gates ということ tails before か / ね, keeps
//!    content-clause だ on という N cards, and treats a following 話 / 知らせ as
//!    the noun of a short という blank.

use std::sync::OnceLock;

const UNIT24_SLUGS: &[&str] = &["to-iu-noun", "to-iu-koto-da", "to-iu-no-wa", "you-ni-iu"];

fn is_unit24_slug(slug: &str) -> bool {
    UNIT24_SLUGS.contains(&slug)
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

fn strip_last_char(s: &str) -> &str {
    match s.char_indices().next_back() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// Drop a sentence-final ね / よ so ということですね still splits as ということだ.
/// Keep か: というか and ということですか are different patterns, not particle variants.
fn strip_utt_particle(s: &str) -> &str {
    match last_char(s) {
        Some('ね' | 'よ') => strip_last_char(s),
        _ => s,
    }
}

fn plain_jp_context(s: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(s))
}

fn wanted_display(primary: &str, targets: &[String]) -> String {
    let stripped = crate::nlp::strip_ruby_text(primary);
    let p = stripped.trim();
    if p.is_empty() {
        targets.first().cloned().unwrap_or_default()
    } else {
        p.to_string()
    }
}

fn fold_host(s: &str) -> String {
    super::normalize_jp(s)
}

// ---------------------------------------------------------------------------
// Host kinds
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

const KANA_NA_TA: &[&str] = &["へた"];

const NA_STEMS_I: &[&str] = &[
    "きれい",
    "嫌い",
    "きらい",
    "ゆうめい",
    "ていねい",
    "しつれい",
];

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
    if s.ends_with("ます") || s.ends_with("ました") || s.ends_with("ません") {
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
    if s.ends_with("です") || s.ends_with("である") || s.ends_with("でした") {
        return Kind::Nominal;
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

/// Consume trailing okurigana. が is a particle in 運賃が上がる, but okurigana in 上がる
/// when a kanji sits immediately before it.
fn consume_okurigana(chars: &[(usize, char)], mut i: usize) -> usize {
    while i > 0 {
        let c = chars[i - 1].1;
        if !is_kana_char(c) {
            break;
        }
        if is_particle_boundary(c) {
            let ga_okurigana = c == 'が' && i >= 2 && is_cjk_char(chars[i - 2].1);
            if !ga_okurigana {
                break;
            }
        }
        i -= 1;
    }
    i
}

fn kanji_run_start(chars: &[(usize, char)], mut i: usize) -> usize {
    while i > 0 && is_cjk_char(chars[i - 1].1) {
        i -= 1;
    }
    i
}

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

fn trailing_nominal_copula<'a>(s: &'a str, copula: &str) -> Option<&'a str> {
    let stem = s.strip_suffix(copula)?;
    if stem.is_empty() {
        return Some(s);
    }
    let chars: Vec<(usize, char)> = stem.char_indices().collect();
    let last = chars[chars.len() - 1].1;
    if is_cjk_char(last) {
        let start = kanji_run_start(&chars, chars.len());
        return Some(&s[chars[start].0..]);
    }
    let mut i = chars.len();
    while i > 0 && is_kana_char(chars[i - 1].1) && !is_particle_boundary(chars[i - 1].1) {
        i -= 1;
    }
    let start = kanji_run_start(&chars, i);
    if start < chars.len() {
        Some(&s[chars[start].0..])
    } else {
        Some(s)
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
    for cop in ["である", "でした", "です", "だった"] {
        let peeled = if s.ends_with(cop) {
            trailing_nominal_copula(s, cop)
        } else {
            None
        };
        if let Some(h) = peeled {
            return h;
        }
    }
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let last = chars[chars.len() - 1].1;

    if is_cjk_char(last) {
        let start = kanji_run_start(&chars, chars.len());
        return &s[chars[start].0..];
    }

    if s.ends_with("くない") {
        let i = consume_okurigana(&chars, chars.len());
        let start = kanji_run_start(&chars, i);
        return if start < chars.len() {
            &s[chars[start].0..]
        } else {
            s
        };
    }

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
        let mut i = before.len();
        if i > 0 && is_kana_char(before[i - 1].1) {
            i -= 1;
        }
        i = consume_okurigana(&before, i);
        let start = kanji_run_start(&before, i);
        return if start < before.len() {
            &s[before[start].0..]
        } else {
            s
        };
    }

    if s.ends_with("する") || s.ends_with("した") {
        let cut = if s.ends_with("する") {
            s.len() - "する".len()
        } else {
            s.len() - "した".len()
        };
        return suru_host(s, cut);
    }

    if last == 'た' || (last == 'だ' && pred_kind(s) == Kind::Past) {
        let mut i = chars.len() - 1;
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

    if let ('だ', Kind::Nominal, Some(h)) = (last, pred_kind(s), trailing_nominal_copula(s, "だ"))
    {
        return h;
    }

    if last == 'な' {
        let na_i = chars.len() - 1;
        if na_i > 0 && is_cjk_char(chars[na_i - 1].1) {
            let start = kanji_run_start(&chars, na_i);
            return &s[chars[start].0..];
        }
        let i = consume_okurigana(&chars, na_i);
        return if i < chars.len() { &s[chars[i].0..] } else { s };
    }

    if "うくぐすつぬぶむる".contains(last) || s.ends_with("ます") || last == 'い' {
        let i = consume_okurigana(&chars, chars.len());
        let start = kanji_run_start(&chars, i);
        return if start < chars.len() {
            &s[chars[start].0..]
        } else {
            s
        };
    }

    s
}

/// Trailing quoted name in `「さくら」` / `「いただきます」`. Quotes themselves
/// are stripped later by `normalize_jp`, but the shown host should be the name.
fn trailing_quoted_name(s: &str) -> Option<&str> {
    let (open, close) = if s.ends_with('」') {
        ('「', '」')
    } else if s.ends_with('』') {
        ('『', '』')
    } else {
        return None;
    };
    let inner_end = s.len() - close.len_utf8();
    let before_close = &s[..inner_end];
    let open_at = before_close.rfind(open)?;
    let inner = &before_close[open_at + open.len_utf8()..];
    if inner.is_empty() { None } else { Some(inner) }
}

fn shown_host(raw_before: &str) -> String {
    let plain = crate::nlp::strip_ruby_text(raw_before);
    let trimmed = plain.trim_end_matches(|c: char| c.is_whitespace() || "、。，,".contains(c));
    if let Some(quoted) = trailing_quoted_name(trimmed) {
        return quoted.to_string();
    }
    let from_plain = trailing_predicate(trimmed).to_string();
    let folded = fold_host(trimmed);
    if folded.is_empty() || folded.as_str() == trimmed {
        return from_plain;
    }
    let from_folded = trailing_predicate(&folded).to_string();
    if from_plain.chars().count() > from_folded.chars().count()
        && (from_plain.ends_with(&from_folded) || from_folded.chars().count() <= 1)
    {
        return from_plain;
    }
    from_folded
}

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

fn shown_host_reading(raw_before: &str) -> String {
    if let Some(r) = trailing_ruby_host_reading(raw_before) {
        return r;
    }
    jp_reading(&shown_host(raw_before))
}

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

fn host_equiv(card_host: &str, user_host: &str) -> bool {
    card_host == user_host || readings_equal(card_host, user_host)
}

fn host_matches_shown(shown: &str, shown_reading: &str, user_host: &str) -> bool {
    if host_equiv(shown, user_host) {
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

fn retyped_shown_clause(raw_before: &str, user_host: &str) -> bool {
    if user_host.is_empty() {
        return false;
    }
    let plain = plain_jp_context(raw_before);
    let user = super::normalize_jp(user_host);
    !plain.is_empty() && (plain == user || plain.ends_with(&user))
}

// ---------------------------------------------------------------------------
// Endings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fam {
    ToIuNoun,
    ToIuKoto,
    ToIuNoWa,
    YouNiIu,
    DirectQuote,
    Hearsay,
    Wake,
    BareWa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Tail {
    polite: bool,
    past: bool,
    neg: bool,
    casual: bool,
    written: bool,
    /// Bare `ということ` / `ってこと` with no copula (used before か).
    bare: bool,
    /// `ということになる` / `ということになります` (it follows / it turns out).
    naru: bool,
}

const fn tl(polite: bool, past: bool, neg: bool, casual: bool, written: bool) -> Tail {
    Tail {
        polite,
        past,
        neg,
        casual,
        written,
        bare: false,
        naru: false,
    }
}

struct Ending {
    text: String,
    tail: Tail,
}

const KOTO_TAILS: &[(&str, Tail)] = &[
    ("だ", tl(false, false, false, false, false)),
    ("である", tl(false, false, false, false, true)),
    ("です", tl(true, false, false, false, false)),
    ("だった", tl(false, true, false, false, false)),
    ("であった", tl(false, true, false, false, true)),
    ("でした", tl(true, true, false, false, false)),
    ("ではない", tl(false, false, true, false, false)),
    ("じゃない", tl(false, false, true, false, false)),
    ("でない", tl(false, false, true, false, false)),
    ("ではありません", tl(true, false, true, false, false)),
    ("じゃありません", tl(true, false, true, false, false)),
    ("ではないです", tl(true, false, true, false, false)),
    ("じゃないです", tl(true, false, true, false, false)),
    ("ではなかった", tl(false, true, true, false, false)),
    ("じゃなかった", tl(false, true, true, false, false)),
    ("ではありませんでした", tl(true, true, true, false, false)),
    ("じゃありませんでした", tl(true, true, true, false, false)),
];

fn koto_endings() -> &'static [Ending] {
    static E: OnceLock<Vec<Ending>> = OnceLock::new();
    E.get_or_init(|| {
        let mut v = Vec::new();
        for &(t, tail) in KOTO_TAILS {
            v.push(Ending {
                text: format!("ということ{t}"),
                tail,
            });
            v.push(Ending {
                text: format!("ってこと{t}"),
                tail: Tail {
                    casual: true,
                    ..tail
                },
            });
            v.push(Ending {
                text: format!("っていうこと{t}"),
                tail: Tail {
                    casual: true,
                    ..tail
                },
            });
        }
        v.push(Ending {
            text: "ということになります".into(),
            tail: Tail {
                polite: true,
                naru: true,
                ..Tail::default()
            },
        });
        v.push(Ending {
            text: "ということになる".into(),
            tail: Tail {
                naru: true,
                ..Tail::default()
            },
        });
        // Bare copula-less forms: ということ / ってこと / っていうこと. Longer
        // だ/です endings still win via `split_koto`'s longest-suffix match.
        v.push(Ending {
            text: "ということ".into(),
            tail: Tail {
                bare: true,
                ..Tail::default()
            },
        });
        v.push(Ending {
            text: "ってこと".into(),
            tail: Tail {
                casual: true,
                bare: true,
                ..Tail::default()
            },
        });
        v.push(Ending {
            text: "っていうこと".into(),
            tail: Tail {
                casual: true,
                bare: true,
                ..Tail::default()
            },
        });
        v
    })
}

const NOWA_ENDINGS: &[(&str, bool)] = &[
    ("というのは", false),
    ("っていうのは", true),
    ("ってのは", true),
];

const NOWA_MISSING_WA: &[&str] = &["というの", "っていうの", "っての"];

fn split_koto(s: &str) -> Option<(&str, &'static Ending)> {
    koto_endings()
        .iter()
        .filter_map(|e| s.strip_suffix(e.text.as_str()).map(|h| (h, e)))
        .max_by_key(|(_, e)| e.text.len())
}

fn split_nowa(s: &str) -> Option<(&str, Tail)> {
    let mut best: Option<(&str, Tail, usize)> = None;
    for &(text, casual) in NOWA_ENDINGS {
        if let Some(h) = s.strip_suffix(text) {
            let len = text.len();
            if best.map(|(_, _, n)| len > n).unwrap_or(true) {
                best = Some((
                    h,
                    Tail {
                        casual,
                        ..Tail::default()
                    },
                    len,
                ));
            }
        }
    }
    best.map(|(h, t, _)| (h, t))
}

fn split_nowa_missing_wa(s: &str) -> Option<&str> {
    NOWA_MISSING_WA
        .iter()
        .filter_map(|t| s.strip_suffix(t).map(|h| (h, t.len())))
        .max_by_key(|(_, n)| *n)
        .map(|(h, _)| h)
}

/// Content nouns that take a clause + という rather than a naming noun.
const CONTENT_NOUNS: &[&str] = &[
    "話",
    "はなし",
    "噂",
    "うわさ",
    "ニュース",
    "知らせ",
    "しらせ",
    "こと",
    "意味",
    "いみ",
    "事実",
    "じじつ",
    "意見",
    "いけん",
    "報告",
    "ほうこく",
    "連絡",
    "れんらく",
    "情報",
    "じょうほう",
    "返事",
    "へんじ",
    "答え",
    "こたえ",
    "質問",
    "しつもん",
    "問題",
    "もんだい",
    "感じ",
    "かんじ",
    "印象",
    "いんしょう",
    "話だ",
    "噂だ",
];

fn is_content_noun(n: &str) -> bool {
    CONTENT_NOUNS
        .iter()
        .any(|c| n == *c || n.starts_with(c) || readings_equal(n, c))
}

fn split_iu_noun(s: &str) -> Option<(&str, bool, &str)> {
    if let Some((i, _)) = s
        .char_indices()
        .rev()
        .find(|(i, _)| s[*i..].starts_with("っていう"))
    {
        let host = &s[..i];
        let noun = &s[i + "っていう".len()..];
        return Some((host, true, noun));
    }
    if let Some((i, _)) = s
        .char_indices()
        .rev()
        .find(|(i, _)| s[*i..].starts_with("という"))
    {
        let host = &s[..i];
        let noun = &s[i + "という".len()..];
        return Some((host, false, noun));
    }
    None
}

// ---------------------------------------------------------------------------
// Speech verbs (ように言う / と言う)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speech {
    Iu,
    Tanomu,
    Chuui,
    Tsutaeru,
    Onegai,
    Meijiru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpeechForm {
    verb: Speech,
    polite: bool,
    past: bool,
    passive: bool,
    neg: bool,
}

const SPEECH_FORMS: &[(&str, SpeechForm)] = &[
    // 言う
    (
        "言う",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "いう",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "言います",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "いいます",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "言った",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "いった",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "言いました",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "いいました",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "言わない",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "いわない",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "言いません",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "いいません",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "言われる",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "いわれる",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "言われます",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "いわれます",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "言われた",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "いわれた",
        SpeechForm {
            verb: Speech::Iu,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "言われました",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "いわれました",
        SpeechForm {
            verb: Speech::Iu,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // 頼む
    (
        "頼む",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "たのむ",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "頼みます",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "たのみます",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "頼んだ",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "たのんだ",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "頼みました",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "たのみました",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "頼まれる",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "頼まれます",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "頼まれた",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "頼まれました",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // 注意する
    (
        "注意する",
        SpeechForm {
            verb: Speech::Chuui,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "ちゅういする",
        SpeechForm {
            verb: Speech::Chuui,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "注意します",
        SpeechForm {
            verb: Speech::Chuui,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "注意した",
        SpeechForm {
            verb: Speech::Chuui,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "注意しました",
        SpeechForm {
            verb: Speech::Chuui,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "注意される",
        SpeechForm {
            verb: Speech::Chuui,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "注意されます",
        SpeechForm {
            verb: Speech::Chuui,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "注意された",
        SpeechForm {
            verb: Speech::Chuui,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "注意されました",
        SpeechForm {
            verb: Speech::Chuui,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // 伝える
    (
        "伝える",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "つたえる",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "伝えます",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "つたえます",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "伝えた",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "つたえた",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "伝えました",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "伝えられる",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "伝えられます",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "伝えられた",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "伝えられました",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "つたえました",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "つたえられない",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: false,
            passive: true,
            neg: true,
        },
    ),
    (
        "つたえられなかった",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: true,
            passive: true,
            neg: true,
        },
    ),
    (
        "つたえられません",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: false,
            passive: true,
            neg: true,
        },
    ),
    (
        "つたえられませんでした",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: true,
            passive: true,
            neg: true,
        },
    ),
    (
        "つたえられる",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "つたえられます",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "つたえられた",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "つたえられました",
        SpeechForm {
            verb: Speech::Tsutaeru,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // 頼む kana passives
    (
        "たのまれる",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "たのまれます",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "たのまれた",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "たのまれました",
        SpeechForm {
            verb: Speech::Tanomu,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // お願いする
    (
        "お願いする",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "おねがいする",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "お願いします",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "おねがいします",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "お願いした",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "おねがいした",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "お願いしました",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "おねがいしました",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "お願いしない",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "お願いしません",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "お願いされる",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "お願いされます",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "お願いされた",
        SpeechForm {
            verb: Speech::Onegai,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "お願いされました",
        SpeechForm {
            verb: Speech::Onegai,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    // 命じる
    (
        "命じる",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "めいじる",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "命じます",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "めいじます",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: false,
            passive: false,
            neg: false,
        },
    ),
    (
        "命じた",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "めいじた",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "命じました",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "めいじました",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: true,
            passive: false,
            neg: false,
        },
    ),
    (
        "命じない",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "命じません",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: false,
            passive: false,
            neg: true,
        },
    ),
    (
        "命じられる",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "命じられます",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: false,
            passive: true,
            neg: false,
        },
    ),
    (
        "命じられた",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: false,
            past: true,
            passive: true,
            neg: false,
        },
    ),
    (
        "命じられました",
        SpeechForm {
            verb: Speech::Meijiru,
            polite: true,
            past: true,
            passive: true,
            neg: false,
        },
    ),
];

fn match_speech(s: &str) -> Option<SpeechForm> {
    SPEECH_FORMS
        .iter()
        .filter(|(t, _)| s == *t)
        .map(|(_, f)| *f)
        .next()
}

fn split_you_ni(s: &str) -> Option<(&str, &str)> {
    let (i, _) = s
        .char_indices()
        .rev()
        .find(|(i, _)| s[*i..].starts_with("ように"))?;
    Some((&s[..i], &s[i + "ように".len()..]))
}

/// Formal / written `Vよう言う` with に dropped. `ように` is preferred by the
/// caller; `のように` stays on the simile path.
fn split_you_dropped_ni(s: &str) -> Option<(&str, SpeechForm)> {
    if s.contains("ように") {
        return None;
    }
    let (i, _) = s
        .char_indices()
        .rev()
        .find(|(i, _)| s[*i..].starts_with("よう") && !s[*i..].starts_with("ように"))?;
    let rest = &s[i + "よう".len()..];
    let speech = match_speech(rest)?;
    Some((&s[..i], speech))
}

fn split_direct_quote(s: &str) -> Option<(&str, SpeechForm)> {
    let (i, _) = s
        .char_indices()
        .rev()
        .find(|(i, _)| s[*i..].starts_with('と'))?;
    let after = &s[i + 'と'.len_utf8()..];
    let form = match_speech(after)?;
    Some((&s[..i], form))
}

fn looks_imperative(h: &str) -> bool {
    if h.is_empty() {
        return false;
    }
    if h.ends_with("しろ")
        || h.ends_with("せよ")
        || h.ends_with("来い")
        || h.ends_with("こい")
        || h.ends_with('ろ')
    {
        return true;
    }
    matches!(
        last_char(h),
        Some('え' | 'け' | 'げ' | 'せ' | 'ね' | 'べ' | 'め' | 'れ')
    )
}

fn youni_host_formation_bad(h: &str) -> bool {
    if h.is_empty() {
        return false;
    }
    if h.ends_with("のように") || h.contains("のように") {
        return true;
    }
    if h.ends_with("ます")
        || h.ends_with("ました")
        || h.ends_with("ません")
        || h.ends_with("てください")
        || h.ends_with("でください")
        || h.ends_with('て')
        || h.ends_with('で')
        || h.ends_with("なく")
    {
        return true;
    }
    if pred_kind(h) == Kind::Past {
        return true;
    }
    looks_imperative(h)
}

fn youni_host_ok(h: &str) -> bool {
    matches!(pred_kind(h), Kind::Dict | Kind::Neg)
}

// ---------------------------------------------------------------------------
// Parse
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Parsed<'a> {
    host: &'a str,
    fam: Fam,
    tail: Tail,
    noun: &'a str,
    speech: Option<SpeechForm>,
    missing_wa: bool,
    /// `よう` + speech with に dropped.
    dropped_ni: bool,
}

fn parse(s: &str) -> Option<Parsed<'_>> {
    let core = strip_utt_particle(s);

    if let Some((host, e)) = split_koto(core) {
        return Some(Parsed {
            host,
            fam: Fam::ToIuKoto,
            tail: e.tail,
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    if let Some((host, tail)) = split_nowa(core) {
        return Some(Parsed {
            host,
            fam: Fam::ToIuNoWa,
            tail,
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    if let Some(host) = split_nowa_missing_wa(core) {
        return Some(Parsed {
            host,
            fam: Fam::ToIuNoWa,
            tail: Tail::default(),
            noun: "",
            speech: None,
            missing_wa: true,
            dropped_ni: false,
        });
    }

    if let (true, Some((host, rest))) = (core.contains("ように"), split_you_ni(core)) {
        if rest.is_empty() {
            return Some(Parsed {
                host,
                fam: Fam::YouNiIu,
                tail: Tail::default(),
                noun: "",
                speech: None,
                missing_wa: false,
                dropped_ni: false,
            });
        }
        if let Some(speech) = match_speech(rest) {
            return Some(Parsed {
                host,
                fam: Fam::YouNiIu,
                tail: Tail {
                    polite: speech.polite,
                    past: speech.past,
                    neg: speech.neg,
                    ..Tail::default()
                },
                noun: "",
                speech: Some(speech),
                missing_wa: false,
                dropped_ni: false,
            });
        }
        // ようにする / ようになる and other leftovers on you-ni-iu cards.
        return Some(Parsed {
            host,
            fam: Fam::YouNiIu,
            tail: Tail::default(),
            noun: rest,
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }

    if let Some((host, speech)) = split_you_dropped_ni(core) {
        return Some(Parsed {
            host,
            fam: Fam::YouNiIu,
            tail: Tail {
                polite: speech.polite,
                past: speech.past,
                neg: speech.neg,
                ..Tail::default()
            },
            noun: "",
            speech: Some(speech),
            missing_wa: false,
            dropped_ni: true,
        });
    }

    // `という` must beat DirectQuote: dictionary `いう` is a speech form, so
    // `さくらという` would otherwise parse as `さくら` + `と` + `いう`.
    if let Some((host, casual, noun)) = split_iu_noun(core) {
        return Some(Parsed {
            host,
            fam: Fam::ToIuNoun,
            tail: Tail {
                casual,
                ..Tail::default()
            },
            noun,
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }

    if let Some((host, speech)) = split_direct_quote(core) {
        return Some(Parsed {
            host,
            fam: Fam::DirectQuote,
            tail: Tail {
                polite: speech.polite,
                past: speech.past,
                neg: speech.neg,
                ..Tail::default()
            },
            noun: "",
            speech: Some(speech),
            missing_wa: false,
            dropped_ni: false,
        });
    }

    if let Some(host) = strip_hearsay(core) {
        return Some(Parsed {
            host: host.0,
            fam: Fam::Hearsay,
            tail: host.1,
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    if let Some((host, tail)) = strip_wake(core) {
        return Some(Parsed {
            host,
            fam: Fam::Wake,
            tail,
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    if let Some(host) = core.strip_suffix("とは") {
        return Some(Parsed {
            host,
            fam: Fam::BareWa,
            tail: Tail::default(),
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    if let Some(host) = core.strip_suffix('は') {
        return Some(Parsed {
            host,
            fam: Fam::BareWa,
            tail: Tail::default(),
            noun: "",
            speech: None,
            missing_wa: false,
            dropped_ni: false,
        });
    }
    None
}

fn strip_hearsay(s: &str) -> Option<(&str, Tail)> {
    const FORMS: &[(&str, Tail)] = &[
        ("そうではありません", tl(true, false, true, false, false)),
        ("そうじゃないです", tl(true, false, true, false, false)),
        ("らしいです", tl(true, false, false, false, false)),
        ("そうです", tl(true, false, false, false, false)),
        ("そうだ", tl(false, false, false, false, false)),
        ("らしい", tl(false, false, false, false, false)),
        ("そうだった", tl(false, true, false, false, false)),
        ("そうでした", tl(true, true, false, false, false)),
    ];
    FORMS
        .iter()
        .filter_map(|(t, tail)| s.strip_suffix(t).map(|h| (h, *tail, t.len())))
        .max_by_key(|(_, _, n)| *n)
        .map(|(h, tail, _)| (h, tail))
}

fn strip_wake(s: &str) -> Option<(&str, Tail)> {
    const FORMS: &[(&str, Tail)] = &[
        ("わけではありません", tl(true, false, true, false, false)),
        ("わけではない", tl(false, false, true, false, false)),
        ("わけです", tl(true, false, false, false, false)),
        ("わけだ", tl(false, false, false, false, false)),
        ("訳です", tl(true, false, false, false, false)),
        ("訳だ", tl(false, false, false, false, false)),
        ("わけだった", tl(false, true, false, false, false)),
        ("わけでした", tl(true, true, false, false, false)),
    ];
    FORMS
        .iter()
        .filter_map(|(t, tail)| s.strip_suffix(t).map(|h| (h, *tail, t.len())))
        .max_by_key(|(_, _, n)| *n)
        .map(|(h, tail, _)| (h, tail))
}

// ---------------------------------------------------------------------------
// Card
// ---------------------------------------------------------------------------

struct Card<'a> {
    short: bool,
    shown_host: String,
    shown_reading: String,
    listed_hosts: Vec<&'a str>,
    listed_speech: Vec<SpeechForm>,
    listed_tails: Vec<Tail>,
    card_noun: String,
    casual_listed: bool,
}

fn parse_target(t: &str) -> Option<Parsed<'_>> {
    parse(t)
}

fn build_card<'a>(
    targets: &'a [String],
    grammar_slug: &'a str,
    raw_before: &str,
) -> Option<Card<'a>> {
    if !is_unit24_slug(grammar_slug) {
        return None;
    }
    let mut listed_hosts = Vec::new();
    let mut listed_nouns: Vec<&str> = Vec::new();
    let mut listed_speech = Vec::new();
    let mut listed_tails = Vec::new();
    let mut any = false;
    let mut casual_listed = false;
    for t in targets {
        if let Some(p) = parse_target(t) {
            any = true;
            listed_hosts.push(p.host);
            listed_nouns.push(p.noun);
            listed_tails.push(p.tail);
            if p.tail.casual {
                casual_listed = true;
            }
            if let Some(sp) = p.speech {
                listed_speech.push(sp);
            }
        }
    }
    if !any && !targets.is_empty() {
        // Short-blank cards whose answer is the ending itself.
        any = true;
        for t in targets {
            listed_hosts.push("");
            listed_nouns.push("");
            if let Some(p) = parse(t) {
                listed_tails.push(p.tail);
                if let Some(sp) = p.speech {
                    listed_speech.push(sp);
                }
            }
        }
    }
    if !any {
        return None;
    }
    let short = listed_hosts.iter().all(|h| h.is_empty());
    let shown_host = shown_host(raw_before);
    let shown_reading = shown_host_reading(raw_before);
    let card_noun = listed_nouns
        .iter()
        .find(|n| !n.is_empty())
        .map(|n| (*n).to_string())
        .unwrap_or_default();
    Some(Card {
        short,
        shown_host,
        shown_reading,
        listed_hosts,
        listed_speech,
        listed_tails,
        card_noun,
        casual_listed,
    })
}

fn host_ok(card: &Card<'_>, user_host: &str, raw_before: &str) -> bool {
    if card.listed_hosts.iter().any(|h| host_equiv(h, user_host)) {
        return true;
    }
    if card.short && user_host.is_empty() {
        return true;
    }
    if card.short && !user_host.is_empty() {
        if host_matches_shown(&card.shown_host, &card.shown_reading, user_host) {
            return true;
        }
        if retyped_shown_clause(raw_before, user_host) {
            return true;
        }
    }
    false
}

fn effective_host<'a>(card: &'a Card<'_>, user_host: &'a str) -> &'a str {
    if user_host.is_empty() {
        card.shown_host.as_str()
    } else {
        user_host
    }
}

fn noun_copula_ok(h: &str) -> bool {
    h.ends_with('だ')
        || h.ends_with("です")
        || h.ends_with("である")
        || h.ends_with("だった")
        || h.ends_with("でした")
        || h.ends_with("であった")
}

fn host_needs_da_for_koto(h: &str) -> bool {
    if h.is_empty() {
        return false;
    }
    if noun_copula_ok(h) {
        return false;
    }
    matches!(pred_kind(h), Kind::Nominal | Kind::Other)
        && !matches!(
            pred_kind(h),
            Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj | Kind::Masu
        )
}

fn koto_host_ok(h: &str) -> bool {
    if h.is_empty() {
        return true;
    }
    match pred_kind(h) {
        Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj => true,
        Kind::Masu => false,
        Kind::Nominal | Kind::Other => noun_copula_ok(h),
    }
}

fn nowa_host_ok(h: &str) -> bool {
    if h.is_empty() {
        return true;
    }
    if h.ends_with('な') && !h.ends_with("ない") {
        return false;
    }
    !matches!(pred_kind(h), Kind::Masu) && !h.ends_with('て') && !h.ends_with('で')
}

/// `いただきます` ends in ます but is the shown word, not a polite verb host.
fn nowa_host_ok_for(card: &Card<'_>, host: &str) -> bool {
    if host_matches_shown(&card.shown_host, &card.shown_reading, host)
        || host_equiv(&card.shown_host, host)
    {
        if host.ends_with('な') && !host.ends_with("ない") {
            return false;
        }
        return !host.ends_with('て') && !host.ends_with('で');
    }
    nowa_host_ok(host)
}

fn iu_noun_naming(host: &str, noun: &str) -> bool {
    if is_content_noun(noun) {
        return false;
    }
    let stem = host
        .strip_suffix('だ')
        .or_else(|| host.strip_suffix("です"))
        .unwrap_or(host);
    matches!(pred_kind(stem), Kind::Nominal | Kind::Other) || pred_kind(host) == Kind::Nominal
}

fn after_plain(jp_after: &str) -> String {
    let after = plain_jp_context(jp_after);
    after
        .trim_start_matches(['、', '。', '，', ',', '・', '…', '.'])
        .to_string()
}

fn after_starts_with_ka(jp_after: &str) -> bool {
    after_plain(jp_after).starts_with('か')
}

fn after_starts_with_ne(jp_after: &str) -> bool {
    after_plain(jp_after).starts_with('ね')
}

/// Noun that という modifies: typed leftover, otherwise the start of `jp_after`.
fn iu_following_noun<'a>(p_noun: &'a str, after: &'a str) -> &'a str {
    if p_noun.is_empty() { after } else { p_noun }
}

fn listed_all_nonpolite(card: &Card<'_>) -> bool {
    !card.listed_tails.is_empty() && card.listed_tails.iter().all(|t| !t.polite)
}

/// Tails that cannot sit in front of after-context か / ね.
fn koto_tail_blocked_by_after(s: &str, jp_after: &str) -> bool {
    if after_starts_with_ka(jp_after) {
        if s.ends_with("ですね") || s.ends_with("である") {
            return true;
        }
        // Plain だ / だった (です is allowed: ということです).
        if s.ends_with('だ') || s.ends_with("だった") {
            return true;
        }
    }
    after_starts_with_ne(jp_after) && s.ends_with("である")
}

fn iu_noun_host_bad(host: &str, noun: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if host.ends_with('の') && !host.ends_with("もの") {
        return true;
    }
    if matches!(pred_kind(host), Kind::Masu) {
        return true;
    }
    if host.ends_with('て') || host.ends_with('で') {
        return true;
    }
    if iu_noun_naming(host, noun) && noun_copula_ok(host) {
        return true;
    }
    false
}

fn hearsay_host_ok(h: &str) -> bool {
    if h.is_empty() {
        return true;
    }
    match pred_kind(h) {
        Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj => true,
        Kind::Nominal | Kind::Other => noun_copula_ok(h),
        Kind::Masu => false,
    }
}

fn wake_host_ok(h: &str) -> bool {
    if h.is_empty() {
        return true;
    }
    match pred_kind(h) {
        Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj => true,
        Kind::Nominal | Kind::Other => {
            h.ends_with('の')
                || (h.ends_with('な') && !h.ends_with("ない"))
                || h.ends_with("である")
                || h.contains("という")
        }
        Kind::Masu => false,
    }
}

fn quote_host_ok(h: &str) -> bool {
    if h.is_empty() {
        return true;
    }
    matches!(
        pred_kind(h),
        Kind::Dict | Kind::Past | Kind::Neg | Kind::IAdj | Kind::Masu
    ) || noun_copula_ok(h)
        || looks_imperative(h)
}

fn nouns_match(card_noun: &str, user_noun: &str) -> bool {
    if card_noun.is_empty() {
        return user_noun.is_empty();
    }
    if user_noun.is_empty() {
        return false;
    }
    host_equiv(card_noun, user_noun)
}

fn tail_listed(card: &Card<'_>, tail: Tail) -> bool {
    card.listed_tails.iter().any(|t| {
        t.polite == tail.polite
            && t.past == tail.past
            && t.neg == tail.neg
            && t.casual == tail.casual
            && t.written == tail.written
            && t.bare == tail.bare
            && t.naru == tail.naru
    })
}

fn da_dearu_equiv(card: &Card<'_>, tail: Tail) -> bool {
    if tail.casual || tail.neg || tail.bare || tail.naru {
        return false;
    }
    card.listed_tails.iter().any(|t| {
        !t.casual
            && !t.naru
            && t.neg == tail.neg
            && t.past == tail.past
            && t.polite == tail.polite
            && t.written != tail.written
    })
}

fn speech_listed(card: &Card<'_>, sp: SpeechForm) -> bool {
    card.listed_speech.iter().any(|c| {
        c.verb == sp.verb
            && c.polite == sp.polite
            && c.past == sp.past
            && c.passive == sp.passive
            && c.neg == sp.neg
    })
}

fn speech_category(card: SpeechForm, user: SpeechForm) -> &'static str {
    if card.passive != user.passive {
        return "voice";
    }
    if card.past != user.past || card.neg != user.neg {
        return "tense";
    }
    if card.polite != user.polite {
        return "register";
    }
    "synonym"
}

fn koto_tail_category(card: Tail, user: Tail) -> &'static str {
    if card.neg != user.neg {
        return "polarity";
    }
    if card.past != user.past {
        return "tense";
    }
    if user.casual && !card.casual {
        return "register";
    }
    if card.polite != user.polite {
        return "register";
    }
    if user.naru != card.naru {
        return "synonym";
    }
    "synonym"
}

// ---------------------------------------------------------------------------
// Classifier
// ---------------------------------------------------------------------------

enum Verdict {
    Pass,
    Incorrect,
    Near(String, &'static str),
}

fn doubles_after_copula(s: &str, after: &str) -> bool {
    let after_copula = after.starts_with("です")
        || after.starts_with("でし")
        || (after.starts_with('だ') && !after.starts_with("だけ"));
    after_copula
        && ["です", "でした", "だ", "だった", "である"]
            .iter()
            .any(|t| s.ends_with(t))
}

fn classify(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    raw_before: &str,
    jp_after: &str,
) -> Verdict {
    let Some(card) = build_card(targets, grammar_slug, raw_before) else {
        return Verdict::Pass;
    };
    let wanted = wanted_display(primary, targets);
    let after = plain_jp_context(jp_after);

    if doubles_after_copula(s, &after) {
        return Verdict::Incorrect;
    }

    let Some(parsed) = parse(s) else {
        // Watched fragments that failed a clean split are still formation.
        if grammar_slug == "you-ni-iu"
            && (s.contains("ように") || s.contains("のように") || s.contains("よう"))
        {
            return Verdict::Incorrect;
        }
        if grammar_slug == "to-iu-noun" && (s.contains("という") || s.contains("っていう")) {
            return Verdict::Incorrect;
        }
        if grammar_slug == "to-iu-koto-da"
            && (s.contains("ということ") || s.contains("っていうこと") || s.contains("ってこと"))
        {
            return Verdict::Incorrect;
        }
        if grammar_slug == "to-iu-no-wa"
            && (s.contains("というの")
                || s.contains("っていうの")
                || s.contains("っての")
                || s.contains("というのは")
                || s.contains("っていうのは"))
        {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    if !host_ok(&card, parsed.host, raw_before) {
        return Verdict::Incorrect;
    }
    let host = effective_host(&card, parsed.host);
    let after = after_plain(jp_after);

    match grammar_slug {
        "to-iu-noun" => classify_iu_noun(&card, &parsed, host, &wanted, &after),
        "to-iu-koto-da" => classify_koto(&card, &parsed, host, &wanted, s, jp_after),
        "to-iu-no-wa" => classify_nowa(&card, &parsed, host, &wanted, s),
        "you-ni-iu" => classify_youni(&card, &parsed, host, &wanted),
        _ => Verdict::Pass,
    }
}

fn classify_iu_noun(
    card: &Card<'_>,
    p: &Parsed<'_>,
    host: &str,
    wanted: &str,
    after: &str,
) -> Verdict {
    if p.fam != Fam::ToIuNoun {
        return Verdict::Incorrect;
    }
    let noun = iu_following_noun(p.noun, after);
    if iu_noun_host_bad(host, noun) || iu_noun_host_bad(p.host, noun) {
        return Verdict::Incorrect;
    }
    if !nouns_match(&card.card_noun, p.noun) {
        return Verdict::Incorrect;
    }
    if p.tail.casual && !card.casual_listed {
        return Verdict::Near(
            format!("Almost! っていう is casual; this card wants → {wanted}"),
            "register",
        );
    }
    Verdict::Pass
}

fn classify_koto(
    card: &Card<'_>,
    p: &Parsed<'_>,
    host: &str,
    wanted: &str,
    typed: &str,
    jp_after: &str,
) -> Verdict {
    if koto_tail_blocked_by_after(typed, jp_after) {
        return Verdict::Incorrect;
    }
    match p.fam {
        Fam::ToIuKoto => {
            if matches!(pred_kind(host), Kind::Masu) || host.ends_with('の') || host.ends_with('て')
            {
                return Verdict::Incorrect;
            }
            if host.ends_with('な') && !host.ends_with("ない") && !noun_copula_ok(host) {
                return Verdict::Incorrect;
            }
            if host_needs_da_for_koto(host) || !koto_host_ok(host) {
                return Verdict::Incorrect;
            }
            if p.tail.naru && !tail_listed(card, p.tail) {
                return Verdict::Near(
                    format!(
                        "Almost! ということになる means it follows / it turns out; this card wants → {wanted}"
                    ),
                    "synonym",
                );
            }
            if p.tail.casual && !card.casual_listed && !tail_listed(card, p.tail) {
                return Verdict::Near(
                    format!("Almost! ってことだ is casual; this card wants → {wanted}"),
                    "register",
                );
            }
            if p.tail.polite && listed_all_nonpolite(card) {
                return Verdict::Near(
                    format!("Almost! Same ということだ pattern; this card wants → {wanted}"),
                    "register",
                );
            }
            if p.tail.bare {
                if after_starts_with_ka(jp_after) || tail_listed(card, p.tail) {
                    return Verdict::Pass;
                }
                return Verdict::Near(
                    format!("Almost! Same ということだ pattern; this card wants → {wanted}"),
                    "synonym",
                );
            }
            if da_dearu_equiv(card, p.tail) && !p.tail.casual {
                return Verdict::Pass;
            }
            if tail_listed(card, p.tail) {
                return Verdict::Pass;
            }
            if let Some(ct) = card.listed_tails.first() {
                let cat = koto_tail_category(*ct, p.tail);
                return Verdict::Near(
                    format!("Almost! Same ということだ pattern; this card wants → {wanted}"),
                    cat,
                );
            }
            Verdict::Pass
        }
        Fam::Hearsay => {
            if after_starts_with_ka(jp_after) {
                return Verdict::Incorrect;
            }
            if hearsay_host_ok(host) {
                return Verdict::Near(
                    format!("Almost! そうだ / らしい report hearsay; this card wants → {wanted}"),
                    "synonym",
                );
            }
            Verdict::Incorrect
        }
        Fam::Wake => {
            if after_starts_with_ka(jp_after) {
                return Verdict::Incorrect;
            }
            if wake_host_ok(host) {
                return Verdict::Near(
                    format!("Almost! わけだ draws a conclusion; this card wants → {wanted}"),
                    "synonym",
                );
            }
            // Short blank: user typed わけだ after a verb shown host.
            if card.short && p.host.is_empty() && wake_host_ok(&card.shown_host) {
                return Verdict::Near(
                    format!("Almost! わけだ draws a conclusion; this card wants → {wanted}"),
                    "synonym",
                );
            }
            Verdict::Incorrect
        }
        _ => Verdict::Incorrect,
    }
}

fn classify_nowa(
    card: &Card<'_>,
    p: &Parsed<'_>,
    host: &str,
    wanted: &str,
    typed: &str,
) -> Verdict {
    // Short `というのは` blanks: leftover definition after the ending is formation.
    if card.short
        && card.card_noun.is_empty()
        && (typed.contains("というのは")
            || typed.contains("っていうのは")
            || typed.contains("ってのは"))
        && split_nowa(strip_utt_particle(typed)).is_none()
        && split_nowa_missing_wa(strip_utt_particle(typed)).is_none()
    {
        return Verdict::Incorrect;
    }
    match p.fam {
        Fam::ToIuNoWa => {
            if p.missing_wa {
                return Verdict::Incorrect;
            }
            if host.ends_with('の') || host.ends_with('て') || host.ends_with('で') {
                return Verdict::Incorrect;
            }
            if host.ends_with('な') && !host.ends_with("ない") {
                return Verdict::Incorrect;
            }
            if !nowa_host_ok_for(card, host) {
                return Verdict::Incorrect;
            }
            if p.tail.casual && !card.casual_listed {
                return Verdict::Near(
                    format!(
                        "Almost! っていうのは / ってのは is casual; this card wants → {wanted}"
                    ),
                    "register",
                );
            }
            Verdict::Pass
        }
        Fam::BareWa => {
            if nowa_host_ok_for(card, host) {
                return Verdict::Near(
                    format!(
                        "Almost! A topic は / とは is not the definition; this card wants → {wanted}"
                    ),
                    "synonym",
                );
            }
            Verdict::Incorrect
        }
        _ => Verdict::Incorrect,
    }
}

fn classify_youni(card: &Card<'_>, p: &Parsed<'_>, host: &str, wanted: &str) -> Verdict {
    match p.fam {
        Fam::YouNiIu => {
            if p.host.contains("のように") || host.contains("のように") {
                return Verdict::Incorrect;
            }
            if youni_host_formation_bad(host) || youni_host_formation_bad(p.host) {
                return Verdict::Incorrect;
            }
            if !host.is_empty() && !youni_host_ok(host) {
                return Verdict::Incorrect;
            }
            let Some(sp) = p.speech else {
                return Verdict::Incorrect;
            };
            if p.dropped_ni {
                if p.host.ends_with('の') || host.ends_with('の') {
                    return Verdict::Incorrect;
                }
                return Verdict::Near(
                    format!("Almost! Formal よう言う drops に; this card wants → {wanted}"),
                    "register",
                );
            }
            if speech_listed(card, sp) {
                return Verdict::Pass;
            }
            if let Some(cs) = card.listed_speech.first().copied() {
                if cs.verb == sp.verb {
                    let cat = speech_category(cs, sp);
                    let msg = match cat {
                        "register" => format!(
                            "Almost! Right ように言う pattern, different politeness; this card wants → {wanted}"
                        ),
                        "tense" => format!(
                            "Almost! Right ように言う pattern, check the tense; this card wants → {wanted}"
                        ),
                        "voice" => format!(
                            "Almost! Right ように言う pattern, check active vs passive; this card wants → {wanted}"
                        ),
                        _ => format!("Almost! Same ように言う pattern; this card wants → {wanted}"),
                    };
                    return Verdict::Near(msg, cat);
                }
                return Verdict::Near(
                    format!(
                        "Almost! 頼む / お願いする / 注意する / 伝える / 命じる also report a request; this card wants → {wanted}"
                    ),
                    "synonym",
                );
            }
            Verdict::Pass
        }
        Fam::DirectQuote => {
            if quote_host_ok(host) {
                return Verdict::Near(
                    format!(
                        "Almost! Direct と言う quotes the words; an indirect request uses ように → {wanted}"
                    ),
                    "contrast",
                );
            }
            Verdict::Incorrect
        }
        _ => Verdict::Incorrect,
    }
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Correct-equivalent forms the exact target match misses: a decorative prefix,
/// だ ↔ である, a kana spelling of the card's host, and a retyped shown predicate.
pub(super) fn try_unit24_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
    jp_after: &str,
) -> Option<String> {
    if !is_unit24_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    if let Some(t) = targets.iter().find(|t| t.as_str() == s) {
        return Some(t.clone());
    }
    let parsed = parse(s)?;
    let card = build_card(targets, grammar_slug, jp_before)?;
    if !host_ok(&card, parsed.host, jp_before) {
        return None;
    }
    let host = effective_host(&card, parsed.host);
    let after = after_plain(jp_after);

    match grammar_slug {
        "to-iu-noun" => {
            if parsed.fam != Fam::ToIuNoun || (parsed.tail.casual && !card.casual_listed) {
                return None;
            }
            let noun = iu_following_noun(parsed.noun, &after);
            if iu_noun_host_bad(host, noun) {
                return None;
            }
            if !nouns_match(&card.card_noun, parsed.noun) {
                return None;
            }
            targets.first().cloned()
        }
        "to-iu-koto-da" => {
            if parsed.fam != Fam::ToIuKoto {
                return None;
            }
            if koto_tail_blocked_by_after(s, jp_after) {
                return None;
            }
            if parsed.tail.casual && !card.casual_listed {
                return None;
            }
            if parsed.tail.polite && listed_all_nonpolite(&card) {
                return None;
            }
            if !koto_host_ok(host) {
                return None;
            }
            if parsed.tail.bare {
                if after_starts_with_ka(jp_after) || tail_listed(&card, parsed.tail) {
                    return targets.first().cloned();
                }
                return None;
            }
            if tail_listed(&card, parsed.tail) || da_dearu_equiv(&card, parsed.tail) {
                return targets.first().cloned();
            }
            None
        }
        "to-iu-no-wa" => {
            if parsed.fam != Fam::ToIuNoWa || parsed.missing_wa {
                return None;
            }
            if parsed.tail.casual && !card.casual_listed {
                return None;
            }
            if !nowa_host_ok_for(&card, host) {
                return None;
            }
            targets.first().cloned()
        }
        "you-ni-iu" => {
            if parsed.fam != Fam::YouNiIu || parsed.dropped_ni {
                return None;
            }
            let sp = parsed.speech?;
            if youni_host_formation_bad(host) {
                return None;
            }
            if !host.is_empty() && !youni_host_ok(host) && !card.short {
                return None;
            }
            if speech_listed(&card, sp) {
                return targets.first().cloned();
            }
            None
        }
        _ => None,
    }
}

/// Unit 24 hard `Incorrect` formation / mix-up errors (before near-miss and confusable).
#[allow(clippy::too_many_arguments)]
pub(super) fn is_unit24_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> bool {
    if !is_unit24_slug(grammar_slug) {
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

/// Unit 24 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
#[allow(clippy::too_many_arguments)]
pub(super) fn try_unit24_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> Option<(String, &'static str)> {
    if !is_unit24_slug(grammar_slug) {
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

/// For Unit 24 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path. Other units unchanged.
pub(super) fn unit24_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit24_slug(grammar_slug) {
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
    fn unit24_slug_gate_blocks_other_units() {
        for slug in UNIT24_SLUGS {
            assert!(is_unit24_slug(slug));
        }
        for slug in ["koto-da", "you-ni-purpose", "to-itte-ita", "wake-da"] {
            assert!(!is_unit24_slug(slug));
            assert_eq!(
                unit24_grade_input("🌸ということだ".into(), slug),
                "🌸ということだ"
            );
            assert!(
                try_unit24_exact_correct(
                    "ということだ",
                    &["ということです".into()],
                    slug,
                    "上がる",
                    "。"
                )
                .is_none()
            );
        }
        assert_eq!(
            unit24_grade_input("🌸という人".into(), "to-iu-noun"),
            "という人"
        );
        assert_eq!(
            unit24_grade_input("😀ということだ".into(), "to-iu-koto-da"),
            "ということだ"
        );
    }

    #[test]
    fn unit24_koto_da_does_not_steal_unit23_koto_da() {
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
    }

    #[test]
    fn unit24_to_iu_noun_correct_and_register() {
        each_prefix("という人", |input| {
            assert_correct(
                grade(input, "という人", &[], "to-iu-noun", "です。", "田中"),
                input,
            );
        });
        each_prefix("田中という人", |input| {
            assert_correct(
                grade(input, "という人", &[], "to-iu-noun", "です。", "田中"),
                input,
            );
        });
        each_prefix("するという話", |input| {
            assert_correct(
                grade(input, "するという話", &[], "to-iu-noun", "。", "来年留学"),
                input,
            );
        });
        each_prefix("という話", |input| {
            assert_correct(
                grade(input, "という話", &[], "to-iu-noun", "。", "来年留学する"),
                input,
            );
        });
        each_prefix("っていう人", |input| {
            assert_almost_naming(
                grade(input, "という人", &[], "to-iu-noun", "です。", "田中"),
                "register",
                "という人",
                input,
            );
        });
        each_prefix("っていう人", |input| {
            assert_correct(
                grade(
                    input,
                    "という人",
                    &["っていう人"],
                    "to-iu-noun",
                    "です。",
                    "田中",
                ),
                input,
            );
        });
    }

    #[test]
    fn unit24_to_iu_noun_formation_incorrect() {
        for form in [
            "のという人",
            "ますという話",
            "てという話",
            "だという人",
            "という",
            "ということだ",
            "というのは",
        ] {
            each_prefix(form, |input| {
                let (primary, before) = if form.contains("話") {
                    ("という話", "留学する")
                } else {
                    ("という人", "田中")
                };
                assert_incorrect_not_typo(
                    grade(input, primary, &[], "to-iu-noun", "。", before),
                    input,
                );
            });
        }
        each_prefix("山田という人", |input| {
            assert_incorrect_not_typo(
                grade(input, "という人", &[], "to-iu-noun", "です。", "田中"),
                input,
            );
        });
        each_prefix("田中だという人", |input| {
            assert_incorrect_not_typo(
                grade(input, "という人", &[], "to-iu-noun", "です。", "田中"),
                input,
            );
        });
    }

    #[test]
    fn unit24_to_iu_koto_da_correct_variants() {
        for form in [
            "ということだ",
            "ということです",
            "ということだった",
            "ということでした",
            "ということである",
            "ということではない",
            "ということではありません",
        ] {
            each_prefix(form, |input| {
                let o = grade(
                    input,
                    "ということだ",
                    &["ということです", "ということである"],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                );
                if form == "ということだ" || form == "ということです" || form == "ということである"
                {
                    assert_correct(o, input);
                } else {
                    match o {
                        GradeOutcome::Correct { .. } | GradeOutcome::AlmostRight { .. } => {}
                        other => panic!("{input}: valid variant fell through: {other:?}"),
                    }
                }
            });
        }
        each_prefix("実ったということです", |input| {
            assert_correct(
                grade(
                    input,
                    "ということです",
                    &["ということだ"],
                    "to-iu-koto-da",
                    "。",
                    "努力が実った",
                ),
                input,
            );
        });
        each_prefix("ってことだ", |input| {
            assert_correct(
                grade(
                    input,
                    "ということだ",
                    &["ってことだ"],
                    "to-iu-koto-da",
                    "。",
                    "会議は中止だ",
                ),
                input,
            );
        });
        each_prefix("ってことだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということです",
                    &["ということだ"],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                ),
                "register",
                "ということです",
                input,
            );
        });
    }

    #[test]
    fn unit24_to_iu_koto_da_formation_and_contrast() {
        for (form, before) in [
            ("ますということだ", "上がります"),
            ("学生ということだ", "学生"),
            ("静かなということだ", "静か"),
            ("のということだ", "行くの"),
            ("てということだ", "行って"),
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "ということだ", &[], "to-iu-koto-da", "。", before),
                    input,
                );
            });
        }
        each_prefix("そうだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということだ",
                    &["ということです"],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                ),
                "synonym",
                "ということだ",
                input,
            );
        });
        each_prefix("らしい", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということだ",
                    &[],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                ),
                "synonym",
                "ということだ",
                input,
            );
        });
        each_prefix("わけだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということだ",
                    &[],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                ),
                "synonym",
                "ということだ",
                input,
            );
        });
        each_prefix("お金ということだ", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "ということだ",
                    &[],
                    "to-iu-koto-da",
                    "。",
                    "運賃が上がる",
                ),
                input,
            );
        });
    }

    #[test]
    fn unit24_to_iu_no_wa_correct_register_formation() {
        each_prefix("というのは", |input| {
            assert_correct(
                grade(input, "というのは", &[], "to-iu-no-wa", "…", "パソコン"),
                input,
            );
        });
        each_prefix("パソコンというのは", |input| {
            assert_correct(
                grade(input, "というのは", &[], "to-iu-no-wa", "…", "パソコン"),
                input,
            );
        });
        for form in ["っていうのは", "ってのは"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(input, "というのは", &[], "to-iu-no-wa", "…", "パソコン"),
                    "register",
                    "というのは",
                    input,
                );
            });
        }
        for form in [
            "のというのは",
            "ますというのは",
            "てというのは",
            "なというのは",
            "というの",
        ] {
            each_prefix(form, |input| {
                let before = if form.starts_with("な") {
                    "静か"
                } else if form.starts_with("ます") {
                    "読みます"
                } else if form.starts_with('て') {
                    "読んで"
                } else if form.starts_with('の') {
                    "学生の"
                } else {
                    "パソコン"
                };
                assert_incorrect_not_typo(
                    grade(input, "というのは", &[], "to-iu-no-wa", "…", before),
                    input,
                );
            });
        }
        for form in ["は", "とは"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(input, "というのは", &[], "to-iu-no-wa", "…", "パソコン"),
                    "synonym",
                    "というのは",
                    input,
                );
            });
        }
    }

    #[test]
    fn unit24_you_ni_iu_correct_near_and_formation() {
        for form in [
            "ように言う",
            "ように言います",
            "ように言った",
            "ように頼む",
            "ように注意する",
            "ように伝える",
            "ように言われる",
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(input, form, &[], "you-ni-iu", "。", "毎日練習する"),
                    input,
                );
                match grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する") {
                    GradeOutcome::Incorrect => {
                        panic!("{input}: valid ように言う variant fell through to Incorrect")
                    }
                    GradeOutcome::Correct { .. } | GradeOutcome::AlmostRight { .. } => {}
                }
            });
        }
        each_prefix("ないように言う", |input| {
            assert_correct(
                grade(
                    input,
                    "ないように言う",
                    &[],
                    "you-ni-iu",
                    "。",
                    "遅刻しない",
                ),
                input,
            );
        });
        each_prefix("練習するように言った", |input| {
            assert_correct(
                grade(input, "ように言った", &[], "you-ni-iu", "。", "練習する"),
                input,
            );
        });
        each_prefix("ように言います", |input| {
            assert_almost_naming(
                grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                "register",
                "ように言う",
                input,
            );
        });
        each_prefix("ように言った", |input| {
            assert_almost_naming(
                grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                "tense",
                "ように言う",
                input,
            );
        });
        each_prefix("ように言われる", |input| {
            assert_almost_naming(
                grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                "voice",
                "ように言う",
                input,
            );
        });
        each_prefix("すると言った", |input| {
            assert_almost_naming(
                grade(input, "ように言った", &[], "you-ni-iu", "。", "練習する"),
                "contrast",
                "ように言った",
                input,
            );
        });
        for form in [
            "のように言う",
            "ますように言う",
            "てように言う",
            "てくださいように言う",
            "したように言う",
            "しろように言う",
            "なくように言う",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                    input,
                );
            });
        }
        each_prefix("歩くように言う", |input| {
            assert_incorrect_not_typo(
                grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                input,
            );
        });
    }

    #[test]
    fn unit24_all_seed_answers_correct() {
        for slug in UNIT24_SLUGS {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("{slug} seeds"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                    each_prefix(form, |input| {
                        assert_correct(
                            grade(
                                input,
                                s.answer,
                                s.alt_answers,
                                slug,
                                s.jp_after,
                                s.jp_before,
                            ),
                            &format!("{input} on {} / {}", s.jp_before, slug),
                        );
                    });
                }
            }
        }
    }

    #[test]
    fn unit24_existing_to_iu_koto_da_seed_answers_correct() {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == "to-iu-koto-da")
            .expect("to-iu-koto-da seeds");
        for s in crate::seed_data_extra::sentences_for_grammar(g) {
            for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                each_prefix(form, |input| {
                    assert_correct(
                        grade(
                            input,
                            s.answer,
                            s.alt_answers,
                            "to-iu-koto-da",
                            s.jp_after,
                            s.jp_before,
                        ),
                        &format!("{input} on {}", s.jp_before),
                    );
                });
            }
        }
    }

    #[test]
    fn unit24_structural_and_near_miss_are_exclusive() {
        type Case = (
            &'static str,
            &'static str,
            &'static [&'static str],
            &'static str,
            &'static str,
            &'static str,
        );
        let cases: &[Case] = &[
            ("のという人", "という人", &[], "to-iu-noun", "。", "田中"),
            ("っていう人", "という人", &[], "to-iu-noun", "。", "田中"),
            (
                "ますということだ",
                "ということだ",
                &[],
                "to-iu-koto-da",
                "。",
                "上がる",
            ),
            (
                "そうだ",
                "ということだ",
                &[],
                "to-iu-koto-da",
                "。",
                "上がる",
            ),
            (
                "というの",
                "というのは",
                &[],
                "to-iu-no-wa",
                "…",
                "パソコン",
            ),
            (
                "ってのは",
                "というのは",
                &[],
                "to-iu-no-wa",
                "…",
                "パソコン",
            ),
            (
                "ますように言う",
                "ように言う",
                &[],
                "you-ni-iu",
                "。",
                "練習する",
            ),
            (
                "すると言った",
                "ように言った",
                &[],
                "you-ni-iu",
                "。",
                "練習する",
            ),
        ];
        for &(input, primary, alt, slug, after, before) in cases {
            let targets = {
                let mut t = vec![super::super::normalize_jp(primary)];
                for a in alt {
                    t.push(super::super::normalize_jp(a));
                }
                t
            };
            let n = super::super::normalize_jp(input);
            let structural =
                is_unit24_structural_error(&n, &targets, "", slug, after, before, primary);
            let near = try_unit24_near_miss(&n, &targets, "", slug, after, before, primary);
            assert!(
                !(structural && near.is_some()),
                "{input}: both Incorrect and AlmostRight"
            );
        }
    }

    #[test]
    fn unit24_shown_host_extracts_seed_predicates() {
        assert_eq!(shown_host("努力が実った"), "実った");
        assert_eq!(shown_host("運賃が上がる"), "上がる");
        assert_eq!(shown_host("会議は中止だ"), "中止だ");
        assert_eq!(shown_host("来ない"), "来ない");
        assert_eq!(shown_host("田中"), "田中");
        assert_eq!(pred_kind("下手"), Kind::Nominal);
        assert_eq!(pred_kind("中止だ"), Kind::Nominal);
        assert_ne!(pred_kind("へた"), Kind::Past);
    }

    #[test]
    fn unit24_short_iu_blank_rejects_extra_noun() {
        for form in [
            "ということだです",
            "という夢",
            "というのは人です",
            "というのは",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "という",
                        &["っていう"],
                        "to-iu-noun",
                        "[店|みせ]があります。",
                        "[駅|えき]の[前|まえ]に「さくら」",
                    ),
                    input,
                );
            });
        }
    }

    #[test]
    fn unit24_short_nowa_blank_bare_and_trailing() {
        each_prefix("というのは", |input| {
            assert_correct(
                grade(
                    input,
                    "というのは",
                    &["っていうのは"],
                    "to-iu-no-wa",
                    "、[豆|まめ]をまく[行事|ぎょうじ]です。",
                    "[節分|せつぶん]",
                ),
                input,
            );
        });
        each_prefix("というのは豆をまく行事です", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "というのは",
                    &["っていうのは"],
                    "to-iu-no-wa",
                    "、[豆|まめ]をまく[行事|ぎょうじ]です。",
                    "[節分|せつぶん]",
                ),
                input,
            );
        });
    }

    #[test]
    fn unit24_retyped_shown_hosts_and_quoted_nowa() {
        for (form, after, before) in [
            (
                "「さくら」という",
                "[店|みせ]があります。",
                "[駅|えき]の[前|まえ]に「さくら」",
            ),
            (
                "さくらという",
                "[店|みせ]があります。",
                "[駅|えき]の[前|まえ]に「さくら」",
            ),
            (
                "田中という",
                "[人|ひと]が、さっきこちらに[来|き]ました。",
                "[田中|たなか]",
            ),
            (
                "始まるという",
                "[知|し]らせが[届|とど]きました。",
                "[来月|らいげつ][試験|しけん]が[始|はじ]まる",
            ),
            (
                "医者だという",
                "[話|はなし]を、きのう[初|はじ]めて[聞|き]きました。",
                "[彼女|かのじょ]は[医者|いしゃ]だ",
            ),
        ] {
            each_prefix(form, |input| {
                assert_correct(
                    grade(input, "という", &["っていう"], "to-iu-noun", after, before),
                    input,
                );
            });
        }
        each_prefix("医者という", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "という",
                    &["っていう"],
                    "to-iu-noun",
                    "[話|はなし]を、きのう[初|はじ]めて[聞|き]きました。",
                    "[彼女|かのじょ]は[医者|いしゃ]だ",
                ),
                input,
            );
        });
        each_prefix("というのは", |input| {
            assert_correct(
                grade(
                    input,
                    "というのは",
                    &["っていうのは"],
                    "to-iu-no-wa",
                    "、[食事|しょくじ]の[前|まえ]のあいさつです。",
                    "「いただきます」",
                ),
                input,
            );
        });
        for form in ["「いただきます」というのは", "いただきますというのは"]
        {
            each_prefix(form, |input| {
                assert_correct(
                    grade(
                        input,
                        "というのは",
                        &["っていうのは"],
                        "to-iu-no-wa",
                        "、[食事|しょくじ]の[前|まえ]のあいさつです。",
                        "「いただきます」",
                    ),
                    input,
                );
            });
        }
        for form in ["とは", "「いただきます」とは"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(
                        input,
                        "というのは",
                        &["っていうのは"],
                        "to-iu-no-wa",
                        "、[食事|しょくじ]の[前|まえ]のあいさつです。",
                        "「いただきます」",
                    ),
                    "synonym",
                    "というのは",
                    input,
                );
            });
        }
        assert_eq!(shown_host("[駅|えき]の[前|まえ]に「さくら」"), "さくら");
        assert_eq!(shown_host("「いただきます」"), "いただきます");
        assert_eq!(shown_host("[彼女|かのじょ]は[医者|いしゃ]だ"), "医者だ");
    }

    #[test]
    fn unit24_koto_after_ka_ne_and_casual_register() {
        for form in ["ということですね", "ということである", "ということだ"] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ということです",
                        &["ということ", "ってこと"],
                        "to-iu-koto-da",
                        "か。",
                        "[連絡|れんらく]がないのは、[来|こ]ない",
                    ),
                    input,
                );
            });
        }
        each_prefix("ということです", |input| {
            assert_correct(
                grade(
                    input,
                    "ということです",
                    &["ということ", "ってこと"],
                    "to-iu-koto-da",
                    "か。",
                    "[連絡|れんらく]がないのは、[来|こ]ない",
                ),
                input,
            );
        });
        for form in ["ということ", "ってこと"] {
            each_prefix(form, |input| {
                let o = grade(
                    input,
                    "ということです",
                    &["ということ", "ってこと"],
                    "to-iu-koto-da",
                    "か。",
                    "[連絡|れんらく]がないのは、[来|こ]ない",
                );
                assert_correct(o, input);
            });
        }
        for form in ["そうだ", "わけだ"] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ということです",
                        &["ということだ"],
                        "to-iu-koto-da",
                        "か。",
                        "[連絡|れんらく]がないのは、[来|こ]ない",
                    ),
                    input,
                );
            });
        }
        each_prefix("ということである", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "ということだ",
                    &["ってことだ"],
                    "to-iu-koto-da",
                    "ね。",
                    "[時間|じかん]がないから[出発|しゅっぱつ]できない",
                ),
                input,
            );
        });
        for form in ["ということです", "ということですね"] {
            each_prefix(form, |input| {
                assert_almost_naming(
                    grade(
                        input,
                        "ということだ",
                        &["ってことだ"],
                        "to-iu-koto-da",
                        "ね。",
                        "[時間|じかん]がないから[出発|しゅっぱつ]できない",
                    ),
                    "register",
                    "ということだ",
                    input,
                );
            });
        }
    }

    #[test]
    fn unit24_formal_you_dropped_ni_is_almost_right() {
        for form in ["よう言った", "よう言う", "練習するよう言った"] {
            each_prefix(form, |input| {
                let primary = if form.contains("言う") && !form.contains("言った") {
                    "ように言う"
                } else {
                    "ように言った"
                };
                assert_almost_naming(
                    grade(input, primary, &[], "you-ni-iu", "。", "練習する"),
                    "register",
                    "ように",
                    input,
                );
            });
        }
        each_prefix("のように言う", |input| {
            assert_incorrect_not_typo(
                grade(input, "ように言う", &[], "you-ni-iu", "。", "練習する"),
                input,
            );
        });
    }

    #[test]
    fn unit24_longest_ending_beats_bare_iu() {
        let p = parse("ということだ").unwrap();
        assert_eq!(p.fam, Fam::ToIuKoto);
        let p = parse("というのは").unwrap();
        assert_eq!(p.fam, Fam::ToIuNoWa);
        let p = parse("という人").unwrap();
        assert_eq!(p.fam, Fam::ToIuNoun);
        assert_eq!(p.noun, "人");
        let p = parse("ってことだ").unwrap();
        assert_eq!(p.fam, Fam::ToIuKoto);
        assert!(p.tail.casual);
        let p = parse("ということ").unwrap();
        assert_eq!(p.fam, Fam::ToIuKoto);
        assert!(p.tail.bare);
        let p = parse("さくらという").unwrap();
        assert_eq!(p.fam, Fam::ToIuNoun);
        assert_eq!(p.host, "さくら");
        assert!(p.noun.is_empty());
        let p = parse("っていうことだ").unwrap();
        assert_eq!(p.fam, Fam::ToIuKoto);
        assert!(p.tail.casual);
    }

    #[test]
    fn unit24_review_ka_tteiu_koto_naru_and_speech() {
        each_prefix("というか", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "という",
                    &["っていう"],
                    "to-iu-noun",
                    "[店|みせ]があります。",
                    "[駅|えき]の[前|まえ]に「さくら」",
                ),
                input,
            );
        });
        each_prefix("ということですか", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "ということです",
                    &["ということだ"],
                    "to-iu-koto-da",
                    "。",
                    "ニュースによると、運賃が上がる",
                ),
                input,
            );
        });
        each_prefix("っていうことだ", |input| {
            assert_correct(
                grade(
                    input,
                    "ということだ",
                    &["ってことだ"],
                    "to-iu-koto-da",
                    "。",
                    "つまり、会議は中止だ",
                ),
                input,
            );
        });
        each_prefix("っていうことだ", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということです",
                    &["ということだ"],
                    "to-iu-koto-da",
                    "。",
                    "ニュースによると、運賃が上がる",
                ),
                "register",
                "ということです",
                input,
            );
        });
        each_prefix("ということになります", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということです",
                    &["ということだ"],
                    "to-iu-koto-da",
                    "。",
                    "ニュースによると、運賃が上がる",
                ),
                "synonym",
                "ということです",
                input,
            );
        });
        each_prefix("ようにお願いしました", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ように頼みました",
                    &["ようにたのみました"],
                    "you-ni-iu",
                    "。",
                    "レポートを出す",
                ),
                "synonym",
                "ように頼みました",
                input,
            );
        });
        each_prefix("ように命じました", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ように言いました",
                    &["ようにいいました"],
                    "you-ni-iu",
                    "。",
                    "宿題をする",
                ),
                "synonym",
                "ように言いました",
                input,
            );
        });
        each_prefix("ようにつたえました", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ように言いました",
                    &["ようにいいました"],
                    "you-ni-iu",
                    "。",
                    "宿題をする",
                ),
                "synonym",
                "ように言いました",
                input,
            );
        });
        each_prefix("ようにたのまれました", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ように言われました",
                    &["ようにいわれました"],
                    "you-ni-iu",
                    "。",
                    "遅れない",
                ),
                "synonym",
                "ように言われました",
                input,
            );
        });
        each_prefix("ということですね", |input| {
            assert_almost_naming(
                grade(
                    input,
                    "ということだ",
                    &["ってことだ"],
                    "to-iu-koto-da",
                    "。",
                    "つまり、会議は中止だ",
                ),
                "register",
                "ということだ",
                input,
            );
        });
    }
}
