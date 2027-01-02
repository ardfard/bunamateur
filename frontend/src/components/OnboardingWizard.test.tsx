import { describe, expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import type { AuthUser, DashboardStats, PlacementQuestion } from '../types'
import {
  OnboardingWizard,
  PlacementClozeCard,
  PlacementSummaryPanel,
} from './OnboardingWizard'
import { ToastProvider } from './ToastContext'

const SAMPLE_USER: AuthUser = {
  id: 1,
  email: 'learner@example.com',
  username: 'akira',
  email_verified: true,
  created_at: '2026-12-01T00:00:00Z',
}

const SAMPLE_STATS: DashboardStats = {
  reviews_due: 0,
  ghost_reviews_due: 0,
  lessons_available: 10,
  locked_lessons: 0,
  total_learned: 0,
  total_grammar: 100,
  accuracy_7d: 0,
  reviews_7d: 0,
  streak_days: 0,
  daily_goal: 20,
  today_reviews: 0,
  leech_count: 0,
  jlpt_progress: [],
  forecast_24h: [],
  srs_breakdown: [],
  wanikani: {
    connected: false,
    username: null,
    level: 1,
    kanji_known: 0,
    vocab_known: 0,
    wk_lessons_available: 0,
    wk_reviews_available: 0,
    smart_furigana: true,
    highlight_known_kanji: true,
    last_synced_at: null,
    known_kanji_list: [],
    sync_status: 'idle',
    sync_progress_pages: 0,
    sync_progress_items: 0,
    sync_message: '',
    sync_error: null,
    auto_sync_enabled: false,
    auto_sync_interval_mins: 60,
  },
  onboarding: {
    completed: false,
    preferred_study_path: 'JLPT Core',
    placement_jlpt: 'N5',
    daily_goal: 20,
    content_version: 1,
  },
  srs_settings: {
    vacation_mode: false,
    vacation_started_at: null,
    ghost_intensity: 'standard',
    daily_goal: 20,
    preferred_study_path: 'JLPT Core',
    timezone: 'UTC',
    timezone_set: false,
  },
}

const OKAGE_QUESTION: PlacementQuestion = {
  grammar_id: 10,
  sentence_id: 100,
  slug: 'okage-de',
  title: '〜おかげで',
  meaning: 'Thanks to / Owing to (positive outcome)',
  jlpt_level: 'N3',
  study_path: 'Tobira',
  sample_jp: '先生のおかげで、試験に合格できました。',
  sample_en: 'Thanks to my teacher, I was able to pass the exam.',
  jp_before: '[先生|せんせい]の',
  jp_after: '、[試験|しけん]に[合格|ごうかく]できました。',
  hint: 'thanks to (grateful)',
}

const WAKE_QUESTION: PlacementQuestion = {
  grammar_id: 11,
  sentence_id: 101,
  slug: 'wake-dewa-nai',
  title: '〜わけではない',
  meaning: 'It does not mean that / Not necessarily',
  jlpt_level: 'N3',
  study_path: 'Tobira',
  sample_jp: '甘いものが嫌いなわけではありませんが、あまり食べません。',
  sample_en: "It's not that I dislike sweets, I just don't eat them much.",
  jp_before: '[甘|あま]いものが[嫌|きら]いな',
  jp_after: 'が、あまり[食|た]べません。',
  hint: "it's not that I dislike ~",
}

const N3_THIRD_QUESTION: PlacementQuestion = {
  grammar_id: 12,
  sentence_id: 102,
  slug: 'ni-mo-kakawarazu',
  title: '〜にもかかわらず',
  meaning: 'Despite / In spite of',
  jlpt_level: 'N3',
  study_path: 'Tobira',
  sample_jp: '雨にもかかわらず、試合は行われた。',
  sample_en: 'Despite the rain, the match was held.',
  jp_before: '[雨|あめ]',
  jp_after: '、[試合|しあい]は[行|おこな]われた。',
  hint: 'despite (formal)',
}

describe('OnboardingWizard', () => {
  test('renders Step 1 cleanly with Study Path and Skip Setup', () => {
    const html = renderToStaticMarkup(
      <ToastProvider>
        <OnboardingWizard
          user={SAMPLE_USER}
          stats={SAMPLE_STATS}
          darkMode={false}
          onToggleDark={() => {}}
          onCompleted={() => {}}
          onWaniKaniConnected={() => {}}
        />
      </ToastProvider>
    )

    expect(html).toContain('Study Path')
    expect(html).toContain('Skip Setup')
    expect(html).toContain('Continue to Placement Check →')
  })
})

describe('PlacementClozeCard', () => {
  test('renders cloze segments, input, and sample_en without leaking sample_jp', () => {
    const html = renderToStaticMarkup(
      <PlacementClozeCard
        question={OKAGE_QUESTION}
        quizIndex={0}
        quizTotal={2}
        quizMode="selected"
        currentAdaptiveLevel={null}
        adaptiveNotice={null}
        answerInput=""
        imeMode="hiragana"
        checking={false}
        checkError={null}
        pendingFeedback={null}
        isLastInQueue={false}
        onAnswerChange={() => {}}
        onCompositionStart={() => {}}
        onCompositionEnd={() => {}}
        onCycleIme={() => {}}
        onCheckAnswer={() => {}}
        onNext={() => {}}
        onSkip={() => {}}
        onFinishEarly={() => {}}
      />
    )

    expect(html).toContain('先生')
    expect(html).toContain('合格')
    expect(html).toContain('Type the missing grammar')
    expect(html).toContain('Thanks to my teacher, I was able to pass the exam.')
    expect(html).toContain('あ Hiragana')
    expect(html).not.toContain(OKAGE_QUESTION.sample_jp)
    expect(html).not.toContain('先生のおかげで')
  })
})

describe('PlacementSummaryPanel', () => {
  test('displays verified N3 starting level, Guru I verified items, and Apprentice I failed items', () => {
    const html = renderToStaticMarkup(
      <PlacementSummaryPanel
        questions={[OKAGE_QUESTION, WAKE_QUESTION, N3_THIRD_QUESTION]}
        results={[
          {
            grammar_id: OKAGE_QUESTION.grammar_id,
            sentence_id: 100,
            jlpt_level: 'N3',
            user_input: 'おかげで',
            attempts: 1,
            outcome: 'correct',
            assignedStage: 5,
          },
          {
            grammar_id: WAKE_QUESTION.grammar_id,
            sentence_id: 101,
            jlpt_level: 'N3',
            user_input: 'ちがう',
            attempts: 1,
            outcome: 'incorrect',
            assignedStage: 1,
          },
        ]}
        onRetake={() => {}}
        onContinue={() => {}}
      />
    )

    expect(html).toContain('Verified Starting Level: N3')
    expect(html).toContain('〜おかげで')
    expect(html).toContain('Guru I')
    expect(html).toContain('〜わけではない')
    expect(html).toContain('Apprentice I')
    expect(html).toContain('not Guru I')
  })
})
