import { Button } from '@astryxdesign/core/Button'
import { Heading } from '@astryxdesign/core/Heading'
import { List, ListItem } from '@astryxdesign/core/List'
import { ProgressBar } from '@astryxdesign/core/ProgressBar'
import { VStack } from '@astryxdesign/core/VStack'
import { useQuery } from '@tanstack/react-query'
import { getCalibration, type CategoryProgress } from '../api/client'
import { formatMinutes, unitLabel } from '../card/cardState'
import { formatActual, formatRatio, useNow } from '../timer/time'
import DataTable, { type Column } from './DataTable'
import ExportButtons from './ExportButtons'
import InsightsOverview from './InsightsOverview'

const shortDate = (iso: string) =>
  new Date(iso).toLocaleDateString([], { day: 'numeric', month: 'short' })

const COLUMNS: Column[] = [
  { key: 'title', header: 'Task' },
  { key: 'guess', header: 'Guess', width: 96, end: true },
  { key: 'actual', header: 'Actual', width: 96, end: true },
  { key: 'ratio', header: 'Ratio', width: 72, end: true },
]

const about = (value: number) => (value < 10 ? Number(value.toFixed(1)) : Math.round(value))

function rateLines({ setup_min, parts }: NonNullable<CategoryProgress['rates']>) {
  const lines = parts.map(
    ({ label, unit, min_per_unit }) =>
      `${label}: about ${about(min_per_unit)} min per ${unitLabel(unit).replace(/s$/, '')}`,
  )
  return setup_min === null ? lines : [...lines, `Setup: about ${about(setup_min)} min per task`]
}

type Props = { category: CategoryProgress; minDone: number; from: string | null }

function Category({ category, minDone, from }: Props) {
  const { name, done_count: done, mode, recent, rates } = category
  const learning = mode === 'observation'
  const progress = `Learning ${name} (${Math.min(done, minDone)}/${minDone})`
  const wait = done >= minDone && from ? ` · from ${from}` : ''
  return (
    <VStack as="section" gap={1.5} aria-label={name} paddingBlock={3}>
      <Heading level={2} type="display-3">
        {learning ? progress + wait : `${name} · ${done} finished tasks`}
      </Heading>
      {learning && (
        <ProgressBar
          label={`Finished ${name} tasks`}
          isLabelHidden
          max={minDone}
          value={Math.min(done, minDone)}
        />
      )}
      {rates && (
        <List density="compact" edge="flush">
          {rateLines(rates).map((line) => (
            <ListItem key={line} label={line} />
          ))}
        </List>
      )}
      {recent.length > 0 && (
        <DataTable
          label={`Latest finished ${name} tasks`}
          columns={COLUMNS}
          rows={recent.map((task) => ({
            id: task.task_id,
            title: task.title,
            guess: formatMinutes(task.estimate_min),
            actual: formatActual(task.active_min),
            ratio: formatRatio(task.active_min, task.estimate_min),
          }))}
        />
      )}
    </VStack>
  )
}

export default function InsightsScreen() {
  const { data, isError, refetch } = useQuery({
    queryKey: ['tasks', 'calibration'],
    queryFn: getCalibration,
  })
  const now = useNow()

  let body
  if (isError) {
    body = (
      <p role="alert" className="problem">
        Couldn't load your insights.{' '}
        <Button label="Try again" size="sm" onClick={() => void refetch()} />
      </p>
    )
  } else if (!data) {
    body = <p className="dim">Loading…</p>
  } else {
    const from = Date.parse(data.observing_until) > now ? shortDate(data.observing_until) : null
    body = (
      <>
        <p className="dim">
          For now this shows your guess against the time it took. A category needs {data.min_done}{' '}
          finished tasks
          {from ? `, and ${from} is the earliest it can predict.` : ' before it can predict.'}
        </p>
        {data.categories.map((category) => (
          <Category
            key={category.category_id}
            category={category}
            minDone={data.min_done}
            from={from}
          />
        ))}
      </>
    )
  }

  return (
    <div className="scroll">
      <div className="column">
        {body}
        <InsightsOverview />
        <ExportButtons />
      </div>
    </div>
  )
}
