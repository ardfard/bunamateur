import { describe, expect, test } from 'bun:test'
import type { PlacementQuestion } from '../types'
import {
  DAILY_GOAL_OPTIONS,
  STUDY_PATHS,
  assignedStageForPlacement,
  buildPlacementSubmissions,
  inferPlacementFromResults,
  inferPlacementJlpt,
  nextAdaptiveLevel,
  suggestedLevelForPath,
  type PlacementAttemptRecord,
} from './onboarding'

const SAMPLE_QUESTIONS: PlacementQuestion[] = [
  {
    grammar_id: 1,
    slug: 'desu',
    title: 'です',
    meaning: 'to be (polite)',
    jlpt_level: 'N5',
    study_path: 'Genki I',
    sample_jp: '私は学生です。',
    sample_en: 'I am a student.',
  },
  {
    grammar_id: 2,
    slug: 'te-iru',
    title: 'ている',
    meaning: 'ongoing state / action',
    jlpt_level: 'N5',
    study_path: 'Genki I',
    sample_jp: '今勉強しています。',
    sample_en: 'I am studying now.',
  },
  {
    grammar_id: 3,
    slug: 'ba-form',
    title: '〜ば',
    meaning: 'if / conditional',
    jlpt_level: 'N4',
    study_path: 'Genki II',
    sample_jp: '時間があれば行きます。',
    sample_en: 'If I have time, I will go.',
  },
  {
    grammar_id: 4,
    slug: 'wake-da',
    title: 'わけだ',
    meaning: 'it means that / no wonder',
    jlpt_level: 'N3',
    study_path: 'Tobira',
    sample_jp: 'それで遅れたわけだ。',
    sample_en: 'So that is why you were late.',
  },
  {
    grammar_id: 5,
    slug: 'ni-shitagatte',
    title: 'にしたがって',
    meaning: 'as / in accordance with',
    jlpt_level: 'N2',
    study_path: 'Quartet',
    sample_jp: '年をとるにしたがって体力が落ちる。',
    sample_en: 'As you get older, stamina declines.',
  },
  {
    grammar_id: 6,
    slug: 'o-yo-gi-naku-sareru',
    title: 'を余儀なくされる',
    meaning: 'to be forced to / have no choice but to',
    jlpt_level: 'N1',
    study_path: 'JLPT Core',
    sample_jp: '計画の変更を余儀なくされた。',
    sample_en: 'We were forced to change the plan.',
  },
]

const CURATED_QUESTIONS: PlacementQuestion[] = [
  ...['n5-1', 'n5-2', 'n5-3'].map((slug, i) => ({
    grammar_id: 101 + i,
    sentence_id: 1001 + i,
    slug,
    title: slug,
    meaning: slug,
    jlpt_level: 'N5',
    study_path: 'Genki I',
    sample_jp: '例文',
    sample_en: 'example',
  })),
  ...['n4-1', 'n4-2', 'n4-3'].map((slug, i) => ({
    grammar_id: 201 + i,
    sentence_id: 2001 + i,
    slug,
    title: slug,
    meaning: slug,
    jlpt_level: 'N4',
    study_path: 'Genki II',
    sample_jp: '例文',
    sample_en: 'example',
  })),
  ...['n3-1', 'n3-2', 'n3-3'].map((slug, i) => ({
    grammar_id: 301 + i,
    sentence_id: 3001 + i,
    slug,
    title: slug,
    meaning: slug,
    jlpt_level: 'N3',
    study_path: 'Tobira',
    sample_jp: '例文',
    sample_en: 'example',
  })),
  ...['n2-1', 'n2-2'].map((slug, i) => ({
    grammar_id: 401 + i,
    sentence_id: 4001 + i,
    slug,
    title: slug,
    meaning: slug,
    jlpt_level: 'N2',
    study_path: 'Quartet',
    sample_jp: '例文',
    sample_en: 'example',
  })),
  {
    grammar_id: 501,
    sentence_id: 5001,
    slug: 'n1-1',
    title: 'n1-1',
    meaning: 'n1-1',
    jlpt_level: 'N1',
    study_path: 'JLPT Core',
    sample_jp: '例文',
    sample_en: 'example',
  },
]

