import { describe, expect, test } from 'bun:test'
import { ApiError } from '../api'
import { dropRemainingForGrammar, extractMissingPrereqs, lockedMessage } from './gating'

describe('lockedMessage', () => {
  test('lists missing prerequisite titles', () => {
    expect(lockedMessage([{ slug: 'a', title: 'Te-form' }, { slug: 'b', title: 'Masu-form' }])).toBe(
      'Unlocks when you reach Guru on: Te-form, Masu-form'
    )
  })
  test('generic message when list empty', () => {
    expect(lockedMessage([])).toBe('Unlocks when its prerequisites reach Guru')
  })
})

describe('extractMissingPrereqs', () => {
  test('returns missing prereqs from a 409 ApiError', () => {
    const missing = [{ slug: 'a', title: 'Te-form' }]
    const err = new ApiError('locked', 409, { error: 'locked', missing_prereqs: missing })
    expect(extractMissingPrereqs(err)).toEqual(missing)
  })
  test('returns empty list for a 409 without payload', () => {
    expect(extractMissingPrereqs(new ApiError('locked', 409))).toEqual([])
  })
  test('returns null for non-409 ApiError', () => {
    expect(extractMissingPrereqs(new ApiError('boom', 500, { missing_prereqs: [] }))).toBeNull()
  })
  test('returns null for non-ApiError values', () => {
    expect(extractMissingPrereqs(new Error('x'))).toBeNull()
    expect(extractMissingPrereqs(undefined)).toBeNull()
  })
})

describe('dropRemainingForGrammar', () => {
  const q = (ids: number[]) => ids.map((grammar_id, i) => ({ grammar_id, sentence_id: i }))

  test('removes later cards with the same grammar_id, keeping current and earlier ones', () => {
    const queue = q([7, 1, 7, 2, 7, 3])
    expect(dropRemainingForGrammar(queue, 2, 7).map((c) => c.grammar_id)).toEqual([7, 1, 7, 2, 3])
  })
  test('returns the same array when nothing later matches', () => {
    const queue = q([1, 7, 2])
    expect(dropRemainingForGrammar(queue, 1, 7)).toBe(queue)
  })
  test('handles index at the end of the queue', () => {
    const queue = q([7, 7])
    expect(dropRemainingForGrammar(queue, 1, 7)).toBe(queue)
  })
})
