import { afterEach, beforeEach, describe, expect, test } from 'bun:test'
import {
  SFX_STORAGE_KEY,
  _resetSfxStateForTest,
  _setAudioContextFactoryForTest,
  isSfxEnabled,
  playSfx,
  setSfxEnabled,
  subscribeSfx,
  toggleSfx,
  unlockSfxAudio,
  type AudioContextLike,
  type AudioNodeLike,
  type AudioParamLike,
  type BiquadFilterNodeLike,
  type GainNodeLike,
  type OscillatorNodeLike,
  type SfxName,
} from './sfx'

const ALL_SFX_NAMES: readonly SfxName[] = [
  'tap',
  'pop',
  'correct',
  'wrong',
  'almost',
  'streak',
  'levelUp',
  'complete',
  'undo',
  'save',
  'step',
]

interface ParamCall {
  method: 'setValueAtTime' | 'linearRampToValueAtTime' | 'exponentialRampToValueAtTime'
  value: number
  time: number
}

class MockAudioParam implements AudioParamLike {
  calls: ParamCall[] = []

  setValueAtTime(value: number, startTime: number) {
    this.calls.push({ method: 'setValueAtTime', value, time: startTime })
    return this
  }

  linearRampToValueAtTime(value: number, endTime: number) {
    this.calls.push({ method: 'linearRampToValueAtTime', value, time: endTime })
    return this
  }

  exponentialRampToValueAtTime(value: number, endTime: number) {
    this.calls.push({ method: 'exponentialRampToValueAtTime', value, time: endTime })
    return this
  }
}

class MockGainNode implements GainNodeLike {
  gain = new MockAudioParam()
  connections: AudioNodeLike[] = []

  connect(destination: AudioNodeLike) {
    this.connections.push(destination)
    return destination
  }
}

class MockOscillatorNode implements OscillatorNodeLike {
  type: OscillatorType = 'sine'
  frequency = new MockAudioParam()
  connections: AudioNodeLike[] = []
  startedAt: number | null = null
  stoppedAt: number | null = null

  connect(destination: AudioNodeLike) {
    this.connections.push(destination)
    return destination
  }

  start(when = 0) {
    this.startedAt = when
  }

  stop(when = 0) {
    this.stoppedAt = when
  }
}

class MockBiquadFilterNode implements BiquadFilterNodeLike {
  type: BiquadFilterType = 'lowpass'
  frequency = new MockAudioParam()
  Q = new MockAudioParam()
  connections: AudioNodeLike[] = []

  connect(destination: AudioNodeLike) {
    this.connections.push(destination)
    return destination
  }
}

class MockAudioContext implements AudioContextLike {
  state: string
  currentTime = 1.5
  destination: AudioNodeLike = { connect: () => {} }
  oscillators: MockOscillatorNode[] = []
  gains: MockGainNode[] = []
  filters: MockBiquadFilterNode[] = []
  resumeCount = 0
  private rejectResume: boolean

  constructor(options?: { state?: string; rejectResume?: boolean }) {
    this.state = options?.state ?? 'running'
    this.rejectResume = options?.rejectResume ?? false
  }

  resume(): Promise<void> {
    this.resumeCount += 1
    if (this.rejectResume) {
      return Promise.reject(new Error('Autoplay blocked'))
    }
    this.state = 'running'
    return Promise.resolve()
  }

  createOscillator(): OscillatorNodeLike {
    const osc = new MockOscillatorNode()
    this.oscillators.push(osc)
    return osc
  }

  createGain(): GainNodeLike {
    const gain = new MockGainNode()
    this.gains.push(gain)
    return gain
  }

  createBiquadFilter(): BiquadFilterNodeLike {
    const filter = new MockBiquadFilterNode()
    this.filters.push(filter)
    return filter
  }
}

class MemoryStorage {
  private store = new Map<string, string>()

  getItem(key: string): string | null {
    return this.store.has(key) ? (this.store.get(key) ?? null) : null
  }

