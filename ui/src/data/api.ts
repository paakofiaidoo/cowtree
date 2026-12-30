import type { Upload } from "./types"
import type { Actions, Done, Example, Hit, HubState, Me, Progress, Pulls, Report, Terminals, Tests } from "./types"

export class SignedOut extends Error {}

let onSignedOut = () => {}
export const whenSignedOut = (fn: () => void) => void (onSignedOut = fn)

async function ask<T>(path: string, data?: object): Promise<T> {
  const r = await fetch(path, data ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data) } : {})
  const body = await r.json().catch(() => null)
  if (r.status === 401) {
    onSignedOut()
    throw new SignedOut("Sign in again with your PIN.")
  }
  if (!body) throw new Error("The page did not answer. Try again.")
  if (!r.ok) throw new Error(body.error || "It did not work. Try again.")
  return body as T
}

export const api = {
  me: () => ask<Me>("/api/me"),
  pin: (pin: string) => ask<Done>("/api/pin", { pin }),
  state: () => ask<HubState>("/api/state"),
  terms: (name: string) => ask<Terminals>("/api/terms?name=" + encodeURIComponent(name)),
  pulls: () => ask<Pulls>("/api/pulls"),
  progress: () => ask<Progress>("/api/progress"),
  tests: () => ask<Tests>("/api/tests"),
  report: (id: number) => ask<Report>("/api/test?id=" + id),
  examples: () => ask<{ guide: string; examples: Example[] }>("/api/examples"),
  search: (q: string) => ask<Hit[]>("/api/search?q=" + encodeURIComponent(q)),
  act: <K extends keyof Actions>(what: K, data: Actions[K]) => ask<Done>("/api/" + what, data),
}

/** One file of a chat message: the bytes go up first, the message names them after. */
export async function upload(data: Blob, name: string): Promise<Upload> {
  const r = await fetch("/api/file?name=" + encodeURIComponent(name), { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body: data })
  const said = (await r.json().catch(() => null)) as { file?: string; error?: string } | null
  if (!r.ok || !said?.file) throw new Error(said?.error ?? "The file did not go up.")
  return { file: said.file, name }
}
