import { Button } from '@astryxdesign/core/Button'
import { Card as Panel } from '@astryxdesign/core/Card'
import { CheckboxInput } from '@astryxdesign/core/CheckboxInput'
import { HStack } from '@astryxdesign/core/HStack'
import { Selector } from '@astryxdesign/core/Selector'
import { TextInput } from '@astryxdesign/core/TextInput'
import { VStack } from '@astryxdesign/core/VStack'
import { useEffect, useId, useRef, useState, type FormEvent } from 'react'
import {
  createTask,
  postCorrection,
  type Category,
  type PartType,
  type Reveal as Prediction,
} from '../api/client'
import { blocker, formatMinutes, fromCard, isEdited, toTaskCreate, type Card } from '../card/cardState'
import NumberText from './NumberText'
import Reveal from './Reveal'

type Props = {
  card: Card
  parseJson: Record<string, unknown> | null
  categories: Category[]
  partTypes: PartType[]
  autoFocus?: boolean
  onSaved: (message: string) => void
}

const NO_CATEGORY = 'none'

export default function TaskCard(props: Props) {
  const { card, parseJson, categories, partTypes, autoFocus = true, onSaved } = props
  const [draft, setDraft] = useState(() => fromCard(card))
  const [phase, setPhase] = useState<'editing' | 'saving' | 'saved'>('editing')
  const [problem, setProblem] = useState<string | null>(null)
  const [correctionLost, setCorrectionLost] = useState(false)
  const [prediction, setPrediction] = useState<Prediction | null>(null)
  const busy = useRef(false)
  const [clientKey] = useState(() => crypto.randomUUID()) // same key on every retry of this card
  const reported = useRef(false)
  const reasonId = useId()
  const guessBox = useRef<HTMLInputElement>(null)
  const addPart = useRef<HTMLButtonElement>(null)

  const change = (patch: Partial<Card>) => setDraft((d) => ({ ...d, ...patch }))
  const changePart = (index: number, patch: Partial<Card['parts'][number]>) =>
    change({ parts: draft.parts.map((p, i) => (i === index ? { ...p, ...patch } : p)) })
  const typeOf = (id: string) => partTypes.find((t) => t.id === id)
  const reason = blocker(draft)
  const guess = draft.estimate_min

  async function confirm(event: FormEvent) {
    event.preventDefault()
    if (busy.current || reason) return
    busy.current = true
    setPhase('saving')
    setProblem(null)
    try {
      const saved = await createTask({ ...toTaskCreate(draft), client_key: clientKey })
      setPrediction(saved.reveal ?? null)
    } catch (error) {
      busy.current = false
      setPhase('editing')
      setProblem(`Couldn't save: ${(error as Error).message}. Your card is unchanged.`)
      return
    }
    if (card.raw_text && isEdited(card, draft)) {
      try {
        await postCorrection({
          raw_text: card.raw_text,
          llm_output_json: parseJson,
          corrected_json: toTaskCreate(draft),
        })
      } catch {
        setCorrectionLost(true) // the task is saved; only the learning example is missing
      }
    }
    setPhase('saved')
  }

  const lost = correctionLost ? " Your fix wasn't recorded for next time." : ''
  const savedGuess = formatMinutes(draft.estimate_min ?? 0)
  const savedMessage = `Saved “${draft.title.trim()}”. Your guess: ${savedGuess}.${lost}`
  // after the form is gone from the page, so the parent can move focus past it
  useEffect(() => {
    if (phase !== 'saved' || reported.current) return
    reported.current = true
    onSaved(savedMessage)
  }, [phase, savedMessage, onSaved])

  // saving disabled the fields and dropped focus: give it back so Enter can retry
  useEffect(() => {
    if (problem && document.activeElement === document.body) guessBox.current?.focus()
  }, [problem])

  if (phase === 'saved') {
    return (
      <Panel padding={3}>
        <p>
          Saved “{draft.title.trim()}”. Your guess: <strong>{savedGuess}</strong>.{lost}
        </p>
        {prediction && <Reveal prediction={prediction} guess={draft.estimate_min!} />}
      </Panel>
    )
  }

  return (
    <Panel padding={3}>
      <form aria-label="Task card" noValidate onSubmit={confirm}>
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
              <CheckboxInput
                label="Maybe (tentative)"
                value={draft.tentative}
                onChange={(tentative) => change({ tentative })}
              />
            </HStack>

            <fieldset className="group">
              <legend className="dim">Parts</legend>
              <VStack gap={1.5}>
                {draft.parts.map((part, i) => {
                  const label = typeOf(part.part_type_id)?.label ?? 'part'
                  return (
                    // rows have no id of their own; every field is controlled, so index keys are safe
                    <HStack key={i} gap={2} vAlign="center">
                      <Selector
                        label={`Part type ${i + 1}`}
                        isLabelHidden
                        size="sm"
                        width={220}
                        options={partTypes.map((t) => ({ value: t.id, label: t.label }))}
                        value={part.part_type_id}
                        onChange={(id) => id && changePart(i, { part_type_id: id })}
                      />
                      <NumberText
                        label={`Quantity of ${label}`}
                        isLabelHidden
                        size="sm"
                        width={72}
                        value={part.planned_qty}
                        onChange={(qty) => changePart(i, { planned_qty: qty ?? NaN })}
                      />
                      <span className="dim">
                        {typeOf(part.part_type_id)?.unit.replace('content_min', 'video min')}
                      </span>
                      <Button
                        label={`Remove ${label}`}
                        tooltip="Remove"
                        variant="ghost"
                        size="sm"
                        isIconOnly
                        icon={<span aria-hidden>✕</span>}
                        onClick={() => {
                          addPart.current?.focus() // this button is about to disappear
                          change({ parts: draft.parts.filter((_, j) => j !== i) })
                        }}
                      />
                    </HStack>
                  )
                })}
                <HStack>
                  <Button
                    ref={addPart}
                    label="Add part"
                    size="sm"
                    onClick={() => {
                      const type = partTypes.find((t) => t.key === 'other') ?? partTypes[0]
                      change({
                        parts: [...draft.parts, { part_type_id: type.id, planned_qty: 1 }],
                      })
                    }}
                  />
                </HStack>
              </VStack>
            </fieldset>

            <HStack gap={3} vAlign="end" wrap="wrap">
              <NumberText
                ref={guessBox}
                label="Your guess (minutes)"
                inputMode="numeric"
                size="lg"
                width={160}
                hasAutoFocus={autoFocus}
                value={guess ?? null}
                onChange={(estimate_min) => change({ estimate_min })}
              />
              <span className="dim">
                {guess != null && Number.isInteger(guess) && guess > 0 ? formatMinutes(guess) : ''}
              </span>
              <p id={reasonId} className="dim grow">
                {reason ?? 'Press Enter to confirm.'}
              </p>
              <Button
                type="submit"
                variant="primary"
                label={phase === 'saving' ? 'Saving…' : 'Confirm task'}
                isDisabled={phase === 'saving' || reason !== null}
                aria-describedby={reasonId}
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
