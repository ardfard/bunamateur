//! Unit 20 grading: 〜について / 〜に関して / 〜に対して / 〜にとって /
//! `contrast-topic-phrases` / 〜として / 〜によって / 〜によると / 〜に比べて.
//!
//! Strictly gated on `is_unit20_slug(grammar_slug)` so Units 1–19 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `chars`
//! (never byte indexes into multibyte UTF-8).
//!
//! # Design decisions
//! - **就いて**: silently accepted as a Correct-equivalent of について forms.
//!   `unit20_grade_input` rewrites `に就いて` / `に就いての` → `について` /
//!   `についての` after decorative-prefix strip, so bare and emoji-prefixed 就いて
//!   answers hit the exact Correct path. `try_unit20_emoji_exact_correct` also maps
//!   remaining 就いて forms onto matching について targets as defense in depth.
//! - **Multibyte-safe indexing**: decorative strip and all comparisons walk
//!   `char_indices` / `chars` / `strip_prefix` / `ends_with` on `&str` slices — never
//!   raw byte indexes into multibyte UTF-8.
//! - **Register vs Incorrect** (part 1):
//!   - について ↔ に関して (and polite につきまして / に関しまして) are
//!     **AlmostRight[`register`]** near-misses — same “about/concerning” meaning,
//!     different formality. Never hard Incorrect; never typo.
//!   - Cross-meaning mix-ups (について/に関して ↔ に対して ↔ にとって) are hard
//!     **Incorrect** (structural), intercepting the generic CONFUSABLE synonym path
//!     and typo forgiveness.
//! - **Formation** errors (missing の / bare connective before a noun / ×に関するの /
//!   clause+に対して without の / ×にとして / bare として before noun / ×によって+N
//!   when target is による / ×に比べで / ×を比べて) are host-derived hard Incorrect —
//!   not register and not typo.
//!
//! # Part 2 decisions
//! - **として**: としての / としては are Correct when listed as targets/alts.
//!   ×Nにとして and ×として+noun (missing の) are hard Incorrect. On **としての**
//!   cards, として / としては / としても are hard Incorrect. **としても** on a role
//!   として card is **AlmostRight[`synonym`]** (“as (role) → として”); on a
//!   としては card the hint names としては. Reverse: **としては** on a plain
//!   として card is **AlmostRight[`synonym`]** naming として. Bare として on a
//!   としては-only card is **AlmostRight[`synonym`]** (not Correct).
//! - **によって vs によると**: cross-sense mix-ups are hard Incorrect (structural),
//!   never typo — English cues on cards pin the intended sense. Hints for related
//!   near-misses name the card's own target form via `display_form` / `wanted_display`.
//! - **Agent に on creation/discovery によって cards**: plain に is hard **Incorrect**
//!   (not register, not typo). Creation/discovery passives mark the agent with
//!   によって (書く / 設計する / 発明する / 建てる / 作る / 描く / 発見する, …), not に.
//!   Detect via hint cues (`written by (agent` / `agent, passive` / creation cues)
//!   **or** `jp_after` looking like a creation/discovery passive. Everyday に passives
//!   stay taught in contrast text only; non-creation によって cards do not special-case
//!   bare に beyond ordinary Incorrect.
//! - **によっては cards**: typing によって / により is **AlmostRight[`synonym`]**
//!   (hint names によっては, e.g. “On some days → によっては”) — never hard Incorrect
//!   and never typo/register for that near-miss. Reverse: **によっては** on a
//!   plain によって card is **AlmostRight[`synonym`]** naming によって.
//! - **によると / によれば / によりますと**: Correct when listed as alts (polite
//!   broadcast によりますと shares meaning with によると). によって on these cards
//!   is hard Incorrect (never typo).
//! - **に比べて family**: に比べて / に比べると / に比べ / と比べて / と比べると /
//!   と比べ / に比べれば / に比べたら (and と比べれば / と比べたら via silent rewrite)
//!   are Correct when listed or rewritten onto an accepted form. より / よりも on
//!   these cards are **AlmostRight[`synonym`]** (“compared to → に比べて”).
//!   ×に比べで / ×を比べて are hard Incorrect. Inputs that start with に比べ /
//!   と比べ / にくらべ / とくらべ but are not an exact accepted form (に比べた /
//!   に比べる / …) are hard Incorrect — never typo AlmostRight.
//! - **によって means/cause cards**: bare で is **AlmostRight[`register`]** with a
//!   hint naming によって (internet / earthquake means). Not used on varies-by or
//!   creation agent cards.
//! - **による + N**: Correct; ×によって before a noun when the card drills による is
//!   hard Incorrect. により / によっては are Correct when listed as alts.

/// Unit 20 grammar slugs (topic / standpoint / contrast / part-2 phrases).
const UNIT20_SLUGS: &[&str] = &[
    "ni-tsuite",
    "ni-kanshite",
    "ni-taishite",
    "ni-totte",
    "contrast-topic-phrases",
    "to-shite",
    "ni-yotte",
    "ni-yoru-to",
    "ni-kurabete",
];

