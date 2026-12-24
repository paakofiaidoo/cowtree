import { useSyncExternalStore } from "react"
import { ago, hour } from "@/lib/text"

let tick = 0
const listeners = new Set<() => void>()
setInterval(() => {
  tick++
  listeners.forEach((fn) => fn())
}, 15_000)
const subscribe = (fn: () => void) => {
  listeners.add(fn)
  return () => void listeners.delete(fn)
}
export const useTick = () => useSyncExternalStore(subscribe, () => tick)

const full = (t: number) => new Date(t * 1000).toLocaleString()

export function Ago({ at, className }: { at: number; className?: string }) {
  useTick()
  return (
    <time title={full(at)} className={className}>
      {ago(at)}
    </time>
  )
}

export function Hour({ at, className }: { at: number; className?: string }) {
  return (
    <time title={full(at)} className={className}>
      {hour(at)}
    </time>
  )
}
