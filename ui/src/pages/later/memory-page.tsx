import type { ReactNode } from "react"
import { AgentName } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { RichText } from "@/components/rich-text"
import { Ago, Hour } from "@/components/time"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { useHub } from "@/data/hub"
import type { NoteKind } from "@/data/types"

const PARTS: [string, NoteKind[], string][] = [
  ["How things stand", ["state"], "No state saved yet."],
  ["Rules and decisions", ["rule", "decision"], "None yet."],
  ["What agents learned", ["learning"], "None yet."],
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
  const s = useHub((x) => x)
  return (
    <Page>
      <PageHead title="Rules and memory" text="What lasts. Every agent must read new rules and decisions before it can write." />
      {PARTS.map(([title, kinds, none]) => (
        <Part
          key={title}
          title={title}
          none={none}
          rows={s.notes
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
      ))}
      <Part
        title="Files held by an agent"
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
    </Page>
  )
}