fn is_unit20_slug(slug: &str) -> bool {
    UNIT20_SLUGS.contains(&slug)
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

/// Plain `jp_before` / `jp_after` matching `grade_answer`'s normalization (ruby stripped + kana fold).
fn plain_jp_context(s: &str) -> String {
    super::normalize_jp(&crate::nlp::strip_ruby_text(s))
}

/// Pedagogical display spelling for hints (kanji forms preferred over `normalize_jp` folds).
fn display_form(norm: &str) -> &str {
    match norm {
        "にかかして" => "に関して",
        "にかかしての" => "に関しての",
        "にかかしまして" => "に関しまして",
        "にかかする" => "に関する",
        "にかかするの" => "に関するの",
        "にかんして" => "に関して",
        "にかんしての" => "に関しての",
        "にかんしまして" => "に関しまして",
        "にかんする" => "に関する",
        "にかんするの" => "に関するの",
        "にたいして" => "に対して",
        "にたいし" => "に対し",
        "にたいする" => "に対する",
        "にたいしての" => "に対しての",
        "に就いて" => "について",
        "に就いての" => "についての",
        "にくらべて" => "に比べて",
        "にくらべると" => "に比べると",
        "にくらべ" => "に比べ",
        "にくらべれば" => "に比べれば",
        "にくらべたら" => "に比べたら",
        "とくらべて" => "と比べて",
        "とくらべると" => "と比べると",
        "とくらべ" => "と比べ",
        "とくらべれば" => "と比べれば",
        "とくらべたら" => "と比べたら",
        "にくらべで" => "に比べで",
        "をくらべて" => "を比べて",
        "によりますと" => "によりますと",
        other => other,
    }
}

fn wanted_display(targets: &[String]) -> String {
    targets
        .first()
        .map(|t| display_form(t).to_string())
        .unwrap_or_else(|| "について".to_string())
}

/// Silent Correct-equivalent: 就いて ↔ ついて (after decorative strip / normalize).
fn rewrite_tsuide_kanji(s: &str) -> String {
    if let Some(rest) = s.strip_prefix("に就いての") {
        return format!("についての{rest}");
    }
    if let Some(rest) = s.strip_prefix("に就いて") {
        return format!("について{rest}");
    }
    if let Some(rest) = s.strip_prefix("就いての") {
        return format!("ついての{rest}");
    }
    if let Some(rest) = s.strip_prefix("就いて") {
        return format!("ついて{rest}");
    }
    s.to_string()
}

/// Silent Correct-equivalents for the に比べて family (input already 比→くら folded).
/// Maps conditional / truncated near-forms onto a canonical listed surface.
fn rewrite_kurabete_equivalent(s: &str) -> String {
    match s {
        "とくらべれば" | "とくらべたら" => "とくらべて".to_string(),
        "にくらべれば" | "にくらべたら" => "にくらべて".to_string(),
        "とくらべ" => "とくらべて".to_string(),
        _ => s.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopicFamily {
    Tsuite,
    Kanshite,
    Taishite,
    Totte,
    ToShite,
    NiYotte,
    NiYoruTo,
    NiKurabete,
}

/// Longest-suffix family detect on already-normalized input.
fn topic_family(s: &str) -> Option<TopicFamily> {
    // Longest / most specific first.
    const TSUITE: &[&str] = &[
        "についての",
        "について",
        "につきまして",
        "につき",
        "に就いての",
        "に就いて",
    ];
    const KANSHITE: &[&str] = &[
        "にかかするの",
        "にかかしまして",
        "にかかしての",
        "にかかする",
        "にかかして",
        "にかんするの",
        "にかんしまして",
        "にかんしての",
        "にかんする",
        "にかんして",
        "に関するの",
        "に関しまして",
        "に関しての",
        "に関する",
        "に関して",
    ];
    const TAISHITE: &[&str] = &[
        "にたいしての",
        "にたいする",
        "にたいして",
        "にたいし",
        "に対しての",
        "に対する",
        "に対して",
        "に対し",
    ];
    const TOTTE: &[&str] = &["にとっての", "にとって"];
    // Part 2 — do not treat としても as this lesson's として family (synonym near-miss instead).
    const TOSHITE: &[&str] = &["としての", "としては", "として"];
    // によると before によって so "によると" is not mis-read as NiYotte via "によって" suffix.
    // によりますと before により so polite broadcast is not mis-read as NiYotte.
    const NIYORUTO: &[&str] = &["によりますと", "によると", "によれば"];
    const NIYOTTE: &[&str] = &["によっては", "によって", "により", "による"];
    const KURABETE: &[&str] = &[
        "にくらべると",
        "にくらべれば",
        "にくらべたら",
        "にくらべて",
        "にくらべ",
        "とくらべると",
        "とくらべれば",
        "とくらべたら",
        "とくらべて",
        "とくらべ",
        "に比べると",
        "に比べれば",
        "に比べたら",
        "に比べて",
        "に比べ",
        "と比べると",
        "と比べれば",
        "と比べたら",
        "と比べて",
        "と比べ",
    ];

    let mut best: Option<(usize, TopicFamily)> = None;
    let consider = |forms: &[&str], fam: TopicFamily, best: &mut Option<(usize, TopicFamily)>| {
        for &f in forms {
            if (s == f || s.ends_with(f))
                && best.map(|(n, _)| f.chars().count() > n).unwrap_or(true)
            {
                *best = Some((f.chars().count(), fam));
            }
        }
    };
    consider(TSUITE, TopicFamily::Tsuite, &mut best);
    consider(KANSHITE, TopicFamily::Kanshite, &mut best);
    consider(TAISHITE, TopicFamily::Taishite, &mut best);
    consider(TOTTE, TopicFamily::Totte, &mut best);
    consider(TOSHITE, TopicFamily::ToShite, &mut best);
    // Check によると before によって (same length preference is by char count; によると is longer).
    consider(NIYORUTO, TopicFamily::NiYoruTo, &mut best);
    consider(NIYOTTE, TopicFamily::NiYotte, &mut best);
    consider(KURABETE, TopicFamily::NiKurabete, &mut best);
    best.map(|(_, f)| f)
}

fn target_family(targets: &[String]) -> Option<TopicFamily> {
    for t in targets {
        if let Some(f) = topic_family(t) {
            return Some(f);
        }
    }
    None
}

fn ends_with_u_row(s: &str) -> bool {
    s.chars().next_back().is_some_and(|c| {
        matches!(
            c,
            'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'る'
        )
    })
}

fn host_looks_like_verb(host: &str) -> bool {
    !host.is_empty()
        && (ends_with_u_row(host)
            || host.ends_with('た')
            || host.ends_with("んだ")
            || host.ends_with("いだ")
            || host.ends_with('だ')
            || host.ends_with("ない")
            || host.ends_with("なかった")
            || host.ends_with("ている")
            || host.ends_with("ていた")
            || host.ends_with("できる")
            || host.ends_with("出来る"))
}

fn host_looks_like_i_adj(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    // Plain い-adjective (including ない / かった).
    host.ends_with('い')
        || host.ends_with("かった")
        || host.ends_with("くない")
        || host.ends_with("くなかった")
}

fn after_looks_like_noun_continuation(after: &str) -> bool {
    let trimmed = after.trim_start_matches(char::is_whitespace);
    let Some(c) = trimmed.chars().next() else {
        return false;
    };
    if matches!(
        c,
        '。' | '！' | '？' | '!' | '?' | '、' | ',' | '」' | '』' | '）' | ')' | '…' | '，'
    ) {
        return false;
    }
    is_kana_char(c) || is_cjk_char(c)
}

fn is_noun_modifier_target(t: &str) -> bool {
    matches!(
        t,
        "についての"
            | "にとっての"
            | "にたいする"
            | "に対する"
            | "にたいしての"
            | "に対しての"
            | "にかかする"
            | "に関する"
            | "にかんする"
            | "にかかしての"
            | "に関しての"
            | "にかんしての"
            | "としての"
            | "による"
    )
}

fn bare_connective_for_modifier_target(s: &str, target: &str) -> bool {
    match target {
        "についての" => matches!(s, "について" | "に就いて" | "につき"),
        "にとっての" => s == "にとって",
        "にたいする" | "に対する" => {
            // に対しての is also Correct as a noun-modifier — not a formation miss.
            matches!(s, "にたいして" | "に対して" | "にたいし" | "に対し")
        }
        "にたいしての" | "に対しての" => {
            matches!(s, "にたいして" | "に対して" | "にたいし" | "に対し")
        }
        "にかかする" | "に関する" | "にかんする" => {
            matches!(
                s,
                "にかかして"
                    | "に関して"
                    | "にかんして"
                    | "にかかしまして"
                    | "に関しまして"
                    | "にかんしまして"
            )
        }
        "にかかしての" | "に関しての" | "にかんしての" => {
            matches!(
                s,
                "にかかして"
                    | "に関して"
                    | "にかんして"
                    | "にかかしまして"
                    | "に関しまして"
                    | "にかんしまして"
            )
        }
        "としての" => s == "として",
        // ×によって / ×により before a noun when the card drills による.
        "による" => matches!(s, "によって" | "により" | "によっては"),
        _ => false,
    }
}

/// ×Nにとして — extra に before として (formation; never typo).
fn is_malformed_ni_toshite(s: &str) -> bool {
    s == "にとして" || s.ends_with("にとして")
}

/// ×に比べで / ×を比べて (and normalized folds) — wrong particle / main-verb compare.
fn is_kurabete_formation_error(s: &str) -> bool {
    matches!(
        s,
        "にくらべで" | "に比べで" | "をくらべて" | "を比べて" | "をくらべると" | "を比べると"
    ) || s.ends_with("にくらべで")
        || s.ends_with("に比べで")
        || s.ends_with("をくらべて")
        || s.ends_with("を比べて")
}

/// Accepted に比べて-family surface forms (after くらべ→比べ rewrite).
fn is_kurabete_accepted_form(s: &str) -> bool {
    matches!(
        s,
        "に比べて"
            | "に比べると"
            | "に比べ"
            | "に比べれば"
            | "に比べたら"
            | "と比べて"
            | "と比べると"
            | "と比べ"
            | "と比べれば"
            | "と比べたら"
            | "にくらべて"
            | "にくらべると"
            | "にくらべ"
            | "にくらべれば"
            | "にくらべたら"
            | "とくらべて"
            | "とくらべると"
            | "とくらべ"
            | "とくらべれば"
            | "とくらべたら"
    )
}

/// Conjugation leftovers / non-exact family forms (に比べた / に比べる / …).
/// These must be hard Incorrect on ni-kurabete cards — never typo AlmostRight.
fn is_kurabete_family_non_exact(s: &str) -> bool {
    if is_kurabete_accepted_form(s) {
        return false;
    }
    s.starts_with("に比べ")
        || s.starts_with("と比べ")
        || s.starts_with("にくらべ")
        || s.starts_with("とくらべ")
}

/// English / surface cues that pin creation/discovery agent passives (によって, not に).
fn creation_agent_cue(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("written by (agent")
        || h.contains("written by")
        || h.contains("created by")
        || h.contains("discovered by")
        || h.contains("invented by")
        || h.contains("designed by")
        || h.contains("built by")
        || h.contains("composed by")
        || h.contains("painted by")
        || h.contains("by (agent")
        || h.contains("agent, passive")
        || h.contains("agent passive")
        || (h.contains("creation") && h.contains("passive"))
        || (h.contains("discovery") && h.contains("passive"))
        || hint.contains("書かれた")
        || hint.contains("作られた")
        || hint.contains("発見")
}

/// `jp_after` (already ruby-stripped + kana-folded) looks like a creation/discovery passive.
fn creation_passive_after(after: &str) -> bool {
    const CUES: &[&str] = &[
        // 書く
        "書かれた",
        "書かれました",
        "書かれ",
        "かかれた",
        "かかれました",
        // 作る
        "作られた",
        "作られました",
        "つくられた",
        "つくられました",
        // 発明する
        "発明された",
        "発明されました",
        "はつめいされた",
        "はつめいされました",
        // 発見する
        "発見された",
        "発見されました",
        "はっけんされた",
        "はっけんされました",
        // 設計する
        "設計された",
        "設計されました",
        "せっけいされた",
        "せっけいされました",
        // 建てる
        "建てられた",
        "建てられました",
        "たてられた",
        "たてられました",
        // 描く
        "描かれた",
        "描かれました",
        "えがかれた",
        "えがかれました",
    ];
    CUES.iter().any(|c| after.contains(c))
}

fn is_creation_yotte_card(hint: &str, after: &str, targets: &[String]) -> bool {
    matches!(target_family(targets), Some(TopicFamily::NiYotte))
        && (creation_agent_cue(hint) || creation_passive_after(after))
}

fn means_cause_yotte_cue(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("by means of")
        || h.contains("due to")
        || h.contains("means/cause")
        || h.contains("means ·")
        || h.contains("means /")
}

fn niyotte_wa_target(targets: &[String]) -> bool {
    targets
        .iter()
        .any(|t| t.as_str() == "によっては" || display_form(t) == "によっては")
}

fn is_malformed_kansuru_no(s: &str) -> bool {
    s == "にかかするの"
        || s == "に関するの"
        || s.ends_with("にかかするの")
        || s.ends_with("に関するの")
}

fn is_tsuite_surface(s: &str) -> bool {
    matches!(topic_family(s), Some(TopicFamily::Tsuite))
        || matches!(
            s,
            "について" | "についての" | "につきまして" | "につき" | "に就いて" | "に就いての"
        )
}

fn is_kanshite_surface(s: &str) -> bool {
    matches!(topic_family(s), Some(TopicFamily::Kanshite))
}

fn is_polite_tsukimashite(s: &str) -> bool {
    s == "につきまして" || s.ends_with("につきまして")
}

fn is_polite_kanshimashite(s: &str) -> bool {
    matches!(s, "にかかしまして" | "に関しまして" | "にかんしまして")
        || s.ends_with("にかかしまして")
        || s.ends_with("に関しまして")
        || s.ends_with("にかんしまして")
}

fn formal_register_cue(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("formal")
        || h.contains("written")
        || h.contains("notice")
        || h.contains("email")
        || h.contains("client")
        || h.contains("business")
        || h.contains("official")
        || hint.contains("正式")
        || hint.contains("文書")
        || hint.contains("通知")
        || hint.contains("お客様")
}

fn casual_register_cue(hint: &str) -> bool {
    let h = hint.to_ascii_lowercase();
    h.contains("casual")
        || h.contains("conversation")
        || h.contains("friend")
        || h.contains("chatting")
        || h.contains("chat")
        || h.contains("spoken")
        || hint.contains("会話")
        || hint.contains("友達")
}

/// Meaning mix-up: hard Incorrect (never typo / never register).
fn is_meaning_mixup(s: &str, targets: &[String], grammar_slug: &str) -> bool {
    let Some(tf) = target_family(targets) else {
        // contrast cards may list mixed targets; fall through per-target below
        if grammar_slug != "contrast-topic-phrases" {
            return false;
        }
        return false;
    };
    let Some(uf) = topic_family(s) else {
        return false;
    };
    match (tf, uf) {
        // Same family or について ↔ に関して register pair → not a meaning mix-up.
        (a, b) if a == b => false,
        (TopicFamily::Tsuite, TopicFamily::Kanshite)
        | (TopicFamily::Kanshite, TopicFamily::Tsuite) => false,
        // Everything else across the four families is a meaning error.
        _ => true,
    }
}

fn is_formation_structural_error(s: &str, targets: &[String], before: &str, after: &str) -> bool {
    // ×に関するの is always malformed.
    if is_malformed_kansuru_no(s) {
        return true;
    }

    // ×Nにとして (extra に) — hard Incorrect on として cards.
    if is_malformed_ni_toshite(s)
        && targets
            .iter()
            .any(|t| matches!(topic_family(t), Some(TopicFamily::ToShite)))
    {
        return true;
    }

    // ×に比べで / ×を比べて on に比べて cards.
    if is_kurabete_formation_error(s)
        && targets
            .iter()
            .any(|t| matches!(topic_family(t), Some(TopicFamily::NiKurabete)))
    {
        return true;
    }

    // に比べた / に比べる / … — family prefix but not an exact alternate → Incorrect.
    if is_kurabete_family_non_exact(s)
        && targets
            .iter()
            .any(|t| matches!(topic_family(t), Some(TopicFamily::NiKurabete)))
        && !targets
            .iter()
            .any(|t| t.as_str() == s || display_form(t) == s)
    {
        return true;
    }

    // としての cards: として / としては / としても are wrong before a noun head.
    if targets.iter().any(|t| t.as_str() == "としての")
        && matches!(s, "として" | "としては" | "としても")
    {
        return true;
    }

    // ×Nのについて / ×Nをに関して / ×だにとって: stray particle before a topic phrase.
    // These must not fall through to AlmostRight[register] via suffix family match.
    if !targets.iter().any(|t| t == s)
        && let Some(rest) = s.strip_prefix(['の', 'を', 'だ'])
        && rest.starts_with('に')
        && topic_family(rest).is_some()
    {
        return true;
    }

    // Missing の / bare connective when the card drills a noun-modifier form and
    // `jp_after` continues as a noun.
    if after_looks_like_noun_continuation(after) {
        for t in targets {
            if is_noun_modifier_target(t) && bare_connective_for_modifier_target(s, t) {
                return true;
            }
        }
        // Also: user wrote bare について/に関して/に対して before a noun when any
        // target is the の/する modifier form of that family.
        // について and に関して share the "about" slot: bare either family before a
        // noun-mod target is formation Incorrect (not register AlmostRight).
        if let Some(uf) = topic_family(s) {
            let bare = matches!(
                s,
                "について"
                    | "に就いて"
                    | "にかかして"
                    | "に関して"
                    | "にかんして"
                    | "にたいして"
                    | "に対して"
                    | "にたいし"
                    | "に対し"
                    | "にとって"
                    | "として"
                    | "によって"
                    | "により"
            );
            if bare {
                let needs_mod = targets.iter().any(|t| match uf {
                    TopicFamily::Tsuite | TopicFamily::Kanshite => matches!(
                        t.as_str(),
                        "についての"
                            | "にかかする"
                            | "に関する"
                            | "にかんする"
                            | "にかかしての"
                            | "に関しての"
                            | "にかんしての"
                    ),
                    TopicFamily::Taishite => {
                        matches!(
                            t.as_str(),
                            "にたいする" | "に対する" | "にたいしての" | "に対しての"
                        )
                    }
                    TopicFamily::Totte => t == "にとっての",
                    TopicFamily::ToShite => t == "としての",
                    TopicFamily::NiYotte => t == "による",
                    TopicFamily::NiYoruTo | TopicFamily::NiKurabete => false,
                });
                if needs_mod {
                    return true;
                }
            }
        }
    }

    // Clause + に対して without の for contrast: before ends with い-adj / plain
    // verb/copula and does not already supply の.
    if matches!(topic_family(s), Some(TopicFamily::Taishite))
        && !s.starts_with('の')
        && !before.ends_with('の')
        && (host_looks_like_i_adj(before)
            || host_looks_like_verb(before)
            || before.ends_with("です")
            || before.ends_with('だ'))
        && targets
            .iter()
            .any(|t| matches!(topic_family(t), Some(TopicFamily::Taishite)))
    {
        // Noun hosts (お客様, 質問, …) are fine with bare に対して — only clause-like
        // before-forms need の.
        // Noun-like: ends with CJK/kana but not verb/i-adj/copula — already excluded.
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
/// Also maps remaining 就いて forms onto matching について targets.
pub(super) fn try_unit20_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit20_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    let rewritten = rewrite_kurabete_equivalent(&rewrite_tsuide_kanji(stripped));

    // Emoji/decorative prefix exact.
    if stripped != norm_in && !stripped.is_empty() {
        if let Some(t) = targets.iter().find(|t| t.as_str() == rewritten.as_str()) {
            return Some(t.clone());
        }
        if let Some(t) = targets.iter().find(|t| t.as_str() == stripped) {
            return Some(t.clone());
        }
    }

    // 就いて / 比べ near-forms → Correct even without emoji (defense in depth if
    // grade_input did not rewrite, or if called standalone in tests).
    if (rewritten != stripped || rewritten != norm_in)
        && let Some(t) = targets.iter().find(|t| t.as_str() == rewritten.as_str())
    {
        return Some(t.clone());
    }
    None
}

/// Unit 20 hard `Incorrect` formation / meaning-mixup errors (before near-miss and confusable).
pub(super) fn is_unit20_structural_error(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    jp_after: &str,
    jp_before: &str,
) -> bool {
    if !is_unit20_slug(grammar_slug) {
        return false;
    }
    let s0 = strip_decorative_prefix(norm_in);
    if s0.is_empty() {
        return false;
    }
    let s = rewrite_kurabete_equivalent(&rewrite_tsuide_kanji(s0));
    let before = plain_jp_context(jp_before);
    let after = plain_jp_context(jp_after);

    if is_formation_structural_error(&s, targets, &before, &after) {
        return true;
    }
    if is_meaning_mixup(&s, targets, grammar_slug) {
        return true;
    }
    // Agent に on creation/discovery によって cards → hard Incorrect (never soft-grade).
    if s == "に" && is_creation_yotte_card(hint, &after, targets) {
        return true;
    }
    false
}

/// Unit 20 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit20_near_miss(
    norm_in: &str,
    targets: &[String],
    hint: &str,
    grammar_slug: &str,
    _jp_after: &str,
    _jp_before: &str,
) -> Option<(String, &'static str)> {
    if !is_unit20_slug(grammar_slug) {
        return None;
    }
    let s0 = strip_decorative_prefix(norm_in);
    if s0.is_empty() {
        return None;
    }
    let s = rewrite_kurabete_equivalent(&rewrite_tsuide_kanji(s0));
    let wanted = wanted_display(targets);
    let tf = target_family(targets);

    // NEVER AlmostRight for malformed formation / kurabete conjugation leftovers.
    if is_malformed_kansuru_no(&s)
        || is_malformed_ni_toshite(&s)
        || is_kurabete_formation_error(&s)
        || (matches!(tf, Some(TopicFamily::NiKurabete)) && is_kurabete_family_non_exact(&s))
    {
        return None;
    }

    // Agent に on creation/discovery によって is hard Incorrect (structural) — never soft-grade.
    // (Handled in `is_unit20_structural_error`; keep near-miss clear of typo/register paths.)

    // によっては card: によって / により → AlmostRight[synonym] (never Incorrect / typo / register).
    if niyotte_wa_target(targets) && matches!(s.as_str(), "によって" | "により") {
        let lead = if hint.to_ascii_lowercase().contains("some day") {
            "On some days"
        } else {
            "Depending on the case"
        };
        return Some((format!("{lead} → によっては"), "synonym"));
    }

    // Reverse: によっては on a plain によって / により / による card → A[synonym]
    // naming the card's own target (not によっては).
    if matches!(tf, Some(TopicFamily::NiYotte))
        && s == "によっては"
        && !niyotte_wa_target(targets)
        && targets.iter().any(|t| {
            matches!(
                t.as_str(),
                "によって" | "により" | "による" | "によりまして"
            )
        })
    {
        return Some((format!("by / depending on → {wanted}"), "synonym"));
    }

    // としても near-miss (not concessive teaching):
    // - target としての → Incorrect (handled structurally; never soft-grade)
    // - target としては → A[synonym] naming としては
    // - target として → A[synonym] naming として
    if matches!(tf, Some(TopicFamily::ToShite)) && s == "としても" {
        if targets.iter().any(|t| t.as_str() == "としての") {
            return None;
        }
        if targets.iter().any(|t| t.as_str() == "としては") {
            return Some((format!("as (category) → {wanted}"), "synonym"));
        }
        return Some(("as (role) → として".to_string(), "synonym"));
    }

    // Reverse: としては on a plain として card → A[synonym] naming として.
    // としての cards stay hard Incorrect (structural) for としては.
    if matches!(tf, Some(TopicFamily::ToShite))
        && s == "としては"
        && targets.iter().any(|t| t.as_str() == "として")
        && !targets
            .iter()
            .any(|t| matches!(t.as_str(), "としては" | "としての"))
    {
        return Some((format!("as (role) → {wanted}"), "synonym"));
    }

    // Bare として on a としては-only card (e.g. 日本人___背が高い) → A[synonym].
    if matches!(tf, Some(TopicFamily::ToShite))
        && s == "として"
        && targets.iter().any(|t| t.as_str() == "としては")
        && !targets.iter().any(|t| t.as_str() == "として")
    {
        return Some((format!("for this category → {wanted}"), "synonym"));
    }

    // より / よりも on に比べて card → AlmostRight[synonym].
    if matches!(tf, Some(TopicFamily::NiKurabete)) && matches!(s.as_str(), "より" | "よりも") {
        return Some((format!("compared to → {wanted}"), "synonym"));
    }

    // で on によって means/cause cards → AlmostRight[register] naming によって.
    if matches!(tf, Some(TopicFamily::NiYotte)) && s == "で" && means_cause_yotte_cue(hint) {
        return Some((
            format!("Almost! Means/cause prefers {wanted} (not で)."),
            "register",
        ));
    }

    // につきまして → について / に関して (polite near-miss register).
    if is_polite_tsukimashite(&s) {
        match tf {
            Some(TopicFamily::Tsuite) | Some(TopicFamily::Kanshite) => {
                return Some((
                    format!(
                        "Almost! Same meaning; this card wants {wanted} (につきまして is extra-polite)."
                    ),
                    "register",
                ));
            }
            _ => {}
        }
    }

    // に関しまして ↔ に関して register.
    if is_polite_kanshimashite(&s) {
        if matches!(tf, Some(TopicFamily::Kanshite))
            && targets.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "にかかして" | "に関して" | "にかかする" | "に関する"
                )
            })
        {
            return Some((
                format!(
                    "Almost! Right grammar, slightly different register — this card wants {wanted}."
                ),
                "register",
            ));
        }
        // に関しまして on a について card → register toward について.
        if matches!(tf, Some(TopicFamily::Tsuite)) {
            return Some((
                format!(
                    "Same meaning; this conversation wants {wanted} (に関しまして is more formal)."
                ),
                "register",
            ));
        }
    }

    // について on に関して card → AlmostRight[register].
    if matches!(tf, Some(TopicFamily::Kanshite))
        && is_tsuite_surface(&s)
        && !is_kanshite_surface(&s)
    {
        let msg = if formal_register_cue(hint) {
            format!("Same meaning; this formal notice wants {wanted}")
        } else {
            format!("Same meaning; this card wants more formal {wanted}")
        };
        return Some((msg, "register"));
    }

    // に関して on について card → AlmostRight[register].
    if matches!(tf, Some(TopicFamily::Tsuite)) && is_kanshite_surface(&s) {
        let msg = if casual_register_cue(hint) {
            format!("Same meaning; this casual conversation wants {wanted}")
        } else {
            format!("Same meaning; this card wants {wanted}")
        };
        return Some((msg, "register"));
    }

    None
}

