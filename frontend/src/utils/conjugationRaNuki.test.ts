import { describe, expect, test } from 'bun:test'
import {
  isRaNukiOfPotentialAnswer,
  raNukiForm,
  raNukiNote,
} from './conjugationRaNuki'

describe('conjugationRaNuki', () => {
  test('raNukiForm drops ら from …られる', () => {
    expect(raNukiForm('みられる')).toBe('みれる')
    expect(raNukiForm('見られる')).toBe('見れる')
    expect(raNukiForm('おきられる')).toBe('おきれる')
    expect(raNukiForm('こられる')).toBe('これる')
    expect(raNukiForm('よめる')).toBeNull()
    expect(raNukiForm('帰れる')).toBeNull()
  })

  test('見れる on 見られる shows the ら-dropped note and is not correct', () => {
    expect(isRaNukiOfPotentialAnswer('見れる', 'みられる', '見られる')).toBe(true)
    expect(isRaNukiOfPotentialAnswer('みれる', 'みられる', '見られる')).toBe(true)
    expect(raNukiNote('みられる', '見られる')).toBe(
      "That's the casual ら-dropped form; the standard form is 見られる.",
    )
  })

  test('読めれる on 読める is plain wrong (not ら抜き)', () => {
    expect(isRaNukiOfPotentialAnswer('読めれる', 'よめる', '読める')).toBe(false)
    expect(isRaNukiOfPotentialAnswer('よめれる', 'よめる', '読める')).toBe(false)
    expect(raNukiForm('よめる')).toBeNull()
  })

  test('exact standard answers are not treated as ら抜き', () => {
    expect(isRaNukiOfPotentialAnswer('見られる', 'みられる', '見られる')).toBe(false)
    expect(isRaNukiOfPotentialAnswer('みられる', 'みられる', '見られる')).toBe(false)
  })
})
