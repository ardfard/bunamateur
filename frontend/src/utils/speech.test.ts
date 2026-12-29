import { afterEach, beforeEach, describe, expect, test } from 'bun:test'
import {
  MAX_SENTENCE_AUDIO_CACHE_SIZE,
  _resetSpeechStateForTest,
  playSentenceAudio,
  speakJapanese,
  stopJapaneseAudio,
} from './speech'

interface Deferred<T> {
  promise: Promise<T>
  resolve: (value: T) => void
  reject: (reason?: unknown) => void
}

function createDeferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

class MockSpeechSynthesisUtterance {
  text: string
  lang = ''
  rate = 1
  voice: SpeechSynthesisVoice | null = null

  constructor(text: string) {
    this.text = text
  }
}

class MockAudio {
  static instances: MockAudio[] = []
  static nextPlayImpl: ((audio: MockAudio) => Promise<void>) | null = null

  src: string
  playbackRate = 1
  currentTime = 0
  playCalls = 0
  pauseCalls = 0
  private listeners = new Map<string, Array<() => void>>()

  constructor(src: string) {
    this.src = src
    MockAudio.instances.push(this)
  }

  addEventListener(type: string, cb: () => void) {
    const list = this.listeners.get(type) ?? []
    list.push(cb)
    this.listeners.set(type, list)
  }

  pause() {
    this.pauseCalls += 1
  }

  play(): Promise<void> {
    this.playCalls += 1
    if (MockAudio.nextPlayImpl) {
      const impl = MockAudio.nextPlayImpl
      MockAudio.nextPlayImpl = null
      return impl(this)
    }
    return Promise.resolve()
  }
}

const originalWindowDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'window')
const originalAudioDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'Audio')
const originalFetchDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'fetch')
const originalUtteranceDescriptor = Object.getOwnPropertyDescriptor(
  globalThis,
  'SpeechSynthesisUtterance'
)
const originalCreateObjectURL = URL.createObjectURL
const originalRevokeObjectURL = URL.revokeObjectURL

function restoreGlobalProperty(name: string, descriptor: PropertyDescriptor | undefined) {
  if (descriptor) {
    Object.defineProperty(globalThis, name, descriptor)
  } else {
    delete (globalThis as Record<string, unknown>)[name]
  }
}

let spokenTexts: string[] = []
let cancelCalls = 0
let createdUrls: string[] = []
let revokedUrls: string[] = []
let urlCounter = 0

beforeEach(() => {
  spokenTexts = []
  cancelCalls = 0
  createdUrls = []
  revokedUrls = []
  urlCounter = 0
  MockAudio.instances = []
  MockAudio.nextPlayImpl = null

  const speechSynthesisMock = {
    cancel() {
      cancelCalls += 1
    },
    getVoices() {
      return [{ lang: 'ja-JP' }] as SpeechSynthesisVoice[]
    },
    speak(utter: MockSpeechSynthesisUtterance) {
      spokenTexts.push(utter.text)
    },
  }

  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    writable: true,
    value: {
      speechSynthesis: speechSynthesisMock,
    },
  })
  Object.defineProperty(globalThis, 'Audio', {
    configurable: true,
    writable: true,
    value: MockAudio,
  })
  Object.defineProperty(globalThis, 'SpeechSynthesisUtterance', {
    configurable: true,
    writable: true,
    value: MockSpeechSynthesisUtterance,
  })

  URL.createObjectURL = () => {
    urlCounter += 1
    const url = `blob:mock-audio-${urlCounter}`
    createdUrls.push(url)
    return url
  }
  URL.revokeObjectURL = (url: string) => {
    revokedUrls.push(url)
  }

  _resetSpeechStateForTest()
  spokenTexts = []
  cancelCalls = 0
  createdUrls = []
  revokedUrls = []
})

afterEach(() => {
  _resetSpeechStateForTest()
  URL.createObjectURL = originalCreateObjectURL
  URL.revokeObjectURL = originalRevokeObjectURL
  restoreGlobalProperty('window', originalWindowDescriptor)
  restoreGlobalProperty('Audio', originalAudioDescriptor)
  restoreGlobalProperty('fetch', originalFetchDescriptor)
  restoreGlobalProperty('SpeechSynthesisUtterance', originalUtteranceDescriptor)
})

function makeAudioResponse(size = 16, ok = true): Response {
  return {
    ok,
    blob: async () => new Blob([new Uint8Array(size)], { type: 'audio/mpeg' }),
  } as unknown as Response
}

