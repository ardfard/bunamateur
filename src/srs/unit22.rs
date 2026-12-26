//! Unit 22 grading: assumption / concession (part 1: 〜としたら / 〜としても /
//! 〜にしては; part 2: 〜くせに / 〜ながらも / 〜かわりに).
//!
//! Strictly gated on `is_unit22_slug(grammar_slug)` so Units 1–21 stay untouched.
//! All string surgery uses `strip_prefix` / `strip_suffix` / `char_indices` / `ends_with`
//! (never byte indexes into multibyte UTF-8). Bare and 🌸/😀-prefixed answers share every
//! path: `unit22_grade_input` strips the decorative prefix once before step 0.
//!
//! The structural and near-miss hooks share one classifier (`classify`), so a form is
//! never both hard Incorrect and AlmostRight.
//!
//! # Design decisions
//! 1. **としたら / とすれば / とすると** are one family. A form listed as answer/alt is
//!    Correct. A well-formed family member on the same host that the card does not list
//!    is **AlmostRight[`synonym`]** naming the card target (same rule on short and
//!    full-host cards). On a short copula blank (`だとすると` after 本物), repeating
//!    the shown noun + だ (`本物だとするならば`) is the same host as `だ`.
//! 2. **Formation** is hard **Incorrect**, never typo: ×学生としたら / ×学生なとしたら /
//!    ×行くのとしたら / ×住むだとしたら; ×本当としても / ×便利なとしても (noun and
//!    な-adj hosts need だ); ×学生だにしては / ×有名なにしては (にしては takes the bare
//!    noun / な-adj stem). Any family input whose host is not a target host and is not a
//!    listed near-miss below is hard Incorrect.
//! 3. **Role reading.** N+としても without だ (子供としても) is grammatical as
//!    として + も ("even as a child"). When N is a person/role noun (`ROLE_NOUNS`) and the
//!    card wants N+だとしても, it is **AlmostRight[`synonym`]** naming the full target,
//!    never hard Incorrect. Non-role hosts (本当 / 便利) have no role reading, so
//!    ×本当としても stays a formation error. The same role reading applies on としたら
//!    cards (学生としても on a 学生だとしたら card). Bare として (no も) drops the
//!    concession and is hard Incorrect.
//! 4. **にしても on a にしては card** on the same host is grammatical ("even granting")
//!    → **AlmostRight[`synonym`]** naming にしては. It is never hard Incorrect and is not
//!    listed in `known_incorrect.json`. **としては** on a noun-host にしては card
//!    (四月としては, "as a standard") is the same near-miss; after a verb host it is
//!    Incorrect.
//! 5. **たら / なら / ても / ば** on としたら and としても cards are **AlmostRight[`synonym`]**
//!    naming the target only when the fill attaches grammatically to the *shown host type*
//!    (past / dictionary verb / い-adj / ない / noun·な-adj+だ). Unrelated host text
//!    (×当たったがくせいなら), doubled た (×当たったたなら), and endings from another
//!    host type are hard Incorrect.
//!    - **past**: ら / なら / ならば / のなら / んなら
//!    - **dictionary verb**: bare なら·ならば·のなら·んなら on short blanks; host-fit ば;
//!      on full-host cards, host+なら and conjugated たら/ても of that verb (行ったら /
//!      行っても) — never dict-form appends (×行くても / ×いくだったら)
//!    - **い-adj / ない**: bare なら·ならば·のなら·んなら; い-adj also host-fit ければ
//!      (×来ないければ)
//!    - **noun / な-adj + だ**: なら / のなら / だったら / でも / であれば / であるなら /
//!      であったら / であっても (and N+ those). Past / explanatory host variants
//!      (学生だったとしたら, 行ったとしたら, のだとしたら, だったとすると) stay
//!      **AlmostRight[`synonym`]**, never Correct. にしても (concessive "even if") is the
//!      same near-miss on these cards after the bare host.
//!
//! 5b. **わりに(は) / 割に(は)** on a にしては card after the shown host (子供のわりには /
//!     駅前のわりには / えきまえのわりには / さんがつのわりには, 有名なわりには,
//!     初めて作ったわりには) → **AlmostRight[`synonym`]** naming にしては. Nouns need の
//!     (×学生わりには / ×学生なわりには); な-adj need な (×有名わりには / ×有名のわりには).
//!     Host match is reading-aware (analyzer + card furigana) so kana spellings grade
//!     with the kanji host.
//! 6. **としても vs としたら**: on each other's cards, the other ending on the same host
//!    is **AlmostRight[`synonym`]** naming the card target.
//! 7. **Cross-slug mix-ups** that change the function are hard Incorrect: にしては on a
//!    supposition card (it judges a real fact, not a supposition), and としたら /
//!    としても on a にしては card. Plain conditionals on a にしては card are left to the
//!    generic grader.
//! 8. Bare and emoji answers grade identically (the prefix is stripped first).
//! 9. Multibyte-safe: `char_indices` / `ends_with` / `strip_prefix` only.

/// Unit 22 part 1 grammar slugs.
const UNIT22_PART1_SLUGS: &[&str] = &["to-shitara", "to-shite-mo", "ni-shite-wa"];

/// Unit 22 part 2 grammar slugs, including the contrast so 🌸/😀 strip like the other cards.
const UNIT22_PART2_SLUGS: &[&str] = &["kuse-ni", "nagara-mo", "kawari-ni", "contrast-concession"];

fn is_unit22_slug(slug: &str) -> bool {
    UNIT22_PART1_SLUGS.contains(&slug) || UNIT22_PART2_SLUGS.contains(&slug)
}

fn is_unit22_part2_slug(slug: &str) -> bool {
    UNIT22_PART2_SLUGS.contains(&slug)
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

/// Plain `jp_before` matching `grade_answer`'s normalization (ruby stripped + kana fold).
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

fn last_char(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn is_target(s: &str, targets: &[String]) -> bool {
    targets.iter().any(|t| t == s)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    ToShitara,
    ToShiteMo,
    NiShiteWa,
    NiShiteMo,
    ToShiteWa,
    ToShite,
}

const FAMILY_ENDINGS: &[(&str, Family)] = &[
    // Longer first: とするならば is a grammatical とすれば variant.
    ("とするならば", Family::ToShitara),
    ("としたら", Family::ToShitara),
    ("とすれば", Family::ToShitara),
    ("とすると", Family::ToShitara),
    ("としても", Family::ToShiteMo),
    ("にしては", Family::NiShiteWa),
    ("にしても", Family::NiShiteMo),
    ("としては", Family::ToShiteWa),
    ("として", Family::ToShite),
];

/// `(host, family)` of an already-normalized form.
fn split_family(s: &str) -> Option<(&str, Family)> {
    FAMILY_ENDINGS
        .iter()
        .find_map(|(end, fam)| s.strip_suffix(end).map(|h| (h, *fam)))
}

fn slug_family(slug: &str) -> Option<Family> {
    match slug {
        "to-shitara" => Some(Family::ToShitara),
        "to-shite-mo" => Some(Family::ToShiteMo),
        "ni-shite-wa" => Some(Family::NiShiteWa),
        _ => None,
    }
}

fn is_supposition(f: Family) -> bool {
    matches!(f, Family::ToShitara | Family::ToShiteMo)
}

/// Person / role nouns that read naturally with として ("as N").
const ROLE_NOUNS: &[&str] = &[
    "子供",
    "子ども",
    "こども",
    "大人",
    "おとな",
    "学生",
    "がくせい",
    "先生",
    "せんせい",
    "教師",
    "きょうし",
    "医者",
    "いしゃ",
    "親",
    "社会人",
    "しゃかいじん",
    "日本人",
    "にほんじん",
    "外国人",
    "がいこくじん",
    "友達",
    "ともだち",
    "選手",
    "せんしゅ",
    "社員",
    "しゃいん",
    "専門家",
    "せんもんか",
    "初心者",
    "しょしんしゃ",
    "先輩",
    "せんぱい",
    "人間",
    "にんげん",
];

fn is_role_noun(host: &str) -> bool {
    ROLE_NOUNS.iter().any(|n| host.ends_with(n))
}

/// One cloze card: the slug's family, every target's host before the family ending
/// ("" / "だ" on short blanks, "学生だ" / "初めて作った" on full blanks), and `jp_before`.
struct Card<'a> {
    fam: Family,
    hosts: Vec<&'a str>,
    /// Ruby-stripped + normalized `jp_before`.
    before: &'a str,
    /// Raw `jp_before` (may still contain `[漢字|かんじ]`), for reading-aware matches.
    raw_before: &'a str,
}

impl Card<'_> {
    fn has_host(&self, h: &str) -> bool {
        self.hosts.contains(&h)
    }

    /// Noun + だ host without the だ (子供だ → 子供, short "だ" → "").
    fn copula_bases(&self) -> impl Iterator<Item = &str> {
        self.hosts.iter().filter_map(|th| th.strip_suffix('だ'))
    }

    /// Lexical host without a copula (学生だ → 学生, 住む-card "" → "").
    fn bare_bases(&self) -> impl Iterator<Item = &str> {
        self.hosts
            .iter()
            .map(|th| th.strip_suffix('だ').unwrap_or(th))
    }

    fn full(&self, host: &str) -> String {
        format!("{}{host}", self.before)
    }

    /// N+としても without だ where N is a role noun (decision 3).
    fn role_reading(&self, user_host: &str) -> bool {
        self.copula_bases()
            .any(|base| base == user_host && is_role_noun(&self.full(base)))
    }

    /// Host ends in a kanji noun / な-adj stem (学生 / 四月), not a verb or kana form.
    fn is_nominal(&self) -> bool {
        self.hosts
            .iter()
            .any(|th| last_char(&self.full(th)).is_some_and(is_cjk_char))
    }
}

