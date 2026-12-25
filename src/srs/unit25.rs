//! Unit 25 Part 1 grading: degree, extent and emphasis
//! (〜ばかり nothing but / 〜がち / 〜っぽい / 〜だけでなく).
//!
//! Part 2 will extend `UNIT25_SLUGS` with `sae`, `ue-ni`, `ppanashi`,
//! `contrast-bakari-dake-shika`.
//!
//! Strictly gated on `is_unit25_slug(grammar_slug)` so Units 1–24 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` /
//! `ends_with` (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed
//! answers share every path: `unit25_grade_input` strips the decorative prefix once
//! before step 0.
//!
//! The structural and near-miss hooks share one classifier (`classify`), so a form
//! is never both hard Incorrect and AlmostRight.

const UNIT25_SLUGS: &[&str] = &["bakari", "gachi", "ppoi", "dake-de-naku"];

fn is_unit25_slug(slug: &str) -> bool {
    UNIT25_SLUGS.contains(&slug)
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

fn contrast_msg(wanted: &str) -> (String, &'static str) {
    (
        format!("Almost! Right idea, but this card wants {wanted}."),
        "contrast",
    )
}

fn card_is_casual(targets: &[String], primary: &str) -> bool {
    let blob = format!("{}{}", primary, targets.iter().cloned().collect::<String>());
    let lower = blob.to_lowercase();
    lower.contains("casual")
        || targets.iter().any(|t| {
            t.contains("ばっかり")
                || t.contains("じゃなく")
                || t.ends_with('だ') && !t.contains("です")
        })
}

fn hint_marks_casual(hint: &str) -> bool {
    let h = hint.to_lowercase();
    h.contains("casual") || h.contains("spoken") || h.contains("じゃ")
}

// ---------------------------------------------------------------------------
// Shared verdict
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    Pass,
    Incorrect,
    Near(String, &'static str),
}

fn classify(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
    jp_after: &str,
    hint: &str,
) -> Verdict {
    match grammar_slug {
        "bakari" => classify_bakari(s, primary, targets, jp_before, jp_after, hint),
        "gachi" => classify_gachi(s, primary, targets, jp_before, jp_after),
        "ppoi" => classify_ppoi(s, primary, targets, jp_before, jp_after),
        "dake-de-naku" => classify_dake_de_naku(s, primary, targets, jp_before, jp_after, hint),
        _ => Verdict::Pass,
    }
}

// ---------------------------------------------------------------------------
// bakari
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BakariKind {
    Bare,  // ばかり / ばっかり
    TeIru, // ばかりいる family
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BakariForm {
    kind: BakariKind,
    bakkari: bool,
    polite: bool,
    past: bool,
    te: bool, // ばかりいて
}

fn strip_bakari_host(s: &str) -> &str {
    // Prefer longest marker first.
    for marker in [
        "ばっかりいました",
        "ばかりいました",
        "ばっかりいます",
        "ばかりいます",
        "ばっかりいた",
        "ばかりいた",
        "ばっかりいる",
        "ばかりいる",
        "ばっかりいて",
        "ばかりいて",
        "ばっかり",
        "ばかり",
    ] {
        if let Some(i) = s.find(marker) {
            return &s[i..];
        }
    }
    s
}

fn parse_bakari_form(s: &str) -> Option<BakariForm> {
    let core = strip_bakari_host(s);
    let bakkari = core.starts_with("ばっかり");
    let rest = core
        .strip_prefix("ばっかり")
        .or_else(|| core.strip_prefix("ばかり"))?;
    if rest.is_empty() {
        return Some(BakariForm {
            kind: BakariKind::Bare,
            bakkari,
            polite: false,
            past: false,
            te: false,
        });
    }
    let (polite, past, te) = match rest {
        "いる" => (false, false, false),
        "います" => (true, false, false),
        "いた" => (false, true, false),
        "いました" => (true, true, false),
        "いて" => (false, false, true),
        _ => return None,
    };
    Some(BakariForm {
        kind: BakariKind::TeIru,
        bakkari,
        polite,
        past,
        te,
    })
}

fn bakari_formation_error(s: &str) -> bool {
    let core = strip_bakari_host(s);
    // ×Nのばかり
    if s.contains("のばかり") || s.contains("のばっかり") {
        return true;
    }
    // ×だばかり on noun host answers
    if s.contains("だばかり") || s.contains("だばっかり") {
        return true;
    }
    // ×V辞書形ばかりいる / ×ますばかりいる / ×ないばかりいる
    if core.starts_with("ばかりいる")
        || core.starts_with("ばっかりいる")
        || core.starts_with("ばかりいます")
        || core.starts_with("ばっかりいます")
        || core.starts_with("ばかりいた")
        || core.starts_with("ばっかりいた")
        || core.starts_with("ばかりいました")
        || core.starts_with("ばっかりいました")
    {
        // Host before marker in full typed answers
        if let Some(host) = s
            .split_once("ばかり")
            .or_else(|| s.split_once("ばっかり"))
            .map(|(h, _)| h)
        {
            if host.ends_with("ます")
                || host.ends_with("ない")
                || host.ends_with('う')
                || host.ends_with('く')
                || host.ends_with('ぐ')
                || host.ends_with('す')
                || host.ends_with('つ')
                || host.ends_with('ぬ')
                || host.ends_with('ぶ')
                || host.ends_with('む')
                || host.ends_with('る')
            {
                // Allow て-form hosts ending in て/で only
                if !(host.ends_with('て') || host.ends_with('で')) {
                    // Dictionary-looking ending without て/で → formation error when
                    // the typed host is non-empty and not a bare retype of ばかりいる.
                    if !host.is_empty() {
                        return true;
                    }
                }
            }
            // Explicit masu / nai / dict markers in common wrong answers
            if host.ends_with("ます") || host.ends_with("ない") {
                return true;
            }
        }
    }
    // Explicit wrong whole-blank answers
    for bad in [
        "のばかり",
        "のばっかり",
        "だばかり",
        "遊ぶばかりいる",
        "あそぶばかりいる",
        "遊びますばかりいる",
        "あそびますばかりいる",
        "遊ばないばかりいる",
        "あそばないばかりいる",
        "読むばかりいる",
        "よむばかりいる",
        "読みますばかりいる",
        "よみますばかりいる",
        "高いばかりいる",
        "たかいばかりいる",
        "言うばかりいます",
        "いうばかりいます",
        "言わないばかりいます",
        "いわないばかりいます",
    ] {
        if s == bad || s.ends_with(bad) {
            return true;
        }
    }
    // たばかり on a bakari (nothing-but) card when the answer itself is bare たばかり
    if s == "たばかり" || s == "たばっかり" || s.ends_with("たばかり") && !s.contains("てばかり")
    {
        // Only hard-fail if there is no て before ばかり (Vてばかり is OK)
        if !s.contains("てばかり") && !s.contains("でばかり") && !s.contains("てばっかり")
        {
            // Bare たばかり as the whole answer is the wrong grammar point
            if s == "たばかり" || s == "たばっかり" {
                return true;
            }
        }
    }
    false
}

fn classify_bakari(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    _jp_after: &str,
    hint: &str,
) -> Verdict {
    if bakari_formation_error(s) {
        return Verdict::Incorrect;
    }

    let _wanted = wanted_display(primary, targets);
    let casual_ok = card_is_casual(targets, primary) || hint_marks_casual(hint);

    // Contrast: だけ / しか on a ばかり card
    if (s == "だけ" || s.ends_with("だけ") && !s.contains("ばかり"))
        && !targets.iter().any(|t| t.contains("だけ"))
    {
        let before = plain_jp_context(jp_before);
        if before.is_empty()
            || before
                .chars()
                .next_back()
                .is_some_and(|c| is_kana_char(c) || is_cjk_char(c) || c == '」' || c == '』')
        {
            return Verdict::Near(contrast_msg("ばかり").0, "contrast");
        }
    }
    if (s == "しか" || s.ends_with("しか")) && !targets.iter().any(|t| t.contains("しか")) {
        return Verdict::Near(contrast_msg("ばかり").0, "contrast");
    }

    let Some(parsed) = parse_bakari_form(s) else {
        // Unrecognized bakari-ish attempt with ばかり → Incorrect if clearly malformed
        if s.contains("ばかり") || s.contains("ばっかり") {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    let target_forms: Vec<BakariForm> = targets
        .iter()
        .filter_map(|t| parse_bakari_form(t))
        .collect();
    if target_forms.is_empty() {
        return Verdict::Pass;
    }

    // Host retype: if user typed a longer host+form that parses to a listed form → Correct path
    // is handled by try_unit25_exact_correct; here only near/incorrect.

    if target_forms.iter().all(|t| t.kind != parsed.kind) {
        return Verdict::Incorrect;
    }

    // ばっかり register
    if parsed.bakkari && target_forms.iter().all(|t| !t.bakkari) {
        if casual_ok || targets.iter().any(|t| t.contains("ばっかり")) {
            // listed or casual card → exact path should accept; if not listed, Correct via
            // exact_correct when casual_ok. Near only when formal card.
            return Verdict::Near(register_msg(false).0, "register");
        }
        return Verdict::Near(register_msg(false).0, "register");
    }

    if parsed.kind == BakariKind::TeIru {
        if parsed.te {
            return Verdict::Pass;
        }
        if target_forms.iter().all(|t| t.past != parsed.past) {
            return Verdict::Near(tense_msg(!parsed.past).0, "tense");
        }
        if target_forms.iter().all(|t| t.polite != parsed.polite) {
            return Verdict::Near(register_msg(parsed.polite).0, "register");
        }
    }

    // Exact match already handled; if form matches a target equivalent, Pass for exact hook
    if target_forms.iter().any(|t| {
        t.kind == parsed.kind
            && t.polite == parsed.polite
            && t.past == parsed.past
            && t.bakkari == parsed.bakkari
            && t.te == parsed.te
    }) {
        return Verdict::Pass;
    }

    Verdict::Pass
}

// ---------------------------------------------------------------------------
// gachi
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GachiForm {
    polite: bool,
    past: bool,
    na: bool, // がちな
    no: bool, // がちの
    ni: bool, // がちに
}

fn strip_gachi_host(s: &str) -> &str {
    if let Some(i) = s.rfind("がち") {
        return &s[i..];
    }
    s
}

fn parse_gachi_form(s: &str) -> Option<GachiForm> {
    let core = strip_gachi_host(s);
    let rest = core.strip_prefix("がち")?;
    match rest {
        "" | "だ" => Some(GachiForm {
            polite: false,
            past: false,
            na: false,
            no: false,
            ni: false,
        }),
        "です" => Some(GachiForm {
            polite: true,
            past: false,
            na: false,
            no: false,
            ni: false,
        }),
        "だった" => Some(GachiForm {
            polite: false,
            past: true,
            na: false,
            no: false,
            ni: false,
        }),
        "でした" => Some(GachiForm {
            polite: true,
            past: true,
            na: false,
            no: false,
            ni: false,
        }),
        "な" => Some(GachiForm {
            polite: false,
            past: false,
            na: true,
            no: false,
            ni: false,
        }),
        "の" => Some(GachiForm {
            polite: false,
            past: false,
            na: false,
            no: true,
            ni: false,
        }),
        "に" => Some(GachiForm {
            polite: false,
            past: false,
            na: false,
            no: false,
            ni: true,
        }),
        _ => None,
    }
}

fn gachi_formation_error(s: &str) -> bool {
    if s.contains("のがち") || s.ends_with("がちい") || s.contains("がちい") {
        return true;
    }
    for bad in [
        "忘れるがち",
        "わすれるがち",
        "忘れてがち",
        "わすれてがち",
        "忘れたがち",
        "わすれたがち",
        "休むがち",
        "やすむがち",
        "病気のがち",
        "びょうきのがち",
        "がちい",
        "遅れがちい",
        "おくれがちい",
        "遅れるがち",
        "おくれるがち",
        "遅れたがち",
        "おくれたがち",
    ] {
        if s == bad || s.ends_with(bad) {
            return true;
        }
    }
    // Dictionary / て / た host before がち in a typed full form
    if let Some(host) = s.split_once("がち").map(|(h, _)| h) {
        if host.ends_with("る")
            || host.ends_with("く")
            || host.ends_with("す")
            || host.ends_with("む")
            || host.ends_with("う")
            || host.ends_with("ぐ")
            || host.ends_with("ぶ")
            || host.ends_with("つ")
            || host.ends_with("ぬ")
        {
            // masu-stem ends in い/え row — dictionary often ends る etc.
            // If host ends with て/で (て-form) → error
            if host.ends_with('て') || host.ends_with('で') {
                return true;
            }
            // た-form before がち
            if host.ends_with('た') || host.ends_with('だ') {
                return true;
            }
            // Heuristic: common dict-form leftovers ending in る after a kanji stem
            // are caught via explicit bad list; leave ambiguous hosts alone.
        }
        if host.ends_with("の") {
            return true;
        }
    }
    false
}

fn classify_gachi(
    s: &str,
    primary: &str,
    targets: &[String],
    _jp_before: &str,
    _jp_after: &str,
) -> Verdict {
    if gachi_formation_error(s) {
        return Verdict::Incorrect;
    }

    // やすい contrast
    if (s.contains("やす") || s.ends_with("やすい") || s.ends_with("やすいです"))
        && !targets.iter().any(|t| t.contains("やす"))
    {
        return Verdict::Near(contrast_msg("がち").0, "contrast");
    }

    let Some(parsed) = parse_gachi_form(s) else {
        if s.contains("がち") {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    let target_forms: Vec<GachiForm> = targets.iter().filter_map(|t| parse_gachi_form(t)).collect();
    if target_forms.is_empty() {
        // Target may be bare 忘れがち with empty tail — treat as がちだ family
        let _ = primary;
        return Verdict::Pass;
    }

    // がちの is never Incorrect
    if parsed.no {
        return Verdict::Pass;
    }

    if target_forms.iter().all(|t| t.past != parsed.past) && !parsed.na && !parsed.ni && !parsed.no
    {
        return Verdict::Near(tense_msg(!parsed.past).0, "tense");
    }
    if target_forms.iter().all(|t| t.polite != parsed.polite)
        && !parsed.na
        && !parsed.ni
        && !parsed.no
    {
        return Verdict::Near(register_msg(parsed.polite).0, "register");
    }

    Verdict::Pass
}

// ---------------------------------------------------------------------------
// ppoi
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PpoiForm {
    polite: bool,
    past: bool,
    neg: bool,
    ku: bool,   // っぽく
    kute: bool, // っぽくて
    sa: bool,   // っぽさ
}

fn strip_ppoi_host(s: &str) -> &str {
    if let Some(i) = s.rfind("っぽ") {
        return &s[i..];
    }
    s
}

fn parse_ppoi_form(s: &str) -> Option<PpoiForm> {
    let core = strip_ppoi_host(s);
    let rest = core.strip_prefix("っぽ")?;
    match rest {
        "い" => Some(PpoiForm {
            polite: false,
            past: false,
            neg: false,
            ku: false,
            kute: false,
            sa: false,
        }),
        "いです" => Some(PpoiForm {
            polite: true,
            past: false,
            neg: false,
            ku: false,
            kute: false,
            sa: false,
        }),
        "かった" => Some(PpoiForm {
            polite: false,
            past: true,
            neg: false,
            ku: false,
            kute: false,
            sa: false,
        }),
        "かったです" => Some(PpoiForm {
            polite: true,
            past: true,
            neg: false,
            ku: false,
            kute: false,
            sa: false,
        }),
        "くない" => Some(PpoiForm {
            polite: false,
            past: false,
            neg: true,
            ku: false,
            kute: false,
            sa: false,
        }),
        "くないです" => Some(PpoiForm {
            polite: true,
            past: false,
            neg: true,
            ku: false,
            kute: false,
            sa: false,
        }),
        "く" => Some(PpoiForm {
            polite: false,
            past: false,
            neg: false,
            ku: true,
            kute: false,
            sa: false,
        }),
        "くて" => Some(PpoiForm {
            polite: false,
            past: false,
            neg: false,
            ku: false,
            kute: true,
            sa: false,
        }),
        "さ" => Some(PpoiForm {
            polite: false,
            past: false,
            neg: false,
            ku: false,
            kute: false,
            sa: true,
        }),
        _ => None,
    }
}

fn ppoi_formation_error(s: &str) -> bool {
    if s.contains("のっぽい")
        || s.contains("っぽいだ")
        || s.contains("っぽいな")
        || s.contains("いっぽい") && !s.contains("っぽい")
    {
        // 白いっぽい / 安いっぽい
        if s.contains("いっぽい") {
            return true;
        }
    }
    for bad in [
        "子供のっぽい",
        "こどものっぽい",
        "怒るっぽい",
        "おこるっぽい",
        "忘れてっぽい",
        "わすれてっぽい",
        "忘れるっぽい",
        "わすれるっぽい",
        "安いっぽい",
        "やすいっぽい",
        "白いっぽい",
        "しろいっぽい",
        "っぽいだ",
        "子供っぽいだ",
        "こどもっぽいだ",
        "っぽいな",
        "子供っぽいな",
        "こどもっぽいな",
        "っぽいでした",
        "っぽいだった",
    ] {
        if s == bad || s.ends_with(bad) {
            return true;
        }
    }
    if let Some(host) = s.split_once("っぽ").map(|(h, _)| h) {
        if host.ends_with("の") {
            return true;
        }
        if host.ends_with('て') || host.ends_with('で') {
            return true;
        }
        // full い-adj before っぽい: …いっぽ
        if host.ends_with('い') {
            return true;
        }
        // dictionary verb before っぽい
        if host.ends_with('る')
            || host.ends_with('く')
            || host.ends_with('す')
            || host.ends_with('む')
            || host.ends_with('う')
        {
            // masu-stems can end with り/れ etc., not these dict endings usually —
            // 怒る→怒り so る leftover is error when host ends with る
            if host.ends_with('る') {
                return true;
            }
        }
    }
    false
}

fn classify_ppoi(
    s: &str,
    primary: &str,
    targets: &[String],
    _jp_before: &str,
    _jp_after: &str,
) -> Verdict {
    if ppoi_formation_error(s) {
        return Verdict::Incorrect;
    }

    // らしい / みたい contrast
    if (s.contains("らしい") || s.ends_with("らしい"))
        && !targets.iter().any(|t| t.contains("らしい"))
    {
        return Verdict::Near(contrast_msg("っぽい").0, "contrast");
    }
    if (s.contains("みたい") || s.ends_with("みたいだ") || s.ends_with("みたいです"))
        && !targets.iter().any(|t| t.contains("みたい"))
    {
        return Verdict::Near(contrast_msg("っぽい").0, "contrast");
    }

    let Some(parsed) = parse_ppoi_form(s) else {
        if s.contains("っぽ") {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };
    let _ = primary;

    let target_forms: Vec<PpoiForm> = targets.iter().filter_map(|t| parse_ppoi_form(t)).collect();
    if target_forms.is_empty() {
        return Verdict::Pass;
    }

    if parsed.ku || parsed.kute || parsed.sa {
        return Verdict::Pass;
    }

    if target_forms.iter().all(|t| t.neg != parsed.neg) {
        return Verdict::Pass; // polarity near-miss optional; leave Pass unless needed
    }
    if target_forms.iter().all(|t| t.past != parsed.past) {
        return Verdict::Near(tense_msg(!parsed.past).0, "tense");
    }
    if target_forms.iter().all(|t| t.polite != parsed.polite) {
        return Verdict::Near(register_msg(parsed.polite).0, "register");
    }

    Verdict::Pass
}

// ---------------------------------------------------------------------------
// dake-de-naku
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DakeDeNakuForm {
    bakari: bool, // ばかりでなく
    ja: bool,     // じゃなく
    ha: bool,     // では vs じゃ
    te: bool,     // …なくて
    dake_only: bool,
}

fn strip_ddn_host(s: &str) -> &str {
    for marker in [
        "ばかりでなくて",
        "ばかりではなくて",
        "ばかりでなく",
        "ばかりではなく",
        "だけじゃなくて",
        "だけじゃなく",
        "だけではなくて",
        "だけではなく",
        "だけでなくて",
        "だけでなく",
    ] {
        if let Some(i) = s.find(marker) {
            return &s[i..];
        }
    }
    if s == "だけ" || s.ends_with("だけ") {
        return "だけ";
    }
    s
}

fn parse_ddn_form(s: &str) -> Option<DakeDeNakuForm> {
    let core = strip_ddn_host(s);
    if core == "だけ" {
        return Some(DakeDeNakuForm {
            bakari: false,
            ja: false,
            ha: false,
            te: false,
            dake_only: true,
        });
    }
    let (bakari, rest) = if let Some(r) = core.strip_prefix("ばかりでなく") {
        (true, r)
    } else if let Some(r) = core.strip_prefix("ばかりではなく") {
        (true, r)
    } else if let Some(r) = core.strip_prefix("だけじゃなく") {
        return Some(DakeDeNakuForm {
            bakari: false,
            ja: true,
            ha: false,
            te: r.starts_with('て'),
            dake_only: false,
        });
    } else {
        let r = core
            .strip_prefix("だけではなく")
            .or_else(|| core.strip_prefix("だけでなく"))?;
        (false, r)
    };
    let te = rest == "て" || rest.starts_with('て');
    let ha = core.contains("ではなく") || core.contains("ばかりではなく");
    Some(DakeDeNakuForm {
        bakari,
        ja: false,
        ha,
        te,
        dake_only: false,
    })
}

fn ddn_formation_error(s: &str) -> bool {
    for bad in [
        "のだけでなく",
        "だだけでなく",
        "ますだけでなく",
        "てだけでなく",
        "静かだけでなく",
        "しずかだけでなく",
        "静かだだけでなく",
        "しずかだだけでなく",
        "だけでなくの",
        "英語のだけでなく",
        "えいごのだけでなく",
        "英語だだけでなく",
        "えいごだだけでなく",
        "話しますだけでなく",
        "はなしますだけでなく",
        "話してだけでなく",
        "はなしてだけでなく",
    ] {
        if s == bad || s.ends_with(bad) || s.starts_with(bad) {
            return true;
        }
    }
    if s.contains("のだけでなく")
        || s.contains("だだけでなく")
        || s.contains("ますだけでなく")
        || s.contains("だけでなくの")
    {
        return true;
    }
    // てだけでなく but not だけでなくて
    if s.contains("てだけでなく") && !s.contains("だけでなくて") {
        return true;
    }
    false
}

fn classify_dake_de_naku(
    s: &str,
    primary: &str,
    targets: &[String],
    _jp_before: &str,
    _jp_after: &str,
    hint: &str,
) -> Verdict {
    if ddn_formation_error(s) {
        return Verdict::Incorrect;
    }

    let casual_ok = card_is_casual(targets, primary) || hint_marks_casual(hint);

    let Some(parsed) = parse_ddn_form(s) else {
        if s.contains("だけ") {
            // bare だけ contrast
            if s == "だけ"
                || (s.ends_with("だけ") && !s.contains("でなく") && !s.contains("じゃなく"))
            {
                return Verdict::Near(contrast_msg("だけでなく").0, "contrast");
            }
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    if parsed.dake_only {
        return Verdict::Near(contrast_msg("だけでなく").0, "contrast");
    }

    if parsed.ja {
        if casual_ok || targets.iter().any(|t| t.contains("じゃなく")) {
            return Verdict::Pass;
        }
        return Verdict::Near(register_msg(false).0, "register");
    }

    // ばかりでなく — contrast/register cousin
    if parsed.bakari && targets.iter().all(|t| !t.contains("ばかり")) {
        return Verdict::Near(contrast_msg("だけでなく").0, "contrast");
    }

    let _ = parsed.ha;
    let _ = parsed.te;
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// Public hooks
// ---------------------------------------------------------------------------

/// Correct-equivalent forms: decorative prefix already stripped by `unit25_grade_input`;
/// host retypes of listed endings; casual ばっかり / だけじゃなく when the card allows.
pub(super) fn try_unit25_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
    jp_before: &str,
    jp_after: &str,
) -> Option<String> {
    if !is_unit25_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() {
        return None;
    }
    if let Some(t) = targets.iter().find(|t| t.as_str() == s) {
        return Some(t.clone());
    }

    // Formation errors must never become Correct via host-retype shortcuts.
    let formation_bad = match grammar_slug {
        "bakari" => bakari_formation_error(s),
        "gachi" => gachi_formation_error(s),
        "ppoi" => ppoi_formation_error(s),
        "dake-de-naku" => ddn_formation_error(s),
        _ => false,
    };
    if formation_bad {
        return None;
    }

    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);
    let _ = after;

    // Shown-host retype: user typed before+answer (exact combined form only).
    for t in targets {
        if !before.is_empty() {
            let combined = format!("{before}{t}");
            if s == combined {
                return Some(t.clone());
            }
        }
        // Ending-only match for longer typed answers that end with the target
        if s.ends_with(t.as_str()) && s != t.as_str() {
            let host_byte_len = s.len().checked_sub(t.len())?;
            if !s.is_char_boundary(host_byte_len) {
                continue;
            }
            let host = &s[..host_byte_len];
            if !host.is_empty()
                && matches!(
                    classify(s, t, targets, grammar_slug, jp_before, jp_after, ""),
                    Verdict::Pass
                )
            {
                return Some(t.clone());
            }
        }
    }

    match grammar_slug {
        "bakari" => {
            let parsed = parse_bakari_form(s)?;
            // Accept ばっかり as exact when any target lists ばっかり
            if parsed.bakkari
                && let Some(t) = targets.iter().find(|t| t.contains("ばっかり"))
            {
                return Some(t.clone());
            }
            // Accept register-equivalent forms matching a listed target shape
            for t in targets {
                if let Some(tf) = parse_bakari_form(t)
                    && tf.kind == parsed.kind
                    && tf.polite == parsed.polite
                    && tf.past == parsed.past
                    && tf.bakkari == parsed.bakkari
                    && tf.te == parsed.te
                {
                    return Some(t.clone());
                }
            }
            None
        }
        "gachi" => {
            let parsed = parse_gachi_form(s)?;
            for t in targets {
                if let Some(tf) = parse_gachi_form(t) {
                    if tf == parsed {
                        return Some(t.clone());
                    }
                    // がちの accepted as exact equivalent of がちな when target is がちな
                    if parsed.no && tf.na {
                        return Some(t.clone());
                    }
                    if parsed.na && tf.no {
                        return Some(t.clone());
                    }
                }
                // Bare がち == がちだ
                if (t == "がち" || t.ends_with("がち"))
                    && matches!(
                        (parsed.polite, parsed.past, parsed.na, parsed.no, parsed.ni),
                        (false, false, false, false, false)
                    )
                    && s.ends_with("がち")
                    && !s.ends_with("がちだ")
                    && !s.ends_with("がちです")
                    && s.ends_with(t.as_str())
                {
                    return Some(t.clone());
                }
            }
            None
        }
        "ppoi" => {
            let parsed = parse_ppoi_form(s)?;
            for t in targets {
                if let Some(tf) = parse_ppoi_form(t)
                    && tf == parsed
                {
                    return Some(t.clone());
                }
            }
            None
        }
        "dake-de-naku" => {
            let parsed = parse_ddn_form(s)?;
            if parsed.dake_only {
                return None;
            }
            for t in targets {
                if let Some(tf) = parse_ddn_form(t) {
                    if tf.dake_only {
                        continue;
                    }
                    // だけでなく ↔ だけではなく ↔ …て variants as Correct
                    if !parsed.ja && !tf.ja && !parsed.bakari && !tf.bakari {
                        return Some(t.clone());
                    }
                    if parsed == tf {
                        return Some(t.clone());
                    }
                }
            }
            // Always accept だけでなく ↔ だけではなく as Correct equivalents
            if !parsed.ja
                && !parsed.bakari
                && !parsed.dake_only
                && let Some(t) = targets.iter().find(|t| {
                    t.contains("だけでなく")
                        || t.contains("だけではなく")
                        || t.contains("だけでなくて")
                        || t.contains("だけではなくて")
                })
            {
                let tf = parse_ddn_form(t)?;
                if !tf.ja && !tf.bakari {
                    return Some(t.clone());
                }
            }
            if parsed.ja
                && let Some(t) = targets.iter().find(|t| t.contains("じゃなく"))
            {
                return Some(t.clone());
            }
            None
        }
        _ => None,
    }
}

/// Unit 25 hard `Incorrect` formation errors.
#[allow(clippy::too_many_arguments)]
pub(super) fn is_unit25_structural_error(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> bool {
    if !is_unit25_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || targets.iter().any(|t| t == s) {
        return false;
    }
    matches!(
        classify(s, primary, targets, grammar_slug, jp_before, jp_after, hint),
        Verdict::Incorrect
    )
}

/// Unit 25 grammatical near-misses (`AlmostRight`).
#[allow(clippy::too_many_arguments)]
pub(super) fn try_unit25_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> Option<(String, &'static str)> {
    if !is_unit25_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || targets.iter().any(|t| t == s) {
        return None;
    }
    match classify(s, primary, targets, grammar_slug, jp_before, jp_after, hint) {
        Verdict::Near(msg, cat) => Some((msg, cat)),
        Verdict::Incorrect | Verdict::Pass => None,
    }
}

/// For Unit 25 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path.
pub(super) fn unit25_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit25_slug(grammar_slug) {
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

    fn grade_hint(
        input: &str,
        primary: &str,
        alt: &[&str],
        slug: &str,
        after: &str,
        before: &str,
        hint: &str,
    ) -> GradeOutcome {
        grade_answer(input, primary, &alts(alt), hint, slug, after, before)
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

    fn assert_almost(o: GradeOutcome, cat: &str, ctx: &str) {
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, cat, "{ctx}: {hint}");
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
    fn unit25_slug_gate() {
        for slug in UNIT25_SLUGS {
            assert!(is_unit25_slug(slug));
        }
        for slug in ["ta-bakari", "dake", "yasui-nikui", "to-iu-noun"] {
            assert!(!is_unit25_slug(slug));
            assert_eq!(
                unit25_grade_input("🌸ばかりいる".into(), slug),
                "🌸ばかりいる"
            );
        }
        assert_eq!(
            unit25_grade_input("🌸ばかりいる".into(), "bakari"),
            "ばかりいる"
        );
        assert_eq!(unit25_grade_input("😀がちです".into(), "gachi"), "がちです");
    }

    #[test]
    fn bakari_correct_and_register() {
        each_prefix("ばかり", |input| {
            assert_correct(
                grade(
                    input,
                    "ばかり",
                    &[],
                    "bakari",
                    "食べてはいけません。",
                    "甘いもの",
                ),
                input,
            );
        });
        each_prefix("ばかりいる", |input| {
            assert_correct(
                grade(input, "ばかりいる", &[], "bakari", "。", "漫画を読んで"),
                input,
            );
        });
        each_prefix("ばかりいます", |input| {
            assert_almost(
                grade(input, "ばかりいる", &[], "bakari", "。", "漫画を読んで"),
                "register",
                input,
            );
        });
        each_prefix("ばっかり", |input| {
            assert_almost(
                grade(input, "ばかり", &[], "bakari", "食べている。", "ゲーム"),
                "register",
                input,
            );
        });
        each_prefix("ばっかり", |input| {
            assert_correct(
                grade_hint(
                    input,
                    "ばかり",
                    &["ばっかり"],
                    "bakari",
                    "だよ。",
                    "遊んで",
                    "casual",
                ),
                input,
            );
        });
    }

    #[test]
    fn bakari_formation_incorrect() {
        for form in [
            "のばかり",
            "遊ぶばかりいる",
            "遊びますばかりいる",
            "遊ばないばかりいる",
            "高いばかりいる",
            "読むばかりいる",
            "たばかり",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "ばかりいる", &[], "bakari", "。", "遊んで"),
                    input,
                );
            });
        }
    }

    #[test]
    fn bakari_contrast_dake() {
        each_prefix("だけ", |input| {
            assert_almost(
                grade(input, "ばかり", &[], "bakari", "食べている。", "甘いもの"),
                "contrast",
                input,
            );
        });
    }

    #[test]
    fn gachi_correct_and_near() {
        each_prefix("がちです", |input| {
            assert_correct(grade(input, "がちです", &[], "gachi", "。", "忘れ"), input);
        });
        each_prefix("がちだ", |input| {
            assert_almost(
                grade(input, "がちです", &[], "gachi", "。", "忘れ"),
                "register",
                input,
            );
        });
        each_prefix("がちだった", |input| {
            assert_almost(
                grade(input, "がちだ", &[], "gachi", "。", "病気"),
                "tense",
                input,
            );
        });
        each_prefix("やすい", |input| {
            assert_almost(
                grade(input, "がち", &["がちです"], "gachi", "です。", "忘れ"),
                "contrast",
                input,
            );
        });
        // がちの must NOT be hard Incorrect
        each_prefix("がちの", |input| {
            let o = grade(input, "がちな", &[], "gachi", "子供。", "病気");
            assert!(
                !matches!(o, GradeOutcome::Incorrect),
                "{input}: がちの must not be Incorrect, got {o:?}"
            );
        });
    }

    #[test]
    fn gachi_formation_incorrect() {
        for form in [
            "忘れるがち",
            "忘れてがち",
            "忘れたがち",
            "病気のがち",
            "がちい",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "がちです", &[], "gachi", "。", "忘れ"),
                    input,
                );
            });
        }
    }

    #[test]
    fn ppoi_correct_and_near() {
        each_prefix("っぽい", |input| {
            assert_correct(grade(input, "っぽい", &[], "ppoi", "。", "子供"), input);
        });
        each_prefix("っぽいです", |input| {
            assert_almost(
                grade(input, "っぽい", &[], "ppoi", "。", "子供"),
                "register",
                input,
            );
        });
        each_prefix("っぽかった", |input| {
            assert_almost(
                grade(input, "っぽい", &[], "ppoi", "。", "安"),
                "tense",
                input,
            );
        });
        each_prefix("らしい", |input| {
            assert_almost(
                grade(input, "っぽい", &[], "ppoi", "。", "子供"),
                "contrast",
                input,
            );
        });
    }

    #[test]
    fn ppoi_formation_incorrect() {
        for form in [
            "子供のっぽい",
            "怒るっぽい",
            "忘れてっぽい",
            "安いっぽい",
            "っぽいだ",
            "っぽいな",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(grade(input, "っぽい", &[], "ppoi", "。", "子供"), input);
            });
        }
    }

    #[test]
    fn dake_de_naku_correct_and_near() {
        each_prefix("だけでなく", |input| {
            assert_correct(
                grade(
                    input,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、日本語も話せます。",
                    "英語",
                ),
                input,
            );
        });
        each_prefix("だけではなく", |input| {
            assert_correct(
                grade(
                    input,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、日本語も話せます。",
                    "英語",
                ),
                input,
            );
        });
        each_prefix("だけじゃなく", |input| {
            assert_almost(
                grade(
                    input,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、優しいよ。",
                    "頭がいい",
                ),
                "register",
                input,
            );
        });
        each_prefix("だけじゃなく", |input| {
            assert_correct(
                grade_hint(
                    input,
                    "だけでなく",
                    &["だけじゃなく"],
                    "dake-de-naku",
                    "、優しいよ。",
                    "頭がいい",
                    "casual",
                ),
                input,
            );
        });
        each_prefix("だけ", |input| {
            assert_almost(
                grade(
                    input,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、日本語も。",
                    "英語",
                ),
                "contrast",
                input,
            );
        });
    }

    #[test]
    fn dake_de_naku_formation_incorrect() {
        for form in [
            "のだけでなく",
            "だだけでなく",
            "ますだけでなく",
            "てだけでなく",
            "静かだけでなく",
            "静かだだけでなく",
            "だけでなくの",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "だけでなく",
                        &[],
                        "dake-de-naku",
                        "、明るいです。",
                        "静かな",
                    ),
                    input,
                );
            });
        }
    }

    #[test]
    fn unit25_does_not_steal_other_units() {
        // ta-bakari card should not be graded by unit25
        each_prefix("ばかり", |input| {
            let o = grade(input, "ばかり", &[], "ta-bakari", "です。", "日本に来た");
            assert_correct(o, input);
        });
    }
}
