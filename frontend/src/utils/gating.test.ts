import { describe, expect, test } from 'bun:test'
import { lockedMessage } from './gating'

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
