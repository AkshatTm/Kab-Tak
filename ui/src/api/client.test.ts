import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fakeBackend } from '../testApi'
import { ApiError, getHealth, postChat } from './client'

const desktop = vi.hoisted(() => ({ inDesktop: vi.fn(), backendInfo: vi.fn() }))
vi.mock('../desktop', () => desktop)

beforeEach(() => {
  desktop.inDesktop.mockReset().mockReturnValue(false)
  desktop.backendInfo.mockReset()
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const ready = (port: number) => ({ state: 'ready', port, token: 'tok' })

function spyFetch() {
  const fetch = vi.fn<(url: string, init: RequestInit) => Promise<Response>>(async () =>
    Response.json({}),
  )
  vi.stubGlobal('fetch', fetch)
  const seen = () =>
    fetch.mock.calls.map(([url, init]) => [url, new Headers(init.headers).get('X-KabTak-Token')])
  return { fetch, seen }
}

describe('finding the backend', () => {
  it('uses the Vite address in a browser and never asks the shell', async () => {
    const api = fakeBackend()
    await getHealth()
    expect(api.sent).toHaveLength(1)
    expect(desktop.backendInfo).not.toHaveBeenCalled()
  })

  it('uses the Vite address under cargo tauri dev', async () => {
    desktop.inDesktop.mockReturnValue(true)
    desktop.backendInfo.mockResolvedValue({ state: 'external' })
    const { seen } = spyFetch()
    await getHealth()
    expect(seen()[0][0]).toBe('http://127.0.0.1:8765/api/health')
  })

  it('uses the port and token of a ready backend, asking again every time', async () => {
    desktop.inDesktop.mockReturnValue(true)
    desktop.backendInfo.mockResolvedValueOnce(ready(5001)).mockResolvedValueOnce(ready(5002))
    const { seen } = spyFetch()
    await getHealth()
    await getHealth()
    expect(seen()).toEqual([
      ['http://127.0.0.1:5001/api/health', 'tok'],
      ['http://127.0.0.1:5002/api/health', 'tok'],
    ])
  })

  it('waits while the backend is starting, without a time limit', async () => {
    vi.useFakeTimers()
    desktop.inDesktop.mockReturnValue(true)
    desktop.backendInfo.mockResolvedValue({ state: 'starting' })
    const { fetch } = spyFetch()
    const done = getHealth()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(fetch).not.toHaveBeenCalled()
    desktop.backendInfo.mockResolvedValue(ready(5001))
    await vi.advanceTimersByTimeAsync(200)
    await done
    expect(fetch).toHaveBeenCalledTimes(1)
  })

  it('reports a backend that has failed, without calling it', async () => {
    desktop.inDesktop.mockReturnValue(true)
    desktop.backendInfo.mockResolvedValue({ state: 'failed', message: 'It keeps stopping.' })
    const { fetch } = spyFetch()
    const failure = await getHealth().catch((e: unknown) => e)
    expect(failure).toBeInstanceOf(ApiError)
    expect((failure as ApiError).message).toBe('It keeps stopping.')
    expect(fetch).not.toHaveBeenCalled()
  })
})

// a backend that accepts the request and never answers
const hang = () =>
  vi.stubGlobal('fetch', (_: string, init: RequestInit) =>
    new Promise((_resolve, reject) => init.signal?.addEventListener('abort', () => reject(new Error('aborted')))),
  )

it.each([
  ['a plain call', getHealth, 10_000],
  ['a chat call', () => postChat('hi'), 20_000],
])('%s gives up and says so', async (_, call, limit) => {
  vi.useFakeTimers()
  hang()
  let failure: Error | undefined
  call().catch((e: Error) => (failure = e))
  await vi.advanceTimersByTimeAsync(limit - 1)
  expect(failure).toBeUndefined()
  await vi.advanceTimersByTimeAsync(1)
  expect(failure?.message).toMatch(/took too long/)
})