enum Verdict {
    Pass,
    Incorrect,
    Near(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CondKind {
    Nara,
    Tara,
    Temo,
}

/// Shown-host shape for conditional near-miss allowlisting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostKind {
    Past,
    DictVerb,
    IAdj,
    Neg,
    Copula,
}

fn plain_conditional(s: &str) -> Option<(&str, CondKind)> {
    if s == "ら" {
        return Some(("", CondKind::Tara));
    }
    const ENDINGS: &[(&str, CondKind)] = &[
        ("ならば", CondKind::Nara),
        ("なら", CondKind::Nara),
        ("たら", CondKind::Tara),
        ("だら", CondKind::Tara),
        ("ても", CondKind::Temo),
        ("でも", CondKind::Temo),
    ];
    ENDINGS
        .iter()
        .find_map(|(end, k)| s.strip_suffix(end).map(|h| (h, *k)))
}

/// Classify a predicate / full-host surface (not the trailing family ending).
fn predicate_kind(pred: &str) -> HostKind {
    let p = super::normalize_jp(pred);
    if p.ends_with("来ない") || p.ends_with("こない") || p.ends_with("ない") {
        return HostKind::Neg;
    }
    if p.ends_with("しい") || (p.ends_with('い') && !p.ends_with("ない")) {
        return HostKind::IAdj;
    }
    if p.ends_with('た') || p.ends_with("った") {
        return HostKind::Past;
    }
    if let Some(stem) = p.strip_suffix('だ') {
        // Verb past 〜んだ / 〜いだ vs noun/な-adj + だ (学生だ / きれいだ) vs bare だ.
        if stem.is_empty() {
            return HostKind::Copula;
        }
        if is_verb_past_da_stem(stem) {
            return HostKind::Past;
        }
        return HostKind::Copula;
    }
    if last_char(&p).is_some_and(|c| "るうくぐすつぬぶむ".contains(c)) {
        return HostKind::DictVerb;
    }
    // Bare noun stem on a short だ card is handled via host == "だ"; fall back to verbish.
    HostKind::DictVerb
}

fn host_entry_kind(th: &str, before: &str) -> HostKind {
    if th.is_empty() {
        return predicate_kind(before);
    }
    if th == "だ" {
        return HostKind::Copula;
    }
    predicate_kind(th)
}

fn card_host_kind(card: &Card<'_>) -> Option<HostKind> {
    if !is_supposition(card.fam) {
        return None;
    }
    if let Some(th) = card.hosts.iter().copied().find(|h| !h.is_empty()) {
        return Some(host_entry_kind(th, card.before));
    }
    if card.hosts.iter().any(|h| h.is_empty()) {
        return Some(predicate_kind(card.before));
    }
    None
}

fn is_bare_nara_fill(s: &str) -> bool {
    matches!(s, "なら" | "ならば" | "のなら" | "んなら")
}

/// Verb-past stem before だ (呼ん / 読ん / 泳い), not a kana noun/な-adj (ほん / きれい).
fn is_verb_past_da_stem(stem: &str) -> bool {
    if stem.is_empty() {
        return false;
    }
    // 〜んだ / 〜いだ past stems almost always include kanji (呼んだ / 泳いだ).
    // All-kana stems like ほん / にほん / きれい are noun/な-adj + だ.
    if !stem.chars().any(is_cjk_char) {
        return false;
    }
    matches!(last_char(stem), Some('ん' | 'い'))
}

fn hosts_equal_norm(a: &str, b: &str) -> bool {
    super::normalize_jp(a) == super::normalize_jp(b)
}

/// Input keeps the dictionary form of `host` as a prefix then piles on a conditional — always ×.
fn is_dict_form_prefix_append(host: &str, s: &str) -> bool {
    let nh = super::normalize_jp(host);
    let ns = super::normalize_jp(s);
    if nh.is_empty() || ns.len() <= nh.len() {
        return false;
    }
    if ns.starts_with(&nh) {
        return true;
    }
    let hr = jp_reading(&nh);
    !hr.is_empty() && ns.starts_with(&hr) && ns.len() > hr.len()
}

/// Dictionary-form past (行った / した / 住んだ).
fn verb_past_form(dict: &str) -> Option<String> {
    let d = super::normalize_jp(dict);
    if d.ends_with("する") {
        let stem = d.strip_suffix("する").unwrap_or("");
        return Some(format!("{stem}した"));
    }
    if d.ends_with("来る") {
        return Some("来た".into());
    }
    if d.ends_with("くる") {
        return Some("きた".into());
    }
    if d.ends_with("行く") || d == "いく" {
        let stem = d.strip_suffix('く').unwrap_or(&d);
        return Some(format!("{stem}った"));
    }
    if let Some(stem) = d.strip_suffix('く') {
        return Some(format!("{stem}いた"));
    }
    if let Some(stem) = d.strip_suffix('ぐ') {
        return Some(format!("{stem}いだ"));
    }
    if let Some(stem) = d.strip_suffix('す') {
        return Some(format!("{stem}した"));
    }
    if let Some(stem) = d.strip_suffix('つ') {
        return Some(format!("{stem}った"));
    }
    if let Some(stem) = d.strip_suffix('ぬ') {
        return Some(format!("{stem}んだ"));
    }
    if let Some(stem) = d.strip_suffix('ぶ') {
        return Some(format!("{stem}んだ"));
    }
    if let Some(stem) = d.strip_suffix('む') {
        return Some(format!("{stem}んだ"));
    }
    if let Some(stem) = d.strip_suffix('う') {
        return Some(format!("{stem}った"));
    }
    if let Some(stem) = d.strip_suffix('る') {
        // Ichidan (食べる→食べた) and godan る (取る→取った) — prefer ichidan when stem ends e/i-row.
        if last_char(stem)
            .is_some_and(|c| "えけげせぜてでねへべぺめれいきぎしじちぢにひびぴみり".contains(c))
            || last_char(stem).is_some_and(is_cjk_char)
        {
            return Some(format!("{stem}た"));
        }
        return Some(format!("{stem}った"));
    }
    None
}

fn verb_te_form(dict: &str) -> Option<String> {
    let past = verb_past_form(dict)?;
    if let Some(stem) = past.strip_suffix('た') {
        return Some(format!("{stem}て"));
    }
    if let Some(stem) = past.strip_suffix('だ') {
        return Some(format!("{stem}で"));
    }
    None
}

fn is_verb_tara_of(host: &str, s: &str) -> bool {
    let Some(past) = verb_past_form(host) else {
        return false;
    };
    let expected = format!("{past}ら");
    readings_equal(s, &expected) || hosts_equal_norm(s, &expected)
}

fn is_verb_temo_of(host: &str, s: &str) -> bool {
    let Some(te) = verb_te_form(host) else {
        return false;
    };
    let expected = format!("{te}も");
    readings_equal(s, &expected) || hosts_equal_norm(s, &expected)
}

fn dict_verb_nara_ok(card: &Card<'_>, s: &str) -> bool {
    if is_bare_nara_fill(s) {
        return is_short_supposition_card(card);
    }
    const SUFS: &[&str] = &["ならば", "のなら", "んなら", "なら"];
    for suf in SUFS {
        if let Some(stem) = s.strip_suffix(suf) {
            return card
                .hosts
                .iter()
                .any(|&th| !th.is_empty() && readings_equal(stem, th));
        }
    }
    false
}

fn dict_verb_conj_cond_ok(card: &Card<'_>, s: &str, kind: CondKind) -> bool {
    // Short blank after a dictionary verb: たら/ても cannot be appended (×するしたら).
    if is_short_supposition_card(card) {
        return false;
    }
    card.hosts.iter().any(|&th| {
        if th.is_empty() || matches!(host_entry_kind(th, card.before), HostKind::Copula) {
            return false;
        }
        if is_dict_form_prefix_append(th, s) {
            return false;
        }
        match kind {
            CondKind::Tara => is_verb_tara_of(th, s),
            CondKind::Temo => is_verb_temo_of(th, s),
            CondKind::Nara => false,
        }
    })
}

/// Host-type gate for plain なら / たら / ても near-misses on supposition cards.
fn plain_cond_allowed(card: &Card<'_>, s: &str, kind: CondKind) -> bool {
    match card_host_kind(card) {
        Some(HostKind::Past) => matches!(s, "ら" | "なら" | "ならば" | "のなら" | "んなら"),
        Some(HostKind::IAdj | HostKind::Neg) => is_bare_nara_fill(s),
        Some(HostKind::DictVerb) => match kind {
            CondKind::Nara => dict_verb_nara_ok(card, s),
            CondKind::Tara | CondKind::Temo => dict_verb_conj_cond_ok(card, s, kind),
        },
        Some(HostKind::Copula) => noun_conditional_near_miss(card, s).is_some(),
        None => false,
    }
}

/// Short copula blank (`だとすると`) answered with the shown noun + だ (`本物だ`).
/// Card hosts stay `"だ"`; the learner typed the noun already visible in `jp_before`.
fn short_copula_expanded_host(card: &Card<'_>, user_host: &str) -> bool {
    if !card.hosts.iter().copied().any(|h| h == "だ") {
        return false;
    }
    let host = super::normalize_jp(user_host);
    let Some(stem) = host.strip_suffix('だ') else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    // Same shown-noun gate as なら / であれば on this card (ruby + readings).
    noun_stem_fits_copula(card, stem)
        || hosts_equal_norm(&host, &format!("{}だ", card.before))
        || readings_equal(stem, card.before)
}

/// Noun / な-adj + だ host (学生だ / short だ) answered with past copula (学生だった / だった).
fn copula_past_host_variant(card: &Card<'_>, user_host: &str) -> bool {
    card.hosts.iter().any(|&th| {
        if th == "だ" {
            return hosts_equal_norm(user_host, "だった");
        }
        let Some(base) = th.strip_suffix('だ') else {
            return false;
        };
        !base.is_empty() && hosts_equal_norm(user_host, &format!("{base}だった"))
    })
}

/// Dictionary verb host (行く) answered with past stem (行った / いった).
fn verb_past_host_variant(card: &Card<'_>, user_host: &str) -> bool {
    let nu = super::normalize_jp(user_host);
    if !(nu.ends_with('た') || nu.ends_with("った")) {
        return false;
    }
    card.hosts.iter().any(|&th| {
        if th.is_empty() || th.ends_with('だ') {
            return false;
        }
        let dict = super::normalize_jp(th);
        if dict.ends_with('く') {
            let stem = dict.strip_suffix('く').unwrap_or(&dict);
            return nu == format!("{stem}いた") || nu == format!("{stem}った");
        }
        if dict.ends_with('ぐ') {
            let stem = dict.strip_suffix('ぐ').unwrap_or(&dict);
            return nu == format!("{stem}いだ");
        }
        if dict.ends_with('る') && dict.chars().count() >= 2 {
            let stem = dict.strip_suffix('る').unwrap_or(&dict);
            return nu == format!("{stem}た");
        }
        false
    })
}

/// Short blank after 来ない → のだ / んだ host before としたら family.
fn noda_host_variant(card: &Card<'_>, user_host: &str, before: &str) -> bool {
    if !card.hosts.iter().any(|h| h.is_empty()) {
        return false;
    }
    let b = super::normalize_jp(before);
    if !(b.ends_with("来ない") || b.ends_with("こない")) {
        return false;
    }
    matches!(user_host, "のだ" | "んだ")
        || hosts_equal_norm(user_host, "のだ")
        || hosts_equal_norm(user_host, "んだ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BeforeTail {
    PastPred,
    IAdj,
    Neg,
    Open,
}

fn before_tail(before: &str) -> BeforeTail {
    let b = super::normalize_jp(before);
    if b.ends_with("来ない") || b.ends_with("こない") || b.ends_with("ない") {
        return BeforeTail::Neg;
    }
    if b.ends_with("しい") || (b.ends_with('い') && !b.ends_with("ない")) {
        return BeforeTail::IAdj;
    }
    if b.ends_with('た') || b.ends_with("った") {
        return BeforeTail::PastPred;
    }
    BeforeTail::Open
}

fn is_short_supposition_card(card: &Card<'_>) -> bool {
    card.hosts.iter().any(|h| h.is_empty())
}

/// Hiragana reading of a short host, so 駅前 / 駅まえ / えきまえ compare equal.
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

/// Trailing `[surface|reading]` pairs from raw ruby markup (last pair = shown host).
fn trailing_ruby_reading(raw: &str) -> Option<String> {
    let mut last = None;
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            let rest = &raw[i + 1..];
            if let Some(bar) = rest.find('|') {
                let surface = &rest[..bar];
                let after = &rest[bar + 1..];
                if !surface.contains(['[', ']', '\n'])
                    && let Some(close) = after.find(']')
                {
                    let reading = &after[..close];
                    if !reading.contains(['[', '\n']) {
                        last = Some(super::normalize_jp(reading));
                        i += 1 + bar + 1 + close + 1;
                        continue;
                    }
                }
            }
        }
        i += raw[i..].chars().next().map_or(1, char::len_utf8);
    }
    last.filter(|r| !r.is_empty())
}

fn readings_equal(a: &str, b: &str) -> bool {
    let na = super::normalize_jp(a);
    let nb = super::normalize_jp(b);
    !na.is_empty()
        && !nb.is_empty()
        && (na == nb || jp_reading(&na) == jp_reading(&nb) || hosts_equal_norm(&na, &nb))
}

fn before_ends_with_host_reading(before: &str, noun: &str, raw_before: &str) -> bool {
    let n = super::normalize_jp(noun);
    if n.is_empty() {
        return false;
    }
    if before.ends_with(&n) {
        return true;
    }
    // Prefer the card's own furigana when the tokenizer disagrees (三月 → さんがつ, not さんつき).
    if trailing_ruby_reading(raw_before).is_some_and(|r| r == n || readings_equal(&r, &n)) {
        return true;
    }
    let want = jp_reading(&n);
    if want.is_empty() {
        return false;
    }
    // Longest-to-shortest suffix of before whose reading matches the noun.
    let starts: Vec<usize> = before.char_indices().map(|(i, _)| i).collect();
    for &i in starts.iter().rev() {
        let suf = &before[i..];
        if suf.chars().count() > 12 {
            continue;
        }
        if jp_reading(suf) == want || readings_equal(suf, &n) {
            return true;
        }
    }
    false
}

/// Noun stem allowed on a copula host: empty (short だ), card base, or shown-before noun.
fn noun_stem_fits_copula(card: &Card<'_>, stem: &str) -> bool {
    card.hosts.iter().any(|&th| {
        if th == "だ" {
            stem.is_empty() || before_ends_with_host_reading(card.before, stem, card.raw_before)
        } else if let Some(base) = th.strip_suffix('だ').filter(|b| !b.is_empty()) {
            // Reject past-verb 〜んだ hosts mis-read as N+だ (呼んだ).
            if matches!(host_entry_kind(th, card.before), HostKind::Past) {
                return false;
            }
            readings_equal(stem, base)
        } else {
            false
        }
    })
}

