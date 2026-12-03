import React, { useCallback, useEffect, useRef, useState } from 'react'
import { BookOpen, RotateCcw, Save, Volume2, X, AlertTriangle, GitCompare, Lock } from 'lucide-react'
import { api } from '../api'
import type { FuriganaMode, GrammarPointDetail } from '../types'
import { extractMissingPrereqs, lockedMessage } from '../utils/gating'
import { RubyText } from '../utils/furigana'
import { playSfx } from '../utils/sfx'
import { playSentenceAudio, stopJapaneseAudio } from '../utils/speech'
import { LessonContent } from './LessonContent'
import { useToast } from './ToastContext'

interface GrammarDetailModalProps {
  grammarId: number | null
  onClose: () => void
  onChanged: () => void
  furiganaMode: FuriganaMode
  knownKanji: Set<string>
  highlightKnown: boolean
}

export const GrammarDetailModal: React.FC<GrammarDetailModalProps> = ({
  grammarId,
  onClose,
  onChanged,
  furiganaMode,
  knownKanji,
  highlightKnown,
}) => {
  const { toast } = useToast()
  const [detail, setDetail] = useState<GrammarPointDetail | null>(null)
  const [notes, setNotes] = useState('')
  const [saving, setSaving] = useState(false)
  const [savedToast, setSavedToast] = useState(false)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [retrySeq, setRetrySeq] = useState(0)
  const [checkPicks, setCheckPicks] = useState<Record<number, number>>({})

  const activeGrammarIdRef = useRef<number | null>(grammarId)

  // Bumped on every save and on grammar switch; only the latest save may clear `saving`.

  const saveSeqRef = useRef(0)
  const savedTimerRef = useRef<number | null>(null)
  activeGrammarIdRef.current = grammarId

  const clearSavedTimer = useCallback(() => {
    if (savedTimerRef.current !== null) {
      window.clearTimeout(savedTimerRef.current)
      savedTimerRef.current = null
    }
  }, [])

  const handleClose = useCallback(() => {
    stopJapaneseAudio()
    onClose()
  }, [onClose])

  useEffect(() => {
    return () => {
      clearSavedTimer()
      stopJapaneseAudio()
    }
  }, [clearSavedTimer])

  useEffect(() => {
    clearSavedTimer()
    setSavedToast(false)
    setCheckPicks({})
    setDetail(null)
    setNotes('')
    setError(null)
    saveSeqRef.current += 1
    setSaving(false)
    stopJapaneseAudio()

    if (!grammarId) {
      setLoading(false)
      return
    }

    let active = true
    setLoading(true)
    api
      .getGrammarDetail(grammarId)
      .then((d) => {
        if (!active) return
        setDetail(d)
        setNotes(d.user_notes || '')
      })
      .catch(() => {
        if (!active) return
        setError('Failed to load grammar details. Please try again.')
        toast.error('Failed to load grammar details.')
      })
      .finally(() => {
        if (active) {
          setLoading(false)
        }
      })

    return () => {
      active = false
    }
  }, [grammarId, retrySeq, toast, clearSavedTimer])

  useEffect(() => {
    if (!grammarId) return
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        handleClose()
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [grammarId, handleClose])

  if (!grammarId) return null

  const handleSaveNotes = async () => {
    if (!detail) return
    const targetId = detail.id
    const seq = ++saveSeqRef.current
    setSaving(true)
    try {
      await api.saveGrammarNotes(targetId, notes)
      if (activeGrammarIdRef.current !== targetId) return
      playSfx('save')
      setSavedToast(true)
      toast.success('Personal study notes saved.')
      clearSavedTimer()
      savedTimerRef.current = window.setTimeout(() => {
        savedTimerRef.current = null
        setSavedToast(false)
      }, 1800)
    } catch {
      if (activeGrammarIdRef.current !== targetId) return
      toast.error('Failed to save study notes.')
    } finally {
      if (saveSeqRef.current === seq) {
        setSaving(false)
      }
    }
  }

  const handleEnroll = async () => {
    if (!detail) return
    const targetId = detail.id
    const targetTitle = detail.title
    try {
      await api.startLesson(targetId)
      const updated = await api.getGrammarDetail(targetId)
      if (activeGrammarIdRef.current !== targetId) return
      setDetail(updated)
      playSfx('save')
      onChanged()
      toast.success(`Added "${targetTitle}" to your review queue.`)
    } catch (err) {
      if (activeGrammarIdRef.current !== targetId) return
      const missing = extractMissingPrereqs(err)
      if (missing) {
        setDetail((prev) =>
          prev && prev.id === targetId ? { ...prev, locked: true, missing_prereqs: missing } : prev
        )
        // Let the parent list pick up the lock too.
        onChanged()
        toast.error(lockedMessage(missing))
        return
      }
      toast.error('Could not add grammar point to review queue.')
    }
  }

  const handleReset = async () => {
    if (!detail) return
    const targetId = detail.id
    const targetTitle = detail.title
    try {
      await api.resetGrammarProgress(targetId)
      const updated = await api.getGrammarDetail(targetId)
      if (activeGrammarIdRef.current !== targetId) return
      setDetail(updated)
      playSfx('undo')
      onChanged()
      toast.info(`Reset SRS progress for "${targetTitle}".`)
    } catch {
      if (activeGrammarIdRef.current !== targetId) return
      toast.error('Could not reset SRS progress.')
    }
  }

  return (
    <div
      className="animate-modal-backdrop fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
      onClick={handleClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={detail ? `${detail.title} grammar details` : 'Grammar details'}
        className="animate-modal-pop max-h-[90vh] w-full max-w-3xl overflow-y-auto rounded-2xl border p-6 sm:p-8 shadow-2xl"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: 'var(--border-subtle)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {loading ? (
          <div className="flex flex-col gap-4">
            <div className="flex justify-end">
              <button
                type="button"
                aria-label="Close grammar detail"
                onClick={() => {
                  playSfx('tap')
                  handleClose()
                }}
                className="btn-tactile rounded-lg p-2 transition-colors hover:opacity-75 cursor-pointer"
                style={{ backgroundColor: 'var(--bg-subtle)', color: 'var(--text-secondary)' }}
              >
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="py-12 text-center text-sm" style={{ color: 'var(--text-muted)' }}>
              Loading grammar reference...
            </div>
          </div>
        ) : error || !detail ? (
          <div className="flex flex-col items-center gap-4 py-10 text-center">
            <AlertTriangle className="h-9 w-9" style={{ color: 'var(--accent-vermilion)' }} />
            <div className="flex flex-col gap-1">
              <h2 className="text-lg font-bold" style={{ color: 'var(--text-primary)' }}>
                Unable to load grammar details
              </h2>
              <p className="max-w-md text-sm" style={{ color: 'var(--text-secondary)' }}>
                {error || 'Grammar details are currently unavailable.'}
              </p>
            </div>
            <div className="flex flex-wrap justify-center gap-3 pt-1">
              <button
                type="button"
                onClick={() => {
                  playSfx('tap')
                  setRetrySeq((s) => s + 1)
                }}
                className="btn-tactile flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer"
                style={{ backgroundColor: 'var(--accent-indigo)' }}
              >
                <RotateCcw className="h-3.5 w-3.5" />
                Retry
              </button>
              <button
                type="button"
                onClick={() => {
                  playSfx('tap')
                  handleClose()
                }}
                className="btn-tactile flex items-center gap-1.5 rounded-lg border px-4 py-2 text-xs font-semibold cursor-pointer"
                style={{
                  backgroundColor: 'var(--bg-subtle)',
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-secondary)',
                }}
              >
                <X className="h-3.5 w-3.5" />
                Close
              </button>
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-6">
            {/* Header */}
            <div className="flex items-start justify-between gap-4">
              <div className="flex flex-col gap-1.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span
                    className="font-mono-code rounded-md px-2 py-0.5 text-xs font-bold"
                    style={{
                      backgroundColor: 'var(--accent-indigo-soft)',
                      color: 'var(--accent-indigo)',
                    }}
                  >
                    {detail.jlpt_level}
                  </span>
                  <span
                    className="font-mono-code rounded-md px-2 py-0.5 text-xs font-medium"
                    style={{
                      backgroundColor: 'var(--bg-subtle)',
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {detail.study_path}
                  </span>
                  <span
                    className="font-mono-code rounded-md px-2 py-0.5 text-xs font-semibold"
                    style={{
                      backgroundColor:
                        detail.srs_stage > 0 ? 'var(--accent-matcha-soft)' : 'var(--bg-subtle)',
                      color:
                        detail.srs_stage > 0 ? 'var(--accent-matcha)' : 'var(--text-muted)',
                    }}
                  >
                    {detail.srs_label}
                  </span>
                  {detail.wk_total_kanji > 0 && (
                    <span
                      className="font-mono-code rounded-md px-2 py-0.5 text-xs font-semibold"
                      style={{
                        backgroundColor: 'var(--wk-pink-soft)',
                        color: 'var(--wk-pink)',
                      }}
                    >
                      {detail.wk_readiness_pct}% WK Kanji ({detail.wk_known_kanji}/
                      {detail.wk_total_kanji})
                    </span>
                  )}
                </div>
                <h2 className="font-jp text-3xl font-bold">{detail.title}</h2>
                <p className="text-base" style={{ color: 'var(--text-secondary)' }}>
                  {detail.meaning}
                </p>
              </div>
              <button
                type="button"
                aria-label="Close grammar detail"
                onClick={() => {
                  playSfx('tap')
                  handleClose()
                }}
                className="btn-tactile rounded-lg p-2 transition-colors hover:opacity-75 cursor-pointer"
                style={{ backgroundColor: 'var(--bg-subtle)', color: 'var(--text-secondary)' }}
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            {/* Structure Formula (always show compact structure + pitch) */}
            <div
              className="rounded-xl border p-4"
              style={{
                backgroundColor: 'var(--bg-canvas)',
                borderColor: 'var(--border-subtle)',
              }}
            >
              <div
                className="font-mono-code mb-1 text-[11px] font-bold uppercase tracking-wider"
                style={{ color: 'var(--text-muted)' }}
              >
                Structure / Formation
              </div>
              <div className="font-jp text-base font-semibold" style={{ color: 'var(--accent-indigo)' }}>
                {detail.structure}
              </div>
              {detail.pitch_note && (
                <div className="mt-1.5 text-xs" style={{ color: 'var(--text-muted)' }}>
                  Pitch accent: <span className="font-jp font-medium">{detail.pitch_note}</span>
                </div>
              )}
            </div>

            {detail.lesson ? (
              <LessonContent
                lesson={detail.lesson}
                mode="full"
                furiganaMode={furiganaMode}
                knownKanji={knownKanji}
                highlightKnown={highlightKnown}
                checkPicks={checkPicks}
                onCheckPick={(checkIndex, optionIndex) =>
                  setCheckPicks((prev) =>
                    typeof prev[checkIndex] === 'number'
                      ? prev
                      : { ...prev, [checkIndex]: optionIndex }
                  )
                }
              />
            ) : (
              /* Nuance, Caution & Confusable Contrast — short-field fallback */
              <div className="grid gap-4 sm:grid-cols-2">
                <div
                  className="rounded-xl border p-4"
                  style={{ borderColor: 'var(--border-subtle)' }}
                >
                  <div className="mb-1.5 text-xs font-bold uppercase tracking-wider" style={{ color: 'var(--text-muted)' }}>
                    Explanation & Nuance
                  </div>
                  <p className="text-sm leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                    {detail.nuance}
                  </p>
                </div>
                <div className="flex flex-col gap-3">
                  <div
                    className="rounded-xl border p-3.5"
                    style={{
                      backgroundColor: 'var(--accent-amber-soft)',
                      borderColor: 'var(--border-subtle)',
                    }}
                  >
                    <div
                      className="mb-1 flex items-center gap-1.5 text-xs font-bold"
                      style={{ color: 'var(--accent-amber)' }}
                    >
                      <AlertTriangle className="h-3.5 w-3.5" />
                      Caution
                    </div>
                    <p className="text-xs leading-relaxed" style={{ color: 'var(--text-primary)' }}>
                      {detail.caution}
                    </p>
                  </div>
                  <div
                    className="rounded-xl border p-3.5"
                    style={{
                      backgroundColor: 'var(--accent-indigo-soft)',
                      borderColor: 'var(--border-subtle)',
                    }}
                  >
                    <div
                      className="mb-1 flex items-center gap-1.5 text-xs font-bold"
                      style={{ color: 'var(--accent-indigo)' }}
                    >
                      <GitCompare className="h-3.5 w-3.5" />
                      Confusable Contrast
                    </div>
                    <p className="text-xs leading-relaxed" style={{ color: 'var(--text-primary)' }}>
                      {detail.confusable_with}
                    </p>
                  </div>
                </div>
              </div>
            )}

            {/* Example Sentences */}
            <div className="flex flex-col gap-3">
              <div className="text-xs font-bold uppercase tracking-wider" style={{ color: 'var(--text-muted)' }}>
                Example Sentences ({detail.sentences.length})
              </div>
              {detail.sentences.map((s) => {
                const fullMarkup = `${s.jp_before}${s.answer}${s.jp_after}`
                return (
                  <div
                    key={s.id}
                    className="flex flex-col gap-1.5 rounded-xl border p-4"
                    style={{
                      backgroundColor: 'var(--bg-canvas)',
                      borderColor: 'var(--border-subtle)',
                    }}
                  >
                    <div className="flex items-start justify-between gap-3">
                      <div className="font-jp text-lg leading-loose">
                        <RubyText
                          text={s.jp_before}
                          furiganaMode={furiganaMode}
                          knownKanji={knownKanji}
                          highlightKnown={highlightKnown}
                        />
                        <span className="grammar-highlight mx-0.5">{s.answer}</span>
                        <RubyText
                          text={s.jp_after}
                          furiganaMode={furiganaMode}
                          knownKanji={knownKanji}
                          highlightKnown={highlightKnown}
                        />
                      </div>
                      <button
                        type="button"
                        onClick={() => void playSentenceAudio(s.id, fullMarkup, 1.0)}
                        className="btn-tactile shrink-0 rounded-lg p-2 transition-colors hover:opacity-80 cursor-pointer"
                        style={{
                          backgroundColor: 'var(--bg-surface)',
                          color: 'var(--accent-indigo)',
                        }}
                        title="Listen (Japanese Audio)"
                      >
                        <Volume2 className="h-4 w-4" />
                      </button>
                    </div>
                    <p className="text-sm" style={{ color: 'var(--text-secondary)' }}>
                      {s.english}
                    </p>
                    <p className="text-xs" style={{ color: 'var(--text-muted)' }}>
                      {s.nuance_note}
                    </p>
                  </div>
                )
              })}
            </div>

            {/* Personal Mnemonic Notes */}
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between">
                <label className="text-xs font-bold uppercase tracking-wider" style={{ color: 'var(--text-muted)' }}>
                  Personal Study Notes / Mnemonics
                </label>
                {savedToast && (
                  <span
                    className="inline-block animate-pop text-xs font-semibold"
                    style={{ color: 'var(--accent-matcha)' }}
                  >
                    Saved!
                  </span>
                )}
              </div>
              <textarea
                rows={2}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="Write your own mnemonic, example from anime/podcasts, or nuance reminder..."
                className="w-full rounded-xl border p-3 text-sm outline-none"
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-primary)',
                }}
              />
              <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
                <div className="flex items-center gap-2">
                  {detail.srs_stage === 0 ? (
                    <div className="flex flex-col gap-1">
                      <button
                        onClick={handleEnroll}
                        disabled={detail.locked}
                        aria-describedby={detail.locked ? `locked-reason-${detail.id}` : undefined}
                        className="btn-tactile flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer disabled:cursor-not-allowed disabled:opacity-50"
                        style={{ backgroundColor: 'var(--accent-indigo)' }}
                      >
                        {detail.locked ? <Lock className="h-3.5 w-3.5" /> : <BookOpen className="h-3.5 w-3.5" />}
                        {detail.locked ? 'Locked' : 'Add to Review Queue'}
                      </button>
                      {detail.locked && (
                        <span
                          id={`locked-reason-${detail.id}`}
                          className="text-xs"
                          style={{ color: 'var(--text-muted)' }}
                        >
                          {lockedMessage(detail.missing_prereqs)}
                        </span>
                      )}
                    </div>
                  ) : (
                    <button
                      onClick={handleReset}
                      className="btn-tactile flex items-center gap-1.5 rounded-lg border px-3 py-2 text-xs font-medium cursor-pointer"
                      style={{
                        borderColor: 'var(--border-subtle)',
                        color: 'var(--text-secondary)',
                      }}
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      Reset SRS Progress
                    </button>
                  )}
                </div>
                <button
                  onClick={handleSaveNotes}
                  disabled={saving}
                  className="btn-tactile flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-semibold text-white cursor-pointer"
                  style={{ backgroundColor: 'var(--accent-vermilion)' }}
                >
                  <Save className="h-3.5 w-3.5" />
                  {saving ? 'Saving...' : 'Save Notes'}
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
