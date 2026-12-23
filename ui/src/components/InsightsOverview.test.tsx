import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { fakeBackend, insightsOut } from '../testApi'
import { renderWithClient } from '../testRender'
import InsightsOverview from './InsightsOverview'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const show = (over: Record<string, unknown> = {}) => {
  fakeBackend({ 'GET /api/insights': () => Response.json(insightsOut(over)) })
  renderWithClient(<InsightsOverview />)
}
const cells = (name: string) =>
  within(screen.getByRole('table', { name }))
    .getAllByRole('row')
    .slice(1)
    .map((row) => Array.from(row.querySelectorAll('th, td'), (cell) => cell.textContent))

const model = { count: 5, coverage: 0.6, gut_error: Math.log(2), model_error: 0, improvement: 1 }

it('says there is nothing to show yet', async () => {
  show()
  expect(await screen.findByText(/No finished, guessed tasks/)).toBeInTheDocument()
  expect(screen.getByText(/once a category starts predicting/)).toBeInTheDocument()
  expect(screen.queryByRole('table')).not.toBeInTheDocument()
})

it('gives coverage and model against guess as figures', async () => {
  show({ model })
  expect(await screen.findByText('60%')).toBeInTheDocument()
  expect(screen.getByText('100% closer')).toBeInTheDocument()
  expect(screen.getByText(/Over 5 predicted tasks/)).toBeInTheDocument()
})

it('says when the model was further off than the guess', async () => {
  show({ model: { ...model, improvement: -0.25 } })
  expect(await screen.findByText('25% further off')).toBeInTheDocument()
})

it('has a table behind each chart', async () => {
  show({
    categories: [{ category_id: 'c', name: 'DSA', count: 6, median_r: Math.log(1.4) }],
    trend: [
      { at: '2026-03-01T12:00:00Z', error: Math.log(2) },
      { at: '2026-03-02T12:00:00Z', error: 0 },
    ],
  })
  expect(await screen.findByRole('table', { name: 'Bias by category' })).toBeInTheDocument()
  expect(cells('Bias by category')).toEqual([['DSA', '1.4×', '6']])
  expect(cells('Gut error over time').map((row) => row[1])).toEqual(['2.0×', '1.0×'])
})

it('asks the backend for the chosen range', async () => {
  show()
  await screen.findByText(/No finished, guessed tasks/)
  fireEvent.click(screen.getByRole('radio', { name: '7 days' }))
  await waitFor(() =>
    expect(vi.mocked(fetch).mock.calls.some(([url]) => String(url).endsWith('range=7d'))).toBe(true),
  )
})

it('offers a retry when it cannot load', async () => {
  fakeBackend({ 'GET /api/insights': () => new Response('x', { status: 500 }) })
  renderWithClient(<InsightsOverview />)
  expect(await screen.findByRole('alert')).toHaveTextContent("Couldn't load your trends.")
})