/// Noun / な-adj + だ near-misses (なら / のなら / だったら / でも / であれば / である…).
fn noun_conditional_near_miss(card: &Card<'_>, s: &str) -> Option<CondKind> {
    // Longest suffixes first so であるなら wins over なら, であっても over でも, etc.
    const ALLOWED: &[(&str, CondKind)] = &[
        ("であっても", CondKind::Temo),
        ("であったら", CondKind::Tara),
        ("であるなら", CondKind::Nara),
        ("であれば", CondKind::Nara),
        ("だったら", CondKind::Tara),
        ("ならば", CondKind::Nara),
        ("のなら", CondKind::Nara),
        ("なら", CondKind::Nara),
        ("でも", CondKind::Temo),
    ];
    for &(suf, kind) in ALLOWED {
        let Some(stem) = s.strip_suffix(suf) else {
            continue;
        };
        if noun_stem_fits_copula(card, stem) {
            return Some(kind);
        }
    }
    None
}

/// E-row + ば tail that conjugates a dictionary-final mora (く→けば, る→れば, い→ければ).
fn ba_tail_for_dict_final(u_row: char) -> Option<&'static str> {
    match u_row {
        'く' => Some("けば"),
        'ぐ' => Some("げば"),
        'す' => Some("せば"),
        'つ' => Some("てば"),
        'ぬ' => Some("ねば"),
        'ぶ' => Some("べば"),
        'む' => Some("めば"),
        'う' => Some("えば"),
        'る' => Some("れば"),
        'い' => Some("ければ"),
        _ => None,
    }
}

fn ba_short_tail_fits_host(host: &str, short: &str) -> bool {
    if short == "ば"
        || short == "ならば"
        || !short.ends_with('ば')
        || !short.chars().all(is_kana_char)
    {
        return false;
    }
    let h = super::normalize_jp(host);
    // ない takes なければ (replaces ない); no ば fill attaches after the shown ない.
    if h.is_empty() || h.ends_with("ない") {
        return false;
    }
    if short == "ければ" {
        // い-adj only (正しければ).
        return h.ends_with('い') && !h.ends_with("ない");
    }
    // Short blank after する: only れば (す→せ is inside すれば; ×するすれば).
    // Full すれば belongs on full-host cards via ba_fill_fits_dict_host.
    let Some(u_row) = last_char(&h) else {
        return false;
    };
    ba_tail_for_dict_final(u_row) == Some(short)
}

/// Full-host ば form that replaces the shown verb (行けば / すれば when host is する).
/// ない hosts accept no ば fill (×来ないければ).
fn ba_fill_fits_dict_host(host: &str, s: &str) -> bool {
    if s == "ば" || s.ends_with("ならば") || !s.ends_with('ば') {
        return false;
    }
    let h = super::normalize_jp(host);
    if h.is_empty() || h.ends_with("ない") {
        return false;
    }
    // Irregular する → すれば / 失敗すれば (blank replaces the whole verb).
    if h.ends_with("する") {
        let stem = h.strip_suffix("する").unwrap_or(&h);
        let expected = format!("{stem}すれば");
        if readings_equal(s, &expected) || hosts_equal_norm(s, &expected) {
            return true;
        }
    }
    if s.chars().all(is_kana_char) {
        return ba_short_tail_fits_host(&h, s);
    }
    // Full conjugation 行けば / 住めば: stem + e-row + ば.
    let Some(u_row) = last_char(&h) else {
        return false;
    };
    let Some(tail) = ba_tail_for_dict_final(u_row) else {
        return false;
    };
    if u_row == 'い' && !h.ends_with('い') {
        return false;
    }
    let stem = h.strip_suffix(u_row).unwrap_or(&h);
    let expected = format!("{stem}{tail}");
    jp_reading(s) == jp_reading(&expected) || hosts_equal_norm(s, &expected)
}

/// Short-blank ば fill: only the e-row tail (れば / めば / ければ), never a full form.
fn ba_fill_fits_before(before: &str, s: &str) -> bool {
    ba_short_tail_fits_host(before, s)
}

/// ば near-miss that fits this card's shown host (short `before` or full-host targets).
fn ba_form_fits_card(card: &Card<'_>, before: &str, s: &str) -> bool {
    if is_short_supposition_card(card) {
        return ba_fill_fits_before(before, s);
    }
    card.hosts
        .iter()
        .any(|&th| !th.is_empty() && ba_fill_fits_dict_host(th, s))
}

const WARINI_SUFFIXES: &[&str] = &["わりには", "わりに", "割には", "割に"];

fn strip_warini_suffix(s: &str) -> Option<(&str, &str)> {
    WARINI_SUFFIXES
        .iter()
        .find_map(|suf| s.strip_suffix(suf).map(|stem| (stem, *suf)))
}

fn is_na_adj_host_surface(h: &str) -> bool {
    crate::nlp::is_na_adjective_dict(h) || crate::nlp::is_na_adjective_dict(&super::normalize_jp(h))
}

/// Verb / い-adj / ない hosts take bare わりに(は); nouns need の.
fn short_warini_verbish(before: &str) -> bool {
    match before_tail(before) {
        BeforeTail::PastPred | BeforeTail::IAdj | BeforeTail::Neg => true,
        BeforeTail::Open => last_char(before).is_some_and(|c| {
            matches!(
                c,
                'る' | 'う' | 'く' | 'ぐ' | 'す' | 'つ' | 'ぬ' | 'ぶ' | 'む' | 'だ'
            )
        }),
    }
}

/// Grammatical わりに(は) after the host shown on a にしては card.
/// Noun → host+の+わりに(は); な-adj → host+な+わりに(は); verb/い-adj → bare わりに(は).
/// `card.before` is already ruby-stripped + normalized (`plain_jp_context`).
fn warini_after_shown_host(card: &Card<'_>, s: &str) -> bool {
    let Some((stem, _)) = strip_warini_suffix(s) else {
        return false;
    };
    card.hosts.iter().any(|&th| {
        if th.is_empty() {
            // Short blank. normalize_jp may fold 駅前→駅まえ, so do not require a CJK final.
            if let Some(noun) = stem.strip_suffix('の') {
                // Noun hosts only (駅前 / 子供); verb/い-adj take bare わりに, not の.
                if short_warini_verbish(card.before) {
                    return false;
                }
                if noun.is_empty() {
                    return true;
                }
                // 駅前のわりには / えきまえのわりには / さんがつのわりには — reading match.
                return before_ends_with_host_reading(card.before, noun, card.raw_before);
            }
            if stem.is_empty() {
                return short_warini_verbish(card.before);
            }
            false
        } else if is_na_adj_host_surface(th) {
            hosts_equal_norm(stem, &format!("{th}な"))
                || stem
                    .strip_suffix('な')
                    .is_some_and(|n| readings_equal(n, th))
        } else {
            // Noun host: only N+の+わりに(は), kanji or kana reading.
            hosts_equal_norm(stem, &format!("{th}の"))
                || stem
                    .strip_suffix('の')
                    .is_some_and(|n| readings_equal(n, th))
        }
    })
}

fn past_host_near_message(user_host: &str, wanted: &str) -> String {
    if user_host.ends_with("だった") || user_host == "だった" {
        format!("Almost! だった is the past of だ; this card shows → {wanted}")
    } else if matches!(user_host, "の" | "ん" | "のだ" | "んだ") {
        format!("Almost! の makes it explanatory; this card shows → {wanted}")
    } else {
        format!("Almost! That past form is fine Japanese; this card shows → {wanted}")
    }
}

fn cond_message(kind: CondKind, card_fam: Family, wanted: &str) -> String {
    match (kind, card_fam) {
        (CondKind::Temo, Family::ToShiteMo) => format!(
            "Almost! ても is the everyday even if; this card wants the hypothetical even supposing → {wanted}"
        ),
        (CondKind::Temo, _) => {
            format!("Almost! ても is even if; this card wants suppose that → {wanted}")
        }
        (_, Family::ToShiteMo) => {
            format!("Almost! That is a plain if; this card wants even supposing → {wanted}")
        }
        _ => format!(
            "Almost! That is an everyday if; this card wants the explicit suppose that → {wanted}"
        ),
    }
}

fn classify(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    before: &str,
    raw_before: &str,
) -> Verdict {
    if is_unit22_part2_slug(grammar_slug) {
        return classify_part2(s, primary, targets, grammar_slug, before, raw_before);
    }
    let Some(card_fam) = slug_family(grammar_slug) else {
        return Verdict::Pass;
    };
    let hosts: Vec<&str> = targets
        .iter()
        .filter_map(|t| split_family(t))
        .filter(|(_, f)| *f == card_fam)
        .map(|(h, _)| h)
        .collect();
    if hosts.is_empty() {
        return Verdict::Pass;
    }
    let card = Card {
        fam: card_fam,
        hosts,
        before,
        raw_before,
    };
    let wanted = wanted_display(primary, targets);

    if let Some((user_host, fam)) = split_family(s) {
        let same_host = card.has_host(user_host) || short_copula_expanded_host(&card, user_host);
        let msg = match (card.fam, fam) {
            (Family::ToShitara, Family::ToShitara) if same_host => format!(
                "Almost! Same suppose that family on the same host; this card lists → {wanted}"
            ),
            (Family::ToShitara, Family::ToShiteMo) if same_host => format!(
                "Almost! としても is even supposing (no change); this card wants suppose that → {wanted}"
            ),
            (Family::ToShiteMo, Family::ToShitara) if same_host => format!(
                "Almost! としたら is supposing that (then a result); this card wants even supposing → {wanted}"
            ),
            (Family::ToShitara | Family::ToShiteMo, Family::ToShiteMo)
                if card.role_reading(user_host) =>
            {
                format!(
                    "Almost! Without だ that reads as even as (として + も); for even supposing it is so, use → {wanted}"
                )
            }
            (Family::ToShitara | Family::ToShiteMo, Family::NiShiteMo)
                if card.bare_bases().any(|b| b == user_host)
                    && !matches!(last_char(&card.full(user_host)), Some('だ' | 'な')) =>
            {
                format!("Almost! にしても is even granting; this card wants → {wanted}")
            }
            (Family::NiShiteWa, Family::NiShiteMo) if same_host => format!(
                "Almost! にしても is even granting; this card wants for (considering), with a surprise → {wanted}"
            ),
            (Family::NiShiteWa, Family::ToShiteWa) if same_host && card.is_nominal() => format!(
                "Almost! としては judges from a role or standard; this card wants for (unexpectedly) → {wanted}"
            ),
            (Family::ToShitara, Family::ToShitara)
                if !same_host
                    && (copula_past_host_variant(&card, user_host)
                        || verb_past_host_variant(&card, user_host)
                        || noda_host_variant(&card, user_host, before)) =>
            {
                past_host_near_message(user_host, &wanted)
            }
            (Family::ToShiteMo, Family::ToShiteMo)
                if !same_host
                    && (copula_past_host_variant(&card, user_host)
                        || verb_past_host_variant(&card, user_host)) =>
            {
                past_host_near_message(user_host, &wanted)
            }
            _ => return Verdict::Incorrect,
        };
        return Verdict::Near(msg);
    }

    // Copula hosts: only noun-type conditionals (なら / のなら / だったら / でも /
    // であれば / であるなら / であったら / であっても). Reject other endings here so they
    // never fall through to a looser path.
    if card_host_kind(&card) == Some(HostKind::Copula) {
        if let Some(kind) = noun_conditional_near_miss(&card, s) {
            return Verdict::Near(cond_message(kind, card.fam, &wanted));
        }
        if plain_conditional(s).is_some() || (s.ends_with('ば') && !s.ends_with("ならば")) {
            return Verdict::Incorrect;
        }
    }

    // ば near-miss: host-fit (すれば / 正しければ / けば / 行けば) → AlmostRight
    // naming the card target; bare ば, ない hosts (×来ないければ), and other misfits
    // → Incorrect (blocks the generic "Close conditional pair" confusable).
    if is_supposition(card.fam) && s.ends_with('ば') && !s.ends_with("ならば") {
        if ba_form_fits_card(&card, before, s) {
            return Verdict::Near(cond_message(CondKind::Nara, card.fam, &wanted));
        }
        return Verdict::Incorrect;
    }

    if is_supposition(card.fam)
        && let Some((_user_host, kind)) = plain_conditional(s)
    {
        if plain_cond_allowed(&card, s, kind) {
            return Verdict::Near(cond_message(kind, card.fam, &wanted));
        }
        return Verdict::Incorrect;
    }

    if matches!(card.fam, Family::NiShiteWa) && warini_after_shown_host(&card, s) {
        return Verdict::Near(format!(
            "Almost! わりに(は) judges by comparison; this card wants for (unexpectedly) → {wanted}"
        ));
    }

    Verdict::Pass
}

