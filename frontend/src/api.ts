import type {
  AccountProfileResponse,
  AccountSessionInfo,
  AuthProvidersResponse,
  AuthResponse,
  CheckPlacementAnswerResponse,
  ConjugationItem,
  DashboardStats,
  GrammarPointDetail,
  GrammarPointSummary,
  ImportProgressResponse,
  OnboardingState,
  PlacementAnswerSubmission,
  PlacementQuestion,
  ReadingAnalyzeResponse,
  ReadingPassage,
  ReviewMode,
  ReviewQueueItem,
  SrsSettings,
  StudyAnalyticsResponse,
  StudyEvent,
  SubmitAnswerRequest,
  SubmitAnswerResponse,
  VocabBookmark,
  WaniKaniStatus,
  WaniKaniSyncStatus,
} from './types'

export class ApiError extends Error {
  status: number
  data?: unknown
  constructor(message: string, status: number, data?: unknown) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.data = data
  }
}

let inMemoryCsrfToken: string | null = null

export function setCsrfToken(token: string | null) {
  inMemoryCsrfToken = token
}

function readCookie(name: string): string | null {
  if (typeof document === 'undefined') return null
  const prefix = `${name}=`
  for (const part of document.cookie.split(';')) {
    const trimmed = part.trim()
    if (trimmed.startsWith(prefix)) {
      return decodeURIComponent(trimmed.slice(prefix.length))
    }
  }
  return null
}

function getCsrfToken(): string | null {
  return readCookie('bunamateur_csrf') || inMemoryCsrfToken
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const method = (init?.method || 'GET').toUpperCase()
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...((init?.headers as Record<string, string>) || {}),
  }

  if (method !== 'GET' && method !== 'HEAD' && method !== 'OPTIONS') {
    const csrf = getCsrfToken()
    if (csrf) {
      headers['X-CSRF-Token'] = csrf
    }
  }

  const res = await fetch(path, {
    credentials: 'include',
    ...init,
    headers,
  })
  const data = await res.json().catch(() => ({}))
  if (!res.ok) {
    throw new ApiError(data.error || `Request failed (${res.status})`, res.status, data)
  }
  return data as T
}

