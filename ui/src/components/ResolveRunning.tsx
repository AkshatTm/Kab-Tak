import { useQueryClient } from '@tanstack/react-query'
import { useRef, useState } from 'react'
import { pauseTask, startTask, type TaskOut } from '../api/client'
import OutcomePrompt from './OutcomePrompt'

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
  const queryClient = useQueryClient()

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
      onDone(`${how} “${running.title}”. Started: ${task.title}`)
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
      if (await run(() => pauseTask(running.id))) await startNext('Paused')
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
    <div
      role="group"
      aria-label={`Start ${task.title}`}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !busy.current) onCancel()
      }}
      className="grid gap-2 rounded-lg border border-line bg-surface p-3"
    >
      <div className="flex flex-wrap gap-2">
        {freed ? (
          <button
            type="button"
            className="btn"
            autoFocus
            disabled={waiting}
            onClick={() => void once(() => startNext(freed))}
          >
            Start “{task.title}”
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn btn-primary"
              autoFocus={autoFocus}
              disabled={waiting}
              onClick={() => void pauseAndStart()}
            >
              Pause it and start
            </button>
            <button type="button" className="btn" disabled={waiting} onClick={() => setStopping(true)}>
              Stop it first
            </button>
          </>
        )}
      </div>
      {problem && (
        <p role="alert" className="text-error">
          {problem}
        </p>
      )}
      <p className="text-sm text-dim">Esc leaves things as they are.</p>
    </div>
  )
}
