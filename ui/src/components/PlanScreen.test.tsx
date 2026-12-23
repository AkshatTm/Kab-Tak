import { cleanup, fireEvent, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { CARD, fakeBackend } from '../testApi'
import { renderWithClient } from '../testRender'
import PlanScreen from './PlanScreen'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

const result = (over: Record<string, unknown> = {}) => ({
  median_min: 95.2,
  p80_min: 130,
  p_fit: 0.45,
  buffer_min: 5,
  face_value: [],
  drop: [],
  after: null,
  ...over,
})
const backend = (over: Record<string, unknown> = {}) =>
  fakeBackend({ 'POST /api/plan/check': () => Response.json(result(over)) })
const fill = (label: string, value: string) =>
  fireEvent.change(screen.getByRole('textbox', { name: label }), { target: { value } })
const button = (name: string) => screen.getByRole('button', { name })
const cards = [
  { ...CARD, title: 'Graphs', estimate_min: 40 },
  { ...CARD, title: 'Notes', estimate_min: null },
  { ...CARD, title: 'Forms', estimate_min: null, tentative: true },
]

it('asks for every guess and the time available before checking', () => {
  backend()
  renderWithClient(<PlanScreen cards={cards} />)
  expect(button('Check plan')).toHaveAttribute('aria-disabled', 'true')
  fill('Hours available', '2')
  expect(screen.getByText('Add your guess for every task.')).toBeInTheDocument()
  fill('Guess for task 2 (minutes)', '25')
  expect(button('Check plan')).not.toHaveAttribute('aria-disabled', 'true')
})

it('sends the guesses without tentative tasks and shows the totals', async () => {
  const { posts } = backend({
    face_value: [1],
    drop: [1],
    after: { median_min: 40, p80_min: 40, p_fit: 1 },
  })
  renderWithClient(<PlanScreen cards={cards} />)
  fill('Guess for task 2 (minutes)', '25')
  fill('Hours available', '1.5')
  fireEvent.click(button('Check plan'))

  expect(await screen.findByText('Chance it fits in 1 h 30 min: 45%')).toBeInTheDocument()
  expect(screen.getByText(/Typical total 1 h 35 min/)).toHaveTextContent('under 2 h 10 min')
  expect(screen.getByText(/leaving out/)).toHaveTextContent('Notes')
  expect(screen.getByText(/leaving out/)).toHaveTextContent('100%')
  expect(screen.getByText(/at your own guess/)).toHaveTextContent('Notes')
  expect(screen.getByText(/switching between tasks/)).toHaveTextContent('5 min')
  expect(posts('POST /api/plan/check')[0].body).toEqual({
    available_min: 90,
    tasks: [40, 25].map((estimate_min) => ({
      estimate_min,
      category_id: 'cat-dsa',
      tentative: false,
      low_priority: false,
    })),
  })

  fill('Guess for task 1 (minutes)', '50')
  expect(screen.queryByText(/Chance it fits/)).not.toBeInTheDocument()
})

it('adds and removes tasks by hand', () => {
  backend()
  renderWithClient(<PlanScreen cards={[]} />)
  fireEvent.click(button('Add task'))
  expect(screen.getByRole('textbox', { name: 'Title of task 2' })).toBeInTheDocument()
  fireEvent.click(button('Remove task 2'))
  expect(screen.queryByRole('textbox', { name: 'Title of task 2' })).not.toBeInTheDocument()
})

it('keeps the list and says so when the check fails', async () => {
  fakeBackend({
    'POST /api/plan/check': () => Response.json({ detail: 'boom' }, { status: 500 }),
  })
  renderWithClient(<PlanScreen cards={[cards[0]]} />)
  fill('Hours available', '1')
  fireEvent.click(button('Check plan'))
  expect(await screen.findByRole('alert')).toHaveTextContent('boom')
  expect(screen.getByRole('textbox', { name: 'Title of task 1' })).toHaveValue('Graphs')
})
