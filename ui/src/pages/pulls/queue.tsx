import { cn } from "cn"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Label } from "@/components/ui/label"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"
import { actPull, pullName, QUEUE_STATE, forALead, switchQueue } from "@/data/pulls"
import type { Queued, QueueRepo } from "@/data/types"
import { useSend } from "@/state/forms"

const NONE: Queued[] = []
const NO_REPOS: QueueRepo[] = []

export function Queue() {
  const list = useHub((s) => s.queue ?? NONE)
  const repos = useHub((s) => s.queues ?? NO_REPOS)
  return (
    <section aria-labelledby="queue" className="flex flex-col gap-2">
      <h2 id="queue" className="text-lg font-bold">
        Merge queue
      </h2>
      <p className="text-sm text-muted-foreground">{list.length ? "They merge one after the other, first to last." : "Empty. Add a pull request: agents add theirs, and they merge by themselves."}</p>
      {repos.length > 0 && (
        <ul aria-label="Queue of each repository" className="flex flex-col gap-2 border-y py-3">
          {repos.map((r) => (
            <Repo key={r.repo} r={r} />
          ))}
        </ul>
      )}
      {list.length > 0 && (
        <ol className="flex flex-col">
          {list.map((q, i) => (
            <Entry key={pullName(q)} q={q} place={i + 1} />
          ))}
        </ol>
      )}
    </section>
  )
}

function Repo({ r }: { r: QueueRepo }) {
  const { note, sending, send } = useSend("queue:" + r.repo)
  const name = r.repo.split("/")[1] ?? r.repo
  const says = !r.on ? "Off. Nothing merges by itself." : r.red ? `Waits: ${r.red} is red. It goes on by itself when it is green.` : "On"
  return (
    <li data-queue-repo={r.repo} className="flex flex-col gap-1">
      <Label className="flex items-center justify-between gap-3 font-normal text-foreground">
        <span className="flex min-w-0 flex-col">
          <span className="truncate font-medium">{name}</span>
          <span className={cn("text-sm text-muted-foreground", r.on && r.red && "text-destructive")}>{says}</span>
        </span>
        <Switch checked={r.on} disabled={sending} aria-label={`Queue of ${name}`} onCheckedChange={(on) => void send(() => switchQueue(r.repo, on))} />
      </Label>
      <SendNote note={note} />
    </li>
  )
}

function Entry({ q, place }: { q: Queued; place: number }) {
  const { note, sending, send } = useSend("unqueue:" + pullName(q))
  const works = ["updates", "checks", "merges", "deploys", "follows"].includes(q.state)
  const stopped = q.state === "stopped"
  const agents = useHub((s) => (q.agent ? nameOf(s, q.agent) : ""))
  return (
    <li data-queue={pullName(q)} className="flex gap-3 border-b py-3.5 last:border-0">
      <span className="w-5 shrink-0 text-lg leading-6 font-bold text-muted-foreground">{place}</span>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <a href={q.url} target="_blank" rel="noopener noreferrer" className="line-clamp-2 font-semibold underline-offset-3 hover:underline">
          {q.title}
        </a>
        <p className="text-sm text-muted-foreground">
          {pullName(q)}
          {agents && ` · added by ${agents}`}
          {!!q.task && ` · task ${q.task}`}
        </p>
        {q.proof && <p className="text-sm wrap-anywhere text-muted-foreground">Proof: {q.proof}</p>}
        <p className={cn("flex items-center gap-2 text-sm font-medium", stopped && "text-destructive")}>
          {works && <Spinner className="size-3.5" />}
          {QUEUE_STATE[q.state]}
          {q.why && `: ${q.why}`}
          {q.state === "hold" && q.hold && `: ${q.hold}`}
        </p>
        {q.state === "hold" && <p className="text-sm wrap-anywhere">{q.read ? `Read by ${q.read}` : "Not read by a seat."}{forALead(q) && " A lead's PASS releases it."}</p>}
        <SendNote note={note} />
        {q.state === "hold" && (
          <Button size="sm" className="mt-1 self-start" disabled={sending} aria-label={`Yes, merge ${pullName(q)}`} onClick={() => void send(() => actPull(q, "yes"))}>
            Yes, merge it
          </Button>
        )}
      </div>
      <Button variant="ghost" size="sm" disabled={sending || q.state === "merges" || q.state === "deploys"} aria-label={`Remove ${pullName(q)} from the queue`} onClick={() => void send(() => actPull(q, "unqueue"))}>
        Remove
      </Button>
    </li>
  )
}
