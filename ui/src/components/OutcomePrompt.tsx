import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { ApiError, getPartTypes, postOutcome, stopTask, type TaskOut } from '../api/client'

type Outcome = 'done' | 'partly' | 'stuck'
type Props = {
  task: TaskOut
  preset: Outcome | null
  stopAt: string // when the command was typed: choosing an outcome is not work time
  autoFocus?: boolean
  recovered?: boolean
  onDone: (message: string) => void
  onCancel: (failed: boolean) => void // true: the timer's state is unsure
}

const CHOICES: [Outcome, string, string][] = [
  ['done', 'Done', 'D'],
  ['partly', 'Partly', 'P'],
  ['stuck', 'Stuck', 'S'],
]

export default function OutcomePrompt(props: Props) {
  const { task, preset, stopAt, autoFocus, recovered, onDone, onCancel } = props
  const hasParts = task.parts.length > 0
  const [step, setStep] = useState<'choose' | 'text' | 'card'>(
    preset === 'partly' && hasParts ? 'text' : 'choose',
  )
  const [waiting, setWaiting] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const [text, setText] = useState('')
  const [note, setNote] = useState('')
  const [done, setDone] = useState<Record<string, string>>({})
  const busy = useRef(false)
  const asked = useRef(false)
  const first = useRef<HTMLButtonElement>(null)
  const root = useRef<HTMLDivElement>(null)
  const firstQty = useRef<HTMLInputElement>(null)
  const queryClient = useQueryClient()
  const types = useQuery({ queryKey: ['part-types'], queryFn: getPartTypes })

  async function stop(outcome: Outcome, completed: { part_id: string; completed_qty: number }[] = []) {
    if (busy.current) return
    busy.current = true
    setWaiting(true)
    setProblem(null)
    try {
      await stopTask(task.id, {
        outcome,
        at: stopAt,
        completed_parts: completed,
        ...(recovered && { recovered }),
      })
    } catch (error) {
      // 409: it is not running or paused any more, so an earlier try got through
      if (error instanceof ApiError && error.status === 409) {
        onDone(`“${task.title}” was already stopped.`)
        return
      }
      busy.current = false
      setWaiting(false)
      setProblem(`Couldn't stop: ${(error as Error).message}.`)
      return
    } finally {
      // also after a failure: a lost reply may have stopped it already
      void queryClient.invalidateQueries({ queryKey: ['tasks'] })
    }
    onDone(`Stopped “${task.title}”: ${outcome}.`)
  }

  const choose = (outcome: Outcome) => {
    if (outcome === 'partly' && hasParts) setStep('text')
    else void stop(outcome)
  }

  // "stuck" (or "partly" with nothing to count) was typed in chat: the answer is already known
  useEffect(() => {
    if (asked.current) return
    asked.current = true
    if (preset === 'done' || preset === 'stuck' || (preset === 'partly' && !hasParts)) {
      queueMicrotask(() => void stop(preset))
    }
  })

  // a disabled button drops focus: give it back so the keys work for a retry
  useEffect(() => {
    if (problem && document.activeElement === document.body) first.current?.focus()
  }, [problem])

  // the card appears after a wait: only take focus if the user hasn't moved elsewhere
  useEffect(() => {
    const at = document.activeElement
    if (step === 'card' && (at === document.body || root.current?.contains(at))) {
      firstQty.current?.focus()
    }
  }, [step])

  // each step is taller than the last: keep its button on screen
  useEffect(() => {
    root.current?.scrollIntoView?.({ block: 'nearest' })
  }, [step, problem])

  async function read(event: FormEvent) {
    event.preventDefault()
    if (busy.current || !text.trim()) return
    busy.current = true
    setWaiting(true)
    try {
      const answer = await postOutcome(task.id, text.trim())
      setDone(Object.fromEntries(answer.parts.map((p) => [p.part_id, String(p.completed_qty)])))
      setNote(answer.reply)
    } catch {
      setNote("Couldn't read that. Fill in what got done.")
    }
    busy.current = false
    setWaiting(false)
    setStep('card')
  }

  function save(event: FormEvent) {
    event.preventDefault()
    const completed = Object.entries(done)
      .filter(([, qty]) => qty !== '')
      .map(([part_id, qty]) => ({ part_id, completed_qty: Number(qty) }))
    void stop('partly', completed)
  }

  function keys(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (!busy.current) onCancel(problem !== null)
      return
    }
    if (step !== 'choose' || event.ctrlKey || event.metaKey || event.altKey) return
    const choice = CHOICES.find(([, , key]) => key === event.key.toUpperCase())
    if (!choice) return
    event.preventDefault()
    choose(choice[0])
  }

  return (
    <div
      ref={root}
      role="group"
      aria-label={`Outcome of ${task.title}`}
      onKeyDown={keys}
      className="grid gap-2 rounded-lg border border-line bg-surface p-3"
    >
      {step === 'choose' && (
        <div className="flex flex-wrap gap-2">
          {CHOICES.map(([outcome, label, key], i) => (
            <button
              key={outcome}
              ref={i === 0 ? first : undefined}
              type="button"
              className="btn"
              autoFocus={autoFocus && i === 0}
              disabled={waiting}
              aria-keyshortcuts={key}
              onClick={() => choose(outcome)}
            >
              {label} <kbd className="text-sm text-dim">{key}</kbd>
            </button>
          ))}
        </div>
      )}

      {step === 'text' && (
        <form onSubmit={read} className="flex flex-wrap items-end gap-2">
          <label className="grid flex-1 basis-56 gap-1 text-sm text-dim">
            What did you finish?
            <textarea
              // typed "partly" may arrive while the next message is being written
              autoFocus={preset === 'partly' ? autoFocus : true}
              rows={1}
              maxLength={4000}
              className="field field-sizing-content resize-none text-base text-ink"
              value={text}
              readOnly={waiting}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
                e.preventDefault()
                void read(e)
              }}
            />
          </label>
          <button type="submit" className="btn" disabled={waiting || !text.trim()}>
            {waiting ? 'Reading…' : 'Next'}
          </button>
        </form>
      )}

      {step === 'card' && (
        <form onSubmit={save} noValidate className="grid gap-2">
          <p className="text-dim">{note}</p>
          {task.parts.map((part, i) => {
            const type = types.data?.find((t) => t.id === part.part_type_id)
            return (
              <label key={part.id} className="flex flex-wrap items-center gap-2">
                <span className="min-w-40">{type?.label ?? 'Part'}</span>
                <input
                  type="number"
                  min="0"
                  step="any"
                  ref={i === 0 ? firstQty : undefined}
                  // a focused number box steps on mouse wheel: scrolling must not rewrite it
                  onWheel={(e) => e.currentTarget.blur()}
                  className="field w-24 py-1 text-right"
                  value={done[part.id] ?? ''}
                  onChange={(e) => setDone({ ...done, [part.id]: e.target.value })}
                />
                <span className="text-dim">
                  of {part.planned_qty} {type?.unit.replace('content_min', 'video min')}
                </span>
              </label>
            )
          })}
          <button type="submit" className="btn btn-primary justify-self-start" disabled={waiting}>
            Save as partly
          </button>
        </form>
      )}

      {problem && (
        <p role="alert" className="text-error">
          {problem}
        </p>
      )}
      <p className="text-sm text-dim">Esc keeps the timer going.</p>
    </div>
  )
}
