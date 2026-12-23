import { backendInfo, inDesktop } from '../desktop'
import type { components, paths } from './schema'

const BASE = import.meta.env.VITE_API_BASE ?? 'http://127.0.0.1:8765'
const TOKEN = import.meta.env.VITE_API_TOKEN ?? ''

type Schema = components['schemas']
export type Health = paths['/api/health']['get']['responses']['200']['content']['application/json']
export type TaskCreate = Schema['TaskCreate']
export type ChatResponse = Schema['ChatResponse']
export type Category = Schema['CategoryOut']
export type PlanResult = Schema['PlanOut']
export type PartType = Schema['PartTypeOut']
export type TaskOut = Schema['TaskOut']
export type Recovery = Schema['RecoveryOut']
export type Calibration = Schema['CalibrationOut']
export type CategoryProgress = Schema['CategoryProgressOut']
export type Insights = Schema['InsightsOut']
export type InsightsRange = Insights['range']
export type RetroCard = Schema['RetroCard']
export type ExportFormat = 'json' | 'csv'

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

/** FastAPI answers `{detail: string}` or `{detail: [{msg}]}`. */
async function errorText(res: Response): Promise<string> {
  const body = (await res.json().catch(() => null)) as { detail?: unknown } | null
  if (typeof body?.detail === 'string') return body.detail
  if (Array.isArray(body?.detail)) {
    return body.detail.map((e: { msg?: string }) => e.msg).join('; ')
  }
  return `the backend answered ${res.status}`
}

// A chat call waits for the LLM chain: keep this above `deadline_s` in config/llm.toml.
const CHAT_TIMEOUT_MS = 20_000
const TIMEOUT_MS = 10_000

async function backend(): Promise<{ base: string; token: string }> {
  while (inDesktop()) {
    const info = await backendInfo()
    if (info.state === 'ready') return { base: `http://127.0.0.1:${info.port}`, token: info.token }
    if (info.state === 'failed') throw new ApiError(0, info.message)
    if (info.state === 'external') break
    await new Promise((resolve) => setTimeout(resolve, 200))
  }
  return { base: BASE, token: TOKEN }
}

async function request<T>(
  path: string,
  body?: unknown,
  timeoutMs = TIMEOUT_MS,
  read = (res: Response) => res.json() as Promise<T>,
  method = body === undefined ? 'GET' : 'POST',
): Promise<T> {
  const { base, token } = await backend()
  const headers: Record<string, string> = { 'X-KabTak-Token': token }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  const abort = new AbortController()
  const timer = setTimeout(() => abort.abort(), timeoutMs)
  try {
    const res = await fetch(`${base}${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: abort.signal,
    })
    if (!res.ok) throw new ApiError(res.status, await errorText(res))
    return await read(res)
  } catch (error) {
    if (abort.signal.aborted) throw new ApiError(0, 'the backend took too long to answer')
    throw error
  } finally {
    clearTimeout(timer)
  }
}

export const getHealth = () => request<Health>('/api/health')
export const getCategories = () => request<Category[]>('/api/categories')
export const getPartTypes = () => request<PartType[]>('/api/part-types')
export const postChat = (text: string) => request<ChatResponse>('/api/chat', { text }, CHAT_TIMEOUT_MS)
export type Reveal = Schema['RevealOut']
export const createTask = (task: TaskCreate) =>
  request<Schema['CreatedTaskOut']>('/api/tasks', task)
export const postCorrection = (correction: Schema['CorrectionIn']) =>
  request<Schema['CorrectionOut']>('/api/corrections', correction)

export const postPlanCheck = (plan: Schema['PlanIn']) =>
  request<PlanResult>('/api/plan/check', plan)
export const getCalibration = () => request<Calibration>('/api/calibration')
export const getInsights = (range: InsightsRange) =>
  request<Insights>(`/api/insights?range=${range}`)
export const getCurrent = () => request<TaskOut | null>('/api/tasks/current')
export const getToday = () => request<TaskOut[]>('/api/tasks')
export const startTask = (id: string) => request<TaskOut>(`/api/tasks/${id}/start`, {})
export const pauseTask = (id: string, body: { at?: string; idle?: boolean } = {}) =>
  request<TaskOut>(`/api/tasks/${id}/pause`, body)
export const logRetro = (body: Schema['RetroIn']) => request<TaskOut>('/api/tasks/retro', body)
export const getSettings = () => request<Schema['SettingsOut']>('/api/settings')
export const saveSettings = (body: Schema['SettingsIn']) =>
  request<Schema['SettingsOut']>('/api/settings', body, TIMEOUT_MS, undefined, 'PUT')
export const getExport = (format: ExportFormat) =>
  request(`/api/export?format=${format}`, undefined, 60_000, (res) => res.blob())
type StopBody = Omit<Schema['StopIn'], 'recovered'> & { recovered?: boolean }
export const stopTask = (id: string, body: StopBody) =>
  request<TaskOut>(`/api/tasks/${id}/stop`, body)
export const resumeTask = (id: string) => request<TaskOut>(`/api/tasks/${id}/resume`, {})
export const requestStop = (id: string) => request<TaskOut>(`/api/tasks/${id}/request-stop`, {})
export const keepGoing = (id: string, answers_recovery: boolean) =>
  request<TaskOut>(`/api/tasks/${id}/keep-going`, { answers_recovery })
export const getRecovery = () => request<Recovery | null>('/api/tasks/recovery')
export const postOutcome = (task_id: string, text: string) =>
  request<Schema['OutcomeResponse']>('/api/chat/outcome', { task_id, text }, CHAT_TIMEOUT_MS)
