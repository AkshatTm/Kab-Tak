import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import IdlePrompt from './IdlePrompt'

const desk = vi.hoisted(() => ({
  idle: null as null | ((ms: number) => void),
  notify: vi.fn(),
  setIdleThreshold: vi.fn(),
}))
vi.mock('../desktop', () => ({
  inDesktop: () => false,
  backendInfo: vi.fn(),
  notify: desk.notify,
  setIdleThreshold: desk.setIdleThreshold,
  onIdle: (handler: (ms: number) => void) => {
    desk.idle = handler
    return () => {}
  },
}))

beforeEach(() => {
  desk.idle = null
  desk.notify.mockReset()
  desk.setIdleThreshold.mockReset()
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const SINCE = '2026-01-01T12:30:00.000Z'

function show(task: object | null, hidden = false) {
  const ok = () => Response.json(taskOut())
  const api = fakeBackend({
    'GET /api/settings': () => Response.json({ idle_after_min: 7 }),
    'GET /api/tasks/current': () => Response.json(task),
    'POST /api/tasks/t1/pause': ok,
    'POST /api/tasks/t1/resume': ok,
  })
  renderWithClient(<IdlePrompt hidden={hidden} />)
  return api
}

const goIdle = () => act(async () => desk.idle!(Date.parse(SINCE)))
const click = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }))
const writes = (api: ReturnType<typeof show>) =>
  api.sent.filter((s) => s.route.startsWith('POST')).map((s) => [s.route, s.body])

it('passes the stored threshold to the desktop shell', async () => {
  show(null)
  await waitFor(() => expect(desk.setIdleThreshold).toHaveBeenCalledWith(7))
})

it.each([
  [/keep it/i, []],
  [/discard/i, [['POST /api/tasks/t1/pause', { at: SINCE, idle: true }]]],
  [
    /split/i,
    [
      ['POST /api/tasks/t1/pause', { at: SINCE, idle: true }],
      ['POST /api/tasks/t1/resume', {}],
    ],
  ],
])('%s makes the matching calls and closes', async (name, expected) => {
  const api = show(taskOut())
  await goIdle()
  await screen.findByRole('button', { name })
  expect(desk.notify).toHaveBeenCalledTimes(1)
  click(name)
  await waitFor(() =>
    expect(screen.queryByRole('button', { name: /keep it/i })).not.toBeInTheDocument(),
  )
  expect(writes(api)).toEqual(expected)
})

it.each([
  ['no task', null, false],
  ['a paused task', taskOut({ status: 'paused', open_session_start: null }), false],
  ['a pending stop', taskOut({ stop_requested_at: SINCE }), false],
  ['a session newer than the idle moment', taskOut({ open_session_start: '2026-01-01T13:00:00Z' }), false],
  ['the recovery question', taskOut(), true],
])('stays quiet with %s', async (_, task, hidden) => {
  show(task, hidden)
  await goIdle()
  await act(async () => {})
  expect(screen.queryByRole('button', { name: /keep it/i })).not.toBeInTheDocument()
  expect(desk.notify).not.toHaveBeenCalled()
})

it('says so when the pause is refused', async () => {
  fakeBackend({
    'GET /api/settings': () => Response.json({ idle_after_min: 7 }),
    'GET /api/tasks/current': () => Response.json(taskOut()),
    'POST /api/tasks/t1/pause': () => Response.json({ detail: 'answer first' }, { status: 422 }),
  })
  renderWithClient(<IdlePrompt />)
  await goIdle()
  await screen.findByRole('button', { name: /discard/i })
  click(/discard/i)
  expect(await screen.findByRole('alert')).toHaveTextContent('answer first')
})

it('keeps the question while recovery has the screen, and asks once it is answered', async () => {
  fakeBackend({
    'GET /api/settings': () => Response.json({ idle_after_min: 7 }),
    'GET /api/tasks/current': () => Response.json(taskOut()),
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  const at = (hidden: boolean) => (
    <QueryClientProvider client={client}>
      <IdlePrompt hidden={hidden} />
    </QueryClientProvider>
  )
  const view = render(at(false))
  await goIdle()
  await screen.findByRole('button', { name: /keep it/i })
  view.rerender(at(true))
  expect(screen.queryByRole('button', { name: /keep it/i })).not.toBeInTheDocument()
  view.rerender(at(false))
  expect(screen.getByRole('button', { name: /keep it/i })).toBeInTheDocument()
})
