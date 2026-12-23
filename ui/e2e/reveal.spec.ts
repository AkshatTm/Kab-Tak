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

test('tasks with parts give a blended estimate and learned rates', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()
  const confirm = () => page.getByRole('button', { name: 'Confirm task' }).click()
  const said = page.getByRole('list', { name: 'Conversation' })
  for (const [title, minutes] of [['Heap drills', 20], ['Trie drills', 30], ['DP drills', 25]]) {
    await send(page, `${title}, ${minutes} min`)
    await confirm()
    await expect(said.getByText(`Saved “${title}”`)).toBeVisible()
    await send(page, 'start')
    await send(page, 'done')
    await page.keyboard.press('d')
    await expect(said.getByText(`Stopped “${title}”: done.`)).toBeVisible()
  }
  await send(page, 'Segment tree problems, 40 min')
  await confirm()
  const blended = page.getByText(
    'Based on your past guesses in DSA and your pace on parts like these.',
  )
  await expect(blended.last()).toBeVisible()
  await blended.last().scrollIntoViewIfNeeded()
  await page.screenshot({ path: '../docs/screenshots/S7-reveal.png' })

  await page.getByRole('tab', { name: 'Insights' }).click()
  const dsa = page.getByRole('region', { name: 'DSA' })
  await expect(dsa.getByRole('listitem').first()).toContainText(/about .+ min per (problem|task)/)
  await page.screenshot({ path: '../docs/screenshots/S7-rates.png' })
})

test('insights shows the trend, bias and coverage in both themes', async ({ page }) => {
  settings(`
    with n as (select id, row_number() over (order by created_at) - 1 as i from tasks)
    update tasks set active_min = estimate_min * (select 1.9 - 0.1 * i + 0.3 * (i % 2) from n where n.id = tasks.id),
      stopped_at = datetime('now', '-' || (10 - (select i from n where n.id = tasks.id)) || ' days') || '.000000'
    where outcome = 'done';
    update predictions set created_at = (select started_at from tasks where tasks.id = predictions.task_id)
    where task_id in (select id from tasks where started_at is not null);
    with a as (select id, active_min * (0.8 + 0.05 * (rowid % 5)) as p, rowid % 4 as miss from tasks
      where outcome = 'done')
    update predictions set point_min = (select p from a where a.id = task_id),
      low_min = (select p * 0.7 from a where a.id = task_id),
      high_min = (select case miss when 0 then p * 0.95 else p * 1.4 end from a where a.id = task_id)
    where task_id in (select id from a)
  `)
  await page.setViewportSize({ width: 1100, height: 1000 })
  await page.goto('/')
  await page.getByRole('tab', { name: 'Insights' }).click()
  await expect(page.getByText('Inside the 80% range')).toBeVisible()
  await expect(page.getByRole('table', { name: 'Bias by category' })).toBeAttached()
  await expect(page.locator('.recharts-bar-rectangle').first()).toBeVisible()
  await expect(page.locator('.recharts-line-curve')).toBeVisible()

  const fonts = await page.evaluate(async () => {
    await document.fonts.ready
    const width = (text: string) => {
      const span = document.body.appendChild(document.createElement('span'))
      span.textContent = text
      span.style.whiteSpace = 'nowrap'
      span.className = 'figure'
      const got = span.getBoundingClientRect().width
      span.remove()
      return got
    }
    const faces: FontFace[] = []
    document.fonts.forEach((face) => faces.push(face))
    return {
      loaded: faces.some((f) => f.family.includes('Schibsted') && f.status === 'loaded'),
      family: getComputedStyle(document.body).fontFamily,
      ones: width('1111111111'),
      zeros: width('0000000000'),
    }
  })
  expect(fonts.loaded).toBe(true)
  expect(fonts.family).toContain('Schibsted Grotesk Variable')
  expect(fonts.ones).toBeCloseTo(fonts.zeros, 1)

  const range = page.getByRole('radiogroup', { name: 'Range' })
  await range.evaluate((el) => el.scrollIntoView())
  await page.screenshot({ path: '../docs/screenshots/S8-insights-dark.png', animations: 'disabled' })
  await page.getByRole('button', { name: 'Use light theme' }).click()
  await page.screenshot({ path: '../docs/screenshots/S8-insights-light.png', animations: 'disabled' })
  await page.getByRole('radio', { name: '7 days' }).click()
  await expect(page.getByRole('radio', { name: '7 days' })).toBeChecked()
  await range.evaluate((el) => el.scrollIntoView())
  await page.screenshot({ path: '../docs/screenshots/S8-insights-7d-light.png', animations: 'disabled' })
})
