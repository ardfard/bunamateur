import React, { useCallback, useEffect, useRef, useState } from 'react'
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Eye,
  Flag,
  Ghost,
  Keyboard,
  RotateCcw,
  Volume2,
  XCircle,
  Sparkles,
} from 'lucide-react'
import { api } from '../api'
import {
  ComboBadge,
  ConfettiBurst,
  FloatingReward,
  HankoStamp,
} from '../components/DelightEffects'
import { LessonContent } from '../components/LessonContent'
import { useToast } from '../components/ToastContext'
import type {
  FuriganaMode,
  ReviewMode,
  ReviewQueueItem,
  SubmitAnswerResponse,
} from '../types'
import { RubyText } from '../utils/furigana'
import {
  initialLessonStep,
  lessonStepLabel,
  nextLessonStep,
  type LessonStep,
} from '../utils/lessonSteps'
import { plural } from '../utils/plural'
import { REVIEW_PLACEHOLDER, getImeHelp } from '../utils/answerInput'
import { applyImeWithCursor, toKanaLive, type ImeMode } from '../utils/romaji'
import { playSfx } from '../utils/sfx'
import { dropRemainingForGrammar, extractMissingPrereqs, lockedMessage } from '../utils/gating'
import {
  insertRetryCard,
  removeRetryCardForLog,
  shouldEnqueueInSessionRetry,
} from '../utils/reviewQueue'
import { playSentenceAudio, stopJapaneseAudio } from '../utils/speech'

interface ReviewPageProps {
  initialMode: ReviewMode
  onModeChange?: (mode: ReviewMode) => void
  furiganaMode: FuriganaMode
  onChangeFuriganaMode: (m: FuriganaMode) => void
  knownKanji: Set<string>
  highlightKnown: boolean
  /** Called once when a session with answers ends: finished, restarted or left. */
  onSessionComplete: () => void
  /** Passes on the server's due count after each answer or undo, between full refreshes. */
  onReviewsDueChange?: (reviewsDue: number) => void
  lockedLessons: number
}

const IME_CYCLE: ImeMode[] = ['hiragana', 'katakana', 'off']
const FURIGANA_CYCLE: FuriganaMode[] = ['smart', 'all', 'none']
const SRS_TIERS = [1, 5, 7, 9, 11, 12]

type RewardTone = 'matcha' | 'amber' | 'vermilion' | 'indigo' | 'pink'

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

