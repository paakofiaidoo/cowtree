import { useEffect, useState } from "react"

const wide = matchMedia("(min-width: 1240px)")

/** Wide screens show names in the menu, narrow ones only icons. */
export function useSidebarOpen() {
  const [open, setOpen] = useState(wide.matches)
  useEffect(() => {
    const follow = () => setOpen(wide.matches)
    wide.addEventListener("change", follow)
    return () => wide.removeEventListener("change", follow)
  }, [])
  return [open, setOpen] as const
}
