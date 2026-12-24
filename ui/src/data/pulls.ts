import { allWork, keyIn, linkOf } from "@/lib/text"
import { needs } from "./agents"
import { api } from "./api"
import { load, refresh } from "./hub"
import type { HubState, Pull, Pulls, PullState, Queued, QueueState } from "./types"

export type PullTab = PullState | "you"
export const keyOfPull = (p: Pull) => keyIn(p.branch) || keyIn(p.title)

export const PULL_STATE: Record<PullTab, { name: string; tone: "ok" | "destructive" | "secondary" | "wait" }> = {
  ready: { name: "Ready to merge", tone: "ok" },
  you: { name: "Waits for you", tone: "wait" },
  bad: { name: "Checks failed", tone: "destructive" },
  conflict: { name: "Conflict", tone: "destructive" },
  runs: { name: "Checks run", tone: "secondary" },
  open: { name: "No checks yet", tone: "secondary" },
  draft: { name: "Draft", tone: "secondary" },
  merged: { name: "Merged", tone: "ok" },
}
export const QUEUE_STATE: Record<QueueState, string> = {
  waits: "Waits its turn",
  updates: "Gets the newest main",
  checks: "Waits for green checks",
  merges: "Merges now",
  stopped: "Stopped",
}

/** A pull request waits for the person when an open question names it. */
export function stateOfPull(s: HubState, p: Pull): PullTab {
  if (p.state === "merged") return "merged"
  const near = new RegExp("(?:^|[\\s(])([\\w-]+)[ #]+" + p.number + "\\b", "i")
  const named = needs(s).some((n) => {
    if (n.kind === "mock") return false
    const m = n.text.match(near)
    return n.text.includes(p.url) || (!!m && p.repo.toLowerCase().split(/[-_.]/).includes(m[1].toLowerCase()))
  })
  return named ? "you" : p.state
}

export function pullsIn(s: HubState, pulls: Pulls | null, tab: PullTab): Pull[] {
  if (!pulls) return []
  if (tab === "merged") return pulls.merged
  return pulls.open.filter((p) => {
    const state = stateOfPull(s, p)
    return tab === "open" || state === tab || (tab === "bad" && state === "conflict")
  })
}
export const mergedToday = (pulls: Pulls) => pulls.merged.filter((p) => new Date(p.at).toDateString() === new Date().toDateString()).length

export function agentOfPull(s: HubState, p: Pull) {
  const key = keyOfPull(p)
  return allWork(s).find((t) => t.agent && (linkOf(t) === p.url || (key && [t.text, ...t.log.map((l) => l.text)].join(" ").includes(key))))?.agent ?? ""
}

/** An agent has the conflict of this pull request as open work. */
export const inRepair = (s: HubState, p: Pull) => s.work.some((t) => t.text.startsWith("Repair the conflict of ") && linkOf(t) === p.url)

type One = Pick<Pull, "repo" | "number">
export const pullName = (p: One) => `${p.repo} ${p.number}`
export const queued = (s: HubState, p: One): Queued | undefined => s.queue?.find((q) => q.repo === p.repo && q.number === p.number)

export async function actPull(p: One & { head?: string }, what: "merge" | "close" | "queue" | "unqueue" | "fix") {
  try {
    return await api.act("pull", { repo: p.repo, number: p.number, what, head: p.head ?? "" })
  } finally {
    await Promise.all([load(), refresh("pulls", true)])
  }
}
