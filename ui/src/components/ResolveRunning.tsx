import { Button } from '@astryxdesign/core/Button'
import { Card } from '@astryxdesign/core/Card'
import { HStack } from '@astryxdesign/core/HStack'
import { VStack } from '@astryxdesign/core/VStack'
import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { ApiError, pauseTask, startTask, type TaskOut } from '../api/client'
import OutcomePrompt from './OutcomePrompt'
import { useFocusOnMount } from './useFocusOnMount'

type Props = {
  task: TaskOut // the one to start
  running: TaskOut // the one in the way
  stopAt: string // when "start" was typed
  autoFocus?: boolean
  onDone: (message: string) => void
  onCancel: () => void
}

/** D6: only one task runs, so ask what happens to the other one. */
export default function ResolveRunning(props: Props) {
  const { task, running, stopAt, autoFocus, onDone, onCancel } = props
  const [stopping, setStopping] = useState(false)
  const [freed, setFreed] = useState<'Paused' | 'Stopped' | null>(null)
  const [waiting, setWaiting] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const busy = useRef(false)
  const alreadyFree = useRef(false)
  const queryClient = useQueryClient()
  const first = useRef<HTMLButtonElement>(null)

  useFocusOnMount(first, autoFocus || freed !== null)

  // a disabled button drops focus: give it back so Enter and Escape keep working
  useEffect(() => {
    if (problem && !waiting && document.activeElement === document.body) first.current?.focus()
  }, [problem, waiting])

  async function run(call: () => Promise<unknown>): Promise<boolean> {
    setProblem(null)
    try {
      await call()
      return true
    } catch (error) {
      setProblem(`That didn't work: ${(error as Error).message}.`)
      return false
    } finally {
      void queryClient.invalidateQueries({ queryKey: ['tasks'] })
    }
  }

  async function startNext(how: 'Paused' | 'Stopped') {
    setFreed(how) // from here a retry only starts
    if (await run(() => startTask(task.id))) {
      const freedBy = alreadyFree.current ? '' : `${how} “${running.title}”. `
      onDone(`${freedBy}Started: ${task.title}`)
    }
  }

  async function once(work: () => Promise<void>) {
    if (busy.current) return
    busy.current = true
    setWaiting(true)
    await work()
    busy.current = false
    setWaiting(false)
  }

  const pauseAndStart = () =>
    once(async () => {
      const pause = () =>
        pauseTask(running.id).catch((error: unknown) => {
          // 409: it is not running any more, so an earlier try got through
          if (!(error instanceof ApiError && error.status === 409)) throw error
          alreadyFree.current = error.message.includes('stopped')
        })
      if (await run(pause)) await startNext('Paused')
    })

  if (stopping && !freed) {
    return (
      <OutcomePrompt
        task={running}
        preset={null}
        stopAt={stopAt}
        autoFocus
        onDone={() => void once(() => startNext('Stopped'))}
        onCancel={() => setStopping(false)}
      />
    )
  }

  return (
    <Card padding={3}>
      <VStack
        gap={2}
        role="group"
        aria-label={`Start ${task.title}`}
        onKeyDown={(e) => {
          if (e.key !== 'Escape' || busy.current) return
          if (freed) onDone(`${freed} “${running.title}”. “${task.title}” was not started.`)
          else onCancel()
        }}
      >
        <HStack gap={2} wrap="wrap">
          {freed ? (
            <Button
              ref={first}
              label={`Start “${task.title}”`}
              isDisabled={waiting}
              onClick={() => void once(() => startNext(freed))}
            />
          ) : (
            <>
              <Button
                ref={first}
                label="Pause it and start"
                variant="primary"
                isDisabled={waiting}
                onClick={() => void pauseAndStart()}
              />
              <Button label="Stop it first" isDisabled={waiting} onClick={() => setStopping(true)} />
            </>
          )}
        </HStack>
        {problem && (
          <p role="alert" className="problem">
            {problem}
          </p>
        )}
        <p className="dim">Esc leaves things as they are.</p>
      </VStack>
    </Card>
  )
}
