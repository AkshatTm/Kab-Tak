import { Button } from '@astryxdesign/core/Button'
import { Card } from '@astryxdesign/core/Card'
import { HStack } from '@astryxdesign/core/HStack'
import { TextArea } from '@astryxdesign/core/TextArea'
import { TextInput } from '@astryxdesign/core/TextInput'
import { VStack } from '@astryxdesign/core/VStack'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react'
import { ApiError, getPartTypes, postOutcome, stopTask, type TaskOut } from '../api/client'
import { useFocusOnMount } from './useFocusOnMount'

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
  useFocusOnMount(first, autoFocus && step === 'choose')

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
    <Card padding={3}>
      <VStack
        ref={root}
        gap={2}
        role="group"
        aria-label={`Outcome of ${task.title}`}
        onKeyDown={keys}
      >
        {step === 'choose' && (
          <HStack gap={2} wrap="wrap">
            {CHOICES.map(([outcome, label, key], i) => (
              <Button
                key={outcome}
                ref={i === 0 ? first : undefined}
                label={label}
                endContent={<kbd className="dim">{key}</kbd>}
                isDisabled={waiting}
                aria-keyshortcuts={key}
                onClick={() => choose(outcome)}
              />
            ))}
          </HStack>
        )}

        {step === 'text' && (
          <form onSubmit={read}>
            <HStack gap={2} vAlign="end" wrap="wrap">
              <TextArea
                // typed "partly" may arrive while the next message is being written
                hasAutoFocus={preset === 'partly' ? autoFocus : true}
                label="What did you finish?"
                containerClassName="grow"
                rows={1}
                htmlMaxLength={4000}
                value={text}
                isReadOnly={waiting}
                onChange={setText}
                onKeyDown={(e) => {
                  if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
                  e.preventDefault()
                  void read(e)
                }}
              />
              <Button
                type="submit"
                label={waiting ? 'Reading…' : 'Next'}
                isDisabled={waiting || !text.trim()}
              />
            </HStack>
          </form>
        )}

        {step === 'card' && (
          <form onSubmit={save} noValidate>
            <VStack gap={2} hAlign="start">
              <p className="dim">{note}</p>
              {task.parts.map((part, i) => {
                const type = types.data?.find((t) => t.id === part.part_type_id)
                const unit = type?.unit.replace('content_min', 'video min') ?? ''
                return (
                  <HStack key={part.id} gap={2} vAlign="center">
                    <span className="grow">{type?.label ?? 'Part'}</span>
                    <TextInput
                      ref={i === 0 ? firstQty : undefined}
                      label={`${type?.label ?? 'Part'} done`}
                      isLabelHidden
                      inputMode="decimal"
                      width={96}
                      value={done[part.id] ?? ''}
                      onChange={(qty) => setDone({ ...done, [part.id]: qty })}
                    />
                    <span className="dim">
                      of {part.planned_qty} {unit}
                    </span>
                  </HStack>
                )
              })}
              <Button label="Save as partly" type="submit" variant="primary" isDisabled={waiting} />
            </VStack>
          </form>
        )}

        {problem && (
          <p role="alert" className="problem">
            {problem}
          </p>
        )}
        <p className="dim">Esc keeps the timer going.</p>
      </VStack>
    </Card>
  )
}
