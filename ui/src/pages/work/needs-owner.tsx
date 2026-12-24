import { useMemo } from "react"
import { AgentName, Face } from "@/components/face"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { useHub } from "@/data/hub"
import type { Ownerless } from "@/data/types"
import { view } from "@/state/view"

/** Open work of agents that hit their limit or went silent. Nothing moves by itself. */
export function NeedsOwner() {
  const list = useHub((s) => s.ownerless)
  const groups = useMemo(() => {
    const by = new Map<string, Ownerless[]>()
    for (const o of list ?? []) by.set(o.agent, [...(by.get(o.agent) ?? []), o])
    return [...by.entries()]
  }, [list])
  if (!groups.length) return null
  return (
    <section aria-label="Needs an owner" data-needs-owner className="mx-4 mb-4 shrink-0 rounded-lg border border-wait-line bg-wait-soft px-3.5 py-3 md:mx-8">
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
        <h2 className="text-sm font-semibold">Needs an owner</h2>
        <p className="text-xs text-muted-foreground">
          These agents cannot go on. A lead or the master moves a task: <code className="font-mono">cowtree chat give &lt;task&gt; &lt;agent&gt;</code>
        </p>
      </div>
      <ul className="mt-2.5 flex max-h-40 flex-col gap-2 overflow-y-auto scrollbar-thin">
        {groups.map(([agent, tasks]) => (
          <li key={agent} className="flex flex-wrap items-center gap-x-2.5 gap-y-1.5">
            <Face name={agent} size="sm" />
            <AgentName name={agent} className="text-sm font-semibold" />
            <span className="text-xs text-muted-foreground">
              {tasks[0].why === "limit" ? (
                `limit reached, ${tasks[0].until}`
              ) : tasks[0].seen ? (
                <>
                  silent, last seen <Ago at={tasks[0].seen} />
                </>
              ) : (
                "silent"
              )}
            </span>
            <span className="flex flex-wrap gap-1.5">
              {tasks.map((t) => (
                <Button key={t.id} variant="outline" size="xs" className="bg-card" aria-label={`Open task ${t.id}`} onClick={() => view.set({ task: t.id })}>
                  T{t.id}
                </Button>
              ))}
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}
