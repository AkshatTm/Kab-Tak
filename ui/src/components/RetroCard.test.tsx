import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { CATEGORIES, PART_TYPES, fakeBackend, taskOut } from '../testApi'
import { renderWithClient } from '../testRender'
import RetroCard from './RetroCard'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const card = {
  title: 'CN unit 1',
  raw_text: 'I did CN unit 1 for 40 min',
  category_id: 'cat-dsa',
  estimate_min: null,
  active_min: 40 as number | null,
  outcome: 'done' as const,
  parts: [{ part_type_id: 'pt-practice', planned_qty: 2 }],
}

function show(active_min: number | null = 40) {
  const api = fakeBackend({
    'POST /api/tasks/retro': () => Response.json(taskOut(), { status: 201 }),
  })
  const onSaved = vi.fn()
  renderWithClient(
    <RetroCard
      card={{ ...card, active_min }}
      categories={CATEGORIES}
      partTypes={PART_TYPES}
      onSaved={onSaved}
    />,
  )
  return { api, onSaved }
}

const save = () => screen.getByRole('button', { name: /save to history/i })

it('saves what the card shows', async () => {
  const { api, onSaved } = show()
  expect(screen.getByText(/2 problems · Practice problems/)).toBeInTheDocument()
  fireEvent.click(screen.getByRole('checkbox', { name: /finished/i }))
  fireEvent.click(save())
  await waitFor(() => expect(onSaved).toHaveBeenCalledWith('Logged “CN unit 1”: 40 min.'))
  expect(api.posts('POST /api/tasks/retro')[0].body).toEqual({
    ...card,
    outcome: 'partly',
    client_key: expect.any(String),
  })
})

it('cannot be saved without the time it took', () => {
  show(null)
  expect(save()).toHaveAttribute('aria-disabled', 'true')
  fireEvent.change(screen.getByRole('textbox', { name: /minutes it took/i }), {
    target: { value: '25' },
  })
  expect(save()).not.toHaveAttribute('aria-disabled', 'true')
})
