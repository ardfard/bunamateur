import { describe, expect, test } from 'bun:test'
import { getBrowserTimezone, listTimezones } from './timezone'

describe('timezone helpers', () => {
  test('reports the runtime timezone', () => {
    expect(getBrowserTimezone()).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone)
  })

  test('lists zones sorted, without duplicates, including UTC and the current value', () => {
    const zones = listTimezones(['Asia/Jakarta', 'Legacy/Zone', null])
    expect(zones).toContain('UTC')
    expect(zones).toContain('Legacy/Zone')
    expect(zones.filter((z) => z === 'Asia/Jakarta')).toHaveLength(1)
    expect(zones).toEqual([...zones].sort())
  })
})
