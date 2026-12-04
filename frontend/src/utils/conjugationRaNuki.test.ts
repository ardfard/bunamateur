import { describe, expect, test } from 'bun:test'
import {
  isAcceptedConjugationAnswer,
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

  test('見れる on 見られる potential shows the ら-dropped note', () => {
    expect(isRaNukiOfPotentialAnswer('見れる', 'みられる', '見られる', 'potential')).toBe(
      true,
    )
    expect(isRaNukiOfPotentialAnswer('みれる', 'みられる', '見られる', 'potential')).toBe(
      true,
    )
    expect(isRaNukiOfPotentialAnswer('これる', 'こられる', '来られる', 'potential')).toBe(
      true,
    )
    expect(raNukiNote('みられる', '見られる')).toBe(
      "That's the casual ら-dropped form; the standard form is 見られる.",
    )
  })

  test('怒れる on passive 怒られる is plain wrong (not ら抜き)', () => {
    expect(isRaNukiOfPotentialAnswer('怒れる', 'おこられる', '怒られる', 'passive')).toBe(
      false,
    )
    expect(isRaNukiOfPotentialAnswer('おこれる', 'おこられる', '怒られる', 'passive')).toBe(
      false,
    )
  })

  test('読めれる on 読める is plain wrong (not ら抜き)', () => {
    expect(isRaNukiOfPotentialAnswer('読めれる', 'よめる', '読める', 'potential')).toBe(
      false,
    )
    expect(isRaNukiOfPotentialAnswer('よめれる', 'よめる', '読める', 'potential')).toBe(
      false,
    )
    expect(raNukiForm('よめる')).toBeNull()
  })

  test('exact standard answers are not treated as ら抜き', () => {
    expect(isRaNukiOfPotentialAnswer('見られる', 'みられる', '見られる', 'potential')).toBe(
      false,
    )
    expect(isRaNukiOfPotentialAnswer('みられる', 'みられる', '見られる', 'potential')).toBe(
      false,
    )
  })
})

describe('isAcceptedConjugationAnswer', () => {
  test('accepts できる and 出来る for the する potential drill', () => {
    expect(isAcceptedConjugationAnswer('できる', 'できる', 'できる')).toBe(true)
    expect(isAcceptedConjugationAnswer('出来る', 'できる', 'できる')).toBe(true)
    expect(isAcceptedConjugationAnswer('出来れる', 'できる', 'できる')).toBe(false)
    expect(isAcceptedConjugationAnswer('しれる', 'できる', 'できる')).toBe(false)
  })

  test('does not fold 出来 on unrelated drills', () => {
    expect(isAcceptedConjugationAnswer('読める', 'よめる', '読める')).toBe(true)
    expect(isAcceptedConjugationAnswer('出来る', 'よめる', '読める')).toBe(false)
  })
})
