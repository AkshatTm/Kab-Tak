import { Button } from '@astryxdesign/core/Button'
import { Dialog, DialogHeader } from '@astryxdesign/core/Dialog'
import { HStack } from '@astryxdesign/core/HStack'
import { VStack } from '@astryxdesign/core/VStack'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { getCurrent, getSettings, pauseTask, resumeTask, type TaskOut } from '../api/client'
import { notify, onIdle, setIdleThreshold } from '../desktop'
import { formatClock, useNow } from '../timer/time'

type Idle = { taskId: string; session: string; since: string }

const applies = (idle: Idle, task: TaskOut | null | undefined) =>
  task?.id === idle.taskId &&
  task.status === 'running' &&
  task.open_session_start === idle.session &&
  !task.stop_requested_at &&
  Date.parse(idle.session) < Date.parse(idle.since)

export default function IdlePrompt({ hidden }: { hidden?: boolean }) {
  const task = useQuery({ queryKey: ['tasks', 'current'], queryFn: getCurrent }).data
  const settings = useQuery({ queryKey: ['settings'], queryFn: getSettings }).data
  const queryClient = useQueryClient()
  const now = useNow()
  const [idle, setIdle] = useState<Idle | null>(null)
  const [working, setWorking] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  if (hidden && idle) setIdle(null)

  useEffect(() => {
    if (settings) void setIdleThreshold(settings.idle_after_min)
  }, [settings])

  useEffect(
    () =>
      onIdle((ms) => {
        void queryClient
          .fetchQuery({ queryKey: ['tasks', 'current'], queryFn: getCurrent, staleTime: 0 })
          .then((found) => {
            if (!found?.open_session_start) return
            const next = {
              taskId: found.id,
              session: found.open_session_start,
              since: new Date(ms).toISOString(),
            }
            if (!applies(next, found)) return
            setProblem(null)
            setIdle((old) => (old && applies(old, found) ? old : next))
          })
          .catch((error: unknown) => console.warn('idle', error))
      }),
    [queryClient],
  )

  const due = !hidden && idle && applies(idle, task) ? idle : null
  const since = due ? formatClock(due.since, now) : ''
  const title = due ? task!.title : ''

  useEffect(() => {
    if (due) void notify('Still timing', `No keyboard or mouse input while timing “${title}”.`)
  }, [due, title])

  async function answer(choice: 'discard' | 'split') {
    setWorking(true)
    try {
      await pauseTask(due!.taskId, { at: due!.since, idle: true })
      if (choice === 'split') await resumeTask(due!.taskId)
      setIdle(null)
    } catch (error) {
      setIdle(null)
      setProblem(`That didn't work: ${(error as Error).message}. Check the bar at the top.`)
    }
    setWorking(false)
    void queryClient.invalidateQueries({ queryKey: ['tasks'] })
  }

  return (
    <>
      {problem && (
        <p role="alert" className="problem strip">
          {problem} <Button label="Dismiss" size="sm" onClick={() => setProblem(null)} />
        </p>
      )}
      {due && (
        <Dialog isOpen purpose="form" padding={4} onOpenChange={(open) => !open && setIdle(null)}>
          <VStack gap={3}>
            <DialogHeader title="Were you away?" />
            <p>
              No keyboard or mouse input since {since}. “{title}” is still being timed.
            </p>
            <p className="dim">
              Discard pauses the timer at {since}. Split drops the time away and carries on from
              now.
            </p>
            <HStack gap={2} wrap="wrap">
              <Button label="Keep it" variant="primary" onClick={() => setIdle(null)} />
              <Button label="Discard" isDisabled={working} onClick={() => void answer('discard')} />
              <Button label="Split" isDisabled={working} onClick={() => void answer('split')} />
            </HStack>
          </VStack>
        </Dialog>
      )}
    </>
  )
}
