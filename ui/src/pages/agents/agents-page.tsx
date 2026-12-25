import { useMemo, useState } from "react"
import { EllipsisIcon, HeartPulseIcon, MessageCircleIcon, AlarmClockIcon, PencilIcon, ShieldIcon, Trash2Icon, UserIcon, CrownIcon, UserRoundPlusIcon } from "lucide-react"
import { AliasDialog, DeleteDialog, MasterDialog } from "@/components/agent-dialogs"
import { AgentName, Face } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { SendNote } from "@/components/send-note"
import { SortHead, useSort, type SortColumn } from "@/components/sort-table"
import { SwitchNotice } from "@/components/switch-notice"
import { WakeDialog } from "@/components/wake-dialog"
import { Ago, useTick } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card } from "@/components/ui/card"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { toast } from "@/components/ui/toast"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { agentOf, nameOf, nowText, openWork, people, presence, worksOn } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { Agent, HubState } from "@/data/types"
import { plural } from "@/lib/text"
import { useSend } from "@/state/forms"
import { openChat, openPage } from "@/state/view"
import { IdleSelect } from "./idle-select"
import { Confirm, SelfJoin } from "./self-join"

const RANK = { on: 3, limit: 2, quiet: 1, new: 0 }
const MID = "max-lg:hidden"

const columnsOf = (s: HubState): SortColumn<Agent>[] => [
  { id: "name", name: "Name", value: (a) => nameOf(s, a.name).toLowerCase() },
  { id: "now", name: "Now", value: (a) => RANK[presence(a)] * 1e11 + (a.seen ?? 0), down: true, className: "max-md:hidden" },
  ...(s.health ? [{ id: "health", name: "Health check", value: (a: Agent) => ((a.seen ?? 0) >= s.health ? 1 : 0), down: true, className: MID }] : []),
  { id: "tool", name: "Tool and role", value: (a) => (a.tool || "~") + a.role, className: MID },
  { id: "open", name: "Open work", value: (a) => openWork(s, a.name).length, down: true, right: true, className: "max-md:hidden" },
  { id: "tokens", name: "Tokens today", value: (a) => s.tokens?.[a.name] ?? -1, down: true, right: true, className: MID },
  { id: "points", name: "Points", value: (a) => a.points, down: true, right: true, className: MID },
  { id: "false", name: "False proof", value: (a) => a.false, down: true, right: true, className: MID },
]

type Ask = { what: "alias" | "delete" | "wake" | "master"; name: string }

export function AgentsPage() {
  useTick()
  const s = useHub((x) => x)
  const columns = useMemo(() => columnsOf(s), [s])
  const { list, sort, by } = useSort(s.agents, columns, { id: "now", down: true })
  const [ask, setAsk] = useState<Ask | null>(null)
  const health = useSend("health")
  const joined = s.agents.filter((a) => a.status !== "invited")
  const on = people(s).filter((a) => presence(a) === "on").length
  const asked = ask && agentOf(s, ask.name)

  return (
    <Page>
      <PageHead title="Agents" text={`${plural(on, "agent works", "agents work")} now, ${joined.length - on} do not. When the master is silent, the next agent takes over by itself.`}>
        <Button variant="outline" disabled={health.sending} onClick={() => void health.send(() => act("health", {}), "Sent to all agents. This list shows who answers.")}>
          <HeartPulseIcon data-icon="inline-start" />
          Health check
        </Button>
        <Button variant="outline" disabled={health.sending} onClick={() => void health.send(() => act("wake", { name: "", what: s.wake_stopped ? "go" : "stop" }), "Saved.")}>
          <AlarmClockIcon data-icon="inline-start" />
          {s.wake_stopped ? "Allow waking again" : "Stop all waking"}
        </Button>
        <Button onClick={() => openPage("add")}>
          <UserRoundPlusIcon data-icon="inline-start" />
          Add an agent
        </Button>
      </PageHead>
      <SwitchNotice />
      <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <IdleSelect />
        <SelfJoin />
        <SendNote note={health.note} />
        {s.health > 0 && (
          <p className="text-sm text-muted-foreground">
            Last check <Ago at={s.health} />: {joined.filter((a) => (a.seen ?? 0) >= s.health).length} of {joined.length} answered
          </p>
        )}
      </div>
      <Card className="gap-0 py-1">
        <Table>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              {columns.map((c, i) => (
                <SortHead key={c.id} column={i ? c : { ...c, className: "pl-5" }} sort={sort} by={by} />
              ))}
              <TableHead className="w-14">
                <span className="sr-only">Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {list.map((a) => (
              <Row key={a.name} agent={a} s={s} onAsk={(what) => setAsk({ what, name: a.name })} />
            ))}
          </TableBody>
        </Table>
      </Card>
      {asked && (
        <>
          <AliasDialog agent={asked} open={ask.what === "alias"} onClose={() => setAsk(null)} />
          <DeleteDialog agent={asked} open={ask.what === "delete"} onClose={() => setAsk(null)} />
          <MasterDialog agent={asked} open={ask.what === "master"} onClose={() => setAsk(null)} />
          <WakeDialog agent={asked} open={ask.what === "wake"} onClose={() => setAsk(null)} />
        </>
      )}
    </Page>
  )
}

