import type { PageTab, ReviewMode, SettingsTab } from '../types'

export interface AppRoute {
  tab: PageTab
  grammarSlug?: string | null
  reviewMode?: ReviewMode
  /** Set when the URL opens the Settings modal on this tab. */
  settingsTab?: SettingsTab
}

const VALID_REVIEW_MODES = new Set<ReviewMode>(['review', 'lesson', 'cram', 'ghost'])
const VALID_SETTINGS_TABS = new Set<SettingsTab>([
  'profile',
  'study',
  'password',
  'sessions',
  'wanikani',
])

function safeDecodeURIComponent(value: string): string {
  try {
    return decodeURIComponent(value)
  } catch {
    return value
  }
}

export function parseRoute(pathname: string, search = ''): AppRoute {
  const normalized = pathname.replace(/\/+$/, '') || '/'

  if (normalized === '/') {
    return { tab: 'dashboard' }
  }

  if (normalized === '/reviews') {
    const params = new URLSearchParams(search)
    const rawMode = params.get('mode')
    if (rawMode && VALID_REVIEW_MODES.has(rawMode as ReviewMode)) {
      return { tab: 'reviews', reviewMode: rawMode as ReviewMode }
    }
    return { tab: 'reviews' }
  }

  if (normalized === '/grammar') {
    return { tab: 'grammar', grammarSlug: null }
  }

  if (normalized.startsWith('/grammar/')) {
    const rawSlug = normalized.slice('/grammar/'.length)
    if (rawSlug && !rawSlug.includes('/')) {
      return { tab: 'grammar', grammarSlug: safeDecodeURIComponent(rawSlug) }
    }
    return { tab: 'grammar', grammarSlug: null }
  }

  if (normalized === '/conjugation') {
    return { tab: 'conjugation' }
  }

  if (normalized === '/reading') {
    return { tab: 'reading' }
  }

  if (normalized === '/settings' || normalized.startsWith('/settings/')) {
    const raw = normalized.slice('/settings/'.length) as SettingsTab
    return { tab: 'dashboard', settingsTab: VALID_SETTINGS_TABS.has(raw) ? raw : 'profile' }
  }

  // Older address of /settings/wanikani, kept working for existing links
  if (normalized === '/wanikani') {
    return { tab: 'wanikani', settingsTab: 'wanikani' }
  }

  return { tab: 'dashboard' }
}

export function buildRoutePath(route: AppRoute): string {
  if (route.settingsTab) return `/settings/${route.settingsTab}`
  switch (route.tab) {
    case 'dashboard':
      return '/'
    case 'reviews':
      if (route.reviewMode && route.reviewMode !== 'review') {
        return `/reviews?mode=${encodeURIComponent(route.reviewMode)}`
      }
      return '/reviews'
    case 'grammar':
      if (route.grammarSlug) {
        return `/grammar/${encodeURIComponent(route.grammarSlug)}`
      }
      return '/grammar'
    case 'conjugation':
      return '/conjugation'
    case 'reading':
      return '/reading'
    case 'wanikani':
      return '/wanikani'
    default:
      return '/'
  }
}

export function navigateTo(path: string, replace = false): void {
  if (typeof window === 'undefined' || !window.history) return
  const current = `${window.location.pathname}${window.location.search}`
  if (current === path) return
  if (replace) {
    window.history.replaceState(null, '', path)
  } else {
    window.history.pushState(null, '', path)
  }
}

/** Puts the Settings modal's URL in the address bar, on top of the page it was opened from. */
export function pushSettingsPath(tab: SettingsTab): void {
  if (typeof window === 'undefined' || !window.history) return
  window.history.pushState(
    { settingsOverPage: true },
    '',
    buildRoutePath({ tab: 'dashboard', settingsTab: tab })
  )
}

/** Updates the URL when switching tabs inside the modal, without adding a Back step per tab. */
export function replaceSettingsPath(tab: SettingsTab): void {
  if (typeof window === 'undefined' || !window.history) return
  window.history.replaceState(
    window.history.state,
    '',
    buildRoutePath({ tab: 'dashboard', settingsTab: tab })
  )
}

/** Leaves the modal's URL: back to the page it was opened from, or to `fallback` for a deep link. */
export function leaveSettingsPath(fallback: string): void {
  if (typeof window === 'undefined' || !window.history) return
  if (!parseRoute(window.location.pathname).settingsTab) return
  if (window.history.state?.settingsOverPage) {
    window.history.back()
  } else {
    navigateTo(fallback, true)
  }
}
