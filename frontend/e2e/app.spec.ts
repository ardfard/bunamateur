import { expect, test } from '@playwright/test'

test.describe('BunAmateur Core Flows', () => {
  test('serves PWA manifest and Hanko icon', async ({ request }) => {
    const manifestRes = await request.get('/manifest.webmanifest')
    expect(manifestRes.ok()).toBeTruthy()
    const manifest = await manifestRes.json()
    expect(manifest.name).toBe('BunAmateur (文アマ)')
    expect(manifest.short_name).toBe('BunAmateur')

    const iconRes = await request.get('/icon.svg')
    expect(iconRes.ok()).toBeTruthy()
    expect(await iconRes.text()).toContain('文')
  })

  test('renders auth page, registers user, navigates routes, and tests IME + grammar deep link', async ({
    page,
  }) => {
    const suffix = Date.now()
    const email = `e2e-${suffix}@example.com`
    const username = `e2euser${suffix}`
    const password = 'TestPassword123!'

    await page.goto('/')
    await expect(page.getByText('BunAmateur')).toBeVisible()

    // Switch to register mode if currently on sign in
    const createAccountTab = page.getByRole('button', { name: 'Create Account' })
    if (await createAccountTab.isVisible()) {
      await createAccountTab.click()
    }

    // Auth placeholders are example values, not the word "email"/"password".
    await page.getByPlaceholder('you@example.com').fill(email)
    const usernameField = page.getByPlaceholder('akira_jp')
    await expect(usernameField).toBeVisible()
    await usernameField.fill(username)
    await page.getByPlaceholder('At least 8 characters').fill(password)
    await page.getByRole('button', { name: 'Create Account' }).last().click()

    // New accounts land in the Setup Wizard — skip into the main app.
    await expect(page.getByRole('button', { name: 'Skip Setup' })).toBeVisible({
      timeout: 10_000,
    })
    await page.getByRole('button', { name: 'Skip Setup' }).click()

    const nav = page.getByRole('navigation', { name: 'Primary' })
    await expect(nav).toBeVisible({ timeout: 10_000 })

    // Navigate via History API links
    await nav.getByRole('link', { name: 'Grammar' }).click()
    await expect(page).toHaveURL(/\/grammar$/)
    await expect(page.getByRole('heading', { name: 'Grammar Library' })).toBeVisible()

    // Open a grammar card by title prefix (structure text on other cards also mentions です).
    await page.getByRole('button', { name: /^だ \/ です/ }).click()
    await expect(page).toHaveURL(/\/grammar\/[^/]+$/)
    await expect(page.getByText('Structure / Formation')).toBeVisible()

    // Reload deep link directly and verify modal re-opens
    const deepUrl = page.url()
    await page.reload()
    await expect(page).toHaveURL(deepUrl)
    await expect(page.getByText('Structure / Formation')).toBeVisible({ timeout: 10_000 })

    // Close the modal so Primary nav links are clickable again.
    await page.getByRole('button', { name: 'Close grammar detail' }).click()
    await expect(page).toHaveURL(/\/grammar$/)

    // Navigate to Conjugation Dojo and verify IME mode cycling + live conversion
    await page.getByRole('navigation', { name: 'Primary' }).getByRole('link', { name: 'Conjugation' }).click()
    await expect(page).toHaveURL(/\/conjugation$/)
    const conjInput = page.locator('form input[type="text"]')
    await conjInput.fill('tabete')
    await expect(conjInput).toHaveValue('たべて')

    // Cycle Hiragana -> Katakana -> Off
    const imeBtn = page.getByRole('button', { name: /Hiragana/i })
    await imeBtn.click()
    await expect(page.getByRole('button', { name: /Katakana/i })).toBeVisible()
    await conjInput.fill('kappu')
    await expect(conjInput).toHaveValue('カップ')

    // Navigate to Reviews and verify shortcut legend
    await page.getByRole('navigation', { name: 'Primary' }).getByRole('link', { name: /Reviews/i }).click()
    await expect(page).toHaveURL(/\/reviews/)
    await page.getByRole('button', { name: 'Cram Mode', exact: true }).click()
    await expect(page).toHaveURL(/\/reviews\?mode=cram/)
    await expect(page.getByLabel('Keyboard shortcuts')).toBeVisible({ timeout: 10_000 })

    // Settings opened mid-session gets its own URL; Back closes it without leaving the session
    await page.getByRole('button', { name: /settings/i }).first().click()
    await expect(page).toHaveURL(/\/settings\/profile$/)
    await page.getByRole('tab', { name: 'Study' }).click()
    await expect(page).toHaveURL(/\/settings\/study$/)
    await page.goBack()
    await expect(page).toHaveURL(/\/reviews\?mode=cram/)
    await expect(page.getByRole('dialog')).toBeHidden()

    // Settings deep links survive a fresh load and a reload
    await page.goto('/settings/study')
    await expect(page.getByLabel('Daily goal')).toBeVisible({ timeout: 10_000 })
    await page.reload()
    await expect(page.getByLabel('Daily goal')).toBeVisible({ timeout: 10_000 })
    await page.getByLabel('Daily goal').selectOption('30')
    await expect(page.getByText('Daily goal updated.')).toBeVisible()
    await page.getByRole('button', { name: 'Close settings' }).click()
    await expect(page).toHaveURL(/:\d+\/$/)
    await expect(page.getByText('0 / 30 today')).toBeVisible()

    await page.goto('/wanikani')
    await expect(page.getByRole('tab', { name: 'WaniKani' })).toHaveAttribute('aria-selected', 'true')
  })

  test('a 10-card session logs nothing to the console and loads the dashboard once', async ({
    page,
  }) => {
    const suffix = Date.now()
    // Sign up through a settings link, which must not leave Settings behind in the history
    await page.goto('/settings/study')
    await page.getByRole('button', { name: 'Create Account' }).first().click()
    await page.getByPlaceholder('you@example.com').fill(`session-${suffix}@example.com`)
    await page.getByPlaceholder('akira_jp').fill(`session${suffix}`)
    await page.getByPlaceholder('At least 8 characters').fill('TestPassword123!')
    await page.getByRole('button', { name: 'Create Account' }).last().click()
    await page.getByRole('button', { name: 'Skip Setup' }).click()
    const nav = page.getByRole('navigation', { name: 'Primary' })
    await expect(nav).toBeVisible({ timeout: 10_000 })
    await nav.getByRole('link', { name: 'Grammar' }).click()
    await page.goBack()
    await expect(page).toHaveURL(/:\d+\/$/)
    await expect(page.getByRole('dialog')).toBeHidden()

    const consoleProblems: string[] = []
    page.on('console', (msg) => {
      if (msg.type() === 'error' || msg.type() === 'warning') {
        consoleProblems.push(`${msg.type()}: ${msg.text()} (${msg.location().url})`)
      }
    })
    page.on('pageerror', (err) => consoleProblems.push(`pageerror: ${err.message}`))
    let dashboardLoads = 0
    page.on('request', (req) => {
      if (new URL(req.url()).pathname === '/api/dashboard') dashboardLoads += 1
    })

    await nav.getByRole('link', { name: /Reviews/ }).click()
    await page.getByRole('button', { name: 'Cram Mode', exact: true }).click()
    const input = page.getByPlaceholder('Type the missing grammar')
    for (let card = 1; card <= 10; card += 1) {
      await expect(input).toBeEnabled()
      // Wrap-up keeps five more cards, ending the session at ten
      if (card === 6) await page.getByRole('button', { name: 'Wrap Up' }).click()
      const audio = page.waitForResponse(/\/api\/audio\/sentence\//)
      await page.getByRole('button', { name: 'Listen' }).click()
      await audio
      await input.fill('x')
      await page.getByRole('button', { name: 'Check' }).click()
      await page.getByRole('button', { name: 'Next' }).click()
    }
    await expect(page.getByText('You completed 10 items')).toBeVisible()
    await nav.getByRole('link', { name: 'Dashboard' }).click()
    await page.waitForLoadState('networkidle')

    expect(dashboardLoads).toBe(1)
    expect(consoleProblems).toEqual([])
  })

  test('Reading Lab and Dojo activity is recorded once per action', async ({ page }) => {
    test.slow()
    const suffix = Date.now()
    await page.goto('/')
    await page.getByRole('button', { name: 'Create Account' }).first().click()
    await page.getByPlaceholder('you@example.com').fill(`events-${suffix}@example.com`)
    await page.getByPlaceholder('akira_jp').fill(`events${suffix}`)
    await page.getByPlaceholder('At least 8 characters').fill('TestPassword123!')
    await page.getByRole('button', { name: 'Create Account' }).last().click()
    await page.getByRole('button', { name: 'Skip Setup' }).click()
    const nav = page.getByRole('navigation', { name: 'Primary' })
    await expect(nav).toBeVisible({ timeout: 10_000 })

    const kinds: string[] = []
    page.on('response', (res) => {
      if (new URL(res.url()).pathname !== '/api/events') return
      expect(res.status()).toBe(200)
      kinds.push(res.request().postDataJSON().kind)
    })

    await nav.getByRole('link', { name: /Reading/ }).click()
    const markRead = page.getByRole('button', { name: 'Mark as read' })
    await expect(markRead).toBeVisible({ timeout: 40_000 })
    const firstPassageTitle = (await page.locator('h2').first().textContent())?.trim() ?? ''
    expect(firstPassageTitle).not.toBe('')
    // Merely showing the first passage is not an open
    expect(kinds).toEqual([])
    await markRead.click()
    const readToday = page.getByRole('button', { name: 'Read today' })
    await expect(readToday).toBeDisabled()
    await expect.poll(() => [...kinds].sort()).toEqual(['reading_done', 'reading_open'])
    await page.reload()
    // Recommended sort opens the next unread passage while keeping a Read badge on the finished one
    const readPassageBtn = page
      .getByRole('region', { name: 'Curated passages' })
      .getByRole('button', { name: /\bRead\b/ })
    await expect(readPassageBtn).toBeVisible({ timeout: 40_000 })
    kinds.length = 0
    await readPassageBtn.click()
    await expect(page.locator('h2').first()).toHaveText(firstPassageTitle)
    await expect(readToday).toBeDisabled()
    await expect.poll(() => kinds).toEqual(['reading_open'])

    kinds.length = 0
    await nav.getByRole('link', { name: 'Conjugation' }).click()
    const input = page.getByPlaceholder('Type the conjugated form')
    await input.fill('x')
    await input.press('Enter')
    await expect.poll(() => kinds).toEqual(['dojo_answer'])
  })

  test('fresh account tested placement verifies answers, sets N3 lesson order, and preserves progress on re-run', async ({
    page,
  }) => {
    const suffix = Date.now()
    const email = `placement-${suffix}@example.com`
    const username = `placement${suffix}`
    const password = 'TestPassword123!'

    await page.goto('/')
    await page.getByRole('button', { name: 'Create Account' }).first().click()
    await page.getByPlaceholder('you@example.com').fill(email)
    await page.getByPlaceholder('akira_jp').fill(username)
    await page.getByPlaceholder('At least 8 characters').fill(password)
    await page.getByRole('button', { name: 'Create Account' }).last().click()

    // Step 1: choose Tobira study path and continue to placement check
    await expect(page.getByRole('button', { name: 'Skip Setup' })).toBeVisible({
      timeout: 10_000,
    })
    await page.getByRole('button', { name: /Tobira/ }).click()
    await page.getByRole('button', { name: 'Continue to Placement Check →' }).click()

    // Step 2: select 〜おかげで and 〜わけではない and verify them
    const okageBtn = page.getByRole('button', { name: /〜おかげで/ })
    await expect(okageBtn).toBeVisible({ timeout: 10_000 })
    await okageBtn.click()
    await page.getByRole('button', { name: /〜わけではない/ }).click()
    await page.getByRole('button', { name: 'Verify 2 selected →' }).click()

    // Answer 〜おかげで correctly on first try -> Guru I (stage 5)
    const clozeInput = page.getByPlaceholder('Type the missing grammar')
    await expect(clozeInput).toBeVisible()
    await clozeInput.fill('おかげで')
    await expect(clozeInput).toHaveValue('おかげで')
    await page.getByRole('button', { name: 'Check Answer' }).click()
    await expect(page.getByText(/Guru I/)).toBeVisible()
    await page.getByRole('button', { name: 'Next →' }).click()

    // Answer 〜わけではない incorrectly -> Apprentice I (stage 1)
    await expect(clozeInput).toBeEnabled()
    await clozeInput.fill('ちがう')
    await expect(clozeInput).toHaveValue('ちがう')
    await page.getByRole('button', { name: 'Check Answer' }).click()
    await expect(page.getByText(/Apprentice I/)).toBeVisible()
    await page.getByRole('button', { name: 'See Results →' }).click()

    // Summary shows N3 starting level; continue through WaniKani step and start first lesson
    await expect(page.getByText(/Verified Starting Level:\s*N3/i)).toBeVisible()
    await page.getByRole('button', { name: 'Continue →' }).click()
    await page.getByRole('button', { name: 'Skip for now →' }).click()
    await page.getByRole('button', { name: 'Start First Lesson →' }).click()

    // First lesson should be N3, not だ / です
    await expect(page).toHaveURL(/\/reviews\?mode=lesson/, { timeout: 10_000 })
    await expect(page.getByText(/N3 •/)).toBeVisible({ timeout: 10_000 })
    await expect(page.getByText('だ / です')).toHaveCount(0)

    // Verify backend SRS stages from tested placement
    const grammarRes = await page.request.get('/api/grammar')
    expect(grammarRes.ok()).toBeTruthy()
    const grammarList = (await grammarRes.json()) as Array<{ slug: string; srs_stage: number }>
    expect(grammarList.find((g) => g.slug === 'okage-de')?.srs_stage).toBe(5)
    expect(grammarList.find((g) => g.slug === 'wake-dewa-nai')?.srs_stage).toBe(1)

    // Re-running onboarding and skipping setup must preserve existing progress
    await page.goto('/settings/study')
    await page.getByRole('button', { name: 'Re-run Onboarding Wizard' }).click()
    await expect(page.getByRole('button', { name: 'Skip Setup' })).toBeVisible({
      timeout: 10_000,
    })
    await page.getByRole('button', { name: 'Skip Setup' }).click()
    await expect(page.getByRole('navigation', { name: 'Primary' })).toBeVisible({
      timeout: 10_000,
    })

    const grammarAfterRes = await page.request.get('/api/grammar')
    expect(grammarAfterRes.ok()).toBeTruthy()
    const grammarAfterList = (await grammarAfterRes.json()) as Array<{
      slug: string
      srs_stage: number
    }>
    expect(grammarAfterList.find((g) => g.slug === 'okage-de')?.srs_stage).toBe(5)
  })
})
