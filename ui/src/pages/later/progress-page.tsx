import { useState } from "react"
import { CountBar } from "@/components/count-bar"
import { Page, PageHead } from "@/components/page-head"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { Skeleton } from "@/components/ui/skeleton"
import { live } from "@/data/hub"
import { KINDS, percent, RUN_STATE, runName, sum, total } from "@/data/progress"
import type { Product, TestRun } from "@/data/types"
import { cap, cut } from "@/lib/text"

const RUN_BADGE = { runs: "outline", done: "ok", stopped: "destructive" } as const

/** The words of a test report without tables, headings and file paths. */
const lines = (t: string) =>
  t
    .split("\n")
    .filter((l) => l.trim() && !/^[#|\s-]*$/.test(l) && !/^#|^\|/.test(l))
    .join(" ")
    .replace(/(?:Screenshots: )?[~\w./-]*\/[\w./-]+\/[\w./-]+/g, "")
    .replace(/[*`]/g, "")

export function ProgressPage() {
  const p = live.use((l) => l.progress)
  const list = p ? p.products.toSorted((a, b) => sum(b) - sum(a)) : []
  const all = p && total(p)
  return (
    <Page>
      <PageHead title="Progress" text="Counted from the to-do list of each product." />
      {!p || !all ? (
        <Skeleton className="h-40 w-full" />
      ) : !p.todo ? (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>No to-do folder is set</EmptyTitle>
            <EmptyDescription>The master runs: cowtree chat page --todo &lt;folder&gt;</EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <>
          <section className="flex flex-col gap-2">
            <p className="text-xl font-bold">
              {all.done} of {sum(all)} done
            </p>
            <CountBar counts={all} />
            <p className="text-sm text-muted-foreground">{KINDS.map((k) => `${all[k.id]} ${k.name}`).join(", ")}</p>
          </section>
          <div className="grid gap-6 lg:grid-cols-2">
            <section className="flex min-w-0 flex-col gap-3">
              <h2 className="text-lg font-bold">Products</h2>
              {list.map((one) => (
                <ProductCard key={one.name} product={one} />
              ))}
            </section>
            <section className="flex min-w-0 flex-col gap-3">
              <h2 className="text-lg font-bold">Test runs</h2>
              {p.runs.length ? p.runs.map((r) => <Run key={r.name} run={r} />) : <p className="text-muted-foreground">No runs in the last two weeks.</p>}
            </section>
          </div>
        </>
      )}
    </Page>
  )
}

function ProductCard({ product: p }: { product: Product }) {
  const [open, setOpen] = useState(false)
  return (
    <Card data-id={p.name} className="gap-3">
      <CardHeader>
        <CardTitle className="flex items-center justify-between gap-3">
          {cap(p.name)}
          <Button variant="ghost" size="sm" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? "Hide" : "Show"} rows
          </Button>
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2">
        <CountBar counts={p} />
        <p className="text-sm text-muted-foreground">
          {percent(p)}% done, {sum(p) - p.done} left
        </p>
        {open &&
          (["testing", "doing", "blocked"] as const).map((k) =>
            p.rows[k].length ? (
              <div key={k}>
                <h3 className="font-semibold">
                  {cap(KINDS.find((x) => x.id === k)!.name)} ({p[k]})
                </h3>
                <ul className="list-disc pl-5 text-sm wrap-anywhere">
                  {p.rows[k].slice(0, 15).map((row, i) => (
                    <li key={i}>{row}</li>
                  ))}
                </ul>
              </div>
            ) : null,
          )}
        {open && !p.testing && !p.doing && !p.blocked && <p className="text-sm text-muted-foreground">Nothing is in progress.</p>}
      </CardContent>
    </Card>
  )
}

function Run({ run: r }: { run: TestRun }) {
  return (
    <Card data-id={r.name} className="gap-2">
      <CardHeader>
        <CardTitle className="flex items-center justify-between gap-3">
          {runName(r)}
          <Badge variant={RUN_BADGE[r.state]}>{RUN_STATE[r.state]}</Badge>
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-1 text-sm">
        {r.percent != null && (
          <p>
            {r.percent}%, {r.issues || 0} {r.issues === 1 ? "fault" : "faults"}
            {r.state === "runs" && r.now ? `. Now: ${r.now}` : ""}
          </p>
        )}
        {r.text && <p className="wrap-anywhere text-muted-foreground">{cut(lines(r.text), 170)}</p>}
        <p className="text-muted-foreground">
          <Ago at={r.at} />
        </p>
      </CardContent>
    </Card>
  )
}
