import { api, whenSignedOut } from "./api"
import { share } from "./share"
import { createStore } from "./store"
import type { Actions, Done, HubState, Progress, Pulls, Tests } from "./types"

type Gate = "loading" | "choose" | "type" | "open"
type Live = { gate: Gate; connected: boolean; state: HubState | null; pulls: Pulls | null; progress: Progress | null; tests: Tests | null }

export const live = createStore<Live>({ gate: "loading", connected: false, state: null, pulls: null, progress: null, tests: null })

/** The hub, for parts that show only after the gate is open. */
export const useHub = <R>(pick: (s: HubState) => R) => live.use((l) => pick(l.state!))
export const hub = () => live.get().state!

let stream: EventSource | null = null
let asked = 0
let shown = 0

let held = false
let late = false
/** While a card is dragged the board stands still; the news come right after the drop. */
export function holdUpdates(on: boolean) {
  held = on
  if (on || !late) return
  late = false
  void load()
}

export async function load() {
  if (held) {
    late = true
    return
  }
  const mine = ++asked
  try {
    const next = await api.state()
    if (mine < shown) return
    shown = mine
    const old = live.get().state
    if (old) next.now = old.now
    live.set({ state: old ? share(old, next) : next })
  } catch {
    /* the stream tells when the server is back */
  }
}

function connect() {
  stream?.close()
  const s = (stream = new EventSource("/api/live"))
  s.onopen = () => live.set({ connected: true })
  s.onmessage = () => void load()
  s.onerror = () => {
    live.set({ connected: false })
    if (s.readyState === EventSource.CLOSED) setTimeout(() => stream === s && start(), 3000)
  }
}

export async function start() {
  let me
  try {
    me = await api.me()
  } catch {
    setTimeout(start, 3000)
    return
  }
  if (!me.known) return live.set({ gate: me.pin ? "type" : "choose" })
  await load()
  if (!live.get().state) return void setTimeout(start, 3000)
  live.set({ gate: "open" })
  connect()
}

export async function signIn(pin: string) {
  await api.pin(pin)
  await start()
}

whenSignedOut(() => {
  stream?.close()
  live.set({ gate: "type", connected: false })
})

// Pull requests and progress are asked only while a page shows them.
const EVERY = { pulls: 15_000, progress: 10_000, tests: 2_500 }
const last = { pulls: 0, progress: 0, tests: 0 }

export async function refresh(what: keyof typeof EVERY, now = false) {
  if (!now && (document.hidden || Date.now() - last[what] < EVERY[what])) return
  last[what] = Date.now()
  try {
    if (what === "pulls") live.set({ pulls: share(live.get().pulls, await api.pulls()) })
    else if (what === "tests") live.set({ tests: share(live.get().tests, await api.tests()) })
    else live.set({ progress: share(live.get().progress, await api.progress()) })
  } catch {
    /* asked again at the next tick */
  }
}

export async function act<K extends keyof Actions>(what: K, data: Actions[K]): Promise<Done> {
  try {
    return await api.act(what, data)
  } finally {
    await load()
  }
}
