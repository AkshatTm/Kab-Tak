import { expect, test } from '@playwright/test'

test('a first run asks for a key before the app opens, and Settings shows it', async ({ page }) => {
  let saved = false
  await page.route('**/api/settings', async (route) => {
    const method = route.request().method()
    if (method === 'PUT') saved = true
    if (method !== 'GET' || saved) return route.continue()
    const response = await route.fetch()
    const keys = { groq: false, cerebras: false, gemini: false }
    await route.fulfill({ response, json: { ...(await response.json()), keys } })
  })
  await page.setViewportSize({ width: 800, height: 1250 })
  await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Welcome to Kab Tak' })).toBeVisible()
  await expect(page.getByText(/a category has 5 finished tasks/)).toBeVisible()
  await expect(page.getByRole('listitem').filter({ hasText: 'DSA' })).toBeVisible()
  await page.screenshot({ path: '../docs/screenshots/S11-onboarding.png' })

  await page.getByLabel('Groq API key').fill('gsk_not_a_real_key')
  await page.getByRole('button', { name: 'Save Groq key' }).click()
  await expect(page.getByText('Groq: configured')).toBeVisible()
  await page.getByRole('button', { name: 'Start using Kab Tak' }).click()
  await expect(page.getByRole('textbox', { name: 'Message' })).toBeVisible()

  await page.setViewportSize({ width: 800, height: 900 })
  await page.getByRole('tab', { name: 'Settings' }).click()
  await expect(page.getByLabel('New category')).toBeVisible()
  await page.screenshot({ path: '../docs/screenshots/S11-settings.png' })
})
