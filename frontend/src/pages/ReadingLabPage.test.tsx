import { describe, expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import type { ReadingPhrase } from '../types'
import { DictionaryInspector, InteractiveTokenStream } from './ReadingLabPage'

const STUDYING_PHRASE: ReadingPhrase = {
  surface: '勉強している',
  lemma: '勉強する',
  lemma_reading: 'べんきょうする',
  reading: 'べんきょうしている',
  pos: 'verb',
  glosses: ['to study'],
  jlpt: 'N5',
  ruby: '[勉強|べんきょう]している',
  wk_level: 10,
  wk_known: false,
  is_content_word: true,
  is_function_word: false,
  grammar_notes: ['ている = ongoing action or resulting state'],
}

const PARTICLE_WO: ReadingPhrase = {
  surface: 'を',
  lemma: 'を',
  reading: 'を',
  pos: 'particle',
  glosses: ['direct object marker'],
  jlpt: 'N5',
  ruby: 'を',
  wk_level: null,
  wk_known: false,
  is_content_word: false,
  is_function_word: true,
}

const READ_PHRASE: ReadingPhrase = {
  surface: '読む',
  lemma: '読む',
  reading: 'よむ',
  pos: 'verb',
  glosses: ['to read'],
  jlpt: 'N5',
  ruby: '[読|よ]む',
  wk_level: 10,
  wk_known: false,
  is_content_word: true,
  is_function_word: false,
}

const SAMPLE_PHRASES: ReadingPhrase[] = [STUDYING_PHRASE, PARTICLE_WO, READ_PHRASE]

function countButtons(html: string): number {
  return (html.match(/<button\b/g) ?? []).length
}

describe('InteractiveTokenStream', () => {
  test('renders continuous text without gaps and skips function words when tapParticles is false', () => {
    const html = renderToStaticMarkup(
      <InteractiveTokenStream
        phrases={SAMPLE_PHRASES}
        tapParticles={false}
        furiganaMode="all"
        knownKanji={new Set()}
        highlightKnown={false}
        selectedToken={null}
        onSelectToken={() => {}}
      />,
    )

    expect(html).not.toContain('mx-[1px]')
    expect(html).not.toContain('px-0.5')
    expect(countButtons(html)).toBe(2)
    expect(html).toContain('ている = ongoing action or resulting state')
    expect(html).toMatch(/<span[^>]*hover:opacity-60[^>]*>(?:<span[^>]*>)?を(?:<\/span>)?<\/span>/)
    expect(html).not.toMatch(/<button\b[^>]*>(?:<span[^>]*>)?を(?:<\/span>)?<\/button>/)
  })

  test('makes function words clickable when tapParticles is true', () => {
    const html = renderToStaticMarkup(
      <InteractiveTokenStream
        phrases={SAMPLE_PHRASES}
        tapParticles={true}
        furiganaMode="all"
        knownKanji={new Set()}
        highlightKnown={false}
        selectedToken={null}
        onSelectToken={() => {}}
      />,
    )

    expect(html).not.toContain('mx-[1px]')
    expect(html).not.toContain('px-0.5')
    expect(countButtons(html)).toBe(3)
    expect(html).toMatch(/<button\b[^>]*>(?:<span[^>]*>)?を(?:<\/span>)?<\/button>/)
  })
})

describe('DictionaryInspector', () => {
  test('renders lemma and grammar breakdown notes together in one card', () => {
    const html = renderToStaticMarkup(
      <DictionaryInspector
        token={STUDYING_PHRASE}
        isSaved={false}
        saving={false}
        onSave={() => {}}
        onClose={() => {}}
      />,
    )

    expect(html).toContain('勉強する')
    expect(html).toContain('べんきょうする')
    expect(html).toContain('ている = ongoing action or resulting state')
    expect(html).toContain('to study')
  })
})