// ---------------------------------------------------------------------------
// Unit 22 part 2: くせに / ながらも / かわりに
// ---------------------------------------------------------------------------
//
// Decisions
// 1. Formation (wrong linker の/な/だ, missing linker, く-form before ながらも,
//    dictionary verb before ながらも) is hard Incorrect.
// 2. Grammatical near-synonyms on the same host are AlmostRight naming the card
//    target: のに on a くせに card (no critical tone); くせに / のに / bare ながら
//    on a ながらも card; のに on a trade-off かわりに card.
// 3. Host variants that stay grammatical (past of the shown verb, kana spelling)
//    are AlmostRight naming the target, never hard Incorrect (PR #53).
// 4. Bare ながら concessive without も after an い-adj / な-adj stem / noun is
//    AlmostRight naming ながらも. Simultaneous ながら after an action ます-stem
//    on a ながらも card is Incorrect.
// 5. 残念ながら is a fixed phrase, not ながらも; on a ながらも card it is
//    AlmostRight[synonym] naming the target only if the shown host is 残念.
// 6. そのかわり(に) on a かわりに card is AlmostRight naming かわりに.
// 7. Kanji 代わりに and kana かわりに compare equal after normalize_jp (代→か).

fn split_part2_ending(s: &str) -> Option<(&str, &'static str)> {
    const ENDINGS: &[&str] = &[
        "ながらも",
        "のかわりに",
        "なかわりに",
        "かわりに",
        "のくせに",
        "なくせに",
        "くせに",
        "なのに",
        "のに",
        "ながら",
        "ても",
        "でも",
    ];
    ENDINGS
        .iter()
        .find_map(|end| s.strip_suffix(end).map(|h| (h, *end)))
}

#[allow(dead_code)]
fn host_matches_card(user_host: &str, targets: &[String], ending: &str) -> bool {
    targets.iter().any(|t| {
        t.strip_suffix(ending)
            .is_some_and(|h| h == user_host || readings_fold_eq(h, user_host))
    }) || (user_host.is_empty() && targets.iter().any(|t| t == ending || t.ends_with(ending)))
}

#[allow(dead_code)]
fn readings_fold_eq(a: &str, b: &str) -> bool {
    super::normalize_jp(a) == super::normalize_jp(b)
}

#[allow(dead_code)]
fn card_ending(targets: &[String], slug: &str) -> &'static str {
    match slug {
        "kuse-ni" => {
            if targets.iter().any(|t| t.ends_with("のくせに")) {
                "のくせに"
            } else if targets.iter().any(|t| t.ends_with("なくせに")) {
                "なくせに"
            } else {
                "くせに"
            }
        }
        "nagara-mo" => "ながらも",
        "kawari-ni" => "かわりに",
        _ => "",
    }
}

fn shown_host<'a>(targets: &'a [String], ending: &str) -> &'a str {
    targets
        .iter()
        .find_map(|t| t.strip_suffix(ending))
        .unwrap_or("")
}

#[allow(dead_code)]
fn kuse_host_ok(host: &str, before: &str) -> bool {
    let full = if host.is_empty() { before } else { host };
    if full.is_empty() {
        return false;
    }
    // Noun + の, な-adj + な, or a plain predicate (verb / い-adj / ない / た).
    if full.ends_with('の') || full.ends_with('な') {
        return full.chars().count() >= 2;
    }
    last_char(full).is_some_and(|c| is_kana_char(c) || is_cjk_char(c)) && !full.ends_with('だ')
}

fn joined_host<'a>(user_host: &'a str, before: &'a str) -> &'a str {
    if user_host.is_empty() {
        before
    } else {
        user_host
    }
}

/// Host shape after `normalize_jp`. な-adjective stems are checked before a final た,
/// because 下手 folds to へた and is not a past verb.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HostShape {
    Verb,
    IAdj,
    Noun,
    NaStem,
    MasuStem,
    Linked,
    Unknown,
}

fn host_shape(raw: &str) -> HostShape {
    let s = super::normalize_jp(raw);
    if s.is_empty() {
        return HostShape::Unknown;
    }
    if ends_with_na_stem(&s) {
        return HostShape::NaStem;
    }
    if s.ends_with('の') || s.ends_with('な') || s.ends_with('だ') {
        return HostShape::Linked;
    }
    if is_masu_stem_host(&s) {
        return HostShape::MasuStem;
    }
    if s.ends_with("ない")
        || s.ends_with('た')
        || s.ends_with('る')
        || s.ends_with('う')
        || s.ends_with('く')
        || s.ends_with('ぐ')
        || s.ends_with('す')
        || s.ends_with('つ')
        || s.ends_with('ぬ')
        || s.ends_with('む')
        || s.ends_with('ぶ')
    {
        return HostShape::Verb;
    }
    if s.ends_with('い') {
        return HostShape::IAdj;
    }
    HostShape::Noun
}

fn is_masu_stem_host(s: &str) -> bool {
    const STEMS: &[&str] = &[
        "思い",
        "おもい",
        "知ってい",
        "しってい",
        "見てい",
        "みてい",
        "してい",
    ];
    STEMS.iter().any(|stem| s.ends_with(stem))
}

fn noni_ending_for(shape: HostShape) -> Option<&'static str> {
    match shape {
        HostShape::Verb | HostShape::IAdj => Some("のに"),
        HostShape::Noun | HostShape::NaStem => Some("なのに"),
        _ => None,
    }
}

fn nagara_fits(shape: HostShape) -> bool {
    matches!(
        shape,
        HostShape::IAdj | HostShape::Noun | HostShape::NaStem | HostShape::MasuStem
    )
}

fn kuse_ending_for(shape: HostShape) -> Option<&'static str> {
    match shape {
        HostShape::Verb | HostShape::IAdj => Some("くせに"),
        HostShape::Noun => Some("のくせに"),
        HostShape::NaStem => Some("なくせに"),
        _ => None,
    }
}

#[allow(dead_code)]
fn looks_plain_predicate(full: &str) -> bool {
    full.ends_with('い')
        || full.ends_with('る')
        || full.ends_with('た')
        || full.ends_with('う')
        || full.ends_with('く')
        || full.ends_with('す')
        || full.ends_with('つ')
        || full.ends_with('ぬ')
        || full.ends_with('む')
        || full.ends_with('ぐ')
        || full.ends_with('ぶ')
        || full.ends_with("ない")
}

#[allow(dead_code)]
fn looks_nominal_stem(full: &str) -> bool {
    if full.is_empty() || looks_plain_predicate(full) {
        return false;
    }
    !full.ends_with('の') && !full.ends_with('な') && !full.ends_with('だ')
}

/// のに / なのに attaches grammatically to the shown host.
#[allow(dead_code)]
fn noni_fill_ok(user_end: &str, user_host: &str, before: &str) -> bool {
    let full = joined_host(user_host, before);
    match user_end {
        "のに" => {
            // Verb / い-adj + のに, or the shown host already ends in な (下手なのに).
            looks_plain_predicate(full) || before.ends_with('な') && user_host.is_empty()
        }
        "なのに" => {
            // Noun / な-adj stem + なのに. Not after a plain predicate or a doubled な.
            looks_nominal_stem(full) && user_host != "な" && !full.ends_with("なな")
        }
        _ => false,
    }
}

#[allow(dead_code)]
fn nagara_mo_host_ok(host: &str, before: &str) -> bool {
    nagara_mo_fill_ok(host, before)
}

#[allow(dead_code)]
fn nagara_mo_fill_ok(user_host: &str, before: &str) -> bool {
    let full = joined_host(user_host, before);
    if full.is_empty() {
        return false;
    }
    if full.ends_with('の') || full.ends_with('な') || full.ends_with('だ') {
        return false;
    }
    // い-adj, noun / な-adj stem, or ます-stem (てい / 思い). Not dictionary る / past た.
    if full.ends_with('い') || full.ends_with("てい") {
        return true;
    }
    if looks_nominal_stem(full) {
        return true;
    }
    last_char(full).is_some_and(|c| "きぎしちにびみりえけせてねべめれ".contains(c))
}

const NA_ADJ_STEMS: &[&str] = &[
    "下手",
    "へた",
    "暇",
    "ひま",
    "不便",
    "ふべん",
    "静か",
    "しずか",
    "有名",
    "ゆうめい",
    "便利",
    "べんり",
    "元気",
    "げんき",
    "上手",
    "じょうず",
    "きれい",
    "綺麗",
    "簡単",
    "かんたん",
    "好き",
    "すき",
    "下手くそ",
    "へたくそ",
];

fn ends_with_na_stem(full: &str) -> bool {
    NA_ADJ_STEMS.iter().any(|s| full.ends_with(s))
}

#[allow(dead_code)]
fn kuse_fill_ok(user_end: &str, user_host: &str, before: &str) -> bool {
    let full = joined_host(user_host, before);
    match user_end {
        "くせに" => {
            looks_plain_predicate(full) || before.ends_with('の') || before.ends_with('な')
        }
        "のくせに" => {
            user_host.is_empty() && looks_nominal_stem(before) && !ends_with_na_stem(before)
        }
        "なくせに" => user_host.is_empty() && ends_with_na_stem(before),
        _ => false,
    }
}

/// Full-answer cards (暇なくせに / 狭いながらも) need the host in the fill.
#[allow(dead_code)]
fn fill_covers_full_card(primary: &str, ending: &str, user_host: &str) -> bool {
    if primary == ending || !primary.ends_with(ending) {
        return true;
    }
    !user_host.is_empty()
}

#[allow(dead_code)]
fn kawari_host_ok(host: &str, before: &str) -> bool {
    let full = if host.is_empty() { before } else { host };
    if full.is_empty() {
        return false;
    }
    if full.ends_with('の') || full.ends_with('な') {
        return full.chars().count() >= 2;
    }
    !full.ends_with('だ')
}

#[allow(dead_code)]
fn past_variant_of(shown: &str, user: &str) -> bool {
    if shown.is_empty() || user.is_empty() || shown == user {
        return false;
    }
    // 知っている → 知っていた; 来る → 来た — same stem family, still grammatical.
    let s = super::normalize_jp(shown);
    let u = super::normalize_jp(user);
    if s == u {
        return true;
    }
    if let Some(stem) = s.strip_suffix("ている") {
        return u == format!("{stem}ていた") || u == format!("{stem}てた");
    }
    if let Some(stem) = s.strip_suffix('る') {
        return u == format!("{stem}た") || u.ends_with('た') && u.starts_with(stem);
    }
    false
}

fn near(msg: String) -> Verdict {
    Verdict::Near(msg)
}

fn answer_ending(answer: &str) -> &'static str {
    const ENDS: &[&str] = &[
        "ながらも",
        "のかわりに",
        "なかわりに",
        "かわりに",
        "のくせに",
        "なくせに",
        "くせに",
        "にしては",
        "なのに",
        "のに",
    ];
    ENDS.iter()
        .copied()
        .find(|end| answer.ends_with(end))
        .unwrap_or("")
}

fn full_blank(answer: &str) -> bool {
    let end = answer_ending(answer);
    !end.is_empty() && answer != end
}

/// Short blanks accept only a bare ending. Full blanks accept only the card host plus an ending.
fn near_miss_host<'a>(
    user_host: &'a str,
    before: &'a str,
    answer: &str,
    shown: &str,
) -> Option<&'a str> {
    if full_blank(answer) {
        if user_host.is_empty() {
            return None;
        }
        let shown_n = super::normalize_jp(shown);
        let user_n = super::normalize_jp(user_host);
        if user_n == shown_n
            || shown_n
                .strip_suffix('な')
                .is_some_and(|stem| stem == user_n)
            // 知っていながらも card: accept dictionary ている of the same verb
            // (知っているのに / 知っているくせに) as a grammatical synonym host.
            || (shown_n.ends_with("てい") && user_n == format!("{shown_n}る"))
            || (shown_n.ends_with("でい") && user_n == format!("{shown_n}る"))
        {
            return Some(user_host);
        }
        return None;
    }
    if user_host.is_empty() {
        Some(before)
    } else {
        None
    }
}

