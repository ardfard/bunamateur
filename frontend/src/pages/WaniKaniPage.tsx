import React, { useEffect, useState } from 'react'
import { CheckCircle2, ChevronDown, ChevronUp, Clock, Info, KeyRound, RefreshCw, Unlink } from 'lucide-react'
import { api } from '../api'
import type { WaniKaniStatus, WaniKaniSyncStatus } from '../types'
import { RubyText } from '../utils/furigana'
import { plural } from '../utils/plural'
import {
  buildKanjiGridView,
  formatPassedKanjiCount,
  PASSED_KANJI_TOOLTIP,
  shouldShowTokenForm,
} from '../utils/wanikaniKanji'

type WaniKaniSettings = Pick<
  WaniKaniStatus,
  'smart_furigana' | 'highlight_known_kanji' | 'auto_sync_enabled' | 'auto_sync_interval_mins'
>

const pickSettings = (s: WaniKaniStatus): WaniKaniSettings => ({
  smart_furigana: s.smart_furigana,
  highlight_known_kanji: s.highlight_known_kanji,
  auto_sync_enabled: s.auto_sync_enabled,
  auto_sync_interval_mins: s.auto_sync_interval_mins,
})

interface WaniKaniPageProps {
  status: WaniKaniStatus
  knownKanji: Set<string>
  onUpdated: () => void
  embedded?: boolean
}