  setItem(key: string, value: string): void {
    this.store.set(key, String(value))
  }

  removeItem(key: string): void {
    this.store.delete(key)
  }

  clear(): void {
    this.store.clear()
  }
}

class MockWindow {
  listeners = new Map<
    string,
    Array<{ listener: () => void; options?: AddEventListenerOptions }>
  >()

  addEventListener(
    type: string,
    listener: () => void,
    options?: AddEventListenerOptions
  ): void {
    const list = this.listeners.get(type) ?? []
    list.push({ listener, options })
    this.listeners.set(type, list)
  }

  removeEventListener(
    type: string,
    listener: () => void,
    options?: AddEventListenerOptions
  ): void {
    const list = this.listeners.get(type)
    if (!list) {
      return
    }
    const next = list.filter(
      (entry) =>
        entry.listener !== listener ||
        Boolean(entry.options?.capture) !== Boolean(options?.capture)
    )
    if (next.length === 0) {
      this.listeners.delete(type)
    } else {
      this.listeners.set(type, next)
    }
  }

  dispatch(type: string): void {
    const list = [...(this.listeners.get(type) ?? [])]
    for (const entry of list) {
      entry.listener()
    }
  }

  listenerCount(type: string): number {
    return this.listeners.get(type)?.length ?? 0
  }
}

const originalLocalStorageDescriptor = Object.getOwnPropertyDescriptor(
  globalThis,
  'localStorage'
)
const originalWindowDescriptor = Object.getOwnPropertyDescriptor(
  globalThis,
  'window'
)
const originalAudioContextDescriptor = Object.getOwnPropertyDescriptor(
  globalThis,
  'AudioContext'
)
const originalWebkitAudioContextDescriptor = Object.getOwnPropertyDescriptor(
  globalThis,
  'webkitAudioContext'
)

function installLocalStorage(storage: unknown) {
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    writable: true,
    value: storage,
  })
}

function installWindow(win: unknown) {
  Object.defineProperty(globalThis, 'window', {
    configurable: true,
    writable: true,
    value: win,
  })
}

function restoreGlobalProperty(
  name: string,
  descriptor: PropertyDescriptor | undefined
) {
  if (descriptor) {
    Object.defineProperty(globalThis, name, descriptor)
  } else {
    delete (globalThis as Record<string, unknown>)[name]
  }
}

let memoryStorage: MemoryStorage

beforeEach(() => {
  _resetSfxStateForTest()
  memoryStorage = new MemoryStorage()
  installLocalStorage(memoryStorage)
})

afterEach(() => {
  restoreGlobalProperty('window', originalWindowDescriptor)
  _resetSfxStateForTest()
  restoreGlobalProperty('localStorage', originalLocalStorageDescriptor)
  restoreGlobalProperty('AudioContext', originalAudioContextDescriptor)
  restoreGlobalProperty('webkitAudioContext', originalWebkitAudioContextDescriptor)
})

describe('SFX state and localStorage persistence', () => {
  test('defaults to enabled when localStorage has no entry', () => {
    expect(isSfxEnabled()).toBe(true)
    expect(memoryStorage.getItem(SFX_STORAGE_KEY)).toBeNull()
  })

  test('reads persisted off/on values from localStorage', () => {
    memoryStorage.setItem(SFX_STORAGE_KEY, 'off')
    expect(isSfxEnabled()).toBe(false)

    _resetSfxStateForTest()
    memoryStorage.setItem(SFX_STORAGE_KEY, 'on')
    expect(isSfxEnabled()).toBe(true)
  })

  test('setSfxEnabled and toggleSfx update state and persist on/off', () => {
    setSfxEnabled(false)
    expect(isSfxEnabled()).toBe(false)
    expect(memoryStorage.getItem(SFX_STORAGE_KEY)).toBe('off')

    const toggledOn = toggleSfx()
    expect(toggledOn).toBe(true)
    expect(isSfxEnabled()).toBe(true)
    expect(memoryStorage.getItem(SFX_STORAGE_KEY)).toBe('on')

    const toggledOff = toggleSfx()
    expect(toggledOff).toBe(false)
    expect(isSfxEnabled()).toBe(false)
    expect(memoryStorage.getItem(SFX_STORAGE_KEY)).toBe('off')
  })

  test('handles missing or throwing localStorage safely', () => {
    installLocalStorage({
      getItem() {
        throw new Error('SecurityError')
      },
      setItem() {
        throw new Error('QuotaExceededError')
      },
    })

    expect(() => isSfxEnabled()).not.toThrow()
    expect(isSfxEnabled()).toBe(true)
    expect(() => setSfxEnabled(false)).not.toThrow()
    expect(isSfxEnabled()).toBe(false)
    expect(() => toggleSfx()).not.toThrow()
    expect(isSfxEnabled()).toBe(true)
  })
})

