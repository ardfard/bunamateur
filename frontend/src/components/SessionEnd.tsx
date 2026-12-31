import React from 'react'
import { ArrowRight, CheckCircle2, RotateCcw, Sparkles } from 'lucide-react'
import type { DashboardStats, FuriganaMode, ReviewMode } from '../types'
import { RubyText } from '../utils/furigana'
import { plural } from '../utils/plural'
import {
  formatTimeSpent,
  formatTimeUntil,
  missReason,
  nextStep,
  type SessionAnswer,
  type SessionSummary,
  type StageChange,
} from '../utils/sessionSummary'
import { ConfettiBurst, HankoStamp } from './DelightEffects'

interface SessionEndProps {
  mode: ReviewMode
  summary: SessionSummary
  /** Answers from "Try these again"; null until that round was started. */
  retryAnswers: SessionAnswer[] | null
  /** The server returned no cards for this mode. */
  queueEmpty: boolean
  jlptFilter: string
  burstKey: number
  stats: DashboardStats | null
  statsLoading: boolean
  furiganaMode: FuriganaMode
  knownKanji: Set<string>
  highlightKnown: boolean
  onSelectMode: (mode: ReviewMode) => void
  onClearJlptFilter: () => void
  onRetryMisses: () => void
  onGoToDashboard: () => void
  onReloadStats: () => void
}

const MAX_LISTED_POINTS = 8

const PointList: React.FC<{ heading: string; points: StageChange[]; showLabel?: boolean }> = ({
  heading,
  points,
  showLabel,
}) =>
  points.length === 0 ? null : (
    <section>
      <h3 className="text-sm font-bold">{heading}</h3>
      <ul className="mt-2 flex flex-wrap gap-2">
        {points.slice(0, MAX_LISTED_POINTS).map((p) => (
          <li
            key={p.grammarId}
            className="rounded-lg px-2.5 py-1 text-sm"
            style={{ backgroundColor: 'var(--bg-subtle)' }}
          >
            <span className="font-jp font-semibold">{p.title}</span>
            {showLabel && <span style={{ color: 'var(--accent-indigo)' }}> → {p.label}</span>}
          </li>
        ))}
        {points.length > MAX_LISTED_POINTS && (
          <li className="px-1 py-1 text-sm" style={{ color: 'var(--text-muted)' }}>
            and {points.length - MAX_LISTED_POINTS} more
          </li>
        )}
      </ul>
    </section>
  )

function emptyMessage(mode: ReviewMode, jlptFilter: string, stats: DashboardStats | null) {
  if (mode === 'review') {
    return stats?.srs_settings.vacation_mode
      ? { title: 'Reviews are paused', detail: 'Vacation mode is on, so nothing comes due.' }
      : { title: 'Nothing due right now', detail: '' }
  }
  if (mode === 'ghost') {
    return stats?.srs_settings.vacation_mode
      ? { title: 'Ghost reviews are paused', detail: 'Vacation mode is on.' }
      : { title: 'No ghosts to clear', detail: 'Ghosts appear when you miss a review.' }
  }
  if (jlptFilter !== 'ALL') {
    return { title: `No ${jlptFilter} cards here`, detail: 'Other levels may still have some.' }
  }
  const locked = stats?.locked_lessons ?? 0
  return {
    title: mode === 'lesson' ? 'No new grammar right now' : 'Nothing to practise yet',
    detail:
      mode === 'lesson' && locked > 0
        ? locked === 1
          ? '1 point is waiting on prerequisites — keep reviewing to unlock it.'
          : `${locked} points are waiting on prerequisites — keep reviewing to unlock them.`
        : '',
  }
}

