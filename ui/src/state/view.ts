import { createStore, saved } from "@/data/store"
import { hub, live } from "@/data/hub"
import { agentOf, fresh, needs, type ReadTo } from "@/data/agents"
import type { Hit, Pull, Stage } from "@/data/types"
import type { PullTab } from "@/data/pulls"
import { clearNotes } from "./forms"

export const PAGES = {
  home: "Dashboard",
  chat: "Chat",
  you: "For you",
  work: "Work",
  prs: "Pull requests",
  tests: "Tests",
  prog: "Progress",
  design: "Design",
  agents: "Agents",
  terms: "Terminals",
  memory: "Rules and memory",
  add: "Add an agent",
} as const
export type Page = keyof typeof PAGES
export type RulesTab = "rule" | "state" | "learning" | "test"
export type DesignTab = "approve" | "files" | "all"
export type ListTab = "all" | "on" | "wait"
export type PullAsk = { what: "merge" | "close" | "queue" | "fix"; pull: Pull }

type View = {
  page: Page
  room: string
  /** On a phone the chat shows the list or the room. */
  show: "list" | "room"
  listTab: ListTab
  query: string
  hits: Hit[] | null
  mock: number
  designTab: DesignTab
  task: number
  adding: Stage | ""
  byAgent: string
  byProduct: string
  project: string
  words: string
  orders: boolean
  pullTab: PullTab
  pullProject: string
  pullAsk: PullAsk | null
  rulesTab: RulesTab
  readTo: ReadTo
  hidden: string[]
}

const pageOf = (hash: string): Page => {
  // the Mocks page is part of Design now, and old links still work
  const name = hash.slice(1).split("/")[0].replace(/^mocks$/, "design")
  return name in PAGES ? (name as Page) : "home"
}
/** "#work/12" opens the card of task 12. */
const cardOf = (hash: string) => Number(/^#work\/(\d+)$/.exec(hash)?.[1]) || null
function readSaved(): ReadTo {
  try {
    return JSON.parse(saved.get("read") || "{}") || {}
  } catch {
    return {}
  }
}

export const view = createStore<View>({
  page: pageOf(location.hash),
  room: "all",
  show: "list",
  listTab: "all",
  query: "",
  hits: null,
  mock: 0,
  designTab: "approve",
  task: cardOf(location.hash) ?? 0,
  adding: "",
  byAgent: "",
  byProduct: "",
  project: saved.get("project") || "",
  words: "",
  orders: false,
  pullTab: "open",
  pullProject: "",
  pullAsk: null,
  rulesTab: "rule",
  readTo: readSaved(),
  hidden: (saved.get("widgets") || "").split(",").filter(Boolean),
})

export function openPage(page: Page) {
  clearNotes()
  const waits = page === "you" ? needs(hub())[0] : undefined
  view.set({ page, show: "list", mock: 0, hits: null, query: "", ...(waits ? { room: waits.agent } : {}) })
  if (location.hash.slice(1) !== page) history.replaceState(null, "", "#" + page)
}

export function openPulls(pullTab: PullTab) {
  openPage("prs")
  view.set({ pullTab, pullProject: "" })
}

export function openChat(room: string, page: "chat" | "you" = "chat") {
  if (view.get().page !== page) openPage(page)
  clearNotes()
  view.set({ room, show: "room", hits: null, query: "", task: 0 })
  markRead()
}

export function openMock(id: number) {
  openPage("design")
  view.set({ mock: id, task: 0 })
}

export function setHidden(hidden: string[]) {
  view.set({ hidden })
  saved.set("widgets", hidden.join(","))
}

/** The room that is really there: an agent or a project can go while its chat is open. */
export const roomOf = (room: string) =>
  room === "all" || agentOf(hub(), room)?.status === "active" || hub().projects?.some((p) => "#" + p.key === room) ? room : "all"

export function markRead() {
  const v = view.get()
  if ((v.page !== "chat" && v.page !== "you") || v.room === "all" || v.hits || document.hidden) return
  if (v.show !== "room" && innerWidth < 768) return
  const s = live.get().state
  const last = s && fresh(s, v.readTo, v.room).at(-1)
  if (!last) return
  const readTo = { ...v.readTo, [v.room]: last.id }
  view.set({ readTo })
  saved.set("read", JSON.stringify(readTo))
}

addEventListener("hashchange", () => {
  const page = pageOf(location.hash)
  if (page !== view.get().page) openPage(page)
  const card = cardOf(location.hash)
  if (card) view.set({ task: card })
})

/** One project for chat, work, pull requests and tests. */
export function setProject(project: string) {
  saved.set("project", project)
  view.set({ project, byProduct: "", pullProject: "", ...(view.get().room.startsWith("#") ? { room: "all" } : {}) })
}
