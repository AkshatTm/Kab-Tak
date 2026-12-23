import { Button } from '@astryxdesign/core/Button'
import { Heading } from '@astryxdesign/core/Heading'
import { HStack } from '@astryxdesign/core/HStack'
import { VStack } from '@astryxdesign/core/VStack'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useId, useRef, useState, type FormEvent } from 'react'
import { getCurrent, getRecovery, keepGoing, type Recovery } from '../api/client'
import { toLocalInput, toStopAt } from '../timer/time'
import OutcomePrompt from './OutcomePrompt'

const REASONS: Record<Recovery['reason'], string> = {
  stop_requested: 'You asked to stop then.',
  last_seen: "That's the last activity before your PC slept or Kab Tak stopped.",
  started: "That's when it started.",
}

function Question({ found, onClose }: { found: Recovery; onClose: () => void }) {
  const { task, suggested_at: suggested } = found
  const [value, setValue] = useState(() => toLocalInput(suggested))
  const [stopAt, setStopAt] = useState<string | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const field = useRef<HTMLInputElement>(null)
  const heading = useId()
  const queryClient = useQueryClient()

  useEffect(() => {
    if (stopAt) return
    const at = document.activeElement
    const typing = (at instanceof HTMLTextAreaElement || at instanceof HTMLInputElement) && at.value
    if (!typing) field.current?.focus()
  }, [stopAt])

  function submit(event: FormEvent) {
    event.preventDefault()
    const untouched = value === toLocalInput(suggested)
    const at = untouched ? suggested : toStopAt(value, task.open_session_start!, Date.now())
    setProblem(at ? null : 'Pick a time between when it started and now.')
    setStopAt(at)
  }

  async function stillWorking() {
    try {
      await keepGoing(task.id, true)
    } catch (error) {
      setProblem(`That didn't work: ${(error as Error).message}.`)
      return
    }
    onClose()
    void queryClient.invalidateQueries({ queryKey: ['tasks'] })
  }

  return (
    <VStack gap={2} role="group" aria-labelledby={heading} className="strip">
      <Heading level={2} type="display-3" id={heading}>
        Were you still working on “{task.title}”?
      </Heading>
      <p className="dim">{REASONS[found.reason]}</p>
      {stopAt ? (
        <OutcomePrompt
          task={task}
          preset={null}
          stopAt={stopAt}
          recovered
          autoFocus
          onDone={onClose}
          onCancel={() => setStopAt(null)}
        />
      ) : (
        <form onSubmit={submit} noValidate>
          <HStack gap={2} vAlign="end" wrap="wrap">
            {/* native: Astryx DateTimeInput commits on blur, so Enter could stop at the old time */}
            <label className="dim">
              Stop at
              <input
                ref={field}
                type="datetime-local"
                className="native-field"
                value={value}
                onChange={(e) => setValue(e.target.value)}
              />
            </label>
            <Button label="Stop then" type="submit" variant="primary" />
            <Button label="Still working" onClick={() => void stillWorking()} />
          </HStack>
        </form>
      )}
      {problem && (
        <p role="alert" className="problem">
          {problem}
        </p>
      )}
    </VStack>
  )
}

export default function RecoveryPrompt({ onVisible }: { onVisible?: (visible: boolean) => void }) {
  const { data, isPending } = useQuery({
    queryKey: ['tasks', 'recovery'],
    queryFn: getRecovery,
    refetchInterval: 60_000,
    refetchIntervalInBackground: true,
  })
  const current = useQuery({ queryKey: ['tasks', 'current'], queryFn: getCurrent }).data
  const [seen, setSeen] = useState<Recovery | null | undefined>(undefined)
  const [open, setOpen] = useState<Recovery | null>(null)
  const [closed, setClosed] = useState<string[]>([])

  if (data !== undefined && data !== seen) {
    setSeen(data)
    const worthAsking = data && (seen === undefined || data.long_gap)
    if (worthAsking && data.gap_end !== open?.gap_end && !closed.includes(data.gap_end)) {
      setOpen(data)
    }
  }

  const visible =
    data && open && current?.id === open.task.id && current.status === 'running' ? open : null
  const busy = isPending || (!!open && current === undefined) || !!visible
  useEffect(() => {
    onVisible?.(busy)
  }, [busy, onVisible])
  if (!visible) return null
  return (
    <Question
      key={visible.gap_end}
      found={visible}
      onClose={() => {
        setClosed((all) => [...all, visible.gap_end])
        setOpen(null)
      }}
    />
  )
}
