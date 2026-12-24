import type { Agent, HubState, Task } from "@/data/types"

export const cut = (text: string, n: number) => {
  const t = text.replace(/\s+/g, " ").trim()
  return t.length > n ? t.slice(0, n - 1) + "\u2026" : t
}
export const cap = (s: string) => (s ? s[0].toUpperCase() + s.slice(1) : s)
export const plural = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`

export const hour = (t: number) => new Date(t * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" })
export function ago(t: number | null) {
  if (!t) return "never"
  const s = Math.max(0, Date.now() / 1000 - t)
  if (s < 60) return "just now"
  if (s < 3600) return Math.floor(s / 60) + " min ago"
  if (s < 86400) return Math.floor(s / 3600) + " h ago"
  return new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" })
}
export function dayName(t: number) {
  const d = new Date(t * 1000)
  if (d.toDateString() === new Date().toDateString()) return "Today"
  return d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })
}

/** Agents start a message with their own name tag; the bubble shows the name already. */
export function said(agent: Agent | undefined, text: string) {
  const tag = text.match(/^([\w-]{2,32}):\s+(?=\S)/)
  return tag && agent && [agent.name, agent.alias.toLowerCase(), agent.role].includes(tag[1].toLowerCase()) ? text.slice(tag[0].length) : text
}

const KEY = /\b(?!UTF-|ISO-|SHA-)[A-Z][A-Z0-9]+(?:-[A-Z]+)*-\d+\b/
export const keyIn = (s: string) => s.match(KEY)?.[0] ?? ""
export const linkOf = (t: Task) => (/^https?:\/\//.test(t.link) ? t.link : (t.text.match(/https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/pull\/\d+/)?.[0] ?? ""))
export const keyOf = (t: Task) => keyIn(t.text) || keyIn(linkOf(t)) || "Task " + t.id
export const titleOf = (t: Task) => t.title || cut(t.text.match(/^[^\n]{24,}?(?=[.!?:;] |\n|$)/)?.[0] ?? t.text, 90)
export function restOf(t: Task) {
  const head = titleOf(t)
  if (t.title && !t.text.startsWith(t.title)) return t.text
  return head.endsWith("\u2026") ? "" : t.text.slice(head.length).replace(/^[\s.,;:!?]+/, "")
}
export function linkName(url: string) {
  const m = url.match(/github\.com\/[\w.-]+\/([\w.-]+)\/pull\/(\d+)/)
  return m ? `${m[1]} ${m[2]}` : url.split("/").pop() || "Link"
}

export const allWork = (s: HubState) => s.work.concat(s.past)
