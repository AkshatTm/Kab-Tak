import { Button } from '@astryxdesign/core/Button'
import { Card as Panel } from '@astryxdesign/core/Card'
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput'
import { HStack } from '@astryxdesign/core/HStack'
import { Selector } from '@astryxdesign/core/Selector'
import { TextInput } from '@astryxdesign/core/TextInput'
import { VStack } from '@astryxdesign/core/VStack'
import { useMutation, useQuery } from '@tanstack/react-query'
import { useEffect, useRef, useState, type FormEvent } from 'react'
import { getCategories, postPlanCheck, type PlanResult, type TaskCreate } from '../api/client'
import { formatMinutes } from '../card/cardState'
import NumberText from './NumberText'

type Row = {
  id: number
  title: string
  guess: number | null
  category_id: string | null
  tentative: boolean
  low_priority: boolean
}

const NO_CATEGORY = 'none'
const MAX_MIN = 10_000
const MAX_TASKS = 50

const blank = (id: number): Row => ({
  id,
  title: '',
  guess: null,
  category_id: null,
  tentative: false,
  low_priority: false,
})

const fromCards = (cards: TaskCreate[]): Row[] =>
  cards.length
    ? cards.map((card, id) => ({
        ...blank(id),
        title: card.title,
        guess: card.estimate_min ?? null,
        category_id: card.category_id ?? null,
        tentative: card.tentative ?? false,
      }))
    : [blank(0)]

function blocker(rows: Row[], minutes: number): string | null {
  const counted = rows.filter((r) => !r.tentative)
  if (!counted.length) return 'Add at least one task you will do.'
  if (counted.length > MAX_TASKS) return `A plan can have at most ${MAX_TASKS} tasks.`
  if (counted.some((r) => r.guess == null || !(r.guess > 0))) return 'Add your guess for every task.'
  if (counted.some((r) => !Number.isInteger(r.guess) || r.guess! > MAX_MIN)) {
    return `Use whole minutes up to ${MAX_MIN} for each guess.`
  }
  if (!(minutes > 0 && minutes <= MAX_MIN)) return 'Say how many hours you have.'
  return null
}

const time = (minutes: number) => formatMinutes(Math.round(minutes))
const percent = (p: number) => `${Math.round(p * 100)}%`

type Shown = { result: PlanResult; names: string[]; available: number }

function Result({ result, names, available }: Shown) {
  const listed = (at: number[]) => at.map((i) => names[i]).join(', ')
  const panel = useRef<HTMLDivElement>(null)
  useEffect(() => {
    panel.current?.scrollIntoView?.({ block: 'nearest' })
  }, [result])
  return (
    <Panel ref={panel} padding={3}>
      <VStack gap={1.5}>
        <p className="figure">
          Chance it fits in {time(available)}: {percent(result.p_fit)}
        </p>
        <p>
          Typical total {time(result.median_min)}, and 4 times in 5 under {time(result.p80_min)}.
        </p>
        {result.after && (
          <p>
            To fit, try leaving out: <strong>{listed(result.drop)}</strong>. The chance it fits is
            then {percent(result.after.p_fit)}.
          </p>
        )}
        {result.buffer_min > 0 && (
          <p className="dim">Includes {time(result.buffer_min)} for switching between tasks.</p>
        )}
        {result.face_value.length > 0 && (
          <p className="dim">
            Counted at your own guess (no category, or still learning it):{' '}
            {listed(result.face_value)}.
          </p>
        )}
      </VStack>
    </Panel>
  )
}

