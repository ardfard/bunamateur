import type { WaniKaniStatus } from '../types'

export const INITIAL_VISIBLE_KANJI = 80

export const PASSED_KANJI_TOOLTIP =
  'Counts active WaniKani kanji that have reached Guru I or higher (SRS stage 5+ or passed_at set), matching WaniKani’s passed definition.'

export function formatPassedKanjiCount(count: number): string {
  return `${count} kanji passed (Guru+)`
}

export function shouldShowTokenForm(connected: boolean, replacingToken: boolean): boolean {
  return !connected || replacingToken
}

export interface KanjiLevelGroupView {
  level: number | null
  kanji: string[]
  totalInLevel: number
}

export interface KanjiGridView {
  groups: KanjiLevelGroupView[]
  totalCount: number
  shownCount: number
  canToggle: boolean
  isGroupedByLevel: boolean
}

export function buildKanjiGridView(
  status: Pick<WaniKaniStatus, 'known_kanji_list' | 'known_kanji_by_level'>,
  expanded: boolean,
  collapsedLimit = INITIAL_VISIBLE_KANJI,
): KanjiGridView {
  const byLevel = new Map<number, string[]>()

  for (const group of status.known_kanji_by_level ?? []) {
    if (group.kanji.length === 0) continue
    const existing = byLevel.get(group.level)
    if (existing) {
      existing.push(...group.kanji)
    } else {
      byLevel.set(group.level, [...group.kanji])
    }
  }

  let sourceGroups: KanjiLevelGroupView[]
  let isGroupedByLevel: boolean

  if (byLevel.size > 0) {
    sourceGroups = Array.from(byLevel.entries())
      .sort(([a], [b]) => a - b)
      .map(([level, kanji]) => ({
        level,
        kanji,
        totalInLevel: kanji.length,
      }))
    isGroupedByLevel = true
  } else if (status.known_kanji_list.length > 0) {
    sourceGroups = [
      {
        level: null,
        kanji: [...status.known_kanji_list],
        totalInLevel: status.known_kanji_list.length,
      },
    ]
    isGroupedByLevel = false
  } else {
    return {
      groups: [],
      totalCount: 0,
      shownCount: 0,
      canToggle: false,
      isGroupedByLevel: false,
    }
  }

  const totalCount = sourceGroups.reduce((sum, group) => sum + group.totalInLevel, 0)
  const limit = Math.max(0, collapsedLimit)
  const canToggle = totalCount > limit

  if (expanded || !canToggle) {
    return {
      groups: sourceGroups,
      totalCount,
      shownCount: totalCount,
      canToggle,
      isGroupedByLevel,
    }
  }

  const groups: KanjiLevelGroupView[] = []
  let remaining = limit
  let shownCount = 0

  for (const group of sourceGroups) {
    if (remaining <= 0) break
    const kanji = group.kanji.slice(0, remaining)
    groups.push({
      level: group.level,
      kanji,
      totalInLevel: group.totalInLevel,
    })
    shownCount += kanji.length
    remaining -= kanji.length
  }

  return {
    groups,
    totalCount,
    shownCount,
    canToggle,
    isGroupedByLevel,
  }
}
