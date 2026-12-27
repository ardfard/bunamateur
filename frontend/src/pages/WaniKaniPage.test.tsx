import { describe, expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import type { WaniKaniStatus } from '../types'
import { WaniKaniPage } from './WaniKaniPage'

function makeStatus(overrides?: Partial<WaniKaniStatus>): WaniKaniStatus {
  return {
    connected: false,
    username: null,
    level: 1,
    kanji_known: 0,
    vocab_known: 0,
    wk_lessons_available: 0,
    wk_reviews_available: 0,
    smart_furigana: true,
    highlight_known_kanji: true,
    last_synced_at: null,
    known_kanji_list: [],
    known_kanji_by_level: [],
    sync_status: 'idle',
    sync_progress_pages: 0,
    sync_progress_items: 0,
    sync_message: '',
    sync_error: null,
    auto_sync_enabled: false,
    auto_sync_interval_mins: 60,
    ...overrides,
  }
}

function makeKanjiRange(startOffset: number, count: number): string[] {
  return Array.from({ length: count }, (_, i) => String.fromCodePoint(0x4e00 + startOffset + i))
}

describe('WaniKaniPage', () => {
  test('renders connected state with 100 kanji across levels collapsed to 80 and without token input', () => {
    const level1 = makeKanjiRange(0, 30)
    const level2 = makeKanjiRange(30, 35)
    const level3 = makeKanjiRange(65, 35)
    const allKanji = [...level1, ...level2, ...level3]

    const html = renderToStaticMarkup(
      <WaniKaniPage
        status={makeStatus({
          connected: true,
          username: 'alice_wk',
          level: 3,
          kanji_known: 100,
          last_synced_at: '2026-12-26T12:00:00Z',
          known_kanji_list: allKanji,
          known_kanji_by_level: [
            { level: 1, kanji: level1 },
            { level: 2, kanji: level2 },
            { level: 3, kanji: level3 },
          ],
        })}
        knownKanji={new Set(allKanji)}
        onUpdated={() => {}}
      />,
    )

    expect(html).not.toContain('<input type="password"')
    expect(html).not.toContain('Paste WaniKani Personal Access Token')
    expect(html).toContain('Connected as alice_wk')
    expect(html).toContain('Replace token')
    expect(html).toContain('100 kanji passed (Guru+)')
    expect(html).toContain('Guru I')
    expect(html).toContain('Level 1')
    expect(html).toContain('Level 2')
    expect(html).toContain('Level 3')
    expect(html).toContain('15 of 35')
    expect(html).toContain('Showing 80 of 100')
    expect(html).toContain('Show all (100)')
    expect(html).not.toMatch(/mastered/i)
  })

  test('renders disconnected state with token form and without replace token or kanji showcase', () => {
    const html = renderToStaticMarkup(
      <WaniKaniPage
        status={makeStatus({ connected: false })}
        knownKanji={new Set()}
        onUpdated={() => {}}
      />,
    )

    expect(html).toContain('<input type="password"')
    expect(html).toContain('Connect &amp; Sync')
    expect(html).not.toContain('Replace token')
    expect(html).not.toContain('Synced WaniKani Kanji')
  })

  test('renders connected state with 80 or fewer kanji without expand toggle', () => {
    const level2 = ['日', '本']
    const level3 = ['語', '学']
    const level5 = ['漢']
    const allKanji = [...level2, ...level3, ...level5]

    const html = renderToStaticMarkup(
      <WaniKaniPage
        status={makeStatus({
          connected: true,
          username: 'bob_wk',
          level: 5,
          kanji_known: 5,
          known_kanji_list: allKanji,
          known_kanji_by_level: [
            { level: 2, kanji: level2 },
            { level: 3, kanji: level3 },
            { level: 5, kanji: level5 },
          ],
        })}
        knownKanji={new Set(allKanji)}
        onUpdated={() => {}}
      />,
    )

    expect(html).toContain('Showing all 5')
    expect(html).not.toContain('Show all (')
    expect(html).toContain('Level 2')
    expect(html).toContain('Level 3')
    expect(html).toContain('Level 5')
  })
})
