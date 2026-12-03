import { expect, test, type Page } from '@playwright/test'

const shot = (name: string) => ({ path: `../docs/screenshots/S3-${name}.png` })

const box = (page: Page) => page.getByRole('textbox', { name: 'Message' })
const banner = (page: Page) => page.getByRole('region', { name: 'Current task' })
const said = (page: Page) => page.getByRole('list', { name: 'Conversation' })

/** Send a message and return the backend's intent for it. */
async function send(page: Page, text: string): Promise<string> {
  await box(page).fill(text)
  const reply = page.waitForResponse((r) => r.url().endsWith('/api/chat'))
  await box(page).press('Enter')
  return ((await (await reply).json()) as { intent: string }).intent
}

/** A command word must be answered by the fast path, which never calls the LLM. */
async function command(page: Page, word: string) {
  expect(await send(page, word)).toBe('command')
}

async function addTask(page: Page, title: string, minutes: number) {
  await send(page, `${title}, ${minutes} min`)
  await page.getByRole('button', { name: 'Confirm task' }).click()
  await expect(said(page).getByText(`Saved “${title}”`)).toBeVisible()
}

test('the whole loop from chat, ending on Today', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Connected')).toBeVisible()

  await addTask(page, 'Graph problems', 40)
  await command(page, 'start')
  await expect(banner(page)).toContainText('Running')
  await command(page, 'break')
  await expect(banner(page)).toContainText('Paused')
  await command(page, 'back')
  await expect(said(page).getByText('Resumed: Graph problems')).toBeVisible()
  await command(page, 'undo')
  await expect(banner(page)).toContainText('Paused')
  await command(page, 'back')
  await expect(banner(page)).toContainText('Running')
  await page.screenshot(shot('chat-loop'))

  await command(page, 'done')
  await expect(page.getByRole('button', { name: /^Done/ })).toBeFocused()
  await page.screenshot(shot('outcome'))
  await page.keyboard.press('p')
  await page.getByRole('textbox', { name: 'What did you finish?' }).fill('only did one')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('spinbutton', { name: /Practice/i })).toHaveValue('1')
  await page.getByRole('button', { name: 'Save as partly' }).click()
  await expect(said(page).getByText('Stopped “Graph problems”: partly.')).toBeVisible()
  await expect(banner(page)).toBeHidden()
  await expect(box(page)).toBeFocused()

  // a second start while one runs: stop it first, through the same D / P / S prompt
  await addTask(page, 'Read chapter', 20)
  await command(page, 'start')
  await addTask(page, 'Write notes', 10)
  await command(page, 'start')
  await page.getByRole('button', { name: 'Stop it first' }).click()
  await page.keyboard.press('d')
  await expect(said(page).getByText('Stopped “Read chapter”. Started: Write notes')).toBeVisible()
  await expect(banner(page)).toContainText('Write notes')

  await command(page, 'stuck')
  await expect(said(page).getByText('Stopped “Write notes”: stuck.')).toBeVisible()

  await command(page, 'today')
  await expect(page.getByRole('tab', { name: 'Today' })).toHaveAttribute('aria-selected', 'true')
  for (const [title, guess, outcome] of [
    ['Graph problems', '40 min', 'Partly'],
    ['Read chapter', '20 min', 'Done'],
    ['Write notes', '10 min', 'Stuck'],
  ]) {
    const row = page.getByRole('row', { name: new RegExp(title) })
    await expect(row).toContainText(guess)
    await expect(row).toContainText('<1 min')
    await expect(row).toContainText('0.0×')
    await expect(row).toContainText(outcome)
  }
  await page.screenshot(shot('today'))
})

test('"Pause it and start" switches tasks', async ({ page }) => {
  await page.goto('/')
  await addTask(page, 'First', 30)
  await command(page, 'start')
  await addTask(page, 'Second', 30)
  await command(page, 'start')
  await page.getByRole('button', { name: 'Pause it and start' }).click()
  await expect(banner(page)).toContainText('Second')
  await command(page, 'done')
  await page.keyboard.press('d')
  await expect(banner(page)).toContainText('Paused')
  await command(page, 'back')
  await expect(said(page).getByText('Resumed: First')).toBeVisible()
})

test('an unanswered "done" can be finished from the banner', async ({ page }) => {
  await page.goto('/')
  await addTask(page, 'Unanswered', 25)
  await command(page, 'start')
  await page.getByRole('button', { name: 'Pause it and start' }).click()
  await expect(banner(page)).toContainText('Unanswered')

  await command(page, 'done')
  await command(page, 'today')
  await expect(banner(page)).toContainText('You asked to stop at')
  await expect(page.getByRole('row', { name: /Unanswered/ })).toBeVisible()
  await page.screenshot({ path: '../docs/screenshots/S4-finish-stopping.png' })
  await page.getByRole('button', { name: 'Finish stopping' }).click()
  await page.keyboard.press('d')

  await expect(banner(page)).not.toContainText('Unanswered')
  await expect(page.getByRole('row', { name: /Unanswered/ })).toContainText('Done')
})

test('a task past its guess asks "Still on it?"', async ({ page }) => {
  await page.clock.install()
  await page.goto('/')
  await addTask(page, 'Overrun', 40)
  await command(page, 'start')
  await expect(banner(page)).toContainText('Overrun')
  await page.waitForLoadState('networkidle')

  await page.clock.fastForward('41:00')
  const asking = page.getByRole('group', { name: 'Still on it?' })
  await expect(asking).toContainText('reached your guess of 40 min')
  await page.screenshot({ path: '../docs/screenshots/S4-overrun.png' })
  await asking.getByRole('button', { name: 'Keep going' }).click()
  await expect(asking).toBeHidden()
  await expect(banner(page)).toContainText('Running')
})
