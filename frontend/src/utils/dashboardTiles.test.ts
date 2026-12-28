import { describe, expect, test } from 'bun:test'
import { getReviewsDueTileMeta, getStudyStreakTileMeta } from './dashboardTiles'

describe('getReviewsDueTileMeta', () => {
  test('shows all clear when no reviews are due', () => {
    expect(getReviewsDueTileMeta(0, 0, false)).toEqual({
      badge: 'All clear',
      badgeColor: 'var(--accent-matcha)',
      sub: 'No reviews waiting right now',
    })
  })

  test('mentions Vacation Mode when paused with zero due', () => {
    expect(getReviewsDueTileMeta(0, 0, true)).toEqual({
      badge: 'All clear',
      badgeColor: 'var(--accent-matcha)',
      sub: 'Paused in Vacation Mode',
    })
  })

  test('shows due count and never clear when reviews are waiting without ghosts', () => {
    const meta = getReviewsDueTileMeta(1, 0, false)
    expect(meta).toEqual({
      badge: '1 due',
      badgeColor: 'var(--accent-vermilion)',
      sub: 'No ghost reviews due',
    })
    expect(meta.badge.toLowerCase()).not.toContain('clear')
  })

  test('pluralizes ghost review counts accurately', () => {
    expect(getReviewsDueTileMeta(1, 1, false)).toEqual({
      badge: '1 due',
      badgeColor: 'var(--accent-vermilion)',
      sub: 'Includes 1 ghost',
    })
    expect(getReviewsDueTileMeta(5, 2, false)).toEqual({
      badge: '5 due',
      badgeColor: 'var(--accent-vermilion)',
      sub: 'Includes 2 ghosts',
    })
  })
})

describe('getStudyStreakTileMeta', () => {
  test('warns to study today when streak exists and today reviews are zero', () => {
    const meta = getStudyStreakTileMeta(5, 0, 20, false)
    expect(meta).toEqual({
      badge: '0 / 20 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Study before midnight to keep it',
    })
    expect(meta.badge).not.toContain('%')
  })

  test('confirms streak is safe once reviewed today even below daily goal', () => {
    const meta = getStudyStreakTileMeta(5, 6, 20, false)
    expect(meta).toEqual({
      badge: '6 / 20 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Counted for today (resets at midnight)',
    })
    expect(meta.badge).not.toContain('%')
  })

  test('celebrates daily goal completion with matcha badge and badgePop', () => {
    expect(getStudyStreakTileMeta(5, 20, 20, false)).toEqual({
      badge: '20 / 20 today',
      badgeColor: 'var(--accent-matcha)',
      badgePop: true,
      sub: 'Daily goal met (resets at midnight)',
    })
  })

  test('prompts starting a streak when streak days are zero', () => {
    expect(getStudyStreakTileMeta(0, 0, 20, false)).toEqual({
      badge: '0 / 20 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Start a review today to begin a streak (resets at midnight)',
    })
  })

  test('reflects Vacation Mode protection for active streak and zero streak', () => {
    expect(getStudyStreakTileMeta(5, 0, 20, true)).toEqual({
      badge: '0 / 20 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Streak paused while Vacation Mode is on (resuming can reset it)',
    })
    expect(getStudyStreakTileMeta(0, 0, 20, true)).toEqual({
      badge: '0 / 20 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Vacation Mode active',
    })
  })

  test('clamps non-positive daily goal to 1', () => {
    expect(getStudyStreakTileMeta(0, 0, 0, false)).toEqual({
      badge: '0 / 1 today',
      badgeColor: 'var(--accent-amber)',
      badgePop: false,
      sub: 'Start a review today to begin a streak (resets at midnight)',
    })
  })
})
