import React, { useCallback, useEffect, useRef, useState } from 'react'
import { AlertTriangle, ArrowRight, CheckCircle2, Flame, Keyboard, RefreshCw, Swords, Volume2, XCircle } from 'lucide-react'
import { api } from '../api'
import { ConfettiBurst, FloatingReward, HankoStamp } from '../components/DelightEffects'
import type { ConjugationItem } from '../types'
import {
  createDojoDeck,
  shouldAdvanceOnGlobalEnter,
  startNextDojoRound,
  summarizeDojoRound,
  type DojoDeckState,
  type DojoRoundStats,
} from '../utils/conjugationDeck'
import {
  isAcceptedConjugationAnswer,
  isRaNukiOfPotentialAnswer,
  raNukiNote,
} from '../utils/conjugationRaNuki'
import { DOJO_PLACEHOLDER, getImeHelp } from '../utils/answerInput'
import { applyImeWithCursor, toKanaLive, type ImeMode } from '../utils/romaji'
import { playSfx } from '../utils/sfx'
import { speakJapanese, stopJapaneseAudio } from '../utils/speech'

const FORM_FILTERS = [
  ['all', 'All Forms'],
  ['te', 'て-form'],
  ['nai', 'ない-form'],
  ['ta', 'た-form'],
  ['potential', 'Potential'],
  ['ba', 'ば-Conditional'],
  ['tara', 'たら-Conditional'],
  ['passive', 'Passive'],
  ['causative', 'Causative'],
  ['transitivity', 'Transitivity Pairs'],
]

const IME_CYCLE: ImeMode[] = ['hiragana', 'katakana', 'off']

function getImeLabel(mode: ImeMode): string {
  switch (mode) {
    case 'hiragana':
      return 'あ Hiragana'
    case 'katakana':
      return 'ア Katakana'
    case 'off':
      return 'ABC Off'
  }
}

