import { useQuery } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { getCurrent } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { notify } from '../desktop'
import { isOver, useNow } from '../timer/time'
import OutcomePrompt from './OutcomePrompt'

const TITLE = 'Still on it?'

type Answer = { taskId: string; outcome: 'done' | 'stuck'; at: string }

export default function OverrunPrompt({ hidden }: { hidden?: boolean }) {
  const task = useQuery({ queryKey: ['tasks', 'current'], queryFn: getCurrent }).data
  const now = useNow()
  const [kept, setKept] = useState<string[]>([])
  const [answer, setAnswer] = useState<Answer | null>(null)
  const notified = useRef(new Set<string>())
  if (hidden && answer) setAnswer(null)

  const due = !hidden && task && !kept.includes(task.id) && isOver(task, now) ? task : null
  const message = due
    ? `“${due.title}” has reached your guess of ${formatMinutes(due.estimate_min!)}.`
    : ''

  useEffect(() => {
    if (!due || notified.current.has(due.id)) return
    notified.current.add(due.id)
    void notify(TITLE, message)
  }, [due, message])

  const choose = (outcome: Answer['outcome']) =>
    setAnswer({ taskId: due!.id, outcome, at: new Date().toISOString() })

  return (
    <>
      <p role="status" className="sr-only">
        {message && `${TITLE} ${message}`}
      </p>
      {due && (
        <div role="group" aria-label={TITLE} className="border-b border-line bg-surface px-4 py-2">
          {answer?.taskId === due.id ? (
            <OutcomePrompt
              task={due}
              preset={answer.outcome}
              stopAt={answer.at}
              autoFocus
              onDone={() => setAnswer(null)}
              onCancel={() => setAnswer(null)}
            />
          ) : (
            <div className="flex flex-wrap items-center gap-2">
              <p className="min-w-48 flex-1">
                <strong>{TITLE}</strong> {message}
              </p>
              <button type="button" className="btn" onClick={() => setKept([...kept, due.id])}>
                Keep going
              </button>
              <button type="button" className="btn" onClick={() => choose('done')}>
                Done
              </button>
              <button type="button" className="btn" onClick={() => choose('stuck')}>
                Stuck
              </button>
            </div>
          )}
        </div>
      )}
    </>
  )
}
