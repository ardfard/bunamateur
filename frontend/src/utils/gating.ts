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
