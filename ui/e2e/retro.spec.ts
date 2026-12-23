import { expect, test } from '@playwright/test'

test('finished work is logged from chat and leaves in an export', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()
  const box = page.getByRole('textbox', { name: 'Message' })
  await box.fill('I did graph revision for 35 min')
  await box.press('Enter')
  await expect(page.getByRole('form', { name: 'Finished work card' })).toBeVisible()
  await page.screenshot({ path: '../docs/screenshots/S10-retro-card.png' })
  await page.getByRole('button', { name: 'Save to history' }).click()
  await expect(page.getByText('Logged “graph revision”: 35 min.').first()).toBeVisible()

  await page.getByRole('tab', { name: 'Today' }).click()
  await expect(page.getByRole('row', { name: /graph revision/ })).toContainText('35 min')

  await page.getByRole('tab', { name: 'Insights' }).click()
  const download = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export CSV' }).click()
  expect((await download).suggestedFilename()).toBe('kabtak-export-csv.zip')
})