export default function PlanScreen({ cards }: { cards: TaskCreate[] }) {
  const [rows, setRows] = useState(() => fromCards(cards))
  const [hours, setHours] = useState<number | null>(null)
  const nextId = useRef(rows.length)
  const addButton = useRef<HTMLButtonElement>(null)
  const categories = useQuery({ queryKey: ['categories'], queryFn: getCategories })
  const check = useMutation({
    mutationFn: async ({ counted, available }: { counted: Row[]; available: number }) => {
      const result = await postPlanCheck({
        available_min: available,
        tasks: counted.map((r) => ({
          estimate_min: r.guess!,
          category_id: r.category_id,
          tentative: false,
          low_priority: r.low_priority,
        })),
      })
      const names = counted.map((r) => r.title.trim() || `Task ${rows.indexOf(r) + 1}`)
      return { result, names, available }
    },
  })

  const minutes = hours == null ? 0 : Math.round(hours * 60)
  const reason = blocker(rows, minutes)

  function edit(next: Row[]) {
    check.reset()
    setRows(next)
  }
  const change = (id: number, patch: Partial<Row>) =>
    edit(rows.map((r) => (r.id === id ? { ...r, ...patch } : r)))

  function submit(event: FormEvent) {
    event.preventDefault()
    if (reason || check.isPending) return
    check.mutate({ counted: rows.filter((r) => !r.tentative), available: minutes })
  }

  return (
    <div className="scroll">
      <form className="column" aria-label="Plan check" noValidate onSubmit={submit}>
        <VStack gap={3}>
          <p className="dim">
            List what you want to do, with your own guess for each. Tentative tasks are left out of
            the total.
          </p>
          {rows.map((row, i) => (
            <Panel key={row.id} padding={3}>
              <HStack gap={3} vAlign="end" wrap="wrap">
                <TextInput
                  label={`Title of task ${i + 1}`}
                  containerClassName="grow"
                  value={row.title}
                  onChange={(title) => change(row.id, { title })}
                />
                <NumberText
                  label={`Guess for task ${i + 1} (minutes)`}
                  inputMode="numeric"
                  width={200}
                  value={row.guess}
                  onChange={(guess) => change(row.id, { guess })}
                />
                <Selector
                  label={`Category of task ${i + 1}`}
                  options={[
                    { value: NO_CATEGORY, label: 'No category' },
                    ...(categories.data ?? []).map((c) => ({ value: c.id, label: c.name })),
                  ]}
                  value={row.category_id ?? NO_CATEGORY}
                  onChange={(id) =>
                    change(row.id, { category_id: id === NO_CATEGORY ? null : id })
                  }
                />
                <CheckboxInput
                  label="Maybe (tentative)"
                  value={row.tentative}
                  onChange={(tentative) => change(row.id, { tentative })}
                />
                <CheckboxInput
                  label="Low priority"
                  value={row.low_priority}
                  onChange={(low_priority) => change(row.id, { low_priority })}
                />
                <Button
                  label={`Remove task ${i + 1}`}
                  tooltip="Remove"
                  variant="ghost"
                  size="sm"
                  isIconOnly
                  icon={<span aria-hidden>✕</span>}
                  onClick={() => {
                    addButton.current?.focus()
                    edit(rows.filter((r) => r.id !== row.id))
                  }}
                />
              </HStack>
            </Panel>
          ))}
          <HStack>
            <Button
              ref={addButton}
              label="Add task"
              size="sm"
              onClick={() => edit([...rows, blank(nextId.current++)])}
            />
          </HStack>
          <HStack gap={3} vAlign="end" wrap="wrap">
            <NumberText
              label="Hours available"
              width={160}
              value={hours}
              onChange={(next) => {
                check.reset()
                setHours(next)
              }}
            />
            <p className="dim grow">{reason}</p>
            <Button
              type="submit"
              variant="primary"
              label={check.isPending ? 'Checking…' : 'Check plan'}
              isDisabled={reason !== null || check.isPending}
            />
          </HStack>
          <div role="status">{check.data && <Result {...check.data} />}</div>
          {check.isError && (
            <p role="alert" className="problem">
              Couldn't check the plan: {check.error.message}
            </p>
          )}
        </VStack>
      </form>
    </div>
  )
}