describe('subscribeSfx', () => {
  test('notifies subscribers on state changes and supports unsubscribe', () => {
    const eventsA: boolean[] = []
    const eventsB: boolean[] = []

    const unsubA = subscribeSfx((enabled) => eventsA.push(enabled))
    const unsubB = subscribeSfx((enabled) => eventsB.push(enabled))

    // Setting to same value (already true) should not notify
    setSfxEnabled(true)
    expect(eventsA).toEqual([])
    expect(eventsB).toEqual([])

    setSfxEnabled(false)
    expect(eventsA).toEqual([false])
    expect(eventsB).toEqual([false])

    unsubA()

    toggleSfx()
    expect(eventsA).toEqual([false])
    expect(eventsB).toEqual([false, true])

    unsubB()

    toggleSfx()
    expect(eventsB).toEqual([false, true])
  })

  test('isolates throwing subscribers so others still receive updates', () => {
    const received: boolean[] = []
    subscribeSfx(() => {
      throw new Error('listener failure')
    })
    subscribeSfx((enabled) => received.push(enabled))

    expect(() => setSfxEnabled(false)).not.toThrow()
    expect(received).toEqual([false])
  })
})

describe('playSfx safety, lazy creation, and AudioContext lifecycle', () => {
  test('does not create AudioContext or play sound when muted', () => {
    let factoryCalls = 0
    const mockCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => {
      factoryCalls += 1
      return mockCtx
    })

    setSfxEnabled(false)
    playSfx('correct')
    playSfx('tap')

    expect(factoryCalls).toBe(0)
    expect(mockCtx.oscillators.length).toBe(0)
    expect(mockCtx.gains.length).toBe(0)
  })

  test('no-ops safely when AudioContext is unavailable or factory throws', () => {
    delete (globalThis as Record<string, unknown>).AudioContext
    delete (globalThis as Record<string, unknown>).webkitAudioContext

    expect(() => playSfx('tap')).not.toThrow()

    _setAudioContextFactoryForTest(() => null)
    expect(() => playSfx('correct')).not.toThrow()

    _setAudioContextFactoryForTest(() => {
      throw new Error('AudioContext blocked')
    })
    expect(() => playSfx('complete')).not.toThrow()
  })

  test('lazily creates AudioContext once, reuses it, and recreates if closed', () => {
    let created: MockAudioContext[] = []
    _setAudioContextFactoryForTest(() => {
      const ctx = new MockAudioContext()
      created.push(ctx)
      return ctx
    })

    expect(created.length).toBe(0)

    playSfx('tap')
    playSfx('pop')
    expect(created.length).toBe(1)
    expect(created[0].oscillators.length).toBe(2)

    created[0].state = 'closed'
    playSfx('step')
    expect(created.length).toBe(2)
    expect(created[1].oscillators.length).toBe(2)
  })

  test('falls back to webkitAudioContext when AudioContext is absent', () => {
    let instances = 0
    class FakeWebkitAudioContext extends MockAudioContext {
      constructor() {
        super()
        instances += 1
      }
    }

    delete (globalThis as Record<string, unknown>).AudioContext
    Object.defineProperty(globalThis, 'webkitAudioContext', {
      configurable: true,
      writable: true,
      value: FakeWebkitAudioContext,
    })

    playSfx('tap')
    expect(instances).toBe(1)
  })

  test('resumes suspended AudioContext and swallows rejected resume promises', async () => {
    const suspendedCtx = new MockAudioContext({ state: 'suspended' })
    _setAudioContextFactoryForTest(() => suspendedCtx)

    playSfx('correct')
    expect(suspendedCtx.resumeCount).toBe(1)
    expect(suspendedCtx.state).toBe('running')

    // Subsequent call when running should not resume again
    playSfx('tap')
    expect(suspendedCtx.resumeCount).toBe(1)

    // Rejected resume promise should be caught safely
    const blockedCtx = new MockAudioContext({ state: 'suspended', rejectResume: true })
    _setAudioContextFactoryForTest(() => blockedCtx)
    expect(() => playSfx('pop')).not.toThrow()
    expect(blockedCtx.resumeCount).toBe(1)
    await Promise.resolve()
  })

  test('degrades cleanly when AudioContext lacks createBiquadFilter', () => {
    const mockCtx = new MockAudioContext()
    const minimalCtx: AudioContextLike = {
      state: 'running',
      currentTime: 0,
      destination: mockCtx.destination,
      resume: () => Promise.resolve(),
      createOscillator: () => mockCtx.createOscillator(),
      createGain: () => mockCtx.createGain(),
    }
    _setAudioContextFactoryForTest(() => minimalCtx)

    expect(() => playSfx('wrong')).not.toThrow()
    expect(() => playSfx('almost')).not.toThrow()
    expect(mockCtx.oscillators.length).toBe(4)
  })
})

