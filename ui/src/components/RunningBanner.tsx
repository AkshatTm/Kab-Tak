import { Button } from '@astryxdesign/core/Button'
import { HStack } from '@astryxdesign/core/HStack'
import { Text } from '@astryxdesign/core/Text'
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
    <section aria-label="Current task" className="strip">
      <HStack gap={3} vAlign="center" wrap="wrap">
        <Text color={running ? 'accent' : 'secondary'}>{running ? 'Running' : 'Paused'}</Text>
        <strong className="grow clip">{task.title}</strong>
        <span className="figure">{formatActual(elapsedMin(task, now))}</span>
        {task.estimate_min != null && (
          <Text color="secondary">guess {formatMinutes(task.estimate_min)}</Text>
        )}
      </HStack>
      {asked && (
        <>
          <HStack gap={3} vAlign="center" wrap="wrap">
            <span>You asked to stop at {formatClock(asked, now)}.</span>
            {!finishing && (
              <Button label="Finish stopping" size="sm" onClick={() => setFinishing(true)} />
            )}
          </HStack>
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
        </>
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
