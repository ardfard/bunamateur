import { describe, expect, test } from 'bun:test'
import type { AnalyzedToken, DetectedGrammar, ReadingPassage, ReadingPhrase } from '../types'
import {
  TAP_PARTICLES_STORAGE_KEY,
  buildVocabBookmarkPayload,
  getGrammarChipState,
  isPhraseInteractive,
  normalizeDisplayPhrases,
  readTapParticlesPref,
  sortReadingPassages,
  summarizePassageProgress,
  writeTapParticlesPref,
} from './readingLab'

function makeGrammar(overrides: Partial<DetectedGrammar> = {}): DetectedGrammar {
  return {
    grammar_id: 1,
    title: '〜ている',
    meaning: 'be doing',
    jlpt_level: 'N5',
    srs_stage: 0,
    srs_label: 'New',
    matched_token: 'ている',
    ...overrides,
  }
}

function makePassage(overrides: Partial<ReadingPassage> = {}): ReadingPassage {
  return {
    id: 1,
    title: 'Test Passage',
    jlpt_level: 'N5',
    topic: 'Daily life',
    content_ruby: '',
    english: '',
    wk_readiness_pct: 50,
    detected_grammar: [],
    tokens: [],
    read_today: false,
    ...overrides,
  }
}

function makeToken(overrides: Partial<AnalyzedToken> = {}): AnalyzedToken {
  return {
    surface: '猫',
    lemma: '猫',
    reading: 'ねこ',
    pos: 'noun',
    glosses: ['cat'],
    jlpt: 'N5',
    ruby: '<ruby>猫<rt>ねこ</rt></ruby>',
    wk_level: 15,
    wk_known: true,
    is_content_word: true,
    ...overrides,
  }
}

describe('tap particles preference', () => {
  test('reads and writes preference safely when localStorage is available', () => {
    const store = new Map<string, string>()
    const original = globalThis.localStorage
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v)
        },
      },
    })
    try {
      expect(readTapParticlesPref()).toBe(false)
      writeTapParticlesPref(true)
      expect(store.get(TAP_PARTICLES_STORAGE_KEY)).toBe('true')
      expect(readTapParticlesPref()).toBe(true)
      writeTapParticlesPref(false)
      expect(store.get(TAP_PARTICLES_STORAGE_KEY)).toBe('false')
      expect(readTapParticlesPref()).toBe(false)
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        configurable: true,
        value: original,
      })
    }
  })

  test('fails safely when localStorage throws', () => {
    const original = globalThis.localStorage
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: () => {
          throw new Error('blocked')
        },
        setItem: () => {
          throw new Error('blocked')
        },
      },
    })
    try {
      expect(readTapParticlesPref()).toBe(false)
      expect(() => writeTapParticlesPref(true)).not.toThrow()
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        configurable: true,
        value: original,
      })
    }
  })
})

describe('summarizePassageProgress', () => {
  test('summarizes learned, total, and recent counts with human labels', () => {
    const summary = summarizePassageProgress({
      detected_grammar: [
        makeGrammar({ grammar_id: 1, srs_stage: 5, studied_recently: true }),
        makeGrammar({ grammar_id: 2, srs_stage: 2, studied_recently: true }),
        makeGrammar({ grammar_id: 3, srs_stage: 1, studied_recently: false }),
        makeGrammar({ grammar_id: 4, srs_stage: 4 }),
        makeGrammar({ grammar_id: 5, srs_stage: 0, studied_recently: false }),
      ],
    })

    expect(summary).toEqual({
      learnedCount: 4,
      totalCount: 5,
      recentCount: 2,
      shortLabel: '4 of 5 points learned',
      sentenceLabel: 'You know 4 of 5 grammar points here.',
    })
  })

  test('handles passages with zero detected grammar points', () => {
    const summary = summarizePassageProgress({ detected_grammar: [] })
    expect(summary).toEqual({
      learnedCount: 0,
      totalCount: 0,
      recentCount: 0,
      shortLabel: 'No grammar tags',
      sentenceLabel: 'No tracked grammar points detected in this passage.',
    })
  })
})

