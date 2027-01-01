import { describe, expect, test } from 'bun:test'
import type { GrammarLesson, GrammarSentence, ReviewQueueItem } from '../types'
import {
  RETRY_CARD_GAP,
  buildRetryQueueItem,
  insertRetryCard,
  removeRetryCardForLog,
  shouldEnqueueInSessionRetry,
} from './reviewQueue'

const sampleLesson: GrammarLesson = {
  meaning: 'because',
  gist: 'Gives a reason.',
  formation: { columns: ['Form', 'Pattern'], rows: [['Clause', '+ から']] },
  explanation: 'Marks a subjective reason.',
  senses: [],
  register_context: 'Neutral',
  mistakes: [],
  contrasts: [],
  examples: [],
  dialogue: [],
  checks: [],
  related: {},
}

function makeSentence(overrides: Partial<GrammarSentence> = {}): GrammarSentence {
  return {
    id: 200,
    grammar_id: 1,
    jp_before: '雨が降っている',
    jp_after: '、家にいます。',
    answer: 'から',
    alt_answers: ['ので'],
    hint: 'because',
    english: 'Because it is raining, I am staying home.',
    nuance_note: 'Retry sentence nuance',
    ...overrides,
  }
}

function makeCard(overrides: Partial<ReviewQueueItem> = {}): ReviewQueueItem {
  return {
    grammar_id: 1,
    sentence_id: 100,
    title: '〜から',
    reading: 'から',
    meaning: 'because',
    jlpt_level: 'N5',
    structure: 'Clause + から',
    nuance: 'Base nuance',
    caution: 'Base caution',
    confusable_with: '〜ので',
    jp_before: '暑い',
    jp_after: '、窓を開けます。',
    answer: 'から',
    alt_answers: ['ので'],
    hint: 'reason',
    english: 'Because it is hot, I will open the window.',
    nuance_note: 'Original sentence nuance',
    srs_stage: 2,
    srs_label: 'Apprentice 2',
    is_ghost: false,
    ghost_level: 0,
    mode: 'review',
    lesson: null,
    mistakes: [],
    retry_sentence: null,
    retry_for_log_id: null,
    ...overrides,
  }
}

describe('shouldEnqueueInSessionRetry', () => {
  test('returns true for misses in review and lesson modes', () => {
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'review' }), false)).toBe(true)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'lesson' }), false)).toBe(true)
  })

  test('returns false for correct answers in any mode', () => {
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'review' }), true)).toBe(false)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'lesson' }), true)).toBe(false)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'retry' }), true)).toBe(false)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'cram' }), true)).toBe(false)
  })

  test('returns false for misses in retry and cram modes', () => {
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'retry' }), false)).toBe(false)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'cram' }), false)).toBe(false)
  })

  test('returns false for misses in review and lesson modes when wrappingUp is true', () => {
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'review' }), false, true)).toBe(false)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'lesson' }), false, true)).toBe(false)
  })

  test('returns true for misses in review and lesson modes when wrappingUp is false or omitted', () => {
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'review' }), false, false)).toBe(true)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'lesson' }), false, false)).toBe(true)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'review' }), false)).toBe(true)
    expect(shouldEnqueueInSessionRetry(makeCard({ mode: 'lesson' }), false)).toBe(true)
  })
})

