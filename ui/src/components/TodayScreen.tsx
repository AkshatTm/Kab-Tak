import { Button } from '@astryxdesign/core/Button'
import { useQuery } from '@tanstack/react-query'
import { getCategories, getToday, type TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { elapsedMin, formatActual, formatRatio, useNow } from '../timer/time'
import DataTable, { type Column } from './DataTable'

const STATUS: Record<string, string> = {
  draft: 'Needs a guess',
  ready: 'Not started',
  running: 'Running',
  paused: 'Paused',
  done: 'Done',
  partly: 'Partly',
  stuck: 'Stuck',
}

const COLUMNS: Column[] = [
  { key: 'title', header: 'Task' },
  { key: 'category', header: 'Category', width: 140 },
  { key: 'guess', header: 'Guess', width: 96, end: true },
  { key: 'actual', header: 'Actual', width: 96, end: true },
  { key: 'ratio', header: 'Ratio', width: 72, end: true },
  { key: 'outcome', header: 'Outcome', width: 112 },
]

function row(task: TaskOut, category: string, now: number) {
  const logged = task.started_at !== null || task.active_min !== null
  const actual = logged ? elapsedMin(task, now) : null
  return {
    id: task.id,
    title: task.title,
    category,
    guess: task.estimate_min == null ? '–' : formatMinutes(task.estimate_min),
    actual: actual == null ? '–' : formatActual(actual),
    ratio: actual == null ? '–' : formatRatio(actual, task.estimate_min),
    outcome: STATUS[task.outcome ?? task.status],
  }
}

export default function TodayScreen() {
  const tasks = useQuery({ queryKey: ['tasks', 'today'], queryFn: getToday })
  const categories = useQuery({ queryKey: ['categories'], queryFn: getCategories })
  const now = useNow()

  let body
  if (tasks.isError) {
    body = (
      <p role="alert" className="problem">
        Couldn't load today's tasks.{' '}
        <Button label="Try again" size="sm" onClick={() => void tasks.refetch()} />
      </p>
    )
  } else if (!tasks.data) {
    body = <p className="dim">Loading…</p>
  } else if (!tasks.data.length) {
    body = <p className="dim">Nothing logged today. Add a task in Chat.</p>
  } else {
    body = (
      <DataTable
        label="Today's tasks: your guess against the time it took"
        columns={COLUMNS}
        rows={tasks.data.map((task) =>
          row(task, categories.data?.find((c) => c.id === task.category_id)?.name ?? '–', now),
        )}
      />
    )
  }

  return (
    <div className="scroll">
      <div className="column">{body}</div>
    </div>
  )
}
