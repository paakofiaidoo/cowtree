import { useEffect, useRef } from "react"
import { mockAddress } from "@/components/mock-preview"
import type { Mock } from "@/data/types"
import { useDraft } from "@/state/forms"

const BOX = "Answer box"

/** The answer box is kept in the hub as the person types, and comes back after a reload. */
export function useKeptAnswer(mock?: Mock) {
  const [text, setText] = useDraft(`mock${mock?.id}-text`, "")
  const seen = useRef(text)
  const kept = mock?.drafts?.find((d) => d.screen === BOX)?.note
  const restored = useRef(false)
  useEffect(() => {
    if (restored.current) return
    restored.current = true
    if (!text && kept) {
      seen.current = kept
      setText(kept)
    }
  }, [text, kept, setText])
  const address = mock && mockAddress(mock)
  const version = mock?.version
  useEffect(() => {
    if (!address || seen.current === text) return
    const send = () => {
      seen.current = text
      void fetch(`${address}.draft`, { method: "POST", body: JSON.stringify({ version, at: Date.now(), screen: BOX, note: text }) })
    }
    const wait = setTimeout(send, 400)
    return () => clearTimeout(wait)
  }, [text, address, version])
}

/** Notes on screens that no agent has yet. */
export const unsent = (mock: Mock) => mock.drafts?.filter((d) => d.screen !== BOX && !d.sent).length ?? 0

export function Drafts({ mock }: { mock: Mock }) {
  const notes = mock.drafts?.filter((d) => d.screen !== BOX)
  if (!notes?.length) return null
  const waiting = unsent(mock)
  return (
    <section className="flex flex-col gap-1 border-t pt-3 text-sm">
      <h3 className="font-bold">Your screen notes ({notes.length})</h3>
      <p className="text-muted-foreground">{waiting ? `${waiting} not sent yet. The agent sees them only when you send.` : "All of them are sent."}</p>
      <ul className="flex flex-col gap-2">
        {notes.map((d) => (
          <li key={`${d.version} ${d.screen}`} className="break-words whitespace-pre-wrap">
            <span className="font-semibold">{d.screen}</span>
            {d.status && <span> · {d.status === "ok" ? "OK" : "change"}</span>}
            {d.sent && <span className="text-muted-foreground"> · sent</span>}
            {d.version !== mock.version && <span className="text-muted-foreground"> (written on version {d.version})</span>}
            <br />
            {d.note}
          </li>
        ))}
      </ul>
    </section>
  )
}
