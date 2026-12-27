import { useEffect, useRef, useState } from "react"
import { ArrowLeftIcon } from "lucide-react"
import { MockDecide } from "@/components/mock-decide"
import { NewVersion, SendScreen } from "@/components/mock-live"
import { Drafts } from "@/components/mock-drafts"
import { MockPreview, mockAddress } from "@/components/mock-preview"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"
import { useDraft } from "@/state/forms"
import type { Mock } from "@/data/types"
import { view } from "@/state/view"
import { useDesigns } from "@/data/design"
import { open as openInDesign } from "../design/open"
import { MockAnswer } from "../chat/need-card"

const STATUS = { open: ["Waits for your answer", "wait"], approved: ["Approved", "ok"], changes: ["Changes asked", "outline"], changing: ["Being changed", "secondary"], disapproved: ["Disapproved", "destructive"] } as const
const FILTERS = [
  ["open", "Waiting"],
  ["changing", "Being changed"],
  ["approved", "Approved"],
  ["disapproved", "Disapproved"],
] as const
type Filter = (typeof FILTERS)[number][0]
/** Both wait for the agent, not for the person. */
const group = (m: Mock): Filter => (m.status === "changes" ? "changing" : m.status)
const FIRST: Record<Filter, string> = { open: "Nothing waits for you.", changing: "No agent changes a mock now.", approved: "You approved no mock yet.", disapproved: "You disapproved no mock yet." }

function Answered({ mock: m }: { mock: Mock }) {
  if (m.status === "open" || !m.note) return null
  return (
    <p className="text-sm break-words">
      {m.status === "changing" ? "What changes" : "Your note"}: {m.note}
    </p>
  )
}
const WIDTHS = [
  ["390", "Phone"],
  ["768", "Tablet"],
  ["full", "Full width"],
] as const

function MockCard({ mock: m }: { mock: Mock }) {
  const s = useHub((x) => x)
  return (
    <Card className="h-full gap-3 pt-3">
      <CardContent className="flex flex-col gap-2 px-3">
        <MockPreview mock={m} />
        <Button variant="link" className="h-auto justify-start p-0 text-left text-base font-semibold whitespace-normal text-foreground" onClick={() => view.set({ mock: m.id })}>
          {m.title}
        </Button>
        <p className="text-sm break-words text-muted-foreground">
          {m.product && m.product + ". "}From {nameOf(s, m.agent)}, version {m.version}, <Ago at={m.at} />
        </p>
        <Badge variant={STATUS[m.status][1]}>{STATUS[m.status][0]}</Badge>
        <Answered mock={m} />
        {m.drafts && (
          <Button variant="link" className="h-auto justify-start p-0" onClick={() => view.set({ mock: m.id })}>
            Your notes are kept: {m.drafts.length}
          </Button>
        )}
        {m.status === "open" && <MockDecide mock={m} />}
      </CardContent>
    </Card>
  )
}

function Cards({ mocks }: { mocks: Mock[] }) {
  return (
    <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
      {mocks.map((m) => (
        <li key={m.id} data-id={m.id}>
          <MockCard mock={m} />
        </li>
      ))}
    </ul>
  )
}

/** What waits for the person, newest first. */
export function ToApprove() {
  const mocks = useHub((x) => x.mocks)
  const waiting = mocks.filter((m) => m.status === "open").sort((a, b) => b.at - a.at)
  return waiting.length ? <Cards mocks={waiting} /> : <p className="text-sm text-muted-foreground">{FIRST.open}</p>
}

