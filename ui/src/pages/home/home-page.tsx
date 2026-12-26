import { ActiveCount } from "@/components/active-count"
import { HeldMerges } from "@/components/held-merges"
import { BackupLine } from "./backup-line"
import { Fragment, useMemo, type ReactNode } from "react"
import { SlidersHorizontalIcon } from "lucide-react"
import { Page, PageHead } from "@/components/page-head"
import { SwitchNotice } from "@/components/switch-notice"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { needs, people, presence } from "@/data/agents"
import { useHub } from "@/data/hub"
import { plural } from "@/lib/text"
import { setHidden, view } from "@/state/view"
import { Waits } from "./waits"
import {
  MessagesWidget,
  MockWidget,
  NowWidget,
  OrdersWidget,
  ProgressWidget,
  PullsWidget,
  QueueWidget,
  RunsWidget,
  TokensLeftWidget,
  TokensWidget,
  WorkWidget,
} from "./widgets"

type Part = { id: string; name: string; part: ReactNode }
/** Beside the first block. */
const SIDE: Part[] = [
  { id: "now", name: "Working now", part: <NowWidget /> },
  { id: "prs", name: "Pull requests", part: <PullsWidget /> },
]
const BELOW: Part[] = [
  { id: "board", name: "Work", part: <WorkWidget /> },
  { id: "prog", name: "Progress", part: <ProgressWidget /> },
  { id: "mock", name: "New mock", part: <MockWidget /> },
  { id: "msgs", name: "Latest messages", part: <MessagesWidget /> },
  { id: "runs", name: "Test runs", part: <RunsWidget /> },
  { id: "left", name: "Tokens left", part: <TokensLeftWidget /> },
  { id: "used", name: "Tokens used today", part: <TokensWidget /> },
  { id: "queue", name: "Merge queue", part: <QueueWidget /> },
  { id: "orders", name: "Your last orders", part: <OrdersWidget /> },
]
const WIDGETS: Part[] = [{ id: "you", name: "Waits for you", part: null }, ...SIDE, ...BELOW]

export function HomePage() {
  const s = useHub((x) => x)
  const hidden = view.use((v) => v.hidden)
  const waits = useMemo(() => needs(s).length, [s])
  const on = people(s).filter((a) => presence(a) === "on").length
  const shown = (parts: Part[]) => parts.filter((w) => !hidden.includes(w.id)).map((w) => <Fragment key={w.id}>{w.part}</Fragment>)
  return (
    <Page>
      <PageHead title={waits ? plural(waits, "thing waits", "things wait") + " for you" : "Nothing waits for you"} text={plural(on, "agent works", "agents work") + " now."}>
        <ActiveCount />
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button variant="ghost" className="text-muted-foreground" />}>
            <SlidersHorizontalIcon data-icon="inline-start" />
            Choose widgets
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-56">
            <DropdownMenuGroup>
              {WIDGETS.map((w) => (
                <DropdownMenuCheckboxItem
                  key={w.id}
                  closeOnClick={false}
                  checked={!hidden.includes(w.id)}
                  onCheckedChange={(show) => setHidden(show ? hidden.filter((h) => h !== w.id) : [...hidden, w.id])}
                >
                  {w.name}
                </DropdownMenuCheckboxItem>
              ))}
            </DropdownMenuGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </PageHead>
      <SwitchNotice />
      <div className="grid grid-cols-1 gap-x-12 gap-y-12 lg:grid-cols-12" data-widgets>
        {!hidden.includes("you") && <Waits />}
        <HeldMerges />
        <BackupLine />
        <div className="flex flex-col gap-10 empty:hidden lg:col-span-4">{shown(SIDE)}</div>
        {shown(BELOW)}
      </div>
    </Page>
  )
}
