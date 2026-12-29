import React, { useMemo, useState } from 'react'
import { Compass, Palmtree } from 'lucide-react'
import { api } from '../api'
import type { SrsSettings } from '../types'
import { DAILY_GOAL_OPTIONS, STUDY_PATHS } from '../utils/onboarding'
import { playSfx } from '../utils/sfx'
import { getBrowserTimezone, isSameTimezone, listTimezones } from '../utils/timezone'
import { useToast } from './ToastContext'

const GHOST_LEVELS = ['minimal', 'standard', 'heavy'] as const

const FIELD_CLASS =
  'w-full sm:w-56 shrink-0 rounded-xl border px-3 py-2 text-sm disabled:opacity-60'
const FIELD_STYLE: React.CSSProperties = {
  backgroundColor: 'var(--bg-canvas)',
  borderColor: 'var(--border-subtle)',
  color: 'var(--text-primary)',
}

const SettingRow: React.FC<{
  label: string
  htmlFor?: string
  help: React.ReactNode
  children: React.ReactNode
}> = ({ label, htmlFor, help, children }) => (
  <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between sm:gap-6">
    <div className="min-w-0">
      {htmlFor ? (
        <label htmlFor={htmlFor} className="text-xs font-semibold">
          {label}
        </label>
      ) : (
        <div className="text-xs font-semibold">{label}</div>
      )}
      <div className="mt-0.5 text-[11px] leading-relaxed" style={{ color: 'var(--text-muted)' }}>
        {help}
      </div>
    </div>
    {children}
  </div>
)

interface StudySettingsPanelProps {
  settings: SrsSettings | null
  onUpdated?: () => Promise<void> | void
  onRestartOnboarding: () => Promise<void> | void
  restartingOnboarding: boolean
}