describe('buildRetryQueueItem', () => {
  test('switches to retry_sentence when present with a different id and clears transient fields', () => {
    const retrySentence = makeSentence({ id: 205, grammar_id: 1, alt_answers: ['ため'] })
    const missed = makeCard({
      grammar_id: 1,
      sentence_id: 100,
      is_ghost: true,
      mode: 'lesson',
      lesson: sampleLesson,
      mistakes: [{ wrong_ruby: 'x', right_ruby: 'y', why: 'reason' }],
      retry_sentence: retrySentence,
    })

    const retry = buildRetryQueueItem(missed, 42)

    expect(retry.mode).toBe('retry')
    expect(retry.is_ghost).toBe(false)
    expect(retry.lesson).toBeNull()
    expect(retry.retry_sentence).toBeNull()
    expect(retry.retry_for_log_id).toBe(42)
    expect(retry.grammar_id).toBe(1)
    expect(retry.mistakes).toEqual(missed.mistakes)

    expect(retry.sentence_id).toBe(205)
    expect(retry.jp_before).toBe(retrySentence.jp_before)
    expect(retry.jp_after).toBe(retrySentence.jp_after)
    expect(retry.answer).toBe(retrySentence.answer)
    expect(retry.alt_answers).toEqual(['ため'])
    expect(retry.alt_answers).not.toBe(retrySentence.alt_answers)
    expect(retry.hint).toBe(retrySentence.hint)
    expect(retry.english).toBe(retrySentence.english)
    expect(retry.nuance_note).toBe(retrySentence.nuance_note)

    // Original item is untouched
    expect(missed.mode).toBe('lesson')
    expect(missed.is_ghost).toBe(true)
    expect(missed.lesson).toBe(sampleLesson)
    expect(missed.retry_sentence).toBe(retrySentence)
    expect(missed.sentence_id).toBe(100)
  })

  test('falls back to original sentence when retry_sentence is missing', () => {
    const missedWithoutRetry = makeCard({ retry_sentence: null, is_ghost: true, lesson: sampleLesson })
    const retry = buildRetryQueueItem(missedWithoutRetry, 7)

    expect(retry.mode).toBe('retry')
    expect(retry.is_ghost).toBe(false)
    expect(retry.lesson).toBeNull()
    expect(retry.retry_sentence).toBeNull()
    expect(retry.retry_for_log_id).toBe(7)
    expect(retry.sentence_id).toBe(missedWithoutRetry.sentence_id)
    expect(retry.jp_before).toBe(missedWithoutRetry.jp_before)
    expect(retry.jp_after).toBe(missedWithoutRetry.jp_after)
    expect(retry.answer).toBe(missedWithoutRetry.answer)
    expect(retry.alt_answers).toEqual(missedWithoutRetry.alt_answers)
    expect(retry.hint).toBe(missedWithoutRetry.hint)
    expect(retry.english).toBe(missedWithoutRetry.english)
    expect(retry.nuance_note).toBe(missedWithoutRetry.nuance_note)
  })

  test('falls back to original sentence when retry_sentence has the same id', () => {
    const sameIdRetry = makeSentence({
      id: 100,
      jp_before: 'SHOULD_NOT_USE',
      answer: 'WRONG',
    })
    const missed = makeCard({ sentence_id: 100, retry_sentence: sameIdRetry })

    const retry = buildRetryQueueItem(missed, null)

    expect(retry.mode).toBe('retry')
    expect(retry.retry_for_log_id).toBeNull()
    expect(retry.sentence_id).toBe(100)
    expect(retry.jp_before).toBe(missed.jp_before)
    expect(retry.answer).toBe(missed.answer)
  })
})

describe('insertRetryCard', () => {
  test('inserts RETRY_CARD_GAP cards later when enough cards remain without mutating original queue', () => {
    const queue = [
      makeCard({ grammar_id: 1, sentence_id: 101 }),
      makeCard({ grammar_id: 2, sentence_id: 102 }),
      makeCard({ grammar_id: 3, sentence_id: 103 }),
      makeCard({ grammar_id: 4, sentence_id: 104 }),
      makeCard({ grammar_id: 5, sentence_id: 105 }),
      makeCard({ grammar_id: 6, sentence_id: 106 }),
      makeCard({ grammar_id: 7, sentence_id: 107 }),
    ]
    const snapshot = [...queue]

    expect(RETRY_CARD_GAP).toBe(4)
    const result = insertRetryCard(queue, 0, queue[0], 99)

    expect(result.inserted).toBe(true)
    expect(result.queue).not.toBe(queue)
    expect(queue).toEqual(snapshot)
    expect(result.queue).toHaveLength(8)
    expect(result.queue.map((item) => item.grammar_id)).toEqual([1, 2, 3, 4, 5, 1, 6, 7])
    expect(result.queue[5].mode).toBe('retry')
    expect(result.queue[5].retry_for_log_id).toBe(99)
  })

  test('clamps to end of queue when fewer than gap cards remain', () => {
    const queue = [
      makeCard({ grammar_id: 1, sentence_id: 101 }),
      makeCard({ grammar_id: 2, sentence_id: 102 }),
      makeCard({ grammar_id: 3, sentence_id: 103 }),
    ]

    const result = insertRetryCard(queue, 0, queue[0], 11)

    expect(result.inserted).toBe(true)
    expect(result.queue.map((item) => item.grammar_id)).toEqual([1, 2, 3, 1])
    expect(result.queue[3].mode).toBe('retry')
  })

  test('clamps to end of queue when missing the last card', () => {
    const queue = [
      makeCard({ grammar_id: 1, sentence_id: 101 }),
      makeCard({ grammar_id: 2, sentence_id: 102 }),
    ]

    const result = insertRetryCard(queue, 1, queue[1], 12)

    expect(result.inserted).toBe(true)
    expect(result.queue.map((item) => item.grammar_id)).toEqual([1, 2, 2])
    expect(result.queue[2].mode).toBe('retry')
  })

  test('never inserts a duplicate pending retry for the same grammar_id', () => {
    const queue = [
      makeCard({ grammar_id: 1, sentence_id: 101 }),
      makeCard({ grammar_id: 2, sentence_id: 102 }),
      makeCard({ grammar_id: 1, sentence_id: 201, mode: 'retry', retry_for_log_id: 50 }),
    ]

    const result = insertRetryCard(queue, 0, queue[0], 51)

    expect(result.inserted).toBe(false)
    expect(result.queue).toBe(queue)
  })

  test('allows inserting when an existing retry for the same grammar_id is at or before currentIndex', () => {
    const queue = [
      makeCard({ grammar_id: 1, sentence_id: 201, mode: 'retry', retry_for_log_id: 50 }),
      makeCard({ grammar_id: 1, sentence_id: 101, mode: 'lesson' }),
      makeCard({ grammar_id: 2, sentence_id: 102 }),
    ]

    const result = insertRetryCard(queue, 1, queue[1], 52)

    expect(result.inserted).toBe(true)
    expect(result.queue).toHaveLength(4)
    expect(result.queue[3].mode).toBe('retry')
    expect(result.queue[3].retry_for_log_id).toBe(52)
  })

  test('ignores cram and retry modes', () => {
    const cramCard = makeCard({ grammar_id: 1, mode: 'cram' })
    const retryCard = makeCard({ grammar_id: 2, mode: 'retry' })
    const queue = [cramCard, retryCard]

    const cramResult = insertRetryCard(queue, 0, cramCard, 21)
    expect(cramResult.inserted).toBe(false)
    expect(cramResult.queue).toBe(queue)

    const retryResult = insertRetryCard(queue, 1, retryCard, 22)
    expect(retryResult.inserted).toBe(false)
    expect(retryResult.queue).toBe(queue)
  })
})