export function AllMocks() {
  const s = useHub((x) => x)
  const [picked, setFilter] = useState<Filter | null>(null)
  const count = (f: Filter) => s.mocks.filter((m) => group(m) === f).length
  const filter = picked ?? (count("open") || !s.mocks.length ? "open" : "approved")
  const shown = s.mocks.filter((m) => group(m) === filter)
  if (!s.mocks.length)
    return (
      <Empty>
        <EmptyHeader>
          <EmptyTitle>No mocks yet</EmptyTitle>
          <EmptyDescription>An agent shows one with: cowtree chat mock &lt;file&gt; &lt;title&gt;</EmptyDescription>
        </EmptyHeader>
      </Empty>
    )
  return (
    <>
      <ToggleGroup variant="outline" className="flex-wrap" value={[filter]} onValueChange={(v) => v[0] && setFilter(v[0] as Filter)} aria-label="Which mocks to show">
        {FILTERS.map(([f, name]) => (
          <ToggleGroupItem key={f} value={f}>
            {name} {count(f)}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      {shown.length === 0 && <p className="text-sm text-muted-foreground">{FIRST[filter]}</p>}
      <Cards mocks={shown} />
    </>
  )
}

/** A mock may write in the note box, and nothing else: only the person sends an answer. Own words stay above. */
function useMockNote(id: number) {
  const frame = useRef<HTMLIFrameElement>(null)
  const box = `mock${id}-text`
  const [text, setText] = useDraft(box, "")
  const last = useRef("")
  useEffect(() => {
    const take = (e: MessageEvent) => {
      const note: unknown = e.data?.cowtreeMockNote
      if (!frame.current || e.source !== frame.current.contentWindow || typeof note !== "string") return
      const own = (last.current ? text.replace(last.current, "") : text).trim()
      last.current = note.slice(0, 20000)
      setText([own, last.current].filter(Boolean).join("\n").slice(0, 20000))
      document.getElementById(box)?.focus()
    }
    addEventListener("message", take)
    return () => removeEventListener("message", take)
  }, [box, text, setText])
  return frame
}

export function Big({ mock: m }: { mock: Mock }) {
  const s = useHub((x) => x)
  const [width, setWidth] = useState<string>("full")
  const src = mockAddress(m)
  const frame = useMockNote(m.id)
  // A new version waits for a press, so the frame is never drawn again under what the person types.
  const [shown, setShown] = useState(m.version)
  const [seen, setSeen] = useState(m.version)
  const stale = m.version > seen
  const designs = useDesigns()
  const design = designs?.installed ? designs.files.find((f) => f.mocks.includes(m.id)) : undefined
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
      <div className="flex min-h-[70dvh] min-w-0 flex-1 flex-col gap-3 p-4 lg:min-h-0">
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="ghost" onClick={() => view.set({ mock: 0 })}>
            <ArrowLeftIcon data-icon="inline-start" />
            Design
          </Button>
          <h1 className="min-w-0 flex-1 truncate text-lg font-bold">{m.title}</h1>
          <ToggleGroup variant="outline" value={[width]} onValueChange={(v) => v[0] && setWidth(String(v[0]))} aria-label="Width of the preview">
            {WIDTHS.map(([w, name]) => (
              <ToggleGroupItem key={w} value={w}>
                {name}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          {design && (
            <Button variant="outline" onClick={() => void openInDesign(design.path).then(() => view.set({ mock: 0, designTab: "files" }))}>
              Open in Design
            </Button>
          )}
          <Button variant="link" nativeButton={false} render={<a href={src} target="_blank" rel="noopener" />}>
            Open in a new tab
          </Button>
        </div>
        <NewVersion mock={m} frame={frame} seen={seen} onSeen={setSeen} onReload={() => setShown(m.version)} />
        <div className="min-h-0 flex-1 overflow-x-auto">
          <iframe
            ref={frame}
            key={shown}
            title="Preview of the mock"
            src={`${src}?v=${shown}`}
            sandbox="allow-scripts"
            className={`mx-auto block h-full rounded-lg border bg-white ${width === "390" ? "w-[390px]" : width === "768" ? "w-[768px]" : "w-full"}`}
          />
        </div>
        <SendScreen mock={m} frame={frame} />
      </div>
      <aside className="flex w-full shrink-0 flex-col gap-3 border-t p-4 lg:w-80 lg:overflow-y-auto lg:border-t-0 lg:border-l">
        <h2 className="font-bold">Your answer</h2>
        <p className="text-sm text-muted-foreground">
          From {nameOf(s, m.agent)}, version {m.version}.
        </p>
        <Badge variant={STATUS[m.status][1]}>{STATUS[m.status][0]}</Badge>
        <Answered mock={m} />
        {(m.status === "approved" || m.status === "changes" || m.status === "disapproved") && (
          <p role="status" className="text-sm font-medium">
            Sent to {nameOf(s, m.agent)}. It is in your chat.
          </p>
        )}
        <MockAnswer key={m.id} stale={stale} need={{ key: "mock" + m.id, kind: "mock", id: m.id, agent: m.agent, mock: m } as Parameters<typeof MockAnswer>[0]["need"]} />
        <Drafts mock={m} />
        {m.past && (
          <section className="flex flex-col gap-1 border-t pt-3 text-sm">
            <h3 className="font-bold">Older versions</h3>
            <ul className="flex flex-col gap-1">
              {m.past.map((p) => (
                <li key={p.version} className="break-words text-muted-foreground">
                  Version {p.version}: {STATUS[p.status][0]}
                  {p.note ? `. ${p.note}` : ""}
                </li>
              ))}
            </ul>
          </section>
        )}
      </aside>
    </div>
  )
}
