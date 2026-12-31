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
    // Every request re-analyses all passages, which takes ~10s in a debug build
    await expect(markRead).toBeVisible({ timeout: 40_000 })
    // Merely showing the first passage is not an open
    expect(kinds).toEqual([])
    await markRead.click()
    const readToday = page.getByRole('button', { name: 'Read today' })
    await expect(readToday).toBeDisabled()
    await expect.poll(() => [...kinds].sort()).toEqual(['reading_done', 'reading_open'])
    await page.reload()
    await expect(readToday).toBeDisabled({ timeout: 40_000 })

    kinds.length = 0
    await nav.getByRole('link', { name: 'Conjugation' }).click()
    const input = page.getByPlaceholder('Type the conjugated form')
    await input.fill('x')
    await input.press('Enter')
    await expect.poll(() => kinds).toEqual(['dojo_answer'])
  })

  test('session end sums up and always offers a next step', async ({ page }) => {
    // Answers about 25 cards through the page
    test.setTimeout(90_000)
    const suffix = Date.now()
    await page.goto('/')
    await page.getByRole('button', { name: 'Create Account' }).first().click()
    await page.getByPlaceholder('you@example.com').fill(`end-${suffix}@example.com`)
    await page.getByPlaceholder('akira_jp').fill(`end${suffix}`)
    await page.getByPlaceholder('At least 8 characters').fill('TestPassword123!')
    await page.getByRole('button', { name: 'Create Account' }).last().click()
    await page.getByRole('button', { name: 'Skip Setup' }).click()
    await expect(page.getByRole('navigation', { name: 'Primary' })).toBeVisible({ timeout: 10_000 })

    // Stand in for a schedule that would take days to build up; cards and grading stay real
    const cards = await (await page.request.get('/api/reviews?mode=cram&limit=25')).json()
    expect(cards).toHaveLength(25)
    let due = cards.slice(0, 1).map((c: object) => ({ ...c, mode: 'review' }))
    let nextReviewAt: string | null = null
    const submittedModes: string[] = []
    await page.route('**/api/reviews?mode=review*', (route) =>
      route.fulfill({ json: due.slice(0, 20) })
    )
    let statsDown = false
    await page.route('**/api/dashboard', async (route) => {
      if (statsDown) return route.fulfill({ status: 500, json: { error: 'down' } })
      const res = await route.fetch()
      const json = { ...(await res.json()), reviews_due: due.length, next_review_at: nextReviewAt }
      await route.fulfill({ response: res, json })
    })
    await page.route('**/api/reviews/submit', async (route) => {
      const body = route.request().postDataJSON()
      submittedModes.push(body.mode)
      const res = await route.fetch({ postData: { ...body, mode: 'cram' } })
      const json = await res.json()
      if (body.mode === 'review' && !json.almost_right) {
        due = due.filter((c: { grammar_id: number }) => c.grammar_id !== body.grammar_id)
        json.reviews_due = due.length
      }
      await route.fulfill({ response: res, json })
    })
    const input = page.getByPlaceholder('Type the missing grammar')
    const answer = async (text: string) => {
      await expect(input).toBeEnabled()
      await input.fill(text)
      await page.getByRole('button', { name: 'Check' }).click()
      await page.getByRole('button', { name: 'Next', exact: true }).click()
    }

    // One item, missed, then asked again without touching the schedule
    await page.goto('/reviews')
    await answer('x')
    await expect(page.getByText(/^You completed 1 item in .*: 0 correct \(0%\)\.$/)).toBeVisible()
    await expect(page.getByText('Still shaky (1)')).toBeVisible()
    await expect(page.getByText('You wrote')).toBeVisible()
    await page.getByRole('button', { name: 'Try these again' }).click()
    await answer(cards[0].answer)
    await expect(page.getByText('Right on the second try')).toBeVisible()
    await expect(page.getByText(/^You completed 1 item /)).toBeVisible()
    await expect(page.getByRole('button', { name: 'Try these again' })).toHaveCount(0)
    expect(submittedModes).toEqual(['review', 'cram'])
    await expect(page.getByRole('button', { name: 'Next: learn new grammar' })).toBeVisible()

    // A backlog of 25: twenty cards, then the remaining five
    due = cards.map((c: object) => ({ ...c, mode: 'review' }))
    await page.reload()
    for (let i = 0; i < 20; i += 1) await answer('x')
    await expect(page.getByRole('heading', { name: '5 reviews still due' })).toBeVisible()
    await expect(page.getByText('Session Complete')).toHaveCount(0)
    await page.getByRole('button', { name: 'Continue (5 more)' }).click()
    await expect(page.getByText('1 / 5')).toBeVisible()

    // Stats that never loaded: no claim about what is due, and a way to find out
    statsDown = true
    due = due.slice(0, 2)
    await page.reload()
    await answer('x')
    await answer('x')
    await expect(page.getByText("Couldn't check what's next.")).toBeVisible()
    await expect(page.getByText(/Session Complete|Done for today/)).toHaveCount(0)
    statsDown = false
    due = cards.slice(0, 3)
    await page.getByRole('button', { name: 'Try again' }).click()
    await expect(page.getByRole('button', { name: 'Continue (3 more)' })).toBeVisible()

    // Nothing due
    due = []
    nextReviewAt = new Date(Date.now() + 200 * 60_000 - 5_000).toISOString()
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Nothing due right now' })).toBeVisible()
    await expect(page.getByText(/Next review in 3 h (20|19) m/)).toBeVisible()
    await expect(page.getByText('Session Complete')).toHaveCount(0)
    await page.getByRole('button', { name: 'Next: learn new grammar' }).click()
    await expect(page).toHaveURL(/lesson/)
  })
})
