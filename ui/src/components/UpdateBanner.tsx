import { Button } from '@astryxdesign/core/Button'
import { HStack } from '@astryxdesign/core/HStack'
import { useEffect, useState } from 'react'
import { checkUpdate, installUpdate } from '../desktop'

export default function UpdateBanner() {
  const [version, setVersion] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  useEffect(() => {
    void checkUpdate().then(setVersion)
  }, [])

  async function install() {
    setBusy(true)
    setProblem(null)
    try {
      await installUpdate()
    } catch (error) {
      setProblem(String(error))
    }
    setBusy(false)
  }

  if (!version) return null
  return (
    <HStack gap={2} vAlign="center" wrap="wrap" paddingBlock={2} paddingInline={4}>
      <span role="status">{busy ? 'Downloading…' : `Kab Tak ${version} is available.`}</span>
      <Button
        label="Install and restart"
        size="sm"
        isDisabled={busy}
        onClick={() => void install()}
      />
      <Button
        label="Later"
        variant="ghost"
        size="sm"
        isDisabled={busy}
        onClick={() => setVersion(null)}
      />
      {problem && (
        <span role="alert" className="problem">
          {problem}
        </span>
      )}
    </HStack>
  )
}
