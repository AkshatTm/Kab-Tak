import { expect, test } from '@playwright/test'

test('a plan typed in chat is checked on the Plan tab', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()
  const box = page.getByRole('textbox', { name: 'Message' })
  await box.fill('plan Graph drills 50 min, Lab report 60 min, Read notes 30 min')
  await box.press('Enter')

  await expect(page.getByRole('tab', { name: 'Plan' })).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('textbox', { name: 'Title of task 3' })).toHaveValue('Read notes')
  await page.getByRole('textbox', { name: 'Hours available' }).fill('2')
  await page.getByRole('button', { name: 'Check plan' }).click()
  await expect(page.getByText('Chance it fits in 2 h: 0%')).toBeVisible()
  await expect(page.getByText(/leaving out/)).toContainText('Lab report')
  await expect(page.getByText(/switching between tasks/)).toBeInViewport()
  await page.screenshot({ path: '../docs/screenshots/S9-plan.png' })
})
