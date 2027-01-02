import React, { useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowLeft,
  BookOpen,
  Check,
  CheckCircle2,
  Compass,
  Ghost,
  KeyRound,
  Keyboard,
  Languages,
  LayoutDashboard,
  Moon,
  RotateCcw,
  Sparkles,
  Sun,
} from 'lucide-react'
import { api } from '../api'
import type { AuthUser, DashboardStats, PlacementQuestion, WaniKaniStatus } from '../types'
import { RubyText } from '../utils/furigana'
import {
  DAILY_GOAL_OPTIONS,
  JLPT_LEVEL_ORDER,
  STUDY_PATHS,
  assignedStageForPlacement,
  buildPlacementSubmissions,
  inferPlacementFromResults,
  nextAdaptiveLevel,
  suggestedLevelForPath,
  type JlptLevel,
  type PlacementAttemptRecord,
  type PlacementOutcome,
} from '../utils/onboarding'
import { plural } from '../utils/plural'
import { applyImeWithCursor, type ImeMode } from '../utils/romaji'
import { playSfx } from '../utils/sfx'
import { ConfettiBurst, HankoStamp } from './DelightEffects'
import { useToast } from './ToastContext'

interface OnboardingWizardProps {
  user: AuthUser
  stats: DashboardStats
  darkMode: boolean
  onToggleDark: () => void
  onCompleted: (nextAction: 'lesson' | 'dashboard') => Promise<void> | void
  onWaniKaniConnected: () => void
}

type WizardStep = 1 | 2 | 3 | 4
type PlacementPhase = 'select' | 'quiz' | 'summary'

export interface PlacementFeedback {
  outcome: Exclude<PlacementOutcome, 'skipped'>
  expected_answer: string | null
  feedback: string
  assignedStage: number | null
  final: boolean
}

const STEP_LABELS: Record<WizardStep, string> = {
  1: 'Study Path',
  2: 'Placement Check',
  3: 'WaniKani Link',
  4: 'Ready to Study',
}

const IME_CYCLE: ImeMode[] = ['hiragana', 'katakana', 'off']
const EMPTY_KNOWN_KANJI = new Set<string>()

const JLPT_ACCENT: Record<string, { color: string; soft: string; label: string }> = {
  N5: { color: 'var(--accent-matcha)', soft: 'var(--accent-matcha-soft)', label: 'Basic' },
  N4: { color: 'var(--accent-indigo)', soft: 'var(--accent-indigo-soft)', label: 'Elementary' },
  N3: { color: 'var(--accent-amber)', soft: 'var(--accent-amber-soft)', label: 'Intermediate' },
  N2: {
    color: 'var(--accent-vermilion)',
    soft: 'var(--accent-vermilion-soft)',
    label: 'Upper-Int.',
  },
  N1: { color: 'var(--wk-purple)', soft: 'var(--wk-purple-soft)', label: 'Advanced' },
}

function getImeLabel(mode: ImeMode): string {
  switch (mode) {
    case 'hiragana':
      return 'あ Hiragana'
    case 'katakana':
      return 'ア Katakana'
    case 'off':
      return 'A Off'
  }
}

function getStageBadgeMeta(stage: number): {
  label: string
  shortLabel: string
  color: string
  soft: string
} {
  switch (stage) {
    case 5:
      return {
        label: 'Guru I (stage 5)',
        shortLabel: 'Guru I',
        color: 'var(--accent-matcha)',
        soft: 'var(--accent-matcha-soft)',
      }
    case 4:
      return {
        label: 'Apprentice IV (stage 4)',
        shortLabel: 'Apprentice IV',
        color: 'var(--accent-matcha)',
        soft: 'var(--accent-matcha-soft)',
      }
    case 2:
      return {
        label: 'Apprentice II (stage 2)',
        shortLabel: 'Apprentice II',
        color: 'var(--accent-amber)',
        soft: 'var(--accent-amber-soft)',
      }
    case 1:
      return {
        label: 'Apprentice I (stage 1) — not skipped to Guru I',
        shortLabel: 'Apprentice I (not Guru I)',
        color: 'var(--accent-vermilion)',
        soft: 'var(--accent-vermilion-soft)',
      }
    default:
      return {
        label: 'New (skipped)',
        shortLabel: 'New (skipped)',
        color: 'var(--text-muted)',
        soft: 'var(--bg-subtle)',
      }
  }
}

function upsertPlacementResult(
  prev: PlacementAttemptRecord[],
  record: PlacementAttemptRecord
): PlacementAttemptRecord[] {
  const idx = prev.findIndex((item) => item.grammar_id === record.grammar_id)
  if (idx === -1) return [...prev, record]
  const next = [...prev]
  next[idx] = record
  return next
}

