import { expect, it } from 'vitest'
import { taskOut } from '../testApi'
import { elapsedMin, formatActual, formatRatio } from './time'

const at = (iso: string) => Date.parse(iso)

it.each([
  ['running', { closed_min: 0 }, '2026-01-01T12:07:30Z', 7.5],
  ['paused', { status: 'paused', open_session_start: null, closed_min: 12 }, '2026-01-01T18:00:00Z', 12],
  ['resumed twice', { closed_min: 20, open_session_start: '2026-01-01T13:00:00Z' }, '2026-01-01T13:05:00Z', 25],
  ['clock moved back', { closed_min: 3 }, '2026-01-01T11:00:00Z', 3],
])('elapsed when %s', (_, over, now, minutes) => {
  expect(elapsedMin(taskOut(over), at(now))).toBe(minutes)
})

it('uses the stored actual once stopped', () => {
  const done = taskOut({ status: 'stopped', active_min: 31.5, open_session_start: null, closed_min: 31.5 })
  expect(elapsedMin(done, at('2027-01-01T00:00:00Z'))).toBe(31.5)
})

it.each([
  [0, '<1 min'],
  [0.9, '<1 min'],
  [59.9, '59 min'],
  [60, '1 h'],
  [125.5, '2 h 5 min'],
])('formats %s minutes', (minutes, text) => {
  expect(formatActual(minutes)).toBe(text)
})

it.each([
  [56, 40, '1.4×'],
  [20, 40, '0.5×'],
  [10, null, '–'],
])('ratio of %s against a guess of %s', (actual, guess, text) => {
  expect(formatRatio(actual, guess)).toBe(text)
})