export const StudySettingsPanel: React.FC<StudySettingsPanelProps> = ({
  settings,
  onUpdated,
  onRestartOnboarding,
  restartingOnboarding,
}) => {
  const { toast } = useToast()
  const [saving, setSaving] = useState(false)
  const timezone = settings?.timezone ?? null
  const browserTimezone = useMemo(() => getBrowserTimezone(), [])
  const timezoneOptions = useMemo(
    () => listTimezones([timezone, browserTimezone]),
    [timezone, browserTimezone]
  )

  if (!settings) {
    return (
      <div className="py-12 text-center text-sm" style={{ color: 'var(--text-muted)' }}>
        <p>Could not load your study settings.</p>
        <button
          type="button"
          onClick={() => void onUpdated?.()}
          className="mt-3 rounded-lg px-3.5 py-1.5 text-xs font-semibold text-white cursor-pointer"
          style={{ backgroundColor: 'var(--accent-vermilion)' }}
        >
          Retry
        </button>
      </div>
    )
  }

  const save = async (payload: Parameters<typeof api.updateSrsSettings>[0], label: string) => {
    if (saving) return
    setSaving(true)
    try {
      await api.updateSrsSettings(payload)
      await onUpdated?.()
      playSfx('save')
      toast.success(`${label} updated.`)
    } catch (err) {
      toast.error(err instanceof Error ? err.message : `Failed to update ${label.toLowerCase()}.`)
    } finally {
      setSaving(false)
    }
  }

  // Keep a goal set outside the presets selectable instead of showing a wrong value
  const goalOptions = [...new Set([...DAILY_GOAL_OPTIONS, settings.daily_goal])].sort(
    (a, b) => a - b
  )

  return (
    <div className="flex flex-col gap-5">
      <SettingRow
        label="Daily goal"
        htmlFor="study-daily-goal"
        help="How many reviews you aim to finish each day."
      >
        <select
          id="study-daily-goal"
          value={settings.daily_goal}
          disabled={saving}
          onChange={(e) => void save({ daily_goal: Number(e.target.value) }, 'Daily goal')}
          className={FIELD_CLASS}
          style={FIELD_STYLE}
        >
          {goalOptions.map((goal) => (
            <option key={goal} value={goal}>
              {goal} reviews
            </option>
          ))}
        </select>
      </SettingRow>

      <SettingRow
        label="Extra-topic priority"
        htmlFor="study-path"
        help="Orders grammar outside the core curriculum units. Core units always follow the curriculum order."
      >
        <select
          id="study-path"
          value={settings.preferred_study_path}
          disabled={saving}
          onChange={(e) =>
            void save({ preferred_study_path: e.target.value }, 'Extra-topic priority')
          }
          className={FIELD_CLASS}
          style={FIELD_STYLE}
        >
          {STUDY_PATHS.map((path) => (
            <option key={path.id} value={path.id}>
              {path.label}
            </option>
          ))}
        </select>
      </SettingRow>

      <SettingRow
        label="Ghost Review intensity"
        help="How much extra practice you get on grammar you miss."
      >
        <div
          role="group"
          aria-label="Ghost Review intensity"
          className="flex shrink-0 rounded-lg border p-0.5"
          style={{ backgroundColor: 'var(--bg-canvas)', borderColor: 'var(--border-subtle)' }}
        >
          {GHOST_LEVELS.map((level) => {
            const active = settings.ghost_intensity === level
            return (
              <button
                key={level}
                type="button"
                aria-pressed={active}
                disabled={saving}
                onClick={() => {
                  if (!active) void save({ ghost_intensity: level }, 'Ghost Review intensity')
                }}
                className="btn-tactile grow rounded-md px-3 py-1.5 text-xs font-semibold capitalize cursor-pointer"
                style={{
                  backgroundColor: active ? 'var(--accent-vermilion)' : 'transparent',
                  color: active ? '#ffffff' : 'var(--text-secondary)',
                }}
              >
                {level}
              </button>
            )
          })}
        </div>
      </SettingRow>

      <SettingRow
        label="Vacation Mode"
        help="Pauses due reviews and your streak. Resuming after missed days can reset the streak."
      >
        <button
          type="button"
          aria-label="Vacation Mode"
          aria-pressed={settings.vacation_mode}
          disabled={saving}
          onClick={() => void save({ vacation_mode: !settings.vacation_mode }, 'Vacation Mode')}
          className="btn-tactile flex shrink-0 items-center justify-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-semibold cursor-pointer"
          style={{
            backgroundColor: settings.vacation_mode
              ? 'var(--accent-amber-soft)'
              : 'var(--bg-subtle)',
            borderColor: settings.vacation_mode ? 'var(--accent-amber)' : 'var(--border-subtle)',
            color: settings.vacation_mode ? 'var(--accent-amber)' : 'var(--text-secondary)',
          }}
        >
          <Palmtree className="h-3.5 w-3.5" />
          {settings.vacation_mode ? 'On' : 'Off'}
        </button>
      </SettingRow>

      <SettingRow
        label="Timezone"
        htmlFor="study-timezone"
        help={
          <>
            Your daily goal, streak and heatmap roll over at midnight in this timezone.
            {browserTimezone && !isSameTimezone(browserTimezone, settings.timezone) && (
              <>
                {' '}
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => void save({ timezone: browserTimezone }, 'Timezone')}
                  className="font-semibold underline cursor-pointer disabled:opacity-60"
                  style={{ color: 'var(--accent-indigo)' }}
                >
                  Use this device&apos;s timezone ({browserTimezone.replace(/_/g, ' ')})
                </button>
              </>
            )}
          </>
        }
      >
        <select
          id="study-timezone"
          value={settings.timezone}
          disabled={saving}
          onChange={(e) => void save({ timezone: e.target.value }, 'Timezone')}
          className={FIELD_CLASS}
          style={FIELD_STYLE}
        >
          {timezoneOptions.map((name) => (
            <option key={name} value={name}>
              {name.replace(/_/g, ' ')}
            </option>
          ))}
        </select>
      </SettingRow>

      <div className="border-t pt-5" style={{ borderColor: 'var(--border-subtle)' }}>
        <SettingRow
          label="Study setup"
          help="Revisit your study path, daily goal, JLPT placement check, and WaniKani link."
        >
          <button
            type="button"
            disabled={restartingOnboarding}
            onClick={() => void onRestartOnboarding()}
            className="btn-tactile flex shrink-0 items-center justify-center gap-1.5 rounded-xl border px-3.5 py-2 text-xs font-semibold disabled:opacity-50 cursor-pointer"
            style={{
              borderColor: 'var(--border-subtle)',
              backgroundColor: 'var(--bg-subtle)',
              color: 'var(--text-primary)',
            }}
          >
            <Compass className="h-3.5 w-3.5" />
            {restartingOnboarding ? 'Launching...' : 'Re-run Onboarding Wizard'}
          </button>
        </SettingRow>
      </div>
    </div>
  )
}
