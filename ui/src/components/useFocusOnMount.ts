import { useEffect, useState, type RefObject } from 'react'

export function useFocusOnMount(target: RefObject<HTMLElement | null>, wanted?: boolean) {
  const [first] = useState(wanted)
  useEffect(() => {
    if (first) target.current?.focus()
  }, [first, target])
}
