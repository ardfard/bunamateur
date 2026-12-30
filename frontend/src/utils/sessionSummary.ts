import type { ReviewMode, ReviewQueueItem, SubmitAnswerResponse } from '../types'

export interface SessionAnswer {
  item: ReviewQueueItem
  input: string
  result: SubmitAnswerResponse
  /** Time since the previous answer, or since the session began. */
  timeMs: number
}

/** Longest gap counted for one card, so a tab left open doesn't inflate the time spent. */
export const MAX_CARD_TIME_MS = 10 * 60 * 1000

export interface StageChange {
  grammarId: number
  title: string
  label: string
}

export interface SessionSummary {
  total: number
  correct: number
  accuracy: number
  timeMs: number
  /** Points answered for the first time. */
  started: StageChange[]
  /** Known points that ended the session at a higher stage. */
  movedUp: StageChange[]
  misses: SessionAnswer[]
}

export function summarizeSession(answers: SessionAnswer[]): SessionSummary {
  const points = new Map<number, { first: SessionAnswer; last: SessionAnswer }>()
  for (const answer of answers) {
    const seen = points.get(answer.item.grammar_id)
    points.set(answer.item.grammar_id, { first: seen?.first ?? answer, last: answer })
  }
  const started: StageChange[] = []
  const movedUp: StageChange[] = []
  for (const [grammarId, { first, last }] of points) {
    const before = first.result.previous_srs_stage
    if (last.result.new_srs_stage <= before) continue
    const change = { grammarId, title: first.item.title, label: last.result.new_srs_label }
    if (before === 0) started.push(change)
    else movedUp.push(change)
  }
  const correct = answers.filter((a) => a.result.correct).length
  return {
    total: answers.length,
    correct,
    accuracy: answers.length > 0 ? Math.round((correct / answers.length) * 100) : 100,
    timeMs: answers.reduce((sum, a) => sum + a.timeMs, 0),
    started,
    movedUp,
    misses: answers.filter((a) => !a.result.correct),
  }
}

/** Missed cards to ask again. Cram answers never change the SRS schedule. */
export function retryQueue(misses: SessionAnswer[]): ReviewQueueItem[] {
  return misses.map(({ item }) => ({ ...item, mode: 'cram' }))
}

/** One line on why the expected answer fits, from the most specific note available. */
export function missReason(item: ReviewQueueItem): string {
  return item.nuance_note || item.caution || item.mistakes?.[0]?.why || ''
}

export type NextStep =
  | { kind: 'reviews'; count: number }
  | { kind: 'lessons'; count: number }
  | { kind: 'done' }

/** What to do after a session: clear due reviews, then learn new grammar, then stop for the day. */
export function nextStep(state: {
  mode: ReviewMode
  reviewsDue: number
  lessonsAvailable: number
  todayReviews: number
  dailyGoal: number
}): NextStep {
  if (state.reviewsDue > 0) return { kind: 'reviews', count: state.reviewsDue }
  const learnedEnough = state.mode === 'lesson' && state.todayReviews >= state.dailyGoal
  if (state.lessonsAvailable > 0 && !learnedEnough) {
    return { kind: 'lessons', count: state.lessonsAvailable }
  }
  return { kind: 'done' }
}

export function formatTimeSpent(ms: number): string {
  const seconds = Math.max(1, Math.round(ms / 1000))
  return seconds < 60 ? `${seconds} s` : `${Math.round(seconds / 60)} min`
}

/** Time until an instant, such as "3 h 20 m"; null once it has passed. */
export function formatTimeUntil(iso: string, now: number): string | null {
  const minutes = Math.ceil((new Date(iso).getTime() - now) / 60_000)
  if (!(minutes > 0)) return null
  if (minutes < 60) return `${minutes} m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return minutes % 60 ? `${hours} h ${minutes % 60} m` : `${hours} h`
  const days = Math.floor(hours / 24)
  return hours % 24 ? `${days} d ${hours % 24} h` : `${days} d`
}
