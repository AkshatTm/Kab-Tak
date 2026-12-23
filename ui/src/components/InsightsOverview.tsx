import { Button } from '@astryxdesign/core/Button'
import { Heading } from '@astryxdesign/core/Heading'
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl'
import { VStack } from '@astryxdesign/core/VStack'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import {
  Bar,
  BarChart,
  CartesianGrid,
  LabelList,
  Line,
  LineChart,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts'
import { getInsights, type Insights, type InsightsRange } from '../api/client'
import DataTable from './DataTable'

const RANGES = [
  ['7d', '7 days'],
  ['30d', '30 days'],
  ['all', 'All'],
] as const

const times = (logError: number) => Math.exp(logError)
const asTimes = (value: unknown) => `${Number(value).toFixed(1)}×`
const percent = (share: number) => `${Math.round(share * 100)}%`
const day = (iso: string) =>
  new Date(iso).toLocaleDateString([], { day: 'numeric', month: 'short' })

const INK = 'var(--chart-ink)'
const GRID = 'var(--color-border)'
const TIP = {
  contentStyle: {
    background: 'var(--color-background-popover)',
    border: '1px solid var(--color-border)',
    borderRadius: 'var(--radius-element)',
    color: 'var(--color-text-primary)',
  },
  itemStyle: { color: 'var(--color-text-primary)' },
  isAnimationActive: false,
}

function against(improvement: number) {
  const share = percent(Math.abs(improvement))
  return improvement < 0 ? `${share} further off` : `${share} closer`
}

function Figure(props: { label: string; value: string; how: string }) {
  return (
    <div title={props.how}>
      <p className="dim">{props.label}</p>
      <p className="figure">{props.value}</p>
    </div>
  )
}

function Model({ model }: { model: Insights['model'] }) {
  const { count, coverage, improvement, gut_error: gut, model_error: predicted } = model
  if (count === 0) {
    return (
      <p className="dim">
        Coverage and model against your guess appear once a category starts predicting.
      </p>
    )
  }
  return (
    <VStack gap={1}>
      <div className="figures">
        {coverage !== null && (
          <Figure
            label="Inside the 80% range"
            value={percent(coverage)}
            how="Share of tasks whose actual time fell inside the range saved before you started. A well set range holds about 80%."
          />
        )}
        {improvement !== null && gut !== null && predicted !== null && (
          <Figure
            label="Model against your guess"
            value={against(improvement)}
            how={`Typical miss: your guess ${asTimes(times(gut))}, saved prediction ${asTimes(times(predicted))} (median of the same tasks).`}
          />
        )}
      </div>
      <p className="dim">
        Over {count} predicted {count === 1 ? 'task' : 'tasks'}, using what was saved before each
        one started.
      </p>
    </VStack>
  )
}

function Trend({ trend, window }: { trend: Insights['trend']; window: number }) {
  const points = trend.map((point, at) => ({
    id: String(at),
    day: day(point.at),
    off: times(point.error),
  }))
  return (
    <VStack as="section" gap={1.5} aria-label="Gut error">
      <Heading level={2} type="display-3">
        How far off your guesses are
      </Heading>
      <p className="dim">
        Median of your last {window} guesses at each point. 1.0× is spot on, 2.0× is double or half.
      </p>
      {points.length === 0 ? (
        <p className="dim">No finished, guessed tasks in this range yet.</p>
      ) : (
        <>
          <div className="chart" aria-hidden="true">
            <ResponsiveContainer width="100%" height={180}>
              <LineChart data={points} margin={{ top: 8, right: 16, bottom: 0, left: 0 }}>
                <CartesianGrid stroke={GRID} vertical={false} />
                <XAxis dataKey="id" tickFormatter={(id) => points[Number(id)]?.day ?? ''} />
                <YAxis
                  width={44}
                  domain={[1, (max: number) => Math.max(2, Math.ceil(max))]}
                  tickFormatter={asTimes}
                />
                <Tooltip
                  {...TIP}
                  formatter={(value) => [asTimes(value), 'Off by']}
                  labelFormatter={(id) => points[Number(id)]?.day}
                />
                <Line
                  dataKey="off"
                  stroke={INK}
                  strokeWidth={2}
                  dot={{ r: 4, fill: INK }}
                  isAnimationActive={false}
                />
              </LineChart>
            </ResponsiveContainer>
          </div>
          <div className="sr-only">
            <DataTable
              label="Gut error over time"
              columns={[
                { key: 'day', header: 'Finished' },
                { key: 'off', header: 'Off by' },
              ]}
              rows={points.map(({ id, day: finished, off }) => ({
                id,
                day: finished,
                off: asTimes(off),
              }))}
            />
          </div>
        </>
      )}
    </VStack>
  )
}

function Bias({ categories }: { categories: Insights['categories'] }) {
  if (categories.length === 0) return null
  const bars = categories.map((c) => ({
    id: c.category_id,
    name: c.name,
    ratio: times(c.median_r),
    count: String(c.count),
  }))
  return (
    <VStack as="section" gap={1.5} aria-label="Bias">
      <Heading level={2} type="display-3">
        Actual time against your guess
      </Heading>
      <p className="dim">
        Median per category. Past the 1.0× line it took longer than you guessed; short of it,
        less.
      </p>
      <div className="chart" aria-hidden="true">
        <ResponsiveContainer width="100%" height={bars.length * 32 + 32}>
          <BarChart
            data={bars}
            layout="vertical"
            margin={{ top: 0, right: 48, bottom: 0, left: 0 }}
          >
            <XAxis
              type="number"
              domain={[0, (max: number) => Math.max(2, Math.ceil(max))]}
              tickFormatter={asTimes}
            />
            <YAxis type="category" dataKey="name" width={120} />
            <Tooltip {...TIP} cursor={false} formatter={(value) => [asTimes(value), 'Took']} />
            <Bar
              dataKey="ratio"
              fill={INK}
              barSize={16}
              radius={[0, 4, 4, 0]}
              isAnimationActive={false}
            >
              <LabelList dataKey="ratio" position="right" formatter={asTimes} />
            </Bar>
            <ReferenceLine x={1} stroke="var(--color-text-primary)" strokeDasharray="4 3" />
          </BarChart>
        </ResponsiveContainer>
      </div>
      <div className="sr-only">
        <DataTable
          label="Bias by category"
          columns={[
            { key: 'name', header: 'Category' },
            { key: 'ratio', header: 'Took' },
            { key: 'count', header: 'Tasks' },
          ]}
          rows={bars.map((bar) => ({ ...bar, ratio: asTimes(bar.ratio) }))}
        />
      </div>
    </VStack>
  )
}

export default function InsightsOverview() {
  const [range, setRange] = useState<InsightsRange>('all')
  const { data, isError, refetch } = useQuery({
    queryKey: ['tasks', 'insights', range],
    queryFn: () => getInsights(range),
    placeholderData: keepPreviousData,
  })

  let body
  if (isError) {
    body = (
      <p role="alert" className="problem">
        Couldn't load your trends.{' '}
        <Button label="Try again" size="sm" onClick={() => void refetch()} />
      </p>
    )
  } else if (!data) {
    body = <p className="dim">Loading…</p>
  } else {
    body = (
      <>
        <Model model={data.model} />
        <Trend trend={data.trend} window={data.window} />
        <Bias categories={data.categories} />
      </>
    )
  }

  return (
    <VStack gap={4} paddingBlock={3}>
      <div>
        <SegmentedControl
          label="Range"
          size="sm"
          value={range}
          onChange={(next) => setRange(next as InsightsRange)}
        >
          {RANGES.map(([value, label]) => (
            <SegmentedControlItem key={value} value={value} label={label} />
          ))}
        </SegmentedControl>
      </div>
      {body}
    </VStack>
  )
}
