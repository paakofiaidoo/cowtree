import { useState, type ReactNode } from "react"
import { cn } from "cn"
import { AgentName, Face } from "@/components/face"
import { AliasDialog, DeleteDialog } from "@/components/agent-dialogs"
import { ProjectPick } from "@/components/project-pick"
import { useTick } from "@/components/time"
import { Button } from "@/components/ui/button"
import { useHub } from "@/data/hub"
import { agentOf, inProject, nameOf, nowText, modelOf, openWork, people, presence, typeOf, worksOn, type Presence } from "@/data/agents"
import { cap, cut, hour, titleOf } from "@/lib/text"
import { openChat, view } from "@/state/view"

export function Details({ room, onLeave }: { room: string; onLeave?: () => void }) {
  useTick()
  return room === "all" || room.startsWith("#") ? <WhoIsHere project={room === "all" ? "" : room.slice(1)} onLeave={onLeave} /> : <About name={room} onLeave={onLeave} />
}

const Part = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="flex flex-col gap-1 px-3 py-4 not-last:border-b">
    <h3 className="px-2 pb-1 text-sm font-bold">{title}</h3>
    {children}
  </section>
)
const rowClass = "flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"

function WhoIsHere({ project, onLeave }: { project: string; onLeave?: () => void }) {
  const s = useHub((x) => x)
  const all = people(s).filter((a) => inProject(s, a.name, project))
  const groups: [Presence, string][] = [
    ["on", "Working now"],
    ["limit", "At their limit"],
    ["quiet", "Quiet"],
  ]
  return (
    <>
      <h2 className="flex h-16 items-center border-b px-5 font-bold">Who is here</h2>
      {!all.length && <p className="px-5 py-4 text-sm text-muted-foreground">No seat has work in this project now. A message here waits until one does.</p>}
      {groups.map(([state, title]) => {
        const list = all.filter((a) => presence(a) === state)
        if (!list.length) return null
        return (
          <Part key={state} title={`${title} (${list.length})`}>
            {list.map((a) => (
              <Button variant="ghost" size="row"
                key={a.name}
                className={rowClass}
                onClick={() => {
                  openChat(a.name)
                  onLeave?.()
                }}
              >
                <Face name={a.name} dot />
                <span className="min-w-0 flex-1">
                  <AgentName name={a.name} className="block truncate text-sm font-semibold" />
                  <span className="block truncate text-xs text-muted-foreground">{state === "limit" ? "Until " + hour(a.limit!) : cut(worksOn(s, a), 60)}</span>
                </span>
              </Button>
            ))}
          </Part>
        )
      })}
    </>
  )
}

function About({ name, onLeave }: { name: string; onLeave?: () => void }) {
  const s = useHub((x) => x)
  const a = agentOf(s, name)
  const [ask, setAsk] = useState<"alias" | "delete" | null>(null)
  if (!a) return null
  const jobs = openWork(s, name)
  const used = s.tokens?.[name]
  const context = s.context?.[name]
  const facts: [string, ReactNode][] = [["Now", nowText(a)], ["Type", typeOf(a)], ["Model", modelOf(a)], ["Tokens today", used?.toLocaleString() ?? (typeOf(a) === "Claude Code" && a.model ? "None" : "Not known")], ...(context ? [["Context now", context.toLocaleString() + " tokens"] as [string, ReactNode]] : []), ["Role", cap(a.role)], ["Points", a.points]]
  return (
    <>
      <div className="flex flex-col items-center gap-1 px-5 pt-8 pb-5 text-center">
        <Face name={name} size="xl" dot />
        <h2 className="pt-2 text-lg leading-tight font-bold">{nameOf(s, name)}</h2>
        <p className="text-sm text-muted-foreground">{a.name}</p>
      </div>
      <dl className="grid grid-cols-[6.5rem_1fr] gap-y-2 border-y px-5 py-4 text-sm">
        {facts.map(([k, v]) => (
          <div key={k} className="contents">
            <dt className="text-muted-foreground">{k}</dt>
            <dd className="font-medium">{v}</dd>
          </div>
        ))}
      </dl>
      <ProjectPick agent={a} />
      <Part title={`Open work (${jobs.length})`}>
        {jobs.map((t) => (
          <Button variant="ghost" size="row" key={t.id} className={cn(rowClass, "text-sm")} onClick={() => view.set({ task: t.id })}>
            <span data-stage={t.stage} className="size-2.5 shrink-0 self-start rounded-full bg-stage mt-1.5" />
            <span className="wrap-anywhere">{titleOf(t)}</span>
          </Button>
        ))}
        {!jobs.length && <p className="px-2 text-sm text-muted-foreground">None</p>}
      </Part>
      <div className="flex flex-col gap-2 px-5 pt-2 pb-6">
        <Button variant="outline" onClick={() => setAsk("alias")}>
          Edit name
        </Button>
        {a.role !== "master" && (
          <Button variant="destructive" onClick={() => setAsk("delete")}>
            Delete {nameOf(s, name)}
          </Button>
        )}
      </div>
      <AliasDialog agent={a} open={ask === "alias"} onClose={() => setAsk(null)} />
      <DeleteDialog
        agent={a}
        open={ask === "delete"}
        onClose={(gone) => {
          setAsk(null)
          if (gone) onLeave?.()
        }}
      />
    </>
  )
}