export const WaniKaniPage: React.FC<WaniKaniPageProps> = ({
  status,
  knownKanji,
  onUpdated,
  embedded = false,
}) => {
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [savingSetting, setSavingSetting] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [successMsg, setSuccessMsg] = useState<string | null>(null)
  const [replacingToken, setReplacingToken] = useState(false)
  const [kanjiExpanded, setKanjiExpanded] = useState(false)
  const [showPassedRule, setShowPassedRule] = useState(false)
  const [liveSync, setLiveSync] = useState<WaniKaniSyncStatus | null>(null)
  // Bumped when the user starts a sync, so polling restarts even if status.sync_status is unchanged.
  const [pollEpoch, setPollEpoch] = useState(0)
  // Settings returned by the last save. They apply until the parent passes a fresh `status`, so a
  // quick second toggle builds on the first one instead of on stale props.
  const [savedSettings, setSavedSettings] = useState<WaniKaniSettings | null>(null)
  useEffect(() => {
    setSavedSettings(null)
  }, [status])
  useEffect(() => {
    if (!status.connected) {
      setReplacingToken(false)
      setKanjiExpanded(false)
      setShowPassedRule(false)
    }
  }, [status.connected])
  const settings: WaniKaniSettings = savedSettings ?? {
    smart_furigana: status.smart_furigana,
    highlight_known_kanji: status.highlight_known_kanji,
    auto_sync_enabled: status.auto_sync_enabled,
    auto_sync_interval_mins: status.auto_sync_interval_mins,
  }

  const effectiveSyncStatus = liveSync?.sync_status ?? status.sync_status
  const effectiveSyncMessage = liveSync?.sync_message ?? status.sync_message
  const effectiveSyncPages = liveSync?.sync_progress_pages ?? status.sync_progress_pages
  const effectiveSyncItems = liveSync?.sync_progress_items ?? status.sync_progress_items
  const effectiveSyncError = liveSync ? liveSync.sync_error : status.sync_error
  const isSyncRunning = effectiveSyncStatus === 'running'

  // Poll sync progress while a background WaniKani job is running
  useEffect(() => {
    if (status.sync_status !== 'running') {
      setLiveSync(null)
      return
    }

    let cancelled = false
    let timerId: number | null = null

    const poll = async () => {
      try {
        const prog = await api.getWaniKaniSyncStatus()
        if (cancelled) return
        setLiveSync(prog)
        if (prog.sync_status !== 'running') {
          if (prog.sync_status === 'completed') {
            setSuccessMsg(prog.sync_message || 'WaniKani sync complete!')
          } else if (prog.sync_status === 'failed') {
            setError(prog.sync_error || 'Background WaniKani sync failed')
          }
          onUpdated()
          return
        }
      } catch {
        // Ignore transient poll hiccup and retry
      }
      if (!cancelled) {
        timerId = window.setTimeout(poll, 1500)
      }
    }

    timerId = window.setTimeout(poll, 1500)

    return () => {
      cancelled = true
      if (timerId !== null) {
        window.clearTimeout(timerId)
      }
    }
  }, [status.sync_status, onUpdated, pollEpoch])

  const handleConnect = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!token.trim()) return
    setBusy(true)
    setError(null)
    setSuccessMsg(null)
    try {
      const res = await api.connectWaniKani(token.trim())
      setLiveSync(null)
      setPollEpoch((n) => n + 1)
      setToken('')
      setReplacingToken(false)
      setSuccessMsg(
        `Connected as ${res.username} (Level ${res.level}) — background sync started!`
      )
      onUpdated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to connect WaniKani')
    } finally {
      setBusy(false)
    }
  }

  const handleResync = async (full = false) => {
    setBusy(true)
    setError(null)
    try {
      await api.syncWaniKani(full)
      setLiveSync(null)
      setPollEpoch((n) => n + 1)
      setSuccessMsg(full ? 'Full WaniKani resync started...' : 'Incremental WaniKani sync started...')
      onUpdated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Sync failed')
    } finally {
      setBusy(false)
    }
  }

  const handleDisconnect = async () => {
    setBusy(true)
    setError(null)
    setSuccessMsg(null)
    try {
      await api.disconnectWaniKani()
      setLiveSync(null)
      setToken('')
      setReplacingToken(false)
      setKanjiExpanded(false)
      setShowPassedRule(false)
      setSuccessMsg('WaniKani disconnected.')
      onUpdated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to disconnect WaniKani')
    } finally {
      setBusy(false)
    }
  }

  const toggleSetting = async (field: 'smart_furigana' | 'highlight_known_kanji' | 'auto_sync_enabled') => {
    if (savingSetting) return
    setSavingSetting(true)
    setError(null)
    try {
      const nextSmart = field === 'smart_furigana' ? !settings.smart_furigana : settings.smart_furigana
      const nextHigh =
        field === 'highlight_known_kanji'
          ? !settings.highlight_known_kanji
          : settings.highlight_known_kanji
      const nextAuto =
        field === 'auto_sync_enabled' ? !settings.auto_sync_enabled : settings.auto_sync_enabled
      const updated = await api.updateWaniKaniSettings(
        nextSmart,
        nextHigh,
        nextAuto,
        settings.auto_sync_interval_mins
      )
      setSavedSettings(pickSettings(updated))
      onUpdated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update WaniKani setting')
    } finally {
      setSavingSetting(false)
    }
  }

  const changeAutoSyncInterval = async (mins: number) => {
    if (savingSetting) return
    setSavingSetting(true)
    setError(null)
    try {
      const updated = await api.updateWaniKaniSettings(
        settings.smart_furigana,
        settings.highlight_known_kanji,
        settings.auto_sync_enabled,
        mins
      )
      setSavedSettings(pickSettings(updated))
      onUpdated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update auto-sync interval')
    } finally {
      setSavingSetting(false)
    }
  }

  const kanjiGrid = buildKanjiGridView(status, kanjiExpanded)
  const showTokenForm = shouldShowTokenForm(status.connected, replacingToken)

  return (
    <div
      className={
        embedded
          ? 'flex flex-col gap-5'
          : 'mx-auto flex max-w-[1040px] flex-col gap-6 px-4 py-8 sm:px-8'
      }
    >
      {!embedded && (
        <div>
          <h1 className="text-2xl font-bold tracking-tight">WaniKani API v2 Integration</h1>
          <p className="mt-1 text-sm" style={{ color: 'var(--text-secondary)' }}>
            Sync your WaniKani kanji & vocabulary directly through the Rust backend. BunAmateur uses your Guru+ kanji to power Smart Furigana and Kanji Readiness scores.
          </p>
        </div>
      )}

      {error && (
        <div
          className="rounded-xl border px-4 py-3 text-sm font-medium"
          style={{
            backgroundColor: 'var(--accent-vermilion-soft)',
            borderColor: 'var(--accent-vermilion)',
            color: 'var(--accent-vermilion)',
          }}
        >
          {error}
        </div>
      )}

      {successMsg && (
        <div
          className="flex items-center gap-2 rounded-xl border px-4 py-3 text-sm font-medium"
          style={{
            backgroundColor: 'var(--accent-matcha-soft)',
            borderColor: 'var(--accent-matcha)',
            color: 'var(--accent-matcha)',
          }}
        >
          <CheckCircle2 className="h-4 w-4 shrink-0" />
          <span>{successMsg}</span>
        </div>
      )}

      {/* Connection Status Card */}
      <div
        className="flex flex-col gap-5 rounded-2xl border p-6"
        style={{
          backgroundColor: 'var(--bg-surface)',
          borderColor: status.connected ? 'var(--wk-pink)' : 'var(--border-subtle)',
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2.5">
              <h2 className="text-lg font-bold">
                {status.connected
                  ? `Connected as ${status.username || 'WaniKani learner'}`
                  : 'Connect Your WaniKani Account'}
              </h2>
              {status.connected && (
                <span
                  className="font-mono-code rounded-full px-2.5 py-0.5 text-xs font-bold text-white"
                  style={{ backgroundColor: 'var(--wk-pink)' }}
                >
                  Level {status.level}
                </span>
              )}
            </div>
            {status.connected && (
              <p
                className="font-mono-code mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs"
                style={{ color: 'var(--text-muted)' }}
              >
                <span>
                  {status.last_synced_at
                    ? `Last synced: ${new Date(status.last_synced_at).toLocaleString()}`
                    : 'Not synced yet'}
                </span>
                <span aria-hidden="true">·</span>
                <span title={PASSED_KANJI_TOOLTIP}>{formatPassedKanjiCount(status.kanji_known)}</span>
              </p>
            )}
          </div>

          {status.connected && (
            <div className="flex flex-wrap items-center gap-2">
              <button
                onClick={() => handleResync(false)}
                disabled={busy || isSyncRunning}
                className="flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white cursor-pointer disabled:opacity-60"
                style={{ backgroundColor: 'var(--wk-pink)' }}
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 ${busy || isSyncRunning ? 'animate-spin' : ''}`}
                />
                {isSyncRunning ? 'Syncing...' : 'Sync Now'}
              </button>
              <button
                onClick={() => handleResync(true)}
                disabled={busy || isSyncRunning}
                className="rounded-xl border px-3 py-2 text-xs font-semibold cursor-pointer disabled:opacity-60"
                style={{
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-secondary)',
                }}
              >
                Full Resync
              </button>
              {!replacingToken && (
                <button
                  type="button"
                  onClick={() => {
                    setReplacingToken(true)
                    setError(null)
                  }}
                  disabled={busy}
                  className="flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold cursor-pointer disabled:opacity-60"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  <KeyRound className="h-3.5 w-3.5" />
                  Replace token
                </button>
              )}
              <button
                onClick={handleDisconnect}
                disabled={busy}
                className="flex items-center gap-1.5 rounded-xl border px-3.5 py-2 text-xs font-semibold cursor-pointer"
                style={{
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-secondary)',
                }}
              >
                <Unlink className="h-3.5 w-3.5" />
                Disconnect
              </button>
            </div>
          )}
        </div>

        {/* Live Background Sync Progress / Error Banner */}
        {isSyncRunning && (
          <div
            className="flex items-center justify-between gap-3 rounded-xl border px-4 py-3 text-xs"
            style={{
              backgroundColor: 'var(--wk-pink-soft)',
              borderColor: 'var(--wk-pink)',
              color: 'var(--wk-pink)',
            }}
          >
            <div className="flex items-center gap-2 font-semibold">
              <RefreshCw className="h-3.5 w-3.5 animate-spin shrink-0" />
              <span>{effectiveSyncMessage || 'Syncing WaniKani progress in background...'}</span>
            </div>
            <span className="font-mono-code shrink-0">
              {plural(effectiveSyncPages, 'page')} • {plural(effectiveSyncItems, 'item')}
            </span>
          </div>
        )}

        {effectiveSyncStatus === 'failed' && effectiveSyncError && (
          <div
            className="rounded-xl border px-4 py-3 text-xs font-medium"
            style={{
              backgroundColor: 'var(--accent-vermilion-soft)',
              borderColor: 'var(--accent-vermilion)',
              color: 'var(--accent-vermilion)',
            }}
          >
            Last background sync failed: {effectiveSyncError}
          </div>
        )}

        {/* Connect / Replace Token Form */}
        {showTokenForm && (
          <>
            <form onSubmit={handleConnect} className="flex flex-col gap-3 sm:flex-row">
              <div
                className="flex flex-1 items-center gap-2.5 rounded-xl border px-3.5 py-2.5"
                style={{
                  backgroundColor: 'var(--bg-canvas)',
                  borderColor: 'var(--border-subtle)',
                }}
              >
                <KeyRound className="h-4 w-4 shrink-0" style={{ color: 'var(--text-muted)' }} />
                <input
                  type="password"
                  value={token}
                  onChange={(e) => setToken(e.target.value)}
                  placeholder={
                    status.connected
                      ? 'Paste new WaniKani Personal Access Token (v2, read-only)...'
                      : 'Paste WaniKani Personal Access Token (v2, read-only)...'
                  }
                  className="w-full bg-transparent text-sm outline-none"
                  style={{ color: 'var(--text-primary)' }}
                />
              </div>
              <button
                type="submit"
                disabled={busy || !token.trim()}
                className="rounded-xl px-5 py-2.5 text-sm font-semibold text-white disabled:opacity-50 cursor-pointer"
                style={{ backgroundColor: 'var(--wk-pink)' }}
              >
                {busy ? 'Syncing...' : status.connected ? 'Update & Sync' : 'Connect & Sync'}
              </button>
              {status.connected && replacingToken && (
                <button
                  type="button"
                  onClick={() => {
                    setReplacingToken(false)
                    setToken('')
                    setError(null)
                  }}
                  disabled={busy}
                  className="rounded-xl border px-4 py-2.5 text-sm font-semibold cursor-pointer disabled:opacity-50"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  Cancel
                </button>
              )}
            </form>

            <p className="text-xs" style={{ color: 'var(--text-muted)' }}>
              Generate a read-only API v2 token at <strong>wanikani.com/settings/personal_access_tokens</strong>. Your token is encrypted at rest (AES-256-GCM) in PostgreSQL and never sent anywhere except <code>api.wanikani.com/v2</code>.
            </p>
          </>
        )}
      </div>

      {/* Live Smart Furigana Controls + Preview */}
      <div className="grid grid-cols-1 gap-6 md:grid-cols-2">
        <div
          className="flex flex-col gap-4 rounded-2xl border p-6"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <h3 className="text-base font-bold">Smart Furigana Behavior</h3>

          <label className="flex items-center justify-between gap-4 cursor-pointer">
            <div>
              <div className="text-sm font-semibold">Hide Furigana on Passed Kanji (Guru+)</div>
              <div className="text-xs" style={{ color: 'var(--text-secondary)' }}>
                Automatically hide readings above kanji passed (Guru+) in WaniKani. Hover any kanji to peek.
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.smart_furigana}
              disabled={savingSetting}
              onChange={() => toggleSetting('smart_furigana')}
              className="h-5 w-5 accent-pink-600 cursor-pointer disabled:opacity-50"
            />
          </label>

          <label className="flex items-center justify-between gap-4 cursor-pointer">
            <div>
              <div className="text-sm font-semibold">Subtle WaniKani Kanji Underline</div>
              <div className="text-xs" style={{ color: 'var(--text-secondary)' }}>
                Show a delicate pink dotted underline under kanji synced from WaniKani.
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.highlight_known_kanji}
              disabled={savingSetting}
              onChange={() => toggleSetting('highlight_known_kanji')}
              className="h-5 w-5 accent-pink-600 cursor-pointer disabled:opacity-50"
            />
          </label>

          <div className="border-t pt-3 flex flex-col gap-3" style={{ borderColor: 'var(--border-subtle)' }}>
            <label className="flex items-center justify-between gap-4 cursor-pointer">
              <div>
                <div className="flex items-center gap-1.5 text-sm font-semibold">
                  <Clock className="h-3.5 w-3.5" style={{ color: 'var(--wk-pink)' }} />
                  Scheduled Incremental Auto-Sync
                </div>
                <div className="text-xs" style={{ color: 'var(--text-secondary)' }}>
                  Automatically fetches only updated assignments in the background using ETag &amp; updated_after.
                </div>
              </div>
              <input
                type="checkbox"
                checked={settings.auto_sync_enabled}
                disabled={savingSetting}
                onChange={() => toggleSetting('auto_sync_enabled')}
                className="h-5 w-5 accent-pink-600 cursor-pointer disabled:opacity-50"
              />
            </label>

            {settings.auto_sync_enabled && (
              <div className="flex items-center justify-between gap-3 text-xs">
                <span style={{ color: 'var(--text-secondary)' }}>Auto-sync cadence</span>
                <select
                  value={settings.auto_sync_interval_mins}
                  disabled={savingSetting}
                  onChange={(e) => changeAutoSyncInterval(Number(e.target.value))}
                  className="font-mono-code rounded-lg border px-2.5 py-1.5 text-xs outline-none disabled:opacity-50"
                  style={{
                    backgroundColor: 'var(--bg-canvas)',
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-primary)',
                  }}
                >
                  <option value={30}>Every 30 min</option>
                  <option value={60}>Every 1 hour</option>
                  <option value={180}>Every 3 hours</option>
                  <option value={360}>Every 6 hours</option>
                  <option value={1440}>Daily</option>
                </select>
              </div>
            )}
          </div>
        </div>

        <div
          className="flex flex-col gap-3 rounded-2xl border p-6"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <h3 className="text-base font-bold">Live Smart Furigana Preview</h3>
          <p className="text-xs" style={{ color: 'var(--text-secondary)' }}>
            Notice how basic kanji (like 毎日, 日本語, 勉強) drop their furigana once synced, while harder kanji (like 曖昧 or 納豆) keep their readings!
          </p>
          <div
            className="rounded-xl border p-4 font-jp text-xl leading-[2.3]"
            style={{
              backgroundColor: 'var(--bg-canvas)',
              borderColor: 'var(--border-subtle)',
            }}
          >
            <RubyText
              text="[毎日|まいにち][日本語|にほんご]を[勉強|べんきょう]しているおかげで、[納豆|なっとう]や[富士山|ふじさん]の[新聞|しんぶん]も[読|よ]めます。"
              furiganaMode={settings.smart_furigana ? 'smart' : 'all'}
              knownKanji={knownKanji}
              highlightKnown={settings.highlight_known_kanji}
            />
          </div>
        </div>
      </div>

      {/* Synced Kanji Showcase */}
      {status.connected && kanjiGrid.totalCount > 0 && (
        <div
          className="flex flex-col gap-4 rounded-2xl border p-6"
          style={{
            backgroundColor: 'var(--bg-surface)',
            borderColor: 'var(--border-subtle)',
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <h3 className="text-base font-bold">Synced WaniKani Kanji</h3>
              <button
                type="button"
                title={PASSED_KANJI_TOOLTIP}
                aria-expanded={showPassedRule}
                onClick={() => setShowPassedRule((v) => !v)}
                className="font-mono-code inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold cursor-pointer"
                style={{
                  backgroundColor: 'var(--wk-pink-soft)',
                  color: 'var(--wk-pink)',
                }}
              >
                <span>{formatPassedKanjiCount(status.kanji_known)}</span>
                <Info className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              </button>
            </div>
            <div className="flex items-center gap-2.5">
              <span className="font-mono-code text-xs" style={{ color: 'var(--text-muted)' }}>
                {kanjiGrid.canToggle && !kanjiExpanded
                  ? `Showing ${kanjiGrid.shownCount} of ${kanjiGrid.totalCount}`
                  : `Showing all ${kanjiGrid.totalCount}`}
              </span>
              {kanjiGrid.canToggle && (
                <button
                  type="button"
                  onClick={() => setKanjiExpanded((v) => !v)}
                  aria-expanded={kanjiExpanded}
                  className="inline-flex items-center gap-1 rounded-xl border px-3 py-1.5 text-xs font-semibold cursor-pointer"
                  style={{
                    borderColor: 'var(--border-subtle)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  {kanjiExpanded ? (
                    <>
                      Collapse
                      <ChevronUp className="h-3.5 w-3.5" />
                    </>
                  ) : (
                    <>
                      Show all ({kanjiGrid.totalCount})
                      <ChevronDown className="h-3.5 w-3.5" />
                    </>
                  )}
                </button>
              )}
            </div>
          </div>

          {showPassedRule && (
            <div
              className="rounded-xl border px-3.5 py-2.5 text-xs"
              style={{
                backgroundColor: 'var(--bg-canvas)',
                borderColor: 'var(--border-subtle)',
                color: 'var(--text-secondary)',
              }}
            >
              {PASSED_KANJI_TOOLTIP}
            </div>
          )}

          <div className="flex flex-col gap-4">
            {kanjiGrid.groups.map((group) => (
              <div key={group.level ?? 'all'} className="flex flex-col gap-2">
                {group.level !== null && (
                  <div className="flex items-center justify-between gap-2">
                    <span
                      className="text-xs font-semibold"
                      style={{ color: 'var(--text-secondary)' }}
                    >
                      Level {group.level}
                    </span>
                    <span
                      className="font-mono-code text-xs"
                      style={{ color: 'var(--text-muted)' }}
                    >
                      {group.kanji.length < group.totalInLevel
                        ? `${group.kanji.length} of ${group.totalInLevel}`
                        : `${group.totalInLevel}`}
                    </span>
                  </div>
                )}
                <div className="flex flex-wrap gap-1.5">
                  {group.kanji.map((k, idx) => (
                    <span
                      key={`${group.level ?? 'all'}-${k}-${idx}`}
                      className="font-jp flex h-9 w-9 items-center justify-center rounded-lg text-base font-bold"
                      style={{
                        backgroundColor: 'var(--wk-pink-soft)',
                        color: 'var(--wk-pink)',
                      }}
                    >
                      {k}
                    </span>
                  ))}
                </div>
              </div>
            ))}
          </div>

          {kanjiGrid.canToggle && kanjiExpanded && (
            <div className="flex justify-center pt-1">
              <button
                type="button"
                onClick={() => setKanjiExpanded(false)}
                className="inline-flex items-center gap-1 rounded-xl border px-3.5 py-2 text-xs font-semibold cursor-pointer"
                style={{
                  borderColor: 'var(--border-subtle)',
                  color: 'var(--text-secondary)',
                }}
              >
                Collapse
                <ChevronUp className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  )
}
