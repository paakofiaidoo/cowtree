import { keyOf } from "@/data/agents"
import { useEffect, useState } from "react"
import { AgentName } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { live, refresh } from "@/data/hub"
import { actTest, busyRun, minutes, startTest } from "@/data/tests"
import type { Script, ScriptProject, ScriptRun, Tests } from "@/data/types"
import { plural } from "@/lib/text"
import { useSend } from "@/state/forms"
import { openPage, view } from "@/state/view"
import { ConfirmDialog, PartsDialog, type Ask } from "./dialogs"
import { ReportDialog } from "./report-dialog"
import { Result } from "./result"
import { Running } from "./running"

export function TestsPage() {
  const all = live.use((l) => l.tests)
  useEffect(() => {
    void refresh("tests", true)
    const timer = setInterval(() => void refresh("tests"), 3000)
    return () => clearInterval(timer)
  }, [])
  return (
    <Page>
      <PageHead title="Tests" text="Scripts test for you on this computer. They need no agent and no tokens." />
      {!all ? (
        <div role="status" aria-label="Reading the tests" className="flex flex-col gap-3">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-20" />
          ))}
        </div>
      ) : !all.root ? (
        <Alert>
          <AlertDescription>
            <p>cowtree does not know the folder of your projects yet. Run this once in a terminal:</p>
            <code className="font-mono text-foreground">cowtree chat page --projects ~/your-projects</code>
          </AlertDescription>
        </Alert>
      ) : (
        <List all={all} />
      )}
    </Page>
  )
}

const seeExamples = () => {
  openPage("memory")
  view.set({ rulesTab: "test" })
}

function List({ all }: { all: Tests }) {
  const [tab, setTab] = useState("")
  const [ask, setAsk] = useState<Ask | null>(null)
  const [parts, setParts] = useState<{ project: string; test: Script } | null>(null)
  const [report, setReport] = useState(0)
  const start = useSend("test")
  const names = [...all.projects.map((p) => p.name), ...all.without]
  const one = view.use((v) => v.project)
  const shown = names.includes(tab) ? tab : (names.find((n) => keyOf(n) === one) ?? "")
  const projects = all.projects.filter((p) => !shown || p.name === shown)
  const without = all.without.filter((n) => !shown || n === shown)
  const done = all.runs.filter((r) => r.ended && (!shown || r.project === shown))

  function run(want: Ask) {
    if (want.tests.some((t) => t.fresh)) return setAsk(want)
    void go(want)
  }
  const go = (want: Ask) =>
    start.send(async () => {
      for (const t of want.tests) await startTest(want.project, t, want.parts)
    })

  return (
    <>
      <div className="-mx-4 overflow-x-auto border-b px-4 no-scrollbar md:mx-0 md:px-0">
        <Tabs value={shown} onValueChange={(v) => setTab(String(v))}>
          <TabsList variant="line" className="h-10! gap-5">
            {["", ...names].map((n) => (
              <TabsTrigger key={n} value={n} className="flex-none px-0 after:-bottom-1!">
                {n || "All"}
                <span className="font-normal text-muted-foreground">{n ? (all.projects.find((p) => p.name === n)?.tests.length ?? 0) : all.projects.reduce((sum, p) => sum + p.tests.length, 0)}</span>
              </TabsTrigger>
            ))}
          </TabsList>
        </Tabs>
      </div>
      <Running all={all} />
      <SendNote note={start.note} />
      {projects.map((p) => (
        <Project key={p.name} p={p} runs={all.runs} sending={start.sending} run={run} parts={(test) => setParts({ project: p.name, test })} />
      ))}
      {!all.projects.length && !without.length && <NoTests />}
      {without.length > 0 && <Without names={without} />}
      {done.length > 0 && <Reports runs={done} open={setReport} />}
      <ConfirmDialog ask={ask} close={() => setAsk(null)} go={go} />
      <PartsDialog key={parts ? parts.project + parts.test.name : ""} of={parts} close={() => setParts(null)} run={run} />
      <ReportDialog id={report} close={() => setReport(0)} />
    </>
  )
}

const Rows = ({ children }: { children: React.ReactNode }) => <ul className="divide-y rounded-xl border bg-card">{children}</ul>