export const ReviewPage: React.FC<ReviewPageProps> = ({
  initialMode,
  onModeChange,
  furiganaMode,
  onChangeFuriganaMode,
  knownKanji,
  highlightKnown,
  onSessionComplete,
  onReviewsDueChange,
  lockedLessons,
}) => {
  const { toast } = useToast()

  const [mode, setMode] = useState<ReviewMode>(initialMode)
  const [jlptFilter, setJlptFilter] = useState('ALL')
  const [reloadSeq, setReloadSeq] = useState(0)
  const [queueEpoch, setQueueEpoch] = useState(0)
  const [queue, setQueue] = useState<ReviewQueueItem[]>([])
  const [index, setIndex] = useState(0)
  const [loading, setLoading] = useState(true)

  const [inputValue, setInputValue] = useState('')
  const [imeMode, setImeMode] = useState<ImeMode>('hiragana')
  const [showHint, setShowHint] = useState(false)
  const [result, setResult] = useState<SubmitAnswerResponse | null>(null)
  const [queuedRetryForCurrent, setQueuedRetryForCurrent] = useState(false)
  const [nuanceShakeHint, setNuanceShakeHint] = useState<string | null>(null)
  const [nearMissAttempts, setNearMissAttempts] = useState(0)
  const [shaking, setShaking] = useState(false)
  const [wrappingUp, setWrappingUp] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [undoing, setUndoing] = useState(false)
  const [sessionStats, setSessionStats] = useState({ correct: 0, total: 0 })
  const [lessonStepState, setLessonStepState] = useState<{
    cardKey: string
    step: LessonStep
  }>({ cardKey: '', step: 'cloze' })
  const [checkPicksState, setCheckPicksState] = useState<{
    cardKey: string
    picks: Record<number, number>
  }>({ cardKey: '', picks: {} })
  const [combo, setCombo] = useState(0)
  const [burstState, setBurstState] = useState<{
    key: number
    variant: 'celebration' | 'sparkle'
  }>({ key: 0, variant: 'sparkle' })
  const [reward, setReward] = useState<{
    key: number
    label: string
    tone: RewardTone
  }>({ key: 0, label: '', tone: 'matcha' })
  const [cardFeedbackAnim, setCardFeedbackAnim] = useState<'none' | 'correct' | 'wrong'>('none')
  const [completeBurstKey, setCompleteBurstKey] = useState(0)

  const inputRef = useRef<HTMLInputElement>(null)
  const isComposingRef = useRef(false)
  const celebratedCompleteRef = useRef(false)
  const burstSeqRef = useRef(0)
  const rewardSeqRef = useRef(0)
  const comboBeforeResultRef = useRef(0)
  const shakeTimerRef = useRef<number | null>(null)
  const shakeRafRef = useRef<number | null>(null)
  const undoFocusTimerRef = useRef<number | null>(null)
  const mountedRef = useRef(true)
  const sessionEpochRef = useRef(0)
  const undoingRef = useRef(false)
  const wrappingUpRef = useRef(false)
  const answerStartRef = useRef(0)
  // Whether answers were given since the parent last refreshed its stats
  const statsStaleRef = useRef(false)
  const onSessionCompleteRef = useRef(onSessionComplete)
  useEffect(() => {
    onSessionCompleteRef.current = onSessionComplete
  }, [onSessionComplete])

  const flushSession = useCallback(() => {
    if (!statsStaleRef.current) return
    statsStaleRef.current = false
    onSessionCompleteRef.current()
  }, [])

  const clearShakeTimers = useCallback(() => {
    if (shakeRafRef.current !== null) {
      cancelAnimationFrame(shakeRafRef.current)
      shakeRafRef.current = null
    }
    if (shakeTimerRef.current !== null) {
      window.clearTimeout(shakeTimerRef.current)
      shakeTimerRef.current = null
    }
  }, [])

  const triggerShake = useCallback(() => {
    clearShakeTimers()
    setShaking(false)
    shakeRafRef.current = requestAnimationFrame(() => {
      shakeRafRef.current = null
      setShaking(true)
      shakeTimerRef.current = window.setTimeout(() => {
        shakeTimerRef.current = null
        setShaking(false)
      }, 400)
    })
  }, [clearShakeTimers])

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      clearShakeTimers()
      if (undoFocusTimerRef.current !== null) {
        window.clearTimeout(undoFocusTimerRef.current)
        undoFocusTimerRef.current = null
      }
      stopJapaneseAudio()
      flushSession()
    }
  }, [clearShakeTimers, flushSession])

  const selectMode = useCallback(
    (nextMode: ReviewMode) => {
      playSfx('tap')
      if (nextMode === mode) {
        setReloadSeq((s) => s + 1)
      } else {
        setMode(nextMode)
      }
      onModeChange?.(nextMode)
    },
    [mode, onModeChange]
  )

  const loadQueue = useCallback(
    async (targetMode: ReviewMode, jlpt: string) => {
      sessionEpochRef.current += 1
      const epoch = sessionEpochRef.current
      const effectiveJlpt =
        targetMode === 'cram' || targetMode === 'lesson' ? jlpt : 'ALL'

      flushSession()
      stopJapaneseAudio()
      clearShakeTimers()
      if (undoFocusTimerRef.current !== null) {
        window.clearTimeout(undoFocusTimerRef.current)
        undoFocusTimerRef.current = null
      }
      undoingRef.current = false
      setUndoing(false)
      setSubmitting(false)
      setShaking(false)
      setLoading(true)
      setQueueEpoch(epoch)
      setIndex(0)
      setResult(null)
      setQueuedRetryForCurrent(false)
      setNuanceShakeHint(null)
      setNearMissAttempts(0)
      wrappingUpRef.current = false
      setWrappingUp(false)
      setInputValue('')
      setShowHint(false)
      setSessionStats({ correct: 0, total: 0 })
      setCombo(0)
      comboBeforeResultRef.current = 0
      setCardFeedbackAnim('none')
      setBurstState({ key: 0, variant: 'sparkle' })
      setReward({ key: 0, label: '', tone: 'matcha' })
      setCompleteBurstKey(0)
      celebratedCompleteRef.current = false
      try {
        const items = await api.getReviews(targetMode, effectiveJlpt, 20)
        if (!mountedRef.current || epoch !== sessionEpochRef.current) return
        setQueue(items)
      } catch {
        if (!mountedRef.current || epoch !== sessionEpochRef.current) return
        toast.error('Failed to load review queue.')
        setQueue([])
      } finally {
        if (mountedRef.current && epoch === sessionEpochRef.current) {
          setLoading(false)
        }
      }
    },
    [clearShakeTimers, flushSession, toast]
  )

  useEffect(() => {
    setMode(initialMode)
  }, [initialMode])

  const effectiveJlpt = mode === 'cram' || mode === 'lesson' ? jlptFilter : 'ALL'

  useEffect(() => {
    void loadQueue(mode, effectiveJlpt)
  }, [mode, effectiveJlpt, reloadSeq, loadQueue])

  const current = queue[index]
  const hasRichLesson = Boolean(current?.mode === 'lesson' && current.lesson)
  const activeCardKey = current
    ? `${current.grammar_id}:${current.sentence_id}:${current.mode}:${Boolean(current.lesson)}`
    : ''
  const cardInstanceKey = current ? `${queueEpoch}:${index}:${activeCardKey}` : ''
  const lessonStep: LessonStep =
    lessonStepState.cardKey === cardInstanceKey
      ? lessonStepState.step
      : initialLessonStep(hasRichLesson)
  const checkPicks: Record<number, number> =
    checkPicksState.cardKey === cardInstanceKey ? checkPicksState.picks : {}
  const inLessonPreCloze = hasRichLesson && lessonStep !== 'cloze'
  const checksForStep = current?.lesson?.checks.slice(0, 5) ?? []
  const allChecksAnswered =
    checksForStep.length === 0 ||
    checksForStep.every((_, i) => typeof checkPicks[i] === 'number')

  useEffect(() => {
    if (!result && !loading && current && lessonStep === 'cloze') {
      inputRef.current?.focus()
    }
  }, [index, result, loading, current, lessonStep])

  useEffect(() => {
    return () => {
      stopJapaneseAudio()
    }
  }, [cardInstanceKey])

  useEffect(() => {
    if (!loading && !current && sessionStats.total > 0 && !celebratedCompleteRef.current) {
      celebratedCompleteRef.current = true
      playSfx('complete')
      setCompleteBurstKey((k) => k + 1)
    }
  }, [loading, current, sessionStats.total])

  useEffect(() => {
    if (!loading && !current) flushSession()
  }, [loading, current, flushSession])

  // Answer time runs from when the card can be answered, across near-miss retries
  const answering = !loading && !result && lessonStep === 'cloze'
  useEffect(() => {
    if (answering) answerStartRef.current = performance.now()
  }, [answering, cardInstanceKey])

  const cycleImeMode = () => {
    playSfx('tap')
    setImeMode((prev) => IME_CYCLE[(IME_CYCLE.indexOf(prev) + 1) % IME_CYCLE.length])
  }

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value
    const nativeComposing = Boolean((e.nativeEvent as InputEvent | undefined)?.isComposing)
    if (isComposingRef.current || nativeComposing || imeMode === 'off') {
      setInputValue(raw)
      return
    }
    const selectionStart = e.target.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setInputValue(value)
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
    if (imeMode === 'off') {
      setInputValue(raw)
      return
    }
    const selectionStart = e.currentTarget.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setInputValue(value)
    requestAnimationFrame(() => {
      inputRef.current?.setSelectionRange(cursor, cursor)
    })
  }

  const goNext = useCallback(() => {
    if (undoingRef.current) return
    stopJapaneseAudio()
    clearShakeTimers()
    if (undoFocusTimerRef.current !== null) {
      window.clearTimeout(undoFocusTimerRef.current)
      undoFocusTimerRef.current = null
    }
    setShaking(false)
    setResult(null)
    setQueuedRetryForCurrent(false)
    setNuanceShakeHint(null)
    setNearMissAttempts(0)
    setInputValue('')
    setShowHint(false)
    setCardFeedbackAnim('none')
    setBurstState((prev) => ({ ...prev, key: 0 }))
    setReward((prev) => ({ ...prev, key: 0 }))
    setIndex((i) => i + 1)
  }, [clearShakeTimers])

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!current || submitting || isComposingRef.current) return

    if (result) {
      goNext()
      return
    }

    const finalInput = toKanaLive(inputValue, imeMode, true)
    if (!finalInput.trim()) return

    const epoch = sessionEpochRef.current
    setInputValue(finalInput)
    setSubmitting(true)
    try {
      const res = await api.submitReview({
        grammar_id: current.grammar_id,
        sentence_id: current.sentence_id,
        user_input: finalInput,
        mode: current.mode,
        is_ghost: current.is_ghost,
        near_miss_attempts: nearMissAttempts,
        latency_ms: Math.round(performance.now() - answerStartRef.current),
      })

      if (!res.almost_right) {
        if (current.mode !== 'retry') {
          statsStaleRef.current = true
        }
        if (res.reviews_due !== null) onReviewsDueChange?.(res.reviews_due)
      }
      if (!mountedRef.current || epoch !== sessionEpochRef.current) {
        // The session ended while this answer was being saved
        flushSession()
        return
      }

      // Non-penalizing "almost right" nuance hint: shake input and let user retry immediately
      if (res.almost_right) {
        playSfx('almost')
        setNearMissAttempts((n) => n + 1)
        setNuanceShakeHint(res.nuance_hint || res.feedback)
        triggerShake()
        inputRef.current?.focus()
        return
      }

      setNuanceShakeHint(null)
      setNearMissAttempts(0)
      setResult(res)
      if (current.mode !== 'retry') {
        setSessionStats((prev) => ({
          correct: prev.correct + (res.correct ? 1 : 0),
          total: prev.total + 1,
        }))
      }

      comboBeforeResultRef.current = combo

      if (current.mode === 'retry') {
        if (res.correct) {
          playSfx('correct')
          rewardSeqRef.current += 1
          setReward({ key: rewardSeqRef.current, label: 'Recovered!', tone: 'matcha' })
          setCardFeedbackAnim('correct')
        } else {
          playSfx('wrong')
          triggerShake()
          setCardFeedbackAnim('wrong')
        }
      } else if (res.correct) {
        const nextCombo = combo + 1
        setCombo(nextCombo)

        const isBurned = res.new_srs_stage > res.previous_srs_stage && res.new_srs_stage >= 12
        const isTierUp =
          res.new_srs_stage > res.previous_srs_stage && SRS_TIERS.includes(res.new_srs_stage)
        const isGhostCleared = res.previous_ghost_level > 0 && res.new_ghost_level === 0
        const isComboMilestone = nextCombo >= 5 && nextCombo % 5 === 0

        if (isBurned || isTierUp) {
          playSfx('levelUp')
        } else if (isGhostCleared || isComboMilestone) {
          playSfx('streak')
        } else {
          playSfx('correct')
        }

        let rewardLabel = '良 Correct!'
        let rewardTone: RewardTone = 'matcha'
        if (isBurned) {
          rewardLabel = 'Burned! 🔥'
          rewardTone = 'amber'
        } else if (isTierUp) {
          rewardLabel = 'SRS Up! ↑'
          rewardTone = 'indigo'
        } else if (isGhostCleared) {
          rewardLabel = 'Ghost Cleared!'
          rewardTone = 'pink'
        } else if (isComboMilestone) {
          rewardLabel = `Streak ×${nextCombo}!`
          rewardTone = 'amber'
        }

        rewardSeqRef.current += 1
        setReward({ key: rewardSeqRef.current, label: rewardLabel, tone: rewardTone })

        if (isBurned || isTierUp || isGhostCleared || isComboMilestone) {
          burstSeqRef.current += 1
          setBurstState({ key: burstSeqRef.current, variant: 'sparkle' })
        }

        setCardFeedbackAnim('correct')
      } else {
        setCombo(0)
        playSfx('wrong')
        triggerShake()
        setCardFeedbackAnim('wrong')
        if (shouldEnqueueInSessionRetry(current, res.correct, wrappingUpRef.current)) {
          const preview = insertRetryCard(queue, index, current, res.review_log_id)
          setQueue((prev) => insertRetryCard(prev, index, current, res.review_log_id).queue)
          setQueuedRetryForCurrent(preview.inserted)
        }
      }
    } catch (err) {
      if (!mountedRef.current || epoch !== sessionEpochRef.current) return
      const missing = extractMissingPrereqs(err)
      if (missing) {
        // Stale queue: the point became locked. Skip the card without counting it as answered.
        toast.error(lockedMessage(missing))
        // Drop the point's other pending cards so one lock yields one toast, not one per card.
        const lockedId = current.grammar_id
        const lockedIndex = index
        setQueue((prev) => dropRemainingForGrammar(prev, lockedIndex, lockedId))
        // The refresh at session end lets the empty state reflect the newly locked point.
        statsStaleRef.current = true
        goNext()
        return
      }
      toast.error('Failed to submit answer. Please try again.')
    } finally {
      if (mountedRef.current && epoch === sessionEpochRef.current) {
        setSubmitting(false)
      }
    }
  }

  const handleWrapUp = () => {
    if (wrappingUp) return
    playSfx('pop')
    const cap = Math.min(queue.length, index + 5)
    const remaining = Math.max(0, cap - index)
    const trimmed = queue.slice(0, cap)
    setQueue((prev) => prev.slice(0, cap))
    if (
      queuedRetryForCurrent &&
      current &&
      !trimmed.some(
        (item, i) => i > index && item.mode === 'retry' && item.grammar_id === current.grammar_id
      )
    ) {
      setQueuedRetryForCurrent(false)
    }
    wrappingUpRef.current = true
    setWrappingUp(true)
    toast.info(`Wrap-up activated: ${plural(remaining, 'item')} remaining.`)
  }

  const handleUndo = useCallback(async () => {
    if (!current || !result || result.review_log_id == null || undoingRef.current) return
    const epoch = sessionEpochRef.current
    undoingRef.current = true
    setUndoing(true)
    try {
      const undone = await api.undoReview({
        grammar_id: current.grammar_id,
        previous_srs_stage: result.previous_srs_stage,
        previous_ghost_level: result.previous_ghost_level,
        review_log_id: result.review_log_id,
      })
      statsStaleRef.current = true
      if (undone.reviews_due !== null) onReviewsDueChange?.(undone.reviews_due)
      if (!mountedRef.current || epoch !== sessionEpochRef.current) {
        flushSession()
        return
      }
      clearShakeTimers()
      setShaking(false)
      playSfx('undo')
      setQueue((prev) =>
        removeRetryCardForLog(prev, index, result.review_log_id, current.grammar_id)
      )
      setQueuedRetryForCurrent(false)
      setSessionStats((prev) => ({
        correct: Math.max(0, prev.correct - (result.correct ? 1 : 0)),
        total: Math.max(0, prev.total - 1),
      }))
      setCombo(comboBeforeResultRef.current)
      setResult(null)
      setCardFeedbackAnim('none')
      setBurstState((prev) => ({ ...prev, key: 0 }))
      setReward((prev) => ({ ...prev, key: 0 }))
      setNearMissAttempts(0)
      setInputValue('')
      toast.info('Review undone — give it another try.')
      if (undoFocusTimerRef.current !== null) {
        window.clearTimeout(undoFocusTimerRef.current)
      }
      undoFocusTimerRef.current = window.setTimeout(() => {
        undoFocusTimerRef.current = null
        if (mountedRef.current && epoch === sessionEpochRef.current) {
          inputRef.current?.focus()
        }
      }, 30)
    } catch {
      if (!mountedRef.current || epoch !== sessionEpochRef.current) return
      toast.error('Could not undo the last review.')
    } finally {
      if (mountedRef.current && epoch === sessionEpochRef.current) {
        undoingRef.current = false
        setUndoing(false)
      }
    }
  }, [clearShakeTimers, current, flushSession, index, onReviewsDueChange, result, toast])

  // Global keyboard shortcuts for review ergonomics
  useEffect(() => {
    if (!current || loading) return

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.isComposing || isComposingRef.current) return
      if (typeof document !== 'undefined' && Boolean(document.querySelector('[aria-modal="true"]'))) {
        return
      }

      const target = e.target as HTMLElement | null
      const tag = target?.tagName
      const inInput =
        tag === 'INPUT' ||
        tag === 'TEXTAREA' ||
        tag === 'SELECT' ||
        Boolean(target?.isContentEditable)
      // Focused buttons/links keep their native Enter/Space activation.
      const onControl = Boolean(target?.closest('button, a, [role="button"]'))
      const isReviewInputAfterResult = Boolean(result) && target === inputRef.current
      const canUseNonTypingShortcut = (!inInput && !onControl) || isReviewInputAfterResult
      const canUseModShortcut = !inInput || target === inputRef.current

      const fullSentence = `${current.jp_before}${current.answer}${current.jp_after}`

      // Furigana cycle: Alt+F in review input or outside inputs, or bare F when not typing or on disabled review input after result
      if (e.code === 'KeyF' || e.key.toLowerCase() === 'f') {
        const altF = e.altKey && !e.ctrlKey && !e.metaKey && canUseModShortcut
        const bareF =
          !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && canUseNonTypingShortcut
        if (altF || bareF) {
          e.preventDefault()
          playSfx('tap')
          const nextMode =
            FURIGANA_CYCLE[(FURIGANA_CYCLE.indexOf(furiganaMode) + 1) % FURIGANA_CYCLE.length]
          onChangeFuriganaMode(nextMode)
          return
        }
      }

      // Skip cloze-only shortcuts while reading a rich lesson pre-cloze step
      if (inLessonPreCloze) return

      // Audio: Ctrl+Space / Alt+Space in review input or outside inputs, or bare Space when not typing or on disabled review input after result
      if (e.code === 'Space' || e.key === ' ') {
        const modAudio = (e.ctrlKey || e.altKey) && !e.metaKey && canUseModShortcut
        const bareAudio =
          !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey && canUseNonTypingShortcut
        if (modAudio || bareAudio) {
          e.preventDefault()
          void playSentenceAudio(current.sentence_id, fullSentence, 1.0)
          return
        }
      }

      // Hint toggle: Alt+A in review input or outside inputs, or bare A when not typing in input and before result
      if (e.code === 'KeyA' || e.key.toLowerCase() === 'a') {
        const altA = e.altKey && !e.ctrlKey && !e.metaKey && canUseModShortcut
        const bareA = !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && !inInput
        if ((altA || bareA) && !result) {
          e.preventDefault()
          playSfx('pop')
          setShowHint((h) => !h)
          return
        }
      }

      // Backspace: Undo & Retry when an incorrect non-cram, non-retry result is shown
      if (
        e.key === 'Backspace' &&
        result &&
        !result.correct &&
        result.review_log_id != null &&
        current.mode !== 'cram' &&
        current.mode !== 'retry'
      ) {
        if (canUseNonTypingShortcut && !e.repeat) {
          e.preventDefault()
          void handleUndo()
          return
        }
      }

      // Enter: Advance to next card when result is shown (never when focus is in another input/textarea/select)
      if (e.key === 'Enter' && result && !e.metaKey && !e.ctrlKey && !e.altKey) {
        if (canUseNonTypingShortcut && !e.repeat) {
          e.preventDefault()
          goNext()
        }
      }
    }

    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [
    current,
    loading,
    result,
    inLessonPreCloze,
    furiganaMode,
    onChangeFuriganaMode,
    handleUndo,
    goNext,
  ])

  const progressPct = queue.length > 0 ? Math.min(100, Math.round((index / queue.length) * 100)) : 0
  const sessionAcc =
    sessionStats.total > 0 ? Math.round((sessionStats.correct / sessionStats.total) * 100) : 100

  return (
    <div className="flex flex-col">
      {/* Top Progress Line */}
      <div className="h-1.5 w-full" style={{ backgroundColor: 'var(--bg-subtle)' }}>
        <div
          className="h-full transition-all duration-300"
          style={{ width: `${progressPct}%`, backgroundColor: 'var(--accent-vermilion)' }}
        />
      </div>

      <div className="mx-auto flex w-full max-w-[980px] flex-col gap-6 px-4 py-8 sm:px-6">
        {/* Mode Switcher & Controls Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                ['review', 'Due Reviews'],
                ['ghost', 'Ghost Reviews'],
                ['lesson', 'Learn New'],
                ['cram', 'Cram Mode'],
              ] as [ReviewMode, string][]
            ).map(([m, label]) => (
              <button
                key={m}
                type="button"
                onClick={() => selectMode(m)}
                className="btn-tactile rounded-full border px-3.5 py-1.5 text-xs font-semibold transition-colors cursor-pointer"
                style={{
                  backgroundColor: mode === m ? 'var(--accent-vermilion)' : 'var(--bg-surface)',
                  borderColor: mode === m ? 'var(--accent-vermilion)' : 'var(--border-subtle)',
                  color: mode === m ? '#ffffff' : 'var(--text-secondary)',
                }}
              >
                {label}
              </button>
            ))}

            {(mode === 'cram' || mode === 'lesson') && (
              <select
                value={jlptFilter}
                onChange={(e) => setJlptFilter(e.target.value)}
                className="font-mono-code rounded-full border px-3 py-1.5 text-xs font-semibold outline-none"
                style={{
                  backgroundColor: 'var(--bg-surface)',
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-primary)',
                }}
              >
                {['ALL', 'N5', 'N4', 'N3', 'N2', 'N1'].map((lvl) => (
                  <option key={lvl} value={lvl}>
                    JLPT: {lvl}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* Smart Furigana Switcher */}
            <div
              className="flex items-center rounded-full border p-0.5 text-[11px] font-semibold"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-subtle)',
              }}
            >
              {(
                [
                  ['smart', 'WK Smart'],
                  ['all', 'All Furigana'],
                  ['none', 'No Furigana'],
                ] as [FuriganaMode, string][]
              ).map(([fm, lbl]) => (
                <button
                  key={fm}
                  type="button"
                  onClick={() => {
                    playSfx('tap')
                    onChangeFuriganaMode(fm)
                  }}
                  className="btn-tactile rounded-full px-2.5 py-1 transition-colors cursor-pointer"
                  style={{
                    backgroundColor:
                      furiganaMode === fm
                        ? fm === 'smart'
                          ? 'var(--wk-pink-soft)'
                          : 'var(--bg-subtle)'
                        : 'transparent',
                    color:
                      furiganaMode === fm
                        ? fm === 'smart'
                          ? 'var(--wk-pink)'
                          : 'var(--text-primary)'
                        : 'var(--text-muted)',
                  }}
                >
                  {lbl}
                </button>
              ))}
            </div>

            {queue.length > 0 && current && (
              <button
                type="button"
                onClick={handleWrapUp}
                disabled={wrappingUp || queue.length - index <= 1}
                className="btn-tactile flex items-center gap-1 rounded-full border px-3 py-1 text-[11px] font-semibold transition-colors cursor-pointer disabled:opacity-60"
                style={{
                  backgroundColor: wrappingUp ? 'var(--accent-amber-soft)' : 'var(--bg-surface)',
                  borderColor: wrappingUp ? 'var(--accent-amber)' : 'var(--border-subtle)',
                  color: wrappingUp ? 'var(--accent-amber)' : 'var(--text-secondary)',
                }}
                title="Cap remaining session to at most 5 items so you can wrap up cleanly"
              >
                <Flag className="h-3 w-3" />
                {wrappingUp ? `Wrapping up (${Math.max(0, queue.length - index)} left)` : 'Wrap Up'}
              </button>
            )}

            {queue.length > 0 && (
              <span className="font-mono-code text-xs" style={{ color: 'var(--text-secondary)' }}>
                {Math.min(index + 1, queue.length)} / {queue.length} • {sessionAcc}%
              </span>
            )}
          </div>
        </div>

        {/* Main Review Stage */}
        {loading ? (
          <div
            className="rounded-2xl border py-20 text-center text-sm"
            style={{
              backgroundColor: 'var(--bg-surface)',
              borderColor: 'var(--border-subtle)',
              color: 'var(--text-muted)',
            }}
          >
            Preparing your Japanese grammar session...
          </div>
        ) : !current ? (
          <div
            className="relative overflow-hidden animate-card-enter flex flex-col items-center gap-4 rounded-2xl border px-6 py-16 text-center"
            style={{
              backgroundColor: 'var(--bg-surface)',
              borderColor: 'var(--border-subtle)',
            }}
          >
            <ConfettiBurst burstKey={completeBurstKey} variant="celebration" />
            {sessionStats.total > 0 ? (
              <HankoStamp
                kanji={sessionAcc >= 90 ? '優' : '完'}
                sublabel={sessionAcc >= 90 ? 'EXCELLENT' : 'COMPLETE'}
                tone={sessionAcc >= 90 ? 'vermilion' : 'matcha'}
                size="md"
              />
            ) : (
              <Sparkles className="h-10 w-10" style={{ color: 'var(--accent-matcha)' }} />
            )}
            <h2 className="font-jp text-2xl font-bold">
              お疲れ様でした！ Session Complete
            </h2>
            <p className="max-w-md text-sm" style={{ color: 'var(--text-secondary)' }}>
              {sessionStats.total > 0
                ? `You completed ${plural(sessionStats.total, 'item')} with ${sessionAcc}% accuracy.`
                : mode === 'lesson' && effectiveJlpt === 'ALL' && lockedLessons > 0
                  ? lockedLessons === 1
                    ? '1 point is waiting on prerequisites — keep reviewing to unlock it.'
                    : `${lockedLessons} points are waiting on prerequisites — keep reviewing to unlock them.`
                  : `No items currently queued in ${mode} mode.`}
            </p>
            <div className="flex flex-wrap justify-center gap-3 pt-2">
              <button
                type="button"
                onClick={() => selectMode('lesson')}
                className="btn-tactile rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
                style={{ backgroundColor: 'var(--accent-indigo)' }}
              >
                Learn New Grammar
              </button>
              <button
                type="button"
                onClick={() => selectMode('cram')}
                className="btn-tactile rounded-xl border px-5 py-2.5 text-sm font-semibold cursor-pointer"
                style={{
                  backgroundColor: 'var(--bg-subtle)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                Practice in Cram Mode
              </button>
            </div>
          </div>
        ) : (
          <>
            {/* Session Badges */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-2">
                {current.is_ghost && (
                  <span
                    className="flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-vermilion-soft)',
                      color: 'var(--accent-vermilion)',
                    }}
                  >
                    <Ghost className="h-3.5 w-3.5" />
                    Ghost Review • Level {current.ghost_level}
                  </span>
                )}
                {current.mode === 'lesson' && (
                  <span
                    className="rounded-full px-3 py-1 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-indigo-soft)',
                      color: 'var(--accent-indigo)',
                    }}
                  >
                    {hasRichLesson
                      ? 'New Lesson — Read, then practice'
                      : 'New Lesson — Study Structure Below, Then Type!'}
                  </span>
                )}
                {current.mode === 'retry' && (
                  <span
                    className="flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-amber-soft)',
                      color: 'var(--accent-amber)',
                    }}
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    Session Retry • No SRS change
                  </span>
                )}
                <span
                  className="font-mono-code rounded-full px-3 py-1 text-xs font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  {current.jlpt_level} • {current.srs_label}
                </span>
                {combo >= 2 && <ComboBadge combo={combo} />}
              </div>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() =>
                    void playSentenceAudio(
                      current.sentence_id,
                      `${current.jp_before}${current.answer}${current.jp_after}`,
                      1.0
                    )
                  }
                  className="btn-tactile flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium cursor-pointer"
                  style={{
                    backgroundColor: 'var(--bg-surface)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                  title="Play Japanese Audio (Space / Ctrl+Space)"
                >
                  <Volume2 className="h-3.5 w-3.5" />
                  Listen
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void playSentenceAudio(
                      current.sentence_id,
                      `${current.jp_before}${current.answer}${current.jp_after}`,
                      0.72
                    )
                  }
                  className="btn-tactile font-mono-code rounded-lg border px-2.5 py-1.5 text-xs font-medium cursor-pointer"
                  style={{
                    backgroundColor: 'var(--bg-surface)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-muted)',
                  }}
                  title="Slow Pronunciation (0.72x)"
                >
                  0.7x
                </button>
              </div>
            </div>

            {/* Rich lesson pre-cloze steps (Learn New with lesson payload) */}
            {inLessonPreCloze && current.lesson && (
              <div
                key={`${cardInstanceKey}:${lessonStep}`}
                className="animate-card-enter flex flex-col gap-6 rounded-2xl border px-5 py-7 sm:px-8"
                style={{
                  backgroundColor: 'var(--bg-surface)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                  <h2 className="font-jp text-2xl font-bold">
                    {current.title}{' '}
                    <span className="font-sans text-base font-medium" style={{ color: 'var(--text-secondary)' }}>
                      — {current.lesson.meaning || current.meaning}
                    </span>
                  </h2>
                  <span
                    className="font-mono-code rounded-md px-2.5 py-1 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--bg-subtle)',
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {lessonStepLabel(lessonStep)}
                  </span>
                </div>

                {lessonStep === 'read' && (
                  <LessonContent
                    lesson={current.lesson}
                    mode="read"
                    furiganaMode={furiganaMode}
                    knownKanji={knownKanji}
                    highlightKnown={highlightKnown}
                  />
                )}
                {lessonStep === 'examples' && (
                  <LessonContent
                    lesson={current.lesson}
                    mode="examples"
                    exampleLimit={4}
                    furiganaMode={furiganaMode}
                    knownKanji={knownKanji}
                    highlightKnown={highlightKnown}
                  />
                )}
                {lessonStep === 'checks' && (
                  <LessonContent
                    lesson={current.lesson}
                    mode="checks"
                    checkLimit={5}
                    checkPicks={checkPicks}
                    onCheckPick={(checkIndex, optionIndex) =>
                      setCheckPicksState((prev) => {
                        const base = prev.cardKey === cardInstanceKey ? prev.picks : {}
                        if (typeof base[checkIndex] === 'number') return prev
                        return {
                          cardKey: cardInstanceKey,
                          picks: { ...base, [checkIndex]: optionIndex },
                        }
                      })
                    }
                    furiganaMode={furiganaMode}
                    knownKanji={knownKanji}
                    highlightKnown={highlightKnown}
                  />
                )}

                <div className="flex justify-end pt-1">
                  <button
                    type="button"
                    disabled={lessonStep === 'checks' && !allChecksAnswered}
                    onClick={() => {
                      const next = nextLessonStep(lessonStep)
                      if (next) {
                        playSfx('step')
                        setLessonStepState({ cardKey: cardInstanceKey, step: next })
                      }
                    }}
                    className="btn-tactile flex items-center gap-1.5 rounded-lg px-5 py-2.5 text-sm font-semibold text-white cursor-pointer disabled:cursor-not-allowed disabled:opacity-50"
                    style={{ backgroundColor: 'var(--accent-indigo)' }}
                  >
                    Continue <ArrowRight className="h-4 w-4" />
                  </button>
                </div>
              </div>
            )}

            {/* Cloze Question Card */}
            {!inLessonPreCloze && (
            <div
              key={cardInstanceKey}
              className="relative overflow-visible animate-card-enter flex flex-col items-center gap-6 rounded-2xl border px-6 py-10 text-center sm:px-12"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-subtle)',
              }}
            >
              <ConfettiBurst burstKey={burstState.key} variant={burstState.variant} />
              <FloatingReward
                rewardKey={reward.key}
                label={reward.label}
                tone={reward.tone}
              />

              {/* Nuance / Tense Hint */}
              <div
                className="font-mono-code rounded-full px-3.5 py-1 text-xs font-semibold"
                style={{
                  backgroundColor: 'var(--accent-indigo-soft)',
                  color: 'var(--accent-indigo)',
                }}
              >
                {current.hint} {showHint ? ` • 「${current.title}」` : ''}
              </div>

              {/* Japanese Cloze Sentence */}
              <div className="font-jp text-2xl leading-[2.3] font-bold sm:text-3xl">
                <RubyText
                  text={current.jp_before}
                  furiganaMode={furiganaMode}
                  knownKanji={knownKanji}
                  highlightKnown={highlightKnown}
                />
                <span
                  key={result ? 'answered' : 'blank'}
                  className={`mx-1.5 inline-block min-w-[96px] rounded-xl border-2 px-4 py-0.5 align-baseline transition-colors ${result?.correct ? 'animate-pop' : ''}`}
                  style={{
                    borderColor: result
                      ? result.correct
                        ? 'var(--accent-matcha)'
                        : 'var(--accent-vermilion)'
                      : 'var(--accent-vermilion)',
                    backgroundColor: result
                      ? result.correct
                        ? 'var(--accent-matcha-soft)'
                        : 'var(--accent-vermilion-soft)'
                      : 'var(--accent-vermilion-soft)',
                    color: result
                      ? result.correct
                        ? 'var(--accent-matcha)'
                        : 'var(--accent-vermilion)'
                      : 'var(--accent-vermilion)',
                  }}
                >
                  {result ? result.expected_answer : inputValue || '＿＿＿＿'}
                </span>
                <RubyText
                  text={current.jp_after}
                  furiganaMode={furiganaMode}
                  knownKanji={knownKanji}
                  highlightKnown={highlightKnown}
                />
              </div>

              {/* English Prompt */}
              <p className="max-w-2xl text-base sm:text-lg" style={{ color: 'var(--text-secondary)' }}>
                {current.english}
              </p>

              {/* Kana IME Input Form */}
              <form onSubmit={handleSubmit} className="w-full max-w-xl">
                <div className={shaking ? 'animate-shake' : undefined}>
                  <div
                    className={`flex flex-wrap items-center justify-end sm:flex-nowrap gap-2 rounded-xl border-2 px-4 py-2.5 transition-colors ${
                      cardFeedbackAnim === 'correct'
                        ? 'animate-correct-glow'
                        : cardFeedbackAnim === 'wrong'
                          ? 'animate-wrong-flash'
                          : ''
                    }`}
                    style={{
                      backgroundColor: 'var(--bg-canvas)',
                      borderColor: result
                        ? result.correct
                          ? 'var(--accent-matcha)'
                          : 'var(--accent-vermilion)'
                        : nuanceShakeHint
                          ? 'var(--accent-amber)'
                          : 'var(--border-subtle)',
                    }}
                  >
                    <input
                      ref={inputRef}
                      type="text"
                      value={inputValue}
                      onChange={handleInputChange}
                      onCompositionStart={handleCompositionStart}
                      onCompositionEnd={handleCompositionEnd}
                      disabled={Boolean(result)}
                      placeholder={REVIEW_PLACEHOLDER}
                      aria-label={REVIEW_PLACEHOLDER}
                      aria-describedby="review-ime-help"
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
                      disabled={submitting}
                      className="btn-tactile shrink-0 flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer"
                      style={{
                        backgroundColor: result
                          ? result.correct
                            ? 'var(--accent-matcha)'
                            : 'var(--accent-vermilion)'
                          : 'var(--accent-vermilion)',
                      }}
                    >
                      {result ? (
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
                  id="review-ime-help"
                  className="mt-2 text-left text-xs"
                  style={{ color: 'var(--text-muted)' }}
                >
                  {getImeHelp(imeMode)}
                </p>

                {/* Action Strip under Input */}
                <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-xs">
                  <div className="flex items-center gap-3">
                    {!result && (
                      <button
                        type="button"
                        onClick={() => {
                          playSfx('pop')
                          setShowHint((h) => !h)
                        }}
                        className="btn-tactile flex items-center gap-1 font-medium hover:underline cursor-pointer"
                        style={{ color: 'var(--text-secondary)' }}
                      >
                        <Eye className="h-3.5 w-3.5" />
                        {showHint ? 'Hide Grammar Hint' : 'Show Grammar Hint'}
                      </button>
                    )}
                    {result &&
                      !result.correct &&
                      result.review_log_id != null &&
                      current.mode !== 'cram' &&
                      current.mode !== 'retry' && (
                      <button
                        type="button"
                        disabled={undoing}
                        onClick={() => void handleUndo()}
                        className="btn-tactile flex items-center gap-1 font-semibold hover:underline cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
                        style={{ color: 'var(--accent-amber)' }}
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                        {undoing ? 'Undoing...' : 'Oops / Typo — Undo & Retry'}
                      </button>
                    )}
                  </div>
                  <span className="font-mono-code text-[11px]" style={{ color: 'var(--text-muted)' }}>
                    Press Enter to {result ? 'continue' : 'submit'}
                  </span>
                </div>
              </form>

              {/* Non-penalizing Almost-Right Nuance Hint Banner */}
              {nuanceShakeHint && !result && (
                <div
                  className="animate-fade-up flex w-full max-w-xl items-center gap-2.5 rounded-xl border px-4 py-3 text-left text-sm font-medium"
                  style={{
                    backgroundColor: 'var(--accent-amber-soft)',
                    borderColor: 'var(--accent-amber)',
                    color: 'var(--accent-amber)',
                  }}
                >
                  <AlertTriangle className="h-4 w-4 shrink-0" />
                  <span>{nuanceShakeHint}</span>
                </div>
              )}

              {/* Result Banner */}
              {result && (
                <div
                  className="animate-fade-up flex w-full max-w-xl flex-wrap items-center justify-between gap-3 rounded-xl px-4 py-3 text-left text-sm"
                  style={{
                    backgroundColor: result.correct
                      ? 'var(--accent-matcha-soft)'
                      : 'var(--accent-vermilion-soft)',
                    color: result.correct ? 'var(--accent-matcha)' : 'var(--accent-vermilion)',
                  }}
                >
                  <div className="flex items-start gap-2.5">
                    {result.correct ? (
                      <CheckCircle2 className="h-5 w-5 shrink-0" />
                    ) : (
                      <XCircle className="h-5 w-5 shrink-0" />
                    )}
                    <div className="flex flex-col gap-0.5">
                      <span className="font-semibold">{result.feedback}</span>
                      {!result.correct && queuedRetryForCurrent && (
                        <span className="text-xs font-medium opacity-90">
                          Queued for a quick retry later in this session.
                        </span>
                      )}
                    </div>
                  </div>
                  {result.alt_answers.length > 0 && (
                    <span className="font-jp text-xs opacity-90">
                      Also valid: {result.alt_answers.slice(0, 3).join(' / ')}
                    </span>
                  )}
                </div>
              )}

              {/* Miss explanation: caution + sentence nuance note (+ lesson mistakes) */}
              {result &&
                !result.correct &&
                (current.caution ||
                  current.nuance_note ||
                  (current.mistakes && current.mistakes.length > 0)) && (
                <div
                  className="animate-fade-up w-full max-w-xl rounded-xl border px-4 py-3 text-left text-sm leading-relaxed"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  {current.caution && (
                    <p>
                      <strong style={{ color: 'var(--text-primary)' }}>Watch out:</strong>{' '}
                      {current.caution}
                    </p>
                  )}
                  {current.nuance_note && (
                    <p className={current.caution ? 'mt-1.5' : undefined}>
                      <strong style={{ color: 'var(--text-primary)' }}>Sentence note:</strong>{' '}
                      {current.nuance_note}
                    </p>
                  )}
                  {current.mistakes && current.mistakes.length > 0 && (
                    <div
                      className={
                        current.caution || current.nuance_note ? 'mt-3 flex flex-col gap-2.5' : 'flex flex-col gap-2.5'
                      }
                    >
                      <strong style={{ color: 'var(--text-primary)' }}>Common mistakes:</strong>
                      {current.mistakes.map((m, i) => (
                        <div key={i} className="flex flex-col gap-1">
                          <div className="flex flex-wrap items-start gap-x-3 gap-y-1 font-jp text-base leading-loose">
                            <span style={{ color: 'var(--accent-vermilion)' }}>
                              ✗{' '}
                              <RubyText
                                text={m.wrong_ruby}
                                furiganaMode={furiganaMode}
                                knownKanji={knownKanji}
                                highlightKnown={highlightKnown}
                              />
                            </span>
                            <span style={{ color: 'var(--accent-matcha)' }}>
                              ✓{' '}
                              <RubyText
                                text={m.right_ruby}
                                furiganaMode={furiganaMode}
                                knownKanji={knownKanji}
                                highlightKnown={highlightKnown}
                              />
                            </span>
                          </div>
                          <p className="text-xs leading-relaxed" style={{ color: 'var(--text-muted)' }}>
                            {m.why}
                          </p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
            )}

            {/* Grammar Breakdown Drawer (lesson without rich content, or after answering / hint) */}
            {(result ||
              showHint ||
              (current.mode === 'lesson' && (!hasRichLesson || lessonStep === 'cloze'))) && (
              <div
                className="animate-fade-up flex flex-col gap-3 rounded-2xl border p-6"
                style={{
                  backgroundColor: 'var(--bg-surface)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="font-jp text-base font-bold">
                    {current.title} — <span className="font-sans font-medium">{current.meaning}</span>
                  </div>
                  <div
                    className="font-mono-code rounded-md px-2.5 py-1 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-indigo-soft)',
                      color: 'var(--accent-indigo)',
                    }}
                  >
                    {current.structure}
                  </div>
                </div>
                <p className="text-sm leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                  {current.nuance}
                </p>
                {current.caution && (
                  <div
                    className="rounded-xl p-3 text-xs leading-relaxed"
                    style={{
                      backgroundColor: 'var(--accent-vermilion-soft)',
                      color: 'var(--text-secondary)',
                    }}
                  >
                    <strong style={{ color: 'var(--accent-vermilion)' }}>Caution:</strong>{' '}
                    {current.caution}
                  </div>
                )}
                <div
                  className="rounded-xl p-3 text-xs leading-relaxed"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  <strong style={{ color: 'var(--text-primary)' }}>Nuance & Contrast:</strong>{' '}
                  {current.confusable_with}
                </div>
                {current.nuance_note && (
                  <div className="text-xs" style={{ color: 'var(--text-muted)' }}>
                    Sentence note: {current.nuance_note}
                  </div>
                )}
              </div>
            )}

            {/* Keyboard Shortcut Legend Strip */}
            <div
              className="flex flex-wrap items-center justify-center gap-x-4 gap-y-2 rounded-xl border px-4 py-2.5 text-[11px]"
              style={{
                backgroundColor: 'var(--bg-surface)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-muted)',
              }}
              aria-label="Keyboard shortcuts"
            >
              <span className="flex items-center gap-1.5">
                <kbd
                  className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  Enter
                </kbd>
                Check/Next
              </span>
              <span aria-hidden="true">•</span>
              <span className="flex items-center gap-1.5">
                <kbd
                  className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  Space
                </kbd>
                Audio
              </span>
              <span aria-hidden="true">•</span>
              <span className="flex items-center gap-1.5">
                <kbd
                  className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  A
                </kbd>
                Hint
              </span>
              <span aria-hidden="true">•</span>
              <span className="flex items-center gap-1.5">
                <kbd
                  className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  F
                </kbd>
                Furigana
              </span>
              <span aria-hidden="true">•</span>
              <span className="flex items-center gap-1.5">
                <kbd
                  className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                  style={{
                    backgroundColor: 'var(--bg-subtle)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  Backspace
                </kbd>
                Undo
              </span>
            </div>
          </>
        )}
      </div>
    </div>
  )
}
