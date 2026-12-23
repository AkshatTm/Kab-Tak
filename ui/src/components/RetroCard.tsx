import { Button } from '@astryxdesign/core/Button'
import { Card as Panel } from '@astryxdesign/core/Card'
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput'
import { HStack } from '@astryxdesign/core/HStack'
import { Selector } from '@astryxdesign/core/Selector'
import { TextInput } from '@astryxdesign/core/TextInput'
import { VStack } from '@astryxdesign/core/VStack'
import { useState, type FormEvent } from 'react'
import { logRetro, type Category, type PartType, type RetroCard as Card } from '../api/client'
import { formatMinutes } from '../card/cardState'
import NumberText from './NumberText'

type Props = {
  card: Card
  categories: Category[]
  partTypes: PartType[]
  onSaved: (message: string) => void
}

const NO_CATEGORY = 'none'
const whole = (n: number | null | undefined) =>
  n != null && Number.isInteger(n) && n > 0 && n <= 10_000

export default function RetroCard({ card, categories, partTypes, onSaved }: Props) {
  const [draft, setDraft] = useState(card)
  const [phase, setPhase] = useState<'editing' | 'saving' | 'saved'>('editing')
  const [problem, setProblem] = useState<string | null>(null)
  const [clientKey] = useState(() => crypto.randomUUID())
  const change = (patch: Partial<Card>) => setDraft((d) => ({ ...d, ...patch }))
  const guessOk = draft.estimate_min == null || whole(draft.estimate_min)
  const ready = draft.title.trim() !== '' && whole(draft.active_min) && guessOk
  const logged = `Logged “${draft.title.trim()}”: ${formatMinutes(draft.active_min ?? 0)}.`

  async function save(event: FormEvent) {
    event.preventDefault()
    if (!ready || phase !== 'editing') return
    setPhase('saving')
    setProblem(null)
    try {
      await logRetro({
        ...draft,
        title: draft.title.trim(),
        active_min: draft.active_min!,
        client_key: clientKey,
      })
    } catch (error) {
      setPhase('editing')
      setProblem(`Couldn't save: ${(error as Error).message}. Your card is unchanged.`)
      return
    }
    setPhase('saved')
    onSaved(logged)
  }

  if (phase === 'saved') {
    return (
      <Panel padding={3}>
        <p>{logged}</p>
      </Panel>
    )
  }

  return (
    <Panel padding={3}>
      <form aria-label="Finished work card" noValidate onSubmit={save}>
        <fieldset className="group" disabled={phase === 'saving'}>
          <VStack gap={3}>
            <HStack gap={3} vAlign="end" wrap="wrap">
              <TextInput
                label="Title"
                containerClassName="grow"
                value={draft.title}
                onChange={(title) => change({ title })}
              />
              <Selector
                label="Category"
                options={[
                  { value: NO_CATEGORY, label: 'No category' },
                  ...categories.map((c) => ({ value: c.id, label: c.name })),
                ]}
                value={draft.category_id ?? NO_CATEGORY}
                onChange={(id) => change({ category_id: id === NO_CATEGORY ? null : id })}
              />
            </HStack>
            {(draft.parts ?? []).map((part, i) => {
              const type = partTypes.find((t) => t.id === part.part_type_id)
              return (
                <p key={i} className="dim">
                  {part.planned_qty} {type?.unit.replace('content_min', 'video min')} ·{' '}
                  {type?.label}
                </p>
              )
            })}
            <HStack gap={3} vAlign="end" wrap="wrap">
              <NumberText
                label="Minutes it took"
                inputMode="numeric"
                width={160}
                value={draft.active_min ?? null}
                onChange={(active_min) => change({ active_min })}
              />
              <NumberText
                label="Your guess beforehand (optional)"
                inputMode="numeric"
                width={220}
                value={draft.estimate_min ?? null}
                onChange={(estimate_min) => change({ estimate_min })}
              />
              <CheckboxInput
                label="Finished it"
                value={draft.outcome !== 'partly'}
                onChange={(done) => change({ outcome: done ? 'done' : 'partly' })}
              />
              <Button
                type="submit"
                variant="primary"
                label={phase === 'saving' ? 'Saving…' : 'Save to history'}
                isDisabled={!ready || phase === 'saving'}
              />
            </HStack>
          </VStack>
        </fieldset>
        {problem && (
          <p role="alert" className="problem">
            {problem}
          </p>
        )}
      </form>
    </Panel>
  )
}
