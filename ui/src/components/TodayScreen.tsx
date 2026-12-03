import { useQuery } from '@tanstack/react-query'
import { getCategories, getToday, type TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { elapsedMin, formatActual, formatRatio, useNow } from '../timer/time'

const STATUS: Record<string, string> = {
  draft: 'Needs a guess',
  ready: 'Not started',
  running: 'Running',
  paused: 'Paused',
  done: 'Done',
  partly: 'Partly',
  stuck: 'Stuck',
}

function Row({ task, category, now }: { task: TaskOut; category: string; now: number }) {
  const actual = task.started_at ? elapsedMin(task, now) : null
  return (
    <tr className="border-t border-line">
      <th scope="row" className="py-2 pr-2 text-left font-normal break-words">
        {task.title}
      </th>
      <td className="pr-3 text-dim max-sm:hidden">{category}</td>
      <td className="pr-2 text-right whitespace-nowrap">
        {task.estimate_min == null ? '–' : formatMinutes(task.estimate_min)}
      </td>
      <td className="pr-2 text-right whitespace-nowrap">
        {actual == null ? '–' : formatActual(actual)}
      </td>
      <td className="pr-2 text-right">
        {actual == null ? '–' : formatRatio(actual, task.estimate_min)}
      </td>
      <td className="text-dim whitespace-nowrap">{STATUS[task.outcome ?? task.status]}</td>
    </tr>
  )
}

export default function TodayScreen() {
  const tasks = useQuery({ queryKey: ['tasks', 'today'], queryFn: getToday })
  const categories = useQuery({ queryKey: ['categories'], queryFn: getCategories })
  const now = useNow()

  let body
  if (tasks.isError) {
    body = (
      <p role="alert" className="text-error">
        Couldn't load today's tasks.{' '}
        <button type="button" className="btn text-sm text-ink" onClick={() => void tasks.refetch()}>
          Try again
        </button>
      </p>
    )
  } else if (!tasks.data) {
    body = <p className="text-dim">Loading…</p>
  } else if (!tasks.data.length) {
    body = <p className="text-dim">Nothing logged today. Add a task in Chat.</p>
  } else {
    body = (
      <table className="w-full">
        <caption className="sr-only">Today's tasks: your guess against the time it took</caption>
        <thead className="text-sm text-dim">
          <tr>
            <th scope="col" className="py-1 pr-3 text-left font-normal">Task</th>
            <th scope="col" className="pr-3 text-left font-normal max-sm:hidden">Category</th>
            <th scope="col" className="pr-3 text-right font-normal">Guess</th>
            <th scope="col" className="pr-3 text-right font-normal">Actual</th>
            <th scope="col" className="pr-3 text-right font-normal">Ratio</th>
            <th scope="col" className="text-left font-normal">Outcome</th>
          </tr>
        </thead>
        <tbody>
          {tasks.data.map((task) => (
            <Row
              key={task.id}
              task={task}
              category={categories.data?.find((c) => c.id === task.category_id)?.name ?? '–'}
              now={now}
            />
          ))}
        </tbody>
      </table>
    )
  }

  return (
    <div className="min-h-0 flex-1 overflow-auto px-4 max-sm:px-2">
      <div className="mx-auto max-w-3xl py-3">{body}</div>
    </div>
  )
}
