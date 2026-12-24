import { useEffect, useState } from "react"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { toast } from "@/components/ui/toast"
import { api } from "@/data/api"
import { live, refresh } from "@/data/hub"
import { actTest } from "@/data/tests"
import type { Example } from "@/data/types"
import { useSend } from "@/state/forms"

const RULES = [
  "A new test script goes into TEST.md in the same pull request.",
  "Each test says how to run it whole and how to run one part.",
  "A script gives exit code 0 only when all is passed.",
  "The last line gives the numbers: 12 passed, 1 failed, 2 skipped.",
  "No passwords in TEST.md or in a report.",
]

export function HowToTest() {
  const [help, setHelp] = useState<{ guide: string; examples: Example[] } | null>(null)
  const [copy, setCopy] = useState<Example | null>(null)
  useEffect(() => {
    void api.examples().then(setHelp, () => {})
    void refresh("tests")
  }, [])
  return (
    <>
      <div className="grid gap-x-10 gap-y-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <section aria-labelledby="file" className="flex min-w-0 flex-col gap-3">
          <h2 id="file" className="text-lg font-bold">
            One file per project: TEST.md
          </h2>
          <p className="max-w-prose">It is in the main folder of the project. It lists every test script and how to run it. cowtree reads it and fills the Tests page. People and agents can read it too.</p>
          <pre className="overflow-x-auto rounded-xl bg-foreground p-5 font-mono text-sm leading-6 text-background dark:bg-muted dark:text-foreground scrollbar-thin">{help?.guide.trim()}</pre>
        </section>
        <section aria-labelledby="rules" className="flex flex-col gap-3">
          <h2 id="rules" className="text-lg font-bold">
            Rules for agents
          </h2>
          <ul className="flex flex-col gap-3 text-sm">
            {RULES.map((r) => (
              <li key={r}>{r}</li>
            ))}
          </ul>
        </section>
      </div>
      <section aria-labelledby="examples" className="flex flex-col gap-3">
        <div>
          <h2 id="examples" className="text-lg font-bold">
            Start from an example
          </h2>
          <p className="text-sm text-muted-foreground">Each one is a working script. Your agent can get it too: ask it to "add a phone test with cowtree".</p>
        </div>
        <ul className="divide-y rounded-xl border bg-card">
          {help?.examples.map((e) => (
            <li key={e.id} className="grid items-center gap-x-6 gap-y-2 px-5 py-4 sm:grid-cols-[minmax(0,1fr)_auto] lg:grid-cols-[minmax(0,1fr)_16rem_auto]">
              <div>
                <h3 className="font-semibold">{e.name}</h3>
                <p className="text-sm text-muted-foreground">{e.about}</p>
              </div>
              <p className="text-sm text-muted-foreground max-lg:order-last max-lg:col-span-full">{e.with}</p>
              <Button variant="outline" className="justify-self-start" onClick={() => setCopy(e)}>
                Copy to my project
              </Button>
            </li>
          ))}
        </ul>
      </section>
      <CopyDialog example={copy} close={() => setCopy(null)} />
    </>
  )
}

function CopyDialog({ example, close }: { example: Example | null; close: () => void }) {
  const tests = live.use((l) => l.tests)
  const names = tests ? [...tests.projects.map((p) => p.name), ...tests.without] : []
  const [project, setProject] = useState("")
  const { note, sending, say, send } = useSend("copy")
  const shut = () => {
    say(null)
    close()
  }
  async function go() {
    if (!example || !project) return say({ ok: false, text: "Choose a project." })
    const done = await send(() => actTest({ what: "copy", example: example.id, project }))
    if (!done) return
    toast.add({ title: done.said, type: "success" })
    shut()
  }
  return (
    <Dialog open={!!example} onOpenChange={(on) => !on && shut()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Copy "{example?.name}"</DialogTitle>
          <DialogDescription>The script goes into tests/cowtree in the project, and into its TEST.md. Files that are there stay as they are.</DialogDescription>
        </DialogHeader>
        <Field>
          <FieldLabel htmlFor="copy-to">Project</FieldLabel>
          <Select value={project} onValueChange={(v) => setProject(v ?? "")}>
            <SelectTrigger id="copy-to" className="w-full">
              <SelectValue>{project || "Choose a project"}</SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              <SelectGroup>
                {names.map((n) => (
                  <SelectItem key={n} value={n}>
                    {n}
                  </SelectItem>
                ))}
              </SelectGroup>
            </SelectContent>
          </Select>
        </Field>
        <SendNote note={note} />
        <DialogFooter>
          <Button variant="outline" onClick={shut}>
            Cancel
          </Button>
          <Button disabled={sending} onClick={() => void go()}>
            Copy
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
