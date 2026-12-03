import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { getCurrent, pauseTask, requestStop, resumeTask, type TaskOut } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { showMain } from '../desktop'
import { elapsedMin, formatActual, useNow } from '../timer/time'

function Timer({ task }: { task: TaskOut }) {
  const now = useNow()
  const queryClient = useQueryClient()
  const act = useMutation({
    mutationFn: async (action: 'pause' | 'resume' | 'stop') => {
      if (action === 'pause') await pauseTask(task.id)
      else if (action === 'resume') await resumeTask(task.id)
      else {
        await requestStop(task.id)
        await showMain()
      }
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: ['tasks'] }),
  })

  const running = task.status === 'running'
  const guess = task.estimate_min
  const elapsed = elapsedMin(task, now)
  const over = guess != null && elapsed > guess
  const send = (action: 'pause' | 'resume' | 'stop') => {
    if (!act.isPending) act.mutate(action)
  }

  return (
    <>
      <p className="flex items-baseline gap-2">
        <span className={running ? 'text-accent' : 'text-dim'}>{running ? 'Running' : 'Paused'}</span>
        <strong title={task.title} className="min-w-0 truncate">
          {task.title}
        </strong>
      </p>
      <p className="flex items-baseline gap-2 whitespace-nowrap">
        <span className="text-2xl font-semibold">{formatActual(elapsed)}</span>{' '}
        {guess != null && <span className="text-dim">of {formatMinutes(guess)}</span>}
        {over && <span className="ml-auto text-over">{formatActual(elapsed - guess)} over</span>}
      </p>
      {act.isError ? (
        <p role="alert" className="truncate text-sm text-error" title={act.error.message}>
          That didn't work: {act.error.message}
        </p>
      ) : (
        guess != null && (
          <progress
            aria-label="Time against your guess"
            className={`meter ${over ? 'meter-over' : ''}`}
            max={guess}
            value={Math.min(elapsed, guess)}
          />
        )
      )}
      <div className="flex gap-2">
        <button
          type="button"
          className="btn flex-1 py-1"
          aria-disabled={act.isPending}
          onClick={() => send(running ? 'pause' : 'resume')}
        >
          {running ? 'Pause' : 'Resume'}
        </button>
        <button
          type="button"
          className="btn flex-1 py-1"
          aria-disabled={act.isPending}
          onClick={() => send('stop')}
        >
          Stop
        </button>
      </div>
    </>
  )
}

export default function MiniTimer() {
  const { data, error } = useQuery({
    queryKey: ['tasks', 'current'],
    queryFn: getCurrent,
    refetchInterval: 2000,
  })

  return (
    <main className="flex h-dvh flex-col justify-center-safe gap-2 overflow-y-auto px-3 py-2">
      {error ? (
        <p role="alert" className="text-error">
          Can't reach the backend: {error.message}
        </p>
      ) : data ? (
        <Timer key={data.id} task={data} />
      ) : (
        <p className="text-center text-dim">
          {data === null ? 'Nothing is running.' : 'Connecting…'}
        </p>
      )}
    </main>
  )
}