describe('speech playback concurrency, AbortError handling, and blob cache', () => {
  test('aborts stale fetch without playing audio, caching, or falling back to TTS', async () => {
    const firstFetch = createDeferred<Response>()
    let fetchCount = 0

    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        fetchCount += 1
        if (fetchCount === 1) {
          return firstFetch.promise
        }
        return Promise.resolve(makeAudioResponse(24, true))
      },
    })

    const firstPlay = playSentenceAudio(101, '最初', 1.0)
    const secondPlay = playSentenceAudio(102, '次', 1.0)

    expect(await secondPlay).toBe('asset')
    expect(MockAudio.instances.length).toBe(1)
    expect(MockAudio.instances[0]?.src).toBe('blob:mock-audio-1')

    // Now the stale first fetch resolves late
    firstFetch.resolve(makeAudioResponse(24, true))
    expect(await firstPlay).toBe('aborted')

    // Stale fetch did not create a blob URL, play audio, or trigger TTS
    expect(createdUrls).toEqual(['blob:mock-audio-1'])
    expect(MockAudio.instances.length).toBe(1)
    expect(spokenTexts).toEqual([])
  })

  test('aborts stale blob resolution when stopJapaneseAudio or speakJapanese interrupts', async () => {
    const blobDeferred = createDeferred<Blob>()

    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () =>
        Promise.resolve({
          ok: true,
          blob: () => blobDeferred.promise,
        } as unknown as Response),
    })

    const pending = playSentenceAudio(201, 'テスト', 1.0)
    await Promise.resolve()

    stopJapaneseAudio()
    blobDeferred.resolve(new Blob([new Uint8Array(12)], { type: 'audio/mpeg' }))

    expect(await pending).toBe('aborted')
    expect(createdUrls).toEqual([])
    expect(MockAudio.instances.length).toBe(0)
    expect(spokenTexts).toEqual([])
  })

  test('revokes newly created object URL if invalidated right at URL creation', async () => {
    URL.createObjectURL = () => {
      urlCounter += 1
      const url = `blob:race-${urlCounter}`
      createdUrls.push(url)
      // Simulate another playback starting before caching completes
      stopJapaneseAudio()
      return url
    }

    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => Promise.resolve(makeAudioResponse(16, true)),
    })

    const outcome = await playSentenceAudio(202, '競合', 1.0)
    expect(outcome).toBe('aborted')
    expect(createdUrls).toEqual(['blob:race-1'])
    expect(revokedUrls).toEqual(['blob:race-1'])
    expect(MockAudio.instances.length).toBe(0)
    expect(spokenTexts).toEqual([])
  })

  test('AbortError from audio.play() does not poison cache as missing or trigger TTS fallback', async () => {
    let fetchCalls = 0
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        fetchCalls += 1
        return Promise.resolve(makeAudioResponse(32, true))
      },
    })

    const abortErr = Object.assign(new Error('The play() request was interrupted'), {
      name: 'AbortError',
    })
    MockAudio.nextPlayImpl = () => Promise.reject(abortErr)

    const first = await playSentenceAudio(301, '雨なのに', 1.0)
    expect(first).toBe('aborted')
    expect(spokenTexts).toEqual([])
    expect(revokedUrls).toEqual([])

    // Replaying should reuse the cached blob URL (no re-fetch, no TTS fallback)
    const second = await playSentenceAudio(301, '雨なのに', 1.0)
    expect(second).toBe('asset')
    expect(fetchCalls).toBe(1)
    expect(spokenTexts).toEqual([])
    expect(MockAudio.instances[1]?.src).toBe('blob:mock-audio-1')
  })

  test('NotAllowedError from audio.play() does not poison cache or revoke blob URL', async () => {
    let fetchCalls = 0
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        fetchCalls += 1
        return Promise.resolve(makeAudioResponse(32, true))
      },
    })

    const notAllowedErr = Object.assign(
      new Error('play() failed because the user did not interact with the document first'),
      { name: 'NotAllowedError' }
    )
    MockAudio.nextPlayImpl = () => Promise.reject(notAllowedErr)

    // Initial fetch encounters autoplay NotAllowedError
    const first = await playSentenceAudio(302, '食べながら', 1.0)
    expect(first).toBe('aborted')
    expect(spokenTexts).toEqual([])
    expect(revokedUrls).toEqual([])

    // Cached playback also handles transient NotAllowedError without poisoning cache
    MockAudio.nextPlayImpl = () => Promise.reject(notAllowedErr)
    const second = await playSentenceAudio(302, '食べながら', 1.0)
    expect(second).toBe('aborted')
    expect(fetchCalls).toBe(1)
    expect(spokenTexts).toEqual([])
    expect(revokedUrls).toEqual([])

    // Subsequent call after user gesture plays directly from cached blob URL
    const third = await playSentenceAudio(302, '食べながら', 1.0)
    expect(third).toBe('asset')
    expect(fetchCalls).toBe(1)
    expect(spokenTexts).toEqual([])
    expect(revokedUrls).toEqual([])
    expect(MockAudio.instances[2]?.src).toBe('blob:mock-audio-1')
  })

  test('genuine decode error revokes cached blob URL, marks missing, and falls back to TTS', async () => {
    let fetchCalls = 0
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        fetchCalls += 1
        return Promise.resolve(makeAudioResponse(32, true))
      },
    })

    const decodeErr = Object.assign(new Error('Unsupported audio format'), {
      name: 'NotSupportedError',
    })
    MockAudio.nextPlayImpl = () => Promise.reject(decodeErr)

    const first = await playSentenceAudio(401, '壊れた音声', 1.0)
    expect(first).toBe('speech')
    expect(spokenTexts).toEqual(['壊れた音声'])
    expect(revokedUrls).toEqual(['blob:mock-audio-1'])

    // Subsequent call uses the cached 'missing' entry directly without re-fetching
    const second = await playSentenceAudio(401, '壊れた音声', 1.0)
    expect(second).toBe('speech')
    expect(fetchCalls).toBe(1)
    expect(spokenTexts).toEqual(['壊れた音声', '壊れた音声'])
  })

  test('a 204 falls back to TTS and is remembered, so the server is asked once', async () => {
    let fetchCalls = 0
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        fetchCalls += 1
        return Promise.resolve(new Response(null, { status: 204 }))
      },
    })

    expect(await playSentenceAudio(601, '録音なし', 1.0)).toBe('speech')
    expect(await playSentenceAudio(601, '録音なし', 1.0)).toBe('speech')
    expect(fetchCalls).toBe(1)
    expect(spokenTexts).toEqual(['録音なし', '録音なし'])
    expect(createdUrls).toEqual([])
  })

  test('transient HTTP and network errors fall back to TTS without caching missing', async () => {
    let fetchCalls = 0
    const responses: Array<() => Promise<Response>> = [
      () => Promise.resolve({ ok: false, status: 502 } as unknown as Response),
      () => Promise.reject(new TypeError('Failed to fetch')),
      () => Promise.resolve({ ok: false, status: 404 } as unknown as Response),
    ]
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => {
        const next = responses[fetchCalls] ?? responses[responses.length - 1]
        fetchCalls += 1
        return next()
      },
    })

    expect(await playSentenceAudio(501, '一時', 1.0)).toBe('speech')
    expect(await playSentenceAudio(501, '一時', 1.0)).toBe('speech')
    expect(await playSentenceAudio(501, '一時', 1.0)).toBe('speech')
    // 502 and the network error were retried; the 404 is cached, so no fourth fetch.
    expect(await playSentenceAudio(501, '一時', 1.0)).toBe('speech')
    expect(fetchCalls).toBe(3)
  })

  test('bounds cache size and revokes evicted blob URLs', async () => {
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => Promise.resolve(makeAudioResponse(8, true)),
    })

    const total = MAX_SENTENCE_AUDIO_CACHE_SIZE + 3
    for (let id = 1; id <= total; id += 1) {
      const outcome = await playSentenceAudio(id, `文${id}`, 1.0)
      expect(outcome).toBe('asset')
    }

    expect(revokedUrls).toEqual([
      'blob:mock-audio-1',
      'blob:mock-audio-2',
      'blob:mock-audio-3',
    ])
  })

  test('speakJapanese cancels previous playback and increments sequence', async () => {
    const fetchDeferred = createDeferred<Response>()
    Object.defineProperty(globalThis, 'fetch', {
      configurable: true,
      writable: true,
      value: () => fetchDeferred.promise,
    })

    const pending = playSentenceAudio(501, '古い文', 1.0)
    speakJapanese('新しい文', 0.9)
    expect(spokenTexts).toEqual(['新しい文'])
    expect(cancelCalls).toBeGreaterThanOrEqual(2)

    fetchDeferred.resolve(makeAudioResponse(16, true))
    expect(await pending).toBe('aborted')
    expect(MockAudio.instances.length).toBe(0)
  })
})
