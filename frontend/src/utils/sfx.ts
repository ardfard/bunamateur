export type SfxName =
  | 'tap'
  | 'pop'
  | 'correct'
  | 'wrong'
  | 'almost'
  | 'streak'
  | 'levelUp'
  | 'complete'
  | 'undo'
  | 'save'
  | 'step'

export const SFX_STORAGE_KEY = 'bunamateur-sfx'

const MASTER_GAIN = 0.24
const MIN_GAIN = 0.0001
const STOP_TAIL_SECONDS = 0.015
const GESTURE_UNLOCK_EVENTS = ['pointerdown', 'keydown'] as const
const GESTURE_LISTENER_OPTIONS: AddEventListenerOptions = {
  capture: true,
  passive: true,
}

// Warm Japanese Yo-scale / pentatonic frequencies (Hz)
const NOTE = {
  C4: 261.63,
  E4: 329.63,
  D5: 587.33,
  E5: 659.25,
  F5: 698.46,
  G5: 783.99,
  A5: 880.0,
  B5: 987.77,
  D6: 1174.66,
  E6: 1318.51,
  G6: 1567.98,
  A6: 1760.0,
  B6: 1975.53,
  D7: 2349.32,
} as const

export interface AudioParamLike {
  setValueAtTime(value: number, startTime: number): unknown
  linearRampToValueAtTime(value: number, endTime: number): unknown
  exponentialRampToValueAtTime(value: number, endTime: number): unknown
}

export interface AudioNodeLike {
  connect(destination: AudioNodeLike): unknown
}

export interface GainNodeLike extends AudioNodeLike {
  gain: AudioParamLike
}

export interface OscillatorNodeLike extends AudioNodeLike {
  type: OscillatorType
  frequency: AudioParamLike
  start(when?: number): void
  stop(when?: number): void
}

export interface BiquadFilterNodeLike extends AudioNodeLike {
  type: BiquadFilterType
  frequency: AudioParamLike
  Q: AudioParamLike
}

export interface AudioContextLike {
  state: string
  currentTime: number
  destination: AudioNodeLike
  resume(): Promise<void> | void
  createOscillator(): OscillatorNodeLike
  createGain(): GainNodeLike
  createBiquadFilter?: () => BiquadFilterNodeLike
}

export type AudioContextFactory = () => AudioContextLike | null

type SfxListener = (enabled: boolean) => void

interface ToneOptions {
  freq: number
  endFreq?: number
  type?: OscillatorType
  delay?: number
  duration: number
  attack?: number
  gain: number
  destination: AudioNodeLike
}

interface GlobalWithWebkitAudio {
  AudioContext?: new () => AudioContextLike
  webkitAudioContext?: new () => AudioContextLike
}

interface GestureTargetLike {
  addEventListener(
    type: string,
    listener: () => void,
    options?: AddEventListenerOptions
  ): void
  removeEventListener(
    type: string,
    listener: () => void,
    options?: AddEventListenerOptions
  ): void
}

let cachedEnabled: boolean | null = null
let audioCtx: AudioContextLike | null = null
let customAudioContextFactory: AudioContextFactory | null = null
let attachedGestureTarget: GestureTargetLike | null = null
const listeners = new Set<SfxListener>()

function readStoredEnabled(): boolean {
  try {
    if (typeof localStorage === 'undefined') {
      return true
    }
    const raw = localStorage.getItem(SFX_STORAGE_KEY)
    if (raw === 'off') {
      return false
    }
    if (raw === 'on') {
      return true
    }
    return true
  } catch {
    return true
  }
}

function writeStoredEnabled(enabled: boolean): void {
  try {
    if (typeof localStorage === 'undefined') {
      return
    }
    localStorage.setItem(SFX_STORAGE_KEY, enabled ? 'on' : 'off')
  } catch {
    // Ignore storage quota or restricted environment errors
  }
}

function notifyListeners(enabled: boolean): void {
  for (const listener of Array.from(listeners)) {
    try {
      listener(enabled)
    } catch {
      // Never allow one subscriber error to disrupt other subscribers
    }
  }
}

export function isSfxEnabled(): boolean {
  if (cachedEnabled === null) {
    cachedEnabled = readStoredEnabled()
  }
  return cachedEnabled
}

export function setSfxEnabled(enabled: boolean): void {
  const prev = isSfxEnabled()
  cachedEnabled = enabled
  writeStoredEnabled(enabled)
  if (prev !== enabled) {
    notifyListeners(enabled)
  }
  if (enabled) {
    unlockSfxAudio()
    if (!audioCtx || audioCtx.state === 'suspended') {
      attachGestureUnlockListeners()
    }
  }
}

