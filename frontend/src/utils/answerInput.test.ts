import { describe, expect, test } from 'bun:test'
import { DOJO_PLACEHOLDER, REVIEW_PLACEHOLDER, getImeHelp } from './answerInput'
import { toKanaLive } from './romaji'

describe('answer input copy', () => {
  test('placeholders stay within 28 characters', () => {
    for (const text of [REVIEW_PLACEHOLDER, DOJO_PLACEHOLDER]) {
      expect(text.length).toBeLessThanOrEqual(28)
    }
  })

  test('caption examples match what the input really produces', () => {
    for (const mode of ['hiragana', 'katakana'] as const) {
      expect(getImeHelp(mode)).toContain(`neko → ${toKanaLive('neko', mode, true)}`)
    }
    expect(getImeHelp('off')).toContain('Japanese keyboard')
  })
})
