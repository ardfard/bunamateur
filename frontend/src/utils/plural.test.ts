import { describe, expect, test } from 'bun:test'
import { plural } from './plural'

describe('plural', () => {
  test('uses default -s suffix for non-1 counts', () => {
    expect(plural(0, 'item')).toBe('0 items')
    expect(plural(1, 'item')).toBe('1 item')
    expect(plural(2, 'item')).toBe('2 items')
    expect(plural(10, 'item')).toBe('10 items')

    expect(plural(0, 'review')).toBe('0 reviews')
    expect(plural(1, 'review')).toBe('1 review')
    expect(plural(2, 'review')).toBe('2 reviews')
    expect(plural(10, 'review')).toBe('10 reviews')

    expect(plural(0, 'ghost')).toBe('0 ghosts')
    expect(plural(1, 'ghost')).toBe('1 ghost')
    expect(plural(2, 'ghost')).toBe('2 ghosts')
    expect(plural(10, 'ghost')).toBe('10 ghosts')
  })

  test('uses explicit irregular plural form when provided', () => {
    expect(plural(0, 'leech', 'leeches')).toBe('0 leeches')
    expect(plural(1, 'leech', 'leeches')).toBe('1 leech')
    expect(plural(2, 'leech', 'leeches')).toBe('2 leeches')
    expect(plural(10, 'leech', 'leeches')).toBe('10 leeches')
  })
})
