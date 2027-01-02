import type { PlacementAnswerSubmission, PlacementQuestion } from '../types'

export interface StudyPathOption {
  id: string
  label: string
  desc: string
  badge: string
}

export const STUDY_PATHS: readonly StudyPathOption[] = [
  {
    id: 'JLPT Core',
    label: 'JLPT Core',
    desc: 'Prioritises extra topics in JLPT level order (N5 → N1)',
    badge: 'N5–N1',
  },
  {
    id: 'Genki I',
    label: 'Genki I',
    desc: 'Prioritises extra topics from Genki Volume 1 beginner essentials',
    badge: 'JLPT N5',
  },
  {
    id: 'Genki II',
    label: 'Genki II',
    desc: 'Prioritises extra topics from Genki Volume 2 elementary structures',
    badge: 'JLPT N4',
  },
  {
    id: 'Tobira',
    label: 'Tobira',
    desc: 'Prioritises extra topics from Tobira, the intermediate bridge to authentic texts',
    badge: 'JLPT N3',
  },
  {
    id: 'Quartet',
    label: 'Quartet',
    desc: 'Prioritises extra topics from Quartet upper-intermediate reading and nuance',
    badge: 'JLPT N2',
  },
] as const

export const DAILY_GOAL_OPTIONS: readonly number[] = [10, 15, 20, 30, 50] as const

export const JLPT_LEVEL_ORDER = ['N5', 'N4', 'N3', 'N2', 'N1'] as const

export type JlptLevel = (typeof JLPT_LEVEL_ORDER)[number]

export type PlacementOutcome = 'correct' | 'almost' | 'incorrect' | 'skipped'

export interface PlacementAttemptRecord {
  grammar_id: number
  sentence_id: number
  jlpt_level: string
  user_input: string
  attempts: number
  outcome: PlacementOutcome
  assignedStage: number
}

const PLACEMENT_RANK_ORDER = ['N1', 'N2', 'N3', 'N4'] as const
const HIGH_TO_LOW_JLPT: readonly JlptLevel[] = ['N1', 'N2', 'N3', 'N4', 'N5']

/**
 * Infers a learner's starting JLPT level from checked placement grammar items.
 * Checks highest-to-lowest (N1 -> N4) and defaults to N5 when none are matched.
 */
export function inferPlacementJlpt(
  questions: PlacementQuestion[],
  knownIds: Set<number>
): string {
  if (knownIds.size === 0 || questions.length === 0) {
    return 'N5'
  }

  const levels = new Set<string>()
  for (const question of questions) {
    if (knownIds.has(question.grammar_id)) {
      levels.add(question.jlpt_level)
    }
  }

  for (const level of PLACEMENT_RANK_ORDER) {
    if (levels.has(level)) {
      return level
    }
  }

  return 'N5'
}

export function suggestedLevelForPath(studyPath: string): JlptLevel {
  switch (studyPath) {
    case 'Genki I':
      return 'N5'
    case 'Genki II':
      return 'N4'
    case 'Tobira':
      return 'N3'
    case 'Quartet':
      return 'N2'
    default:
      return 'N5'
  }
}

export function assignedStageForPlacement(outcome: PlacementOutcome, attempts: number): number {
  switch (outcome) {
    case 'correct':
      return attempts <= 1 ? 5 : 4
    case 'almost':
      return 2
    case 'incorrect':
      return 1
    case 'skipped':
      return 0
  }
}

export function inferPlacementFromResults(
  questions: PlacementQuestion[],
  results: PlacementAttemptRecord[]
): JlptLevel {
  const passedIds = new Set<number>()
  const passedLevels = new Set<string>()

  for (const result of results) {
    if (result.outcome === 'correct') {
      passedIds.add(result.grammar_id)
      passedLevels.add(result.jlpt_level)
    }
  }

  if (passedIds.size === 0) {
    return 'N5'
  }

  const highest = HIGH_TO_LOW_JLPT.find((level) => passedLevels.has(level))
  if (!highest) {
    return 'N5'
  }

  let totalAtHighest = 0
  let passedAtHighest = 0
  for (const question of questions) {
    if (question.jlpt_level === highest) {
      totalAtHighest += 1
      if (passedIds.has(question.grammar_id)) {
        passedAtHighest += 1
      }
    }
  }

  if (totalAtHighest > 0 && passedAtHighest >= totalAtHighest && highest !== 'N1') {
    const idx = JLPT_LEVEL_ORDER.indexOf(highest)
    return JLPT_LEVEL_ORDER[idx + 1]
  }

  return highest
}

export function nextAdaptiveLevel(
  currentLevel: JlptLevel,
  passedInLevel: number,
  totalInLevel: number,
  testedLevels: Set<string>,
  direction: 'none' | 'up' | 'down'
): JlptLevel | null {
  const currentIndex = JLPT_LEVEL_ORDER.indexOf(currentLevel)
  if (currentIndex === -1) {
    return null
  }

  if (totalInLevel > 0 && passedInLevel >= Math.ceil(totalInLevel * 0.67)) {
    if (direction === 'down') {
      return null
    }
    const next = JLPT_LEVEL_ORDER[currentIndex + 1]
    return next && !testedLevels.has(next) ? next : null
  }

  if (passedInLevel === 0) {
    if (direction === 'up') {
      return null
    }
    const prev = JLPT_LEVEL_ORDER[currentIndex - 1]
    return prev && !testedLevels.has(prev) ? prev : null
  }

  return null
}

export function buildPlacementSubmissions(
  results: PlacementAttemptRecord[]
): PlacementAnswerSubmission[] {
  return results.map((record) => ({
    grammar_id: record.grammar_id,
    sentence_id: record.sentence_id,
    user_input: record.outcome === 'skipped' ? '' : record.user_input,
    attempts: record.attempts,
  }))
}
