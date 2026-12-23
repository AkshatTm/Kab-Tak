import { Theme } from '@astryxdesign/core/theme'
import { useEffect, useSyncExternalStore, type ReactNode } from 'react'
import './kabtak.css'
import { kabtakTheme } from './kabtak.js'

export type Mode = 'dark' | 'light'
const KEY = 'kabtak-mode'
const listeners = new Set<() => void>()

function read(): Mode {
  return localStorage.getItem(KEY) === 'light' ? 'light' : 'dark'
}

export function setMode(mode: Mode) {
  localStorage.setItem(KEY, mode)
  listeners.forEach((tell) => tell())
}

function subscribe(tell: () => void) {
  listeners.add(tell)
  window.addEventListener('storage', tell) // the mini window follows the main one
  return () => {
    listeners.delete(tell)
    window.removeEventListener('storage', tell)
  }
}

export const useMode = () => useSyncExternalStore(subscribe, read)

export default function KabTheme({ children }: { children: ReactNode }) {
  const mode = useMode()
  useEffect(() => {
    document.documentElement.style.colorScheme = mode
  }, [mode])
  return (
    <Theme theme={kabtakTheme} mode={mode}>
      {children}
    </Theme>
  )
}
