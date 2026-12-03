import { ApiError } from '../api'
import type { MissingPrereq } from '../types'

export function lockedMessage(missing: MissingPrereq[]): string {
  if (missing.length === 0) return 'Unlocks when its prerequisites reach Guru'
  return `Unlocks when you reach Guru on: ${missing.map((m) => m.title).join(', ')}`
}

export function extractMissingPrereqs(err: unknown): MissingPrereq[] | null {
  if (!(err instanceof ApiError) || err.status !== 409) return null
  const data = err.data as { missing_prereqs?: MissingPrereq[] } | undefined
  return data?.missing_prereqs ?? []
}

/**
 * Drop every card after `index` whose grammar point matches `grammarId`, so a point that became
 * locked mid-session raises one 409 instead of one per remaining card. Cards at or before
 * `index` are kept, so the current index stays valid. Returns `queue` unchanged when nothing
 * matches.
 */
export function dropRemainingForGrammar<T extends { grammar_id: number }>(
  queue: T[],
  index: number,
  grammarId: number
): T[] {
  const hasLater = queue.some((card, i) => i > index && card.grammar_id === grammarId)
  if (!hasLater) return queue
  return queue.filter((card, i) => i <= index || card.grammar_id !== grammarId)
}
