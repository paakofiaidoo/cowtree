type Json = null | string | number | boolean | Json[] | { [k: string]: Json }

const isObject = (x: unknown): x is Record<string, Json> => typeof x === "object" && x !== null && !Array.isArray(x)
const idOf = (x: Json) => (isObject(x) ? (x.id ?? x.name ?? x.path ?? x.url) : undefined)

/** Returns `next`, but keeps every part of `old` that is equal, so only changed rows render again. */
export function share<T>(old: T, next: T): T {
  return merge(old as Json, next as Json) as T
}

function merge(old: Json, next: Json): Json {
  if (Object.is(old, next)) return old
  if (Array.isArray(old) && Array.isArray(next)) {
    const known = new Map(old.map((x) => [idOf(x), x]))
    const out = next.map((x, i) => {
      const id = idOf(x)
      const before = id === undefined ? old[i] : known.get(id)
      return before === undefined ? x : merge(before, x)
    })
    return out.length === old.length && out.every((x, i) => x === old[i]) ? old : out
  }
  if (isObject(old) && isObject(next)) {
    const keys = Object.keys(next)
    const out: Record<string, Json> = {}
    for (const k of keys) out[k] = k in old ? merge(old[k], next[k]) : next[k]
    return keys.length === Object.keys(old).length && keys.every((k) => out[k] === old[k]) ? old : out
  }
  return next
}
