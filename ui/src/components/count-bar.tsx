import { cn } from "cn"
import { KINDS, sum } from "@/data/progress"
import type { Counts, RowKind } from "@/data/types"

export const KIND_COLOR: Record<RowKind, string> = { done: "bg-done", testing: "bg-testing", doing: "bg-doing", blocked: "bg-blocked", todo: "bg-todo" }

/** One bar for all rows of a to-do list. Progress of shadcn knows only one part, so this one is our own. */
export function CountBar({ counts, className }: { counts: Counts; className?: string }) {
  const all = sum(counts) || 1
  return (
    <div role="img" aria-label={KINDS.map((k) => `${counts[k.id]} ${k.name}`).join(", ")} className={cn("flex h-3 gap-0.5 overflow-hidden rounded-md", className)}>
      {KINDS.map((k) => counts[k.id] > 0 && <span key={k.id} className={cn("min-w-0.75", KIND_COLOR[k.id])} style={{ width: `${(counts[k.id] / all) * 100}%` }} />)}
    </div>
  )
}