export const OnboardingWizard: React.FC<OnboardingWizardProps> = ({
  user,
  stats,
  darkMode,
  onToggleDark,
  onCompleted,
  onWaniKaniConnected,
}) => {
  const { toast } = useToast()

  const initialStudyPath = STUDY_PATHS.some((p) => p.id === stats.onboarding.preferred_study_path)
    ? stats.onboarding.preferred_study_path
    : 'JLPT Core'
  const initialDailyGoal = DAILY_GOAL_OPTIONS.includes(stats.onboarding.daily_goal)
    ? stats.onboarding.daily_goal
    : 20

  const [step, setStep] = useState<WizardStep>(1)
  const [studyPath, setStudyPath] = useState<string>(initialStudyPath)
  const [dailyGoal, setDailyGoal] = useState<number>(initialDailyGoal)

  // Step 2: Tested adaptive placement check
  const [questions, setQuestions] = useState<PlacementQuestion[]>([])
  const [loadingQuestions, setLoadingQuestions] = useState(true)
  const [questionsError, setQuestionsError] = useState<string | null>(null)
  const [knownIds, setKnownIds] = useState<Set<number>>(new Set())

  const [placementPhase, setPlacementPhase] = useState<PlacementPhase>('select')
  const [adaptiveStartLevel, setAdaptiveStartLevel] = useState<JlptLevel>(() =>
    suggestedLevelForPath(initialStudyPath)
  )
  const [quizMode, setQuizMode] = useState<'adaptive' | 'selected'>('adaptive')
  const [quizQueue, setQuizQueue] = useState<PlacementQuestion[]>([])
  const [quizIndex, setQuizIndex] = useState(0)
  const [currentAdaptiveLevel, setCurrentAdaptiveLevel] = useState<JlptLevel | null>(null)
  const [testedLevels, setTestedLevels] = useState<Set<string>>(() => new Set())
  const [adaptiveDirection, setAdaptiveDirection] = useState<'none' | 'up' | 'down'>('none')
  const [adaptiveNotice, setAdaptiveNotice] = useState<string | null>(null)
  const [placementResults, setPlacementResults] = useState<PlacementAttemptRecord[]>([])

  // Per-question state
  const [answerInput, setAnswerInput] = useState('')
  const [imeMode, setImeMode] = useState<ImeMode>('hiragana')
  const [attempts, setAttempts] = useState(1)
  const [checking, setChecking] = useState(false)
  const [checkError, setCheckError] = useState<string | null>(null)
  const [pendingFeedback, setPendingFeedback] = useState<PlacementFeedback | null>(null)

  const inputRef = useRef<HTMLInputElement | null>(null)
  const isComposingRef = useRef(false)

  // Step 3: Optional WaniKani API v2 connection
  const [wkToken, setWkToken] = useState('')
  const [connectingWk, setConnectingWk] = useState(false)
  const [wkError, setWkError] = useState<string | null>(null)
  const [connectedWk, setConnectedWk] = useState<WaniKaniStatus | null>(null)

  // Final submission state
  const [submitting, setSubmitting] = useState<'lesson' | 'dashboard' | 'skip' | null>(null)
  const [celebrateKey, setCelebrateKey] = useState(0)

  const goToStep = (nextStep: WizardStep) => {
    setStep(nextStep)
    if (nextStep === 4) {
      playSfx('complete')
      setCelebrateKey((k) => k + 1)
    } else {
      playSfx('step')
    }
  }

  const resetQuestionState = () => {
    setAnswerInput('')
    setAttempts(1)
    setChecking(false)
    setCheckError(null)
    setPendingFeedback(null)
  }

  const loadQuestions = async () => {
    setLoadingQuestions(true)
    setQuestionsError(null)
    try {
      const list = await api.getPlacementQuestions()
      setQuestions(list)
    } catch (err) {
      setQuestionsError(err instanceof Error ? err.message : 'Could not load placement questions.')
    } finally {
      setLoadingQuestions(false)
    }
  }

  useEffect(() => {
    void loadQuestions()
  }, [])

  const placedJlpt = useMemo<JlptLevel>(
    () => (placementResults.length > 0 ? inferPlacementFromResults(questions, placementResults) : 'N5'),
    [questions, placementResults]
  )

  const verifiedCount = useMemo(
    () => placementResults.filter((r) => r.assignedStage >= 4).length,
    [placementResults]
  )

  const practiceCount = useMemo(
    () => placementResults.filter((r) => r.assignedStage <= 2).length,
    [placementResults]
  )

  const groupedQuestions = useMemo(() => {
    const map = new Map<string, PlacementQuestion[]>()
    for (const level of JLPT_LEVEL_ORDER) {
      map.set(level, [])
    }
    for (const q of questions) {
      const bucket = map.get(q.jlpt_level)
      if (bucket) {
        bucket.push(q)
      } else {
        map.set(q.jlpt_level, [q])
      }
    }
    return Array.from(map.entries()).filter(([, items]) => items.length > 0)
  }, [questions])

  const currentQuestion = quizQueue[quizIndex] ?? null

  const effectiveWaniKani: WaniKaniStatus | null = connectedWk?.connected
    ? connectedWk
    : stats.wanikani.connected
      ? stats.wanikani
      : null

  const toggleKnown = (id: number) => {
    playSfx('pop')
    setKnownIds((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const selectAllInLevel = (items: PlacementQuestion[]) => {
    playSfx('pop')
    setKnownIds((prev) => {
      const next = new Set(prev)
      for (const item of items) {
        next.add(item.grammar_id)
      }
      return next
    })
  }

  const clearLevel = (items: PlacementQuestion[]) => {
    playSfx('pop')
    setKnownIds((prev) => {
      const next = new Set(prev)
      for (const item of items) {
        next.delete(item.grammar_id)
      }
      return next
    })
  }

  const focusQuizInput = () => {
    if (typeof window !== 'undefined') {
      window.requestAnimationFrame(() => {
        inputRef.current?.focus()
      })
    }
  }

  const startAdaptiveCheck = () => {
    const levelItems = questions.filter((q) => q.jlpt_level === adaptiveStartLevel)
    if (levelItems.length === 0) return
    playSfx('step')
    setQuizMode('adaptive')
    setQuizQueue(levelItems)
    setQuizIndex(0)
    setCurrentAdaptiveLevel(adaptiveStartLevel)
    setTestedLevels(new Set([adaptiveStartLevel]))
    setAdaptiveDirection('none')
    setAdaptiveNotice(null)
    setPlacementResults([])
    resetQuestionState()
    setPlacementPhase('quiz')
    focusQuizInput()
  }

  const startSelectedCheck = () => {
    const selectedItems = questions.filter((q) => knownIds.has(q.grammar_id))
    if (selectedItems.length === 0) return
    playSfx('step')
    setQuizMode('selected')
    setQuizQueue(selectedItems)
    setQuizIndex(0)
    setCurrentAdaptiveLevel(null)
    setTestedLevels(new Set())
    setAdaptiveDirection('none')
    setAdaptiveNotice(null)
    setPlacementResults([])
    resetQuestionState()
    setPlacementPhase('quiz')
    focusQuizInput()
  }

  const startFreshAtN5 = () => {
    setPlacementResults([])
    setQuizQueue([])
    setQuizIndex(0)
    setCurrentAdaptiveLevel(null)
    setTestedLevels(new Set())
    setAdaptiveDirection('none')
    setAdaptiveNotice(null)
    resetQuestionState()
    setPlacementPhase('select')
    goToStep(3)
  }

  const retakeCheck = () => {
    playSfx('pop')
    setPlacementResults([])
    setQuizQueue([])
    setQuizIndex(0)
    setCurrentAdaptiveLevel(null)
    setTestedLevels(new Set())
    setAdaptiveDirection('none')
    setAdaptiveNotice(null)
    resetQuestionState()
    setPlacementPhase('select')
  }

  const cycleImeMode = () => {
    playSfx('tap')
    setImeMode((prev) => IME_CYCLE[(IME_CYCLE.indexOf(prev) + 1) % IME_CYCLE.length])
  }

  const handleAnswerChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value
    const nativeComposing = Boolean((e.nativeEvent as InputEvent | undefined)?.isComposing)
    if (isComposingRef.current || nativeComposing || imeMode === 'off') {
      setAnswerInput(raw)
      return
    }
    const selectionStart = e.target.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setAnswerInput(value)
    if (typeof window !== 'undefined') {
      window.requestAnimationFrame(() => {
        inputRef.current?.setSelectionRange(cursor, cursor)
      })
    }
  }

  const handleCompositionStart = () => {
    isComposingRef.current = true
  }

  const handleCompositionEnd = (e: React.CompositionEvent<HTMLInputElement>) => {
    isComposingRef.current = false
    const raw = e.currentTarget.value
    if (imeMode === 'off') {
      setAnswerInput(raw)
      return
    }
    const selectionStart = e.currentTarget.selectionStart ?? raw.length
    const { value, cursor } = applyImeWithCursor(raw, selectionStart, imeMode)
    setAnswerInput(value)
    if (typeof window !== 'undefined') {
      window.requestAnimationFrame(() => {
        inputRef.current?.setSelectionRange(cursor, cursor)
      })
    }
  }

  const advanceAfterQuestion = (updatedResults: PlacementAttemptRecord[]) => {
    if (quizIndex + 1 < quizQueue.length) {
      setQuizIndex((prev) => prev + 1)
      resetQuestionState()
      focusQuizInput()
      return
    }

    if (quizMode === 'adaptive' && currentAdaptiveLevel) {
      const passedInLevel = updatedResults.filter(
        (r) => r.jlpt_level === currentAdaptiveLevel && r.outcome === 'correct'
      ).length
      const nextLvl = nextAdaptiveLevel(
        currentAdaptiveLevel,
        passedInLevel,
        quizQueue.length,
        testedLevels,
        adaptiveDirection
      )
      if (nextLvl) {
        const nextItems = questions.filter((q) => q.jlpt_level === nextLvl)
        if (nextItems.length > 0) {
          const direction =
            JLPT_LEVEL_ORDER.indexOf(nextLvl) > JLPT_LEVEL_ORDER.indexOf(currentAdaptiveLevel)
              ? 'up'
              : 'down'
          setQuizQueue(nextItems)
          setQuizIndex(0)
          setCurrentAdaptiveLevel(nextLvl)
          setTestedLevels((prev) => new Set([...prev, nextLvl]))
          setAdaptiveDirection(direction)
          setAdaptiveNotice(
            direction === 'up' ? `Stepping up to ${nextLvl}` : `Stepping down to ${nextLvl}`
          )
          resetQuestionState()
          playSfx('step')
          focusQuizInput()
          return
        }
      }
    }

    playSfx('step')
    setPlacementPhase('summary')
  }

  const handleCheckAnswer = async () => {
    const q = currentQuestion
    const trimmed = answerInput.trim()
    if (!q || !trimmed || checking || pendingFeedback?.final) return

    setChecking(true)
    setCheckError(null)
    try {
      const res = await api.checkPlacementAnswer({
        grammar_id: q.grammar_id,
        sentence_id: q.sentence_id ?? 0,
        user_input: trimmed,
      })
      if (res.outcome === 'almost' && attempts === 1) {
        setAttempts(2)
        setPendingFeedback({
          outcome: res.outcome,
          expected_answer: null,
          feedback: res.feedback,
          assignedStage: null,
          final: false,
        })
        playSfx('almost')
      } else {
        const assignedStage = assignedStageForPlacement(res.outcome, attempts)
        const record: PlacementAttemptRecord = {
          grammar_id: q.grammar_id,
          sentence_id: q.sentence_id ?? 0,
          jlpt_level: q.jlpt_level,
          user_input: trimmed,
          attempts,
          outcome: res.outcome,
          assignedStage,
        }
        setPlacementResults((prev) => upsertPlacementResult(prev, record))
        setPendingFeedback({
          outcome: res.outcome,
          expected_answer: res.expected_answer,
          feedback: res.feedback,
          assignedStage,
          final: true,
        })
        playSfx(res.outcome === 'correct' ? 'correct' : res.outcome === 'almost' ? 'almost' : 'wrong')
      }
    } catch (err) {
      setCheckError(err instanceof Error ? err.message : 'Failed to check answer. Please try again.')
    } finally {
      setChecking(false)
    }
  }

  const handleSkipQuestion = () => {
    const q = currentQuestion
    if (!q || checking || pendingFeedback?.final) return
    playSfx('tap')
    const record: PlacementAttemptRecord = {
      grammar_id: q.grammar_id,
      sentence_id: q.sentence_id ?? 0,
      jlpt_level: q.jlpt_level,
      user_input: '',
      attempts,
      outcome: 'skipped',
      assignedStage: 0,
    }
    const nextResults = upsertPlacementResult(placementResults, record)
    setPlacementResults(nextResults)
    advanceAfterQuestion(nextResults)
  }

  const handleFinishEarly = () => {
    playSfx('step')
    setPlacementPhase('summary')
  }

  const handleNextQuestion = () => {
    if (!pendingFeedback?.final) return
    playSfx('tap')
    advanceAfterQuestion(placementResults)
  }

  useEffect(() => {
    if (step !== 2 || placementPhase !== 'quiz' || !pendingFeedback?.final) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Enter') return
      const target = e.target as HTMLElement | null
      if (target && (target.tagName === 'BUTTON' || target.tagName === 'A')) return
      e.preventDefault()
      advanceAfterQuestion(placementResults)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  })

  const handleConnectWaniKani = async (e: React.FormEvent) => {
    e.preventDefault()
    const trimmed = wkToken.trim()
    if (!trimmed || connectingWk) return
    setConnectingWk(true)
    setWkError(null)
    try {
      const res = await api.connectWaniKani(trimmed)
      setConnectedWk(res)
      setWkToken('')
      onWaniKaniConnected()
      playSfx('save')
      toast.success(
        `Connected WaniKani as ${res.username || 'learner'} (Level ${res.level})! Background kanji sync started.`
      )
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to connect WaniKani token.'
      setWkError(msg)
      toast.error(msg)
    } finally {
      setConnectingWk(false)
    }
  }

  const handleSkipSetup = async () => {
    if (submitting) return
    setSubmitting('skip')
    try {
      await api.completeOnboarding({
        study_path: 'JLPT Core',
        placement_jlpt: 'N5',
        daily_goal: 20,
        known_grammar_ids: [],
        placement_answers: [],
      })
      toast.info('Setup skipped — starting fresh on JLPT Core (N5).')
      await onCompleted('dashboard')
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to skip setup.'
      toast.error(msg)
    } finally {
      setSubmitting(null)
    }
  }

  const handleFinish = async (nextAction: 'lesson' | 'dashboard') => {
    if (submitting) return
    setSubmitting(nextAction)
    try {
      await api.completeOnboarding({
        study_path: studyPath,
        placement_jlpt: placedJlpt,
        daily_goal: dailyGoal,
        known_grammar_ids: [],
        placement_answers: buildPlacementSubmissions(placementResults),
      })
      playSfx('save')
      toast.success('Study profile ready — がんばって！')
      await onCompleted(nextAction)
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to save onboarding settings.'
      toast.error(msg)
    } finally {
      setSubmitting(null)
    }
  }

  const busy = submitting !== null

  return (
    <div
      className="min-h-screen flex flex-col transition-colors"
      style={{ backgroundColor: 'var(--bg-canvas)', color: 'var(--text-primary)' }}
    >
      {/* Minimal Top Bar */}
      <header
        className="sticky top-0 z-20 w-full border-b"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: 'var(--border-subtle)',
        }}
      >
        <div className="mx-auto flex h-[64px] max-w-4xl items-center justify-between gap-4 px-4 sm:px-8">
          <div className="flex items-center gap-3">
            <div
              className="hanko-hover flex h-[34px] w-[34px] items-center justify-center rounded-lg font-jp text-lg font-bold text-white shadow-xs"
              style={{ backgroundColor: 'var(--accent-vermilion)' }}
            >
              文
            </div>
            <div className="flex flex-col text-left">
              <span className="text-[16px] font-bold leading-tight tracking-tight">BunAmateur</span>
              <span
                className="font-mono-code text-[10px] tracking-wider uppercase"
                style={{ color: 'var(--text-muted)' }}
              >
                Setup Wizard
              </span>
            </div>
          </div>

          <div className="hidden sm:flex items-center gap-2">
            <span
              className="font-mono-code rounded-full px-3 py-1 text-xs font-semibold"
              style={{
                backgroundColor: 'var(--bg-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              Step {step} of 4 · {STEP_LABELS[step]}
            </span>
          </div>

          <div className="flex items-center gap-2.5">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleSkipSetup()}
              className="btn-tactile rounded-lg px-2.5 py-1.5 text-xs font-semibold transition-opacity hover:opacity-80 disabled:opacity-50 cursor-pointer"
              style={{ color: 'var(--text-muted)' }}
            >
              {submitting === 'skip' ? 'Skipping...' : 'Skip Setup'}
            </button>
            <button
              type="button"
              onClick={onToggleDark}
              className="btn-tactile flex h-9 w-9 items-center justify-center rounded-lg border transition-colors cursor-pointer"
              style={{
                borderColor: 'var(--border-subtle)',
                backgroundColor: 'var(--bg-subtle)',
                color: 'var(--text-secondary)',
              }}
              title={darkMode ? 'Switch to Washi Light Mode' : 'Switch to Sumi Dark Mode'}
              aria-label={darkMode ? 'Switch to Washi Light Mode' : 'Switch to Sumi Dark Mode'}
            >
              {darkMode ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
          </div>
        </div>

        {/* 4-segment Progress Rail */}
        <div className="mx-auto max-w-4xl px-4 pb-2.5 sm:px-8">
          <div className="mb-1.5 flex items-center justify-between text-[11px] sm:hidden">
            <span className="font-mono-code font-semibold" style={{ color: 'var(--text-secondary)' }}>
              Step {step} of 4
            </span>
            <span style={{ color: 'var(--text-muted)' }}>{STEP_LABELS[step]}</span>
          </div>
          <div className="grid grid-cols-4 gap-2">
            {([1, 2, 3, 4] as const).map((idx) => (
              <div
                key={idx}
                className="h-1.5 rounded-full transition-colors duration-300"
                style={{
                  backgroundColor:
                    idx < step
                      ? 'var(--accent-matcha)'
                      : idx === step
                        ? 'var(--accent-vermilion)'
                        : 'var(--bg-subtle)',
                }}
              />
            ))}
          </div>
        </div>
      </header>

      {/* Centered Wizard Surface */}
      <main className="mx-auto flex w-full max-w-4xl flex-1 flex-col justify-center px-4 py-8 sm:px-8 sm:py-10">
        <div
          className="relative overflow-hidden rounded-2xl border p-6 sm:p-8 shadow-xs"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <ConfettiBurst burstKey={celebrateKey} variant="celebration" />
          <div key={step} className="animate-card-enter flex flex-col gap-6">
            {/* STEP 1 — WELCOME & STUDY PATH */}
          {step === 1 && (
            <>
              <div className="flex flex-col gap-2">
                <div className="flex items-center gap-2">
                  <span
                    className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-vermilion-soft)',
                      color: 'var(--accent-vermilion)',
                    }}
                  >
                    <Compass className="h-3.5 w-3.5" />
                    Step 1 of 4
                  </span>
                </div>
                <h1 className="font-jp text-2xl font-bold tracking-tight sm:text-3xl">
                  ようこそ, {user.username}!
                </h1>
                <p className="text-sm leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                  Master Japanese grammar through active fill-in-the-blank recall powered by a{' '}
                  <strong>12-stage SRS</strong> and adaptive{' '}
                  <strong style={{ color: 'var(--accent-vermilion)' }}>Ghost Reviews</strong> that
                  gently drill missed grammar until it sticks.
                </p>
              </div>

              {/* Compact Feature Highlights */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div
                  className="flex items-start gap-3 rounded-xl border p-3.5"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                  }}
                >
                  <Sparkles
                    className="mt-0.5 h-4 w-4 shrink-0"
                    style={{ color: 'var(--accent-indigo)' }}
                  />
                  <div>
                    <div className="text-xs font-bold">12-Stage Spaced Repetition</div>
                    <p className="mt-0.5 text-xs" style={{ color: 'var(--text-secondary)' }}>
                      Progress from Apprentice to Burned across N5–N1 with nuance-aware grading.
                    </p>
                  </div>
                </div>
                <div
                  className="flex items-start gap-3 rounded-xl border p-3.5"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                  }}
                >
                  <Ghost
                    className="mt-0.5 h-4 w-4 shrink-0"
                    style={{ color: 'var(--accent-vermilion)' }}
                  />
                  <div>
                    <div className="text-xs font-bold">Adaptive Ghost Reviews</div>
                    <p className="mt-0.5 text-xs" style={{ color: 'var(--text-secondary)' }}>
                      Missed sentences spawn targeted mini-reviews without derailing your main queue.
                    </p>
                  </div>
                </div>
              </div>

              {/* Study Path Cards */}
              <div className="flex flex-col gap-2.5">
                <div className="flex items-center justify-between">
                  <h2 className="text-sm font-bold">Choose your Study Path</h2>
                  <span className="text-xs" style={{ color: 'var(--text-muted)' }}>
                    Changeable anytime on your dashboard
                  </span>
                </div>
                <p className="text-xs" style={{ color: 'var(--text-muted)' }}>
                  Paths only prioritise extra topics outside the core curriculum units. Core units always follow the curriculum order.
                </p>
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
                  {STUDY_PATHS.map((p) => {
                    const active = studyPath === p.id
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => {
                          playSfx('pop')
                          setStudyPath(p.id)
                          if (
                            placementPhase === 'select' &&
                            placementResults.length === 0 &&
                            quizQueue.length === 0
                          ) {
                            setAdaptiveStartLevel(suggestedLevelForPath(p.id))
                          }
                        }}
                        className="btn-tactile flex flex-col gap-1.5 rounded-xl border p-4 text-left transition-colors cursor-pointer"
                        style={{
                          backgroundColor: active
                            ? 'var(--accent-indigo-soft)'
                            : 'var(--bg-canvas)',
                          borderColor: active ? 'var(--accent-indigo)' : 'var(--border-subtle)',
                        }}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span
                            className="text-sm font-bold"
                            style={{
                              color: active ? 'var(--accent-indigo)' : 'var(--text-primary)',
                            }}
                          >
                            {p.label}
                          </span>
                          <span
                            className="font-mono-code rounded-full px-2 py-0.5 text-[10px] font-semibold"
                            style={{
                              backgroundColor: active ? 'var(--accent-indigo)' : 'var(--bg-subtle)',
                              color: active ? '#ffffff' : 'var(--text-secondary)',
                            }}
                          >
                            {p.badge}
                          </span>
                        </div>
                        <span
                          className="text-xs leading-relaxed"
                          style={{ color: 'var(--text-secondary)' }}
                        >
                          {p.desc}
                        </span>
                      </button>
                    )
                  })}
                </div>
              </div>

              {/* Daily Goal Pills */}
              <div className="flex flex-col gap-2.5">
                <h2 className="text-sm font-bold">Daily Review Goal</h2>
                <div className="flex flex-wrap items-center gap-2">
                  {DAILY_GOAL_OPTIONS.map((goal) => {
                    const active = dailyGoal === goal
                    return (
                      <button
                        key={goal}
                        type="button"
                        onClick={() => {
                          playSfx('pop')
                          setDailyGoal(goal)
                        }}
                        className="btn-tactile font-mono-code rounded-full border px-4 py-2 text-xs font-semibold transition-colors cursor-pointer"
                        style={{
                          backgroundColor: active
                            ? 'var(--accent-vermilion)'
                            : 'var(--bg-canvas)',
                          borderColor: active ? 'var(--accent-vermilion)' : 'var(--border-subtle)',
                          color: active ? '#ffffff' : 'var(--text-primary)',
                        }}
                      >
                        {goal} / day
                      </button>
                    )
                  })}
                </div>
              </div>

              {/* Step 1 Footer CTA */}
              <div
                className="flex items-center justify-end border-t pt-5"
                style={{ borderColor: 'var(--border-subtle)' }}
              >
                <button
                  type="button"
                  onClick={() => goToStep(2)}
                  className="btn-tactile inline-flex items-center gap-2 rounded-xl px-5 py-3 text-sm font-semibold text-white shadow-xs transition-transform active:scale-[0.98] cursor-pointer"
                  style={{ backgroundColor: 'var(--accent-vermilion)' }}
                >
                  <span>Continue to Placement Check →</span>
                </button>
              </div>
            </>
          )}

          {/* STEP 2 — TESTED ADAPTIVE PLACEMENT CHECK */}
          {step === 2 && placementPhase === 'select' && (
            <>
              <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="flex flex-col gap-1.5">
                  <span
                    className="inline-flex w-fit items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-indigo-soft)',
                      color: 'var(--accent-indigo)',
                    }}
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    Step 2 of 4 · Tested Placement Check
                  </span>
                  <h1 className="text-xl font-bold tracking-tight sm:text-2xl">
                    Test your starting level
                  </h1>
                  <p className="text-xs leading-relaxed sm:text-sm" style={{ color: 'var(--text-secondary)' }}>
                    Ticked grammar points are verified with a quick 1-sentence fill-in-the-blank:
                    correct on 1st try → <strong>Guru I</strong>, correct on retry →{' '}
                    <strong>Apprentice IV</strong>, almost → <strong>Apprentice II</strong>, missed
                    → <strong>Apprentice I</strong>, skipped → <strong>New</strong> — never Guru I
                    unless verified.
                  </p>
                </div>

                {/* Live Selection / Verified Pill */}
                <div
                  className="font-mono-code inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-xs font-semibold shrink-0"
                  style={{
                    backgroundColor: 'var(--accent-matcha-soft)',
                    borderColor: 'var(--accent-matcha)',
                    color: 'var(--accent-matcha)',
                  }}
                >
                  <span>
                    {placementResults.length > 0
                      ? `Verified Level: ${placedJlpt} • ${placementResults.length} checked`
                      : knownIds.size > 0
                        ? `${knownIds.size} selected to verify`
                        : `Adaptive start: ${adaptiveStartLevel}`}
                  </span>
                </div>
              </div>

              {/* Adaptive Level Check Bar */}
              <div
                className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border p-4"
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <div className="flex flex-col gap-1.5">
                  <span className="text-xs font-bold">Adaptive Level Check</span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {JLPT_LEVEL_ORDER.map((lvl) => {
                      const active = adaptiveStartLevel === lvl
                      const accent = JLPT_ACCENT[lvl] ?? {
                        color: 'var(--accent-indigo)',
                        soft: 'var(--accent-indigo-soft)',
                        label: '',
                      }
                      return (
                        <button
                          key={lvl}
                          type="button"
                          onClick={() => {
                            playSfx('pop')
                            setAdaptiveStartLevel(lvl)
                          }}
                          className="btn-tactile font-mono-code rounded-full border px-3 py-1 text-xs font-bold transition-colors cursor-pointer"
                          style={{
                            backgroundColor: active ? accent.color : 'var(--bg-surface)',
                            borderColor: active ? accent.color : 'var(--border-subtle)',
                            color: active ? '#ffffff' : 'var(--text-secondary)',
                          }}
                        >
                          {lvl}
                        </button>
                      )
                    })}
                  </div>
                </div>

                <button
                  type="button"
                  disabled={
                    loadingQuestions ||
                    !questions.some((q) => q.jlpt_level === adaptiveStartLevel)
                  }
                  onClick={startAdaptiveCheck}
                  className="btn-tactile shrink-0 rounded-xl px-4 py-2.5 text-xs font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-50 cursor-pointer"
                  style={{ backgroundColor: 'var(--accent-indigo)' }}
                >
                  {`Start Adaptive Check (${adaptiveStartLevel})`}
                </button>
              </div>

              {loadingQuestions ? (
                <div
                  className="rounded-xl border py-12 text-center text-sm"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-muted)',
                  }}
                >
                  Loading JLPT placement grammar...
                </div>
              ) : questionsError ? (
                <div
                  className="flex flex-col items-center gap-3 rounded-xl border p-6 text-center"
                  style={{
                    backgroundColor: 'var(--accent-vermilion-soft)',
                    borderColor: 'var(--accent-vermilion)',
                  }}
                >
                  <p className="text-sm font-medium" style={{ color: 'var(--accent-vermilion)' }}>
                    {questionsError}
                  </p>
                  <button
                    type="button"
                    onClick={() => void loadQuestions()}
                    className="btn-tactile rounded-lg px-4 py-1.5 text-xs font-semibold text-white cursor-pointer"
                    style={{ backgroundColor: 'var(--accent-vermilion)' }}
                  >
                    Retry
                  </button>
                </div>
              ) : (
                <div className="flex max-h-[420px] flex-col gap-5 overflow-y-auto pr-1">
                  {groupedQuestions.map(([level, items]) => {
                    const accent = JLPT_ACCENT[level] ?? {
                      color: 'var(--accent-indigo)',
                      soft: 'var(--accent-indigo-soft)',
                      label: '',
                    }
                    const selectedInLevel = items.filter((q) => knownIds.has(q.grammar_id)).length
                    const allSelected = selectedInLevel === items.length && items.length > 0

                    return (
                      <div key={level} className="flex flex-col gap-2.5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <span
                              className="font-mono-code rounded-md px-2 py-0.5 text-xs font-bold"
                              style={{
                                backgroundColor: accent.soft,
                                color: accent.color,
                              }}
                            >
                              {level}
                            </span>
                            {accent.label && (
                              <span
                                className="text-xs font-semibold"
                                style={{ color: 'var(--text-secondary)' }}
                              >
                                {accent.label}
                              </span>
                            )}
                            <span
                              className="font-mono-code text-[11px]"
                              style={{ color: 'var(--text-muted)' }}
                            >
                              {`(${selectedInLevel}/${items.length})`}
                            </span>
                          </div>

                          <div className="flex items-center gap-2">
                            {!allSelected && (
                              <button
                                type="button"
                                onClick={() => selectAllInLevel(items)}
                                className="btn-tactile rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition-opacity hover:opacity-80 cursor-pointer"
                                style={{
                                  backgroundColor: 'var(--bg-canvas)',
                                  borderColor: 'var(--border-subtle)',
                                  color: 'var(--text-secondary)',
                                }}
                              >
                                {`Select all ${level}`}
                              </button>
                            )}
                            {selectedInLevel > 0 && (
                              <button
                                type="button"
                                onClick={() => clearLevel(items)}
                                className="btn-tactile rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition-opacity hover:opacity-80 cursor-pointer"
                                style={{
                                  backgroundColor: 'var(--bg-subtle)',
                                  borderColor: 'var(--border-subtle)',
                                  color: 'var(--text-muted)',
                                }}
                              >
                                Clear
                              </button>
                            )}
                          </div>
                        </div>

                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                          {items.map((q) => {
                            const checked = knownIds.has(q.grammar_id)
                            return (
                              <button
                                key={q.grammar_id}
                                type="button"
                                onClick={() => toggleKnown(q.grammar_id)}
                                className="btn-tactile flex items-start gap-3 rounded-xl border p-3 text-left transition-colors cursor-pointer"
                                style={{
                                  backgroundColor: checked
                                    ? 'var(--accent-matcha-soft)'
                                    : 'var(--bg-canvas)',
                                  borderColor: checked
                                    ? 'var(--accent-matcha)'
                                    : 'var(--border-subtle)',
                                }}
                              >
                                <span
                                  className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md border"
                                  style={{
                                    backgroundColor: checked
                                      ? 'var(--accent-matcha)'
                                      : 'transparent',
                                    borderColor: checked
                                      ? 'var(--accent-matcha)'
                                      : 'var(--border-subtle)',
                                    color: '#ffffff',
                                  }}
                                >
                                  {checked && <Check className="h-3.5 w-3.5" />}
                                </span>
                                <div className="min-w-0 flex-1">
                                  <div className="flex items-center justify-between gap-2">
                                    <span className="font-jp text-sm font-bold">{q.title}</span>
                                    <span
                                      className="font-mono-code shrink-0 text-[10px]"
                                      style={{ color: 'var(--text-muted)' }}
                                    >
                                      {q.study_path}
                                    </span>
                                  </div>
                                  <div
                                    className="text-xs"
                                    style={{ color: 'var(--text-secondary)' }}
                                  >
                                    {q.meaning}
                                  </div>
                                  <div
                                    className="mt-1 truncate text-xs italic"
                                    style={{ color: 'var(--text-muted)' }}
                                  >
                                    {q.sample_en}
                                  </div>
                                </div>
                              </button>
                            )
                          })}
                        </div>
                      </div>
                    )
                  })}
                </div>
              )}

              {/* Step 2 Footer Navigation */}
              <div
                className="flex flex-wrap items-center justify-between gap-3 border-t pt-5"
                style={{ borderColor: 'var(--border-subtle)' }}
              >
                <button
                  type="button"
                  onClick={() => goToStep(1)}
                  className="btn-tactile inline-flex items-center gap-1.5 rounded-xl border px-4 py-2.5 text-xs font-semibold transition-opacity hover:opacity-85 cursor-pointer"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    backgroundColor: 'var(--bg-subtle)',
                    color: 'var(--text-primary)',
                  }}
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  Back
                </button>

                <div className="flex flex-wrap items-center gap-2.5">
                  {placementResults.length > 0 && (
                    <button
                      type="button"
                      onClick={() => {
                        playSfx('step')
                        setPlacementPhase('summary')
                      }}
                      className="btn-tactile inline-flex items-center gap-1.5 rounded-xl border px-4 py-2.5 text-xs font-semibold transition-opacity hover:opacity-85 cursor-pointer"
                      style={{
                        borderColor: 'var(--border-subtle)',
                        backgroundColor: 'var(--bg-subtle)',
                        color: 'var(--text-primary)',
                      }}
                    >
                      View Results
                    </button>
                  )}

                  {knownIds.size > 0 ? (
                    <button
                      type="button"
                      onClick={startSelectedCheck}
                      className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
                      style={{ backgroundColor: 'var(--accent-vermilion)' }}
                    >
                      <span>{`Verify ${knownIds.size} selected →`}</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={startFreshAtN5}
                      className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
                      style={{ backgroundColor: 'var(--accent-vermilion)' }}
                    >
                      <span>Start fresh at N5 →</span>
                    </button>
                  )}
                </div>
              </div>
            </>
          )}

          {step === 2 && placementPhase === 'quiz' && currentQuestion && (
            <PlacementClozeCard
              question={currentQuestion}
              quizIndex={quizIndex}
              quizTotal={quizQueue.length}
              quizMode={quizMode}
              currentAdaptiveLevel={currentAdaptiveLevel}
              adaptiveNotice={adaptiveNotice}
              answerInput={answerInput}
              imeMode={imeMode}
              checking={checking}
              checkError={checkError}
              pendingFeedback={pendingFeedback}
              isLastInQueue={quizIndex + 1 >= quizQueue.length}
              inputRef={inputRef}
              onAnswerChange={handleAnswerChange}
              onCompositionStart={handleCompositionStart}
              onCompositionEnd={handleCompositionEnd}
              onCycleIme={cycleImeMode}
              onCheckAnswer={() => void handleCheckAnswer()}
              onNext={handleNextQuestion}
              onSkip={handleSkipQuestion}
              onFinishEarly={handleFinishEarly}
            />
          )}

          {step === 2 && placementPhase === 'summary' && (
            <PlacementSummaryPanel
              questions={questions}
              results={placementResults}
              onRetake={retakeCheck}
              onContinue={() => goToStep(3)}
            />
          )}

          {/* STEP 3 — OPTIONAL WANIKANI SMART FURIGANA */}
          {step === 3 && (
            <>
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center gap-2">
                  <span
                    className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                    style={{
                      backgroundColor: 'var(--wk-pink-soft)',
                      color: 'var(--wk-pink)',
                    }}
                  >
                    <Languages className="h-3.5 w-3.5" />
                    Step 3 of 4 · Optional
                  </span>
                </div>
                <h1 className="text-xl font-bold tracking-tight sm:text-2xl">
                  WaniKani Smart Furigana
                </h1>
                <p className="text-sm leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                  Link a read-only WaniKani API v2 token to automatically hide furigana on kanji you
                  have already reached Guru+ on. Your WaniKani level is used only for reading and
                  furigana defaults — it never skips grammar lessons. Completely optional — you can
                  always connect or adjust this later in <strong>Account Settings → WaniKani</strong>.
                </p>
              </div>

              {effectiveWaniKani ? (
                <div
                  className="flex items-center gap-3.5 rounded-2xl border p-5"
                  style={{
                    backgroundColor: 'var(--accent-matcha-soft)',
                    borderColor: 'var(--accent-matcha)',
                  }}
                >
                  <CheckCircle2
                    className="h-6 w-6 shrink-0"
                    style={{ color: 'var(--accent-matcha)' }}
                  />
                  <div className="flex flex-col gap-0.5">
                    <div
                      className="text-sm font-bold"
                      style={{ color: 'var(--accent-matcha)' }}
                    >
                      Connected as {effectiveWaniKani.username || 'WaniKani user'} (Level{' '}
                      {effectiveWaniKani.level})
                    </div>
                    <p className="text-xs" style={{ color: 'var(--text-secondary)' }}>
                      Smart Furigana is enabled and your known kanji are syncing in the background.
                    </p>
                  </div>
                </div>
              ) : (
                <form
                  onSubmit={handleConnectWaniKani}
                  className="flex flex-col gap-4 rounded-2xl border p-5"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                  }}
                >
                  <div>
                    <label
                      htmlFor="onboarding-wk-token"
                      className="mb-1.5 block text-xs font-semibold"
                      style={{ color: 'var(--text-secondary)' }}
                    >
                      WaniKani API v2 Personal Access Token (Read-Only)
                    </label>
                    <div className="flex flex-col gap-2.5 sm:flex-row">
                      <div
                        className="flex flex-1 items-center gap-2.5 rounded-xl border px-3.5 py-2.5"
                        style={{
                          backgroundColor: 'var(--bg-surface)',
                          borderColor: 'var(--border-subtle)',
                        }}
                      >
                        <KeyRound
                          className="h-4 w-4 shrink-0"
                          style={{ color: 'var(--text-muted)' }}
                        />
                        <input
                          id="onboarding-wk-token"
                          type="password"
                          value={wkToken}
                          onChange={(e) => {
                            setWkToken(e.target.value)
                            setWkError(null)
                          }}
                          placeholder="Paste your WaniKani API v2 token..."
                          autoComplete="off"
                          className="font-mono-code w-full bg-transparent text-xs outline-none"
                          style={{ color: 'var(--text-primary)' }}
                        />
                      </div>
                      <button
                        type="submit"
                        disabled={connectingWk || !wkToken.trim()}
                        className="btn-tactile shrink-0 rounded-xl px-5 py-2.5 text-xs font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-50 cursor-pointer"
                        style={{ backgroundColor: 'var(--wk-pink)' }}
                      >
                        {connectingWk ? 'Connecting...' : 'Connect WaniKani'}
                      </button>
                    </div>
                    <p className="mt-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                      Generate a read-only token from your WaniKani account settings under{' '}
                      <span className="font-mono-code">API Tokens</span>. BunAmateur never modifies
                      your WaniKani data.
                    </p>
                  </div>

                  {wkError && (
                    <div
                      className="rounded-xl border px-3.5 py-2.5 text-xs font-medium"
                      style={{
                        backgroundColor: 'var(--accent-vermilion-soft)',
                        borderColor: 'var(--accent-vermilion)',
                        color: 'var(--accent-vermilion)',
                      }}
                    >
                      {wkError}
                    </div>
                  )}
                </form>
              )}

              {/* Step 3 Footer Navigation */}
              <div
                className="flex flex-wrap items-center justify-between gap-3 border-t pt-5"
                style={{ borderColor: 'var(--border-subtle)' }}
              >
                <button
                  type="button"
                  onClick={() => goToStep(2)}
                  className="btn-tactile inline-flex items-center gap-1.5 rounded-xl border px-4 py-2.5 text-xs font-semibold transition-opacity hover:opacity-85 cursor-pointer"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    backgroundColor: 'var(--bg-subtle)',
                    color: 'var(--text-primary)',
                  }}
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  Back
                </button>

                <button
                  type="button"
                  onClick={() => goToStep(4)}
                  className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold transition-opacity hover:opacity-90 cursor-pointer"
                  style={
                    effectiveWaniKani
                      ? { backgroundColor: 'var(--accent-vermilion)', color: '#ffffff' }
                      : {
                          backgroundColor: 'var(--accent-indigo)',
                          color: '#ffffff',
                        }
                  }
                >
                  <span>{effectiveWaniKani ? 'Continue →' : 'Skip for now →'}</span>
                </button>
              </div>
            </>
          )}

          {/* STEP 4 — READY TO STUDY */}
          {step === 4 && (
            <>
              <div className="flex items-start justify-between gap-4">
                <div className="flex flex-col gap-1.5">
                  <span
                    className="inline-flex w-fit items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                    style={{
                      backgroundColor: 'var(--accent-matcha-soft)',
                      color: 'var(--accent-matcha)',
                    }}
                  >
                    <CheckCircle2 className="h-3.5 w-3.5" />
                    Step 4 of 4 · All Set
                  </span>
                  <h1 className="font-jp text-2xl font-bold tracking-tight sm:text-3xl">
                    準備完了 — Ready to Study!
                  </h1>
                  <p className="text-sm leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                    Here is your personalized BunAmateur study plan. Jump straight into your first
                    grammar lesson or head to your dashboard to explore.
                  </p>
                </div>
                <div className="shrink-0">
                  <HankoStamp kanji="始" sublabel="READY" tone="vermilion" size="sm" />
                </div>
              </div>

              {/* Summary Card */}
              <div
                className="grid grid-cols-1 gap-3 rounded-2xl border p-5 sm:grid-cols-2"
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <SummaryItem label="Study Path" value={studyPath} />
                <SummaryItem label="Daily Review Goal" value={`${plural(dailyGoal, 'review')} / day`} mono />
                <SummaryItem
                  label="Starting JLPT Level"
                  value={placedJlpt}
                  mono
                  accent="var(--accent-indigo)"
                />
                <SummaryItem
                  label="Placement Summary"
                  value={
                    placementResults.length > 0
                      ? `${verifiedCount} verified known (Guru I/Apprentice IV) · ${practiceCount} kept for practice`
                      : '0 points (fresh start)'
                  }
                  mono
                />
                <div className="sm:col-span-2">
                  <SummaryItem
                    label="WaniKani Smart Furigana"
                    value={
                      effectiveWaniKani
                        ? `Connected as ${effectiveWaniKani.username || 'learner'} (Level ${effectiveWaniKani.level})`
                        : 'Not connected — you can link anytime in Account Settings'
                    }
                    accent={effectiveWaniKani ? 'var(--accent-matcha)' : undefined}
                  />
                </div>
              </div>

              {/* Step 4 Footer CTAs */}
              <div
                className="flex flex-wrap items-center justify-between gap-3 border-t pt-5"
                style={{ borderColor: 'var(--border-subtle)' }}
              >
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => goToStep(3)}
                  className="btn-tactile inline-flex items-center gap-1.5 rounded-xl border px-4 py-2.5 text-xs font-semibold transition-opacity hover:opacity-85 disabled:opacity-50 cursor-pointer"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    backgroundColor: 'var(--bg-subtle)',
                    color: 'var(--text-primary)',
                  }}
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  Back
                </button>

                <div className="flex flex-wrap items-center gap-2.5">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleFinish('dashboard')}
                    className="btn-tactile inline-flex items-center gap-2 rounded-xl border px-4 py-3 text-sm font-semibold transition-opacity hover:opacity-85 disabled:opacity-50 cursor-pointer"
                    style={{
                      borderColor: 'var(--border-subtle)',
                      backgroundColor: 'var(--bg-subtle)',
                      color: 'var(--text-primary)',
                    }}
                  >
                    <LayoutDashboard className="h-4 w-4" />
                    <span>{submitting === 'dashboard' ? 'Saving...' : 'Go to Dashboard'}</span>
                  </button>

                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleFinish('lesson')}
                    className="btn-tactile inline-flex items-center gap-2 rounded-xl px-5 py-3 text-sm font-semibold text-white shadow-xs transition-transform active:scale-[0.98] disabled:opacity-50 cursor-pointer"
                    style={{ backgroundColor: 'var(--accent-vermilion)' }}
                  >
                    <BookOpen className="h-4 w-4" />
                    <span>
                      {submitting === 'lesson' ? 'Starting...' : 'Start First Lesson →'}
                    </span>
                  </button>
                </div>
              </div>
            </>
          )}
          </div>
        </div>
      </main>
    </div>
  )
}