describe('synthesized cues for every SfxName', () => {
  for (const name of ALL_SFX_NAMES) {
    test(`plays "${name}" with valid oscillator/gain graph and safe envelopes`, () => {
      const ctx = new MockAudioContext()
      _setAudioContextFactoryForTest(() => ctx)

      playSfx(name)

      // Master bus + at least one note envelope
      expect(ctx.gains.length).toBeGreaterThanOrEqual(2)
      expect(ctx.oscillators.length).toBeGreaterThanOrEqual(1)

      const masterBus = ctx.gains[0]
      expect(masterBus.connections).toContain(ctx.destination)
      expect(masterBus.gain.calls[0]).toEqual({
        method: 'setValueAtTime',
        value: 0.24,
        time: ctx.currentTime,
      })

      for (const osc of ctx.oscillators) {
        expect(osc.connections.length).toBe(1)
        expect(osc.startedAt).not.toBeNull()
        expect(osc.stoppedAt).not.toBeNull()
        expect(osc.stoppedAt!).toBeGreaterThan(osc.startedAt!)
        expect(osc.frequency.calls.length).toBeGreaterThanOrEqual(1)

        // All exponential frequency ramps must target positive frequencies
        for (const call of osc.frequency.calls) {
          expect(call.value).toBeGreaterThan(0)
        }
      }

      // Every note envelope must connect downstream and keep exponential targets > 0
      const noteEnvelopes = ctx.gains.slice(1)
      expect(noteEnvelopes.length).toBe(ctx.oscillators.length)
      for (const env of noteEnvelopes) {
        expect(env.connections.length).toBe(1)
        const expCalls = env.gain.calls.filter(
          (c) => c.method === 'exponentialRampToValueAtTime'
        )
        expect(expCalls.length).toBeGreaterThanOrEqual(1)
        for (const call of expCalls) {
          expect(call.value).toBeGreaterThan(0)
        }
      }
    })
  }

  test('verifies distinct musical characteristics of key cues', () => {
    // tap: short downward pitch drop (700 -> 320)
    const tapCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => tapCtx)
    playSfx('tap')
    expect(tapCtx.oscillators.length).toBe(1)
    expect(tapCtx.oscillators[0].frequency.calls[0]?.value).toBe(700)
    expect(tapCtx.oscillators[0].frequency.calls[1]?.value).toBe(320)

    // pop: rising sine sweep (420 -> 720)
    const popCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => popCtx)
    playSfx('pop')
    expect(popCtx.oscillators.length).toBe(1)
    expect(popCtx.oscillators[0].type).toBe('sine')
    expect(popCtx.oscillators[0].frequency.calls[0]?.value).toBe(420)
    expect(popCtx.oscillators[0].frequency.calls[1]?.value).toBe(720)

    // wrong: lowpass-filtered descending triangle pair (E4 -> C4)
    const wrongCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => wrongCtx)
    playSfx('wrong')
    expect(wrongCtx.filters.length).toBe(1)
    expect(wrongCtx.filters[0].type).toBe('lowpass')
    expect(wrongCtx.filters[0].connections).toContain(wrongCtx.gains[0])
    expect(wrongCtx.oscillators.length).toBe(2)
    expect(wrongCtx.oscillators[0].type).toBe('triangle')
    expect(wrongCtx.oscillators[0].frequency.calls[0]?.value).toBe(329.63)
    expect(wrongCtx.oscillators[1].frequency.calls[0]?.value).toBe(261.63)

    // correct: ascending D5 -> A5 with harmonic overtones
    const correctCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => correctCtx)
    playSfx('correct')
    const correctFreqs = correctCtx.oscillators.map((o) => o.frequency.calls[0]?.value)
    expect(correctFreqs).toContain(587.33)
    expect(correctFreqs).toContain(880)

    // complete: 5-note pentatonic fanfare + resolving chord
    const completeCtx = new MockAudioContext()
    _setAudioContextFactoryForTest(() => completeCtx)
    playSfx('complete')
    expect(completeCtx.oscillators.length).toBeGreaterThanOrEqual(7)
    const completeFreqs = completeCtx.oscillators.map((o) => o.frequency.calls[0]?.value)
    expect(completeFreqs).toContain(587.33)
    expect(completeFreqs).toContain(659.25)
    expect(completeFreqs).toContain(880)
    expect(completeFreqs).toContain(987.77)
    expect(completeFreqs).toContain(1174.66)
  })
})

