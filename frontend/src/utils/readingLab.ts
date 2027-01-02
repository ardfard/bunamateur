import type {
  AnalyzedToken,
  DetectedGrammar,
  ReadingPassage,
  ReadingPhrase,
} from '../types'

export const TAP_PARTICLES_STORAGE_KEY = 'bunamateur:reading-tap-particles'

export function readTapParticlesPref(): boolean {
  try {
    return localStorage?.getItem(TAP_PARTICLES_STORAGE_KEY) === 'true'
  } catch {
    return false
  }
}

export function writeTapParticlesPref(enabled: boolean): void {
  try {
    localStorage?.setItem(TAP_PARTICLES_STORAGE_KEY, String(enabled))
  } catch {
    // Ignore storage errors (private browsing, quota, missing storage).
  }
}

export type PassageSortMode = 'recommended' | 'level'

export interface PassageProgressSummary {
  learnedCount: number
  totalCount: number
  recentCount: number
  shortLabel: string
  sentenceLabel: string
}

const JLPT_RANK: Record<string, number> = {
  N5: 1,
  N4: 2,
  N3: 3,
  N2: 4,
  N1: 5,
}

const COPULA_SURFACES = new Set([
  'です',
  'だ',
  'でした',
  'だった',
  'である',
  'ではない',
  'じゃない',
  'ではありません',
  'じゃありません',
])

function getJlptRank(level: string): number {
  return JLPT_RANK[level.toUpperCase()] ?? 6
}

export function summarizePassageProgress(
  passage: Pick<ReadingPassage, 'detected_grammar'>,
): PassageProgressSummary {
  const grammar = passage.detected_grammar
  const totalCount = grammar.length
  let learnedCount = 0
  let recentCount = 0

  for (const dg of grammar) {
    if (dg.srs_stage > 0) learnedCount += 1
    if (Boolean(dg.studied_recently)) recentCount += 1
  }

  return {
    learnedCount,
    totalCount,
    recentCount,
    shortLabel:
      totalCount > 0 ? `${learnedCount} of ${totalCount} points learned` : 'No grammar tags',
    sentenceLabel:
      totalCount > 0
        ? `You know ${learnedCount} of ${totalCount} grammar points here.`
        : 'No tracked grammar points detected in this passage.',
  }
}

export function sortReadingPassages(
  passages: ReadingPassage[],
  mode: PassageSortMode,
  hasWaniKani: boolean,
): ReadingPassage[] {
  const copy = [...passages]

  if (mode === 'level') {
    return copy.sort((a, b) => {
      const rankDiff = getJlptRank(a.jlpt_level) - getJlptRank(b.jlpt_level)
      if (rankDiff !== 0) return rankDiff
      return a.id - b.id
    })
  }

  const summaries = new Map<number, PassageProgressSummary>()
  for (const p of copy) {
    summaries.set(p.id, summarizePassageProgress(p))
  }

  return copy.sort((a, b) => {
    const readDiff = Number(a.read_today) - Number(b.read_today)
    if (readDiff !== 0) return readDiff

    if (hasWaniKani) {
      const aTier = a.wk_readiness_pct >= 70 ? 0 : 1
      const bTier = b.wk_readiness_pct >= 70 ? 0 : 1
      if (aTier !== bTier) return aTier - bTier
    }

    const aSum = summaries.get(a.id)!
    const bSum = summaries.get(b.id)!

    const recentDiff = bSum.recentCount - aSum.recentCount
    if (recentDiff !== 0) return recentDiff

    const learnedDiff = bSum.learnedCount - aSum.learnedCount
    if (learnedDiff !== 0) return learnedDiff

    if (hasWaniKani) {
      const wkDiff = b.wk_readiness_pct - a.wk_readiness_pct
      if (wkDiff !== 0) return wkDiff
    }

    const rankDiff = getJlptRank(a.jlpt_level) - getJlptRank(b.jlpt_level)
    if (rankDiff !== 0) return rankDiff

    return a.id - b.id
  })
}

export function getGrammarChipState(
  dg: Pick<DetectedGrammar, 'srs_stage' | 'srs_label'>,
): { label: string; tone: 'matcha' | 'indigo' | 'muted' } {
  if (dg.srs_stage <= 0) {
    return { label: 'New', tone: 'muted' }
  }
  if (dg.srs_stage >= 5) {
    return { label: dg.srs_label || 'Guru I', tone: 'matcha' }
  }
  return { label: dg.srs_label || 'Learned', tone: 'indigo' }
}

export function normalizeDisplayPhrases(
  phrases: ReadingPhrase[] | undefined,
  fallbackTokens: AnalyzedToken[],
): ReadingPhrase[] {
  if (phrases && phrases.length > 0) {
    return phrases
  }

  return fallbackTokens.map((tok) => {
    if (tok.pos === 'punctuation') {
      return {
        ...tok,
        is_content_word: false,
        is_function_word: false,
      }
    }

    if (
      tok.pos === 'particle' ||
      tok.pos === 'auxiliary' ||
      COPULA_SURFACES.has(tok.surface)
    ) {
      return {
        ...tok,
        is_content_word: false,
        is_function_word: true,
      }
    }

    return {
      ...tok,
      is_function_word: false,
    }
  })
}

export function isPhraseInteractive(
  phrase: Pick<ReadingPhrase, 'is_content_word' | 'is_function_word'>,
  tapParticles: boolean,
): boolean {
  return phrase.is_content_word || (tapParticles && phrase.is_function_word)
}

export function buildVocabBookmarkPayload(token: ReadingPhrase, contextSentence: string) {
  return {
    surface: token.surface,
    lemma: token.lemma || token.surface,
    reading: token.lemma_reading ?? token.reading,
    pos: token.pos,
    glosses: token.glosses,
    jlpt: token.jlpt,
    wk_level: token.wk_level,
    context_sentence: contextSentence,
  }
}
