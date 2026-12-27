import { useSyncExternalStore } from "react"

export type Store<T> = {
  get: () => T
  set: (next: Partial<T> | ((old: T) => Partial<T>)) => void
  subscribe: (fn: () => void) => () => void
  use: <R>(pick: (value: T) => R) => R
}

/** `pick` must return a stable value: a field, or a primitive made from fields. */
export function createStore<T extends object>(first: T): Store<T> {
  let value = first
  const listeners = new Set<() => void>()
  const subscribe = (fn: () => void) => {
    listeners.add(fn)
    return () => void listeners.delete(fn)
  }
  return {
    get: () => value,
    subscribe,
    set: (next) => {
      const part = typeof next === "function" ? next(value) : next
      const keys = Object.keys(part) as (keyof T)[]
      if (keys.every((k) => Object.is(value[k], part[k]))) return
      value = { ...value, ...part }
      listeners.forEach((fn) => fn())
    },
    use: (pick) => useSyncExternalStore(subscribe, () => pick(value)),
  }
}

export const saved = {
  get(key: string) {
    try {
      return localStorage.getItem("cowtree." + key)
    } catch {
      return null
    }
  },
  set(key: string, value: string) {
    try {
      localStorage.setItem("cowtree." + key, value)
    } catch {
      /* private window */
    }
  },
}
