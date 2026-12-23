import { cleanup, screen, within } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import TodayScreen from './TodayScreen'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

it('lists guess, actual, ratio and outcome per task', async () => {
  const idle = { open_session_start: null }
  fakeBackend({
    'GET /api/tasks': () =>
      Response.json([
        taskOut({ ...idle, id: 'a', title: 'Finished', status: 'stopped', outcome: 'done', active_min: 56 }),
        taskOut({ ...idle, id: 'b', title: 'Waiting', status: 'ready', started_at: null }),
        taskOut({ ...idle, id: 'c', title: 'Draft', status: 'draft', started_at: null, estimate_min: null, category_id: null }),
        taskOut({ ...idle, id: 'r', title: 'Logged', source: 'retro', status: 'stopped', outcome: 'done', started_at: null, estimate_min: null, active_min: 40 }),
      ]),
  })
  renderWithClient(<TodayScreen />)
  const row = async (name: string) => {
    const header = await screen.findByRole('rowheader', { name })
    await screen.findAllByText('DSA')
    return within(header.closest('tr')!)
      .getAllByRole('cell')
      .map((c) => c.textContent)
  }
  expect(await row('Finished')).toEqual(['DSA', '40 min', '56 min', '1.4×', 'Done'])
  expect(await row('Waiting')).toEqual(['DSA', '40 min', '–', '–', 'Not started'])
  expect(await row('Draft')).toEqual(['–', '–', '–', '–', 'Needs a guess'])
  expect(await row('Logged')).toEqual(['DSA', '–', '40 min', '–', 'Done'])
})

it('says so when the day is empty', async () => {
  fakeBackend()
  renderWithClient(<TodayScreen />)
  expect(await screen.findByText(/nothing logged today/i)).toBeInTheDocument()
})

it('says so when the list cannot be loaded', async () => {
  fakeBackend({ 'GET /api/tasks': () => new Response('x', { status: 500 }) })
  renderWithClient(<TodayScreen />)
  expect(await screen.findByRole('alert')).toHaveTextContent(/couldn't load/i)
})