function Project({ p, runs, sending, run, parts }: { p: ScriptProject; runs: ScriptRun[]; sending: boolean; run: (ask: Ask) => void; parts: (test: Script) => void }) {
  const ready = p.tests.filter((t) => !t.missing && !busyRun(runs, p.name, t.name))
  return (
    <section aria-label={p.name} className="flex flex-col gap-2">
      <div className="flex items-end justify-between gap-4">
        <div className="min-w-0">
          <h2 className="text-lg font-bold">{p.name}</h2>
          <p className="truncate text-sm text-muted-foreground">Read from {p.file}</p>
        </div>
        {p.tests.length > 1 && (
          <Button variant="ghost" disabled={sending || !ready.length} onClick={() => run({ project: p.name, tests: ready, parts: [] })}>
            Run all<span className="max-sm:sr-only"> of {p.name}</span>
          </Button>
        )}
      </div>
      <Rows>
        {p.tests.map((t) => {
          const busy = busyRun(runs, p.name, t.name)
          return (
            <li key={t.name} className="grid items-center gap-x-6 gap-y-2.5 px-5 py-4 md:grid-cols-[minmax(0,1fr)_17rem_9.5rem]">
              <div className="min-w-0">
                <h3 className="font-semibold">{t.name}</h3>
                <p className="text-sm text-muted-foreground">{[t.about, t.parts.length ? plural(t.parts.length, "part") : ""].filter(Boolean).join(" ")}</p>
              </div>
              <div className="text-sm">
                <p>
                  <Result run={t.last} />
                </p>
                {t.last?.ended ? (
                  <p className="text-muted-foreground">
                    <Ago at={t.last.ended} />
                  </p>
                ) : (
                  t.fresh && <p className="text-muted-foreground">New in TEST.md</p>
                )}
              </div>
              <div className="flex gap-2 md:justify-end">
                {t.parts.length > 0 && !t.missing && (
                  <Button variant="outline" disabled={busy || sending} aria-label={`Parts of ${t.name}`} onClick={() => parts(t)}>
                    Parts
                  </Button>
                )}
                <Button disabled={busy || sending || !!t.missing} aria-label={t.missing ? undefined : `Run ${t.name}`} onClick={() => run({ project: p.name, tests: [t], parts: [] })}>
                  {t.missing ? "No phone" : busy ? "Runs" : "Run"}
                </Button>
              </div>
            </li>
          )
        })}
      </Rows>
    </section>
  )
}

const NoTests = () => (
  <section className="flex flex-col items-start gap-3">
    <p>No project has a TEST.md yet. Put the file in the main folder of a project. Then its tests show here.</p>
    <Button variant="outline" onClick={seeExamples}>
      See the examples
    </Button>
  </section>
)

function Without({ names }: { names: string[] }) {
  return (
    <section aria-labelledby="without" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-end justify-between gap-x-4 gap-y-2">
        <div>
          <h2 id="without" className="text-lg font-bold">
            No TEST.md yet
          </h2>
          <p className="text-sm text-muted-foreground">Put the file in the main folder of the project. Then its tests show here.</p>
        </div>
        <Button variant="ghost" onClick={seeExamples}>
          See the examples
        </Button>
      </div>
      <Rows>
        {names.map((n) => (
          <Missing key={n} name={n} />
        ))}
      </Rows>
    </section>
  )
}

function Missing({ name }: { name: string }) {
  const { note, sending, send } = useSend("ask:" + name)
  return (
    <li className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 px-5 py-3">
      <h3 className="font-semibold">{name}</h3>
      {note?.ok ? (
        <SendNote note={note} />
      ) : (
        <div className="flex items-center gap-3">
          <SendNote note={note} />
          <Button variant="outline" size="sm" disabled={sending} aria-label={`Ask an agent to write TEST.md for ${name}`} onClick={() => void send(() => actTest({ what: "ask", project: name }), "It is on the Work page.")}>
            Ask an agent to write it
          </Button>
        </div>
      )}
    </li>
  )
}

function Reports({ runs, open }: { runs: ScriptRun[]; open: (id: number) => void }) {
  return (
    <section aria-labelledby="reports" className="flex flex-col gap-2">
      <h2 id="reports" className="text-lg font-bold">
        Reports
      </h2>
      <div className="rounded-xl border bg-card px-3">
        <Table>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead>Test</TableHead>
              <TableHead className="max-sm:hidden">Result</TableHead>
              <TableHead className="max-lg:hidden">Started by</TableHead>
              <TableHead className="max-lg:hidden">Took</TableHead>
              <TableHead>When</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {runs.map((r) => (
              <TableRow key={r.id}>
                <TableCell className="py-3 whitespace-normal">
                  <Button variant="link" className="h-auto p-0 text-left font-semibold whitespace-normal text-foreground" onClick={() => open(r.id)}>
                    {r.name}
                  </Button>
                  <span className="block text-sm text-muted-foreground">
                    {r.project}, {r.parts.length ? r.parts.map((p) => p.name).join(", ") : "all of it"}
                  </span>
                  <span className="block text-sm sm:hidden">
                    <Result run={r} />
                  </span>
                </TableCell>
                <TableCell className="max-sm:hidden">
                  <Result run={r} />
                </TableCell>
                <TableCell className="max-lg:hidden">{r.who === "user" ? "You" : <AgentName name={r.who} />}</TableCell>
                <TableCell className="max-lg:hidden">{r.started && r.ended ? minutes(r.ended - r.started) : ""}</TableCell>
                <TableCell>
                  <Ago at={r.ended ?? r.at} className="text-muted-foreground" />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </section>
  )
}
