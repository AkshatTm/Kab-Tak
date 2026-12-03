import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import OverrunPrompt from './OverrunPrompt'

const notify = vi.hoisted(() => vi.fn())
vi.mock('../desktop', () => ({ inDesktop: () => false, backendInfo: vi.fn(), notify }))

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  notify.mockReset()
})
afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const over = (more: object = {}) => taskOut({ closed_min: 40, open_session_start: new Date().toISOString(), ...more })
const paused = (more: object = {}) => over({ status: 'paused', open_session_start: null, ...more })

function show(first: object | null, hidden = false) {
  const state = { current: first }
  const api = fakeBackend({
    'GET /api/tasks/current': () => Response.json(state.current),
    'POST /api/tasks/t1/stop': () => Response.json(taskOut({ status: 'stopped' })),
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <OverrunPrompt hidden={hidden} />
    </QueryClientProvider>,
  )
  async function become(task: object | null) {
    state.current = task
    await client.invalidateQueries()
    await vi.advanceTimersByTimeAsync(1000)
  }
  return { api, become }
}

const prompt = () => screen.queryByRole('group', { name: /still on it/i })
const found = () => screen.findByRole('group', { name: /still on it/i })
const click = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }))

it('asks and sends one notification when the guess is reached, however long it ticks', async () => {
  show(over())
  expect(await found()).toHaveTextContent('“Graph problems” has reached your guess of 40 min.')
  await vi.advanceTimersByTimeAsync(5000)
  expect(notify).toHaveBeenCalledTimes(1)
  expect(notify).toHaveBeenCalledWith(
    'Still on it?',
    '“Graph problems” has reached your guess of 40 min.',
  )
})

it('appears the moment the clock passes the guess', async () => {
  show(over({ closed_min: 39.95 }))
  await vi.advanceTimersByTimeAsync(1000)
  expect(prompt()).not.toBeInTheDocument()
  await vi.advanceTimersByTimeAsync(4000)
  expect(prompt()).toBeInTheDocument()
})

it('stays closed after "Keep going", through a pause and resume', async () => {
  const { become } = show(over())
  await found()
  click(/keep going/i)
  expect(prompt()).not.toBeInTheDocument()
  await become(paused())
  await become(over())
  expect(prompt()).not.toBeInTheDocument()
  expect(notify).toHaveBeenCalledTimes(1)
})

it('does not notify twice for the same task, but asks again for another', async () => {
  const { become } = show(over())
  await found()
  await become(paused())
  expect(prompt()).not.toBeInTheDocument()
  await become(over())
  expect(notify).toHaveBeenCalledTimes(1)
  await become(over({ id: 't2', title: 'Notes' }))
  expect(prompt()).toHaveTextContent('Notes')
  expect(notify).toHaveBeenCalledTimes(2)
})

it.each([
  [/^done$/i, 'done'],
  [/^stuck$/i, 'stuck'],
])('%s stops with that outcome at the moment of the click', async (name, outcome) => {
  const { api } = show(over())
  await found()
  const before = Date.now()
  click(name)
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1))
  const body = api.posts('POST /api/tasks/t1/stop')[0].body as { outcome: string; at: string }
  expect(body.outcome).toBe(outcome)
  expect(Date.parse(body.at)).toBeGreaterThanOrEqual(before)
  expect(Date.parse(body.at)).toBeLessThanOrEqual(Date.now())
})

it('says nothing while something else is being asked', async () => {
  show(over(), true)
  await vi.advanceTimersByTimeAsync(3000)
  expect(prompt()).not.toBeInTheDocument()
  expect(notify).not.toHaveBeenCalled()
})

it('forgets a chosen answer once another question takes over, so nothing stops by itself', async () => {
  const api = fakeBackend({
    'GET /api/tasks/current': () => Response.json(over()),
    'POST /api/tasks/t1/stop': () => Response.json({ detail: 'answer first' }, { status: 422 }),
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const screenWith = (hidden: boolean) => (
    <QueryClientProvider client={client}>
      <OverrunPrompt hidden={hidden} />
    </QueryClientProvider>
  )
  const view = render(screenWith(false))
  await found()
  click(/^done$/i)
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1))
  view.rerender(screenWith(true))
  view.rerender(screenWith(false))
  await vi.advanceTimersByTimeAsync(2000)
  expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1)
  expect(screen.getByRole('button', { name: /keep going/i })).toBeInTheDocument()
})
