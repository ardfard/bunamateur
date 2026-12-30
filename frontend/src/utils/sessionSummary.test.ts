import { describe, expect, test } from 'bun:test'
import type { ReviewQueueItem, SubmitAnswerResponse } from '../types'
import {
  formatTimeSpent,
  formatTimeUntil,
  missReason,
  nextStep,
  retryQueue,
  summarizeSession,
  type SessionAnswer,
} from './sessionSummary'

function answer(id: number, correct: boolean, from: number, to: number): SessionAnswer {
  return {
    item: { grammar_id: id, sentence_id: id * 10, title: `P${id}`, mode: 'review' } as ReviewQueueItem,
    input: 'x',
    result: {
      correct,
      previous_srs_stage: from,
      new_srs_stage: to,
      new_srs_label: `Stage ${to}`,
    } as SubmitAnswerResponse,
    timeMs: 5_000,
  }
}

describe('summarizeSession', () => {
  test('separates new points, promotions and misses', () => {
    const s = summarizeSession([
      answer(1, true, 0, 1),
      answer(2, true, 4, 5),
      answer(3, false, 5, 3),
      answer(4, true, 2, 2),
    ])
    expect(s).toMatchObject({ total: 4, correct: 3, accuracy: 75, timeMs: 20_000 })
    expect(s.started.map((c) => c.title)).toEqual(['P1'])
    expect(s.movedUp).toEqual([{ grammarId: 2, title: 'P2', label: 'Stage 5' }])
    expect(s.misses.map((m) => m.item.title)).toEqual(['P3'])
  })

  test('judges a point asked twice by its overall change', () => {
    const s = summarizeSession([answer(1, true, 4, 5), answer(1, false, 5, 3)])
    expect(s.movedUp).toEqual([])
    expect(s.misses).toHaveLength(1)
  })
})

test('retries are asked in cram mode, leaving the original cards alone', () => {
  const missed = answer(1, false, 5, 3)
  expect(retryQueue([missed])[0]).toMatchObject({ sentence_id: 10, mode: 'cram' })
  expect(missed.item.mode).toBe('review')
})

test('the reason prefers the sentence note, then the caution, then a common mistake', () => {
  const item = answer(1, false, 1, 1).item
  const mistakes = [{ why: 'mistake' }] as ReviewQueueItem['mistakes']
  expect(missReason({ ...item, nuance_note: 'note', caution: 'caution', mistakes })).toBe('note')
  expect(missReason({ ...item, nuance_note: '', caution: 'caution', mistakes })).toBe('caution')
  expect(missReason({ ...item, nuance_note: '', caution: '', mistakes })).toBe('mistake')
  expect(missReason({ ...item, nuance_note: '', caution: '' })).toBe('')
})

describe('nextStep', () => {
  const base = { mode: 'review' as const, reviewsDue: 0, lessonsAvailable: 8, todayReviews: 0, dailyGoal: 10 }

  test('due reviews come first in every mode', () => {
    for (const mode of ['review', 'ghost', 'lesson', 'cram'] as const) {
      expect(nextStep({ ...base, mode, reviewsDue: 5 })).toEqual({ kind: 'reviews', count: 5 })
    }
  })

  test('then new grammar, until a lesson session with the daily goal met', () => {
    expect(nextStep({ ...base, todayReviews: 30 })).toEqual({ kind: 'lessons', count: 8 })
    expect(nextStep({ ...base, mode: 'lesson', todayReviews: 4 })).toEqual({ kind: 'lessons', count: 8 })
    expect(nextStep({ ...base, mode: 'lesson', todayReviews: 10 })).toEqual({ kind: 'done' })
  })

  test('done when nothing is due or left to learn', () => {
    expect(nextStep({ ...base, lessonsAvailable: 0 })).toEqual({ kind: 'done' })
  })
})

test('formats time spent and time until the next review', () => {
  expect(formatTimeSpent(200)).toBe('1 s')
  expect(formatTimeSpent(45_000)).toBe('45 s')
  expect(formatTimeSpent(200_000)).toBe('3 min')
  const now = Date.parse('2026-01-01T00:00:00Z')
  expect(formatTimeUntil('2026-01-01T03:20:00Z', now)).toBe('3 h 20 m')
  expect(formatTimeUntil('2026-01-01T00:00:30Z', now)).toBe('1 m')
  expect(formatTimeUntil('2026-01-01T02:00:00Z', now)).toBe('2 h')
  expect(formatTimeUntil('2026-01-03T05:00:00Z', now)).toBe('2 d 5 h')
  expect(formatTimeUntil('2025-12-31T23:00:00Z', now)).toBeNull()
})
