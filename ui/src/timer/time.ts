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
