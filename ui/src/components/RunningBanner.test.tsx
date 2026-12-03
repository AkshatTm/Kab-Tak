import { cleanup, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import RunningBanner from './RunningBanner'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

it('shows nothing when there is no current task', async () => {
  const api = fakeBackend()
  const { container } = renderWithClient(<RunningBanner />)
  await vi.waitFor(() => expect(api.sent.length).toBeGreaterThan(0))
  expect(container).toBeEmptyDOMElement()
})

it.each([
  ['running', {}, /running/i],
  ['paused', { status: 'paused', open_session_start: null, closed_min: 12 }, /paused/i],
])('names the %s task, its state and the guess, without announcing ticks', async (_, over, word) => {
  fakeBackend({ 'GET /api/tasks/current': () => Response.json(taskOut(over)) })
  renderWithClient(<RunningBanner />)
  const banner = await screen.findByRole('region', { name: /current task/i })
  expect(banner).toHaveTextContent('Graph problems')
  expect(banner).toHaveTextContent(word)
  expect(banner).toHaveTextContent('guess 40 min')
  expect(banner.querySelector('[aria-live]')).toBeNull()
})
