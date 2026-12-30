import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react"
import { cn } from "cn"
import { AgentName } from "@/components/face"
import { Page, PageHead } from "@/components/page-head"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { api, SignedOut } from "@/data/api"
import type { Piece, Terminal, Terminals } from "@/data/types"
import { useSend } from "@/state/forms"

const EVERY = 1000
const COLOUR: Record<Piece[1], string> = { "": "", who: "text-wait", ok: "text-passed", bad: "text-destructive", warn: "text-wait", info: "text-fresh", dim: "text-muted-foreground" }

/** Asks again a second after each answer, while the page is on the screen. */
function useTerminals() {
  const [all, setAll] = useState<Terminals | null>(null)
  const [lost, setLost] = useState(false)
  const asked = useRef("")
  const turn = useRef(0)
  const look = useCallback(async () => {
    const mine = ++turn.current
    try {
      const next = await api.terms(asked.current)
      if (mine !== turn.current) return
      asked.current = next.name
      setAll(next)
      setLost(false)
    } catch (e) {
      if (mine === turn.current && !(e instanceof SignedOut)) setLost(true)
    }
  }, [])
  useEffect(() => {
    let timer = 0
    let on = true
    const next = async () => {
      if (!document.hidden) await look()
      if (on) timer = window.setTimeout(next, EVERY)
    }
    void next()
    return () => {
      on = false
      turn.current++
      clearTimeout(timer)
    }
  }, [look])
  const pick = (name: string) => {
    asked.current = name
    void look()
  }
  return { all, lost, look, pick }
}

export function TerminalsPage() {
  const { all, lost, look, pick } = useTerminals()
  const now = all?.list.find((t) => t.name === all.name)
  return (
    <Page>
      <PageHead title="Terminals" text="What the agents type, live. You only watch." />
      {lost && (
        <p role="status" className="text-sm font-medium text-destructive">
          No answer from cowtree. {all ? "This is the last screen it sent." : ""} Trying again.
        </p>
      )}
      {all && !now && <Nobody tmux={all.tmux} />}
      {all && now && (
        <div className="grid items-start gap-4 md:grid-cols-[17rem_minmax(0,1fr)]">
          <ul aria-label="Open terminals" className="flex flex-col gap-1.5">
            {all.list.map((t) => (
              <li key={t.name}>
                <Button
                  variant="outline"
                  aria-pressed={t === now}
                  className={cn("h-auto w-full flex-col items-start gap-0 bg-card p-3 text-left text-base whitespace-normal dark:border-border dark:bg-card", t === now && "border-foreground/50 bg-accent dark:border-foreground/50 dark:bg-accent")}
                  onClick={() => pick(t.name)}
                >
                  <span className="font-bold">{t.name}</span>
                  <span className="text-sm font-normal text-muted-foreground">
                    <Told t={t} />
                  </span>
                </Button>
              </li>
            ))}
          </ul>
          <Screen key={now.name} t={now} lines={all.lines} look={look} />
        </div>
      )}
    </Page>
  )
}

const Nobody = ({ tmux }: { tmux: boolean }) => (
  <Empty className="border py-12">
    <EmptyHeader>
      <EmptyTitle className="text-base font-bold">{tmux ? "No terminal is open" : "Terminals need tmux"}</EmptyTitle>
      <EmptyDescription>
        {tmux ? "An agent opens one when it needs a sign-in or a long command. It then shows here." : "Install it on this computer: brew install tmux."}
      </EmptyDescription>
    </EmptyHeader>
  </Empty>
)

function Told({ t }: { t: Terminal }) {
  if (!t.id) return <>No command yet</>
  return (
    <>
      <AgentName name={t.agent} />, <State t={t} />
    </>
  )
}

function State({ t }: { t: Terminal }) {
  if (t.rc === "running") return <>runs now</>
  return (
    <>
      {t.rc.startsWith("stopped") ? "stopped" : "ended"}
      {t.ended ? (
        <>
          , <Ago at={t.ended} />
        </>
      ) : null}
    </>
  )
}

function Screen({ t, lines, look }: { t: Terminal; lines: Piece[][]; look: () => Promise<void> }) {
  const { note, sending, send } = useSend("term:" + t.id)
  const box = useRef<HTMLPreElement>(null)
  const atEnd = useRef(true)
  useLayoutEffect(() => {
    if (atEnd.current && box.current) box.current.scrollTop = box.current.scrollHeight
  }, [lines])
  const stop = async () => {
    await send(() => api.act("term", { name: t.name, id: t.id }))
    await look()
  }
  return (
    <section aria-label={`Terminal ${t.name}`} className="dark flex min-h-110 min-w-0 flex-col overflow-hidden rounded-xl border bg-sidebar text-foreground">
      <div className="flex min-h-14 flex-wrap items-center gap-3 border-b bg-card px-4 py-2">
        <p className="min-w-40 flex-1">
          <b>{t.name}</b>, <Told t={t} />
        </p>
        <SendNote note={note} />
        {t.rc === "running" && (
          <Button variant="outline" disabled={sending} onClick={() => void stop()}>
            {sending ? "Stopping" : "Stop this command"}
          </Button>
        )}
      </div>
      <pre
        ref={box}
        tabIndex={0}
        aria-label="Output"
        onScroll={(e) => {
          const b = e.currentTarget
          atEnd.current = b.scrollHeight - b.scrollTop - b.clientHeight < 24
        }}
        className="max-h-[70dvh] flex-1 overflow-auto p-4 font-mono text-sm leading-relaxed wrap-anywhere whitespace-pre-wrap scrollbar-thin outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      >
        {lines.map((line, i) => (
          <Line key={i} line={line} />
        ))}
        {t.rc === "stopped by the person" && <span className="text-destructive">Stopped by you</span>}
      </pre>
    </section>
  )
}

const Line = ({ line }: { line: Piece[] }) => (
  <>
    {line.map(([text, colour], i) => (
      <span key={i} className={COLOUR[colour]}>
        {colour === "who" ? <AgentName name={text} /> : text}
      </span>
    ))}
    {"\n"}
  </>
)
