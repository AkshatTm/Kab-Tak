import { TextInput } from '@astryxdesign/core/TextInput'
import { useState, type ComponentProps } from 'react'

type Props = Omit<ComponentProps<typeof TextInput>, 'value' | 'onChange'> & {
  value: number | null
  onChange: (value: number | null) => void
}

const parse = (text: string) => (text.trim() === '' ? null : Number(text))

/** A number typed as text: keeps “1.” while typing, and the wheel cannot change it. */
export default function NumberText({ value, onChange, ...rest }: Props) {
  const [text, setText] = useState(() => (value == null || Number.isNaN(value) ? '' : String(value)))
  const shown = Object.is(parse(text), value) ? text : value == null || Number.isNaN(value) ? '' : String(value)
  return (
    <TextInput
      inputMode="decimal"
      {...rest}
      value={shown}
      onChange={(next) => {
        setText(next)
        onChange(parse(next))
      }}
    />
  )
}
