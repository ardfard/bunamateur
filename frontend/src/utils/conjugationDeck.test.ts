import { describe, expect, test } from 'bun:test'
import {
  buildDojoRound,
  createDojoDeck,
  drawNextDojoItem,
  fisherYatesShuffle,
  shouldAdvanceOnGlobalEnter,
  startNextDojoRound,
  summarizeDojoRound,
  type DojoDeckItem,
  type GlobalEnterCheckInput,
} from './conjugationDeck'

/** Deterministic PRNG (mulberry32) for reproducible shuffle tests. */
function mulberry32(seed: number): () => number {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

function makeDeck(formCounts: ReadonlyArray<[form: string, count: number]>): DojoDeckItem[] {
  const items: DojoDeckItem[] = []
  let nextId = 1
  for (const [form, count] of formCounts) {
    for (let i = 0; i < count; i += 1) {
      items.push({ id: nextId, target_form: form })
      nextId += 1
    }
  }
  return items
}

function drawMany(
  pool: readonly DojoDeckItem[],
  count: number,
  rng: () => number,
): { drawn: DojoDeckItem[]; wrappedCount: number; finalRoundNumber: number } {
  let state = createDojoDeck(pool, rng)
  const drawn: DojoDeckItem[] = []
  let wrappedCount = 0

  for (let i = 0; i < count; i += 1) {
    const step = drawNextDojoItem(state, rng)
    expect(step.item).not.toBeNull()
    drawn.push(step.item!)
    if (step.wrapped) wrappedCount += 1
    state = step.nextState
  }

  return { drawn, wrappedCount, finalRoundNumber: state.roundNumber }
}

function countAdjacentMatches(
  items: readonly DojoDeckItem[],
  predicate: (prev: DojoDeckItem, curr: DojoDeckItem) => boolean,
): number {
  let count = 0
  for (let i = 1; i < items.length; i += 1) {
    if (predicate(items[i - 1], items[i])) count += 1
  }
  return count
}

function countDistinctIdTransitions(
  drawn: readonly DojoDeckItem[],
  roundSize: number,
): number {
  const rounds: string[] = []
  for (let start = 0; start + roundSize <= drawn.length; start += roundSize) {
    rounds.push(
      drawn
        .slice(start, start + roundSize)
        .map((item) => item.id)
        .join(','),
    )
  }
  let changed = 0
  for (let i = 1; i < rounds.length; i += 1) {
    if (rounds[i] !== rounds[i - 1]) changed += 1
  }
  return changed
}

function baseEnterInput(overrides: Partial<GlobalEnterCheckInput> = {}): GlobalEnterCheckInput {
  return {
    key: 'Enter',
    repeat: false,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    isComposing: false,
    refComposing: false,
    hasOpenModal: false,
    activeTagName: 'BODY',
    activeIsDisabledInput: false,
    activeIsContentEditable: false,
    ...overrides,
  }
}

describe('fisherYatesShuffle', () => {
  test('preserves all items without mutating the input', () => {
    const original = [1, 2, 3, 4, 5, 6, 7, 8]
    const snapshot = [...original]
    const shuffled = fisherYatesShuffle(original, mulberry32(42))

    expect(original).toEqual(snapshot)
    expect(shuffled).not.toBe(original)
    expect([...shuffled].sort((a, b) => a - b)).toEqual(original)
  })

  test('produces different orders across seeds', () => {
    const original = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    const first = fisherYatesShuffle(original, mulberry32(1))
    const second = fisherYatesShuffle(original, mulberry32(2))
    const third = fisherYatesShuffle(original, mulberry32(3))

    expect(first).not.toEqual(second)
    expect(second).not.toEqual(third)
  })

  test('handles empty and single-item arrays', () => {
    expect(fisherYatesShuffle([], mulberry32(7))).toEqual([])
    const single = [{ id: 1 }]
    const result = fisherYatesShuffle(single, mulberry32(7))
    expect(result).toEqual([{ id: 1 }])
    expect(result).not.toBe(single)
  })
})

describe('buildDojoRound and drawNextDojoItem', () => {
  test('1,000 draws on realistic 50-item SEED_CONJUGATIONS distribution', () => {
    const pool = makeDeck([
      ['te', 18],
      ['nai', 11],
      ['ta', 6],
      ['potential', 4],
      ['passive', 4],
      ['causative', 3],
      ['volitional', 2],
      ['conditional', 1],
      ['imperative', 1],
    ])
    expect(pool.length).toBe(50)

    const { drawn, wrappedCount, finalRoundNumber } = drawMany(
      pool,
      1000,
      mulberry32(20261227),
    )

    expect(countAdjacentMatches(drawn, (a, b) => a.id === b.id)).toBe(0)
    expect(
      countAdjacentMatches(drawn, (a, b) => a.target_form === b.target_form),
    ).toBe(0)

    for (let start = 0; start < 1000; start += 50) {
      const roundIds = new Set(drawn.slice(start, start + 50).map((item) => item.id))
      expect(roundIds.size).toBe(50)
    }

    expect(wrappedCount).toBe(20)
    expect(finalRoundNumber).toBe(21)
    expect(countDistinctIdTransitions(drawn, 50)).toBeGreaterThanOrEqual(18)
  })

  test('1,000 draws on 2-form balanced deck (2 te + 2 nai)', () => {
    const pool = makeDeck([
      ['te', 2],
      ['nai', 2],
    ])
    const { drawn, wrappedCount } = drawMany(pool, 1000, mulberry32(99))

    expect(countAdjacentMatches(drawn, (a, b) => a.id === b.id)).toBe(0)
    expect(
      countAdjacentMatches(drawn, (a, b) => a.target_form === b.target_form),
    ).toBe(0)

    for (let start = 0; start < 1000; start += 4) {
      const roundIds = new Set(drawn.slice(start, start + 4).map((item) => item.id))
      expect(roundIds.size).toBe(4)
    }

    expect(wrappedCount).toBe(250)
    expect(countDistinctIdTransitions(drawn, 4)).toBeGreaterThan(100)
  })

  test('1,000 draws on single-form multi-item decks never repeat id adjacently', () => {
    for (const pool of [makeDeck([['te', 4]]), makeDeck([['ta', 2]])]) {
      const { drawn } = drawMany(pool, 1000, mulberry32(12345 + pool.length))
      expect(countAdjacentMatches(drawn, (a, b) => a.id === b.id)).toBe(0)

      for (let start = 0; start < 1000; start += pool.length) {
        const roundIds = new Set(
          drawn.slice(start, start + pool.length).map((item) => item.id),
        )
        expect(roundIds.size).toBe(pool.length)
      }
    }
  })

  test('skewed deck (3 A + 1 B) completes every round with unique IDs and no adjacent same-id', () => {
    const pool = makeDeck([
      ['A', 3],
      ['B', 1],
    ])
    const { drawn } = drawMany(pool, 200, mulberry32(314159))

    expect(countAdjacentMatches(drawn, (a, b) => a.id === b.id)).toBe(0)
    for (let start = 0; start < 200; start += 4) {
      const roundIds = new Set(drawn.slice(start, start + 4).map((item) => item.id))
      expect(roundIds.size).toBe(4)
    }
  })

  test('handles degenerate 1-item and 0-item decks cleanly', () => {
    const oneItemPool = makeDeck([['passive', 1]])
    let oneState = createDojoDeck(oneItemPool, mulberry32(5))
    for (let i = 0; i < 5; i += 1) {
      const step = drawNextDojoItem(oneState, mulberry32(5 + i))
      expect(step.item).toEqual(oneItemPool[0])
      expect(step.wrapped).toBe(true)
      oneState = step.nextState
    }
    expect(oneState.roundNumber).toBe(6)

    expect(buildDojoRound([], null, mulberry32(5))).toEqual([])
    const emptyState = createDojoDeck<DojoDeckItem>([], mulberry32(5))
    expect(emptyState.pool).toEqual([])
    expect(emptyState.round).toEqual([])
    expect(emptyState.lastShown).toBeNull()
    const emptyDraw = drawNextDojoItem(emptyState, mulberry32(5))
    expect(emptyDraw.item).toBeNull()
    expect(emptyDraw.wrapped).toBe(false)
    expect(emptyDraw.nextState).toBe(emptyState)
  })

  test('rebuilds round when drawNextDojoItem receives an exhausted or empty round', () => {
    const pool = makeDeck([
      ['te', 2],
      ['nai', 2],
    ])
    const lastShown = pool[0]
    const exhaustedState = {
      pool,
      round: [],
      index: 0,
      roundNumber: 3,
      lastShown,
    }
    const step = drawNextDojoItem(exhaustedState, mulberry32(77))
    expect(step.item).not.toBeNull()
    expect(step.item!.id).not.toBe(lastShown.id)
    expect(step.item!.target_form).not.toBe(lastShown.target_form)
    expect(step.wrapped).toBe(false)
    expect(step.nextState.index).toBe(1)
    expect(step.nextState.round.length).toBe(4)
  })

  test('works with default Math.random for 100 draws on a 6-item deck', () => {
    const pool = makeDeck([
      ['te', 2],
      ['nai', 2],
      ['ta', 2],
    ])
    let state = createDojoDeck(pool)
    const drawn: DojoDeckItem[] = []
    for (let i = 0; i < 100; i += 1) {
      const step = drawNextDojoItem(state)
      expect(step.item).not.toBeNull()
      drawn.push(step.item!)
      state = step.nextState
    }

    expect(countAdjacentMatches(drawn, (a, b) => a.id === b.id)).toBe(0)
    expect(countAdjacentMatches(drawn, (a, b) => a.target_form === b.target_form)).toBe(0)
    expect(new Set(drawn.map((item) => item.id)).size).toBe(6)
  })

  test('startNextDojoRound increments roundNumber, resets index, and avoids boundary repeat', () => {
    const pool = makeDeck([
      ['te', 2],
      ['nai', 2],
    ])
    const rng = mulberry32(2026)
    const initial = createDojoDeck(pool, rng)
    const advanced = { ...initial, index: 2 }
    const expectedPrev = advanced.round[advanced.round.length - 1]

    const next = startNextDojoRound(advanced, rng)
    expect(next.roundNumber).toBe(2)
    expect(next.index).toBe(0)
    expect(next.lastShown).toEqual(expectedPrev)
    expect(next.round.length).toBe(4)
    expect(next.round[0].id).not.toBe(expectedPrev.id)
    expect(next.round[0].target_form).not.toBe(expectedPrev.target_form)

    const fromEmptyRound = startNextDojoRound(
      { pool, round: [], index: 0, roundNumber: 4, lastShown: pool[0] },
      rng,
    )
    expect(fromEmptyRound.roundNumber).toBe(5)
    expect(fromEmptyRound.index).toBe(0)
    expect(fromEmptyRound.lastShown).toEqual(pool[0])
    expect(fromEmptyRound.round[0].target_form).not.toBe(pool[0].target_form)
  })
})

describe('shouldAdvanceOnGlobalEnter', () => {
  test('allows Enter on BODY, null, non-interactive tags, and disabled INPUT', () => {
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ activeTagName: 'BODY' }))).toBe(true)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ activeTagName: 'body' }))).toBe(true)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ activeTagName: null }))).toBe(true)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ activeTagName: 'DIV' }))).toBe(true)
    expect(
      shouldAdvanceOnGlobalEnter(
        baseEnterInput({ activeTagName: 'INPUT', activeIsDisabledInput: true }),
      ),
    ).toBe(true)
    expect(
      shouldAdvanceOnGlobalEnter(
        baseEnterInput({ activeTagName: 'input', activeIsDisabledInput: true }),
      ),
    ).toBe(true)
  })

  test('blocks Enter on interactive elements and editable targets', () => {
    expect(
      shouldAdvanceOnGlobalEnter(
        baseEnterInput({ activeTagName: 'INPUT', activeIsDisabledInput: false }),
      ),
    ).toBe(false)
    for (const tag of ['BUTTON', 'button', 'A', 'a', 'TEXTAREA', 'textarea', 'SELECT', 'select']) {
      expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ activeTagName: tag }))).toBe(false)
    }
    expect(
      shouldAdvanceOnGlobalEnter(baseEnterInput({ activeIsContentEditable: true })),
    ).toBe(false)
  })

  test('blocks Enter during modals, IME composition, modifiers, repeat, or other keys', () => {
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ hasOpenModal: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ isComposing: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ refComposing: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ metaKey: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ ctrlKey: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ altKey: true }))).toBe(false)
    expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ repeat: true }))).toBe(false)
    for (const key of [' ', 'Escape', 'a', '']) {
      expect(shouldAdvanceOnGlobalEnter(baseEnterInput({ key }))).toBe(false)
    }
  })
})

