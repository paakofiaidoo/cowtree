import { cap } from "@/lib/text"
import type { Counts, Progress, RowKind, TestRun } from "./types"

export const KINDS: { id: RowKind; name: string }[] = [
  { id: "done", name: "done" },
  { id: "testing", name: "testing" },
  { id: "doing", name: "in progress" },
  { id: "blocked", name: "blocked" },
  { id: "todo", name: "to do" },
]
export const sum = (c: Counts) => KINDS.reduce((n, k) => n + c[k.id], 0)
export const percent = (c: Counts) => Math.floor((100 * c.done) / (sum(c) || 1))
export const total = (p: Progress): Counts =>
  p.products.reduce<Counts>((all, one) => ({ done: all.done + one.done, testing: all.testing + one.testing, doing: all.doing + one.doing, blocked: all.blocked + one.blocked, todo: all.todo + one.todo }), {
    done: 0,
    testing: 0,
    doing: 0,
    blocked: 0,
    todo: 0,
  })

export const RUN_STATE = { runs: "Runs", done: "Done", stopped: "Stopped" }
export const runName = (r: TestRun) =>
  cap(
    r.name
      .replace(/-?\d{4}-\d\d-\d\d(-\d+)?/g, "")
      .replace(/[/-]+/g, " ")
      .trim() || r.name,
  )
