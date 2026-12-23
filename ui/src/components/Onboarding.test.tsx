import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import App from '../App'
import { fakeBackend, settingsOut } from '../testApi'
import { renderWithClient } from '../testRender'

const core = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn(() => false) }))
vi.mock('@tauri-apps/api/core', () => core)
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))

afterEach(() => {
  cleanup()
  localStorage.clear()
  core.invoke.mockReset()
  core.isTauri.mockReset().mockReturnValue(false)
  vi.unstubAllGlobals()
})

const NONE = { groq: false, cerebras: false, gemini: false }
const ONE = { ...NONE, groq: true }
const start = () => screen.getByRole('button', { name: 'Start using Kab Tak' })
const none = () => Response.json(settingsOut({ keys: NONE }))

it('does not onboard someone who already has a key', async () => {
  fakeBackend()
  renderWithClient(<App />)
  await screen.findByText('Connected')
  expect(screen.getByRole('tab', { name: 'Chat' })).toBeInTheDocument()
  expect(screen.queryByRole('heading', { name: 'Welcome to Kab Tak' })).not.toBeInTheDocument()
})

it('asks for a key, explains observation, and lets the app open once one is saved', async () => {
  const api = fakeBackend({
    'GET /api/settings': none,
    'PUT /api/settings': () => Response.json(settingsOut({ keys: ONE })),
  })
  renderWithClient(<App />)
  expect(await screen.findByRole('heading', { name: 'Welcome to Kab Tak' })).toBeInTheDocument()
  expect(await screen.findByText(/a category has 5 finished tasks/)).toBeInTheDocument()
  expect(await screen.findByText('DSA')).toBeInTheDocument()
  expect(start()).toHaveAttribute('aria-disabled', 'true')

  const key = screen.getByLabelText('Groq API key')
  expect(key).toHaveAttribute('type', 'password')
  fireEvent.change(key, { target: { value: 'gsk_secret' } })
  fireEvent.click(screen.getByRole('button', { name: 'Save Groq key' }))

  await waitFor(() => expect(start()).not.toHaveAttribute('aria-disabled', 'true'))
  expect(api.posts('PUT /api/settings')[0]?.body).toEqual({ keys: { groq: 'gsk_secret' } })
  expect(key).toHaveValue('')
  fireEvent.click(start())
  expect(screen.getByRole('textbox', { name: 'Message' })).toBeInTheDocument()
})

it('lets the user go on without a key only when the key cannot be stored', async () => {
  fakeBackend({
    'GET /api/settings': none,
    'PUT /api/settings': () => new Response('Internal Server Error', { status: 500 }),
  })
  renderWithClient(<App />)
  const key = await screen.findByLabelText('Groq API key')
  const skip = 'Continue without a key'
  expect(screen.queryByRole('button', { name: skip })).not.toBeInTheDocument()
  fireEvent.change(key, { target: { value: 'gsk_secret' } })
  fireEvent.click(screen.getByRole('button', { name: 'Save Groq key' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Could not save')
  fireEvent.click(screen.getByRole('button', { name: skip }))
  expect(screen.getByRole('textbox', { name: 'Message' })).toBeInTheDocument()

  cleanup()
  renderWithClient(<App />)
  await screen.findByText('Connected')
  expect(screen.queryByRole('heading', { name: 'Welcome to Kab Tak' })).not.toBeInTheDocument()
})

it('offers an update during onboarding and keeps it across the switch to the app', async () => {
  core.isTauri.mockReturnValue(true)
  core.invoke.mockImplementation(async (name) => {
    if (name === 'check_update') return '0.1.1'
    if (name === 'get_backend_info') return { state: 'external' }
  })
  fakeBackend({
    'GET /api/settings': none,
    'PUT /api/settings': () => Response.json(settingsOut({ keys: ONE })),
  })
  renderWithClient(<App />)
  await screen.findByRole('heading', { name: 'Welcome to Kab Tak' })
  expect(await screen.findByText('Kab Tak 0.1.1 is available.')).toBeInTheDocument()
  fireEvent.change(screen.getByLabelText('Groq API key'), { target: { value: 'gsk_secret' } })
  fireEvent.click(screen.getByRole('button', { name: 'Save Groq key' }))
  await waitFor(() => expect(start()).not.toHaveAttribute('aria-disabled', 'true'))
  fireEvent.click(start())
  expect(screen.getByText('Kab Tak 0.1.1 is available.')).toBeInTheDocument()
  expect(core.invoke.mock.calls.filter(([name]) => name === 'check_update')).toHaveLength(1)
})

it('shows the key status and adds a category from Settings', async () => {
  const api = fakeBackend({ 'PUT /api/settings': () => Response.json(settingsOut()) })
  renderWithClient(<App />)
  fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }))
  expect(await screen.findByText('Groq: configured')).toBeInTheDocument()
  expect(screen.getByText('Gemini: not set')).toBeInTheDocument()
  fireEvent.change(screen.getByLabelText('New category'), { target: { value: 'Reading' } })
  fireEvent.click(screen.getByRole('button', { name: 'Add category' }))
  await waitFor(() =>
    expect(api.posts('PUT /api/settings')[0]?.body).toEqual({ new_category: 'Reading' }),
  )
  await waitFor(() => expect(api.posts('GET /api/categories').length).toBeGreaterThan(1))
})