function makeAttempt(
  grammar_id: number,
  jlpt_level: string,
  outcome: PlacementAttemptRecord['outcome'],
  attempts = 1,
  user_input = 'です'
): PlacementAttemptRecord {
  return {
    grammar_id,
    sentence_id: grammar_id * 10,
    jlpt_level,
    user_input,
    attempts,
    outcome,
    assignedStage: assignedStageForPlacement(outcome, attempts),
  }
}

describe('onboarding constants', () => {
  test('exposes expected study paths and daily goals', () => {
    expect(STUDY_PATHS.map((p) => p.id)).toEqual([
      'JLPT Core',
      'Genki I',
      'Genki II',
      'Tobira',
      'Quartet',
    ])
    expect(Array.from(DAILY_GOAL_OPTIONS)).toEqual([10, 15, 20, 30, 50])
  })
})

describe('inferPlacementJlpt', () => {
  test('defaults to N5 when selection is empty', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set())).toBe('N5')
  })

  test('returns N5 when only N5 items are selected', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([1, 2]))).toBe('N5')
  })

  test('returns N4 when N4 is the highest known level', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([1, 3]))).toBe('N4')
  })

  test('returns N3 when N3 is the highest known level', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([1, 3, 4]))).toBe('N3')
  })

  test('returns N2 when N2 is the highest known level', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([2, 5]))).toBe('N2')
  })

  test('returns N1 when N1 is selected even alongside lower levels', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([1, 4, 6]))).toBe('N1')
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([6]))).toBe('N1')
  })

  test('ignores unknown grammar IDs and falls back safely', () => {
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([999, 1000]))).toBe('N5')
    expect(inferPlacementJlpt(SAMPLE_QUESTIONS, new Set([999, 4]))).toBe('N3')
    expect(inferPlacementJlpt([], new Set([1, 6]))).toBe('N5')
  })
})

describe('suggestedLevelForPath', () => {
  test('maps known study paths and defaults unknown paths to N5', () => {
    expect(suggestedLevelForPath('Genki I')).toBe('N5')
    expect(suggestedLevelForPath('Genki II')).toBe('N4')
    expect(suggestedLevelForPath('Tobira')).toBe('N3')
    expect(suggestedLevelForPath('Quartet')).toBe('N2')
    expect(suggestedLevelForPath('JLPT Core')).toBe('N5')
    expect(suggestedLevelForPath('Unknown')).toBe('N5')
  })
})

describe('assignedStageForPlacement', () => {
  test('assigns SRS stage based on outcome and attempts', () => {
    expect(assignedStageForPlacement('correct', 0)).toBe(5)
    expect(assignedStageForPlacement('correct', 1)).toBe(5)
    expect(assignedStageForPlacement('correct', 2)).toBe(4)
    expect(assignedStageForPlacement('correct', 3)).toBe(4)
    expect(assignedStageForPlacement('almost', 1)).toBe(2)
    expect(assignedStageForPlacement('incorrect', 2)).toBe(1)
    expect(assignedStageForPlacement('skipped', 0)).toBe(0)
  })
})

