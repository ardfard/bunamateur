import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AlertTriangle, RefreshCw } from 'lucide-react'
import { ApiError, api, setCsrfToken } from './api'
import { AccountSettingsModal } from './components/AccountSettingsModal'
import { EmailVerificationBanner } from './components/EmailVerificationBanner'
import { GrammarDetailModal } from './components/GrammarDetailModal'
import { OnboardingWizard } from './components/OnboardingWizard'
import { useToast } from './components/ToastContext'
import { TopNav } from './components/TopNav'
import { AuthPage } from './pages/AuthPage'
import { ConjugationPage } from './pages/ConjugationPage'
import { DashboardPage } from './pages/DashboardPage'
import { GrammarPage } from './pages/GrammarPage'
import { ReadingLabPage } from './pages/ReadingLabPage'
import { ReviewPage } from './pages/ReviewPage'
import type { AuthUser, DashboardStats, FuriganaMode, PageTab, ReviewMode, SettingsTab } from './types'
import {
  buildRoutePath,
  leaveSettingsPath,
  navigateTo,
  parseRoute,
  pushSettingsPath,
  replaceSettingsPath,
} from './utils/router'
import { playSfx } from './utils/sfx'
import { getBrowserTimezone } from './utils/timezone'

function safeGetStorageItem(key: string): string | null {
  try {
    if (typeof window === 'undefined') return null
    return window.localStorage.getItem(key)
  } catch {
    return null
  }
}

function safeSetStorageItem(key: string, value: string): void {
  try {
    if (typeof window === 'undefined') return
    window.localStorage.setItem(key, value)
  } catch {
    // Ignore storage write errors in restricted environments
  }
}

function getResetRequestFromLocation(): { active: boolean; token: string; needsScrub: boolean } {
  if (typeof window === 'undefined') {
    return { active: false, token: '', needsScrub: false }
  }
  const params = new URLSearchParams(window.location.search)
  const isResetPath =
    window.location.pathname === '/reset-password' ||
    window.location.pathname.startsWith('/reset-password/')
  const rawResetToken =
    params.get('reset_token') ?? (isResetPath ? params.get('token') : null)
  const token = rawResetToken?.trim() ?? ''

  if (token) {
    return { active: true, token, needsScrub: true }
  }
  if (isResetPath) {
    return {
      active: true,
      token: '',
      needsScrub: params.has('token') || params.has('reset_token'),
    }
  }
  return { active: false, token: '', needsScrub: false }
}

function getInitialRoute() {
  if (typeof window === 'undefined') {
    return {
      tab: 'dashboard' as PageTab,
      grammarSlug: null as string | null,
      reviewMode: 'review' as ReviewMode,
      settingsTab: null as SettingsTab | null,
    }
  }
  const parsed = parseRoute(window.location.pathname, window.location.search)
  return {
    tab: parsed.tab,
    grammarSlug: parsed.grammarSlug ?? null,
    reviewMode: parsed.reviewMode ?? 'review',
    settingsTab: parsed.settingsTab ?? null,
  }
}