describe('sortReadingPassages', () => {
  test('recommended mode prioritizes unread, WK >= 70 tier, recentCount, learnedCount, WK pct, JLPT, and id without mutating input', () => {
    const readHigh = makePassage({
      id: 1,
      jlpt_level: 'N5',
      wk_readiness_pct: 100,
      read_today: true,
      detected_grammar: [makeGrammar({ srs_stage: 5, studied_recently: true })],
    })
    const lowWkManyRecent = makePassage({
      id: 2,
      jlpt_level: 'N5',
      wk_readiness_pct: 69,
      read_today: false,
      detected_grammar: [
        makeGrammar({ srs_stage: 5, studied_recently: true }),
        makeGrammar({ srs_stage: 5, studied_recently: true }),
      ],
    })
    const readyNoRecent = makePassage({
      id: 3,
      jlpt_level: 'N5',
      wk_readiness_pct: 90,
      read_today: false,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })
    const readyOneRecentMoreLearned = makePassage({
      id: 4,
      jlpt_level: 'N4',
      wk_readiness_pct: 70,
      read_today: false,
      detected_grammar: [
        makeGrammar({ srs_stage: 3, studied_recently: true }),
        makeGrammar({ srs_stage: 1 }),
      ],
    })
    const readyOneRecentLessLearned = makePassage({
      id: 5,
      jlpt_level: 'N5',
      wk_readiness_pct: 99,
      read_today: false,
      detected_grammar: [makeGrammar({ srs_stage: 3, studied_recently: true })],
    })
    const readyNoRecentLowerWk = makePassage({
      id: 6,
      jlpt_level: 'N5',
      wk_readiness_pct: 80,
      read_today: false,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })
    const tieB = makePassage({
      id: 20,
      jlpt_level: 'N4',
      wk_readiness_pct: 80,
      read_today: false,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })
    const tieA = makePassage({
      id: 10,
      jlpt_level: 'N4',
      wk_readiness_pct: 80,
      read_today: false,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })

    const input = [
      readHigh,
      lowWkManyRecent,
      tieB,
      readyNoRecentLowerWk,
      readyOneRecentLessLearned,
      readyNoRecent,
      tieA,
      readyOneRecentMoreLearned,
    ]
    const originalIds = input.map((p) => p.id)

    const sorted = sortReadingPassages(input, 'recommended', true)

    expect(sorted.map((p) => p.id)).toEqual([4, 5, 3, 6, 10, 20, 2, 1])
    expect(input.map((p) => p.id)).toEqual(originalIds)
  })

  test('recommended mode ignores WK readiness when hasWaniKani is false', () => {
    const lowWkMoreRecent = makePassage({
      id: 1,
      jlpt_level: 'N4',
      wk_readiness_pct: 10,
      detected_grammar: [
        makeGrammar({ srs_stage: 2, studied_recently: true }),
        makeGrammar({ srs_stage: 2, studied_recently: true }),
      ],
    })
    const highWkMoreLearned = makePassage({
      id: 2,
      jlpt_level: 'N5',
      wk_readiness_pct: 100,
      detected_grammar: [
        makeGrammar({ srs_stage: 2 }),
        makeGrammar({ srs_stage: 2 }),
      ],
    })
    const n4SameLearned = makePassage({
      id: 3,
      jlpt_level: 'N4',
      wk_readiness_pct: 100,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })
    const n5SameLearned = makePassage({
      id: 4,
      jlpt_level: 'N5',
      wk_readiness_pct: 0,
      detected_grammar: [makeGrammar({ srs_stage: 2 })],
    })

    const sorted = sortReadingPassages(
      [n4SameLearned, highWkMoreLearned, n5SameLearned, lowWkMoreRecent],
      'recommended',
      false,
    )

    expect(sorted.map((p) => p.id)).toEqual([1, 2, 4, 3])
  })

  test('level mode sorts N5 -> N4 -> N3 -> N2 -> N1 -> other, breaking ties by id', () => {
    const input = [
      makePassage({ id: 9, jlpt_level: 'N2' }),
      makePassage({ id: 5, jlpt_level: 'N4' }),
      makePassage({ id: 3, jlpt_level: 'N5' }),
      makePassage({ id: 1, jlpt_level: 'N5' }),
      makePassage({ id: 7, jlpt_level: 'N3' }),
      makePassage({ id: 12, jlpt_level: 'Custom' }),
      makePassage({ id: 11, jlpt_level: 'N1' }),
    ]

    const sorted = sortReadingPassages(input, 'level', true)
    expect(sorted.map((p) => p.id)).toEqual([1, 3, 5, 7, 9, 11, 12])
  })
})

describe('getGrammarChipState', () => {
  test('maps srs_stage to expected label and tone', () => {
    expect(getGrammarChipState({ srs_stage: 0, srs_label: '' })).toEqual({
      label: 'New',
      tone: 'muted',
    })
    expect(getGrammarChipState({ srs_stage: 2, srs_label: 'Apprentice II' })).toEqual({
      label: 'Apprentice II',
      tone: 'indigo',
    })
    expect(getGrammarChipState({ srs_stage: 5, srs_label: 'Guru I' })).toEqual({
      label: 'Guru I',
      tone: 'matcha',
    })
  })

  test('uses fallback labels when srs_label is empty', () => {
    expect(getGrammarChipState({ srs_stage: 2, srs_label: '' })).toEqual({
      label: 'Learned',
      tone: 'indigo',
    })
    expect(getGrammarChipState({ srs_stage: 5, srs_label: '' })).toEqual({
      label: 'Guru I',
      tone: 'matcha',
    })
  })
})

