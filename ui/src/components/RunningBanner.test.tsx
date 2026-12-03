import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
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

const ASKED = '2026-01-01T12:30:00Z'
const pending = () => Response.json(taskOut({ stop_requested_at: ASKED }))
const finish = () => screen.queryByRole('button', { name: /finish stopping/i })

it('offers to finish only when a stop is pending', async () => {
  fakeBackend({ 'GET /api/tasks/current': () => Response.json(taskOut()) })
  renderWithClient(<RunningBanner />)
  await screen.findByRole('region', { name: /current task/i })
  expect(finish()).not.toBeInTheDocument()
})

it('stops at the time the stop was asked for', async () => {
  const api = fakeBackend({
    'GET /api/tasks/current': pending,
    'POST /api/tasks/t1/stop': () => Response.json(taskOut({ status: 'stopped' })),
  })
  renderWithClient(<RunningBanner />)
  const banner = await screen.findByRole('region', { name: /current task/i })
  expect(banner).toHaveTextContent(/you asked to stop at /i)
  fireEvent.click(finish()!)
  fireEvent.click(screen.getByRole('button', { name: /^done/i }))
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1))
  expect(api.posts('POST /api/tasks/t1/stop')[0].body).toEqual({
    outcome: 'done',
    at: ASKED,
    completed_parts: [],
  })
})

it('Escape on the outcome keeps timing', async () => {
  const api = fakeBackend({
    'GET /api/tasks/current': pending,
    'POST /api/tasks/t1/keep-going': () => Response.json(taskOut()),
  })
  renderWithClient(<RunningBanner />)
  await screen.findByRole('region', { name: /current task/i })
  fireEvent.click(finish()!)
  fireEvent.keyDown(screen.getByRole('button', { name: /^done/i }), { key: 'Escape' })
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/keep-going')).toHaveLength(1))
  expect(screen.queryByRole('button', { name: /^done/i })).not.toBeInTheDocument()
})