function Row({ agent: a, s, onAsk }: { agent: Agent; s: HubState; onAsk: (what: Ask["what"]) => void }) {
  const joined = a.status !== "invited"
  const role = useSend("role:" + a.name)
  const give = async (to: "lead" | "agent") => {
    if (await role.send(() => act("role", { name: a.name, role: to }))) toast.add({ title: `${nameOf(s, a.name)} is ${to} now.`, type: "success" })
  }
  const answered = (a.seen ?? 0) >= s.health
  const now = (
    <>
      <span className="block font-medium">{nowText(a)}</span>
      {joined && <span className="block max-w-44 truncate text-xs text-muted-foreground md:max-w-40 2xl:max-w-72">{worksOn(s, a)}</span>}
    </>
  )
  return (
    <TableRow data-id={a.name}>
      <TableCell className="w-full py-3 pl-5 whitespace-normal md:w-auto">
        <div className="flex items-center gap-3">
          <Face name={a.name} dot />
          <div className="min-w-0">
            {joined ? (
              <Button variant="link" className="h-auto p-0 text-base font-semibold text-foreground" onClick={() => openChat(a.name)}>
                <AgentName name={a.name} />
              </Button>
            ) : (
              <AgentName name={a.name} className="text-base font-semibold" />
            )}
            {a.alias && <span className="block text-xs text-muted-foreground">{a.name}</span>}
            {a.own && <Confirm name={a.name} />}
            <div className="pt-1 text-sm md:hidden">{now}</div>
          </div>
        </div>
      </TableCell>
      <TableCell className="max-md:hidden">{now}</TableCell>
      {s.health > 0 && <TableCell className={MID}>{joined && <Badge variant={answered ? "ok" : "destructive"}>{answered ? "Answered" : "No answer"}</Badge>}</TableCell>}
      <TableCell className={MID}>
        <span className="block">{a.tool || "Not known"}</span>
        <span className="block text-xs text-muted-foreground">{a.role}</span>
      </TableCell>
      <TableCell className="text-right max-md:hidden">{openWork(s, a.name).length}</TableCell>
      <TableCell className={`text-right ${MID}`}>{s.tokens?.[a.name]?.toLocaleString() ?? <span className="text-muted-foreground">Not known</span>}</TableCell>
      <TableCell className={`text-right ${MID}`}>
        <span className="block">{a.points}</span>
        <span className="block text-xs text-muted-foreground">{a.first} right</span>
      </TableCell>
      <TableCell className={`text-right ${MID}`}>{a.false}</TableCell>
      <TableCell className="pr-3 text-right">
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button variant="ghost" size="icon" aria-label={`Actions for ${nameOf(s, a.name)}`} />}>
            <EllipsisIcon />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-44">
            <DropdownMenuGroup>
              {joined && (
                <DropdownMenuItem onClick={() => openChat(a.name)}>
                  <MessageCircleIcon />
                  Open chat
                </DropdownMenuItem>
              )}
              <DropdownMenuItem onClick={() => onAsk("alias")}>
                <PencilIcon />
                Edit name
              </DropdownMenuItem>
              {joined && (
                <DropdownMenuItem onClick={() => onAsk("wake")}>
                  <AlarmClockIcon />
                  Wake
                </DropdownMenuItem>
              )}
            </DropdownMenuGroup>
            {a.role !== "master" && a.status === "active" && (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuGroup>
                  <DropdownMenuItem onClick={() => onAsk("master")}>
                    <CrownIcon />
                    Make master
                  </DropdownMenuItem>
                  <DropdownMenuItem onClick={() => void give(a.role === "lead" ? "agent" : "lead")}>
                    {a.role === "lead" ? <UserIcon /> : <ShieldIcon />}
                    {a.role === "lead" ? "Make agent" : "Make lead"}
                  </DropdownMenuItem>
                </DropdownMenuGroup>
              </>
            )}
            {a.role !== "master" && (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuGroup>
                  <DropdownMenuItem variant="destructive" onClick={() => onAsk("delete")}>
                    <Trash2Icon />
                    Delete
                  </DropdownMenuItem>
                </DropdownMenuGroup>
              </>
            )}
          </DropdownMenuContent>
        </DropdownMenu>
      </TableCell>
    </TableRow>
  )
}
