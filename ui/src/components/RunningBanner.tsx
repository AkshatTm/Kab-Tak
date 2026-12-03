import { useQuery } from '@tanstack/react-query'
import { getCurrent, type TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { elapsedMin, formatActual, useNow } from '../timer/time'

function Banner({ task }: { task: TaskOut }) {
  const now = useNow()
  const running = task.status === 'running'
  return (
    // no live region: a ticking time must not be read out
    <section
      aria-label="Current task"
      className="flex flex-wrap items-baseline gap-x-3 border-b border-line bg-surface px-4 py-1.5"
    >
      <span className={running ? 'text-accent' : 'text-dim'}>{running ? 'Running' : 'Paused'}</span>
      <strong className="min-w-48 flex-1 truncate">{task.title}</strong>
      <span className="text-lg font-semibold">{formatActual(elapsedMin(task, now))}</span>
      {task.estimate_min != null && (
        <span className="text-dim">guess {formatMinutes(task.estimate_min)}</span>
      )}
    </section>
  )
}

export default function RunningBanner() {
  const { data } = useQuery({ queryKey: ['tasks', 'current'], queryFn: getCurrent })
  return data ? <Banner task={data} /> : null
}
