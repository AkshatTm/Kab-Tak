import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type BackendInfo =
  | { state: 'external' | 'starting' }
  | { state: 'ready'; port: number; token: string }
  | { state: 'failed'; message: string }

export const inDesktop = () => isTauri()
export const backendInfo = () => invoke<BackendInfo>('get_backend_info')

async function quietly(command: string, args?: Record<string, unknown>): Promise<void> {
  if (!inDesktop()) return
  try {
    await invoke(command, args)
  } catch (error) {
    console.warn(command, error)
  }
}

export const notify = (title: string, body: string) => quietly('notify', { title, body })
export const showMain = () => quietly('show_main')
export const setIdleThreshold = (minutes: number) => quietly('set_idle_threshold', { minutes })
export const saveExport = (format: string, bytes: Uint8Array) =>
  invoke<string>('save_export', { format, bytes: Array.from(bytes) })

export function onIdle(handler: (sinceMs: number) => void): () => void {
  if (!inDesktop()) return () => {}
  const off = listen<{ idle_since: number }>('idle-detected', (event) =>
    handler(event.payload.idle_since),
  )
  off.catch((error: unknown) => console.warn('idle-detected', error))
  return () => void off.then((stop) => stop())
}
