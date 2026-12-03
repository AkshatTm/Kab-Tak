import { useQuery } from '@tanstack/react-query'
import { getCalibration, type CategoryProgress } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { formatActual, formatRatio, useNow } from '../timer/time'

const shortDate = (iso: string) =>
  new Date(iso).toLocaleDateString([], { day: 'numeric', month: 'short' })

type Props = { category: CategoryProgress; minDone: number; from: string | null }

function Category({ category, minDone, from }: Props) {
  const { name, done_count: done, mode, recent } = category
  const learning = mode === 'observation'
  const progress = `Learning ${name} (${Math.min(done, minDone)}/${minDone})`
  const wait = done >= minDone && from ? ` · from ${from}` : ''
  return (
    <section aria-label={name} className="grid gap-1.5 border-t border-line py-3">
      <h2 className="font-semibold">
        {learning ? progress + wait : `${name} · ${done} finished tasks`}
      </h2>
      {learning && (
        <progress
          aria-label={`Finished ${name} tasks`}
          className="meter"
          max={minDone}
          value={Math.min(done, minDone)}
        />
      )}
      {recent.length > 0 && (
        <table className="w-full">
          <caption className="sr-only">Latest finished {name} tasks</caption>
          <thead className="text-sm text-dim">
            <tr>
              <th scope="col" className="py-1 pr-3 text-left font-normal">Task</th>
              <th scope="col" className="pr-2 sm:w-24 text-right font-normal">Guess</th>
              <th scope="col" className="pr-2 sm:w-24 text-right font-normal">Actual</th>
              <th scope="col" className="text-right sm:w-16 font-normal">Ratio</th>
            </tr>
          </thead>
          <tbody>
            {recent.map((task) => (
              <tr key={task.task_id} className="border-t border-line">
                <th scope="row" className="py-1 pr-2 text-left font-normal break-words">
                  {task.title}
                </th>
                <td className="pr-2 text-right whitespace-nowrap">
                  {formatMinutes(task.estimate_min)}
                </td>
                <td className="pr-2 text-right whitespace-nowrap">
                  {formatActual(task.active_min)}
                </td>
                <td className="text-right">{formatRatio(task.active_min, task.estimate_min)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  )
}

export default function InsightsScreen() {
  const { data, isError, refetch } = useQuery({
    queryKey: ['tasks', 'calibration'],
    queryFn: getCalibration,
  })
  const now = useNow()

  let body
  if (isError) {
    body = (
      <p role="alert" className="text-error">
        Couldn't load your insights.{' '}
        <button type="button" className="btn text-sm text-ink" onClick={() => void refetch()}>
          Try again
        </button>
      </p>
    )
  } else if (!data) {
    body = <p className="text-dim">Loading…</p>
  } else {
    const from = Date.parse(data.observing_until) > now ? shortDate(data.observing_until) : null
    body = (
      <>
        <p className="pb-3 text-dim">
          For now this shows your guess against the time it took. A category needs {data.min_done}{' '}
          finished tasks
          {from ? `, and ${from} is the earliest it can predict.` : ' before it can predict.'}
        </p>
        {data.categories.map((category) => (
          <Category
            key={category.category_id}
            category={category}
            minDone={data.min_done}
            from={from}
          />
        ))}
      </>
    )
  }

  return (
    <div className="min-h-0 flex-1 overflow-auto px-4 max-sm:px-2">
      <div className="mx-auto max-w-3xl py-3">{body}</div>
    </div>
  )
}
