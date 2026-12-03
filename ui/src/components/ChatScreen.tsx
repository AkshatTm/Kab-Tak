import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import {
  getCategories,
  getPartTypes,
  keepGoing,
  postChat,
  type ChatResponse,
} from '../api/client'
import OutcomePrompt from './OutcomePrompt'
import ResolveRunning from './ResolveRunning'
import TaskCard from './TaskCard'

type Entry = { id: number } & ({ text: string } | { response: ChatResponse } | { note: string })

/** The conversation lives in memory only (D8). */
export default function ChatScreen({ onToday }: { onToday?: () => void }) {
  const [entries, setEntries] = useState<Entry[]>([])
  const [text, setText] = useState('')
  const [said, setSaid] = useState('') // read out by screen readers
  const [live, setLive] = useState<number | null>(null) // the one prompt still waiting
  const waiting = useRef<number | null>(null) // same, for callbacks of closed prompts
  const nextId = useRef(0)
  const input = useRef<HTMLTextAreaElement>(null)
  const end = useRef<HTMLDivElement>(null)

  const queryClient = useQueryClient()
  const refresh = () => void queryClient.invalidateQueries({ queryKey: ['tasks'] })

  const categories = useQuery({ queryKey: ['categories'], queryFn: getCategories })
  const partTypes = useQuery({ queryKey: ['part-types'], queryFn: getPartTypes })
  const chat = useMutation({
    mutationFn: ({ message }: { message: string; id: number }) => postChat(message),
    onSuccess: (response) => {
      setSaid(response.reply)
      const id = nextId.current++
      setEntries((e) => [...e, { id, response }])
      if (response.needs) {
        waiting.current = id
        setLive(id)
      }
      if (response.intent === 'command') refresh()
      if (response.command === 'today') onToday?.()
    },
    onError: (_, { message, id }) => {
      setEntries((e) => e.filter((entry) => entry.id !== id))
      // never lose what the user wrote, including anything typed while waiting
      setText((typed) => (typed ? `${message}\n${typed}` : message))
      setSaid('')
      refresh() // a lost reply may still have run a command
    },
  })

  useEffect(() => {
    end.current?.scrollIntoView?.({ block: 'nearest' })
  }, [entries, chat.isPending])

  /** Focus was inside the card that just closed: go to the next open card, else the box. */
  function afterSave(message: string) {
    setSaid(message)
    refresh()
    if (document.activeElement !== document.body) return // the user already moved on
    const next = document.querySelector<HTMLInputElement>(
      'form[aria-label="Task card"] input[inputmode="numeric"]',
    )
    ;(next ?? input.current)?.focus()
  }

  /** A prompt was answered or dismissed: note it and go back to the message box. */
  function settle(id: number, note: string) {
    setEntries((e) => [...e, { id: nextId.current++, note }])
    setSaid(note)
    if (waiting.current !== id) return // a slow answer must not close a newer prompt
    waiting.current = null
    setLive(null)
    input.current?.focus()
  }

  function send() {
    const message = text.trim()
    if (!message || chat.isPending) return
    const id = nextId.current++
    waiting.current = null
    setLive(null) // a newer message may change what an open prompt was about
    setEntries((e) => [...e, { id, text: message }])
    setText('')
    chat.mutate({ message, id })
  }

  const listsFailed = categories.isError || partTypes.isError

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto px-4">
        <div className="mx-auto grid max-w-2xl gap-2 py-3">
          {entries.length === 0 && (
            <p className="text-dim">
              Type what you're about to work on, with your own time guess. For example: “Solve 2
              graph problems, I think 40 min.”
            </p>
          )}
          <ol aria-label="Conversation" className="grid gap-2">
            {entries.map((entry) =>
              'text' in entry ? (
                <li
                  key={entry.id}
                  className="max-w-[85%] justify-self-end rounded-lg bg-line px-3 py-2 break-words whitespace-pre-wrap"
                >
                  <span className="sr-only">You: </span>
                  {entry.text}
                </li>
              ) : 'note' in entry ? (
                <li key={entry.id}>{entry.note}</li>
              ) : (
                <li key={entry.id} className="grid gap-2">
                  <p>{entry.response.reply}</p>
                  {entry.id === live && entry.response.task && entry.response.stop_at && (
                    <>
                      {entry.response.needs === 'outcome' && (
                        <OutcomePrompt
                          task={entry.response.task}
                          preset={entry.response.preset ?? null}
                          stopAt={entry.response.stop_at}
                          autoFocus={text === ''}
                          onDone={(note) => settle(entry.id, note)}
                          onCancel={(failed) => {
                            if (!failed) {
                              void keepGoing(entry.response.task!.id)
                                .catch(() => {})
                                .finally(refresh)
                            }
                            settle(
                              entry.id,
                              failed
                                ? 'Closed. The bar at the top shows what is being timed.'
                                : 'Still timing. Type “done” to stop.',
                            )
                          }}
                        />
                      )}
                      {entry.response.needs === 'resolve_running' &&
                        entry.response.running_task && (
                          <ResolveRunning
                            task={entry.response.task}
                            running={entry.response.running_task}
                            stopAt={entry.response.stop_at}
                            autoFocus={text === ''}
                            onDone={(note) => settle(entry.id, note)}
                            onCancel={() => settle(entry.id, 'Nothing changed.')}
                          />
                        )}
                    </>
                  )}
                  {categories.data && partTypes.data
                    ? entry.response.cards.map((card, i) => (
                        <TaskCard
                          key={i}
                          card={card}
                          parseJson={entry.response.parse_json}
                          categories={categories.data}
                          partTypes={partTypes.data}
                          // never pull focus away from a message being typed
                          autoFocus={i === 0 && text === ''}
                          onSaved={afterSave}
                        />
                      ))
                    : entry.response.cards.length > 0 &&
                      !listsFailed && <p className="text-dim">Loading the card…</p>}
                </li>
              ),
            )}
          </ol>
          <div role="status" className={chat.isPending ? 'text-dim' : 'sr-only'}>
            {chat.isPending ? 'Reading your message…' : said}
          </div>
          {listsFailed && (
            <p role="alert" className="text-error">
              Couldn't load categories and part types.{' '}
              <button
                type="button"
                className="btn text-sm text-ink"
                onClick={() => {
                  void categories.refetch()
                  void partTypes.refetch()
                }}
              >
                Try again
              </button>
            </p>
          )}
          {chat.isError && (
            <p role="alert" className="text-error">
              Couldn't send: {chat.error.message}. Your text is back in the box.
            </p>
          )}
          <div ref={end} />
        </div>
      </div>

      <form
        className="border-t border-line px-4 py-2"
        onSubmit={(e) => {
          e.preventDefault()
          send()
        }}
      >
        <div className="mx-auto flex max-w-2xl items-end gap-2">
          <textarea
            ref={input}
            autoFocus
            aria-label="Message"
            rows={1}
            maxLength={4000}
            placeholder="Task and your guess"
            className="field field-sizing-content max-h-32 flex-1 resize-none"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
              e.preventDefault()
              send()
            }}
          />
          <button type="submit" className="btn" disabled={!text.trim() || chat.isPending}>
            Send
          </button>
        </div>
      </form>
    </div>
  )
}
