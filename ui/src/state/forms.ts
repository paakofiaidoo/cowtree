import { useCallback, useSyncExternalStore } from "react"

type Note = { ok: boolean; text: string }

const drafts = new Map<string, string | boolean>()
const notes = new Map<string, Note>()
const busy = new Set<string>()
const listeners = new Set<() => void>()
const tell = () => listeners.forEach((fn) => fn())
const subscribe = (fn: () => void) => {
  listeners.add(fn)
  return () => void listeners.delete(fn)
}

export const savedDrafts = () => [...drafts]
export const restoreDrafts = (kept: [string, string | boolean][]) => kept.forEach(([k, v]) => drafts.set(k, v))

/** Text that a person types lives outside the page, so no update and no change of page can lose it. */
export function useDraft(key: string, first: string): [string, (value: string) => void]
export function useDraft(key: string, first: boolean): [boolean, (value: boolean) => void]
export function useDraft<T extends string | boolean>(key: string, first: T) {
  const value = useSyncExternalStore(subscribe, () => (drafts.get(key) as T | undefined) ?? first)
  const set = useCallback(
    (next: T) => {
      drafts.set(key, next)
      tell()
    },
    [key],
  )
  return [value, set]
}

/** The message that the next one in this room answers, 0 for none. */
export const useReply = (room: string) => Number(useSyncExternalStore(subscribe, () => drafts.get("reply:" + room) ?? 0))
export function replyTo(room: string, id: number) {
  if (id) drafts.set("reply:" + room, String(id))
  else drafts.delete("reply:" + room)
  tell()
}

export function clearNotes() {
  if (!notes.size) return
  notes.clear()
  tell()
}

export function useSend(key: string) {
  const note = useSyncExternalStore(subscribe, () => notes.get(key))
  const sending = useSyncExternalStore(subscribe, () => busy.has(key))
  const say = useCallback(
    (next: Note | null) => {
      if (next) notes.set(key, next)
      else notes.delete(key)
      tell()
    },
    [key],
  )
  /** Sends once, even after a double click. The typed text goes only when the server took it. */
  const send = useCallback(
    async <T,>(run: () => Promise<T>, okText = "", clear: string[] = []): Promise<T | undefined> => {
      if (busy.has(key)) return undefined
      busy.add(key)
      notes.delete(key)
      tell()
      try {
        const result = await run()
        clear.forEach((k) => drafts.delete(k))
        if (okText) notes.set(key, { ok: true, text: okText })
        return result
      } catch (e) {
        notes.set(key, { ok: false, text: e instanceof Error ? e.message : "It did not work. Try again." })
        return undefined
      } finally {
        busy.delete(key)
        tell()
      }
    },
    [key],
  )
  return { note, sending, say, send }
}
