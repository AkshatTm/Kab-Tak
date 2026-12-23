import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import UpdateBanner from './UpdateBanner'

const core = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => core)

beforeEach(() => {
  core.invoke.mockReset()
  core.isTauri.mockReset().mockReturnValue(true)
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

const commands = () => core.invoke.mock.calls.map(([name]) => name)
const install = () => screen.getByRole('button', { name: 'Install and restart' })

it('offers a new version and installs it only when asked', async () => {
  core.invoke.mockImplementation(async (name) => (name === 'check_update' ? '0.1.1' : undefined))
  render(<UpdateBanner />)
  expect(await screen.findByText('Kab Tak 0.1.1 is available.')).toBeInTheDocument()
  expect(commands()).toEqual(['check_update'])
  fireEvent.click(install())
  await waitFor(() => expect(commands()).toEqual(['check_update', 'install_update']))
})

it('goes away on Later without installing', async () => {
  core.invoke.mockResolvedValue('0.1.1')
  render(<UpdateBanner />)
  fireEvent.click(await screen.findByRole('button', { name: 'Later' }))
  expect(screen.queryByText(/is available/)).not.toBeInTheDocument()
  expect(commands()).toEqual(['check_update'])
})

it('cannot be dismissed while the download runs, since that would not stop it', async () => {
  core.invoke.mockImplementation((name) =>
    name === 'check_update' ? Promise.resolve('0.1.1') : new Promise(() => {}),
  )
  render(<UpdateBanner />)
  fireEvent.click(await screen.findByRole('button', { name: 'Install and restart' }))
  const later = screen.getByRole('button', { name: 'Later' })
  expect(later).toHaveAttribute('aria-disabled', 'true')
  fireEvent.click(later)
  expect(screen.getByText('Downloading…')).toBeInTheDocument()
})

it('says why an install the user asked for failed', async () => {
  core.invoke.mockImplementation(async (name) => {
    if (name === 'check_update') return '0.1.1'
    throw 'The update could not be installed: no network'
  })
  render(<UpdateBanner />)
  fireEvent.click(await screen.findByRole('button', { name: 'Install and restart' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('no network')
  expect(install()).not.toHaveAttribute('aria-disabled', 'true')
})

it('shows nothing when the check fails, finds nothing, or there is no shell', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  core.invoke.mockRejectedValueOnce('offline').mockResolvedValue(null)
  const first = render(<UpdateBanner />)
  await waitFor(() => expect(core.invoke).toHaveBeenCalledTimes(1))
  expect(first.container).toBeEmptyDOMElement()
  const second = render(<UpdateBanner />)
  await waitFor(() => expect(core.invoke).toHaveBeenCalledTimes(2))
  expect(second.container).toBeEmptyDOMElement()
  core.isTauri.mockReturnValue(false)
  const third = render(<UpdateBanner />)
  expect(third.container).toBeEmptyDOMElement()
  expect(core.invoke).toHaveBeenCalledTimes(2)
})
