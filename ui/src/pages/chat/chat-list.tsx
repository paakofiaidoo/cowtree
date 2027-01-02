import { memo, useEffect, useMemo, useRef } from "react"
import { cn } from "cn"
import { MessagesSquareIcon, SearchIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { AgentName, Face } from "@/components/face"
import { Ago, Hour } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { ProjectTag } from "@/components/product-tag"
import { ProjectSelect } from "@/components/project-select"
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { api } from "@/data/api"
import { useHub } from "@/data/hub"
import { agentOf, firstLine, fresh, inRoom, nameOf, needs, people, presence, worksOn } from "@/data/agents"
import type { HubState } from "@/data/types"
import { cut } from "@/lib/text"
import { openChat, view, type ListTab } from "@/state/view"
import { HeldMerges } from "@/components/held-merges"
import { forALead } from "@/data/pulls"
import { AnsweredList } from "./answered-list"

const LABEL = { yes: "Yes or no", ask: "Question", mock: "Mock" }

type Row = { name: string; at: number; line: string; wait: string; fresh: number }

function rowsOf(s: HubState, tab: ListTab, onlyWaiting: boolean, readTo: Record<string, number>): Row[] {
  const last = new Map<string, HubState["messages"][number]>()
  for (const m of s.messages) {
    if (m.sender === "system") continue
    last.set(m.sender, m)
    last.set(m.recipient, m)
  }
  return people(s)
    .map((a) => {
      const waits = needs(s, a.name)
      const m = last.get(a.name)
      return {
        name: a.name,
        at: m?.at ?? 0,
        on: presence(a) === "on",
        line: waits.length ? cut(waits[0].text, 80) : m ? (m.sender === a.name ? "" : nameOf(s, m.sender) + ": ") + firstLine(s, m, 80) : worksOn(s, a),
        wait: waits.length > 1 ? `${waits.length} wait` : waits.length ? LABEL[waits[0].kind] : "",
        fresh: fresh(s, readTo, a.name).length,
      }
    })
    .filter((r) => (onlyWaiting || tab === "wait" ? r.wait : tab === "on" ? r.on : true))
    .sort((a, b) => Number(!!b.wait) - Number(!!a.wait) || Number(!!b.fresh) - Number(!!a.fresh) || b.at - a.at)
}

type Group = { key: string; name: string; at: number; line: string; rows: Row[] }

/** Each project with its chats. Chats without a project come first, projects without chats last. */
function groupsOf(s: HubState, rows: Row[], project: string, empty: boolean): Group[] {
  const all = s.projects ?? []
  const known = new Set(all.map((p) => p.key))
  const of = (r: Row) => agentOf(s, r.name)?.project ?? ""
  const groups = all
    .filter((p) => !project || p.key === project)
    .map((p) => {
      const last = s.messages.findLast((m) => inRoom(s, m, "#" + p.key))
      return { key: p.key, name: p.name, at: last?.at ?? 0, line: last ? `${nameOf(s, last.sender)}: ${firstLine(s, last, 70)}` : "Project channel", rows: rows.filter((r) => of(r) === p.key) }
    })
    .filter((g) => empty || g.rows.length)
  const news = (g: Group) => Math.max(g.at, ...g.rows.map((r) => r.at))
  groups.sort((a, b) => Number(!!b.rows.length) - Number(!!a.rows.length) || news(b) - news(a))
  const loose = rows.filter((r) => !known.has(of(r)))
  return loose.length ? [{ key: "", name: all.length ? "No project yet" : "Chats", at: 0, line: "", rows: loose }, ...groups] : groups
}

export function ChatList({ className, current }: { className?: string; current: string }) {
  const s = useHub((x) => x)
  const forYou = view.use((v) => v.page === "you")
  const tab = view.use((v) => v.listTab)
  const readTo = view.use((v) => v.readTo)
  const project = view.use((v) => v.project)
  const rows = useMemo(() => rowsOf(s, tab, forYou, readTo).filter((r) => forYou || !project || agentOf(s, r.name)?.project === project), [s, tab, forYou, readTo, project])
  const groups = useMemo(() => (forYou ? [] : groupsOf(s, rows, project, tab === "all")), [s, rows, project, forYou, tab])
  const everyone = s.messages.at(-1)
  const row = (r: Row) => <ChatRow key={r.name} name={r.name} at={r.at} line={r.line} wait={r.wait} fresh={r.fresh} project={forYou ? agentOf(s, r.name)?.project : ""} current={current === r.name} />

  return (
    <section aria-label="Chats" className={cn("flex min-h-0 flex-col bg-card", className)}>
      <header className="flex flex-col gap-3 px-4 pt-5 pb-2">
        <h1 className="text-xl font-bold tracking-tight">{forYou ? "For you" : "Chat"}</h1>
        {!forYou && (
          <>
            <ProjectSelect />
            <Search />
            <Tabs value={tab} onValueChange={(v) => view.set({ listTab: v as ListTab })}>
              <TabsList className="w-full">
                <TabsTrigger value="all">All</TabsTrigger>
                <TabsTrigger value="on">Working</TabsTrigger>
                <TabsTrigger value="wait">Waiting</TabsTrigger>
              </TabsList>
            </Tabs>
          </>
        )}
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pt-1 pb-4 scrollbar-thin">
        {!forYou && tab === "all" && (
          <ChatRow name="all" at={everyone?.at ?? 0} wait="" fresh={0} current={current === "all"} line={everyone ? `${nameOf(s, everyone.sender)}: ${firstLine(s, everyone, 70)}` : "No messages yet"} />
        )}
        {!forYou && tab === "all" && (
          <Button variant="ghost" className="justify-start gap-3 px-3 aria-pressed:bg-accent" aria-pressed={current === "*"} onClick={() => openChat("*")}>
            <MessagesSquareIcon data-icon="inline-start" />
            All chats between seats
          </Button>
        )}
        {groups.map((g) => (
          <div key={g.key} role="group" aria-label={g.name} className="flex flex-col gap-0.5 pt-2">
            {g.key ? (
              <ChatRow name={"#" + g.key} at={g.at} wait="" fresh={0} current={current === "#" + g.key} line={g.line} />
            ) : (
              <h2 className="px-3 py-2 text-base font-semibold">{g.name}</h2>
            )}
            <div className="flex flex-col gap-0.5 pl-6">{g.rows.map(row)}</div>
          </div>
        ))}
        {forYou && rows.map(row)}
        {forYou && <HeldMerges />}
        {!rows.length && !(forYou && s.queue?.some((q) => q.state === "hold" && !forALead(q))) && <p className="px-3 py-6 text-sm text-muted-foreground">{tab === "on" && !forYou ? "Nobody works now." : "Nothing waits for you."}</p>}
        {forYou && <AnsweredList />}
      </div>
    </section>
  )
}

const ChatRow = memo(function ChatRow({ name, at, line, wait, fresh: news, project, current }: Omit<Row, "on"> & { project?: string; current: boolean }) {
  const old = Date.now() / 1000 - at > 86400
  return (
    <Button variant="ghost" size="row"
      data-chat={name}
      aria-pressed={current}
      onClick={() => openChat(name, view.get().page === "you" ? "you" : "chat")}
      className="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50 aria-pressed:bg-accent"
    >
      <Face name={name} size="lg" dot />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex items-baseline gap-2">
          {name === "all" || name.startsWith("#") ? <b className="flex-1 truncate font-semibold">{name === "all" ? "Everyone" : <AgentName name={name} />}</b> : <AgentName name={name} className="flex-1 truncate font-semibold" />}
          {project && <ProjectTag project={project} />}
          {at > 0 && (old ? <Ago at={at} className="text-xs text-muted-foreground" /> : <Hour at={at} className="text-xs text-muted-foreground" />)}
        </span>
        <span className="flex items-center gap-2">
          <span className={cn("flex-1 truncate text-sm", news || wait ? "text-foreground" : "text-muted-foreground")}>{line}</span>
          {wait && <Badge variant="wait">{wait}</Badge>}
          {news > 0 && <Badge variant="fresh" aria-label={news > 1 ? `${news} new answers` : "New answer"}>{news}</Badge>}
        </span>
      </span>
    </Button>
  )
})

function Search() {
  const query = view.use((v) => v.query)
  const timer = useRef(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  function look(text: string) {
    view.set({ query: text })
    clearTimeout(timer.current)
    timer.current = window.setTimeout(async () => {
      const q = text.trim()
      const hits = q ? await api.search(q).catch(() => []) : null
      if (view.get().query !== text) return
      view.set({ hits, ...(hits && innerWidth < 768 ? { show: "room" as const } : {}) })
    }, 300)
  }
  return (
    <InputGroup className="h-10 bg-muted/60">
      <InputGroupAddon>
        <SearchIcon />
      </InputGroupAddon>
      <InputGroupInput id="q" type="search" placeholder="Find words in everything" aria-label="Find words in everything" value={query} onChange={(e) => look(e.target.value)} />
    </InputGroup>
  )
}
