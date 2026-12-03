import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import OutcomePrompt from './OutcomePrompt'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const STOP = 'POST /api/tasks/t1/stop'
const PARSE = 'POST /api/chat/outcome'
const AT = '2026-01-01T12:30:00Z'

function show(preset: 'stuck' | 'partly' | null = null, over = {}, routes = {}) {
  const api = fakeBackend({
    [STOP]: () => Response.json(taskOut({ status: 'stopped' })),
    [PARSE]: () =>
      Response.json({ reply: 'Check it.', parsed: true, parts: [{ part_id: 'p1', completed_qty: 1 }] }),
    ...routes,
  })
  const onDone = vi.fn()
  const onCancel = vi.fn()
  renderWithClient(
    <OutcomePrompt
      task={taskOut(over)}
      preset={preset}
      stopAt={AT}
      autoFocus
      onDone={onDone}
      onCancel={onCancel}
    />,
  )
  return { api, onDone, onCancel }
}

const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key })
const done = () => screen.getByRole('button', { name: /^done/i })
const answer = (text: string) => {
  const box = screen.getByRole('textbox', { name: /what did you finish/i })
  fireEvent.change(box, { target: { value: text } })
  fireEvent.submit(box.closest('form')!)
}

it.each([
  ['d', 'done'],
  ['S', 'stuck'],
])('the %s key stops as %s at the moment the command was typed', async (key, outcome) => {
  const { api, onDone } = show()
  expect(done()).toHaveFocus()
  press(key)
  await waitFor(() => expect(onDone).toHaveBeenCalledOnce())
  expect(api.posts(STOP)[0].body).toEqual({ outcome, at: AT, completed_parts: [] })
})

it('stops once even when answered twice', async () => {
  const { api, onDone } = show()
  press('d')
  fireEvent.click(done())
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(STOP)).toHaveLength(1)
})

it('Escape sends nothing', () => {
  const { api, onCancel } = show()
  press('Escape')
  expect(onCancel).toHaveBeenCalledOnce()
  expect(api.posts(STOP)).toHaveLength(0)
})

it('a browser shortcut is not an answer', () => {
  const { api } = show()
  fireEvent.keyDown(document.activeElement!, { key: 'd', ctrlKey: true })
  expect(api.posts(STOP)).toHaveLength(0)
})

it('"stuck" typed in chat stops straight away', async () => {
  const { api, onDone } = show('stuck')
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(STOP)[0].body).toMatchObject({ outcome: 'stuck' })
})

it('partly: asks what got done, shows editable quantities, then stops with them', async () => {
  const { api, onDone } = show()
  press('p')
  expect(screen.getByRole('textbox', { name: /what did you finish/i })).toHaveFocus()
  answer('only did one')
  const qty = await screen.findByRole('spinbutton', { name: /practice problems/i })
  expect(qty).toHaveValue(1)
  fireEvent.change(qty, { target: { value: '1.5' } })
  fireEvent.submit(qty.closest('form')!)
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(PARSE)[0].body).toEqual({ task_id: 't1', text: 'only did one' })
  expect(api.posts(STOP)[0].body).toEqual({
    outcome: 'partly',
    at: AT,
    completed_parts: [{ part_id: 'p1', completed_qty: 1.5 }],
  })
})

it('partly: when reading the answer fails, the empty card can still be saved', async () => {
  const { api, onDone } = show('partly', {}, { [PARSE]: () => new Response('x', { status: 500 }) })
  answer('half')
  const qty = await screen.findByRole('spinbutton', { name: /practice problems/i })
  expect(qty).toHaveValue(null)
  fireEvent.submit(qty.closest('form')!)
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(STOP)[0].body).toMatchObject({ outcome: 'partly', completed_parts: [] })
})

it('partly with no parts stops straight away', async () => {
  const { api, onDone } = show('partly', { parts: [] })
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(STOP)[0].body).toMatchObject({ outcome: 'partly' })
})

it('says what failed and can be retried', async () => {
  let calls = 0
  const { onDone } = show(null, {}, {
    [STOP]: () =>
      ++calls === 1 ? Response.json({ detail: 'nope' }, { status: 500 }) : Response.json(taskOut()),
  })
  press('d')
  expect(await screen.findByRole('alert')).toHaveTextContent('nope')
  expect(onDone).not.toHaveBeenCalled()
  fireEvent.click(done())
  await waitFor(() => expect(onDone).toHaveBeenCalled())
})

it('a stop that already happened (lost reply) counts as stopped', async () => {
  const { onDone, onCancel } = show(null, {}, {
    [STOP]: () => Response.json({ detail: 'cannot stop a stopped task' }, { status: 409 }),
  })
  press('d')
  await waitFor(() => expect(onDone).toHaveBeenCalledWith('“Graph problems” was already stopped.'))
  expect(onCancel).not.toHaveBeenCalled()
})

it('Escape after a failed stop does not claim the timer is still going', async () => {
  const { onCancel } = show(null, {}, { [STOP]: () => new Response('x', { status: 500 }) })
  press('d')
  await screen.findByRole('alert')
  press('Escape')
  expect(onCancel).toHaveBeenCalledWith(true)
})

it('a negative quantity is sent for the backend to refuse, not silently dropped', async () => {
  const { api } = show('partly', {}, {
    [STOP]: () => Response.json({ detail: [{ msg: 'must be at least 0' }] }, { status: 422 }),
  })
  answer('x')
  const qty = await screen.findByRole('spinbutton', { name: /practice problems/i })
  fireEvent.change(qty, { target: { value: '-1' } })
  fireEvent.submit(qty.closest('form')!)
  expect(await screen.findByRole('alert')).toHaveTextContent('must be at least 0')
  expect(api.posts(STOP)[0].body).toMatchObject({
    completed_parts: [{ part_id: 'p1', completed_qty: -1 }],
  })
})

it('"partly" typed in chat does not pull focus from a message being typed', () => {
  fakeBackend()
  renderWithClient(
    <OutcomePrompt
      task={taskOut()}
      preset="partly"
      stopAt={AT}
      autoFocus={false}
      onDone={vi.fn()}
      onCancel={vi.fn()}
    />,
  )
  expect(screen.getByRole('textbox', { name: /what did you finish/i })).not.toHaveFocus()
})

it('a "done" preset stops straight away, and a recovered stop says so', async () => {
  const api = fakeBackend({ [STOP]: () => Response.json(taskOut({ status: 'stopped' })) })
  const onDone = vi.fn()
  renderWithClient(
    <OutcomePrompt
      task={taskOut()}
      preset="done"
      stopAt={AT}
      recovered
      onDone={onDone}
      onCancel={vi.fn()}
    />,
  )
  await waitFor(() => expect(onDone).toHaveBeenCalled())
  expect(api.posts(STOP)[0].body).toEqual({
    outcome: 'done',
    at: AT,
    completed_parts: [],
    recovered: true,
  })
})
