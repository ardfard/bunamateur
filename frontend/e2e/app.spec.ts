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
})
