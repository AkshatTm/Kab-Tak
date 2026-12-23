import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { CARD, CATEGORIES, PART_TYPES, fakeBackend } from '../testApi'
import TaskCard from './TaskCard'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const REVEAL = {
  category: 'DSA',
  point_min: 140.4,
  low_min: 120,
  high_min: 170,
  done_count: 7,
  model_level: 'A',
  recent: [{ task_id: 'r1', title: 'Two graph problems', estimate_min: 40, active_min: 56 }],
}

function save(reveal: typeof REVEAL | null) {
  fakeBackend({ 'POST /api/tasks': () => Response.json({ id: 't1', reveal }, { status: 201 }) })
  render(
    <TaskCard
      card={{ ...CARD, estimate_min: 60 }}
      parseJson={null}
      categories={CATEGORIES}
      partTypes={PART_TYPES}
      onSaved={() => {}}
    />,
  )
}

const submit = () => fireEvent.submit(screen.getByRole('form', { name: 'Task card' }))

it('shows nothing about the model before the guess is saved', () => {
  save(REVEAL)
  expect(screen.queryByText(/likely/i)).not.toBeInTheDocument()
})

it('reveals the likely time, its range, how it was computed and the last similar tasks', async () => {
  save(REVEAL)
  submit()
  expect(await screen.findByText('Likely 2 h 20 min (2 h – 2 h 50 min)')).toBeInTheDocument()
  expect(screen.getByText(/your guess × 2\.3/i)).toHaveTextContent('7 finished DSA tasks')
  expect(screen.getByRole('rowheader', { name: 'Two graph problems' })).toBeInTheDocument()
})

it('stays a plain confirmation while still learning', async () => {
  save(null)
  submit()
  expect(await screen.findByText(/^Saved/)).toBeInTheDocument()
  expect(screen.queryByText(/likely/i)).not.toBeInTheDocument()
})

it('says so when the pace on parts went into the estimate', async () => {
  save({ ...REVEAL, model_level: 'C' })
  submit()
  expect(
    await screen.findByText('Based on your past guesses in DSA and your pace on parts like these.'),
  ).toBeInTheDocument()
  expect(screen.queryByText(/your guess ×/i)).not.toBeInTheDocument()
})
