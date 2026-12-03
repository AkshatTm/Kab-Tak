import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { getCurrent, keepGoing, type TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { elapsedMin, formatActual, formatClock, useNow } from '../timer/time'
import OutcomePrompt from './OutcomePrompt'

function Banner({ task }: { task: TaskOut }) {
  const now = useNow()
  const running = task.status === 'running'
  const asked = task.stop_requested_at
  const [finishing, setFinishing] = useState(false)
  const queryClient = useQueryClient()
  if (finishing && !asked) setFinishing(false)

  async function close(failed: boolean) {
    setFinishing(false)
    if (failed) return
    await keepGoing(task.id, false).catch(() => {})
    void queryClient.invalidateQueries({ queryKey: ['tasks'] })
  }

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
      {asked && (
        <div className="grid basis-full gap-2 py-1">
          <p className="flex flex-wrap items-center gap-3">
            <span>You asked to stop at {formatClock(asked, now)}.</span>
            {!finishing && (
              <button type="button" className="btn py-1" onClick={() => setFinishing(true)}>
                Finish stopping
              </button>
            )}
          </p>
          {finishing && (
            <OutcomePrompt
              task={task}
              preset={null}
              stopAt={asked}
              autoFocus
              onDone={() => setFinishing(false)}
              onCancel={(failed) => void close(failed)}
            />
          )}
        </div>
      )}
    </section>
  )
}

export default function RunningBanner() {
  const { data } = useQuery({
    queryKey: ['tasks', 'current'],
    queryFn: getCurrent,
    refetchInterval: 2000,
    refetchIntervalInBackground: true,
  })
  return data ? <Banner key={data.id} task={data} /> : null
}
