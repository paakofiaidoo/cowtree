import { allWork } from "@/lib/text"
import { needs, type Need } from "./agents"
import { act, live, load } from "./hub"
import type { HubState, Stage, Task } from "./types"

/** An order of the person that no seat holds. It is not a task and stands in its own list. */
export const isOrder = (t: Task) => t.giver === "user" && !t.agent && t.stage === "todo"

export type Filter = { agent?: string; product?: string; words?: string; orders?: boolean }
export type Column = { id: Stage; name: string; waits: Need[]; tasks: Task[] }

/** The person cannot start work in these: they fill by themselves. */
export const canAdd = (stage: Stage) => !["approval", "questions", "failed", "check", "done"].includes(stage)

export function columns(s: HubState, { agent = "", product = "", words = "", orders = false }: Filter = {}): Column[] {
  const find = words.toLowerCase().split(/\s+/).filter(Boolean)
  const has = (text: string) => find.every((w) => text.toLowerCase().includes(w))
  const tasks = allWork(s).filter((t) => !isOrder(t) && (!agent || t.agent === agent) && (!product || t.product === product) && (!orders || t.giver === "user") && has(`${t.title} ${t.text} ${t.product} task ${t.id}`))
  const waits = product || orders ? [] : needs(s, agent || undefined).filter((n) => has(n.text))
  return s.stages.map(([id, name]) => ({
    id,
    name,
    waits: waits.filter((n) => (id === "approval" ? n.kind !== "ask" : id === "questions" && n.kind === "ask")),
    tasks: tasks.filter((t) => t.stage === id),
  }))
}

/** Shows the card in its new place at once, then tells the server. A refusal brings the true state back. */
export async function moveTask(id: number, stage: Stage, before: number | null) {
  const s = live.get().state!
  const task = allWork(s).find((t) => t.id === id)
  if (!task) return
  const work = s.work.filter((t) => t.id !== id)
  const at = work.findIndex((t) => t.id === before)
  work.splice(before && at >= 0 ? at : work.length, 0, { ...task, stage })
  live.set({ state: { ...s, work, past: s.past.filter((t) => t.id !== id) } })
  try {
    return await act("move", { id, stage, before })
  } catch (e) {
    await load()
    throw e
  }
}
