import { describe, expect, test } from 'bun:test'
import { getBrowserTimezone, isSameTimezone, listTimezones } from './timezone'

describe('timezone helpers', () => {
  test('reports the runtime timezone', () => {
    expect(getBrowserTimezone()).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone)
  })

  test('compares zones by canonical name and tolerates unknown ones', () => {
    expect(isSameTimezone('asia/jakarta', 'Asia/Jakarta')).toBe(true)
    expect(isSameTimezone('Asia/Jakarta', 'Asia/Tokyo')).toBe(false)
    expect(isSameTimezone('Mars/Olympus', 'Mars/Olympus')).toBe(true)
    expect(isSameTimezone('Mars/Olympus', 'UTC')).toBe(false)
  })

  test('lists zones sorted, without duplicates, including UTC and the current value', () => {
    const zones = listTimezones(['Asia/Jakarta', 'Legacy/Zone', null])
    expect(zones).toContain('UTC')
    expect(zones).toContain('Legacy/Zone')
    expect(zones.filter((z) => z === 'Asia/Jakarta')).toHaveLength(1)
    expect(zones).toEqual([...zones].sort())
  })
})
