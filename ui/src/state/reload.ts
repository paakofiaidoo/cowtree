import { live } from "@/data/hub"
import { editing, isSaved } from "@/data/design"
import { createStore } from "@/data/store"
import { restoreDrafts, savedDrafts } from "./forms"
import { view } from "./view"

const KEY = "cowtree.kept"

/** "now" reloads by itself. "ask" waits for a press, because an open design file can hold unsaved edits. */
export const update = createStore<{ is: "" | "now" | "ask" }>({ is: "" })

/** Loads the page again with the open mock, the open chat and all typed text. */
export function keepAndReload() {
  const { designTab, room, show } = view.get()
  const mock = view.get().mock || editing.get().mock
  try {
    sessionStorage.setItem(KEY, JSON.stringify({ view: { mock, designTab, room, show }, drafts: savedDrafts() }))
  } catch {
    /* private window */
  }
  location.reload()
}

export function startReload() {
  try {
    const kept = JSON.parse(sessionStorage.getItem(KEY) || "null")
    sessionStorage.removeItem(KEY)
    if (kept) {
      restoreDrafts(kept.drafts)
      view.set(kept.view)
    }
  } catch {
    /* nothing was kept */
  }
  let first: string | undefined
  live.subscribe(() => {
    const now = live.get().state?.version
    first ??= now
    if (!now || now === first || update.get().is) return
    const go = () => {
      update.set({ is: "now" })
      setTimeout(keepAndReload, 1500)
    }
    if (!editing.get().file) return go()
    update.set({ is: "ask" })
    void isSaved().then((saved) => saved && go())
  })
}
