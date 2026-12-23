import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { defineConfig } from '@playwright/test'

// A throwaway database, never the user's real one. Set once: workers re-read this file.
process.env.E2E_DB ??= join(mkdtempSync(join(tmpdir(), 'kabtak-e2e-')), 'e2e.db')

const API_PORT = 8766 // not the dev port, so a running dev backend is never used
const TOKEN = 'e2e-token'

export default defineConfig({
  testDir: './e2e',
  workers: 1,
  reporter: [['list'], ['html', { open: 'never' }]],
  use: {
    baseURL: 'http://localhost:5173',
    viewport: { width: 1100, height: 700 },
    trace: 'retain-on-failure',
  },
  webServer: [
    {
      command: `cargo run -p kabtak-backend --bin kabtak-dev -- --port ${API_PORT}`,
      cwd: '..',
      timeout: 600_000,
      url: `http://127.0.0.1:${API_PORT}/api/health`, // 401 without the token still means "up"
      reuseExistingServer: false,
      env: {
        KABTAK_TOKEN: TOKEN,
        KABTAK_DB_URL: `sqlite:///${process.env.E2E_DB.replaceAll('\\', '/')}`,
        KABTAK_LLM_FAKE: '1',
      },
    },
    {
      command: 'npm run dev',
      url: 'http://localhost:5173',
      reuseExistingServer: false,
      env: { VITE_API_BASE: `http://127.0.0.1:${API_PORT}`, VITE_API_TOKEN: TOKEN },
    },
  ],
})
