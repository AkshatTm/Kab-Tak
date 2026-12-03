import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import ResolveRunning from './ResolveRunning'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const AT = '2026-01-01T12:30:00Z'
const ok = () => Response.json(taskOut())

function show(routes: Record<string, () => Response> = {}) {
  const api = fakeBackend({
    'POST /api/tasks/old/pause': ok,
    'POST /api/tasks/old/stop': ok,
    'POST /api/tasks/new/start': ok,
    ...routes,
  })
  const onDone = vi.fn()
  renderWithClient(
    <ResolveRunning
      task={taskOut({ id: 'new', title: 'Next', status: 'ready' })}
      running={taskOut({ id: 'old', title: 'Old' })}
      stopAt={AT}
      autoFocus
      onDone={onDone}
      onCancel={vi.fn()}
    />,
  )
  const timerCalls = () =>
    api.sent.map((s) => s.route).filter((r) => r.startsWith('POST /api/tasks/'))
  return { api, onDone, timerCalls }
}

it('"Pause it and start" pauses, then starts', async () => {
  const { onDone, timerCalls } = show()
  fireEvent.click(screen.getByRole('button', { name: /pause it and start/i }))
  await waitFor(() => expect(onDone).toHaveBeenCalledWith('Paused “Old”. Started: Next'))
  expect(timerCalls()).toEqual(['POST /api/tasks/old/pause', 'POST /api/tasks/new/start'])
})

it('"Stop it first" uses the D/P/S prompt with the time "start" was typed, then starts', async () => {
  const { api, onDone, timerCalls } = show()
  fireEvent.click(screen.getByRole('button', { name: /stop it first/i }))
  expect(timerCalls()).toEqual([])
  fireEvent.click(screen.getByRole('button', { name: /^done/i }))
  await waitFor(() => expect(onDone).toHaveBeenCalledWith('Stopped “Old”. Started: Next'))
  expect(api.posts('POST /api/tasks/old/stop')[0].body).toEqual({
    outcome: 'done',
    at: AT,
    completed_parts: [],
  })
  expect(timerCalls()).toEqual(['POST /api/tasks/old/stop', 'POST /api/tasks/new/start'])
})

it('when only the start fails, retrying does not pause again', async () => {
  let calls = 0
  const { onDone, timerCalls } = show({
    'POST /api/tasks/new/start': () => (++calls === 1 ? new Response('x', { status: 500 }) : ok()),
  })
  fireEvent.click(screen.getByRole('button', { name: /pause it and start/i }))
  await screen.findByRole('alert')
  fireEvent.click(screen.getByRole('button', { name: /start “next”/i }))
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(timerCalls().filter((r) => r.endsWith('/pause'))).toHaveLength(1)
})

const conflict = () => Response.json({ detail: 'cannot pause a paused task' }, { status: 409 })

it('a pause that already happened (lost reply) goes on to start', async () => {
  const { onDone } = show({ 'POST /api/tasks/old/pause': conflict })
  fireEvent.click(screen.getByRole('button', { name: /pause it and start/i }))
  await waitFor(() => expect(onDone).toHaveBeenCalledWith('Paused “Old”. Started: Next'))
})

it('Escape after the pause worked says what really happened', async () => {
  const { onDone } = show({ 'POST /api/tasks/new/start': () => new Response('x', { status: 500 }) })
  fireEvent.click(screen.getByRole('button', { name: /pause it and start/i }))
  await screen.findByRole('alert')
  const retry = screen.getByRole('button', { name: /start “next”/i })
  await waitFor(() => expect(retry).toHaveFocus())
  fireEvent.keyDown(retry, { key: 'Escape' })
  expect(onDone).toHaveBeenCalledWith('Paused “Old”. “Next” was not started.')
})

it('does not claim it paused a task that was already stopped', async () => {
  const { onDone } = show({
    'POST /api/tasks/old/pause': () => Response.json({ detail: 'cannot pause a stopped task' }, { status: 409 }),
  })
  fireEvent.click(screen.getByRole('button', { name: /pause it and start/i }))
  await waitFor(() => expect(onDone).toHaveBeenCalledWith('Started: Next'))
})
