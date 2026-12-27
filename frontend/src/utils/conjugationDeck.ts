import { plural } from './plural'

/** Minimum fields required for conjugation dojo deck scheduling. */
export interface DojoDeckItem {
  id: number
  target_form: string
}

/** Pure, immutable deck progression state across shuffled dojo rounds. */
export interface DojoDeckState<T extends DojoDeckItem> {
  pool: readonly T[]
  round: T[]
  index: number
  roundNumber: number
  lastShown: T | null
}

/** Inputs needed to decide whether a global Enter keydown should advance the dojo. */
export interface GlobalEnterCheckInput {
  key: string
  repeat: boolean
  metaKey: boolean
  ctrlKey: boolean
  altKey: boolean
  isComposing: boolean
  refComposing: boolean
  hasOpenModal: boolean
  activeTagName: string | null
  activeIsDisabledInput: boolean
  activeIsContentEditable: boolean
}

/**
 * Pure, unbiased Fisher–Yates shuffle. Does not mutate `items`.
 */
export function fisherYatesShuffle<T>(
  items: readonly T[],
  rng: () => number = Math.random,
): T[] {
  const result = items.slice()
  for (let i = result.length - 1; i > 0; i -= 1) {
    const j = Math.floor(rng() * (i + 1))
    const tmp = result[i]
    result[i] = result[j]
    result[j] = tmp
  }
  return result
}

function popAvoidingId<T extends DojoDeckItem>(
  bucket: T[],
  prevId: number | null,
  rng: () => number,
): T {
  const lastIndex = bucket.length - 1
  if (prevId !== null && lastIndex > 0 && bucket[lastIndex].id === prevId) {
    const candidates: number[] = []
    for (let i = 0; i < bucket.length; i += 1) {
      if (bucket[i].id !== prevId) {
        candidates.push(i)
      }
    }
    if (candidates.length > 0) {
      const swapIndex = candidates[Math.floor(rng() * candidates.length)]
      const tmp = bucket[lastIndex]
      bucket[lastIndex] = bucket[swapIndex]
      bucket[swapIndex] = tmp
    }
  }
  return bucket.pop()!
}

/**
 * Builds a randomized permutation of all items in `pool` by grouping items by
 * `target_form`, shuffling each bucket with Fisher–Yates, and interleaving them
 * with feasibility-preserving weighted selection.
 *
 * Guarantees:
 * - Every item appears once per round.
 * - Zero adjacent items share `id` whenever `pool` has at least 2 distinct IDs.
 * - Zero adjacent items share `target_form` (including across round boundaries
 *   when `previous` is supplied) whenever `maxFormCount <= Math.floor(pool.length / 2)`.
 */
export function buildDojoRound<T extends DojoDeckItem>(
  pool: readonly T[],
  previous?: T | null,
  rng: () => number = Math.random,
): T[] {
  if (pool.length === 0) return []

  const grouped = new Map<string, T[]>()
  for (const item of pool) {
    const existing = grouped.get(item.target_form)
    if (existing) {
      existing.push(item)
    } else {
      grouped.set(item.target_form, [item])
    }
  }

  const buckets = Array.from(grouped.entries(), ([form, items]) => ({
    form,
    items: fisherYatesShuffle(items, rng),
  }))

  const round: T[] = []
  let remaining = pool.length
  let prevForm: string | null = previous?.target_form ?? null
  let prevId: number | null = previous?.id ?? null

  while (remaining > 0) {
    const eligible = buckets.filter((b) => b.items.length > 0 && b.form !== prevForm)
    let chosen: { form: string; items: T[] }

    if (eligible.length > 0) {
      const critical = eligible.filter((b) => 2 * b.items.length - 1 >= remaining)
      if (critical.length > 0) {
        chosen = critical[Math.floor(rng() * critical.length)]
      } else {
        const eligibleTotal = eligible.reduce((sum, b) => sum + b.items.length, 0)
        let ticket = Math.floor(rng() * eligibleTotal)
        chosen = eligible[eligible.length - 1]
        for (const bucket of eligible) {
          if (ticket < bucket.items.length) {
            chosen = bucket
            break
          }
          ticket -= bucket.items.length
        }
      }
    } else {
      // Single-form filter or skewed remainder where no other form remains.
      chosen = buckets[0]
      for (let i = 1; i < buckets.length; i += 1) {
        if (buckets[i].items.length > chosen.items.length) {
          chosen = buckets[i]
        }
      }
    }

    const item = popAvoidingId(chosen.items, prevId, rng)
    round.push(item)
    prevForm = item.target_form
    prevId = item.id
    remaining -= 1
  }

  return round
}

