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

export async function checkUpdate(): Promise<string | null> {
  if (!inDesktop()) return null
  try {
    return await invoke<string | null>('check_update')
  } catch (error) {
    console.warn('check_update', error)
    return null
  }
}
export const installUpdate = () => invoke<void>('install_update')

export function onIdle(handler: (sinceMs: number) => void): () => void {
  if (!inDesktop()) return () => {}
  const off = listen<{ idle_since: number }>('idle-detected', (event) =>
    handler(event.payload.idle_since),
  )
  off.catch((error: unknown) => console.warn('idle-detected', error))
  return () => void off.then((stop) => stop())
}
