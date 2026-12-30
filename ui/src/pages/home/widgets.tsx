import { Button } from "@/components/ui/button"
import { useMemo } from "react"
import { cn } from "cn"
import { CountBar, KIND_COLOR } from "@/components/count-bar"
import { AgentName, Face } from "@/components/face"
import { MockPreview } from "@/components/mock-preview"
import { StageIcon } from "@/components/stage-icon"
import { Ago, Hour, useTick } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Progress } from "@/components/ui/progress"
import { Skeleton } from "@/components/ui/skeleton"
import { firstLine, people, presence, worksOn } from "@/data/agents"
import { columns } from "@/data/board"
import { live, useHub } from "@/data/hub"
import { KINDS, percent, RUN_STATE, runName, sum, total } from "@/data/progress"
import { mergedToday, pullName, pullsIn, QUEUE_STATE, type PullTab } from "@/data/pulls"
import { cap, cut, hour, plural } from "@/lib/text"
import { openChat, openMock, openPage, openPulls } from "@/state/view"
import { None, Widget } from "./widget"

const press = "rounded-lg hover:bg-accent"

export function NowWidget() {
  useTick()
  const s = useHub((x) => x)
  const all = people(s)
  const on = all.filter((a) => presence(a) === "on")
  const limit = all.filter((a) => presence(a) === "limit")
  const quiet = all.length - on.length - limit.length
  const rest = [
    on.length ? "" : "Nobody works now",
    limit.length ? `${limit.length} at ${limit.length > 1 ? "their" : "its"} limit until ${hour(Math.min(...limit.map((a) => a.limit!)))}` : "",
    quiet ? `${quiet} quiet` : "",
  ].filter(Boolean)
  return (
    <Widget title="Working now" more="All agents" onMore={() => openPage("agents")}>
      <ul className="-mx-2 flex flex-col gap-1">
        {on.slice(0, 7).map((a) => (
          <li key={a.name}>
            <Button variant="ghost" size="row" className={`flex w-full items-center gap-3 px-2 py-2 ${press}`} onClick={() => openChat(a.name)}>
              <Face name={a.name} dot />
              <span className="min-w-0 flex-1">
                <AgentName name={a.name} className="block truncate font-semibold" />
                <span className="block truncate text-sm text-muted-foreground">{worksOn(s, a)}</span>
              </span>
            </Button>
          </li>
        ))}
      </ul>
      {rest.length > 0 && <None>{rest.join(", ")}</None>}
    </Widget>
  )
}

export function WorkWidget() {
  const s = useHub((x) => x)
  const list = useMemo(() => columns(s).map((c) => ({ id: c.id, name: c.name, count: c.waits.length + c.tasks.length })), [s])
  return (
    <Widget title="Work" more="Open the board" onMore={() => openPage("work")} className="lg:col-span-12">
      <ul className="-mx-2 grid grid-cols-2 gap-y-1 sm:grid-cols-5 xl:grid-cols-10">
        {list.map((c) => (
          <li key={c.id}>
            <Button variant="ghost" size="row" className={`flex w-full items-center gap-2.5 px-2 py-2 sm:flex-col sm:items-start sm:gap-1.5 ${press}`} onClick={() => openPage("work")}>
              <span className="flex min-w-0 flex-1 items-center gap-2 text-sm text-muted-foreground sm:order-2">
                <StageIcon stage={c.id} className="sm:hidden" />
                {c.name}
              </span>
              <span className="flex items-center gap-2 text-lg leading-none font-bold sm:text-3xl">
                {c.count}
                <StageIcon stage={c.id} className="max-sm:hidden" />
              </span>
            </Button>
          </li>
        ))}
      </ul>
    </Widget>
  )
}

const PULL_ROWS: [PullTab, string][] = [
  ["ready", "Ready to merge"],
  ["you", "Waits for you"],
  ["bad", "Failed or conflict"],
  ["open", "All open"],
  ["merged", "Merged today"],
]