fn watched_ending(s: &str) -> bool {
    [
        "ながらも",
        "ながら",
        "くせに",
        "のくせに",
        "なくせに",
        "かわりに",
        "のかわりに",
        "なかわりに",
        "にしては",
        "のに",
        "なのに",
        "ても",
        "でも",
        "くても",
    ]
    .iter()
    .any(|end| s.ends_with(end))
}

fn classify_part2(
    s: &str,
    primary: &str,
    targets: &[String],
    grammar_slug: &str,
    before: &str,
    _raw_before: &str,
) -> Verdict {
    let wanted = wanted_display(primary, targets);
    let named = super::normalize_jp(&wanted);
    let answer_n = super::normalize_jp(primary);
    let ending = answer_ending(&answer_n);
    let shown = shown_host(
        targets,
        if ending.is_empty() {
            "くせに"
        } else {
            ending
        },
    );

    // くても after a shown い-adjective rebuilds ×若いくても. The grammatical
    // 若くても needs the adjective rewritten, which these blanks do not do.
    if s.ends_with("くても") && (grammar_slug == "kuse-ni" || grammar_slug == "contrast-concession")
    {
        return Verdict::Incorrect;
    }

    let Some((user_host, user_end)) = split_part2_ending(s) else {
        if watched_ending(s) {
            return Verdict::Incorrect;
        }
        return Verdict::Pass;
    };

    if targets.iter().any(|t| t == s) {
        return Verdict::Pass;
    }

    let host = near_miss_host(user_host, before, primary, shown);
    let shape = host.map(host_shape);

    if matches!(user_end, "くせに" | "のくせに" | "なくせに")
        && (grammar_slug == "kuse-ni"
            || (grammar_slug == "contrast-concession" && ending.ends_with("くせに")))
    {
        if let (Some(_), Some(shape)) = (host, shape)
            && (kuse_ending_for(shape) == Some(user_end)
                || (user_end == "くせに" && shape == HostShape::Linked))
        {
            return Verdict::Pass;
        }
        return Verdict::Incorrect;
    }

    if user_end == "ながらも"
        && (grammar_slug == "nagara-mo"
            || (grammar_slug == "contrast-concession" && ending == "ながらも"))
    {
        if host.is_some_and(|h| nagara_fits(host_shape(h))) {
            return Verdict::Pass;
        }
        return Verdict::Incorrect;
    }

    if matches!(user_end, "かわりに" | "のかわりに" | "なかわりに") && grammar_slug == "kawari-ni"
    {
        if user_end == "かわりに" && user_host.is_empty() && host.is_some() {
            return Verdict::Pass;
        }
        return Verdict::Incorrect;
    }

    if user_end == "にしては" && grammar_slug == "contrast-concession" {
        if user_host.is_empty() && ending == "にしては" {
            return Verdict::Pass;
        }
        return Verdict::Incorrect;
    }

    if matches!(user_end, "のに" | "なのに") {
        if shape.and_then(noni_ending_for) == Some(user_end) {
            if ending == "のに" || ending == "なのに" {
                return Verdict::Pass;
            }
            return near(format!(
                "Almost! のに is even though without this card's nuance; this card wants → {named}"
            ));
        }
        return Verdict::Incorrect;
    }

    if user_end == "ながらも" || user_end == "ながら" {
        if shape.is_some_and(nagara_fits) {
            if grammar_slug == "kawari-ni" || ending == "にしては" {
                return Verdict::Incorrect;
            }
            return near(format!(
                "Almost! ながらも is a written although; this card wants → {named}"
            ));
        }
        return Verdict::Incorrect;
    }

    if matches!(user_end, "くせに" | "のくせに" | "なくせに") {
        if shape.and_then(kuse_ending_for) == Some(user_end) {
            if grammar_slug == "kawari-ni" || ending == "にしては" || ending == "のに" {
                return Verdict::Incorrect;
            }
            return near(format!(
                "Almost! くせに is critical although; this card wants → {named}"
            ));
        }
        return Verdict::Incorrect;
    }

    if user_end == "でも" {
        if matches!(shape, Some(HostShape::Noun | HostShape::NaStem))
            && (grammar_slug == "kuse-ni" || grammar_slug == "contrast-concession")
        {
            return near(format!(
                "Almost! でも is even if; this card wants → {named}"
            ));
        }
        return Verdict::Incorrect;
    }

    if user_end == "ても" || watched_ending(s) {
        return Verdict::Incorrect;
    }
    Verdict::Pass
}

// ---------------------------------------------------------------------------
// Public hooks called from `src/srs.rs`
// ---------------------------------------------------------------------------

/// Emoji / decorative-prefix exact match → Correct (before structural / near-miss paths).
pub(super) fn try_unit22_emoji_exact_correct(
    norm_in: &str,
    targets: &[String],
    grammar_slug: &str,
) -> Option<String> {
    if !is_unit22_slug(grammar_slug) {
        return None;
    }
    let stripped = strip_decorative_prefix(norm_in);
    if stripped == norm_in || stripped.is_empty() {
        return None;
    }
    targets.iter().find(|t| t.as_str() == stripped).cloned()
}

