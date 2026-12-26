import { useState } from "react"
import { cn } from "cn"
import { ChevronRightIcon } from "lucide-react"
import { AgentName } from "@/components/face"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { act, useHub } from "@/data/hub"
import type { Watch } from "@/data/types"
import { useSend } from "@/state/forms"
import { view } from "@/state/view"

const NONE: Watch[] = []
const STATE: Record<string, string> = { runs: "Running since", green: "Green", failed: "Failed", cancelled: "Cancelled", merged: "Merged", closed: "Closed", none: "No check started", lost: "GitHub did not answer", late: "Not ended after 6 hours", off: "Not watched any more" }
const KEPT = 10

/** One row for each branch and kind of run: the newest one. */
function newest(list: Watch[]) {
  const rows = new Map<string, Watch>()
  for (const w of [...list].sort((a, b) => a.id - b.id)) rows.set(`${w.repo} ${w.flow} ${w.branch || w.number}`, w)
  return [...rows.values()]
}

export function WatchList() {
  const all = useHub((s) => s.watches ?? NONE)
  const [open, setOpen] = useState(false)
  const rows = newest(all)
  const running = rows.filter((w) => !w.ended)
  const ended = rows
    .filter((w) => w.ended)
    .sort((a, b) => b.ended! - a.ended!)
    .slice(0, KEPT)
  return (
    <section aria-labelledby="watched" className="flex flex-col gap-2">
      <h2 id="watched" className="text-lg font-bold">
        Watch list
      </h2>
      <h3 className="text-sm font-semibold">Running now</h3>
      {running.length ? <Rows list={running} /> : <p className="text-sm text-muted-foreground">Nothing is running.</p>}
      {ended.length > 0 && (
        <Collapsible open={open} onOpenChange={setOpen}>
          <CollapsibleTrigger render={<Button variant="ghost" size="sm" className="-ml-2.5" />}>
            <ChevronRightIcon data-icon="inline-start" className={cn(open && "rotate-90")} />
            Ended ({ended.length})
          </CollapsibleTrigger>
          <CollapsibleContent>
            <Rows list={ended} />
          </CollapsibleContent>
        </Collapsible>
      )}
    </section>
  )
}

function Rows({ list }: { list: Watch[] }) {
  return (
    <ul className="flex flex-col">
      {list.map((w) => (
        <Entry key={w.id} w={w} />
      ))}
    </ul>
  )
}

function Entry({ w }: { w: Watch }) {
  const { note, sending, send } = useSend("watch:" + w.id)
  const why = w.tally || (w.why.startsWith("not green") ? "" : w.why)
  return (
    <li className="flex flex-col gap-1 border-b py-3.5 last:border-0">
      <a href={w.url} target="_blank" rel="noopener noreferrer" className="line-clamp-2 font-semibold underline-offset-3 hover:underline">
        {w.label || w.title}
      </a>
      <p className="text-sm text-muted-foreground">
        {w.repo.split("/").pop()}, {w.flow || "run"}, for <AgentName name={w.agent} />
      </p>
      <p className={cn("text-sm font-medium", w.state === "failed" && "text-destructive")}>
        {STATE[w.state] ?? w.state} <Ago at={w.ended ?? w.at} />
        {why && `: ${why}`}
      </p>
      {w.next && !w.ended && <p className="text-sm">Then: {w.next}</p>}
      <SendNote note={note} />
      <div className="-ml-2.5 flex flex-wrap gap-1">
        {w.state === "failed" && (
          <Button variant="ghost" size="sm" nativeButton={false} render={<a href={w.url} target="_blank" rel="noopener noreferrer" />}>
            Open the run
          </Button>
        )}
        {w.task > 0 && (
          <Button variant="ghost" size="sm" onClick={() => view.set({ task: w.task })}>
            Card T{w.task}
          </Button>
        )}
        {!w.ended && (
          <Button variant="ghost" size="sm" disabled={sending} onClick={() => void send(() => act("unwatch", { id: w.id }))}>
            Stop watching
          </Button>
        )}
      </div>
    </li>
  )
}