describe('normalizeDisplayPhrases', () => {
  test('returns backend phrases when present and non-empty', () => {
    const phrases: ReadingPhrase[] = [
      {
        ...makeToken({ surface: '食べている', lemma: '食べる', is_content_word: true }),
        is_function_word: false,
        grammar_notes: ['〜ている'],
      },
    ]
    const fallback = [makeToken({ surface: '猫' })]
    expect(normalizeDisplayPhrases(phrases, fallback)).toBe(phrases)
  })

  test('falls back to tokens classifying content, function words, copulas, and punctuation', () => {
    const tokens: AnalyzedToken[] = [
      makeToken({ surface: '猫', pos: 'noun', is_content_word: true }),
      makeToken({ surface: 'は', pos: 'particle', is_content_word: true }),
      makeToken({ surface: 'かわいい', pos: 'i-adj', is_content_word: true }),
      makeToken({ surface: 'です', pos: 'expression', is_content_word: true }),
      makeToken({ surface: 'た', pos: 'auxiliary', is_content_word: true }),
      makeToken({ surface: 'じゃありません', pos: 'other', is_content_word: true }),
      makeToken({ surface: '。', pos: 'punctuation', is_content_word: true }),
      makeToken({ surface: 'など', pos: 'other', is_content_word: false }),
    ]

    const result = normalizeDisplayPhrases(undefined, tokens)

    expect(result.map((p) => [p.surface, p.is_content_word, p.is_function_word])).toEqual([
      ['猫', true, false],
      ['は', false, true],
      ['かわいい', true, false],
      ['です', false, true],
      ['た', false, true],
      ['じゃありません', false, true],
      ['。', false, false],
      ['など', false, false],
    ])
  })
})

describe('isPhraseInteractive', () => {
  test('respects content word, function word, punctuation, and tapParticles flag', () => {
    const content = { is_content_word: true, is_function_word: false }
    const fnWord = { is_content_word: false, is_function_word: true }
    const punct = { is_content_word: false, is_function_word: false }

    expect(isPhraseInteractive(content, false)).toBe(true)
    expect(isPhraseInteractive(content, true)).toBe(true)

    expect(isPhraseInteractive(fnWord, false)).toBe(false)
    expect(isPhraseInteractive(fnWord, true)).toBe(true)

    expect(isPhraseInteractive(punct, false)).toBe(false)
    expect(isPhraseInteractive(punct, true)).toBe(false)
  })
})

describe('buildVocabBookmarkPayload', () => {
  test('uses lemma_reading and preserves bookmark metadata for inflected verbs', () => {
    const token: ReadingPhrase = {
      ...makeToken({
        surface: '勉強している',
        lemma: '勉強する',
        reading: 'べんきょうしている',
        pos: 'verb',
        glosses: ['to study'],
        jlpt: 'N5',
        wk_level: 12,
      }),
      is_function_word: false,
      lemma_reading: 'べんきょうする',
    }

    expect(buildVocabBookmarkPayload(token, '毎日勉強している。')).toEqual({
      surface: '勉強している',
      lemma: '勉強する',
      reading: 'べんきょうする',
      pos: 'verb',
      glosses: ['to study'],
      jlpt: 'N5',
      wk_level: 12,
      context_sentence: '毎日勉強している。',
    })
  })

  test('preserves explicit empty lemma_reading instead of falling back to partial reading', () => {
    const token: ReadingPhrase = {
      ...makeToken({
        surface: '同居している',
        lemma: '同居する',
        reading: 'している',
        pos: 'verb',
        glosses: ['to live together'],
        jlpt: 'N2',
        wk_level: null,
      }),
      is_function_word: false,
      lemma_reading: '',
    }

    expect(buildVocabBookmarkPayload(token, '友だちと同居している。')).toEqual({
      surface: '同居している',
      lemma: '同居する',
      reading: '',
      pos: 'verb',
      glosses: ['to live together'],
      jlpt: 'N2',
      wk_level: null,
      context_sentence: '友だちと同居している。',
    })
  })

  test('falls back to token reading when lemma_reading is undefined', () => {
    const token: ReadingPhrase = {
      ...makeToken({
        surface: '猫',
        lemma: '猫',
        reading: 'ねこ',
      }),
      is_function_word: false,
    }

    expect(buildVocabBookmarkPayload(token, '猫がいる。')).toEqual({
      surface: '猫',
      lemma: '猫',
      reading: 'ねこ',
      pos: 'noun',
      glosses: ['cat'],
      jlpt: 'N5',
      wk_level: 15,
      context_sentence: '猫がいる。',
    })
  })

  test('falls back to surface when lemma is empty', () => {
    const token: ReadingPhrase = {
      ...makeToken({
        surface: 'ピカピカ',
        lemma: '',
        reading: 'ぴかぴか',
        pos: 'adverb',
        glosses: ['sparkling'],
        jlpt: null,
        wk_level: null,
      }),
      is_function_word: false,
      lemma_reading: 'ぴかぴか',
    }

    expect(buildVocabBookmarkPayload(token, '床がピカピカだ。')).toEqual({
      surface: 'ピカピカ',
      lemma: 'ピカピカ',
      reading: 'ぴかぴか',
      pos: 'adverb',
      glosses: ['sparkling'],
      jlpt: null,
      wk_level: null,
      context_sentence: '床がピカピカだ。',
    })
  })
})
