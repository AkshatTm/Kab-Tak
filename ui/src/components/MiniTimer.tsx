import { Button } from '@astryxdesign/core/Button'
import { HStack } from '@astryxdesign/core/HStack'
import { ProgressBar } from '@astryxdesign/core/ProgressBar'
import { Text } from '@astryxdesign/core/Text'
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
      <HStack gap={2} vAlign="center">
        <Text color={running ? 'accent' : 'secondary'}>{running ? 'Running' : 'Paused'}</Text>
        <strong className="clip">
          <span title={task.title}>{task.title}</span>
        </strong>
      </HStack>
      <HStack gap={2} vAlign="end">
        <span className="figure">{formatActual(elapsed)}</span>{' '}
        {guess != null && <span className="dim">of {formatMinutes(guess)}</span>}
        {over && <span className="over">{formatActual(elapsed - guess)} over</span>}
      </HStack>
      {act.isError ? (
        <p role="alert" className="problem clip">
          That didn't work: {act.error.message}
        </p>
      ) : (
        guess != null && (
          <ProgressBar
            label="Time against your guess"
            isLabelHidden
            variant={over ? 'warning' : 'accent'}
            max={guess}
            value={Math.min(elapsed, guess)}
          />
        )
      )}
      <HStack gap={2}>
        <Button
          label={running ? 'Pause' : 'Resume'}
          size="sm"
          className="grow-tight"
          aria-disabled={act.isPending}
          onClick={() => send(running ? 'pause' : 'resume')}
        />
        <Button
          label="Stop"
          size="sm"
          className="grow-tight"
          aria-disabled={act.isPending}
          onClick={() => send('stop')}
        />
      </HStack>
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
    <main className="mini">
      {error ? (
        <p role="alert" className="problem">
          Can't reach the backend: {error.message}
        </p>
      ) : data ? (
        <Timer key={data.id} task={data} />
      ) : (
        <p className="dim">{data === null ? 'Nothing is running.' : 'Connecting…'}</p>
      )}
    </main>
  )
}
