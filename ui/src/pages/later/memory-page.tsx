import type { ReactNode } from "react"
import { AgentName } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { RichText } from "@/components/rich-text"
import { Ago, Hour } from "@/components/time"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useHub } from "@/data/hub"
import type { NoteKind } from "@/data/types"
import { view, type RulesTab } from "@/state/view"
import { HowToTest } from "./how-to-test"

const TABS: [RulesTab, string, NoteKind[]][] = [
  ["rule", "Rules and decisions", ["rule", "decision"]],
  ["state", "How things stand", ["state"]],
  ["learning", "What agents learned", ["learning"]],
  ["test", "How to test", []],
]

function Part({ title, none, rows }: { title: string; none: string; rows: ReactNode[] }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col divide-y">{rows.length ? rows : <p className="text-muted-foreground">{none}</p>}</CardContent>
    </Card>
  )
}
const Row = ({ head, sub, children }: { head: ReactNode; sub: ReactNode; children: ReactNode }) => (
  <div className="py-3 wrap-anywhere first:pt-0 last:pb-0">
    <p>
      <span className="font-semibold">{head}</span> <span className="text-sm text-muted-foreground">{sub}</span>
    </p>
    {children}
  </div>
)

export function MemoryPage() {
  const tab = view.use((v) => v.rulesTab)
  const [, title, kinds] = TABS.find(([id]) => id === tab)!
  return (
    <Page>
      <PageHead title="Rules and memory" text="What lasts. Every agent must read new rules and decisions before it can write." />
      <div className="-mx-4 overflow-x-auto border-b px-4 no-scrollbar md:mx-0 md:px-0">
        <Tabs value={tab} onValueChange={(v) => view.set({ rulesTab: v as RulesTab })}>
          <TabsList variant="line" className="h-10! gap-5">
            {TABS.map(([id, name]) => (
              <TabsTrigger key={id} value={id} className="flex-none px-0 after:-bottom-1!">
                {name}
              </TabsTrigger>
            ))}
          </TabsList>
        </Tabs>
      </div>
      {tab === "test" ? <HowToTest /> : <Notes kinds={kinds} title={title} />}
      {tab === "state" && <Now />}
    </Page>
  )
}

function Notes({ kinds, title }: { kinds: NoteKind[]; title: string }) {
  const notes = useHub((s) => s.notes)
  return (
    <Part
      title={title}
      none="None yet."
      rows={notes
        .filter((n) => kinds.includes(n.kind))
        .map((n) => (
          <Row
            key={n.id}
            head={n.topic}
            sub={
              <>
                <AgentName name={n.author} />, <Ago at={n.at} />
              </>
            }
          >
            <p className="text-sm">
              <RichText text={n.text} />
            </p>
          </Row>
        ))}
    />
  )
}

function Now() {
  const s = useHub((x) => x)
  return (
    <>
      <Part
        title="Files and devices held by an agent"
        none="None."
        rows={s.locks.map((l) => (
          <Row
            key={l.path}
            head={<AgentName name={l.agent} />}
            sub={
              <>
                until <Hour at={l.until} />
              </>
            }
          >
            <p className="font-mono text-sm">{l.path}</p>
          </Row>
        ))}
      />
      <Part
        title="Commands in the shared terminal"
        none="None."
        rows={s.runs.map((r, i) => (
          <Row
            key={i}
            head={<AgentName name={r.agent} />}
            sub={
              <>
                in {r.term}, result {r.rc}, <Ago at={r.at} />
              </>
            }
          >
            <p className="font-mono text-sm">{r.command}</p>
          </Row>
        ))}
      />
    </>
  )
}
