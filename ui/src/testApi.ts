// A fake backend for component tests: records requests, answers by "METHOD /path".
import { vi } from 'vitest'

export const CATEGORIES = [{ id: 'cat-dsa', name: 'DSA', parent_id: null }]
export const PART_TYPES = [
  { id: 'pt-practice', key: 'practice_problem', unit: 'problems', label: 'Practice problems' },
  { id: 'pt-other', key: 'other', unit: 'items', label: 'Other' },
]
export const CARD = {
  title: 'Graph problems',
  raw_text: '2 graph problems',
  category_id: 'cat-dsa',
  estimate_min: null,
  tentative: false,
  familiarity: null,
  source: 'chat' as const,
  parts: [{ part_type_id: 'pt-practice', planned_qty: 2 }],
}

export type Sent = { route: string; body: unknown; token: string | null }

/** A CategoryProgressOut as the backend sends it. */
export const progressOut = (over: Record<string, unknown> = {}) => ({
  category_id: 'cat-dsa',
  name: 'DSA',
  done_count: 0,
  mode: 'observation',
  multiplier: null,
  recent: [],
  rates: null,
  ...over,
})

export const calibrationOut = (over: Record<string, unknown> = {}) => ({
  min_done: 5,
  observing_until: '2999-03-08T12:00:00Z',
  categories: [progressOut()],
  ...over,
})

export const insightsOut = (over: Record<string, unknown> = {}) => ({
  range: 'all',
  window: 10,
  categories: [],
  trend: [],
  model: { count: 0, coverage: null, gut_error: null, model_error: null, improvement: null },
  ...over,
})

export const settingsOut = (over: Record<string, unknown> = {}) => ({
  idle_after_min: 10,
  keys: { groq: true, cerebras: false, gemini: false },
  ...over,
})

export function fakeBackend(routes: Record<string, () => Response | Promise<Response>> = {}) {
  const all: Record<string, () => Response | Promise<Response>> = {
    'GET /api/health': () => Response.json({ status: 'ok', version: '0.1.0', db: 'ok' }),
    'GET /api/categories': () => Response.json(CATEGORIES),
    'GET /api/part-types': () => Response.json(PART_TYPES),
    'GET /api/tasks': () => Response.json([]),
    'GET /api/tasks/current': () => Response.json(null),
    'GET /api/tasks/recovery': () => Response.json(null),
    'GET /api/calibration': () => Response.json(calibrationOut()),
    'GET /api/insights': () => Response.json(insightsOut()),
    'GET /api/settings': () => Response.json(settingsOut()),
    'POST /api/tasks': () => Response.json({ id: 't1' }, { status: 201 }),
    'POST /api/corrections': () => Response.json({ id: 'c1' }, { status: 201 }),
    ...routes,
  }
  const sent: Sent[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      const route = `${init?.method ?? 'GET'} ${new URL(url).pathname}`
      sent.push({
        route,
        body: init?.body ? JSON.parse(init.body as string) : undefined,
        token: new Headers(init?.headers).get('X-KabTak-Token'),
      })
      const answer = all[route]
      return answer ? answer() : new Response('no such route', { status: 404 })
    }),
  )
  return { sent, posts: (route: string) => sent.filter((s) => s.route === route) }
}

/** A TaskOut as the backend sends it. */
export const taskOut = (over: Record<string, unknown> = {}) => ({
  id: 't1',
  title: 'Graph problems',
  raw_text: null,
  category_id: 'cat-dsa',
  estimate_min: 40,
  status: 'running',
  outcome: null,
  tentative: false,
  familiarity: null,
  source: 'chat',
  created_at: '2026-01-01T12:00:00Z',
  started_at: '2026-01-01T12:00:00Z',
  stopped_at: null,
  active_min: null,
  wall_min: null,
  open_session_start: '2026-01-01T12:00:00Z',
  closed_min: 0,
  stop_requested_at: null,
  parts: [
    { id: 'p1', part_type_id: 'pt-practice', planned_qty: 2, completed_qty: null, order: 0 },
  ],
  ...over,
})
