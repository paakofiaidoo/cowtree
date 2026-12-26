import { useState } from "react"
import { cn } from "cn"
import { AgentName } from "@/components/face"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Toggle } from "@/components/ui/toggle"
import { act, useHub } from "@/data/hub"
import type { Watch } from "@/data/types"
import { useSend } from "@/state/forms"

const NONE: Watch[] = []
const STATE: Record<string, string> = { runs: "Watched since", green: "Green", failed: "Failed", cancelled: "Cancelled", merged: "Merged", closed: "Closed", none: "No check started", lost: "GitHub did not answer", late: "Not ended after 6 hours", off: "Not watched any more" }

export function WatchList() {
  const all = useHub((s) => s.watches ?? NONE)
  const [done, setDone] = useState(false)
  const ended = all.filter((w) => w.ended).length
  const list = all.filter((w) => !!w.ended === done)
  return (
    <section aria-labelledby="watched" className="flex flex-col gap-2">
      <header className="flex items-center justify-between gap-3">
        <h2 id="watched" className="text-lg font-bold">
          Watch list
        </h2>
        {(ended > 0 || done) && (
          <Toggle size="sm" variant="outline" pressed={done} onPressedChange={setDone}>
            Done ({ended})
          </Toggle>
        )}
      </header>
      <p className="text-sm text-muted-foreground">{done ? "What ended in the last day." : list.length ? "cowtree looks at GitHub for the agents. The agent gets a message when a run ends." : "Empty. An agent puts a run here with: cowtree chat watch <link>"}</p>
      {list.length > 0 && (
        <ul className="flex flex-col">
          {list.map((w) => (
            <Entry key={w.id} w={w} />
          ))}
        </ul>
      )}
    </section>
  )
}

function Entry({ w }: { w: Watch }) {
  const { note, sending, send } = useSend("watch:" + w.id)
  const bad = w.state === "failed"
  return (
    <li className="flex flex-col gap-1 border-b py-3.5 last:border-0">
      <a href={w.url} target="_blank" rel="noopener noreferrer" className="line-clamp-2 font-semibold underline-offset-3 hover:underline">
        {w.title}
      </a>
      <p className="text-sm text-muted-foreground">
        {w.repo.split("/").pop()}, for <AgentName name={w.agent} />
      </p>
      <p className={cn("text-sm font-medium", bad && "text-destructive")}>
        {STATE[w.state] ?? w.state} <Ago at={w.ended ?? w.at} />
        {w.why && `: ${w.why}`}
      </p>
      {w.next && !w.ended && <p className="text-sm">Then: {w.next}</p>}
      <SendNote note={note} />
      {!w.ended && (
        <Button variant="ghost" size="sm" className="-ml-2.5 self-start" disabled={sending} onClick={() => void send(() => act("unwatch", { id: w.id }))}>
          Stop watching
        </Button>
      )}
    </li>
  )
}
