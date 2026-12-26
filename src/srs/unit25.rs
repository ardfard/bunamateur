//! Unit 25 grading: degree, extent and emphasis
//! (〜ばかり / 〜がち / 〜っぽい / 〜だけでなく / 〜さえ / 〜うえに /
//! 〜っぱなし / contrast-bakari-dake-shika).
//!
//! Strictly gated on `is_unit25_slug(grammar_slug)` so Units 1–24 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` /
//! `ends_with` (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed
//! answers share every path: `unit25_grade_input` strips the decorative prefix once
//! before step 0.
//!
//! The structural and near-miss hooks share one classifier (`classify`), so a form
//! is never both hard Incorrect and AlmostRight.

const UNIT25_SLUGS: &[&str] = &[
    "bakari",
    "gachi",
    "ppoi",
    "dake-de-naku",
    "sae",
    "ue-ni",
    "ppanashi",
    "contrast-bakari-dake-shika",
];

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

fn casual_variant_msg(casual: &str, wanted: &str) -> (String, &'static str) {
    (
        format!("Almost! {casual} is casual — this card wants {wanted}."),
        "register",
    )
}

fn neutral_on_casual_card_msg(neutral: &str, wanted: &str) -> (String, &'static str) {
    (
        format!("Almost! {neutral} is the neutral form — this card wants casual {wanted}."),
        "register",
    )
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
        "sae" => classify_sae(s, primary, targets, jp_before, jp_after),
        "ue-ni" => classify_ue_ni(s, primary, targets, jp_before, jp_after),
        "ppanashi" => classify_ppanashi(s, primary, targets, jp_before, jp_after),
        "contrast-bakari-dake-shika" => {
            classify_contrast_bakari_dake_shika(s, primary, targets, jp_before, jp_after)
        }
        _ => Verdict::Pass,
    }
}

