import { useSyncExternalStore } from 'react'
import type { TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'

/** D5: the backend's closed spans plus the open one by the local clock. */
export function elapsedMin(task: TaskOut, now: number): number {
  if (task.active_min != null) return task.active_min
  const open = task.open_session_start ? now - Date.parse(task.open_session_start) : 0
  return task.closed_min + Math.max(0, open) / 60_000
}

export const formatActual = (minutes: number) =>
  minutes < 1 ? '<1 min' : formatMinutes(Math.floor(minutes))

export const formatRatio = (actual: number, guess: number | null) =>
  guess ? `${(actual / guess).toFixed(1)}×` : '–'

const everySecond = (tick: () => void) => {
  const id = setInterval(tick, 1000)
  return () => clearInterval(id)
}
const thisSecond = () => Math.floor(Date.now() / 1000) * 1000

/** The clock, re-rendering once a second. */
export const useNow = () => useSyncExternalStore(everySecond, thisSecond)

const two = (n: number) => String(n).padStart(2, '0')

export function toLocalInput(iso: string): string {
  const d = new Date(iso)
  const day = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
  return `${day}T${two(d.getHours())}:${two(d.getMinutes())}`
}

export function toStopAt(local: string, startIso: string, nowMs: number): string | null {
  const at = new Date(local).getTime()
  const start = Date.parse(startIso)
  if (Number.isNaN(at) || at > nowMs) return null
  if (at >= start) return new Date(at).toISOString()
  return start - at < 60_000 ? startIso : null
}

export function formatClock(iso: string, nowMs: number): string {
  const then = new Date(iso)
  const time = then.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  const today = then.toDateString() === new Date(nowMs).toDateString()
  return today ? time : `${then.toLocaleDateString()} ${time}`
}

export const isOver = (task: TaskOut, now: number): boolean =>
  task.status === 'running' &&
  task.estimate_min != null &&
  !task.stop_requested_at &&
  elapsedMin(task, now) >= task.estimate_min
