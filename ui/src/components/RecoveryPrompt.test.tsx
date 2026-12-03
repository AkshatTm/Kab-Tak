import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { toLocalInput } from '../timer/time'
import RecoveryPrompt from './RecoveryPrompt'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const SUGGESTED = '2026-01-01T12:20:30Z'
const recovery = (over: object = {}) => ({
  task: taskOut(),
  suggested_at: SUGGESTED,
  reason: 'last_seen',
  gap_end: '2026-01-01T20:00:00Z',
  long_gap: true,
  ...over,
})

function show(answers: () => unknown = () => recovery(), current: () => unknown = () => taskOut()) {
  const api = fakeBackend({
    'GET /api/tasks/recovery': () => Response.json(answers()),
    'GET /api/tasks/current': () => Response.json(current()),
    'POST /api/tasks/t1/keep-going': () => Response.json(taskOut()),
    'POST /api/tasks/t1/stop': () => Response.json(taskOut({ status: 'stopped' })),
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <RecoveryPrompt />
    </QueryClientProvider>,
  )
  const asked = () => api.sent.filter((s) => s.route === 'GET /api/tasks/recovery').length
  async function refetch() {
    const before = asked()
    await client.invalidateQueries()
    expect(asked()).toBeGreaterThan(before)
  }
  return { api, client, refetch, asked }
}

const prompt = () => screen.queryByRole('group', { name: /still working on/i })
const found = () => screen.findByRole('group', { name: /still working on “Graph problems”/i })
const field = () => screen.getByLabelText(/stop at/i)
const click = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }))

it('reports itself visible until it knows there is nothing to ask', async () => {
  const seen: boolean[] = []
  fakeBackend()
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <RecoveryPrompt onVisible={(visible) => seen.push(visible)} />
    </QueryClientProvider>,
  )
  await waitFor(() => expect(seen).toEqual([true, false]))
})

it('shows nothing when there is nothing to recover', async () => {
  const { asked } = show(() => null)
  await waitFor(() => expect(asked()).toBe(1))
  expect(prompt()).not.toBeInTheDocument()
})

it.each([
  ['stop_requested', /you asked to stop then/i],
  ['last_seen', /last activity before your PC slept or Kab Tak stopped/i],
  ['started', /that's when it started/i],
])('explains a %s suggestion and puts the time in the focused field', async (reason, words) => {
  show(() => recovery({ reason }))
  const group = await found()
  expect(group).toHaveTextContent(words)
  expect(field()).toHaveValue(toLocalInput(SUGGESTED))
  expect(field()).toHaveFocus()
})

it('is closed for good by "Still working"', async () => {
  const { api, refetch } = show()
  await found()
  click(/still working/i)
  await waitFor(() => expect(prompt()).not.toBeInTheDocument())
  expect(api.posts('POST /api/tasks/t1/keep-going')).toHaveLength(1)
  expect(api.posts('POST /api/tasks/t1/keep-going')[0].body).toEqual({ answers_recovery: true })
  await refetch()
  expect(prompt()).not.toBeInTheDocument()
})

it('does not ask about a later short gap, but does about a later long one', async () => {
  let answer: unknown = null
  const { refetch } = show(() => answer)
  await refetch()
  answer = recovery({ gap_end: '2026-01-01T21:00:00Z', long_gap: false })
  await refetch()
  expect(prompt()).not.toBeInTheDocument()
  answer = recovery({ gap_end: '2026-01-01T22:00:00Z', long_gap: true })
  await refetch()
  expect(await found()).toBeInTheDocument()
})

it('asks about a short gap that is there when the window loads', async () => {
  show(() => recovery({ long_gap: false }))
  expect(await found()).toBeInTheDocument()
})

it('keeps an edited time through a refetch', async () => {
  let answer = recovery()
  const { refetch } = show(() => answer)
  await found()
  const edited = toLocalInput('2026-01-01T12:10:00Z')
  fireEvent.change(field(), { target: { value: edited } })
  answer = recovery({ suggested_at: '2026-01-01T12:25:00Z' })
  await refetch()
  expect(field()).toHaveValue(edited)
})

it('sends the suggested time untouched, marked as recovered', async () => {
  const { api } = show()
  await found()
  click(/stop then/i)
  expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(0)
  fireEvent.keyDown(screen.getByRole('button', { name: /^done/i }), { key: 'd' })
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1))
  expect(api.posts('POST /api/tasks/t1/stop')[0].body).toEqual({
    outcome: 'done',
    at: SUGGESTED,
    completed_parts: [],
    recovered: true,
  })
  await waitFor(() => expect(prompt()).not.toBeInTheDocument())
})

it('sends an edited time, and Escape on the outcome returns to the question', async () => {
  const { api } = show()
  await found()
  fireEvent.change(field(), { target: { value: toLocalInput('2026-01-01T12:10:00Z') } })
  click(/stop then/i)
  fireEvent.keyDown(screen.getByRole('button', { name: /^done/i }), { key: 'Escape' })
  expect(await found()).toBeInTheDocument()
  expect(api.posts('POST /api/tasks/t1/keep-going')).toHaveLength(0)
  expect(field()).toHaveValue(toLocalInput('2026-01-01T12:10:00Z'))
  click(/stop then/i)
  click(/^done/i)
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(1))
  expect(api.posts('POST /api/tasks/t1/stop')[0].body).toMatchObject({
    at: '2026-01-01T12:10:00.000Z',
  })
})

it('refuses a time before the task started, without a request', async () => {
  const { api } = show()
  await found()
  fireEvent.change(field(), { target: { value: toLocalInput('2026-01-01T11:00:00Z') } })
  click(/stop then/i)
  expect(screen.getByRole('alert')).toHaveTextContent(/between when it started and now/i)
  expect(screen.queryByRole('button', { name: /^done/i })).not.toBeInTheDocument()
  expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(0)
})

it('hides once the task is no longer the running one', async () => {
  let current = taskOut()
  const { refetch } = show(undefined, () => current)
  await found()
  current = taskOut({ status: 'paused', open_session_start: null })
  await refetch()
  await waitFor(() => expect(prompt()).not.toBeInTheDocument())
})

it('stays busy until it knows whether the forgotten task is the current one', async () => {
  const seen: boolean[] = []
  let release: () => void = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  fakeBackend({
    'GET /api/tasks/recovery': () => Response.json(recovery()),
    'GET /api/tasks/current': async () => {
      await held
      return Response.json(taskOut())
    },
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <RecoveryPrompt onVisible={(visible) => seen.push(visible)} />
    </QueryClientProvider>,
  )
  await waitFor(() => expect(client.getQueryData(['tasks', 'recovery'])).toBeTruthy())
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect(seen).toEqual([true])
  release()
  await found()
  expect(seen).toEqual([true])
})

it('asks as soon as a timer action refreshes the tasks', async () => {
  let answer: unknown = null
  const { client, asked } = show(() => answer)
  await waitFor(() => expect(asked()).toBe(1))
  answer = recovery()
  await client.invalidateQueries({ queryKey: ['tasks'] })
  expect(await found()).toBeInTheDocument()
})