const SummaryItem: React.FC<{
  label: string
  value: string
  mono?: boolean
  accent?: string
}> = ({ label, value, mono, accent }) => (
  <div
    className="flex flex-col gap-0.5 rounded-xl border px-3.5 py-2.5"
    style={{
      backgroundColor: 'var(--bg-surface)',
      borderColor: 'var(--border-subtle)',
    }}
  >
    <span className="text-[11px] font-semibold" style={{ color: 'var(--text-muted)' }}>
      {label}
    </span>
    <span
      className={`text-sm font-bold ${mono ? 'font-mono-code' : ''}`}
      style={{ color: accent ?? 'var(--text-primary)' }}
    >
      {value}
    </span>
  </div>
)

export interface PlacementClozeCardProps {
  question: PlacementQuestion
  quizIndex: number
  quizTotal: number
  quizMode: 'adaptive' | 'selected'
  currentAdaptiveLevel: JlptLevel | null
  adaptiveNotice: string | null
  answerInput: string
  imeMode: ImeMode
  checking: boolean
  checkError: string | null
  pendingFeedback: PlacementFeedback | null
  isLastInQueue: boolean
  inputRef?: React.RefObject<HTMLInputElement | null>
  onAnswerChange: (e: React.ChangeEvent<HTMLInputElement>) => void
  onCompositionStart: () => void
  onCompositionEnd: (e: React.CompositionEvent<HTMLInputElement>) => void
  onCycleIme: () => void
  onCheckAnswer: () => void
  onNext: () => void
  onSkip: () => void
  onFinishEarly: () => void
}

