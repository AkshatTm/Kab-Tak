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
  chat.focus()
  fireEvent.keyDown(chat, { key: 'ArrowRight' })
  const today = screen.getByRole('tab', { name: 'Today' })
  expect(today).toHaveFocus()
  fireEvent.click(today)
  expect(today).toHaveAttribute('aria-selected', 'true')
  expect(await screen.findByText(/nothing logged today/i)).toBeInTheDocument()
  fireEvent.click(chat)
  expect(screen.getByText('hello')).toBeVisible()
})

it('moves focus through the tabs with the arrow keys and opens one on press', async () => {
  fakeBackend()
  renderApp()
  const tab = (name: string) => screen.getByRole('tab', { name })
  const press = (name: string, key: string) => fireEvent.keyDown(tab(name), { key })
  tab('Chat').focus()
  press('Chat', 'ArrowLeft')
  expect(tab('Settings')).toHaveFocus()
  press('Settings', 'ArrowLeft')
  expect(tab('Insights')).toHaveFocus()
  fireEvent.click(tab('Insights'))
  expect(tab('Insights')).toHaveAttribute('aria-selected', 'true')
  expect(await screen.findByText('Learning DSA (0/5)')).toBeInTheDocument()
  press('Insights', 'ArrowRight')
  expect(tab('Settings')).toHaveFocus()
  press('Settings', 'ArrowRight')
  expect(tab('Chat')).toHaveFocus()
})

it('switches to the light theme and remembers it', () => {
  fakeBackend()
  renderApp()
  fireEvent.click(screen.getByRole('button', { name: 'Use light theme' }))
  expect(localStorage.getItem('kabtak-mode')).toBe('light')
  expect(screen.getByRole('button', { name: 'Use dark theme' })).toBeInTheDocument()
})