describe('removeRetryCardForLog', () => {
  test('removes only the matching pending retry card for reviewLogId', () => {
    const earlierRetry = makeCard({
      grammar_id: 1,
      mode: 'retry',
      retry_for_log_id: 10,
    })
    const currentCard = makeCard({ grammar_id: 2, mode: 'review' })
    const targetRetry = makeCard({
      grammar_id: 1,
      mode: 'retry',
      retry_for_log_id: 10,
    })
    const otherRetry = makeCard({
      grammar_id: 3,
      mode: 'retry',
      retry_for_log_id: 20,
    })
    const sameGrammarDifferentLog = makeCard({
      grammar_id: 1,
      mode: 'retry',
      retry_for_log_id: 30,
    })
    const queue = [earlierRetry, currentCard, targetRetry, otherRetry, sameGrammarDifferentLog]

    const nextQueue = removeRetryCardForLog(queue, 1, 10, 1)

    expect(nextQueue).not.toBe(queue)
    expect(queue).toHaveLength(5)
    expect(nextQueue).toEqual([earlierRetry, currentCard, otherRetry, sameGrammarDifferentLog])
  })

  test('falls back to grammarId when reviewLogId is null', () => {
    const earlierMatching = makeCard({ grammar_id: 5, mode: 'retry', retry_for_log_id: null })
    const currentCard = makeCard({ grammar_id: 2, mode: 'review' })
    const pendingTarget = makeCard({ grammar_id: 5, mode: 'retry', retry_for_log_id: 77 })
    const pendingReviewSameGrammar = makeCard({ grammar_id: 5, mode: 'review' })
    const otherRetry = makeCard({ grammar_id: 6, mode: 'retry', retry_for_log_id: null })
    const queue = [
      earlierMatching,
      currentCard,
      pendingTarget,
      pendingReviewSameGrammar,
      otherRetry,
    ]

    const nextQueue = removeRetryCardForLog(queue, 1, null, 5)

    expect(nextQueue).not.toBe(queue)
    expect(nextQueue).toEqual([earlierMatching, currentCard, pendingReviewSameGrammar, otherRetry])
  })

  test('returns original queue unchanged when nothing matches', () => {
    const queue = [
      makeCard({ grammar_id: 1, mode: 'retry', retry_for_log_id: 10 }),
      makeCard({ grammar_id: 2, mode: 'review' }),
      makeCard({ grammar_id: 3, mode: 'retry', retry_for_log_id: 20 }),
    ]

    const nextQueue = removeRetryCardForLog(queue, 1, 999, 1)
    expect(nextQueue).toBe(queue)
  })
})