describe('summarizeDojoRound', () => {
  test('formats normal 100% round as excellent', () => {
    expect(summarizeDojoRound({ answered: 10, correct: 10, skipped: 0 })).toEqual({
      totalSeen: 10,
      accuracyPct: 100,
      isExcellent: true,
      message: 'You answered 10 of 10 cards correctly (100% accuracy).',
    })
  })

  test('formats below-90% round without excellent badge', () => {
    expect(summarizeDojoRound({ answered: 4, correct: 3, skipped: 0 })).toEqual({
      totalSeen: 4,
      accuracyPct: 75,
      isExcellent: false,
      message: 'You answered 3 of 4 cards correctly (75% accuracy).',
    })
  })

  test('counts a single ら抜き skip in a 4-card round', () => {
    expect(summarizeDojoRound({ answered: 3, correct: 3, skipped: 1 })).toEqual({
      totalSeen: 4,
      accuracyPct: 75,
      isExcellent: false,
      message: 'You answered 3 of 4 cards correctly (75% accuracy; 1 skipped via ら抜き hint).',
    })
  })

  test('counts a single ら抜き skip in a 10-card round at 90% boundary', () => {
    expect(summarizeDojoRound({ answered: 9, correct: 9, skipped: 1 })).toEqual({
      totalSeen: 10,
      accuracyPct: 90,
      isExcellent: true,
      message: 'You answered 9 of 10 cards correctly (90% accuracy; 1 skipped via ら抜き hint).',
    })
  })

  test('handles round where all cards were skipped', () => {
    expect(summarizeDojoRound({ answered: 0, correct: 0, skipped: 1 })).toEqual({
      totalSeen: 1,
      accuracyPct: 0,
      isExcellent: false,
      message: 'You answered 0 of 1 card correctly (0% accuracy; 1 skipped via ら抜き hint).',
    })
  })

  test('handles empty round stats', () => {
    expect(summarizeDojoRound({ answered: 0, correct: 0, skipped: 0 })).toEqual({
      totalSeen: 0,
      accuracyPct: 0,
      isExcellent: false,
      message: 'No cards answered this round.',
    })
  })
})
