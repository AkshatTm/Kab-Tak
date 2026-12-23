import { expect, test, type Page } from '@playwright/test'

async function send(page: Page, text: string) {
  const box = page.getByRole('textbox', { name: 'Message' })
  await box.fill(text)
  const reply = page.waitForResponse((r) => r.url().endsWith('/api/chat'))
  await box.press('Enter')
  await reply
}

test('a finished task shows up on Insights as progress and guess vs actual', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()
  await send(page, 'Binary search drills, 25 min')
  await page.getByRole('button', { name: 'Confirm task' }).click()
  const said = page.getByRole('list', { name: 'Conversation' })
  await expect(said.getByText('Saved “Binary search drills”')).toBeVisible()
  await send(page, 'start')
  await send(page, 'done')
  await page.keyboard.press('d')
  await expect(said.getByText('Stopped “Binary search drills”: done.')).toBeVisible()

  await page.getByRole('tab', { name: 'Insights' }).click()
  const dsa = page.getByRole('region', { name: 'DSA' })
  await expect(dsa.getByRole('heading')).toHaveText('Learning DSA (1/5)')
  const row = dsa.getByRole('row', { name: /Binary search drills/ })
  await expect(row).toContainText('25 min')
  await expect(row).toContainText('<1 min')
  await expect(page.getByRole('region', { name: 'Admin' })).toContainText('Learning Admin (0/5)')
  await page.screenshot({ path: '../docs/screenshots/S5.5-insights.png' })

  await page.getByRole('button', { name: 'Use light theme' }).click()
  await page.getByRole('tab', { name: 'Chat' }).click()
  await send(page, 'Read one chapter, 20 min')
  await expect(page.getByRole('form', { name: 'Task card' })).toBeVisible()
  await page.screenshot({ path: '../docs/screenshots/S5.5-light-card.png' })
})
