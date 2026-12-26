import { describe, expect, test } from 'bun:test'
import { formatDashboardLeechSub, formatTopLeechesBadge } from './leech'

describe('formatDashboardLeechSub', () => {
  test('returns zero-leech message only for 0', () => {
    expect(formatDashboardLeechSub(0)).toBe('Zero leeches — solid retention!')
    expect(formatDashboardLeechSub(1)).not.toContain('Zero leeches')
    expect(formatDashboardLeechSub(2)).not.toContain('Zero leeches')
    expect(formatDashboardLeechSub(10)).not.toContain('Zero leeches')
  })

  test('uses singular for 1 leech and plural for multiple leeches', () => {
    expect(formatDashboardLeechSub(1)).toBe('1 leech flagged for extra drill')
    expect(formatDashboardLeechSub(2)).toBe('2 leeches flagged for extra drill')
    expect(formatDashboardLeechSub(10)).toBe('10 leeches flagged for extra drill')
  })
})

describe('formatTopLeechesBadge', () => {
  test('returns null when nothing is shown', () => {
    expect(formatTopLeechesBadge(0, 0)).toBeNull()
    expect(formatTopLeechesBadge(0, undefined)).toBeNull()
  })

  test('formats shown count when total matches or is omitted', () => {
    expect(formatTopLeechesBadge(1, 1)).toBe('1 flagged')
    expect(formatTopLeechesBadge(3, 3)).toBe('3 flagged')
    expect(formatTopLeechesBadge(4, undefined)).toBe('4 flagged')
  })

  test('formats truncated top-N count when total exceeds shown', () => {
    expect(formatTopLeechesBadge(6, 10)).toBe('Top 6 of 10')
  })
})
