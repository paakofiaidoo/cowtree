import { cn } from "cn"
import { AgentName } from "@/components/face"
import { SendNote } from "@/components/send-note"
import { useTick } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"
import { Spinner } from "@/components/ui/spinner"
import { actTest, minutes } from "@/data/tests"
import type { ScriptRun, StepState, Tests } from "@/data/types"
import { useSend } from "@/state/forms"

const STEP: Record<StepState, string> = { waits: "", runs: "is running", passed: "passed", failed: "failed", stopped: "stopped" }

export function Running({ all }: { all: Tests }) {
  const open = all.runs.filter((r) => r.state === "runs" || r.state === "waits").toReversed()
  const lines = [...new Set(open.map((r) => r.line.toLowerCase()))]
  if (!lines.length) return null
  return (
    <section aria-label="Running now" className={cn("grid items-start gap-4", lines.length > 1 && "lg:grid-cols-2")}>
      {lines.map((key) => (
        <Line key={key} runs={open.filter((r) => r.line.toLowerCase() === key)} all={all} />
      ))}
    </section>
  )
}

function Line({ runs, all }: { runs: ScriptRun[]; all: Tests }) {
  const name = runs[0].line
  const now = runs.filter((r) => r.state === "runs")
  const next = runs.filter((r) => r.state === "waits")
  return (
    <section aria-label={`Line ${name}`} className="flex min-w-0 flex-col gap-4 rounded-xl border bg-card p-5">
      <p className="text-sm font-semibold text-muted-foreground">{name}</p>
      {now.map((r) => (
        <Now key={r.id} r={r} usual={all.projects.find((p) => p.name === r.project)?.tests.find((t) => t.name === r.name)?.usual ?? 0} />
      ))}
      {next.length > 0 && (
        <div className="flex flex-col gap-1.5">
          <p className="text-sm text-muted-foreground">Next. One test at a time on this line.</p>
          <ul>
            {next.map((r) => (
              <Waiting key={r.id} r={r} />
            ))}
          </ul>
        </div>
      )}
    </section>
  )
}

function Stop({ r, name }: { r: ScriptRun; name: string }) {
  const { note, sending, send } = useSend("stop:" + r.id)
  return (
    <div className="flex items-center gap-3">
      <SendNote note={note} />
      <Button variant={r.state === "runs" ? "outline" : "ghost"} size={r.state === "runs" ? "default" : "sm"} disabled={sending} aria-label={`${name} ${r.name}`} onClick={() => void send(() => actTest({ what: "stop", id: r.id }))}>
        {name}
      </Button>
    </div>
  )
}

const Waiting = ({ r }: { r: ScriptRun }) => (
  <li className="flex items-center justify-between gap-3">
    <span className="font-medium">
      {r.name} <span className="font-normal text-muted-foreground">{r.project}</span>
    </span>
    <Stop r={r} name="Take out" />
  </li>
)

function Now({ r, usual }: { r: ScriptRun; usual: number }) {
  useTick()
  const ran = Date.now() / 1000 - (r.started ?? r.at)
  const ended = r.parts.filter((p) => p.state === "passed" || p.state === "failed").length
  const of = r.result?.of ?? 0
  const through = of ? (r.result!.passed ?? 0) + (r.result!.failed ?? 0) + (r.result!.skipped ?? 0) : 0
  const share = of ? Math.min(1, through / of) : r.parts.length ? ended / r.parts.length : usual ? Math.min(0.95, ran / usual) : 0
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="flex items-center gap-2 text-lg font-bold">
            <Spinner className="size-4" />
            {r.name}
          </h2>
          <p className="text-sm text-muted-foreground">
            {r.project}. Running for {minutes(ran)}. Started by {r.who === "user" ? "you" : <AgentName name={r.who} />}.{!r.parts.length && usual > 0 && ` It takes ${minutes(usual)} most times.`}
          </p>
        </div>
        <Stop r={r} name="Stop" />
      </div>
      {share > 0 && <Progress value={share * 100} aria-label={`${Math.round(share * 100)}% done`} />}
      {r.result && typeof r.result.passed === "number" && (
        <p className="flex gap-4 text-sm font-semibold">
          {of > 0 && <span>{through} of {of}</span>}
          <span className="text-primary dark:text-done">{r.result.passed} passed</span>
          <span className={r.result.failed ? "text-destructive" : "font-normal text-muted-foreground"}>{r.result.failed} failed</span>
        </p>
      )}
      {r.parts.length > 0 && (
        <ul className="flex flex-wrap gap-2">
          {r.parts.map((p) => (
            <li key={p.name}>
              <Badge variant={p.state === "failed" ? "destructive" : "secondary"} className={cn("h-7 px-2.5", p.state === "runs" && "ring-2 ring-ring", p.state === "passed" && "text-primary dark:text-done")}>
                {p.name} {STEP[p.state]}
              </Badge>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
