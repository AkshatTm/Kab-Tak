import { invoke, isTauri } from '@tauri-apps/api/core'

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
