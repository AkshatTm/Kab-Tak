import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import ChatScreen from './ChatScreen'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const command = (over: object) => () =>
  Response.json({
    intent: 'command',
    reply: 'How did it go: Graph problems',
    cards: [],
    parsed: true,
    parse_json: null,
    command: 'done',
    needs: 'outcome',
    preset: null,
    task: taskOut(),
    running_task: null,
    stop_at: '2026-01-01T12:30:00Z',
    ...over,
  })

const box = () => screen.getByRole('textbox', { name: /message/i })
function send(text: string) {
  fireEvent.change(box(), { target: { value: text } })
  fireEvent.keyDown(box(), { key: 'Enter' })
}
const doneButton = () => screen.queryByRole('button', { name: /^done/i })

it('"done" opens the prompt; answering announces it and returns to the message box', async () => {
  fakeBackend({
    'POST /api/chat': command({}),
    'POST /api/tasks/t1/stop': () => Response.json(taskOut()),
  })
  renderWithClient(<ChatScreen />)
  send('done')
  const done = await screen.findByRole('button', { name: /^done/i })
  expect(done).toHaveFocus()
  fireEvent.click(done)
  await waitFor(() =>
    expect(screen.getByRole('status', { name: 'Chat status' })).toHaveTextContent('Stopped “Graph problems”: done.'),
  )
  expect(doneButton()).not.toBeInTheDocument()
  expect(box()).toHaveFocus()
})

it('Escape keeps the timer going and returns to the message box', async () => {
  const api = fakeBackend({
    'POST /api/chat': command({}),
    'POST /api/tasks/t1/keep-going': () => Response.json(taskOut()),
  })
  renderWithClient(<ChatScreen />)
  send('done')
  fireEvent.keyDown(await screen.findByRole('button', { name: /^done/i }), { key: 'Escape' })
  expect(box()).toHaveFocus()
  expect(screen.getByRole('status', { name: 'Chat status' })).toHaveTextContent(/still timing/i)
  expect(api.posts('POST /api/tasks/t1/stop')).toHaveLength(0)
  await waitFor(() => expect(api.posts('POST /api/tasks/t1/keep-going')).toHaveLength(1))
  expect(api.posts('POST /api/tasks/t1/keep-going')[0].body).toEqual({ answers_recovery: false })
})

it('a new message closes an unanswered prompt', async () => {
  let calls = 0
  fakeBackend({
    'POST /api/chat': () =>
      ++calls === 1
        ? command({})()
        : command({ command: 'pause', needs: null, reply: 'Paused: Graph problems' })(),
  })
  renderWithClient(<ChatScreen />)
  send('done')
  await screen.findByRole('button', { name: /^done/i })
  send('break')
  await screen.findAllByText('Paused: Graph problems')
  expect(doneButton()).not.toBeInTheDocument()
})

it('"today" asks the app to switch tabs', async () => {
  fakeBackend({
    'POST /api/chat': command({ command: 'today', needs: null, task: null, reply: "Here's today." }),
  })
  const onToday = vi.fn()
  renderWithClient(<ChatScreen onToday={onToday} />)
  send('today')
  await waitFor(() => expect(onToday).toHaveBeenCalledOnce())
})

it('a slow answer to an old prompt does not close the newer one', async () => {
  fakeBackend({ 'POST /api/chat': command({}) })
  const ok = globalThis.fetch
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
    if (!url.endsWith('/stop')) return ok(url, init)
    await held
    return Response.json(taskOut())
  })
  renderWithClient(<ChatScreen />)
  send('done')
  fireEvent.click(await screen.findByRole('button', { name: /^done/i }))
  send('done')
  await waitFor(() => expect(doneButton()).toBeEnabled())
  release()
  await screen.findAllByText('Stopped “Graph problems”: done.')
  expect(doneButton()).toBeInTheDocument()
})

it('shows a card to log finished work', async () => {
  fakeBackend({
    'POST /api/chat': () =>
      Response.json({
        intent: 'retro_log',
        reply: 'Check what you did, then save it.',
        cards: [],
        retro_cards: [{ title: 'CN unit 1', category_id: null, active_min: 40, parts: [] }],
        parsed: true,
        parse_json: null,
      }),
  })
  renderWithClient(<ChatScreen />)
  const box = screen.getByRole('textbox', { name: 'Message' })
  fireEvent.change(box, { target: { value: 'did CN unit 1 for 40 min' } })
  fireEvent.keyDown(box, { key: 'Enter' })
  expect(await screen.findByRole('form', { name: 'Finished work card' })).toBeInTheDocument()
})
