import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import MiniTimer from './MiniTimer'

const showMain = vi.hoisted(() => vi.fn())
vi.mock('../desktop', () => ({ inDesktop: () => false, backendInfo: vi.fn(), showMain }))

beforeEach(() => showMain.mockReset())
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const task = (over: object = {}) => taskOut({ closed_min: 12, open_session_start: new Date().toISOString(), ...over })
const paused = (over: object = {}) => task({ status: 'paused', open_session_start: null, ...over })
const ok = () => Response.json(taskOut())

function show(current: object | null, routes: Record<string, () => Response> = {}) {
  const api = fakeBackend({
    'GET /api/tasks/current': () => Response.json(current),
    'POST /api/tasks/t1/pause': ok,
    'POST /api/tasks/t1/resume': ok,
    'POST /api/tasks/t1/request-stop': ok,
    ...routes,
  })
  renderWithClient(<MiniTimer />)
  return api
}

const button = (name: string) => screen.findByRole('button', { name })
const bar = () => screen.queryByRole('progressbar')

it('shows a running task with its time against the guess', async () => {
  show(task())
  expect(await screen.findByTitle('Graph problems')).toHaveTextContent('Graph problems')
  expect(screen.getByRole('main')).toHaveTextContent(/running/i)
  expect(screen.getByRole('main')).toHaveTextContent('12 min of 40 min')
  expect(bar()).toHaveAttribute('aria-valuemax', '40')
  expect(Number(bar()!.getAttribute('aria-valuenow'))).toBeCloseTo(12, 0)
  expect(bar()).toHaveAccessibleName(/against your guess/i)
  expect(screen.getByRole('button', { name: 'Pause' })).toBeEnabled()
})

it('shows a paused task with Resume', async () => {
  const api = show(paused())
  fireEvent.click(await button('Resume'))
  expect(screen.getByRole('main')).toHaveTextContent(/paused/i)
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/resume')).toHaveLength(1))
})

it('says in words how far past the guess it is, with the bar full', async () => {
  show(paused({ closed_min: 52.5 }))
  expect(await screen.findByText(/12 min over/)).toBeInTheDocument()
  expect(bar()).toHaveAttribute('aria-valuenow', '40')
})

it('has no bar without a guess', async () => {
  show(paused({ estimate_min: null }))
  await button('Resume')
  expect(bar()).not.toBeInTheDocument()
  expect(screen.getByRole('main')).not.toHaveTextContent(' of ')
})

it('says when nothing is running', async () => {
  show(null)
  expect(await screen.findByText('Nothing is running.')).toBeInTheDocument()
  expect(screen.queryByRole('button')).not.toBeInTheDocument()
})

it('pauses', async () => {
  const api = show(task())
  fireEvent.click(await button('Pause'))
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/pause')).toHaveLength(1))
})

it('Stop records the request, then opens the main window', async () => {
  const api = show(task())
  fireEvent.click(await button('Stop'))
  await waitFor(() => expect(showMain).toHaveBeenCalledOnce())
  expect(api.posts('POST /api/tasks/t1/request-stop')).toHaveLength(1)
})

it('Stop keeps the main window closed when the request fails', async () => {
  show(task(), {
    'POST /api/tasks/t1/request-stop': () => Response.json({ detail: 'nope' }, { status: 500 }),
  })
  fireEvent.click(await button('Stop'))
  expect(await screen.findByRole('alert')).toHaveTextContent('nope')
  expect(showMain).not.toHaveBeenCalled()
})

it('keeps keyboard focus on the button through a pause', async () => {
  let current = task()
  fakeBackend({
    'GET /api/tasks/current': () => Response.json(current),
    'POST /api/tasks/t1/pause': () => {
      current = paused()
      return ok()
    },
  })
  renderWithClient(<MiniTimer />)
  const pause = await button('Pause')
  pause.focus()
  fireEvent.click(pause)
  expect(await button('Resume')).toHaveFocus()
})

it('says when the backend cannot be reached', async () => {
  show(null, {
    'GET /api/tasks/current': () => Response.json({ detail: 'invalid token' }, { status: 401 }),
  })
  expect(await screen.findByRole('alert')).toHaveTextContent('invalid token')
  expect(screen.queryByText('Nothing is running.')).not.toBeInTheDocument()
})
