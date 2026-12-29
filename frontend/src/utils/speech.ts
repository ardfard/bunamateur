import { stripRuby } from './furigana'

export const MAX_SENTENCE_AUDIO_CACHE_SIZE = 100

let activeAudio: HTMLAudioElement | null = null
let playbackSeq = 0
const sentenceAudioCache = new Map<number, 'missing' | string>()

function revokeBlobUrl(url: string | undefined) {
  if (
    url &&
    url.startsWith('blob:') &&
    typeof URL !== 'undefined' &&
    typeof URL.revokeObjectURL === 'function'
  ) {
    try {
      URL.revokeObjectURL(url)
    } catch {
      // ignore revocation errors
    }
  }
}

function setCachedSentenceAudio(sentenceId: number, value: 'missing' | string) {
  const existing = sentenceAudioCache.get(sentenceId)
  if (existing && existing !== value) {
    revokeBlobUrl(existing)
  }
  if (sentenceAudioCache.has(sentenceId)) {
    sentenceAudioCache.delete(sentenceId)
  }
  sentenceAudioCache.set(sentenceId, value)

  while (sentenceAudioCache.size > MAX_SENTENCE_AUDIO_CACHE_SIZE) {
    const oldestKey = sentenceAudioCache.keys().next().value
    if (oldestKey === undefined) break
    const oldestValue = sentenceAudioCache.get(oldestKey)
    sentenceAudioCache.delete(oldestKey)
    revokeBlobUrl(oldestValue)
  }
}

function isAbortError(err: unknown): boolean {
  if (!err || typeof err !== 'object') {
    return false
  }
  return (err as { name?: unknown }).name === 'AbortError'
}

function isNotAllowedError(err: unknown): boolean {
  if (!err || typeof err !== 'object') {
    return false
  }
  return (err as { name?: unknown }).name === 'NotAllowedError'
}

export function stopJapaneseAudio() {
  playbackSeq += 1
  if (activeAudio) {
    try {
      activeAudio.pause()
      activeAudio.currentTime = 0
    } catch {
      // ignore cleanup errors
    }
    activeAudio = null
  }
  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    try {
      window.speechSynthesis.cancel()
    } catch {
      // ignore speech synthesis cancellation errors
    }
  }
}

export function speakJapanese(textWithOptionalRuby: string, rate = 0.95) {
  stopJapaneseAudio()
  if (typeof window === 'undefined' || !('speechSynthesis' in window)) {
    return
  }
  const clean = stripRuby(textWithOptionalRuby)
  const utter = new SpeechSynthesisUtterance(clean)
  utter.lang = 'ja-JP'
  utter.rate = rate

  const voices = window.speechSynthesis.getVoices()
  const jpVoice = voices.find((v) => v.lang.toLowerCase().startsWith('ja'))
  if (jpVoice) {
    utter.voice = jpVoice
  }
  window.speechSynthesis.speak(utter)
}

async function playAudioUrl(url: string, rate: number, seq: number): Promise<boolean> {
  if (seq !== playbackSeq) {
    return false
  }
  const audio = new Audio(url)
  audio.playbackRate = rate
  activeAudio = audio
  audio.addEventListener(
    'ended',
    () => {
      if (activeAudio === audio) {
        activeAudio = null
      }
    },
    { once: true }
  )
  try {
    await audio.play()
  } catch (err) {
    if (activeAudio === audio) {
      activeAudio = null
    }
    if (seq !== playbackSeq || isAbortError(err) || isNotAllowedError(err)) {
      return false
    }
    throw err
  }
  if (seq !== playbackSeq) {
    try {
      audio.pause()
      audio.currentTime = 0
    } catch {
      // ignore cleanup errors
    }
    if (activeAudio === audio) {
      activeAudio = null
    }
    return false
  }
  return true
}

export async function playSentenceAudio(
  sentenceId: number,
  fallbackText: string,
  rate = 1.0
): Promise<'asset' | 'speech' | 'aborted'> {
  stopJapaneseAudio()
  const seq = playbackSeq

  if (typeof window === 'undefined' || typeof Audio === 'undefined') {
    speakJapanese(fallbackText, rate)
    return 'speech'
  }

  const cached = sentenceAudioCache.get(sentenceId)
  if (cached !== undefined) {
    sentenceAudioCache.delete(sentenceId)
    sentenceAudioCache.set(sentenceId, cached)
  }

  if (cached === 'missing') {
    speakJapanese(fallbackText, rate)
    return 'speech'
  }

  if (cached) {
    try {
      const played = await playAudioUrl(cached, rate, seq)
      return played ? 'asset' : 'aborted'
    } catch (err) {
      if (seq !== playbackSeq || isAbortError(err) || isNotAllowedError(err)) {
        return 'aborted'
      }
      setCachedSentenceAudio(sentenceId, 'missing')
      speakJapanese(fallbackText, rate)
      return 'speech'
    }
  }

  let createdObjectUrl: string | null = null
  // Set once the server has answered. A network failure before then is transient and is not
  // cached, so the next attempt retries the server.
  let responded = false
  try {
    const res = await fetch(`/api/audio/sentence/${sentenceId}`, {
      credentials: 'include',
    })
    responded = true
    if (seq !== playbackSeq) {
      return 'aborted'
    }
    if (!res.ok || res.status === 204) {
      // 204 means the sentence has no recording and 404 that it doesn't exist; 429/5xx are transient.
      if (res.status === 204 || res.status === 404) {
        setCachedSentenceAudio(sentenceId, 'missing')
      }
      speakJapanese(fallbackText, rate)
      return 'speech'
    }

    const blob = await res.blob()
    if (seq !== playbackSeq) {
      return 'aborted'
    }
    if (blob.size === 0) {
      setCachedSentenceAudio(sentenceId, 'missing')
      speakJapanese(fallbackText, rate)
      return 'speech'
    }

    createdObjectUrl = URL.createObjectURL(blob)
    if (seq !== playbackSeq) {
      revokeBlobUrl(createdObjectUrl)
      createdObjectUrl = null
      return 'aborted'
    }

    setCachedSentenceAudio(sentenceId, createdObjectUrl)
    const objectUrl = createdObjectUrl
    createdObjectUrl = null

    const played = await playAudioUrl(objectUrl, rate, seq)
    return played ? 'asset' : 'aborted'
  } catch (err) {
    if (createdObjectUrl) {
      revokeBlobUrl(createdObjectUrl)
      createdObjectUrl = null
    }
    if (seq !== playbackSeq || isAbortError(err) || isNotAllowedError(err)) {
      return 'aborted'
    }
    if (responded) {
      // Decode/playback failure of a delivered file: remember it as unusable.
      setCachedSentenceAudio(sentenceId, 'missing')
    }
    speakJapanese(fallbackText, rate)
    return 'speech'
  }
}

export function _resetSpeechStateForTest() {
  stopJapaneseAudio()
  for (const value of sentenceAudioCache.values()) {
    revokeBlobUrl(value)
  }
  sentenceAudioCache.clear()
  playbackSeq = 0
}
