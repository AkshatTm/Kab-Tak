import { DatabaseSync } from 'node:sqlite'
import { expect, test, type Page } from '@playwright/test'

function settings(sql: string) {
  const db = new DatabaseSync(process.env.E2E_DB!)
  db.exec(sql)
  db.close()
}

async function send(page: Page, text: string) {
  const box = page.getByRole('textbox', { name: 'Message' })
  await box.fill(text)
  const reply = page.waitForResponse((r) => r.url().endsWith('/api/chat'))
  await box.press('Enter')
  await reply
}

// only the thresholds are lowered, in the throwaway database; the last spec file to run
test.beforeAll(() =>
  settings(
    "insert or replace into settings(key, value_json) values ('observation_days','0'), ('observation_min_done','1')",
  ),
)
test.afterAll(() =>
  settings("delete from settings where key in ('observation_days','observation_min_done')"),
)

test('the likely time appears only after the guess is confirmed', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()
  await send(page, 'Warm up, 15 min')
  await page.getByRole('button', { name: 'Confirm task' }).last().click()
  await send(page, 'start')
  await send(page, 'done')
  await page.keyboard.press('d')

  const likely = page.getByRole('heading', { name: /^Likely/ })
  const before = await likely.count() // earlier specs may have left finished tasks behind
  await send(page, 'Tree problems, 30 min')
  await expect(page.getByRole('form', { name: 'Task card' })).toBeVisible()
  await expect(likely).toHaveCount(before)
  await page.getByRole('button', { name: 'Confirm task' }).click()
  await expect(likely).toHaveCount(before + 1)
  await likely.last().scrollIntoViewIfNeeded()
  await page.screenshot({ path: '../docs/screenshots/S6-reveal.png' })
})