/// Unit 22 hard `Incorrect` formation / mix-up errors (before near-miss and confusable).
pub(super) fn is_unit22_structural_error(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    _jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> bool {
    if !is_unit22_slug(grammar_slug) {
        return false;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || is_target(s, targets) {
        return false;
    }
    let before = plain_jp_context(jp_before);
    matches!(
        classify(s, primary, targets, grammar_slug, &before, jp_before),
        Verdict::Incorrect
    )
}

/// Unit 22 grammatical near-misses (`AlmostRight` with identical bare / emoji parity).
pub(super) fn try_unit22_near_miss(
    norm_in: &str,
    targets: &[String],
    _hint: &str,
    grammar_slug: &str,
    _jp_after: &str,
    jp_before: &str,
    primary: &str,
) -> Option<(String, &'static str)> {
    if !is_unit22_slug(grammar_slug) {
        return None;
    }
    let s = strip_decorative_prefix(norm_in);
    if s.is_empty() || is_target(s, targets) {
        return None;
    }
    let before = plain_jp_context(jp_before);
    match classify(s, primary, targets, grammar_slug, &before, jp_before) {
        Verdict::Near(msg) => Some((msg, "synonym")),
        Verdict::Incorrect | Verdict::Pass => None,
    }
}

/// For Unit 22 only: strip 🌸/😀 once so bare and emoji-prefixed inputs share every
/// subsequent grading path. Other units unchanged.
pub(super) fn unit22_grade_input(norm_in: String, grammar_slug: &str) -> String {
    if !is_unit22_slug(grammar_slug) {
        return norm_in;
    }
    let stripped = strip_decorative_prefix(&norm_in);
    let folded = stripped.replace('癖', "くせ");
    if folded.is_empty() { norm_in } else { folded }
}

#[cfg(test)]
mod tests {
    use super::super::{GradeOutcome, grade_answer};
    use super::*;

    const PREFIXES: [&str; 3] = ["", "🌸", "😀"];

    fn n(s: &str) -> String {
        super::super::normalize_jp(s)
    }

    /// Seed card for `slug` whose primary answer is `answer` and whose `jp_before`
    /// contains `needle`.
    fn card(slug: &str, answer: &str, needle: &str) -> &'static crate::seed_data::SeedSentence {
        let g = crate::seed_data_extra::all_seed_grammar()
            .into_iter()
            .find(|g| g.slug == slug)
            .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
        crate::seed_data_extra::sentences_for_grammar(g)
            .into_iter()
            .find(|s| s.answer == answer && s.jp_before.contains(needle))
            .unwrap_or_else(|| panic!("no {slug} card {answer} / {needle}"))
    }

    fn grade_on(slug: &str, s: &crate::seed_data::SeedSentence, input: &str) -> GradeOutcome {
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

    fn assert_synonym_naming(o: GradeOutcome, wanted: &str, ctx: &str) {
        match o {
            GradeOutcome::AlmostRight { category, hint } => {
                assert_eq!(category, "synonym", "{ctx}: {hint}");
                assert!(
                    hint.contains(wanted),
                    "{ctx}: hint must name {wanted}: {hint}"
                );
            }
            other => panic!("{ctx}: expected AlmostRight[synonym], got {other:?}"),
        }
    }

    fn assert_incorrect_all_prefixes(cases: &[(&str, &crate::seed_data::SeedSentence, &str)]) {
        for prefix in PREFIXES {
            for &(slug, s, bad) in cases {
                let input = format!("{prefix}{bad}");
                assert_eq!(
                    grade_on(slug, s, &input),
                    GradeOutcome::Incorrect,
                    "{slug}: {input} on {} / {}",
                    s.jp_before,
                    s.answer
                );
            }
        }
    }

    fn assert_synonym_all_prefixes(cases: &[(&str, &crate::seed_data::SeedSentence, &str)]) {
        for prefix in PREFIXES {
            for &(slug, s, near) in cases {
                let input = format!("{prefix}{near}");
                assert_synonym_naming(
                    grade_on(slug, s, &input),
                    &n(s.answer),
                    &format!("{slug}: {input} on {}", s.jp_before),
                );
            }
        }
    }

    #[test]
    fn unit22_slug_gate_blocks_other_units() {
        for slug in UNIT22_PART1_SLUGS {
            assert!(is_unit22_slug(slug));
        }
        for slug in UNIT22_PART2_SLUGS {
            assert!(is_unit22_slug(slug));
        }
        for slug in [
            "tara-conditional",
            "te-mo-even-if",
            "to-shite",
            "uchi-ni",
            "noni",
            "nagara",
        ] {
            assert!(!is_unit22_slug(slug));
            assert!(!is_unit22_structural_error(
                "学生としたら",
                &[n("学生だとしたら")],
                "",
                slug,
                "。",
                "もし彼がまだ",
                "学生だとしたら",
            ));
            assert!(
                try_unit22_near_miss(
                    "子供としても",
                    &[n("子供だとしても")],
                    "",
                    slug,
                    "。",
                    "",
                    "子供だとしても",
                )
                .is_none()
            );
            assert!(try_unit22_emoji_exact_correct("🌸としたら", &[n("としたら")], slug).is_none());
            assert_eq!(unit22_grade_input("🌸としたら".into(), slug), "🌸としたら");
        }
        assert_eq!(
            unit22_grade_input("🌸としたら".into(), "to-shitara"),
            "としたら"
        );
        assert_eq!(
            unit22_grade_input("😀にしては".into(), "ni-shite-wa"),
            "にしては"
        );
        assert_eq!(
            try_unit22_emoji_exact_correct("😀としても", &[n("としても")], "to-shite-mo"),
            Some(n("としても"))
        );
    }

    #[test]
    fn unit22_seed_match_patterns_are_gated_reader_keys() {
        for (slug, pat) in [
            ("to-shitara", "〈to-shitara〉"),
            ("to-shite-mo", "〈to-shite-mo〉"),
            ("ni-shite-wa", "〈ni-shite-wa〉"),
            ("kuse-ni", "〈kuse-ni〉"),
            ("nagara-mo", "〈nagara-mo〉"),
            ("kawari-ni", "〈kawari-ni〉"),
        ] {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            assert_eq!(g.match_patterns, &[pat]);
        }
    }

    #[test]
    fn unit22_every_seed_answer_and_alt_correct_bare_and_emoji() {
        for slug in UNIT22_PART1_SLUGS.iter().chain(UNIT22_PART2_SLUGS.iter()) {
            let g = crate::seed_data_extra::all_seed_grammar()
                .into_iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            let sents = crate::seed_data_extra::sentences_for_grammar(g);
            assert!(sents.len() >= 6, "{slug} needs 6+ cards");
            for s in sents {
                for form in std::iter::once(&s.answer).chain(s.alt_answers.iter()) {
                    for prefix in PREFIXES {
                        let input = format!("{prefix}{form}");
                        assert!(
                            matches!(grade_on(slug, s, &input), GradeOutcome::Correct { .. }),
                            "{slug}: {input} must be Correct on {}",
                            s.jp_before
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn unit22_to_shitara_family_variants_correct_or_synonym() {
        let depart = card("to-shitara", "としたら", "出発");
        for prefix in PREFIXES {
            for form in ["としたら", "とすれば", "とすると"] {
                let input = format!("{prefix}{form}");
                assert!(
                    matches!(
                        grade_on("to-shitara", depart, &input),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input} listed on 出発 card"
                );
            }
        }
        let lottery = card("to-shitara", "としたら", "宝");
        let mistake = card("to-shitara", "とすれば", "情報");
        // Listed family members are Correct; an unlisted same-host member is
        // AlmostRight only when the card omitted it. Content seeds list the
        // three supposition endings on these cards, so とすると is Correct there.
        for prefix in PREFIXES {
            for (slug_card, form) in [
                (lottery, "とすると"),
                (mistake, "とすると"),
                (
                    card("to-shitara", "学生だとしたら", "まだ"),
                    "学生だとすると",
                ),
                (
                    card("to-shitara", "学生だとしたら", "まだ"),
                    "がくせいだとすると",
                ),
            ] {
                let input = format!("{prefix}{form}");
                assert!(
                    matches!(
                        grade_on("to-shitara", slug_card, &input),
                        GradeOutcome::Correct { .. }
                    ),
                    "{input} listed on {}",
                    slug_card.jp_before
                );
            }
        }
    }

    #[test]
    fn unit22_formation_errors_incorrect_bare_and_emoji() {
        let student = card("to-shitara", "学生だとしたら", "まだ");
        let live = card("to-shitara", "としたら", "住");
        let lottery = card("to-shitara", "としたら", "宝");
        let child = card("to-shite-mo", "子供だとしても", "やった");
        let truth = card("to-shite-mo", "本当だとしても", "話");
        let quiet = card("to-shite-mo", "静かだとしても", "部屋");
        let rain = card("to-shite-mo", "としても", "雨");
        let kid = card("ni-shite-wa", "にしては", "子供");
        let gakusei = card("ni-shite-wa", "学生にしては", "彼");
        let famous = card("ni-shite-wa", "有名にしては", "店");
        let first = card("ni-shite-wa", "にしては", "はじ");
        assert_incorrect_all_prefixes(&[
            ("to-shitara", student, "学生としたら"),
            ("to-shitara", student, "学生なとしたら"),
            ("to-shitara", student, "学生のとしたら"),
            ("to-shitara", student, "がくせいとしたら"),
            ("to-shitara", student, "学生とすれば"),
            ("to-shitara", live, "のとしたら"),
            ("to-shitara", live, "だとしたら"),
            ("to-shitara", lottery, "のとしたら"),
            ("to-shite-mo", truth, "本当としても"),
            ("to-shite-mo", truth, "本当なとしても"),
            ("to-shite-mo", truth, "ほんとうとしても"),
            ("to-shite-mo", child, "子供なとしても"),
            ("to-shite-mo", quiet, "静かとしても"),
            ("to-shite-mo", quiet, "静かなとしても"),
            ("to-shite-mo", rain, "のとしても"),
            ("to-shite-mo", rain, "だとしても"),
            ("ni-shite-wa", kid, "だにしては"),
            ("ni-shite-wa", kid, "なにしては"),
            ("ni-shite-wa", gakusei, "学生だにしては"),
            ("ni-shite-wa", gakusei, "学生なにしては"),
            ("ni-shite-wa", gakusei, "がくせいだにしては"),
            ("ni-shite-wa", famous, "有名なにしては"),
            ("ni-shite-wa", famous, "有名だにしては"),
            ("ni-shite-wa", first, "だにしては"),
            ("ni-shite-wa", first, "のにしては"),
        ]);
        // Structural check alone for full-host forms not on a seed card.
        for (input, target, slug) in [
            ("😀行くのとしたら", "行くとしたら", "to-shitara"),
            ("行くだとしたら", "行くとしたら", "to-shitara"),
            ("🌸静かなにしては", "静かにしては", "ni-shite-wa"),
            ("静かだとしても", "静かだとしても", "to-shite-mo"),
        ] {
            let expect = input.trim_start_matches(['😀', '🌸']) != target;
            assert_eq!(
                is_unit22_structural_error(&n(input), &[n(target)], "", slug, "。", "", target),
                expect,
                "{input} vs {target}"
            );
        }
        assert!(is_unit22_structural_error(
            &n("静かとしても"),
            &[n("静かだとしても")],
            "",
            "to-shite-mo",
            "。",
            "どんなに",
            "静かだとしても",
        ));
    }

    #[test]
    fn unit22_role_reading_toshitemo_is_almost_right_never_incorrect() {
        let child = card("to-shite-mo", "子供だとしても", "やった");
        let student = card("to-shitara", "学生だとしたら", "まだ");
        assert_synonym_all_prefixes(&[
            ("to-shite-mo", child, "子供としても"),
            ("to-shite-mo", child, "こどもとしても"),
            ("to-shitara", student, "学生としても"),
        ]);
        let o = grade_on("to-shite-mo", child, "🌸子供としても");
        let GradeOutcome::AlmostRight { hint, .. } = o else {
            panic!("expected AlmostRight");
        };
        assert!(hint.contains("子供だとしても"), "{hint}");
        // Bare として drops the concession.
        assert_incorrect_all_prefixes(&[
            ("to-shite-mo", child, "子供として"),
            ("to-shite-mo", child, "子供だとして"),
        ]);
    }

    #[test]
    fn unit22_nishitemo_on_nishitewa_card_is_almost_right() {
        let kid = card("ni-shite-wa", "にしては", "子供");
        let gakusei = card("ni-shite-wa", "学生にしては", "彼");
        let first = card("ni-shite-wa", "にしては", "はじ");
        let studied = card("ni-shite-wa", "にしては", "勉強");
        let march = card("ni-shite-wa", "にしては", "三月");
        assert_synonym_all_prefixes(&[
            ("ni-shite-wa", kid, "にしても"),
            ("ni-shite-wa", gakusei, "学生にしても"),
            ("ni-shite-wa", gakusei, "がくせいにしても"),
            ("ni-shite-wa", first, "にしても"),
            ("ni-shite-wa", studied, "にしても"),
            ("ni-shite-wa", march, "としては"),
            ("ni-shite-wa", gakusei, "学生としては"),
        ]);
        assert_incorrect_all_prefixes(&[
            ("ni-shite-wa", gakusei, "学生だにしても"),
            ("ni-shite-wa", kid, "なにしても"),
            ("ni-shite-wa", studied, "としては"),
            ("ni-shite-wa", kid, "としても"),
            ("ni-shite-wa", kid, "だとしても"),
            ("ni-shite-wa", kid, "だとしたら"),
            ("ni-shite-wa", gakusei, "学生だとしたら"),
        ]);
    }

    #[test]
    fn unit22_plain_conditionals_on_supposition_cards() {
        let lottery = card("to-shitara", "としたら", "宝");
        let live = card("to-shitara", "としたら", "住");
        let student = card("to-shitara", "学生だとしたら", "まだ");
        let rain = card("to-shite-mo", "としても", "雨");
        let truth = card("to-shite-mo", "本当だとしても", "話");
        let quiet = card("to-shite-mo", "静かだとしても", "部屋");
        let hurry = card("to-shite-mo", "としても", "急");
        let depart = card("to-shitara", "としたら", "出発");
        let aru = card("to-shitara", "としたら", "自由");
        let tadashii = card("to-shitara", "とすれば", "正");
        let konai = card("to-shitara", "としたら", "来|こ");
        let ikou = card("to-shitara", "行くとしたら", "東京");
        let honmono = card("to-shitara", "だとすると", "本物");
        let fail = card("to-shite-mo", "としても", "失敗");
        assert_synonym_all_prefixes(&[
            ("to-shitara", lottery, "ら"),
            ("to-shitara", lottery, "なら"),
            ("to-shitara", lottery, "とするならば"),
            ("to-shitara", live, "なら"),
            ("to-shitara", live, "のなら"),
            ("to-shitara", live, "めば"),
            ("to-shitara", live, "とするならば"),
            ("to-shitara", student, "学生なら"),
            ("to-shitara", student, "学生だったら"),
            ("to-shitara", student, "学生でも"),
            ("to-shitara", live, "にしても"),
            ("to-shitara", depart, "れば"),
            ("to-shitara", depart, "とするならば"),
            ("to-shitara", aru, "れば"),
            ("to-shitara", aru, "とするならば"),
            ("to-shitara", tadashii, "ければ"),
            ("to-shitara", tadashii, "とするならば"),
            ("to-shitara", konai, "とするならば"),
            ("to-shitara", ikou, "けば"),
            ("to-shitara", ikou, "行けば"),
            ("to-shite-mo", rain, "なら"),
            ("to-shite-mo", rain, "にしても"),
            ("to-shite-mo", truth, "本当でも"),
            ("to-shite-mo", truth, "本当だったら"),
            ("to-shite-mo", truth, "本当にしても"),
            ("to-shite-mo", quiet, "静かでも"),
            ("to-shite-mo", quiet, "静かなら"),
            ("to-shite-mo", hurry, "ら"),
            ("to-shite-mo", fail, "れば"),
        ]);
        // Past / dict / い-adj / ない: reject unrelated hosts and wrong endings.
        assert_incorrect_all_prefixes(&[
            ("to-shitara", lottery, "たなら"),
            ("to-shitara", lottery, "たならば"),
            ("to-shitara", lottery, "そうなら"),
            ("to-shitara", lottery, "ようなら"),
            ("to-shitara", lottery, "ないなら"),
            ("to-shitara", lottery, "いなら"),
            ("to-shitara", lottery, "であるなら"),
            ("to-shitara", lottery, "でないなら"),
            ("to-shitara", lottery, "がくせいなら"),
            ("to-shitara", lottery, "するなら"),
            ("to-shitara", lottery, "たら"),
            ("to-shitara", lottery, "ても"),
            ("to-shitara", lottery, "かったら"),
            ("to-shitara", lottery, "ば"),
            ("to-shitara", live, "たら"),
            ("to-shitara", live, "ても"),
            ("to-shitara", live, "ば"),
            ("to-shitara", live, "れば"),
            ("to-shitara", live, "住むれば"),
            ("to-shitara", live, "かったら"),
            ("to-shitara", live, "くても"),
            ("to-shitara", live, "なかったら"),
            ("to-shitara", live, "だったら"),
            ("to-shitara", live, "れても"),
            ("to-shitara", live, "したら"),
            ("to-shitara", live, "でしたら"),
            ("to-shitara", live, "しても"),
            ("to-shitara", live, "そうなら"),
            ("to-shitara", live, "がくせいなら"),
            ("to-shitara", depart, "ば"),
            ("to-shitara", depart, "すれば"),
            ("to-shitara", depart, "したら"),
            ("to-shitara", depart, "でしたら"),
            ("to-shitara", depart, "しても"),
            ("to-shitara", depart, "するなら"),
            ("to-shitara", depart, "がくせいなら"),
            ("to-shitara", depart, "かったら"),
            ("to-shitara", depart, "くても"),
            ("to-shitara", depart, "なかったら"),
            ("to-shitara", depart, "だったら"),
            ("to-shitara", depart, "れても"),
            ("to-shitara", aru, "あれば"),
            ("to-shitara", aru, "かったら"),
            ("to-shitara", aru, "くても"),
            ("to-shitara", aru, "なかったら"),
            ("to-shitara", aru, "だったら"),
            ("to-shitara", aru, "れても"),
            ("to-shitara", live, "住めば"),
            ("to-shitara", lottery, "ようなら"),
            ("to-shite-mo", fail, "すれば"),
            ("to-shite-mo", fail, "住めば"),
            ("to-shitara", student, "学生たら"),
            ("to-shitara", student, "学生だなら"),
            ("to-shitara", student, "学生だにしても"),
            ("to-shitara", student, "ば"),
            ("to-shitara", student, "れば"),
            ("to-shitara", student, "ければ"),
            ("to-shitara", student, "学生かったら"),
            ("to-shitara", student, "学生くても"),
            ("to-shitara", student, "学生なかったら"),
            ("to-shitara", student, "学生れても"),
            ("to-shitara", live, "学生なら"),
            ("to-shitara", tadashii, "たら"),
            ("to-shitara", tadashii, "ても"),
            ("to-shitara", tadashii, "でも"),
            ("to-shitara", tadashii, "ば"),
            ("to-shitara", tadashii, "であれば"),
            ("to-shitara", konai, "たら"),
            ("to-shitara", konai, "ても"),
            ("to-shitara", konai, "でも"),
            ("to-shitara", konai, "ば"),
            ("to-shitara", konai, "ければ"),
            ("to-shitara", konai, "なければ"),
            ("to-shitara", konai, "れば"),
            ("to-shitara", konai, "であれば"),
            ("to-shitara", ikou, "ば"),
            ("to-shitara", ikou, "れば"),
            ("to-shitara", ikou, "ければ"),
            ("to-shitara", ikou, "いくば"),
            ("to-shitara", tadashii, "たなら"),
            ("to-shitara", tadashii, "そうなら"),
            ("to-shitara", tadashii, "がくせいなら"),
            ("to-shitara", konai, "たなら"),
            ("to-shitara", konai, "そうなら"),
            ("to-shitara", konai, "がくせいなら"),
            ("to-shitara", ikou, "であれば"),
            ("to-shitara", ikou, "だったら"),
            ("to-shitara", ikou, "かったら"),
            ("to-shitara", ikou, "行くくても"),
            ("to-shitara", ikou, "行くれても"),
            ("to-shitara", ikou, "行くても"),
            ("to-shitara", ikou, "いくだったら"),
            ("to-shitara", ikou, "いくかったら"),
            ("to-shitara", ikou, "いくくても"),
            ("to-shitara", ikou, "いくれても"),
            ("to-shitara", ikou, "いくても"),
            ("to-shitara", ikou, "いくでしたら"),
            ("to-shitara", honmono, "ば"),
            ("to-shitara", honmono, "れば"),
            ("to-shitara", honmono, "ければ"),
            ("to-shitara", honmono, "だば"),
            ("to-shitara", honmono, "かったら"),
            ("to-shitara", honmono, "くても"),
            ("to-shitara", honmono, "なかったら"),
            ("to-shitara", honmono, "れても"),
            ("to-shitara", honmono, "がくせいなら"),
            ("to-shitara", honmono, "学生であるなら"),
            ("to-shite-mo", rain, "ても"),
            ("to-shite-mo", rain, "たら"),
            ("to-shite-mo", rain, "たなら"),
            ("to-shite-mo", rain, "そうなら"),
            ("to-shite-mo", rain, "がくせいなら"),
            ("to-shite-mo", quiet, "静かても"),
            ("to-shite-mo", quiet, "静かだなら"),
            ("to-shite-mo", quiet, "静かなにしても"),
            ("to-shite-mo", quiet, "静かかったら"),
            ("to-shite-mo", quiet, "静かくても"),
            ("to-shite-mo", hurry, "ても"),
            ("to-shite-mo", hurry, "たなら"),
        ]);
        // Noun/だ hosts: noun-type conditionals including のなら / である….
        let truth = card("to-shite-mo", "本当だとしても", "話");
        let child = card("to-shite-mo", "子供だとしても", "やった");
        assert_synonym_all_prefixes(&[
            ("to-shitara", student, "学生であれば"),
            ("to-shitara", student, "学生であるなら"),
            ("to-shitara", student, "学生のなら"),
            ("to-shitara", student, "学生であったら"),
            ("to-shitara", student, "学生であっても"),
            ("to-shitara", honmono, "であれば"),
            ("to-shitara", honmono, "本物であれば"),
            ("to-shitara", honmono, "本物のなら"),
            ("to-shitara", honmono, "本物であるなら"),
            ("to-shitara", honmono, "本物であったら"),
            ("to-shitara", honmono, "本物であっても"),
            ("to-shitara", honmono, "だったら"),
            ("to-shitara", honmono, "でも"),
            ("to-shitara", honmono, "なら"),
            ("to-shitara", ikou, "行くなら"),
            ("to-shitara", ikou, "いくなら"),
            ("to-shitara", ikou, "行ったら"),
            ("to-shitara", ikou, "行っても"),
            ("to-shite-mo", truth, "本当であれば"),
            ("to-shite-mo", quiet, "静かであれば"),
            ("to-shite-mo", child, "子供であれば"),
        ]);
        assert_incorrect_all_prefixes(&[
            ("to-shite-mo", truth, "本当かったら"),
            ("to-shite-mo", truth, "本当くても"),
            ("to-shite-mo", truth, "本当なかったら"),
            ("to-shite-mo", truth, "本当れても"),
            ("to-shite-mo", child, "子供かったら"),
            ("to-shite-mo", child, "子供くても"),
            ("to-shite-mo", child, "子供なかったら"),
            ("to-shite-mo", child, "子供れても"),
        ]);
        for prefix in PREFIXES {
            let input = format!("{prefix}けば");
            let o = grade_on("to-shitara", ikou, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("行くとしたら"),
                "{input}: hint must name card target: {hint}"
            );
            assert!(
                !hint.contains("Close conditional"),
                "{input}: hint must not be the generic confusable: {hint}"
            );
            let input = format!("{prefix}学生であれば");
            let o = grade_on("to-shitara", student, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("学生だとしたら"),
                "{input}: hint must name card target: {hint}"
            );
        }
    }

    #[test]
    fn unit22_past_and_noda_host_variants_are_almost_right() {
        let student = card("to-shitara", "学生だとしたら", "まだ");
        let child = card("to-shite-mo", "子供だとしても", "やった");
        let truth = card("to-shite-mo", "本当だとしても", "話");
        let ikou = card("to-shitara", "行くとしたら", "東京");
        let konai = card("to-shitara", "としたら", "来|こ");
        let honmono = card("to-shitara", "だとすると", "本物");
        assert_synonym_all_prefixes(&[
            ("to-shitara", student, "学生だったとしたら"),
            ("to-shitara", student, "学生だったとすれば"),
            ("to-shitara", student, "がくせいだったとしたら"),
            ("to-shite-mo", child, "子供だったとしても"),
            ("to-shite-mo", truth, "本当だったとしても"),
            ("to-shitara", ikou, "行ったとしたら"),
            ("to-shitara", ikou, "いったとしたら"),
            ("to-shitara", konai, "のだとしたら"),
            ("to-shitara", konai, "んだとしたら"),
            ("to-shitara", honmono, "だったとすると"),
            ("to-shitara", honmono, "だったとしたら"),
            ("to-shitara", honmono, "だったとすれば"),
        ]);
        for prefix in PREFIXES {
            let input = format!("{prefix}学生だったとしたら");
            let o = grade_on("to-shitara", student, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("学生だとしたら"),
                "{input}: hint must name card target: {hint}"
            );
            assert!(
                hint.contains("だった is the past of だ"),
                "{input}: hint should say what differs: {hint}"
            );
            assert!(
                !hint.contains("related host"),
                "{input}: hint must not say vague 'related host': {hint}"
            );
        }
        for prefix in PREFIXES {
            let input = format!("{prefix}だったとすると");
            let o = grade_on("to-shitara", honmono, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("だとすると"),
                "{input}: hint must name card target: {hint}"
            );
            assert!(
                hint.contains("だった is the past of だ"),
                "{input}: hint should say what differs: {hint}"
            );
        }
        assert_incorrect_all_prefixes(&[
            ("to-shitara", student, "学生としたら"),
            ("to-shite-mo", truth, "本当としても"),
        ]);
    }

    #[test]
    fn unit22_short_copula_full_host_family_is_almost_right() {
        // Short blank `だとすると` after 本物: repeating 本物だ is the same host as だ.
        let honmono = card("to-shitara", "だとすると", "本物");
        let student = card("to-shitara", "学生だとしたら", "まだ");
        assert_synonym_all_prefixes(&[
            ("to-shitara", honmono, "だとするならば"),
            ("to-shitara", honmono, "本物だとするならば"),
            ("to-shitara", honmono, "ほんものだとするならば"),
            ("to-shitara", honmono, "本物だとすると"),
            ("to-shitara", honmono, "本物だとしたら"),
            ("to-shitara", honmono, "本物だとすれば"),
            // Full-host student card still treats unlisted same-host family as synonym.
            ("to-shitara", student, "学生だとするならば"),
        ]);
        for prefix in PREFIXES {
            let input = format!("{prefix}本物だとするならば");
            let o = grade_on("to-shitara", honmono, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("だとすると"),
                "{input}: hint must name card target: {hint}"
            );
            assert!(
                hint.contains("Same suppose that family on the same host"),
                "{input}: hint should match short-host family wording: {hint}"
            );
        }
        assert_incorrect_all_prefixes(&[
            ("to-shitara", honmono, "学生だとするならば"),
            ("to-shitara", honmono, "学生だとすると"),
            ("to-shitara", honmono, "学生だとしたら"),
            ("to-shitara", student, "だとするならば"),
        ]);
    }

    #[test]
    fn unit22_nda_past_verb_host_is_not_copula() {
        // 呼んだ ends with だ but is past of 呼ぶ, not N+だ — must not take noun endings.
        let alts = vec![n("呼んだとすれば"), n("呼んだとすると")];
        for prefix in PREFIXES {
            for (inp, want_near) in [
                ("ら", true),
                ("なら", true),
                ("のなら", true),
                ("だったら", false),
                ("でも", false),
                ("であれば", false),
                ("かったら", false),
                ("くても", false),
            ] {
                let input = format!("{prefix}{inp}");
                let o = grade_answer(
                    &input,
                    "呼んだとしたら",
                    &alts,
                    "h",
                    "to-shitara",
                    "。",
                    "[彼|かれ]が",
                );
                if want_near {
                    assert!(
                        matches!(o, GradeOutcome::AlmostRight { .. }),
                        "{input}: past 呼んだ should allow {inp}: {o:?}"
                    );
                } else {
                    assert!(
                        matches!(o, GradeOutcome::Incorrect),
                        "{input}: past 呼んだ must reject noun/i-adj ending {inp}: {o:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn unit22_kana_noun_da_host_is_copula_not_past() {
        // ほんだ / きれいだ look like 〜んだ / 〜いだ but are N/な-adj+だ, not verb past.
        for (answer, base) in [("ほんだとしたら", "ほん"), ("きれいだとしたら", "きれい")]
        {
            let alts = vec![n(&answer.replace("としたら", "とすれば"))];
            for prefix in PREFIXES {
                for (inp, want_near) in [
                    (format!("{base}なら"), true),
                    (format!("{base}だったら"), true),
                    (format!("{base}でも"), true),
                    ("ら".into(), false),
                    ("なら".into(), false),
                ] {
                    let input = format!("{prefix}{inp}");
                    let o = grade_answer(&input, answer, &alts, "h", "to-shitara", "。", "もし");
                    if want_near {
                        assert!(
                            matches!(o, GradeOutcome::AlmostRight { .. }),
                            "{input} on {answer}: kana noun+だ is copula: {o:?}"
                        );
                    } else {
                        assert!(
                            matches!(o, GradeOutcome::Incorrect),
                            "{input} on {answer}: not a past short fill: {o:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn unit22_warini_on_nishitewa_is_almost_right() {
        let kid = card("ni-shite-wa", "にしては", "子供");
        let famous = card("ni-shite-wa", "有名にしては", "店");
        let first = card("ni-shite-wa", "にしては", "はじ");
        let station = card("ni-shite-wa", "にしては", "駅前");
        let gakusei = card("ni-shite-wa", "学生にしては", "彼");
        let cases: &[(&str, &crate::seed_data::SeedSentence, &str)] = &[
            ("ni-shite-wa", kid, "のわりには"),
            ("ni-shite-wa", kid, "のわりに"),
            ("ni-shite-wa", station, "のわりには"),
            ("ni-shite-wa", station, "駅前のわりには"),
            ("ni-shite-wa", station, "えきまえのわりには"),
            ("ni-shite-wa", famous, "有名なわりには"),
            ("ni-shite-wa", famous, "ゆうめいなわりには"),
            ("ni-shite-wa", first, "わりには"),
            ("ni-shite-wa", first, "わりに"),
            ("ni-shite-wa", gakusei, "学生のわりには"),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "三月"),
                "のわりには",
            ),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "三月"),
                "三月のわりには",
            ),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "三月"),
                "さんがつのわりには",
            ),
        ];
        for prefix in PREFIXES {
            for &(slug, s, near) in cases {
                let input = format!("{prefix}{near}");
                assert_synonym_naming(
                    grade_on(slug, s, &input),
                    s.answer,
                    &format!("{slug}: {input} on {}", s.jp_before),
                );
            }
        }
        assert_incorrect_all_prefixes(&[
            ("ni-shite-wa", station, "わりには"),
            ("ni-shite-wa", gakusei, "学生わりには"),
            ("ni-shite-wa", gakusei, "学生なわりには"),
            ("ni-shite-wa", famous, "有名わりには"),
            ("ni-shite-wa", famous, "有名のわりには"),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "三月"),
                "わりには",
            ),
        ]);
    }

    #[test]
    fn unit22_hint_names_primary_kanji_display() {
        let famous = card("ni-shite-wa", "有名にしては", "店");
        for prefix in PREFIXES {
            let input = format!("{prefix}有名にしても");
            let o = grade_on("ni-shite-wa", famous, &input);
            let GradeOutcome::AlmostRight { hint, .. } = o else {
                panic!("{input}: expected AlmostRight");
            };
            assert!(
                hint.contains("有名にしては"),
                "{input}: hint should show kanji primary, got {hint}"
            );
            assert!(
                !hint.contains("ゆうめいにしては"),
                "{input}: hint should not be kana-folded primary: {hint}"
            );
        }
    }

    #[test]
    fn unit22_toshitemo_vs_toshitara_cross_cards() {
        let rain = card("to-shite-mo", "としても", "雨");
        let truth = card("to-shite-mo", "本当だとしても", "話");
        let quiet = card("to-shite-mo", "静かだとしても", "部屋");
        let live = card("to-shitara", "としたら", "住");
        let student = card("to-shitara", "学生だとしたら", "まだ");
        assert_synonym_all_prefixes(&[
            ("to-shite-mo", rain, "としたら"),
            ("to-shite-mo", rain, "とすれば"),
            ("to-shite-mo", truth, "本当だとしたら"),
            ("to-shite-mo", quiet, "静かだとしたら"),
            ("to-shitara", live, "としても"),
            ("to-shitara", student, "学生だとしても"),
        ]);
        assert_incorrect_all_prefixes(&[
            ("to-shite-mo", truth, "本当としたら"),
            ("to-shite-mo", quiet, "静かとしたら"),
            ("to-shitara", live, "だとしても"),
        ]);
    }

    #[test]
    fn unit22_cross_slug_nishitewa_on_supposition_cards_incorrect() {
        let rain = card("to-shite-mo", "としても", "雨");
        let child = card("to-shite-mo", "子供だとしても", "やった");
        let live = card("to-shitara", "としたら", "住");
        let student = card("to-shitara", "学生だとしたら", "まだ");
        assert_incorrect_all_prefixes(&[
            ("to-shite-mo", rain, "にしては"),
            ("to-shite-mo", child, "子供にしては"),
            ("to-shitara", live, "にしては"),
            ("to-shitara", student, "学生にしては"),
            ("to-shitara", live, "として"),
        ]);
    }

    #[test]
    fn unit22_bare_and_emoji_grade_identically() {
        let probes: &[(&str, &crate::seed_data::SeedSentence, &str)] = &[
            (
                "to-shite-mo",
                card("to-shite-mo", "子供だとしても", "やった"),
                "子供としても",
            ),
            (
                "to-shite-mo",
                card("to-shite-mo", "本当だとしても", "話"),
                "本当としても",
            ),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "子供"),
                "にしても",
            ),
            (
                "ni-shite-wa",
                card("ni-shite-wa", "にしては", "子供"),
                "だにしては",
            ),
            (
                "to-shitara",
                card("to-shitara", "としたら", "宝"),
                "とすれば",
            ),
            ("to-shitara", card("to-shitara", "としたら", "宝"), "ら"),
        ];
        for &(slug, s, form) in probes {
            let bare = grade_on(slug, s, form);
            for prefix in ["🌸", "😀"] {
                assert_eq!(
                    grade_on(slug, s, &format!("{prefix}{form}")),
                    bare,
                    "{slug}: {prefix}{form}"
                );
            }
        }
    }

    #[test]
    fn unit22_unlisted_family_variant_is_synonym() {
        // When a card lists only としたら / とすれば, the same-host とすると is
        // AlmostRight[synonym] naming the card target.
        let targets = vec![n("としたら"), n("とすれば")];
        for prefix in PREFIXES {
            let input = n(&format!("{prefix}とすると"));
            let hit = try_unit22_near_miss(
                &input,
                &targets,
                "",
                "to-shitara",
                "、何を買いますか。",
                "もし宝くじが当たった",
                "としたら",
            );
            let Some((hint, cat)) = hit else {
                panic!("{prefix}とすると should be AlmostRight");
            };
            assert_eq!(cat, "synonym");
            assert!(hint.contains("としたら"), "{hint}");
            assert!(!is_unit22_structural_error(
                &input,
                &targets,
                "",
                "to-shitara",
                "、何を買いますか。",
                "もし宝くじが当たった",
                "としたら",
            ));
        }
    }

    #[test]
    fn unit22_part1_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let mut cards = Vec::new();
        for slug in UNIT22_PART1_SLUGS {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((*slug, s));
            }
        }
        let pairs = super::super::known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        // Unit 21 part 2 is [1190..1245]; Unit 22 part 1 is [1245..1275].
        for (wrong, correct) in &pairs[1245..1275] {
            let matching: Vec<_> = cards
                .iter()
                .filter(|(_, s)| {
                    n(s.answer) == *correct || s.alt_answers.iter().any(|a| n(a) == *correct)
                })
                .collect();
            assert!(
                !matching.is_empty(),
                "no Unit 22 part 1 seed card matches correct={correct:?} (wrong={wrong:?})"
            );
            for (slug, s) in matching {
                for prefix in PREFIXES {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_on(slug, s, &input),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct} on {}: {input} must grade Incorrect",
                        s.jp_before
                    );
                }
            }
        }
    }

    #[test]
    fn unit22_part2_known_incorrect_pairs_hard_fail_on_seed_cards() {
        let all_grammar = crate::seed_data_extra::all_seed_grammar();
        let mut cards = Vec::new();
        for slug in UNIT22_PART2_SLUGS {
            let g = all_grammar
                .iter()
                .find(|g| g.slug == *slug)
                .unwrap_or_else(|| panic!("missing seed grammar {slug}"));
            for s in crate::seed_data_extra::sentences_for_grammar(g) {
                cards.push((*slug, s));
            }
        }
        let pairs = super::super::known_incorrect_pairs();
        assert_eq!(pairs.len(), 1638);
        for (wrong, correct) in &pairs[1275..1295] {
            let matching: Vec<_> = cards
                .iter()
                .filter(|(_, s)| {
                    n(s.answer) == *correct || s.alt_answers.iter().any(|a| n(a) == *correct)
                })
                .collect();
            assert!(
                !matching.is_empty(),
                "no Unit 22 part 2 seed card matches correct={correct:?} (wrong={wrong:?})"
            );
            for (slug, s) in matching {
                for prefix in PREFIXES {
                    let input = format!("{prefix}{wrong}");
                    assert_eq!(
                        grade_on(slug, s, &input),
                        GradeOutcome::Incorrect,
                        "{slug}/{correct} on {}: {input} must grade Incorrect",
                        s.jp_before
                    );
                }
            }
        }
    }

    #[test]
    fn unit22_part2_formation_and_near_misses() {
        let student = card("kuse-ni", "のくせに", "学生");
        let know = card("kuse-ni", "くせに", "っている");
        let heta = card("kuse-ni", "なくせに", "下手");
        let small = card("nagara-mo", "ながらも", "さい");
        let child = card("nagara-mo", "ながらも", "供");
        let room = card("nagara-mo", "狭いながらも", "屋");
        let coffee = card("kawari-ni", "かわりに", "コーヒー");
        let meat_alt = card("kawari-ni", "代わりに", "える");

        assert_incorrect_all_prefixes(&[
            ("kuse-ni", student, "くせに"),
            ("kuse-ni", student, "なくせに"),
            ("kuse-ni", heta, "のくせに"),
            ("kuse-ni", heta, "くせに"),
            ("nagara-mo", small, "のながらも"),
            ("nagara-mo", small, "くながらも"),
            ("nagara-mo", child, "のながらも"),
            ("nagara-mo", room, "狭くながらも"),
            ("kawari-ni", coffee, "なかわりに"),
            ("kawari-ni", coffee, "のかわりに"),
        ]);

        assert_synonym_all_prefixes(&[
            ("kuse-ni", know, "のに"),
            ("nagara-mo", small, "のに"),
            ("nagara-mo", small, "ながら"),
            ("kawari-ni", meat_alt, "のに"),
        ]);

        // Full 知っていながらも blank: ている form + のに/くせに is grammatical AlmostRight.
        let knew = card("nagara-mo", "知っていながらも", "答");
        assert_synonym_all_prefixes(&[
            ("nagara-mo", knew, "知っているのに"),
            ("nagara-mo", knew, "知っているくせに"),
        ]);

        for prefix in PREFIXES {
            assert!(matches!(
                grade_on("kuse-ni", know, &format!("{prefix}くせに")),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_on("kawari-ni", coffee, &format!("{prefix}代わりに")),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_on("nagara-mo", small, &format!("{prefix}ながらも")),
                GradeOutcome::Correct { .. }
            ));
        }
    }

    #[test]
    fn unit22_part2_ungrammatical_near_miss_fills_stay_incorrect() {
        let student = card("kuse-ni", "のくせに", "学生");
        let heta = card("kuse-ni", "なくせに", "下手");
        let child = card("nagara-mo", "ながらも", "供");
        let town = card("nagara-mo", "ながらも", "便");
        let full = card("kuse-ni", "暇なくせに", "彼");
        let coffee = card("kawari-ni", "かわりに", "コーヒー");
        let know_placeholder = card("kuse-ni", "くせに", "っている");
        assert_incorrect_all_prefixes(&[
            ("kuse-ni", student, "のに"),
            ("kuse-ni", student, "ななのに"),
            ("kuse-ni", student, "暇なのに"),
            ("kuse-ni", heta, "のに"),
            ("kuse-ni", heta, "ても"),
            ("kuse-ni", know_placeholder, "ても"),
            ("nagara-mo", child, "なくせに"),
            ("nagara-mo", town, "のくせに"),
            ("kuse-ni", full, "なのに"),
            ("kuse-ni", full, "のに"),
            ("kuse-ni", full, "学生なのに"),
            ("kawari-ni", coffee, "そのかわりに"),
            ("kawari-ni", coffee, "のに"),
            ("kawari-ni", coffee, "学生なのに"),
        ]);
        assert_synonym_all_prefixes(&[
            ("kuse-ni", student, "なのに"),
            ("kuse-ni", student, "でも"),
            ("kuse-ni", heta, "なのに"),
            ("kuse-ni", heta, "ながらも"),
            ("kuse-ni", heta, "でも"),
            ("nagara-mo", child, "のくせに"),
            ("nagara-mo", town, "なくせに"),
        ]);
        let _ = know_placeholder;
    }

    #[test]
    fn unit22_contrast_concession_emoji_parity_and_noni_near_miss() {
        let student = card("contrast-concession", "のくせに", "学生");
        let know = card("contrast-concession", "くせに", "っている");
        let studied = card("contrast-concession", "のに", "勉強");
        for prefix in PREFIXES {
            assert!(matches!(
                grade_on("contrast-concession", studied, &format!("{prefix}のに")),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_on("contrast-concession", student, &format!("{prefix}のくせに")),
                GradeOutcome::Correct { .. }
            ));
        }
        assert_synonym_all_prefixes(&[
            ("contrast-concession", student, "なのに"),
            ("contrast-concession", know, "のに"),
        ]);
        assert_incorrect_all_prefixes(&[
            ("contrast-concession", student, "暇のくせに"),
            ("contrast-concession", student, "暇の癖に"),
            ("contrast-concession", know, "くくせに"),
            ("contrast-concession", know, "ても"),
        ]);
    }

    #[test]
    fn unit22_kuse_ni_accepts_kanji_癖に() {
        let student = card("kuse-ni", "のくせに", "学生");
        let know = card("kuse-ni", "くせに", "っている");
        let heta = card("kuse-ni", "なくせに", "下手");
        for prefix in PREFIXES {
            assert!(matches!(
                grade_on("kuse-ni", student, &format!("{prefix}の癖に")),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_on("kuse-ni", know, &format!("{prefix}癖に")),
                GradeOutcome::Correct { .. }
            ));
            assert!(matches!(
                grade_on("kuse-ni", heta, &format!("{prefix}な癖に")),
                GradeOutcome::Correct { .. }
            ));
            assert_eq!(
                grade_on("kuse-ni", student, &format!("{prefix}な癖に")),
                GradeOutcome::Incorrect
            );
        }
    }
}
