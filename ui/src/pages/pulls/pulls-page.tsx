import { useMemo } from "react"
import { EllipsisIcon, ExternalLinkIcon, GitMergeIcon, GitPullRequestClosedIcon, ListPlusIcon, WrenchIcon } from "lucide-react"
import { AgentName, Face } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { SortHead, useSort, type SortColumn } from "@/components/sort-table"
import { Ago } from "@/components/time"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { live, useHub } from "@/data/hub"
import { agentOfPull, inRepair, keyOfPull, PULL_STATE, pullName, pullsIn, queued, stateOfPull, type PullTab } from "@/data/pulls"
import type { HubState, Pull } from "@/data/types"
import { view, type PullAsk } from "@/state/view"
import { Queue } from "./queue"
import { WatchList } from "./watch-list"

const TABS: [PullTab, string][] = [
  ["open", "Open"],
  ["ready", "Ready to merge"],
  ["you", "Waits for you"],
  ["bad", "Failed or conflict"],
  ["draft", "Drafts"],
  ["merged", "Merged"],
]
const ORDER = Object.keys(PULL_STATE)
const WIDE = "max-lg:hidden"

const columnsOf = (s: HubState, tab: PullTab): SortColumn<Pull>[] => [
  { id: "repo", name: "Pull request", value: (p) => p.repo + String(p.number).padStart(6, "0") },
  { id: "state", name: "State", value: (p) => ORDER.indexOf(stateOfPull(s, p)), className: "max-sm:hidden" },
  { id: "key", name: "Agent and ticket", value: (p) => keyOfPull(p) || "~", className: WIDE },
  { id: "at", name: tab === "merged" ? "Merged" : "Changed", value: (p) => p.at, down: true, className: WIDE },
]
const ask = (what: PullAsk["what"], pull: Pull) => view.set({ pullAsk: { what, pull } })

