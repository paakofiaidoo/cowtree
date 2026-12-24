import { api } from "./api"
import { refresh } from "./hub"
import type { Actions, Script, ScriptRun } from "./types"

export async function actTest(data: Actions["test"]) {
  try {
    return await api.act("test", data)
  } finally {
    await refresh("tests", true)
  }
}

export const startTest = (project: string, t: Script, parts: string[] = []) => actTest({ what: "run", project, name: t.name, parts, seen: t.digest })

export const busyRun = (runs: ScriptRun[], project: string, name: string) => runs.some((r) => !r.ended && r.project === project && r.name === name)
export const minutes = (seconds: number) => (seconds < 60 ? `${Math.max(1, Math.round(seconds))} s` : `${Math.round(seconds / 60)} min`)