export function toggleSfx(): boolean {
  const next = !isSfxEnabled()
  setSfxEnabled(next)
  return next
}

export function subscribeSfx(listener: SfxListener): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function defaultAudioContextFactory(): AudioContextLike | null {
  try {
    const scope = (
      typeof window !== 'undefined' ? window : globalThis
    ) as unknown as GlobalWithWebkitAudio
    const Ctor = scope.AudioContext ?? scope.webkitAudioContext
    if (typeof Ctor !== 'function') {
      return null
    }
    return new Ctor()
  } catch {
    return null
  }
}

function getAudioContext(): AudioContextLike | null {
  try {
    if (audioCtx && audioCtx.state !== 'closed') {
      return audioCtx
    }
    const factory = customAudioContextFactory ?? defaultAudioContextFactory
    audioCtx = factory()
    return audioCtx
  } catch {
    return null
  }
}

function detachGestureUnlockListeners(): void {
  const target = attachedGestureTarget
  if (!target) {
    return
  }
  attachedGestureTarget = null
  try {
    if (typeof target.removeEventListener === 'function') {
      for (const eventName of GESTURE_UNLOCK_EVENTS) {
        target.removeEventListener(eventName, handleGestureUnlock, GESTURE_LISTENER_OPTIONS)
      }
    }
  } catch {
    // Ignore cleanup errors in restricted environments
  }
}

function attachGestureUnlockListeners(): void {
  if (attachedGestureTarget) {
    return
  }
  try {
    if (typeof window === 'undefined' || typeof window.addEventListener !== 'function') {
      return
    }
    const target = window as unknown as GestureTargetLike
    for (const eventName of GESTURE_UNLOCK_EVENTS) {
      target.addEventListener(eventName, handleGestureUnlock, GESTURE_LISTENER_OPTIONS)
    }
    attachedGestureTarget = target
  } catch {
    // Ignore listener registration errors in restricted environments
  }
}

function resumeAudioContextIfSuspended(ctx: AudioContextLike): void {
  if (ctx.state !== 'suspended') {
    return
  }
  const maybePromise = ctx.resume()
  if (maybePromise && typeof maybePromise.then === 'function') {
    maybePromise
      .then(() => {
        if (audioCtx && audioCtx.state !== 'suspended') {
          detachGestureUnlockListeners()
        }
      })
      .catch(() => {})
  }
}

export function unlockSfxAudio(): void {
  if (!isSfxEnabled()) {
    return
  }
  try {
    const ctx = getAudioContext()
    if (!ctx) {
      return
    }
    resumeAudioContextIfSuspended(ctx)
    if (ctx.state !== 'suspended') {
      detachGestureUnlockListeners()
    }
  } catch {
    // Never let audio unlock errors disrupt UI interactions
  }
}

function handleGestureUnlock(): void {
  if (!isSfxEnabled()) {
    return
  }
  unlockSfxAudio()
  if (audioCtx) {
    detachGestureUnlockListeners()
  }
}

attachGestureUnlockListeners()

function scheduleTone(
  ctx: AudioContextLike,
  baseTime: number,
  options: ToneOptions
): void {
  const start = baseTime + (options.delay ?? 0)
  const attack = Math.min(options.attack ?? 0.007, options.duration * 0.4)
  const end = start + options.duration

  const osc = ctx.createOscillator()
  const env = ctx.createGain()

  osc.type = options.type ?? 'sine'
  osc.frequency.setValueAtTime(options.freq, start)
  if (options.endFreq !== undefined && options.endFreq !== options.freq) {
    osc.frequency.exponentialRampToValueAtTime(Math.max(1, options.endFreq), end)
  }

  env.gain.setValueAtTime(MIN_GAIN, start)
  env.gain.linearRampToValueAtTime(Math.max(MIN_GAIN, options.gain), start + attack)
  env.gain.exponentialRampToValueAtTime(MIN_GAIN, end)

  osc.connect(env)
  env.connect(options.destination)

  osc.start(start)
  osc.stop(end + STOP_TAIL_SECONDS)
}

function createLowpassTarget(
  ctx: AudioContextLike,
  now: number,
  cutoffHz: number,
  q: number,
  destination: AudioNodeLike
): AudioNodeLike {
  if (typeof ctx.createBiquadFilter !== 'function') {
    return destination
  }
  const filter = ctx.createBiquadFilter()
  filter.type = 'lowpass'
  filter.frequency.setValueAtTime(cutoffHz, now)
  filter.Q.setValueAtTime(q, now)
  filter.connect(destination)
  return filter
}