export const api = {
  authProviders: () => request<AuthProvidersResponse>('/api/auth/providers'),

  authMe: async () => {
    const resp = await request<AuthResponse>('/api/auth/me')
    setCsrfToken(resp.csrf_token)
    return resp
  },

  register: async (payload: { email: string; username: string; password: string }) => {
    const resp = await request<AuthResponse>('/api/auth/register', {
      method: 'POST',
      body: JSON.stringify(payload),
    })
    setCsrfToken(resp.csrf_token)
    return resp
  },

  login: async (payload: { email: string; password: string }) => {
    const resp = await request<AuthResponse>('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify(payload),
    })
    setCsrfToken(resp.csrf_token)
    return resp
  },

  logout: async () => {
    const resp = await request<{ ok: boolean }>('/api/auth/logout', { method: 'POST' })
    setCsrfToken(null)
    return resp
  },

  getDashboard: () => request<DashboardStats>('/api/dashboard'),

  getPlacementQuestions: () => request<PlacementQuestion[]>('/api/onboarding/placement'),

  checkPlacementAnswer: (payload: {
    grammar_id: number
    sentence_id: number
    user_input: string
  }) =>
    request<CheckPlacementAnswerResponse>('/api/onboarding/placement/check', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  completeOnboarding: (payload: {
    study_path: string
    placement_jlpt: string
    daily_goal?: number
    known_grammar_ids: number[]
    placement_answers?: PlacementAnswerSubmission[]
  }) =>
    request<OnboardingState>('/api/onboarding/complete', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  resetOnboarding: () =>
    request<OnboardingState>('/api/onboarding/reset', {
      method: 'POST',
    }),

  getSrsSettings: () => request<SrsSettings>('/api/settings/srs'),

  updateSrsSettings: (payload: {
    vacation_mode?: boolean
    ghost_intensity?: string
    daily_goal?: number
    preferred_study_path?: string
    timezone?: string
    detected_timezone?: string
  }) =>
    request<SrsSettings>('/api/settings/srs', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  exportProgressText: async (format: 'json' | 'csv'): Promise<string> => {
    const res = await fetch(`/api/export/progress?format=${format}`, {
      credentials: 'include',
    })
    if (!res.ok) {
      throw new ApiError(`Export failed (${res.status})`, res.status)
    }
    return res.text()
  },

  importProgress: (format: 'json' | 'csv', data: string) =>
    request<ImportProgressResponse>('/api/import/progress', {
      method: 'POST',
      body: JSON.stringify({ format, data }),
    }),

  getReviews: (mode: ReviewMode, jlpt = 'ALL', limit = 20) =>
    request<ReviewQueueItem[]>(
      `/api/reviews?mode=${encodeURIComponent(mode)}&jlpt=${encodeURIComponent(jlpt)}&limit=${limit}`
    ),

  submitReview: (payload: SubmitAnswerRequest) =>
    request<SubmitAnswerResponse>('/api/reviews/submit', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  undoReview: (payload: {
    grammar_id: number
    previous_srs_stage: number
    previous_ghost_level: number
    review_log_id: number | null
  }) =>
    request<{ ok: boolean; reviews_due: number | null }>('/api/reviews/undo', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  /** Fire and forget: losing an event must never get in the learner's way. */
  recordEvent: (event: StudyEvent) => {
    request<{ ok: boolean }>('/api/events', {
      method: 'POST',
      body: JSON.stringify(event),
      keepalive: true,
    }).catch(() => {})
  },

  startLesson: (grammar_id: number) =>
    request<{ ok: boolean }>('/api/lessons/start', {
      method: 'POST',
      body: JSON.stringify({ grammar_id }),
    }),

  getGrammarList: (params?: { jlpt?: string; q?: string; status?: string }) => {
    const qs = new URLSearchParams()
    if (params?.jlpt) qs.set('jlpt', params.jlpt)
    if (params?.q) qs.set('q', params.q)
    if (params?.status) qs.set('status', params.status)
    return request<GrammarPointSummary[]>(`/api/grammar?${qs.toString()}`)
  },

  getGrammarDetail: (id: number) => request<GrammarPointDetail>(`/api/grammar/${id}`),

  saveGrammarNotes: (id: number, notes: string) =>
    request<{ ok: boolean }>(`/api/grammar/${id}/notes`, {
      method: 'PUT',
      body: JSON.stringify({ notes }),
    }),

  resetGrammarProgress: (id: number) =>
    request<{ ok: boolean }>(`/api/grammar/${id}/reset`, {
      method: 'POST',
    }),

  getReadingPassages: () => request<ReadingPassage[]>('/api/reading/passages'),

  analyzeReading: (text: string) =>
    request<ReadingAnalyzeResponse>('/api/reading/analyze', {
      method: 'POST',
      body: JSON.stringify({ text }),
    }),

  getConjugations: (form = 'all') =>
    request<ConjugationItem[]>(`/api/conjugation?form=${encodeURIComponent(form)}`),

  getWaniKaniStatus: () => request<WaniKaniStatus>('/api/wanikani/status'),

  getWaniKaniSyncStatus: () => request<WaniKaniSyncStatus>('/api/wanikani/sync/status'),

  connectWaniKani: (api_token: string) =>
    request<WaniKaniStatus>('/api/wanikani/connect', {
      method: 'POST',
      body: JSON.stringify({ api_token }),
    }),

  syncWaniKani: (full = false) =>
    request<WaniKaniStatus>(`/api/wanikani/sync${full ? '?full=true' : ''}`, { method: 'POST' }),

  disconnectWaniKani: () =>
    request<WaniKaniStatus>('/api/wanikani/disconnect', { method: 'POST' }),

  updateWaniKaniSettings: (
    smart_furigana: boolean,
    highlight_known_kanji: boolean,
    auto_sync_enabled?: boolean,
    auto_sync_interval_mins?: number
  ) =>
    request<WaniKaniStatus>('/api/wanikani/settings', {
      method: 'PUT',
      body: JSON.stringify({
        smart_furigana,
        highlight_known_kanji,
        auto_sync_enabled,
        auto_sync_interval_mins,
      }),
    }),

  // v0.2 Account Lifecycle & Security
  forgotPassword: (email: string) =>
    request<{ ok: boolean; message: string }>('/api/auth/forgot-password', {
      method: 'POST',
      body: JSON.stringify({ email }),
    }),

  resetPassword: (token: string, new_password: string) =>
    request<{ ok: boolean; message: string }>('/api/auth/reset-password', {
      method: 'POST',
      body: JSON.stringify({ token, new_password }),
    }),

  verifyEmail: (token: string) =>
    request<{ ok: boolean; message: string }>('/api/auth/verify-email', {
      method: 'POST',
      body: JSON.stringify({ token }),
    }),

  resendVerificationEmail: () =>
    request<{ ok: boolean; already_verified: boolean; message: string }>(
      '/api/auth/resend-verification',
      { method: 'POST' }
    ),

  getAccountProfile: () => request<AccountProfileResponse>('/api/account/profile'),

  updateAccountProfile: (username: string) =>
    request<AccountProfileResponse>('/api/account/profile', {
      method: 'PUT',
      body: JSON.stringify({ username }),
    }),

  changePassword: (payload: {
    current_password?: string
    new_password: string
    revoke_other_sessions?: boolean
  }) =>
    request<{ ok: boolean; message: string }>('/api/account/change-password', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  getAccountSessions: () => request<AccountSessionInfo[]>('/api/account/sessions'),

  revokeSession: (id: string) =>
    request<{ ok: boolean }>(`/api/account/sessions/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  revokeOtherSessions: () =>
    request<{ ok: boolean; revoked: number }>('/api/account/sessions/revoke-others', {
      method: 'POST',
    }),

  // v0.2 Study Analytics
  getStudyAnalytics: (days = 91) =>
    request<StudyAnalyticsResponse>(`/api/analytics/study?days=${days}`),

  // v0.2 Reading Lab Personal Vocabulary Deck
  getVocabBookmarks: () => request<VocabBookmark[]>('/api/vocab/bookmarks'),

  saveVocabBookmark: (payload: {
    surface: string
    lemma: string
    reading: string
    pos: string
    glosses: string[]
    jlpt?: string | null
    wk_level?: number | null
    context_sentence?: string
  }) =>
    request<VocabBookmark>('/api/vocab/bookmarks', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  deleteVocabBookmark: (id: number) =>
    request<{ ok: boolean }>(`/api/vocab/bookmarks/${id}`, {
      method: 'DELETE',
    }),

  exportVocabBookmarksText: async (format: 'anki' | 'json'): Promise<string> => {
    const res = await fetch(`/api/vocab/bookmarks/export?format=${format}`, {
      credentials: 'include',
    })
    if (!res.ok) {
      throw new ApiError(`Vocab export failed (${res.status})`, res.status)
    }
    return res.text()
  },
}