export function PullsWidget() {
  const pulls = live.use((l) => l.pulls)
  const s = useHub((x) => x)
  const count = (tab: PullTab) => {
    if (tab !== "merged") return pullsIn(s, pulls, tab).length
    const n = mergedToday(pulls!)
    return n === 100 ? "100+" : n
  }
  const rows = [...PULL_ROWS.map(([tab, name]) => ({ tab, name })), { tab: "open" as const, name: "In the merge queue" }]
  return (
    <Widget title="Pull requests" onMore={() => openPage("prs")}>
      {!pulls ? (
        <Waiting label="Asking GitHub" />
      ) : (
        <>
          {pulls.error && <None>{pulls.error}</None>}
          <ul className="-mx-2 flex flex-col">
            {rows.map((r) => (
              <li key={r.name}>
                <Button variant="ghost" size="row" className={`flex w-full items-baseline justify-between gap-3 px-2 py-1.5 ${press}`} onClick={() => openPulls(r.tab)}>
                  <span className="text-muted-foreground">{r.name}</span>
                  <b className="text-lg">{r.name === "In the merge queue" ? (s.queue?.length ?? 0) : count(r.tab)}</b>
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </Widget>
  )
}

export function ProgressWidget() {
  const prog = live.use((l) => l.progress)
  const all = prog && total(prog)
  return (
    <Widget title="Progress" onMore={() => openPage("prog")} className="lg:col-span-7">
      {!prog || !all ? (
        <Waiting label="Counting" />
      ) : !sum(all) ? (
        <None>No to-do folder is set.</None>
      ) : (
        <>
          <p className="text-muted-foreground">
            <b className="text-foreground">{percent(all)}%</b> of all work is done.
          </p>
          <ul className="flex flex-col gap-3">
            {[...prog.products]
              .sort((a, b) => b.testing + b.doing - a.testing - a.doing)
              .slice(0, 5)
              .map((p) => (
                <li key={p.name} className="grid grid-cols-[6.5rem_1fr_auto] items-center gap-4">
                  <span className="truncate font-semibold">{cap(p.name.replaceAll("-", " "))}</span>
                  <CountBar counts={p} />
                  <span className="w-24 text-right text-sm text-muted-foreground">
                    {percent(p)}%, {sum(p) - p.done} left
                  </span>
                </li>
              ))}
          </ul>
          <ul className="flex flex-wrap gap-x-5 gap-y-1 pt-1 text-sm text-muted-foreground">
            {KINDS.map((k) => (
              <li key={k.id} className="flex items-center gap-1.5">
                <span className={`size-2.5 rounded-sm ${KIND_COLOR[k.id]}`} />
                {all[k.id]} {k.name}
              </li>
            ))}
          </ul>
        </>
      )}
    </Widget>
  )
}

export function MessagesWidget() {
  const s = useHub((x) => x)
  const last = s.messages.filter((m) => m.sender !== "system" && m.sender !== "user").slice(-4)
  return (
    <Widget title="Latest messages" more="Open chat" onMore={() => openChat("all")} className="lg:col-span-7">
      {last.length ? (
        <ul className="-mx-2 flex flex-col gap-1">
          {last.toReversed().map((m) => (
            <li key={m.id}>
              <Button variant="ghost" size="row" className={`flex w-full gap-3 px-2 py-2 ${press}`} onClick={() => openChat(m.recipient === "user" ? m.sender : "all")}>
                <Face name={m.sender} />
                <span className="min-w-0 flex-1">
                  <span className="flex items-baseline gap-1.5 text-sm">
                    <AgentName name={m.sender} className="font-semibold" />
                    <span className="flex-1 truncate text-muted-foreground">to {m.recipient === "user" ? "you" : <AgentName name={m.recipient} />}</span>
                    <Hour at={m.at} className="text-xs text-muted-foreground" />
                  </span>
                  <span className="line-clamp-2 text-sm wrap-anywhere">{firstLine(s, m, 160)}</span>
                </span>
              </Button>
            </li>
          ))}
        </ul>
      ) : (
        <None>No messages yet.</None>
      )}
    </Widget>
  )
}

const MOCK_STATE = { open: ["Waits for you", "wait"], approved: ["Approved", "ok"], changes: ["Changes asked", "destructive"], changing: ["Being changed", "secondary"], disapproved: ["Disapproved", "destructive"] } as const

export function MockWidget() {
  const mock = useHub((s) => s.mocks.find((m) => m.status === "open") ?? s.mocks[0])
  return (
    <Widget title="New mock" more="Look at it" onMore={mock ? () => openMock(mock.id) : undefined} className="lg:col-span-5">
      {!mock ? (
        <None>No mocks yet.</None>
      ) : (
        <>
          <MockPreview mock={mock} />
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <p className="truncate font-semibold">{mock.title}</p>
              <p className="text-sm text-muted-foreground">
                From <AgentName name={mock.agent} />
              </p>
            </div>
            <Badge variant={MOCK_STATE[mock.status][1]}>{MOCK_STATE[mock.status][0]}</Badge>
          </div>
        </>
      )}
    </Widget>
  )
}

export function RunsWidget() {
  const runs = live.use((l) => l.progress?.runs)
  return (
    <Widget title="Test runs" onMore={() => openPage("prog")} className="lg:col-span-5">
      {!runs?.length ? (
        <None>No runs in the last two weeks.</None>
      ) : (
        <ul className="flex flex-col gap-4 pt-1">
          {runs.slice(0, 4).map((r) => (
            <li key={r.name} className="flex items-start gap-3">
              <div className="min-w-0 flex-1">
                <p className="truncate font-semibold">{cut(runName(r), 40)}</p>
                <p className="text-sm text-muted-foreground">
                  {r.percent != null && `${r.percent}%, ${plural(r.issues ?? 0, "fault")}, `}
                  <Ago at={r.at} />
                </p>
              </div>
              <Badge variant={r.state === "done" ? "ok" : r.state === "runs" ? "secondary" : "destructive"}>{RUN_STATE[r.state]}</Badge>
            </li>
          ))}
        </ul>
      )}
    </Widget>
  )
}

const short = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)} million` : n >= 1000 ? `${Math.round(n / 1000)} thousand` : String(n))

export function TokensLeftWidget() {
  const s = useHub((x) => x)
  const tools = new Map<string, number[]>()
  for (const a of people(s)) {
    if (!a.tool) continue
    const ends = tools.get(a.tool) ?? []
    tools.set(a.tool, presence(a) === "limit" ? [...ends, a.limit!] : ends)
  }
  return (
    <Widget title="Tokens left" more="Per agent" onMore={() => openPage("agents")} className="lg:col-span-6">
      {tools.size ? (
        <ul className="flex flex-col gap-2">
          {[...tools].map(([tool, ends]) => (
            <li key={tool} className="flex items-baseline justify-between gap-3">
              <b>{cap(tool)}</b>
              <span className={ends.length ? "text-sm text-destructive" : "text-sm text-muted-foreground"}>{ends.length ? `At its limit, new at ${hour(Math.min(...ends))}` : "Not known"}</span>
            </li>
          ))}
        </ul>
      ) : (
        <None>No agent names its tool.</None>
      )}
      <Quotas />
    </Widget>
  )
}

const WARN = 60

function Used({ label, value }: { label: string; value: number }) {
  return (
    <div className="flex items-center gap-3 text-sm">
      <span className="w-16 shrink-0 text-muted-foreground">{label}</span>
      <Progress value={value} aria-label={label} className={cn("flex-1", value >= WARN && "[&_[data-slot=progress-indicator]]:bg-wait")} />
      <b className="w-10 shrink-0 text-right">{value}%</b>
    </div>
  )
}

function Quotas() {
  const list = useHub((s) => s.quota)
  if (!list?.length) return <None>No seat said yet how much of its limit is used.</None>
  return (
    <ul className="flex flex-col gap-3">
      {list.map((q) => (
        <li key={q.name} className="flex flex-col gap-1">
          <AgentName name={q.name} className="truncate font-semibold" />
          {q.week !== null && <Used label="Week" value={q.week} />}
          {q.five !== null && <Used label="5 hours" value={q.five} />}
          {q.context !== null && <Used label="Context" value={q.context} />}
        </li>
      ))}
    </ul>
  )
}

export function TokensWidget() {
  const used = useHub((s) => s.tokens)
  const context = useHub((s) => s.context)
  const models = Object.entries(useHub((s) => s.models) ?? {}).sort((a, b) => b[1] - a[1])
  const list = Object.entries(used ?? {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1])
  const all = list.reduce((n, [, v]) => n + v, 0)
  return (
    <Widget title="Tokens used today" more="All agents" onMore={() => openPage("agents")} className="lg:col-span-6">
      {!list.length ? (
        <None>Not known. Only Claude Code writes its use down.</None>
      ) : (
        <>
          <ul className="flex flex-col gap-2">
            {list.slice(0, 5).map(([name, n]) => (
              <li key={name} className="flex items-center gap-3">
                <Face name={name} />
                <span className="min-w-0 flex-1">
                  <AgentName name={name} className="block truncate font-semibold" />
                  <span className="block text-sm text-muted-foreground">
                    {short(n)}
                    {context?.[name] ? ` · context ${short(context[name])}` : ""}
                  </span>
                </span>
                <b>{Math.round((n / all) * 100)}%</b>
              </li>
            ))}
          </ul>
          <ul aria-label="By model" className="flex flex-col gap-1 text-sm">
            {models.map(([model, n]) => (
              <li key={model} className="flex justify-between gap-3">
                <span className="truncate">{model}</span>
                <b>{short(n)}</b>
              </li>
            ))}
          </ul>
          <None>Share of what Claude Code used today in the current sessions{list.length > 5 ? `; ${list.length - 5} more agents` : ""}.</None>
        </>
      )}
    </Widget>
  )
}

export function QueueWidget() {
  const list = useHub((s) => s.queue)
  return (
    <Widget title="Merge queue" more="Open" onMore={() => openPage("prs")} className="lg:col-span-6">
      {!list?.length ? (
        <None>Empty.</None>
      ) : (
        <ol className="flex flex-col gap-2">
          {list.slice(0, 4).map((q, i) => (
            <li key={pullName(q)} className="flex gap-3">
              <b className="w-4 shrink-0 text-muted-foreground">{i + 1}</b>
              <span className="min-w-0 flex-1">
                <span className="block truncate font-semibold">{q.title}</span>
                <span className={q.state === "stopped" ? "block text-sm text-destructive" : "block text-sm text-muted-foreground"}>{QUEUE_STATE[q.state]}</span>
              </span>
            </li>
          ))}
        </ol>
      )}
    </Widget>
  )
}

export function OrdersWidget() {
  const work = useHub((s) => s.work)
  const past = useHub((s) => s.past)
  const list = [...work, ...past].filter((t) => t.giver === "user").sort((a, b) => b.at - a.at)
  return (
    <Widget title="Your last orders" more="Open the board" onMore={() => openPage("work")} className="lg:col-span-6">
      {!list.length ? (
        <None>No orders yet.</None>
      ) : (
        <ul className="flex flex-col gap-3">
          {list.slice(0, 4).map((t) => (
            <li key={t.id} className="min-w-0">
              <p className="line-clamp-2 wrap-anywhere">{cut(t.title || t.text, 160)}</p>
              <p className="text-sm text-muted-foreground">
                {t.agent ? <AgentName name={t.agent} /> : "Free"}, {t.status === "accepted" ? "done" : t.status === "done" ? "to check" : "open"}, <Ago at={t.at} />
              </p>
            </li>
          ))}
        </ul>
      )}
    </Widget>
  )
}

function Waiting({ label }: { label: string }) {
  return (
    <div role="status" aria-label={label} className="flex flex-col gap-3">
      <Skeleton className="h-6 w-3/4" />
      <Skeleton className="h-6 w-full" />
      <Skeleton className="h-6 w-5/6" />
    </div>
  )
}