/** Creates initial deck state at round 1 with a shuffled permutation of `pool`. */
export function createDojoDeck<T extends DojoDeckItem>(
  pool: readonly T[],
  rng: () => number = Math.random,
): DojoDeckState<T> {
  return {
    pool: [...pool],
    round: buildDojoRound(pool, null, rng),
    index: 0,
    roundNumber: 1,
    lastShown: null,
  }
}

/**
 * Starts a fresh shuffled round, avoiding repeating the previous round's final
 * item/form across the boundary whenever alternatives exist.
 */
export function startNextDojoRound<T extends DojoDeckItem>(
  state: DojoDeckState<T>,
  rng: () => number = Math.random,
): DojoDeckState<T> {
  const prev =
    state.round.length > 0 ? state.round[state.round.length - 1] : state.lastShown
  return {
    ...state,
    round: buildDojoRound(state.pool, prev, rng),
    index: 0,
    roundNumber: state.roundNumber + 1,
    lastShown: prev,
  }
}

/**
 * Purely draws the next item from the deck and advances state. When the final
 * item of the current round is drawn, immediately reshuffles the next round
 * seeded with that item as `previous` and returns `wrapped: true`.
 */
export function drawNextDojoItem<T extends DojoDeckItem>(
  state: DojoDeckState<T>,
  rng: () => number = Math.random,
): { item: T | null; nextState: DojoDeckState<T>; wrapped: boolean } {
  if (state.pool.length === 0) {
    return { item: null, nextState: state, wrapped: false }
  }

  let currentRound = state.round
  let currentIndex = state.index
  if (currentRound.length === 0 || currentIndex >= currentRound.length) {
    currentRound = buildDojoRound(state.pool, state.lastShown, rng)
    currentIndex = 0
  }

  const item = currentRound[currentIndex]
  if (currentIndex + 1 < currentRound.length) {
    return {
      item,
      nextState: {
        ...state,
        round: currentRound,
        index: currentIndex + 1,
        lastShown: item,
      },
      wrapped: false,
    }
  }

  const nextRound = buildDojoRound(state.pool, item, rng)
  return {
    item,
    nextState: {
      ...state,
      round: nextRound,
      index: 0,
      roundNumber: state.roundNumber + 1,
      lastShown: item,
    },
    wrapped: true,
  }
}

/**
 * Returns `true` only when a global Enter keydown should advance the dojo card
 * (ignoring IME composition, modifiers, key repeat, open modals, editable
 * surfaces, interactive controls, and enabled text inputs).
 */
export function shouldAdvanceOnGlobalEnter(
  input: GlobalEnterCheckInput,
): boolean {
  if (input.key !== 'Enter') return false
  if (input.repeat || input.metaKey || input.ctrlKey || input.altKey) return false
  if (input.isComposing || input.refComposing) return false
  if (input.hasOpenModal) return false
  if (input.activeIsContentEditable) return false

  const tag = (input.activeTagName ?? '').toUpperCase()
  if (tag === 'INPUT') return input.activeIsDisabledInput
  if (tag === 'TEXTAREA' || tag === 'SELECT' || tag === 'BUTTON' || tag === 'A') {
    return false
  }
  return true
}

export interface DojoRoundStats {
  answered: number
  correct: number
  skipped: number
}

export interface DojoRoundSummary {
  totalSeen: number
  accuracyPct: number
  isExcellent: boolean
  message: string
}

/**
 * Computes end-of-round accuracy and copy, counting cards bypassed via the
 * ら抜き hint's Continue button so skipped cards never inflate accuracy.
 */
export function summarizeDojoRound(stats: DojoRoundStats): DojoRoundSummary {
  const totalSeen = stats.answered + stats.skipped
  const accuracyPct = totalSeen > 0 ? Math.round((stats.correct / totalSeen) * 100) : 0
  const isExcellent = totalSeen > 0 && accuracyPct >= 90
  let message: string
  if (totalSeen === 0) {
    message = 'No cards answered this round.'
  } else if (stats.skipped > 0) {
    message = `You answered ${stats.correct} of ${plural(totalSeen, 'card')} correctly (${accuracyPct}% accuracy; ${stats.skipped} skipped via ら抜き hint).`
  } else {
    message = `You answered ${stats.correct} of ${plural(totalSeen, 'card')} correctly (${accuracyPct}% accuracy).`
  }
  return { totalSeen, accuracyPct, isExcellent, message }
}
