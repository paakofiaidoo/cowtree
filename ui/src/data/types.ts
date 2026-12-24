export type Stage = "backlog" | "todo" | "mocking" | "approval" | "questions" | "progress" | "needtest" | "testing" | "blocked" | "done"

export type Agent = {
  n: number
  name: string
  alias: string
  role: string
  tool: string
  model: string
  status: "active" | "invited"
  seen: number | null
  grants: string
  /** Joined without a code and not confirmed yet. */
  own?: string
  limit: number | null
  active: boolean
  points: number
  first: number
  false: number
}

export type Message = {
  id: number
  sender: string
  recipient: string
  text: string
  ask: number
  closed: number
  at: number
  options: string[]
  read: number
}

export type Ask = { id: number; agent: string; text: string; options: string[]; at: number }
export type Request = { id: number; agent: string; text: string; at: number }
export type Answered = Request & { status: "approved" | "denied" }
export type LogLine = { actor: string; what: string; text: string; at: number }

export type Task = {
  id: number
  agent: string
  giver: string
  text: string
  status: "open" | "done" | "back" | "accepted"
  at: number
  stage: Stage
  pos: number
  title: string
  product: string
  link: string
  percent: string | number
  urgent: string | number
  log: LogLine[]
}

export type NoteKind = "state" | "rule" | "decision" | "learning"
export type Note = { id: number; kind: NoteKind; topic: string; text: string; author: string; at: number }
export type MockStatus = "open" | "approved" | "changes" | "changing" | "disapproved"
export type Mock = { id: number; agent: string; title: string; file: string; token: string; status: MockStatus; version: number; at: number; note?: string; answered?: number; gone?: boolean; past?: { version: number; status: MockStatus; note: string; at: number }[] }
export type FileLock = { path: string; agent: string; until: number }
export type Command = { agent: string; term: string; command: string; rc: string; at: number }

export type Wake = { agent: string; command: string; allowed: boolean; on: boolean; tries: number; last: number; result: string }

export type Ownerless = { id: number; agent: string; why: "limit" | "silent"; until?: string; seen?: number | null }

export type HubState = {
  /** Tokens of today, only for agents whose tool writes them down. */
  tokens?: Record<string, number>
  wakes?: Wake[]
  wake_stopped?: boolean
  self_join_off?: boolean
  ownerless?: Ownerless[]
  now: number
  asks: Ask[]
  health: number
  idle: number
  requests: Request[]
  answered: Answered[]
  work: Task[]
  past: Task[]
  stages: [Stage, string][]
  switch: { pings?: number; offer?: string }
  agents: Agent[]
  messages: Message[]
  total: number
  notes: Note[]
  mocks: Mock[]
  locks: FileLock[]
  runs: Command[]
  /** Pull requests that merge by themselves, first to last. */
  queue?: Queued[]
}

export type PullState = "ready" | "bad" | "conflict" | "runs" | "draft" | "open" | "merged"
export type Pull = { repo: string; number: number; title: string; url: string; branch: string; state: PullState; at: string; head?: string }
export type QueueState = "waits" | "updates" | "checks" | "merges" | "stopped"
export type Queued = { repo: string; number: number; title: string; url: string; state: QueueState; why: string; at: number }
export type Pulls = { open: Pull[]; merged: Pull[]; total: number; error: string; at: number }

export type RowKind = "done" | "testing" | "doing" | "blocked" | "todo"
export type Counts = Record<RowKind, number>
export type Product = Counts & { name: string; rows: Record<"doing" | "testing" | "blocked", string[]> }
export type TestRun = { name: string; at: number; state: "runs" | "done" | "stopped"; percent: number | null; issues: number | null; now: string; text: string }
export type Progress = { todo: boolean; tests: boolean; products: Product[]; runs: TestRun[] }

export type Hit = { kind: string; head: string; text: string; at: number | null }
export type Me = { known: boolean; pin: boolean }
export type Done = { ok: true; said?: string }

export type Actions = {
  answer: { id: number; text: string }
  decide: { id: number; yes: boolean; text: string }
  say: { text: string; to: string }
  order: { text: string; to: string }
  invite: { name: string; tool: string; lead: boolean }
  mock: { id: number; what: "approve" | "changes" | "comment" | "disapprove"; text: string }
  remove: { name: string }
  alias: { name: string; alias: string }
  pull: { repo: string; number: number; what: "merge" | "close" | "queue" | "unqueue"; head: string }
  idle: { hours: number }
  selfjoin: { on: boolean }
  confirm: { name: string }
  move: { id: number; stage: Stage; before: number | null }
  add: { text: string; stage: Stage; product: string }
  health: Record<string, never>
  wake: { name: string; what: "text" | "show" | "now" | "on" | "off" | "allow" | "set" | "reset" | "stop" | "go"; command?: string }
}
