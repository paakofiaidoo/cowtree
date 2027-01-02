import { splitFiles } from "@/lib/files"
import { projectOf } from "./pulls"
import { ago, cut, hour, said, titleOf } from "@/lib/text"
import type { Agent, HubState, Message, Mock, Task } from "./types"

export type Presence = "new" | "limit" | "on" | "quiet"
export const HUES = 18

export const agentOf = (s: HubState, name: string) => s.agents.find((a) => a.name === name)
export function nameOf(s: HubState, name: string) {
  if (name === "user") return "You"
  if (name === "all") return "everyone"
  if (name.startsWith("#")) return s.projects?.find((p) => "#" + p.key === name)?.name ?? name
  if (name === "system") return "The chat itself"
  if (!name) return "Nobody yet"
  return agentOf(s, name)?.alias || name
}
export const people = (s: HubState) => s.agents.filter((a) => a.status === "active")
export const presence = (a: Agent): Presence => (a.status === "invited" ? "new" : a.limit ? "limit" : a.active ? "on" : "quiet")
/** What the agent must still do. A card that waits for a check is not its work now. */
export const openWork = (s: HubState, name: string) => s.work.filter((t) => t.agent === name && t.status !== "done" && t.stage !== "check")

export function nowText(a: Agent) {
  const p = presence(a)
  if (p === "new") return "Not joined yet"
  if (p === "limit") return "At its limit until " + hour(a.limit!)
  return p === "on" ? "Working now" : "Last active " + ago(a.seen)
}
export function worksOn(s: HubState, a: Agent) {
  const mine = openWork(s, a.name)
  const t = mine.find((x) => x.stage === "progress") ?? mine[0]
  return t ? titleOf(t) : "No work written down"
}

type Base = { key: string; id: number; agent: string; text: string; label: string; at: number }
export type Need = Base & ({ kind: "yes" } | { kind: "ask"; options: string[] } | { kind: "mock"; mock: Mock })

/** What waits for the person, oldest first. */
export function needs(s: HubState, name?: string): Need[] {
  const mine = (x: { agent: string }) => !name || x.agent === name
  const text = (x: { agent: string; text: string }) => said(agentOf(s, x.agent), x.text)
  const out: Need[] = [
    ...s.requests.filter(mine).map((r) => ({ kind: "yes" as const, key: "yes" + r.id, id: r.id, agent: r.agent, text: text(r), label: "Wants your yes", at: r.at })),
    ...s.asks.filter(mine).map((r) => ({ kind: "ask" as const, key: "ask" + r.id, id: r.id, agent: r.agent, text: text(r), label: "Question", at: r.at, options: r.options })),
    ...s.mocks.filter((m) => m.status === "open" && mine(m)).map((m) => ({ kind: "mock" as const, key: "mock" + m.id, id: m.id, agent: m.agent, text: m.title, label: "Mock to look at", at: m.at, mock: m })),
  ]
  return out.sort((a, b) => a.at - b.at)
}

export type ReadTo = Record<string, number>
/** Answers of the agents that this browser did not show yet. */
export const fresh = (s: HubState, readTo: ReadTo, name?: string) =>
  s.messages.filter((m) => m.recipient === "user" && !m.ask && (!name || m.sender === name) && m.id > (readTo[m.sender] ?? 0))

/** What the chat list can show as new: only people have a chat, and a chosen project hides the others. */
export const freshIn = (s: HubState, readTo: ReadTo, project: string) =>
  fresh(s, readTo).filter((m) => {
    const a = agentOf(s, m.sender)
    return a?.status === "active" && (!project || a.project === project)
  })

/** The project of a message. One from before its seat had a project gets the one of now. */
export const projectIn = (s: HubState, m: Message) => m.project || agentOf(s, m.sender)?.project || agentOf(s, m.recipient)?.project || ""

/** A project shows its channel and every message from or to its seats. */
export const inRoom = (s: HubState, m: Message, room: string) =>
  room.startsWith("#") ? (m.sender !== "system" || !!m.pin) && ("#" + projectIn(s, m) === room || "#" + agentOf(s, m.recipient)?.project === room) :
  room === "all" ? m.sender !== "system" || m.recipient === "all" || !!m.pin : (m.sender !== "system" || !!m.pin) && (m.sender === room || m.recipient === room)

export const holder = (s: HubState, t: Task) => (t.agent ? agentOf(s, t.agent) : undefined)
export const firstLine = (s: HubState, m: Message, n: number) => {
  const { text, files } = splitFiles(said(agentOf(s, m.sender), m.text))
  return cut(text || files[0]?.name || "", n)
}

export const keyOf = (name: string) => projectOf(name.trim().split(" ")[0])
/** Who is in a project: the chats that belong to it, who has work there, and who wrote in its channel. */
export const inProject = (s: HubState, name: string, project: string) =>
  !project || agentOf(s, name)?.project === project || s.work.some((t) => t.agent === name && keyOf(t.product) === project) || s.messages.some((m) => m.sender === name && m.recipient === "#" + project)

const TOOLS: Record<string, string> = { claude: "Claude Code", "claude-code": "Claude Code", codex: "Codex", gemini: "Gemini CLI", kiro: "Kiro", cursor: "Cursor", files: "Files only" }
/** Which program the agent is. An agent that did not say it can still be known by its model. */
export const typeOf = (a: Agent) => (a.tool ? (TOOLS[a.tool.toLowerCase()] ?? a.tool) : a.model.startsWith("claude-") ? "Claude Code" : "Not known")

/** "claude-opus-5-6" is "Opus 5.6"; a name of another shape stays as it is. */
export function modelOf(a: Agent) {
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?$/.exec(a.model)
  if (!m) return a.model || "Not known"
  return `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? "." + m[3] : ""}`
}
