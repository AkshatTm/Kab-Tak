import { Heading } from '@astryxdesign/core/Heading'
import { VStack } from '@astryxdesign/core/VStack'
import type { Reveal as Prediction } from '../api/client'
import { formatMinutes } from '../card/cardState'
import { formatActual, formatRatio } from '../timer/time'
import DataTable, { type Column } from './DataTable'

const COLUMNS: Column[] = [
  { key: 'title', header: 'Last similar tasks' },
  { key: 'guess', header: 'Guess', width: 96, end: true },
  { key: 'actual', header: 'Actual', width: 96, end: true },
  { key: 'ratio', header: 'Ratio', width: 72, end: true },
]

const minutes = (value: number) => formatMinutes(Math.round(value))

/** The one moment the model speaks: after the guess is saved (SPEC 1.6). */
export default function Reveal({ prediction, guess }: { prediction: Prediction; guess: number }) {
  const { category, point_min, low_min, high_min, done_count, recent } = prediction
  return (
    <VStack gap={1.5} className="reveal">
      <Heading level={3} type="display-3">
        Likely {minutes(point_min)} ({minutes(low_min)} – {minutes(high_min)})
      </Heading>
      <p className="dim">
        {prediction.model_level === 'C'
          ? `Based on your past guesses in ${category} and your pace on parts like these.`
          : `Your guess × ${(point_min / guess).toFixed(1)}, learned from ${done_count} finished ${category} tasks. The range is where your past misses mostly fell.`}
      </p>
      <DataTable
        label={`Last finished ${category} tasks`}
        columns={COLUMNS}
        rows={recent.map((task) => ({
          id: task.task_id,
          title: task.title,
          guess: formatMinutes(task.estimate_min),
          actual: formatActual(task.active_min),
          ratio: formatRatio(task.active_min, task.estimate_min),
        }))}
      />
    </VStack>
  )
}
