import { createStore } from "@/data/store"

/** The card that was moved last: it lights up once in its new place. */
export const flash = createStore({ task: 0 })