// ---------------------------------------------------------------------------
// bakari
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BakariKind {
    Bare,   // ばかり / ばっかり
    TeIru,  // ばかりいる family
    Copula, // ばかりだ / ばかりです
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BakariForm {
    kind: BakariKind,
    bakkari: bool,
    polite: bool,
    past: bool,
    te: bool, // ばかりいて
}

const BAKARI_MARKERS: &[&str] = &[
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
];

fn bakari_marker_at(s: &str) -> Option<usize> {
    BAKARI_MARKERS.iter().find_map(|m| s.find(m))
}

fn strip_bakari_host(s: &str) -> &str {
    bakari_marker_at(s).map(|i| &s[i..]).unwrap_or(s)
}

fn bakari_typed_host(s: &str) -> &str {
    bakari_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

/// Ruby `[漢字|かな]` → kana reading; other characters kept.
fn ruby_reading_context(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            let rest = &s[i + 1..];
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
                        out.push_str(reading);
                        i += 1 + bar_rel + 1 + close_rel + 1;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    super::normalize_jp(&out)
}

fn host_suffix_match(host: &str, typed_host: &str) -> bool {
    !host.is_empty() && (host == typed_host || host.ends_with(typed_host))
}

/// Typed host is allowed only when empty or a suffix of shown `jp_before`
/// (kanji surface or ruby reading — kana retypes like わすれがち).
fn host_matches_before(typed_host: &str, jp_before: &str) -> bool {
    if typed_host.is_empty() {
        return true;
    }
    let before = plain_jp_context(jp_before);
    if host_suffix_match(&before, typed_host) {
        return true;
    }
    host_suffix_match(&ruby_reading_context(jp_before), typed_host)
}

fn after_plain_starts_with_desu(jp_after: &str) -> bool {
    plain_jp_context(jp_after).starts_with("です")
}

fn after_is_sentence_final(jp_after: &str) -> bool {
    let raw = crate::nlp::strip_ruby_text(jp_after);
    let t = raw.trim_start();
    t.is_empty()
        || t.starts_with('。')
        || t.starts_with('！')
        || t.starts_with('？')
        || t.starts_with('!')
        || t.starts_with('?')
        || t.starts_with('」')
        || t.starts_with('』')
        || t.starts_with('ね')
        || t.starts_with('よ')
        || t.starts_with('な')
        || t.starts_with('わ')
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
    if rest == "だ" || rest == "です" {
        return Some(BakariForm {
            kind: BakariKind::Copula,
            bakkari,
            polite: rest == "です",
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

fn bakari_has_particle_no_before_marker(s: &str) -> bool {
    // ×Nのばかり — but do not false-hit lexical …ものばかり (の is inside もの).
    for marker in ["ばっかり", "ばかり"] {
        if let Some(i) = s.find(marker) {
            let before = &s[..i];
            if before.ends_with('の') && !before.ends_with("もの") {
                return true;
            }
        }
    }
    false
}

fn bakari_formation_error(s: &str) -> bool {
    let core = strip_bakari_host(s);
    // ×Nのばかり (not …ものばかり)
    if bakari_has_particle_no_before_marker(s) {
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
    // Explicit wrong whole-blank answers.
    // Do not ends_with-match bare "のばかり" — …ものばかり ends with those chars.
    for bad in [
        "だばかり",
        "だばっかり",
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
    if s == "のばかり" || s == "のばっかり" {
        return true;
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

fn bakari_target_is_te_iru(targets: &[String]) -> bool {
    targets
        .iter()
        .any(|t| parse_bakari_form(t).is_some_and(|f| f.kind == BakariKind::TeIru))
}

/// True when `jp_before` (plain) ends in a verb て-form host (読んで / 遊んで / して).
fn bakari_before_is_te_form(before: &str) -> bool {
    before.ends_with("して")
        || before.ends_with("いて")
        || before.ends_with("って")
        || before.ends_with("んで")
        || before.ends_with("いで")
        || (before.ends_with('て')
            && before.chars().nth_back(1).is_some_and(|c| {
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
                        | 'ぜ'
                        | 'て'
                        | 'で'
                        | 'ね'
                        | 'べ'
                        | 'め'
                        | 'れ'
                        | 'っ'
                )
            }))
        || (before.ends_with('で')
            && before
                .chars()
                .nth_back(1)
                .is_some_and(|c| matches!(c, 'ん' | 'い')))
}

/// True when `jp_after` can follow a だ/です copula (sentence end / soft particles).
/// Rejects when another だ/です already follows, or a predicate begins.
fn bakari_after_allows_copula(after: &str) -> bool {
    let t = after.trim_start();
    if t.is_empty() {
        return true;
    }
    if t.starts_with("だ") || t.starts_with("です") {
        return false;
    }
    t.starts_with('。')
        || t.starts_with('！')
        || t.starts_with('？')
        || t.starts_with('!')
        || t.starts_with('?')
        || t.starts_with('」')
        || t.starts_with('』')
        || t.starts_with('ね')
        || t.starts_with('よ')
        || t.starts_with('な')
        || t.starts_with('わ')
}

/// Prefer a listed target form matching kind/polite/past; else a kind-matched
/// listed form; else a kind-appropriate default (formal or casual).
fn bakari_wanted_display(targets: &[String], parsed: &BakariForm, casual: bool) -> String {
    let match_full = |t: &String| {
        parse_bakari_form(t).is_some_and(|f| {
            f.bakkari == casual
                && f.kind == parsed.kind
                && f.polite == parsed.polite
                && f.past == parsed.past
                && f.te == parsed.te
        })
    };
    let match_kind = |t: &String| {
        parse_bakari_form(t).is_some_and(|f| f.bakkari == casual && f.kind == parsed.kind)
    };
    if let Some(t) = targets
        .iter()
        .find(|t| match_full(t))
        .or_else(|| targets.iter().find(|t| match_kind(t)))
    {
        return t.clone();
    }
    match (casual, parsed.kind, parsed.polite, parsed.past) {
        (false, BakariKind::TeIru, true, true) => "ばかりいました".into(),
        (false, BakariKind::TeIru, true, false) => "ばかりいます".into(),
        (false, BakariKind::TeIru, false, true) => "ばかりいた".into(),
        (false, BakariKind::TeIru, false, false) => "ばかりいる".into(),
        (true, BakariKind::TeIru, true, true) => "ばっかりいました".into(),
        (true, BakariKind::TeIru, true, false) => "ばっかりいます".into(),
        (true, BakariKind::TeIru, false, true) => "ばっかりいた".into(),
        (true, BakariKind::TeIru, false, false) => "ばっかりいる".into(),
        (false, _, _, _) => "ばかり".into(),
        (true, _, _, _) => "ばっかり".into(),
    }
}

fn classify_bakari(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
    hint: &str,
) -> Verdict {
    if bakari_formation_error(s) {
        return Verdict::Incorrect;
    }

    // Wrong retyped host → hard Incorrect (P0-1).
    if parse_bakari_form(s).is_some() && !host_matches_before(bakari_typed_host(s), jp_before) {
        return Verdict::Incorrect;
    }

    let _wanted = wanted_display(primary, targets);
    let _casual_ok = card_is_casual(targets, primary) || hint_marks_casual(hint);
    let te_iru_final = bakari_target_is_te_iru(targets) && after_is_sentence_final(jp_after);

    // Contrast: だけ — never AlmostRight on sentence-final Vて + ばかりいる cards.
    if (s == "だけ" || (s.ends_with("だけ") && !s.contains("ばかり")))
        && !targets.iter().any(|t| t.contains("だけ"))
    {
        if te_iru_final {
            return Verdict::Incorrect;
        }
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
    // しか: only AlmostRight with a negative; never on Vてばかりいる finals; never affirmative.
    if (s == "しか" || s.ends_with("しか")) && !targets.iter().any(|t| t.contains("しか")) {
        if te_iru_final {
            return Verdict::Incorrect;
        }
        let has_neg = s.contains("ない") || s.contains("ません") || s.contains("ぬ");
        if !has_neg {
            return Verdict::Incorrect;
        }
        return Verdict::Near(contrast_msg("ばかり").0, "contrast");
    }

    let Some(parsed) = parse_bakari_form(s) else {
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

    // ばかりだ / ばかりです: near-miss only when the shown host is a て-form and
    // jp_after can follow だ/です (sentence end / ね / よ…). Noun cards followed by
    // a predicate (甘いもの ____ 食べて…) are hard Incorrect.
    if parsed.kind == BakariKind::Copula {
        let after = plain_jp_context(jp_after);
        if after.starts_with("だ") || after.starts_with("です") {
            return Verdict::Incorrect;
        }
        let before = plain_jp_context(jp_before);
        if bakari_before_is_te_form(&before) && bakari_after_allows_copula(&after) {
            if target_forms.iter().any(|t| t.kind == BakariKind::TeIru) {
                return Verdict::Near(contrast_msg("ばかりいる").0, "contrast");
            }
            return Verdict::Near(contrast_msg("ばかり").0, "contrast");
        }
        return Verdict::Incorrect;
    }

    if target_forms.iter().all(|t| t.kind != parsed.kind) {
        return Verdict::Incorrect;
    }

    // ばっかり → formal ばかり card: register near-miss (not a ます/です hint).
    // Prefer the card's actual listed form (ばかりいます when polite).
    if parsed.bakkari && target_forms.iter().all(|t| !t.bakkari) {
        let wanted = bakari_wanted_display(targets, &parsed, false);
        return Verdict::Near(casual_variant_msg("ばっかり", &wanted).0, "register");
    }
    // Neutral ばかり on a ばっかり casual card: register near-miss (P2-4)
    if !parsed.bakkari && target_forms.iter().all(|t| t.bakkari) {
        let wanted = bakari_wanted_display(targets, &parsed, true);
        return Verdict::Near(neutral_on_casual_card_msg("ばかり", &wanted).0, "register");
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
    /// True for bare だ after がち (`がちだ` / `がちだった`).
    has_da: bool,
    polite: bool,
    past: bool,
    na: bool, // がちな
    no: bool, // がちの
    ni: bool, // がちに
}

const GACHI_MARKERS: &[&str] = &[
    "がちでした",
    "がちだった",
    "がちです",
    "がちだ",
    "がちな",
    "がちの",
    "がちに",
    "がち",
];

fn gachi_marker_at(s: &str) -> Option<usize> {
    GACHI_MARKERS.iter().find_map(|m| s.find(m))
}

fn strip_gachi_host(s: &str) -> &str {
    gachi_marker_at(s).map(|i| &s[i..]).unwrap_or(s)
}

fn gachi_typed_host(s: &str) -> &str {
    gachi_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

fn parse_gachi_form(s: &str) -> Option<GachiForm> {
    let core = strip_gachi_host(s);
    let rest = core.strip_prefix("がち")?;
    match rest {
        "" => Some(GachiForm {
            has_da: false,
            polite: false,
            past: false,
            na: false,
            no: false,
            ni: false,
        }),
        "だ" => Some(GachiForm {
            has_da: true,
            polite: false,
            past: false,
            na: false,
            no: false,
            ni: false,
        }),
        "です" => Some(GachiForm {
            has_da: false,
            polite: true,
            past: false,
            na: false,
            no: false,
            ni: false,
        }),
        "だった" => Some(GachiForm {
            has_da: true,
            polite: false,
            past: true,
            na: false,
            no: false,
            ni: false,
        }),
        "でした" => Some(GachiForm {
            has_da: false,
            polite: true,
            past: true,
            na: false,
            no: false,
            ni: false,
        }),
        "な" => Some(GachiForm {
            has_da: false,
            polite: false,
            past: false,
            na: true,
            no: false,
            ni: false,
        }),
        "の" => Some(GachiForm {
            has_da: false,
            polite: false,
            past: false,
            na: false,
            no: true,
            ni: false,
        }),
        "に" => Some(GachiForm {
            has_da: false,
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
        "遅れてがち",
        "おくれてがち",
        "遅れたがちだ",
        "おくれたがちだ",
        "遅れるがちだ",
        "おくれるがちだ",
        "寝坊してがち",
        "ねぼうしてがち",
        "寝坊したがち",
        "ねぼうしたがち",
    ] {
        if s == bad || s.ends_with(bad) {
            return true;
        }
    }
    // Dict / て / た checks must be siblings — て/た never nest under る/く/… (P0-2).
    let Some(host) = s.split_once("がち").map(|(h, _)| h) else {
        return false;
    };
    if host.ends_with("の") {
        return true;
    }
    if host.ends_with('て') || host.ends_with('で') {
        return true;
    }
    if host.ends_with('た') || host.ends_with('だ') {
        return true;
    }
    if (host.ends_with("る")
        || host.ends_with("く")
        || host.ends_with("す")
        || host.ends_with("む")
        || host.ends_with("う")
        || host.ends_with("ぐ")
        || host.ends_with("ぶ")
        || host.ends_with("つ")
        || host.ends_with("ぬ"))
        && host.chars().count() >= 2
    {
        return true;
    }
    false
}

/// やすい contrast only for Vます-stem hosts (never nouns like 病気 / 遠慮).
fn before_is_vmasu_stem(jp_before: &str) -> bool {
    let b = plain_jp_context(jp_before);
    let Some(last) = b.chars().next_back() else {
        return false;
    };
    matches!(
        last,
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
            | 'べ'
            | 'め'
            | 'れ'
    ) && b
        .chars()
        .nth_back(1)
        .is_some_and(|p| is_cjk_char(p) || is_kana_char(p))
}

fn classify_gachi(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    if gachi_formation_error(s) {
        return Verdict::Incorrect;
    }

    if parse_gachi_form(s).is_some() && !host_matches_before(gachi_typed_host(s), jp_before) {
        return Verdict::Incorrect;
    }

    // P0-4: when jp_after starts with です, reject doubled copulas.
    if after_plain_starts_with_desu(jp_after)
        && (s.ends_with("がちだ")
            || s.ends_with("がちです")
            || s.ends_with("がちだった")
            || s.ends_with("がちでした")
            || s == "がちだ"
            || s == "がちです"
            || s == "がちだった"
            || s == "がちでした")
    {
        return Verdict::Incorrect;
    }

    // やすい contrast — Vます-stem hosts only; never やすいです before jp_after=です。
    // When the input includes a host before やすい, that host must match jp_before (P1-R4).
    if (s == "やすい" || s.ends_with("やすい") || s == "やすいです" || s.ends_with("やすいです"))
        && !targets.iter().any(|t| t.contains("やす"))
    {
        if s.contains("おやすみ") {
            return Verdict::Incorrect;
        }
        if s.contains("やすいです") && after_plain_starts_with_desu(jp_after) {
            return Verdict::Incorrect;
        }
        // Extract typed host before やすい / やすいです.
        let yasui_host = s
            .strip_suffix("やすいです")
            .or_else(|| s.strip_suffix("やすい"))
            .unwrap_or("");
        if !yasui_host.is_empty() && !host_matches_before(yasui_host, jp_before) {
            return Verdict::Incorrect;
        }
        // Attributive / adverbial cards: predicative やすい doesn't fit jp_after.
        let after = plain_jp_context(jp_after);
        if !after.is_empty()
            && !after.starts_with('。')
            && !after_plain_starts_with_desu(jp_after)
            && !after.starts_with("です")
            && after
                .chars()
                .next()
                .is_some_and(|c| is_cjk_char(c) || is_kana_char(c))
        {
            // e.g. jp_after = 天気が続いている / 笑った — swapped やすい doesn't fit.
            return Verdict::Incorrect;
        }
        if !before_is_vmasu_stem(jp_before) {
            return Verdict::Incorrect;
        }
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
        let _ = primary;
        return Verdict::Pass;
    }

    // P2-R2: on attributive (がちな/がちの) or adverbial (がちに) cards,
    // predicative がちです / がちだった / がちでした is hard Incorrect.
    let targets_attr_or_adv = target_forms.iter().any(|t| t.na || t.no || t.ni);
    if targets_attr_or_adv
        && (parsed.polite || (parsed.past && !parsed.na && !parsed.no && !parsed.ni))
        && !parsed.na
        && !parsed.no
        && !parsed.ni
    {
        return Verdict::Incorrect;
    }

    // がちの is never Incorrect
    if parsed.no {
        return Verdict::Pass;
    }

    // Bare がち vs がちだ when after is not です: register near-miss either way
    if !after_plain_starts_with_desu(jp_after)
        && !parsed.na
        && !parsed.ni
        && !parsed.no
        && !parsed.polite
        && !parsed.past
    {
        let targets_bare = target_forms
            .iter()
            .any(|t| !t.has_da && !t.polite && !t.past && !t.na && !t.no && !t.ni);
        let targets_da = target_forms
            .iter()
            .any(|t| t.has_da && !t.polite && !t.past);
        if parsed.has_da && targets_bare && !targets_da {
            // がちだ on a bare がち card with 。 after — often OK as Pass for casual cards
            // Leave Pass; exact_correct handles bare↔だ equivalence carefully.
        }
        if !parsed.has_da && targets_da && !targets_bare {
            // bare がち on がちだ card — Pass via exact or register later
        }
        let _ = (targets_bare, targets_da);
    }

    if target_forms.iter().all(|t| t.past != parsed.past) && !parsed.na && !parsed.ni && !parsed.no
    {
        return Verdict::Near(tense_msg(!parsed.past).0, "tense");
    }
    if target_forms.iter().all(|t| t.polite != parsed.polite)
        && !parsed.na
        && !parsed.ni
        && !parsed.no
        && !after_plain_starts_with_desu(jp_after)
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

const PPOI_MARKERS: &[&str] = &[
    "っぽかったです",
    "っぽくないです",
    "っぽかった",
    "っぽくない",
    "っぽいです",
    "っぽくて",
    "っぽい",
    "っぽく",
    "っぽさ",
];

fn ppoi_marker_at(s: &str) -> Option<usize> {
    PPOI_MARKERS.iter().find_map(|m| s.find(m))
}

fn strip_ppoi_host(s: &str) -> &str {
    ppoi_marker_at(s).map(|i| &s[i..]).unwrap_or(s)
}

fn ppoi_typed_host(s: &str) -> &str {
    ppoi_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

/// Noun hosts only for らしい/みたい contrast (never Vます-stem / い-adj stems).
fn before_is_ppoi_noun_host(jp_before: &str) -> bool {
    let b = plain_jp_context(jp_before);
    if b.is_empty() {
        return false;
    }
    const ADJ_STEMS: &[&str] = &[
        "安", "白", "黒", "青", "赤", "薄", "厚", "やす", "しろ", "くろ", "あお", "あか", "うす",
    ];
    if ADJ_STEMS.iter().any(|stem| b.ends_with(stem)) {
        return false;
    }
    // Vます-stem: okurigana after kanji (怒り, 忘れ, …)
    if before_is_vmasu_stem(jp_before) {
        return false;
    }
    true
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
    if s.contains("のっぽい") || s.contains("っぽいだ") || s.contains("っぽいな") {
        return true;
    }
    // Full い-adj before っぽい (白いっぽい / 安いっぽい) — not bare っぽい.
    if s.contains("いっぽい") {
        return true;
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
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    if ppoi_formation_error(s) {
        return Verdict::Incorrect;
    }

    if parse_ppoi_form(s).is_some() && !host_matches_before(ppoi_typed_host(s), jp_before) {
        return Verdict::Incorrect;
    }

    // らしい / みたい contrast — noun hosts only (P1-4).
    if (s.contains("らしい") || s.ends_with("らしい"))
        && !targets.iter().any(|t| t.contains("らしい"))
    {
        if before_is_ppoi_noun_host(jp_before) {
            return Verdict::Near(contrast_msg("っぽい").0, "contrast");
        }
        return Verdict::Incorrect;
    }
    if (s.contains("みたい") || s.ends_with("みたいだ") || s.ends_with("みたいです"))
        && !targets.iter().any(|t| t.contains("みたい"))
    {
        if before_is_ppoi_noun_host(jp_before) {
            return Verdict::Near(contrast_msg("っぽい").0, "contrast");
        }
        return Verdict::Incorrect;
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

    // P2-3: っぽく / っぽさ on sentence-final cards → hard Incorrect.
    if (parsed.ku || parsed.sa) && after_is_sentence_final(jp_after) {
        return Verdict::Incorrect;
    }
    if parsed.kute {
        return Verdict::Pass;
    }

    if target_forms.iter().all(|t| t.neg != parsed.neg) {
        return Verdict::Pass;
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

const DDN_MARKERS: &[&str] = &[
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
];

fn ddn_marker_at(s: &str) -> Option<usize> {
    DDN_MARKERS.iter().find_map(|m| s.find(m))
}

fn strip_ddn_host(s: &str) -> &str {
    if let Some(i) = ddn_marker_at(s) {
        return &s[i..];
    }
    if s == "だけ" || s.ends_with("だけ") {
        return "だけ";
    }
    s
}

fn ddn_typed_host(s: &str) -> &str {
    ddn_marker_at(s).map(|i| &s[..i]).unwrap_or("")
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
        // P0-3: only empty or exact て — reject だけじゃなくか / …猫 etc.
        let te = if r.is_empty() {
            false
        } else if r == "て" {
            true
        } else {
            return None;
        };
        return Some(DakeDeNakuForm {
            bakari: false,
            ja: true,
            ha: false,
            te,
            dake_only: false,
        });
    } else {
        let r = core
            .strip_prefix("だけではなく")
            .or_else(|| core.strip_prefix("だけでなく"))?;
        (false, r)
    };
    // P0-3: rest must be empty or exact て (not て猫 / か / …).
    let te = if rest.is_empty() {
        false
    } else if rest == "て" {
        true
    } else {
        return None;
    };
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
    jp_before: &str,
    _jp_after: &str,
    hint: &str,
) -> Verdict {
    if ddn_formation_error(s) {
        return Verdict::Incorrect;
    }

    if parse_ddn_form(s).is_some() && !host_matches_before(ddn_typed_host(s), jp_before) {
        return Verdict::Incorrect;
    }

    let casual_ok = card_is_casual(targets, primary) || hint_marks_casual(hint);
    let targets_ja = targets.iter().any(|t| t.contains("じゃなく"));

    let Some(parsed) = parse_ddn_form(s) else {
        if s.contains("だけ") {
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
        if casual_ok || targets_ja {
            return Verdict::Pass;
        }
        return Verdict::Near(
            casual_variant_msg("だけじゃなく", "だけでなく").0,
            "register",
        );
    }

    // P2-4: neutral だけでなく on a だけじゃなく casual card → AlmostRight(register).
    if !parsed.ja && !parsed.bakari && targets_ja && targets.iter().all(|t| t.contains("じゃなく"))
    {
        return Verdict::Near(
            neutral_on_casual_card_msg("だけでなく", "だけじゃなく").0,
            "register",
        );
    }

    // ばかりでなく — contrast/register cousin
    if parsed.bakari && targets.iter().all(|t| !t.contains("ばかり")) {
        return Verdict::Near(contrast_msg("だけでなく").0, "contrast");
    }

    let _ = parsed.ha;
    let _ = parsed.te;
    let _ = casual_ok;
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// sae
// ---------------------------------------------------------------------------

fn sae_marker_at(s: &str) -> Option<usize> {
    s.find("さえ")
}

fn sae_typed_host(s: &str) -> &str {
    sae_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

fn sae_before_already_has_particle(jp_before: &str) -> bool {
    let b = plain_jp_context(jp_before);
    b.ends_with('に')
        || b.ends_with('で')
        || b.ends_with('と')
        || b.ends_with("から")
        || b.ends_with("まで")
}

/// でさえ after a subject noun (子供でさえ) is standard; host is で or Nで.
/// Never accept when `jp_before` already ends in で (would double: 家ででさえ).
fn sae_de_sae_ok(s: &str, jp_before: &str) -> bool {
    if sae_before_already_has_particle(jp_before) {
        return false;
    }
    let Some(i) = sae_marker_at(s) else {
        return false;
    };
    let host = &s[..i];
    if host == "で" {
        return true;
    }
    host.strip_suffix('で')
        .is_some_and(|stem| !stem.is_empty() && host_matches_before(stem, jp_before))
}

/// Exact marker or `host + marker` with `host_matches_before` and no trailing junk.
fn exact_or_valid_host_marker(s: &str, markers: &[&str], jp_before: &str) -> bool {
    for m in markers {
        if s == *m {
            return true;
        }
        if let Some(host) = s.strip_suffix(m)
            && !host.is_empty()
            && host_matches_before(host, jp_before)
        {
            return true;
        }
    }
    false
}

fn sae_formation_error(s: &str) -> bool {
    if s.contains("がさえ")
        || s.contains("をさえ")
        || s.contains("のさえ")
        || s.contains("さえに")
        || s.contains("さえで")
        || s.contains("さえが")
        || s.contains("さえを")
    {
        return true;
    }
    // ×V辞書形さえ (食べるさえ / 飲むさえ) — う-row before さえ with no particle.
    if let Some(i) = sae_marker_at(s) {
        let host = &s[..i];
        if host.ends_with('る')
            || host.ends_with('く')
            || host.ends_with('す')
            || host.ends_with('む')
            || host.ends_with('う')
            || host.ends_with('ぐ')
            || host.ends_with('ぶ')
            || host.ends_with('つ')
            || host.ends_with('ぬ')
        {
            // Allow …ことさえ / …のさえ already caught; bare dict verbs fail.
            if !host.ends_with("こと") && !host.ends_with("もの") {
                return true;
            }
        }
    }
    false
}

fn sae_host_ok(s: &str, jp_before: &str) -> bool {
    let host = sae_typed_host(s);
    // Bare / Nでさえ goes through sae_de_sae_ok only (never via で ⊆ 家で).
    if host == "で" || host.ends_with('で') {
        return sae_de_sae_ok(s, jp_before);
    }
    host_matches_before(host, jp_before)
}

fn classify_sae(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    let _ = primary;
    let _ = jp_after;
    if sae_formation_error(s) {
        return Verdict::Incorrect;
    }
    if s.contains("さえ") && !sae_host_ok(s, jp_before) {
        return Verdict::Incorrect;
    }

    // Contrast near-misses: も / でも / まで when host-grammatical.
    // When jp_before already ends in で, bare でも / Nででも would double → Incorrect.
    let wants_sae = targets.iter().any(|t| t.contains("さえ"));
    let before_has_de = plain_jp_context(jp_before).ends_with('で');
    if wants_sae && before_has_de && (s == "でも" || s.ends_with("でも")) {
        return Verdict::Incorrect;
    }
    let looks_like_mo_demo_made = s == "も"
        || (s.ends_with('も') && !s.contains("でも") && !s.contains("まで"))
        || s == "でも"
        || s.ends_with("でも")
        || s == "まで"
        || (s.ends_with("まで") && !s.contains("さえ"));
    if wants_sae
        && looks_like_mo_demo_made
        && exact_or_valid_host_marker(s, &["も", "でも", "まで"], jp_before)
    {
        return Verdict::Near(contrast_msg("さえ").0, "contrast");
    }

    if s.contains("さえ") || targets.iter().any(|t| t == s) {
        return Verdict::Pass;
    }
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// ue-ni
// ---------------------------------------------------------------------------

fn ue_ni_marker_at(s: &str) -> Option<usize> {
    s.find("うえに").or_else(|| s.find("上に"))
}

fn ue_ni_typed_host(s: &str) -> &str {
    ue_ni_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

fn ue_ni_formation_error(s: &str) -> bool {
    for bad in [
        "だうえに",
        "だ上に",
        "ますうえに",
        "ます上に",
        "てうえに",
        "て上に",
        "でうえに",
        "で上に",
    ] {
        if s.contains(bad) {
            return true;
        }
    }
    // Bare noun / bare な-adj without の / な — detect common seeds.
    for bad in [
        "病気うえに",
        "びょうきうえに",
        "病気上に",
        "親切うえに",
        "しんせつうえに",
        "親切上に",
        "親切だうえに",
        "しんせつだうえに",
        "病気だうえに",
        "びょうきだうえに",
    ] {
        if s == bad || s.ends_with(bad) {
            return true;
        }
    }
    false
}

fn is_ue_ni_form(s: &str) -> bool {
    s == "うえに" || s == "上に" || s.ends_with("うえに") || s.ends_with("上に")
}

fn classify_ue_ni(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    let _ = primary;
    let _ = jp_after;
    if ue_ni_formation_error(s) {
        return Verdict::Incorrect;
    }
    // Trailing junk (うえにx) / wrong host / lookalike さえに → Incorrect (never typo).
    if (s.contains("うえに") || s.contains("上に"))
        && !exact_or_valid_host_marker(s, &["うえに", "上に"], jp_before)
    {
        return Verdict::Incorrect;
    }
    if s.contains("さえ") || s.contains("放し") || s.contains("っぱなし") {
        return Verdict::Incorrect;
    }

    // だけでなく / し contrast near-misses — exact marker or valid host + marker only.
    // Never accept っ放し / すし / はし / trailing junk / wrong hosts.
    if targets
        .iter()
        .any(|t| t.contains("うえに") || t.contains("上に"))
    {
        if exact_or_valid_host_marker(
            s,
            &[
                "だけでなく",
                "だけではなく",
                "だけでなくて",
                "だけではなくて",
            ],
            jp_before,
        ) {
            return Verdict::Near(contrast_msg("うえに").0, "contrast");
        }
        if s == "し" || s.ends_with('し') {
            // ×なし / ×のし: bare な/の is the な-adj / Nの linker, not a し host
            // (親切なし is ungrammatical; listing form is 親切だし).
            if let Some(host) = s.strip_suffix('し')
                && (host == "な" || host == "の")
            {
                return Verdict::Incorrect;
            }
            if exact_or_valid_host_marker(s, &["し"], jp_before) {
                return Verdict::Near(contrast_msg("うえに").0, "contrast");
            }
            return Verdict::Incorrect;
        }
        if s.contains("だけでなく") || s.contains("だけではなく") {
            return Verdict::Incorrect;
        }
    }

    // うえに ↔ 上に are Correct equivalents (handled in exact_correct); here Pass.
    if is_ue_ni_form(s) {
        return Verdict::Pass;
    }
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// ppanashi
// ---------------------------------------------------------------------------

fn ppanashi_marker_at(s: &str) -> Option<usize> {
    match (s.find("っぱなし"), s.find("っ放し")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn ppanashi_typed_host(s: &str) -> &str {
    ppanashi_marker_at(s).map(|i| &s[..i]).unwrap_or("")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PpanashiForm {
    polite: bool,
    past: bool,
    ni: bool,
    no: bool,
    de: bool,
    has_da: bool,
}

fn parse_ppanashi_form(s: &str) -> Option<PpanashiForm> {
    let core = ppanashi_marker_at(s).map(|i| &s[i..]).unwrap_or(s);
    let rest = core
        .strip_prefix("っぱなし")
        .or_else(|| core.strip_prefix("っ放し"))?;
    match rest {
        "" => Some(PpanashiForm {
            polite: false,
            past: false,
            ni: false,
            no: false,
            de: false,
            has_da: false,
        }),
        "だ" => Some(PpanashiForm {
            polite: false,
            past: false,
            ni: false,
            no: false,
            de: false,
            has_da: true,
        }),
        "です" => Some(PpanashiForm {
            polite: true,
            past: false,
            ni: false,
            no: false,
            de: false,
            has_da: false,
        }),
        "だった" => Some(PpanashiForm {
            polite: false,
            past: true,
            ni: false,
            no: false,
            de: false,
            has_da: true,
        }),
        "でした" => Some(PpanashiForm {
            polite: true,
            past: true,
            ni: false,
            no: false,
            de: false,
            has_da: false,
        }),
        "に" => Some(PpanashiForm {
            polite: false,
            past: false,
            ni: true,
            no: false,
            de: false,
            has_da: false,
        }),
        "の" => Some(PpanashiForm {
            polite: false,
            past: false,
            ni: false,
            no: true,
            de: false,
            has_da: false,
        }),
        "で" => Some(PpanashiForm {
            polite: false,
            past: false,
            ni: false,
            no: false,
            de: true,
            has_da: false,
        }),
        _ => None,
    }
}

fn ppanashi_formation_error(s: &str) -> bool {
    if s.contains("っぱなしな") || s.contains("っ放しな") {
        return true;
    }
    // Dictionary / て / た / ない before っぱなし.
    if let Some(i) = ppanashi_marker_at(s) {
        let host = &s[..i];
        if host.ends_with("ない") {
            return true;
        }
        if host.ends_with('て') || host.ends_with('で') {
            return true;
        }
        if host.ends_with('た') || host.ends_with('だ') {
            return true;
        }
        if host.ends_with('る')
            || host.ends_with('く')
            || host.ends_with('す')
            || host.ends_with('む')
            || host.ends_with('う')
            || host.ends_with('ぐ')
            || host.ends_with('ぶ')
            || host.ends_with('つ')
            || host.ends_with('ぬ')
        {
            return true;
        }
        if host.ends_with('の') {
            return true;
        }
        // Bare noun hosts like 電気っぱなし / 窓っぱなし (no verb stem).
        for noun in ["電気", "でんき", "窓", "まど", "ドア", "水", "みず"] {
            if host.ends_with(noun) {
                return true;
            }
        }
    }
    false
}

/// Past stem before まま: 開けた / 出した keep the ます-stem; 立った (godan つ) is 立っ.
fn ppanashi_mama_past_host_ok(past_stem: &str, jp_before: &str) -> bool {
    if past_stem.is_empty() {
        return false;
    }
    if host_matches_before(past_stem, jp_before) {
        // Godan つ ます-stem (立ち / たち) cannot take た; only 立った / たった.
        // Ichidan pasts such as 落ちた keep the ち of the stem, so this gate is
        // limited to cards whose shown host is the godan つ ます-stem.
        let before = plain_jp_context(jp_before);
        let reading = ruby_reading_context(jp_before);
        if (before.ends_with('ち') || reading.ends_with('ち')) && !past_stem.ends_with('っ') {
            return false;
        }
        return true;
    }
    // 立ち → 立ったまま (typed stem 立っ); たち → たったまま.
    if let Some(head) = past_stem.strip_suffix('っ') {
        let masu_chi = format!("{head}ち");
        return host_matches_before(&masu_chi, jp_before);
    }
    false
}

/// Bare まま is contrast; bare たまま has no verb host. Hosted Vた+まま must match the card.
fn ppanashi_mama_contrast_ok(s: &str, jp_before: &str) -> bool {
    if s == "まま" {
        return true;
    }
    if s == "たまま" {
        return false;
    }
    let Some(without_mama) = s.strip_suffix("まま") else {
        return false;
    };
    let Some(past_stem) = without_mama.strip_suffix('た') else {
        return false;
    };
    ppanashi_mama_past_host_ok(past_stem, jp_before)
}

fn classify_ppanashi(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    let _ = primary;
    if ppanashi_formation_error(s) {
        return Verdict::Incorrect;
    }
    if (s.contains("っぱなし") || s.contains("っ放し"))
        && !host_matches_before(ppanashi_typed_host(s), jp_before)
    {
        return Verdict::Incorrect;
    }

    // まま contrast — bare まま, or past host + まま matching this card.
    // Bare たまま is ungrammatical (no host; ×立ちたまま on ます-stem blanks).
    if targets
        .iter()
        .any(|t| t.contains("っぱなし") || t.contains("っ放し"))
        && !s.contains("っぱなし")
        && !s.contains("っ放し")
        && (s == "まま" || s.ends_with("まま"))
    {
        if ppanashi_mama_contrast_ok(s, jp_before) {
            return Verdict::Near(contrast_msg("っぱなし").0, "contrast");
        }
        return Verdict::Incorrect;
    }

    let Some(parsed) = parse_ppanashi_form(s) else {
        if s.contains("っぱなし") || s.contains("っ放し") {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    // っぱなしだ / です only when jp_after is sentence-final (not にする / で / の).
    let after_plain = plain_jp_context(jp_after);
    if (parsed.has_da || parsed.polite || parsed.past)
        && !parsed.ni
        && !parsed.no
        && !parsed.de
        && (!after_is_sentence_final(jp_after)
            || after_plain.starts_with('だ')
            || after_plain.starts_with("です"))
    {
        return Verdict::Incorrect;
    }

    let target_forms: Vec<PpanashiForm> = targets
        .iter()
        .filter_map(|t| parse_ppanashi_form(t))
        .collect();
    if target_forms.is_empty() {
        return Verdict::Pass;
    }

    // Register / tense near-misses among だ / です / だった / でした.
    for tf in &target_forms {
        if parsed.ni == tf.ni && parsed.no == tf.no && parsed.de == tf.de {
            if parsed.polite != tf.polite && parsed.past == tf.past {
                return Verdict::Near(register_msg(parsed.polite).0, "register");
            }
            if parsed.past != tf.past {
                return Verdict::Near(tense_msg(!parsed.past).0, "tense");
            }
            if parsed.has_da != tf.has_da && !parsed.polite && !tf.polite && !parsed.past {
                // bare っぱなし ↔ っぱなしだ — treat as Pass (exact_correct) or mild register.
                continue;
            }
        }
    }

    let _ = jp_after;
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// contrast-bakari-dake-shika
// ---------------------------------------------------------------------------

fn contrast_bds_target_kind(targets: &[String], primary: &str) -> &'static str {
    let blob = format!("{primary}{}", targets.iter().cloned().collect::<String>());
    if blob.contains("ばかり") || blob.contains("ばっかり") {
        "ばかり"
    } else if blob.contains("しか") {
        "しか"
    } else {
        "だけ"
    }
}

fn contrast_bds_is_marker_form(s: &str, markers: &[&str], jp_before: &str) -> bool {
    exact_or_valid_host_marker(s, markers, jp_before)
}

fn classify_contrast_bakari_dake_shika(
    s: &str,
    primary: &str,
    targets: &[String],
    jp_before: &str,
    jp_after: &str,
) -> Verdict {
    let wanted = contrast_bds_target_kind(targets, primary);
    let after = plain_jp_context(jp_after);
    let after_negative = after.contains("ません")
        || after.contains("ない")
        || after.contains("ありません")
        || after.contains("いない");
    let after_affirmative = !after_negative
        && (after.contains("ます")
            || after.contains("ある")
            || after.contains("いる")
            || after.ends_with('る')
            || after.ends_with('う')
            || after.ends_with('く')
            || after.ends_with('む'));

    let bakari_ok = contrast_bds_is_marker_form(s, &["ばかり", "ばっかり"], jp_before);
    let dake_ok = contrast_bds_is_marker_form(s, &["だけ"], jp_before)
        && !s.contains("でなく")
        && !s.contains("じゃなく");
    let shika_ok = contrast_bds_is_marker_form(s, &["しか"], jp_before);

    // Loose contains without a valid host/exact marker → Incorrect (trailing junk / wrong host).
    if (s.contains("ばかり") || s.contains("ばっかり") || s.contains("だけ") || s.contains("しか"))
        && !bakari_ok
        && !dake_ok
        && !shika_ok
        && !s.contains("しかありません")
    {
        return Verdict::Incorrect;
    }

    // Unpaired しか with an affirmative predicate (typed or in jp_after).
    if s.contains("しかあります")
        || (s.contains("しかある") && !s.contains("ない"))
        || s.contains("しか食べる")
        || s.contains("しかたべる")
        || s.contains("しか飲みます")
        || s.contains("しかのみます")
        || (shika_ok && after_affirmative && wanted != "しか")
    {
        return Verdict::Incorrect;
    }

    // Register: ばっかり on a ばかり card (exact / valid host only).
    if wanted == "ばかり" && bakari_ok && s.contains("ばっかり") {
        return Verdict::Near(casual_variant_msg("ばっかり", "ばかり").0, "register");
    }

    // Grammatical other "only" marker → AlmostRight(contrast).
    match wanted {
        "ばかり" => {
            if dake_ok {
                return Verdict::Near(contrast_msg("ばかり").0, "contrast");
            }
            if shika_ok {
                return Verdict::Near(contrast_msg("ばかり").0, "contrast");
            }
        }
        "だけ" => {
            if bakari_ok {
                return Verdict::Near(contrast_msg("だけ").0, "contrast");
            }
            if shika_ok {
                return Verdict::Near(contrast_msg("だけ").0, "contrast");
            }
        }
        "しか" => {
            if bakari_ok {
                return Verdict::Near(contrast_msg("しか").0, "contrast");
            }
            if dake_ok {
                return Verdict::Near(contrast_msg("しか").0, "contrast");
            }
        }
        _ => {}
    }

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
        "sae" => sae_formation_error(s),
        "ue-ni" => ue_ni_formation_error(s),
        "ppanashi" => ppanashi_formation_error(s),
        "contrast-bakari-dake-shika" => {
            s.contains("しかあります") || s.contains("しか食べる") || s.ends_with("しか食べる")
        }
        _ => false,
    };
    if formation_bad {
        return None;
    }

    let before = plain_jp_context(jp_before);
    let before_reading = ruby_reading_context(jp_before);

    // Shown-host retype: only when the typed host matches a suffix of jp_before (P0-1).
    // Never accept arbitrary prefixes via blind ends_with.
    for t in targets {
        if !before.is_empty() {
            let combined = format!("{before}{t}");
            if s == combined {
                return Some(t.clone());
            }
        }
        if !before_reading.is_empty() && before_reading != before {
            let combined = format!("{before_reading}{t}");
            if s == combined {
                return Some(t.clone());
            }
        }
        if s.ends_with(t.as_str()) && s != t.as_str() {
            let host_byte_len = s.len().checked_sub(t.len())?;
            if !s.is_char_boundary(host_byte_len) {
                continue;
            }
            let host = &s[..host_byte_len];
            if host_matches_before(host, jp_before)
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
            if !host_matches_before(bakari_typed_host(s), jp_before) {
                return None;
            }
            let parsed = parse_bakari_form(s)?;
            // P0-3: require exact BakariForm shape match (kind/polite/past/te/bakkari).
            // Do not accept ばっかりいる as Correct for bare ばっかり.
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
            if !host_matches_before(gachi_typed_host(s), jp_before) {
                return None;
            }
            // P0-4: never Correct when jp_after starts with です and answer has a copula.
            if after_plain_starts_with_desu(jp_after)
                && (s.ends_with("がちだ")
                    || s.ends_with("がちです")
                    || s.ends_with("がちだった")
                    || s.ends_with("がちでした")
                    || s == "がちだ"
                    || s == "がちです"
                    || s == "がちだった"
                    || s == "がちでした")
            {
                return None;
            }
            let parsed = parse_gachi_form(s)?;
            for t in targets {
                if let Some(tf) = parse_gachi_form(t) {
                    if tf == parsed {
                        return Some(t.clone());
                    }
                    // がちの ↔ がちな
                    if parsed.no && tf.na {
                        return Some(t.clone());
                    }
                    if parsed.na && tf.no {
                        return Some(t.clone());
                    }
                    // Bare がち ↔ がちだ only when after is NOT です (no doubled copula).
                    if !after_plain_starts_with_desu(jp_after)
                        && !parsed.polite
                        && !parsed.past
                        && !parsed.na
                        && !parsed.no
                        && !parsed.ni
                        && !tf.polite
                        && !tf.past
                        && !tf.na
                        && !tf.no
                        && !tf.ni
                        && parsed.has_da != tf.has_da
                    {
                        return Some(t.clone());
                    }
                }
            }
            None
        }
        "ppoi" => {
            if !host_matches_before(ppoi_typed_host(s), jp_before) {
                return None;
            }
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
            if !host_matches_before(ddn_typed_host(s), jp_before) {
                return None;
            }
            let parsed = parse_ddn_form(s)?;
            if parsed.dake_only {
                return None;
            }
            // Neutral forms are not Correct on a ja-only casual card (P2-4 → near-miss).
            let targets_all_ja = targets.iter().all(|t| t.contains("じゃなく"));
            if !parsed.ja && targets_all_ja {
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
        "sae" => {
            if !sae_host_ok(s, jp_before) {
                return None;
            }
            if s == "さえ" || s.ends_with("さえ") {
                return targets.iter().find(|t| t.contains("さえ")).cloned();
            }
            None
        }
        "ue-ni" => {
            if !host_matches_before(ue_ni_typed_host(s), jp_before) {
                return None;
            }
            // うえに ↔ 上に Correct equivalents.
            if is_ue_ni_form(s) {
                return targets
                    .iter()
                    .find(|t| t.contains("うえに") || t.contains("上に"))
                    .cloned();
            }
            None
        }
        "ppanashi" => {
            if !host_matches_before(ppanashi_typed_host(s), jp_before) {
                return None;
            }
            let parsed = parse_ppanashi_form(s)?;
            for t in targets {
                if let Some(tf) = parse_ppanashi_form(t)
                    && tf == parsed
                {
                    return Some(t.clone());
                }
            }
            // Bare っぱなし ↔ っぱなしだ / っ放し only on sentence-final cards.
            let after_plain = plain_jp_context(jp_after);
            if after_is_sentence_final(jp_after)
                && !after_plain.starts_with('だ')
                && !after_plain_starts_with_desu(jp_after)
                && !parsed.polite
                && !parsed.past
                && !parsed.ni
                && !parsed.no
                && !parsed.de
                && let Some(t) = targets.iter().find(|t| {
                    parse_ppanashi_form(t)
                        .is_some_and(|tf| !tf.polite && !tf.past && !tf.ni && !tf.no && !tf.de)
                })
            {
                return Some(t.clone());
            }
            None
        }
        "contrast-bakari-dake-shika" => {
            if targets.iter().any(|t| t == s) {
                return Some(s.to_string());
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

    // --- Review probes (P0–P2) ------------------------------------------------

    #[test]
    fn p0_1_arbitrary_hosts_incorrect() {
        // bakari[0] / bakari[1]
        for form in ["でたらめばかり", "ゲームばかり", "家でばかり"] {
            assert_incorrect_not_typo(
                grade(form, "ばかり", &[], "bakari", "食べている。", "甘いもの"),
                form,
            );
        }
        for form in ["犬ばかりいる", "遊んでばかりいる"] {
            assert_incorrect_not_typo(
                grade(form, "ばかりいる", &[], "bakari", "。", "読んで"),
                form,
            );
        }
        // gachi[0]
        for form in ["犬がち", "でたらめがちだ", "病気がち"] {
            assert_incorrect_not_typo(grade(form, "がち", &[], "gachi", "です。", "忘れ"), form);
        }
        // ppoi[0]
        for form in ["猫っぽい", "怒りっぽい", "安っぽい", "水っぽい"] {
            assert_incorrect_not_typo(grade(form, "っぽい", &[], "ppoi", "。", "子供"), form);
        }
        // dake-de-naku[0]
        for form in ["火星だけでなく", "でたらめだけでなくて", "静かなだけでなく"]
        {
            assert_incorrect_not_typo(
                grade(
                    form,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、日本語も話せます。",
                    "英語",
                ),
                form,
            );
        }
        // Valid host retype still Correct
        assert_correct(
            grade(
                "甘いものばかり",
                "ばかり",
                &[],
                "bakari",
                "食べている。",
                "甘いもの",
            ),
            "甘いものばかり",
        );
        assert_correct(
            grade("忘れがち", "がち", &[], "gachi", "です。", "忘れ"),
            "忘れがち",
        );
    }

    #[test]
    fn p0_2_gachi_te_ta_dict_hosts_incorrect() {
        for form in [
            "遅れるがちだ",
            "遅れてがち",
            "遅れたがちだ",
            "寝坊してがち",
            "寝坊したがち",
        ] {
            assert_incorrect_not_typo(grade(form, "がち", &[], "gachi", "です。", "遅れ"), form);
        }
    }

    #[test]
    fn p0_3_trailing_garbage_and_bakkari_shape() {
        for form in ["だけでなくか", "だけでなく猫", "だけでなくて猫"] {
            assert_incorrect_not_typo(
                grade(
                    form,
                    "だけでなく",
                    &[],
                    "dake-de-naku",
                    "、日本語も。",
                    "英語",
                ),
                form,
            );
        }
        // bakari[5]: bare ばっかり — TeIru shapes must not be Correct
        for form in ["ばっかりいる", "ばっかりいます", "ばっかりいた"] {
            assert_incorrect_not_typo(
                grade_hint(
                    form,
                    "ばっかり",
                    &[],
                    "bakari",
                    "だよ。",
                    "週末は寝て",
                    "casual",
                ),
                form,
            );
        }
        assert_correct(
            grade_hint(
                "ばっかり",
                "ばっかり",
                &[],
                "bakari",
                "だよ。",
                "週末は寝て",
                "casual",
            ),
            "ばっかり",
        );
    }

    #[test]
    fn p0_4_gachi_jp_after_desu_rejects_copula() {
        // gachi[0,1,4]: answer がち, after です。
        for form in ["がちだ", "がちです", "がちだった", "がちでした"] {
            assert_incorrect_not_typo(grade(form, "がち", &[], "gachi", "です。", "忘れ"), form);
        }
        assert_correct(
            grade("がち", "がち", &[], "gachi", "です。", "忘れ"),
            "がち",
        );
    }

    #[test]
    fn p1_4_near_miss_host_gates() {
        // やすい on noun host → Incorrect (not contrast)
        assert_incorrect_not_typo(
            grade("やすい", "がち", &[], "gachi", "です。", "病気"),
            "やすい/病気",
        );
        assert_incorrect_not_typo(
            grade("おやすみ", "がち", &[], "gachi", "です。", "忘れ"),
            "おやすみ",
        );
        assert_incorrect_not_typo(
            grade("やすいです", "がち", &[], "gachi", "です。", "忘れ"),
            "やすいです+です",
        );
        // やすい on Vます-stem still contrast
        assert_almost(
            grade("やすい", "がち", &[], "gachi", "です。", "忘れ"),
            "contrast",
            "やすい/忘れ",
        );
        // らしい/みたい on non-noun hosts → Incorrect
        assert_incorrect_not_typo(
            grade("らしい", "っぽい", &[], "ppoi", "。", "怒り"),
            "らしい/怒り",
        );
        assert_incorrect_not_typo(
            grade("らしい", "っぽい", &[], "ppoi", "。", "安"),
            "らしい/安",
        );
        assert_almost(
            grade("らしい", "っぽい", &[], "ppoi", "。", "子供"),
            "contrast",
            "らしい/子供",
        );
        // Affirmative しか → Incorrect; だけ on Vてばかりいる final → Incorrect
        assert_incorrect_not_typo(
            grade("しか", "ばかり", &[], "bakari", "している。", "ゲーム"),
            "しか affirmative",
        );
        assert_incorrect_not_typo(
            grade("だけ", "ばかりいる", &[], "bakari", "。", "読んで"),
            "だけ on te-iru final",
        );
    }

    #[test]
    fn p2_3_ppoi_ku_sa_sentence_final_incorrect() {
        for form in ["っぽく", "っぽさ"] {
            assert_incorrect_not_typo(grade(form, "っぽい", &[], "ppoi", "。", "子供"), form);
            assert_incorrect_not_typo(grade(form, "っぽい", &[], "ppoi", "ね。", "子供"), form);
        }
    }

    #[test]
    fn p1_r4_yasui_host_must_match_before() {
        // Wrong host before やすい on gachi[0]
        assert_incorrect_not_typo(
            grade("病気やすい", "がち", &[], "gachi", "です。", "忘れ"),
            "病気やすい on 忘れ",
        );
        // Wrong host / after-fit on attributive gachi[3]
        assert_incorrect_not_typo(
            grade(
                "忘れやすい",
                "がちな",
                &["がちの"],
                "gachi",
                "天気が続いている。",
                "曇り",
            ),
            "忘れやすい on 曇り",
        );
        assert_incorrect_not_typo(
            grade(
                "病気やすい",
                "がちな",
                &["がちの"],
                "gachi",
                "天気が続いている。",
                "曇り",
            ),
            "病気やすい on 曇り",
        );
        assert_incorrect_not_typo(
            grade(
                "やすい",
                "がちな",
                &["がちの"],
                "gachi",
                "天気が続いている。",
                "曇り",
            ),
            "やすい on attributive card",
        );
        // Matching stem host on predicative card still contrast
        assert_almost(
            grade("やすい", "がち", &[], "gachi", "です。", "忘れ"),
            "contrast",
            "やすい/忘れ",
        );
        assert_almost(
            grade("忘れやすい", "がち", &[], "gachi", "です。", "忘れ"),
            "contrast",
            "忘れやすい",
        );
    }

    #[test]
    fn claude_kana_host_retype_correct() {
        assert_correct(
            grade("わすれがち", "がち", &[], "gachi", "です。", "[忘|わす]れ"),
            "わすれがち",
        );
        assert_correct(
            grade("おこりっぽい", "っぽい", &[], "ppoi", "。", "[怒|おこ]り"),
            "おこりっぽい",
        );
        // Arbitrary hosts still Incorrect
        assert_incorrect_not_typo(
            grade(
                "でたらめがち",
                "がち",
                &[],
                "gachi",
                "です。",
                "[忘|わす]れ",
            ),
            "でたらめがち",
        );
    }

    #[test]
    fn claude_bakkari_register_hint_not_polite() {
        let o = grade("ばっかりいる", "ばかりいる", &[], "bakari", "。", "遊んで");
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("ばっかり") && hint.contains("ばかり"),
                    "hint should name ばっかり vs ばかり, got {hint}"
                );
                assert!(
                    !hint.contains("polite"),
                    "must not tell the learner to switch to ます/です: {hint}"
                );
            }
            other => panic!("expected AlmostRight register, got {other:?}"),
        }
        let o = grade(
            "だけじゃなく",
            "だけでなく",
            &[],
            "dake-de-naku",
            "、優しいよ。",
            "頭がいい",
        );
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("だけじゃなく") && !hint.contains("polite"),
                    "ddn casual hint: {hint}"
                );
            }
            other => panic!("expected AlmostRight register, got {other:?}"),
        }
    }

    #[test]
    fn claude_bakari_copula_near_miss_on_te_cards() {
        each_prefix("ばかりだ", |input| {
            assert_almost(
                grade(input, "ばかりいる", &[], "bakari", "。", "遊んで"),
                "contrast",
                input,
            );
        });
        each_prefix("ばかりです", |input| {
            assert_almost(
                grade(input, "ばかりいる", &[], "bakari", "。", "遊んで"),
                "contrast",
                input,
            );
        });
        // Blank already followed by だよ — copula would double
        assert_incorrect_not_typo(
            grade_hint(
                "ばっかりだ",
                "ばっかり",
                &[],
                "bakari",
                "だよ。",
                "週末は寝て",
                "casual",
            ),
            "ばっかりだ before だよ",
        );
    }

    /// Re-review 3 P1-2: ばかりだ / です on noun cards followed by a predicate
    /// is hard Incorrect (×甘いものばかりだ食べてはいけません).
    #[test]
    fn r3_p1_2_copula_incorrect_on_noun_predicate_cards() {
        for form in ["ばかりだ", "ばかりです", "ばっかりだ", "ばっかりです"] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ばかり",
                        &[],
                        "bakari",
                        "食べてはいけません。",
                        "甘いもの",
                    ),
                    &format!("{input} on bakari[0] noun+predicate"),
                );
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ばかり",
                        &[],
                        "bakari",
                        "している。",
                        "子供たちはゲーム",
                    ),
                    &format!("{input} on bakari[3] noun+predicate"),
                );
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ばかり",
                        &[],
                        "bakari",
                        "過ごしています。",
                        "最近家で",
                    ),
                    &format!("{input} on bakari[4] noun+predicate"),
                );
            });
        }
        // Still AlmostRight(contrast) on te-form host + sentence-final after
        each_prefix("ばかりだ", |input| {
            assert_almost(
                grade(input, "ばかりいる", &[], "bakari", "。", "遊んで"),
                "contrast",
                input,
            );
        });
        each_prefix("ばっかりだ", |input| {
            assert_almost(
                grade(input, "ばかりいる", &[], "bakari", "ね。", "読んで"),
                "contrast",
                input,
            );
        });
    }

    /// Re-review 3 P3: ばっかりいます on a polite ばかりいます card names
    /// the card's actual wanted form, not hardcoded ばかりいる.
    #[test]
    fn r3_p3_bakkari_hint_uses_polite_wanted() {
        let o = grade(
            "ばっかりいます",
            "ばかりいます",
            &[],
            "bakari",
            "。",
            "言って",
        );
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("ばっかり") && hint.contains("ばかりいます"),
                    "hint must name polite wanted ばかりいます, got {hint}"
                );
                assert!(
                    !hint.contains("ばかりいる."),
                    "must not hardcode plain ばかりいる when card wants polite: {hint}"
                );
            }
            other => panic!("expected AlmostRight register, got {other:?}"),
        }
        // Plain te-iru card still wants ばかりいる
        let o = grade("ばっかりいる", "ばかりいる", &[], "bakari", "。", "遊んで");
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(
                    hint.contains("ばかりいる"),
                    "plain te-iru card wants ばかりいる: {hint}"
                );
            }
            other => panic!("expected AlmostRight register, got {other:?}"),
        }
    }

    #[test]
    fn p2_r2_predicative_on_attr_adv_incorrect() {
        for form in ["がちです", "がちだった", "がちでした"] {
            assert_incorrect_not_typo(
                grade(
                    form,
                    "がちな",
                    &["がちの"],
                    "gachi",
                    "天気が続いている。",
                    "曇り",
                ),
                form,
            );
            assert_incorrect_not_typo(
                grade(form, "がちに", &[], "gachi", "笑った。", "遠慮"),
                form,
            );
        }
    }

    #[test]
    fn p2_4_casual_card_register_near() {
        // Neutral ばかり on bakari[5] ばっかり card
        assert_almost(
            grade_hint(
                "ばかり",
                "ばっかり",
                &[],
                "bakari",
                "だよ。",
                "週末は寝て",
                "casual",
            ),
            "register",
            "ばかり on ばっかり card",
        );
        // Neutral だけでなく on だけじゃなく card
        assert_almost(
            grade_hint(
                "だけでなく",
                "だけじゃなく",
                &[],
                "dake-de-naku",
                "、優しいよ。",
                "頭がいい",
                "casual",
            ),
            "register",
            "だけでなく on だけじゃなく",
        );
        assert_almost(
            grade_hint(
                "だけではなく",
                "だけじゃなく",
                &[],
                "dake-de-naku",
                "、優しいよ。",
                "頭がいい",
                "casual",
            ),
            "register",
            "だけではなく on だけじゃなく",
        );
    }

    // -----------------------------------------------------------------------
    // Part 2: sae / ue-ni / ppanashi / contrast-bakari-dake-shika
    // -----------------------------------------------------------------------

    #[test]
    fn sae_correct_formation_and_contrast() {
        each_prefix("さえ", |input| {
            assert_correct(
                grade(input, "さえ", &[], "sae", "知っている。", "子供"),
                input,
            );
        });
        for form in [
            "がさえ",
            "をさえ",
            "のさえ",
            "さえに",
            "さえで",
            "食べるさえ",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "さえ", &[], "sae", "知っている。", "子供"),
                    input,
                );
            });
        }
        each_prefix("も", |input| {
            assert_almost(
                grade(input, "さえ", &[], "sae", "知っている。", "子供"),
                "contrast",
                input,
            );
        });
        each_prefix("でも", |input| {
            assert_almost(
                grade(input, "さえ", &[], "sae", "知っている。", "子供"),
                "contrast",
                input,
            );
        });
        each_prefix("でさえ", |input| {
            assert_correct(
                grade(input, "さえ", &[], "sae", "知っている。", "子供"),
                input,
            );
        });
        // sae[3]: jp_before already ends in で — bare でさえ / でも must not double.
        for form in ["でさえ", "でも", "家ででも"] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "さえ", &[], "sae", "休めない。", "家で"),
                    input,
                );
            });
        }
        each_prefix("さえ", |input| {
            assert_correct(
                grade(input, "さえ", &[], "sae", "休めない。", "家で"),
                input,
            );
        });
    }

    #[test]
    fn ue_ni_correct_formation_and_contrast() {
        each_prefix("うえに", |input| {
            assert_correct(
                grade(input, "うえに", &["上に"], "ue-ni", "、おいしい。", "安い"),
                input,
            );
        });
        each_prefix("上に", |input| {
            assert_correct(
                grade(input, "うえに", &["上に"], "ue-ni", "、おいしい。", "安い"),
                input,
            );
        });
        for form in [
            "だうえに",
            "ますうえに",
            "てうえに",
            "病気うえに",
            "親切うえに",
            "親切だうえに",
            "病気だうえに",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "うえに", &[], "ue-ni", "、忙しい。", "病気の"),
                    input,
                );
            });
        }
        each_prefix("だけでなく", |input| {
            assert_almost(
                grade(input, "うえに", &[], "ue-ni", "、おいしい。", "安い"),
                "contrast",
                input,
            );
        });
        each_prefix("し", |input| {
            assert_almost(
                grade(input, "うえに", &[], "ue-ni", "、おいしい。", "安い"),
                "contrast",
                input,
            );
        });
        for form in [
            "猫だけでなく",
            "だけでなくxyz",
            "すし",
            "はし",
            "もし",
            "よし",
            "なし",
            "っ放し",
            "さえに",
            "うえにx",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "うえに", &[], "ue-ni", "、おいしい。", "安い"),
                    input,
                );
            });
        }
        // Wrong-host 安いし on a non-安い card.
        each_prefix("安いし", |input| {
            assert_incorrect_not_typo(
                grade(input, "うえに", &[], "ue-ni", "、忙しい。", "病気の"),
                input,
            );
        });
        // Matching host + し is still contrast.
        each_prefix("安いし", |input| {
            assert_almost(
                grade(input, "うえに", &[], "ue-ni", "、おいしい。", "安い"),
                "contrast",
                input,
            );
        });
        // ue-ni[3]: なし must not split as host な + し → contrast.
        each_prefix("なし", |input| {
            assert_incorrect_not_typo(
                grade(input, "うえに", &[], "ue-ni", "、面白い。", "親切な"),
                input,
            );
        });
    }

    #[test]
    fn ppanashi_correct_formation_register_contrast() {
        each_prefix("っぱなし", |input| {
            assert_correct(
                grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                input,
            );
        });
        for form in [
            "開けるっぱなし",
            "開けてっぱなし",
            "開けたっぱなし",
            "開けないっぱなし",
            "電気っぱなし",
            "っぱなしな",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                    input,
                );
            });
        }
        each_prefix("っぱなしです", |input| {
            assert_almost(
                grade(input, "っぱなしだ", &[], "ppanashi", "。", "出し"),
                "register",
                input,
            );
        });
        each_prefix("たまま", |input| {
            assert_incorrect_not_typo(
                grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                input,
            );
        });
        each_prefix("まま", |input| {
            assert_almost(
                grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                "contrast",
                input,
            );
        });
        for form in ["猫まま", "犬のまま", "ままxyz", "開けるまま", "つけたまま"]
        {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                    input,
                );
            });
        }
        each_prefix("っ放し", |input| {
            assert_correct(
                grade(
                    input,
                    "っぱなし",
                    &["っ放し"],
                    "ppanashi",
                    "にする。",
                    "開け",
                ),
                input,
            );
        });
        for (form, after, before) in [
            ("っぱなしだ", "にする。", "開け"),
            ("っぱなしだ", "だ。", "出し"),
            ("っぱなしだ", "で足が痛い。", "立ち"),
            ("っぱなしだ", "の窓から風が入る。", "開け"),
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(input, "っぱなし", &[], "ppanashi", after, before),
                    input,
                );
            });
        }
    }

    #[test]
    fn ppanashi_mama_contrast_requires_past_host() {
        // Bare たまま has no verb host — Incorrect on every ppanashi ます-stem card.
        for (after, before) in [
            ("にする。", "開け"),
            ("にして寝た。", "つけ"),
            ("だ。", "出し"),
            ("で足が痛い。", "立ち"),
            ("です。", "つけ"),
            ("の窓から風が入る。", "開け"),
        ] {
            each_prefix("たまま", |input| {
                assert_incorrect_not_typo(
                    grade(input, "っぱなし", &["っ放し"], "ppanashi", after, before),
                    input,
                );
            });
            each_prefix("まま", |input| {
                assert_almost(
                    grade(input, "っぱなし", &["っ放し"], "ppanashi", after, before),
                    "contrast",
                    input,
                );
            });
        }
        for (form, after, before) in [
            ("開けたまま", "にする。", "開け"),
            ("つけたまま", "にして寝た。", "つけ"),
            ("出したまま", "だ。", "出し"),
            ("立ったまま", "で足が痛い。", "立ち"),
            ("つけたまま", "です。", "つけ"),
            ("開けたまま", "の窓から風が入る。", "開け"),
        ] {
            each_prefix(form, |input| {
                assert_almost(
                    grade(input, "っぱなし", &["っ放し"], "ppanashi", after, before),
                    "contrast",
                    input,
                );
            });
        }
        each_prefix("つけたまま", |input| {
            assert_incorrect_not_typo(
                grade(input, "っぱなし", &[], "ppanashi", "にする。", "開け"),
                input,
            );
        });
        each_prefix("立ちたまま", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "っぱなし",
                    &["っ放し"],
                    "ppanashi",
                    "で足が痛い。",
                    "立ち",
                ),
                input,
            );
        });
        each_prefix("たちたまま", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "っぱなし",
                    &["っ放し"],
                    "ppanashi",
                    "で足が痛い。",
                    "立ち",
                ),
                input,
            );
        });
    }

    #[test]
    fn contrast_bakari_dake_shika_grader() {
        each_prefix("ばかり", |input| {
            assert_correct(
                grade(
                    input,
                    "ばかり",
                    &[],
                    "contrast-bakari-dake-shika",
                    "している。",
                    "弟はゲーム",
                ),
                input,
            );
        });
        each_prefix("だけ", |input| {
            assert_almost(
                grade(
                    input,
                    "ばかり",
                    &[],
                    "contrast-bakari-dake-shika",
                    "している。",
                    "弟はゲーム",
                ),
                "contrast",
                input,
            );
        });
        for form in [
            "猫ばかり",
            "犬だけ",
            "関係ないばっかり",
            "ゲームがばかり",
            "だけではなく",
            "だけx",
            "ばっかりxyz",
            "ばかりx",
            "水ばかり",
        ] {
            each_prefix(form, |input| {
                assert_incorrect_not_typo(
                    grade(
                        input,
                        "ばかり",
                        &[],
                        "contrast-bakari-dake-shika",
                        "している。",
                        "弟はゲーム",
                    ),
                    input,
                );
            });
        }
        each_prefix("しか", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "だけ",
                    &[],
                    "contrast-bakari-dake-shika",
                    "飲みます。",
                    "朝はコーヒー",
                ),
                input,
            );
        });
        each_prefix("だけ", |input| {
            assert_almost(
                grade(
                    input,
                    "しか",
                    &[],
                    "contrast-bakari-dake-shika",
                    "ありません。",
                    "財布に千円",
                ),
                "contrast",
                input,
            );
        });
        each_prefix("しかあります", |input| {
            assert_incorrect_not_typo(
                grade(
                    input,
                    "しか",
                    &[],
                    "contrast-bakari-dake-shika",
                    "。",
                    "千円",
                ),
                input,
            );
        });
        each_prefix("ばっかり", |input| {
            assert_almost(
                grade(
                    input,
                    "ばかり",
                    &[],
                    "contrast-bakari-dake-shika",
                    "している。",
                    "弟はゲーム",
                ),
                "register",
                input,
            );
        });
    }
}
