import { useCallback, useEffect, useState } from "react"
import { createStore } from "./store"

export type DesignFile = { path: string; size: number; at: number; mocks: number[] }
/** `failed`: there was no answer yet; the page asks again by itself. */
export type Designs = { failed?: boolean; installed: boolean; files: DesignFile[]; changes: { who: string; what: string; at: number }[] }

/** The open editor: the file and its address with a ticket. */
export type Spot = { thread: string; node: string }
export const editing = createStore<{ file: string; url: string; spot: Spot | null; mock: number }>({ file: "", url: "", spot: null, mock: 0 })

async function ask<T>(path: string, data?: object): Promise<T> {
  const r = await fetch(path, data ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data) } : {})
  const body = await r.json().catch(() => null)
  if (!r.ok || !body) throw new Error(body?.error || "It did not work. Try again.")
  return body as T
}

export function useDesigns() {
  const [designs, setDesigns] = useState<Designs | null>(null)
  const load = useCallback(() => void ask<Designs>("/api/design").then(setDesigns, () => setDesigns((d) => d ?? { failed: true, installed: false, files: [], changes: [] })), [])
  useEffect(() => {
    load()
    const timer = setInterval(() => document.hidden || load(), 5000)
    return () => clearInterval(timer)
  }, [load])
  return designs
}

/** Goes to a comment. The open file stays open, so its unsaved edits stay too. */
export async function openSpot(file: string, { thread, node }: Spot) {
  const now = editing.get().file
  if (now && now !== file && (await hasUnsaved())) throw new Error(`${fileName(now)} has edits that are not saved. Save it first.`)
  if (now === file) return editing.set({ spot: { thread, node } })
  const { url } = await ask<{ url: string }>("/api/design/open", { path: file })
  editing.set({ file, url: `${url}&${new URLSearchParams({ thread, node })}`, spot: null })
}

export async function openDesign(file: string, mock = 0) {
  const { url } = await ask<{ url: string }>("/api/design/open", { path: file })
  editing.set({ file, url, spot: null, mock })
}

/** Asks the open editor. Undefined: no answer in time. */
function askEditor(what: "unsaved" | "save", most: number): Promise<boolean | undefined> {
  const frame = document.querySelector<HTMLIFrameElement>("iframe[data-design]")?.contentWindow
  const { url } = editing.get()
  if (!frame || !url) return Promise.resolve(undefined)
  return new Promise((done) => {
    const end = (yes?: boolean) => {
      clearTimeout(timer)
      removeEventListener("message", on)
      done(yes)
    }
    const on = (e: MessageEvent) => e.source === frame && e.data?.cowtree === what && end(!!e.data.yes)
    const timer = setTimeout(end, most)
    addEventListener("message", on)
    frame.postMessage({ cowtree: what }, new URL(url).origin)
  })
}
/** No answer counts as no edits: the editor still loads. */
export const hasUnsaved = async () => !!(await askEditor("unsaved", 1000))
/** Only a clear answer counts: an older editor does not know the question. */
export const isSaved = async () => (await askEditor("unsaved", 5000)) === false
export const saveOpen = async () => !!(await askEditor("save", 60000))

/** Shows the design of a mock. An open file with unsaved edits stays open. */
export async function openMockDesign(file: string, mock: number) {
  const now = editing.get().file
  if (now && now !== file && (await hasUnsaved())) throw new Error(`${fileName(now)} has edits that are not saved. Save it first.`)
  if (now === file) return editing.set({ mock })
  await openDesign(file, mock)
}

/** The marks and comments of the open file go to the agent of the mock. */
export const submitDesign = (path: string, id: number, what: "send" | "approve") => ask<{ said: string }>("/api/design/submit", { path, id, what })

/** The newest design beside a mock. */
export const designOf = (designs: Designs | null, mock: number) =>
  designs?.installed ? designs.files.filter((f) => f.mocks.includes(mock)).sort((a, b) => b.at - a.at)[0] : undefined

export const fileName = (path: string) => path.split("/").at(-1) ?? path
/** The two folders above the file say which project it is. */
export const folderName = (path: string) => path.split("/").slice(-4, -1).join("/")
