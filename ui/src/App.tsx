import { useQuery } from '@tanstack/react-query'
import { Button } from '@astryxdesign/core/Button'
import { Heading } from '@astryxdesign/core/Heading'
import { HStack } from '@astryxdesign/core/HStack'
import { StatusDot } from '@astryxdesign/core/StatusDot'
import { Tab, TabList } from '@astryxdesign/core/TabList'
import { useState } from 'react'
import { getHealth, getSettings, type TaskCreate } from './api/client'
import ChatScreen from './components/ChatScreen'
import IdlePrompt from './components/IdlePrompt'
import InsightsScreen from './components/InsightsScreen'
import OverrunPrompt from './components/OverrunPrompt'
import PlanScreen from './components/PlanScreen'
import RecoveryPrompt from './components/RecoveryPrompt'
import RunningBanner from './components/RunningBanner'
import { Onboarding, SettingsScreen, SKIPPED_KEY } from './components/Setup'
import TodayScreen from './components/TodayScreen'
import UpdateBanner from './components/UpdateBanner'
import { setMode, useMode } from './theme/mode'

const TABS = [
  ['chat', 'Chat'],
  ['today', 'Today'],
  ['plan', 'Plan'],
  ['insights', 'Insights'],
  ['settings', 'Settings'],
] as const
type Screen = (typeof TABS)[number][0]

export default function App() {
  const { data, error, isPending, isError } = useQuery({
    queryKey: ['health'],
    queryFn: getHealth,
    refetchInterval: 5000,
  })
  const [tab, setTab] = useState<Screen>('chat')
  const [recovering, setRecovering] = useState(true)
  const [plan, setPlan] = useState<{ key: number; cards: TaskCreate[] } | null>(null)
  const [onboarding, setOnboarding] = useState<boolean | null>(null)
  const keys = useQuery({ queryKey: ['settings'], queryFn: getSettings }).data?.keys
  if (onboarding === null && keys) {
    setOnboarding(!localStorage.getItem(SKIPPED_KEY) && !Object.values(keys).some(Boolean))
  }
  const mode = useMode()
  const other = mode === 'dark' ? 'light' : 'dark'
  let status = 'Connected'
  if (isPending) status = 'Connecting…'
  if (isError) status = 'Backend unreachable'

  /** Select and focus: focus must never stay inside a hidden panel. */
  function show(next: Screen) {
    setTab(next)
    document.getElementById(`tab-${next}`)?.focus()
  }

  const panel = (id: Screen) => ({
    role: 'tabpanel',
    id: `panel-${id}`,
    'aria-labelledby': `tab-${id}`,
    className: tab === id ? 'screen' : 'hidden',
  })

  return (
    <div className="app">
      {!onboarding && (
        <header className="strip">
          <HStack justify="between" vAlign="center" gap={2} wrap="wrap">
            <Heading level={1} type="display-3">
              Kab Tak
            </Heading>
            <TabList
              role="tablist"
              aria-label="Screens"
              value={tab}
              onChange={(next) => {
                if (next === 'plan') setPlan((p) => p ?? { key: 0, cards: [] })
                setTab(next as Screen)
              }}
            >
              {TABS.map(([id, label]) => (
                <Tab key={id} value={id} label={label} id={`tab-${id}`} panelId={`panel-${id}`} />
              ))}
            </TabList>
            <HStack gap={3} vAlign="center">
              {/* the words carry the state; the dot only repeats it */}
              <HStack
                gap={1.5}
                vAlign="center"
                data-testid="connection"
                className={isError ? 'problem' : 'dim'}
              >
                <StatusDot
                  label={status}
                  variant={isError ? 'error' : data ? 'success' : 'neutral'}
                  tooltip={error?.message ?? (data && `Database ${data.db}, version ${data.version}`)}
                />
                <span title={error?.message ?? (data && `Database ${data.db}, version ${data.version}`)}>
                  {status}
                </span>
              </HStack>
              <Button
                label={`Use ${other} theme`}
                variant="ghost"
                size="sm"
                onClick={() => setMode(other)}
              >
                {other === 'light' ? 'Light' : 'Dark'}
              </Button>
            </HStack>
          </HStack>
        </header>
      )}
      <UpdateBanner />
      {onboarding ? (
        <Onboarding onDone={() => setOnboarding(false)} />
      ) : (
        <>
          <RunningBanner />
          <RecoveryPrompt onVisible={setRecovering} />
          <OverrunPrompt hidden={recovering} />
          <IdlePrompt hidden={recovering} />
          <main className="screen">
            {/* chat stays mounted: the conversation lives only in memory (D8) */}
            <div {...panel('chat')}>
              <ChatScreen
                onToday={() => show('today')}
                onPlan={(cards) => {
                  setPlan((p) => ({ key: (p?.key ?? 0) + 1, cards }))
                  show('plan')
                }}
              />
            </div>
            <div {...panel('today')}>{tab === 'today' && <TodayScreen />}</div>
            <div {...panel('plan')}>{plan && <PlanScreen key={plan.key} cards={plan.cards} />}</div>
            <div {...panel('insights')}>{tab === 'insights' && <InsightsScreen />}</div>
            <div {...panel('settings')}>{tab === 'settings' && <SettingsScreen />}</div>
          </main>
        </>
      )}
    </div>
  )
}