describe('inferPlacementFromResults', () => {
  test('defaults to N5 when results are empty or none passed', () => {
    expect(inferPlacementFromResults(CURATED_QUESTIONS, [])).toBe('N5')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(301, 'N3', 'incorrect'),
        makeAttempt(302, 'N3', 'almost'),
        makeAttempt(303, 'N3', 'skipped'),
      ])
    ).toBe('N5')
  })

  test('failed N3 does not place at N3', () => {
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(201, 'N4', 'correct'),
        makeAttempt(301, 'N3', 'incorrect'),
        makeAttempt(302, 'N3', 'almost'),
      ])
    ).toBe('N4')
  })

  test('places at highest passed level and steps up when all curated items at that level pass', () => {
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [makeAttempt(101, 'N5', 'correct')])
    ).toBe('N5')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(101, 'N5', 'correct'),
        makeAttempt(102, 'N5', 'correct'),
        makeAttempt(103, 'N5', 'correct'),
      ])
    ).toBe('N4')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(201, 'N4', 'correct'),
        makeAttempt(202, 'N4', 'correct'),
        makeAttempt(203, 'N4', 'correct'),
      ])
    ).toBe('N3')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [makeAttempt(301, 'N3', 'correct')])
    ).toBe('N3')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(301, 'N3', 'correct'),
        makeAttempt(302, 'N3', 'correct'),
      ])
    ).toBe('N3')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(301, 'N3', 'correct'),
        makeAttempt(302, 'N3', 'correct'),
        makeAttempt(303, 'N3', 'correct'),
      ])
    ).toBe('N2')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [
        makeAttempt(401, 'N2', 'correct'),
        makeAttempt(402, 'N2', 'correct'),
      ])
    ).toBe('N1')
    expect(
      inferPlacementFromResults(CURATED_QUESTIONS, [makeAttempt(501, 'N1', 'correct')])
    ).toBe('N1')
  })
})

describe('nextAdaptiveLevel', () => {
  test('steps up on majority pass and down on zero passed', () => {
    expect(nextAdaptiveLevel('N4', 3, 3, new Set(['N4']), 'none')).toBe('N3')
    expect(nextAdaptiveLevel('N4', 2, 2, new Set(['N4']), 'up')).toBe('N3')
    expect(nextAdaptiveLevel('N3', 0, 3, new Set(['N3']), 'none')).toBe('N4')
    expect(nextAdaptiveLevel('N3', 0, 3, new Set(['N3']), 'down')).toBe('N4')
  })

  test('never bounces in opposite direction', () => {
    expect(nextAdaptiveLevel('N4', 3, 3, new Set(['N4']), 'down')).toBeNull()
    expect(nextAdaptiveLevel('N3', 0, 3, new Set(['N3']), 'up')).toBeNull()
  })

  test('stops on partial pass', () => {
    expect(nextAdaptiveLevel('N4', 1, 3, new Set(['N4']), 'none')).toBeNull()
    expect(nextAdaptiveLevel('N4', 2, 3, new Set(['N4']), 'none')).toBeNull()
    expect(nextAdaptiveLevel('N4', 1, 2, new Set(['N4']), 'up')).toBeNull()
  })

  test('respects testedLevels and N5/N1 boundaries', () => {
    expect(nextAdaptiveLevel('N5', 3, 3, new Set(['N5', 'N4']), 'none')).toBeNull()
    expect(nextAdaptiveLevel('N3', 0, 3, new Set(['N3', 'N4']), 'none')).toBeNull()
    expect(nextAdaptiveLevel('N1', 1, 1, new Set(['N1']), 'up')).toBeNull()
    expect(nextAdaptiveLevel('N5', 0, 3, new Set(['N5']), 'down')).toBeNull()
  })
})

describe('buildPlacementSubmissions', () => {
  test('clears user_input for skipped items and preserves other fields', () => {
    const results: PlacementAttemptRecord[] = [
      {
        grammar_id: 1,
        sentence_id: 11,
        jlpt_level: 'N5',
        user_input: 'です',
        attempts: 1,
        outcome: 'correct',
        assignedStage: 5,
      },
      {
        grammar_id: 2,
        sentence_id: 22,
        jlpt_level: 'N5',
        user_input: 'stale draft',
        attempts: 0,
        outcome: 'skipped',
        assignedStage: 0,
      },
      {
        grammar_id: 3,
        sentence_id: 33,
        jlpt_level: 'N4',
        user_input: 'たら',
        attempts: 2,
        outcome: 'almost',
        assignedStage: 2,
      },
    ]

    expect(buildPlacementSubmissions(results)).toEqual([
      { grammar_id: 1, sentence_id: 11, user_input: 'です', attempts: 1 },
      { grammar_id: 2, sentence_id: 22, user_input: '', attempts: 0 },
      { grammar_id: 3, sentence_id: 33, user_input: 'たら', attempts: 2 },
    ])
  })
})
