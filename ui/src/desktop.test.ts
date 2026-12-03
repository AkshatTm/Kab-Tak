import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { backendInfo, notify, showMain } from './desktop'

const core = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => core)

beforeEach(() => {
  core.invoke.mockReset().mockResolvedValue(undefined)
  core.isTauri.mockReset().mockReturnValue(true)
})

afterEach(() => vi.restoreAllMocks())

it('calls the shell commands by name', async () => {
  await backendInfo()
  await notify('Still on it?', 'Graph problems')
  await showMain()
  expect(core.invoke.mock.calls.map(([name, args]) => [name, args])).toEqual([
    ['get_backend_info', undefined],
    ['notify', { title: 'Still on it?', body: 'Graph problems' }],
    ['show_main', undefined],
  ])
})

it('does nothing in a browser', async () => {
  core.isTauri.mockReturnValue(false)
  await notify('t', 'b')
  await showMain()
  expect(core.invoke).not.toHaveBeenCalled()
})

it('only warns when a toast or window call fails', async () => {
  core.invoke.mockRejectedValue('no toast')
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
  await expect(notify('t', 'b')).resolves.toBeUndefined()
  await expect(showMain()).resolves.toBeUndefined()
  expect(warn).toHaveBeenCalledTimes(2)
})