export const App: React.FC = () => {
  const initialRoute = useMemo(() => getInitialRoute(), [])
  const initialReset = useMemo(() => getResetRequestFromLocation(), [])
  const { toast } = useToast()

  const [user, setUser] = useState<AuthUser | null>(null)
  const [authLoading, setAuthLoading] = useState(true)
  const [resetFlow, setResetFlow] = useState<{ active: boolean; token: string }>({
    active: initialReset.active,
    token: initialReset.token,
  })
  const [authNotice, setAuthNotice] = useState<string | null>(null)
  const [activeTab, setActiveTab] = useState<PageTab>(
    initialRoute.tab === 'wanikani' ? 'dashboard' : initialRoute.tab
  )
  const [reviewMode, setReviewMode] = useState<ReviewMode>(initialRoute.reviewMode)
  const [stats, setStats] = useState<DashboardStats | null>(null)
  const [statsLoading, setStatsLoading] = useState(false)
  const [statsError, setStatsError] = useState<string | null>(null)
  const [initialStatsResolved, setInitialStatsResolved] = useState(false)
  const [selectedGrammarId, setSelectedGrammarId] = useState<number | null>(null)
  const [pendingGrammarSlug, setPendingGrammarSlug] = useState<string | null>(initialRoute.grammarSlug)
  const [accountModalOpen, setAccountModalOpen] = useState(initialRoute.settingsTab !== null)
  const [accountModalTab, setAccountModalTab] = useState<SettingsTab>(
    initialRoute.settingsTab ?? 'profile'
  )
  const [refreshKey, setRefreshKey] = useState(0)

  const slugCacheRef = useRef<Map<string, number>>(new Map())
  const verifyEmailAttemptedRef = useRef(false)
  const lastSmartFuriganaRef = useRef<boolean | null>(null)
  const statsRequestIdRef = useRef(0)
  // Read by late refreshes (such as a review session closing on sign-out) that hold an old `user`
  const signedInRef = useRef(false)
  signedInRef.current = user !== null
  const timezoneDetectedForRef = useRef<AuthUser['id'] | null>(null)

  const [darkMode, setDarkMode] = useState<boolean>(() => {
    return safeGetStorageItem('bunamateur-theme') === 'dark'
  })

  const [furiganaMode, setFuriganaMode] = useState<FuriganaMode>('smart')

  useEffect(() => {
    const root = document.documentElement
    if (darkMode) {
      root.classList.add('dark')
      safeSetStorageItem('bunamateur-theme', 'dark')
    } else {
      root.classList.remove('dark')
      safeSetStorageItem('bunamateur-theme', 'light')
    }
  }, [darkMode])

  // Immediately scrub any ?token= / ?reset_token= from the URL on mount
  useEffect(() => {
    if (typeof window === 'undefined') return
    if (initialReset.needsScrub) {
      window.history.replaceState({}, '', '/reset-password')
    }
  }, [initialReset.needsScrub])

  useEffect(() => {
    let active = true
    api
      .authMe()
      .then((res) => {
        if (active) setUser(res.user)
      })
      .catch(() => {
        if (active) setUser(null)
      })
      .finally(() => {
        if (active) setAuthLoading(false)
      })
    return () => {
      active = false
    }
  }, [])

  // Reset tracked WaniKani smart_furigana preference whenever the active user changes
  useEffect(() => {
    lastSmartFuriganaRef.current = null
  }, [user?.id])

  // Handle /verify-email?token=... on mount (works whether signed in or signed out)
  useEffect(() => {
    if (typeof window === 'undefined') return
    if (window.location.pathname !== '/verify-email') return
    const params = new URLSearchParams(window.location.search)
    const token = params.get('token')?.trim()
    if (!token || verifyEmailAttemptedRef.current) return
    verifyEmailAttemptedRef.current = true

    api
      .verifyEmail(token)
      .then((res) => {
        toast.success(res.message || 'Email verified successfully.')
        window.history.replaceState({}, '', '/')
        api
          .authMe()
          .then((r) => setUser(r.user))
          .catch(() => {})
      })
      .catch((err) => {
        const msg = err instanceof Error ? err.message : ''
        toast.error(msg || 'Verification link is invalid or expired.')
        window.history.replaceState({}, '', '/')
      })
  }, [toast])

  // Sync browser Back/Forward navigation
  useEffect(() => {
    const handlePopState = () => {
      const resetReq = getResetRequestFromLocation()
      if (resetReq.active) {
        setResetFlow({ active: true, token: resetReq.token })
        setAccountModalOpen(false)
        setSelectedGrammarId(null)
        setPendingGrammarSlug(null)
        if (resetReq.needsScrub) {
          window.history.replaceState({}, '', '/reset-password')
        }
        return
      }
      setResetFlow({ active: false, token: '' })

      const route = parseRoute(window.location.pathname, window.location.search)
      if (route.settingsTab) {
        // The modal sits on top of whatever page is open, so leave that page as it is
        setAccountModalTab(route.settingsTab)
        setAccountModalOpen(true)
        return
      }
      setAccountModalOpen(false)
      setActiveTab(route.tab)
      if (route.tab === 'reviews') {
        setReviewMode(route.reviewMode ?? 'review')
      }
      if (route.tab === 'grammar' && route.grammarSlug) {
        const cachedId = slugCacheRef.current.get(route.grammarSlug)
        if (cachedId !== undefined) {
          setSelectedGrammarId(cachedId)
          setPendingGrammarSlug(null)
        } else {
          setPendingGrammarSlug(route.grammarSlug)
        }
      } else {
        setSelectedGrammarId(null)
        setPendingGrammarSlug(null)
      }
    }

    window.addEventListener('popstate', handlePopState)
    return () => window.removeEventListener('popstate', handlePopState)
  }, [])

  // Resolve deep-linked /grammar/:slug into grammar ID once authenticated
  useEffect(() => {
    if (!user || !pendingGrammarSlug) return
    let active = true

    const cachedId = slugCacheRef.current.get(pendingGrammarSlug)
    if (cachedId !== undefined) {
      setSelectedGrammarId(cachedId)
      setPendingGrammarSlug(null)
      return
    }

    api
      .getGrammarList()
      .then((list) => {
        if (!active) return
        for (const item of list) {
          slugCacheRef.current.set(item.slug, item.id)
        }
        const match = list.find((item) => item.slug === pendingGrammarSlug)
        if (match) {
          setSelectedGrammarId(match.id)
        } else {
          toast.error(`Grammar point "${pendingGrammarSlug}" was not found.`)
          navigateTo(buildRoutePath({ tab: 'grammar', grammarSlug: null }), true)
        }
        setPendingGrammarSlug(null)
      })
      .catch((e) => {
        if (!active) return
        console.error('Failed to resolve grammar slug:', e)
        toast.error('Failed to load grammar point.')
        setPendingGrammarSlug(null)
      })

    return () => {
      active = false
    }
  }, [user, pendingGrammarSlug, toast])

  const loadStats = useCallback(async () => {
    if (!user || !signedInRef.current) return
    const reqId = ++statsRequestIdRef.current
    setStatsLoading(true)
    setStatsError(null)
    try {
      let data = await api.getDashboard()
      if (statsRequestIdRef.current !== reqId) return
      // First load for this account: adopt the browser's timezone so days roll at local midnight
      const detected = getBrowserTimezone()
      if (
        !data.srs_settings.timezone_set &&
        detected &&
        timezoneDetectedForRef.current !== user.id
      ) {
        timezoneDetectedForRef.current = user.id
        try {
          await api.updateSrsSettings({ detected_timezone: detected })
          data = await api.getDashboard()
        } catch (e) {
          console.warn('Could not save the detected timezone:', e)
        }
        if (statsRequestIdRef.current !== reqId) return
      }
      setStats(data)
      setStatsError(null)
      if (lastSmartFuriganaRef.current !== data.wanikani.smart_furigana) {
        lastSmartFuriganaRef.current = data.wanikani.smart_furigana
        setFuriganaMode(data.wanikani.smart_furigana ? 'smart' : 'all')
      }
    } catch (e) {
      if (statsRequestIdRef.current !== reqId) return
      if (e instanceof ApiError && e.status === 401) {
        statsRequestIdRef.current += 1
        setCsrfToken(null)
        lastSmartFuriganaRef.current = null
        setUser(null)
        setStats(null)
        setStatsError(null)
        setStatsLoading(false)
        setInitialStatsResolved(false)
        return
      }
      console.error('Failed to load dashboard:', e)
      const msg = e instanceof Error ? e.message : 'Could not load dashboard stats.'
      setStatsError(msg)
      toast.error('Could not refresh dashboard stats.')
    } finally {
      if (statsRequestIdRef.current === reqId) {
        setStatsLoading(false)
        setInitialStatsResolved(true)
      }
    }
  }, [user, toast])

  useEffect(() => {
    if (user) {
      setInitialStatsResolved(false)
      void loadStats()
    } else {
      statsRequestIdRef.current += 1
      setStats(null)
      setStatsError(null)
      setStatsLoading(false)
      setInitialStatsResolved(false)
    }
  }, [user, loadStats])

  const handleRefreshAll = useCallback(async () => {
    await loadStats()
    setRefreshKey((k) => k + 1)
  }, [loadStats])

  const handleReviewsDueChange = useCallback((reviewsDue: number) => {
    setStats((prev) => (prev ? { ...prev, reviews_due: reviewsDue } : prev))
  }, [])

  const openAccountModal = useCallback((tab: SettingsTab = 'profile') => {
    setAccountModalTab(tab)
    setAccountModalOpen(true)
    pushSettingsPath(tab)
  }, [])

  const handleAccountTabChange = useCallback((tab: SettingsTab) => {
    setAccountModalTab(tab)
    replaceSettingsPath(tab)
  }, [])

  const handleCloseAccountModal = useCallback(() => {
    setAccountModalOpen(false)
    leaveSettingsPath(buildRoutePath({ tab: activeTab, reviewMode }))
  }, [activeTab, reviewMode])

  const handleNavigate = useCallback((tab: PageTab) => {
    if (tab === 'wanikani') {
      openAccountModal('wanikani')
      return
    }
    setActiveTab(tab)
    setSelectedGrammarId(null)
    setPendingGrammarSlug(null)
    navigateTo(buildRoutePath({ tab }))
  }, [openAccountModal])

  const handleStartSession = useCallback((mode: ReviewMode) => {
    setReviewMode(mode)
    setActiveTab('reviews')
    setSelectedGrammarId(null)
    setPendingGrammarSlug(null)
    navigateTo(buildRoutePath({ tab: 'reviews', reviewMode: mode }))
  }, [])

  const handleOnboardingCompleted = useCallback(
    async (nextAction: 'lesson' | 'dashboard') => {
      // Signing up through a settings link leaves the modal waiting behind the wizard
      setAccountModalOpen(false)
      if (parseRoute(window.location.pathname).settingsTab) navigateTo('/', true)
      await loadStats()
      setRefreshKey((k) => k + 1)
      if (nextAction === 'lesson') {
        handleStartSession('lesson')
      } else {
        handleNavigate('dashboard')
      }
    },
    [loadStats, handleStartSession, handleNavigate]
  )

  const handleReviewModeChange = useCallback((mode: ReviewMode) => {
    setReviewMode(mode)
    navigateTo(buildRoutePath({ tab: 'reviews', reviewMode: mode }), true)
  }, [])

  const handleSelectGrammar = useCallback((id: number, slug?: string) => {
    setSelectedGrammarId(id)
    setPendingGrammarSlug(null)
    if (slug) {
      slugCacheRef.current.set(slug, id)
      navigateTo(buildRoutePath({ tab: 'grammar', grammarSlug: slug }))
    }
  }, [])

  const handleCloseGrammarModal = useCallback(() => {
    setSelectedGrammarId(null)
    setPendingGrammarSlug(null)
    if (typeof window !== 'undefined' && window.location.pathname.startsWith('/grammar/')) {
      navigateTo(buildRoutePath({ tab: 'grammar', grammarSlug: null }))
    }
  }, [])

  const handleLogout = useCallback(async () => {
    try {
      await api.logout()
    } catch {
      // Clear local session state even if cookie was already expired
    }
    statsRequestIdRef.current += 1
    setCsrfToken(null)
    lastSmartFuriganaRef.current = null
    setUser(null)
    setStats(null)
    setStatsError(null)
    setStatsLoading(false)
    setInitialStatsResolved(false)
    setResetFlow({ active: false, token: '' })
    setAccountModalOpen(false)
    setSelectedGrammarId(null)
    setPendingGrammarSlug(null)
    setActiveTab('dashboard')
    navigateTo('/', true)
    toast.info('Signed out.')
  }, [toast])

  const handleToggleDark = useCallback(() => {
    playSfx('tap')
    setDarkMode((d) => !d)
  }, [])

  const knownKanji = useMemo(() => {
    return new Set(stats?.wanikani.known_kanji_list || [])
  }, [stats])

  if (authLoading) {
    return (
      <div
        className="min-h-screen flex items-center justify-center text-sm"
        style={{ backgroundColor: 'var(--bg-canvas)', color: 'var(--text-muted)' }}
      >
        Loading BunAmateur...
      </div>
    )
  }

  if (user && resetFlow.active) {
    return (
      <AuthPage
        key="auth-reset"
        darkMode={darkMode}
        onToggleDark={handleToggleDark}
        onAuthenticated={(u) => {
          setResetFlow({ active: false, token: '' })
          setAuthNotice(null)
          setUser(u)
        }}
        initialResetMode={true}
        initialResetToken={resetFlow.token}
        authenticatedMode={true}
        onCancelReset={() => {
          setResetFlow({ active: false, token: '' })
          setActiveTab('dashboard')
          navigateTo('/', true)
        }}
        onResetCompleted={async (msg) => {
          // Finish logging out before showing the sign-in form, so a late logout response
          // cannot clear the cookies of an immediate re-login.
          await api.logout().catch(() => {})
          statsRequestIdRef.current += 1
          setCsrfToken(null)
          lastSmartFuriganaRef.current = null
          setUser(null)
          setStats(null)
          setStatsError(null)
          setStatsLoading(false)
          setInitialStatsResolved(false)
          setResetFlow({ active: false, token: '' })
          setAuthNotice(msg)
          setAccountModalOpen(false)
          setSelectedGrammarId(null)
          setPendingGrammarSlug(null)
          setActiveTab('dashboard')
          navigateTo('/', true)
          toast.success(msg)
        }}
      />
    )
  }

  if (!user) {
    return (
      <AuthPage
        key="auth-guest"
        darkMode={darkMode}
        onToggleDark={handleToggleDark}
        initialResetMode={resetFlow.active}
        initialResetToken={resetFlow.token}
        initialNotice={authNotice}
        onCancelReset={() => {
          setResetFlow({ active: false, token: '' })
        }}
        onResetCompleted={() => {
          setResetFlow({ active: false, token: '' })
        }}
        onAuthenticated={(u) => {
          setResetFlow({ active: false, token: '' })
          setAuthNotice(null)
          setUser(u)
          const route = parseRoute(window.location.pathname, window.location.search)
          if (route.settingsTab) {
            setActiveTab('dashboard')
            setAccountModalTab(route.settingsTab)
            setAccountModalOpen(true)
          } else {
            setActiveTab(route.tab)
          }
          if (route.reviewMode) setReviewMode(route.reviewMode)
          if (route.grammarSlug) setPendingGrammarSlug(route.grammarSlug)
        }}
      />
    )
  }

  if (!stats && !initialStatsResolved) {
    return (
      <div
        className="min-h-screen flex items-center justify-center text-sm"
        style={{ backgroundColor: 'var(--bg-canvas)', color: 'var(--text-muted)' }}
      >
        Loading your study dashboard...
      </div>
    )
  }

  if (stats && !stats.onboarding.completed) {
    return (
      <OnboardingWizard
        user={user}
        stats={stats}
        darkMode={darkMode}
        onToggleDark={handleToggleDark}
        onCompleted={handleOnboardingCompleted}
        onWaniKaniConnected={handleRefreshAll}
      />
    )
  }

  return (
    <div className="min-h-screen flex flex-col">
      <TopNav
        activeTab={activeTab}
        onNavigate={handleNavigate}
        reviewsDue={stats?.reviews_due ?? 0}
        streakDays={stats?.streak_days ?? 0}
        wanikani={stats?.wanikani ?? null}
        user={user}
        onOpenAccount={openAccountModal}
        onLogout={handleLogout}
        darkMode={darkMode}
        onToggleDark={handleToggleDark}
      />

      <EmailVerificationBanner
        user={user}
        onVerifiedRefresh={() => {
          void api
            .authMe()
            .then((r) => setUser(r.user))
            .catch(() => {})
        }}
      />

      <main className="flex-1">
        <div key={activeTab} className="animate-fade-up">
          {activeTab === 'dashboard' && stats && (
            <DashboardPage
              stats={stats}
              onStartSession={handleStartSession}
              onNavigate={handleNavigate}
              onOpenSettings={openAccountModal}
              onSelectGrammar={handleSelectGrammar}
              onRefresh={handleRefreshAll}
              refreshKey={refreshKey}
            />
          )}

          {activeTab === 'dashboard' && !stats && (
            <div className="mx-auto flex max-w-md flex-col items-center px-4 py-16 text-center">
              {statsLoading ? (
                <div className="text-sm" style={{ color: 'var(--text-muted)' }}>
                  Loading your study dashboard...
                </div>
              ) : (
                <div
                  className="w-full rounded-2xl border p-6 shadow-sm"
                  style={{
                    backgroundColor: 'var(--bg-surface)',
                    borderColor: 'var(--border-subtle)',
                  }}
                  role="alert"
                >
                  <div
                    className="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-xl"
                    style={{
                      backgroundColor: 'var(--accent-vermilion-soft)',
                      color: 'var(--accent-vermilion)',
                    }}
                  >
                    <AlertTriangle className="h-5 w-5" />
                  </div>
                  <h1 className="text-base font-bold">Could not load your dashboard</h1>
                  <p className="mt-1.5 text-sm" style={{ color: 'var(--text-secondary)' }}>
                    {statsError || 'An unexpected error occurred while loading dashboard stats.'}
                  </p>
                  <div className="mt-5 flex items-center justify-center">
                    <button
                      type="button"
                      onClick={() => void loadStats()}
                      className="btn-tactile inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-sm font-semibold text-white cursor-pointer"
                      style={{ backgroundColor: 'var(--accent-vermilion)' }}
                    >
                      <RefreshCw className="h-4 w-4" />
                      Retry
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}

          {activeTab === 'reviews' && (
            <ReviewPage
              initialMode={reviewMode}
              onModeChange={handleReviewModeChange}
              furiganaMode={furiganaMode}
              onChangeFuriganaMode={setFuriganaMode}
              knownKanji={knownKanji}
              highlightKnown={stats?.wanikani.highlight_known_kanji ?? true}
              onSessionComplete={handleRefreshAll}
              onReviewsDueChange={handleReviewsDueChange}
              onGoToDashboard={() => handleNavigate('dashboard')}
              stats={stats}
              statsLoading={statsLoading}
            />
          )}

          {activeTab === 'grammar' && (
            <GrammarPage
              onSelectGrammar={handleSelectGrammar}
              refreshKey={refreshKey}
            />
          )}

          {activeTab === 'conjugation' && <ConjugationPage />}

          {activeTab === 'reading' && (
            <ReadingLabPage
              furiganaMode={furiganaMode}
              knownKanji={knownKanji}
              highlightKnown={stats?.wanikani.highlight_known_kanji ?? true}
              onSelectGrammar={handleSelectGrammar}
            />
          )}
        </div>
      </main>

      <GrammarDetailModal
        grammarId={selectedGrammarId}
        onClose={handleCloseGrammarModal}
        onChanged={handleRefreshAll}
        furiganaMode={furiganaMode}
        knownKanji={knownKanji}
        highlightKnown={stats?.wanikani.highlight_known_kanji ?? true}
      />

      <AccountSettingsModal
        open={accountModalOpen}
        initialTab={accountModalTab}
        onTabChange={handleAccountTabChange}
        onClose={handleCloseAccountModal}
        onUserUpdated={(updatedUser) => setUser(updatedUser)}
        wanikaniStatus={stats?.wanikani ?? null}
        knownKanji={knownKanji}
        onWaniKaniUpdated={handleRefreshAll}
        onRestartOnboarding={handleRefreshAll}
        studySettings={stats?.srs_settings ?? null}
        onStudySettingsUpdated={handleRefreshAll}
      />
    </div>
  )
}