function renderCue(
  ctx: AudioContextLike,
  name: SfxName,
  now: number,
  bus: AudioNodeLike
): void {
  switch (name) {
    case 'tap': {
      // Subtle crisp wooden tick (~35ms)
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: 700,
        endFreq: 320,
        duration: 0.036,
        attack: 0.005,
        gain: 0.36,
        destination: bus,
      })
      return
    }

    case 'pop': {
      // Soft rising bubble pop (~65ms)
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: 420,
        endFreq: 720,
        duration: 0.068,
        attack: 0.007,
        gain: 0.54,
        destination: bus,
      })
      return
    }

    case 'correct': {
      // Bright, warm 2-note ascending pentatonic chime (D5 -> A5) with soft overtone
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D5,
        delay: 0,
        duration: 0.18,
        attack: 0.007,
        gain: 0.7,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D6,
        delay: 0,
        duration: 0.12,
        attack: 0.006,
        gain: 0.16,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.A5,
        delay: 0.085,
        duration: 0.26,
        attack: 0.007,
        gain: 0.8,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.A6,
        delay: 0.085,
        duration: 0.18,
        attack: 0.006,
        gain: 0.18,
        destination: bus,
      })
      return
    }

    case 'wrong': {
      // Gentle, encouraging muted wooden thud / soft descending pair (E4 -> C4)
      const filtered = createLowpassTarget(ctx, now, 760, 0.8, bus)
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: NOTE.E4,
        endFreq: 318,
        delay: 0,
        duration: 0.12,
        attack: 0.008,
        gain: 0.65,
        destination: filtered,
      })
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: NOTE.C4,
        endFreq: 252,
        delay: 0.095,
        duration: 0.18,
        attack: 0.008,
        gain: 0.6,
        destination: filtered,
      })
      return
    }

    case 'almost': {
      // Playful double-woodblock "hmm?" wobble (F5 -> E5 quick pulse)
      const filtered = createLowpassTarget(ctx, now, 1800, 1.0, bus)
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: NOTE.F5,
        endFreq: 675,
        delay: 0,
        duration: 0.085,
        attack: 0.006,
        gain: 0.56,
        destination: filtered,
      })
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: NOTE.E5,
        endFreq: 682,
        delay: 0.08,
        duration: 0.11,
        attack: 0.006,
        gain: 0.52,
        destination: filtered,
      })
      return
    }

    case 'streak': {
      // Sparkling 3-note ascending pentatonic flourish (E5 -> A5 -> D6)
      const steps: Array<{ freq: number; overtone: number; delay: number; duration: number; gain: number }> = [
        { freq: NOTE.E5, overtone: NOTE.E6, delay: 0, duration: 0.16, gain: 0.65 },
        { freq: NOTE.A5, overtone: NOTE.A6, delay: 0.07, duration: 0.19, gain: 0.72 },
        { freq: NOTE.D6, overtone: NOTE.D7, delay: 0.14, duration: 0.3, gain: 0.82 },
      ]
      for (const step of steps) {
        scheduleTone(ctx, now, {
          type: 'sine',
          freq: step.freq,
          delay: step.delay,
          duration: step.duration,
          attack: 0.006,
          gain: step.gain,
          destination: bus,
        })
        scheduleTone(ctx, now, {
          type: 'sine',
          freq: step.overtone,
          delay: step.delay,
          duration: step.duration * 0.65,
          attack: 0.005,
          gain: step.gain * 0.22,
          destination: bus,
        })
      }
      return
    }

    case 'levelUp': {
      // Joyful 4-note ascending koto/bell arpeggio (D5 -> G5 -> A5 -> D6) with shimmer
      const arpeggio: Array<{ freq: number; overtone: number; delay: number; duration: number; gain: number }> = [
        { freq: NOTE.D5, overtone: NOTE.D6, delay: 0, duration: 0.22, gain: 0.6 },
        { freq: NOTE.G5, overtone: NOTE.G6, delay: 0.075, duration: 0.24, gain: 0.64 },
        { freq: NOTE.A5, overtone: NOTE.A6, delay: 0.15, duration: 0.26, gain: 0.68 },
      ]
      for (const note of arpeggio) {
        scheduleTone(ctx, now, {
          type: 'triangle',
          freq: note.freq,
          delay: note.delay,
          duration: note.duration,
          attack: 0.006,
          gain: note.gain,
          destination: bus,
        })
        scheduleTone(ctx, now, {
          type: 'sine',
          freq: note.overtone,
          delay: note.delay,
          duration: note.duration * 0.68,
          attack: 0.005,
          gain: note.gain * 0.24,
          destination: bus,
        })
      }
      // Top D6 bell + gentle detuned shimmer
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D6,
        delay: 0.225,
        duration: 0.42,
        attack: 0.007,
        gain: 0.78,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'triangle',
        freq: NOTE.D6,
        delay: 0.225,
        duration: 0.26,
        attack: 0.006,
        gain: 0.24,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D6 * 1.003,
        delay: 0.225,
        duration: 0.44,
        attack: 0.01,
        gain: 0.22,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D7,
        delay: 0.225,
        duration: 0.26,
        attack: 0.006,
        gain: 0.14,
        destination: bus,
      })
      return
    }

    case 'complete': {
      // Celebratory Japanese pentatonic fanfare (D5 -> E5 -> A5 -> B5 -> D6 + warm resolving chord)
      const melody: Array<{ freq: number; delay: number; duration: number; gain: number }> = [
        { freq: NOTE.D5, delay: 0, duration: 0.2, gain: 0.58 },
        { freq: NOTE.E5, delay: 0.07, duration: 0.2, gain: 0.6 },
        { freq: NOTE.A5, delay: 0.14, duration: 0.22, gain: 0.64 },
        { freq: NOTE.B5, delay: 0.21, duration: 0.24, gain: 0.66 },
        { freq: NOTE.D6, delay: 0.29, duration: 0.52, gain: 0.76 },
      ]
      for (const note of melody) {
        scheduleTone(ctx, now, {
          type: 'sine',
          freq: note.freq,
          delay: note.delay,
          duration: note.duration,
          attack: 0.007,
          gain: note.gain,
          destination: bus,
        })
      }
      // Subtle top sparkle on final D6
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D7,
        delay: 0.29,
        duration: 0.36,
        attack: 0.008,
        gain: 0.16,
        destination: bus,
      })
      // Warm resolving open chord (D5 + A5 underneath D6)
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.D5,
        delay: 0.29,
        duration: 0.56,
        attack: 0.014,
        gain: 0.34,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.A5,
        delay: 0.29,
        duration: 0.54,
        attack: 0.014,
        gain: 0.28,
        destination: bus,
      })
      return
    }

    case 'undo': {
      // Soft descending reverse-sweep chime (A5 -> E5)
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.A5,
        endFreq: 830,
        delay: 0,
        duration: 0.11,
        attack: 0.008,
        gain: 0.54,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.E5,
        endFreq: 620,
        delay: 0.065,
        duration: 0.15,
        attack: 0.008,
        gain: 0.48,
        destination: bus,
      })
      return
    }

    case 'save': {
      // Crisp confirmation double-chime (G5 -> B5)
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.G5,
        delay: 0,
        duration: 0.12,
        attack: 0.006,
        gain: 0.58,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.G6,
        delay: 0,
        duration: 0.08,
        attack: 0.005,
        gain: 0.12,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.B5,
        delay: 0.075,
        duration: 0.2,
        attack: 0.006,
        gain: 0.66,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.B6,
        delay: 0.075,
        duration: 0.14,
        attack: 0.005,
        gain: 0.14,
        destination: bus,
      })
      return
    }

    case 'step': {
      // Gentle upward page-turn chime (E5 -> G5)
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.E5,
        delay: 0,
        duration: 0.1,
        attack: 0.008,
        gain: 0.45,
        destination: bus,
      })
      scheduleTone(ctx, now, {
        type: 'sine',
        freq: NOTE.G5,
        delay: 0.06,
        duration: 0.16,
        attack: 0.008,
        gain: 0.52,
        destination: bus,
      })
      return
    }
  }
}

export function playSfx(name: SfxName): void {
  if (!isSfxEnabled()) {
    return
  }

  try {
    const ctx = getAudioContext()
    if (!ctx) {
      return
    }

    resumeAudioContextIfSuspended(ctx)
    if (ctx.state !== 'suspended') {
      detachGestureUnlockListeners()
    }

    const now = ctx.currentTime
    const bus = ctx.createGain()
    bus.gain.setValueAtTime(MASTER_GAIN, now)
    bus.connect(ctx.destination)

    renderCue(ctx, name, now, bus)
  } catch {
    // Never let audio synthesis errors disrupt UI interactions
  }
}

export function _setAudioContextFactoryForTest(factory: AudioContextFactory | null): void {
  customAudioContextFactory = factory
  audioCtx = null
}

export function _resetSfxStateForTest(): void {
  detachGestureUnlockListeners()
  cachedEnabled = null
  audioCtx = null
  customAudioContextFactory = null
  listeners.clear()
  attachGestureUnlockListeners()
}