export const ConjugationPage: React.FC = () => {
  const [formFilter, setFormFilter] = useState('all')
  const [deck, setDeck] = useState<DojoDeckState<ConjugationItem>>(() =>
    createDojoDeck<ConjugationItem>([]),
  )
  const [roundComplete, setRoundComplete] = useState(false)
  const [roundStats, setRoundStats] = useState<DojoRoundStats>({ answered: 0, correct: 0, skipped: 0 })
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [reloadKey, setReloadKey] = useState(0)
  const [input, setInput] = useState('')
  const [imeMode, setImeMode] = useState<ImeMode>('hiragana')
  const [checked, setChecked] = useState<null | { correct: boolean }>(null)
  const [raNukiHint, setRaNukiHint] = useState<string | null>(null)
  const [streak, setStreak] = useState(0)
  const [bestStreak, setBestStreak] = useState(0)
  const [shaking, setShaking] = useState(false)
  const [burstKey, setBurstKey] = useState(0)
  const [reward, setReward] = useState<{
    key: number
    label: string
    tone: 'matcha' | 'amber' | 'vermilion' | 'indigo' | 'pink'
  }>({ key: 0, label: '', tone: 'matcha' })
  const inputRef = useRef<HTMLInputElement>(null)
  const nextRoundBtnRef = useRef<HTMLButtonElement>(null)
  const isComposingRef = useRef(false)
  const answerStartRef = useRef(0)
  const shakeTimerRef = useRef<number | null>(null)
  const shakeRafRef = useRef<number | null>(null)
  const celebratedBestInRunRef = useRef(false)

  const current = deck.round[deck.index] ?? null
  const roundTotal = deck.round.length
  const roundSummary = summarizeDojoRound(roundStats)
  const roundProgressPct =
    roundTotal > 0
      ? Math.min(100, Math.round(((roundComplete ? roundTotal : deck.index) / roundTotal) * 100))
      : 0

  const cancelShakeAnimation = useCallback(() => {
    if (shakeRafRef.current !== null) {
      window.cancelAnimationFrame(shakeRafRef.current)
      shakeRafRef.current = null
    }
    if (shakeTimerRef.current !== null) {
      window.clearTimeout(shakeTimerRef.current)
      shakeTimerRef.current = null
    }
  }, [])

  const handleNext = useCallback(() => {
    if (deck.round.length === 0 || roundComplete) return
    stopJapaneseAudio()
    cancelShakeAnimation()
    setChecked(null)
    setRaNukiHint(null)
    setInput('')
    setShaking(false)
    setBurstKey(0)
    setReward({ key: 0, label: '', tone: 'matcha' })
    if (deck.index + 1 < deck.round.length) {
      setDeck((prev) => {
        if (prev.index + 1 >= prev.round.length) return prev
        return {
          ...prev,
          index: prev.index + 1,
          lastShown: prev.round[prev.index] ?? prev.lastShown,
        }
      })
    } else {
      setDeck((prev) => ({
        ...prev,
        lastShown: prev.round[prev.index] ?? prev.lastShown,
      }))
      setRoundComplete(true)
      playSfx('complete')
    }
  }, [cancelShakeAnimation, deck.index, deck.round.length, roundComplete])

  const handleContinueFromRaNuki = useCallback(() => {
    if (deck.round.length === 0 || roundComplete) return
    setRoundStats((prev) => ({ ...prev, skipped: prev.skipped + 1 }))
    handleNext()
  }, [deck.round.length, roundComplete, handleNext])

  const handleStartNextRound = useCallback(() => {
    stopJapaneseAudio()
    cancelShakeAnimation()
    setChecked(null)
    setRaNukiHint(null)
    setInput('')
    setShaking(false)
    setBurstKey(0)
    setReward({ key: 0, label: '', tone: 'matcha' })
    setRoundStats({ answered: 0, correct: 0, skipped: 0 })
    setRoundComplete(false)
    setDeck((prev) => startNextDojoRound(prev))
  }, [cancelShakeAnimation])

  useEffect(() => {
    return () => {
      stopJapaneseAudio()
      cancelShakeAnimation()
    }
  }, [cancelShakeAnimation])

  useEffect(() => {
    let active = true
    stopJapaneseAudio()
    cancelShakeAnimation()
    celebratedBestInRunRef.current = false
    setLoading(true)
    setError(null)
    api
      .getConjugations(formFilter)
      .then((list) => {
        if (!active) return
        setDeck(createDojoDeck(list))
        setRoundComplete(false)
        setRoundStats({ answered: 0, correct: 0, skipped: 0 })
        setInput('')
        setChecked(null)
        setRaNukiHint(null)
        setShaking(false)
        setBurstKey(0)
        setReward({ key: 0, label: '', tone: 'matcha' })
      })
      .catch((err) => {
        if (!active) return
        setDeck(createDojoDeck([]))
        setRoundComplete(false)
        setRoundStats({ answered: 0, correct: 0, skipped: 0 })
        setError(err instanceof Error ? err.message : 'Failed to load conjugation drills.')
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [formFilter, reloadKey, cancelShakeAnimation])

  useEffect(() => {
    if (roundComplete) {
      nextRoundBtnRef.current?.focus()
    } else if (!checked && current) {
      inputRef.current?.focus()
    }
  }, [deck.roundNumber, deck.index, checked, roundComplete, current])

  useEffect(() => {
    if (!checked && !roundComplete) return
    const onKeyDown = (e: KeyboardEvent) => {
      const activeEl = document.activeElement as HTMLElement | null
      const shouldAdvance = shouldAdvanceOnGlobalEnter({
        key: e.key,
        repeat: e.repeat,
        metaKey: e.metaKey,
        ctrlKey: e.ctrlKey,
        altKey: e.altKey,
        isComposing: e.isComposing,
        refComposing: isComposingRef.current,
        hasOpenModal: Boolean(document.querySelector('[aria-modal="true"]')),
        activeTagName: activeEl?.tagName ?? null,
        activeIsDisabledInput:
          activeEl instanceof HTMLInputElement && activeEl.disabled,
        activeIsContentEditable: Boolean(activeEl?.isContentEditable),
      })
      if (!shouldAdvance) return
      e.preventDefault()
      if (roundComplete) {
        handleStartNextRound()
      } else {
        handleNext()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [checked, roundComplete, handleNext, handleStartNextRound])

  const awaitingAnswer = !loading && !checked && !roundComplete
  useEffect(() => {
    if (awaitingAnswer) answerStartRef.current = performance.now()
  }, [awaitingAnswer, deck.roundNumber, deck.index])

  const recordAnswer = (item: ConjugationItem, answer: string, correct: boolean) => {
    api.recordEvent({
      kind: 'dojo_answer',
      ref_id: item.id,
      correct,
      detail: {
        form: item.target_form,
        word_type: item.word_type,
        input: answer.slice(0, 50),
        latency_ms: Math.round(performance.now() - answerStartRef.current),
      },
    })
  }

  const cycleImeMode = () => {
    playSfx('tap')
    setImeMode((prev) => IME_CYCLE[(IME_CYCLE.indexOf(prev) + 1) % IME_CYCLE.length])
  }

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    // Clear the ら抜き banner on any edit (including romaji-IME and off mode).
    if (raNukiHint) setRaNukiHint(null)
    const raw = e.target.value
    const nativeComposing = Boolean((e.nativeEvent as InputEvent | undefined)?.isComposing)
    if (isComposingRef.current || nativeComposing || imeMode === 'off') {
      setInput(raw)
      return
    }
    const selectionStart = e.target.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setInput(value)
    requestAnimationFrame(() => {
      inputRef.current?.setSelectionRange(cursor, cursor)
    })
  }

  const handleCompositionStart = () => {
    isComposingRef.current = true
  }

  const handleCompositionEnd = (e: React.CompositionEvent<HTMLInputElement>) => {
    isComposingRef.current = false
    const raw = e.currentTarget.value
    if (raNukiHint) setRaNukiHint(null)
    if (imeMode === 'off') {
      setInput(raw)
      return
    }
    const selectionStart = e.currentTarget.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setInput(value)
    requestAnimationFrame(() => {
      inputRef.current?.setSelectionRange(cursor, cursor)
    })
  }

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    if (!current || roundComplete || isComposingRef.current) return
    if (checked) {
      handleNext()
      return
    }
    const finalAns = toKanaLive(input, imeMode, true).trim()
    if (!finalAns) return
    setInput(finalAns)

    const correct = isAcceptedConjugationAnswer(
      finalAns,
      current.answer_kana,
      current.answer_kanji,
    )
    if (correct) {
      setRaNukiHint(null)
      setChecked({ correct: true })
      recordAnswer(current, finalAns, true)
      setRoundStats((prev) => ({ ...prev, answered: prev.answered + 1, correct: prev.correct + 1 }))
      const nextStreak = streak + 1
      const isNewBest =
        !celebratedBestInRunRef.current && nextStreak > bestStreak && nextStreak >= 3
      if (isNewBest) {
        celebratedBestInRunRef.current = true
      }
      const isMilestone = nextStreak >= 5 && nextStreak % 5 === 0
      setStreak(nextStreak)
      setBestStreak((b) => Math.max(b, nextStreak))
      playSfx(isNewBest || isMilestone ? 'streak' : 'correct')
      setReward((prev) => ({
        key: prev.key + 1,
        label: isNewBest
          ? 'New Best! ★'
          : isMilestone
            ? `Combo ×${nextStreak}!`
            : '良 Spot on!',
        tone: isNewBest || isMilestone ? 'amber' : 'matcha',
      }))
      if (isNewBest || isMilestone) {
        setBurstKey((k) => k + 1)
      }
      return
    }

    // Casual ら-dropped potential (見れる for 見られる): nudge without wrong SFX or streak reset.
    // Passives like 怒られる also end in られる but never drop ら — gate on target_form.
    if (
      isRaNukiOfPotentialAnswer(
        finalAns,
        current.answer_kana,
        current.answer_kanji,
        current.target_form,
      )
    ) {
      setRaNukiHint(raNukiNote(current.answer_kana, current.answer_kanji))
      return
    }

    setRaNukiHint(null)
    setChecked({ correct: false })
    recordAnswer(current, finalAns, false)
    setRoundStats((prev) => ({ ...prev, answered: prev.answered + 1 }))
    setStreak(0)
    celebratedBestInRunRef.current = false
    playSfx('wrong')
    cancelShakeAnimation()
    setShaking(false)
    shakeRafRef.current = window.requestAnimationFrame(() => {
      shakeRafRef.current = null
      setShaking(true)
    })
    shakeTimerRef.current = window.setTimeout(() => {
      shakeTimerRef.current = null
      setShaking(false)
    }, 420)
  }

  return (
    <div className="mx-auto flex max-w-[920px] flex-col gap-6 px-4 py-8 sm:px-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <Swords className="h-6 w-6" style={{ color: 'var(--accent-vermilion)' }} />
            <h1 className="font-jp text-2xl font-bold tracking-tight">
              活用道場 — Conjugation Dojo
            </h1>
          </div>
          <p className="mt-1 text-sm" style={{ color: 'var(--text-secondary)' }}>
            Build instant reflex speed on Japanese verb & adjective conjugations with live Romaji-to-Kana IME.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          {!loading && !error && roundTotal > 0 && (
            <div
              className="rounded-full border px-3.5 py-1.5 font-mono-code text-xs font-bold"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              Round {deck.roundNumber} · {roundComplete ? roundTotal : deck.index + 1} / {roundTotal}
            </div>
          )}
          <div
            key={streak}
            className={`flex items-center gap-1.5 rounded-full px-3.5 py-1.5 font-mono-code text-xs font-bold ${streak > 0 ? 'animate-pop' : ''}`}
            style={{
              backgroundColor: 'var(--accent-amber-soft)',
              color: 'var(--accent-amber)',
            }}
          >
            <Flame className={`h-3.5 w-3.5 ${streak >= 3 ? 'animate-flame' : ''}`} />
            Streak: {streak} (Best: {bestStreak})
          </div>
        </div>
      </div>

      {/* Form Filter Pills */}
      <div className="flex flex-wrap gap-1.5">
        {FORM_FILTERS.map(([val, lbl]) => (
          <button
            key={val}
            type="button"
            onClick={() => {
              playSfx('tap')
              setFormFilter(val)
            }}
            className="btn-tactile rounded-full border px-3.5 py-1.5 text-xs font-semibold transition-colors cursor-pointer"
            style={{
              backgroundColor: formFilter === val ? 'var(--accent-vermilion)' : 'var(--bg-surface)',
              borderColor: formFilter === val ? 'var(--accent-vermilion)' : 'var(--border-subtle)',
              color: formFilter === val ? '#ffffff' : 'var(--text-secondary)',
            }}
          >
            {lbl}
          </button>
        ))}
      </div>

      {/* Drill Card */}
      {loading ? (
        <div
          className="rounded-2xl border px-6 py-14 text-center text-sm"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
            color: 'var(--text-muted)',
          }}
        >
          Loading conjugation drills...
        </div>
      ) : error ? (
        <div
          className="flex flex-col items-center gap-3 rounded-2xl border px-6 py-12 text-center"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--accent-vermilion)',
          }}
        >
          <div
            className="flex h-10 w-10 items-center justify-center rounded-xl"
            style={{
              backgroundColor: 'var(--accent-vermilion-soft)',
              color: 'var(--accent-vermilion)',
            }}
          >
            <AlertTriangle className="h-5 w-5" />
          </div>
          <div className="text-sm font-semibold" style={{ color: 'var(--accent-vermilion)' }}>
            {error}
          </div>
          <button
            type="button"
            onClick={() => setReloadKey((k) => k + 1)}
            className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white cursor-pointer"
            style={{ backgroundColor: 'var(--accent-vermilion)' }}
          >
            <RefreshCw className="h-3.5 w-3.5" />
            Retry
          </button>
        </div>
      ) : roundComplete && roundTotal > 0 ? (
        <div
          key={`round-summary-${deck.roundNumber}`}
          className="animate-card-enter flex flex-col items-center gap-5 rounded-2xl border px-6 py-12 text-center sm:px-12"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <HankoStamp
            kanji={roundSummary.isExcellent ? '優' : '完'}
            sublabel={roundSummary.isExcellent ? 'EXCELLENT' : 'ROUND DONE'}
            tone={roundSummary.isExcellent ? 'vermilion' : 'matcha'}
            size="md"
          />

          <div className="flex flex-col items-center gap-1.5">
            <h2 className="font-jp text-2xl font-bold tracking-tight">
              Round {deck.roundNumber} Complete!
            </h2>
            <p className="text-sm" style={{ color: 'var(--text-secondary)' }}>
              {roundSummary.message}
            </p>
            <p
              className="font-mono-code text-xs font-semibold"
              style={{ color: 'var(--text-muted)' }}
            >
              Best streak: {bestStreak}
            </p>
          </div>

          <div className="flex flex-col items-center gap-2">
            <button
              ref={nextRoundBtnRef}
              type="button"
              onClick={handleStartNextRound}
              className="btn-tactile inline-flex items-center gap-2 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
              style={{ backgroundColor: 'var(--accent-vermilion)' }}
            >
              Start Round {deck.roundNumber + 1}
              <ArrowRight className="h-4 w-4" />
            </button>
            <span className="text-xs" style={{ color: 'var(--text-muted)' }}>
              Press Enter to continue
            </span>
          </div>
        </div>
      ) : !current ? (
        <div
          className="rounded-2xl border px-6 py-14 text-center text-sm"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
            color: 'var(--text-secondary)',
          }}
        >
          No conjugation drills available for this form.
        </div>
      ) : (
        <div
          key={`${deck.roundNumber}-${deck.index}-${current.id}`}
          className="relative animate-card-enter flex flex-col items-center gap-6 rounded-2xl border px-6 py-10 text-center sm:px-12"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <div
            className="pointer-events-none absolute top-0 left-0 right-0 h-1 overflow-hidden rounded-t-2xl"
            style={{ backgroundColor: 'var(--bg-subtle)' }}
            aria-hidden="true"
          >
            <div
              className="h-full transition-[width] duration-300"
              style={{
                width: `${roundProgressPct}%`,
                backgroundColor: 'var(--accent-vermilion)',
              }}
            />
          </div>
          <ConfettiBurst burstKey={burstKey} variant="sparkle" />
          <FloatingReward rewardKey={reward.key} label={reward.label} tone={reward.tone} />
          {checked?.correct && (
            <div className="absolute right-4 top-4 hidden sm:block">
              <HankoStamp kanji="良" tone="matcha" size="sm" />
            </div>
          )}

          <div className="flex items-center gap-2">
            <span
              className="font-mono-code rounded-full px-3 py-1 text-xs font-bold uppercase"
              style={{
                backgroundColor: 'var(--bg-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              {current.word_type}
            </span>
            <span
              className="rounded-full px-3 py-1 text-xs font-bold"
              style={{
                backgroundColor: 'var(--accent-indigo-soft)',
                color: 'var(--accent-indigo)',
              }}
            >
              Target: {current.target_label}
            </span>
          </div>

          <div className="flex flex-col items-center gap-1">
            <div className="font-jp text-5xl font-bold">{current.dictionary}</div>
            <div className="font-jp text-base" style={{ color: 'var(--text-muted)' }}>
              {current.reading} • &ldquo;{current.meaning}&rdquo;
            </div>
          </div>

          <form onSubmit={handleSubmit} className="w-full max-w-lg">
            <div className={shaking ? 'animate-shake' : undefined}>
              <div
                className={`flex flex-wrap items-center justify-end sm:flex-nowrap gap-2 rounded-xl border-2 px-4 py-2.5 transition-colors ${shaking ? 'animate-wrong-flash' : checked?.correct ? 'animate-correct-glow' : ''}`}
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: checked
                    ? checked.correct
                      ? 'var(--accent-matcha)'
                      : 'var(--accent-vermilion)'
                    : 'var(--border-subtle)',
                }}
              >
                <input
                  ref={inputRef}
                  type="text"
                  value={input}
                  onChange={handleInputChange}
                  onCompositionStart={handleCompositionStart}
                  onCompositionEnd={handleCompositionEnd}
                  disabled={Boolean(checked)}
                  placeholder={DOJO_PLACEHOLDER}
                  aria-label={DOJO_PLACEHOLDER}
                  aria-describedby="dojo-ime-help"
                  className="font-jp min-w-0 grow basis-full sm:basis-0 bg-transparent text-xl font-semibold placeholder:text-base sm:placeholder:text-xl outline-none"
                  style={{ color: 'var(--text-primary)' }}
                  autoComplete="off"
                  spellCheck={false}
                />
                <button
                  type="button"
                  onClick={cycleImeMode}
                  className="btn-tactile font-mono-code shrink-0 flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold cursor-pointer"
                  style={{
                    backgroundColor:
                      imeMode === 'hiragana'
                        ? 'var(--accent-matcha-soft)'
                        : imeMode === 'katakana'
                          ? 'var(--accent-indigo-soft)'
                          : 'var(--bg-subtle)',
                    color:
                      imeMode === 'hiragana'
                        ? 'var(--accent-matcha)'
                        : imeMode === 'katakana'
                          ? 'var(--accent-indigo)'
                          : 'var(--text-muted)',
                  }}
                  title="Cycle built-in IME mode: Hiragana -> Katakana -> Off"
                >
                  <Keyboard className="h-3.5 w-3.5" />
                  {getImeLabel(imeMode)}
                </button>
                <button
                  type="submit"
                  className="btn-tactile flex shrink-0 items-center gap-1 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer"
                  style={{
                    backgroundColor: checked
                      ? checked.correct
                        ? 'var(--accent-matcha)'
                        : 'var(--accent-vermilion)'
                      : 'var(--accent-vermilion)',
                  }}
                >
                  {checked ? (
                    <>
                      Next <ArrowRight className="h-3.5 w-3.5" />
                    </>
                  ) : (
                    'Check'
                  )}
                </button>
              </div>
            </div>
            <p
              id="dojo-ime-help"
              className="mt-2 text-left text-xs"
              style={{ color: 'var(--text-muted)' }}
            >
              {getImeHelp(imeMode)}
            </p>
          </form>

          {raNukiHint && !checked && (
            <div
              className="animate-fade-up flex w-full max-w-xl items-center justify-between rounded-xl px-4 py-3 text-sm font-semibold"
              style={{
                backgroundColor: 'var(--accent-amber-soft)',
                color: 'var(--accent-amber)',
              }}
            >
              <div className="flex items-center gap-2">
                <AlertTriangle className="h-5 w-5 shrink-0" />
                <span>{raNukiHint}</span>
              </div>
              <button
                type="button"
                onClick={handleContinueFromRaNuki}
                className="btn-tactile flex shrink-0 items-center gap-1 rounded-lg px-3 py-1.5 text-xs font-semibold"
                style={{
                  backgroundColor: 'var(--accent-amber)',
                  color: 'white',
                }}
              >
                Continue <ArrowRight className="h-3.5 w-3.5" />
              </button>
            </div>
          )}

          {checked && (
            <div className="animate-fade-up flex w-full max-w-xl flex-col gap-3 text-left">
              <div
                className="flex items-center justify-between rounded-xl px-4 py-3 text-sm font-semibold"
                style={{
                  backgroundColor: checked.correct
                    ? 'var(--accent-matcha-soft)'
                    : 'var(--accent-vermilion-soft)',
                  color: checked.correct ? 'var(--accent-matcha)' : 'var(--accent-vermilion)',
                }}
              >
                <div className="flex items-center gap-2">
                  {checked.correct ? (
                    <CheckCircle2 className="h-5 w-5" />
                  ) : (
                    <XCircle className="h-5 w-5" />
                  )}
                  <span>
                    {checked.correct
                      ? `Spot on! ${current.answer_kanji} (${current.answer_kana})`
                      : `Answer: ${current.answer_kanji} (${current.answer_kana})`}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => speakJapanese(current.answer_kanji)}
                  className="btn-tactile rounded-lg p-1.5 hover:opacity-75 cursor-pointer"
                >
                  <Volume2 className="h-4 w-4" />
                </button>
              </div>

              <div
                className="rounded-xl border p-4 text-sm"
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <div className="text-xs font-bold uppercase tracking-wider" style={{ color: 'var(--text-muted)' }}>
                  Conjugation Rule
                </div>
                <p className="mt-1 leading-relaxed">{current.rule_explanation}</p>
                <div
                  className="mt-3 flex items-center justify-between border-t pt-3"
                  style={{ borderColor: 'var(--border-subtle)' }}
                >
                  <div>
                    <div className="font-jp font-semibold">{current.example_jp}</div>
                    <div className="text-xs" style={{ color: 'var(--text-secondary)' }}>
                      {current.example_en}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => speakJapanese(current.example_jp)}
                    className="btn-tactile rounded-lg p-2 cursor-pointer"
                    style={{ backgroundColor: 'var(--bg-surface)', color: 'var(--accent-indigo)' }}
                  >
                    <Volume2 className="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  )
}