export function PullsPage() {
  const s = useHub((x) => x)
  const pulls = live.use((l) => l.pulls)
  const tab = view.use((v) => v.pullTab)
  const columns = useMemo(() => columnsOf(s, tab), [s, tab])
  const rows = useMemo(() => pullsIn(s, pulls, tab), [s, pulls, tab])
  const { list, sort, by } = useSort(rows, columns, { id: "state", down: false })

  return (
    <Page>
      <PageHead
        title="Pull requests"
        text={
          <>
            Merge it, close it, or let the queue do the work.
            {pulls && pulls.total > pulls.open.length && ` The newest ${pulls.open.length} of ${pulls.total} open ones.`}
            {!!pulls?.at && (
              <>
                {" "}
                Checked <Ago at={pulls.at} />.
              </>
            )}
          </>
        }
      />
      {pulls?.error && (
        <Alert variant="destructive">
          <AlertDescription>{pulls.error}</AlertDescription>
        </Alert>
      )}
      <div className="grid gap-x-10 gap-y-8 xl:grid-cols-[minmax(0,1fr)_19rem]">
        <div className="flex min-w-0 flex-col gap-3">
          <div className="-mx-4 overflow-x-auto border-b px-4 no-scrollbar md:mx-0 md:px-0">
            <Tabs value={tab} onValueChange={(v) => view.set({ pullTab: v as PullTab })}>
              <TabsList variant="line" className="h-10! gap-5">
                {TABS.map(([id, name]) => (
                  <TabsTrigger key={id} value={id} className="flex-none px-0 after:-bottom-1!">
                    {name}
                    <span className="font-normal text-muted-foreground">{pullsIn(s, pulls, id).length}</span>
                  </TabsTrigger>
                ))}
              </TabsList>
            </Tabs>
          </div>
          {!pulls ? (
            <div role="status" aria-label="Asking GitHub" className="flex flex-col gap-3 pt-3">
              {[0, 1, 2, 3].map((i) => (
                <Skeleton key={i} className="h-12" />
              ))}
            </div>
          ) : (
            <Table>
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  {columns.map((c) => (
                    <SortHead key={c.id} column={c} sort={sort} by={by} />
                  ))}
                  <TableHead>
                    <span className="sr-only">Actions</span>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {list.map((p) => (
                  <PullRow key={p.url} p={p} s={s} />
                ))}
                {!list.length && (
                  <TableRow className="hover:bg-transparent">
                    <TableCell colSpan={5} className="py-8 text-muted-foreground">
                      Nothing here.
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>
          )}
        </div>
        <div className="flex flex-col gap-8 max-xl:order-first">
          <WatchList />
          <Queue />
        </div>
      </div>
    </Page>
  )
}

function PullRow({ p, s }: { p: Pull; s: HubState }) {
  const inQueue = !!queued(s, p)
  const state = stateOfPull(s, p)
  const agent = agentOfPull(s, p)
  const key = keyOfPull(p)
  const repair = p.state === "conflict" && inRepair(s, p)
  const look = repair ? { name: "Conflict, being fixed", tone: "secondary" as const } : inQueue ? { name: "In the queue", tone: "secondary" as const } : PULL_STATE[state]
  const badge = <Badge variant={look.tone}>{look.name}</Badge>
  return (
    <TableRow data-id={p.url}>
      <TableCell className="w-full min-w-0 py-3 whitespace-normal">
        <a href={p.url} target="_blank" rel="noopener noreferrer" className="font-semibold wrap-anywhere underline-offset-3 hover:underline">
          {p.title}
        </a>
        <span className="block text-sm text-muted-foreground">{pullName(p)}</span>
        <span className="block pt-1.5 sm:hidden">{badge}</span>
      </TableCell>
      <TableCell className="max-sm:hidden">{badge}</TableCell>
      <TableCell className={WIDE}>
        {agent && (
          <span className="flex items-center gap-2">
            <Face name={agent} size="sm" />
            <AgentName name={agent} />
          </span>
        )}
        <span className="text-xs text-muted-foreground">{key}</span>
      </TableCell>
      <TableCell className={WIDE}>
        <Ago at={Date.parse(p.at) / 1000} className="text-muted-foreground" />
      </TableCell>
      <TableCell>{state !== "merged" && <Actions p={p} ready={p.state === "ready"} inQueue={inQueue} canFix={p.state === "conflict" && !repair} />}</TableCell>
    </TableRow>
  )
}

function Actions({ p, ready, inQueue, canFix }: { p: Pull; ready: boolean; inQueue: boolean; canFix: boolean }) {
  const canQueue = !inQueue && p.state !== "draft" && p.state !== "conflict" && p.state !== "bad"
  return (
    <div className="flex items-center justify-end gap-1">
      {!inQueue && ready && (
        <Button size="sm" className="max-sm:hidden" onClick={() => ask("merge", p)}>
          Merge
        </Button>
      )}
      {!ready && canQueue && (
        <Button size="sm" variant="outline" className="max-sm:hidden" onClick={() => ask("queue", p)}>
          Add to queue
        </Button>
      )}
      {canFix && (
        <Button size="sm" variant="outline" className="max-sm:hidden" onClick={() => ask("fix", p)}>
          Fix the conflict
        </Button>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger render={<Button variant="ghost" size="icon" aria-label={`Actions for ${pullName(p)}`} />}>
          <EllipsisIcon />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-52">
          <DropdownMenuGroup>
            <DropdownMenuItem disabled={!ready} onClick={() => ask("merge", p)}>
              <GitMergeIcon />
              Merge now
            </DropdownMenuItem>
            {canFix && (
              <DropdownMenuItem onClick={() => ask("fix", p)}>
                <WrenchIcon />
                Fix the conflict
              </DropdownMenuItem>
            )}
            <DropdownMenuItem disabled={!canQueue} onClick={() => ask("queue", p)}>
              <ListPlusIcon />
              Add to queue
            </DropdownMenuItem>
            <DropdownMenuItem render={<a href={p.url} target="_blank" rel="noopener noreferrer" />}>
              <ExternalLinkIcon />
              Open on GitHub
            </DropdownMenuItem>
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuItem variant="destructive" onClick={() => ask("close", p)}>
              <GitPullRequestClosedIcon />
              Close
            </DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  )
}
