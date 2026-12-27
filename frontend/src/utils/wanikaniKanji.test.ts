import { describe, expect, test } from 'bun:test'
import {
  INITIAL_VISIBLE_KANJI,
  buildKanjiGridView,
  formatPassedKanjiCount,
  shouldShowTokenForm,
} from './wanikaniKanji'

function makeKanji(prefix: string, count: number): string[] {
  return Array.from({ length: count }, (_, idx) => `${prefix}${idx + 1}`)
}

describe('formatPassedKanjiCount', () => {
  test('formats 0, 1, and 399 using Guru+ passed terminology', () => {
    for (const count of [0, 1, 399]) {
      const formatted = formatPassedKanjiCount(count)
      expect(formatted).toBe(`${count} kanji passed (Guru+)`)
      expect(formatted).toContain('passed (Guru+)')
      expect(formatted).not.toMatch(/mastered/i)
    }
  })
})

describe('shouldShowTokenForm', () => {
  test('matches expected truth table', () => {
    expect(shouldShowTokenForm(true, false)).toBe(false)
    expect(shouldShowTokenForm(true, true)).toBe(true)
    expect(shouldShowTokenForm(false, false)).toBe(true)
    expect(shouldShowTokenForm(false, true)).toBe(true)
  })
})

describe('buildKanjiGridView', () => {
  test('returns empty view when no kanji are present', () => {
    expect(
      buildKanjiGridView({ known_kanji_list: [], known_kanji_by_level: [] }, false),
    ).toEqual({
      groups: [],
      totalCount: 0,
      shownCount: 0,
      canToggle: false,
      isGroupedByLevel: false,
    })

    expect(buildKanjiGridView({ known_kanji_list: [] }, true)).toEqual({
      groups: [],
      totalCount: 0,
      shownCount: 0,
      canToggle: false,
      isGroupedByLevel: false,
    })
  })

  test('shows all grouped kanji without toggle when at or below default limit', () => {
    const level1 = makeKanji('一', 30)
    const level2 = makeKanji('二', 50)
    const view = buildKanjiGridView(
      {
        known_kanji_list: [...level1, ...level2],
        known_kanji_by_level: [
          { level: 1, kanji: level1 },
          { level: 2, kanji: level2 },
        ],
      },
      false,
    )

    expect(INITIAL_VISIBLE_KANJI).toBe(80)
    expect(view).toEqual({
      groups: [
        { level: 1, kanji: level1, totalInLevel: 30 },
        { level: 2, kanji: level2, totalInLevel: 50 },
      ],
      totalCount: 80,
      shownCount: 80,
      canToggle: false,
      isGroupedByLevel: true,
    })
  })

  test('truncates across levels at 80 when collapsed and preserves boundary totalInLevel', () => {
    const level1 = makeKanji('一', 30)
    const level2 = makeKanji('二', 36)
    const level3 = makeKanji('三', 32)
    const level4 = makeKanji('四', 12)
    const status = {
      known_kanji_list: [...level1, ...level2, ...level3, ...level4],
      known_kanji_by_level: [
        { level: 1, kanji: level1 },
        { level: 2, kanji: level2 },
        { level: 3, kanji: level3 },
        { level: 4, kanji: level4 },
      ],
    }

    const collapsed = buildKanjiGridView(status, false)
    expect(collapsed).toEqual({
      groups: [
        { level: 1, kanji: level1, totalInLevel: 30 },
        { level: 2, kanji: level2, totalInLevel: 36 },
        { level: 3, kanji: level3.slice(0, 14), totalInLevel: 32 },
      ],
      totalCount: 110,
      shownCount: 80,
      canToggle: true,
      isGroupedByLevel: true,
    })

    const expanded = buildKanjiGridView(status, true)
    expect(expanded).toEqual({
      groups: [
        { level: 1, kanji: level1, totalInLevel: 30 },
        { level: 2, kanji: level2, totalInLevel: 36 },
        { level: 3, kanji: level3, totalInLevel: 32 },
        { level: 4, kanji: level4, totalInLevel: 12 },
      ],
      totalCount: 110,
      shownCount: 110,
      canToggle: true,
      isGroupedByLevel: true,
    })
  })

  test('normalizes unsorted duplicate level groups and filters empty groups', () => {
    const view = buildKanjiGridView(
      {
        known_kanji_list: ['山', '川', '一', '二', '三'],
        known_kanji_by_level: [
          { level: 3, kanji: ['山'] },
          { level: 2, kanji: [] },
          { level: 1, kanji: ['一', '二'] },
          { level: 3, kanji: ['川'] },
          { level: 1, kanji: ['三'] },
          { level: 4, kanji: [] },
        ],
      },
      false,
    )

    expect(view).toEqual({
      groups: [
        { level: 1, kanji: ['一', '二', '三'], totalInLevel: 3 },
        { level: 3, kanji: ['山', '川'], totalInLevel: 2 },
      ],
      totalCount: 5,
      shownCount: 5,
      canToggle: false,
      isGroupedByLevel: true,
    })
  })

  test('falls back to known_kanji_list when known_kanji_by_level is omitted or empty', () => {
    const allKanji = makeKanji('漢', 95)

    for (const byLevel of [undefined, [], [{ level: 1, kanji: [] }]]) {
      const collapsed = buildKanjiGridView(
        { known_kanji_list: allKanji, known_kanji_by_level: byLevel },
        false,
      )
      expect(collapsed).toEqual({
        groups: [{ level: null, kanji: allKanji.slice(0, 80), totalInLevel: 95 }],
        totalCount: 95,
        shownCount: 80,
        canToggle: true,
        isGroupedByLevel: false,
      })

      const expanded = buildKanjiGridView(
        { known_kanji_list: allKanji, known_kanji_by_level: byLevel },
        true,
      )
      expect(expanded).toEqual({
        groups: [{ level: null, kanji: allKanji, totalInLevel: 95 }],
        totalCount: 95,
        shownCount: 95,
        canToggle: true,
        isGroupedByLevel: false,
      })
    }
  })

  test('clamps zero and negative collapsedLimit to 0', () => {
    const status = {
      known_kanji_list: ['一', '二', '三'],
      known_kanji_by_level: [{ level: 1, kanji: ['一', '二', '三'] }],
    }

    for (const limit of [0, -5]) {
      expect(buildKanjiGridView(status, false, limit)).toEqual({
        groups: [],
        totalCount: 3,
        shownCount: 0,
        canToggle: true,
        isGroupedByLevel: true,
      })
    }

    expect(buildKanjiGridView({ known_kanji_list: [] }, false, -5)).toEqual({
      groups: [],
      totalCount: 0,
      shownCount: 0,
      canToggle: false,
      isGroupedByLevel: false,
    })
  })
})
