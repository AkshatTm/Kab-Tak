import { Button } from '@astryxdesign/core/Button'
import { Card } from '@astryxdesign/core/Card'
import { Heading } from '@astryxdesign/core/Heading'
import { HStack } from '@astryxdesign/core/HStack'
import { TextInput } from '@astryxdesign/core/TextInput'
import { VStack } from '@astryxdesign/core/VStack'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useState, type FormEvent } from 'react'
import { ApiError, getCalibration, getCategories, getSettings, saveSettings } from '../api/client'

export const SKIPPED_KEY = 'kabtak-skip-key'

const PROVIDERS = [
  ['groq', 'Groq', 'console.groq.com/keys'],
  ['cerebras', 'Cerebras', 'cloud.cerebras.ai'],
  ['gemini', 'Gemini', 'aistudio.google.com/apikey'],
] as const

function useSave(onSaved: () => void, onError?: (error: Error) => void) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: saveSettings,
    gcTime: 0,
    onSuccess: (settings) => {
      queryClient.setQueryData(['settings'], settings)
      onSaved()
    },
    onError,
  })
}

function Problem({ error }: { error: Error | null }) {
  if (!error) return null
  return (
    <span role="alert" className="problem">
      Could not save: {error.message}
    </span>
  )
}

type KeyProps = {
  id: string
  name: string
  from: string
  configured: boolean
  onStoreFailed?: () => void
}

function ApiKey({ id, name, from, configured, onStoreFailed }: KeyProps) {
  const [key, setKey] = useState('')
  const save = useSave(
    () => setKey(''),
    (error) => {
      if (error instanceof ApiError && error.status >= 500) onStoreFailed?.()
    },
  )

  function submit(event: FormEvent) {
    event.preventDefault()
    if (key.trim()) save.mutate({ keys: { [id]: key } })
  }

  return (
    <form onSubmit={submit}>
      <VStack gap={1}>
        <span role="status">
          {name}: {configured ? 'configured' : 'not set'}
        </span>
        <HStack gap={2} vAlign="end" wrap="wrap">
          <TextInput
            label={`${name} API key`}
            description={`Free key from ${from}`}
            type="password"
            autoComplete="off"
            containerClassName="grow"
            value={key}
            onChange={setKey}
          />
          <Button
            label={`Save ${name} key`}
            type="submit"
            isDisabled={!key.trim() || save.isPending}
          />
        </HStack>
        <Problem error={save.error} />
      </VStack>
    </form>
  )
}

function ApiKeys({ onStoreFailed }: { onStoreFailed?: () => void }) {
  const settings = useQuery({ queryKey: ['settings'], queryFn: getSettings }).data
  return (
    <Card padding={3}>
      <VStack gap={3}>
        <Heading level={2}>API keys</Heading>
        <p className="dim">
          Kab Tak sends the messages you type to one of these providers to read them. One key is
          enough. Keys are kept in Windows Credential Manager and are never shown again.
        </p>
        {PROVIDERS.map(([id, name, from]) => (
          <ApiKey
            key={id}
            id={id}
            name={name}
            from={from}
            configured={settings?.keys[id] ?? false}
            onStoreFailed={onStoreFailed}
          />
        ))}
      </VStack>
    </Card>
  )
}

function Categories() {
  const queryClient = useQueryClient()
  const categories = useQuery({ queryKey: ['categories'], queryFn: getCategories })
  const [name, setName] = useState('')
  const save = useSave(() => {
    setName('')
    void queryClient.invalidateQueries({ queryKey: ['categories'] })
    void queryClient.invalidateQueries({ queryKey: ['calibration'] })
  })

  function submit(event: FormEvent) {
    event.preventDefault()
    if (name.trim()) save.mutate({ new_category: name })
  }

  return (
    <Card padding={3}>
      <form onSubmit={submit}>
        <VStack gap={2}>
          <Heading level={2}>Categories</Heading>
          <p className="dim">Your guessing error is learned separately for each one.</p>
          <ul>
            {categories.data?.map((c) => (
              <li key={c.id}>{c.name}</li>
            ))}
          </ul>
          <HStack gap={2} vAlign="end" wrap="wrap">
            <TextInput
              label="New category"
              containerClassName="grow"
              value={name}
              onChange={setName}
            />
            <Button
              label="Add category"
              type="submit"
              isDisabled={!name.trim() || save.isPending}
            />
          </HStack>
          <Problem error={save.error} />
        </VStack>
      </form>
    </Card>
  )
}

function Observation() {
  const calibration = useQuery({ queryKey: ['calibration'], queryFn: getCalibration }).data
  return (
    <Card padding={3}>
      <VStack gap={2}>
        <Heading level={2}>First it watches</Heading>
        <p>
          You give every task your own guess, and Kab Tak times the real work. For the first days,
          and until a category has {calibration?.min_done ?? 'a few'} finished tasks, it shows no
          predictions.
        </p>
        <p>
          After that it shows a time and a range based on your own history, always after you have
          typed your guess.
        </p>
      </VStack>
    </Card>
  )
}

export function Onboarding({ onDone }: { onDone: () => void }) {
  const settings = useQuery({ queryKey: ['settings'], queryFn: getSettings }).data
  const [storeFailed, setStoreFailed] = useState(false)
  const ready = Object.values(settings?.keys ?? {}).some(Boolean)
  return (
    <main className="scroll">
      <div className="column">
        <VStack gap={3}>
            <Heading level={1} type="display-3">
              Welcome to Kab Tak
            </Heading>
            <ApiKeys onStoreFailed={() => setStoreFailed(true)} />
            <Categories />
            <Observation />
            <HStack gap={2} vAlign="center" wrap="wrap">
              <Button
                label="Start using Kab Tak"
                variant="primary"
                isDisabled={!ready}
                onClick={onDone}
              />
              {!ready && <span className="dim">Save one API key to continue.</span>}
              {!ready && storeFailed && (
                <Button
                  label="Continue without a key"
                  variant="ghost"
                  onClick={() => {
                    localStorage.setItem(SKIPPED_KEY, '1')
                    onDone()
                  }}
                />
              )}
            </HStack>
        </VStack>
      </div>
    </main>
  )
}

export function SettingsScreen() {
  return (
    <div className="scroll">
      <div className="column">
        <VStack gap={3}>
          <ApiKeys />
          <Categories />
        </VStack>
      </div>
    </div>
  )
}
