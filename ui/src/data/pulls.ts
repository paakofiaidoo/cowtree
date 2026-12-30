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
  deploys: "Merged, waits for the deploy",
  follows: "Merged, its run on main goes",
  hold: "Waits for your yes",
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

/** Repositories of one project start with the same word: fittaa-v1-web and fittaa-v1-app-user are "fittaa". */
export const projectOf = (repo: string) => repo.toLowerCase().split(/[-_.]/)[0] || repo.toLowerCase()
export const projectsOf = (pulls: Pulls | null) => {
  const count = new Map<string, number>()
  for (const p of pulls?.open ?? []) count.set(projectOf(p.repo), (count.get(projectOf(p.repo)) ?? 0) + 1)
  for (const p of pulls?.merged ?? []) if (!count.has(projectOf(p.repo))) count.set(projectOf(p.repo), 0)
  return [...count].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
}

export function pullsIn(s: HubState, pulls: Pulls | null, tab: PullTab, project = ""): Pull[] {
  if (!pulls) return []
  const own = (list: Pull[]) => (project ? list.filter((p) => projectOf(p.repo) === project) : list)
  if (tab === "merged") return own(pulls.merged)
  return own(pulls.open).filter((p) => {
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

export async function actPull(p: One & { head?: string }, what: "merge" | "close" | "queue" | "unqueue" | "fix" | "yes") {
  try {
    return await api.act("pull", { repo: p.repo, number: p.number, what, head: p.head ?? "" })
  } finally {
    await Promise.all([load(), refresh("pulls", true)])
  }
}

export async function switchQueue(repo: string, on: boolean) {
  try {
    return await api.act("queue", { repo, on })
  } finally {
    await load()
  }
}

/** A money or sign-in hold waits for a lead's check, not for the person. */
export const forALead = (q: Queued) => q.hold === "money" || q.hold === "sign-in or security"
