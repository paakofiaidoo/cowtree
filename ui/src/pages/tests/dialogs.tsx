import { useEffect, useState } from "react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import type { Script } from "@/data/types"
import { plural } from "@/lib/text"

export type Ask = { project: string; tests: Script[]; parts: string[] }

/** The first run of a command that an agent wrote or changed: the person sees it before it runs. */
export function ConfirmDialog({ ask, close, go }: { ask: Ask | null; close: () => void; go: (ask: Ask) => unknown }) {
  const [shown, setShown] = useState<Ask | null>(null)
  useEffect(() => {
    if (ask) setShown(ask)
  }, [ask])
  const it = ask ?? shown
  const fresh = it?.tests.filter((t) => t.fresh) ?? []
  const partly = it?.parts.length ?? 0
  return (
    <Dialog open={!!ask} onOpenChange={(on) => !on && close()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{fresh.length > 1 ? `First run of these ${fresh.length} commands` : "First run of this command"}</DialogTitle>
          <DialogDescription>It is new or changed in the TEST.md of {it?.project}. It runs on this computer as you. cowtree asks once, and again when the command changes.</DialogDescription>
        </DialogHeader>
        <div className="flex max-h-[50dvh] flex-col gap-3 overflow-y-auto scrollbar-thin">
          {fresh.map((t) => (
            <div key={t.name} className="flex flex-col gap-1.5">
              <p className="text-sm font-semibold">{t.name}</p>
              <pre className="rounded-lg bg-muted px-4 py-3 font-mono text-sm wrap-anywhere whitespace-pre-wrap">{[t.command, t.parts.length ? t.one : ""].filter(Boolean).join("\n")}</pre>
            </div>
          ))}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={close}>
            Cancel
          </Button>
          <Button
            onClick={() => {
              if (ask) void go(ask)
              close()
            }}
          >
            {partly ? `Run ${plural(partly, "part")}` : "Run it"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function PartsDialog({ of, close, run }: { of: { project: string; test: Script } | null; close: () => void; run: (ask: Ask) => void }) {
  const failed = of?.test.last?.parts.filter((p) => p.state === "failed").map((p) => p.name) ?? []
  const [picked, setPicked] = useState<string[]>(failed)
  if (!of) return null
  const parts = of.test.parts.filter((p) => picked.includes(p))
  return (
    <Dialog open onOpenChange={(on) => !on && close()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{of.test.name}</DialogTitle>
          <DialogDescription>Choose the parts to run.</DialogDescription>
        </DialogHeader>
        <div className="flex max-h-[50dvh] flex-col overflow-y-auto scrollbar-thin">
          {of.test.parts.map((p, i) => (
            <Field key={p} orientation="horizontal" className="min-h-11 items-center">
              <Checkbox id={"part-" + i} checked={picked.includes(p)} onCheckedChange={(on) => setPicked((old) => (on ? [...old, p] : old.filter((x) => x !== p)))} />
              <FieldLabel htmlFor={"part-" + i} className="flex-1 font-normal">
                {p}
                {failed.includes(p) && <span className="text-destructive">failed last time</span>}
              </FieldLabel>
            </Field>
          ))}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={close}>
            Cancel
          </Button>
          <Button
            disabled={!parts.length}
            onClick={() => {
              close()
              run({ project: of.project, tests: [of.test], parts })
            }}
          >
            Run {plural(parts.length, "part")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