export const SessionEnd: React.FC<SessionEndProps> = ({
  mode,
  summary,
  retryAnswers,
  queueEmpty,
  jlptFilter,
  burstKey,
  stats,
  statsLoading,
  furiganaMode,
  knownKanji,
  highlightKnown,
  onSelectMode,
  onClearJlptFilter,
  onRetryMisses,
  onGoToDashboard,
  onReloadStats,
}) => {
  const answered = summary.total > 0
  // An empty review queue is the newest word on what is due
  const reviewsDue = mode === 'review' && queueEmpty ? 0 : (stats?.reviews_due ?? 0)
  const lessonsAvailable =
    mode === 'lesson' && queueEmpty && jlptFilter === 'ALL' ? 0 : (stats?.lessons_available ?? 0)
  const step = nextStep({
    mode,
    reviewsDue,
    lessonsAvailable,
    todayReviews: stats?.today_reviews ?? 0,
    dailyGoal: stats?.daily_goal ?? 0,
  })
  const filteredOut = !answered && jlptFilter !== 'ALL' && (mode === 'lesson' || mode === 'cram')

  let primary: { label: string; onClick: () => void }
  if (filteredOut) {
    primary = { label: 'Show all levels', onClick: onClearJlptFilter }
  } else if (step.kind === 'reviews') {
    primary = {
      label:
        mode === 'review'
          ? `Continue (${step.count} more)`
          : `Next: ${plural(step.count, 'review')} due`,
      onClick: () => onSelectMode('review'),
    }
  } else if (step.kind === 'lessons') {
    primary = {
      label: mode === 'lesson' ? 'Learn more new grammar' : 'Next: learn new grammar',
      onClick: () => onSelectMode('lesson'),
    }
  } else {
    primary = { label: 'Back to dashboard', onClick: onGoToDashboard }
  }

  // Without stats it is unknown whether reviews are still due
  const moreToDo = !stats || reviewsDue > 0
  const empty = emptyMessage(mode, jlptFilter, stats)
  const title = answered
    ? !stats
      ? 'お疲れ様でした！ Good work!'
      : reviewsDue > 0
        ? `Good work! ${plural(reviewsDue, 'review')} still due`
        : 'お疲れ様でした！ Session Complete'
    : empty.title

  const untilNext = stats?.next_review_at
    ? formatTimeUntil(stats.next_review_at, Date.now())
    : null
  const next24h = (stats?.forecast_24h ?? [])
    .filter((b) => b.label !== 'Now')
    .reduce((sum, b) => sum + b.count, 0)
  const forecast = !stats?.next_review_at
    ? ''
    : untilNext
      ? `Next review in ${untilNext}.${next24h > 0 ? ` ${plural(next24h, 'review')} coming up in the next 24 hours.` : ''}`
      : 'Your next review is ready any moment now.'

  const fixedOnRetry = new Set(
    (retryAnswers ?? []).filter((a) => a.result.correct).map((a) => a.item.sentence_id)
  )

  return (
    <div
      className="relative overflow-hidden animate-card-enter flex flex-col gap-6 rounded-2xl border px-5 py-10 sm:px-10"
      style={{ backgroundColor: 'var(--bg-surface)', borderColor: 'var(--border-subtle)' }}
    >
      <ConfettiBurst burstKey={burstKey} variant="celebration" />

      <div className="flex flex-col items-center gap-4 text-center">
        {answered ? (
          <HankoStamp
            kanji={summary.accuracy >= 90 ? '優' : moreToDo ? '良' : '完'}
            sublabel={
              summary.accuracy >= 90 ? 'EXCELLENT' : moreToDo ? 'GOOD WORK' : 'COMPLETE'
            }
            tone={summary.accuracy >= 90 ? 'vermilion' : 'matcha'}
            size="md"
          />
        ) : (
          <Sparkles className="h-10 w-10" style={{ color: 'var(--accent-matcha)' }} />
        )}
        <h2 className="font-jp text-2xl font-bold">{title}</h2>
        <p className="max-w-md text-sm" style={{ color: 'var(--text-secondary)' }}>
          {answered
            ? `You completed ${plural(summary.total, 'item')} in ${formatTimeSpent(summary.timeMs)}: ${summary.correct} correct (${summary.accuracy}%).`
            : empty.detail}
        </p>
      </div>

      {answered && (
        <div className="flex flex-col gap-5 text-left">
          <PointList
            heading={`Started ${plural(summary.started.length, 'new point')}`}
            points={summary.started}
          />
          <PointList
            heading={`${plural(summary.movedUp.length, 'point')} moved up`}
            points={summary.movedUp}
            showLabel
          />
          {summary.misses.length > 0 && (
            <section>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-sm font-bold">Still shaky ({summary.misses.length})</h3>
                {retryAnswers === null && (
                  <button
                    type="button"
                    onClick={onRetryMisses}
                    className="btn-tactile flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-semibold cursor-pointer"
                    style={{
                      backgroundColor: 'var(--bg-subtle)',
                      borderColor: 'var(--border-subtle)',
                    }}
                    title="Practice only: your review schedule doesn't change"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    Try these again
                  </button>
                )}
              </div>
              <ul className="mt-2 flex flex-col gap-2">
                {summary.misses.map(({ item, input, result }, i) => {
                  const reason = missReason(item)
                  return (
                    <li
                      key={`${item.sentence_id}:${i}`}
                      className="rounded-xl border px-4 py-3 text-sm"
                      style={{ borderColor: 'var(--border-subtle)' }}
                    >
                      <div className="font-jp text-base leading-loose">
                        <RubyText
                          text={item.jp_before}
                          furiganaMode={furiganaMode}
                          knownKanji={knownKanji}
                          highlightKnown={highlightKnown}
                        />
                        <strong style={{ color: 'var(--accent-matcha)' }}>
                          {result.expected_answer}
                        </strong>
                        <RubyText
                          text={item.jp_after}
                          furiganaMode={furiganaMode}
                          knownKanji={knownKanji}
                          highlightKnown={highlightKnown}
                        />
                      </div>
                      <p className="break-words" style={{ color: 'var(--text-secondary)' }}>
                        You wrote{' '}
                        <span className="font-jp" style={{ color: 'var(--accent-vermilion)' }}>
                          {input}
                        </span>{' '}
                        · {item.title}: {item.meaning}
                      </p>
                      {reason && (
                        <p className="mt-1 text-xs" style={{ color: 'var(--text-muted)' }}>
                          {reason}
                        </p>
                      )}
                      {fixedOnRetry.has(item.sentence_id) && (
                        <p
                          className="mt-1 flex items-center gap-1 text-xs font-semibold"
                          style={{ color: 'var(--accent-matcha)' }}
                        >
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          Right on the second try
                        </p>
                      )}
                    </li>
                  )
                })}
              </ul>
            </section>
          )}
        </div>
      )}

      {statsLoading ? (
        <p className="text-center text-sm" style={{ color: 'var(--text-muted)' }}>
          Checking what's next...
        </p>
      ) : !stats && !filteredOut ? (
        <div className="flex flex-col items-center gap-3 text-center">
          <p className="text-sm" style={{ color: 'var(--text-secondary)' }}>
            {answered
              ? "Couldn't check what's next. Your answers are saved."
              : "Couldn't check what's next."}
          </p>
          <button
            type="button"
            onClick={onReloadStats}
            className="btn-tactile flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
            style={{ backgroundColor: 'var(--accent-indigo)' }}
          >
            <RotateCcw className="h-4 w-4" />
            Try again
          </button>
        </div>
      ) : (
        <div className="flex flex-col items-center gap-3 text-center">
          {step.kind === 'done' && !filteredOut && (
            <p className="text-base font-bold">Done for today</p>
          )}
          {reviewsDue === 0 && forecast && (
            <p className="text-sm" style={{ color: 'var(--text-secondary)' }}>
              {forecast}
            </p>
          )}
          {stats && (
            <p className="text-sm" style={{ color: 'var(--text-secondary)' }}>
              {stats.today_reviews >= stats.daily_goal
                ? `Daily goal reached: ${plural(stats.today_reviews, 'answer')} today.`
                : `${stats.today_reviews} of ${plural(stats.daily_goal, 'answer')} towards today's goal.`}
              {stats.streak_days > 0 && ` You're on a ${stats.streak_days}-day streak.`}
            </p>
          )}
          <div className="flex flex-wrap justify-center gap-3 pt-2">
            <button
              type="button"
              onClick={primary.onClick}
              className="btn-tactile flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-sm font-semibold text-white cursor-pointer"
              style={{ backgroundColor: 'var(--accent-indigo)' }}
            >
              {primary.label}
              <ArrowRight className="h-4 w-4" />
            </button>
            {step.kind === 'done' && lessonsAvailable > 0 && (
              <button
                type="button"
                onClick={() => onSelectMode('lesson')}
                className="btn-tactile rounded-xl border px-5 py-2.5 text-sm font-semibold cursor-pointer"
                style={{ backgroundColor: 'var(--bg-subtle)', borderColor: 'var(--border-subtle)' }}
              >
                Learn more new grammar
              </button>
            )}
            <button
              type="button"
              onClick={() => onSelectMode('cram')}
              className="btn-tactile rounded-xl border px-5 py-2.5 text-sm font-semibold cursor-pointer"
              style={{ backgroundColor: 'var(--bg-subtle)', borderColor: 'var(--border-subtle)' }}
            >
              Practice in Cram Mode
            </button>
          </div>
        </div>
      )}
    </div>
  )
}
