export type Stage = "backlog" | "todo" | "mocking" | "approval" | "questions" | "progress" | "failed" | "check" | "needtest" | "testing" | "blocked" | "done"

export type Agent = {
  n: number
  name: string
  alias: string
  role: string
  /** The project this chat belongs to, and how it got it. */
  project?: string
  project_by?: "chosen" | "work" | "name"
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

/** Where a comment of the design editor stands; `done` is on the answer to it. */
export type Pin = { file: string; thread: string; node: string; page: string; layer: string; text: string; done?: boolean }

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
  /** The id of the message it answers. */
  reply_to?: number | null
  /** The key of the project it belongs to, or "". */
  project: string
  pin?: Pin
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
  /** The order this task was made from. */
  source?: string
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
export type Mock = { id: number; agent: string; title: string; file: string; product: string; token: string; status: MockStatus; version: number; at: number; note?: string; answered?: number; gone?: boolean; drafts?: { version: number; screen: string; status: "" | "ok" | "change"; note: string; sent?: boolean }[]; past?: { version: number; status: MockStatus; note: string; at: number }[] }
export type FileLock = { path: string; agent: string; until: number }
export type Command = { agent: string; term: string; command: string; rc: string; at: number }

export type Wake = { agent: string; command: string; allowed: boolean; on: boolean; tries: number; last: number; result: string }

export type Ownerless = { id: number; agent: string; why: "limit" | "silent"; until?: string; seen?: number | null }

export type HubState = {
  /** Tokens of today, only for agents whose tool writes them down. */
  tokens?: Record<string, number>
  models?: Record<string, number>
  context?: Record<string, number>
  quota?: { name: string; week: number | null; five: number | null; context: number | null; at: number }[]
  wakes?: Wake[]
  wake_stopped?: boolean
  projects?: { key: string; name: string }[]
  /** The chat that a phone may send photos to now. */
  phone?: { room: string; seen: boolean; sent: number }
  stopped?: number
  standin?: string
  backup?: { at?: number; files?: number; left?: string[]; error?: string | null }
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
  queues?: QueueRepo[]
  merged_by?: Record<string, MergedBy>
  watches?: Watch[]
  version?: string
}

export type PullState = "ready" | "bad" | "conflict" | "runs" | "draft" | "open" | "merged"
export type Pull = { repo: string; number: number; title: string; url: string; branch: string; state: PullState; at: string; head?: string; base?: string; deploy?: string }
export type QueueState = "waits" | "updates" | "checks" | "merges" | "deploys" | "follows" | "hold" | "stopped"
export type Queued = { repo: string; number: number; title: string; url: string; state: QueueState; why: string; at: number; agent?: string; task?: number; proof?: string; hold?: string; head?: string; read?: string }
/** The switch of one repository. `red` names the branch that a merge left red: the queue waits until it is green. */
export type QueueRepo = { repo: string; on: boolean; red: string }
export type MergedBy = { agent: string; deploy: string }
export type Pulls = { open: Pull[]; merged: Pull[]; total: number; error: string; at: number }

export type Watch = {
  branch: string
  flow: string
  label: string
  tally: string
  task: number
  id: number
  agent: string
  repo: string
  kind: string
  number: number
  title: string
  url: string
  next: string
  state: string
  why: string
  at: number
  ended: number | null
}

export type StepState = "waits" | "runs" | "passed" | "failed" | "stopped"
export type ScriptRun = {
  id: number
  project: string
  name: string
  parts: { name: string; state: StepState }[]
  who: string
  state: "waits" | "runs" | "passed" | "failed" | "stopped" | "lost"
  at: number
  started: number | null
  ended: number | null
  result: { passed: number; failed: number; skipped: number ; of?: number } | null
  /** What the run keeps busy: the runs of one line wait for each other. */
  line: string
}
export type Script = {
  name: string
  about: string
  command: string
  one: string
  parts: string[]
  /** The phone that is not there: "android", "iphone" or "". */
  missing: string
  digest: string
  /** The person has not run this command yet, or it changed. */
  fresh: boolean
  usual: number | null
  last: ScriptRun | null
}
export type ScriptProject = { name: string; file: string; tests: Script[] }
export type Tests = { root: string; projects: ScriptProject[]; without: string[]; runs: ScriptRun[] }
export type Report = ScriptRun & { failures: string[]; end: string; pictures: string[]; token: string; folder: string }
export type Example = { id: string; name: string; about: string; with: string }

export type RowKind = "done" | "testing" | "doing" | "blocked" | "todo"
export type Counts = Record<RowKind, number>
export type Product = Counts & { name: string; rows: Record<"doing" | "testing" | "blocked", string[]> }
export type TestRun = { name: string; at: number; state: "runs" | "done" | "stopped"; percent: number | null; issues: number | null; now: string; text: string }
export type Progress = { todo: boolean; tests: boolean; products: Product[]; runs: TestRun[] }

export type Hit = { kind: string; head: string; text: string; at: number | null }
export type Me = { known: boolean; pin: boolean }
export type Done = { ok: true; said?: string; code?: PhoneCode }

/** A code to scan, as squares of an SVG path. */
export type PhoneCode = { url: string; size: number; path: string }

export type Actions = {
  answer: { id: number; text: string }
  decide: { id: number; yes: boolean; text: string }
  give: { id: number; to: string }
  say: { text: string; to: string; everyone?: boolean; files?: Upload[] }
  order: { text: string; to: string }
  phone: { what: "open"; room: string } | { what: "stop" }
  invite: { name: string; tool: string; lead: boolean }
  mock: { id: number; what: "approve" | "changes" | "comment" | "disapprove" | "send"; text: string }
  remove: { name: string }
  alias: { name: string; alias: string }
  project: { name: string; project: string }
  pull: { repo: string; number: number; what: "merge" | "close" | "queue" | "unqueue" | "fix" | "yes"; head: string }
  queue: { repo: string; on: boolean }
  test:
    | { what: "run"; project: string; name: string; parts: string[]; seen: string }
    | { what: "stop" | "repair"; id: number }
    | { what: "ask"; project: string }
    | { what: "copy"; example: string; project: string }
  out: Record<string, never>
  comment: { id: number; text: string }
  unwatch: { id: number }
  idle: { hours: number }
  stop: { on: boolean }
  standin: { name: string }
  selfjoin: { on: boolean }
  confirm: { name: string }
  role: { name: string; role: "master" | "lead" | "agent" }
  move: { id: number; stage: Stage; before: number | null }
  add: { text: string; stage: Stage; product: string }
  health: Record<string, never>
  term: { name: string; id: number }
  wake: { name: string; what: "text" | "show" | "now" | "on" | "off" | "allow" | "set" | "reset" | "stop" | "go"; command?: string }
}

/** A piece of a line and its colour. */
export type Piece = [text: string, colour: "" | "who" | "ok" | "bad" | "warn" | "info" | "dim"]
export type Terminal = { name: string; id: number; agent: string; command: string; rc: string; at: number; ended: number | null }
export type Terminals = { tmux: boolean; list: Terminal[]; name: string; lines: Piece[][] }

export type Upload = { file: string; name: string }
