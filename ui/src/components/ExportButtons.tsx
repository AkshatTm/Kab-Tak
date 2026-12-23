import { Button } from '@astryxdesign/core/Button'
import { HStack } from '@astryxdesign/core/HStack'
import { useState } from 'react'
import { getExport, type ExportFormat } from '../api/client'
import { inDesktop, saveExport } from '../desktop'

const FILES: Record<ExportFormat, string> = {
  json: 'kabtak-export.json',
  csv: 'kabtak-export-csv.zip',
}

async function save(format: ExportFormat): Promise<string> {
  const file = await getExport(format)
  if (inDesktop()) {
    return `Saved to ${await saveExport(format, new Uint8Array(await file.arrayBuffer()))}`
  }
  const link = document.createElement('a')
  link.href = URL.createObjectURL(file)
  link.download = FILES[format]
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
  return `Downloaded ${FILES[format]}.`
}

export default function ExportButtons() {
  const [said, setSaid] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function run(format: ExportFormat) {
    setBusy(true)
    setSaid('')
    setProblem(null)
    try {
      setSaid(await save(format))
    } catch (error) {
      setProblem(`Export failed: ${error instanceof Error ? error.message : String(error)}`)
    }
    setBusy(false)
  }

  return (
    <HStack gap={2} vAlign="center" wrap="wrap" paddingBlock={3}>
      <span className="dim">All your data:</span>
      <Button label="Export JSON" size="sm" isDisabled={busy} onClick={() => void run('json')} />
      <Button label="Export CSV" size="sm" isDisabled={busy} onClick={() => void run('csv')} />
      <span role="status">{said}</span>
      {problem && (
        <span role="alert" className="problem">
          {problem}
        </span>
      )}
    </HStack>
  )
}