describe('gesture unlock and unlockSfxAudio', () => {
  test('pointerdown unlocks and resumes AudioContext when enabled and removes listeners', () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)
    expect(mockWin.listeners.get('pointerdown')?.[0]?.options).toEqual({
      capture: true,
      passive: true,
    })
    expect(mockWin.listeners.get('keydown')?.[0]?.options).toEqual({
      capture: true,
      passive: true,
    })

    let factoryCalls = 0
    const mockCtx = new MockAudioContext({ state: 'suspended' })
    _setAudioContextFactoryForTest(() => {
      factoryCalls += 1
      return mockCtx
    })

    // AudioContext is not created until a gesture occurs
    expect(factoryCalls).toBe(0)

    mockWin.dispatch('pointerdown')

    expect(factoryCalls).toBe(1)
    expect(mockCtx.resumeCount).toBe(1)
    expect(mockCtx.state).toBe('running')
    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)

    // Subsequent gestures have zero overhead
    mockWin.dispatch('pointerdown')
    mockWin.dispatch('keydown')
    expect(factoryCalls).toBe(1)
    expect(mockCtx.resumeCount).toBe(1)
  })

  test('keydown unlocks and resumes AudioContext when enabled and removes listeners', () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    const mockCtx = new MockAudioContext({ state: 'suspended' })
    _setAudioContextFactoryForTest(() => mockCtx)

    mockWin.dispatch('keydown')

    expect(mockCtx.resumeCount).toBe(1)
    expect(mockCtx.state).toBe('running')
    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)
  })

  test('gesture events do not create AudioContext when SFX is muted', () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    let factoryCalls = 0
    const mockCtx = new MockAudioContext({ state: 'suspended' })
    _setAudioContextFactoryForTest(() => {
      factoryCalls += 1
      return mockCtx
    })

    setSfxEnabled(false)
    mockWin.dispatch('pointerdown')
    mockWin.dispatch('keydown')
    unlockSfxAudio()

    expect(factoryCalls).toBe(0)
    expect(mockCtx.resumeCount).toBe(0)
    // Listeners remain armed so future re-enable + gesture can unlock
    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)
  })

  test('enabling SFX via setSfxEnabled(true) unlocks immediately and detaches listeners', () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    setSfxEnabled(false)

    let factoryCalls = 0
    const mockCtx = new MockAudioContext({ state: 'suspended' })
    _setAudioContextFactoryForTest(() => {
      factoryCalls += 1
      return mockCtx
    })

    setSfxEnabled(true)

    expect(factoryCalls).toBe(1)
    expect(mockCtx.resumeCount).toBe(1)
    expect(mockCtx.state).toBe('running')
    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)
  })

  test('setSfxEnabled(true) keeps gesture listeners armed if AudioContext stays suspended', async () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    setSfxEnabled(false)

    let blockFirstResume = true
    const mockCtx = new MockAudioContext({ state: 'suspended' })
    const originalResume = mockCtx.resume.bind(mockCtx)
    mockCtx.resume = () => {
      if (blockFirstResume) {
        blockFirstResume = false
        mockCtx.resumeCount += 1
        return Promise.reject(new Error('Not inside user gesture'))
      }
      return originalResume()
    }
    _setAudioContextFactoryForTest(() => mockCtx)

    setSfxEnabled(true)
    await Promise.resolve()

    expect(mockCtx.resumeCount).toBe(1)
    expect(mockCtx.state).toBe('suspended')
    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)

    // Next real gesture unlocks and removes listeners
    mockWin.dispatch('pointerdown')
    expect(mockCtx.resumeCount).toBe(2)
    expect(mockCtx.state).toBe('running')
    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)
  })

  test('keeps gesture listeners attached when a gesture leaves AudioContext suspended', async () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    let attempt = 0
    let resolvePendingResume: (() => void) | null = null
    const mockCtx = new MockAudioContext({ state: 'suspended' })
    const originalResume = mockCtx.resume.bind(mockCtx)
    mockCtx.resume = () => {
      attempt += 1
      mockCtx.resumeCount += 1
      if (attempt === 1) {
        return Promise.reject(new Error('Autoplay still blocked'))
      }
      if (attempt === 2) {
        return new Promise<void>((resolve) => {
          resolvePendingResume = () => {
            mockCtx.state = 'running'
            resolve()
          }
        })
      }
      return originalResume()
    }
    _setAudioContextFactoryForTest(() => mockCtx)

    // First gesture rejects resume() and leaves AudioContext suspended
    mockWin.dispatch('keydown')
    await Promise.resolve()

    expect(mockCtx.resumeCount).toBe(1)
    expect(mockCtx.state).toBe('suspended')
    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)

    // Second gesture leaves resume() pending and AudioContext still suspended
    mockWin.dispatch('pointerdown')
    expect(mockCtx.resumeCount).toBe(2)
    expect(mockCtx.state).toBe('suspended')
    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)

    // Once resume() resolves and transitions state to running, listeners detach
    resolvePendingResume?.()
    await Promise.resolve()

    expect(mockCtx.state).toBe('running')
    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)
  })

  test('cleans up gesture listeners cleanly on _resetSfxStateForTest without leaking', () => {
    const mockWin = new MockWindow()
    installWindow(mockWin)
    _resetSfxStateForTest()

    expect(mockWin.listenerCount('pointerdown')).toBe(1)
    expect(mockWin.listenerCount('keydown')).toBe(1)

    // Restoring window and resetting must detach from the previous mock window
    restoreGlobalProperty('window', originalWindowDescriptor)
    _resetSfxStateForTest()

    expect(mockWin.listenerCount('pointerdown')).toBe(0)
    expect(mockWin.listenerCount('keydown')).toBe(0)
  })
})
