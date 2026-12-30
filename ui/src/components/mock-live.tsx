import { useEffect, useRef, useState, type RefObject } from "react"
import { mockAddress } from "@/components/mock-preview"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { nameOf } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { Mock } from "@/data/types"
import { useSend } from "@/state/forms"

type Screen = { sid: string; screen: string; status: "ok" | "change" | null; note: string }
type Frame = RefObject<HTMLIFrameElement | null>

/** Messages of this frame only. */
function useFrameMessage(frame: Frame, take: (data: Record<string, unknown>) => void) {
  useEffect(() => {
    const on = (e: MessageEvent) => {
      if (frame.current && e.source === frame.current.contentWindow && e.data) take(e.data)
    }
    addEventListener("message", on)
    return () => removeEventListener("message", on)
  }, [frame, take])
}

let openFrame: Frame | null = null
let asks = 0
/** Waits until the open mock has handed over the last typed letters. A mock may report them up to a second late. */
export function settle(): Promise<void> {
  const mock = openFrame?.current?.contentWindow
  if (!mock) return Promise.resolve()
  const id = ++asks
  return new Promise((done) => {
    const end = () => {
      clearTimeout(most)
      removeEventListener("message", on)
      done()
    }
    const on = (e: MessageEvent) => e.source === mock && e.data?.type === "cowtree:flushed" && e.data.id === id && end()
    const most = setTimeout(end, 2500)
    addEventListener("message", on)
    mock.postMessage({ type: "cowtree:flush", id }, "*")
  })
}

/** The send buttons are drawn here, outside the mock, so that only a press of the person sends. */
export function SendScreen({ mock: m, frame }: { mock: Mock; frame: Frame }) {
  const [open, setOpen] = useState<Screen | null>(null)
  const [asked, setAsked] = useState(false)
  const newest = useRef<Screen | null>(null)
  const who = useHub((s) => nameOf(s, m.agent))
  const { note, sending, say, send } = useSend(`mock${m.id}-screen`)
  const [take] = useState(() => (data: Record<string, unknown>) => {
    const d = data.cowtreeScreen as Screen | undefined
    if (d && typeof d.screen === "string" && typeof d.note === "string") setOpen((newest.current = d))
    // A mock may only ask. The person reads what goes out and presses Submit here.
    if (data.cowtreeSubmit && newest.current) setAsked(true)
  })
  useFrameMessage(frame, take)
  useEffect(() => {
    openFrame = frame
    return () => {
      openFrame = null
    }
  }, [frame])
  const all = m.drafts?.filter((d) => d.screen !== "Answer box").length ?? 0
  const filled = open && (open.status || open.note.trim())
  if (!filled && !all) return null
  async function one(pressed: Screen) {
    await settle()
    const s = newest.current?.sid === pressed.sid ? newest.current : pressed
    if (s.status === "change" && !s.note.trim()) throw new Error(`Write what must change on ${s.screen} first.`)
    // What is on the screen is saved first, so the newest letters go too.
    await fetch(`${mockAddress(m)}.draft`, { method: "POST", body: JSON.stringify({ ...s, version: m.version, at: Date.now() }) })
    await act("mock", { id: m.id, what: "send", text: s.screen })
    return true
  }
  return (
    <div className="flex flex-wrap items-center gap-2">
      {filled && (
        <p className="min-w-48 flex-1 truncate text-sm">
          <span className="font-bold">{open.screen}</span>
          {open.status === "ok" ? " · OK" : ""} {open.note || (open.status === "change" && "Write what must change")}
        </p>
      )}
        {filled && (
          <Button disabled={sending} onClick={() => void send(() => one(open), `Sent to ${who}. It is in your chat.`)}>
            Submit this screen
          </Button>
        )}
        {all > 0 && (
          <Button variant="outline" disabled={sending} onClick={() => void send(() => settle().then(() => act("mock", { id: m.id, what: "send", text: "" })), `Sent to ${who}. It is in your chat.`)}>
            Submit all ({all})
          </Button>
        )}
        {!asked && <SendNote note={note} />}
        {open && (
          <Dialog
            open={asked}
            onOpenChange={(on) => {
              if (on) return
              say(null)
              setAsked(false)
            }}
          >
            <DialogContent>
              <DialogHeader>
                <DialogTitle>Submit this screen?</DialogTitle>
                <DialogDescription>
                  {open.screen}: {open.status === "ok" ? "OK" : open.status === "change" ? "change" : "note"}. {who} gets it now.
                </DialogDescription>
              </DialogHeader>
              {open.note && <p className="max-h-60 overflow-y-auto text-sm break-words whitespace-pre-wrap">{open.note}</p>}
              <SendNote note={note} />
              <DialogFooter>
                <Button variant="outline" onClick={() => (say(null), setAsked(false))}>
                  Not yet
                </Button>
                <Button disabled={sending} onClick={() => void send(() => one(open), `Sent to ${who}. It is in your chat.`).then((ok) => ok && setAsked(false))}>
                  Submit
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>
        )}
    </div>
  )
}

/** A new version never draws the mock again by itself. A mock that can, swaps only the changed screens. */
export function NewVersion({ mock: m, frame, seen, onSeen, onReload }: { mock: Mock; frame: Frame; seen: number; onSeen: (v: number) => void; onReload: () => void }) {
  const [changes, setChanges] = useState<{ version: number; changed: string[] } | null>(null)
  const stale = m.version > seen
  const address = mockAddress(m)
  const version = m.version
  useEffect(() => {
    if (!stale) return
    let gone = false
    void fetch(`${address}?v=${version}`)
      .then((r) => r.text())
      .then((html) => !gone && frame.current?.contentWindow?.postMessage({ type: "cowtree:mock-update", version, html }, "*"))
    return () => {
      gone = true
    }
  }, [stale, address, version, frame])
  const [take] = useState(() => (data: Record<string, unknown>) => {
    if (data.type === "cowtree:changes" && typeof data.version === "number" && Array.isArray(data.changed)) setChanges({ version: data.version, changed: data.changed.map(String) })
  })
  useFrameMessage(frame, take)
  if (!stale) return null
  const swaps = changes?.version === version && changes.changed.length ? changes : null
  return (
    <div role="status" className="flex flex-wrap items-center gap-2 rounded-lg border p-2 text-sm font-medium">
      <span>{swaps ? `New version: ${swaps.changed.length} ${swaps.changed.length === 1 ? "screen" : "screens"} changed` : `Version ${version} is ready`}</span>
      <Button
        variant="outline"
        onClick={() => {
          if (swaps) frame.current?.contentWindow?.postMessage({ type: "cowtree:apply", version }, "*")
          else onReload()
          onSeen(version)
        }}
      >
        {swaps ? "Show the changes" : "Show it"}
      </Button>
    </div>
  )
}
