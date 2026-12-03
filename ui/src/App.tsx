import { useQuery } from '@tanstack/react-query'
import { useRef, useState, type KeyboardEvent } from 'react'
import { getHealth } from './api/client'
import ChatScreen from './components/ChatScreen'
import InsightsScreen from './components/InsightsScreen'
import OverrunPrompt from './components/OverrunPrompt'
import RecoveryPrompt from './components/RecoveryPrompt'
import RunningBanner from './components/RunningBanner'
import TodayScreen from './components/TodayScreen'

const TABS = [
  ['chat', 'Chat'],
  ['today', 'Today'],
  ['insights', 'Insights'],
] as const
type Tab = (typeof TABS)[number][0]

export default function App() {
  const { data, error, isPending, isError } = useQuery({
    queryKey: ['health'],
    queryFn: getHealth,
    refetchInterval: 5000,
  })
  const [tab, setTab] = useState<Tab>('chat')
  const [recovering, setRecovering] = useState(true)
  const buttons = useRef<Partial<Record<Tab, HTMLButtonElement | null>>>({})
  let status = 'Connected'
  if (isPending) status = 'Connecting…'
  if (isError) status = 'Backend unreachable'

  /** Select and focus: focus must never stay inside a hidden panel. */
  function show(next: Tab) {
    setTab(next)
    buttons.current[next]?.focus()
  }

  function arrows(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    const step = event.key === 'ArrowRight' ? 1 : TABS.length - 1
    show(TABS[(TABS.findIndex(([id]) => id === tab) + step) % TABS.length][0])
  }

  return (
    <div className="flex h-dvh flex-col">
      <header className="flex flex-wrap items-center justify-between gap-2 border-b border-line px-4 py-2">
        <h1 className="text-lg font-semibold">Kab Tak</h1>
        <div role="tablist" aria-label="Screens" className="flex gap-1" onKeyDown={arrows}>
          {TABS.map(([id, label]) => (
            <button
              key={id}
              ref={(el) => {
                buttons.current[id] = el
              }}
              type="button"
              role="tab"
              id={`tab-${id}`}
              aria-selected={tab === id}
              aria-controls={`panel-${id}`}
              tabIndex={tab === id ? 0 : -1}
              className={`btn py-1 ${tab === id ? 'bg-line' : 'border-transparent text-dim'}`}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </div>
        {/* the words carry the state; the dot's shape (filled or ring) only repeats it */}
        <p
          title={error?.message ?? (data && `Database ${data.db}, version ${data.version}`)}
          className={`flex items-center gap-2 text-sm ${isError ? 'text-error' : 'text-dim'}`}
        >
          <span
            aria-hidden
            className={`size-2 rounded-full border border-current ${data && !isError ? 'bg-current' : ''}`}
          />
          {status}
        </p>
      </header>
      <RunningBanner />
      <RecoveryPrompt onVisible={setRecovering} />
      <OverrunPrompt hidden={recovering} />
      <main className="flex min-h-0 flex-1 flex-col">
        {/* chat stays mounted: the conversation lives only in memory (D8) */}
        <div
          role="tabpanel"
          id="panel-chat"
          aria-labelledby="tab-chat"
          className={tab === 'chat' ? 'flex min-h-0 flex-1 flex-col' : 'hidden'}
        >
          <ChatScreen onToday={() => show('today')} />
        </div>
        <div
          role="tabpanel"
          id="panel-today"
          aria-labelledby="tab-today"
          className={tab === 'today' ? 'flex min-h-0 flex-1 flex-col' : 'hidden'}
        >
          {tab === 'today' && <TodayScreen />}
        </div>
        <div
          role="tabpanel"
          id="panel-insights"
          aria-labelledby="tab-insights"
          className={tab === 'insights' ? 'flex min-h-0 flex-1 flex-col' : 'hidden'}
        >
          {tab === 'insights' && <InsightsScreen />}
        </div>
      </main>
    </div>
  )
}