export const PlacementClozeCard: React.FC<PlacementClozeCardProps> = ({
  question,
  quizIndex,
  quizTotal,
  quizMode,
  currentAdaptiveLevel,
  adaptiveNotice,
  answerInput,
  imeMode,
  checking,
  checkError,
  pendingFeedback,
  isLastInQueue,
  inputRef,
  onAnswerChange,
  onCompositionStart,
  onCompositionEnd,
  onCycleIme,
  onCheckAnswer,
  onNext,
  onSkip,
  onFinishEarly,
}) => {
  const accent = JLPT_ACCENT[question.jlpt_level] ?? {
    color: 'var(--accent-indigo)',
    soft: 'var(--accent-indigo-soft)',
    label: '',
  }
  const finalized = Boolean(pendingFeedback?.final)
  const stageMeta =
    finalized && pendingFeedback?.assignedStage !== null && pendingFeedback?.assignedStage !== undefined
      ? getStageBadgeMeta(pendingFeedback.assignedStage)
      : null
  const modeLabel =
    quizMode === 'adaptive'
      ? `Adaptive Check · ${currentAdaptiveLevel ?? question.jlpt_level}`
      : 'Verifying selected points'

  const handleFormSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    if (finalized) {
      onNext()
    } else {
      onCheckAnswer()
    }
  }

  return (
    <div className="flex flex-col gap-5">
      {/* Progress & Mode Badges */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span
            className="font-mono-code rounded-full px-3 py-1 text-xs font-semibold"
            style={{
              backgroundColor: 'var(--bg-subtle)',
              color: 'var(--text-primary)',
            }}
          >
            {`Question ${quizIndex + 1} of ${quizTotal}`}
          </span>
          <span
            className="rounded-full px-3 py-1 text-xs font-semibold"
            style={{
              backgroundColor: 'var(--accent-indigo-soft)',
              color: 'var(--accent-indigo)',
            }}
          >
            {modeLabel}
          </span>
          {adaptiveNotice && (
            <span
              className="rounded-full px-3 py-1 text-xs font-semibold"
              style={{
                backgroundColor: 'var(--accent-amber-soft)',
                color: 'var(--accent-amber)',
              }}
            >
              {adaptiveNotice}
            </span>
          )}
        </div>

        <span
          className="font-mono-code rounded-md px-2 py-0.5 text-xs font-bold"
          style={{
            backgroundColor: accent.soft,
            color: accent.color,
          }}
        >
          {question.jlpt_level}
        </span>
      </div>

      {/* Main Cloze Card */}
      <form
        onSubmit={handleFormSubmit}
        className="flex flex-col gap-5 rounded-2xl border p-5 sm:p-7"
        style={{
          backgroundColor: 'var(--bg-canvas)',
          borderColor: 'var(--border-subtle)',
        }}
      >
        {/* Target Grammar Metadata */}
        <div className="flex flex-col gap-1">
          <div className="flex flex-wrap items-baseline gap-2.5">
            <h2 className="font-jp text-lg font-bold sm:text-xl">{question.title}</h2>
            <span className="text-xs sm:text-sm" style={{ color: 'var(--text-secondary)' }}>
              {question.meaning}
            </span>
          </div>
          <p className="text-sm leading-relaxed" style={{ color: 'var(--text-primary)' }}>
            {question.sample_en}
          </p>
          {question.hint && question.hint.trim().length > 0 && (
            <div className="mt-1">
              <span
                className="inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                style={{
                  backgroundColor: 'var(--accent-indigo-soft)',
                  color: 'var(--accent-indigo)',
                }}
              >
                {`Hint: ${question.hint}`}
              </span>
            </div>
          )}
        </div>

        {/* Japanese Cloze Prompt with Inline IME Input */}
        <div
          className="flex flex-wrap items-baseline justify-center gap-x-2 gap-y-3 rounded-xl border px-4 py-6 text-center"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: finalized
              ? stageMeta?.color ?? 'var(--border-subtle)'
              : pendingFeedback && !finalized
                ? 'var(--accent-amber)'
                : 'var(--border-subtle)',
          }}
        >
          <RubyText
            text={question.jp_before ?? ''}
            furiganaMode="smart"
            knownKanji={EMPTY_KNOWN_KANJI}
            highlightKnown={false}
            className="text-xl font-medium leading-loose sm:text-2xl"
          />
          <input
            ref={inputRef}
            type="text"
            value={answerInput}
            onChange={onAnswerChange}
            onCompositionStart={onCompositionStart}
            onCompositionEnd={onCompositionEnd}
            disabled={finalized || checking}
            placeholder="Type the missing grammar"
            aria-label="Type the missing grammar"
            autoComplete="off"
            spellCheck={false}
            className="font-jp min-w-[180px] flex-1 max-w-[260px] rounded-lg border-b-2 bg-transparent px-2.5 py-1 text-center text-lg font-semibold outline-none transition-colors disabled:opacity-75 sm:text-xl placeholder:text-xs sm:placeholder:text-sm"
            style={{
              borderColor: finalized
                ? stageMeta?.color ?? 'var(--border-subtle)'
                : pendingFeedback && !finalized
                  ? 'var(--accent-amber)'
                  : 'var(--accent-indigo)',
              color: 'var(--text-primary)',
            }}
          />
          <RubyText
            text={question.jp_after ?? ''}
            furiganaMode="smart"
            knownKanji={EMPTY_KNOWN_KANJI}
            highlightKnown={false}
            className="text-xl font-medium leading-loose sm:text-2xl"
          />
        </div>

        {/* IME Mode Toggle & Submit / Next Row */}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <button
            type="button"
            onClick={onCycleIme}
            disabled={finalized}
            className="btn-tactile font-mono-code inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold transition-opacity hover:opacity-85 disabled:opacity-50 cursor-pointer"
            style={{
              backgroundColor:
                imeMode === 'hiragana'
                  ? 'var(--accent-matcha-soft)'
                  : imeMode === 'katakana'
                    ? 'var(--accent-indigo-soft)'
                    : 'var(--bg-subtle)',
              borderColor: 'var(--border-subtle)',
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

          <div className="flex items-center gap-2.5">
            {!finalized ? (
              <button
                type="submit"
                disabled={!answerInput.trim() || checking}
                className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-50 cursor-pointer"
                style={{ backgroundColor: 'var(--accent-vermilion)' }}
              >
                {checking ? 'Checking...' : 'Check Answer'}
              </button>
            ) : (
              <button
                type="button"
                onClick={onNext}
                className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white transition-opacity hover:opacity-90 cursor-pointer"
                style={{ backgroundColor: 'var(--accent-indigo)' }}
              >
                <span>{isLastInQueue ? 'See Results →' : 'Next →'}</span>
              </button>
            )}
          </div>
        </div>

        {/* Error Feedback */}
        {checkError && (
          <div
            className="rounded-xl border px-4 py-3 text-xs font-medium"
            style={{
              backgroundColor: 'var(--accent-vermilion-soft)',
              borderColor: 'var(--accent-vermilion)',
              color: 'var(--accent-vermilion)',
            }}
          >
            {checkError}
          </div>
        )}

        {/* Almost-Right Retry Feedback (non-final, answer not spoiled) */}
        {pendingFeedback && !finalized && (
          <div
            className="flex flex-col gap-1 rounded-xl border px-4 py-3 text-xs"
            style={{
              backgroundColor: 'var(--accent-amber-soft)',
              borderColor: 'var(--accent-amber)',
            }}
          >
            <span className="font-bold" style={{ color: 'var(--accent-amber)' }}>
              Almost right — 1 retry left
            </span>
            <span style={{ color: 'var(--text-primary)' }}>{pendingFeedback.feedback}</span>
          </div>
        )}

        {/* Final Grading Feedback & Assigned Stage Badge */}
        {pendingFeedback && finalized && stageMeta && (
          <div
            className="flex flex-col gap-2 rounded-xl border px-4 py-3.5 text-xs"
            style={{
              backgroundColor: stageMeta.soft,
              borderColor: stageMeta.color,
            }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span
                className="font-mono-code inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-bold text-white"
                style={{ backgroundColor: stageMeta.color }}
              >
                {stageMeta.label}
              </span>
              {pendingFeedback.expected_answer &&
                pendingFeedback.outcome !== 'correct' &&
                !pendingFeedback.feedback.includes(pendingFeedback.expected_answer) && (
                  <span className="font-jp font-semibold" style={{ color: 'var(--text-primary)' }}>
                    {`Expected: ${pendingFeedback.expected_answer}`}
                  </span>
                )}
            </div>
            <p className="text-xs font-medium leading-relaxed" style={{ color: 'var(--text-primary)' }}>
              {pendingFeedback.feedback}
            </p>
          </div>
        )}
      </form>

      {/* Secondary Actions */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          {!finalized && (
            <button
              type="button"
              disabled={checking}
              onClick={onSkip}
              className="btn-tactile rounded-xl border px-4 py-2 text-xs font-semibold transition-opacity hover:opacity-85 disabled:opacity-50 cursor-pointer"
              style={{
                borderColor: 'var(--border-subtle)',
                backgroundColor: 'var(--bg-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              I don&apos;t know
            </button>
          )}
        </div>
        <button
          type="button"
          onClick={onFinishEarly}
          className="btn-tactile rounded-xl px-3 py-2 text-xs font-semibold transition-opacity hover:opacity-80 cursor-pointer"
          style={{ color: 'var(--text-muted)' }}
        >
          Finish check early
        </button>
      </div>
    </div>
  )
}

export interface PlacementSummaryPanelProps {
  questions: PlacementQuestion[]
  results: PlacementAttemptRecord[]
  onRetake: () => void
  onContinue: () => void
}

export const PlacementSummaryPanel: React.FC<PlacementSummaryPanelProps> = ({
  questions,
  results,
  onRetake,
  onContinue,
}) => {
  const placedJlpt = results.length > 0 ? inferPlacementFromResults(questions, results) : 'N5'
  const verifiedCount = results.filter((r) => r.assignedStage >= 4).length
  const practiceCount = results.filter((r) => r.assignedStage <= 2).length
  const questionMap = new Map(questions.map((q) => [q.grammar_id, q]))

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-col gap-1.5">
        <span
          className="inline-flex w-fit items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
          style={{
            backgroundColor: 'var(--accent-matcha-soft)',
            color: 'var(--accent-matcha)',
          }}
        >
          <CheckCircle2 className="h-3.5 w-3.5" />
          Step 2 of 4 · Placement Summary
        </span>
        <h1 className="text-xl font-bold tracking-tight sm:text-2xl">
          {`Verified Starting Level: ${placedJlpt}`}
        </h1>
        <p className="text-xs leading-relaxed sm:text-sm" style={{ color: 'var(--text-secondary)' }}>
          Only grammar points you answered correctly are placed ahead. Missed, almost-right, and
          skipped items are <strong>not placed at Guru I</strong> and stay in your practice queue.
        </p>
      </div>

      {/* Summary Counts */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <SummaryItem
          label="Verified Starting Level"
          value={placedJlpt}
          mono
          accent="var(--accent-indigo)"
        />
        <SummaryItem
          label="Verified Known"
          value={`${plural(verifiedCount, 'point')} (Guru I / Apprentice IV)`}
          mono
          accent="var(--accent-matcha)"
        />
        <SummaryItem
          label="Needs Practice"
          value={`${plural(practiceCount, 'point')} (not Guru I)`}
          mono
          accent={practiceCount > 0 ? 'var(--accent-vermilion)' : undefined}
        />
      </div>

      {/* Per-Item Result Chips */}
      {results.length > 0 && (
        <div className="flex flex-col gap-2.5">
          <h2 className="text-xs font-bold uppercase tracking-wider" style={{ color: 'var(--text-muted)' }}>
            Checked Items
          </h2>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {results.map((r) => {
              const q = questionMap.get(r.grammar_id)
              const stageMeta = getStageBadgeMeta(r.assignedStage)
              const levelAccent = JLPT_ACCENT[r.jlpt_level] ?? {
                color: 'var(--accent-indigo)',
                soft: 'var(--accent-indigo-soft)',
                label: '',
              }
              return (
                <div
                  key={r.grammar_id}
                  className="flex items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                  }}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span
                        className="font-mono-code shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold"
                        style={{
                          backgroundColor: levelAccent.soft,
                          color: levelAccent.color,
                        }}
                      >
                        {r.jlpt_level}
                      </span>
                      <span className="font-jp truncate text-sm font-bold">
                        {q?.title ?? `Grammar #${r.grammar_id}`}
                      </span>
                    </div>
                  </div>
                  <span
                    className="font-mono-code shrink-0 rounded-full px-2.5 py-0.5 text-[10px] font-bold"
                    style={{
                      backgroundColor: stageMeta.soft,
                      color: stageMeta.color,
                    }}
                  >
                    {stageMeta.shortLabel}
                  </span>
                </div>
              )
            })}
          </div>
        </div>
      )}

      {/* Footer Navigation */}
      <div
        className="flex flex-wrap items-center justify-between gap-3 border-t pt-5"
        style={{ borderColor: 'var(--border-subtle)' }}
      >
        <button
          type="button"
          onClick={onRetake}
          className="btn-tactile inline-flex items-center gap-1.5 rounded-xl border px-4 py-2.5 text-xs font-semibold transition-opacity hover:opacity-85 cursor-pointer"
          style={{
            borderColor: 'var(--border-subtle)',
            backgroundColor: 'var(--bg-subtle)',
            color: 'var(--text-primary)',
          }}
        >
          <RotateCcw className="h-3.5 w-3.5" />
          Retake Check
        </button>

        <button
          type="button"
          onClick={onContinue}
          className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
          style={{ backgroundColor: 'var(--accent-vermilion)' }}
        >
          <span>Continue →</span>
        </button>
      </div>
    </div>
  )
}

