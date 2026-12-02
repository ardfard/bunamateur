import type { MissingPrereq } from '../types'

export function lockedMessage(missing: MissingPrereq[]): string {
  if (missing.length === 0) return 'Unlocks when its prerequisites reach Guru'
  return `Unlocks when you reach Guru on: ${missing.map((m) => m.title).join(', ')}`
}