/// For Unit 20 only: strip 🌸/😀 once (and rewrite 就いて / 比べ near-forms) so bare
/// and emoji-prefixed inputs share every subsequent grading path. Other units unchanged.
pub(super) fn unit20_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit20_slug(grammar_slug) {
        return norm_in;
    }
    let stripped = strip_decorative_prefix(&norm_in);
    let base = if stripped.is_empty() || stripped == norm_in.as_str() {
        norm_in
    } else {
        stripped.to_string()
    };
    rewrite_kurabete_equivalent(&rewrite_tsuide_kanji(&base))
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    #[test]
    fn unit20_slug_gate_blocks_other_units() {
        assert!(is_unit20_slug("ni-tsuite"));
        assert!(is_unit20_slug("ni-kanshite"));
        assert!(is_unit20_slug("ni-taishite"));
        assert!(is_unit20_slug("ni-totte"));
        assert!(is_unit20_slug("contrast-topic-phrases"));
        assert!(is_unit20_slug("to-shite"));
        assert!(is_unit20_slug("ni-yotte"));
        assert!(is_unit20_slug("ni-yoru-to"));
        assert!(is_unit20_slug("ni-kurabete"));
        assert!(!is_unit20_slug("okage-de"));
        assert!(!is_unit20_slug("passive"));
        assert!(!is_unit20_structural_error(
            "に対して",
            &["にとって".into()],
            "",
            "okage-de",
            "。",
            ""
        ));
        assert!(
            try_unit20_emoji_exact_correct("😀について", &["について".into()], "okage-de")
                .is_none()
        );
        assert!(
            try_unit20_near_miss("について", &["に関して".into()], "", "okage-de", "。", "")
                .is_none()
        );
    }

    #[test]
    fn unit20_emoji_exact_correct_parity() {
        let targets = vec![n("について")];
        assert_eq!(
            try_unit20_emoji_exact_correct(&n("😀について"), &targets, "ni-tsuite"),
            Some(n("について"))
        );
        assert_eq!(
            try_unit20_emoji_exact_correct(&n("🌸について"), &targets, "ni-tsuite"),
            Some(n("について"))
        );
        // Bare exact is handled by grade_answer's target match after grade_input;
        // emoji helper returns None when there is no decorative prefix to strip
        // (unless 就いて rewrite applies).
        assert_eq!(
            try_unit20_emoji_exact_correct(&n("について"), &targets, "ni-tsuite"),
            None
        );
        // 就いて → について Correct (bare + emoji).
        assert_eq!(
            try_unit20_emoji_exact_correct("に就いて", &targets, "ni-tsuite"),
            Some(n("について"))
        );
        assert_eq!(
            try_unit20_emoji_exact_correct("🌸に就いて", &targets, "ni-tsuite"),
            Some(n("について"))
        );
    }

    #[test]
    fn unit20_formation_structural_incorrect_bare_and_emoji() {
        // Bare について when card drills についての before a noun.
        let targets = vec![n("についての")];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}について");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &targets,
                    "noun modifier",
                    "ni-tsuite",
                    "本を読みました。",
                    "環境問題"
                ),
                "{input} before noun must be structural"
            );
        }
        // ×に関するの
        let kanshite = vec![n("に関して")];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}に関するの");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &kanshite,
                    "",
                    "ni-kanshite",
                    "。",
                    "この件"
                ),
                "{input} must be structural"
            );
        }
        // Bare に対して when target is に対する before noun.
        let taishite = vec![n("に対する")];
        for prefix in ["", "😀"] {
            let input = format!("{prefix}に対して");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &taishite,
                    "noun modifier",
                    "ni-taishite",
                    "興味が深まった。",
                    "日本文化"
                ),
                "{input} vs に対する must be structural"
            );
        }
        // Clause + に対して without の (い-adj / plain host).
        let contrast = vec![n("に対して")];
        assert!(is_unit20_structural_error(
            &n("に対して"),
            &contrast,
            "contrast",
            "ni-taishite",
            "、弟はにぎやかだ。",
            "兄は大きい"
        ));
        assert!(is_unit20_structural_error(
            &n("に対して"),
            &contrast,
            "contrast",
            "ni-taishite",
            "、雨が降った。",
            "昨日は晴れた"
        ));
        // Noun host + に対して is fine (not formation).
        assert!(!is_unit20_structural_error(
            &n("に対して"),
            &contrast,
            "toward",
            "ni-taishite",
            "丁寧な言葉を使います。",
            "お客様"
        ));
        // の already in jp_before (seed contrast pattern) is fine.
        assert!(!is_unit20_structural_error(
            &n("に対して"),
            &contrast,
            "contrast",
            "ni-taishite",
            "、弟はとてもにぎやかだ。",
            "兄は静かなの"
        ));
    }

    #[test]
    fn unit20_tsuite_kanshite_register_almost_right() {
        // について on に関して card
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}について");
            match try_unit20_near_miss(
                &n(&input),
                &[n("に関して")],
                "formal notice • email to client",
                "ni-kanshite",
                "ご確認ください。",
                "本件",
            ) {
                Some((hint, cat)) => {
                    assert_eq!(cat, "register", "{input}");
                    assert!(hint.contains("に関して"), "hint must name に関して: {hint}");
                    assert!(!hint.to_ascii_lowercase().contains("typo"));
                }
                None => panic!("expected AlmostRight[register] for {input}"),
            }
            // Must NOT be structural Incorrect.
            assert!(!is_unit20_structural_error(
                &n(&input),
                &[n("に関して")],
                "formal notice",
                "ni-kanshite",
                "。",
                "本件"
            ));
        }
        // に関して on について card
        for prefix in ["", "😀"] {
            let input = format!("{prefix}に関して");
            match try_unit20_near_miss(
                &n(&input),
                &[n("について")],
                "casual conversation with a friend · chatting",
                "ni-tsuite",
                "話しています。",
                "映画",
            ) {
                Some((hint, cat)) => {
                    assert_eq!(cat, "register");
                    assert!(hint.contains("について"), "hint must name について: {hint}");
                }
                None => panic!("expected register for {input}"),
            }
            assert!(!is_unit20_structural_error(
                &n(&input),
                &[n("について")],
                "casual",
                "ni-tsuite",
                "。",
                "映画"
            ));
        }
        // につきまして polite near-miss
        match try_unit20_near_miss(
            &n("につきまして"),
            &[n("について")],
            "",
            "ni-tsuite",
            "。",
            "この件",
        ) {
            Some((hint, cat)) => {
                assert_eq!(cat, "register");
                assert!(hint.contains("について"));
            }
            None => panic!("expected register for につきまして"),
        }
    }

    #[test]
    fn unit20_totte_taishite_meaning_mixup_incorrect() {
        for prefix in ["", "😀", "🌸"] {
            // に対して on にとって
            let input = format!("{prefix}に対して");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &[n("にとって")],
                    "for me",
                    "ni-totte",
                    "大切です。",
                    "私"
                ),
                "{input} on ni-totte must be Incorrect"
            );
            // にとって on に対して
            let input2 = format!("{prefix}にとって");
            assert!(
                is_unit20_structural_error(
                    &n(&input2),
                    &[n("に対して")],
                    "toward",
                    "ni-taishite",
                    "丁寧に話します。",
                    "お客様"
                ),
                "{input2} on ni-taishite must be Incorrect"
            );
            // Near-miss must not soft-grade these.
            assert!(
                try_unit20_near_miss(&n(&input), &[n("にとって")], "", "ni-totte", "。", "私")
                    .is_none()
            );
        }
    }

    #[test]
    fn unit20_tsuite_on_taishite_or_totte_incorrect() {
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}について");
            assert!(is_unit20_structural_error(
                &n(&input),
                &[n("に対して")],
                "",
                "ni-taishite",
                "答えます。",
                "質問"
            ));
            assert!(is_unit20_structural_error(
                &n(&input),
                &[n("にとって")],
                "",
                "ni-totte",
                "大切です。",
                "私"
            ));
            // に関して family likewise
            let input_k = format!("{prefix}に関して");
            assert!(is_unit20_structural_error(
                &n(&input_k),
                &[n("に対して")],
                "",
                "ni-taishite",
                "。",
                "質問"
            ));
            assert!(is_unit20_structural_error(
                &n(&input_k),
                &[n("にとって")],
                "",
                "ni-totte",
                "。",
                "私"
            ));
            // Reverse: に対して / にとって on について
            assert!(is_unit20_structural_error(
                &n(&format!("{prefix}に対して")),
                &[n("について")],
                "",
                "ni-tsuite",
                "調べています。",
                "歴史"
            ));
            assert!(is_unit20_structural_error(
                &n(&format!("{prefix}にとって")),
                &[n("について")],
                "",
                "ni-tsuite",
                "調べています。",
                "歴史"
            ));
        }
    }

    #[test]
    fn unit20_grade_answer_integration_smoke() {
        // These require srs.rs wiring (mod + hooks). They document the intended
        // end-to-end behavior once Unit 20 is composed into grade_answer.
        for prefix in ["", "😀", "🌸"] {
            let sei = format!("{prefix}に対して");
            assert_eq!(
                grade_answer(
                    &sei,
                    "にとって",
                    &[],
                    "for me • standpoint",
                    "ni-totte",
                    "大切です。",
                    "私"
                ),
                GradeOutcome::Incorrect,
                "{sei} on ni-totte must be Incorrect"
            );
        }

        match grade_answer(
            "について",
            "に関して",
            &[],
            "formal notice • email to client",
            "ni-kanshite",
            "ご確認ください。",
            "本件",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(hint.contains("に関して"), "hint: {hint}");
                assert_ne!(category, "typo");
            }
            other => panic!("expected AlmostRight[register], got {other:?}"),
        }

        match grade_answer(
            "に関して",
            "について",
            &[],
            "casual conversation with a friend",
            "ni-tsuite",
            "話しています。",
            "映画",
        ) {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(hint.contains("について"), "hint: {hint}");
            }
            other => panic!("expected AlmostRight[register], got {other:?}"),
        }

        // Emoji exact Correct after strip.
        assert_eq!(
            grade_answer(
                "🌸について",
                "について",
                &[],
                "topic",
                "ni-tsuite",
                "調べています。",
                "日本の歴史"
            ),
            GradeOutcome::Correct {
                matched: "について".into()
            }
        );

        // Formation: bare について on についての noun-modifier card.
        assert_eq!(
            grade_answer(
                "について",
                "についての",
                &[],
                "noun modifier • a book about",
                "ni-tsuite",
                "本を読みました。",
                "環境問題"
            ),
            GradeOutcome::Incorrect
        );
    }

    #[test]
    fn unit20_grade_input_strips_decorative_and_rewrites_tsuide() {
        assert_eq!(
            unit20_grade_input("🌸について".into(), "ni-tsuite"),
            "について"
        );
        assert_eq!(
            unit20_grade_input("😀に就いて".into(), "ni-tsuite"),
            "について"
        );
        assert_eq!(
            unit20_grade_input("に就いての".into(), "ni-tsuite"),
            "についての"
        );
        // Other units untouched.
        assert_eq!(
            unit20_grade_input("🌸おかげで".into(), "okage-de"),
            "🌸おかげで"
        );
    }

    #[test]
    fn unit20_review_ha_and_shiteno_alts_correct() {
        // Teacher review: taught は / しての forms must grade Correct when listed as alts.
        for prefix in ["", "😀", "🌸"] {
            let o = grade_answer(
                &format!("{prefix}については"),
                "について",
                &["については".into()],
                "",
                "ni-tsuite",
                "、まだよく知りません。",
                "新しい規則",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{prefix}については: {o:?}"
            );

            let o = grade_answer(
                &format!("{prefix}にとっては"),
                "にとって",
                &["にとっては".into()],
                "",
                "ni-totte",
                "、家族が一番大切です。",
                "私",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{prefix}にとっては: {o:?}"
            );

            let o = grade_answer(
                &format!("{prefix}に対しての"),
                "に対する",
                &["にたいしての".into()],
                "",
                "ni-taishite",
                "興味がますます深まった。",
                "日本文化",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{prefix}に対しての: {o:?}"
            );
        }
    }

    #[test]
    fn unit20_review_kana_kanshite_is_register_and_display_form() {
        // Typed kana にかんして must be Kanshite family (AlmostRight[register] on について cards).
        let o = grade_answer(
            "にかんして",
            "について",
            &[],
            "about (chatting with a friend)",
            "ni-tsuite",
            "話した。",
            "彼",
        );
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(hint.contains("について"), "{hint}");
                assert!(!hint.contains("にかか"), "{hint}");
            }
            other => panic!("expected register for にかんして, got {other:?}"),
        }

        // Hint must show に関しての, not にかかしての.
        // Use a non-noun-mod after-context so bare について is register, not formation.
        assert_eq!(display_form("にかかしての"), "に関しての");
        let o = grade_answer(
            "について",
            "に関して",
            &[],
            "regarding (formal notice)",
            "ni-kanshite",
            "、ご質問はありますか。",
            "この件",
        );
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "register");
                assert!(hint.contains("に関して"), "{hint}");
                assert!(!hint.contains("にかかして"), "{hint}");
            }
            other => panic!("expected register naming に関して, got {other:?}"),
        }
    }

    #[test]
    fn unit20_rereview_totte_ha_on_kodomo_card_correct() {
        for prefix in ["", "😀", "🌸"] {
            let o = grade_answer(
                &format!("{prefix}にとっては"),
                "にとって",
                &["にとっては".into()],
                "",
                "ni-totte",
                "、この映画は少し怖いかもしれない。",
                "子供",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{prefix}にとっては on 子供 card: {o:?}"
            );
        }
    }

    #[test]
    fn unit20_rereview_bare_about_before_noun_mod_is_incorrect() {
        // について on に関する noun-head card → formation Incorrect (not register).
        let o = grade_answer(
            "について",
            "に関する",
            &["にかんする".into(), "に関しての".into()],
            "regarding (formal / written) • noun modifier research",
            "ni-kanshite",
            "研究です。",
            "これは環境",
        );
        assert!(
            matches!(o, GradeOutcome::Incorrect),
            "bare について before noun-mod: {o:?}"
        );

        // Reverse: に関して on についての card → formation Incorrect.
        let o = grade_answer(
            "に関して",
            "についての",
            &[],
            "about • noun modifier についての book",
            "ni-tsuite",
            "本を読みました。",
            "環境問題",
        );
        assert!(
            matches!(o, GradeOutcome::Incorrect),
            "bare に関して before についての: {o:?}"
        );
    }

    #[test]
    fn unit20_rereview_stray_particle_prefix_is_incorrect() {
        let o = grade_answer(
            "のについて",
            "に関して",
            &[],
            "regarding (formal notice)",
            "ni-kanshite",
            "、ご質問はありますか。",
            "この件",
        );
        assert!(
            matches!(o, GradeOutcome::Incorrect),
            "のについて must not be register: {o:?}"
        );

        let o = grade_answer(
            "だに関して",
            "について",
            &[],
            "about (chatting with a friend)",
            "ni-tsuite",
            "話した。",
            "彼",
        );
        assert!(
            matches!(o, GradeOutcome::Incorrect),
            "だに関して must not be register: {o:?}"
        );
    }

    #[test]
    fn unit20_review_totte_bare_before_goal_clause_correct_with_alt() {
        let o = grade_answer(
            "にとって",
            "にとっての",
            &["にとって".into()],
            "",
            "ni-totte",
            "一番の目標はN1合格だ。",
            "彼",
        );
        assert!(
            matches!(o, GradeOutcome::Correct { .. }),
            "adverbial にとって before 一番の目標は… must be Correct when alt: {o:?}"
        );
    }

    // -----------------------------------------------------------------------
    // Part 2: として / によって / によると / に比べて
    // -----------------------------------------------------------------------

    #[test]
    fn unit20_part2_toshite_formation_incorrect_bare_and_emoji() {
        let targets = vec![n("として")];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}にとして");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &targets,
                    "as a role",
                    "to-shite",
                    "働いています。",
                    "医者"
                ),
                "{input} must be formation Incorrect"
            );
            assert!(
                try_unit20_near_miss(
                    &n(&input),
                    &targets,
                    "as a role",
                    "to-shite",
                    "働いています。",
                    "医者"
                )
                .is_none(),
                "{input} must not be AlmostRight"
            );
            assert_eq!(
                grade_answer(
                    &input,
                    "として",
                    &[],
                    "as a role",
                    "to-shite",
                    "働いています。",
                    "医者"
                ),
                GradeOutcome::Incorrect,
                "{input}"
            );
        }

        // Bare として before noun when card drills としての.
        let mod_targets = vec![n("としての")];
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}として");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &mod_targets,
                    "as • noun modifier",
                    "to-shite",
                    "役割が大切だ。",
                    "リーダー"
                ),
                "{input} before noun-mod must be formation Incorrect"
            );
            assert_eq!(
                grade_answer(
                    &input,
                    "としての",
                    &[],
                    "as • noun modifier",
                    "to-shite",
                    "役割が大切だ。",
                    "リーダー"
                ),
                GradeOutcome::Incorrect,
                "{input}"
            );
        }

        // としての / としては Correct when listed.
        assert!(matches!(
            grade_answer(
                "としての",
                "としての",
                &[],
                "as • noun modifier",
                "to-shite",
                "役割が大切だ。",
                "リーダー"
            ),
            GradeOutcome::Correct { .. }
        ));
        assert!(matches!(
            grade_answer(
                "🌸としては",
                "として",
                &["としては".into()],
                "as for",
                "to-shite",
                "、賛成です。",
                "私"
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn unit20_part2_yotte_yoru_to_mixup_incorrect() {
        // によると on によって card → Incorrect (never typo).
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}によると");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &[n("によって")],
                    "written by (agent, passive)",
                    "ni-yotte",
                    "書かれた。",
                    "夏目漱石"
                ),
                "{input} on ni-yotte must be Incorrect"
            );
            assert!(
                try_unit20_near_miss(
                    &n(&input),
                    &[n("によって")],
                    "written by (agent, passive)",
                    "ni-yotte",
                    "書かれた。",
                    "夏目漱石"
                )
                .is_none()
            );
            let o = grade_answer(
                &input,
                "によって",
                &[],
                "written by (agent, passive)",
                "ni-yotte",
                "書かれた。",
                "夏目漱石",
            );
            assert_eq!(o, GradeOutcome::Incorrect, "{input}: {o:?}");
            // Guard: must not soft-grade as typo AlmostRight.
            assert!(!matches!(o, GradeOutcome::AlmostRight { category, .. } if category == "typo"));
        }

        // によって on によると card → Incorrect naming によると target.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}によって");
            assert!(is_unit20_structural_error(
                &n(&input),
                &[n("によると")],
                "according to the news",
                "ni-yoru-to",
                "、雨が降るそうです。",
                "天気予報"
            ));
            assert_eq!(
                grade_answer(
                    &input,
                    "によると",
                    &["によれば".into()],
                    "according to the news",
                    "ni-yoru-to",
                    "、雨が降るそうです。",
                    "天気予報"
                ),
                GradeOutcome::Incorrect
            );
        }

        // ×によって before noun when target is による.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}によって");
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &[n("による")],
                    "noun modifier • by",
                    "ni-yotte",
                    "違いが大きい。",
                    "人"
                ),
                "{input} vs による before noun must be formation Incorrect"
            );
            assert_eq!(
                grade_answer(
                    &input,
                    "による",
                    &[],
                    "noun modifier • by",
                    "ni-yotte",
                    "違いが大きい。",
                    "人"
                ),
                GradeOutcome::Incorrect
            );
        }
    }

    #[test]
    fn unit20_part2_agent_ni_incorrect_on_creation_yotte() {
        // Documented: agent に on creation/discovery によって → hard Incorrect
        // (never typo / never register AlmostRight).
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}に");
            assert!(
                try_unit20_near_miss(
                    &n(&input),
                    &[n("によって")],
                    "written by (agent, passive)",
                    "ni-yotte",
                    "書かれた。",
                    "夏目漱石",
                )
                .is_none(),
                "{input} must not soft-grade"
            );
            assert!(
                is_unit20_structural_error(
                    &n(&input),
                    &[n("によって")],
                    "written by (agent, passive)",
                    "ni-yotte",
                    "書かれた。",
                    "夏目漱石"
                ),
                "{input} must be structural Incorrect"
            );
            let o = grade_answer(
                &input,
                "によって",
                &[],
                "written by (agent, passive)",
                "ni-yotte",
                "書かれた。",
                "夏目漱石",
            );
            assert_eq!(o, GradeOutcome::Incorrect, "{input}: {o:?}");
            assert!(!matches!(o, GradeOutcome::AlmostRight { category, .. } if category == "typo"));
            assert!(
                !matches!(o, GradeOutcome::AlmostRight { category, .. } if category == "register")
            );
        }

        // Also detect via jp_after creation passive when hint is weaker.
        assert!(is_unit20_structural_error(
            "に",
            &[n("によって")],
            "by (agent)",
            "ni-yotte",
            "[設計|せっけい]されました。",
            "建築家"
        ));
        assert_eq!(
            grade_answer(
                "に",
                "によって",
                &[],
                "by (agent)",
                "ni-yotte",
                "[設計|せっけい]されました。",
                "建築家",
            ),
            GradeOutcome::Incorrect
        );

        // Non-creation によって card (varies by): bare に is not soft-graded.
        assert!(
            try_unit20_near_miss(
                "に",
                &[n("によって")],
                "varies by the person",
                "ni-yotte",
                "違います。",
                "人"
            )
            .is_none()
        );
        assert!(!is_unit20_structural_error(
            "に",
            &[n("によって")],
            "varies by the person",
            "ni-yotte",
            "違います。",
            "人"
        ));
    }

    #[test]
    fn unit20_part2_niyotte_wa_synonym_for_yotte_niyori() {
        // P1-4: on によっては cards, によって / により → AlmostRight[synonym].
        for (typed, prefix) in [
            ("によって", ""),
            ("により", ""),
            ("によって", "🌸"),
            ("により", "😀"),
        ] {
            let input = format!("{prefix}{typed}");
            match try_unit20_near_miss(
                &n(&input),
                &[n("によっては")],
                "varies by • on some days",
                "ni-yotte",
                "、閉店時間が早くなることがあります。",
                "日",
            ) {
                Some((hint, cat)) => {
                    assert_eq!(cat, "synonym", "{input}");
                    assert!(hint.contains("によっては"), "{hint}");
                    assert!(hint.contains("On some days"), "{hint}");
                }
                None => panic!("expected AlmostRight[synonym] for {input}"),
            }
            match grade_answer(
                &input,
                "によっては",
                &[],
                "varies by • on some days",
                "ni-yotte",
                "、閉店時間が早くなることがあります。",
                "日",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert_ne!(category, "register");
                    assert_ne!(category, "typo");
                    assert!(hint.contains("によっては"), "{hint}");
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }
    }

    #[test]
    fn unit20_part2_kurabete_conjugation_is_incorrect_not_typo() {
        // P1-B: conjugation leftovers near に比べたら/れば must not be typo AlmostRight.
        let alts = [
            "に比べると".into(),
            "に比べ".into(),
            "と比べて".into(),
            "と比べると".into(),
            "と比べ".into(),
            "に比べれば".into(),
            "に比べたら".into(),
        ];
        for typed in [
            "に比べた",
            "にくらべた",
            "に比べる",
            "と比べる",
            "に比べれ",
            "と比べれ",
            "に比べら",
            "に比べたり",
            "に比べてら",
        ] {
            for prefix in ["", "🌸", "😀"] {
                let input = format!("{prefix}{typed}");
                let o = grade_answer(
                    &input,
                    "に比べて",
                    &alts,
                    "compared to",
                    "ni-kurabete",
                    "暑いです。",
                    "去年",
                );
                assert_eq!(
                    o,
                    GradeOutcome::Incorrect,
                    "{input} must be Incorrect, got {o:?}"
                );
                assert!(!matches!(
                    o,
                    GradeOutcome::AlmostRight { category, .. } if category == "typo"
                ));
            }
        }
    }

    #[test]
    fn unit20_part2_toshite_no_and_ha_near_misses() {
        // P1-C: on としての cards, としても/として/としては → Incorrect.
        for typed in ["としても", "として", "としては"] {
            for prefix in ["", "🌸", "😀"] {
                let input = format!("{prefix}{typed}");
                let o = grade_answer(
                    &input,
                    "としての",
                    &[],
                    "as (role / status) • before a noun",
                    "to-shite",
                    "責任です。",
                    "親",
                );
                assert_eq!(
                    o,
                    GradeOutcome::Incorrect,
                    "{input} on としての must be Incorrect, got {o:?}"
                );
            }
        }

        // On としては cards, としても → A[synonym] naming としては.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}としても");
            match grade_answer(
                &input,
                "としては",
                &[],
                "as (category / from that angle) • for a Japanese person",
                "to-shite",
                "背が高いです。",
                "日本人",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(hint.contains("としては"), "{hint}");
                    assert!(
                        !hint.contains("→ として") || hint.contains("→ としては"),
                        "{hint}"
                    );
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }

        // P2-1: bare として on としては-only card → A[synonym], not Correct.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}として");
            match grade_answer(
                &input,
                "としては",
                &[],
                "as (category / from that angle) • for a Japanese person",
                "to-shite",
                "背が高いです。",
                "日本人",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(hint.contains("としては"), "{hint}");
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }
    }

    #[test]
    fn unit20_ardin_reverse_synonym_near_misses() {
        // 5027121476: としては on plain として → A[synonym] naming として.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}としては");
            match grade_answer(
                &input,
                "として",
                &[],
                "as (role / status) • representative",
                "to-shite",
                "意見を述べました。",
                "代表",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(hint.contains("として"), "{hint}");
                    assert!(
                        hint.contains("→ として") && !hint.contains("→ としては"),
                        "hint must name card target として, got {hint}"
                    );
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }

        // によっては on plain によって → A[synonym] naming によって.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}によっては");
            match grade_answer(
                &input,
                "によって",
                &[],
                "by / depending on • countries differ",
                "ni-yotte",
                "違います。",
                "国",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(hint.contains("によって"), "{hint}");
                    assert!(
                        hint.contains("→ によって") && !hint.contains("→ によっては"),
                        "hint must name card target によって, got {hint}"
                    );
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }

        // としての cards unchanged: としても / として / としては stay Incorrect.
        for typed in ["としても", "として", "としては"] {
            for prefix in ["", "🌸", "😀"] {
                let input = format!("{prefix}{typed}");
                let o = grade_answer(
                    &input,
                    "としての",
                    &[],
                    "as (role / status) • before a noun",
                    "to-shite",
                    "常識です。",
                    "社会人",
                );
                assert_eq!(
                    o,
                    GradeOutcome::Incorrect,
                    "{input} on としての must stay Incorrect, got {o:?}"
                );
            }
        }
    }

    #[test]
    fn unit20_part2_grammatical_swaps_synonym_or_correct() {
        // P2-6: としても on として → A[synonym], not Incorrect / concessive.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}としても");
            match grade_answer(
                &input,
                "として",
                &[],
                "as (role / status) • as a doctor",
                "to-shite",
                "病院で働いています。",
                "医者",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym", "{input}");
                    assert!(hint.contains("として"), "{hint}");
                    assert!(hint.to_ascii_lowercase().contains("as (role)"), "{hint}");
                }
                other => panic!("expected AlmostRight[synonym] for {input}, got {other:?}"),
            }
        }

        // によりますと on によると → Correct (listed alt / same polite broadcast meaning).
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}によりますと");
            let o = grade_answer(
                &input,
                "によると",
                &["によれば".into(), "によりますと".into()],
                "according to (source) • weather forecast + hearsay",
                "ni-yoru-to",
                "、明日は雪が降るそうです。",
                "天気予報",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{input} must be Correct: {o:?}"
            );
        }

        // と比べ / に比べれば / と比べれば → Correct on ni-kurabete.
        let kurabete_alts = [
            "にくらべて",
            "と比べて",
            "に比べ",
            "と比べ",
            "に比べれば",
            "に比べたら",
        ]
        .map(String::from);
        for typed in [
            "と比べ",
            "に比べれば",
            "に比べたら",
            "と比べれば",
            "と比べたら",
        ] {
            for prefix in ["", "🌸"] {
                let input = format!("{prefix}{typed}");
                let o = grade_answer(
                    &input,
                    "に比べて",
                    &kurabete_alts,
                    "compared to • spring vs autumn",
                    "ni-kurabete",
                    "、秋のほうが涼しいです。",
                    "春",
                );
                assert!(
                    matches!(o, GradeOutcome::Correct { .. }),
                    "{input} must be Correct: {o:?}"
                );
            }
        }

        // より / よりも → A[synonym] naming に比べて.
        for typed in ["より", "よりも"] {
            match grade_answer(
                typed,
                "に比べて",
                &["にくらべて".into()],
                "compared to",
                "ni-kurabete",
                "大きい。",
                "前",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "synonym");
                    assert!(hint.contains("に比べて"), "{hint}");
                }
                other => panic!("expected AlmostRight[synonym] for {typed}, got {other:?}"),
            }
        }

        // Means/cause によって: で → A[register] naming によって.
        for prefix in ["", "🌸", "😀"] {
            let input = format!("{prefix}で");
            match grade_answer(
                &input,
                "によって",
                &["により".into()],
                "by means of / due to",
                "ni-yotte",
                "、世界中の情報が得られます。",
                "インターネット",
            ) {
                GradeOutcome::AlmostRight { category, hint } => {
                    assert_eq!(category, "register", "{input}");
                    assert!(hint.contains("によって"), "{hint}");
                }
                other => panic!("expected AlmostRight[register] for {input}, got {other:?}"),
            }
        }
        // Varies-by card: bare で is not soft-graded as means register.
        assert!(
            try_unit20_near_miss(
                "で",
                &[n("によって")],
                "varies by",
                "ni-yotte",
                "違います。",
                "国"
            )
            .is_none()
        );
    }

    #[test]
    fn unit20_part2_yoru_to_ni_yoreba_correct() {
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}によれば");
            let o = grade_answer(
                &input,
                "によると",
                &["によれば".into()],
                "according to the news",
                "ni-yoru-to",
                "、雨が降るそうです。",
                "天気予報",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{input} must be Correct alt: {o:?}"
            );
        }
        assert!(matches!(
            grade_answer(
                "🌸によると",
                "によると",
                &["によれば".into()],
                "according to",
                "ni-yoru-to",
                "、雪だそうです。",
                "ニュース"
            ),
            GradeOutcome::Correct { .. }
        ));
    }

    #[test]
    fn unit20_part2_kurabete_alts_and_formation() {
        // と比べて Correct when listed as alt.
        for prefix in ["", "😀", "🌸"] {
            let input = format!("{prefix}と比べて");
            let o = grade_answer(
                &input,
                "に比べて",
                &["にくらべて".into(), "と比べて".into(), "に比べ".into()],
                "compared to last year",
                "ni-kurabete",
                "寒くなった。",
                "去年",
            );
            assert!(
                matches!(o, GradeOutcome::Correct { .. }),
                "{input} must be Correct when alt: {o:?}"
            );
        }

        // ×に比べで / ×を比べて → hard Incorrect (bare + emoji).
        for bad in ["に比べで", "を比べて"] {
            for prefix in ["", "😀", "🌸"] {
                let input = format!("{prefix}{bad}");
                assert!(
                    is_unit20_structural_error(
                        &n(&input),
                        &[n("に比べて")],
                        "compared to",
                        "ni-kurabete",
                        "大きい。",
                        "前"
                    ),
                    "{input} must be formation Incorrect"
                );
                assert!(
                    try_unit20_near_miss(
                        &n(&input),
                        &[n("に比べて")],
                        "compared to",
                        "ni-kurabete",
                        "大きい。",
                        "前"
                    )
                    .is_none()
                );
                assert_eq!(
                    grade_answer(
                        &input,
                        "に比べて",
                        &["にくらべて".into()],
                        "compared to",
                        "ni-kurabete",
                        "大きい。",
                        "前"
                    ),
                    GradeOutcome::Incorrect,
                    "{input}"
                );
            }
        }
    }

    #[test]
    fn unit20_part2_emoji_strip_still_works() {
        assert_eq!(
            unit20_grade_input("🌸によって".into(), "ni-yotte"),
            "によって"
        );
        assert_eq!(
            unit20_grade_input("😀によると".into(), "ni-yoru-to"),
            "によると"
        );
        assert_eq!(unit20_grade_input("🌸として".into(), "to-shite"), "として");
        assert_eq!(
            unit20_grade_input("😀に比べて".into(), "ni-kurabete"),
            "に比べて"
        );
        assert_eq!(
            grade_answer(
                "🌸によって",
                "によって",
                &[],
                "varies by",
                "ni-yotte",
                "違います。",
                "国"
            ),
            GradeOutcome::Correct {
                matched: "によって".into()
            }
        );
        // Other units still untouched.
        assert_eq!(
            unit20_grade_input("🌸によって".into(), "passive"),
            "🌸によって"
        );
    }
}
