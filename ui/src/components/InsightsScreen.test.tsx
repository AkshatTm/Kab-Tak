import { cleanup, fireEvent, screen, within } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { calibrationOut, fakeBackend, progressOut } from '../testApi'
import { renderWithClient } from '../testRender'
import InsightsScreen from './InsightsScreen'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const show = (over: Record<string, unknown>) => {
  fakeBackend({ 'GET /api/calibration': () => Response.json(calibrationOut(over)) })
  renderWithClient(<InsightsScreen />)
}
const one = (over: Record<string, unknown>) => ({ categories: [progressOut(over)] })
const row = { task_id: 'a', title: 'Two graph problems', estimate_min: 40, active_min: 56 }
const day = new Date('2999-03-08T12:00:00Z').toLocaleDateString([], {
  day: 'numeric',
  month: 'short',
})

it('shows how far a category is, with a labelled meter', async () => {
  show(one({ done_count: 3 }))
  expect(await screen.findByText('Learning DSA (3/5)')).toBeInTheDocument()
  const meter = screen.getByRole('progressbar', { name: 'Finished DSA tasks' })
  expect(meter).toHaveAttribute('aria-valuenow', '3')
  expect(meter).toHaveAttribute('aria-valuemax', '5')
  expect(screen.queryByRole('table')).not.toBeInTheDocument()
})

it('caps the count and gives the date when only the first days are left', async () => {
  show(one({ done_count: 9 }))
  expect(await screen.findByText(`Learning DSA (5/5) · from ${day}`)).toBeInTheDocument()
})

it('explains observation with the threshold and the date', async () => {
  show({})
  expect(await screen.findByText(/guess against the time it took/i)).toHaveTextContent(
    `needs 5 finished tasks, and ${day} is the earliest`,
  )
})

it('drops the date once the first days are over', async () => {
  show({ observing_until: '2000-01-01T00:00:00Z' })
  const intro = await screen.findByText(/guess against the time it took/i)
  expect(intro).toHaveTextContent('needs 5 finished tasks')
  expect(intro).not.toHaveTextContent('earliest')
})

it('lists guess, actual and ratio, and never a multiplier', async () => {
  show(one({ done_count: 7, mode: 'prediction', multiplier: 1.73, recent: [row] }))
  expect(await screen.findByText('DSA · 7 finished tasks')).toBeInTheDocument()
  expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
  const header = screen.getByRole('rowheader', { name: 'Two graph problems' })
  const cells = within(header.closest('tr')!).getAllByRole('cell')
  expect(cells.map((c) => c.textContent)).toEqual(['40 min', '56 min', '1.4×'])
  expect(document.body.textContent).not.toMatch(/1\.73|1\.7×/)
})

it('offers a retry when it cannot load', async () => {
  let calls = 0
  fakeBackend({
    'GET /api/calibration': () =>
      ++calls === 1 ? new Response('x', { status: 500 }) : Response.json(calibrationOut()),
  })
  renderWithClient(<InsightsScreen />)
  expect(await screen.findByRole('alert')).toHaveTextContent("Couldn't load your insights.")
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }))
  expect(await screen.findByText('Learning DSA (0/5)')).toBeInTheDocument()
})

it('lists the learned rates under the category', async () => {
  const rates = {
    setup_min: 5,
    parts: [
      { label: 'Handwrite code', unit: 'problems', min_per_unit: 15.2 },
      { label: 'Video watch', unit: 'content_min', min_per_unit: 1.83 },
    ],
  }
  show(one({ done_count: 7, mode: 'prediction', rates }))
  const items = await screen.findAllByRole('listitem')
  expect(items.map((i) => i.textContent)).toEqual([
    'Handwrite code: about 15 min per problem',
    'Video watch: about 1.8 min per video min',
    'Setup: about 5 min per task',
  ])
})

it('leaves setup out when there is none', async () => {
  const rates = { setup_min: null, parts: [{ label: 'Notes', unit: 'pages', min_per_unit: 4 }] }
  show(one({ done_count: 7, mode: 'prediction', rates }))
  expect(await screen.findByRole('listitem')).toHaveTextContent('Notes: about 4 min per page')
})

it('shows no rates while there are none', async () => {
  show(one({ done_count: 7, mode: 'prediction' }))
  expect(await screen.findByText('DSA · 7 finished tasks')).toBeInTheDocument()
  expect(screen.queryByRole('list')).not.toBeInTheDocument()
})
