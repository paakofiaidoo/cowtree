import { useEffect, useState } from "react"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Skeleton } from "@/components/ui/skeleton"
import { api } from "@/data/api"
import { live } from "@/data/hub"
import { actTest, startTest } from "@/data/tests"
import type { Report } from "@/data/types"
import { plural } from "@/lib/text"
import { useSend } from "@/state/forms"
import { Result } from "./result"

export function ReportDialog({ id, close }: { id: number; close: () => void }) {
  const [report, setReport] = useState<Report | null>(null)
  const { note, sending, say, send } = useSend("report")
  useEffect(() => {
    if (!id) return
    setReport(null)
    say(null)
    let here = true
    void api.report(id).then(
      (r) => here && setReport(r),
      (e: Error) => here && say({ ok: false, text: e.message }),
    )
    return () => void (here = false)
  }, [id, say])
  return (
    <Dialog open={!!id} onOpenChange={(on) => !on && close()}>
      <DialogContent className="max-h-[88dvh] overflow-y-auto scrollbar-thin sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>{report ? report.name : "Report"}</DialogTitle>
          <DialogDescription>
            {report && (
              <>
                {report.project}, <Ago at={report.ended ?? report.at} />. <Result run={report} />
              </>
            )}
          </DialogDescription>
        </DialogHeader>
        {report ? <Body r={report} /> : <Skeleton className="h-40" />}
        <SendNote note={note} />
        {report && report.state !== "passed" && <Next r={report} sending={sending} close={close} send={send} />}
      </DialogContent>
    </Dialog>
  )
}

function Body({ r }: { r: Report }) {
  return (
    <>
      {r.failures.length > 0 && (
        <section className="flex flex-col gap-2">
          <h3 className="font-bold">What failed</h3>
          <ul className="divide-y rounded-lg border">
            {r.failures.map((f) => (
              <li key={f} className="px-4 py-2.5 text-sm wrap-anywhere">
                {f}
              </li>
            ))}
          </ul>
        </section>
      )}
      {r.pictures.length > 0 && (
        <section className="flex flex-col gap-2">
          <h3 className="font-bold">Pictures</h3>
          <ul className="flex gap-3 overflow-x-auto pb-2 scrollbar-thin">
            {r.pictures.map((p) => {
              const src = `/shot/${r.id}/${r.token}/${p.split("/").map(encodeURIComponent).join("/")}`
              return (
                <li key={p} className="w-40 shrink-0">
                  <a href={src} target="_blank" rel="noopener noreferrer" className="text-xs text-muted-foreground hover:underline">
                    <img src={src} alt="" loading="lazy" className="mb-1 h-52 w-full rounded-lg border object-cover object-top" />
                    <span className="line-clamp-2 wrap-anywhere">{p}</span>
                  </a>
                </li>
              )
            })}
          </ul>
        </section>
      )}
      <section className="flex min-w-0 flex-col gap-2">
        <h3 className="font-bold">End of the log</h3>
        <pre className="max-h-72 overflow-auto rounded-lg bg-muted px-4 py-3 font-mono text-xs leading-5 whitespace-pre-wrap scrollbar-thin">{r.end || "The script wrote nothing."}</pre>
      </section>
    </>
  )
}

function Next({ r, sending, close, send }: { r: Report; sending: boolean; close: () => void; send: ReturnType<typeof useSend>["send"] }) {
  const test = live.use((l) => l.tests)?.projects.find((p) => p.name === r.project)?.tests.find((t) => t.name === r.name)
  const again = r.parts.filter((p) => p.state !== "passed").map((p) => p.name)
  async function run() {
    if (test && (await send(() => startTest(r.project, test, again)))) close()
  }
  return (
    <DialogFooter>
      <Button variant="outline" disabled={sending} onClick={() => void send(() => actTest({ what: "repair", id: r.id }), "It is on the Work page. An agent takes it from there.")}>
        Give the faults to an agent
      </Button>
      {test && !test.fresh && !test.missing && (
        <Button disabled={sending} onClick={() => void run()}>
          {again.length ? `Run ${plural(again.length, "failed part")} again` : "Run it again"}
        </Button>
      )}
    </DialogFooter>
  )
}
