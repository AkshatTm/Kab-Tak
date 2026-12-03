import { expect, it } from 'vitest'
import { taskOut } from '../testApi'
import {
  elapsedMin,
  formatActual,
  formatClock,
  formatRatio,
  isOver,
  toLocalInput,
  toStopAt,
} from './time'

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

const START = '2026-01-01T12:00:30.279Z'
const NOW = at('2026-01-01T13:00:00Z')
const typed = (iso: string) => toLocalInput(iso)

it.each([
  ['the minute it started', typed('2026-01-01T12:00:00Z'), START],
  ['a minute before the start', typed('2026-01-01T11:59:00Z'), null],
  ['a time in the future', typed('2026-01-01T13:01:00Z'), null],
  ['a time in between', typed('2026-01-01T12:30:00Z'), '2026-01-01T12:30:00.000Z'],
  ['an empty field', '', null],
])('stop time from %s', (_, local, expected) => {
  expect(toStopAt(local, START, NOW)).toBe(expected)
})

it('writes a datetime-local value in local time, without seconds', () => {
  const local = new Date(2026, 0, 5, 9, 7, 42)
  expect(toLocalInput(local.toISOString())).toBe('2026-01-05T09:07')
})

it('adds the date to a clock time only when it is not today', () => {
  const then = new Date(2026, 0, 5, 9, 7)
  const time = then.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  expect(formatClock(then.toISOString(), new Date(2026, 0, 5, 20, 0).getTime())).toBe(time)
  expect(formatClock(then.toISOString(), new Date(2026, 0, 6, 8, 0).getTime())).toBe(
    `${then.toLocaleDateString()} ${time}`,
  )
})

it.each([
  ['below the guess', {}, 39.9, false],
  ['at the guess', {}, 40, true],
  ['past the guess', {}, 55, true],
  ['paused', { status: 'paused' }, 55, false],
  ['without a guess', { estimate_min: null }, 55, false],
  ['with a stop already asked for', { stop_requested_at: '2026-01-01T12:50:00Z' }, 55, false],
])('is over %s', (_, over, minutes, expected) => {
  expect(isOver(taskOut(over), at('2026-01-01T12:00:00Z') + minutes * 60_000)).toBe(expected)
})
