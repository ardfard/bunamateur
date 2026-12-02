import { describe, expect, test } from 'bun:test'
import { ApiError } from '../api'
import { extractMissingPrereqs, lockedMessage } from './gating'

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
