import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import App from './App'
import { fakeBackend } from './testApi'

function renderApp() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

it('shows the chat with a connected chip when the backend answers', async () => {
  fakeBackend()
  renderApp()
  expect(screen.getByText(/connecting/i)).toBeInTheDocument()
  expect(await screen.findByText('Connected')).toBeInTheDocument()
  expect(screen.getByRole('textbox', { name: /message/i })).toBeInTheDocument()
})

it('shows an error when the backend is unreachable', async () => {
  fakeBackend({ 'GET /api/health': () => new Response('nope', { status: 401 }) })
  renderApp()
  expect(await screen.findByText(/backend unreachable/i)).toBeInTheDocument()
})

it('says why the backend is unreachable', async () => {
  fakeBackend({
    'GET /api/health': () => Response.json({ detail: 'It keeps stopping.' }, { status: 503 }),
  })
  renderApp()
  expect(await screen.findByTitle('It keeps stopping.')).toHaveTextContent('Backend unreachable')
})

it('switches between Chat and Today with the arrow keys and keeps the conversation', async () => {
  fakeBackend({
    'POST /api/chat': () =>
      Response.json({
        intent: 'unknown',
        reply: 'Tell me the task.',
        cards: [],
        parsed: true,
        parse_json: {},
      }),
  })
  renderApp()
  const message = screen.getByRole('textbox', { name: /message/i })
  fireEvent.change(message, { target: { value: 'hello' } })
  fireEvent.keyDown(message, { key: 'Enter' })
  await screen.findAllByText('Tell me the task.')
  const chat = screen.getByRole('tab', { name: 'Chat' })
  fireEvent.keyDown(chat, { key: 'ArrowRight' })
  const today = screen.getByRole('tab', { name: 'Today' })
  expect(today).toHaveAttribute('aria-selected', 'true')
  expect(today).toHaveFocus()
  expect(await screen.findByText(/nothing logged today/i)).toBeInTheDocument()
  fireEvent.click(chat)
  expect(screen.getByText('hello')).toBeVisible()
})

it('cycles through all three tabs with the arrow keys', async () => {
  fakeBackend()
  renderApp()
  const tab = (name: string) => screen.getByRole('tab', { name })
  const press = (name: string, key: string) => fireEvent.keyDown(tab(name), { key })
  press('Chat', 'ArrowLeft')
  expect(tab('Insights')).toHaveAttribute('aria-selected', 'true')
  expect(tab('Insights')).toHaveFocus()
  expect(await screen.findByText('Learning DSA (0/5)')).toBeInTheDocument()
  press('Insights', 'ArrowRight')
  expect(tab('Chat')).toHaveFocus()
  press('Chat', 'ArrowRight')
  press('Today', 'ArrowRight')
  expect(tab('Insights')).toHaveFocus()
})
