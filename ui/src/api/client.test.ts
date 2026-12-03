import { afterEach, expect, it, vi } from 'vitest'
import { getHealth, postChat } from './client'

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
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
